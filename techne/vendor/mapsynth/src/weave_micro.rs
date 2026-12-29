// SPDX-License-Identifier: MPL-2.0
//! Micro-CT-inspired multi-ply twisted yarn & Bedouin weave holographic material.
//!
//! Directly elevates the Bedouin navy/red/white diamond rug with analytical
//! over/under warp-weft interlacing, exact helical S/Z-twist multi-ply tube
//! projection (inspired by Cornell `ctcloth`), helical cuticle fiber grooves,
//! soft stray flyaway wool fuzz, abrash dye-lot drift, and strict physical `px`
//! band-limiting so detail glides from 0.40 m rug overview to 2.5 cm twisted
//! yarn macro without moire aliasing.
//!
//! Exact WGSL twin: [`WEAVE_MICRO_WGSL`] (`src/shaders/weave_micro.wgsl`).

use crate::field::Field;
use crate::holo::{HoloSample, hash3, keep, lerp3, norm3, ss, unit_f32};
use crate::material::Material;
use std::f32::consts::{PI, TAU};

/// Self-contained WGSL shader source (zero bindings, `wm_` prefixed exact twin).
pub const WEAVE_MICRO_WGSL: &str = include_str!("shaders/weave_micro.wgsl");

/// Woven textile pattern family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum WeavePattern {
    /// Authentic Bedouin stepped diamond rug (deep indigo, ivory, madder red, charcoal ticks).
    BedouinDiamond = 0,
    /// Chunky 2/2 broken-twill wool herringbone (oatmeal ivory vs slate charcoal).
    HerringboneWool = 1,
    /// Classic 3/1 warp-faced indigo denim twill over unbleached ecru weft.
    TwillDenim = 2,
    /// Weft-faced slit-tapestry kilim stripes in indigo, terracotta, saffron, sage, and ivory.
    KilimStripe = 3,
}

/// Physical parameters for [`look`] and [`bake`]. All lengths are in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaveParams {
    /// Centre-to-centre spacing between neighbouring yarns in metres (default `0.004`, 4 mm wool rug).
    pub yarn_pitch_m: f32,
    /// Number of helical plies twisted into each yarn (default `3`, clamped to `1..=6`).
    pub ply_count: u32,
    /// Helical twist turns per metre along each yarn axis (default `180.0`).
    pub twist_turns_per_m: f32,
    /// Surface abrasion/wear in `[0, 1]`.
    pub wear: f32,
    /// Moisture saturation in `[0, 1]` (darkens wool, trims grazing fuzz, lowers roughness).
    pub wet: f32,
    /// Stray microfiber fuzz/flyaway halo strength in `[0, 1]`.
    pub fuzz: f32,
    /// Deterministic seed controlling hand-spun wobble, slub, twist jitter, and abrash dye lots.
    pub seed: u32,
}

