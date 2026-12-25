//! Port of `source/lib/mats/people.py` (crowd cloth, skin, hair, shoes, plain accessories,
//! birds and litter). Per-instance colours come from [`ShadeAttrs`] when supplied; otherwise a
//! deterministic wardrobe palette keyed on `obj_rnd` stands in for the instancer attributes.

use super::mats_util::*;
use super::*;

const OUT_PAL: &[C] = &[
    [0.016, 0.016, 0.018],
    [0.045, 0.046, 0.050],
    [0.016, 0.024, 0.060],
    [0.15, 0.155, 0.16],
    [0.40, 0.40, 0.39],
    [0.37, 0.225, 0.115],
    [0.095, 0.098, 0.045],
    [0.60, 0.53, 0.41],
    [0.14, 0.018, 0.026],
    [0.10, 0.055, 0.032],
    [0.70, 0.69, 0.66],
    [0.065, 0.115, 0.215],
    [0.50, 0.030, 0.028],
    [0.62, 0.17, 0.025],
    [0.03, 0.19, 0.07],
    [0.28, 0.42, 0.58],
];
const IN_PAL: &[C] = &[
    [0.70, 0.69, 0.66],
    [0.40, 0.40, 0.39],
    [0.28, 0.42, 0.58],
    [0.016, 0.016, 0.018],
    [0.045, 0.046, 0.050],
    [0.60, 0.53, 0.41],
];
const BOT_PAL: &[C] = &[
    [0.022, 0.035, 0.075],
    [0.065, 0.115, 0.215],
    [0.016, 0.016, 0.018],
    [0.21, 0.29, 0.39],
    [0.045, 0.046, 0.050],
    [0.33, 0.265, 0.165],
    [0.15, 0.155, 0.16],
    [0.46, 0.42, 0.35],
    [0.095, 0.098, 0.045],
    [0.10, 0.055, 0.032],
];
const SHOE_PAL: &[C] = &[
    [0.016, 0.016, 0.018],
    [0.045, 0.046, 0.050],
    [0.10, 0.055, 0.032],
    [0.37, 0.225, 0.115],
    [0.40, 0.40, 0.39],
    [0.70, 0.69, 0.66],
];
const HAIR_PAL: &[C] = &[
    [0.010, 0.008, 0.007],
    [0.018, 0.011, 0.008],
    [0.045, 0.023, 0.012],
    [0.10, 0.050, 0.022],
    [0.30, 0.18, 0.07],
    [0.16, 0.045, 0.015],
    [0.33, 0.33, 0.32],
];
const SKIN_PAL: &[C] = &[
    [0.58, 0.36, 0.25],
    [0.50, 0.30, 0.20],
    [0.42, 0.235, 0.145],
    [0.32, 0.165, 0.095],
    [0.20, 0.095, 0.052],
    [0.105, 0.050, 0.030],
    [0.065, 0.032, 0.021],
];

fn fallback_color(g: &G, pal: &[C], seed: f32) -> C {
    let key = frac(g.c.obj_rnd * 7.317 + g.c.rnd * 0.013 + seed);
    let base = pick_palette(key, pal);
    let k = 0.80 + 0.42 * frac(key * 31.7 + seed * 1.3);
    [
        (base[0] * k).clamp(0.01, 0.80),
        (base[1] * k).clamp(0.01, 0.80),
        (base[2] * k).clamp(0.01, 0.80),
    ]
}

fn inst(g: &G, opt: Option<C>, pal: &[C], seed: f32) -> C {
    opt.unwrap_or_else(|| fallback_color(g, pal, seed))
}

