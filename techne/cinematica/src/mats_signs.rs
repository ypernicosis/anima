//! Port of `source/lib/mats/signs.py` (LED walls/screens, printed vinyl, light boxes, shop
//! fronts, awnings, painted stucco/steel, pale gravel, blinds, tinted loft bricks).
//!
//! Image-backed materials carry the scene-linear average of the corresponding PNG as a
//! deterministic fallback (the kit assets live in `source/textures/signs/`) and expose the image
//! paths through `Shade::{albedo_image, emission_image, extra_images}` for the renderer.

use super::mats_util::*;
use super::*;

#[inline]
fn img_lin(name: &str) -> C {
    match name {
        "triple_ad" => [0.62, 0.23, 0.15],
        "double_ad" => [0.61, 0.16, 0.11],
        "wrap_ad" => [0.69, 0.15, 0.14],
        "superdrip_fascia" => [0.014, 0.078, 0.41],
        "shops" => [0.25, 0.18, 0.10],
        "vr" => [0.031, 0.045, 0.048],
        "red_sign" => [0.49, 0.017, 0.054],
        "finance_blue" => [0.006, 0.024, 0.15],
        "blade" => [0.12, 0.28, 0.74],
        "marquee" => [0.15, 0.09, 0.12],
        "bb1_art" => [0.74, 0.71, 0.75],
        "bb1_side" => [0.064, 0.27, 0.79],
        "bb2_a" => [0.33, 0.33, 0.32],
        "bb2_b" => [0.36, 0.075, 0.03],
        "bb2_superdrip" => [0.024, 0.106, 0.49],
        "bb2_strap" => [0.04, 0.14, 0.078],
        "bb2_header" => [0.015, 0.089, 0.22],
        "ticker" => [0.23, 0.07, 0.08],
        "kiosk_screen" => [0.11, 0.56, 0.54],
        _ => [0.35, 0.35, 0.35],
    }
}

fn led(
    g: &G,
    col: C,
    nx: f32,
    ny: f32,
    power: f32,
    seam: f32,
    dead: f32,
    panel: Option<(f32, f32)>,
    emission_image: Option<&'static str>,
    extra_images: &'static [&'static str],
) -> Shade {
    let (u, v) = (g.c.uv[0], g.c.uv[1]);
    let mu = u * nx;
    let mv = v * ny;
    let (val, tint) = white_cell(mu.floor(), mv.floor(), 3.0);
    let fu = frac(mu);
    let fv = frac(mv);
    let e = |f: f32, w: f32| -> f32 {
        if f < w || f > 1.0 - w {
            1.0
        } else {
            0.0
        }
    };
    let mut line = e(fu, seam).max(e(fv, seam * nx / ny * 1.6));
    if let Some((px, py)) = panel {
        let pu = frac(u * px);
        let pv = frac(v * py);
        let big = e(pu, 0.006).max(e(pv, 0.006));
        line = (line * 0.55).max(big);
    }
    let mut gain = 0.95 + val * 0.09;
    let (v3, _) = white_cell((u * nx * 4.0).floor(), (v * ny * 4.0).floor(), 8.0);
    if v3 < dead * 0.45 {
        gain *= 1.0 - 0.35;
    }
    if v3 > 1.0 - dead * 2.0 {
        gain *= 1.0 - 0.16;
    }
    let (v2, _) = white_cell((u * nx * 4.0).floor(), mv.floor(), 11.0);
    if v2 < dead * 0.25 {
        gain *= 1.0 - 0.45;
    }
    gain *= 1.0 - line * 0.72;
    let c = mulmix(col, tint, 0.07);
    let pix = checker(u * nx * 16.0, v * ny * 16.0);
    gain *= 0.965 + pix * 0.07;
    Shade {
        col: [0.018, 0.018, 0.020],
        rough: 0.32,
        emit: c,
        emit_s: gain * power,
        spec: 0.4,
        emission_image,
        extra_images,
        ..Shade::default()
    }
}

fn bb1_n(frame: f32) -> f32 {
    let x = if frame < 69.0 {
        (12.0 - ((frame - 40.0) / 2.0).floor()).clamp(0.0, 12.0)
    } else if frame < 165.0 {
        ((frame - 69.0) / 5.5).floor().clamp(0.0, 12.0)
    } else if frame < 194.0 {
        (12.0 - ((frame - 165.0) / 2.0).floor()).clamp(0.0, 12.0)
    } else {
        ((frame - 194.0) / 5.5).floor().clamp(0.0, 12.0)
    };
    x.max(0.0).min(12.0)
}

