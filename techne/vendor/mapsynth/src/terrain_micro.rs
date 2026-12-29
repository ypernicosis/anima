// SPDX-License-Identifier: MPL-2.0
//! Resolution-invariant anisotropic wind-rippled matte sand, macro-fissured basalt,
//! multi-generation cracked playa mud, and bimodal alluvial gravel with wet capillary rims.
//!
//! Directly grounded in real CC0 Poly Haven material statistics (`sand_01` matte
//! `rough = 0.99` ripple anisotropy and `dark_rock` `kurt = 30.86` sharp macro fissures).
//! Every length is in physical metres; `px` is the pixel footprint at the sample point
//! so detail finer than `px` collapses smoothly into roughness and glint attenuation
//! instead of aliasing.
//!
//! Exact WGSL twin: [`TERRAIN_MICRO_WGSL`] (`src/shaders/terrain_micro.wgsl`).

use crate::field::Field;
use crate::holo::{HoloSample, hash3, keep, lerp3, norm3, ss, three_f32, unit_f32};
use crate::material::Material;
use std::f32::consts::TAU;

/// Self-contained WGSL shader source (zero bindings, `tm_` prefixed exact twin).
pub const TERRAIN_MICRO_WGSL: &str = include_str!("shaders/terrain_micro.wgsl");

/// Supported terrain micro-geometry archetypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum TerrainMicroKind {
    /// Asymmetric wind-blown sand ripples with crest bifurcation, matte roughness `0.88-0.99`,
    /// scattered quartz pebbles, and `px`-attenuated quartz sparkle glints.
    WindSand = 0,
    /// Flat volcanic basalt shelves cut by deep narrow macro-fissures (high Pearson kurtosis),
    /// two angular joint families, and dusty mineral/lichen crevices.
    FissuredBasalt = 1,
    /// Multi-generation Voronoi mud desiccation plates with cupped curled edges, primary deep
    /// fissures, secondary hairline cracks, and powdery alkaline clay grain.
    CrackedPlaya = 2,
    /// Bimodal rounded alluvial pebbles nested in a sand matrix with wet capillary rim darkening.
    GravelAlluvium = 3,
}

impl TerrainMicroKind {
    /// Every archetype in `repr(u32)` order.
    pub const ALL: [TerrainMicroKind; 4] = [
        TerrainMicroKind::WindSand,
        TerrainMicroKind::FissuredBasalt,
        TerrainMicroKind::CrackedPlaya,
        TerrainMicroKind::GravelAlluvium,
    ];

    /// Stable lowercase identifier.
    #[inline]
    pub const fn name(self) -> &'static str {
        match self {
            TerrainMicroKind::WindSand => "wind_sand",
            TerrainMicroKind::FissuredBasalt => "fissured_basalt",
            TerrainMicroKind::CrackedPlaya => "cracked_playa",
            TerrainMicroKind::GravelAlluvium => "gravel_alluvium",
        }
    }
}

/// Physical parameters for [`look`] and [`bake`]. All lengths are in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainMicroParams {
    /// Primary structural spacing in metres (ripple wavelength, fracture cell, plate width, pebble spacing).
    pub scale_m: f32,
    /// Peak-to-trough physical relief in metres.
    pub relief_m: f32,
    /// Wind/joint orientation angle in radians (used mainly by `WindSand` and `FissuredBasalt`).
    pub wind_angle_rad: f32,
    /// Fracture / secondary crack density in `[0, 1]`.
    pub crack_density: f32,
    /// Moisture saturation / capillary rim wetness in `[0, 1]`.
    pub wet: f32,
    /// Surface erosion / abrasion wear in `[0, 1]`.
    pub wear: f32,
    /// Deterministic seed offset.
    pub seed: u32,
}

impl Default for TerrainMicroParams {
    fn default() -> Self {
        Self::preset(TerrainMicroKind::WindSand)
    }
}

