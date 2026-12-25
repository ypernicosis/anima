//! Port of `source/lib/mats/street.py` (street/plaza ground, pavers, foliage, furniture paints,
//! cloths, glass, lights, poster and decals). All wear patterns are world-position driven.

use super::mats_util::*;
use super::*;

#[inline]
fn sn(p: V3, sc: f32, det: f32, rough: f32) -> f32 {
    noise(p, sc, det, rough, 0.0)
}

struct AsphaltBase {
    blot: f32,
    mid: f32,
    grain: f32,
    streak: f32,
    fine: f32,
    stones: C,
}

fn asphalt_base(g: &G) -> AsphaltBase {
    let p = g.c.pos;
    let uv = g.c.uv;
    let blot = sn(p, 0.11, 5.0, 0.6);
    let mid = sn(p, 0.8, 5.0, 0.65);
    let grain = sn(p, 22.0, 4.0, 0.75);
    let streak = noise([uv[0] * 1.5, uv[1] * 0.035, 0.0], 1.0, 5.0, 0.6, 0.0);
    let fine = noise([uv[0] * 7.0, uv[1] * 0.25, 0.0], 1.0, 3.0, 0.6, 0.0);
    let stones = voro3(p, 34.0, 0.0, 1.0, false).color;
    AsphaltBase {
        blot,
        mid,
        grain,
        streak,
        fine,
        stones,
    }
}

fn st_asphalt(g: &G) -> Shade {
    let p = g.c.pos;
    let a = asphalt_base(g);
    let t = a.blot * 0.55 + (a.streak * 0.5 + a.mid * 0.35);
    let mut c = mixc(
        [0.076, 0.074, 0.071],
        [0.268, 0.254, 0.224],
        remap(t, 0.52, 0.86, 0.0, 1.0),
    );
    c = mixc(
        c,
        [0.045, 0.044, 0.045],
        remap(a.fine, 0.52, 0.75, 0.0, 0.35),
    );
    let inner = mulmix_f(c, [0.02, 0.02, 0.021], 0.5);
    c = mixc(inner, c, remap(a.grain, 0.3, 0.75, 0.0, 0.55));
    c = blend_overlay(c, a.stones, 0.16);
    let crack = voro3(p, 0.62, 0.0, 1.0, false).edge;
    let hide = remap(sn(p, 0.23, 3.0, 0.55), 0.5, 0.62, 0.0, 1.0);
    let ck = remap(crack, 0.0, 0.022, 1.0, 0.0) * hide;
    c = mixc(c, [0.016, 0.015, 0.015], (ck * 0.85).clamp(0.0, 1.0));
    let h = a.grain * 0.4 + a.mid * 0.9 - ck;
    Shade {
        col: c,
        rough: remap(a.streak, 0.4, 0.7, 0.92, 0.6),
        spec: 0.4,
        bump: h,
        bump_s: 0.45 * 0.012,
        ..Shade::default()
    }
}

fn st_patch(g: &G) -> Shade {
    let a = asphalt_base(g);
    let gb = &a;
    let r = g.c.rnd;
    let mut base = mixc(
        [0.040, 0.039, 0.037],
        [0.140, 0.134, 0.121],
        remap(r, 0.05, 0.5, 0.0, 1.0),
    );
    base = mixc(base, [0.32, 0.30, 0.26], remap(r, 0.55, 0.97, 0.0, 1.0));
    let mut c = mixc(
        mulmix_f(base, [0.45, 0.45, 0.45], 0.55),
        base,
        remap(gb.mid, 0.3, 0.75, 0.0, 1.0),
    );
    let inner = mixc(base, [0.17, 0.16, 0.15], 0.5);
    c = mixc(c, inner, remap(gb.streak, 0.45, 0.7, 0.0, 0.5));
    let dark = mulmix_f(c, [0.02, 0.02, 0.02], 0.5);
    c = mixc(dark, c, remap(gb.grain, 0.3, 0.75, 0.0, 0.6));
    c = blend_overlay(c, gb.stones, 0.14);
    let h = gb.grain * 0.5 + gb.mid;
    Shade {
        col: c,
        rough: 0.85,
        spec: 0.35,
        bump: h,
        bump_s: 0.4 * 0.01,
        ..Shade::default()
    }
}

