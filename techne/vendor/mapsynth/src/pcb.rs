// SPDX-License-Identifier: MPL-2.0
//! Resolution-invariant procedural PBR Printed Circuit Board (PCB) material.
//!
//! Informed by the manufacturing anatomy of `FPIC`, `DeepPCB`, and `HRIPCB`:
//! - Orthogonal plain-weave FR-4 fiberglass substrate with resin interstices.
//! - Deterministic 1 oz (`35 µm`) copper routing with Manhattan & 45° chamfered
//!   buses, QFP fanout corridors, ground-pour thermal zones, and teardrop fillets.
//! - Translucent liquid photoimageable (LPI) solder mask with meniscus bevels
//!   (lighter vibrant hue over buried copper, darker resinous hue over bare FR-4).
//! - Exposed SMD rounded-rect pads, THT plated annular rings, and optical fiducials
//!   in `ENIG` gold, `HASL` tin, or bare copper.
//! - Drilled plated-through vias with beveled metallic barrels and deep dark bores.
//! - DFM-clipped epoxy silkscreen courtyards, pin-1 dots, fiducial brackets, and ticks.
//! - `DeepPCB`-inspired defect & wear modes: trace mousebites/nicks, solder-mask
//!   pinholes, micro-scratches, stray copper specks, and copper oxidation patina.
//!
//! Exact WGSL twin: [`PCB_WGSL`] (`src/shaders/pcb.wgsl`, `pcb_` prefix, zero bindings).

use crate::field::Field;
use crate::holo::{HoloSample, hash3, keep, lerp3, norm3, ss, three_f32, unit_f32};
use crate::material::Material;

/// Self-contained WGSL shader source (zero bindings, `pcb_` prefixed exact twin).
pub const PCB_WGSL: &str = include_str!("shaders/pcb.wgsl");

/// Discrete `HoloSample::layer_id` for bare FR-4 fiberglass substrate.
pub const LAYER_FR4: u32 = 0;
/// Discrete `HoloSample::layer_id` for solder-mask-covered copper traces/pours.
pub const LAYER_COPPER_UNDER_MASK: u32 = 1;
/// Discrete `HoloSample::layer_id` for exposed metallic SMD/THT/fiducial pads.
pub const LAYER_EXPOSED_PAD: u32 = 2;
/// Discrete `HoloSample::layer_id` for plated via/THT annular barrel rim & wall.
pub const LAYER_VIA_BARREL: u32 = 3;
/// Discrete `HoloSample::layer_id` for dark inner drilled via/THT bore.
pub const LAYER_VIA_DRILL_HOLE: u32 = 4;
/// Discrete `HoloSample::layer_id` for epoxy silkscreen legend markings.
pub const LAYER_SILKSCREEN: u32 = 5;
/// Discrete `HoloSample::layer_id` for defect pinholes, scratches, specks, or heavy oxidation.
pub const LAYER_DEFECT: u32 = 6;

/// LPI solder mask pigment family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum SolderMask {
    /// Classic translucent emerald-green solder mask.
    EmeraldGreen = 0,
    /// Low-glare satin matte-black solder mask.
    MatteBlack = 1,
    /// Vivid translucent royal-blue solder mask.
    RoyalBlue = 2,
    /// Rich translucent crimson-red solder mask.
    CrimsonRed = 3,
}

/// Exposed metallic pad/via surface finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum PadFinish {
    /// Electroless Nickel Immersion Gold (warm high-reflectivity gold).
    EnigGold = 0,
    /// Hot-Air Solder Leveling (bright silver-tin with slight reflow wave).
    HaslTin = 1,
    /// Uncoated copper (bright salmon-pink when fresh, tarnishes with wear).
    BareCopper = 2,
}

/// Physical parameters for evaluating a procedural PCB in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PcbParams {
    /// Base grid pitch in metres (default `0.00254` m = 100 mil = 2.54 mm).
    pub pitch_m: f32,
    /// Nominal copper signal trace width in metres (default `0.00022` m ≈ 8.7 mil).
    pub trace_width_m: f32,
    /// Solder mask pigment.
    pub mask: SolderMask,
    /// Exposed metal pad finish.
    pub finish: PadFinish,
    /// `DeepPCB`-style manufacturing defect density in `[0, 1]`.
    pub defect_rate: f32,
    /// Surface aging, scuffing, and copper oxidation patina in `[0, 1]`.
    pub wear: f32,
    /// Thin dielectric moisture film in `[0, 1]`.
    pub wet: f32,
    /// Deterministic board layout seed.
    pub seed: u32,
}

impl Default for PcbParams {
    fn default() -> Self {
        Self {
            pitch_m: 0.00254,
            trace_width_m: 0.00022,
            mask: SolderMask::EmeraldGreen,
            finish: PadFinish::EnigGold,
            defect_rate: 0.15,
            wear: 0.05,
            wet: 0.0,
            seed: 42,
        }
    }
}

impl PcbParams {
    /// Classic emerald-green board with ENIG immersion gold pads.
    pub fn emerald_enig(seed: u32) -> Self {
        Self {
            mask: SolderMask::EmeraldGreen,
            finish: PadFinish::EnigGold,
            seed,
            ..Default::default()
        }
    }

    /// Stealth matte-black board with ENIG immersion gold pads.
    pub fn matte_black_enig(seed: u32) -> Self {
        Self {
            mask: SolderMask::MatteBlack,
            finish: PadFinish::EnigGold,
            seed,
            ..Default::default()
        }
    }

    /// Royal-blue board with HASL tin-silver pads.
    pub fn royal_blue_hasl(seed: u32) -> Self {
        Self {
            mask: SolderMask::RoyalBlue,
            finish: PadFinish::HaslTin,
            seed,
            ..Default::default()
        }
    }

