//! Port of `source/lib/mats/tower.py` (tower glazing, spandrels, framing metals, precast
//! concrete, drips, blinds, rooms, lamps, granite, rail, chrome, roof-well panel, leaves) and
//! `source/lib/mats/tower_roof.py` (coated sheet, tank skin, mast paint).

use super::mats_util::*;
use super::*;

#[inline]
fn thash(g: &G, salt: f32) -> (f32, C) {
    white_cont(g.c.rnd, g.c.obj_rnd, salt)
}

#[inline]
fn sp(pos: V3, s: V3) -> V3 {
    [pos[0] * s[0], pos[1] * s[1], pos[2] * s[2]]
}

fn tower_glass(g: &G) -> Shade {
    let p = g.c.pos;
    let h = thash(g, 0.13);
    let h2 = thash(g, 0.71);
    let tint = mixc([0.34, 0.41, 0.48], [0.50, 0.55, 0.58], h2.0);
    let _refl = mixc([0.66, 0.76, 0.92], [0.90, 0.88, 0.86], h.0);
    let dirt = noise(sp(p, [2.4, 2.4, 0.9]), 1.1, 6.0, 0.6, 0.0);
    let ripple = noise(
        [p[0] + h.1[0], p[1] + h.1[1], p[2] * 0.35 + h.1[2]],
        0.9,
        1.5,
        0.55,
        0.0,
    );
    let weight = clamp01(remap(dirt, 0.35, 0.80, 0.21, 0.37) + (h2.0 - 0.5) * 0.28);
    let film = [0.145, 0.185, 0.255];
    let col = mixc(tint, film, weight);
    let glint = thash(g, 0.29);
    let cluster = remap(noise(p, 0.045, 2.0, 0.55, 0.0), 0.36, 0.62, 0.25, 1.0);
    let streak = remap(
        noise(
            [p[0] + h.1[0], p[1] + h.1[1], p[2] * 0.30 + h.1[2]],
            1.25,
            3.0,
            0.55,
            0.0,
        ),
        0.50,
        0.68,
        0.0,
        1.0,
    );
    let amount = if h.0 > 0.76 {
        streak * cluster * remap(glint.0, 0.0, 1.0, 0.06, 0.10)
    } else {
        0.0
    };
    let colour = if h2.0 > 0.74 {
        [0.55, 0.42, 0.38]
    } else {
        [0.50, 0.52, 0.54]
    };
    Shade {
        col,
        rough: remap(dirt, 0.45, 0.75, 0.055, 0.15),
        spec: 1.0,
        transmission: 1.0 - weight,
        trans_col: tint,
        ior: 2.35,
        bump: ripple,
        bump_s: 0.030,
        emit: colour,
        emit_s: amount,
        ..Shade::default()
    }
}

fn tower_metal(g: &G, name: &str) -> Shade {
    let p = g.c.pos;
    let h = thash(g, 0.9);
    let d = noise(sp(p, [7.0, 7.0, 0.9]), 1.5, 5.0, 0.55, 0.0);
    let (a, b, soot, metal): (C, C, C, f32) = match name {
        "tower_metal_light" => (
            [0.200, 0.203, 0.205],
            [0.285, 0.285, 0.280],
            [0.13, 0.125, 0.115],
            0.35,
        ),
        "tower_metal_dark" => (
            [0.085, 0.084, 0.083],
            [0.15, 0.146, 0.14],
            [0.17, 0.15, 0.125],
            0.55,
        ),
        _ => (
            [0.100, 0.110, 0.128],
            [0.155, 0.165, 0.185],
            [0.085, 0.087, 0.090],
            0.15,
        ),
    };
    let base = mixc(mixc(a, b, h.0), soot, remap(d, 0.45, 0.8, 0.0, 0.5));
    Shade {
        col: base,
        rough: remap(d, 0.3, 0.8, 0.34, 0.62),
        metal,
        spec: if metal >= 0.35 { 1.0 } else { 0.5 },
        ..Shade::default()
    }
}

