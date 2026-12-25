//! Port of `source/lib/mats/r1_roof.py` (R1 roof dressing: pigeons, pots, seam tar, webbing,
//! regraded cedar, canvas, deck boards) and `source/lib/mats/r2.py` (billboard print, canopy
//! boards, cream render).

use super::mats_util::*;
use super::*;

fn regrade(g: &G, attrs: &ShadeAttrs, src: &str, gain: C, sat_k: f32, flat: f32, grey: C) -> Shade {
    let mut sh = super::shade_with(src, g.c, attrs);
    let h = hsv_adj(sh.col, 0.5, sat_k, 1.0);
    let m = mixc(h, grey, flat);
    sh.col = [m[0] * gain[0], m[1] * gain[1], m[2] * gain[2]];
    sh
}

fn r2_billboard(g: &G) -> Shade {
    // Fallback colour of textures/r2_billboard.png (scene-linear average) until render.rs samples
    // the image; the same hue/saturation/value grade and dirt/wave layers as r2.py are applied.
    const AVG: C = [0.77, 0.38, 0.12];
    let pos = g.c.pos;
    let s = remap(
        noise_s(pos, 1.0, 7.0, 0.35, 1.0, 6.0, 0.5, 0.0),
        0.52,
        0.80,
        0.0,
        1.0,
    );
    let f = 0.03 * remap(noise(pos, 0.5, 5.0, 0.5, 0.0), 0.3, 0.8, 0.0, 1.0);
    let soft = 0.30 * s;
    let hs = hsv_adj(AVG, 0.5, 1.6, 0.62);
    let c = mixc(hs, [0.20, 0.16, 0.10], soft);
    let c = mixc(c, [0.80, 0.74, 0.60], f);
    let h = noise(pos, 1.4, 3.0, 0.5, 0.0);
    Shade {
        col: c,
        rough: 0.62,
        spec: 0.18,
        bump: h,
        bump_s: 0.25 * 0.02,
        albedo_image: Some("textures/r2_billboard.png"),
        ..Shade::default()
    }
}

fn r2_boards(g: &G) -> Shade {
    let pos = g.c.pos;
    let gr = noise_s(pos, 1.3, 34.0, 34.0, 1.0, 8.0, 0.5, 0.0);
    let k1 = remap(gr, 0.30, 0.72, 0.0, 1.0);
    let mut c = mixc([0.155, 0.130, 0.100], [0.375, 0.330, 0.265], k1);
    let k2 = remap(g.c.rnd, 0.55, 1.6, 0.0, 1.0);
    c = mixc(c, [0.50, 0.45, 0.37], k2);
    let k3 = remap(noise(pos, 0.7, 7.0, 0.5, 0.0), 0.54, 0.78, 0.0, 1.0);
    c = mixc(c, [0.10, 0.092, 0.080], k3);
    let k4 = remap(noise(pos, 5.5, 4.0, 0.5, 0.0), 0.68, 0.78, 0.0, 1.0);
    c = mixc(c, [0.055, 0.05, 0.044], k4);
    Shade {
        col: c,
        rough: 0.82,
        bump: gr,
        bump_s: 0.4 * 0.008,
        ..Shade::default()
    }
}

pub(super) fn try_shade(name: &str, g: &G, attrs: &ShadeAttrs) -> Option<Shade> {
    let sh = match name {
        "r1r_pigeon" => Shade {
            col: ramp(
                g.c.rnd,
                &[
                    (0.0, [0.17, 0.18, 0.20]),
                    (0.45, [0.26, 0.27, 0.30]),
                    (0.7, [0.10, 0.10, 0.115]),
                    (0.9, [0.20, 0.13, 0.09]),
                    (1.0, [0.55, 0.54, 0.52]),
                ],
            ),
            rough: 0.62,
            ..Shade::default()
        },
        "r1r_leaf" => Shade {
            col: ramp(
                g.c.rnd,
                &[
                    (0.0, [0.030, 0.060, 0.014]),
                    (0.5, [0.060, 0.105, 0.024]),
                    (0.85, [0.11, 0.135, 0.035]),
                    (1.0, [0.20, 0.15, 0.05]),
                ],
            ),
            rough: 0.5,
            ..Shade::default()
        },
        "r1r_seam" => {
            let n = noise(g.c.pos, 5.5, 7.0, 0.5, 0.0);
            let h = noise(g.c.pos, 26.0, 4.0, 0.5, 0.0);
            Shade {
                col: ramp(
                    n,
                    &[(0.42, [0.018, 0.017, 0.016]), (0.72, [0.10, 0.095, 0.085])],
                ),
                rough: 0.46,
                bump: h,
                bump_s: 0.5 * 0.012,
                ..Shade::default()
            }
        }
        "r1r_web" => Shade {
            col: ramp(
                g.c.rnd,
                &[
                    (0.0, [0.06, 0.16, 0.22]),
                    (0.3, [0.50, 0.48, 0.42]),
                    (0.6, [0.34, 0.07, 0.05]),
                    (1.0, [0.10, 0.20, 0.10]),
                ],
            ),
            rough: 0.75,
            ..Shade::default()
        },
        "r1r_cedar" => regrade(
            g,
            attrs,
            "kit_cedar",
            [1.14, 1.02, 0.88],
            0.70,
            0.48,
            [0.37, 0.285, 0.19],
        ),
        "r1r_cedar_roof" => regrade(
            g,
            attrs,
            "kit_cedar_roof",
            [0.82, 0.70, 0.58],
            0.80,
            0.50,
            [0.22, 0.165, 0.115],
        ),
        "r1r_canvas" => {
            let n = noise(g.c.pos, 2.6, 7.0, 0.5, 0.0);
            let h = noise(g.c.pos, 22.0, 4.0, 0.5, 0.0);
            Shade {
                col: ramp(
                    n,
                    &[(0.35, [0.17, 0.145, 0.10]), (0.70, [0.33, 0.29, 0.215])],
                ),
                rough: 0.8,
                bump: h,
                bump_s: 0.35 * 0.015,
                ..Shade::default()
            }
        }
        "r1r_deck" => {
            let c = ramp(
                g.c.rnd,
                &[
                    (0.0, [0.085, 0.078, 0.070]),
                    (0.4, [0.15, 0.14, 0.125]),
                    (0.75, [0.22, 0.205, 0.18]),
                    (1.0, [0.12, 0.10, 0.08]),
                ],
            );
            let m = ramp(
                noise(g.c.pos, 3.2, 8.0, 0.5, 0.0),
                &[(0.38, [0.35, 0.33, 0.31]), (0.62, [1.0, 1.0, 1.0])],
            );
            let col = mulmix(c, m, 0.8);
            let h = noise(g.c.pos, 45.0, 5.0, 0.5, 0.0);
            Shade {
                col,
                rough: 0.8,
                bump: h,
                bump_s: 0.3 * 0.006,
                ..Shade::default()
            }
        }
        "r2_billboard" => r2_billboard(g),
        "r2_boards" => r2_boards(g),
        "r2_cream" => {
            let mut sh = super::shade_with("stucco_cream", g.c, attrs);
            sh.col = scale3(sh.col, 1.0);
            sh.col = [sh.col[0] * 1.18, sh.col[1] * 1.0, sh.col[2] * 0.75];
            sh
        }
        _ => return None,
    };
    Some(sh)
}
