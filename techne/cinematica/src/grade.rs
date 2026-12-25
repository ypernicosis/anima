//! The film look — port of the kit's `pipeline/comp.py: grade()`: eight steps in this order:
//! 1 glow (three blur radii of what is above 1.1), 2 vignette + corner burn, 3 exposure and lift,
//! 4 saturation, 5 contrast about a pivot, 6 split tone (shadow/high), 7 filmic curve
//! (Hable-like shoulder, soft toe), 8 grain (seeded by the frame, strongest in mid-greys) → sRGB.
//!
//! OWNER: artista IMAGEM. Keep `grade`, `save_png`.
//!
//! Port notes (`s = w / 1920` scales every radius, as in `comp.py`):
//!   * glow: `br = max(x − 1.1, 0) / (1 + 0.25·max(x − 1.1, 0))`;
//!     `x += glow·(0.9·blur(br, 5s) + 0.7·blur(br, 18s) + 0.5·blur(br, 60s)) + 0.02·blur(min(x, 4), 90s)`
//!     (both terms use the unmodified `x`; the 0.02 veil is not multiplied by `glow`, exactly as in
//!     `comp.py`). `blur(a, σ)` is `comp.py: blur`: `k = int(σ/3)`; for `k > 1` area-downsample by
//!     `k`, separable Gaussian with `σ/k` (edge clamp) and pixel-centre-correct bilinear upsample;
//!     otherwise a direct separable Gaussian (edge clamp, radius `int(4σ + 0.5)`).
//!   * steps 2–7 are evaluated per pixel with the exact formulas of `comp.py`, where pixel indices
//!     (not centres + ½) set `u = (x/w − 0.5)·2`, `v = (y/h − 0.5)·2`.
//!   * grain: standard normal noise seeded by `frame_index`, separable Gaussian with `σ = 0.45·max(s, 1)^0.55`
//!     (wrap), standardised to std 1, strength `grain·(0.35 + 1.2·√(l(1 − l)))`, `l = mean(y)` after sRGB.
//!   * final clip to 0..1.

use crate::math::*;
use crate::project::Grade;
use rayon::prelude::*;
use std::path::Path;

/// Film curve of `comp.py: filmic()`.
#[inline]
pub fn filmic(x: f32) -> f32 {
    let (a, b, c, d, e, f) = (0.22f32, 0.30f32, 0.10f32, 0.20f32, 0.01f32, 0.30f32);
    let g = |v: f32| (v * (a * v + c * b) + d * e) / (v * (a * v + b) + d * f) - e / f;
    if x <= 0.0 {
        return 0.0;
    }
    (g(x * 2.0) / g(11.2)).max(0.0)
}

#[inline]
fn ss(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Normalised Gaussian kernel with `scipy.ndimage.gaussian_filter`'s default radius `int(4σ + 0.5)`.
fn gauss_kernel(sigma: f32) -> Vec<f32> {
    let r = (4.0 * sigma + 0.5) as usize;
    let mut k = Vec::with_capacity(2 * r + 1);
    let mut sum = 0.0f32;
    for i in -(r as i32)..=(r as i32) {
        let v = (-0.5 * (i as f32 / sigma).powi(2)).exp();
        k.push(v);
        sum += v;
    }
    for v in k.iter_mut() {
        *v /= sum;
    }
    k
}

#[inline]
fn idx_clamp(i: i32, n: usize) -> usize {
    if i < 0 {
        0
    } else if i as usize >= n {
        n - 1
    } else {
        i as usize
    }
}

/// Separable Gaussian on an RGB picture, edge-clamped (`mode='nearest'`) or wrapped (`mode='wrap'`).
fn blur_rgb(src: &[[f32; 3]], w: usize, h: usize, sigma: f32, wrap: bool) -> Vec<[f32; 3]> {
    if w == 0 || h == 0 || !(sigma > 0.05) {
        return src.to_vec();
    }
    let k = gauss_kernel(sigma);
    let r = (k.len() / 2) as i32;
    let ks: &[f32] = &k;
    let tmp: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            let row = &src[y * w..(y + 1) * w];
            (0..w).map(move |x| {
                let mut a = [0f32; 3];
                for (t, &kv) in ks.iter().enumerate() {
                    let xi = x as i32 + t as i32 - r;
                    let xi = if wrap {
                        xi.rem_euclid(w as i32) as usize
                    } else {
                        idx_clamp(xi, w)
                    };
                    let p = row[xi];
                    a[0] += p[0] * kv;
                    a[1] += p[1] * kv;
                    a[2] += p[2] * kv;
                }
                a
            })
        })
        .collect();
    let mut out = vec![[0f32; 3]; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, orow)| {
        for x in 0..w {
            let mut a = [0f32; 3];
            for (t, &kv) in k.iter().enumerate() {
                let yi = y as i32 + t as i32 - r;
                let yi = if wrap {
                    yi.rem_euclid(h as i32) as usize
                } else {
                    idx_clamp(yi, h)
                };
                let p = tmp[yi * w + x];
                a[0] += p[0] * kv;
                a[1] += p[1] * kv;
                a[2] += p[2] * kv;
            }
            orow[x] = a;
        }
    });
    out
}

