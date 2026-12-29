// SPDX-License-Identifier: MPL-2.0
//! Microscopic surface statistics, Minkowski functionals, perceptual micro-geometry
//! distance, and the compact plain-text `.mstat` fingerprint format.
//!
//! Zero external dependencies; pure `std` Rust operating on [`Field`] and [`Material`]
//! buffers and returning [`MicroStats`] from [`crate::holo`].
//!
//! ## Conventions
//! - **Slopes**: Signed tangent-space slopes `dx = -nx / nz`, `dy = -ny / nz` with
//!   `nz` clamped to `>= 0.05` so vertical walls never blow up.
//!   - `slope_mean` is the mean slope magnitude `sqrt(dx^2 + dy^2)`.
//!   - `slope_std`, `slope_skew`, and `slope_kurtosis` are computed over the pooled
//!     signed slope components `(dx, dy)` using centered moments in `f64`.
//!   - `slope_kurtosis` is **raw Pearson kurtosis** (`m4 / m2^2`): Gaussian ≈ `3.0`,
//!     uniform ≈ `1.8`, sharp faceted/edge-heavy surfaces `> 4.0`, and `0.0` on a
//!     perfectly flat surface.
//! - **Azimuth histogram**: 16 bins over `[0, 2π)` weighted by `sin(tilt) = sqrt(nx^2 + ny^2)`
//!   so flat texels do not flood bin 0 with noisy `atan2`. Falls back to uniform when flat.
//! - **Tilt histogram**: 8 bins over `[0, π/2]`.
//! - **Relief quantiles**: 8 interior quantiles `p_k = (k + 0.5) / 8.0` of height
//!   normalised into `[0, 1]`.
//! - **Minkowski functionals `(V, S, χ)`**: Evaluated at thresholds
//!   `[0.15, 0.30, 0.50, 0.70, 0.85]` on the periodic torus:
//!   - `area` (`V`): fraction of texels with normalised height `>= threshold`.
//!   - `perimeter` (`S`): horizontal + vertical wrapping transition count divided by `n`.
//!   - `euler` (`χ`): 8-connected bit-quad Euler characteristic over wrapping 2×2 quads:
//!     `(Q1 - Q3 - 2 * QD) / 4.0`. An isolated island gives `+1.0`; a single hole inside
//!     a filled periodic tile gives `-1.0`.
//! - **Octave cascade**: 4 dyadic octaves (fine → coarse) of physical slope variance
//!   computed by periodic 2× box downsampling; handles non-power-of-two and small sizes
//!   gracefully without panicking.
//!
//! ## `.mstat` Format (v1)
//! Line-oriented plain text (~700 B–1 KB). Blank lines and `#` comments are skipped.
//! Keys:
//! - `mstat 1` (header magic and version)
//! - `name <token-safe>` (whitespace replaced with `_`; empty names written as `-`)
//! - `size_m <f32>`
//! - `slope <mean> <std> <skew> <kurtosis>`
//! - `rough <mean> <std>`
//! - `azimuth <16 floats>`
//! - `tilt <8 floats>`
//! - `relief <8 floats>`
//! - `octaves <4 floats>`
//! - `mink <t> <area> <perimeter> <euler>` (exactly 5 lines)

use std::f32::consts::{FRAC_PI_2, TAU};

use crate::field::Field;
use crate::holo::{MicroStats, MinkowskiLevel, norm3};
use crate::material::Material;

/// Height thresholds for Minkowski functional evaluation.
pub const MINKOWSKI_THRESHOLDS: [f32; 5] = [0.15, 0.30, 0.50, 0.70, 0.85];

/// Minimum normal `z` clamp when converting normals to signed slopes (`-nx/nz`, `-ny/nz`).
const MIN_NZ: f32 = 0.05;

/// Format version for `.mstat` files.
const MSTAT_VERSION: u32 = 1;