fn st_seal(g: &G) -> Shade {
    let p = g.c.pos;
    let n = sn(p, 3.0, 3.0, 0.55);
    Shade {
        col: mixc([0.012, 0.012, 0.013], [0.034, 0.033, 0.032], n),
        rough: remap(n, 0.35, 0.65, 0.3, 0.6),
        ..Shade::default()
    }
}

fn st_paint(g: &G, col: C, dirt: C, worn: f32) -> Shade {
    let p = g.c.pos;
    let r = g.c.rnd;
    let big = sn(p, 0.55, 3.0, 0.6);
    let mid = sn(p, 3.2, 5.0, 0.72);
    let fine = sn(p, 17.0, 5.0, 0.8);
    let crk = voro3(p, 6.5, 0.0, 1.0, false).edge;
    let mut w = big * 0.55 + mid * 0.6 + fine * 0.5;
    w -= r * 0.28;
    w -= remap(crk, 0.0, 0.05, 0.13, 0.0);
    let alpha = remap(w, worn, worn + 0.13, 0.0, 1.0);
    let mut c = mixc(col, dirt, remap(mid, 0.35, 0.7, 0.55, 0.0));
    c = mixc(c, [0.1, 0.1, 0.1], remap(fine, 0.4, 0.7, 0.25, 0.0));
    Shade {
        col: c,
        rough: 0.6,
        spec: 0.4,
        alpha,
        ..Shade::default()
    }
}

fn st_paint_tan(g: &G) -> Shade {
    let p = g.c.pos;
    let a = sn(p, 0.5, 4.0, 0.65);
    let s = voro3(p, 30.0, 0.0, 1.0, false).color;
    let b = sn(p, 9.0, 4.0, 0.7);
    let mut c = mixc(
        [0.17, 0.145, 0.115],
        [0.27, 0.235, 0.185],
        remap(a, 0.3, 0.7, 0.0, 1.0),
    );
    c = blend_overlay(c, s, 0.25);
    c = mixc(c, [0.07, 0.065, 0.06], remap(b, 0.55, 0.75, 0.0, 0.6));
    let h = sn(p, 40.0, 2.0, 0.55);
    Shade {
        col: c,
        rough: 0.9,
        bump: h,
        bump_s: 0.3 * 0.006,
        ..Shade::default()
    }
}

fn st_blob(g: &G) -> Shade {
    let p = g.c.pos;
    let uv = g.c.uv;
    let dx = uv[0] - 0.5;
    let dy = uv[1] - 0.5;
    let d = (dx * dx + dy * dy).sqrt() + (sn(p, 2.2, 5.0, 0.7) - 0.5) * 0.55;
    let mut a = remap(d, 0.08, 0.46, 1.0, 0.0) * remap(g.c.rnd, 0.0, 1.0, 0.35, 0.8);
    a *= remap(sn(p, 9.0, 4.0, 0.7), 0.3, 0.6, 0.45, 1.0);
    Shade {
        col: [0.017, 0.016, 0.016],
        rough: remap(g.c.rnd, 0.3, 1.0, 0.65, 0.35),
        alpha: a,
        ..Shade::default()
    }
}

fn st_slab(g: &G) -> Shade {
    let p = g.c.pos;
    let r = g.c.rnd;
    let a = sn(p, 0.35, 5.0, 0.62);
    let b = sn(p, 2.6, 5.0, 0.7);
    let f = sn(p, 26.0, 4.0, 0.75);
    let bl = sn(p, 0.9, 3.0, 0.6);
    let mut c = mixc([0.34, 0.295, 0.228], [0.60, 0.525, 0.405], r);
    c = mixc(c, [0.19, 0.176, 0.155], remap(r, 0.955, 0.965, 0.0, 1.0));
    c = mixc(c, [0.70, 0.645, 0.53], remap(r, 0.035, 0.03, 0.0, 1.0));
    c = mixc(c, [0.20, 0.172, 0.135], remap(a, 0.34, 0.60, 0.55, 0.0));
    c = mixc(c, [0.19, 0.165, 0.13], remap(b, 0.33, 0.58, 0.5, 0.0));
    c = mixc(c, [0.085, 0.08, 0.075], remap(bl, 0.6, 0.72, 0.0, 0.55));
    c = mixc(c, [0.09, 0.085, 0.08], remap(f, 0.35, 0.7, 0.35, 0.0));
    Shade {
        col: c,
        rough: remap(b, 0.3, 0.7, 0.7, 0.92),
        spec: 0.35,
        bump: b + f * 0.5,
        bump_s: 0.3 * 0.008,
        ..Shade::default()
    }
}