/// `comp.py: blur(a, s)`: wide Gaussian via area downsample by `k = max(1, int(s/3))`, separable
/// Gaussian with `s/k` on the small picture, bilinear pixel-centre-correct upsample (edge clamp).
fn blur_rgb_wide(src: &[[f32; 3]], w: usize, h: usize, s: f32) -> Vec<[f32; 3]> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    if !(s > 0.05) {
        return src.to_vec();
    }
    let k = (s / 3.0) as usize;
    if k <= 1 {
        return blur_rgb(src, w, h, s, false);
    }
    let (hb, wb) = (h / k, w / k);
    if hb == 0 || wb == 0 {
        return blur_rgb(src, w, h, s, false);
    }
    // area downsample of the top-left hb*k × wb*k region (comp.py drops the remainder)
    let mut small = vec![[0f32; 3]; wb * hb];
    let inv = 1.0 / (k * k) as f32;
    small.par_chunks_mut(wb).enumerate().for_each(|(by, srow)| {
        for bx in 0..wb {
            let mut a = [0f32; 3];
            for dy in 0..k {
                let y = by * k + dy;
                let base = y * w + bx * k;
                for dx in 0..k {
                    let p = src[base + dx];
                    a[0] += p[0];
                    a[1] += p[1];
                    a[2] += p[2];
                }
            }
            srow[bx] = [a[0] * inv, a[1] * inv, a[2] * inv];
        }
    });
    let small = blur_rgb(&small, wb, hb, s / k as f32, false);
    // bilinear upsample: yy = clip((y + 0.5)/k - 0.5, 0, hb - 1)
    let ys: Vec<f32> = (0..h)
        .map(|y| ((y as f32 + 0.5) / k as f32 - 0.5).clamp(0.0, (hb - 1) as f32))
        .collect();
    let xs: Vec<f32> = (0..w)
        .map(|x| ((x as f32 + 0.5) / k as f32 - 0.5).clamp(0.0, (wb - 1) as f32))
        .collect();
    let mut out = vec![[0f32; 3]; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, orow)| {
        let yy = ys[y];
        let y0 = yy as usize;
        let y1 = (y0 + 1).min(hb - 1);
        let fy = yy - y0 as f32;
        for x in 0..w {
            let xx = xs[x];
            let x0 = xx as usize;
            let x1 = (x0 + 1).min(wb - 1);
            let fx = xx - x0 as f32;
            let p00 = small[y0 * wb + x0];
            let p01 = small[y0 * wb + x1];
            let p10 = small[y1 * wb + x0];
            let p11 = small[y1 * wb + x1];
            let mut a = [0f32; 3];
            for c in 0..3 {
                let top = p00[c] + (p01[c] - p00[c]) * fx;
                let bot = p10[c] + (p11[c] - p10[c]) * fx;
                a[c] = top + (bot - top) * fy;
            }
            orow[x] = a;
        }
    });
    out
}

/// Separable Gaussian on a grey picture; `wrap` selects `mode='wrap'` (grain) or edge clamp.
fn blur_gray(buf: &mut [f32], w: usize, h: usize, sigma: f32, wrap: bool) {
    if w == 0 || h == 0 || !(sigma > 0.05) {
        return;
    }
    let k = gauss_kernel(sigma);
    let r = (k.len() / 2) as i32;
    let mut tmp = vec![0f32; w * h];
    tmp.par_chunks_mut(w).enumerate().for_each(|(y, orow)| {
        let src = &buf[y * w..(y + 1) * w];
        for x in 0..w {
            let mut a = 0.0;
            for (t, &kv) in k.iter().enumerate() {
                let xi = x as i32 + t as i32 - r;
                let xi = if wrap {
                    xi.rem_euclid(w as i32) as usize
                } else {
                    idx_clamp(xi, w)
                };
                a += src[xi] * kv;
            }
            orow[x] = a;
        }
    });
    buf.par_chunks_mut(w).enumerate().for_each(|(y, orow)| {
        for x in 0..w {
            let mut a = 0.0;
            for (t, &kv) in k.iter().enumerate() {
                let yi = y as i32 + t as i32 - r;
                let yi = if wrap {
                    yi.rem_euclid(h as i32) as usize
                } else {
                    idx_clamp(yi, h)
                };
                a += tmp[yi * w + x] * kv;
            }
            orow[x] = a;
        }
    });
}

