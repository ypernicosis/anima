//! Port of `source/lib/mats/backdrop.py` (blinds, lit rooms, shop windows, zinc roofs, awnings,
//! signs, ghost lettering, tinted bricks).

use super::mats_util::*;
use super::*;

#[inline]
fn rb(g: &G) -> f32 {
    // backdrop.py `_rand`: frac(rnd + Object Random), without the *7.317 of base.py
    frac(g.c.rnd + g.c.obj_rnd)
}

fn slats(g: &G, pitch: f32, lo: f32) -> f32 {
    let f = frac(g.c.uv[1] / pitch);
    ramp1(f, &[(0.0, lo), (0.25, 1.0), (0.8, 1.0), (1.0, lo)])
}

fn glazed(sh: &mut Shade, rough: f32, weight: f32) {
    sh.coat = weight;
    sh.coat_rough = rough;
    sh.ior = 1.55;
}

/// Two rotated Chebychev Voronoi layers -> blocky furniture / partition silhouettes, 0..1.
fn room_field(g: &G, r: f32, scale: f32) -> f32 {
    let uv = g.c.uv;
    let v0 = voro2([uv[0] * 1.0, uv[1] * 1.7], scale, r * 47.0, 1.0, true);
    let v1 = voro2([uv[0] * 1.6, uv[1] * 1.0], scale * 2.7, r * 60.0, 1.0, true);
    let a = lum(v0.color);
    let b = lum(v1.color);
    a * 0.65 + b * 0.35
}

fn lit_room(name: &str, g: &G) -> Shade {
    let r = rb(g);
    let room = ramp(
        room_field(g, r, 1.1),
        &[
            (0.25, [0.10, 0.075, 0.055]),
            (0.5, [0.42, 0.37, 0.32]),
            (0.8, [1.0, 0.97, 0.92]),
        ],
    );
    let stops: &[(f32, C)] = if name == "bd_lit" {
        &[
            (0.0, [1.0, 0.55, 0.22]),
            (0.5, [1.0, 0.70, 0.38]),
            (1.0, [1.0, 0.84, 0.62]),
        ]
    } else {
        &[]
    };
    let power = if name == "bd_lit" { 0.75 } else { 0.0 };
    let c = cmul(ramp(r, stops), room);
    let mut sh = Shade {
        col: c,
        rough: 0.7,
        emit: c,
        emit_s: (r + 0.25) * power,
        ..Shade::default()
    };
    glazed(&mut sh, 0.03, 1.0);
    sh
}

fn bd_lit_cool(g: &G) -> Shade {
    let r = rb(g);
    let (u, v) = (g.c.uv[0], g.c.uv[1]);
    let h = (v - 0.85) / 3.3;
    let tone = ramp(
        r,
        &[
            (0.0, [0.20, 0.25, 0.235]),
            (0.5, [0.25, 0.27, 0.255]),
            (1.0, [0.27, 0.255, 0.22]),
        ],
    );
    let fade = ramp(
        h,
        &[
            (0.0, [0.30, 0.30, 0.30]),
            (0.34, [0.46, 0.46, 0.46]),
            (0.36, [0.60, 0.60, 0.60]),
            (0.74, [0.72, 0.72, 0.72]),
            (0.78, [1.1, 1.1, 1.1]),
        ],
    );
    let k = frac((u + r * 7.0) * 1.7);
    let low = if h < 0.18 + r * 0.16 { 1.0 } else { 0.0 };
    let desk = ramp(
        low * if k > 0.42 { 1.0 } else { 0.0 },
        &[(0.0, [1.0, 1.0, 1.0]), (1.0, [0.68, 0.68, 0.68])],
    );
    let strip = if h > 0.80 && frac(h * 13.0) < 0.22 {
        1.0
    } else {
        0.0
    };
    let c = cmul(cmul(tone, fade), desk);
    let emit = cmul(
        c,
        ramp(strip, &[(0.0, [1.0, 1.0, 1.0]), (1.0, [3.2, 3.5, 3.4])]),
    );
    let mut sh = Shade {
        col: c,
        rough: 0.7,
        emit,
        emit_s: (r + 0.4) * 0.10,
        ..Shade::default()
    };
    glazed(&mut sh, 0.03, 1.0);
    sh
}