impl Default for WeaveParams {
    fn default() -> Self {
        Self {
            yarn_pitch_m: 0.004,
            ply_count: 3,
            twist_turns_per_m: 180.0,
            wear: 0.12,
            wet: 0.0,
            fuzz: 0.45,
            seed: 7,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct YarnHit {
    found: bool,
    z: f32,
    nx: f32,
    ny: f32,
    nz: f32,
    edge_sdf: f32,
    open: f32,
    glint: f32,
    albedo: [f32; 3],
    rough: f32,
    ply_id: u32,
}

#[inline]
fn clamp01_finite(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
}

#[inline]
fn vnoise1(x: f32, row: i32, salt: i32) -> f32 {
    if !x.is_finite() {
        return 0.5;
    }
    let xi = x.floor();
    let f = x - xi;
    let u = f * f * (3.0 - 2.0 * f);
    let i0 = xi as i32;
    let a = unit_f32(hash3(i0, row, salt));
    let b = unit_f32(hash3(i0.wrapping_add(1), row, salt));
    a + (b - a) * u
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

/// Warp-over-weft interlacing: `+1.0` = warp over weft, `-1.0` = weft over warp.
#[inline]
fn over(pattern: WeavePattern, i: i32, j: i32) -> f32 {
    match pattern {
        WeavePattern::BedouinDiamond => {
            if i.wrapping_add(j).rem_euclid(2) == 0 { 1.0 } else { -1.0 }
        }
        WeavePattern::HerringboneWool => {
            let col = i.rem_euclid(16);
            let dir = if col < 8 { col } else { 15 - col };
            if dir.wrapping_add(j).rem_euclid(4) < 2 { 1.0 } else { -1.0 }
        }
        WeavePattern::TwillDenim => {
            if i.wrapping_add(j).rem_euclid(4) < 3 { 1.0 } else { -1.0 }
        }
        WeavePattern::KilimStripe => {
            if i.wrapping_add(j).rem_euclid(2) == 0 { 1.0 } else { -1.0 }
        }
    }
}

/// Authentic Bedouin navy/ivory/madder-red/charcoal stepped diamond dye zone.
///
/// Zone ids: `0` = deep indigo navy, `1` = undyed ivory, `2` = madder red, `3` = charcoal tick.
#[inline]
pub fn bedouin_zone(i: i32, j: i32) -> u32 {
    const W: i32 = 48;
    const H: i32 = 56;
    let u = i.rem_euclid(W);
    let v = j.rem_euclid(H);
    let dx = (u - W / 2).abs();
    let dy = (v - H / 2).abs();

    // Outer framing border bands running along weft
    if dy >= 27 {
        return if i.rem_euclid(4) < 2 { 1 } else { 0 };
    }
    if dy == 25 || dy == 26 {
        if dy == 26 && i.rem_euclid(6) == 0 {
            return 3;
        }
        return 2;
    }
    if dy == 24 {
        return if i.rem_euclid(8) != 0 { 1 } else { 3 };
    }

    // Secondary interlocking half-diamond at tile corners
    let cdx = u.min(W - u);
    let cdy = (dy - 24).abs();
    let cdm = cdx + cdy;
    if cdm <= 2 {
        return 2;
    }
    if cdm == 3 || cdm == 4 {
        return 1;
    }
    if cdm == 5 {
        return 2;
    }
    if cdm == 6 && (cdx + cdy).rem_euclid(2) == 0 {
        return 3;
    }

    // Primary nested stepped diamond medallion
    let dm = dx + dy;
    if dm == 0 {
        return 1;
    }
    if dm <= 2 {
        return 2;
    }
    if dm <= 4 {
        return 1;
    }
    // Inner ivory cross arms inside the indigo heart
    if (dx == 0 && dy <= 7) || (dy == 0 && dx <= 7) {
        return if dx == 5 || dy == 5 { 3 } else { 1 };
    }
    if dm == 8 {
        return if dx == 4 && dy == 4 { 1 } else { 2 };
    }
    if dm == 9 {
        return 2;
    }
    if dm == 10 || dm == 11 {
        return if dx.rem_euclid(2) == 0 && dm == 11 { 3 } else { 0 };
    }
    // Bold signature stepped ivory diamond band with charcoal edge ticks
    if (12..=15).contains(&dm) {
        if (dm == 13 || dm == 14) && (dx - dy).rem_euclid(6) == 0 {
            return 3;
        }
        return 1;
    }
    // Madder-red outer rim hugging the ivory diamond
    if dm == 16 || dm == 17 {
        return 2;
    }
    // Small outer ivory accent pips along diagonal steps
    if dm == 18 && dx.rem_euclid(4) == 1 {
        return 1;
    }
    if dm >= 21 && (dx == 16 || dy == 16) && (dx + dy).rem_euclid(3) == 0 {
        return 1;
    }
    0
}

#[inline]
fn bedouin_rgb(zone: u32) -> [f32; 3] {
    match zone {
        0 => [0.012, 0.023, 0.072], // Deep natural indigo navy
        1 => [0.64, 0.56, 0.43],    // Warm undyed sheep-wool ivory
        2 => [0.32, 0.021, 0.016],  // Rich madder-root brick crimson
        _ => [0.018, 0.016, 0.020], // Deep charcoal wool accent ticks
    }
}

#[inline]
fn kilim_rgb(i: i32, j: i32) -> [f32; 3] {
    let row = j.rem_euclid(48);
    let saw = (i.rem_euclid(12) - 6).abs();
    if !(4..44).contains(&row) {
        [0.028, 0.042, 0.082] // Deep indigo framing band
    } else if row < 10 {
        let cut = row - 4;
        if cut >= saw { [0.42, 0.11, 0.052] } else { [0.64, 0.56, 0.44] }
    } else if row < 14 {
        [0.56, 0.34, 0.075] // Saffron ochre
    } else if row < 16 || row == 32 || row == 33 {
        if i.rem_euclid(4) < 2 { [0.66, 0.59, 0.48] } else { [0.032, 0.029, 0.030] }
    } else if row < 24 {
        let cut = (row - 20).abs();
        if cut == saw / 2 { [0.16, 0.21, 0.11] } else { [0.34, 0.048, 0.035] }
    } else if row < 32 {
        let cut = row - 24;
        if (7..=9).contains(&(cut + saw)) { [0.66, 0.59, 0.48] } else { [0.028, 0.042, 0.082] }
    } else if i.wrapping_add(row).rem_euclid(6) < 2 {
        [0.56, 0.34, 0.075]
    } else {
        [0.40, 0.10, 0.048]
    }
}

fn thread_color(pattern: WeavePattern, is_warp: bool, i: i32, j: i32, seed: u32) -> [f32; 3] {
    let s = seed as i32;
    match pattern {
        WeavePattern::BedouinDiamond => {
            let z_self = bedouin_zone(i, j);
            let mut base = bedouin_rgb(z_self);
            if is_warp {
                // Keep warps pure (no pastel pink/sky bleed between adjacent dyes), slightly deeper
                let mul = if z_self == 1 { 0.94 } else { 0.86 };
                base = [base[0] * mul, base[1] * mul, base[2] * mul];
            }
            // Natural abrash dye-lot drift along weft bands
            let lot = vnoise1(j as f32 * 0.21, 13, s.wrapping_add(97)) - 0.5;
            let streak = vnoise1(i as f32 * 0.08 + j as f32 * 0.17, 29, s.wrapping_add(131)) - 0.5;
            let abrash = 1.0 + lot * 0.22 + streak * 0.11;
            [
                (base[0] * (abrash + lot * 0.05)).clamp(0.005, 0.95),
                (base[1] * (abrash - lot * 0.02)).clamp(0.005, 0.95),
                (base[2] * (abrash - lot * 0.04)).clamp(0.005, 0.95),
            ]
        }
        WeavePattern::HerringboneWool => {
            let idx = if is_warp { i } else { j };
            let tag = if is_warp { 0 } else { 1 };
            let h_var = (unit_f32(hash3(idx, tag, s.wrapping_add(31))) - 0.5) * 0.10;
            if is_warp {
                let m = 1.0 + h_var;
                [0.56 * m, 0.50 * m, 0.41 * m]
            } else {
                let m = 1.0 + h_var * 1.4;
                [0.11 * m, 0.115 * m, 0.125 * m]
            }
        }
        WeavePattern::TwillDenim => {
            let idx = if is_warp { i } else { j };
            let tag = if is_warp { 2 } else { 3 };
            let h_var = (unit_f32(hash3(idx, tag, s.wrapping_add(47))) - 0.5) * 0.14;
            if is_warp {
                let m = 1.0 + h_var;
                [0.032 * m, 0.068 * m, 0.155 * m]
            } else {
                let m = 1.0 + h_var * 0.4;
                [0.68 * m, 0.65 * m, 0.57 * m]
            }
        }
        WeavePattern::KilimStripe => {
            let mut base = kilim_rgb(i, j);
            let lot = vnoise1(j as f32 * 0.28, 7, s.wrapping_add(19)) - 0.5;
            let m = 1.0 + lot * 0.18;
            base = [
                (base[0] * m).clamp(0.01, 0.95),
                (base[1] * m).clamp(0.01, 0.95),
                (base[2] * m).clamp(0.01, 0.95),
            ];
            if is_warp {
                base = lerp3(base, [0.45, 0.39, 0.31], 0.32);
            }
            base
        }
    }
}

fn motif_avg(pattern: WeavePattern, p: [f32; 2], pitch: f32, seed: u32) -> [f32; 3] {
    let i = (p[0] / pitch + 0.5).floor() as i32;
    let j = (p[1] / pitch + 0.5).floor() as i32;
    let c0 = thread_color(pattern, false, i, j, seed);
    let c1 = thread_color(pattern, true, i, j, seed);
    let c2 = thread_color(pattern, false, i.wrapping_add(1), j, seed);
    let c3 = thread_color(pattern, false, i, j.wrapping_add(1), seed);
    let w_warp = match pattern {
        WeavePattern::TwillDenim => 0.72,
        WeavePattern::KilimStripe => 0.16,
        WeavePattern::BedouinDiamond => 0.42,
        WeavePattern::HerringboneWool => 0.50,
    };
    let avg_weft = [
        (c0[0] + c2[0] + c3[0]) / 3.0,
        (c0[1] + c2[1] + c3[1]) / 3.0,
        (c0[2] + c2[2] + c3[2]) / 3.0,
    ];
    lerp3(avg_weft, c1, w_warp)
}

#[inline]
fn crimp(pattern: WeavePattern, is_warp: bool, idx: i32, s_idx: f32) -> f32 {
    if !s_idx.is_finite() {
        return 0.0;
    }
    let k0 = s_idx.floor() as i32;
    let k1 = k0.wrapping_add(1);
    let f = s_idx - k0 as f32;
    let (o0, o1) = if is_warp {
        (over(pattern, idx, k0), over(pattern, idx, k1))
    } else {
        (over(pattern, k0, idx), over(pattern, k1, idx))
    };
    let sign_w = if is_warp { 1.0 } else { -1.0 };
    let h0 = o0 * sign_w;
    let h1 = o1 * sign_w;
    let blend = 0.5 - 0.5 * (PI * f).cos();
    h0 + (h1 - h0) * blend
}

#[allow(clippy::too_many_arguments)]
fn eval_yarn(
    pattern: WeavePattern,
    is_warp: bool,
    idx: i32,
    p: [f32; 2],
    pitch_x: f32,
    pitch_y: f32,
    pitch: f32,
    params: &WeaveParams,
    k_ply: f32,
    k_fiber: f32,
    k_fuzz: f32,
) -> YarnHit {
    let miss = YarnHit {
        found: false,
        z: -1e9,
        nx: 0.0,
        ny: 0.0,
        nz: 1.0,
        edge_sdf: -pitch,
        open: 0.0,
        glint: 0.0,
        albedo: [0.0; 3],
        rough: 0.85,
        ply_id: 0,
    };

    let s_seed = params.seed as i32;
    let (cross_pitch, along_pitch, u_pos, s_pos) = if is_warp {
        (pitch_x, pitch_y, p[0], p[1])
    } else {
        (pitch_y, pitch_x, p[1], p[0])
    };
    let s_idx = s_pos / along_pitch;
    if !s_idx.is_finite() {
        return miss;
    }
    let cross_idx = (s_idx + 0.5).floor() as i32;

    // Hand-spun organic centerline wobble & slub thickness jitter
    let wob_amp = if pattern == WeavePattern::TwillDenim { 0.032 } else { 0.048 } * cross_pitch;
    let wob_salt = if is_warp { 173 } else { 211 };
    let slub_salt = if is_warp { 251 } else { 307 };
    let wob = (vnoise1(s_idx * 0.42, idx, s_seed.wrapping_add(wob_salt)) - 0.5) * 2.0 * wob_amp;
    let slub = 1.0 + (vnoise1(s_idx * 0.31, idx, s_seed.wrapping_add(slub_salt)) - 0.5) * 0.24;

    let c_val = crimp(pattern, is_warp, idx, s_idx);
    let compress = ss(0.2, -1.0, c_val); // 1.0 where flattened underneath crossing yarn

    let (mut rx_base, mut rz_base, mut crimp_amp) = (0.455_f32, 0.31_f32, 0.30_f32);
    match pattern {
        WeavePattern::BedouinDiamond => {
            rx_base = if is_warp { 0.445 } else { 0.475 };
            rz_base = if is_warp { 0.29 } else { 0.32 };
            crimp_amp = if is_warp { 0.27 } else { 0.31 };
        }
        WeavePattern::TwillDenim => {
            rx_base = if is_warp { 0.48 } else { 0.42 };
            crimp_amp = if is_warp { 0.30 } else { 0.26 };
        }
        WeavePattern::KilimStripe => {
            rx_base = if is_warp { 0.36 } else { 0.485 };
            rz_base = if is_warp { 0.22 } else { 0.34 };
            crimp_amp = if is_warp { 0.14 } else { 0.34 };
        }
        WeavePattern::HerringboneWool => {}
    }

    let rx = cross_pitch * rx_base * slub * (1.0 + 0.07 * compress);
    let rz = pitch * rz_base * slub * (1.0 - 0.14 * compress);

    let center_u = idx as f32 * cross_pitch + wob;
    let du = u_pos - center_u;
    let fuzz_clamped = params.fuzz.clamp(0.0, 1.0);
    let wear_clamped = params.wear.clamp(0.0, 1.0);
    let wet_clamped = params.wet.clamp(0.0, 1.0);

    let fuzz_margin = rx * (1.0 + 0.28 * fuzz_clamped * k_fuzz);
    if !du.is_finite() || du.abs() >= fuzz_margin {
        return miss;
    }

    let u_raw = du / rx;
    // Soft flyaway wool fibers right outside the crisp yarn silhouette
    if u_raw.abs() >= 1.0 {
        let f_dist = (u_raw.abs() - 1.0) / (0.28 * fuzz_clamped * k_fuzz).max(1e-4);
        let s1 = if is_warp { 389 } else { 419 };
        let s2 = if is_warp { 467 } else { 503 };
        let strand_n = vnoise1(s_idx * 4.8 + u_raw.abs() * 2.4, idx, s_seed.wrapping_add(s1));
        let strand_n2 = vnoise1(s_idx * 10.5 - u_raw * 3.8, idx, s_seed.wrapping_add(s2));
        let f_hit = (1.0 - f_dist).max(0.0).powf(0.85)
            * ss(0.42, 0.84, 0.6 * strand_n + 0.4 * strand_n2)
            * fuzz_clamped
            * k_fuzz;
        if f_hit <= 0.04 {
            return miss;
        }
        let (ti, tj) = if is_warp { (idx, cross_idx) } else { (cross_idx, idx) };
        let f_col = thread_color(pattern, is_warp, ti, tj, params.seed);
        // Backlit fuzzy wool halo tinted by the yarn dye (no chalky gray fringe)
        let f_lift = [
            (f_col[0] * 1.32 + 0.014).min(0.95),
            (f_col[1] * 1.30 + 0.012).min(0.95),
            (f_col[2] * 1.28 + 0.012).min(0.95),
        ];
        let side = if u_raw >= 0.0 { 1.0 } else { -1.0 };
        let n_fuzz = if is_warp {
            norm3([side * 0.42, 0.0, 1.0])
        } else {
            norm3([0.0, side * 0.42, 1.0])
        };
        let z_base = c_val * pitch * crimp_amp + rz * 0.14;
        return YarnHit {
            found: true,
            z: z_base,
            nx: n_fuzz[0],
            ny: n_fuzz[1],
            nz: n_fuzz[2],
            edge_sdf: -(du.abs() - rx),
            open: 0.44 + 0.18 * (1.0 - f_dist).max(0.0),
            glint: (0.72 * f_hit * (1.0 - 0.5 * wet_clamped)).clamp(0.0, 1.0),
            albedo: lerp3(f_col, f_lift, 0.55),
            rough: 0.88,
            ply_id: 0,
        };
    }

    let u = u_raw.clamp(-1.0, 1.0);
    let edge_sdf = rx - du.abs();

    let cyl_z = (1.0 - u * u).max(0.0).sqrt();
    let cyl_du = -u / cyl_z.max(0.12);

    // Exact multi-ply helical tube projection (Cornell ctcloth inspired)
    let n_plies = params.ply_count.clamp(1, 6);
    let twist_sign = if is_warp { 1.0 } else { -1.0 };
    let t_tag = if is_warp { 17 } else { 19 };
    let p_tag = if is_warp { 23 } else { 37 };
    let t_jitter = 0.88 + 0.24 * unit_f32(hash3(idx, t_tag, s_seed.wrapping_add(61)));
    let phase0 = unit_f32(hash3(idx, p_tag, s_seed.wrapping_add(83))) * TAU;
    let omega = twist_sign * params.twist_turns_per_m * t_jitter * TAU;
    let theta = s_pos * omega + phase0;

    let mut w_ply = cyl_z;
    let mut dw_du = cyl_du;
    let mut dw_ds = 0.0_f32;
    let mut win_ply = 0_u32;
    let mut ply_local_u = u;
    let mut ply_seam_dist = 1.0_f32;

    if n_plies >= 2 {
        let sin_pi_n = (PI / n_plies as f32).sin();
        let r_ply = sin_pi_n / (1.0 + sin_pi_n);
        let r_orb = 1.0 - r_ply;
        let mut best_w = -2.0_f32;
        let mut second_w = -2.0_f32;
        let mut best_du = 0.0_f32;
        let mut best_ds = 0.0_f32;
        let mut best_lu = 0.0_f32;
        let mut best_k = 0_u32;

        for k in 0..n_plies {
            let ang = theta + k as f32 * TAU / n_plies as f32;
            let (sa, ca) = ang.sin_cos();
            let uk = r_orb * sa;
            let wk = r_orb * ca;
            let diff = u - uk;
            if diff.abs() < r_ply {
                let rad_z = (r_ply * r_ply - diff * diff).max(0.0).sqrt();
                let ws = wk + rad_z;
                if ws > best_w {
                    second_w = best_w;
                    best_w = ws;
                    best_k = k;
                    best_lu = diff / r_ply;
                    let safe_z = rad_z.max(0.08 * r_ply);
                    best_du = -diff / safe_z;
                    let d_ang = -r_orb * sa + (diff * r_orb * ca) / safe_z;
                    best_ds = d_ang * omega * rx;
                } else if ws > second_w {
                    second_w = ws;
                }
            }
        }

        if best_w > -1.5 {
            let ply_norm_w = (best_w + 0.15).max(0.0) / 1.15;
            w_ply = cyl_z + (ply_norm_w - cyl_z) * k_ply;
            dw_du = cyl_du + (best_du - cyl_du) * k_ply;
            dw_ds = best_ds * k_ply;
            win_ply = best_k;
            ply_local_u = best_lu;
            let margin = 1.0 - best_lu.abs();
            let diff_h = if second_w > -1.5 {
                ((best_w - second_w) / (0.35 * r_ply)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            ply_seam_dist = margin.min(diff_h);
        } else {
            // Outside the scalloped 3-ply silhouette: fade smoothly to miss at macro zoom
            if k_ply > 0.35 {
                return miss;
            }
            w_ply = cyl_z * (1.0 - k_ply);
            ply_seam_dist = 0.0;
        }
    }

    // Micro-CT tonal wool cuticle grooves (dark recessed crevices + rounded dye-rich filaments)
    let fiber_freq = if pattern == WeavePattern::TwillDenim { 18.0 } else { 24.0 };
    let helix_s = twist_sign * s_pos * params.twist_turns_per_m;
    let fiber_jit = vnoise2(
        ply_local_u * 8.5 + win_ply as f32 * 3.1,
        s_idx * 4.2 + win_ply as f32 * 1.3,
        s_seed.wrapping_add(613),
    );
    let fiber_drift = vnoise2(
        ply_local_u * 15.0 - win_ply as f32 * 2.7,
        s_idx * 9.5 + ply_local_u * 2.0,
        s_seed.wrapping_add(739),
    ) - 0.5;
    let fiber_phase = (ply_local_u * fiber_freq + helix_s * 2.10) * PI + (fiber_jit - 0.5) * 2.2;
    let fiber_phase2 = fiber_phase * 2.15 - win_ply as f32 * 1.7 + fiber_drift * 3.6;
    let fiber_w1 = fiber_phase.sin();
    let fiber_w2 = fiber_phase2.cos();
    let scale_wave = ((s_idx * 34.0 + ply_local_u * 5.0 + fiber_jit * 6.0) * PI).sin();
    let fiber_raw = 0.68 * fiber_w1 + 0.24 * fiber_w2 + 0.08 * scale_wave;
    // Asymmetric rounded wool filament profile: broad dye-rich crown, soft recessed dark crevice
    let fiber_crown = ss(-0.88, 0.52, fiber_raw);
    let fiber_h = (0.044 * fiber_w1 + 0.018 * fiber_w2 + 0.005 * scale_wave) * k_fiber;
    let fiber_df = ((0.044 * fiber_freq * PI * fiber_phase.cos())
        - (0.018 * fiber_freq * 2.15 * PI * fiber_phase2.sin()))
        * k_fiber
        * 0.22;

    // Crossing crimp derivative along yarn axis
    let ds_eps = 0.025_f32;
    let dcrimp = (crimp(pattern, is_warp, idx, s_idx + ds_eps)
        - crimp(pattern, is_warp, idx, s_idx - ds_eps))
        / (2.0 * ds_eps * along_pitch);

    let z_total = c_val * pitch * crimp_amp + rz * (w_ply + fiber_h);

    let dz_du = (rz / rx) * (dw_du + fiber_df);
    let dz_ds = pitch * crimp_amp * dcrimp + (rz / rx) * dw_ds;
    let scale_n = 1.0 - 0.30 * wear_clamped;
    let n_u = -dz_du * scale_n;
    let n_s = -dz_ds * scale_n;
    let n_world = if is_warp {
        norm3([n_u, n_s, 1.0])
    } else {
        norm3([n_s, n_u, 1.0])
    };

    let (ti, tj) = if is_warp { (idx, cross_idx) } else { (cross_idx, idx) };
    let mut col = thread_color(pattern, is_warp, ti, tj, params.seed);

    // Tonal per-ply dye variance & soft wool cuticle shading (dark crevice, no chalky streaks)
    let ply_tag = (win_ply as i32).wrapping_mul(13).wrapping_add(if is_warp { 3 } else { 5 });
    let ply_hash = unit_f32(hash3(idx, ply_tag, s_seed.wrapping_add(907)));
    let crevice_tone = 1.0 - (1.0 - fiber_crown) * 0.24 * k_fiber;
    let strand_tone = 1.0 + 0.14 * fiber_drift * k_fiber;
    let pm = (0.90 + 0.20 * ply_hash) * crevice_tone * strand_tone;
    col = [col[0] * pm, col[1] * pm, col[2] * pm];

    // Subtle tonal heathering along individual wool fibers (tinted strictly by the yarn dye)
    if pattern == WeavePattern::BedouinDiamond {
        let heather_salt = s_seed.wrapping_add(
            (win_ply as i32).wrapping_mul(31).wrapping_add(idx.wrapping_mul(7)),
        );
        let heather_n = vnoise2(
            ply_local_u * 16.0 + win_ply as f32 * 5.3,
            s_idx * 3.6 + ply_local_u * 1.2,
            heather_salt,
        );
        let h_str = ss(0.76, 0.96, heather_n) * k_fiber;
        if h_str > 0.001 {
            let lift = [
                (col[0] * 1.28 + 0.006).min(0.95),
                (col[1] * 1.26 + 0.005).min(0.95),
                (col[2] * 1.24 + 0.005).min(0.95),
            ];
            col = lerp3(col, lift, 0.35 * h_str);
        }
    }

    // Abrasion wear fades exposed crowns gently
    let crown_exp = ss(0.25, 0.95, c_val * 0.5 + 0.5) * ss(0.45, 0.95, cyl_z);
    let wear_f = wear_clamped * crown_exp;
    col = lerp3(col, [0.46, 0.42, 0.36], wear_f * 0.22);

    // Valley AO: deep under-crossing shadow + soft inter-ply groove + dark wool cuticle crevices
    let dive_ao = ss(-1.15, 0.85, c_val);
    let edge_ao = ss(0.0, 0.58, cyl_z);
    let ply_ao = 1.0 + (0.34 + 0.66 * ss(0.0, 0.54, ply_seam_dist) - 1.0) * k_ply;
    let fib_ao = 1.0 - (1.0 - fiber_crown) * 0.28 * k_fiber;
    let open = ((0.26 + 0.74 * dive_ao) * (0.34 + 0.66 * edge_ao) * ply_ao * fib_ao).clamp(0.06, 1.0);

    // Gentle dye-tinted wool cuticle sheen + soft grazing fuzzy halo (repurposed glint channel)
    let rim = (1.0 - cyl_z).powf(0.85) * (0.50 + 0.50 * fiber_crown);
    let micro_sheen = (0.35 + 0.65 * fiber_crown) * k_fiber * 0.28;
    let sheen_base = if pattern == WeavePattern::BedouinDiamond { 0.72 } else { 0.54 };
    let glint = ((rim * 0.60 + micro_sheen + 0.28 * fuzz_clamped) * sheen_base * (1.0 - 0.5 * wet_clamped))
        .clamp(0.0, 1.0);

    let r_base = match pattern {
        WeavePattern::BedouinDiamond => 0.84,
        WeavePattern::HerringboneWool => 0.86,
        WeavePattern::TwillDenim => 0.77,
        WeavePattern::KilimStripe => 0.81,
    };
    let rough = (r_base - 0.11 * (fiber_crown - 0.5) * k_fiber - 0.04 * wear_f).clamp(0.25, 0.98);

    let ply_id = ((idx.rem_euclid(1024) as u32 & 1023) << 3)
        | (if is_warp { 1_u32 } else { 0_u32 } << 2)
        | (win_ply & 3);

    YarnHit {
        found: true,
        z: z_total,
        nx: n_world[0],
        ny: n_world[1],
        nz: n_world[2],
        edge_sdf,
        open,
        glint,
        albedo: col,
        rough,
        ply_id,
    }
}

/// Evaluate the multi-ply weave at physical position `p` (metres) and pixel footprint `px` (metres).
pub fn look(pattern: WeavePattern, p: [f32; 2], px: f32, params: &WeaveParams) -> HoloSample {
    let p = [
        if p[0].is_finite() { p[0] } else { 0.0 },
        if p[1].is_finite() { p[1] } else { 0.0 },
    ];
    let px = if px.is_finite() { px.clamp(1e-7, 1e3) } else { 1e-3 };
    let yarn_pitch_m = if params.yarn_pitch_m.is_finite() {
        params.yarn_pitch_m.clamp(0.00025, 1.0)
    } else {
        0.004
    };
    let twist_turns_per_m = if params.twist_turns_per_m.is_finite() {
        params.twist_turns_per_m.clamp(-10_000.0, 10_000.0)
    } else {
        180.0
    };
    let clean = WeaveParams {
        yarn_pitch_m,
        ply_count: params.ply_count.clamp(1, 6),
        twist_turns_per_m,
        wear: clamp01_finite(params.wear),
        wet: clamp01_finite(params.wet),
        fuzz: clamp01_finite(params.fuzz),
        seed: params.seed,
    };
    let pitch = clean.yarn_pitch_m;
    let pitch_x = pitch;
    let pitch_y = if pattern == WeavePattern::KilimStripe { pitch * 0.70 } else { pitch };

    // Strict physical band-limiting keep factors (zero moire aliasing)
    let k_weave = keep(pitch * 0.75, px);
    let k_yarn = keep(pitch * 0.32, px);
    let k_ply = keep(pitch * 0.12, px);
    let k_fiber = keep(pitch * 0.028, px);
    let k_fuzz = keep(pitch * 0.045, px);

    let avg_col = motif_avg(pattern, p, pitch, clean.seed);
    let wet = clean.wet;
    let wear = clean.wear;
    let fuzz = clean.fuzz;

    // Far-field band-limited fast path
    if k_weave < 0.005 {
        let w_mul = 1.0 + (0.42 - 1.0) * wet;
        let far_col = [
            (avg_col[0] * w_mul).clamp(0.0, 1.0),
            (avg_col[1] * w_mul).clamp(0.0, 1.0),
            (avg_col[2] * w_mul).clamp(0.0, 1.0),
        ];
        let far_r = ((0.88 + (0.62 - 0.88) * wet) + 0.04 * (1.0 - wear)).clamp(0.25, 0.99);
        return HoloSample {
            albedo: far_col,
            normal: [0.0, 0.0, 1.0],
            rough: far_r,
            metal: 0.0,
            height: 0.0,
            edge_sdf: 0.0,
            open: 0.86,
            glint: (0.18 * fuzz * (1.0 - 0.5 * wet)).clamp(0.0, 1.0),
            layer_id: 0,
        };
    }

    let iw0 = (p[0] / pitch_x + 0.5).floor() as i32;
    let if0 = (p[1] / pitch_y + 0.5).floor() as i32;

    let mut best = YarnHit {
        found: false,
        z: -1e9,
        nx: 0.0,
        ny: 0.0,
        nz: 1.0,
        edge_sdf: -pitch,
        open: 0.0,
        glint: 0.0,
        albedo: [0.0; 3],
        rough: 0.85,
        ply_id: 0,
    };

    for di in -1..=1 {
        let hw = eval_yarn(
            pattern, true, iw0.wrapping_add(di), p, pitch_x, pitch_y, pitch, &clean, k_ply, k_fiber, k_fuzz,
        );
        if hw.found && hw.z > best.z {
            best = hw;
        }
    }
    for dj in -1..=1 {
        let hf = eval_yarn(
            pattern, false, if0.wrapping_add(dj), p, pitch_x, pitch_y, pitch, &clean, k_ply, k_fiber, k_fuzz,
        );
        if hf.found && hf.z > best.z {
            best = hf;
        }
    }

    let (albedo, n_raw, rough, height, edge_sdf, open, glint, layer_id) = if best.found {
        (
            best.albedo,
            [best.nx, best.ny, best.nz],
            best.rough,
            best.z,
            best.edge_sdf,
            best.open,
            best.glint,
            best.ply_id,
        )
    } else {
        (
            [avg_col[0] * 0.18, avg_col[1] * 0.18, avg_col[2] * 0.18],
            [0.0, 0.0, 1.0],
            0.92,
            -0.55 * pitch,
            -0.1 * pitch,
            0.16,
            0.04,
            0,
        )
    };

    let resolved_n = norm3(lerp3([0.0, 0.0, 1.0], n_raw, k_yarn));
    let resolved_col = lerp3(avg_col, albedo, k_weave);
    let resolved_h = height * k_weave;
    let resolved_open = (0.86 + (open - 0.86) * k_weave).clamp(0.0, 1.0);

    // Toksvig-like roughness expansion from collapsed sub-pixel ply/fiber/yarn variance
    let lost_var = (1.0 - k_fiber) * 0.045 + (1.0 - k_ply) * 0.075 + (1.0 - k_yarn) * 0.09;
    let eff_rough = (rough * rough + lost_var).clamp(0.04, 0.98).sqrt();

    let w_mul = 1.0 + (0.42 - 1.0) * wet;
    let final_col = [
        (resolved_col[0] * w_mul).clamp(0.0, 1.0),
        (resolved_col[1] * w_mul).clamp(0.0, 1.0),
        (resolved_col[2] * w_mul).clamp(0.0, 1.0),
    ];
    let final_rough = (eff_rough + (eff_rough * 0.62 - eff_rough) * wet).clamp(0.18, 0.99);
    let final_glint = (glint * (1.0 + (0.45 - 1.0) * wet)).clamp(0.0, 1.0);

    HoloSample {
        albedo: final_col,
        normal: resolved_n,
        rough: final_rough,
        metal: 0.0,
        height: resolved_h,
        edge_sdf,
        open: resolved_open,
        glint: final_glint,
        layer_id,
    }
}

/// Bake an `n × n` PBR [`Material`] patch covering `size_m` metres.
pub fn bake(pattern: WeavePattern, n: usize, size_m: f32, params: &WeaveParams) -> Material {
    let n = n.max(1);
    let size_m = if size_m.is_finite() { size_m.max(1e-5) } else { 1e-5 };
    let px = size_m / n as f32;
    let mut albedo = vec![[0.0_f32; 3]; n * n];
    let mut height = vec![0.0_f32; n * n];
    let mut rough = vec![0.85_f32; n * n];
    if n < 16 {
        for y in 0..n {
            for x in 0..n {
                let p = [(x as f32 + 0.5) * px, (y as f32 + 0.5) * px];
                let s = look(pattern, p, px, params);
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
                            let s = look(pattern, p, px, params);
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