fn bb2_n(frame: f32) -> f32 {
    if frame < 62.0 {
        6.0 + (frame / 5.2).floor()
    } else {
        ((frame - 62.0) / 5.2).floor()
    }
}

fn led_bb1(g: &G, attrs: &ShadeAttrs) -> Shade {
    let art = img_lin("bb1_art");
    let mask = 0.105;
    let thr = (bb1_n(attrs.frame) + 0.5) / 16.0;
    let hide = if mask > thr { 1.0 } else { 0.0 };
    let col = mixc(art, [0.93, 0.91, 0.865], hide);
    led(
        g,
        col,
        9.0,
        16.0,
        1.18,
        0.011,
        0.0,
        Some((5.0, 7.0)),
        Some("textures/signs/bb1_art.png"),
        &["textures/signs/bb1_mask.png", "textures/signs/bb1_side.png"],
    )
}

fn led_bb2(g: &G, attrs: &ShadeAttrs) -> Shade {
    let (u, v) = (g.c.uv[0], g.c.uv[1]);
    let a = img_lin("bb2_a");
    let b = img_lin("bb2_b");
    let blue = img_lin("bb2_superdrip");
    let (r, _) = white_cell((u * 8.0).floor(), (v * 14.0).floor(), 5.0);
    let wipe = |e: f32| -> f32 {
        if r < e {
            1.0
        } else {
            0.0
        }
    };
    let e1 = if attrs.frame < 90.0 {
        (attrs.frame - 64.0) / 9.0
    } else {
        1.0 - (attrs.frame - 100.0) / 9.0
    };
    let mut c = mixc(a, b, wipe(e1));
    let sv2 = (v - 0.22) / 0.25;
    let inside = if sv2 > 0.0 && sv2 < 1.0 { 1.0 } else { 0.0 };
    let s_base = img_lin("bb2_strap");
    let mask = 0.216;
    let hid = if mask > (bb2_n(attrs.frame) + 0.5) / 24.0 {
        1.0
    } else {
        0.0
    };
    let strap_col = mixc(
        [0.0033, 0.0033, 0.0037],
        [0.003, 0.0137, 0.007],
        if sv2 > 0.47 { 1.0 } else { 0.0 },
    );
    let s = mixc(s_base, strap_col, hid);
    c = mixc(c, s, inside * 0.831);
    let e2 = (attrs.frame - 156.0) / 9.0;
    let blue_m = mul_col(blue, [0.62, 0.66, 0.80]);
    c = mixc(c, blue_m, wipe(e2));
    led(
        g,
        c,
        8.0,
        14.0,
        1.15,
        0.011,
        0.0,
        Some((2.0, 3.0)),
        Some("textures/signs/bb2_a.png"),
        &[
            "textures/signs/bb2_b.png",
            "textures/signs/bb2_superdrip.png",
            "textures/signs/bb2_strap.png",
            "textures/signs/bb2_strap_mask.png",
            "textures/signs/bb2_header.png",
        ],
    )
}

fn ticker_col(g: &G, attrs: &ShadeAttrs, off: f32, speed: f32) -> C {
    // fallback colour of ticker.png; scroll offset folded into a gentle modulation
    let base = img_lin("ticker");
    let k = 0.82 + 0.18 * frac(g.c.uv[0] * 0.40 + off + attrs.frame * speed);
    scale3(base, k)
}

fn printed(
    g: &G,
    asset: &str,
    path: &'static str,
    rough: f32,
    dirt: f32,
    wave: f32,
    lift: f32,
) -> Shade {
    let p = g.c.pos;
    let mut c = img_lin(asset);
    let n = noise(p, 0.22, 6.0, 0.5, 0.0);
    let f = clamp01(n - 0.46) * dirt * 4.0;
    let dark = mul_col(c, [0.50, 0.45, 0.38]);
    c = mixc(c, dark, f);
    let mut bump = 0.0;
    let mut bump_s = 0.0;
    if wave != 0.0 {
        bump = noise(p, 0.45, 1.0, 0.5, 0.0) + noise(p, 3.0, 2.0, 0.5, 0.0) * 0.12;
        bump_s = 0.35 * 0.08 * wave;
    }
    Shade {
        col: c,
        rough: rough + n * 0.15,
        emit: c,
        emit_s: lift,
        spec: 0.35,
        bump,
        bump_s,
        albedo_image: Some(path),
        emission_image: Some(path),
        ..Shade::default()
    }
}