/// Blender Brick Texture: `(per-brick random grey colour, mortar mask 0..1)`.
fn brick_tex(uv: [f32; 2], w: f32, h: f32, gap: f32) -> (C, f32) {
    let row = (uv[1] / h).floor();
    let off = if (row as i64).rem_euclid(2) == 0 {
        0.0
    } else {
        0.5
    };
    let x = uv[0] / w + off;
    let bx = x.floor();
    let fx = frac(x) * w;
    let fy = frac(uv[1] / h) * h;
    let margin = fx.min(w - fx).min(fy).min(h - fy);
    let sm = gap * 0.2 * 0.5;
    let mortar = 1.0 - smoothstep(gap * 0.5 - sm, gap * 0.5 + sm, margin);
    let (v, _) = white_cell(bx, row, 71.0);
    let k = if v.is_finite() { v } else { 0.5 };
    ([k, k, k], mortar.clamp(0.0, 1.0))
}

fn st_bricks(g: &G, c1: C, c2: C, mortar: C, w: f32, h: f32, gap: f32, dirt: f32) -> Shade {
    let p = g.c.pos;
    let uv = g.c.uv;
    let r = g.c.rnd;
    let (kc, kfac) = brick_tex(uv, w, h, gap);
    let big = sn(p, 0.16, 5.0, 0.62);
    let mid = sn(p, 1.3, 5.0, 0.68);
    let fine = sn(p, 19.0, 3.0, 0.7);
    let mut c = mixc(c1, c2, lum(kc));
    let alt = mixc(c1, [0.20, 0.155, 0.135], 0.5);
    c = mixc(c, alt, remap(r, 0.0, 1.0, 0.0, 0.42));
    c = mixc(c, scale3(c1, 0.42), remap(mid, 0.35, 0.65, dirt, 0.0));
    c = mixc(c, [0.30, 0.225, 0.195], remap(big, 0.42, 0.68, 0.0, 0.45));
    c = mixc(
        c,
        [0.065, 0.052, 0.048],
        remap(sn(p, 0.7, 4.0, 0.6), 0.6, 0.72, 0.0, 0.6),
    );
    c = mixc(c, [0.07, 0.05, 0.045], remap(fine, 0.3, 0.6, 0.3, 0.0));
    c = mixc(c, mortar, kfac);
    let hgt = mid * 0.4 - kfac;
    Shade {
        col: c,
        rough: remap(mid, 0.3, 0.7, 0.62, 0.88),
        spec: 0.35,
        bump: hgt,
        bump_s: 0.5 * 0.006,
        ..Shade::default()
    }
}

fn st_bench_stone(g: &G) -> Shade {
    let p = g.c.pos;
    let r = g.c.rnd;
    let a = sn(p, 0.9, 5.0, 0.65);
    let b = sn(p, 14.0, 4.0, 0.7);
    let mut c = mixc([0.56, 0.42, 0.21], [0.70, 0.55, 0.30], r);
    c = mixc(c, [0.27, 0.215, 0.14], remap(a, 0.35, 0.62, 0.5, 0.0));
    c = mixc(c, [0.2, 0.16, 0.1], remap(b, 0.35, 0.6, 0.3, 0.0));
    Shade {
        col: c,
        rough: 0.7,
        bump: b,
        bump_s: 0.15 * 0.005,
        ..Shade::default()
    }
}

fn st_granite(g: &G) -> Shade {
    let p = g.c.pos;
    let r = g.c.rnd;
    let a = sn(p, 1.2, 5.0, 0.65);
    let b = voro3(p, 45.0, 0.0, 1.0, false).color;
    let mut c = mixc([0.24, 0.222, 0.19], [0.46, 0.425, 0.36], r);
    c = blend_overlay(c, b, 0.3);
    c = mixc(c, [0.09, 0.085, 0.08], remap(a, 0.35, 0.62, 0.65, 0.0));
    Shade {
        col: c,
        rough: 0.75,
        bump: sn(p, 30.0, 3.0, 0.55),
        bump_s: 0.25 * 0.004,
        ..Shade::default()
    }
}