/// Apply the full grade in place to an HDR frame (scene-linear → display sRGB in 0..1).
/// `w × h` is the picture size; `frame_index` seeds the grain (different every frame).
pub fn grade(rgb: &mut [[f32; 3]], w: usize, h: usize, g: &Grade, frame_index: u32) {
    let n = w * h;
    if w == 0 || h == 0 || rgb.len() < n {
        return;
    }
    let rgb = &mut rgb[..n];
    let s = w as f32 / 1920.0;

    // ---------------- 1. glow (all terms read the original x)
    {
        let mut br = vec![[0f32; 3]; n];
        let mut veil = vec![[0f32; 3]; n];
        let mut any_br = false;
        for i in 0..n {
            let p = rgb[i];
            for c in 0..3 {
                let b = (p[c] - 1.1).max(0.0);
                if b > 0.0 {
                    any_br = true;
                }
                br[i][c] = b / (1.0 + 0.25 * b);
                veil[i][c] = p[c].min(4.0);
            }
        }
        let mut glow_acc = vec![[0f32; 3]; n];
        if g.glow != 0.0 && any_br {
            let b5 = blur_rgb_wide(&br, w, h, 5.0 * s);
            let b18 = blur_rgb_wide(&br, w, h, 18.0 * s);
            let b60 = blur_rgb_wide(&br, w, h, 60.0 * s);
            let gl = g.glow;
            for i in 0..n {
                for c in 0..3 {
                    glow_acc[i][c] += gl * (0.9 * b5[i][c] + 0.7 * b18[i][c] + 0.5 * b60[i][c]);
                }
            }
        }
        let b90 = blur_rgb_wide(&veil, w, h, 90.0 * s);
        for i in 0..n {
            for c in 0..3 {
                rgb[i][c] += glow_acc[i][c] + 0.02 * b90[i][c];
            }
        }
    }

    // ---------------- 2..7. vignette + burn, exposure + lift, saturation, contrast, split tone, filmic, sRGB
    let pivot = g.pivot.max(1e-6);
    let exposure = g.exposure;
    let contrast = g.contrast;
    let sat = g.sat;
    let lift = [g.lift, g.lift * 0.94, g.lift * 0.95];
    let shadow = g.shadow;
    let high = g.high;
    let black = g.black;
    let vig = g.vig;
    let burn = g.burn;
    rgb.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let v = (y as f32 / h as f32 - 0.5) * 2.0;
        for x in 0..w {
            let u = (x as f32 / w as f32 - 0.5) * 2.0;
            // 2. vignette + corner burn
            let r2 = ((u - 0.02) / 1.0).powi(2) * 0.92 + (v / 1.0).powi(2) * 0.42;
            let mut vv = 1.0 / (1.0 + vig * r2).powf(2.6);
            if burn != 0.0 {
                vv *= 1.0 - 0.34 * burn * ss(0.45, 1.15, -u + 0.10 * v) * ss(0.9, -0.6, v);
                vv *= 1.0 - 0.30 * burn * ss(0.35, 1.05, u) * ss(0.35, -0.75, v);
            }
            // 3. exposure and lift
            let mut c3 = [0f32; 3];
            for c in 0..3 {
                c3[c] = row[x][c] * vv * exposure + lift[c];
            }
            // 4. saturation (toward Rec.709 luma)
            let lum = 0.2126 * c3[0] + 0.7152 * c3[1] + 0.0722 * c3[2];
            for c in 0..3 {
                c3[c] = (lum + (c3[c] - lum) * sat).max(0.0);
            }
            // 5. contrast about the pivot
            for c in 0..3 {
                c3[c] = pivot * (c3[c].max(1e-6) / pivot).powf(contrast);
            }
            // 6. split tone (t from the luminance before contrast, as in comp.py)
            let t = (lum / (lum + 0.25)).clamp(0.0, 1.0);
            // 7. filmic curve, then sRGB transfer
            for c in 0..3 {
                let xv = c3[c] * (shadow[c] * (1.0 - t) + high[c] * t);
                let f = filmic((xv - black).max(0.0));
                row[x][c] = if f <= 0.0031308 {
                    12.92 * f
                } else {
                    1.055 * f.max(1e-7).powf(1.0 / 2.4) - 0.055
                };
            }
        }
    });

    // ---------------- 8. grain
    if g.grain != 0.0 {
        let sigma = 0.45 * s.max(1.0).powf(0.55);
        let mut rng = Rng::new(
            0x4752_4149_4E00_u64 ^ (frame_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15),
        );
        let mut noise = vec![0f32; n];
        // Box–Muller standard normal, deterministic from the frame seed
        for v in noise.iter_mut() {
            let u1 = rng.f32().max(1e-7);
            let u2 = rng.f32();
            *v = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f32::consts::PI * u2).cos();
        }
        blur_gray(&mut noise, w, h, sigma, true);
        let nn = n as f64;
        let mean = noise.iter().map(|&v| v as f64).sum::<f64>() / nn;
        let var = noise
            .iter()
            .map(|&v| (v as f64 - mean).powi(2))
            .sum::<f64>()
            / nn;
        let inv_std = 1.0 / (var.sqrt().max(1e-9)) as f32;
        let grain = g.grain;
        rgb.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for x in 0..w {
                let p = row[x];
                let l = (p[0] + p[1] + p[2]) / 3.0;
                let gw = grain * (0.35 + 1.2 * (l * (1.0 - l)).clamp(0.0, 1.0).sqrt());
                let d = noise[y * w + x] * inv_std * gw;
                row[x] = [
                    (p[0] + d).clamp(0.0, 1.0),
                    (p[1] + d).clamp(0.0, 1.0),
                    (p[2] + d).clamp(0.0, 1.0),
                ];
            }
        });
    } else {
        for p in rgb.iter_mut() {
            p[0] = p[0].clamp(0.0, 1.0);
            p[1] = p[1].clamp(0.0, 1.0);
            p[2] = p[2].clamp(0.0, 1.0);
        }
    }
}

