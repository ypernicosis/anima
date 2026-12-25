//! Port of the two example material libraries:
//! - `examples/harbour/lib/mats/harbour.py` (containers, quay, sea, hull, crane paints, lamps...)
//! - `examples/village/lib/mats/winter.py` (snow, alp, timber, paints, plaster, windows, veil...)

use super::mats_util::*;
use super::*;

// =================================================================================================
// harbour.py
// =================================================================================================
fn fnoise(g: &G, scale: f32, vec: Option<V3>, detail: f32) -> f32 {
    let p = vec.unwrap_or(g.c.pos);
    noise(p, scale, detail, 0.5, 0.0)
}

fn hb_wetness(g: &G) -> f32 {
    let (x, y, _z) = (g.c.pos[0], g.c.pos[1], g.c.pos[2]);
    let v = [x, y * 0.45, 0.0];
    let a = fnoise(g, 0.075, Some(v), 1.0);
    let b = fnoise(g, 0.24, Some(v), 1.0);
    let c = fnoise(g, 1.4, Some(v), 1.0);
    let rut = 1.0 - smoothstep(0.02, 0.20, (frac((x + 13.5) / 2.45) - 0.5).abs());
    let here =
        (1.0 - smoothstep(62.0, 90.0, (x + 70.0).abs())) * (1.0 - smoothstep(330.0, 440.0, y));
    a * 0.72 + b * 0.22 + c * 0.02 + rut * 0.04 + (g.r - 0.5) * 0.02 - (1.0 - here) * 0.12
}

fn hb_cont(g: &G) -> Shade {
    const CONT: [C; 10] = [
        [0.235, 0.038, 0.022],
        [0.018, 0.050, 0.145],
        [0.060, 0.190, 0.330],
        [0.032, 0.125, 0.072],
        [0.430, 0.125, 0.018],
        [0.440, 0.430, 0.400],
        [0.130, 0.018, 0.020],
        [0.020, 0.150, 0.155],
        [0.330, 0.215, 0.050],
        [0.150, 0.160, 0.170],
    ];
    let v = g.metal_uv();
    let pick = g.rr(1.0);
    let mut col = CONT[0];
    for i in 1..CONT.len() {
        if pick > i as f32 / CONT.len() as f32 {
            col = CONT[i];
        }
    }
    let m = g.grime(5.1, Some(v), [0.0, 0.0]);
    let f = g.grime(0.9, Some(v), [0.0, 0.0]);
    let s = g.streak(4.0, Some(v));
    let rt = g.img("rust", v, map_tile("rust"), 1.0, [0.0, 0.0], 0.0);
    let (t, h, l) = (rt[0], rt[1], rt[2]);
    col = scale3(col, m[0] * 0.5 + 0.72 + (g.rr(3.0) - 0.5) * 0.30);
    col = mixc(
        col,
        [0.36, 0.35, 0.33],
        sat(ss(m[0], 0.45, 0.85) * 0.16 + g.rr(5.0) * 0.10),
    );
    let loss = sat(ss(l + (g.rr(4.0) - 0.5) * 0.22 + s[1] * 0.25, 0.70, 0.76));
    let halo = sat(s[1] * 0.9 + ss(l + s[1] * 0.2, 0.56, 0.72) * 0.30);
    let d = sat((ss(m[1], 0.46, 0.80) * 0.5 + ss(f[1], 0.5, 0.8) * 0.3 + s[0] * 0.8) * 0.62);
    col = mixc(col, [0.050, 0.046, 0.042], d * 0.75);
    col = mixc(col, [0.22, 0.10, 0.045], halo * 0.6);
    col = mixc(
        col,
        ramp(
            t,
            &[
                (0.2, [0.040, 0.018, 0.010]),
                (0.5, [0.125, 0.048, 0.020]),
                (0.85, [0.27, 0.125, 0.055]),
            ],
        ),
        loss,
    );
    Shade {
        col,
        rough: 0.42 + d * 0.25 + loss * 0.35 - g.flat * 0.20,
        bump: h * loss * 0.8 + m[0] * 0.2,
        bump_s: 0.004,
        spec: 0.5,
        ..Shade::default()
    }
}