fn st_iron(g: &G) -> Shade {
    let p = g.c.pos;
    let r = g.c.obj_rnd;
    let w = voro3(p, 15.0, 0.0, 0.0, true).f1;
    let n = sn(p, 6.0, 4.0, 0.65);
    let h = remap(w, 0.30, 0.40, 1.0, 0.0);
    let midc = mixc([0.085, 0.076, 0.068], [0.15, 0.138, 0.125], r);
    let mut c = mixc([0.030, 0.025, 0.021], midc, h);
    c = mixc(c, [0.10, 0.045, 0.022], remap(n, 0.5, 0.7, 0.0, 0.5));
    Shade {
        col: c,
        rough: remap(n, 0.3, 0.7, 0.38, 0.7),
        metal: 0.65,
        spec: 1.0,
        bump: h,
        bump_s: 0.8 * 0.012,
        ..Shade::default()
    }
}

fn st_tactile(g: &G) -> Shade {
    let p = g.c.pos;
    let uv = g.c.uv;
    let n = sn(p, 4.0, 4.0, 0.65);
    let v = voro2(uv, 16.0, 0.0, 0.0, false);
    let h = remap(v.f1, 0.2, 0.36, 1.0, 0.0);
    let mut c = mixc(
        [0.42, 0.10, 0.055],
        [0.12, 0.06, 0.045],
        remap(n, 0.35, 0.65, 0.65, 0.0),
    );
    // keep the red tactile tile readable
    c = [c[0], c[1], c[2]];
    Shade {
        col: c,
        rough: 0.7,
        bump: h,
        bump_s: 0.7 * 0.006,
        ..Shade::default()
    }
}

fn st_leaf(g: &G, dark: C, light: C, yellow: C, trans: f32) -> Shade {
    let p = g.c.pos;
    let r = g.c.rnd;
    let o = g.c.obj_rnd;
    let n = noise(p, 0.55, 2.0, 0.55, 0.0);
    let mut c = mixc(dark, light, r * 0.5 + o * 0.5);
    c = mixc(c, yellow, remap(n * 0.6 + o * 0.4, 0.55, 0.78, 0.0, 0.55));
    // Backfacing is not available in ShadeCtx; front face (back = 0)
    // c = g.mix(back*.3, c, (.35,.42,.25))
    let tcol = mixc(mul_col(c, [1.9, 2.0, 0.9]), yellow, 0.5);
    Shade {
        col: c,
        rough: 0.42,
        spec: 0.45,
        translucency: trans,
        translucent_col: tcol,
        ..Shade::default()
    }
}

fn st_cloth(g: &G, c: C) -> Shade {
    let p = g.c.pos;
    let n = sn(p, 3.0, 4.0, 0.6);
    let k = mixc(c, scale3(c, 0.5), remap(n, 0.35, 0.62, 0.3, 0.0));
    Shade {
        col: k,
        rough: 0.85,
        translucency: 0.35,
        translucent_col: k,
        ..Shade::default()
    }
}

fn st_pool(g: &G, sc: f32, full: f32, gone: f32) -> f32 {
    let uv = g.c.uv;
    let d = (uv[0] * uv[0] + uv[1] * uv[1]).sqrt();
    let shore = d + (sn(g.c.pos, sc, 5.0, 0.62) - 0.5) * 2.3;
    remap(shore, full, gone, 1.0, 0.0) * remap(d, 0.55, 0.79, 1.0, 0.0)
}

fn st_poster(g: &G) -> Shade {
    let uv = g.c.uv;
    let r = frac(g.c.rnd + g.c.obj_rnd);
    let (x, y) = (uv[0], uv[1]);
    let hue = |k: f32, col: C, sat_k: f32| hsv_adj(col, frac(r + k), sat_k, 1.0);
    let bx = |v: f32, lo: f32, hi: f32| {
        remap(v, lo - 0.004, lo + 0.004, 0.0, 1.0) * remap(v, hi - 0.004, hi + 0.004, 1.0, 0.0)
    };
    let mut c = mixc(
        hue(0.0, [0.50, 0.05, 0.04], 1.0),
        hue(0.08, [0.55, 0.16, 0.10], 1.0),
        y,
    );
    let cx = 0.3 + r * 0.4;
    let d = (x - cx).abs().powi(2) + (y - 0.42).abs().powi(2) * 2.6;
    c = mixc(
        c,
        hue(0.45, [0.55, 0.42, 0.18], 1.0),
        remap(d, 0.070, 0.074, 1.0, 0.0),
    );
    c = mixc(
        c,
        hue(0.6, [0.25, 0.04, 0.05], 1.0),
        remap(d, 0.020, 0.023, 1.0, 0.0),
    );
    for (y0, y1, x1) in [(0.80f32, 0.88f32, 0.88f32), (0.69, 0.76, 0.66)] {
        c = mixc(c, [0.75, 0.74, 0.70], bx(y, y0, y1) * bx(x, 0.10, x1));
    }
    c = mixc(c, [0.02, 0.02, 0.022], bx(y, -1.0, 0.09));
    c = mixc(c, [0.6, 0.6, 0.6], bx(y, 0.03, 0.06) * bx(x, 0.6, 0.92));
    Shade {
        col: c,
        rough: 0.15,
        emit: c,
        emit_s: 0.6,
        ..Shade::default()
    }
}