/// Compute microscopic surface statistics and Minkowski functionals from a height field,
/// tangent-space normals, and roughness field.
pub fn analyze(
    height: &Field,
    normals: &[[f32; 3]],
    rough: &Field,
    size_m: f32,
    name: impl Into<String>,
) -> MicroStats {
    let name = name.into();
    let safe_size = if size_m.is_finite() && size_m > 0.0 {
        size_m
    } else {
        1.0
    };
    let n = height.n;
    let total = n.saturating_mul(n);
    if n == 0 || total == 0 || height.d.len() < total {
        return MicroStats {
            name,
            size_m: safe_size,
            ..MicroStats::default()
        };
    }

    // 1. Slopes, azimuth histogram, tilt histogram, and roughness moments.
    let mut slope_mag_sum = 0.0f64;
    let mut slope_sum = 0.0f64;
    let mut dx_dy = Vec::with_capacity(total.saturating_mul(2));

    let mut az_hist = [0.0f64; 16];
    let mut az_weight_sum = 0.0f64;
    let mut tilt_hist = [0.0f64; 8];

    let mut rough_vals = Vec::with_capacity(total);
    let mut rough_sum = 0.0f64;

    for i in 0..total {
        let raw_n = normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
        let nv = if raw_n[0].is_finite() && raw_n[1].is_finite() && raw_n[2].is_finite() {
            norm3(raw_n)
        } else {
            [0.0, 0.0, 1.0]
        };

        let nz_clamped = nv[2].max(MIN_NZ);
        let dx = -nv[0] / nz_clamped;
        let dy = -nv[1] / nz_clamped;
        let mag = (dx * dx + dy * dy).sqrt();
        slope_mag_sum += mag as f64;
        slope_sum += dx as f64 + dy as f64;
        dx_dy.push(dx);
        dx_dy.push(dy);

        // sin(tilt) = sqrt(nx^2 + ny^2) for a unit normal.
        let horiz = (nv[0] * nv[0] + nv[1] * nv[1]).sqrt();
        if horiz > 1e-8 {
            let az = nv[1].atan2(nv[0]).rem_euclid(TAU);
            let bin = (((az / TAU) * 16.0).floor() as usize).min(15);
            az_hist[bin] += horiz as f64;
            az_weight_sum += horiz as f64;
        }

        let tilt = nv[2].clamp(0.0, 1.0).acos();
        let tbin = (((tilt / FRAC_PI_2) * 8.0).floor() as usize).min(7);
        tilt_hist[tbin] += 1.0;

        let rv = rough.d.get(i).copied().unwrap_or(0.5);
        let rv = if rv.is_finite() {
            rv.clamp(0.0, 1.0)
        } else {
            0.5
        };
        rough_vals.push(rv);
        rough_sum += rv as f64;
    }

    let count_f = total as f64;
    let slope_mean = (slope_mag_sum / count_f) as f32;

    let slope_comp_count = (dx_dy.len()) as f64;
    let slope_comp_mean = slope_sum / slope_comp_count;
    let mut m2 = 0.0f64;
    let mut m3 = 0.0f64;
    let mut m4 = 0.0f64;
    for &s in &dx_dy {
        let d = s as f64 - slope_comp_mean;
        let d2 = d * d;
        m2 += d2;
        m3 += d2 * d;
        m4 += d2 * d2;
    }
    m2 /= slope_comp_count;
    m3 /= slope_comp_count;
    m4 /= slope_comp_count;

    let (slope_std, slope_skew, slope_kurtosis) = if m2 <= 1e-18 {
        (0.0, 0.0, 0.0)
    } else {
        let std = m2.sqrt();
        let skew = m3 / (std * m2);
        // Raw Pearson kurtosis: Gaussian ≈ 3.0, uniform ≈ 1.8, sharp faceted/edge-heavy > 4.0.
        let kurt = m4 / (m2 * m2);
        (std as f32, skew as f32, kurt as f32)
    };

    let azimuth_hist = if az_weight_sum <= 1e-12 {
        [1.0 / 16.0; 16]
    } else {
        let mut out = [0.0f32; 16];
        for (o, &v) in out.iter_mut().zip(&az_hist) {
            *o = (v / az_weight_sum) as f32;
        }
        out
    };

    let mut tilt_out = [0.0f32; 8];
    for (o, &v) in tilt_out.iter_mut().zip(&tilt_hist) {
        *o = (v / count_f) as f32;
    }

    let rough_mean_f64 = rough_sum / count_f;
    let mut rough_var = 0.0f64;
    for &rv in &rough_vals {
        let d = rv as f64 - rough_mean_f64;
        rough_var += d * d;
    }
    let rough_mean = rough_mean_f64 as f32;
    let rough_std = (rough_var / count_f).sqrt() as f32;

    // 2. Normalised height, relief quantiles, and Minkowski functionals.
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for &h in &height.d[..total] {
        if h.is_finite() {
            lo = lo.min(h);
            hi = hi.max(h);
        }
    }
    let span = hi - lo;
    let mut norm_h = vec![0.0f32; total];
    if span.is_finite() && span > 1e-12 {
        let inv = 1.0 / span;
        for (dst, &src) in norm_h.iter_mut().zip(&height.d[..total]) {
            let v = if src.is_finite() {
                (src - lo) * inv
            } else {
                0.0
            };
            *dst = v.clamp(0.0, 1.0);
        }
    }

    let mut sorted_h = norm_h.clone();
    sorted_h.sort_by(f32::total_cmp);
    let mut relief_quantiles = [0.0f32; 8];
    let last = (sorted_h.len() - 1) as f32;
    for (k, q) in relief_quantiles.iter_mut().enumerate() {
        let p = (k as f32 + 0.5) / 8.0;
        let idx = p * last;
        let i0 = idx.floor() as usize;
        let i1 = (i0 + 1).min(sorted_h.len() - 1);
        let frac = idx - i0 as f32;
        *q = sorted_h[i0] * (1.0 - frac) + sorted_h[i1] * frac;
    }

    let mut minkowski = [MinkowskiLevel::default(); 5];
    for (level, &t) in minkowski.iter_mut().zip(&MINKOWSKI_THRESHOLDS) {
        *level = minkowski_at(&norm_h, n, t);
    }

    // 3. 4-octave dyadic slope variance cascade (fine -> coarse).
    let mut octave_slope_var = [0.0f32; 4];
    let mut cur = Field {
        n,
        d: height.d[..total]
            .iter()
            .map(|&v| if v.is_finite() { v } else { 0.0 })
            .collect(),
    };
    for slot in &mut octave_slope_var {
        if cur.n < 2 {
            break;
        }
        *slot = slope_variance(&cur, safe_size);
        cur = downsample_2x(&cur);
    }

    MicroStats {
        name,
        size_m: safe_size,
        slope_mean,
        slope_std,
        slope_skew,
        slope_kurtosis,
        azimuth_hist,
        tilt_hist: tilt_out,
        relief_quantiles,
        minkowski,
        octave_slope_var,
        rough_mean,
        rough_std,
    }
}