fn bd_shop(g: &G) -> Shade {
    let r = rb(g);
    let q = room_field(g, r, 2.4);
    let tone = ramp(
        q,
        &[
            (0.2, [0.012, 0.010, 0.010]),
            (0.42, [0.07, 0.045, 0.03]),
            (0.6, [0.30, 0.20, 0.12]),
            (0.74, [0.62, 0.48, 0.33]),
            (0.9, [0.95, 0.85, 0.68]),
        ],
    );
    let v = voro2(g.c.uv, 4.2, 0.0, 1.0, true);
    let h = hsv_adj(v.color, 0.5, 0.55, 1.3);
    let c = mulmix_f(tone, h, 0.45);
    let mut sh = Shade {
        col: c,
        rough: 0.6,
        emit: c,
        emit_s: (r + 0.1) * 1.1,
        ..Shade::default()
    };
    glazed(&mut sh, 0.03, 1.0);
    sh
}

fn bd_stripe(g: &G, a: C, b: C, pitch: f32) -> Shade {
    let f = frac(g.c.uv[0] / pitch);
    let c = ramp_step(f, &[(0.0, a), (0.5, b)]);
    let n = ramp1(
        noise_s(g.c.pos, 1.0, 1.0, 1.0, 1.5, 5.0, 0.5, 0.0),
        &[(0.3, 0.6), (0.65, 1.0)],
    );
    let col = scale3(c, n);
    Shade {
        col,
        rough: 0.85,
        ..Shade::default()
    }
}

fn bd_sign(g: &G, col: C, glow: f32, rough: f32) -> Shade {
    let n = noise(g.c.pos, 0.7, 6.0, 0.5, 0.0);
    let base = ramp(n, &[(0.3, scale3(col, 0.72)), (0.62, col)]);
    let n2 = noise_s(g.c.pos, 1.0, 1.0, 0.2, 5.0, 4.0, 0.5, 0.0);
    let n2f = ramp1(n2, &[(0.25, 0.8), (0.5, 1.0)]);
    let c = scale3(base, n2f);
    Shade {
        col: c,
        rough,
        emit: c,
        emit_s: glow,
        ..Shade::default()
    }
}

fn bd_tinted(g: &G, attrs: &ShadeAttrs, src: &str, mul: C) -> Shade {
    let mut sh = super::shade_with(src, g.c, attrs);
    sh.col = scale3(sh.col, 1.0); // keep structure explicit
    sh.col = [sh.col[0] * mul[0], sh.col[1] * mul[1], sh.col[2] * mul[2]];
    sh
}