fn tower_concrete(g: &G, name: &str) -> Shade {
    let p = g.c.pos;
    let pale = name.ends_with("pale");
    let h = thash(g, 0.55);
    let big = noise(sp(p, [1.0, 1.0, 0.45]), 0.35, 5.0, 0.6, 0.0);
    let runs = noise(sp(p, [2.1, 2.1, 0.13]), 1.5, 5.0, 0.6, 0.0) * 0.6
        + noise(p, 0.8, 4.0, 0.55, 0.0) * 0.4;
    let fine = noise(p, 9.0, 6.0, 0.68, 0.0);
    let pore = voro3(p, 11.0, 0.0, 1.0, false).f1;
    let (mut lo, mut hi) = if pale {
        ([0.284, 0.270, 0.245], [0.376, 0.360, 0.330])
    } else {
        ([0.175, 0.165, 0.150], [0.305, 0.290, 0.262])
    };
    if name.ends_with("flank") {
        lo = [0.135, 0.124, 0.108];
        hi = [0.215, 0.200, 0.176];
    }
    let mut base = mixc(lo, hi, h.0 * 0.5 + remap(big, 0.32, 0.68, 0.0, 0.5));
    base = mixc(
        base,
        [0.130, 0.118, 0.102],
        remap(runs, 0.50, 0.64, 0.0, 0.62),
    );
    base = mixc(
        base,
        [0.40, 0.39, 0.365],
        remap(runs, 0.45, 0.34, 0.0, 0.42),
    );
    base = mixc(
        base,
        [0.165, 0.152, 0.134],
        remap(fine, 0.50, 0.80, 0.0, 0.42),
    );
    base = mixc(
        base,
        [0.085, 0.078, 0.068],
        remap(pore, 0.10, 0.03, 0.0, 0.6),
    );
    let z = p[2];
    let cell = z / 1.186;
    let seam = (frac(cell) - 0.5).abs();
    let tone = white1((cell + 0.5).floor());
    let line = remap(seam, 0.0105, 0.0035, 0.0, 1.0) * (remap(big, 0.40, 0.60, 0.25, 1.0) * 0.62);
    let grain = noise(p, 42.0, 4.0, 0.75, 0.0);
    base = mixc(
        base,
        [0.12, 0.11, 0.098],
        remap(grain, 0.56, 0.72, 0.0, 0.30),
    );
    base = mixc(
        base,
        [0.42, 0.41, 0.385],
        remap(grain, 0.42, 0.30, 0.0, 0.26),
    );
    base = mixc(base, [0.17, 0.16, 0.145], remap(tone, 0.55, 1.0, 0.0, 0.16));
    base = mixc(base, [0.095, 0.086, 0.074], line);
    let height = fine * 0.5 + remap(pore, 0.03, 0.12, 0.0, 0.5) - line;
    Shade {
        col: base,
        rough: 0.86,
        bump: height,
        bump_s: 0.55 * 0.012,
        ..Shade::default()
    }
}

fn tower_drip(g: &G, rust: bool) -> Shade {
    let p = g.c.pos;
    let (u, v) = (g.c.uv[0], g.c.uv[1]);
    let n = noise(sp(p, [4.5, 4.5, 0.16]), 2.2, 6.0, 0.62, 0.0);
    let tear = noise(sp(p, [9.0, 9.0, 0.05]), 1.4, 2.0, 0.55, 0.0);
    let reach = remap(v + (tear - 0.5) * 1.5, 0.25, 1.05, 0.0, 1.0);
    let side = remap(u, 0.0, 0.16, 0.0, 1.0) * remap(u, 1.0, 0.84, 0.0, 1.0);
    let top = remap(v, 1.0, 0.985, 0.6, 1.0);
    let (strength, col) = if rust {
        (0.62, [0.145, 0.070, 0.032])
    } else {
        (0.58, [0.060, 0.053, 0.045])
    };
    let a = remap(n, 0.42, 0.70, 0.0, 1.0) * reach * side * top * strength;
    Shade {
        col,
        rough: 0.8,
        spec: 0.0,
        alpha: a,
        ..Shade::default()
    }
}