/// Convenience wrapper analyzing a baked [`Material`] using its own height normals.
pub fn analyze_material(m: &Material, size_m: f32, name: impl Into<String>) -> MicroStats {
    let normals = m.normals();
    analyze(&m.height, &normals, &m.rough, size_m, name)
}

/// Evaluate Minkowski functionals `(V, S, χ)` of `{norm_h >= threshold}` on a wrapping `n × n` grid.
fn minkowski_at(norm_h: &[f32], n: usize, threshold: f32) -> MinkowskiLevel {
    let mut fg_count = 0usize;
    let mut edges = 0usize;
    let mut q1 = 0i64;
    let mut q3 = 0i64;
    let mut qd = 0i64;

    let bit = |x: usize, y: usize| -> u8 { u8::from(norm_h[y * n + x] >= threshold) };

    for y in 0..n {
        let yn = (y + 1) % n;
        for x in 0..n {
            let xn = (x + 1) % n;
            let b00 = bit(x, y);
            let b10 = bit(xn, y);
            let b01 = bit(x, yn);
            let b11 = bit(xn, yn);

            fg_count += b00 as usize;
            if b00 != b10 {
                edges += 1;
            }
            if b00 != b01 {
                edges += 1;
            }

            let sum = b00 + b10 + b01 + b11;
            match sum {
                1 => q1 += 1,
                3 => q3 += 1,
                2 if b00 == b11 => qd += 1,
                _ => {}
            }
        }
    }

    let total = (n * n) as f32;
    let area = fg_count as f32 / total;
    let perimeter = edges as f32 / n as f32;
    // 8-connected bit-quad Euler characteristic: +1 for an isolated island, -1 for a single hole.
    let euler = (q1 - q3 - 2 * qd) as f32 / 4.0;

    MinkowskiLevel {
        threshold,
        area,
        perimeter,
        euler,
    }
}

