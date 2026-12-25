//! Port of `source/lib/mats/vehicles.py` (car paint, boxes, trims, glass, lamps).
//! Object-space dust uses world position as stand-in for object coordinates; object colour,
//! brake-light alpha, indicator index and custom `metal`/`dirt` come from [`ShadeAttrs`].

use super::mats_util::*;
use super::*;

fn dust(g: &G, top: f32) -> (f32, f32) {
    let p = g.c.pos;
    let r = g.c.obj_rnd;
    let v = [p[0] + r * 37.0, p[1] + r * 91.0, p[2] + r * 13.0];
    let n = noise(v, 1.7, 5.0, 0.5, 0.0);
    let f = noise([v[0] * 3.0, v[1] * 3.0, v[2] * 14.0], 2.2, 4.0, 0.5, 0.0);
    let low = (1.0 - ss(p[2], 0.25, 1.05)) * (n * 0.9 + 0.25);
    let nz = g.c.normal[2];
    let d = sat(low * 0.8
        + ss(nz, 0.5, 1.0) * ss(n, 0.45, 0.80) * 0.17 * top
        + ss(f, 0.55, 0.8) * (1.0 - ss(nz, 0.3, 0.8)) * 0.22);
    (d, r)
}

fn veh_paint(g: &G, attrs: &ShadeAttrs, boxy: bool) -> Shade {
    let (d, r) = dust(g, if boxy { 2.2 } else { 1.0 });
    let objc = attrs.object_color.unwrap_or([0.7, 0.7, 0.7]);
    let m = attrs.metal;
    let k = attrs.dirt * 0.65 + 0.28;
    let mut col = scale3(objc, r * 0.10 + 0.93);
    col = mixc(col, [0.155, 0.140, 0.118], d * k);
    let coat = if boxy { 0.25 } else { sat(1.0 - d * k * 1.2) };
    Shade {
        col,
        rough: fmix(0.42, 0.30, m) + d * 0.35,
        metal: m * 0.62 * (1.0 - d * 0.8),
        coat,
        coat_rough: 0.06,
        spec: 0.5,
        ..Shade::default()
    }
}

fn veh_box(g: &G, name: &str) -> Shade {
    let (d, _r) = dust(g, if name == "veh_roofwhite" { 2.6 } else { 1.4 });
    let uv = g.c.uv;
    let s = g.grime(2.1, Some(uv), [0.0, 0.0]);
    let st = g.grime(0.7, Some([uv[0] * 0.3, uv[1]]), [0.0, 0.0]);
    let c: C = match name {
        "veh_white" => [0.74, 0.74, 0.72],
        "veh_roofwhite" => [0.78, 0.775, 0.75],
        "veh_alu" => [0.55, 0.56, 0.57],
        _ => [0.72, 0.20, 0.008],
    };
    let mut col = scale3(c, s[0] * 0.16 + 0.86 + (g.rr(2.0) - 0.5) * 0.05);
    let w = sat(ss(s[1], 0.5, 0.85) * 0.35 + ss(st[2], 0.6, 0.95) * 0.25 + d * 0.6);
    col = mixc(col, [0.17, 0.155, 0.135], w * 0.62);
    let metal = if name == "veh_alu" { 0.75 } else { 0.0 };
    Shade {
        col,
        rough: 0.36 + w * 0.3,
        metal,
        coat: 0.2,
        coat_rough: 0.06,
        spec: if metal > 0.0 { 1.0 } else { 0.5 },
        ..Shade::default()
    }
}

fn plain(g: &G, c: C, ro: f32, metal: f32, dust_k: f32, coat: f32) -> Shade {
    let (d, r) = dust(g, 1.2);
    let col = mixc(scale3(c, r * 0.2 + 0.9), [0.14, 0.127, 0.108], d * dust_k);
    Shade {
        col,
        rough: ro + d * 0.2,
        metal,
        coat,
        coat_rough: 0.06,
        spec: if metal >= 0.5 { 1.0 } else { 0.5 },
        ..Shade::default()
    }
}

fn plain_row(name: &str) -> Option<(C, f32, f32, f32, f32)> {
    // colour, roughness, metal, dust, coat
    Some(match name {
        "veh_trim" => ([0.018, 0.018, 0.019], 0.55, 0.0, 0.35, 0.0),
        "veh_gap" => ([0.004, 0.004, 0.004], 0.9, 0.0, 0.1, 0.0),
        "veh_black" => ([0.010, 0.010, 0.011], 0.18, 0.0, 0.3, 0.6),
        "veh_chrome" => ([0.72, 0.72, 0.73], 0.12, 1.0, 0.35, 0.0),
        "veh_rim" => ([0.42, 0.43, 0.45], 0.28, 0.9, 0.55, 0.0),
        "veh_rim_dark" => ([0.045, 0.046, 0.05], 0.35, 0.7, 0.4, 0.0),
        "veh_tyre" => ([0.016, 0.016, 0.017], 0.78, 0.0, 0.55, 0.0),
        "veh_steel" => ([0.16, 0.165, 0.17], 0.45, 0.8, 0.6, 0.0),
        "veh_under" => ([0.008, 0.008, 0.008], 0.9, 0.0, 0.3, 0.0),
        "veh_yellow" => ([0.80, 0.40, 0.012], 0.35, 0.0, 0.3, 0.6),
        "veh_red" => ([0.50, 0.022, 0.016], 0.33, 0.0, 0.3, 0.6),
        "veh_blue" => ([0.018, 0.075, 0.30], 0.33, 0.0, 0.3, 0.6),
        "veh_green" => ([0.03, 0.19, 0.075], 0.35, 0.0, 0.3, 0.5),
        "veh_cream" => ([0.62, 0.52, 0.35], 0.4, 0.0, 0.3, 0.4),
        "veh_navy" => ([0.012, 0.020, 0.055], 0.35, 0.0, 0.3, 0.6),
        "veh_int" => ([0.028, 0.027, 0.027], 0.75, 0.0, 0.0, 0.0),
        "veh_int_tan" => ([0.17, 0.115, 0.070], 0.65, 0.0, 0.0, 0.0),
        "veh_int_grey" => ([0.10, 0.10, 0.105], 0.75, 0.0, 0.0, 0.0),
        "veh_skin" => ([0.36, 0.20, 0.13], 0.55, 0.0, 0.0, 0.0),
        "veh_cloth_a" => ([0.05, 0.065, 0.10], 0.9, 0.0, 0.1, 0.0),
        "veh_cloth_b" => ([0.30, 0.29, 0.27], 0.9, 0.0, 0.1, 0.0),
        "veh_cloth_c" => ([0.33, 0.05, 0.035], 0.9, 0.0, 0.1, 0.0),
        "veh_denim" => ([0.035, 0.05, 0.085], 0.9, 0.0, 0.1, 0.0),
        "veh_wood" => ([0.22, 0.14, 0.075], 0.8, 0.0, 0.3, 0.0),
        "veh_ply" => ([0.36, 0.26, 0.15], 0.8, 0.0, 0.3, 0.0),
        _ => return None,
    })
}