fn hb_mark(g: &G) -> Shade {
    let v = g.metal_uv();
    let l = g.img("rust", v, map_tile("rust"), 1.0, [0.0, 0.0], 0.0)[2];
    let s = g.streak(4.0, Some(v));
    let col = mixc(
        [0.56, 0.55, 0.52],
        [0.10, 0.07, 0.05],
        sat(ss(l, 0.60, 0.74) * 0.9 + s[0] * 0.6),
    );
    Shade {
        col,
        rough: 0.5,
        ..Shade::default()
    }
}

fn hb_quay(g: &G) -> Shade {
    let w = g.wuv;
    let r = g.img("concrete", w, 4.6, 1.0, [0.0, 0.0], 0.61);
    let a = g.img("asphalt", w, map_tile("asphalt"), 1.0, [0.0, 0.0], 1.1);
    let k = hb_wetness(g);
    let pool = ss(k, 0.500, 0.600);
    let damp = ss(k, 0.34, 0.50);
    let t = g.grime(3.9, None, [0.0, 0.0]);
    let tone = r[0] * 0.7 + a[0] * 0.25 + (g.r - 0.5) * 0.26 + (t[0] - 0.5) * 0.25;
    let mut col = ramp(
        tone,
        &[
            (0.15, [0.040, 0.040, 0.040]),
            (0.5, [0.105, 0.102, 0.096]),
            (0.9, [0.200, 0.192, 0.178]),
        ],
    );
    col = mixc(
        col,
        [0.020, 0.019, 0.018],
        sat(r[2] * 0.6 + ss(t[1], 0.5, 0.8) * 0.55),
    );
    col = mixc(col, scale3(col, 0.42), damp);
    col = mixc(col, [0.022, 0.023, 0.024], pool * 0.70);
    let ripple = fnoise(g, 2.2, None, 3.0) * 0.5;
    let n = r[1] * (1.0 - pool) + ripple * pool * 0.05;
    Shade {
        col,
        rough: (fmix(0.46, 0.19, damp) + (r[0] - 0.5) * 0.10) * (1.0 - pool) + pool * 0.07,
        bump: n,
        bump_s: 0.006,
        spec: 0.5,
        ..Shade::default()
    }
}

fn hb_sea(g: &G) -> Shade {
    let (x, y, _z) = (g.c.pos[0], g.c.pos[1], g.c.pos[2]);
    let v = [x, y * 0.55, 0.0];
    let patch = ss(g.grime(140.0, None, [0.0, 0.0])[0], 0.36, 0.62);
    let slick = 1.0 - ss(g.grime(47.0, None, [0.0, 0.0])[1], 0.50, 0.70) * 0.75;
    let h = fnoise(g, 0.13, Some(v), 2.0) * 1.5
        + fnoise(g, 0.52, Some(v), 2.0) * (patch * 0.40 + 0.22) * slick
        + fnoise(g, 1.9, Some(v), 2.0) * 0.10 * slick;
    let near = mixc(
        [0.010, 0.020, 0.022],
        [0.022, 0.034, 0.032],
        g.grime(90.0, None, [0.0, 0.0])[0],
    );
    Shade {
        col: near,
        rough: 0.09 + patch * 0.06,
        bump: h,
        bump_s: 0.26,
        spec: 0.5,
        ..Shade::default()
    }
}