/// Pooled variance of physical height slopes `(dx, dy)` on a wrapping field.
fn slope_variance(f: &Field, size_m: f32) -> f32 {
    let n = f.n;
    if n < 2 {
        return 0.0;
    }
    let texel = size_m / n as f32;
    let denom = if n >= 3 { 2.0 * texel } else { texel };
    let mut sum = 0.0f64;
    let mut sum_sq = 0.0f64;
    let count = (n * n * 2) as f64;

    for y in 0..n {
        let yi = y as i32;
        for x in 0..n {
            let xi = x as i32;
            let (dx, dy) = if n >= 3 {
                (
                    (f.at(xi + 1, yi) - f.at(xi - 1, yi)) / denom,
                    (f.at(xi, yi - 1) - f.at(xi, yi + 1)) / denom,
                )
            } else {
                (
                    (f.at(xi + 1, yi) - f.at(xi, yi)) / denom,
                    (f.at(xi, yi) - f.at(xi, yi + 1)) / denom,
                )
            };
            let dx64 = dx as f64;
            let dy64 = dy as f64;
            sum += dx64 + dy64;
            sum_sq += dx64 * dx64 + dy64 * dy64;
        }
    }

    let mean = sum / count;
    let var = (sum_sq / count - mean * mean).max(0.0);
    var as f32
}

/// Periodic 2× box downsampling that handles both even and odd side lengths without panicking.
fn downsample_2x(f: &Field) -> Field {
    let n = f.n;
    let m = n / 2;
    if m == 0 {
        return Field::new(0, 0.0);
    }
    if n.is_multiple_of(2) {
        let mut d = vec![0.0f32; m * m];
        for y in 0..m {
            let sy = 2 * y as i32;
            for x in 0..m {
                let sx = 2 * x as i32;
                d[y * m + x] =
                    0.25 * (f.at(sx, sy) + f.at(sx + 1, sy) + f.at(sx, sy + 1) + f.at(sx + 1, sy + 1));
            }
        }
        Field { n: m, d }
    } else {
        // Odd sizes: evenly map output texels onto the full [0, n) span using periodic bilinear sampling.
        let scale = n as f32 / m as f32;
        let mut d = vec![0.0f32; m * m];
        for y in 0..m {
            let cy = (y as f32 + 0.5) * scale - 0.5;
            for x in 0..m {
                let cx = (x as f32 + 0.5) * scale - 0.5;
                d[y * m + x] = 0.25
                    * (f.sample(cx - 0.5, cy - 0.5)
                        + f.sample(cx + 0.5, cy - 0.5)
                        + f.sample(cx - 0.5, cy + 0.5)
                        + f.sample(cx + 0.5, cy + 0.5));
            }
        }
        Field { n: m, d }
    }
}

/// Signed `log(1 + |x|)` transform that preserves sign and avoids NaN on negative Euler values.
#[inline]
fn signed_ln1p(x: f32) -> f32 {
    x.signum() * x.abs().ln_1p()
}