fn st_paint_row(name: &str) -> Option<C> {
    Some(match name {
        "st_c_red" => [0.42, 0.025, 0.018],
        "st_c_maroon" => [0.16, 0.022, 0.025],
        "st_c_blue" => [0.018, 0.07, 0.25],
        "st_c_usps" => [0.015, 0.045, 0.19],
        "st_c_green" => [0.018, 0.085, 0.04],
        "st_c_lime" => [0.36, 0.42, 0.05],
        "st_c_yellow" => [0.68, 0.40, 0.02],
        "st_c_orange" => [0.72, 0.16, 0.015],
        "st_c_white" => [0.70, 0.70, 0.68],
        "st_c_cream" => [0.60, 0.55, 0.43],
        "st_c_black" => [0.014, 0.014, 0.015],
        "st_c_grey" => [0.17, 0.175, 0.18],
        "st_c_teal" => [0.02, 0.20, 0.20],
        "st_c_brown" => [0.13, 0.07, 0.035],
        _ => return None,
    })
}

fn st_light_row(name: &str) -> Option<(C, f32)> {
    Some(match name {
        "st_e_red" => ([1.0, 0.05, 0.02], 14.0),
        "st_e_green" => ([0.05, 1.0, 0.45], 9.0),
        "st_e_amber" => ([1.0, 0.42, 0.04], 9.0),
        "st_e_walk" => ([1.0, 0.95, 0.85], 7.0),
        "st_e_hand" => ([1.0, 0.25, 0.03], 7.0),
        "st_e_warm" => ([1.0, 0.72, 0.42], 5.0),
        "st_e_off" => ([0.05, 0.01, 0.01], 0.2),
        _ => return None,
    })
}