fn hb_hull(g: &G) -> Shade {
    let uv = g.c.uv;
    let (x, y, z) = (g.c.pos[0], g.c.pos[1], g.c.pos[2]);
    let m = g.grime(9.0, Some(uv), [0.0, 0.0]);
    let f = g.grime(2.1, Some(uv), [0.0, 0.0]);
    let s = g.img("streaks", uv, 7.0, 0.5, [0.0, 0.0], 0.0);
    let rt = g.img("rust", uv, map_tile("rust"), 1.0, [0.0, 0.0], 0.0);
    let l = rt[2];
    let _ = (x, y);
    let seam = smoothstep(0.4975, 0.4995, (frac(uv[0] / 9.6) - 0.5).abs()).max(smoothstep(
        0.490,
        0.498,
        (frac(uv[1] / 2.6) - 0.5).abs(),
    ));
    let pl = white3((uv[0] / 9.6).floor(), (uv[1] / 2.6).floor(), 3.0).0;
    let top = scale3(
        mixc(
            [0.225, 0.026, 0.017],
            [0.30, 0.060, 0.040],
            ss(m[0], 0.4, 0.8) * 0.6,
        ),
        pl * 0.22 + 0.86,
    );
    let boot = mixc([0.018, 0.018, 0.020], [0.060, 0.058, 0.050], m[0]);
    let mut col = mixc(boot, top, ss(z, -1.42, -1.34));
    let weep = sat(s[1] * 0.95 + ss(l + s[1] * 0.2, 0.60, 0.76) * 0.35);
    let d = sat(s[0] * 0.55 + ss(f[1], 0.5, 0.8) * 0.25 + (1.0 - ss(z, -2.9, -0.8)) * 0.55);
    col = mixc(col, [0.045, 0.040, 0.036], d * 0.75);
    col = mixc(col, [0.20, 0.085, 0.035], weep * 0.75);
    col = mixc(col, [0.06, 0.028, 0.020], seam * 0.75);
    let scuff = ss(
        fnoise(g, 0.5, Some([uv[0] * 0.25, uv[1] * 3.0, 1.0]), 4.0),
        0.56,
        0.70,
    ) * (1.0 - ss((z - 1.5).abs(), 1.2, 3.0));
    col = mixc(col, [0.33, 0.16, 0.13], scuff * 0.55);
    Shade {
        col,
        rough: 0.34 + d * 0.25 + weep * 0.3,
        bump: m[0] * 0.5 + f[0] * 0.03 - seam * 0.22,
        bump_s: 0.022,
        spec: 0.5,
        ..Shade::default()
    }
}

// =================================================================================================
// winter.py
// =================================================================================================
fn snow(g: &G, name: &str) -> Shade {
    let at = g.c.pos;
    let a = noise(at, 0.22, 4.0, 0.5, 0.0);
    let b = noise(at, 2.6, 5.0, 0.5, 0.0);
    let col = ramp(
        a * 0.7 + b * 0.3,
        &[(0.3, [0.66, 0.71, 0.79]), (0.7, [0.84, 0.865, 0.90])],
    );
    let w = noise(sp3(at, [1.0, 3.4, 1.0]), 0.85, 4.0, 0.5, 0.0);
    let fine = noise(at, 9.0, 3.0, 0.5, 0.0);
    Shade {
        col,
        rough: 0.62,
        spec: 0.25,
        bump: w * 0.75 + b * 0.2 + fine * 0.05,
        bump_s: if name == "snow" { 0.16 } else { 0.17 },
        ..Shade::default()
    }
}

#[inline]
fn sp3(p: V3, s: V3) -> V3 {
    [p[0] * s[0], p[1] * s[1], p[2] * s[2]]
}

fn snow_ground(g: &G, attrs: &ShadeAttrs) -> Shade {
    let at = g.c.pos;
    let a = noise(at, 0.16, 4.0, 0.5, 0.0);
    let b = noise(at, 1.7, 6.0, 0.5, 0.0);
    let c = noise(at, 7.0, 3.0, 0.5, 0.0);
    let d = attrs.lane;
    let col0 = ramp(
        a * 0.65 + b * 0.35,
        &[(0.3, [0.62, 0.675, 0.76]), (0.7, [0.83, 0.86, 0.90])],
    );
    let road = 1.0 - ss(d + (b - 0.5) * 0.5 + (a - 0.5) * 0.8, -0.10, 0.40);
    let dirt0 = ramp(
        b * 0.5 + c * 0.5,
        &[
            (0.33, [0.15, 0.135, 0.12]),
            (0.50, [0.33, 0.32, 0.315]),
            (0.68, [0.56, 0.58, 0.62]),
        ],
    );
    let track = ss((d + 1.35).abs() + (b - 0.5) * 0.25, 0.42, 0.12) * 0.65;
    let dirt = mixc(dirt0, [0.13, 0.115, 0.10], track);
    let foot = (1.0 - ss(d, 0.3, 4.5)) * ss(b, 0.50, 0.62) * 0.35;
    let mut col = mixc(mixc(col0, [0.50, 0.53, 0.58], foot), dirt, road * 0.92);
    let w = attrs.wood;
    col = mixc(col, [0.30, 0.335, 0.36], w * 0.65);
    let drift = noise(sp3(at, [1.0, 3.1, 1.0]), 0.42, 5.0, 0.5, 0.0);
    let h = fmix(drift * 1.2 + b * 0.12, b * 0.35 + c * 0.25, road);
    Shade {
        col,
        rough: fmix(0.66, 0.48, road),
        spec: 0.28,
        bump: h,
        bump_s: 0.30,
        ..Shade::default()
    }
}