fn tower_blind(g: &G) -> Shade {
    const PAL: [C; 6] = [
        [0.56, 0.57, 0.57],
        [0.74, 0.73, 0.70],
        [0.44, 0.47, 0.50],
        [0.58, 0.55, 0.52],
        [0.54, 0.53, 0.49],
        [0.74, 0.75, 0.74],
    ];
    let p = g.c.pos;
    let h = thash(g, 0.44);
    let idx = ((h.0 * 6.0).floor() as i32).clamp(0, 5) as usize;
    let stain = noise(sp(p, [1.2, 1.2, 2.5]), 1.4, 4.0, 0.55, 0.0);
    let mut base = mixc(
        PAL[idx],
        [0.20, 0.19, 0.175],
        remap(stain, 0.5, 0.8, 0.0, 0.35),
    );
    let fold = noise(sp(p, [9.0, 9.0, 0.12]), 1.0, 2.0, 0.55, 0.0);
    base = mixc(
        base,
        mul_col(base, [0.80, 0.80, 0.81]),
        remap(fold, 0.38, 0.62, 0.0, 1.0),
    );
    Shade {
        col: base,
        rough: 0.8,
        spec: 0.0,
        emit: base,
        emit_s: 0.10,
        translucency: 0.25,
        translucent_col: base,
        ..Shade::default()
    }
}

fn tower_room(g: &G, strength: f32, tint: C) -> Shade {
    let h = thash(g, 0.66);
    let base = mixc([0.18, 0.18, 0.18], [0.34, 0.32, 0.29], h.0);
    if strength <= 0.0 {
        return Shade {
            col: base,
            rough: 0.8,
            spec: 0.0,
            ..Shade::default()
        };
    }
    Shade {
        col: base,
        rough: 0.8,
        spec: 0.0,
        emit: cmul(base, tint),
        emit_s: strength,
        ..Shade::default()
    }
}

fn coat(g: &G, cone: bool) -> Shade {
    let (r, hgt, b) = {
        let m = g.img(
            "roof",
            g.scatter(6.0, 1.0),
            map_tile("roof"),
            1.0,
            [0.0, 0.0],
            0.0,
        );
        (m[0], m[1], m[2])
    };
    let a = g.grime(11.0, None, [0.17, 0.63]);
    let b2 = g.grime(3.3, None, [0.41, 0.22]);
    let c = g.grime(1.1, None, [0.7, 0.1]);
    let e = g.grime(0.42, None, [0.2, 0.9]);
    let k = a[1] * 0.34 + b2[0] * 0.30 + c[0] * 0.22 + e[0] * 0.16 + r * 0.12 + (g.r - 0.5) * 0.10;
    let edge = if cone { 0.50 } else { 0.565 };
    let flake = ss(k, edge, edge + 0.045);
    let steel = if cone {
        ramp(
            r * 0.5 + c[1] * 0.5,
            &[
                (0.2, [0.10, 0.108, 0.122]),
                (0.55, [0.185, 0.20, 0.222]),
                (0.9, [0.31, 0.33, 0.35]),
            ],
        )
    } else {
        ramp(
            r * 0.5 + c[1] * 0.5,
            &[
                (0.2, [0.040, 0.044, 0.052]),
                (0.55, [0.095, 0.103, 0.118]),
                (0.9, [0.19, 0.20, 0.215]),
            ],
        )
    };
    let coat_c = ramp(
        r * 0.6 + c[1] * 0.4,
        &[
            (0.15, [0.24, 0.245, 0.25]),
            (0.5, [0.43, 0.435, 0.435]),
            (0.9, [0.62, 0.62, 0.605]),
        ],
    );
    let mut col = mixc(steel, coat_c, sat(flake * if cone { 0.62 } else { 0.92 }));
    let soot = sat(b * 0.45 + ss(b2[1], 0.55, 0.85) * 0.45 + ss(a[2], 0.6, 0.9) * 0.25);
    col = mixc(col, [0.035, 0.036, 0.038], soot * 0.62);
    col = mixc(
        col,
        [0.17, 0.085, 0.045],
        sat(ss(e[2], 0.70, 0.82) * (1.0 - flake) * 0.55),
    );
    let metal = sat((1.0 - flake) * 0.55 * (1.0 - soot));
    Shade {
        col,
        rough: 0.46 + flake * 0.14 + soot * 0.25,
        metal,
        spec: if metal > 0.0 { 1.0 } else { 0.5 },
        bump: flake * 0.5 + hgt * 0.4,
        bump_s: 0.006,
        ..Shade::default()
    }
}