fn lightbox(_g: &G, asset: &str, path: &'static str, power: f32, base: f32) -> Shade {
    let c = img_lin(asset);
    let l = lum(c);
    let gv = base * (1.0 - l);
    Shade {
        col: [gv, gv, gv],
        rough: 0.22,
        emit: c,
        emit_s: power,
        spec: 0.5,
        coat: 0.3,
        coat_rough: 0.03,
        emission_image: Some(path),
        ..Shade::default()
    }
}

fn stucco(g: &G, a: C, b: C, streak: f32, rough: f32) -> Shade {
    let p = g.c.pos;
    let x = p[0];
    let y = p[1];
    let z = p[2];
    let k = (g.c.rnd - 0.5) * 0.25 + noise(p, 0.35, 7.0, 0.5, 0.0);
    let st = noise([(x + y) * 2.2, (x - y) * 2.2, z * 0.12], 1.0, 5.0, 0.5, 0.0);
    let f = clamp01(k * 1.6 - 0.35);
    let mut c = mixc(b, a, f);
    let f2 = clamp01(st * 2.6 - 1.25) * streak;
    c = mixc(c, mul_col(c, [0.42, 0.37, 0.31]), f2);
    let h = noise(p, 28.0, 4.0, 0.5, 0.0);
    Shade {
        col: c,
        rough,
        spec: 0.3,
        bump: h,
        bump_s: 0.25 * 0.006,
        ..Shade::default()
    }
}