/// Write a display-referred RGB frame (values 0..1) as PNG, 16-bit (`bits >= 16`) or 8-bit.
pub fn save_png(path: &Path, w: usize, h: usize, rgb: &[[f32; 3]], bits: u8) -> Result<(), String> {
    if w == 0 || h == 0 || rgb.len() < w * h {
        return Err("save_png: quadro vazio".into());
    }
    if let Some(d) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    if bits >= 16 {
        let img = image::ImageBuffer::<image::Rgb<u16>, _>::from_fn(w as u32, h as u32, |x, y| {
            let p = rgb[(y as usize).min(h - 1) * w + (x as usize).min(w - 1)];
            image::Rgb([
                (sat(p[0]) * 65535.0 + 0.5) as u16,
                (sat(p[1]) * 65535.0 + 0.5) as u16,
                (sat(p[2]) * 65535.0 + 0.5) as u16,
            ])
        });
        img.save(path).map_err(|e| e.to_string())
    } else {
        let img = image::ImageBuffer::<image::Rgb<u8>, _>::from_fn(w as u32, h as u32, |x, y| {
            let p = rgb[(y as usize).min(h - 1) * w + (x as usize).min(w - 1)];
            image::Rgb([
                (sat(p[0]) * 255.0 + 0.5) as u8,
                (sat(p[1]) * 255.0 + 0.5) as u8,
                (sat(p[2]) * 255.0 + 0.5) as u8,
            ])
        });
        img.save(path).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn neutral() -> Grade {
        Grade {
            exposure: 1.0,
            contrast: 1.0,
            pivot: 0.32,
            sat: 1.0,
            shadow: [1.0; 3],
            high: [1.0; 3],
            vig: 0.0,
            burn: 0.0,
            grain: 0.0,
            glow: 0.0,
            lift: 0.0,
            black: 0.0,
        }
    }

    fn srgb_of_filmic(x: f32) -> f32 {
        let f = filmic(x);
        if f <= 0.0031308 {
            12.92 * f
        } else {
            1.055 * f.max(1e-7).powf(1.0 / 2.4) - 0.055
        }
    }

    #[test]
    fn filmic_is_monotonic_and_bounded_at_zero() {
        assert_eq!(filmic(0.0), 0.0);
        let mut prev = filmic(0.0);
        let mut x = 0.0f32;
        while x < 6.0 {
            x += 0.01;
            let v = filmic(x);
            assert!(v >= prev - 1e-7, "filmic fell at {x}: {prev} -> {v}");
            assert!(v.is_finite());
            prev = v;
        }
        // soft toe: a tiny value stays tiny; the shoulder rolls off instead of clipping hard
        assert!(filmic(0.001) < 0.003);
        assert!(
            filmic(0.3) > 0.25 && filmic(0.3) < 0.42,
            "mid tone: {}",
            filmic(0.3)
        );
        assert!(
            filmic(1.0) > 0.6 && filmic(1.0) < 0.75,
            "bright: {}",
            filmic(1.0)
        );
        assert!(
            filmic(2.0) > 0.8 && filmic(2.0) < 0.98,
            "very bright: {}",
            filmic(2.0)
        );
        // negative input is clamped like np.maximum(x, 0)
        assert_eq!(filmic(-3.0), 0.0);
    }

    #[test]
    fn neutral_grade_of_grey_matches_curve() {
        // With exposure 1, glow/grain/vignette/lift/sat/contrast 0 the only extra term is comp.py's
        // 0.02·blur(min(x,4), 90s) veil: for a flat picture blur(min(x,4)) = min(x,4) = x (x < 4).
        let (w, h) = (32usize, 16usize);
        for &l in &[0.05f32, 0.18, 0.5, 1.0] {
            let mut img = vec![[l; 3]; w * h];
            grade(&mut img, w, h, &neutral(), 7);
            let want = srgb_of_filmic(l + 0.02 * l).clamp(0.0, 1.0);
            for p in &img {
                for c in 0..3 {
                    assert!(
                        (p[c] - want).abs() < 1e-4,
                        "L={l}: got {} want {want}",
                        p[c]
                    );
                }
            }
        }
    }

    #[test]
    fn grade_is_deterministic_and_frame_seeded() {
        let (w, h) = (96usize, 40usize);
        let mut g = Grade::default();
        g.grain = 0.01;
        let base: Vec<[f32; 3]> = (0..w * h)
            .map(|i| {
                let t = i as f32 / (w * h) as f32;
                [0.05 + 0.5 * t, 0.15 + 0.3 * (1.0 - t), 0.25]
            })
            .collect();
        let mut a = base.clone();
        let mut b = base.clone();
        let mut c = base.clone();
        grade(&mut a, w, h, &g, 12);
        grade(&mut b, w, h, &g, 12);
        assert_eq!(a, b, "same parameters + same frame → same pixels");
        grade(&mut c, w, h, &g, 13);
        assert_ne!(a, c, "grain changes with the frame");
        // all values are display-referred, finite, within 0..1
        assert!(a
            .iter()
            .all(|p| p.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0)));
    }

    #[test]
    fn grain_peaks_in_mid_greys() {
        // two flat patches: a dark sRGB≈0.1 and a mid-grey sRGB≈0.5 (neutral grade, grain only)
        let (w, h) = (64usize, 64usize);
        let mut g = neutral();
        g.grain = 0.01;
        let mut gz = g.clone();
        gz.grain = 0.0;
        let l_dark = 0.006f32;
        let l_mid = 0.20f32;
        let base: Vec<[f32; 3]> = (0..w * h)
            .map(|i| {
                if i % w < w / 2 {
                    [l_dark; 3]
                } else {
                    [l_mid; 3]
                }
            })
            .collect();
        let mut a = base.clone();
        let mut z = base.clone();
        grade(&mut a, w, h, &g, 5);
        grade(&mut z, w, h, &gz, 5);
        let var = |lo: usize, hi: usize| -> f32 {
            let mut s = 0.0f32;
            let mut n = 0u32;
            for y in 0..h {
                for x in lo..hi {
                    let i = y * w + x;
                    let d = (a[i][0] - z[i][0]) + (a[i][1] - z[i][1]) + (a[i][2] - z[i][2]);
                    s += d * d;
                    n += 1;
                }
            }
            s / n.max(1) as f32
        };
        let vd = var(0, w / 2);
        let vm = var(w / 2, w);
        let ld = z[0][0];
        let lm = z[w / 2][0];
        assert!(
            ld < 0.2 && lm > 0.4 && lm < 0.6,
            "patches at 0.1 and 0.5: {ld} {lm}"
        );
        // strength ratio ≈ ((0.35+1.2√(0.5·0.5)) / (0.35+1.2√(ld(1−ld))))²
        let wm = 0.35 + 1.2 * (lm * (1.0 - lm)).sqrt();
        let wd = 0.35 + 1.2 * (ld * (1.0 - ld)).sqrt();
        let want = (wm / wd).powi(2);
        assert!(
            vm > vd * want * 0.8 && vm < vd * want * 1.25,
            "grain variance ratio: got {}, want ≈ {want}",
            vm / vd
        );
    }

    #[test]
    fn grade_steps_order_and_limits() {
        let (w, h) = (40usize, 40usize);
        // burn and vignette darken corners more than the centre
        let mut g = Grade::default();
        g.grain = 0.0;
        g.glow = 0.0;
        let mut img = vec![[0.25f32, 0.25, 0.25]; w * h];
        grade(&mut img, w, h, &g, 1);
        let centre = img[(h / 2) * w + w / 2];
        let corner = img[0];
        assert!(
            corner[0] < centre[0] * 0.7,
            "vignette: corner {corner:?} vs centre {centre:?}"
        );
        assert!(
            centre[0] > 0.35 && centre[0] < 0.95,
            "centre mid-grey after grade: {centre:?}"
        );
        // burn darkens the two corners specifically
        let mut gb = g.clone();
        gb.burn = 1.0;
        let mut img2 = vec![[0.25f32, 0.25, 0.25]; w * h];
        grade(&mut img2, w, h, &gb, 1);
        // comp.py's burn: term 1 darkens the LEFT + TOP corner, term 2 the RIGHT + TOP corner
        let tl = img2[0]; // u ≈ -1, v ≈ -1
        let tr = img2[w - 1]; // u ≈ +1, v ≈ -1
        let bl = img2[(h - 1) * w]; // u ≈ -1, v ≈ +1 (not burned)
        assert!(
            tl[0] < img[0][0] && tr[0] < img[w - 1][0],
            "burn must darken the two top corners"
        );
        assert!(
            (bl[0] - img[(h - 1) * w][0]).abs() < 0.02,
            "bottom-left is not a burn area"
        );
        // black offset lowers output; exposure raises it
        let mut gh = g.clone();
        gh.exposure = 3.0;
        let mut img3 = vec![[0.1f32, 0.1, 0.1]; w * h];
        let mut img4 = img3.clone();
        grade(&mut img3, w, h, &g, 1);
        grade(&mut img4, w, h, &gh, 1);
        assert!(img4[w / 2][0] > img3[w / 2][0]);
        // glow picks up pixels above 1.1 (HDR highlight bleeds into its neighbours)
        let (gw, gh) = (480usize, 240usize);
        let mut gg = Grade::default();
        gg.grain = 0.0;
        gg.vig = 0.0;
        gg.glow = 1.0;
        let mut gz = gg.clone();
        gz.glow = 0.0;
        let mut star = vec![[0.05f32; 3]; gw * gh];
        for yy in 118..122 {
            for xx in 238..242 {
                star[yy * gw + xx] = [20.0, 20.0, 20.0];
            }
        }
        let mut star0 = star.clone();
        grade(&mut star, gw, gh, &gg, 1);
        grade(&mut star0, gw, gh, &gz, 1);
        let near = star[120 * gw + 243];
        let near0 = star0[120 * gw + 243];
        assert!(
            near[0] > near0[0] + 0.05,
            "glow should bleed into the neighbour: {near:?} vs {near0:?}"
        );
        // and far from the highlight nothing changes
        let far = star[10 * gw + 10];
        let far0 = star0[10 * gw + 10];
        assert!(
            (far[0] - far0[0]).abs() < 1e-4,
            "glow is local: {far:?} vs {far0:?}"
        );
    }

    #[test]
    fn save_png_roundtrip_8_and_16() {
        let dir =
            std::env::temp_dir().join(format!("cinematica_grade_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let img = vec![[0.2f32, 0.5, 0.8]; 8 * 4];
        for bits in [8u8, 16u8] {
            let p = dir.join(format!("t{bits}.png"));
            save_png(&p, 8, 4, &img, bits).unwrap();
            let d = image::open(&p).unwrap();
            assert_eq!((d.width(), d.height()), (8, 4));
            let rgb = d.to_rgb8();
            assert!((rgb.get_pixel(0, 0)[2] as i32 - 204).abs() <= 2);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