impl TerrainMicroParams {
    /// Archetype-calibrated default physical parameters.
    #[inline]
    pub const fn preset(kind: TerrainMicroKind) -> Self {
        match kind {
            TerrainMicroKind::WindSand => Self {
                scale_m: 0.16,
                relief_m: 0.018,
                wind_angle_rad: 0.36,
                crack_density: 0.50,
                wet: 0.0,
                wear: 0.18,
                seed: 17,
            },
            TerrainMicroKind::FissuredBasalt => Self {
                scale_m: 0.34,
                relief_m: 0.062,
                wind_angle_rad: 0.24,
                crack_density: 0.62,
                wet: 0.10,
                wear: 0.14,
                seed: 41,
            },
            TerrainMicroKind::CrackedPlaya => Self {
                scale_m: 0.24,
                relief_m: 0.030,
                wind_angle_rad: 0.0,
                crack_density: 0.72,
                wet: 0.08,
                wear: 0.22,
                seed: 73,
            },
            TerrainMicroKind::GravelAlluvium => Self {
                scale_m: 0.082,
                relief_m: 0.024,
                wind_angle_rad: 0.15,
                crack_density: 0.50,
                wet: 0.58,
                wear: 0.30,
                seed: 109,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct CleanParams {
    scale: f32,
    relief: f32,
    angle: f32,
    crack: f32,
    wet: f32,
    wear: f32,
    seed: i32,
}

const COORD_WRAP_LIM: f32 = 1.0e5;
const COORD_HARD_LIM: f32 = 1.0e10;
const COORD_WRAP_PERIOD: f32 = 4096.0;
const COORD_WRAP_HALF: f32 = 2048.0;

// Exact Pythagorean rotation (3-4-5 triangle, det = 1, ~36.87 deg) to break lattice alignment.
const ROT_C: f32 = 0.80;
const ROT_S: f32 = 0.60;

#[inline]
fn clamp_finite(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { fallback }
}

#[inline]
fn clamp01_finite(v: f32) -> f32 {
    clamp_finite(v, 0.0, 1.0, 0.0)
}

#[inline]
fn wrap_angle(a: f32) -> f32 {
    if !a.is_finite() || a.abs() > COORD_HARD_LIM {
        return 0.0;
    }
    let r = a - (a / TAU).floor() * TAU;
    clamp_finite(r, 0.0, TAU, 0.0)
}

#[inline]
fn sanitize_params(params: &TerrainMicroParams) -> CleanParams {
    CleanParams {
        scale: clamp_finite(params.scale_m, 0.005, 50.0, 0.16),
        relief: clamp_finite(params.relief_m, 0.0005, 5.0, 0.02),
        angle: wrap_angle(params.wind_angle_rad),
        crack: clamp01_finite(params.crack_density),
        wet: clamp01_finite(params.wet),
        wear: clamp01_finite(params.wear),
        seed: (params.seed & 0x7fff_ffff) as i32,
    }
}

#[inline]
fn sanitize_coord(v: f32) -> Option<f32> {
    if !v.is_finite() {
        return None;
    }
    if v.abs() > COORD_WRAP_LIM {
        if v.abs() > COORD_HARD_LIM {
            return Some(0.0);
        }
        let q = (v / COORD_WRAP_PERIOD).floor();
        let r = (v - q * COORD_WRAP_PERIOD) - COORD_WRAP_HALF;
        Some(clamp_finite(r, -COORD_WRAP_HALF, COORD_WRAP_HALF, 0.0))
    } else {
        Some(v)
    }
}

#[inline]
fn vnoise2(x: f32, y: f32, salt: i32) -> f32 {
    if !x.is_finite() || !y.is_finite() {
        return 0.5;
    }
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let i0 = ix as i32;
    let j0 = iy as i32;
    let i1 = i0.wrapping_add(1);
    let j1 = j0.wrapping_add(1);
    let a0 = unit_f32(hash3(i0, j0, salt));
    let a1 = unit_f32(hash3(i1, j0, salt));
    let b0 = unit_f32(hash3(i0, j1, salt));
    let b1 = unit_f32(hash3(i1, j1, salt));
    let a = a0 + (a1 - a0) * ux;
    let b = b0 + (b1 - b0) * ux;
    a + (b - a) * uy
}

#[inline]
fn fbm2_3(x: f32, y: f32, salt: i32) -> f32 {
    let n0 = vnoise2(x, y, salt);
    let n1 = vnoise2(x * 2.03 + 11.3, y * 2.01 + 5.7, salt.wrapping_add(17));
    let n2 = vnoise2(x * 4.11 - 3.9, y * 4.07 + 19.1, salt.wrapping_add(37));
    0.57 * n0 + 0.29 * n1 + 0.14 * n2
}

#[inline]
fn fbm2_2(x: f32, y: f32, salt: i32) -> f32 {
    let n0 = vnoise2(x, y, salt);
    let n1 = vnoise2(x * 2.07 + 7.1, y * 2.03 - 4.3, salt.wrapping_add(23));
    0.66 * n0 + 0.34 * n1
}

/// Isotropic 2D gradient noise with quintic C2 fade (zero square lattice pillows).
#[inline]
fn gnoise2(x: f32, y: f32, salt: i32) -> f32 {
    if !x.is_finite() || !y.is_finite() {
        return 0.5;
    }
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * fx * (fx * (fx * 6.0 - 15.0) + 10.0);
    let uy = fy * fy * fy * (fy * (fy * 6.0 - 15.0) + 10.0);
    let i0 = ix as i32;
    let j0 = iy as i32;
    let i1 = i0.wrapping_add(1);
    let j1 = j0.wrapping_add(1);

    let gdot = |ci: i32, cj: i32, dx: f32, dy: f32| -> f32 {
        let ang = unit_f32(hash3(ci, cj, salt)) * TAU;
        ang.cos() * dx + ang.sin() * dy
    };

    let n00 = gdot(i0, j0, fx, fy);
    let n10 = gdot(i1, j0, fx - 1.0, fy);
    let n01 = gdot(i0, j1, fx, fy - 1.0);
    let n11 = gdot(i1, j1, fx - 1.0, fy - 1.0);
    let a = n00 + (n10 - n00) * ux;
    let b = n01 + (n11 - n01) * ux;
    ((a + (b - a) * uy) * 0.72 + 0.5).clamp(0.0, 1.0)
}

#[inline]
fn rfbm2_2(x: f32, y: f32, salt: i32) -> f32 {
    let n0 = gnoise2(x, y, salt);
    let nx = (ROT_C * x - ROT_S * y) * 2.07 + 7.1;
    let ny = (ROT_S * x + ROT_C * y) * 2.07 - 4.3;
    let n1 = gnoise2(nx, ny, salt.wrapping_add(23));
    0.66 * n0 + 0.34 * n1
}

#[inline]
fn rfbm2_3(x: f32, y: f32, salt: i32) -> f32 {
    let n0 = gnoise2(x, y, salt);
    let x1 = (ROT_C * x - ROT_S * y) * 2.03 + 11.3;
    let y1 = (ROT_S * x + ROT_C * y) * 2.03 + 5.7;
    let n1 = gnoise2(x1, y1, salt.wrapping_add(17));
    let x2 = (ROT_C * x1 - ROT_S * y1) * 2.07 - 3.9;
    let y2 = (ROT_S * x1 + ROT_C * y1) * 2.07 + 19.1;
    let n2 = gnoise2(x2, y2, salt.wrapping_add(37));
    0.55 * n0 + 0.30 * n1 + 0.15 * n2
}

/// Polynomial smooth minimum (exact `min` when `k <= 0.0`).
#[inline]
fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// Smooth circular cellular sparkle fleck (never square grid pixels at macro zoom).
#[inline]
fn round_sparkle(x: f32, y: f32, cell_m: f32, density_thresh: f32, salt: i32) -> f32 {
    let gx = x / cell_m;
    let gy = y / cell_m;
    let ix = gx.floor() as i32;
    let iy = gy.floor() as i32;
    let fx = gx - gx.floor();
    let fy = gy - gy.floor();
    let h = hash3(ix, iy, salt);
    let prob = unit_f32(h);
    if prob < density_thresh {
        return 0.0;
    }
    let r3 = three_f32(hash3(ix, iy, salt.wrapping_add(13)));
    let ox = 0.25 + 0.50 * r3[0] - fx;
    let oy = 0.25 + 0.50 * r3[1] - fy;
    let d = (ox * ox + oy * oy).sqrt();
    let rad = 0.10 + 0.12 * r3[2];
    let core = 1.0 - ss(0.0, rad, d);
    let strength = ss(density_thresh, 1.0, prob);
    core * core * strength
}

#[derive(Debug, Clone, Copy)]
struct VorHit {
    edge_dist: f32,
    edge_dist_soft: f32,
    cell_x: i32,
    cell_y: i32,
}

/// Perpendicular-bisector Voronoi edge distance with optional order-independent smooth rounding
/// across corner angle bisectors (eliminates pinched triangular junction wedges).
#[inline]
fn voronoi_edge(x: f32, y: f32, salt: i32, jitter: f32, smooth_k: f32, soft_k: f32) -> VorHit {
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let bx = ix as i32;
    let by = iy as i32;

    let mut mr_x = 0.0_f32;
    let mut mr_y = 0.0_f32;
    let mut mg_x = 0_i32;
    let mut mg_y = 0_i32;
    let mut md = 8.0_f32;

    for j in -1..=1_i32 {
        for i in -1..=1_i32 {
            let h = hash3(bx.wrapping_add(i), by.wrapping_add(j), salt);
            let r3 = three_f32(h);
            let ox = 0.5 + (r3[0] - 0.5) * jitter;
            let oy = 0.5 + (r3[1] - 0.5) * jitter;
            let rx = i as f32 + ox - fx;
            let ry = j as f32 + oy - fy;
            let d2 = rx * rx + ry * ry;
            if d2 < md {
                md = d2;
                mr_x = rx;
                mr_y = ry;
                mg_x = i;
                mg_y = j;
            }
        }
    }

    let mut d1 = 8.0_f32;
    let mut d2 = 8.0_f32;
    let mut d3 = 8.0_f32;
    for j in -1..=1_i32 {
        for i in -1..=1_i32 {
            if i == mg_x && j == mg_y {
                continue;
            }
            let h = hash3(bx.wrapping_add(i), by.wrapping_add(j), salt);
            let r3 = three_f32(h);
            let ox = 0.5 + (r3[0] - 0.5) * jitter;
            let oy = 0.5 + (r3[1] - 0.5) * jitter;
            let rx = i as f32 + ox - fx;
            let ry = j as f32 + oy - fy;
            let dx = rx - mr_x;
            let dy = ry - mr_y;
            let dl = (dx * dx + dy * dy).sqrt();
            if dl > 1.0e-5 {
                let mx = 0.5 * (mr_x + rx);
                let my = 0.5 * (mr_y + ry);
                let proj = (mx * dx + my * dy) / dl;
                if proj < d1 {
                    d3 = d2;
                    d2 = d1;
                    d1 = proj;
                } else if proj < d2 {
                    d3 = d2;
                    d2 = proj;
                } else if proj < d3 {
                    d3 = proj;
                }
            }
        }
    }

    let edge_d = smin(smin(d1, d2, smooth_k), d3, smooth_k).max(0.0);
    let edge_soft = smin(smin(d1, d2, soft_k), d3, soft_k).max(0.0);
    VorHit {
        edge_dist: edge_d,
        edge_dist_soft: edge_soft,
        cell_x: bx.wrapping_add(mg_x),
        cell_y: by.wrapping_add(mg_y),
    }
}

#[inline]
fn rot2(x: f32, y: f32, c: f32, s: f32) -> (f32, f32) {
    (c * x - s * y, s * x + c * y)
}

#[derive(Debug, Clone, Copy)]
struct FieldEval {
    h: f32,
    edge_sdf: f32,
    open: f32,
    albedo: [f32; 3],
    rough: f32,
    glint: f32,
    layer_id: u32,
}

/// Asymmetric wind-blown ripple profile: slow windward climb, crisp crest, steep lee slip face.
#[inline]
fn aeolian_profile(phase: f32) -> f32 {
    let f = phase - phase.floor();
    let c = 0.72_f32;
    let raw = if f < c {
        let t = f / c;
        let convex = t * t * (2.2 - 1.2 * t);
        0.38 * t + 0.62 * convex
    } else {
        let t = (f - c) / (1.0 - c);
        let smooth = 1.0 - t * t * (3.0 - 2.0 * t);
        0.58 * (1.0 - t) + 0.42 * smooth
    };
    let dist_c = (f - c).abs();
    let round = (1.0 - ss(0.0, 0.045, dist_c)) * 0.06;
    (raw - round).clamp(0.0, 1.0)
}

/// Evaluate `WindSand` height & metadata at `(x, y)` with precomputed band-limit weights.
#[inline]
fn eval_sand(
    x: f32,
    y: f32,
    pr: CleanParams,
    k_ripple: f32,
    k_pebble: f32,
    k_grain: f32,
    with_look: bool,
) -> FieldEval {
    let s_l = pr.scale;
    let rel = pr.relief;
    let (ca, sa) = (pr.angle.cos(), pr.angle.sin());
    let (u, v) = rot2(x, y, ca, sa);

    // Organic meandering crest warp + smooth bifurcation envelope along crest axis
    let warp_low = (fbm2_2(u * 0.45 / s_l, v * 0.20 / s_l, pr.seed.wrapping_add(11)) - 0.5) * 0.92;
    let bif_env = ss(0.54, 0.84, vnoise2(u * 0.21 / s_l, v * 0.13 / s_l, pr.seed.wrapping_add(29)));
    let phase_a = u / s_l + warp_low;
    let phase_b = phase_a + 0.50 * ss(-0.32, 0.32, (v / (s_l * 3.4)).sin());

    let ra = aeolian_profile(phase_a);
    let rb = aeolian_profile(phase_b);
    let ripple = ra + (rb - ra) * (bif_env * 0.45);
    let sub_rip = aeolian_profile(phase_a * 2.04 + 0.19) - 0.5;
    let mut h = (ripple - 0.45) * rel * k_ripple + sub_rip * rel * 0.055 * k_pebble;

    // Multi-scale wind-sorted quartz sand grain relief
    let grain_s = (s_l * 0.015).max(0.0012);
    let grain_n = fbm2_2(x / grain_s, y / grain_s, pr.seed.wrapping_add(101));
    let fine_n = vnoise2(x / (grain_s * 0.42), y / (grain_s * 0.42), pr.seed.wrapping_add(131));
    h += ((grain_n - 0.5) * 0.00065 + (fine_n - 0.5) * 0.00032) * k_grain;

    // Scattered coarse quartz/feldspar pebbles nested in ripple troughs
    let p_cell = s_l * 0.36;
    let px_c = x / p_cell;
    let py_c = y / p_cell;
    let ix = px_c.floor() as i32;
    let iy = py_c.floor() as i32;
    let mut peb_mask = 0.0_f32;
    let mut peb_col = [0.46_f32, 0.38, 0.28];
    let mut peb_r = 0.78_f32;
    let mut peb_h = 0.0_f32;
    let mut peb_ao = 0.0_f32;
    let mut peb_sdf = p_cell;

    if k_pebble > 0.02 {
        for j in -1..=1_i32 {
            for i in -1..=1_i32 {
                let cx = ix.wrapping_add(i);
                let cy = iy.wrapping_add(j);
                let occ = unit_f32(hash3(cx, cy, pr.seed.wrapping_add(211)));
                if occ > 0.18 {
                    continue;
                }
                let r3 = three_f32(hash3(cx, cy, pr.seed.wrapping_add(223)));
                let ox = (i as f32 + 0.22 + 0.56 * r3[0] - (px_c - px_c.floor())) * p_cell;
                let oy = (j as f32 + 0.22 + 0.56 * r3[1] - (py_c - py_c.floor())) * p_cell;
                let pa = r3[2] * TAU;
                let (lx, ly) = rot2(ox, oy, pa.cos(), pa.sin());
                let rad = p_cell * (0.085 + 0.090 * (occ / 0.18));
                let asp = 1.0 + 0.44 * unit_f32(hash3(cx, cy, pr.seed.wrapping_add(241)));
                let d = ((lx * lx) / (rad * rad * asp * asp) + (ly * ly) / (rad * rad)).sqrt();
                let sdf = (1.0 - d) * rad;
                if sdf < peb_sdf {
                    peb_sdf = sdf;
                }
                let ao_ring = (1.0 - ss(0.95, 1.75, d)) * k_pebble;
                if ao_ring > peb_ao {
                    peb_ao = ao_ring;
                }
                if d < 1.0 {
                    let dome = (1.0 - d * d).max(0.0).sqrt();
                    let sink = 0.55 + 0.45 * (1.0 - ss(0.26, 0.78, ripple));
                    let ph = dome * rad * 0.48 * sink * k_pebble;
                    if ph > peb_h {
                        peb_h = ph;
                        peb_mask = ss(0.0, 0.22, 1.0 - d) * k_pebble;
                        let sel = unit_f32(hash3(cx, cy, pr.seed.wrapping_add(257)));
                        peb_col = if sel < 0.42 {
                            [0.52, 0.44, 0.34] // warm quartz
                        } else if sel < 0.76 {
                            [0.34, 0.22, 0.14] // desert ironstone
                        } else {
                            [0.16, 0.14, 0.13] // dark basalt grit
                        };
                        peb_r = 0.74 + 0.18 * r3[2];
                    }
                }
            }
        }
    }
    h += peb_h;

    if !with_look {
        return FieldEval {
            h,
            edge_sdf: peb_sdf,
            open: 1.0,
            albedo: [0.0; 3],
            rough: 0.95,
            glint: 0.0,
            layer_id: 0,
        };
    }

    // Rich golden Sahara ochre: sunlit crest, amber windward, deep warm-umber lee trough
    let low_var = fbm2_2(u * 0.38 / s_l + 3.1, v * 0.30 / s_l - 1.7, pr.seed.wrapping_add(61));
    let c_trough = [0.24, 0.155, 0.088];
    let c_mid = [0.39, 0.265, 0.145];
    let c_crest = [0.51, 0.365, 0.215];
    let mut albedo = if ripple < 0.55 {
        lerp3(c_trough, c_mid, ripple / 0.55)
    } else {
        lerp3(c_mid, c_crest, (ripple - 0.55) / 0.45)
    };
    let tint = 0.88 + 0.24 * low_var;
    albedo = [albedo[0] * tint, albedo[1] * tint, albedo[2] * tint];
    // Natural fine grain speckling (warm quartz + dark magnetite grains)
    let speck = ss(0.68, 0.90, grain_n) * 0.14 * k_grain;
    let dark_speck = ss(0.78, 0.95, fine_n) * 0.18 * k_grain;
    albedo = lerp3(albedo, [0.58, 0.47, 0.32], speck);
    albedo = lerp3(albedo, [0.14, 0.10, 0.07], dark_speck);
    albedo = lerp3(albedo, peb_col, peb_mask);

    // Matte Poly Haven sand_01 target: 0.88 - 0.99 dry
    let dry_r = (0.92 + 0.068 * grain_n + 0.012 * (1.0 - ripple)).clamp(0.88, 0.99);
    let mut rough = dry_r + (peb_r - dry_r) * peb_mask;
    let wet = pr.wet;
    let wet_mul = 1.0 - 0.54 * wet;
    albedo = [albedo[0] * wet_mul, albedo[1] * wet_mul, albedo[2] * wet_mul];
    rough = (rough + (0.48 - rough) * (wet * 0.72)).clamp(0.28, 0.99);

    // Crisp circular px-attenuated quartz pinpoint sparkles (zero square pixels!)
    let sp0 = round_sparkle(x, y, grain_s * 1.4, 0.90, pr.seed.wrapping_add(313));
    let sp1 = round_sparkle(x + 0.011, y - 0.007, grain_s * 0.9, 0.93, pr.seed.wrapping_add(337));
    let glint = ((sp0 * 0.75 + sp1 * 0.55) * k_grain * (1.0 - 0.35 * wet) + peb_mask * 0.08 * k_pebble).clamp(0.0, 1.0);

    let open = (0.72 + 0.28 * ripple - 0.18 * peb_ao * (1.0 - peb_mask)).clamp(0.16, 1.0);
    let edge_sdf = ((ripple - 0.5).abs() * s_l * 0.25).min(peb_sdf);

    FieldEval {
        h,
        edge_sdf,
        open,
        albedo,
        rough,
        glint,
        layer_id: if peb_mask > 0.5 { 1 } else { 0 },
    }
}

/// Evaluate `FissuredBasalt`: flat volcanic shelves cut by deep narrow macro-fissures (kurtosis > 20).
#[inline]
fn eval_basalt(
    x: f32,
    y: f32,
    pr: CleanParams,
    k_macro: f32,
    k_sec: f32,
    k_fine: f32,
    k_micro: f32,
    with_look: bool,
) -> FieldEval {
    let s_l = pr.scale;
    let rel = pr.relief;
    let (ca, sa) = (pr.angle.cos(), pr.angle.sin());
    let (rx, ry) = rot2(x, y, ca, sa);

    // Organic fracture warp so volcanic joints read jagged & geological, not tiled polygons
    let wx = (rfbm2_3(rx * 1.45 / s_l, ry * 1.45 / s_l, pr.seed.wrapping_add(13)) - 0.5) * 0.34;
    let wy = (rfbm2_3(rx * 1.45 / s_l + 4.3, ry * 1.45 / s_l - 2.1, pr.seed.wrapping_add(29)) - 0.5) * 0.34;

    // Primary angular volcanic joint family (elongated basalt slabs; tiny smooth_k keeps joints crisp)
    let v1 = voronoi_edge(rx / s_l + wx, (ry / s_l) * 0.78 + wy, pr.seed.wrapping_add(47), 0.80, 0.012, 0.035);
    // Secondary oblique cross-joint family
    let (qx, qy) = rot2(rx, ry, 0.54, 0.84);
    let wx2 = (rfbm2_2(qx * 2.2 / s_l, qy * 2.2 / s_l, pr.seed.wrapping_add(67)) - 0.5) * 0.24;
    let wy2 = (rfbm2_2(qx * 2.2 / s_l + 7.9, qy * 2.2 / s_l + 1.3, pr.seed.wrapping_add(83)) - 0.5) * 0.24;
    let v2 = voronoi_edge(qx / (s_l * 0.64) + wx2, qy / (s_l * 0.64) + wy2, pr.seed.wrapping_add(97), 0.78, 0.010, 0.025);

    // Narrow deep macro-fissure walls vs flat rock shelves => high Pearson kurtosis (> 18, dark_rock = 30.86)
    let lip_n = rfbm2_2(rx * 5.2 / s_l, ry * 5.2 / s_l, pr.seed.wrapping_add(113));
    let hw1 = (0.015 + 0.006 * pr.crack) * (0.72 + 0.56 * lip_n);
    let f1 = 1.0 - ss(hw1 * 0.14, hw1, v1.edge_dist);
    let c1 = f1 * (0.55 + 0.45 * f1) * k_macro;

    // Continuous spatial gate for secondary fractures (no discontinuous half-sided cell steps)
    let sec_field = rfbm2_2(qx * 1.9 / s_l + 3.1, qy * 1.9 / s_l - 4.7, pr.seed.wrapping_add(127));
    let sec_gate = ss(0.46, 0.68, sec_field) * pr.crack * ss(hw1 * 1.4, hw1 * 4.5, v1.edge_dist);
    let hw2 = 0.010 + 0.003 * lip_n;
    let f2 = 1.0 - ss(hw2 * 0.16, hw2, v2.edge_dist);
    let c2 = f2 * f2 * 0.52 * sec_gate * k_sec;

    let crack = (c1 + c2 - c1 * c2).clamp(0.0, 1.0);

    // Subtle flat slab step per plate (kept very flat on shelves to preserve kurtosis > 15)
    let slab_step = (unit_f32(hash3(v1.cell_x, v1.cell_y, pr.seed.wrapping_add(149))) - 0.5) * 0.032 * rel * k_macro;
    let mut h = slab_step - crack * rel;

    // Crisp rotated crystalline mineral micro-grain (zero square vnoise pillows; low amplitude preserves kurtosis > 15)
    let g1 = rfbm2_3(x * 7.5 / s_l, y * 7.5 / s_l, pr.seed.wrapping_add(173));
    let g2 = rfbm2_3(x * 26.0 / s_l + 5.1, y * 26.0 / s_l - 3.7, pr.seed.wrapping_add(181));
    let g3 = rfbm2_3(x * 96.0 / s_l - 1.9, y * 96.0 / s_l + 4.3, pr.seed.wrapping_add(189));
    let (mx, my) = rot2(x, y, ROT_C, ROT_S);
    let g4 = gnoise2(mx * 260.0 / s_l + 2.7, my * 260.0 / s_l - 1.3, pr.seed.wrapping_add(193));
    let micro_h = ((g1 - 0.5) * 0.0012 + (g2 - 0.5) * 0.00050) * k_fine
        + ((g3 - 0.5) * 0.00028 + (g4 - 0.5) * 0.00018) * k_micro;
    h += micro_h * rel * (1.0 - crack);

    let edge_sdf = (v1.edge_dist - hw1) * s_l;
    if !with_look {
        return FieldEval {
            h,
            edge_sdf,
            open: 1.0,
            albedo: [0.0; 3],
            rough: 0.72,
            glint: 0.0,
            layer_id: 0,
        };
    }

    // Authentic dark volcanic basalt (`dark_rock`): crisp crystalline mottling, iron oxide & lichen crevices
    let slab_tint = unit_f32(hash3(v1.cell_x, v1.cell_y, pr.seed.wrapping_add(191)));
    let c_dark = [0.030, 0.032, 0.036];
    let c_mid = [0.072, 0.070, 0.068];
    let mut albedo = lerp3(c_dark, c_mid, 0.20 + 0.65 * slab_tint);
    albedo = lerp3(albedo, [0.105, 0.102, 0.098], ss(0.46, 0.80, g1) * 0.42);
    albedo = lerp3(albedo, [0.020, 0.022, 0.026], ss(0.50, 0.84, g2) * 0.48 * k_fine);
    albedo = lerp3(albedo, [0.112, 0.108, 0.104], ss(0.50, 0.80, g3) * 0.44 * k_micro);
    albedo = lerp3(albedo, [0.012, 0.013, 0.016], ss(0.58, 0.86, g4) * 0.52 * k_micro);

    // Subtle weathered warm-iron blotches on select slabs
    let rust = ss(0.60, 0.86, rfbm2_2(x * 3.8 / s_l - 2.3, y * 3.8 / s_l + 6.1, pr.seed.wrapping_add(211)));
    albedo = lerp3(albedo, [0.14, 0.095, 0.062], rust * 0.35);

    // Subtle dusty soil & pale olive-sage lichen tucked naturally inside fissure crevices
    let shoulder = (1.0 - ss(hw1 * 0.6, hw1 * 3.4, v1.edge_dist)) * k_macro;
    let dust_m = shoulder * ss(0.32, 0.78, rfbm2_2(x * 11.0 / s_l, y * 11.0 / s_l, pr.seed.wrapping_add(233)));
    let lichen_m = shoulder * ss(0.60, 0.84, rfbm2_2(x * 7.5 / s_l, y * 7.5 / s_l, pr.seed.wrapping_add(263)));
    albedo = lerp3(albedo, [0.15, 0.115, 0.078], dust_m * 0.55);
    albedo = lerp3(albedo, [0.19, 0.21, 0.15], lichen_m * 0.52);
    albedo = lerp3(albedo, [0.008, 0.008, 0.010], ss(0.15, 0.80, crack));

    let dry_r = (0.62 + 0.18 * g1 + 0.10 * g2 + 0.08 * (g3 - 0.5) * k_micro + 0.22 * crack + 0.12 * dust_m).clamp(0.45, 0.98);
    let wet = pr.wet;
    let wet_mul = 1.0 - 0.50 * wet * (0.55 + 0.45 * crack);
    albedo = [albedo[0] * wet_mul, albedo[1] * wet_mul, albedo[2] * wet_mul];
    let rough = (dry_r + (0.28 - dry_r) * (wet * 0.65)).clamp(0.18, 0.99);

    // Fine pinpoint crystalline mineral glints (2.2 mm cells, never giant blurry macro orbs)
    let sp = round_sparkle(x, y, 0.0022, 0.90, pr.seed.wrapping_add(281));
    let rim_lip = (1.0 - ss(hw1 * 0.7, hw1 * 1.6, v1.edge_dist)) * (1.0 - crack) * k_macro;
    let glint = (rim_lip * 0.08 + sp * 0.38 * k_micro * (1.0 - crack)).clamp(0.0, 1.0);
    let open = (1.0 - 0.94 * crack - 0.14 * dust_m).clamp(0.04, 1.0);

    FieldEval {
        h,
        edge_sdf,
        open,
        albedo,
        rough,
        glint,
        layer_id: if crack > 0.35 { 1 } else if lichen_m > 0.35 { 2 } else { 0 },
    }
}

/// Evaluate `CrackedPlaya`: multi-generation Voronoi mud desiccation plates with cupped edges.
#[inline]
fn eval_playa(
    x: f32,
    y: f32,
    pr: CleanParams,
    k_macro: f32,
    k_sec: f32,
    k_fine: f32,
    with_look: bool,
) -> FieldEval {
    let s_l = pr.scale;
    let rel = pr.relief;

    // Multi-octave rotated organic warp so dried clay plates fracture naturally (never ruler-straight)
    let wx = (rfbm2_3(x * 1.65 / s_l, y * 1.65 / s_l, pr.seed.wrapping_add(19)) - 0.5) * 0.34;
    let wy = (rfbm2_3(x * 1.65 / s_l - 3.7, y * 1.65 / s_l + 6.1, pr.seed.wrapping_add(37)) - 0.5) * 0.34;

    // Smooth-beveled Voronoi bisector distances eliminate pinched triangular triple-junction wedges
    let v1 = voronoi_edge(x / s_l + wx, y / s_l + wy, pr.seed.wrapping_add(53), 0.80, 0.045, 0.22);
    let v2 = voronoi_edge(x / (s_l * 0.44) + wx * 1.25, y / (s_l * 0.44) + wy * 1.25, pr.seed.wrapping_add(79), 0.78, 0.038, 0.14);

    // Primary deep desiccation fissures with organic ragged rim width & clean flat floor bevel
    let chip_n = rfbm2_2(x * 9.0 / s_l, y * 9.0 / s_l, pr.seed.wrapping_add(103));
    let hw1 = (0.042 + 0.020 * chip_n).max(0.036);
    let c1_raw = 1.0 - ss(hw1 * 0.24, hw1, v1.edge_dist);
    let c1 = c1_raw * (0.48 + 0.52 * c1_raw) * k_macro;

    // Secondary hairline desiccation cracks gated by a continuous field (no half-sided spike splits)
    let sec_field = rfbm2_2(x * 2.2 / s_l + 4.3, y * 2.2 / s_l - 2.7, pr.seed.wrapping_add(137));
    let sec_on = ss(0.72 - pr.crack * 0.46, 0.90 - pr.crack * 0.38, sec_field)
        * ss(hw1 * 1.25, hw1 * 3.1, v1.edge_dist);
    let hw2 = (0.016 + 0.008 * chip_n).max(0.014);
    let c2_raw = 1.0 - ss(hw2 * 0.25, hw2, v2.edge_dist);
    let c2 = c2_raw * c2_raw * 0.32 * sec_on * k_sec;

    // Probabilistic smooth union avoids sharp ridge cusps where secondary cracks meet primary cracks
    let crack = (c1 + c2 - c1 * c2).clamp(0.0, 1.0);

    // Cupped / curled mud plate profile using wide-smoothed distance (zero radial angle-bisector creases)
    let edge_u = 1.0 - (v1.edge_dist_soft / 0.32).clamp(0.0, 1.0);
    let curl = edge_u * edge_u * edge_u * 0.19 * rel * (1.0 - pr.wear * 0.40) * k_macro;
    let plate_tilt = (unit_f32(hash3(v1.cell_x, v1.cell_y, pr.seed.wrapping_add(163))) - 0.5) * 0.06 * rel * k_macro;
    let chip = ss(hw1 * 0.80, hw1 * 1.65, v1.edge_dist);

    let grain = rfbm2_3(x * 16.0 / s_l, y * 16.0 / s_l, pr.seed.wrapping_add(197));
    let micro_clay = rfbm2_2(x * 48.0 / s_l + 3.2, y * 48.0 / s_l - 1.9, pr.seed.wrapping_add(209));
    let mut h = (curl + plate_tilt) * chip - crack * rel;
    h += ((grain - 0.5) * 0.065 + (micro_clay - 0.5) * 0.032) * rel * k_fine;

    let edge_sdf = (v1.edge_dist - hw1) * s_l;
    if !with_look {
        return FieldEval {
            h,
            edge_sdf,
            open: 1.0,
            albedo: [0.0; 3],
            rough: 0.94,
            glint: 0.0,
            layer_id: 0,
        };
    }

    // Warm sun-baked desert alkaline playa clay (matte & earthy, never chalky plastic)
    let plate_var = unit_f32(hash3(v1.cell_x, v1.cell_y, pr.seed.wrapping_add(227)));
    let c_center = [0.28, 0.205, 0.140];
    let c_rim = [0.43, 0.335, 0.235];
    let c_fissure = [0.052, 0.035, 0.022];
    let c_sec = [0.13, 0.092, 0.060];

    let mut albedo = lerp3(c_center, c_rim, edge_u * edge_u * 0.88);
    let pv = 0.86 + 0.28 * plate_var;
    albedo = [albedo[0] * pv, albedo[1] * pv, albedo[2] * pv];
    albedo = lerp3(albedo, [0.36, 0.28, 0.195], ss(0.48, 0.86, grain) * 0.32 * k_fine);
    albedo = lerp3(albedo, [0.19, 0.14, 0.095], ss(0.56, 0.88, micro_clay) * 0.26 * k_fine);
    albedo = lerp3(albedo, c_sec, ss(0.025, 0.22, c2));
    albedo = lerp3(albedo, c_fissure, ss(0.08, 0.80, c1));

    let dry_r = (0.91 + 0.075 * grain - 0.02 * edge_u).clamp(0.84, 0.99);
    let wet_pool = (pr.wet * (0.28 + 0.72 * ss(0.06, 0.68, c1))).clamp(0.0, 1.0);
    let wet_mul = 1.0 - 0.56 * wet_pool;
    albedo = [albedo[0] * wet_mul, albedo[1] * wet_mul, albedo[2] * wet_mul];
    let rough = (dry_r + (0.34 - dry_r) * (wet_pool * 0.72)).clamp(0.28, 0.99);

    let sp = round_sparkle(x, y, 0.008, 0.94, pr.seed.wrapping_add(241));
    let glint = (sp * 0.20 * k_fine * (1.0 - c1) + wet_pool * 0.08).clamp(0.0, 1.0);
    let open = (1.0 - 0.92 * c1 - 0.62 * ss(0.025, 0.28, c2) - 0.06 * (1.0 - edge_u)).clamp(0.05, 1.0);

    FieldEval {
        h,
        edge_sdf,
        open,
        albedo,
        rough,
        glint,
        layer_id: if c1 > 0.35 { 1 } else if c2 > 0.2 { 2 } else { 0 },
    }
}

#[derive(Debug, Clone, Copy)]
struct PebbleLayerHit {
    h: f32,
    mask: f32,
    near_rim: f32,
    edge_sdf: f32,
    albedo: [f32; 3],
    rough: f32,
    glint: f32,
    id: u32,
}

#[inline]
fn pebble_layer(
    x: f32,
    y: f32,
    cell_m: f32,
    rel_m: f32,
    occ_thresh: f32,
    rad_min: f32,
    rad_max: f32,
    salt: i32,
    fade: f32,
    wear: f32,
) -> PebbleLayerHit {
    let mut best = PebbleLayerHit {
        h: 0.0,
        mask: 0.0,
        near_rim: 0.0,
        edge_sdf: cell_m,
        albedo: [0.0; 3],
        rough: 0.85,
        glint: 0.0,
        id: 0,
    };
    if fade <= 0.01 {
        return best;
    }

    let gx = x / cell_m;
    let gy = y / cell_m;
    let ix = gx.floor() as i32;
    let iy = gy.floor() as i32;
    let fx = gx - gx.floor();
    let fy = gy - gy.floor();

    for j in -1..=1_i32 {
        for i in -1..=1_i32 {
            let cx = ix.wrapping_add(i);
            let cy = iy.wrapping_add(j);
            let occ = unit_f32(hash3(cx, cy, salt));
            if occ > occ_thresh {
                continue;
            }
            let r3 = three_f32(hash3(cx, cy, salt.wrapping_add(17)));
            let ox = (i as f32 + 0.16 + 0.68 * r3[0] - fx) * cell_m;
            let oy = (j as f32 + 0.16 + 0.68 * r3[1] - fy) * cell_m;
            let ang = r3[2] * TAU;
            let (lx, ly) = rot2(ox, oy, ang.cos(), ang.sin());

            let sz = unit_f32(hash3(cx, cy, salt.wrapping_add(31)));
            let rad = cell_m * (rad_min + (rad_max - rad_min) * sz);
            let asp = 1.0 + 0.50 * unit_f32(hash3(cx, cy, salt.wrapping_add(47)));
            let qx = lx / (rad * asp);
            let qy = ly / rad;
            let d = (qx * qx + qy * qy).sqrt();

            let sdf = (1.0 - d) * rad;
            if sdf < best.edge_sdf {
                best.edge_sdf = sdf;
            }

            // Crisp wet capillary meniscus hugging the base of every pebble
            let rim = (1.0 - ss(0.96, 1.44, d)) * fade;
            if rim > best.near_rim {
                best.near_rim = rim;
            }

            if d < 1.0 {
                let dome = (1.0 - d * d).max(0.0).sqrt();
                let micro_bump = (fbm2_2(lx / (rad * 0.45), ly / (rad * 0.45), salt.wrapping_add(89)) - 0.5) * 0.05;
                let exp_h = (dome * (0.76 + 0.24 * sz) + micro_bump * dome) * rel_m * (1.0 - 0.18 * wear) * fade;
                if exp_h > best.h {
                    best.h = exp_h.max(0.0);
                    best.mask = ss(0.0, 0.09, 1.0 - d) * fade;
                    let pal = unit_f32(hash3(cx, cy, salt.wrapping_add(67)));
                    // Rich natural river-stone palette (authentic darker earthy hues)
                    let base = if pal < 0.18 {
                        [0.26, 0.19, 0.15] // warm granite
                    } else if pal < 0.36 {
                        [0.10, 0.12, 0.145] // slate grey-blue
                    } else if pal < 0.54 {
                        [0.34, 0.28, 0.21] // honey quartzite
                    } else if pal < 0.70 {
                        [0.23, 0.13, 0.08] // rust ironstone
                    } else if pal < 0.85 {
                        [0.058, 0.060, 0.066] // dark basalt pebble
                    } else {
                        [0.20, 0.18, 0.13] // olive sandstone
                    };
                    let band = 0.82 + 0.36 * fbm2_2(lx / (rad * 0.42), ly / (rad * 0.85), salt.wrapping_add(97));
                    let speck = vnoise2(lx / (rad * 0.14), ly / (rad * 0.14), salt.wrapping_add(113));
                    let c = lerp3(
                        [base[0] * band, base[1] * band, base[2] * band],
                        [base[0] * 1.45, base[1] * 1.42, base[2] * 1.38],
                        ss(0.72, 0.94, speck) * 0.38,
                    );
                    best.albedo = [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)];
                    best.rough = (0.40 + 0.32 * r3[2] + 0.12 * wear).clamp(0.26, 0.88);
                    best.glint = if (0.36..0.54).contains(&pal) { 0.22 * fade } else { 0.06 * fade };
                    best.id = (hash3(cx, cy, salt.wrapping_add(107)) & 255).wrapping_add(1);
                }
            }
        }
    }
    best
}

/// Evaluate `GravelAlluvium`: bimodal rounded pebbles nested in sand with wet capillary rims.
#[inline]
fn eval_gravel(
    x: f32,
    y: f32,
    pr: CleanParams,
    k_macro: f32,
    k_sec: f32,
    k_fine: f32,
    with_look: bool,
) -> FieldEval {
    let s_l = pr.scale;
    let rel = pr.relief;

    let big = pebble_layer(x, y, s_l, rel, 0.68, 0.24, 0.41, pr.seed.wrapping_add(17), k_macro, pr.wear);
    let mid_raw = pebble_layer(
        x,
        y,
        s_l * 0.41,
        rel * 0.44,
        0.64,
        0.22,
        0.38,
        pr.seed.wrapping_add(149),
        k_sec,
        pr.wear,
    );
    // Keep medium pebbles cleanly nestled in gaps between larger cobbles
    let gap_ok = 1.0 - ss(0.02, 0.35, big.mask);
    let mid_h = mid_raw.h * gap_ok;
    let mid_mask = mid_raw.mask * gap_ok;

    let sand_n = fbm2_3(x * 16.0 / s_l, y * 16.0 / s_l, pr.seed.wrapping_add(271));
    let sand_h = (sand_n - 0.5) * 0.075 * rel * k_fine;
    let peb_h = big.h.max(mid_h);
    let h = sand_h + peb_h;

    if !with_look {
        return FieldEval {
            h,
            edge_sdf: big.edge_sdf.min(mid_raw.edge_sdf),
            open: 1.0,
            albedo: [0.0; 3],
            rough: 0.78,
            glint: 0.0,
            layer_id: 0,
        };
    }

    let use_big = big.mask >= 0.02 && big.h >= mid_h;
    let peb_mask = if use_big { big.mask } else { mid_mask };
    let peb_col = if use_big { big.albedo } else { mid_raw.albedo };
    let peb_r = if use_big { big.rough } else { mid_raw.rough };
    let peb_g = if use_big { big.glint } else { mid_raw.glint };
    let peb_id = if use_big { big.id } else { mid_raw.id };

    // Strong wet capillary meniscus darkening around every pebble-sand contact seam
    let rim_contact = big.near_rim.max(mid_raw.near_rim * 0.80);
    let cap_wet = (pr.wet * (0.42 + 0.58 * rim_contact)).clamp(0.0, 1.0);

    let sand_dry = [0.30, 0.23, 0.155];
    let sand_tint = 0.82 + 0.36 * sand_n;
    let mut sand_col = [sand_dry[0] * sand_tint, sand_dry[1] * sand_tint, sand_dry[2] * sand_tint];
    let sand_wet_mul = 1.0 - 0.78 * cap_wet;
    sand_col = [sand_col[0] * sand_wet_mul, sand_col[1] * sand_wet_mul, sand_col[2] * sand_wet_mul];
    let sand_r = (0.93 + (0.20 - 0.93) * (cap_wet * 0.88)).clamp(0.16, 0.99);

    // Rising damp collar around the lower flank of each pebble
    let damp_collar = (1.0 - ss(0.0, rel * 0.50, peb_h)) * pr.wet;
    let peb_wet_mul = 1.0 - 0.58 * damp_collar;
    let peb_col_w = [peb_col[0] * peb_wet_mul, peb_col[1] * peb_wet_mul, peb_col[2] * peb_wet_mul];
    let peb_r_w = (peb_r + (0.14 - peb_r) * (damp_collar * 0.82)).clamp(0.12, 0.95);

    let albedo = lerp3(sand_col, peb_col_w, peb_mask);
    let rough = (sand_r + (peb_r_w - sand_r) * peb_mask).clamp(0.12, 0.99);

    let sand_sp = round_sparkle(x, y, s_l * 0.032, 0.90, pr.seed.wrapping_add(311));
    let glint = (sand_sp * 0.35 * k_fine * (1.0 - peb_mask) + peb_g * peb_mask + cap_wet * 0.18 * rim_contact * (1.0 - peb_mask)).clamp(0.0, 1.0);
    let open = (1.0 - 0.48 * rim_contact * (1.0 - peb_mask) - 0.22 * (1.0 - ss(0.0, rel * 0.26, peb_h)) * peb_mask).clamp(0.18, 1.0);

    FieldEval {
        h,
        edge_sdf: big.edge_sdf.min(mid_raw.edge_sdf),
        open,
        albedo,
        rough,
        glint,
        layer_id: if peb_mask > 0.5 { peb_id } else { 0 },
    }
}

#[inline]
fn eval_kind(
    kind: TerrainMicroKind,
    x: f32,
    y: f32,
    pr: CleanParams,
    k0: f32,
    k1: f32,
    k2: f32,
    k3: f32,
    with_look: bool,
) -> FieldEval {
    match kind {
        TerrainMicroKind::WindSand => eval_sand(x, y, pr, k0, k1, k2, with_look),
        TerrainMicroKind::FissuredBasalt => eval_basalt(x, y, pr, k0, k1, k2, k3, with_look),
        TerrainMicroKind::CrackedPlaya => eval_playa(x, y, pr, k0, k1, k2, with_look),
        TerrainMicroKind::GravelAlluvium => eval_gravel(x, y, pr, k0, k1, k2, with_look),
    }
}

/// Evaluate a resolution-invariant terrain micro-material at physical coordinate `p` (metres)
/// and pixel footprint `px` (metres).
pub fn look(
    kind: TerrainMicroKind,
    p: [f32; 2],
    px: f32,
    params: &TerrainMicroParams,
) -> HoloSample {
    let pr = sanitize_params(params);
    let (Some(x), Some(y)) = (sanitize_coord(p[0]), sanitize_coord(p[1])) else {
        return HoloSample {
            albedo: [0.28, 0.22, 0.16],
            normal: [0.0, 0.0, 1.0],
            rough: 0.92,
            metal: 0.0,
            height: 0.0,
            edge_sdf: 0.0,
            open: 0.9,
            glint: 0.0,
            layer_id: 0,
        };
    };

    let px_safe = clamp_finite(px, 1.0e-7, 1.0e3, 1.0e-3);
    let k0 = keep(pr.scale * 0.22, px_safe);
    let k1 = keep(pr.scale * 0.065, px_safe);
    let k2 = keep(pr.scale * 0.018, px_safe);
    let k3 = keep(pr.scale * 0.005, px_safe);

    let far_col = match kind {
        TerrainMicroKind::WindSand => {
            let wm = 1.0 - 0.54 * pr.wet;
            [0.39 * wm, 0.27 * wm, 0.15 * wm]
        }
        TerrainMicroKind::FissuredBasalt => {
            let wm = 1.0 - 0.48 * pr.wet;
            [0.055 * wm, 0.054 * wm, 0.056 * wm]
        }
        TerrainMicroKind::CrackedPlaya => {
            let wm = 1.0 - 0.50 * pr.wet;
            [0.31 * wm, 0.23 * wm, 0.16 * wm]
        }
        TerrainMicroKind::GravelAlluvium => {
            let wm = 1.0 - 0.56 * pr.wet;
            [0.24 * wm, 0.19 * wm, 0.14 * wm]
        }
    };
    let far_r = match kind {
        TerrainMicroKind::WindSand => (0.95 + (0.50 - 0.95) * (pr.wet * 0.72)).clamp(0.30, 0.99),
        TerrainMicroKind::FissuredBasalt => (0.76 + (0.34 - 0.76) * (pr.wet * 0.65)).clamp(0.24, 0.99),
        TerrainMicroKind::CrackedPlaya => (0.92 + (0.38 - 0.92) * (pr.wet * 0.70)).clamp(0.28, 0.99),
        TerrainMicroKind::GravelAlluvium => (0.78 + (0.24 - 0.78) * (pr.wet * 0.78)).clamp(0.18, 0.99),
    };

    if k0 < 0.005 {
        return HoloSample {
            albedo: [far_col[0].clamp(0.0, 1.0), far_col[1].clamp(0.0, 1.0), far_col[2].clamp(0.0, 1.0)],
            normal: [0.0, 0.0, 1.0],
            rough: far_r,
            metal: 0.0,
            height: 0.0,
            edge_sdf: 0.0,
            open: 0.88,
            glint: 0.0,
            layer_id: 0,
        };
    }

    let c = eval_kind(kind, x, y, pr, k0, k1, k2, k3, true);
    let eps = (px_safe * 0.35).clamp(pr.scale * 0.0012, pr.scale * 0.025);
    let hx0 = eval_kind(kind, x - eps, y, pr, k0, k1, k2, k3, false).h;
    let hx1 = eval_kind(kind, x + eps, y, pr, k0, k1, k2, k3, false).h;
    let hy0 = eval_kind(kind, x, y - eps, pr, k0, k1, k2, k3, false).h;
    let hy1 = eval_kind(kind, x, y + eps, pr, k0, k1, k2, k3, false).h;
    let dx = (hx1 - hx0) / (2.0 * eps);
    let dy = (hy1 - hy0) / (2.0 * eps);
    let n_raw = norm3([-dx, -dy, 1.0]);
    let normal = norm3(lerp3([0.0, 0.0, 1.0], n_raw, k0));

    let lost_var = (1.0 - k2) * 0.018 + (1.0 - k1) * 0.032 + (1.0 - k0) * 0.045;
    let eff_rough = (c.rough * c.rough + lost_var).clamp(0.04, 0.99 * 0.99).sqrt().clamp(0.12, 0.99);
    let albedo = lerp3(far_col, c.albedo, k0);
    let open = (0.88 + (c.open - 0.88) * k0).clamp(0.0, 1.0);

    HoloSample {
        albedo: [albedo[0].clamp(0.0, 1.0), albedo[1].clamp(0.0, 1.0), albedo[2].clamp(0.0, 1.0)],
        normal,
        rough: eff_rough,
        metal: 0.0,
        height: if c.h.is_finite() { c.h } else { 0.0 },
        edge_sdf: if c.edge_sdf.is_finite() { c.edge_sdf } else { 0.0 },
        open,
        glint: if c.glint.is_finite() { c.glint.clamp(0.0, 1.0) } else { 0.0 },
        layer_id: c.layer_id,
    }
}

/// Bake an `n × n` PBR [`Material`] patch covering `size_m` physical metres in parallel.
pub fn bake(
    kind: TerrainMicroKind,
    n: usize,
    size_m: f32,
    params: &TerrainMicroParams,
) -> Material {
    let n = n.max(1);
    let size_m = if size_m.is_finite() { size_m.max(1.0e-5) } else { 1.0e-5 };
    let px = size_m / n as f32;
    let mut albedo = vec![[0.0_f32; 3]; n * n];
    let mut height = vec![0.0_f32; n * n];
    let mut rough = vec![0.85_f32; n * n];

    if n < 16 {
        for y in 0..n {
            for x in 0..n {
                let p = [(x as f32 + 0.5) * px, (y as f32 + 0.5) * px];
                let s = look(kind, p, px, params);
                let idx = y * n + x;
                albedo[idx] = s.albedo;
                height[idx] = s.height;
                rough[idx] = s.rough;
            }
        }
    } else {
        let threads = std::thread::available_parallelism().map(|c| c.get()).unwrap_or(4);
        let per = n.div_ceil(threads).max(1);
        std::thread::scope(|sc| {
            for (ci, ((a_chunk, h_chunk), r_chunk)) in albedo
                .chunks_mut(per * n)
                .zip(height.chunks_mut(per * n))
                .zip(rough.chunks_mut(per * n))
                .enumerate()
            {
                sc.spawn(move || {
                    for (ri, ((a_row, h_row), r_row)) in a_chunk
                        .chunks_mut(n)
                        .zip(h_chunk.chunks_mut(n))
                        .zip(r_chunk.chunks_mut(n))
                        .enumerate()
                    {
                        let y = ci * per + ri;
                        let py = (y as f32 + 0.5) * px;
                        for x in 0..n {
                            let p = [(x as f32 + 0.5) * px, py];
                            let s = look(kind, p, px, params);
                            a_row[x] = s.albedo;
                            h_row[x] = s.height;
                            r_row[x] = s.rough;
                        }
                    }
                });
            }
        });
    }

    Material {
        n,
        size_m,
        albedo,
        height: Field { n, d: height },
        rough: Field { n, d: rough },
    }
}