pub(super) fn try_shade(name: &str, g: &G, _attrs: &ShadeAttrs) -> Option<Shade> {
    let sh = match name {
        "tower_glass" => tower_glass(g),
        "tower_spandrel" => {
            let p = g.c.pos;
            let h = thash(g, 0.37);
            let streak = noise(sp(p, [2.2, 2.2, 0.8]), 1.1, 6.0, 0.55, 0.0);
            let mut base = mixc([0.050, 0.065, 0.082], [0.078, 0.096, 0.114], h.0);
            base = mixc(
                base,
                [0.125, 0.134, 0.142],
                remap(streak, 0.45, 0.80, 0.0, 0.15),
            );
            Shade {
                col: base,
                rough: remap(streak, 0.35, 0.75, 0.22, 0.45),
                spec: 0.3,
                ior: 1.45,
                ..Shade::default()
            }
        }
        "tower_metal" | "tower_metal_light" | "tower_metal_dark" => tower_metal(g, name),
        "tower_louvre" => {
            let p = g.c.pos;
            let h = thash(g, 0.2);
            let d = noise(sp(p, [3.0, 3.0, 1.2]), 1.1, 6.0, 0.62, 0.0);
            let mut base = mixc([0.075, 0.070, 0.062], [0.115, 0.107, 0.094], h.0);
            base = mixc(base, [0.040, 0.036, 0.031], remap(d, 0.46, 0.80, 0.0, 0.75));
            Shade {
                col: base,
                rough: 0.58,
                metal: 0.15,
                ..Shade::default()
            }
        }
        "tower_concrete" | "tower_concrete_pale" | "tower_concrete_flank" => {
            tower_concrete(g, name)
        }
        "tower_drip" => tower_drip(g, false),
        "tower_drip_rust" => tower_drip(g, true),
        "tower_blind" => tower_blind(g),
        "tower_room" => tower_room(g, 0.12, [0.75, 0.85, 1.0]),
        "tower_room_lit" => tower_room(g, 0.34, [1.0, 0.90, 0.74]),
        "tower_lamp" => Shade {
            col: [0.0, 0.0, 0.0],
            rough: 0.5,
            spec: 0.0,
            emit: [1.0, 0.84, 0.62],
            emit_s: 5.0,
            ..Shade::default()
        },
        "tower_lobby_lamp" => Shade {
            col: [0.0, 0.0, 0.0],
            rough: 0.5,
            spec: 0.0,
            emit: [1.0, 0.78, 0.52],
            emit_s: 14.0,
            ..Shade::default()
        },
        "tower_granite" => {
            let h = thash(g, 0.3);
            let p = g.c.pos;
            let spn = noise(p, 60.0, 3.0, 0.7, 0.0);
            let mut base = mixc([0.15, 0.14, 0.135], [0.23, 0.215, 0.20], h.0);
            base = mixc(base, [0.33, 0.31, 0.29], remap(spn, 0.45, 0.65, 0.0, 0.5));
            Shade {
                col: base,
                rough: 0.28,
                ..Shade::default()
            }
        }
        "tower_rail" => {
            let h = thash(g, 0.8);
            let p = g.c.pos;
            let d = noise(p, 3.2, 7.0, 0.66, 0.0);
            let s = noise(p, 17.0, 5.0, 0.6, 0.0);
            let mut base = mixc([0.60, 0.555, 0.475], [0.72, 0.675, 0.585], h.0);
            base = mixc(base, [0.30, 0.265, 0.215], remap(d, 0.48, 0.74, 0.0, 0.7));
            base = mixc(base, [0.155, 0.075, 0.035], remap(s, 0.62, 0.72, 0.0, 0.85));
            Shade {
                col: base,
                rough: 0.52,
                ..Shade::default()
            }
        }
        "tower_chrome" => {
            let d = noise(g.c.pos, 6.0, 5.0, 0.55, 0.0);
            Shade {
                col: [0.62, 0.62, 0.62],
                metal: 1.0,
                rough: remap(d, 0.3, 0.8, 0.16, 0.42),
                spec: 1.0,
                ..Shade::default()
            }
        }
        "tower_panel" => {
            let h = thash(g, 0.5);
            let p = g.c.pos;
            let d = noise(sp(p, [2.5, 2.5, 0.5]), 1.5, 6.0, 0.62, 0.0);
            let mut base = mixc([0.17, 0.175, 0.18], [0.27, 0.27, 0.265], h.0);
            base = mixc(base, [0.11, 0.085, 0.06], remap(d, 0.45, 0.78, 0.0, 0.7));
            Shade {
                col: base,
                metal: 0.4,
                rough: 0.55,
                spec: 1.0,
                ..Shade::default()
            }
        }
        "tower_leaf" => {
            let h = thash(g, 0.1);
            Shade {
                col: mixc([0.045, 0.085, 0.025], [0.11, 0.16, 0.05], h.0),
                rough: 0.5,
                ..Shade::default()
            }
        }
        "tr_coat" => coat(g, false),
        "tr_cone" => coat(g, true),
        "tr_tank" => {
            let uv = g.c.uv;
            let v = g.metal_uv();
            let (r, h, b) = {
                let m = g.img("galv", v, map_tile("galv"), 1.0, [0.0, 0.0], 0.0);
                (m[0], m[1], m[2])
            };
            let m = g.grime(2.3, Some(uv), [0.0, 0.0]);
            let n = g.grime(0.7, Some(uv), [0.0, 0.0]);
            let s = g.streak(2.2, Some(uv));
            let t = g.streak(5.5, Some(uv));
            let mut col = ramp(
                r * 0.35 + m[0] * 0.40 + n[0] * 0.25 + (g.r - 0.5) * 0.16,
                &[
                    (0.2, [0.15, 0.16, 0.175]),
                    (0.5, [0.275, 0.29, 0.305]),
                    (0.82, [0.46, 0.475, 0.485]),
                ],
            );
            col = mixc(
                col,
                [0.60, 0.61, 0.61],
                sat(ss(n[1], 0.58, 0.80) * 0.35 + ss(t[0], 0.5, 0.9) * 0.22),
            );
            let d = sat(s[0] * 0.75 + ss(m[1], 0.48, 0.80) * 0.45 + b * 0.3);
            col = mixc(col, [0.070, 0.068, 0.066], d * 0.72);
            col = mixc(col, [0.20, 0.10, 0.052], sat(s[1] * 0.45 + t[1] * 0.25));
            let metal = sat(0.62 - d * 0.35);
            Shade {
                col,
                rough: 0.42 + r * 0.10 + d * 0.28,
                metal,
                spec: 1.0,
                bump: h + n[0] * 0.5,
                bump_s: 0.005,
                ..Shade::default()
            }
        }
        "tr_lattice" => {
            let m = g.grime(1.9, None, [0.3, 0.55]);
            let n = g.grime(0.5, None, [0.6, 0.2]);
            let mut col = ramp(
                m[0] * 0.6 + g.r * 0.4,
                &[
                    (0.15, [0.095, 0.088, 0.068]),
                    (0.5, [0.150, 0.140, 0.110]),
                    (0.85, [0.215, 0.200, 0.165]),
                ],
            );
            col = mixc(col, [0.16, 0.085, 0.045], sat(ss(n[1], 0.55, 0.85) * 0.45));
            Shade {
                col,
                rough: 0.80,
                metal: 0.0,
                ..Shade::default()
            }
        }
        _ => return None,
    };
    Some(sh)
}