fn alp(g: &G, attrs: &ShadeAttrs) -> Shade {
    let at = g.c.pos;
    let big = noise(at, 1.0 / 90.0, 7.0, 0.5, 0.0);
    let small = noise(at, 1.0 / 9.0, 8.0, 0.5, 0.0);
    let level = g.c.normal[2];
    let s = ss(
        level + (big - 0.5) * 0.55 + (small - 0.5) * 0.45,
        0.56,
        0.70,
    );
    let rock = ramp(
        big * 0.4 + small * 0.6,
        &[(0.3, [0.028, 0.028, 0.031]), (0.7, [0.145, 0.135, 0.125])],
    );
    let mut col = mixc(rock, [0.80, 0.83, 0.88], s);
    let tree = noise(at, 1.0 / 5.5, 3.0, 0.5, 0.0);
    let w = attrs.wood;
    let f = ss(w + (tree - 0.5) * 1.5 + (big - 0.5) * 0.8, 0.36, 0.52);
    let dark = ramp(
        tree,
        &[
            (0.35, [0.014, 0.021, 0.021]),
            (0.62, [0.046, 0.060, 0.060]),
            (0.80, [0.10, 0.12, 0.13]),
        ],
    );
    col = mixc(col, dark, f);
    Shade {
        col,
        rough: 0.8,
        spec: 0.15,
        bump: small + tree * f,
        bump_s: 2.2,
        ..Shade::default()
    }
}

fn winter_woods(name: &str, g: &G) -> Option<Shade> {
    let stops: &[(f32, C)] = match name {
        "timber_dark" => &[
            (0.05, [0.020, 0.011, 0.007]),
            (0.4, [0.060, 0.032, 0.018]),
            (0.65, [0.105, 0.058, 0.032]),
            (0.95, [0.17, 0.105, 0.065]),
        ],
        "timber_warm" => &[
            (0.05, [0.055, 0.026, 0.012]),
            (0.4, [0.150, 0.075, 0.034]),
            (0.65, [0.225, 0.122, 0.058]),
            (0.95, [0.31, 0.19, 0.105]),
        ],
        "timber_grey" => &[
            (0.05, [0.030, 0.027, 0.024]),
            (0.4, [0.090, 0.081, 0.071]),
            (0.65, [0.150, 0.137, 0.120]),
            (0.95, [0.24, 0.22, 0.20]),
        ],
        "shingle" => &[
            (0.05, [0.022, 0.018, 0.016]),
            (0.4, [0.060, 0.050, 0.044]),
            (0.65, [0.10, 0.085, 0.073]),
            (0.95, [0.17, 0.15, 0.13]),
        ],
        _ => return None,
    };
    let v = g.uvr(0.15, 0.23, 16.0, 10.0);
    let m = g.img("wood", v, map_tile("wood"), 1.0, [0.0, 0.0], 0.0);
    let gr = g.grime(5.3, Some(v), [0.0, 0.0]);
    let t = m[0] + (g.r - 0.5) * 0.42 + (gr[0] - 0.5) * 0.2;
    let col = scale3(ramp(t, stops), 1.0 - m[2] * 0.4);
    Some(Shade {
        col,
        rough: 0.82,
        bump: m[1],
        bump_s: 0.008,
        ..Shade::default()
    })
}