/// Return `true` iff every numeric field in `s` is finite.
fn all_finite(s: &MicroStats) -> bool {
    s.size_m.is_finite()
        && s.slope_mean.is_finite()
        && s.slope_std.is_finite()
        && s.slope_skew.is_finite()
        && s.slope_kurtosis.is_finite()
        && s.rough_mean.is_finite()
        && s.rough_std.is_finite()
        && s.azimuth_hist.iter().all(|v| v.is_finite())
        && s.tilt_hist.iter().all(|v| v.is_finite())
        && s.relief_quantiles.iter().all(|v| v.is_finite())
        && s.octave_slope_var.iter().all(|v| v.is_finite())
        && s.minkowski.iter().all(|m| {
            m.threshold.is_finite()
                && m.area.is_finite()
                && m.perimeter.is_finite()
                && m.euler.is_finite()
        })
}

/// Shared finite non-Minkowski perceptual distance terms (slope, orientation, relief,
/// octave cascade, roughness) used by both [`distance`] and
/// [`distance_resolution_invariant`].
fn core_distance(a: &MicroStats, b: &MicroStats) -> f64 {
    let mut acc = 0.0f64;

    // Slope moments (log1p on non-negative magnitudes and kurtosis for perceptual balance).
    let d_mean = (a.slope_mean.max(0.0).ln_1p() - b.slope_mean.max(0.0).ln_1p()).abs() as f64;
    let d_std = (a.slope_std.max(0.0).ln_1p() - b.slope_std.max(0.0).ln_1p()).abs() as f64;
    let d_skew = (a.slope_skew - b.slope_skew).abs() as f64;
    let d_kurt =
        (a.slope_kurtosis.max(0.0).ln_1p() - b.slope_kurtosis.max(0.0).ln_1p()).abs() as f64;
    acc += 1.0 * d_mean + 1.0 * d_std + 0.25 * d_skew + 0.8 * d_kurt;

    // Normal orientation histograms (L1 normalised to [0, 1]).
    let az_l1: f64 = a
        .azimuth_hist
        .iter()
        .zip(&b.azimuth_hist)
        .map(|(&x, &y)| (x - y).abs() as f64)
        .sum::<f64>()
        * 0.5;
    let tilt_l1: f64 = a
        .tilt_hist
        .iter()
        .zip(&b.tilt_hist)
        .map(|(&x, &y)| (x - y).abs() as f64)
        .sum::<f64>()
        * 0.5;
    acc += 0.7 * az_l1 + 0.9 * tilt_l1;

    // Relief quantile curve (mean L1).
    let relief_l1: f64 = a
        .relief_quantiles
        .iter()
        .zip(&b.relief_quantiles)
        .map(|(&x, &y)| (x - y).abs() as f64)
        .sum::<f64>()
        / 8.0;
    acc += 0.75 * relief_l1;

    // Multiscale octave slope variance log-ratio.
    const EPS: f32 = 1e-6;
    let oct_l1: f64 = a
        .octave_slope_var
        .iter()
        .zip(&b.octave_slope_var)
        .map(|(&x, &y)| ((x.max(0.0) + EPS).ln() - (y.max(0.0) + EPS).ln()).abs() as f64)
        .sum::<f64>()
        / 4.0;
    acc += 0.25 * oct_l1;

    // Roughness distribution.
    let d_rmean = (a.rough_mean - b.rough_mean).abs() as f64;
    let d_rstd = (a.rough_std - b.rough_std).abs() as f64;
    acc += 1.0 * d_rmean + 0.75 * d_rstd;

    acc
}

/// Finalize a non-negative `f64` distance accumulator into `f32`, collapsing overflow to `f32::MAX`.
#[inline]
fn finalize_distance(acc: f64) -> f32 {
    if acc.is_finite() {
        let d = acc.max(0.0) as f32;
        if d.is_finite() { d } else { f32::MAX }
    } else {
        f32::MAX
    }
}