fn cloth(
    g: &G,
    attrs: &ShadeAttrs,
    c: C,
    rough: f32,
    sheen: f32,
    weave: f32,
    fold: f32,
    light: f32,
    coat: f32,
) -> Shade {
    let v = g.c.pos;
    let n = noise_s(v, 1.0, 1.0, 0.45, 13.0, 3.0, 0.5, 0.0);
    let fine = noise([g.c.uv[0], g.c.uv[1], 0.0], weave, 2.0, 0.5, 0.0);
    let worn = noise(v, 4.5, 4.0, 0.5, 0.0);
    let mut col = scale3(
        c,
        (n * 0.35 + fine * 0.35 + worn * 0.35 + 0.48 + (g.r - 0.5) * 0.16) * light,
    );
    col = mixc(col, [0.035, 0.035, 0.038], 0.10);
    let h = n + fine * 0.10;
    let _ = attrs;
    Shade {
        col,
        rough,
        spec: 0.25,
        bump: h,
        bump_s: fold * 0.75,
        coat,
        coat_rough: 0.06,
        sheen,
        sheen_rough: 0.45,
        ..Shade::default()
    }
}

fn plain(g: &G, c: C, rough: f32, metal: f32, coat: f32, emit: Option<C>, es: f32) -> Shade {
    let n = noise(g.c.pos, 24.0, 3.0, 0.5, 0.0);
    let col = scale3(c, n * 0.3 + 0.85);
    let (emit, emit_s) = match emit {
        Some(e) => (e, es),
        None => ([0.0; 3], 0.0),
    };
    Shade {
        col,
        rough,
        metal,
        emit,
        emit_s,
        spec: if metal >= 0.5 { 1.0 } else { 0.5 },
        coat,
        coat_rough: 0.06,
        ..Shade::default()
    }
}