fn winter_paint(name: &str, g: &G) -> Option<Shade> {
    let c: C = match name {
        "carrot" => [0.55, 0.16, 0.02],
        "shutter_green" => [0.028, 0.085, 0.050],
        "shutter_red" => [0.17, 0.022, 0.016],
        "shutter_blue" => [0.035, 0.07, 0.12],
        "iron" => [0.02, 0.02, 0.022],
        "copper" => [0.10, 0.20, 0.17],
        _ => return None,
    };
    let m = g.grime(1.1, Some(g.c.uv), [0.0, 0.0]);
    let col = scale3(c, m[0] * 0.5 + 0.72 + (g.r - 0.5) * 0.25);
    Some(Shade {
        col,
        rough: 0.6,
        ..Shade::default()
    })
}

fn winter_win(g: &G) -> Shade {
    let u = g.c.uv[0];
    let v = g.c.uv[1];
    let r = g.r;
    let on = if g.rr(3.0) > 0.42 { 1.0 } else { 0.0 };
    let tone = ramp(
        g.rr(4.0),
        &[
            (0.0, [1.0, 0.33, 0.07]),
            (0.45, [1.0, 0.43, 0.12]),
            (0.8, [1.0, 0.52, 0.19]),
            (1.0, [1.0, 0.68, 0.38]),
        ],
    );
    let cur = if (u - 0.5).abs() > g.rr(5.0) * 0.22 + 0.24 {
        1.0
    } else {
        0.0
    };
    let fold = ((u * 46.0).sin() * 0.5 + 0.5) * 0.35 + 0.40;
    let half = if v > (1.05 - g.rr(6.0) * 0.45) && g.rr(7.0) > 0.6 {
        1.0
    } else {
        0.0
    };
    let n = noise([u * 2.2, v * 2.6, r * 91.0], 1.0, 2.0, 0.5, 0.0);
    let room = (v * 0.75 + 0.45) * (ss(n, 0.25, 0.7) * 0.8 + 0.35);
    let body = fmix(room, fold, cur);
    let body = fmix(body, 0.42, half);
    let lvl = g.rr(8.0).powi(2) * 1.15 + 0.22;
    Shade {
        col: [0.02, 0.024, 0.03],
        rough: 0.06,
        spec: 1.0,
        ior: 1.5,
        emit: tone,
        emit_s: on * body * lvl * 5.2,
        ..Shade::default()
    }
}

fn winter_veil(g: &G) -> Shade {
    let u0 = g.c.uv[0] + 3.4;
    let v = g.c.uv[1];
    let bend = noise([u0 * 0.35, v * 0.5, 3.1], 1.0, 3.0, 0.5, 0.0);
    let w = v + (bend - 0.5) * 1.5 - u0 * 0.10;
    let a = noise([u0 * 0.42, w * 2.3, 7.7], 1.0, 7.0, 0.5, 0.0);
    let b = noise([u0 * 1.7, w * 7.0, 1.2], 1.0, 6.0, 0.5, 0.0);
    let big = noise([u0 * 0.22, v * 0.5, 9.2], 1.0, 2.0, 0.5, 0.0);
    let m = ss((a * 0.72 + b * 0.28) + (big - 0.5) * 0.55, 0.47, 0.64) * 0.60 * ss(v, 0.0, 0.5);
    let col = ramp(
        a * 0.6 + b * 0.4 + (v - 1.8) * 0.06,
        &[
            (0.35, [1.0, 0.40, 0.30]),
            (0.60, [1.0, 0.55, 0.46]),
            (0.85, [0.80, 0.60, 0.70]),
        ],
    );
    Shade {
        col,
        rough: 0.5,
        spec: 0.0,
        alpha: m,
        emit: col,
        emit_s: 0.88,
        ..Shade::default()
    }
}