/// Symmetric weighted perceptual micro-geometry distance between two [`MicroStats`] fingerprints.
///
/// For finite inputs, satisfies `distance(a, a) == 0.0`, `distance(a, b) == distance(b, a)`,
/// and `>= 0.0`. If any numeric field in either input is non-finite (or the result overflows
/// `f32`), returns `f32::MAX`.
pub fn distance(a: &MicroStats, b: &MicroStats) -> f32 {
    if !all_finite(a) || !all_finite(b) {
        return f32::MAX;
    }

    let mut acc = core_distance(a, b);

    // Minkowski functionals (area, log perimeter, signed-log Euler).
    let mut mink_area = 0.0f64;
    let mut mink_perim = 0.0f64;
    let mut mink_euler = 0.0f64;
    for (ma, mb) in a.minkowski.iter().zip(&b.minkowski) {
        mink_area += (ma.area - mb.area).abs() as f64;
        mink_perim += (ma.perimeter.max(0.0).ln_1p() - mb.perimeter.max(0.0).ln_1p()).abs() as f64;
        mink_euler += (signed_ln1p(ma.euler) - signed_ln1p(mb.euler)).abs() as f64;
    }
    acc += (0.6 * mink_area + 0.45 * mink_perim + 0.35 * mink_euler) / 5.0;

    finalize_distance(acc)
}

/// Grid-resolution-invariant perceptual micro-geometry distance between two [`MicroStats`]
/// fingerprints distilled at potentially different resolutions (e.g. `256²` vs `64²`).
///
/// Keeps the exact same slope, orientation, relief, octave, roughness, and Minkowski `area`
/// terms as [`distance`], but normalizes the resolution-sensitive Minkowski functionals across
/// the 5 thresholds so linear `O(N)` perimeter scaling and quadratic `O(N²)` Euler scaling
/// cancel out:
/// - `perimeter` (`S`): L1 distance between `p_k / sum(p)` shape profiles.
/// - `euler` (`χ`): L1 distance between signed `e_k / sum(|e|)` topology profiles.
///
/// For finite inputs, satisfies `d(a, a) == 0.0`, `d(a, b) == d(b, a)`, and `>= 0.0`.
/// Returns `f32::MAX` if any numeric field in either input is non-finite or the result
/// overflows `f32`.
pub fn distance_resolution_invariant(a: &MicroStats, b: &MicroStats) -> f32 {
    if !all_finite(a) || !all_finite(b) {
        return f32::MAX;
    }

    let mut acc = core_distance(a, b);

    // Minkowski area is already a resolution-invariant fraction in [0, 1].
    let mut mink_area = 0.0f64;
    let mut perim_sum_a = 0.0f64;
    let mut perim_sum_b = 0.0f64;
    let mut euler_abs_a = 0.0f64;
    let mut euler_abs_b = 0.0f64;
    for (ma, mb) in a.minkowski.iter().zip(&b.minkowski) {
        mink_area += (ma.area - mb.area).abs() as f64;
        perim_sum_a += ma.perimeter.max(0.0) as f64;
        perim_sum_b += mb.perimeter.max(0.0) as f64;
        euler_abs_a += ma.euler.abs() as f64;
        euler_abs_b += mb.euler.abs() as f64;
    }

    // Normalized perimeter and signed Euler shape profiles cancel grid-resolution scaling.
    let mut perim_prof_l1 = 0.0f64;
    let mut euler_prof_l1 = 0.0f64;
    for (ma, mb) in a.minkowski.iter().zip(&b.minkowski) {
        let pa = if perim_sum_a > 1e-12 {
            ma.perimeter.max(0.0) as f64 / perim_sum_a
        } else {
            0.0
        };
        let pb = if perim_sum_b > 1e-12 {
            mb.perimeter.max(0.0) as f64 / perim_sum_b
        } else {
            0.0
        };
        perim_prof_l1 += (pa - pb).abs();

        let ea = if euler_abs_a > 1e-12 {
            ma.euler as f64 / euler_abs_a
        } else {
            0.0
        };
        let eb = if euler_abs_b > 1e-12 {
            mb.euler as f64 / euler_abs_b
        } else {
            0.0
        };
        euler_prof_l1 += (ea - eb).abs();
    }

    acc += 0.6 * (mink_area / 5.0) + 0.45 * (perim_prof_l1 * 0.5) + 0.35 * (euler_prof_l1 * 0.5);

    finalize_distance(acc)
}