pub(super) fn try_shade(name: &str, g: &G, _attrs: &ShadeAttrs) -> Option<Shade> {
    if let Some(c) = st_paint_row(name) {
        let p = g.c.pos;
        let n = sn(p, 5.0, 5.0, 0.68);
        let o = (g.c.obj_rnd - 0.5) * 0.3;
        let mut k = mixc(
            c,
            [c[0] * 0.35 + 0.02, c[1] * 0.35 + 0.02, c[2] * 0.35 + 0.02],
            remap(n, 0.38, 0.62, 0.38, 0.0),
        );
        k = mixc(k, [0.3, 0.29, 0.27], o.abs());
        return Some(Shade {
            col: k,
            rough: remap(n, 0.3, 0.7, 0.38, 0.58),
            coat: 0.25,
            coat_rough: 0.25,
            ..Shade::default()
        });
    }
    if let Some((c, e)) = st_light_row(name) {
        let col = scale3(c, 0.4);
        return Some(Shade {
            col,
            rough: 0.3,
            emit: c,
            emit_s: e,
            ..Shade::default()
        });
    }
    let sh = match name {
        "st_asphalt" => st_asphalt(g),
        "st_patch" => st_patch(g),
        "st_seal" => st_seal(g),
        "st_paint_white" => st_paint(g, [0.70, 0.70, 0.67], [0.36, 0.34, 0.30], 0.605),
        "st_paint_yellow" => st_paint(g, [0.66, 0.40, 0.045], [0.30, 0.21, 0.07], 0.605),
        "st_paint_tan" => st_paint_tan(g),
        "st_blob" => st_blob(g),
        "st_slab" => st_slab(g),
        "st_paver_red" => st_bricks(
            g,
            [0.29, 0.13, 0.088],
            [0.53, 0.285, 0.20],
            [0.085, 0.068, 0.06],
            0.205,
            0.102,
            0.008,
            0.5,
        ),
        "st_paver_dark" => st_bricks(
            g,
            [0.135, 0.072, 0.056],
            [0.225, 0.128, 0.10],
            [0.06, 0.052, 0.048],
            0.205,
            0.102,
            0.008,
            0.5,
        ),
        "st_paver_grey" => st_bricks(
            g,
            [0.22, 0.20, 0.165],
            [0.40, 0.36, 0.29],
            [0.08, 0.076, 0.072],
            0.62,
            0.31,
            0.010,
            0.4,
        ),
        "st_paver_hex" => st_bricks(
            g,
            [0.20, 0.182, 0.15],
            [0.36, 0.325, 0.27],
            [0.07, 0.067, 0.063],
            0.25,
            0.25,
            0.012,
            0.4,
        ),
        "st_wall_brick" => st_bricks(
            g,
            [0.26, 0.112, 0.07],
            [0.44, 0.215, 0.14],
            [0.22, 0.19, 0.17],
            0.21,
            0.072,
            0.009,
            0.45,
        ),
        "st_coping" => st_bricks(
            g,
            [0.38, 0.18, 0.115],
            [0.60, 0.335, 0.225],
            [0.17, 0.14, 0.125],
            0.30,
            0.105,
            0.009,
            0.3,
        ),
        "st_bench_stone" => st_bench_stone(g),
        "st_granite" => st_granite(g),
        "st_iron" => st_iron(g),
        "st_tactile" => st_tactile(g),
        "st_leaf" => st_leaf(
            g,
            [0.085, 0.140, 0.030],
            [0.290, 0.365, 0.115],
            [0.43, 0.46, 0.16],
            0.48,
        ),
        "st_leaf_hedge" => st_leaf(
            g,
            [0.015, 0.045, 0.010],
            [0.085, 0.155, 0.028],
            [0.17, 0.235, 0.05],
            0.28,
        ),
        "st_leaf_core" => {
            let c = mixc(
                [0.004, 0.009, 0.003],
                [0.020, 0.036, 0.010],
                sn(g.c.pos, 9.0, 4.0, 0.7),
            );
            Shade {
                col: c,
                rough: 1.0,
                ..Shade::default()
            }
        }
        "st_bark" => {
            let p = g.c.pos;
            let n = noise_s(p, 1.0, 1.0, 0.45, 7.0, 3.0, 0.5, 0.0);
            let m = sn(p, 30.0, 4.0, 0.7);
            let mut c = mixc(
                [0.085, 0.068, 0.05],
                [0.21, 0.185, 0.135],
                remap(n, 0.45, 0.5, 0.0, 1.0),
            );
            c = mixc(c, [0.33, 0.31, 0.235], remap(n, 0.56, 0.6, 0.0, 1.0));
            c = mixc(c, [0.04, 0.032, 0.025], remap(m, 0.3, 0.6, 0.45, 0.0));
            Shade {
                col: c,
                rough: 0.9,
                bump: n + m * 0.4,
                bump_s: 0.5 * 0.01,
                ..Shade::default()
            }
        }
        "st_cloth_red" => st_cloth(g, [0.55, 0.045, 0.045]),
        "st_cloth_white" => st_cloth(g, [0.78, 0.76, 0.72]),
        "st_cloth_blue" => st_cloth(g, [0.27, 0.33, 0.41]),
        "st_glass" => Shade {
            col: [0.03, 0.045, 0.045],
            rough: 0.04,
            spec: 0.8,
            transmission: 0.88,
            trans_col: [0.78, 0.87, 0.86],
            ior: 1.5,
            ..Shade::default()
        },
        "st_glass_dark" => Shade {
            col: mixc(
                [0.006, 0.008, 0.01],
                [0.03, 0.036, 0.042],
                sn(g.c.pos, 0.8, 2.0, 0.55),
            ),
            rough: 0.07,
            spec: 0.8,
            ..Shade::default()
        },
        "st_poster" => st_poster(g),
        "st_puddle" => Shade {
            col: [0.012, 0.012, 0.012],
            rough: 0.04,
            spec: 0.6,
            bump: sn(g.c.pos, 5.0, 2.0, 0.55),
            bump_s: 0.02 * 0.004,
            alpha: st_pool(g, 1.1, 0.34, 0.62),
            ..Shade::default()
        },
        "st_damp" => Shade {
            col: [0.030, 0.028, 0.026],
            rough: 0.36,
            spec: 0.4,
            alpha: st_pool(g, 1.1, 0.12, 0.62) * 0.52,
            ..Shade::default()
        },
        "st_text" => Shade {
            col: [0.80, 0.80, 0.78],
            rough: 0.5,
            ..Shade::default()
        },
        _ => return None,
    };
    Some(sh)
}