    /// Crimson-red board with bare copper finish.
    pub fn crimson_copper(seed: u32) -> Self {
        Self {
            mask: SolderMask::CrimsonRed,
            finish: PadFinish::BareCopper,
            seed,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct GeomEval {
    /// Copper SDF (`< 0` inside trace/pour/pad).
    copper_sd: f32,
    /// Exposed metallic pad SDF (`< 0` inside solder-mask opening over metal).
    pad_sd: f32,
    /// Plated via/THT outer annular ring SDF (`< 0` inside barrel ring).
    via_outer_sd: f32,
    /// Drilled hole inner radius SDF (`< 0` inside bore).
    drill_sd: f32,
    /// Silkscreen ink SDF (`< 0` inside legend stroke).
    silk_sd: f32,
    /// Defect SDFs (`< 0` inside defect feature).
    pinhole_sd: f32,
    scratch_sd: f32,
    speck_sd: f32,
    /// Mousebite overlap SDF (`< 0` only where a bite actually eroded copper).
    bite_hit_sd: f32,
    /// Nearest solder-mask opening aperture (`< 0` inside opening).
    mask_open_sd: f32,
}

#[derive(Debug, Clone, Copy)]
struct HeightEval {
    height: f32,
    weave_relief: f32,
    weave_resin: f32,
    pad_grain_h: f32,
    geom: GeomEval,
}

#[inline]
fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 1e-9 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

#[inline]
fn sd_circle(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    (dx * dx + dy * dy).sqrt() - r
}

#[inline]
fn sd_round_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let dx = (px - cx).abs() - (hx - r).max(0.0);
    let dy = (py - cy).abs() - (hy - r).max(0.0);
    let ox = dx.max(0.0);
    let oy = dy.max(0.0);
    (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - r
}

#[inline]
fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = bax * bax + bay * bay;
    let h = if denom > 1e-12 {
        ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

#[inline]
fn sd_hseg(px: f32, py: f32, x0: f32, x1: f32, y: f32) -> f32 {
    let dx = (x0 - px).max(px - x1).max(0.0);
    let dy = py - y;
    (dx * dx + dy * dy).sqrt()
}

#[inline]
fn sd_vseg(px: f32, py: f32, x: f32, y0: f32, y1: f32) -> f32 {
    let dx = px - x;
    let dy = (y0 - py).max(py - y1).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

#[inline]
fn sd_box_outline(pt: [f32; 2], c: [f32; 2], h: [f32; 2], r: f32, half_w: f32) -> f32 {
    sd_round_box(pt[0], pt[1], c[0], c[1], h[0], h[1], r).abs() - half_w
}

#[inline]
fn sd_ring(px: f32, py: f32, cx: f32, cy: f32, r: f32, half_w: f32) -> f32 {
    (sd_circle(px, py, cx, cy, r)).abs() - half_w
}

#[inline]
fn clamp01_finite(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
}

#[inline]
fn value_noise_2d(x: f32, y: f32, seed: i32) -> f32 {
    if !x.is_finite() || !y.is_finite() {
        return 0.5;
    }
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let xi = ix as i32;
    let yi = iy as i32;
    let a = unit_f32(hash3(xi, yi, seed));
    let b = unit_f32(hash3(xi.wrapping_add(1), yi, seed));
    let c = unit_f32(hash3(xi, yi.wrapping_add(1), seed));
    let d = unit_f32(hash3(xi.wrapping_add(1), yi.wrapping_add(1), seed));
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uy
}

#[inline]
fn fbm2(x: f32, y: f32, seed: i32) -> f32 {
    value_noise_2d(x, y, seed) * 0.55
        + value_noise_2d(x * 2.07 + 13.7, y * 2.07 + 7.3, seed.wrapping_add(17)) * 0.30
        + value_noise_2d(x * 4.19 + 3.1, y * 4.19 + 29.4, seed.wrapping_add(41)) * 0.15
}

/// Evaluate FR-4 plain-weave fiberglass relief (`[-1, 1]`) and resin fraction (`[0, 1]`).
#[inline]
fn eval_fr4_weave(x: f32, y: f32, px: f32, seed: i32) -> (f32, f32, f32) {
    let weave_pitch = 0.00024_f32;
    let k = keep(weave_pitch, px);
    if k <= 0.0 {
        return (0.0, 0.35, 0.0);
    }
    let u = x / weave_pitch;
    let v = y / weave_pitch;
    if !u.is_finite() || !v.is_finite() {
        return (0.0, 0.35, 0.0);
    }
    let iu = u.floor();
    let iv = v.floor();
    let fu = u - iu - 0.5;
    let fv = v - iv - 0.5;
    let parity = (((iu as i32).wrapping_add(iv as i32)) & 1) == 0;

    // Slight bundle jitter so the fiberglass looks woven rather than synthetic.
    let warp_jit = (unit_f32(hash3(iu as i32, 11, seed)) - 0.5) * 0.06;
    let weft_jit = (unit_f32(hash3(19, iv as i32, seed)) - 0.5) * 0.06;

    let bw = 0.41_f32;
    let cu = ((fu + warp_jit).abs() / bw).min(1.0);
    let cv = ((fv + weft_jit).abs() / bw).min(1.0);
    let prof_u = (1.0 - cu * cu).max(0.0).sqrt();
    let prof_v = (1.0 - cv * cv).max(0.0).sqrt();

    let pi = std::f32::consts::PI;
    let wave_u = (fv * pi).cos().max(0.0);
    let wave_v = (fu * pi).cos().max(0.0);

    let (warp_h, weft_h) = if parity {
        (prof_u * (0.55 + 0.45 * wave_u), prof_v * (0.18 + 0.38 * (1.0 - wave_v)))
    } else {
        (prof_u * (0.18 + 0.38 * (1.0 - wave_u)), prof_v * (0.55 + 0.45 * wave_v))
    };

    let bundle_h = warp_h.max(weft_h);
    let resin = (1.0 - ss(0.10, 0.55, bundle_h)).clamp(0.0, 1.0);

    // Fine filament striations running along the dominant upper glass bundle.
    let k_fil = keep(0.000042, px);
    let fil_coord = if warp_h >= weft_h { u } else { v };
    let fil = ((fil_coord * 2.0 * pi * 5.0).sin() * 0.5 + 0.5) * 0.14 * k_fil;

    let relief = ((bundle_h - 0.45) * 2.0 + fil * (1.0 - resin)) * k;
    (relief, resin + (0.35 - resin) * (1.0 - k), k)
}

/// Evaluate deterministic PCB geometry SDFs at `(x, y)` in physical metres.
fn eval_geometry(p: &PcbParams, x: f32, y: f32) -> GeomEval {
    let pitch = if p.pitch_m.is_finite() {
        p.pitch_m.clamp(0.0005, 1.0)
    } else {
        0.00254
    };
    let tw = if p.trace_width_m.is_finite() {
        p.trace_width_m.clamp(0.00005, pitch * 0.32)
    } else {
        0.00022_f32.clamp(0.00005, pitch * 0.32)
    };
    let hr = tw * 0.5;
    let td = hr * 1.9; // Teardrop smoothing radius
    let silk_hw = (pitch * 0.028).max(0.000055);
    let mask_clr = (pitch * 0.024).max(0.000048);
    let seed_i = p.seed as i32;

    // 8 x 8 pitch macro functional blocks (~20.32 mm square at 100 mil pitch).
    let block_m = pitch * 8.0;
    let bx = (x / block_m).floor();
    let by = (y / block_m).floor();
    let mx = bx as i32;
    let my = by as i32;
    let lx = x - (bx + 0.5) * block_m;
    let ly = y - (by + 0.5) * block_m;

    let bh = hash3(mx, my, seed_i);
    let bh_f = three_f32(bh);
    // Guarantee every 2x2 macro block patch (4 cm x 4 cm) exhibits all 4 block archetypes.
    let quad_idx = ((mx & 1).wrapping_add((my & 1) * 2)) as u32;
    let seed_rot = hash3(seed_i, 71, 13) & 3;
    let tile_kind = (quad_idx.wrapping_add(seed_rot)) & 3;

    // Subtle mirror variation across blocks without breaking bus borders.
    let fx = if bh_f[0] > 0.5 { lx } else { -lx };
    let fy = if bh_f[1] > 0.5 { ly } else { -ly };

    let mut copper_sd = 1.0_f32;
    let mut pad_sd = 1.0_f32;
    let mut via_outer_sd = 1.0_f32;
    let mut drill_sd = 1.0_f32;
    let mut silk_sd = 1.0_f32;
    let mut pour_sd = 1.0_f32;

    // --- 1. Continuous global bus highways along macro-block seams ---
    // Keeps adjacent 2 cm blocks visually connected at 8 cm board overview scale.
    // Fold `|lx|` for the symmetric horizontal highway with 45-degree midpoint jog.
    let seam_y = block_m * 0.5;
    let seam_x = block_m * 0.5;
    let bus_sp = pitch * 0.30;
    let jog = pitch * 0.14;
    let x1 = pitch * 0.9;
    let x2 = x1 - jog;
    let alx = lx.abs();
    let aly = ly.abs();
    let mut trunk_sd = 1.0_f32;
    for k in 0..3 {
        let off = seam_y - pitch * 0.42 - (k as f32) * bus_sp;
        let off_neg = -seam_y + pitch * 0.42 + (k as f32) * bus_sp;
        let seg_c = sd_hseg(alx, ly, 0.0, x2, off - jog);
        let seg_e = sd_hseg(alx, ly, x1, seam_x, off);
        let mut h_d = seg_c.min(seg_e);
        if alx > x2 - h_d && alx < x1 + h_d {
            h_d = h_d.min(sd_segment(alx, ly, x2, off - jog, x1, off));
        }
        let seg_v = sd_vseg(lx, ly, off_neg, -seam_y, seam_y);
        trunk_sd = trunk_sd.min(h_d.min(seg_v) - hr);
    }
    copper_sd = copper_sd.min(trunk_sd);

    // Corner stitching vias at macro-block junctions (4-way symmetric via `(|lx|, |ly|)`).
    let cvx = seam_x - pitch * 0.22;
    let cvy = seam_y - pitch * 0.22;
    let cvo = sd_circle(alx, aly, cvx, cvy, pitch * 0.135);
    let cvd = sd_circle(alx, aly, cvx, cvy, pitch * 0.068);
    via_outer_sd = via_outer_sd.min(cvo);
    drill_sd = drill_sd.min(cvd);
    copper_sd = smin(copper_sd, cvo, td * 0.6);

    // --- 2. Archetype-specific circuitry ---
    if tile_kind == 0 {
        // QFP IC package with perimeter gull-wing SMD pads, pin-1 dot, 45° fanouts & vias.
        // Kept strictly inside the pad ring (`pad_ring - pad_len - mask_clr`) so DFM clipping
        // never produces floating white dashes between adjacent SMD pads.
        let body_half = pitch * 1.46;
        let pad_ring = pitch * 2.02;
        let pad_len = pitch * 0.44;
        let pad_wid = pitch * 0.15;
        let lead_pitch = pitch * 0.42;

        // Silkscreen IC courtyard + chamfered corner tick + pin-1 dot.
        silk_sd = silk_sd.min(sd_box_outline([fx, fy], [0.0, 0.0], [body_half, body_half], pitch * 0.10, silk_hw));
        silk_sd = silk_sd.min(sd_box_outline([fx, fy], [0.0, 0.0], [body_half * 0.80, body_half * 0.80], pitch * 0.05, silk_hw * 0.7));
        silk_sd = silk_sd.min(sd_circle(fx, fy, -body_half + pitch * 0.36, -body_half + pitch * 0.36, pitch * 0.12));
        // Subtle pseudo-part-number tick bars inside IC package.
        for b in 0..4 {
            let bx0 = -pitch * 0.68 + (b as f32) * pitch * 0.38;
            silk_sd = silk_sd.min(sd_round_box(fx, fy, bx0, -pitch * 0.20, pitch * 0.12, silk_hw * 1.3, silk_hw * 0.4));
            if b < 3 {
                silk_sd = silk_sd.min(sd_round_box(fx, fy, bx0 + pitch * 0.12, pitch * 0.24, pitch * 0.14, silk_hw * 1.1, silk_hw * 0.4));
            }
        }

        // Exposed central thermal ground pad under die (tiny visual hint at macro zoom).
        let center_die = sd_round_box(fx, fy, 0.0, 0.0, pitch * 0.92, pitch * 0.92, pitch * 0.08);
        copper_sd = copper_sd.min(center_die);

        // 7 pads per side with 45° fanout traces to surrounding vias & bus corridor.
        // Fold into the single first octant `(ou, ov)` — 4 iterations instead of 28 (exact symmetry).
        let afx = fx.abs();
        let afy = fy.abs();
        let (ou, ov) = if afx >= afy { (afx, afy) } else { (afy, afx) };
        if ou > pitch * 0.90 {
            let mut q_pad = 1.0_f32;
            let mut q_vo = 1.0_f32;
            let mut q_vd = 1.0_f32;
            let mut q_cu = 1.0_f32;
            for i in 0_i32..=3 {
                let s = (i as f32) * lead_pitch;
                let fan_out = pitch * 2.68 + ((i & 1) as f32) * pitch * 0.34;
                let fan_lat = s * 1.24;

                let pp = sd_round_box(ou, ov, pad_ring, s, pad_len, pad_wid, pitch * 0.04);
                q_pad = q_pad.min(pp);
                let tt = sd_hseg(ou, ov, pad_ring + pad_len * 0.4, fan_out - pitch * 0.18, s)
                    .min(sd_segment(ou, ov, fan_out - pitch * 0.18, s, fan_out, fan_lat))
                    - hr;
                let vo = sd_circle(ou, ov, fan_out, fan_lat, pitch * 0.13);
                let vd = sd_circle(ou, ov, fan_out, fan_lat, pitch * 0.062);
                q_vo = q_vo.min(vo);
                q_vd = q_vd.min(vd);
                q_cu = smin(q_cu, pp, td * 0.7);
                q_cu = smin(q_cu, tt, td * 0.55);
                q_cu = smin(q_cu, vo, td * 0.55);
            }
            pad_sd = pad_sd.min(q_pad);
            via_outer_sd = via_outer_sd.min(q_vo);
            drill_sd = drill_sd.min(q_vd);
            copper_sd = smin(copper_sd, q_cu, td * 0.55);
        }

        // Exposed ground-pour islands flanking the outer corners.
        let p_tl = sd_round_box(fx, fy, -pitch * 2.85, -pitch * 2.85, pitch * 0.58, pitch * 0.58, pitch * 0.12);
        let p_br = sd_round_box(fx, fy, pitch * 2.85, pitch * 2.85, pitch * 0.58, pitch * 0.58, pitch * 0.12);
        pour_sd = pour_sd.min(p_tl).min(p_br);
    } else if tile_kind == 1 {
        // Dense Manhattan + 45° differential routing corridor + ground pour thermal islands.
        let mut bus_sd = 1.0_f32;
        for i in -3_i32..=3 {
            let fi = i as f32;
            let y0 = fi * pitch * 0.34;
            let step = pitch * 0.65;
            let s1 = sd_hseg(fx, fy, -seam_x, -pitch * 1.45, y0 - step) - hr;
            let s2 = sd_segment(fx, fy, -pitch * 1.45, y0 - step, -pitch * 0.15, y0 + step) - hr;
            let s3 = sd_hseg(fx, fy, -pitch * 0.15, pitch * 1.55, y0 + step) - hr;
            let s4 = sd_segment(fx, fy, pitch * 1.55, y0 + step, pitch * 2.35, y0 - step * 0.25) - hr;
            let s5 = sd_hseg(fx, fy, pitch * 2.35, seam_x, y0 - step * 0.25) - hr;
            bus_sd = bus_sd.min(s1).min(s2).min(s3).min(s4).min(s5);
        }
        copper_sd = copper_sd.min(bus_sd);

        // Two ground-pour thermal zones with stitching via fence.
        let island_a = sd_round_box(fx, fy, -pitch * 1.75, pitch * 2.22, pitch * 1.55, pitch * 0.85, pitch * 0.16);
        let island_b = sd_round_box(fx, fy, pitch * 1.65, -pitch * 2.15, pitch * 1.55, pitch * 0.90, pitch * 0.16);
        pour_sd = pour_sd.min(island_a).min(island_b);

        for k in -2..=2 {
            let kf = k as f32;
            let va_x = -pitch * 1.75 + kf * pitch * 0.62;
            let va_y = pitch * 2.22;
            let vb_x = pitch * 1.65 + kf * pitch * 0.62;
            let vb_y = -pitch * 2.15;
            via_outer_sd = via_outer_sd
                .min(sd_circle(fx, fy, va_x, va_y, pitch * 0.145))
                .min(sd_circle(fx, fy, vb_x, vb_y, pitch * 0.145));
            drill_sd = drill_sd
                .min(sd_circle(fx, fy, va_x, va_y, pitch * 0.072))
                .min(sd_circle(fx, fy, vb_x, vb_y, pitch * 0.072));
        }

        // Test-point SMD pads + silkscreen tick bar along bus corridor.
        for k in -1..=1 {
            let tx = (k as f32) * pitch * 1.35;
            let ty = -pitch * 2.10;
            let tp = sd_circle(fx, fy, tx, ty, pitch * 0.20);
            pad_sd = pad_sd.min(tp);
            copper_sd = smin(copper_sd, tp, td * 0.6);
            silk_sd = silk_sd.min(sd_ring(fx, fy, tx, ty, pitch * 0.30, silk_hw * 0.9));
        }
        silk_sd = silk_sd.min(sd_segment(fx, fy, -pitch * 2.8, pitch * 1.20, -pitch * 0.4, pitch * 1.20) - silk_hw);
        for k in 0..5 {
            let kx = -pitch * 2.6 + (k as f32) * pitch * 0.50;
            silk_sd = silk_sd.min(sd_segment(fx, fy, kx, pitch * 1.08, kx, pitch * 1.20) - silk_hw * 0.8);
        }
    } else if tile_kind == 2 {
        // 2x4 THT Pin Header bank + row of 0805 SMD decoupling capacitors + silkscreen frame.
        silk_sd = silk_sd.min(sd_box_outline([fx, fy], [0.0, -pitch * 0.95], [pitch * 2.45, pitch * 1.15], pitch * 0.08, silk_hw));
        silk_sd = silk_sd.min(sd_circle(fx, fy, -pitch * 2.15, -pitch * 1.80, pitch * 0.11));

        for row in 0..2 {
            let py0 = -pitch * 1.45 + (row as f32) * pitch;
            for col in 0..4 {
                let px0 = -pitch * 1.50 + (col as f32) * pitch;
                // Pin 1 square THT pad, remaining pins circular annular THT pads.
                let pad = if row == 0 && col == 0 {
                    sd_round_box(fx, fy, px0, py0, pitch * 0.31, pitch * 0.31, pitch * 0.06)
                } else {
                    sd_circle(fx, fy, px0, py0, pitch * 0.31)
                };
                let hole = sd_circle(fx, fy, px0, py0, pitch * 0.155);
                pad_sd = pad_sd.min(pad);
                via_outer_sd = via_outer_sd.min(pad);
                drill_sd = drill_sd.min(hole);
                copper_sd = smin(copper_sd, pad, td * 0.9);

                // Vertical escape trace down toward decoupling caps / bottom seam.
                let esc_x = px0 + (if row == 0 { pitch * 0.28 } else { -pitch * 0.12 });
                let esc_a = sd_segment(fx, fy, px0, py0, esc_x, py0 + pitch * 0.45) - hr;
                let esc_b = sd_vseg(fx, fy, esc_x, py0 + pitch * 0.45, pitch * 2.8) - hr;
                copper_sd = smin(copper_sd, esc_a.min(esc_b), td * 0.7);
            }
        }

        // Row of 4 SMD decoupling capacitor footprints below the header.
        for c in 0..4 {
            let cx = -pitch * 1.80 + (c as f32) * pitch * 1.20;
            let cy = pitch * 1.85;
            let p_l = sd_round_box(fx, fy, cx - pitch * 0.32, cy, pitch * 0.20, pitch * 0.24, pitch * 0.04);
            let p_r = sd_round_box(fx, fy, cx + pitch * 0.32, cy, pitch * 0.20, pitch * 0.24, pitch * 0.04);
            pad_sd = pad_sd.min(p_l).min(p_r);
            copper_sd = smin(copper_sd, p_l.min(p_r), td * 0.6);
            silk_sd = silk_sd.min(sd_box_outline([fx, fy], [cx, cy], [pitch * 0.58, pitch * 0.34], pitch * 0.04, silk_hw * 0.75));
        }
    } else {
        // BGA via matrix + optical fiducial marker + diagonal trunk traces.
        let mut mat_pour = sd_round_box(fx, fy, 0.0, 0.0, pitch * 3.05, pitch * 3.05, pitch * 0.22);
        // Carve out a crisp circular clearing around the optical fiducial.
        let fid_x = -pitch * 1.95;
        let fid_y = -pitch * 1.95;
        let fid_clr = sd_circle(fx, fy, fid_x, fid_y, pitch * 0.72);
        mat_pour = mat_pour.max(-fid_clr);
        pour_sd = pour_sd.min(mat_pour);

        // Optical gold fiducial disc + silkscreen corner brackets.
        let fid_pad = sd_circle(fx, fy, fid_x, fid_y, pitch * 0.30);
        pad_sd = pad_sd.min(fid_pad);
        copper_sd = copper_sd.min(fid_pad);
        silk_sd = silk_sd.min(sd_ring(fx, fy, fid_x, fid_y, pitch * 0.80, silk_hw * 1.0));
        silk_sd = silk_sd.min(sd_segment(fx, fy, fid_x - pitch * 0.92, fid_y, fid_x - pitch * 0.58, fid_y) - silk_hw * 0.7);
        silk_sd = silk_sd.min(sd_segment(fx, fy, fid_x + pitch * 0.58, fid_y, fid_x + pitch * 0.92, fid_y) - silk_hw * 0.7);

        // Dense 5 x 5 BGA/thermal via matrix with alternating traces (query nearest 2x2 cells).
        let bga_step = pitch * 0.98;
        let bga_off = pitch * 0.35;
        let r0 = (((fy - bga_off) / bga_step).floor() as i32).clamp(-2, 2);
        let c0 = (((fx - bga_off) / bga_step).floor() as i32).clamp(-2, 2);
        for r in r0..=(r0 + 1).min(2) {
            for c in c0..=(c0 + 1).min(2) {
                if r <= -1 && c <= -1 {
                    continue; // Leave corner open for optical fiducial.
                }
                let vx = (c as f32) * bga_step + bga_off;
                let vy = (r as f32) * bga_step + bga_off;
                let vo = sd_circle(fx, fy, vx, vy, pitch * 0.20);
                let vd = sd_circle(fx, fy, vx, vy, pitch * 0.095);
                via_outer_sd = via_outer_sd.min(vo);
                drill_sd = drill_sd.min(vd);
                // Alternate between tented/connected vias and exposed annular pads.
                if ((r + c) & 1) == 0 {
                    pad_sd = pad_sd.min(vo);
                }
                copper_sd = smin(copper_sd, vo, td * 0.6);
                if c < 2 && ((r ^ c) & 1) == 0 {
                    let seg = sd_hseg(fx, fy, vx, vx + bga_step, vy) - hr * 0.9;
                    copper_sd = smin(copper_sd, seg, td * 0.5);
                }
            }
        }
        silk_sd = silk_sd.min(sd_box_outline([fx, fy], [pitch * 0.35, pitch * 0.35], [pitch * 2.52, pitch * 2.52], pitch * 0.14, silk_hw));
    }

    // --- 3. Ground pour isolation clearance ---
    // Carve an authentic ~150 um clearance moat around signal copper, pads, and drill holes.
    let moat = (pitch * 0.085).max(0.00014);
    let clearance = copper_sd.min(pad_sd).min(via_outer_sd).min(drill_sd) - moat;
    let isolated_pour = pour_sd.max(-clearance);
    copper_sd = copper_sd.min(isolated_pour);

    // Ensure exposed metal pads also sit inside copper SDF for meniscus bevels.
    let mask_open_sd = pad_sd.min(via_outer_sd - 0.0) - mask_clr;

    // --- 4. DeepPCB-inspired defects (driven strictly by defect_rate) ---
    let dr = clamp01_finite(p.defect_rate);
    let mut pinhole_sd = 1.0_f32;
    let mut scratch_sd = 1.0_f32;
    let mut speck_sd = 1.0_f32;
    let mut bite_sd = 1.0_f32;

    if dr > 0.0 {
        let cell_m = pitch * 1.1;
        let cx = (x / cell_m).floor() as i32;
        let cy = (y / cell_m).floor() as i32;
        let ch = hash3(cx, cy, seed_i.wrapping_add(991));
        let rv = three_f32(ch);
        let u = x - (cx as f32 + rv[0] * 0.65 + 0.175) * cell_m;
        let v = y - (cy as f32 + rv[1] * 0.65 + 0.175) * cell_m;

        // Solder-mask pinhole exposing underlying copper/FR-4.
        if rv[2] < dr * 0.58 {
            let pr = pitch * (0.045 + 0.055 * unit_f32(ch.rotate_left(7)));
            pinhole_sd = sd_circle(u, v, 0.0, 0.0, pr);
        }

        // Mousebite / nick eroding copper trace edges.
        let ch_b = hash3(cx, cy, seed_i.wrapping_add(1733));
        let rb = three_f32(ch_b);
        if rb[2] < dr * 0.45 {
            let br = pitch * (0.05 + 0.045 * rb[0]);
            bite_sd = sd_circle(u + (rb[0] - 0.5) * pitch * 0.4, v + (rb[1] - 0.5) * pitch * 0.4, 0.0, 0.0, br);
        }

        // Stray spurious copper speck in clear space (classic DeepPCB "spur/spurious copper").
        let ch_s = hash3(cx, cy, seed_i.wrapping_add(2417));
        let rs = three_f32(ch_s);
        if rs[2] < dr * 0.25 && copper_sd > moat * 0.25 {
            let sr = pitch * (0.025 + 0.032 * rs[0]);
            speck_sd = sd_circle(u - (rs[0] - 0.5) * pitch * 0.35, v + (rs[1] - 0.5) * pitch * 0.35, 0.0, 0.0, sr);
        }

        // Sharp diagonal micro-scratches across a coarser 2.5*pitch cell.
        let sc_m = pitch * 2.5;
        let sx_i = (x / sc_m).floor() as i32;
        let sy_i = (y / sc_m).floor() as i32;
        let sh = hash3(sx_i, sy_i, seed_i.wrapping_add(3109));
        let sr = three_f32(sh);
        if sr[2] < dr * 0.48 {
            let ang = sr[0] * std::f32::consts::PI;
            let len = pitch * (0.65 + 1.15 * sr[1]);
            let ca = ang.cos() * len * 0.5;
            let sa = ang.sin() * len * 0.5;
            let ox = (sx_i as f32 + 0.5) * sc_m + (sr[1] - 0.5) * pitch * 0.9;
            let oy = (sy_i as f32 + 0.5) * sc_m + (sr[0] - 0.5) * pitch * 0.9;
            let sc_w = (pitch * 0.011).max(0.000018);
            scratch_sd = sd_segment(x, y, ox - ca, oy - sa, ox + ca, oy + sa) - sc_w;
        }
    }

    // Apply mousebite erosion only to non-pad copper traces, recording exact overlap.
    let mut bite_hit_sd = 1.0_f32;
    if bite_sd < 0.0 && pad_sd > 0.0 {
        bite_hit_sd = copper_sd.max(bite_sd);
        copper_sd = copper_sd.max(-bite_sd);
    }

    // Clip silkscreen out of solder-mask openings and drill holes (DFM legend clip).
    let silk_clipped = silk_sd.max(-(mask_open_sd - pitch * 0.025)).max(-(drill_sd - pitch * 0.04));

    GeomEval {
        copper_sd,
        pad_sd,
        via_outer_sd,
        drill_sd,
        silk_sd: silk_clipped,
        pinhole_sd,
        scratch_sd,
        speck_sd,
        bite_hit_sd,
        mask_open_sd,
    }
}

#[inline]
fn eval_pad_grain_height(finish: PadFinish, x: f32, y: f32, seed_i: i32) -> f32 {
    let g_fine = fbm2(x * 5500.0, y * 5500.0, seed_i.wrapping_add(521)) - 0.5;
    match finish {
        PadFinish::EnigGold => {
            let brush = ((x * 2400.0 + y * 17000.0 + g_fine * 2.2).sin()) * 0.22;
            (g_fine * 1.15 + brush) * 1.45e-6
        }
        PadFinish::HaslTin => {
            let wave = (x * 9500.0 + y * 5200.0 + g_fine * 1.4).sin() * 0.85e-6;
            wave + g_fine * 1.1e-6
        }
        PadFinish::BareCopper => {
            let brush = ((x * 3200.0 + y * 22000.0 + g_fine * 1.6).sin()) * 0.35;
            (g_fine * 0.95 + brush) * 1.35e-6
        }
    }
}

/// Evaluate physical height (metres) plus weave metadata at `(x, y)` with footprint `px`.
fn eval_height(p: &PcbParams, x: f32, y: f32, px: f32) -> HeightEval {
    let g = eval_geometry(p, x, y);
    let seed_i = p.seed as i32;
    let aa = (px * 0.65).max(3.5e-6);

    // Fast path for deep drill bore interior: constant -180 um cavity, no weave or pad grain needed.
    if g.drill_sd < -(18.0e-6_f32.max(aa)) {
        return HeightEval {
            height: -180.0e-6,
            weave_relief: 0.0,
            weave_resin: 0.35,
            pad_grain_h: 0.0,
            geom: g,
        };
    }

    // Skip FR-4 fiberglass weave on fully opaque exposed pad interiors.
    let pad_band = 10.0e-6_f32.max(aa);
    let on_solid_pad = g.pad_sd < -pad_band && g.mask_open_sd < 0.0;
    let (weave_relief, weave_resin) = if on_solid_pad {
        (0.0, 0.35)
    } else {
        let (wr, wres, _) = eval_fr4_weave(x, y, px, seed_i);
        (wr, wres)
    };

    // 1. Base FR-4 substrate relief (±6 um).
    let h_fr4 = weave_relief * 6.0e-6;

    // 2. 1 oz etched copper trace thickness (35 um) with smooth etched bevel.
    let cu_bevel = (18.0e-6_f32).max(aa);
    let cu_mask = 1.0 - ss(-cu_bevel, cu_bevel, g.copper_sd);
    let h_cu = cu_mask * 35.0e-6;

    // 3. LPI solder mask film (thicker over FR-4 valley, slightly thinner over copper,
    //    creating the realistic glossy meniscus pillow over traces & raised rim at pad dams).
    let mask_lip_w = (36.0e-6_f32).max(aa);
    let over_mask = ss(-mask_lip_w, mask_lip_w, g.mask_open_sd);
    let mask_base = lerp1(22.0e-6, 15.0e-6, cu_mask);
    // Soft meniscus swell right next to the solder-mask opening rim.
    let rim_d = g.mask_open_sd.max(0.0);
    let meniscus = if over_mask > 0.0 && rim_d < 400.0e-6 {
        (-rim_d / 65.0e-6).exp() * 4.5e-6 * over_mask
    } else {
        0.0
    };
    let h_mask = (mask_base + meniscus) * over_mask;

    // Slight attenuation of weave print-through under copper and solder mask.
    let mut h = h_fr4 * (1.0 - 0.72 * cu_mask) + h_cu + h_mask;

    // 4. Exposed pad plating height (~3 um ENIG/HASL/Cu build-up above copper trace)
    //    plus subtle brushed/immersion micro-grain relief at macro zoom.
    let pad_mask = 1.0 - ss(-pad_band, pad_band, g.pad_sd);
    h = h.max(38.0e-6 * pad_mask + h_fr4 * 0.12 * (1.0 - pad_mask));
    let k_pad_grain = keep(0.000045, px);
    let mut pad_grain_h = 0.0_f32;
    if pad_mask > 0.0 && k_pad_grain > 0.0 {
        pad_grain_h = eval_pad_grain_height(p.finish, x, y, seed_i) * k_pad_grain;
        h += pad_grain_h * pad_mask;
    }

    // 5. Via barrel bevel & deep recessed drill bore (-180 um cavity).
    let barrel_mask = 1.0 - ss(-16.0e-6_f32.max(aa), 16.0e-6_f32.max(aa), g.via_outer_sd);
    let bore_mask = 1.0 - ss(-18.0e-6_f32.max(aa), 12.0e-6_f32.max(aa), g.drill_sd);
    let rim_crown = if barrel_mask > 0.0 && bore_mask < 1.0 && g.drill_sd < 240.0e-6 {
        (-((g.drill_sd - 18.0e-6).max(0.0)) / 32.0e-6).exp() * 5.0e-6 * barrel_mask * (1.0 - bore_mask)
    } else {
        0.0
    };
    h += rim_crown;
    h = lerp1(h, -180.0e-6, bore_mask);

    // 6. Raised epoxy silkscreen legend ink (+12 um).
    let silk_mask = (1.0 - ss(-8.0e-6_f32.max(aa), 8.0e-6_f32.max(aa), g.silk_sd)) * keep(0.00014, px);
    h += silk_mask * 12.0e-6;

    // 7. Defect height perturbations: pinholes crater down to copper, scratches cut a sharp groove.
    let pin_mask = 1.0 - ss(-12.0e-6_f32.max(aa), 12.0e-6_f32.max(aa), g.pinhole_sd);
    let sc_mask = 1.0 - ss(-6.0e-6_f32.max(aa), 6.0e-6_f32.max(aa), g.scratch_sd);
    let speck_mask = 1.0 - ss(-10.0e-6_f32.max(aa), 10.0e-6_f32.max(aa), g.speck_sd);
    h -= pin_mask * 14.0e-6 * over_mask;
    h -= sc_mask * 15.0e-6;
    h += speck_mask * 22.0e-6 * (1.0 - cu_mask);

    HeightEval {
        height: h,
        weave_relief,
        weave_resin,
        pad_grain_h,
        geom: g,
    }
}

#[inline]
fn lerp1(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Base translucent solder mask colors `(over_fr4, over_copper, rough_base, translucency)`.
#[inline]
fn mask_palette(mask: SolderMask) -> ([f32; 3], [f32; 3], f32, f32) {
    match mask {
        SolderMask::EmeraldGreen => ([0.007, 0.068, 0.025], [0.026, 0.285, 0.076], 0.20, 1.0),
        SolderMask::MatteBlack => ([0.009, 0.010, 0.012], [0.028, 0.031, 0.036], 0.42, 0.16),
        SolderMask::RoyalBlue => ([0.005, 0.044, 0.165], [0.018, 0.168, 0.465], 0.19, 0.85),
        SolderMask::CrimsonRed => ([0.115, 0.010, 0.009], [0.385, 0.030, 0.022], 0.21, 0.85),
    }
}

/// Metallic pad finish `(albedo, rough_base, metal_base)`.
#[inline]
fn finish_palette(finish: PadFinish) -> ([f32; 3], f32, f32) {
    match finish {
        PadFinish::EnigGold => ([0.95, 0.67, 0.20], 0.19, 0.98),
        PadFinish::HaslTin => ([0.82, 0.85, 0.88], 0.23, 0.96),
        PadFinish::BareCopper => ([0.92, 0.50, 0.32], 0.19, 0.97),
    }
}

/// Evaluate the procedural PCB material at physical coordinate `(x, y)` (metres)
/// with pixel footprint `px` (metres).
pub fn look(p: &PcbParams, x: f32, y: f32, px: f32) -> HoloSample {
    let x = if x.is_finite() { x.clamp(-1.0e9, 1.0e9) } else { 0.0 };
    let y = if y.is_finite() { y.clamp(-1.0e9, 1.0e9) } else { 0.0 };
    let px_safe = if px.is_finite() { px.clamp(1.0e-7, 1.0e3) } else { 1.0e-3 };
    let seed_i = p.seed as i32;
    let wear = clamp01_finite(p.wear);
    let wet = clamp01_finite(p.wet);

    let center = eval_height(p, x, y, px_safe);
    let g = center.geom;

    let aa = (px_safe * 0.65).max(3.5e-6);
    let k_silk = keep(0.00014, px_safe);
    let k_pad_grain = keep(0.000045, px_safe);

    // Finite-difference surface normal from physical height in metres.
    // Reuse center `g` to skip neighbor geometry SDFs on flat interiors (pad/bore/FR-4/copper),
    // and use 2-tap forward differences only on bevel, meniscus, rim crown, silk, or defect edges.
    let eps = (px_safe * 0.35).max(3.0e-6);
    let margin = eps * 1.25;
    let cu_bevel = (18.0e-6_f32).max(aa);
    let mask_lip_w = (36.0e-6_f32).max(aa);
    let pad_band = (10.0e-6_f32).max(aa);
    let barrel_band = (16.0e-6_f32).max(aa);
    let bore_lo = (18.0e-6_f32).max(aa);
    let bore_hi = (12.0e-6_f32).max(aa);
    let silk_band = (8.0e-6_f32).max(aa);
    let pin_band = (12.0e-6_f32).max(aa);
    let sc_band = (6.0e-6_f32).max(aa);
    let speck_band = (10.0e-6_f32).max(aa);

    let (dhdx, dhdy) = if g.drill_sd < -bore_lo - margin {
        (0.0, 0.0)
    } else {
        let near_cu = g.copper_sd.abs() <= cu_bevel + margin;
        let near_mask_lip = g.mask_open_sd.abs() <= mask_lip_w + margin;
        let in_meniscus = g.mask_open_sd > mask_lip_w + margin && g.mask_open_sd <= 260.0e-6;
        let near_pad = g.pad_sd.abs() <= pad_band + margin;
        let near_barrel = g.via_outer_sd.abs() <= barrel_band + margin;
        let near_bore = g.drill_sd <= bore_hi + margin;
        let in_rim_crown = g.drill_sd > bore_hi + margin
            && g.drill_sd <= 190.0e-6
            && g.via_outer_sd < barrel_band + margin;
        let near_silk = k_silk > 0.0 && g.silk_sd.abs() <= silk_band + margin;
        let near_defect = g.pinhole_sd.abs() <= pin_band + margin
            || g.scratch_sd.abs() <= sc_band + margin
            || g.speck_sd.abs() <= speck_band + margin;

        if near_cu
            || near_mask_lip
            || in_meniscus
            || near_pad
            || near_barrel
            || near_bore
            || in_rim_crown
            || near_silk
            || near_defect
        {
            let hx = eval_height(p, x + eps, y, px_safe).height;
            let hy = eval_height(p, x, y + eps, px_safe).height;
            ((hx - center.height) / eps, (hy - center.height) / eps)
        } else if g.pad_sd < -pad_band - margin {
            if k_pad_grain > 0.0 {
                let gx = eval_pad_grain_height(p.finish, x + eps, y, seed_i) * k_pad_grain;
                let gy = eval_pad_grain_height(p.finish, x, y + eps, seed_i) * k_pad_grain;
                ((gx - center.pad_grain_h) / eps, (gy - center.pad_grain_h) / eps)
            } else {
                (0.0, 0.0)
            }
        } else {
            let cu_mask = if g.copper_sd < 0.0 { 1.0 } else { 0.0 };
            let weave_scale = 6.0e-6 * (1.0 - 0.72 * cu_mask);
            let wx = eval_fr4_weave(x + eps, y, px_safe, seed_i).0 * weave_scale;
            let wy = eval_fr4_weave(x, y + eps, px_safe, seed_i).0 * weave_scale;
            let wc = center.weave_relief * weave_scale;
            ((wx - wc) / eps, (wy - wc) / eps)
        }
    };
    let normal = norm3([-dhdx, -dhdy, 1.0]);

    let (fr4_tint, cu_tint, mask_rough_base, mask_translucency) = mask_palette(p.mask);
    let (pad_col_base, pad_rough_base, pad_metal_base) = finish_palette(p.finish);

    // Subtle organic board-scale mottling (skipped on opaque pads/barrels/bores).
    let board_mottle = if g.pad_sd >= 0.0 && g.via_outer_sd >= 0.0 && g.drill_sd >= 0.0 {
        fbm2(x * 85.0, y * 85.0, seed_i.wrapping_add(101)) - 0.5
    } else {
        0.0
    };

    // Sub-pixel weave variance widens roughness when zoomed far out (prevents aliasing!).
    let k_weave = keep(0.00024, px_safe);
    let weave_aa_rough = (1.0 - k_weave) * 0.085;

    // Translucent FR-4 appearance seen through solder mask: glass bundles glow lighter,
    // resin valleys read deeper and glossier.
    let weave_tone = (center.weave_relief * 0.24 + (1.0 - center.weave_resin) * 0.14).clamp(-0.25, 0.35);
    let fr4_amber = [0.68, 0.56, 0.28];
    let fr4_col_base = lerp3(
        fr4_tint,
        [
            fr4_tint[0] * 1.55 + fr4_amber[0] * 0.042 * mask_translucency,
            fr4_tint[1] * 1.55 + fr4_amber[1] * 0.034 * mask_translucency,
            fr4_tint[2] * 1.55 + fr4_amber[2] * 0.018 * mask_translucency,
        ],
        (0.50 + weave_tone).clamp(0.0, 1.0),
    );
    let fr4_col = [
        (fr4_col_base[0] * (1.0 + board_mottle * 0.10)).clamp(0.0, 1.0),
        (fr4_col_base[1] * (1.0 + board_mottle * 0.10)).clamp(0.0, 1.0),
        (fr4_col_base[2] * (1.0 + board_mottle * 0.10)).clamp(0.0, 1.0),
    ];

    // Copper under translucent solder mask (slightly warmer brushed glint).
    let cu_col = [
        (cu_tint[0] * (1.0 + board_mottle * 0.08 + center.weave_relief * 0.05)).clamp(0.0, 1.0),
        (cu_tint[1] * (1.0 + board_mottle * 0.08 + center.weave_relief * 0.05)).clamp(0.0, 1.0),
        (cu_tint[2] * (1.0 + board_mottle * 0.08 + center.weave_relief * 0.05)).clamp(0.0, 1.0),
    ];

    // Slight oxidation patina on exposed metals only (stronger on bare copper).
    let needs_ox = wear > 0.0 && (g.pad_sd < 0.0 || (g.via_outer_sd < 0.0 && g.drill_sd >= 0.0));
    let ox_amt = if needs_ox {
        let ox_noise = fbm2(x * 1650.0, y * 1650.0, seed_i.wrapping_add(307));
        let ox_sens = match p.finish {
            PadFinish::EnigGold => 0.18,
            PadFinish::HaslTin => 0.42,
            PadFinish::BareCopper => 0.85,
        };
        (wear * ox_sens * ss(0.42, 0.78, ox_noise + wear * 0.28)).clamp(0.0, 0.75)
    } else {
        0.0
    };
    let patina_col = if matches!(p.finish, PadFinish::BareCopper) {
        [0.19, 0.34, 0.26] // classic copper verdigris-bronze tarnish
    } else {
        [0.36, 0.33, 0.27]
    };

    // Determine primary physical layer ID & PBR properties in priority order.
    let mut albedo = fr4_col;
    let mut rough = (mask_rough_base + 0.04 * center.weave_resin + weave_aa_rough + wear * 0.10).clamp(0.06, 0.95);
    let mut metal = 0.0_f32;
    let mut open = (0.94 + 0.05 * center.weave_relief).clamp(0.0, 1.0);
    let mut glint = (0.04 + 0.05 * (1.0 - center.weave_resin) * k_weave).clamp(0.0, 1.0);
    let mut layer_id = LAYER_FR4;

    // Buried copper trace / ground pour under solder mask (still dielectric!).
    if g.copper_sd < 0.0 {
        let cu_t = 1.0 - ss(-aa * 1.2, 0.0, g.copper_sd);
        albedo = lerp3(albedo, cu_col, cu_t);
        rough = lerp1(rough, (mask_rough_base - 0.025 + weave_aa_rough * 0.5 + wear * 0.09).clamp(0.08, 0.90), cu_t);
        metal = 0.0;
        open = lerp1(open, 0.99, cu_t);
        glint = lerp1(glint, 0.12, cu_t);
        layer_id = LAYER_COPPER_UNDER_MASK;
    }

    // Silkscreen epoxy legend ink (raised dielectric over solder mask).
    if g.silk_sd < 0.0 && k_silk > 0.05 {
        let s_t = (1.0 - ss(-aa, 0.0, g.silk_sd)) * k_silk;
        let silk_col = lerp3([0.91, 0.92, 0.89], [0.80, 0.77, 0.68], wear * 0.45);
        albedo = lerp3(albedo, silk_col, s_t);
        rough = lerp1(rough, 0.52 + wear * 0.10, s_t);
        metal = lerp1(metal, 0.0, s_t);
        glint = lerp1(glint, 0.02, s_t);
        if s_t > 0.35 {
            layer_id = LAYER_SILKSCREEN;
        }
    }

    // Exposed metallic pad (ENIG gold / HASL tin / bare copper) with subtle micro-grain
    // and crevice bevel darkening along the pad-to-solder-mask seam.
    if g.pad_sd < 0.0 {
        let micro_grain = fbm2(x * 4200.0, y * 4200.0, seed_i.wrapping_add(211)) - 0.5;
        let pad_grain = fbm2(x * 9200.0, y * 9200.0, seed_i.wrapping_add(613)) - 0.5;
        let k_pg = keep(0.000045, px_safe);
        let fin_wave = match p.finish {
            PadFinish::HaslTin => (x * 9500.0 + y * 5200.0).sin() * 0.042 + pad_grain * 0.045 * k_pg,
            PadFinish::BareCopper => ((x * 3200.0 + y * 22000.0).sin() * 0.018 + micro_grain * 0.05 + pad_grain * 0.05) * (0.45 + 0.55 * k_pg),
            PadFinish::EnigGold => (micro_grain * 0.055 + pad_grain * 0.055) * (0.4 + 0.6 * k_pg),
        };
        let seam_ao = ss(0.0, 82.0e-6, -g.pad_sd);
        let mask_wall_ao = ss(0.0, 95.0e-6, -g.mask_open_sd);
        let edge_open = seam_ao.min(mask_wall_ao);
        let seam_darken = lerp1(0.76, 1.0, edge_open);
        let mut p_col = lerp3(pad_col_base, patina_col, ox_amt);
        p_col = [
            ((p_col[0] + fin_wave * 0.42) * seam_darken).clamp(0.0, 1.0),
            ((p_col[1] + fin_wave * 0.38) * seam_darken).clamp(0.0, 1.0),
            ((p_col[2] + fin_wave * 0.24) * seam_darken).clamp(0.0, 1.0),
        ];
        albedo = p_col;
        let grain_rough = (micro_grain.abs() * 0.065 + pad_grain.abs() * 0.055) * k_pg + (1.0 - k_pg) * 0.015;
        let seam_rough = (1.0 - edge_open) * 0.09;
        rough = (pad_rough_base + grain_rough + seam_rough + ox_amt * 0.38).clamp(0.09, 0.92);
        metal = (pad_metal_base - ox_amt * 0.45).clamp(0.0, 1.0);
        open = lerp1(0.56, 0.98, edge_open);
        glint = (0.85 * (1.0 - ox_amt) * lerp1(0.55, 1.0, edge_open)).clamp(0.0, 1.0);
        layer_id = LAYER_EXPOSED_PAD;
    } else if g.mask_open_sd < 0.0 && g.via_outer_sd >= 0.0 && g.drill_sd >= 0.0 {
        // Subtle crevice darkening inside the narrow recessed solder-mask clearance moat around pads.
        let moat_t = ss(-55.0e-6, 0.0, g.mask_open_sd);
        let moat_darken = lerp1(0.84, 0.72, 1.0 - (moat_t - 0.5).abs() * 2.0);
        albedo = [albedo[0] * moat_darken, albedo[1] * moat_darken, albedo[2] * moat_darken];
        open = lerp1(open, 0.68, 0.55);
    }

    // Plated-through via/THT annular barrel rim & inner lip.
    if g.via_outer_sd < 0.0 && g.drill_sd >= 0.0 {
        let ring_t = ss(0.0, 0.00010, g.drill_sd);
        let barrel_col = lerp3([0.74, 0.72, 0.66], pad_col_base, 0.45 + 0.55 * ring_t);
        albedo = lerp3(barrel_col, patina_col, ox_amt * 0.65);
        rough = (pad_rough_base + 0.04 + (1.0 - ring_t) * 0.14 + ox_amt * 0.32).clamp(0.10, 0.92);
        metal = (0.94 - ox_amt * 0.35).clamp(0.0, 1.0);
        open = lerp1(0.42, 0.96, ring_t);
        glint = (0.78 * ring_t * (1.0 - ox_amt * 0.6)).clamp(0.0, 1.0);
        layer_id = LAYER_VIA_BARREL;
    }

    // Drilled plated-through hole interior cavity.
    if g.drill_sd < 0.0 {
        let depth_t = (-g.drill_sd / 0.00014).clamp(0.0, 1.0);
        let wall_swirl = ((depth_t * 26.0).sin() * 0.5 + 0.5) * 0.05;
        let wall_col = [0.16 + wall_swirl, 0.12 + wall_swirl * 0.7, 0.08 + wall_swirl * 0.4];
        albedo = lerp3(wall_col, [0.015, 0.014, 0.013], ss(0.0, 0.55, depth_t));
        rough = lerp1(0.46, 0.92, depth_t);
        metal = lerp1(0.32, 0.0, depth_t);
        open = lerp1(0.14, 0.03, depth_t);
        glint = 0.02 * (1.0 - depth_t);
        layer_id = LAYER_VIA_DRILL_HOLE;
    }

    // DeepPCB defect layers: pinhole (only in solder mask), micro-scratch, mousebite, speck, or oxidation.
    if g.pinhole_sd < 0.0 && g.mask_open_sd > 0.0 && g.drill_sd >= 0.0 {
        // Pinhole through solder mask reveals bright raw copper or pale fiberglass.
        if g.copper_sd < 0.0 {
            albedo = [0.90, 0.50, 0.31];
            metal = 0.92;
            rough = 0.26;
            glint = 0.68;
        } else {
            albedo = [0.52, 0.44, 0.24];
            metal = 0.0;
            rough = 0.64;
            glint = 0.08;
        }
        open = 0.58;
        layer_id = LAYER_DEFECT;
    } else if g.scratch_sd < 0.0 && g.drill_sd >= 0.0 {
        // Sharp diagonal gouge exposing bright abraded copper or pale glass fiber.
        if g.copper_sd < 0.0 || g.pad_sd < 0.0 {
            albedo = [0.95, 0.62, 0.42];
            metal = 0.94;
            rough = 0.24;
            glint = 0.80;
        } else {
            albedo = [0.64, 0.58, 0.38];
            metal = 0.0;
            rough = 0.72;
            glint = 0.05;
        }
        open = 0.66;
        layer_id = LAYER_DEFECT;
    } else if g.bite_hit_sd < 0.0 && g.drill_sd >= 0.0 {
        // Mousebite nick where copper trace edge was etched away, revealing raw FR-4.
        albedo = [0.55, 0.46, 0.26];
        metal = 0.0;
        rough = 0.68;
        glint = 0.08;
        open = 0.72;
        layer_id = LAYER_DEFECT;
    } else if g.speck_sd < 0.0 && g.mask_open_sd > 0.0 && g.drill_sd >= 0.0 {
        // Stray spurious copper nodule in isolation moat.
        albedo = [0.89, 0.54, 0.36];
        metal = 0.93;
        rough = 0.29;
        glint = 0.60;
        open = 0.92;
        layer_id = LAYER_DEFECT;
    } else if ox_amt > 0.58 && (layer_id == LAYER_EXPOSED_PAD || layer_id == LAYER_VIA_BARREL) {
        layer_id = LAYER_DEFECT;
    }

    // Subtle moisture darkening & glossy film when wet > 0 (dielectric surfaces only).
    if wet > 0.0 {
        let diel = 1.0 - metal;
        albedo = [
            albedo[0] * (1.0 - 0.14 * wet * diel),
            albedo[1] * (1.0 - 0.14 * wet * diel),
            albedo[2] * (1.0 - 0.14 * wet * diel),
        ];
        rough = lerp1(rough, 0.06, wet * 0.78 * diel);
        glint = (glint + 0.18 * wet * diel).clamp(0.0, 1.0);
    }

    // Nearest structural signed distance (`> 0` inside pad/via/copper/silk feature).
    let nearest_sd = g
        .pad_sd
        .min(g.via_outer_sd)
        .min(g.drill_sd.abs())
        .min(g.copper_sd)
        .min(g.silk_sd);

    HoloSample {
        albedo,
        normal,
        rough: rough.clamp(0.05, 0.98),
        metal: metal.clamp(0.0, 1.0),
        height: center.height,
        edge_sdf: -nearest_sd,
        open: open.clamp(0.0, 1.0),
        glint: glint.clamp(0.0, 1.0),
        layer_id,
    }
}

/// Bake a square `n x n` `Material` patch covering `size_m x size_m` physical metres.
pub fn bake(p: &PcbParams, size_m: f32, n: usize) -> Material {
    let n = n.max(1);
    let px = size_m / n as f32;
    let mut albedo = vec![[0.0_f32; 3]; n * n];
    let mut height = vec![0.0_f32; n * n];
    let mut rough = vec![0.0_f32; n * n];
    if n < 16 {
        for j in 0..n {
            let y = ((j as f32 + 0.5) / n as f32 - 0.5) * size_m;
            for i in 0..n {
                let x = ((i as f32 + 0.5) / n as f32 - 0.5) * size_m;
                let s = look(p, x, y, px);
                let idx = j * n + i;
                albedo[idx] = s.albedo;
                height[idx] = s.height;
                rough[idx] = s.rough;
            }
        }
    } else {
        let threads = std::thread::available_parallelism().map(|c| c.get()).unwrap_or(4);
        let per = n.div_ceil(threads).max(1);
        std::thread::scope(|s| {
            for (ci, ((a_chunk, h_chunk), r_chunk)) in albedo
                .chunks_mut(per * n)
                .zip(height.chunks_mut(per * n))
                .zip(rough.chunks_mut(per * n))
                .enumerate()
            {
                s.spawn(move || {
                    for (ri, ((a_row, h_row), r_row)) in a_chunk
                        .chunks_mut(n)
                        .zip(h_chunk.chunks_mut(n))
                        .zip(r_chunk.chunks_mut(n))
                        .enumerate()
                    {
                        let j = ci * per + ri;
                        let y = ((j as f32 + 0.5) / n as f32 - 0.5) * size_m;
                        for i in 0..n {
                            let x = ((i as f32 + 0.5) / n as f32 - 0.5) * size_m;
                            let sample = look(p, x, y, px);
                            a_row[i] = sample.albedo;
                            h_row[i] = sample.height;
                            r_row[i] = sample.rough;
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