/// Replace ASCII whitespace and control characters with `_` for token-safe `.mstat` names.
fn sanitize_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "-".to_string();
    }
    trimmed
        .chars()
        .map(|c| if c.is_ascii_whitespace() || c.is_control() { '_' } else { c })
        .collect()
}

fn push_floats(out: &mut String, key: &str, vals: &[f32]) {
    out.push_str(key);
    for &v in vals {
        out.push(' ');
        // Rust's shortest exact Display for f32 round-trips losslessly and keeps files < 1 KB.
        let safe = if v.is_finite() { v } else { 0.0 };
        out.push_str(&format!("{safe}"));
    }
    out.push('\n');
}

/// Serialise a [`MicroStats`] fingerprint into compact plain-text `.mstat` v1 format (~1 KB).
pub fn to_mstat(s: &MicroStats) -> String {
    let mut out = String::with_capacity(768);
    out.push_str(&format!("mstat {MSTAT_VERSION}\n"));
    out.push_str(&format!("name {}\n", sanitize_name(&s.name)));
    let size = if s.size_m.is_finite() { s.size_m } else { 1.0 };
    out.push_str(&format!("size_m {size}\n"));
    push_floats(
        &mut out,
        "slope",
        &[s.slope_mean, s.slope_std, s.slope_skew, s.slope_kurtosis],
    );
    push_floats(&mut out, "rough", &[s.rough_mean, s.rough_std]);
    push_floats(&mut out, "azimuth", &s.azimuth_hist);
    push_floats(&mut out, "tilt", &s.tilt_hist);
    push_floats(&mut out, "relief", &s.relief_quantiles);
    push_floats(&mut out, "octaves", &s.octave_slope_var);
    for m in &s.minkowski {
        push_floats(&mut out, "mink", &[m.threshold, m.area, m.perimeter, m.euler]);
    }
    out
}

fn parse_finite_f32(tok: &str, key: &str, line_no: usize) -> Result<f32, String> {
    let v: f32 = tok
        .parse()
        .map_err(|_| format!("line {line_no}: invalid float '{tok}' for '{key}'"))?;
    if !v.is_finite() {
        return Err(format!("line {line_no}: non-finite float '{tok}' for '{key}'"));
    }
    Ok(v)
}

fn parse_float_array<const N: usize>(
    tokens: &[&str],
    key: &str,
    line_no: usize,
) -> Result<[f32; N], String> {
    if tokens.len() != N {
        return Err(format!(
            "line {line_no}: key '{key}' expected {N} floats, got {}",
            tokens.len()
        ));
    }
    let mut out = [0.0f32; N];
    for (dst, &tok) in out.iter_mut().zip(tokens) {
        *dst = parse_finite_f32(tok, key, line_no)?;
    }
    Ok(out)
}