pub(super) fn try_shade(name: &str, g: &G, attrs: &ShadeAttrs) -> Option<Shade> {
    let sh = match name {
        "ppl_outer" => cloth(
            g,
            attrs,
            inst(g, attrs.c_out, OUT_PAL, 1.3),
            0.86,
            0.10,
            260.0,
            0.010,
            1.0,
            0.0,
        ),
        "ppl_inner" => cloth(
            g,
            attrs,
            inst(g, attrs.c_in, IN_PAL, 2.7),
            0.84,
            0.08,
            300.0,
            0.010,
            1.0,
            0.0,
        ),
        "ppl_bottom" => cloth(
            g,
            attrs,
            inst(g, attrs.c_bot, BOT_PAL, 4.1),
            0.88,
            0.08,
            320.0,
            0.010,
            1.0,
            0.0,
        ),
        "ppl_nylon" => cloth(
            g,
            attrs,
            inst(g, attrs.c_out, OUT_PAL, 1.9),
            0.46,
            0.0,
            180.0,
            0.016,
            1.0,
            0.0,
        ),
        "ppl_acc" => cloth(
            g,
            attrs,
            inst(g, attrs.c_acc, OUT_PAL, 5.3),
            0.52,
            0.0,
            200.0,
            0.006,
            1.0,
            0.0,
        ),
        "ppl_knit" => cloth(
            g,
            attrs,
            inst(g, attrs.c_acc, OUT_PAL, 6.1),
            0.95,
            0.18,
            90.0,
            0.012,
            1.0,
            0.0,
        ),
        "ppl_skin" => {
            let c = inst(g, attrs.c_skin, SKIN_PAL, 9.1);
            let n = noise(g.c.pos, 22.0, 3.0, 0.5, 0.0);
            let col = scale3(c, n * 0.3 + 0.86);
            Shade {
                col,
                rough: 0.48,
                spec: 0.45,
                subsurface: 0.08,
                subsurface_scale: 0.012,
                ..Shade::default()
            }
        }
        "ppl_hair" => {
            let c = inst(g, attrs.c_hair, HAIR_PAL, 7.3);
            let s = noise([g.c.uv[0] * 90.0, g.c.uv[1] * 7.0, 0.0], 1.0, 3.0, 0.5, 0.0);
            let col = scale3(c, s * 0.7 + 0.65);
            Shade {
                col,
                rough: 0.52 + s * 0.15,
                spec: 0.28,
                bump: s,
                bump_s: 0.004 * 0.6,
                ..Shade::default()
            }
        }
        "ppl_shoe" => {
            let c = inst(g, attrs.c_shoe, SHOE_PAL, 5.9);
            let n = noise(g.c.pos, 30.0, 3.0, 0.5, 0.0);
            let col = mixc(
                scale3(c, n * 0.3 + 0.85),
                [0.12, 0.11, 0.095],
                ss(n, 0.5, 0.9) * 0.4,
            );
            Shade {
                col,
                rough: 0.42,
                spec: 0.45,
                ..Shade::default()
            }
        }
        "ppl_sole" => plain(g, [0.10, 0.098, 0.092], 0.8, 0.0, 0.0, None, 0.0),
        "ppl_sole_white" => plain(g, [0.58, 0.57, 0.54], 0.7, 0.0, 0.0, None, 0.0),
        "ppl_black" => plain(g, [0.014, 0.014, 0.015], 0.42, 0.0, 0.0, None, 0.0),
        "ppl_leather" => plain(g, [0.085, 0.042, 0.022], 0.42, 0.0, 0.0, None, 0.0),
        "ppl_white" => plain(g, [0.72, 0.71, 0.68], 0.55, 0.0, 0.0, None, 0.0),
        "ppl_kraft" => plain(g, [0.40, 0.27, 0.155], 0.75, 0.0, 0.0, None, 0.0),
        "ppl_metal" => plain(g, [0.55, 0.55, 0.56], 0.28, 0.9, 0.0, None, 0.0),
        "ppl_dog" => plain(g, [0.34, 0.20, 0.095], 0.9, 0.0, 0.0, None, 0.0),
        "ppl_dog_dark" => plain(g, [0.028, 0.022, 0.018], 0.85, 0.0, 0.0, None, 0.0),
        "ppl_screen" => plain(
            g,
            [0.03, 0.03, 0.035],
            0.10,
            0.0,
            0.8,
            Some([0.62, 0.78, 1.0]),
            0.7,
        ),
        "ppl_red" => plain(g, [0.48, 0.025, 0.02], 0.5, 0.0, 0.0, None, 0.0),
        "ppl_rubber" => plain(g, [0.02, 0.02, 0.02], 0.8, 0.0, 0.0, None, 0.0),
        "bird_grey" | "bird_white" | "bird_dark" => {
            let c: C = match name {
                "bird_grey" => [0.215, 0.225, 0.25],
                "bird_white" => [0.74, 0.74, 0.73],
                _ => [0.035, 0.036, 0.042],
            };
            let r = g.c.obj_rnd;
            let s = noise([g.c.uv[0] * 60.0, g.c.uv[1] * 9.0, 0.0], 1.0, 2.0, 0.5, 0.0);
            let col = scale3(c, (s * 0.5 + 0.72) * (r * 0.5 + 0.72));
            Shade {
                col,
                rough: 0.62,
                spec: 0.3,
                translucency: 0.22,
                translucent_col: col,
                ..Shade::default()
            }
        }
        "bird_beak" => Shade {
            col: [0.55, 0.30, 0.06],
            rough: 0.45,
            ..Shade::default()
        },
        "litter_paper" | "litter_news" | "litter_leaf" | "litter_bag" => {
            let c: C = match name {
                "litter_paper" => [0.70, 0.69, 0.65],
                "litter_news" => [0.50, 0.48, 0.43],
                "litter_leaf" => [0.30, 0.17, 0.045],
                _ => [0.62, 0.63, 0.64],
            };
            let uv = g.c.uv;
            let mut col = scale3(c, noise2(uv, 14.0, 3.0, 0.5, 0.0) * 0.3 + 0.84);
            if name == "litter_news" {
                let row = if frac(uv[1] * 95.0) < 0.5
                    && frac(uv[0] * 14.0) < 0.88
                    && noise2(uv, 160.0, 1.0, 0.5, 0.0) > 0.44
                {
                    1.0
                } else {
                    0.0
                };
                col = mixc(col, [0.05, 0.05, 0.05], row * 0.75);
            }
            let rough = if name == "litter_bag" { 0.35 } else { 0.7 };
            Shade {
                col,
                rough,
                spec: 0.3,
                translucency: 0.35,
                translucent_col: col,
                ..Shade::default()
            }
        }
        _ => return None,
    };
    Some(sh)
}