pub(super) fn try_shade(name: &str, g: &G, attrs: &ShadeAttrs) -> Option<Shade> {
    // harbour paints reuse base.paints with harbour.py's extra PAINTS rows
    match name {
        "hb_crane" => {
            return Some(super::paint_with(
                g,
                [0.030, 0.115, 0.27],
                0.36,
                0.20,
                0.34,
                0.10,
            ))
        }
        "hb_crane_white" => {
            return Some(super::paint_with(
                g,
                [0.56, 0.56, 0.53],
                0.40,
                0.26,
                0.42,
                0.0,
            ))
        }
        "hb_safety" => {
            return Some(super::paint_with(
                g,
                [0.60, 0.20, 0.02],
                0.40,
                0.18,
                0.35,
                0.05,
            ))
        }
        "hb_deck" => {
            return Some(super::paint_with(
                g,
                [0.10, 0.030, 0.022],
                0.50,
                0.34,
                0.55,
                0.10,
            ))
        }
        "hb_sheet" => {
            return Some(super::paint_with(
                g,
                [0.21, 0.25, 0.25],
                0.46,
                0.30,
                0.55,
                0.16,
            ))
        }
        _ => {}
    }
    if let Some(sh) = winter_woods(name, g) {
        return Some(sh);
    }
    if let Some(sh) = winter_paint(name, g) {
        return Some(sh);
    }
    let sh = match name {
        "hb_cont" => hb_cont(g),
        "hb_mark" => hb_mark(g),
        "hb_quay" => hb_quay(g),
        "hb_sea" => hb_sea(g),
        "hb_hull" => hb_hull(g),
        "hb_sodium" => Shade {
            col: [0.8, 0.8, 0.8],
            rough: 0.4,
            emit: [1.0, 0.50, 0.16],
            emit_s: 90.0,
            ..Shade::default()
        },
        "hb_flood" => Shade {
            col: [0.8, 0.8, 0.8],
            rough: 0.4,
            emit: [1.0, 0.80, 0.55],
            emit_s: 70.0,
            ..Shade::default()
        },
        "hb_head" => Shade {
            col: [0.8, 0.8, 0.8],
            rough: 0.4,
            emit: [1.0, 0.88, 0.70],
            emit_s: 60.0,
            ..Shade::default()
        },
        "hb_tail" => Shade {
            col: [0.8, 0.8, 0.8],
            rough: 0.4,
            emit: [1.0, 0.03, 0.01],
            emit_s: 14.0,
            ..Shade::default()
        },
        "hb_beacon" => Shade {
            col: [0.8, 0.8, 0.8],
            rough: 0.4,
            emit: [1.0, 0.35, 0.02],
            emit_s: 40.0,
            ..Shade::default()
        },
        "hb_cabin" => Shade {
            col: [0.8, 0.8, 0.8],
            rough: 0.4,
            emit: [1.0, 0.72, 0.40],
            emit_s: 5.0,
            ..Shade::default()
        },
        "hb_rope" => {
            let c = mixc(
                [0.20, 0.17, 0.11],
                [0.07, 0.06, 0.05],
                g.grime(1.3, Some(g.c.uv), [0.0, 0.0])[0],
            );
            Shade {
                col: c,
                rough: 0.9,
                ..Shade::default()
            }
        }
        "hb_hivis" => {
            let c = if g.rr(1.0) > 0.5 {
                [0.55, 0.62, 0.03]
            } else {
                [0.75, 0.22, 0.01]
            };
            Shade {
                col: c,
                rough: 0.7,
                ..Shade::default()
            }
        }
        "hb_cloth" => Shade {
            col: mixc([0.018, 0.022, 0.035], [0.05, 0.045, 0.04], g.rr(2.0)),
            rough: 0.9,
            ..Shade::default()
        },
        "hb_helmet" => {
            let c = if g.rr(3.0) > 0.6 {
                [0.65, 0.40, 0.02]
            } else {
                [0.70, 0.70, 0.68]
            };
            Shade {
                col: c,
                rough: 0.35,
                ..Shade::default()
            }
        }
        "hb_gull" => Shade {
            col: [0.52, 0.52, 0.50],
            rough: 0.7,
            ..Shade::default()
        },
        "hb_gull_tip" => Shade {
            col: [0.10, 0.10, 0.11],
            rough: 0.7,
            ..Shade::default()
        },
        "snow" | "snow_roof" => snow(g, name),
        "snow_ground" => snow_ground(g, attrs),
        "alp" => alp(g, attrs),
        "plaster" => {
            let a = g.grime(7.3, None, [0.0, 0.0]);
            let b = g.grime(2.1, None, [0.0, 0.0]);
            let col0 = ramp(
                g.r * 0.8 + a[0] * 0.2,
                &[
                    (0.0, [0.60, 0.55, 0.46]),
                    (0.35, [0.66, 0.64, 0.59]),
                    (0.6, [0.62, 0.50, 0.34]),
                    (0.8, [0.55, 0.36, 0.26]),
                    (1.0, [0.52, 0.54, 0.50]),
                ],
            );
            let col = mixc(col0, [0.25, 0.22, 0.19], sat(ss(b[1], 0.5, 0.85) * 0.3));
            Shade {
                col,
                rough: 0.85,
                bump: b[0],
                bump_s: 0.01,
                ..Shade::default()
            }
        }
        "plaster_white" => {
            let a = g.grime(7.3, None, [0.0, 0.0]);
            let b = g.grime(2.1, None, [0.0, 0.0]);
            let k = g.streak(8.0, None);
            let col0 = ramp(
                a[0],
                &[(0.2, [0.60, 0.58, 0.53]), (0.8, [0.74, 0.72, 0.67])],
            );
            let col = mixc(
                col0,
                [0.27, 0.25, 0.22],
                sat(ss(b[1], 0.5, 0.85) * 0.25 + k[0] * 0.35),
            );
            Shade {
                col,
                rough: 0.85,
                bump: b[0],
                bump_s: 0.01,
                ..Shade::default()
            }
        }
        "win" => winter_win(g),
        "lamp_glow" => Shade {
            col: [0.9, 0.8, 0.6],
            rough: 0.4,
            emit: [1.0, 0.50, 0.17],
            emit_s: 90.0,
            ..Shade::default()
        },
        "spruce" => {
            let n = noise(g.c.pos, 0.9, 2.0, 0.5, 0.0);
            let col = ramp(
                n * 0.6 + g.r * 0.4,
                &[(0.2, [0.010, 0.022, 0.014]), (0.8, [0.034, 0.060, 0.034])],
            );
            Shade {
                col,
                rough: 0.7,
                spec: 0.2,
                ..Shade::default()
            }
        }
        "bark" => Shade {
            col: ramp(
                g.r,
                &[(0.0, [0.035, 0.024, 0.018]), (1.0, [0.075, 0.055, 0.042])],
            ),
            rough: 0.9,
            ..Shade::default()
        },
        "ice" => Shade {
            col: [0.55, 0.66, 0.74],
            rough: 0.12,
            spec: 0.7,
            ..Shade::default()
        },
        "clock" => Shade {
            col: [0.75, 0.70, 0.58],
            rough: 0.5,
            emit: [1.0, 0.78, 0.50],
            emit_s: 0.9,
            ..Shade::default()
        },
        "gold" => Shade {
            col: [0.85, 0.55, 0.17],
            rough: 0.28,
            metal: 1.0,
            spec: 1.0,
            ..Shade::default()
        },
        "spire" => {
            let n = noise([g.c.uv[0], g.c.uv[1], 0.0], 3.2, 3.0, 0.5, 0.0);
            let col = ramp(
                g.r * 0.5 + n * 0.5,
                &[(0.25, [0.030, 0.026, 0.026]), (0.75, [0.095, 0.080, 0.072])],
            );
            Shade {
                col,
                rough: 0.75,
                ..Shade::default()
            }
        }
        "print" => Shade {
            col: [0.40, 0.44, 0.53],
            rough: 0.75,
            ..Shade::default()
        },
        "veil" => winter_veil(g),
        _ => return None,
    };
    Some(sh)
}