/// Parse a plain-text `.mstat` v1 fingerprint without panicking on malformed input.
pub fn from_mstat(text: &str) -> Result<MicroStats, String> {
    let mut stats = MicroStats::default();
    let mut seen_header = false;
    let mut seen_size = false;
    let mut seen_slope = false;
    let mut seen_rough = false;
    let mut seen_azimuth = false;
    let mut seen_tilt = false;
    let mut seen_relief = false;
    let mut seen_octaves = false;
    let mut mink_count = 0usize;

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let Some(&key) = parts.first() else {
            continue;
        };
        let args = &parts[1..];

        if !seen_header {
            if key != "mstat" || args.len() != 1 {
                return Err(format!(
                    "line {line_no}: expected header 'mstat {MSTAT_VERSION}'"
                ));
            }
            let ver: u32 = args[0]
                .parse()
                .map_err(|_| format!("line {line_no}: invalid version '{}'", args[0]))?;
            if ver != MSTAT_VERSION {
                return Err(format!(
                    "line {line_no}: unsupported mstat version {ver} (expected {MSTAT_VERSION})"
                ));
            }
            seen_header = true;
            continue;
        }

        match key {
            "name" => {
                if args.is_empty() {
                    return Err(format!("line {line_no}: key 'name' requires a value"));
                }
                let joined = args.join("_");
                stats.name = if joined == "-" { String::new() } else { joined };
            }
            "size_m" => {
                if seen_size {
                    return Err(format!("line {line_no}: duplicate key 'size_m'"));
                }
                let [sz] = parse_float_array::<1>(args, key, line_no)?;
                if sz <= 0.0 {
                    return Err(format!("line {line_no}: 'size_m' must be positive"));
                }
                stats.size_m = sz;
                seen_size = true;
            }
            "slope" => {
                if seen_slope {
                    return Err(format!("line {line_no}: duplicate key 'slope'"));
                }
                let [mean, std, skew, kurt] = parse_float_array::<4>(args, key, line_no)?;
                stats.slope_mean = mean;
                stats.slope_std = std;
                stats.slope_skew = skew;
                stats.slope_kurtosis = kurt;
                seen_slope = true;
            }
            "rough" => {
                if seen_rough {
                    return Err(format!("line {line_no}: duplicate key 'rough'"));
                }
                let [mean, std] = parse_float_array::<2>(args, key, line_no)?;
                if mean < 0.0 {
                    return Err(format!("line {line_no}: 'rough' mean must be non-negative"));
                }
                if std < 0.0 {
                    return Err(format!("line {line_no}: 'rough' std must be non-negative"));
                }
                stats.rough_mean = mean;
                stats.rough_std = std;
                seen_rough = true;
            }
            "azimuth" => {
                if seen_azimuth {
                    return Err(format!("line {line_no}: duplicate key 'azimuth'"));
                }
                stats.azimuth_hist = parse_float_array::<16>(args, key, line_no)?;
                seen_azimuth = true;
            }
            "tilt" => {
                if seen_tilt {
                    return Err(format!("line {line_no}: duplicate key 'tilt'"));
                }
                stats.tilt_hist = parse_float_array::<8>(args, key, line_no)?;
                seen_tilt = true;
            }
            "relief" => {
                if seen_relief {
                    return Err(format!("line {line_no}: duplicate key 'relief'"));
                }
                stats.relief_quantiles = parse_float_array::<8>(args, key, line_no)?;
                seen_relief = true;
            }
            "octaves" => {
                if seen_octaves {
                    return Err(format!("line {line_no}: duplicate key 'octaves'"));
                }
                stats.octave_slope_var = parse_float_array::<4>(args, key, line_no)?;
                seen_octaves = true;
            }
            "mink" => {
                if mink_count >= 5 {
                    return Err(format!("line {line_no}: too many 'mink' entries (expected 5)"));
                }
                let [threshold, area, perimeter, euler] =
                    parse_float_array::<4>(args, key, line_no)?;
                if !(0.0..=1.0).contains(&threshold) {
                    return Err(format!(
                        "line {line_no}: 'mink' threshold must be in [0.0, 1.0]"
                    ));
                }
                if !(0.0..=1.0).contains(&area) {
                    return Err(format!("line {line_no}: 'mink' area must be in [0.0, 1.0]"));
                }
                if perimeter < 0.0 {
                    return Err(format!(
                        "line {line_no}: 'mink' perimeter must be non-negative"
                    ));
                }
                stats.minkowski[mink_count] = MinkowskiLevel {
                    threshold,
                    area,
                    perimeter,
                    euler,
                };
                mink_count += 1;
            }
            other => {
                return Err(format!("line {line_no}: unknown key '{other}'"));
            }
        }
    }

    if !seen_header {
        return Err("missing 'mstat 1' header".to_string());
    }
    if !seen_size
        || !seen_slope
        || !seen_rough
        || !seen_azimuth
        || !seen_tilt
        || !seen_relief
        || !seen_octaves
        || mink_count != 5
    {
        return Err(format!(
            "incomplete mstat record (size={seen_size}, slope={seen_slope}, rough={seen_rough}, azimuth={seen_azimuth}, tilt={seen_tilt}, relief={seen_relief}, octaves={seen_octaves}, mink={mink_count}/5)"
        ));
    }

    Ok(stats)
}
