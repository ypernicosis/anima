// SPDX-License-Identifier: MPL-2.0
// Resolution-invariant procedural PBR Printed Circuit Board (PCB) shader.
// Self-contained exact WGSL twin of src/pcb.rs (`pcb_` prefix, zero bindings).

const PCB_LAYER_FR4: u32 = 0u;
const PCB_LAYER_COPPER_UNDER_MASK: u32 = 1u;
const PCB_LAYER_EXPOSED_PAD: u32 = 2u;
const PCB_LAYER_VIA_BARREL: u32 = 3u;
const PCB_LAYER_VIA_DRILL_HOLE: u32 = 4u;
const PCB_LAYER_SILKSCREEN: u32 = 5u;
const PCB_LAYER_DEFECT: u32 = 6u;

const PCB_MASK_EMERALD_GREEN: u32 = 0u;
const PCB_MASK_MATTE_BLACK: u32 = 1u;
const PCB_MASK_ROYAL_BLUE: u32 = 2u;
const PCB_MASK_CRIMSON_RED: u32 = 3u;

const PCB_FINISH_ENIG_GOLD: u32 = 0u;
const PCB_FINISH_HASL_TIN: u32 = 1u;
const PCB_FINISH_BARE_COPPER: u32 = 2u;

struct PcbParams {
    pitch_m: f32,
    trace_width_m: f32,
    mask: u32,
    finish: u32,
    defect_rate: f32,
    wear: f32,
    wet: f32,
    seed: u32,
}

struct PcbSample {
    albedo: vec3f,
    normal: vec3f,
    rough: f32,
    metal: f32,
    height: f32,
    edge_sdf: f32,
    open: f32,
    glint: f32,
    layer_id: u32,
}

struct PcbGeom {
    copper_sd: f32,
    pad_sd: f32,
    via_outer_sd: f32,
    drill_sd: f32,
    silk_sd: f32,
    pinhole_sd: f32,
    scratch_sd: f32,
    speck_sd: f32,
    bite_hit_sd: f32,
    mask_open_sd: f32,
}

struct PcbHeightEval {
    height: f32,
    weave_relief: f32,
    weave_resin: f32,
    geom: PcbGeom,
}

struct PcbMaskPalette {
    fr4_tint: vec3f,
    cu_tint: vec3f,
    rough_base: f32,
    translucency: f32,
}

struct PcbFinishPalette {
    albedo: vec3f,
    rough_base: f32,
    metal_base: f32,
}