pub(super) fn try_shade(name: &str, g: &G, attrs: &ShadeAttrs) -> Option<Shade> {
    let sh = match name {
        "bd_blind" | "bd_blind_dark" => {
            let r = rb(g);
            let (stops, pitch, lo, cr): (&[(f32, C)], f32, f32, f32) = if name == "bd_blind" {
                (
                    &[
                        (0.0, [0.17, 0.155, 0.125]),
                        (0.25, [0.27, 0.26, 0.235]),
                        (0.4, [0.10, 0.095, 0.085]),
                        (0.6, [0.33, 0.32, 0.295]),
                        (0.72, [0.15, 0.125, 0.085]),
                        (0.85, [0.21, 0.21, 0.21]),
                    ],
                    0.07,
                    0.72,
                    0.03,
                )
            } else {
                (
                    &[
                        (0.0, [0.045, 0.048, 0.054]),
                        (0.3, [0.090, 0.090, 0.090]),
                        (0.5, [0.030, 0.034, 0.042]),
                        (0.72, [0.150, 0.148, 0.140]),
                        (0.86, [0.066, 0.070, 0.076]),
                    ],
                    0.09,
                    0.8,
                    0.02,
                )
            };
            let c = ramp_step(r, stops);
            let col = scale3(c, slats(g, pitch, lo));
            let mut sh = Shade {
                col,
                rough: 0.8,
                ..Shade::default()
            };
            glazed(&mut sh, cr, 1.0);
            sh
        }
        "bd_lit" => lit_room(name, g),
        "bd_lit_cool" => bd_lit_cool(g),
        "bd_shop" => bd_shop(g),
        "bd_fin" => {
            let r = rb(g);
            let c = mulmix_f(
                ramp(r, &[(0.0, [0.40, 0.40, 0.39]), (1.0, [0.52, 0.515, 0.50])]),
                ramp(
                    noise_s(g.c.pos, 3.0, 3.0, 0.25, 2.2, 6.0, 0.5, 0.0),
                    &[(0.28, [0.62, 0.62, 0.62]), (0.62, [1.0, 1.0, 1.0])],
                ),
                1.0,
            );
            Shade {
                col: c,
                rough: 0.42,
                metal: 0.12,
                ..Shade::default()
            }
        }
        "bd_zinc" | "bd_copper" => {
            let zinc = name == "bd_zinc";
            let base: Vec<(f32, C)> = if zinc {
                vec![
                    (0.0, [0.27, 0.30, 0.33]),
                    (0.5, [0.42, 0.46, 0.50]),
                    (1.0, [0.56, 0.59, 0.62]),
                ]
            } else {
                vec![
                    (0.0, [0.10, 0.20, 0.17]),
                    (0.5, [0.20, 0.36, 0.30]),
                    (1.0, [0.30, 0.46, 0.40]),
                ]
            };
            let n = noise_s(g.c.pos, 1.0, 1.0, 0.35, 1.1, 8.0, 0.5, 0.0);
            let c = mulmix_f(
                ramp(n, &base),
                ramp(rb(g), &[(0.0, [0.78, 0.78, 0.78]), (1.0, [1.0, 1.0, 1.0])]),
                1.0,
            );
            let rough = ramp1(
                noise(g.c.pos, 4.0, 6.0, 0.5, 0.0),
                &[(0.3, 0.38), (0.7, 0.62)],
            );
            Shade {
                col: c,
                rough,
                metal: if zinc { 0.55 } else { 0.1 },
                spec: if zinc { 1.0 } else { 0.5 },
                ..Shade::default()
            }
        }
        "bd_awning_red" => bd_stripe(g, [0.34, 0.03, 0.025], [0.62, 0.56, 0.47], 0.6),
        "bd_awning_green" => bd_stripe(g, [0.02, 0.11, 0.06], [0.02, 0.13, 0.07], 0.6),
        "bd_awning_navy" => bd_stripe(g, [0.02, 0.035, 0.09], [0.55, 0.55, 0.5], 0.8),
        "bd_awning_black" => bd_stripe(g, [0.018, 0.018, 0.02], [0.018, 0.018, 0.02], 0.6),
        "bd_sign_yellow" => bd_sign(g, [0.82, 0.47, 0.035], 0.12, 0.45),
        "bd_sign_red" => bd_sign(g, [0.55, 0.022, 0.03], 0.12, 0.45),
        "bd_sign_black" => bd_sign(g, [0.012, 0.012, 0.016], 0.0, 0.45),
        "bd_sign_white" => bd_sign(g, [0.86, 0.86, 0.84], 0.38, 0.45),
        "bd_sign_green" => bd_sign(g, [0.02, 0.30, 0.16], 0.45, 0.45),
        "bd_sign_blue" => bd_sign(g, [0.02, 0.10, 0.42], 0.35, 0.45),
        "bd_sign_cream" => bd_sign(g, [0.66, 0.58, 0.42], 0.15, 0.45),
        "bd_sign_teal" => bd_sign(g, [0.03, 0.24, 0.27], 0.08, 0.45),
        "bd_ghost" => {
            let a = ramp1(
                noise(g.c.pos, 3.2, 9.0, 0.5, 0.0),
                &[(0.38, 0.04), (0.66, 0.62)],
            );
            Shade {
                col: [0.42, 0.37, 0.29],
                rough: 0.9,
                alpha: a,
                ..Shade::default()
            }
        }
        "bd_brick_mid" => bd_tinted(g, attrs, "brick_grey", [1.18, 1.0, 0.88]),
        "bd_brick_pale" => bd_tinted(g, attrs, "brick_grey", [1.75, 1.58, 1.40]),
        _ => return None,
    };
    Some(sh)
}