fn veh_glass(g: &G, clear: bool) -> Shade {
    let t: C = if clear {
        [0.30, 0.34, 0.34]
    } else {
        [0.16, 0.17, 0.18]
    };
    let (d, _r) = dust(g, 0.8);
    let fa = d * 0.10 + 0.010;
    let col = mixc(t, [0.24, 0.23, 0.21], fa);
    Shade {
        col,
        rough: if clear { 0.13 } else { 0.025 },
        spec: 1.0,
        transmission: 0.92,
        trans_col: t,
        ior: 1.62,
        ..Shade::default()
    }
}

fn brake(attrs: &ShadeAttrs) -> f32 {
    attrs.object_alpha
}

fn idx_flag(attrs: &ShadeAttrs, k: i32) -> f32 {
    let i = attrs.object_index;
    if (i - k).abs() < 1 || (i - 3).abs() < 1 {
        1.0
    } else {
        0.0
    }
}

fn lamp_shade(base: C, emit: C, es: f32) -> Shade {
    Shade {
        col: base,
        rough: 0.12,
        coat: 1.0,
        coat_rough: 0.06,
        emit,
        emit_s: es,
        ..Shade::default()
    }
}

fn lamp_row(name: &str, attrs: &ShadeAttrs) -> Option<Shade> {
    let s = match name {
        "veh_lens" => lamp_shade([0.50, 0.52, 0.55], [0.8, 0.9, 1.0], 0.0),
        "veh_head" => lamp_shade([0.8, 0.8, 0.8], [1.0, 0.93, 0.82], 7.0),
        "veh_tail" => lamp_shade(
            [0.30, 0.006, 0.006],
            [1.0, 0.020, 0.010],
            brake(attrs) * 8.0 + 0.22,
        ),
        "veh_stop" => lamp_shade(
            [0.22, 0.006, 0.006],
            [1.0, 0.020, 0.010],
            brake(attrs) * 9.0,
        ),
        "veh_ind_l" => lamp_shade(
            [0.50, 0.16, 0.01],
            [1.0, 0.33, 0.02],
            idx_flag(attrs, 1) * 14.0,
        ),
        "veh_ind_r" => lamp_shade(
            [0.50, 0.16, 0.01],
            [1.0, 0.33, 0.02],
            idx_flag(attrs, 2) * 14.0,
        ),
        "veh_marker" => lamp_shade([0.50, 0.16, 0.01], [1.0, 0.36, 0.03], 0.8),
        "veh_taxi_lit" => lamp_shade([0.80, 0.78, 0.70], [1.0, 0.86, 0.55], 2.4),
        "veh_taxi_off" => lamp_shade([0.72, 0.70, 0.64], [1.0, 0.86, 0.55], 0.0),
        "veh_screen" => lamp_shade([0.02, 0.02, 0.02], [1.0, 0.42, 0.06], 3.5),
        "veh_dash" => lamp_shade([0.02, 0.02, 0.02], [0.35, 0.55, 1.0], 0.5),
        "veh_police_r" => lamp_shade([0.45, 0.01, 0.01], [1.0, 0.03, 0.02], 0.4),
        "veh_police_b" => lamp_shade([0.01, 0.04, 0.45], [0.03, 0.15, 1.0], 0.4),
        "veh_cabin" => lamp_shade([0.75, 0.78, 0.78], [0.95, 1.0, 0.96], 1.6),
        _ => return None,
    };
    Some(s)
}

pub(super) fn try_shade(name: &str, g: &G, attrs: &ShadeAttrs) -> Option<Shade> {
    if let Some((c, ro, metal, dust_k, coat)) = plain_row(name) {
        return Some(plain(g, c, ro, metal, dust_k, coat));
    }
    if let Some(s) = lamp_row(name, attrs) {
        return Some(s);
    }
    let sh = match name {
        "veh_paint" => veh_paint(g, attrs, false),
        "veh_paint_box" => veh_paint(g, attrs, true),
        "veh_white" | "veh_roofwhite" | "veh_alu" | "veh_orange" => veh_box(g, name),
        "veh_glass" => veh_glass(g, true),
        "veh_glass_tint" => veh_glass(g, false),
        _ => return None,
    };
    Some(sh)
}