pub(super) fn try_shade(name: &str, g: &G, attrs: &ShadeAttrs) -> Option<Shade> {
    let sh = match name {
        "led_bb1" => led_bb1(g, attrs),
        "led_bb2" => led_bb2(g, attrs),
        "led_ticker" => led(
            g,
            ticker_col(g, attrs, 0.10, 0.0036),
            28.0,
            2.0,
            1.25,
            0.02,
            0.01,
            None,
            Some("textures/signs/ticker.png"),
            &[],
        ),
        "led_ticker2" => led(
            g,
            ticker_col(g, attrs, 0.55, -0.0025),
            28.0,
            2.0,
            1.05,
            0.02,
            0.01,
            None,
            Some("textures/signs/ticker.png"),
            &[],
        ),
        "led_header" => led(
            g,
            img_lin("bb2_header"),
            14.0,
            4.0,
            1.0,
            0.010,
            0.0,
            None,
            Some("textures/signs/bb2_header.png"),
            &[],
        ),
        "led_side" => {
            let c = mul_col(img_lin("bb1_side"), [0.55, 0.62, 0.80]);
            led(
                g,
                c,
                3.0,
                24.0,
                0.85,
                0.014,
                0.012,
                None,
                Some("textures/signs/bb1_side.png"),
                &[],
            )
        }
        "led_dash" => {
            let f = frac(g.c.uv[1] * 22.0 + attrs.frame * -0.035);
            let c = mixc(
                [0.004, 0.004, 0.006],
                [0.95, 0.97, 1.0],
                if f < 0.46 { 1.0 } else { 0.0 },
            );
            led(g, c, 1.0, 44.0, 1.1, 0.02, 0.01, None, None, &[])
        }
        "led_cyan" => {
            let c = ramp(
                g.c.uv[1],
                &[
                    (0.0, [0.02, 0.55, 0.62]),
                    (0.6, [0.10, 0.85, 0.80]),
                    (1.0, [0.75, 1.0, 0.95]),
                ],
            );
            led(g, c, 1.0, 14.0, 2.4, 0.02, 0.0, None, None, &[])
        }
        "led_kiosk" => led(
            g,
            img_lin("kiosk_screen"),
            8.0,
            8.0,
            1.5,
            0.01,
            0.0,
            None,
            Some("textures/signs/kiosk_screen.png"),
            &[],
        ),
        "print_triple_ad" => printed(
            g,
            "triple_ad",
            "textures/signs/triple_ad.png",
            0.42,
            0.35,
            0.5,
            0.14,
        ),
        "print_double_ad" => printed(
            g,
            "double_ad",
            "textures/signs/double_ad.png",
            0.42,
            0.35,
            0.5,
            0.14,
        ),
        "print_wrap_ad" => printed(
            g,
            "wrap_ad",
            "textures/signs/wrap_ad.png",
            0.42,
            0.35,
            0.5,
            0.14,
        ),
        "print_superdrip_fascia" => printed(
            g,
            "superdrip_fascia",
            "textures/signs/superdrip_fascia.png",
            0.42,
            0.35,
            0.5,
            0.14,
        ),
        "print_shops" => printed(
            g,
            "shops",
            "textures/signs/shops.png",
            0.42,
            0.35,
            0.5,
            0.14,
        ),
        "box_vr" => lightbox(g, "vr", "textures/signs/vr.png", 0.9, 0.75),
        "box_red_sign" => lightbox(g, "red_sign", "textures/signs/red_sign.png", 0.75, 0.75),
        "box_finance_blue" => lightbox(
            g,
            "finance_blue",
            "textures/signs/finance_blue.png",
            0.95,
            0.75,
        ),
        "box_blade" => lightbox(g, "blade", "textures/signs/blade.png", 0.38, 0.75),
        "box_marquee" => lightbox(g, "marquee", "textures/signs/marquee.png", 0.8, 0.75),
        "letter_white" => {
            let n = noise(g.c.pos, 3.0, 4.0, 0.5, 0.0);
            let c = mixc([0.80, 0.80, 0.78], [0.66, 0.65, 0.62], n);
            Shade {
                col: c,
                rough: 0.30,
                emit: [1.0, 0.97, 0.92],
                emit_s: 0.28,
                spec: 0.5,
                coat: 0.2,
                coat_rough: 0.03,
                ..Shade::default()
            }
        }
        "letter_side" => Shade {
            col: [0.32, 0.33, 0.35],
            rough: 0.35,
            metal: 0.9,
            spec: 1.0,
            ..Shade::default()
        },
        "shop_warm" => Shade {
            col: [0.9, 0.9, 0.9],
            rough: 0.5,
            emit: [1.0, 0.74, 0.44],
            emit_s: 26.0,
            ..Shade::default()
        },
        "shop_cool" => Shade {
            col: [0.9, 0.9, 0.9],
            rough: 0.5,
            emit: [0.86, 0.94, 1.0],
            emit_s: 18.0,
            ..Shade::default()
        },
        "shop_floor" => Shade {
            col: ramp(
                g.c.rnd,
                &[
                    (0.0, [0.42, 0.30, 0.20]),
                    (0.5, [0.50, 0.47, 0.42]),
                    (1.0, [0.22, 0.23, 0.25]),
                ],
            ),
            rough: 0.28,
            ..Shade::default()
        },
        "shop_wall" => Shade {
            col: ramp(
                g.c.rnd,
                &[
                    (0.0, [0.75, 0.69, 0.58]),
                    (0.35, [0.58, 0.31, 0.18]),
                    (0.7, [0.30, 0.42, 0.42]),
                    (1.0, [0.80, 0.78, 0.74]),
                ],
            ),
            rough: 0.6,
            ..Shade::default()
        },
        "shop_goods" => Shade {
            col: hsv_adj([0.55, 0.10, 0.08], g.c.rnd, 0.42, 0.42),
            rough: 0.5,
            ..Shade::default()
        },
        "shop_glass" => Shade {
            col: [0.72, 0.78, 0.78],
            rough: 0.03,
            spec: 1.0,
            transmission: 0.96,
            trans_col: [0.72, 0.78, 0.78],
            ior: 1.55,
            ..Shade::default()
        },
        "frosted_rib" => {
            let n = noise(g.c.pos, 1.6, 5.0, 0.5, 0.0);
            let c = ramp(
                n * 0.6 + g.c.rnd * 0.4,
                &[
                    (0.15, [0.42, 0.48, 0.53]),
                    (0.5, [0.66, 0.72, 0.75]),
                    (0.9, [0.85, 0.88, 0.88]),
                ],
            );
            Shade {
                col: c,
                rough: 0.14,
                spec: 0.7,
                coat: 0.4,
                coat_rough: 0.03,
                ..Shade::default()
            }
        }
        "awning_red" => {
            let n = noise(g.c.pos, 2.0, 5.0, 0.5, 0.0);
            Shade {
                col: mixc([0.24, 0.020, 0.022], [0.15, 0.02, 0.02], n),
                rough: 0.75,
                ..Shade::default()
            }
        }
        "awning_green" => {
            let n = noise(g.c.pos, 2.0, 5.0, 0.5, 0.0);
            Shade {
                col: mixc([0.03, 0.14, 0.07], [0.05, 0.10, 0.06], n),
                rough: 0.75,
                ..Shade::default()
            }
        }
        "awning_stripe" => {
            let n = noise(g.c.pos, 2.0, 5.0, 0.5, 0.0);
            let base = mixc([0.55, 0.53, 0.48], [0.38, 0.36, 0.32], n);
            let s = if frac(g.c.uv[0] * 1.6) > 0.5 {
                1.0
            } else {
                0.0
            };
            Shade {
                col: mixc(base, [0.05, 0.09, 0.20], s),
                rough: 0.75,
                ..Shade::default()
            }
        }
        "navy_panel" => {
            let n = noise(g.c.pos, 1.2, 5.0, 0.5, 0.0);
            Shade {
                col: mixc([0.010, 0.012, 0.050], [0.022, 0.022, 0.060], n),
                rough: 0.38,
                ..Shade::default()
            }
        }
        "paint_ochre" => stucco(g, [0.54, 0.315, 0.150], [0.39, 0.215, 0.100], 0.65, 0.82),
        // `paint_cream` also exists in examples/village/lib/mats/winter.py as a flat paint; the
        // source library entry (used by source/assets/mid.py and triple.py) wins in this registry.
        "paint_cream" => stucco(g, [0.78, 0.755, 0.70], [0.56, 0.53, 0.48], 0.55, 0.82),
        "trim_cream" => stucco(g, [0.66, 0.55, 0.40], [0.47, 0.37, 0.25], 0.6, 0.82),
        "loft_sash" => stucco(g, [0.10, 0.085, 0.07], [0.055, 0.05, 0.045], 0.3, 0.5),
        "gravel_pale" => {
            let v = voro3(g.c.pos, 16.0, 0.0, 1.0, false);
            let m = noise(g.c.pos, 0.5, 6.0, 0.5, 0.0);
            let c = ramp(
                v.color[0] * 0.55 + m * 0.55,
                &[
                    (0.2, [0.17, 0.15, 0.13]),
                    (0.45, [0.40, 0.36, 0.31]),
                    (0.85, [0.70, 0.65, 0.57]),
                ],
            );
            Shade {
                col: c,
                rough: 0.9,
                spec: 0.2,
                bump: v.f1,
                bump_s: 0.8 * 0.04,
                ..Shade::default()
            }
        }
        "blind_tan" => {
            let n = noise(g.c.pos, 0.9, 6.0, 0.5, 0.0);
            let f = clamp01((n + g.c.rnd * 0.5) * 1.5 - 0.55);
            let c = mixc([0.150, 0.118, 0.086], [0.270, 0.222, 0.166], f);
            let k = frac(g.c.rnd + g.c.obj_rnd);
            let rmp = ramp(
                k,
                &[
                    (0.0, [0.50, 0.48, 0.46]),
                    (0.3, [0.95, 0.92, 0.86]),
                    (0.6, [1.35, 1.30, 1.18]),
                    (0.85, [0.80, 0.86, 0.88]),
                    (1.0, [1.7, 1.62, 1.45]),
                ],
            );
            Shade {
                col: mul_col(c, rmp),
                rough: 0.22,
                spec: 0.5,
                ..Shade::default()
            }
        }
        "brick_loft" | "brick_loft_dark" => {
            let (src, mul) = if name == "brick_loft" {
                ("brick_tan", [0.95, 1.10, 1.50])
            } else {
                ("brick_brown", [1.25, 1.28, 1.38])
            };
            let mut sh = super::shade_with(src, g.c, attrs);
            sh.col = [sh.col[0] * mul[0], sh.col[1] * mul[1], sh.col[2] * mul[2]];
            sh
        }
        _ => return None,
    };
    Some(sh)
}