fn pcb_ss(a: f32, b: f32, x: f32) -> f32 {
    let denom = b - a;
    if (abs(denom) < 1e-12) {
        return select(0.0, 1.0, x >= b);
    }
    let t = clamp((x - a) / denom, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn pcb_keep(w: f32, px: f32) -> f32 {
    return pcb_ss(1.0, 3.0, w / max(px, 1e-7));
}

fn pcb_hash3(x: i32, y: i32, z: i32) -> u32 {
    var h = u32(x) * 0x8da6b343u + u32(y) * 0xd8163841u + u32(z) * 0xcb1ab31fu;
    h ^= h >> 15u;
    h *= 0x2c1b3c6du;
    h ^= h >> 12u;
    h *= 0x297a2d39u;
    return h ^ (h >> 15u);
}

fn pcb_unit(h: u32) -> f32 {
    return f32(h >> 8u) / 16777216.0;
}

fn pcb_three(h: u32) -> vec3f {
    return vec3f(
        f32(h & 1023u) / 1023.0,
        f32((h >> 10u) & 1023u) / 1023.0,
        f32((h >> 20u) & 1023u) / 1023.0,
    );
}

fn pcb_norm3(v: vec3f) -> vec3f {
    let l = sqrt(dot(v, v));
    if (l < 1e-8) {
        return vec3f(0.0, 0.0, 1.0);
    }
    return v / l;
}

fn pcb_smin(a: f32, b: f32, k: f32) -> f32 {
    if (k <= 1e-9) {
        return min(a, b);
    }
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

fn pcb_sd_circle(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    return sqrt(dx * dx + dy * dy) - r;
}

fn pcb_sd_round_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let dx = abs(px - cx) - max(hx - r, 0.0);
    let dy = abs(py - cy) - max(hy - r, 0.0);
    let ox = max(dx, 0.0);
    let oy = max(dy, 0.0);
    return sqrt(ox * ox + oy * oy) + min(max(dx, dy), 0.0) - r;
}

fn pcb_sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = bax * bax + bay * bay;
    var h = 0.0;
    if (denom > 1e-12) {
        h = clamp((pax * bax + pay * bay) / denom, 0.0, 1.0);
    }
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    return sqrt(dx * dx + dy * dy);
}

fn pcb_sd_box_outline(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32, half_w: f32) -> f32 {
    return abs(pcb_sd_round_box(px, py, cx, cy, hx, hy, r)) - half_w;
}

fn pcb_sd_ring(px: f32, py: f32, cx: f32, cy: f32, r: f32, half_w: f32) -> f32 {
    return abs(pcb_sd_circle(px, py, cx, cy, r)) - half_w;
}

fn pcb_clamp01_finite(v: f32) -> f32 {
    return select(0.0, clamp(v, 0.0, 1.0), v == v && abs(v) <= 1.0e30);
}

fn pcb_value_noise_2d(x: f32, y: f32, seed: i32) -> f32 {
    if (!(x == x && y == y && abs(x) <= 1.0e30 && abs(y) <= 1.0e30)) {
        return 0.5;
    }
    let ix = floor(x);
    let iy = floor(y);
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let xi = i32(ix);
    let yi = i32(iy);
    let a = pcb_unit(pcb_hash3(xi, yi, seed));
    let b = pcb_unit(pcb_hash3(xi + 1, yi, seed));
    let c = pcb_unit(pcb_hash3(xi, yi + 1, seed));
    let d = pcb_unit(pcb_hash3(xi + 1, yi + 1, seed));
    return mix(mix(a, b, ux), mix(c, d, ux), uy);
}

fn pcb_fbm2(x: f32, y: f32, seed: i32) -> f32 {
    return pcb_value_noise_2d(x, y, seed) * 0.55
        + pcb_value_noise_2d(x * 2.07 + 13.7, y * 2.07 + 7.3, seed + 17) * 0.30
        + pcb_value_noise_2d(x * 4.19 + 3.1, y * 4.19 + 29.4, seed + 41) * 0.15;
}

fn pcb_eval_fr4_weave(x: f32, y: f32, px: f32, seed: i32) -> vec3f {
    let weave_pitch = 0.00024;
    let k = pcb_keep(weave_pitch, px);
    if (k <= 0.0) {
        return vec3f(0.0, 0.35, 0.0);
    }
    let u = x / weave_pitch;
    let v = y / weave_pitch;
    if (!(u == u && v == v && abs(u) <= 1.0e30 && abs(v) <= 1.0e30)) {
        return vec3f(0.0, 0.35, 0.0);
    }
    let iu = floor(u);
    let iv = floor(v);
    let fu = u - iu - 0.5;
    let fv = v - iv - 0.5;
    let parity = ((i32(iu) + i32(iv)) & 1) == 0;

    let warp_jit = (pcb_unit(pcb_hash3(i32(iu), 11, seed)) - 0.5) * 0.06;
    let weft_jit = (pcb_unit(pcb_hash3(19, i32(iv), seed)) - 0.5) * 0.06;

    let bw = 0.41;
    let cu = min(abs(fu + warp_jit) / bw, 1.0);
    let cv = min(abs(fv + weft_jit) / bw, 1.0);
    let prof_u = sqrt(max(1.0 - cu * cu, 0.0));
    let prof_v = sqrt(max(1.0 - cv * cv, 0.0));

    let pi = 3.14159265;
    let wave_u = max(cos(fv * pi), 0.0);
    let wave_v = max(cos(fu * pi), 0.0);

    var warp_h = 0.0;
    var weft_h = 0.0;
    if (parity) {
        warp_h = prof_u * (0.55 + 0.45 * wave_u);
        weft_h = prof_v * (0.18 + 0.38 * (1.0 - wave_v));
    } else {
        warp_h = prof_u * (0.18 + 0.38 * (1.0 - wave_u));
        weft_h = prof_v * (0.55 + 0.45 * wave_v);
    }

    let bundle_h = max(warp_h, weft_h);
    let resin = clamp(1.0 - pcb_ss(0.10, 0.55, bundle_h), 0.0, 1.0);

    let k_fil = pcb_keep(0.000042, px);
    let fil_coord = select(v, u, warp_h >= weft_h);
    let fil = (sin(fil_coord * 2.0 * pi * 5.0) * 0.5 + 0.5) * 0.14 * k_fil;

    let relief = ((bundle_h - 0.45) * 2.0 + fil * (1.0 - resin)) * k;
    return vec3f(relief, resin + (0.35 - resin) * (1.0 - k), k);
}

fn pcb_rotl32(v: u32, s: u32) -> u32 {
    return (v << s) | (v >> (32u - s));
}

fn pcb_eval_geometry(p: PcbParams, x: f32, y: f32) -> PcbGeom {
    let pitch = select(0.00254, clamp(p.pitch_m, 0.0005, 1.0), p.pitch_m == p.pitch_m && abs(p.pitch_m) <= 1.0e30);
    let tw_default = clamp(0.00022, 0.00005, pitch * 0.32);
    let tw = select(tw_default, clamp(p.trace_width_m, 0.00005, pitch * 0.32), p.trace_width_m == p.trace_width_m && abs(p.trace_width_m) <= 1.0e30);
    let hr = tw * 0.5;
    let td = hr * 1.9;
    let silk_hw = max(pitch * 0.028, 0.000055);
    let mask_clr = max(pitch * 0.024, 0.000048);
    let seed_i = i32(p.seed);

    let block_m = pitch * 8.0;
    let bx = floor(x / block_m);
    let by = floor(y / block_m);
    let mx = i32(bx);
    let my = i32(by);
    let lx = x - (bx + 0.5) * block_m;
    let ly = y - (by + 0.5) * block_m;

    let bh = pcb_hash3(mx, my, seed_i);
    let bh_f = pcb_three(bh);
    let quad_idx = u32((mx & 1) + 2 * (my & 1));
    let seed_rot = pcb_hash3(seed_i, 71, 13) & 3u;
    let tile_kind = (quad_idx + seed_rot) & 3u;

    let fx = select(-lx, lx, bh_f.x > 0.5);
    let fy = select(-ly, ly, bh_f.y > 0.5);

    var copper_sd = 1.0;
    var pad_sd = 1.0;
    var via_outer_sd = 1.0;
    var drill_sd = 1.0;
    var silk_sd = 1.0;
    var pour_sd = 1.0;

    let seam_y = block_m * 0.5;
    let seam_x = block_m * 0.5;
    let bus_sp = pitch * 0.30;
    var trunk_sd = 1.0;
    for (var k = 0; k < 3; k++) {
        let kf = f32(k);
        let off = seam_y - pitch * 0.42 - kf * bus_sp;
        let off_neg = -seam_y + pitch * 0.42 + kf * bus_sp;
        let jog = pitch * 0.14;
        let seg_a = pcb_sd_segment(lx, ly, -seam_x, off, -pitch * 0.9, off) - hr;
        let seg_b = pcb_sd_segment(lx, ly, -pitch * 0.9, off, -pitch * 0.9 + jog, off - jog) - hr;
        let seg_c = pcb_sd_segment(lx, ly, -pitch * 0.9 + jog, off - jog, pitch * 0.9 - jog, off - jog) - hr;
        let seg_d = pcb_sd_segment(lx, ly, pitch * 0.9 - jog, off - jog, pitch * 0.9, off) - hr;
        let seg_e = pcb_sd_segment(lx, ly, pitch * 0.9, off, seam_x, off) - hr;
        trunk_sd = min(trunk_sd, min(min(seg_a, seg_b), min(seg_c, min(seg_d, seg_e))));
        let seg_v = pcb_sd_segment(lx, ly, off_neg, -seam_y, off_neg, seam_y) - hr;
        trunk_sd = min(trunk_sd, seg_v);
    }
    copper_sd = min(copper_sd, trunk_sd);

    for (var sxi = 0; sxi < 2; sxi++) {
        let sx_f = select(-1.0, 1.0, sxi == 1);
        for (var syi = 0; syi < 2; syi++) {
            let sy_f = select(-1.0, 1.0, syi == 1);
            let vx = sx_f * (seam_x - pitch * 0.22);
            let vy = sy_f * (seam_y - pitch * 0.22);
            let vo = pcb_sd_circle(lx, ly, vx, vy, pitch * 0.135);
            let vd = pcb_sd_circle(lx, ly, vx, vy, pitch * 0.068);
            via_outer_sd = min(via_outer_sd, vo);
            drill_sd = min(drill_sd, vd);
            copper_sd = pcb_smin(copper_sd, vo, td * 0.6);
        }
    }

    if (tile_kind == 0u) {
        let body_half = pitch * 1.46;
        let pad_ring = pitch * 2.02;
        let pad_len = pitch * 0.44;
        let pad_wid = pitch * 0.15;
        let lead_pitch = pitch * 0.42;

        silk_sd = min(silk_sd, pcb_sd_box_outline(fx, fy, 0.0, 0.0, body_half, body_half, pitch * 0.10, silk_hw));
        silk_sd = min(silk_sd, pcb_sd_box_outline(fx, fy, 0.0, 0.0, body_half * 0.80, body_half * 0.80, pitch * 0.05, silk_hw * 0.7));
        silk_sd = min(silk_sd, pcb_sd_circle(fx, fy, -body_half + pitch * 0.36, -body_half + pitch * 0.36, pitch * 0.12));
        for (var b = 0; b < 4; b++) {
            let bx0 = -pitch * 0.68 + f32(b) * pitch * 0.38;
            silk_sd = min(silk_sd, pcb_sd_round_box(fx, fy, bx0, -pitch * 0.20, pitch * 0.12, silk_hw * 1.3, silk_hw * 0.4));
            if (b < 3) {
                silk_sd = min(silk_sd, pcb_sd_round_box(fx, fy, bx0 + pitch * 0.12, pitch * 0.24, pitch * 0.14, silk_hw * 1.1, silk_hw * 0.4));
            }
        }

        let center_die = pcb_sd_round_box(fx, fy, 0.0, 0.0, pitch * 0.92, pitch * 0.92, pitch * 0.08);
        copper_sd = min(copper_sd, center_die);

        for (var i = -3; i <= 3; i++) {
            let s = f32(i) * lead_pitch;
            let fan_out = pitch * 2.68 + f32(abs(i) & 1) * pitch * 0.34;
            let fan_lat = s * 1.24;

            let pl = pcb_sd_round_box(fx, fy, -pad_ring, s, pad_len, pad_wid, pitch * 0.04);
            pad_sd = min(pad_sd, pl);
            let tl = min(
                pcb_sd_segment(fx, fy, -pad_ring - pad_len * 0.4, s, -fan_out + pitch * 0.18, s),
                pcb_sd_segment(fx, fy, -fan_out + pitch * 0.18, s, -fan_out, fan_lat)
            ) - hr;
            copper_sd = pcb_smin(copper_sd, pl, td * 0.7);
            copper_sd = pcb_smin(copper_sd, tl, td * 0.55);
            let vl_o = pcb_sd_circle(fx, fy, -fan_out, fan_lat, pitch * 0.13);
            let vl_d = pcb_sd_circle(fx, fy, -fan_out, fan_lat, pitch * 0.062);
            via_outer_sd = min(via_outer_sd, vl_o);
            drill_sd = min(drill_sd, vl_d);
            copper_sd = pcb_smin(copper_sd, vl_o, td * 0.55);

            let pr = pcb_sd_round_box(fx, fy, pad_ring, s, pad_len, pad_wid, pitch * 0.04);
            pad_sd = min(pad_sd, pr);
            let tr = min(
                pcb_sd_segment(fx, fy, pad_ring + pad_len * 0.4, s, fan_out - pitch * 0.18, s),
                pcb_sd_segment(fx, fy, fan_out - pitch * 0.18, s, fan_out, fan_lat)
            ) - hr;
            copper_sd = pcb_smin(copper_sd, pr, td * 0.7);
            copper_sd = pcb_smin(copper_sd, tr, td * 0.55);
            let vr_o = pcb_sd_circle(fx, fy, fan_out, fan_lat, pitch * 0.13);
            let vr_d = pcb_sd_circle(fx, fy, fan_out, fan_lat, pitch * 0.062);
            via_outer_sd = min(via_outer_sd, vr_o);
            drill_sd = min(drill_sd, vr_d);
            copper_sd = pcb_smin(copper_sd, vr_o, td * 0.55);

            let pt = pcb_sd_round_box(fx, fy, s, -pad_ring, pad_wid, pad_len, pitch * 0.04);
            pad_sd = min(pad_sd, pt);
            let tt = min(
                pcb_sd_segment(fx, fy, s, -pad_ring - pad_len * 0.4, s, -fan_out + pitch * 0.18),
                pcb_sd_segment(fx, fy, s, -fan_out + pitch * 0.18, fan_lat, -fan_out)
            ) - hr;
            copper_sd = pcb_smin(copper_sd, pt, td * 0.7);
            copper_sd = pcb_smin(copper_sd, tt, td * 0.55);
            let vt_o = pcb_sd_circle(fx, fy, fan_lat, -fan_out, pitch * 0.13);
            let vt_d = pcb_sd_circle(fx, fy, fan_lat, -fan_out, pitch * 0.062);
            via_outer_sd = min(via_outer_sd, vt_o);
            drill_sd = min(drill_sd, vt_d);
            copper_sd = pcb_smin(copper_sd, vt_o, td * 0.55);

            let pb = pcb_sd_round_box(fx, fy, s, pad_ring, pad_wid, pad_len, pitch * 0.04);
            pad_sd = min(pad_sd, pb);
            let tb = min(
                pcb_sd_segment(fx, fy, s, pad_ring + pad_len * 0.4, s, fan_out - pitch * 0.18),
                pcb_sd_segment(fx, fy, s, fan_out - pitch * 0.18, fan_lat, fan_out)
            ) - hr;
            copper_sd = pcb_smin(copper_sd, pb, td * 0.7);
            copper_sd = pcb_smin(copper_sd, tb, td * 0.55);
            let vb_o = pcb_sd_circle(fx, fy, fan_lat, fan_out, pitch * 0.13);
            let vb_d = pcb_sd_circle(fx, fy, fan_lat, fan_out, pitch * 0.062);
            via_outer_sd = min(via_outer_sd, vb_o);
            drill_sd = min(drill_sd, vb_d);
            copper_sd = pcb_smin(copper_sd, vb_o, td * 0.55);
        }

        let p_tl = pcb_sd_round_box(fx, fy, -pitch * 2.85, -pitch * 2.85, pitch * 0.58, pitch * 0.58, pitch * 0.12);
        let p_br = pcb_sd_round_box(fx, fy, pitch * 2.85, pitch * 2.85, pitch * 0.58, pitch * 0.58, pitch * 0.12);
        pour_sd = min(pour_sd, min(p_tl, p_br));
    } else if (tile_kind == 1u) {
        var bus_sd = 1.0;
        for (var i = -3; i <= 3; i++) {
            let fi = f32(i);
            let y0 = fi * pitch * 0.34;
            let step = pitch * 0.65;
            let s1 = pcb_sd_segment(fx, fy, -seam_x, y0 - step, -pitch * 1.45, y0 - step) - hr;
            let s2 = pcb_sd_segment(fx, fy, -pitch * 1.45, y0 - step, -pitch * 0.15, y0 + step) - hr;
            let s3 = pcb_sd_segment(fx, fy, -pitch * 0.15, y0 + step, pitch * 1.55, y0 + step) - hr;
            let s4 = pcb_sd_segment(fx, fy, pitch * 1.55, y0 + step, pitch * 2.35, y0 - step * 0.25) - hr;
            let s5 = pcb_sd_segment(fx, fy, pitch * 2.35, y0 - step * 0.25, seam_x, y0 - step * 0.25) - hr;
            bus_sd = min(bus_sd, min(min(s1, s2), min(s3, min(s4, s5))));
        }
        copper_sd = min(copper_sd, bus_sd);

        let island_a = pcb_sd_round_box(fx, fy, -pitch * 1.75, pitch * 2.22, pitch * 1.55, pitch * 0.85, pitch * 0.16);
        let island_b = pcb_sd_round_box(fx, fy, pitch * 1.65, -pitch * 2.15, pitch * 1.55, pitch * 0.90, pitch * 0.16);
        pour_sd = min(pour_sd, min(island_a, island_b));

        for (var k = -2; k <= 2; k++) {
            let kf = f32(k);
            let va_x = -pitch * 1.75 + kf * pitch * 0.62;
            let va_y = pitch * 2.22;
            let vb_x = pitch * 1.65 + kf * pitch * 0.62;
            let vb_y = -pitch * 2.15;
            via_outer_sd = min(via_outer_sd, min(
                pcb_sd_circle(fx, fy, va_x, va_y, pitch * 0.145),
                pcb_sd_circle(fx, fy, vb_x, vb_y, pitch * 0.145)
            ));
            drill_sd = min(drill_sd, min(
                pcb_sd_circle(fx, fy, va_x, va_y, pitch * 0.072),
                pcb_sd_circle(fx, fy, vb_x, vb_y, pitch * 0.072)
            ));
        }

        for (var k = -1; k <= 1; k++) {
            let tx = f32(k) * pitch * 1.35;
            let ty = -pitch * 2.10;
            let tp = pcb_sd_circle(fx, fy, tx, ty, pitch * 0.20);
            pad_sd = min(pad_sd, tp);
            copper_sd = pcb_smin(copper_sd, tp, td * 0.6);
            silk_sd = min(silk_sd, pcb_sd_ring(fx, fy, tx, ty, pitch * 0.30, silk_hw * 0.9));
        }
        silk_sd = min(silk_sd, pcb_sd_segment(fx, fy, -pitch * 2.8, pitch * 1.20, -pitch * 0.4, pitch * 1.20) - silk_hw);
        for (var k = 0; k < 5; k++) {
            let kx = -pitch * 2.6 + f32(k) * pitch * 0.50;
            silk_sd = min(silk_sd, pcb_sd_segment(fx, fy, kx, pitch * 1.08, kx, pitch * 1.20) - silk_hw * 0.8);
        }
    } else if (tile_kind == 2u) {
        silk_sd = min(silk_sd, pcb_sd_box_outline(fx, fy, 0.0, -pitch * 0.95, pitch * 2.45, pitch * 1.15, pitch * 0.08, silk_hw));
        silk_sd = min(silk_sd, pcb_sd_circle(fx, fy, -pitch * 2.15, -pitch * 1.80, pitch * 0.11));

        for (var row = 0; row < 2; row++) {
            let py0 = -pitch * 1.45 + f32(row) * pitch;
            for (var col = 0; col < 4; col++) {
                let px0 = -pitch * 1.50 + f32(col) * pitch;
                var pad = 0.0;
                if (row == 0 && col == 0) {
                    pad = pcb_sd_round_box(fx, fy, px0, py0, pitch * 0.31, pitch * 0.31, pitch * 0.06);
                } else {
                    pad = pcb_sd_circle(fx, fy, px0, py0, pitch * 0.31);
                }
                let hole = pcb_sd_circle(fx, fy, px0, py0, pitch * 0.155);
                pad_sd = min(pad_sd, pad);
                via_outer_sd = min(via_outer_sd, pad);
                drill_sd = min(drill_sd, hole);
                copper_sd = pcb_smin(copper_sd, pad, td * 0.9);

                let esc_x = px0 + select(-pitch * 0.12, pitch * 0.28, row == 0);
                let esc_a = pcb_sd_segment(fx, fy, px0, py0, esc_x, py0 + pitch * 0.45) - hr;
                let esc_b = pcb_sd_segment(fx, fy, esc_x, py0 + pitch * 0.45, esc_x, pitch * 2.8) - hr;
                copper_sd = pcb_smin(copper_sd, min(esc_a, esc_b), td * 0.7);
            }
        }

        for (var c = 0; c < 4; c++) {
            let cx = -pitch * 1.80 + f32(c) * pitch * 1.20;
            let cy = pitch * 1.85;
            let p_l = pcb_sd_round_box(fx, fy, cx - pitch * 0.32, cy, pitch * 0.20, pitch * 0.24, pitch * 0.04);
            let p_r = pcb_sd_round_box(fx, fy, cx + pitch * 0.32, cy, pitch * 0.20, pitch * 0.24, pitch * 0.04);
            pad_sd = min(pad_sd, min(p_l, p_r));
            copper_sd = pcb_smin(copper_sd, min(p_l, p_r), td * 0.6);
            silk_sd = min(silk_sd, pcb_sd_box_outline(fx, fy, cx, cy, pitch * 0.58, pitch * 0.34, pitch * 0.04, silk_hw * 0.75));
        }
    } else {
        var mat_pour = pcb_sd_round_box(fx, fy, 0.0, 0.0, pitch * 3.05, pitch * 3.05, pitch * 0.22);
        let fid_x = -pitch * 1.95;
        let fid_y = -pitch * 1.95;
        let fid_clr = pcb_sd_circle(fx, fy, fid_x, fid_y, pitch * 0.72);
        mat_pour = max(mat_pour, -fid_clr);
        pour_sd = min(pour_sd, mat_pour);

        let fid_pad = pcb_sd_circle(fx, fy, fid_x, fid_y, pitch * 0.30);
        pad_sd = min(pad_sd, fid_pad);
        copper_sd = min(copper_sd, fid_pad);
        silk_sd = min(silk_sd, pcb_sd_ring(fx, fy, fid_x, fid_y, pitch * 0.80, silk_hw * 1.0));
        silk_sd = min(silk_sd, pcb_sd_segment(fx, fy, fid_x - pitch * 0.92, fid_y, fid_x - pitch * 0.58, fid_y) - silk_hw * 0.7);
        silk_sd = min(silk_sd, pcb_sd_segment(fx, fy, fid_x + pitch * 0.58, fid_y, fid_x + pitch * 0.92, fid_y) - silk_hw * 0.7);

        for (var r = -2; r <= 2; r++) {
            for (var c = -2; c <= 2; c++) {
                if (r <= -1 && c <= -1) {
                    continue;
                }
                let vx = f32(c) * pitch * 0.98 + pitch * 0.35;
                let vy = f32(r) * pitch * 0.98 + pitch * 0.35;
                let vo = pcb_sd_circle(fx, fy, vx, vy, pitch * 0.20);
                let vd = pcb_sd_circle(fx, fy, vx, vy, pitch * 0.095);
                via_outer_sd = min(via_outer_sd, vo);
                drill_sd = min(drill_sd, vd);
                if (((r + c) & 1) == 0) {
                    pad_sd = min(pad_sd, vo);
                }
                copper_sd = pcb_smin(copper_sd, vo, td * 0.6);
                if (c < 2 && ((r ^ c) & 1) == 0) {
                    let seg = pcb_sd_segment(fx, fy, vx, vy, vx + pitch * 0.98, vy) - hr * 0.9;
                    copper_sd = pcb_smin(copper_sd, seg, td * 0.5);
                }
            }
        }
        silk_sd = min(silk_sd, pcb_sd_box_outline(fx, fy, pitch * 0.35, pitch * 0.35, pitch * 2.52, pitch * 2.52, pitch * 0.14, silk_hw));
    }

    let moat = max(pitch * 0.085, 0.00014);
    let clearance = min(min(copper_sd, pad_sd), min(via_outer_sd, drill_sd)) - moat;
    let isolated_pour = max(pour_sd, -clearance);
    copper_sd = min(copper_sd, isolated_pour);

    let mask_open_sd = min(pad_sd, via_outer_sd) - mask_clr;

    let dr = pcb_clamp01_finite(p.defect_rate);
    var pinhole_sd = 1.0;
    var scratch_sd = 1.0;
    var speck_sd = 1.0;
    var bite_sd = 1.0;

    if (dr > 0.0) {
        let cell_m = pitch * 1.1;
        let cx = i32(floor(x / cell_m));
        let cy = i32(floor(y / cell_m));
        let ch = pcb_hash3(cx, cy, seed_i + 991);
        let rv = pcb_three(ch);
        let u = x - (f32(cx) + rv.x * 0.65 + 0.175) * cell_m;
        let v = y - (f32(cy) + rv.y * 0.65 + 0.175) * cell_m;

        if (rv.z < dr * 0.58) {
            let pr = pitch * (0.045 + 0.055 * pcb_unit(pcb_rotl32(ch, 7u)));
            pinhole_sd = pcb_sd_circle(u, v, 0.0, 0.0, pr);
        }

        let ch_b = pcb_hash3(cx, cy, seed_i + 1733);
        let rb = pcb_three(ch_b);
        if (rb.z < dr * 0.45) {
            let br = pitch * (0.05 + 0.045 * rb.x);
            bite_sd = pcb_sd_circle(u + (rb.x - 0.5) * pitch * 0.4, v + (rb.y - 0.5) * pitch * 0.4, 0.0, 0.0, br);
        }

        let ch_s = pcb_hash3(cx, cy, seed_i + 2417);
        let rs = pcb_three(ch_s);
        if (rs.z < dr * 0.25 && copper_sd > moat * 0.25) {
            let sr = pitch * (0.025 + 0.032 * rs.x);
            speck_sd = pcb_sd_circle(u - (rs.x - 0.5) * pitch * 0.35, v + (rs.y - 0.5) * pitch * 0.35, 0.0, 0.0, sr);
        }

        let sc_m = pitch * 2.5;
        let sx_i = i32(floor(x / sc_m));
        let sy_i = i32(floor(y / sc_m));
        let sh = pcb_hash3(sx_i, sy_i, seed_i + 3109);
        let sr = pcb_three(sh);
        if (sr.z < dr * 0.48) {
            let ang = sr.x * 3.14159265;
            let len = pitch * (0.65 + 1.15 * sr.y);
            let ca = cos(ang) * len * 0.5;
            let sa = sin(ang) * len * 0.5;
            let ox = (f32(sx_i) + 0.5) * sc_m + (sr.y - 0.5) * pitch * 0.9;
            let oy = (f32(sy_i) + 0.5) * sc_m + (sr.x - 0.5) * pitch * 0.9;
            let sc_w = max(pitch * 0.011, 0.000018);
            scratch_sd = pcb_sd_segment(x, y, ox - ca, oy - sa, ox + ca, oy + sa) - sc_w;
        }
    }

    var bite_hit_sd = 1.0;
    if (bite_sd < 0.0 && pad_sd > 0.0) {
        bite_hit_sd = max(copper_sd, bite_sd);
        copper_sd = max(copper_sd, -bite_sd);
    }

    let silk_clipped = max(max(silk_sd, -(mask_open_sd - pitch * 0.025)), -(drill_sd - pitch * 0.04));

    return PcbGeom(
        copper_sd,
        pad_sd,
        via_outer_sd,
        drill_sd,
        silk_clipped,
        pinhole_sd,
        scratch_sd,
        speck_sd,
        bite_hit_sd,
        mask_open_sd,
    );
}

fn pcb_eval_height(p: PcbParams, x: f32, y: f32, px: f32) -> PcbHeightEval {
    let g = pcb_eval_geometry(p, x, y);
    let seed_i = i32(p.seed);
    let weave = pcb_eval_fr4_weave(x, y, px, seed_i);
    let weave_relief = weave.x;
    let weave_resin = weave.y;

    let aa = max(px * 0.65, 3.5e-6);

    let h_fr4 = weave_relief * 6.0e-6;

    let cu_bevel = max(18.0e-6, aa);
    let cu_mask = 1.0 - pcb_ss(-cu_bevel, cu_bevel, g.copper_sd);
    let h_cu = cu_mask * 35.0e-6;

    let mask_lip_w = max(36.0e-6, aa);
    let over_mask = pcb_ss(-mask_lip_w, mask_lip_w, g.mask_open_sd);
    let mask_base = mix(22.0e-6, 15.0e-6, cu_mask);
    let rim_d = max(g.mask_open_sd, 0.0);
    let meniscus = exp(-rim_d / 65.0e-6) * 4.5e-6 * over_mask;
    let h_mask = (mask_base + meniscus) * over_mask;

    var h = h_fr4 * (1.0 - 0.72 * cu_mask) + h_cu + h_mask;

    let pad_w = max(10.0e-6, aa);
    let pad_mask = 1.0 - pcb_ss(-pad_w, pad_w, g.pad_sd);
    h = max(h, 38.0e-6 * pad_mask + h_fr4 * 0.12 * (1.0 - pad_mask));
    let k_pad_grain = pcb_keep(0.000045, px);
    if (pad_mask > 0.0 && k_pad_grain > 0.0) {
        let g_fine = pcb_fbm2(x * 5500.0, y * 5500.0, seed_i + 521) - 0.5;
        var fin_relief = (g_fine * 1.15 + sin(x * 2400.0 + y * 17000.0 + g_fine * 2.2) * 0.22) * 1.45e-6;
        if (p.finish == PCB_FINISH_HASL_TIN) {
            fin_relief = sin(x * 9500.0 + y * 5200.0 + g_fine * 1.4) * 0.85e-6 + g_fine * 1.1e-6;
        } else if (p.finish == PCB_FINISH_BARE_COPPER) {
            fin_relief = (g_fine * 0.95 + sin(x * 3200.0 + y * 22000.0 + g_fine * 1.6) * 0.35) * 1.35e-6;
        }
        h += fin_relief * pad_mask * k_pad_grain;
    }

    let barrel_w = max(16.0e-6, aa);
    let barrel_mask = 1.0 - pcb_ss(-barrel_w, barrel_w, g.via_outer_sd);
    let bore_mask = 1.0 - pcb_ss(-max(18.0e-6, aa), max(12.0e-6, aa), g.drill_sd);
    let rim_crown = exp(-max(g.drill_sd - 18.0e-6, 0.0) / 32.0e-6) * 5.0e-6 * barrel_mask * (1.0 - bore_mask);
    h += rim_crown;
    h = mix(h, -180.0e-6, bore_mask);

    let silk_w = max(8.0e-6, aa);
    let silk_mask = (1.0 - pcb_ss(-silk_w, silk_w, g.silk_sd)) * pcb_keep(0.00014, px);
    h += silk_mask * 12.0e-6;

    let pin_w = max(12.0e-6, aa);
    let pin_mask = 1.0 - pcb_ss(-pin_w, pin_w, g.pinhole_sd);
    let sc_w = max(6.0e-6, aa);
    let sc_mask = 1.0 - pcb_ss(-sc_w, sc_w, g.scratch_sd);
    let sp_w = max(10.0e-6, aa);
    let speck_mask = 1.0 - pcb_ss(-sp_w, sp_w, g.speck_sd);
    h -= pin_mask * 14.0e-6 * over_mask;
    h -= sc_mask * 15.0e-6;
    h += speck_mask * 22.0e-6 * (1.0 - cu_mask);

    return PcbHeightEval(h, weave_relief, weave_resin, g);
}

fn pcb_mask_palette(mask: u32) -> PcbMaskPalette {
    if (mask == PCB_MASK_MATTE_BLACK) {
        return PcbMaskPalette(vec3f(0.009, 0.010, 0.012), vec3f(0.028, 0.031, 0.036), 0.42, 0.16);
    }
    if (mask == PCB_MASK_ROYAL_BLUE) {
        return PcbMaskPalette(vec3f(0.005, 0.044, 0.165), vec3f(0.018, 0.168, 0.465), 0.19, 0.85);
    }
    if (mask == PCB_MASK_CRIMSON_RED) {
        return PcbMaskPalette(vec3f(0.115, 0.010, 0.009), vec3f(0.385, 0.030, 0.022), 0.21, 0.85);
    }
    return PcbMaskPalette(vec3f(0.007, 0.068, 0.025), vec3f(0.026, 0.285, 0.076), 0.20, 1.0);
}

fn pcb_finish_palette(finish: u32) -> PcbFinishPalette {
    if (finish == PCB_FINISH_HASL_TIN) {
        return PcbFinishPalette(vec3f(0.82, 0.85, 0.88), 0.23, 0.96);
    }
    if (finish == PCB_FINISH_BARE_COPPER) {
        return PcbFinishPalette(vec3f(0.92, 0.50, 0.32), 0.19, 0.97);
    }
    return PcbFinishPalette(vec3f(0.95, 0.67, 0.20), 0.19, 0.98);
}

fn pcb_look(p: PcbParams, x_in: f32, y_in: f32, px: f32) -> PcbSample {
    let x = select(0.0, clamp(x_in, -1.0e9, 1.0e9), x_in == x_in && abs(x_in) <= 1.0e30);
    let y = select(0.0, clamp(y_in, -1.0e9, 1.0e9), y_in == y_in && abs(y_in) <= 1.0e30);
    let px_safe = select(1.0e-3, clamp(px, 1.0e-7, 1.0e3), px == px && abs(px) <= 1.0e30);
    let seed_i = i32(p.seed);
    let wear = pcb_clamp01_finite(p.wear);
    let wet = pcb_clamp01_finite(p.wet);

    let center = pcb_eval_height(p, x, y, px_safe);
    let g = center.geom;

    let eps = max(px_safe * 0.35, 3.0e-6);
    let hx_p = pcb_eval_height(p, x + eps, y, px_safe).height;
    let hx_m = pcb_eval_height(p, x - eps, y, px_safe).height;
    let hy_p = pcb_eval_height(p, x, y + eps, px_safe).height;
    let hy_m = pcb_eval_height(p, x, y - eps, px_safe).height;
    let dhdx = (hx_p - hx_m) / (2.0 * eps);
    let dhdy = (hy_p - hy_m) / (2.0 * eps);
    let normal = pcb_norm3(vec3f(-dhdx, -dhdy, 1.0));

    let mp = pcb_mask_palette(p.mask);
    let fp = pcb_finish_palette(p.finish);

    let board_mottle = pcb_fbm2(x * 85.0, y * 85.0, seed_i + 101) - 0.5;
    let micro_grain = pcb_fbm2(x * 4200.0, y * 4200.0, seed_i + 211) - 0.5;
    let ox_noise = pcb_fbm2(x * 1650.0, y * 1650.0, seed_i + 307);

    let k_weave = pcb_keep(0.00024, px_safe);
    let weave_aa_rough = (1.0 - k_weave) * 0.085;

    let weave_tone = clamp(center.weave_relief * 0.24 + (1.0 - center.weave_resin) * 0.14, -0.25, 0.35);
    let fr4_amber = vec3f(0.68, 0.56, 0.28);
    let fr4_hi = mp.fr4_tint * 1.55 + fr4_amber * vec3f(0.042, 0.034, 0.018) * mp.translucency;
    let fr4_col_base = mix(mp.fr4_tint, fr4_hi, clamp(0.50 + weave_tone, 0.0, 1.0));
    let fr4_col = clamp(fr4_col_base * (1.0 + board_mottle * 0.10), vec3f(0.0), vec3f(1.0));

    let cu_col = clamp(
        mp.cu_tint * (1.0 + board_mottle * 0.08 + center.weave_relief * 0.05),
        vec3f(0.0),
        vec3f(1.0),
    );

    var ox_sens = 0.18;
    if (p.finish == PCB_FINISH_HASL_TIN) {
        ox_sens = 0.42;
    } else if (p.finish == PCB_FINISH_BARE_COPPER) {
        ox_sens = 0.85;
    }
    let ox_amt = clamp(wear * ox_sens * pcb_ss(0.42, 0.78, ox_noise + wear * 0.28), 0.0, 0.75);
    let patina_col = select(
        vec3f(0.36, 0.33, 0.27),
        vec3f(0.19, 0.34, 0.26),
        p.finish == PCB_FINISH_BARE_COPPER,
    );

    let aa = max(px_safe * 0.65, 3.5e-6);
    let k_silk = pcb_keep(0.00014, px_safe);

    var albedo = fr4_col;
    var rough = clamp(mp.rough_base + 0.04 * center.weave_resin + weave_aa_rough + wear * 0.10, 0.06, 0.95);
    var metal = 0.0;
    var open = clamp(0.94 + 0.05 * center.weave_relief, 0.0, 1.0);
    var glint = clamp(0.04 + 0.05 * (1.0 - center.weave_resin) * k_weave, 0.0, 1.0);
    var layer_id = PCB_LAYER_FR4;

    if (g.copper_sd < 0.0) {
        let cu_t = 1.0 - pcb_ss(-aa * 1.2, 0.0, g.copper_sd);
        albedo = mix(albedo, cu_col, cu_t);
        rough = mix(rough, clamp(mp.rough_base - 0.025 + weave_aa_rough * 0.5 + wear * 0.09, 0.08, 0.90), cu_t);
        metal = 0.0;
        open = mix(open, 0.99, cu_t);
        glint = mix(glint, 0.12, cu_t);
        layer_id = PCB_LAYER_COPPER_UNDER_MASK;
    }

    if (g.silk_sd < 0.0 && k_silk > 0.05) {
        let s_t = (1.0 - pcb_ss(-aa, 0.0, g.silk_sd)) * k_silk;
        let silk_col = mix(vec3f(0.91, 0.92, 0.89), vec3f(0.80, 0.77, 0.68), wear * 0.45);
        albedo = mix(albedo, silk_col, s_t);
        rough = mix(rough, 0.52 + wear * 0.10, s_t);
        metal = mix(metal, 0.0, s_t);
        glint = mix(glint, 0.02, s_t);
        if (s_t > 0.35) {
            layer_id = PCB_LAYER_SILKSCREEN;
        }
    }

    if (g.pad_sd < 0.0) {
        let pad_grain = pcb_fbm2(x * 9200.0, y * 9200.0, seed_i + 613) - 0.5;
        let k_pg = pcb_keep(0.000045, px_safe);
        var fin_wave = (micro_grain * 0.055 + pad_grain * 0.055) * (0.4 + 0.6 * k_pg);
        if (p.finish == PCB_FINISH_HASL_TIN) {
            fin_wave = sin(x * 9500.0 + y * 5200.0) * 0.042 + pad_grain * 0.045 * k_pg;
        } else if (p.finish == PCB_FINISH_BARE_COPPER) {
            fin_wave = (sin(x * 3200.0 + y * 22000.0) * 0.018 + micro_grain * 0.05 + pad_grain * 0.05) * (0.45 + 0.55 * k_pg);
        }
        let seam_ao = pcb_ss(0.0, 82.0e-6, -g.pad_sd);
        let mask_wall_ao = pcb_ss(0.0, 95.0e-6, -g.mask_open_sd);
        let edge_open = min(seam_ao, mask_wall_ao);
        let seam_darken = mix(0.76, 1.0, edge_open);
        let p_col = mix(fp.albedo, patina_col, ox_amt);
        albedo = clamp((p_col + vec3f(fin_wave * 0.42, fin_wave * 0.38, fin_wave * 0.24)) * seam_darken, vec3f(0.0), vec3f(1.0));
        let grain_rough = (abs(micro_grain) * 0.065 + abs(pad_grain) * 0.055) * k_pg + (1.0 - k_pg) * 0.015;
        let seam_rough = (1.0 - edge_open) * 0.09;
        rough = clamp(fp.rough_base + grain_rough + seam_rough + ox_amt * 0.38, 0.09, 0.92);
        metal = clamp(fp.metal_base - ox_amt * 0.45, 0.0, 1.0);
        open = mix(0.56, 0.98, edge_open);
        glint = clamp(0.85 * (1.0 - ox_amt) * mix(0.55, 1.0, edge_open), 0.0, 1.0);
        layer_id = PCB_LAYER_EXPOSED_PAD;
    } else if (g.mask_open_sd < 0.0 && g.via_outer_sd >= 0.0 && g.drill_sd >= 0.0) {
        let moat_t = pcb_ss(-55.0e-6, 0.0, g.mask_open_sd);
        let moat_darken = mix(0.84, 0.72, 1.0 - abs(moat_t - 0.5) * 2.0);
        albedo *= moat_darken;
        open = mix(open, 0.68, 0.55);
    }

    if (g.via_outer_sd < 0.0 && g.drill_sd >= 0.0) {
        let ring_t = pcb_ss(0.0, 0.00010, g.drill_sd);
        let barrel_col = mix(vec3f(0.74, 0.72, 0.66), fp.albedo, 0.45 + 0.55 * ring_t);
        albedo = mix(barrel_col, patina_col, ox_amt * 0.65);
        rough = clamp(fp.rough_base + 0.04 + (1.0 - ring_t) * 0.14 + ox_amt * 0.32, 0.10, 0.92);
        metal = clamp(0.94 - ox_amt * 0.35, 0.0, 1.0);
        open = mix(0.42, 0.96, ring_t);
        glint = clamp(0.78 * ring_t * (1.0 - ox_amt * 0.6), 0.0, 1.0);
        layer_id = PCB_LAYER_VIA_BARREL;
    }

    if (g.drill_sd < 0.0) {
        let depth_t = clamp(-g.drill_sd / 0.00014, 0.0, 1.0);
        let wall_swirl = (sin(depth_t * 26.0) * 0.5 + 0.5) * 0.05;
        let wall_col = vec3f(0.16 + wall_swirl, 0.12 + wall_swirl * 0.7, 0.08 + wall_swirl * 0.4);
        albedo = mix(wall_col, vec3f(0.015, 0.014, 0.013), pcb_ss(0.0, 0.55, depth_t));
        rough = mix(0.46, 0.92, depth_t);
        metal = mix(0.32, 0.0, depth_t);
        open = mix(0.14, 0.03, depth_t);
        glint = 0.02 * (1.0 - depth_t);
        layer_id = PCB_LAYER_VIA_DRILL_HOLE;
    }

    if (g.pinhole_sd < 0.0 && g.mask_open_sd > 0.0 && g.drill_sd >= 0.0) {
        if (g.copper_sd < 0.0) {
            albedo = vec3f(0.90, 0.50, 0.31);
            metal = 0.92;
            rough = 0.26;
            glint = 0.68;
        } else {
            albedo = vec3f(0.52, 0.44, 0.24);
            metal = 0.0;
            rough = 0.64;
            glint = 0.08;
        }
        open = 0.58;
        layer_id = PCB_LAYER_DEFECT;
    } else if (g.scratch_sd < 0.0 && g.drill_sd >= 0.0) {
        if (g.copper_sd < 0.0 || g.pad_sd < 0.0) {
            albedo = vec3f(0.95, 0.62, 0.42);
            metal = 0.94;
            rough = 0.24;
            glint = 0.80;
        } else {
            albedo = vec3f(0.64, 0.58, 0.38);
            metal = 0.0;
            rough = 0.72;
            glint = 0.05;
        }
        open = 0.66;
        layer_id = PCB_LAYER_DEFECT;
    } else if (g.bite_hit_sd < 0.0 && g.drill_sd >= 0.0) {
        albedo = vec3f(0.55, 0.46, 0.26);
        metal = 0.0;
        rough = 0.68;
        glint = 0.08;
        open = 0.72;
        layer_id = PCB_LAYER_DEFECT;
    } else if (g.speck_sd < 0.0 && g.mask_open_sd > 0.0 && g.drill_sd >= 0.0) {
        albedo = vec3f(0.89, 0.54, 0.36);
        metal = 0.93;
        rough = 0.29;
        glint = 0.60;
        open = 0.92;
        layer_id = PCB_LAYER_DEFECT;
    } else if (ox_amt > 0.58 && (layer_id == PCB_LAYER_EXPOSED_PAD || layer_id == PCB_LAYER_VIA_BARREL)) {
        layer_id = PCB_LAYER_DEFECT;
    }

    if (wet > 0.0) {
        let diel = 1.0 - metal;
        albedo *= (1.0 - 0.14 * wet * diel);
        rough = mix(rough, 0.06, wet * 0.78 * diel);
        glint = clamp(glint + 0.18 * wet * diel, 0.0, 1.0);
    }

    let nearest_sd = min(
        min(g.pad_sd, g.via_outer_sd),
        min(abs(g.drill_sd), min(g.copper_sd, g.silk_sd)),
    );

    return PcbSample(
        albedo,
        normal,
        clamp(rough, 0.05, 0.98),
        clamp(metal, 0.0, 1.0),
        center.height,
        -nearest_sd,
        clamp(open, 0.0, 1.0),
        clamp(glint, 0.0, 1.0),
        layer_id,
    );
}
