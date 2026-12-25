//! Port fiel de `source/assets/r1.py`: o bloco art-déco de tijolo R1, a cobertura/penthouse
//! P1, o anexo de tijolo, a caixa de aço sobre treliça, a vizinha P2 e todas as janelas
//! instanciadas. Todas as coordenadas locais seguem o Python; a matriz [`X`] leva para o mundo.
//!
//! API pública para `assets/r1_roof.rs`: [`X`], [`ROOFS`] / [`roofs`] / [`roof`], [`ZR`],
//! [`Z1`], [`Z2`], [`XB`], [`XP`], [`PIERS`], [`BAYS`], [`T1P`], [`T2P`], [`TIERS`], [`P1R`],
//! [`P1B`], [`P2R`], [`AX`], [`BX`], [`S_END`], [`S_ROOF`], [`BR`], [`LS`], [`TC`].

#![allow(clippy::too_many_arguments)]
#![allow(clippy::needless_range_loop)]

use crate::assets::kit_roof::{linspace_f32, py_round};
use crate::math::*;
use crate::mesh::{instances, Builder, Collection, Mesh, Part};
use serde_json::Value;
use std::sync::{Arc, OnceLock};

// ---------------------------------------------------------------- constants

pub const BR: &str = "brick_tan";
pub const LS: &str = "limestone";
pub const TC: &str = "terracotta";
pub const S_END: f32 = -175.0;
pub const Z2: f32 = 75.0;
pub const Z1: f32 = 84.5;
pub const ZR: f32 = 95.5;
pub const XP: f32 = 22.6;
pub const XB: f32 = 23.45;

pub const PIERS: [(f32, f32); 17] = [
    (-96.8, -99.2),
    (-102.5, -104.9),
    (-106.4, -108.2),
    (-111.7, -114.1),
    (-116.9, -119.1),
    (-121.5, -123.6),
    (-125.5, -127.7),
    (-129.4, -131.6),
    (-134.1, -136.3),
    (-138.7, -140.9),
    (-143.3, -145.5),
    (-147.9, -150.1),
    (-152.5, -154.7),
    (-157.1, -159.3),
    (-161.7, -163.9),
    (-166.3, -168.5),
    (-170.9, -173.1),
];

pub const BAYS: [usize; 4] = [0, 2, 6, 10];
pub const T2P: [[f32; 2]; 5] = [
    [20.55, -89.95],
    [18.1, -89.95],
    [18.1, -96.4],
    [20.05, -96.4],
    [20.05, S_END],
];
pub const T1P: [[f32; 2]; 5] = [
    [23.45, -92.0],
    [20.55, -92.0],
    [20.55, -98.65],
    [21.3, -98.65],
    [21.3, S_END],
];
pub const TIERS: [f32; 7] = [73.9, 63.35, 52.8, 42.25, 31.7, 21.15, 10.6];
pub const P1R: (f32, f32, f32, f32) = (32.85, -121.1, 44.75, -107.55);
pub const P1B: (f32, f32, f32, f32) = (31.55, -123.4, 47.5, -107.0);
pub const P2R: (f32, f32, f32, f32) = (47.7, -128.5, 57.9, -106.0);
pub const AX: (f32, f32, f32, f32) = (31.95, -129.0, 46.3, -123.4);
pub const BX: (f32, f32, f32, f32) = (38.2, -133.5, 42.9, -129.0);
pub const S_ROOF: f32 = -139.9;

/// `X = T(30, -110) @ R(1.0) @ T(-30, 110)` — local R1 -> mundo.
pub const X: Mat4 = Mat4([
    0.999_847_7,
    -0.017_452_406,
    0.0,
    -1.915_195_6,
    0.017_452_406,
    0.999_847_7,
    0.0,
    -0.540_325_7,
    0.0,
    0.0,
    1.0,
    0.0,
    0.0,
    0.0,
    0.0,
    1.0,
]);

// ---------------------------------------------------------------- roof registry

#[derive(Clone, Debug)]
pub struct RoofDef {
    pub name: &'static str,
    /// polígono em coordenadas de MUNDO (X @ local), como `_w(poly)` no Python
    pub poly: Vec<[f32; 2]>,
    pub z: f32,
    /// caixas de exclusão em coordenadas LOCAIS [x0, y0, x1, y1]
    pub keepout: Vec<[f32; 4]>,
}

pub static ROOFS: OnceLock<Vec<RoofDef>> = OnceLock::new();

fn round3(v: f32) -> f32 {
    py_round(v * 1000.0) / 1000.0
}

/// `_w(poly)`: `X @ [x, y, 0, 1]`, primeiras duas coordenadas arredondadas a 3 casas.
pub fn w_poly(poly: &[[f32; 2]]) -> Vec<[f32; 2]> {
    poly.iter()
        .map(|&[x, y]| {
            let p = X.point([x, y, 0.0]);
            [round3(p[0]), round3(p[1])]
        })
        .collect()
}

fn rect2(r: (f32, f32, f32, f32), i: f32) -> Vec<[f32; 2]> {
    vec![
        [r.0 + i, r.1 + i],
        [r.2 - i, r.1 + i],
        [r.2 - i, r.3 - i],
        [r.0 + i, r.3 - i],
    ]
}

fn roof_poly_local() -> Vec<[f32; 2]> {
    vec![
        [XB + 0.32, -98.3],
        [47.6, -98.3],
        [47.6, -106.0],
        [57.9, -106.0],
        [57.9, -117.0],
        [72.0, -117.0],
        [72.0, S_ROOF + 0.3],
        [XB + 0.32, S_ROOF + 0.3],
    ]
}

fn build_roofs() -> Vec<RoofDef> {
    let r1_main = RoofDef {
        name: "R1_main",
        poly: w_poly(&roof_poly_local()),
        z: ZR,
        keepout: vec![
            [P1B.0, P1B.1, P1B.2, P1B.3],
            [27.4, -120.4, 31.5, -105.4],
            [AX.0, AX.1, AX.2, AX.3],
            [BX.0, BX.1, BX.2, BX.3],
            [P2R.0, P2R.1, P2R.2, P2R.3],
            [35.6, -132.6, 38.2, -129.0],
        ],
    };
    vec![
        r1_main,
        RoofDef {
            name: "R1_T1",
            poly: w_poly(&[[21.6, -98.4], [22.55, -98.4], [22.55, S_END], [21.6, S_END]]),
            z: Z1,
            keepout: vec![],
        },
        RoofDef {
            name: "R1_T1_wing",
            poly: w_poly(&[
                [20.9, -98.4],
                [22.55, -98.4],
                [22.55, -96.8],
                [23.4, -96.8],
                [23.4, -92.3],
                [20.9, -92.3],
            ]),
            z: Z1,
            keepout: vec![],
        },
        RoofDef {
            name: "R1_T2",
            poly: w_poly(&[[20.4, -98.7], [21.25, -98.7], [21.25, S_END], [20.4, S_END]]),
            z: Z2,
            keepout: vec![],
        },
        RoofDef {
            name: "R1_T2_wing",
            poly: w_poly(&[[18.4, -96.1], [20.5, -96.1], [20.5, -90.2], [18.4, -90.2]]),
            z: Z2,
            keepout: vec![],
        },
        RoofDef {
            name: "P1",
            poly: w_poly(&rect2(P1R, 0.1)),
            z: 112.05,
            keepout: vec![],
        },
        RoofDef {
            name: "P1_base",
            poly: w_poly(&rect2(P1B, 0.3)),
            z: 100.0,
            keepout: vec![[P1R.0, P1R.1, P1R.2, P1R.3], [37.4, -123.0, 45.8, -121.1]],
        },
        RoofDef {
            name: "P2",
            poly: w_poly(&rect2(P2R, 0.35)),
            z: 112.1,
            keepout: vec![],
        },
        RoofDef {
            name: "ANNEX_A",
            poly: w_poly(&rect2(AX, 0.3)),
            z: 98.6,
            keepout: vec![],
        },
        RoofDef {
            name: "ANNEX_B",
            poly: w_poly(&rect2(BX, 0.25)),
            z: 97.75,
            keepout: vec![],
        },
        RoofDef {
            name: "BOX_tray",
            poly: w_poly(&[
                [28.65, -117.85],
                [32.35, -117.85],
                [32.35, -106.35],
                [28.65, -106.35],
            ]),
            z: 103.2,
            keepout: vec![[29.6, -114.4, 32.1, -107.8]],
        },
    ]
}

/// Os telhados de R1/penthouse/anexos/tray (equivalente ao dict `ROOFS` do Python).
pub fn roofs() -> &'static [RoofDef] {
    ROOFS.get_or_init(build_roofs)
}

pub fn roof(name: &str) -> &'static RoofDef {
    roofs()
        .iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("r1: telhado desconhecido {name}"))
}

// ---------------------------------------------------------------- small numeric helpers

fn arange(a: f32, b: f32, step: f32) -> Vec<f32> {
    if step == 0.0 {
        return Vec::new();
    }
    let n = ((b - a) / step).ceil();
    if !n.is_finite() || n <= 0.0 {
        return Vec::new();
    }
    (0..n as usize).map(|i| a + i as f32 * step).collect()
}

fn linspace(a: f32, b: f32, n: usize) -> Vec<f32> {
    linspace_f32(a, b, n)
}

fn round2(v: f32) -> f32 {
    py_round(v * 100.0) / 100.0
}

type P2 = [f32; 2];

/// `_seg(p0, p1)`: (p0, direção unitária, comprimento, normal à direita).
fn seg(p0: P2, p1: P2) -> (P2, P2, f32, P2) {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let l = (dx * dx + dy * dy).sqrt().max(1e-12);
    let d = [dx / l, dy / l];
    let r = [d[1], -d[0]];
    (p0, d, l, r)
}

fn dot2(a: P2, b: P2) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

// ---------------------------------------------------------------- tools (mouldings, walls, rails)

/// `mold`: sweep a CCW (out, z) profile along a 2-D path with mitred corners.
fn mold(
    b: &mut Builder,
    path: &[P2],
    prof: &[(f32, f32)],
    mat: &str,
    closed: bool,
    piece: Option<f32>,
    gap: f32,
    jit: f32,
    rnd: Option<f32>,
) {
    let n = path.len();
    if n < 2 {
        return;
    }
    let e_n = if closed { n } else { n - 1 };
    let svec: Vec<(P2, P2, f32, P2)> = (0..e_n).map(|e| seg(path[e], path[(e + 1) % n])).collect();
    let mit = |e0: usize, e1: usize| -> P2 {
        let a = svec[e0].3;
        let c = svec[e1].3;
        let q = (1.0 + dot2(a, c)).max(0.15);
        [(a[0] + c[0]) / q, (a[1] + c[1]) / q]
    };
    let k = prof.len();
    for e in 0..e_n {
        let (p, d, l, r) = svec[e];
        let m0 = if closed || e > 0 {
            mit((e + e_n - 1) % e_n, e)
        } else {
            r
        };
        let m1 = if closed || e < e_n - 1 {
            mit(e, (e + 1) % e_n)
        } else {
            r
        };
        let nseg = match piece {
            Some(pc) if pc > 0.0 => {
                ((l as f64 / pc as f64).round_ties_even() as i32).max(1) as usize
            }
            _ => 1,
        };
        let mut cut = linspace(0.0, l, nseg + 1);
        if nseg > 2 {
            for q in 1..nseg {
                cut[q] += (b.rng.random() - 0.5) * 0.25 * l / nseg as f32;
            }
        }
        for q in 0..nseg {
            let s0 = cut[q] + if q > 0 { gap * 0.5 } else { 0.0 };
            let s1 = cut[q + 1] - if q < nseg - 1 { gap * 0.5 } else { 0.0 };
            let rz0 = b.rng.random();
            let rz1 = b.rng.random();
            let dz = (rz0 - 0.5) * 2.0 * jit;
            let dout = (rz1 - 0.5) * 2.0 * jit;
            let ring = |s: f32, m: P2| -> Vec<V3> {
                (0..k)
                    .map(|t| {
                        let out = prof[t].0 + dout;
                        [
                            p[0] + d[0] * s + m[0] * out,
                            p[1] + d[1] * s + m[1] * out,
                            prof[t].1 + dz,
                        ]
                    })
                    .collect()
            };
            let mut v = ring(s0, if q == 0 { m0 } else { r });
            v.extend(ring(s1, if q == nseg - 1 { m1 } else { r }));
            let g = match rnd {
                Some(rv) => (rv + 0.06 * b.rng.random()) % 1.0,
                None => b.rng.random(),
            };
            let mut faces: Vec<Vec<u32>> = Vec::with_capacity(k);
            for t in 0..k {
                let j = (t + 1) % k;
                faces.push(vec![t as u32, (t + k) as u32, (j + k) as u32, j as u32]);
            }
            b.add(v.clone(), faces, mat, None, Some(g), false);
            if q > 0 || (e == 0 && !closed) {
                let f: Vec<u32> = (0..k as u32).collect();
                b.add(v.clone(), vec![f], mat, None, Some(g), false);
            }
            if q < nseg - 1 || (e == e_n - 1 && !closed) {
                let f: Vec<u32> = (k..2 * k).rev().map(|t| t as u32).collect();
                b.add(v, vec![f], mat, None, Some(g), false);
            }
        }
    }
}

/// `rp(a, c, z0, z1)`: perfil retangular.
fn rp(a: f32, c: f32, z0: f32, z1: f32) -> Vec<(f32, f32)> {
    vec![(a, z0), (c, z0), (c, z1), (a, z1)]
}

/// `wall`: flat wall with punched openings.
fn wall(
    b: &mut Builder,
    p0: P2,
    p1: P2,
    z0: f32,
    z1: f32,
    mat: &str,
    cols: &[f32],
    rows: &[f32],
    w: f32,
    h: f32,
    skip: &[(f32, f32)],
    rnd: Option<f32>,
) -> Vec<Mat4> {
    let (p, d, l, _r) = seg(p0, p1);
    let rndv = rnd.unwrap_or_else(|| b.rng.random());
    let mut verts: Vec<V3> = Vec::new();
    let mut faces: Vec<Vec<u32>> = Vec::new();
    let mut out: Vec<Mat4> = Vec::new();
    let mut cols_f: Vec<f32> = cols
        .iter()
        .copied()
        .filter(|&c| w * 0.5 + 0.05 < c && c < l - w * 0.5 - 0.05)
        .collect();
    let mut rows_f: Vec<f32> = rows
        .iter()
        .copied()
        .filter(|&z| z0 < z && z + h < z1)
        .collect();
    cols_f.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    rows_f.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut quad = |u0: f32, u1: f32, a: f32, c: f32| {
        if u1 - u0 > 1e-6 && c - a > 1e-6 {
            let base = verts.len() as u32;
            verts.push([p[0] + d[0] * u0, p[1] + d[1] * u0, a]);
            verts.push([p[0] + d[0] * u1, p[1] + d[1] * u1, a]);
            verts.push([p[0] + d[0] * u1, p[1] + d[1] * u1, c]);
            verts.push([p[0] + d[0] * u0, p[1] + d[1] * u0, c]);
            faces.push(vec![base, base + 1, base + 2, base + 3]);
        }
    };
    let mut z = z0;
    for &zi in &rows_f {
        quad(0.0, l, z, zi);
        let mut u = 0.0f32;
        for &c in &cols_f {
            let rc = round2(c);
            if skip
                .iter()
                .any(|&(a, bz)| (a - rc).abs() < 1e-6 && (bz - zi).abs() < 1e-6)
            {
                continue;
            }
            quad(u, c - w * 0.5, zi, zi + h);
            u = c + w * 0.5;
            let ang = (d[1].atan2(d[0])).to_degrees();
            out.push(Mat4::t(p[0] + d[0] * c, p[1] + d[1] * c, zi).mul(Mat4::r(ang, 2)));
        }
        quad(u, l, zi, zi + h);
        z = zi + h;
    }
    quad(0.0, l, z, z1);
    b.add(verts, faces, mat, None, Some(rndv), false);
    out
}

/// `along`: evenly spaced stations on a path: (x, y, angle_deg), moved `off` outwards.
fn along(path: &[P2], pitch: f32, inset: f32, off: f32) -> Vec<(f32, f32, f32)> {
    let mut o = Vec::new();
    for w in path.windows(2) {
        let (p, d, l, r) = seg(w[0], w[1]);
        let span = l - 2.0 * inset;
        if span < 0.05 {
            continue;
        }
        let n = ((span as f64 / pitch as f64).round_ties_even() as i32).max(1);
        let ang = (d[1].atan2(d[0])).to_degrees();
        for i in 0..n {
            let s = inset + (i as f32 + 0.5) * span / n as f32;
            o.push((
                p[0] + d[0] * s + r[0] * off,
                p[1] + d[1] * s + r[1] * off,
                ang,
            ));
        }
    }
    o
}

/// `balustrade`: cast stone balustrade (plinth, balusters, moulded top rail, pedestals).
fn balustrade(
    b: &mut Builder,
    path: &[P2],
    z: f32,
    h: f32,
    mat: &str,
    pitch: f32,
    w: f32,
    post: f32,
    off: f32,
    closed: bool,
    joint: f32,
) {
    let mut p_list: Vec<P2> = path.to_vec();
    if closed {
        p_list.push(path[0]);
    }
    let prof1 = [
        (off - w / 2.0, z),
        (off + w / 2.0, z),
        (off + w / 2.0, z + 0.07),
        (off + w / 2.0 - 0.03, z + 0.1),
        (off - w / 2.0 + 0.03, z + 0.1),
        (off - w / 2.0, z + 0.07),
    ];
    mold(
        b,
        path,
        &prof1,
        mat,
        closed,
        Some(joint),
        0.008,
        0.002,
        None,
    );
    let t = z + h;
    let prof2 = [
        (off - w / 2.0 + 0.05, t - 0.15),
        (off + w / 2.0 - 0.05, t - 0.15),
        (off + w / 2.0, t - 0.09),
        (off + w / 2.0, t - 0.03),
        (off + w / 2.0 - 0.04, t),
        (off - w / 2.0 + 0.04, t),
        (off - w / 2.0, t - 0.03),
        (off - w / 2.0, t - 0.09),
    ];
    mold(
        b,
        path,
        &prof2,
        mat,
        closed,
        Some(joint),
        0.010,
        0.004,
        None,
    );
    for (x, y, a) in along(&p_list, pitch, 0.17, off) {
        if b.rng.random() < 0.012 {
            continue;
        }
        let rot = a + b.rng.normal(1.2);
        let m = Mat4::t(x, y, z + 0.1).mul(Mat4::r(rot, 2));
        let k = b.rng.random();
        let q = post / 2.0;
        let hh = h - 0.25;
        b.boxm([-q, -q, 0.0], [q, q, hh], mat, 0.012, Some(m), Some(k), "");
        for (zc, g) in [
            (0.0f32, 0.022f32),
            (hh - 0.07, 0.022),
            (hh * 0.5 - 0.03, 0.014),
        ] {
            b.boxm(
                [-q - g, -q - g, zc],
                [q + g, q + g, zc + 0.07],
                mat,
                0.01,
                Some(m),
                Some(k),
                "",
            );
        }
    }
    let n = p_list.len();
    let count = if closed { n - 1 } else { n };
    for i in 0..count {
        let r = if !closed && (i == 0 || i == n - 1) {
            if i == 0 {
                seg(p_list[0], p_list[1]).3
            } else {
                seg(p_list[n - 2], p_list[n - 1]).3
            }
        } else {
            let a = seg(p_list[if i > 0 { i - 1 } else { n - 2 }], p_list[i]).3;
            let c = seg(p_list[i], p_list[i + 1]).3;
            let q = (1.0 + dot2(a, c)).max(0.15);
            [(a[0] + c[0]) / q, (a[1] + c[1]) / q]
        };
        let x = p_list[i][0] + r[0] * off;
        let y = p_list[i][1] + r[1] * off;
        let k = b.rng.random();
        b.boxm(
            [x - 0.17, y - 0.17, z],
            [x + 0.17, y + 0.17, t],
            mat,
            0.015,
            None,
            Some(k),
            "",
        );
        b.boxm(
            [x - 0.21, y - 0.21, t],
            [x + 0.21, y + 0.21, t + 0.07],
            mat,
            0.02,
            None,
            Some(k),
            "",
        );
    }
}

/// `piperail`: welded pipe guard rail with pickets and base flanges.
fn piperail(
    b: &mut Builder,
    path: &[P2],
    z: f32,
    h: f32,
    mat: &str,
    pitch: f32,
    off: f32,
    post: f32,
) {
    for (zz, rr) in [(z + h, 0.028f32), (z + h * 0.55, 0.02), (z + 0.12, 0.02)] {
        for w in path.windows(2) {
            let (p, d, l, r) = seg(w[0], w[1]);
            let q0 = [p[0] + r[0] * off, p[1] + r[1] * off];
            let q1 = [p[0] + d[0] * l + r[0] * off, p[1] + d[1] * l + r[1] * off];
            b.cyl(
                [q0[0], q0[1], zz],
                [q1[0], q1[1], zz],
                rr,
                mat,
                8,
                None,
                true,
                None,
                true,
            );
        }
    }
    let mut posts = along(path, post, 0.0, off);
    for &p in path {
        posts.push((p[0], p[1], 0.0));
    }
    for (x, y, _a) in posts {
        b.cyl(
            [x, y, z],
            [x, y, z + h],
            0.026,
            mat,
            8,
            None,
            true,
            None,
            true,
        );
        b.cyl(
            [x, y, z],
            [x, y, z + 0.02],
            0.07,
            mat,
            8,
            None,
            true,
            None,
            true,
        );
    }
    if pitch != 0.0 {
        for (x, y, a) in along(path, pitch, 0.05, off) {
            b.cbox(
                [x, y, z + 0.12 + (h - 0.12) / 2.0],
                [0.045, 0.018, h - 0.14],
                mat,
                0.0,
                a,
                None,
                "",
            );
        }
    }
}

// ---------------------------------------------------------------- windows

/// `ac_unit`: through-window air conditioner.
fn ac_unit(b: &mut Builder, w: f32, z: f32, _seed: usize) {
    let m = if b.rng.random() < 0.6 {
        "metal_white"
    } else {
        "metal_galv_dirty"
    };
    let a = Mat4::t(0.0, 0.0, z).mul(Mat4::r(-2.5, 0));
    b.boxm(
        [-0.31, -0.46, 0.02],
        [0.31, 0.12, 0.42],
        m,
        0.012,
        Some(a),
        None,
        "",
    );
    let k = b.rng.random();
    b.boxm(
        [-0.27, -0.466, 0.05],
        [0.27, -0.459, 0.38],
        "interior_dark",
        0.0,
        Some(a),
        Some(k),
        "",
    );
    for i in 0..11 {
        let zz = 0.06 + i as f32 * 0.029;
        b.boxm(
            [-0.28, -0.482, zz],
            [0.28, -0.464, zz + 0.01],
            m,
            0.0,
            Some(a),
            Some(k),
            "",
        );
    }
    for s in [-1.0f32, 1.0] {
        for i in 0..6 {
            let zz = 0.10 + i as f32 * 0.045;
            b.boxm(
                [s * 0.309, -0.40, zz],
                [s * 0.318, -0.12, zz + 0.015],
                "metal_dark",
                0.0,
                Some(a),
                Some(k),
                "",
            );
        }
        b.beam(
            [s * 0.24, 0.0, -0.28],
            [s * 0.24, -0.40, 0.0],
            0.03,
            0.03,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.boxm(
            [s * 0.24 - 0.015, -0.44, -0.015],
            [s * 0.24 + 0.015, 0.02, 0.015],
            "metal_rust",
            0.0,
            None,
            None,
            "",
        );
        b.boxm(
            [s * 0.31, 0.11, 0.0],
            [s * w / 2.0 * 0.94, 0.135, 0.42],
            "plastic_white",
            0.0,
            None,
            None,
            "",
        );
    }
    b.tube(
        &[[0.2, -0.4, 0.02], [0.2, -0.43, -0.1], [0.22, -0.2, -0.5]],
        0.008,
        "rubber_black",
        5,
        None,
        true,
        None,
    );
}

fn window_sash(
    b: &mut Builder,
    z0: f32,
    z1: f32,
    y: f32,
    mun: usize,
    w: f32,
    f: f32,
    fr: &str,
    k: f32,
) {
    let s = 0.048;
    let ww = w / 2.0;
    let a = -ww + f;
    let c = ww - f;
    for (lo, hi) in [
        ([a, y, z0], [a + s, y + 0.04, z1]),
        ([c - s, y, z0], [c, y + 0.04, z1]),
        ([a + s, y, z0], [c - s, y + 0.04, z0 + s * 1.2]),
        ([a + s, y, z1 - s], [c - s, y + 0.04, z1]),
    ] {
        b.boxm(lo, hi, fr, 0.005, None, Some(k), "");
    }
    let t0 = b.rng.normal(0.0035);
    let t1 = b.rng.normal(0.0035);
    let gy = y + 0.02;
    b.quad(
        [a + s, gy - t0, z0 + s],
        [c - s, gy + t0, z0 + s],
        [c - s, gy + t0 + t1, z1 - s],
        [a + s, gy - t0 + t1, z1 - s],
        "glass_window",
        None,
        None,
    );
    if mun > 0 {
        let vals = linspace(a + s, c - s, mun + 2);
        for &x in &vals[1..vals.len() - 1] {
            b.boxm(
                [x - 0.012, y + 0.004, z0 + s],
                [x + 0.012, y + 0.032, z1 - s],
                fr,
                0.0,
                None,
                Some(k),
                "",
            );
        }
        if mun > 1 {
            let zm = (z0 + z1) / 2.0;
            b.boxm(
                [a + s, y + 0.006, zm - 0.012],
                [c - s, y + 0.03, zm + 0.012],
                fr,
                0.0,
                None,
                Some(k),
                "",
            );
        }
    }
}

/// `window`: one complete punched window (`plain | open | ac | guard | board | half`).
fn window(w: f32, h: f32, kind: &str, seed: usize) -> Builder {
    let mut b = Builder::new(&format!("win{}{}{}", w, kind, seed));
    let d = 0.27f32;
    let fr = [
        "metal_white",
        "metal_dark",
        "metal_green",
        "metal_white",
        "metal_grey",
        "metal_black",
    ][seed % 6];
    let ww = w / 2.0;
    let k = b.rng.random();
    let quads: [[V3; 4]; 4] = [
        [[-ww, 0.0, 0.0], [-ww, d, 0.0], [-ww, d, h], [-ww, 0.0, h]],
        [[ww, d, 0.0], [ww, 0.0, 0.0], [ww, 0.0, h], [ww, d, h]],
        [[-ww, 0.0, h], [-ww, d, h], [ww, d, h], [ww, 0.0, h]],
        [[-ww, 0.0, 0.0], [ww, 0.0, 0.0], [ww, d, 0.0], [-ww, d, 0.0]],
    ];
    for q in quads {
        b.quad(q[0], q[1], q[2], q[3], BR, None, Some(k));
    }
    let verts = vec![
        [-ww - 0.09, -0.085, -0.115],
        [ww + 0.09, -0.085, -0.115],
        [ww + 0.09, 0.02, -0.115],
        [-ww - 0.09, 0.02, -0.115],
        [-ww - 0.09, -0.085, -0.02],
        [ww + 0.09, -0.085, -0.02],
        [ww + 0.09, d, 0.03],
        [-ww - 0.09, d, 0.03],
    ];
    let faces = vec![
        vec![0, 1, 5, 4],
        vec![4, 5, 6, 7],
        vec![1, 2, 6, 5],
        vec![3, 0, 4, 7],
        vec![0, 3, 2, 1],
    ];
    b.add(verts, faces, LS, None, None, false);
    let n = ((w + 0.36) / 0.077) as i32;
    let g = b.rng.random();
    for i in 0..n {
        let x = -(w + 0.36) / 2.0 + (i as f32 + 0.5) * (w + 0.36) / n as f32;
        let ylo = -0.016 - 0.004 * b.rng.random();
        let rnd_i = (g + 0.25 * b.rng.random()) % 1.0;
        let mat = if seed % 3 != 0 { "brick_red" } else { BR };
        b.boxm(
            [x - 0.032, ylo, h],
            [x + 0.032, 0.02, h + 0.215],
            mat,
            0.0,
            None,
            Some(rnd_i),
            "Y",
        );
    }
    b.boxm(
        [-ww - 0.2, -0.03, h + 0.215],
        [ww + 0.2, 0.02, h + 0.275],
        BR,
        0.0,
        None,
        None,
        "",
    );
    let y0 = 0.13f32;
    let f = 0.055f32;
    for (lo, hi) in [
        ([-ww, y0, 0.03], [-ww + f, y0 + 0.12, h]),
        ([ww - f, y0, 0.03], [ww, y0 + 0.12, h]),
        ([-ww + f, y0, h - f], [ww - f, y0 + 0.12, h]),
        ([-ww + f, y0, 0.03], [ww - f, y0 + 0.14, 0.03 + f]),
    ] {
        b.boxm(lo, hi, fr, 0.006, None, Some(k), "");
    }
    if kind == "board" {
        b.boxm(
            [-ww + f, y0 + 0.03, 0.08],
            [ww - f, y0 + 0.05, h - f],
            "wood_plank",
            0.0,
            None,
            None,
            "",
        );
        b.beam(
            [-ww + 0.1, y0 + 0.02, h * 0.3],
            [ww - 0.1, y0 + 0.02, h * 0.34],
            0.09,
            0.03,
            "wood_plank",
            [0.0, 1.0, 0.0],
            0.0,
            None,
        );
        return b;
    }
    let mid = h * 0.5;
    let up = match kind {
        "open" => 0.45,
        "ac" => 0.44,
        "half" => 0.16,
        _ => 0.0,
    };
    let mun = [0usize, 1, 0, 2, 0, 1][seed % 6];
    window_sash(&mut b, mid - 0.02, h - f, y0 + 0.015, mun, w, f, fr, k);
    window_sash(
        &mut b,
        0.08 + up,
        mid + 0.02 + up,
        y0 + 0.06,
        mun,
        w,
        f,
        fr,
        k,
    );
    if up != 0.0 {
        b.quad(
            [-ww, d - 0.005, 0.0],
            [ww, d - 0.005, 0.0],
            [ww, d - 0.005, up + 0.1],
            [-ww, d - 0.005, up + 0.1],
            "interior_dark",
            None,
            None,
        );
    }
    if kind == "ac" {
        ac_unit(&mut b, w, 0.08, 0);
    }
    if kind == "guard" {
        for x in linspace(-ww + 0.06, ww - 0.06, 8) {
            b.cyl(
                [x, -0.03, 0.04],
                [x, -0.03, h * 0.62],
                0.009,
                "metal_black",
                6,
                None,
                true,
                None,
                true,
            );
        }
        for z in [0.12, h * 0.33, h * 0.6] {
            b.boxm(
                [-ww - 0.03, -0.045, z],
                [ww + 0.03, -0.02, z + 0.03],
                "metal_black",
                0.0,
                None,
                None,
                "",
            );
        }
    }
    b
}

pub const KINDS: [&str; 14] = [
    "plain", "plain", "plain", "plain", "plain", "plain", "open", "half", "half", "ac", "ac", "ac",
    "guard", "board",
];
pub const PROB: [f32; 14] = [
    0.11, 0.11, 0.11, 0.11, 0.11, 0.11, 0.04, 0.04, 0.04, 0.06, 0.06, 0.055, 0.03, 0.015,
];

fn weighted_choice(r: &mut Rng, prob: &[f32]) -> usize {
    let total: f32 = prob.iter().sum();
    let u = r.random() * total;
    let mut acc = 0.0f32;
    for (i, &p) in prob.iter().enumerate() {
        acc += p;
        if u < acc {
            return i;
        }
    }
    prob.len() - 1
}

/// `put_windows`: cria as 14 malhas de janela e instancia-as nas matrizes `mats`.
fn put_windows(name: &str, mats: &[Mat4], w: f32, h: f32, coll: &mut Collection) {
    if mats.is_empty() {
        return;
    }
    let mut sources: Vec<Arc<Mesh>> = Vec::with_capacity(KINDS.len());
    for (i, &k) in KINDS.iter().enumerate() {
        let b = window(w, h, k, i);
        sources.push(Arc::new(b.mesh(&format!("{}_{}", name, i))));
    }
    let mut r = rng(format!("{}w", name));
    let which: Vec<usize> = (0..mats.len())
        .map(|_| weighted_choice(&mut r, &PROB))
        .collect();
    instances(name, &sources, mats, coll, Some(&which));
}

// ---------------------------------------------------------------- steelwork shared by P1 / P2

/// `door`: steel door in a -Y facing wall.
fn door(b: &mut Builder, x: f32, y: f32, z: f32, w: f32, h: f32, mat: &str) {
    let k = b.rng.random();
    let tr = Mat4::t(x, y, z);
    for (lo, hi) in [
        ([-w / 2.0 - 0.07, -0.03, 0.0], [-w / 2.0, 0.06, h + 0.07]),
        ([w / 2.0, -0.03, 0.0], [w / 2.0 + 0.07, 0.06, h + 0.07]),
        ([-w / 2.0, -0.03, h], [w / 2.0, 0.06, h + 0.07]),
    ] {
        b.boxm(lo, hi, "metal_dark", 0.006, Some(tr), Some(k), "");
    }
    b.boxm(
        [-w / 2.0, -0.012, 0.02],
        [w / 2.0, 0.03, h],
        mat,
        0.004,
        Some(tr),
        None,
        "",
    );
    b.boxm(
        [-w / 2.0 + 0.1, -0.022, 0.12],
        [w / 2.0 - 0.1, -0.011, 0.62],
        "metal_galv_dirty",
        0.003,
        Some(tr),
        None,
        "",
    );
    b.boxm(
        [-w / 2.0 - 0.15, -0.16, -0.08],
        [w / 2.0 + 0.15, 0.02, 0.02],
        "concrete_dirty",
        0.015,
        Some(tr),
        None,
        "",
    );
    b.cyl(
        [x + w / 2.0 - 0.1, y - 0.07, z + 1.0],
        [x + w / 2.0 - 0.1, y - 0.01, z + 1.0],
        0.025,
        "metal_alu",
        8,
        None,
        true,
        None,
        true,
    );
    b.boxm(
        [-w / 2.0 - 0.2, -0.34, h + 0.22],
        [w / 2.0 + 0.2, 0.02, h + 0.27],
        "metal_rust",
        0.01,
        Some(tr.mul(Mat4::r(8.0, 0))),
        None,
        "",
    );
    b.cyl(
        [x + w / 2.0 + 0.3, y - 0.16, z + h + 0.02],
        [x + w / 2.0 + 0.3, y - 0.02, z + h + 0.1],
        0.06,
        "metal_black",
        10,
        Some(0.03),
        true,
        None,
        true,
    );
}

/// `platform`: fire-escape balcony hung on a -Y facing wall at y=yw.
fn platform(
    b: &mut Builder,
    x0: f32,
    x1: f32,
    yw: f32,
    dep: f32,
    z: f32,
    hole: Option<(f32, f32, f32, f32)>,
    sides: &str,
    mat: &str,
    brace: bool,
) {
    let y0 = yw - dep;
    let k = b.rng.random();
    for y in [y0 + 0.03, yw - 0.05] {
        b.ibeam(
            [x0, y, z - 0.07],
            [x1, y, z - 0.07],
            0.06,
            0.13,
            mat,
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    let nbeam = ((((x1 - x0) as f64 / 1.35).round_ties_even() as i32) + 1).max(2) as usize;
    for x in linspace(x0 + 0.03, x1 - 0.03, nbeam) {
        b.beam(
            [x, y0, z - 0.06],
            [x, yw, z - 0.06],
            0.05,
            0.09,
            mat,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        if brace {
            b.angle(
                [x, yw - 0.01, z - 1.15],
                [x, y0 + 0.12, z - 0.12],
                0.06,
                mat,
                0.012,
                [0.0, 0.0, 1.0],
                None,
            );
            b.boxm(
                [x - 0.08, yw - 0.02, z - 1.3],
                [x + 0.08, yw + 0.01, z - 1.0],
                mat,
                0.0,
                None,
                None,
                "",
            );
        }
    }
    let y_start = y0 + 0.07f32;
    let y_stop = yw - 0.04f32;
    let y_step = 0.078f32;
    let ny = ((y_stop as f64 - y_start as f64) / y_step as f64).ceil() as usize;
    for kk in 0..ny {
        let y64 = y_start as f64 + kk as f64 * y_step as f64;
        let y = y64 as f32;
        let parts: Vec<(f32, f32)> = match hole {
            Some(h) if (h.2 as f64) < y64 && y64 < (h.3 as f64) => {
                vec![(x0, h.0), (h.1, x1)]
            }
            _ => vec![(x0, x1)],
        };
        for (a, c) in parts {
            let zlo = z - 0.03 + b.rng.normal(0.002);
            let rnd_i = (k + 0.12 * b.rng.random()) % 1.0;
            b.boxm(
                [a, y - 0.021, zlo],
                [c, y + 0.021, z - 0.004],
                mat,
                0.0,
                None,
                Some(rnd_i),
                "",
            );
        }
    }
    for x in arange(x0 + 0.2, x1, 0.45) {
        b.boxm(
            [x - 0.01, y0, z - 0.004],
            [x + 0.01, yw, z + 0.002],
            mat,
            0.0,
            None,
            None,
            "",
        );
    }
    let paths: [(&str, P2, P2); 3] = [
        ("x", [x0 + 0.03, yw], [x0 + 0.03, y0 + 0.03]),
        ("y", [x0 + 0.03, y0 + 0.03], [x1 - 0.03, y0 + 0.03]),
        ("X", [x1 - 0.03, y0 + 0.03], [x1 - 0.03, yw]),
    ];
    for ch in sides.chars() {
        let (p, q) = paths
            .iter()
            .find(|(name, _, _)| *name == ch.to_string().as_str())
            .map(|x| (x.1, x.2))
            .unwrap_or_else(|| panic!("platform: side inválido {ch}"));
        let dx = q[0] - p[0];
        let dy = q[1] - p[1];
        let l = (dx * dx + dy * dy).sqrt();
        let a = dy.atan2(dx).to_degrees();
        for (zz, t) in [(1.08f32, 0.045f32), (0.58, 0.03), (0.09, 0.03)] {
            b.beam(
                [p[0], p[1], z + zz],
                [q[0], q[1], z + zz],
                t,
                t * 0.6,
                mat,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        let npost = (((l as f64 / 1.35).round_ties_even() as i32) + 1).max(2);
        for i in 0..npost {
            let s = i as f32 / (npost - 1) as f32;
            let x = p[0] + dx * s;
            let y = p[1] + dy * s;
            b.beam(
                [x, y, z - 0.05],
                [x, y, z + 1.1],
                0.045,
                0.045,
                mat,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        let npick = (l / 0.14) as i32;
        for i in 0..npick {
            let s = (i as f32 + 0.5) / npick as f32;
            let x = p[0] + dx * s;
            let y = p[1] + dy * s;
            let rot = a + b.rng.normal(4.0);
            b.cbox(
                [x, y, z + 0.58],
                [0.014, 0.014, 1.0],
                mat,
                0.0,
                rot,
                Some(k),
                "",
            );
        }
    }
}

/// `stair`: open-tread steel stair.
fn stair(b: &mut Builder, x0: f32, z0: f32, x1: f32, z1: f32, y: f32, w: f32, mat: &str) {
    let n = ((py_round((z0 - z1).abs() / 0.215) as i32).max(3)) as usize;
    let k = b.rng.random();
    for sy in [-w / 2.0, w / 2.0] {
        b.beam(
            [x0, y + sy, z0 - 0.05],
            [x1, y + sy, z1],
            0.035,
            0.2,
            mat,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.cyl(
            [x0, y + sy, z0 + 0.88],
            [x1, y + sy, z1 + 0.92],
            0.02,
            mat,
            8,
            None,
            true,
            None,
            true,
        );
        b.cyl(
            [x0, y + sy, z0 + 0.45],
            [x1, y + sy, z1 + 0.47],
            0.013,
            mat,
            6,
            None,
            true,
            None,
            true,
        );
        let ts = linspace(0.03, 0.97, 6);
        for t in ts {
            let xx = x0 + (x1 - x0) * t;
            let zz = z0 + (z1 - z0) * t;
            b.beam(
                [xx, y + sy, zz - 0.1],
                [xx, y + sy, zz + 0.92],
                0.03,
                0.03,
                mat,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
    for i in 1..n {
        let t = i as f32 / n as f32;
        let xx = x0 + (x1 - x0) * t;
        let zz = z0 + (z1 - z0) * t;
        for q in [-0.085f32, 0.0, 0.085] {
            b.boxm(
                [xx + q - 0.033, y - w / 2.0, zz - 0.012],
                [xx + q + 0.033, y + w / 2.0, zz + 0.012],
                mat,
                0.0,
                None,
                Some(k),
                "",
            );
        }
    }
}

/// `downpipe`: rain leader standing off a wall; `n` = outward 2-D normal.
fn downpipe(
    b: &mut Builder,
    x: f32,
    y: f32,
    z0: f32,
    z1: f32,
    n: P2,
    r: f32,
    mat: &str,
    head: bool,
) {
    let c = [x + n[0] * (r + 0.05), y + n[1] * (r + 0.05)];
    b.cyl(
        [c[0], c[1], z0],
        [c[0], c[1], z1],
        r,
        mat,
        12,
        None,
        true,
        None,
        true,
    );
    for z in arange(z0 + 0.8, z1, 2.6) {
        b.cyl(
            [c[0], c[1], z],
            [c[0], c[1], z + 0.07],
            r + 0.015,
            mat,
            12,
            None,
            true,
            None,
            true,
        );
        b.beam(
            [c[0], c[1], z + 0.035],
            [x, y, z + 0.035],
            0.05,
            0.04,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    if head {
        let h = r * 2.4;
        b.boxm(
            [c[0] - h, c[1] - h, z1 - 0.05],
            [c[0] + h, c[1] + h, z1 + 0.3],
            mat,
            0.015,
            None,
            None,
            "",
        );
    }
}

// ---------------------------------------------------------------- R1 body

fn slots() -> Vec<(f32, f32)> {
    PIERS
        .windows(2)
        .map(|w| {
            let a = w[0];
            let c = w[1];
            ((a.1 + c.0) / 2.0, a.1 - c.0)
        })
        .collect()
}

fn main_path() -> Vec<P2> {
    let mut p: Vec<P2> = vec![
        [47.6, -98.0],
        [34.5, -98.0],
        [34.5, -96.8],
        [29.9, -96.8],
        [29.9, -98.0],
        [27.2, -98.0],
        [27.2, -96.8],
        [XP + 0.08, -96.8],
    ];
    for &i in &BAYS {
        let y0 = PIERS[i].0;
        let y1 = PIERS[i].1;
        if i != 0 {
            p.push([XB, y0]);
            p.push([XP + 0.08, y0]);
        }
        p.push([XP + 0.08, y1]);
        p.push([XB, y1]);
    }
    p.push([XB, S_ROOF]);
    p.push([72.0, S_ROOF]);
    p
}

fn pier(b: &mut Builder, y1: f32, y0: f32, i: usize) {
    let k = b.rng.random();
    let (x0, x1) = (XP, XB);
    let t = ZR - 0.36;
    let e = 0.36f32;
    let d = 0.045f32;
    b.boxm(
        [x0 + d, y0, Z1],
        [x1 + 0.02, y1, t],
        BR,
        0.0,
        None,
        Some(k),
        "XzZ",
    );
    for (a, c) in [(y0, y0 + e), (y1 - e, y1)] {
        b.boxm([x0, a, Z1], [x0 + d, c, t], BR, 0.0, None, Some(k), "XzZ");
    }
    b.boxm(
        [x0, y0 + e, Z1],
        [x0 + d, y1 - e, Z1 + 1.1],
        BR,
        0.0,
        None,
        Some(k),
        "XyYz",
    );
    b.boxm(
        [x0, y0 + e, t - 1.25],
        [x0 + d, y1 - e, t],
        BR,
        0.0,
        None,
        Some(k),
        "XyYZ",
    );
    let w: Vec<P2> = vec![[x1, y1], [x0, y1], [x0, y0], [x1, y0]];
    mold(
        b,
        &w,
        &[
            (-0.01, Z1),
            (0.05, Z1),
            (0.05, Z1 + 0.42),
            (0.0, Z1 + 0.5),
            (-0.01, Z1 + 0.5),
        ],
        "brick_brown",
        false,
        None,
        0.008,
        0.0,
        None,
    );
    for z in [88.05f32, 91.55] {
        let p = rp(-0.01, 0.016, z, z + 0.215);
        mold(b, &w, &p, "brick_brown", false, None, 0.008, 0.0, Some(k));
        let p = rp(-0.01, 0.03, z + 0.215, z + 0.275);
        mold(b, &w, &p, TC, false, Some(0.6), 0.008, 0.0, None);
    }
    for j in 0..4 {
        let z0 = t - 0.30 + j as f32 * 0.075;
        let z1 = t - 0.30 + (j + 1) as f32 * 0.075;
        let p = rp(-0.01, 0.018 * (j + 1) as f32, z0, z1);
        mold(b, &w, &p, BR, false, None, 0.008, 0.0, Some(k));
    }
    let z = t - 1.02;
    mold(
        b,
        &w,
        &[
            (-0.01, z),
            (0.03, z),
            (0.045, z + 0.04),
            (0.045, z + 0.30),
            (0.03, z + 0.34),
            (-0.01, z + 0.34),
        ],
        TC,
        false,
        Some(0.55),
        0.008,
        0.0,
        None,
    );
    for yy in arange(y0 + 0.3, y1 - 0.2, 0.42) {
        b.boxm(
            [x0 - 0.075, yy - 0.09, z + 0.08],
            [x0 - 0.04, yy + 0.09, z + 0.26],
            TC,
            0.012,
            None,
            None,
            "X",
        );
    }
    let n = if y1 - y0 < 2.0 { 2 } else { 3 };
    for a in 0..n {
        let ya = y0 - 0.09 + (y1 - y0 + 0.18) * a as f32 / n as f32;
        let yb = y0 - 0.09 + (y1 - y0 + 0.18) * (a + 1) as f32 / n as f32;
        let ztop = t + 0.17 + b.rng.random() * 0.008;
        b.boxm(
            [x0 - 0.1, ya + 0.004, t],
            [x1, yb - 0.004, ztop],
            LS,
            0.02,
            None,
            None,
            "",
        );
    }
    let xa = if BAYS.contains(&i) { XP + 0.08 } else { XB };
    b.boxm(
        [xa, y0, t],
        [XB + 0.1, y1, ZR - 0.1],
        BR,
        0.0,
        None,
        Some(k),
        "XzZ",
    );
    if !BAYS.contains(&i) {
        let ny = ((y1 - y0) / 0.27) as i32;
        for a in 0..2 {
            for q in 0..ny {
                if b.rng.random() < 0.06 {
                    continue;
                }
                let yy = y0 + 0.02 + (q as f32 + 0.5) * (y1 - y0 - 0.04) / ny as f32;
                let zsz = 0.06 + 0.012 * b.rng.random();
                let rot = b.rng.normal(0.8);
                b.cbox(
                    [x0 + 0.16 + a as f32 * 0.3, yy, t + 0.185],
                    [0.275, (y1 - y0) / ny as f32 - 0.02, zsz],
                    "concrete_dirty",
                    0.008,
                    rot,
                    None,
                    "",
                );
            }
        }
    }
    if b.rng.random() < 0.5 {
        let ym = (y0 + y1) / 2.0;
        b.cyl(
            [x0 + 0.04, ym, 90.2],
            [x0 - 0.03, ym, 90.2],
            0.17,
            "metal_rust_dark",
            8,
            None,
            true,
            None,
            true,
        );
        b.cyl(
            [x0 - 0.03, ym, 90.2],
            [x0 - 0.07, ym, 90.2],
            0.05,
            "metal_rust_dark",
            6,
            None,
            true,
            None,
            true,
        );
    }
}

fn slot(b: &mut Builder, y1: f32, y0: f32, _i: usize) -> Vec<Mat4> {
    let l = y1 - y0;
    let c = l / 2.0;
    let narrow = l < 1.6;
    let rows = [85.5f32, 88.95, 92.4];
    let cols: Vec<f32> = if narrow { vec![] } else { vec![c] };
    let w = wall(
        b,
        [XB, y1],
        [XB, y0],
        Z1,
        ZR - 0.1,
        BR,
        &cols,
        &rows,
        1.3,
        1.95,
        &[],
        None,
    );
    if narrow {
        return Vec::new();
    }
    for z in [Z1 + 0.2, 87.75, 91.2] {
        if z < 85.0 {
            continue;
        }
        b.boxm(
            [XB - 0.05, y0 + c - 0.72, z],
            [XB + 0.01, y0 + c + 0.72, z + 0.9],
            TC,
            0.012,
            None,
            None,
            "X",
        );
        for q in 0..4 {
            let y = y0 + c - 0.6 + q as f32 * 0.31;
            b.boxm(
                [XB - 0.085, y, z + 0.1],
                [XB - 0.045, y + 0.25, z + 0.8],
                TC,
                0.014,
                None,
                None,
                "X",
            );
        }
    }
    let p = rp(-0.01, 0.05, ZR - 0.5, ZR - 0.3);
    mold(
        b,
        &[[XB, y1], [XB, y0]],
        &p,
        TC,
        false,
        Some(0.6),
        0.008,
        0.0,
        None,
    );
    b.boxm(
        [XP + 0.05, y0, Z1],
        [XB, y1, Z1 + 0.14],
        "brick_brown",
        0.0,
        None,
        None,
        "",
    );
    w
}

fn body(b: &mut Builder, _coll: &mut Collection) -> (Vec<Mat4>, Vec<Mat4>) {
    let mut wa: Vec<Mat4> = Vec::new();
    let mut wb: Vec<Mat4> = Vec::new();
    let mut cent: Vec<f32> = slots()
        .iter()
        .filter(|(_, l)| *l > 1.6)
        .map(|(c, _)| *c)
        .chain(PIERS[1..].iter().map(|(a, c)| (a + c) / 2.0))
        .collect();
    cent.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let mp = main_path();
    for w in mp[..7].windows(2) {
        let _ = w;
    }
    for i in 0..7 {
        wall(
            b,
            mp[i],
            mp[i + 1],
            Z2 - 3.0,
            ZR - 0.1,
            BR,
            &[],
            &[],
            1.15,
            1.8,
            &[],
            None,
        );
    }
    b.boxm(
        [XB, S_END, 0.0],
        [72.0, S_END + 0.3, ZR - 0.1],
        BR,
        0.0,
        None,
        None,
        "",
    );
    wall(
        b,
        [72.0, S_END],
        [72.0, -117.0],
        60.0,
        ZR,
        "brick_brown",
        &[],
        &[],
        1.15,
        1.8,
        &[],
        None,
    );
    wall(
        b,
        [72.0, -117.0],
        [57.9, -117.0],
        0.0,
        ZR,
        "brick_brown",
        &[],
        &[],
        1.15,
        1.8,
        &[],
        None,
    );
    wall(
        b,
        [47.6, -106.0],
        [47.6, -98.0],
        60.0,
        ZR,
        "brick_brown",
        &[],
        &[],
        1.15,
        1.8,
        &[],
        None,
    );
    for (i, &(y1, y0)) in PIERS.iter().enumerate() {
        pier(b, y1, y0, i);
    }
    for (i, w) in PIERS.windows(2).enumerate() {
        let mut res = slot(b, w[0].1, w[1].0, i);
        wb.append(&mut res);
    }
    b.prism(
        &roof_poly_local(),
        ZR - 0.3,
        ZR,
        "roof_silver",
        true,
        false,
        false,
        None,
        None,
    );
    b.prism(
        &[[XB, S_END], [72.0, S_END], [72.0, S_ROOF], [XB, S_ROOF]],
        ZR - 0.3,
        ZR,
        "roof_silver",
        true,
        false,
        false,
        None,
        None,
    );
    b.prism(
        &[[22.6, -98.4], [27.4, -98.4], [27.4, -96.8], [22.6, -96.8]],
        ZR - 0.3,
        ZR - 0.001,
        "roof_silver",
        true,
        false,
        false,
        None,
        None,
    );
    b.prism(
        &[[29.7, -98.4], [34.7, -98.4], [34.7, -96.8], [29.7, -96.8]],
        ZR - 0.3,
        ZR - 0.001,
        "roof_silver",
        true,
        false,
        false,
        None,
        None,
    );
    for &i in &BAYS {
        b.prism(
            &[
                [XP + 0.3, PIERS[i].1 - 0.02],
                [XB + 0.4, PIERS[i].1 - 0.02],
                [XB + 0.4, PIERS[i].0 + 0.02],
                [XP + 0.3, PIERS[i].0 + 0.02],
            ],
            ZR - 0.1,
            ZR + 0.2,
            "concrete_dirty",
            true,
            false,
            false,
            None,
            None,
        );
    }
    let p = rp(-0.32, 0.0, ZR - 0.1, ZR + 0.34);
    mold(b, &mp, &p, BR, false, None, 0.008, 0.0, None);
    mold(
        b,
        &mp,
        &[
            (-0.36, ZR + 0.34),
            (0.05, ZR + 0.34),
            (0.05, ZR + 0.40),
            (-0.36, ZR + 0.43),
        ],
        TC,
        false,
        Some(1.2),
        0.008,
        0.003,
        None,
    );
    mold(
        b,
        &mp,
        &[
            (-0.50, ZR),
            (-0.32, ZR),
            (-0.32, ZR + 0.26),
            (-0.345, ZR + 0.26),
            (-0.36, ZR + 0.10),
        ],
        "roof_tar",
        false,
        None,
        0.008,
        0.0,
        None,
    );
    let p = rp(-0.36, -0.34, ZR + 0.2, ZR + 0.27);
    mold(
        b,
        &mp,
        &p,
        "metal_galv_dirty",
        false,
        Some(2.4),
        0.003,
        0.004,
        None,
    );
    let ep: Vec<P2> = vec![[72.0, S_ROOF], [72.0, -117.0], [57.9, -117.0]];
    let p = rp(-0.3, 0.0, ZR - 0.1, ZR + 0.9);
    mold(b, &ep, &p, "brick_brown", false, None, 0.008, 0.0, None);
    mold(
        b,
        &ep,
        &[
            (-0.36, ZR + 0.9),
            (0.06, ZR + 0.9),
            (0.06, ZR + 0.97),
            (-0.36, ZR + 1.0),
        ],
        LS,
        false,
        Some(1.4),
        0.008,
        0.003,
        None,
    );
    mold(
        b,
        &ep,
        &[
            (-0.45, ZR),
            (-0.3, ZR),
            (-0.3, ZR + 0.35),
            (-0.33, ZR + 0.35),
        ],
        "roof_tar",
        false,
        None,
        0.008,
        0.0,
        None,
    );
    let k = 8usize;
    balustrade(
        b,
        &mp[..k],
        ZR + 0.42,
        0.74,
        TC,
        0.6,
        0.25,
        0.085,
        -0.15,
        false,
        1.8,
    );
    balustrade(
        b,
        &mp[k - 1..],
        ZR + 0.42,
        0.74,
        TC,
        0.42,
        0.25,
        0.085,
        -0.15,
        false,
        1.8,
    );
    // --- terrace 1
    let t1 = T1P;
    for w in t1.windows(2) {
        let a = w[0];
        let c = w[1];
        let l = (a[1] - c[1]).abs() + (a[0] - c[0]).abs();
        let west = a[0] == c[0];
        let cols: Vec<f32> = if !west {
            vec![]
        } else if l < 10.0 {
            vec![1.75, 4.95]
        } else {
            cent.iter().map(|&y| a[1] - y).collect()
        };
        let mut res = wall(
            b,
            a,
            c,
            Z2 - 0.2,
            Z1,
            BR,
            &cols,
            &[75.95, 79.1, 82.0],
            1.15,
            1.8,
            &[],
            None,
        );
        wa.append(&mut res);
    }
    b.prism(
        &[
            [20.8, -92.2],
            [20.8, -98.9],
            [21.5, -98.9],
            [21.5, S_END],
            [XB, S_END],
            [XB, -92.2],
        ],
        Z1 - 0.3,
        Z1,
        "roof_membrane_grey",
        true,
        false,
        false,
        None,
        None,
    );
    mold(
        b,
        &t1,
        &[
            (-0.02, Z1 - 0.42),
            (0.10, Z1 - 0.42),
            (0.14, Z1 - 0.34),
            (0.28, Z1 - 0.26),
            (0.34, Z1 - 0.16),
            (0.34, Z1 - 0.05),
            (-0.02, Z1),
        ],
        LS,
        false,
        Some(1.35),
        0.008,
        0.003,
        None,
    );
    for (x, y, a) in along(&t1, 0.40, 0.12, 0.10) {
        b.cbox(
            [x, y, Z1 - 0.40],
            [0.16, 0.24, 0.17],
            LS,
            0.012,
            a,
            None,
            "",
        );
    }
    let p = rp(-0.32, 0.0, Z1 - 0.05, Z1 + 0.26);
    mold(b, &t1, &p, BR, false, None, 0.008, 0.0, None);
    balustrade(
        b,
        &t1[..2],
        Z1 + 0.26,
        0.84,
        LS,
        0.6,
        0.25,
        0.085,
        -0.15,
        false,
        1.8,
    );
    balustrade(
        b,
        &t1[1..],
        Z1 + 0.26,
        0.84,
        LS,
        0.42,
        0.25,
        0.085,
        -0.15,
        false,
        1.8,
    );
    mold(
        b,
        &t1,
        &[
            (-0.45, Z1),
            (-0.32, Z1),
            (-0.32, Z1 + 0.2),
            (-0.35, Z1 + 0.2),
        ],
        "roof_tar",
        false,
        None,
        0.008,
        0.0,
        None,
    );
    // --- terrace 2 and the cliff down to the street
    let t2 = T2P;
    let mut rows: Vec<f32> = Vec::new();
    for &t in &TIERS[..TIERS.len() - 1] {
        rows.push(t - 9.5);
        rows.push(t - 6.0);
        rows.push(t - 2.5);
    }
    for w in t2.windows(2) {
        let a = w[0];
        let c = w[1];
        let l = (a[1] - c[1]).abs() + (a[0] - c[0]).abs();
        let west = a[0] == c[0];
        let cols: Vec<f32> = if !west {
            vec![]
        } else if l < 10.0 {
            vec![1.8, 4.9]
        } else {
            cent.iter().map(|&y| a[1] - y).collect()
        };
        let mut res = wall(
            b,
            a,
            c,
            6.0,
            Z2 + 0.02,
            BR,
            &cols,
            &rows,
            1.15,
            1.8,
            &[],
            None,
        );
        wa.append(&mut res);
        wall(b, a, c, 0.0, 6.0, LS, &[], &[], 1.15, 1.8, &[], None);
    }
    b.prism(
        &[
            [18.3, -90.1],
            [18.3, -96.6],
            [20.2, -96.6],
            [20.2, S_END],
            [21.35, S_END],
            [21.35, -98.7],
            [20.6, -98.7],
            [20.6, -90.1],
        ],
        Z2 - 0.3,
        Z2,
        "roof_tar",
        true,
        false,
        false,
        None,
        None,
    );
    for (q, &z) in TIERS.iter().enumerate() {
        let o = if q < 5 { 0.31 } else { 0.4 };
        mold(
            b,
            &t2,
            &[
                (-0.02, z),
                (0.09, z),
                (0.12, z + 0.07),
                (o - 0.05, z + 0.16),
                (o, z + 0.2),
                (o, z + 0.36),
                (o - 0.03, z + 0.39),
                (-0.02, z + 0.44),
            ],
            LS,
            false,
            Some(1.4),
            0.008,
            0.004,
            None,
        );
        if q < 5 {
            for (x, y, a) in along(&t2, 0.42, 0.12, 0.08) {
                b.cbox([x, y, z - 0.06], [0.11, 0.17, 0.16], BR, 0.0, a, None, "");
            }
            let p = rp(-0.01, 0.02, z - 0.34, z - 0.13);
            mold(b, &t2, &p, "brick_brown", false, None, 0.008, 0.0, None);
        }
        for f in [1.0f32, 2.0] {
            if z - 3.517 * f > 25.0 {
                let p = rp(-0.01, 0.028, z + 0.02 - 3.517 * f, z + 0.12 - 3.517 * f);
                mold(b, &t2, &p, TC, false, Some(0.9), 0.008, 0.0, None);
            }
        }
    }
    let p = rp(-0.3, 0.0, Z2 - 0.7, Z2 + 0.28);
    mold(b, &t2, &p, BR, false, None, 0.008, 0.0, None);
    mold(
        b,
        &t2,
        &[
            (-0.36, Z2 + 0.28),
            (0.06, Z2 + 0.28),
            (0.06, Z2 + 0.34),
            (-0.36, Z2 + 0.37),
        ],
        LS,
        false,
        Some(1.2),
        0.008,
        0.003,
        None,
    );
    mold(
        b,
        &t2,
        &[(-0.42, Z2), (-0.3, Z2), (-0.3, Z2 + 0.2), (-0.33, Z2 + 0.2)],
        "roof_tar",
        false,
        None,
        0.008,
        0.0,
        None,
    );
    piperail(
        b,
        &t2,
        Z2 + 0.36,
        0.78,
        "metal_galv_dirty",
        0.24,
        -0.15,
        1.5,
    );
    // --- shaded south returns of the wings
    for (xa, xb, y, z0, z1) in [
        (18.1f32, 20.05f32, -96.4f32, 24.0f32, 73.5f32),
        (20.55, 21.3, -98.65, 75.0, 84.0),
    ] {
        let _ = xa;
        downpipe(
            b,
            xb - 0.2,
            y,
            z0,
            z1,
            [0.0, -1.0],
            0.07,
            "metal_galv_dirty",
            true,
        );
        b.tube(
            &[
                [xb - 0.55, y - 0.03, z0],
                [xb - 0.55, y - 0.03, z1 - 1.2],
                [xb - 0.75, y - 0.03, z1 - 1.0],
                [xb - 0.75, y - 0.03, z1],
            ],
            0.018,
            "metal_galv",
            6,
            None,
            true,
            None,
        );
    }
    for z in [70.2f32, 66.7, 59.6, 49.0, 38.5] {
        b.boxm(
            [18.62, -96.412, z],
            [19.32, -96.38, z + 1.35],
            "brick_grey",
            0.0,
            None,
            None,
            "",
        );
        b.boxm(
            [18.55, -96.47, z - 0.09],
            [19.39, -96.38, z],
            LS,
            0.01,
            None,
            None,
            "",
        );
        b.boxm(
            [18.55, -96.43, z + 1.35],
            [19.39, -96.38, z + 1.55],
            LS,
            0.01,
            None,
            None,
            "",
        );
    }
    (wa, wb)
}

/// `wall_clutter`: leaders, cables, vents, dishes and junk on the street walls and terraces.
fn wall_clutter(b: &mut Builder) {
    let mut r = rng("r1clutter");
    for y in [-101.7f32, -114.2, -121.42, -131.5] {
        downpipe(
            b,
            21.3,
            y,
            Z2,
            Z1 - 0.5,
            [-1.0, 0.0],
            0.055,
            "metal_galv_dirty",
            true,
        );
    }
    for y in [-99.4f32, -114.2, -125.58] {
        downpipe(
            b,
            20.05,
            y,
            24.0,
            73.6,
            [-1.0, 0.0],
            0.06,
            "metal_galv_dirty",
            false,
        );
    }
    for (y, dy) in [(-105.0f32, 1.1f32), (-116.65, 0.2), (-123.55, 0.1)] {
        b.tube(
            &[
                [21.27, y, Z2],
                [21.27, y, 78.5],
                [21.27, y - dy, 78.7],
                [21.27, y - dy, Z1 - 0.5],
            ],
            0.014,
            "rubber_black",
            6,
            None,
            true,
            None,
        );
    }
    for _i in 0..26 {
        let y = -98.5 - r.random() * 34.0;
        let zc = [75.6f32, 78.6, 81.7][r.choice(3)];
        let z = zc + r.random() * 0.2;
        b.boxm(
            [21.2, y - 0.14, z - 0.1],
            [21.31, y + 0.14, z + 0.14],
            "metal_galv_dirty",
            0.01,
            None,
            None,
            "",
        );
        for q in 0..4 {
            let zz = z - 0.08 + q as f32 * 0.05;
            b.boxm(
                [21.18, y - 0.12, zz],
                [21.2, y + 0.12, zz + 0.02],
                "metal_dark",
                0.0,
                None,
                None,
                "",
            );
        }
    }
    for (y, z, x) in [
        (-103.2f32, 85.0f32, 21.2f32),
        (-117.6, 85.0, 21.2),
        (-92.9, 85.0, 20.5),
        (-107.2, 75.4, 19.95),
    ] {
        b.cyl(
            [x, y, z - 0.35],
            [x, y, z + 0.55],
            0.02,
            "metal_galv",
            8,
            None,
            true,
            None,
            true,
        );
        for q in [-0.28f32, -0.05] {
            b.beam(
                [x - 0.03, y, z + q],
                [x + 0.16, y, z + q],
                0.05,
                0.03,
                "metal_galv",
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        let m = Mat4::t(x - 0.05, y, z + 0.6)
            .mul(Mat4::r(205.0, 2))
            .mul(Mat4::r(52.0, 1));
        for q in 0..3 {
            let p0 = m.point([0.0, 0.0, 0.035 * (q as f32) * (q as f32)]);
            let p1 = m.point([0.0, 0.0, 0.035 * ((q + 1) as f32) * ((q + 1) as f32)]);
            b.cyl(
                p0,
                p1,
                0.06 + 0.1 * q as f32,
                "metal_white",
                16,
                Some(0.06 + 0.1 * (q + 1) as f32),
                false,
                None,
                true,
            );
        }
        b.beam(
            m.point([0.0, 0.25, 0.25]),
            m.point([0.0, 0.0, 0.42]),
            0.02,
            0.02,
            "metal_grey",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.cbox(
            m.point([0.0, 0.0, 0.42]),
            [0.07, 0.07, 0.1],
            "metal_dark",
            0.01,
            0.0,
            None,
            "",
        );
    }
    for (x0, x1, y0, y1, z) in [
        (21.75f32, 22.35f32, -135.0f32, -99.6f32, Z1),
        (21.1, 23.2, -96.5, -92.6, Z1),
        (20.45, 21.1, -126.0, -99.3, Z2),
        (18.6, 20.2, -95.6, -90.6, Z2),
    ] {
        let nheaps = ((y1 - y0) / 6.0) as i32;
        let kk = nheaps.max(2) as usize;
        let heaps: Vec<f32> = (0..kk).map(|_| y0 + r.random() * (y1 - y0)).collect();
        let count = (40.0 + (y1 - y0).abs() * if z == Z1 { 6.0 } else { 2.5 }) as i32;
        for i in 0..count {
            let x = x1 - r.normal(0.22).abs() * (x1 - x0);
            let y = if r.random() < 0.75 {
                let v = heaps[r.integers(0, heaps.len())] + r.normal(0.7);
                v.clamp(y0, y1)
            } else {
                y0 + r.random() * (y1 - y0)
            };
            let q = if i % 5 == 0 {
                r.random()
            } else {
                r.random() * 0.8
            };
            if q < 0.62 {
                let f = 0.35 + 0.65 * r.random();
                let mat = ["brick_brown", BR, "concrete_dirty", "brick_grey"][r.integers(0, 4)];
                let rot = r.random() * 180.0;
                b.cbox(
                    [x, y, z + 0.03],
                    [0.2 * f, 0.095, 0.06],
                    mat,
                    0.0,
                    rot,
                    None,
                    "",
                );
            } else if q < 0.8 {
                let s = 0.06 + 0.12 * r.random();
                let rot = r.random() * 90.0;
                b.cbox(
                    [x, y, z + s * 0.3],
                    [s, s * 1.3, s * 0.6],
                    "concrete_dirty",
                    s * 0.12,
                    rot,
                    None,
                    "",
                );
            } else if q < 0.9 {
                let sy = 0.9 + r.random() * 0.8;
                let rot = r.normal(14.0);
                b.cbox(
                    [x, y, z + 0.02],
                    [0.12, sy, 0.03],
                    "wood_plank",
                    0.0,
                    rot,
                    None,
                    "",
                );
            } else {
                let mat = ["plastic_white", "metal_rust", "metal_galv"][r.integers(0, 3)];
                b.cyl(
                    [x, y, z],
                    [x, y, z + 0.32],
                    0.12,
                    mat,
                    12,
                    Some(0.145),
                    true,
                    None,
                    true,
                );
            }
        }
        for y in arange(y1 - 0.8, y0, -9.0) {
            b.cyl(
                [x0 + 0.1, y, z],
                [x0 + 0.1, y, z + 0.03],
                0.13,
                "metal_rust_dark",
                12,
                None,
                true,
                None,
                true,
            );
            b.ring(
                [x0 + 0.1, y, z],
                0.19,
                0.13,
                0.012,
                "roof_tar",
                14,
                None,
                None,
            );
        }
    }
}

/// `roof_pipes`: sprinkler / gas run behind the west parapet with the U-loop to the trestle.
fn roof_pipes(b: &mut Builder) {
    let z = ZR + 0.30;
    let m = "metal_white";
    for (x, r_, mt, y0) in [
        (24.42f32, 0.055f32, "metal_black", -113.0f32),
        (24.72, 0.07, m, -113.9),
    ] {
        b.tube(&[[x, -137.5, z], [x, y0, z]], r_, mt, 12, None, true, None);
        for y in arange(-136.0, y0, 2.4) {
            b.cbox(
                [x, y, ZR + 0.1],
                [0.35, 0.13, 0.2],
                "wood_plank",
                0.01,
                0.0,
                None,
                "",
            );
            b.ring(
                [x, y - 0.02, z],
                r_ + 0.02,
                r_,
                0.04,
                "metal_rust",
                12,
                Some(Mat4::r(90.0, 0)),
                None,
            );
        }
    }
    b.tube(
        &[
            [24.72, -113.9, z],
            [24.72, -112.15, z],
            [27.75, -112.1, z],
            [27.75, -112.1, ZR + 1.5],
        ],
        0.07,
        m,
        12,
        Some(0.18),
        true,
        None,
    );
    b.tube(
        &[[24.72, -113.9, z], [27.9, -113.85, z]],
        0.06,
        "metal_galv_dirty",
        12,
        None,
        true,
        None,
    );
    b.tube(
        &[
            [24.42, -113.0, z],
            [24.42, -112.75, z],
            [24.42, -112.75, ZR],
        ],
        0.055,
        "metal_black",
        12,
        Some(0.12),
        true,
        None,
    );
    for (x, y) in [
        (26.0f32, -112.12f32),
        (26.6, -113.87),
        (24.72, -116.6),
        (24.72, -120.3),
        (24.72, -124.6),
        (24.42, -119.2),
        (24.42, -123.4),
    ] {
        b.cbox(
            [x, y, z],
            [0.2, 0.2, 0.2],
            "metal_black",
            0.03,
            0.0,
            None,
            "",
        );
        b.cyl(
            [x, y, z + 0.08],
            [x, y, z + 0.36],
            0.022,
            "metal_rust",
            8,
            None,
            true,
            None,
            true,
        );
        let wheel = if x > 25.0 { "paint_red" } else { "metal_black" };
        b.ring([x, y, z + 0.34], 0.12, 0.095, 0.02, wheel, 16, None, None);
        b.cbox(
            [x, y, z + 0.35],
            [0.2, 0.02, 0.015],
            "metal_black",
            0.0,
            0.0,
            None,
            "",
        );
    }
}

// ---------------------------------------------------------------- P1

fn penthouse(b: &mut Builder) {
    let (x0, y0, x1, y1) = P1R;
    let (z0, zf) = (100.0f32, 112.05f32);
    let m_mat = "stucco_white_dirty";
    let c = rect2(P1R, 0.0);
    let mut r = rng("p1");
    for i in 0..c.len() {
        let a = c[i];
        let d = c[(i + 1) % c.len()];
        let mat = if a[1] == d[1] && d[1] == y0 {
            "stucco_grey"
        } else {
            m_mat
        };
        wall(b, a, d, ZR, zf, mat, &[], &[], 1.15, 1.8, &[], None);
    }
    b.prism(
        &c,
        zf - 0.3,
        zf,
        "roof_gravel",
        true,
        false,
        false,
        None,
        None,
    );
    mold(
        b,
        &c,
        &[
            (-0.02, zf - 0.62),
            (0.05, zf - 0.62),
            (0.08, zf - 0.52),
            (0.08, zf - 0.44),
            (-0.02, zf - 0.44),
        ],
        m_mat,
        true,
        Some(2.4),
        0.004,
        0.0,
        None,
    );
    mold(
        b,
        &c,
        &[
            (-0.02, zf - 0.20),
            (0.30, zf - 0.20),
            (0.36, zf - 0.14),
            (0.38, zf - 0.02),
            (0.36, zf),
            (-0.02, zf + 0.03),
        ],
        m_mat,
        true,
        Some(1.7),
        0.006,
        0.003,
        None,
    );
    // scroll brackets: extruded profile of 6 points along X (-.07..+.07)
    let mut br = Builder::new("brk");
    let pr: Vec<(f32, f32)> = vec![
        (0.0, -0.44),
        (0.10, -0.44),
        (0.15, -0.36),
        (0.27, -0.30),
        (0.31, -0.2),
        (0.0, -0.2),
    ];
    let n = pr.len();
    let i_idx: Vec<u32> = (0..n as u32).collect();
    let j_idx: Vec<u32> = (0..n).map(|t| ((t + 1) % n) as u32).collect();
    let mut v: Vec<V3> = Vec::with_capacity(2 * n);
    for t in 0..n {
        v.push([-0.07, -pr[t].0, pr[t].1]);
    }
    for t in 0..n {
        v.push([0.07, -pr[t].0, pr[t].1]);
    }
    let faces: Vec<Vec<u32>> = (0..n)
        .map(|t| {
            vec![
                (i_idx[t] + n as u32),
                (j_idx[t] + n as u32),
                j_idx[t],
                i_idx[t],
            ]
        })
        .collect();
    br.add(v.clone(), faces, m_mat, None, None, false);
    br.add(v.clone(), vec![i_idx.clone()], m_mat, None, None, false);
    let mut rev: Vec<u32> = (n as u32..2 * n as u32).collect();
    rev.reverse();
    br.add(v, vec![rev], m_mat, None, None, false);
    let mut cclose = c.clone();
    cclose.push(c[0]);
    let st = along(&cclose, 0.43, 0.08, 0.0);
    let mats: Vec<Mat4> = st
        .iter()
        .map(|&(x, y, a)| Mat4::t(x, y, zf).mul(Mat4::r(a, 2)))
        .collect();
    b.stamp_mb(&br, &mats, true);
    let cc: Vec<P2> = vec![
        [x0 - 0.34, y0 - 0.34],
        [x1 + 0.34, y0 - 0.34],
        [x1 + 0.34, y1 + 0.34],
        [x0 - 0.34, y1 + 0.34],
    ];
    let p = rp(-0.2, -0.02, zf + 0.02, zf + 0.10);
    mold(b, &cc, &p, m_mat, true, Some(2.2), 0.008, 0.0, None);
    let mut cclose2 = cc.clone();
    cclose2.push(cc[0]);
    for (x, y, a) in along(&cclose2, 0.43, 0.12, -0.11) {
        let rot = a + r.normal(0.8);
        b.cbox(
            [x, y, zf + 0.46],
            [0.11, 0.12, 0.74],
            m_mat,
            0.012,
            rot,
            None,
            "",
        );
    }
    mold(
        b,
        &cc,
        &[
            (-0.24, zf + 0.82),
            (0.02, zf + 0.82),
            (0.05, zf + 0.87),
            (0.05, zf + 0.95),
            (0.01, zf + 0.99),
            (-0.23, zf + 0.99),
            (-0.27, zf + 0.95),
            (-0.27, zf + 0.87),
        ],
        LS,
        true,
        Some(1.9),
        0.010,
        0.004,
        None,
    );
    for pt in &cc {
        let (x, y) = (pt[0], pt[1]);
        let sx = (38.0f32 - x).signum();
        let sy = (-114.0f32 - y).signum();
        b.cbox(
            [x + sx * 0.11, y + sy * 0.11, zf + 0.52],
            [0.3, 0.3, 1.02],
            m_mat,
            0.02,
            0.0,
            None,
            "",
        );
    }
    for z in [104.0f32, 108.0] {
        let p = rp(-0.01, 0.012, z, z + 0.05);
        mold(b, &c, &p, m_mat, true, Some(3.1), 0.02, 0.003, None);
    }
    mold(
        b,
        &c,
        &[
            (-0.01, z0),
            (0.07, z0),
            (0.07, z0 + 0.35),
            (0.0, z0 + 0.45),
            (-0.01, z0 + 0.45),
        ],
        "roof_tar",
        true,
        None,
        0.008,
        0.0,
        None,
    );
    for _k in 0..34 {
        let s = 0.25 + r.random() * 0.9;
        let mut angs: Vec<f32> = (0..9).map(|_| r.random()).collect();
        angs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let angs: Vec<f32> = angs
            .iter()
            .map(|&a| a * 2.0 * std::f32::consts::PI)
            .collect();
        let rx: Vec<f32> = (0..9).map(|_| r.random()).collect();
        let ry: Vec<f32> = (0..9).map(|_| r.random()).collect();
        let q: Vec<(f32, f32)> = (0..9)
            .map(|i| {
                (
                    angs[i].cos() * s * (0.6 + 0.5 * rx[i]),
                    angs[i].sin() * s * (0.8 + 0.7 * ry[i]),
                )
            })
            .collect();
        let z = 101.0 + r.random() * 9.5;
        let t = 0.006 + 0.004 * r.random();
        let mt = ["stucco_grey", m_mat, "stucco_cream", "concrete_clean"][r.integers(0, 4)];
        let f = r.integers(0, 2);
        let u = if f == 0 {
            -121.0 + r.random() * 13.0
        } else {
            33.4 + r.random() * 3.4
        };
        let pts: Vec<V3> = q
            .iter()
            .map(|&(a_, b_)| {
                if f == 0 {
                    [x0 - t, u - a_, z + b_]
                } else {
                    [u + a_, y0 - t, z + b_]
                }
            })
            .collect();
        b.add(pts, vec![(0..9u32).collect()], mt, None, None, false);
    }
    // west face conduits
    for (y, rr, mt) in [
        (-107.85f32, 0.07f32, "metal_dark"),
        (-108.12, 0.05, "metal_rust"),
        (-108.42, 0.035, "metal_galv_dirty"),
    ] {
        b.tube(
            &[
                [x0 - 0.1, y, z0 + 0.3],
                [x0 - 0.1, y, zf - 0.75],
                [x0 - 0.45, y, zf - 0.45],
                [x0 - 0.45, y, zf + 0.5],
                [x0 + 0.4, y, zf + 1.15],
            ],
            rr,
            mt,
            10,
            Some(0.12),
            true,
            None,
        );
        for z in arange(101.2, 111.0, 1.7) {
            b.cbox(
                [x0 - 0.05, y, z],
                [0.12, rr * 2.0 + 0.08, 0.05],
                "metal_rust",
                0.0,
                0.0,
                None,
                "",
            );
        }
    }
    b.tube(
        &[
            [x0 - 0.05, -108.6, 105.2],
            [x0 - 0.05, -113.4, 105.2],
            [x0 - 0.05, -113.7, 104.9],
            [x0 - 0.05, -113.7, z0 + 0.4],
        ],
        0.022,
        "metal_galv",
        8,
        None,
        true,
        None,
    );
    for (y, z) in [(-111.2f32, 109.4f32), (-118.6, 110.1), (-116.2, 102.6)] {
        b.boxm(
            [x0 - 0.05, y - 0.3, z - 0.22],
            [x0 + 0.02, y + 0.3, z + 0.22],
            "metal_galv_dirty",
            0.01,
            None,
            None,
            "",
        );
        for q in 0..6 {
            let zz = z - 0.18 + q as f32 * 0.06;
            b.boxm(
                [x0 - 0.075, y - 0.26, zz],
                [x0 - 0.045, y + 0.26, zz + 0.03],
                "metal_dark",
                0.0,
                None,
                None,
                "",
            );
        }
    }
    // south face risers, vents, fire escape, doors
    for (x, rr) in [(33.95f32, 0.13f32), (34.35, 0.10)] {
        b.cyl(
            [x, y0 - rr - 0.06, z0],
            [x, y0 - rr - 0.06, 110.6],
            rr,
            "metal_dark",
            14,
            None,
            true,
            None,
            true,
        );
        for z in arange(101.0, 110.6, 1.9) {
            b.cyl(
                [x, y0 - rr - 0.06, z],
                [x, y0 - rr - 0.06, z + 0.09],
                rr + 0.025,
                "metal_rust",
                14,
                None,
                true,
                None,
                true,
            );
            b.boxm(
                [x - 0.05, y0 - 0.1, z],
                [x + 0.05, y0 + 0.01, z + 0.09],
                "metal_rust",
                0.0,
                None,
                None,
                "",
            );
        }
        b.tube(
            &[
                [x, y0 - rr - 0.06, 110.55],
                [x, y0 - rr - 0.06, 110.85],
                [x, y0 + 0.1, 110.95],
            ],
            rr,
            "metal_dark",
            14,
            Some(0.2),
            true,
            None,
        );
    }
    for x in [33.45f32, 34.0, 34.9] {
        b.boxm(
            [x - 0.2, y0 - 0.07, 111.0],
            [x + 0.2, y0 + 0.01, 111.38],
            "metal_black",
            0.01,
            None,
            None,
            "",
        );
    }
    let y = y0;
    platform(
        b,
        37.35,
        45.5,
        y,
        1.65,
        110.05,
        Some((39.3, 41.4, y - 1.5, y - 0.72)),
        "xyX",
        "metal_rust_dark",
        true,
    );
    platform(
        b,
        37.7,
        45.65,
        y,
        1.65,
        104.75,
        Some((38.3, 40.4, y - 0.8, y - 0.05)),
        "xyX",
        "metal_rust_dark",
        true,
    );
    platform(
        b,
        37.5,
        45.6,
        y,
        1.65,
        100.2,
        None,
        "xyX",
        "metal_rust_dark",
        false,
    );
    stair(
        b,
        39.4,
        110.05,
        43.3,
        104.75,
        y - 1.15,
        0.72,
        "metal_rust_dark",
    );
    stair(
        b,
        38.4,
        104.75,
        42.2,
        100.2,
        y - 0.45,
        0.72,
        "metal_rust_dark",
    );
    for (x, z) in [(43.9f32, 104.8f32), (43.6, 100.25), (38.4, 100.25)] {
        let mat = ["metal_grey", "metal_rust", "metal_green"][(z as i32 % 3) as usize];
        door(b, x, y, z, 0.95, 2.1, mat);
    }
    for (x, z) in [
        (37.0f32, 106.2f32),
        (41.2, 106.1),
        (36.4, 102.0),
        (40.9, 101.4),
        (36.2, 109.0),
    ] {
        b.boxm(
            [x - 0.62, y0 - 0.04, z - 0.02],
            [x + 0.62, y0 + 0.02, z + 1.42],
            "metal_rust_dark",
            0.0,
            None,
            None,
            "",
        );
        b.quad(
            [x - 0.55, y0 - 0.047, z + 0.05],
            [x + 0.55, y0 - 0.047, z + 0.05],
            [x + 0.55, y0 - 0.047, z + 1.35],
            [x - 0.55, y0 - 0.047, z + 1.35],
            "glass_window",
            None,
            None,
        );
        for q in [-0.2f32, 0.2] {
            b.boxm(
                [x + q - 0.015, y0 - 0.065, z + 0.05],
                [x + q + 0.015, y0 - 0.04, z + 1.35],
                "metal_rust_dark",
                0.0,
                None,
                None,
                "",
            );
        }
        for q in [0.45f32, 0.9] {
            b.boxm(
                [x - 0.55, y0 - 0.065, z + q - 0.015],
                [x + 0.55, y0 - 0.04, z + q + 0.015],
                "metal_rust_dark",
                0.0,
                None,
                None,
                "",
            );
        }
        b.boxm(
            [x - 0.72, y0 - 0.13, z - 0.1],
            [x + 0.72, y0 + 0.02, z - 0.02],
            "concrete_dirty",
            0.012,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [35.2, y0 - 0.35, 103.2],
        [35.9, y0, 104.3],
        "metal_galv_dirty",
        0.02,
        None,
        None,
        "",
    );
    b.tube(
        &[[35.55, y0 - 0.18, 104.3], [35.55, y0 - 0.18, 111.2]],
        0.03,
        "metal_galv",
        8,
        None,
        true,
        None,
    );
    b.tube(
        &[[35.4, y0 - 0.18, 103.2], [35.4, y0 - 0.18, z0]],
        0.03,
        "metal_galv",
        8,
        None,
        true,
        None,
    );
    // base step
    let bc = rect2(P1B, 0.0);
    let bmat = "brick_brown";
    wall(
        b,
        bc[0],
        bc[1],
        ZR,
        z0 + 0.05,
        bmat,
        &[],
        &[],
        1.15,
        1.8,
        &[],
        None,
    );
    wall(
        b,
        bc[3],
        bc[0],
        ZR,
        z0 + 0.05,
        BR,
        &[],
        &[],
        1.15,
        1.8,
        &[],
        None,
    );
    wall(
        b,
        bc[1],
        bc[2],
        ZR,
        z0 + 0.05,
        bmat,
        &[],
        &[],
        1.15,
        1.8,
        &[],
        None,
    );
    wall(
        b,
        bc[2],
        bc[3],
        ZR,
        z0 + 0.05,
        bmat,
        &[],
        &[],
        1.15,
        1.8,
        &[],
        None,
    );
    b.prism(
        &rect2(P1B, 0.1),
        z0 - 0.2,
        z0,
        "roof_membrane_grey",
        true,
        false,
        false,
        None,
        None,
    );
    let p = rp(-0.3, 0.0, z0 - 0.1, z0 + 0.22);
    mold(b, &bc, &p, bmat, true, None, 0.008, 0.0, None);
    mold(
        b,
        &bc,
        &[
            (-0.36, z0 + 0.22),
            (0.07, z0 + 0.22),
            (0.09, z0 + 0.14),
            (0.10, z0 + 0.14),
            (0.10, z0 + 0.3),
            (-0.36, z0 + 0.33),
        ],
        "metal_alu",
        true,
        Some(2.4),
        0.004,
        0.004,
        None,
    );
    mold(
        b,
        &bc,
        &[(-0.46, z0), (-0.3, z0), (-0.3, z0 + 0.2), (-0.33, z0 + 0.2)],
        "roof_tar",
        true,
        None,
        0.008,
        0.0,
        None,
    );
    for z in [96.9f32, 98.5] {
        let p = rp(-0.01, 0.015, z, z + 0.2);
        mold(b, &bc, &p, "brick_red", true, None, 0.008, 0.0, None);
    }
    for yy in [-109.3f32, -114.2, -119.5] {
        downpipe(
            b,
            x0 - 1.3,
            yy,
            ZR + 0.1,
            z0 - 0.2,
            [-1.0, 0.0],
            0.05,
            "metal_galv_dirty",
            true,
        );
    }
    door(b, 34.2, P1B.1, 98.72, 0.8, 1.1, "metal_green");
}

/// `annexes`: brick bulkheads south of P1 with their own flat roofs.
fn annexes(b: &mut Builder) {
    for (rct, zt, zf, mt, rm) in [
        (AX, 99.1f32, 98.6f32, "brick_brown", "roof_tar"),
        (BX, 98.3, 97.75, "brick_grey", "roof_tar"),
    ] {
        let c = rect2(rct, 0.0);
        for i in 0..c.len() {
            let a = c[i];
            let d = c[(i + 1) % c.len()];
            let mat = if a[0] == d[0] && a[0] < 35.0 { BR } else { mt };
            wall(
                b,
                a,
                d,
                ZR - 0.05,
                zt - 0.05,
                mat,
                &[],
                &[],
                1.15,
                1.8,
                &[],
                None,
            );
        }
        b.prism(
            &rect2(rct, 0.1),
            zf - 0.2,
            zf,
            rm,
            true,
            false,
            false,
            None,
            None,
        );
        let p = rp(-0.25, 0.0, zf - 0.1, zt - 0.04);
        mold(b, &c, &p, mt, true, None, 0.008, 0.0, None);
        let cap_mat = if mt == "brick_grey" {
            LS
        } else {
            "metal_galv_dirty"
        };
        mold(
            b,
            &c,
            &[
                (-0.3, zt - 0.04),
                (0.05, zt - 0.04),
                (0.06, zt + 0.02),
                (0.02, zt + 0.05),
                (-0.27, zt + 0.06),
                (-0.31, zt + 0.02),
            ],
            cap_mat,
            true,
            Some(1.6),
            0.008,
            0.004,
            None,
        );
        mold(
            b,
            &c,
            &[
                (-0.4, zf),
                (-0.25, zf),
                (-0.25, zf + 0.2),
                (-0.28, zf + 0.2),
            ],
            "roof_tar",
            true,
            None,
            0.008,
            0.0,
            None,
        );
        mold(
            b,
            &c,
            &[
                (-0.01, ZR),
                (0.06, ZR),
                (0.06, ZR + 0.25),
                (-0.01, ZR + 0.3),
            ],
            "roof_tar",
            true,
            None,
            0.008,
            0.0,
            None,
        );
        for z in arange(96.6, zt - 0.5, 1.05) {
            let p = rp(-0.01, 0.014, z, z + 0.07);
            mold(b, &c, &p, "brick_red", true, None, 0.008, 0.0, None);
        }
    }
    b.boxm(
        [35.65, -132.4, ZR],
        [38.2, -129.0, 97.0],
        "stucco_grey",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [35.5, -132.55, 97.0],
        [38.2, -129.0, 97.1],
        "roof_tar",
        0.02,
        None,
        None,
        "",
    );
    door(b, 34.1, AX.1, ZR + 0.08, 0.95, 2.1, "metal_rust");
    door(b, 40.5, BX.1, ZR + 0.08, 1.05, 2.1, "metal_grey");
    for x in [36.3f32, 44.2] {
        b.boxm(
            [x - 0.5, AX.1 - 0.05, 97.0],
            [x + 0.5, AX.1 + 0.01, 97.8],
            "metal_galv_dirty",
            0.01,
            None,
            None,
            "",
        );
        for q in 0..9 {
            let z = 97.05 + q as f32 * 0.08;
            b.boxm(
                [x - 0.45, AX.1 - 0.085, z],
                [x + 0.45, AX.1 - 0.04, z + 0.03],
                "metal_dark",
                0.0,
                None,
                None,
                "",
            );
        }
    }
    for y in [-124.6f32, -127.9] {
        downpipe(
            b,
            AX.0,
            y,
            ZR + 0.1,
            98.6,
            [-1.0, 0.0],
            0.045,
            "metal_galv_dirty",
            true,
        );
    }
    b.tube(
        &[
            [32.6, AX.1 - 0.06, ZR + 0.2],
            [32.6, AX.1 - 0.06, 98.3],
            [33.2, AX.1 - 0.06, 98.45],
            [37.9, AX.1 - 0.06, 98.45],
        ],
        0.03,
        "metal_galv",
        8,
        None,
        true,
        None,
    );
    b.boxm(
        [32.35, AX.1 - 0.22, 96.7],
        [32.85, AX.1, 97.4],
        "metal_grey",
        0.015,
        None,
        None,
        "",
    );
}

// ---------------------------------------------------------------- BOX on its trestle

fn steel_box(b: &mut Builder) {
    let (x0, x1, y0, y1, zb, zt, zf) = (
        28.5f32, 32.5f32, -118.0f32, -106.2f32, 100.5f32, 105.0f32, 103.2f32,
    );
    let m_mat = "metal_white";
    let mut r = rng("box");
    let t = 0.1f32;
    let c: Vec<P2> = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    for s in 0..4 {
        let a = c[s];
        let d = c[(s + 1) % 4];
        let (p, u, l, _) = seg(a, d);
        let n = ((l as f64 / 1.35).round_ties_even() as i32).max(1) as usize;
        let ang = u[1].atan2(u[0]).to_degrees();
        for i in 0..n {
            let s0 = l * i as f32 / n as f32;
            let s1 = l * (i + 1) as f32 / n as f32;
            let m = Mat4::t(p[0], p[1], 0.0).mul(Mat4::r(ang, 2));
            let ylo = r.random() * 0.006;
            b.boxm(
                [s0 + 0.004, ylo, zb],
                [s1 - 0.004, t, zt - 0.02],
                m_mat,
                0.006,
                Some(m),
                None,
                "",
            );
            if i > 0 {
                b.boxm(
                    [s0 - 0.035, -0.014, zb + 0.02],
                    [s0 + 0.035, 0.004, zt - 0.06],
                    m_mat,
                    0.004,
                    Some(m),
                    None,
                    "",
                );
                for z in arange(zb + 0.15, zt - 0.1, 0.22) {
                    b.boxm(
                        [s0 - 0.01, -0.022, z - 0.01],
                        [s0 + 0.01, -0.012, z + 0.01],
                        "metal_rust",
                        0.0,
                        Some(m),
                        None,
                        "",
                    );
                }
            }
        }
        b.boxm(
            [0.0, -0.018, 102.9],
            [l, 0.004, 102.97],
            m_mat,
            0.004,
            Some(Mat4::t(p[0], p[1], 0.0).mul(Mat4::r(ang, 2))),
            None,
            "",
        );
    }
    b.boxm(
        [x0 + 0.05, y0 + 0.05, zb - 0.02],
        [x1 - 0.05, y1 - 0.05, zb + 0.02],
        "metal_rust",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [x0 + t, y0 + t, zf - 0.06],
        [x1 - t, y1 - t, zf],
        "metal_galv_dirty",
        0.0,
        None,
        None,
        "",
    );
    mold(
        b,
        &c,
        &[
            (-0.16, zt - 0.02),
            (0.03, zt - 0.02),
            (0.03, zt - 0.1),
            (0.045, zt - 0.1),
            (0.045, zt + 0.025),
            (-0.16, zt + 0.025),
        ],
        m_mat,
        true,
        Some(2.9),
        0.004,
        0.003,
        None,
    );
    mold(
        b,
        &c,
        &[
            (-0.02, zb - 0.16),
            (0.07, zb - 0.16),
            (0.07, zb - 0.145),
            (0.0, zb - 0.145),
            (0.0, zb + 0.02),
            (0.07, zb + 0.02),
            (0.07, zb + 0.035),
            (-0.02, zb + 0.035),
        ],
        "metal_rust",
        true,
        None,
        0.008,
        0.0,
        None,
    );
    for i in 1..9 {
        let y = y0 + (y1 - y0) * i as f32 / 9.0;
        b.boxm(
            [x0 + t, y - 0.03, zf],
            [x0 + t + 0.07, y + 0.03, zt - 0.05],
            m_mat,
            0.0,
            None,
            None,
            "",
        );
        b.boxm(
            [x1 - t - 0.07, y - 0.03, zf],
            [x1 - t, y + 0.03, zt - 0.05],
            m_mat,
            0.0,
            None,
            None,
            "",
        );
    }
    // south access hatch, plate, stiffeners
    b.boxm(
        [29.4, y0 - 0.03, 101.0],
        [30.5, y0 + 0.01, 102.3],
        m_mat,
        0.01,
        None,
        None,
        "",
    );
    for z in [101.15f32, 102.0] {
        b.boxm(
            [29.36, y0 - 0.05, z],
            [29.46, y0, z + 0.14],
            "metal_dark",
            0.005,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [30.36, y0 - 0.07, 101.6],
        [30.42, y0 - 0.02, 101.75],
        "metal_alu",
        0.004,
        None,
        None,
        "",
    );
    b.boxm(
        [31.3, y0 - 0.022, 101.6],
        [31.9, y0, 101.9],
        "paint_yellow",
        0.003,
        None,
        None,
        "",
    );
    b.boxm(
        [30.95, y0 - 0.03, 103.3],
        [31.9, y0, 104.0],
        "metal_galv_dirty",
        0.008,
        None,
        None,
        "",
    );
    for q in 0..8 {
        let z = 103.36 + q as f32 * 0.075;
        b.boxm(
            [31.0, y0 - 0.05, z],
            [31.85, y0 - 0.02, z + 0.03],
            "metal_dark",
            0.0,
            None,
            None,
            "",
        );
    }
    // inner duct unit on skids
    let (ux0, ux1, uy0, uy1, uz, ut) =
        (29.9f32, 31.95f32, -114.2f32, -108.0f32, zf + 0.14, 105.2f32);
    for x in [30.15f32, 31.7] {
        b.boxm(
            [x - 0.06, uy0 - 0.1, zf],
            [x + 0.06, uy1 + 0.1, uz],
            "metal_rust",
            0.01,
            None,
            None,
            "",
        );
    }
    for i in 0..4 {
        let a = uy0 + (uy1 - uy0) * i as f32 / 4.0;
        let d = uy0 + (uy1 - uy0) * (i + 1) as f32 / 4.0;
        b.boxm(
            [ux0, a + 0.006, uz],
            [ux1, d - 0.006, ut - 0.04],
            "metal_galv_dirty",
            0.012,
            None,
            None,
            "",
        );
        if i < 3 {
            b.boxm(
                [ux0 - 0.02, d - 0.03, uz],
                [ux1 + 0.02, d + 0.03, ut - 0.02],
                "metal_galv_dirty",
                0.006,
                None,
                None,
                "",
            );
        }
        b.boxm(
            [ux0 - 0.03, a + 0.2, uz + 0.2],
            [ux0 + 0.01, d - 0.2, ut - 0.35],
            "metal_dark",
            0.0,
            None,
            None,
            "",
        );
        for q in 0..14 {
            let z = uz + 0.22 + q as f32 * 0.1;
            b.boxm(
                [ux0 - 0.06, a + 0.2, z],
                [ux0 - 0.02, d - 0.2, z + 0.04],
                "metal_galv_dirty",
                0.0,
                None,
                None,
                "",
            );
        }
        b.boxm(
            [ux0 - 0.03, a, ut - 0.04],
            [ux1 + 0.03, d, ut],
            "metal_galv",
            0.01,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [ux0 + 0.25, uy0 - 0.035, uz + 0.25],
        [ux1 - 0.3, uy0 + 0.01, ut - 0.4],
        "metal_galv",
        0.01,
        None,
        None,
        "",
    );
    b.boxm(
        [ux0 + 0.35, uy0 - 0.07, uz + 0.7],
        [ux0 + 0.4, uy0 - 0.03, uz + 0.85],
        "metal_dark",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [30.3, uy1, uz + 0.2],
        [31.5, -106.9, ut - 0.35],
        "metal_galv_dirty",
        0.015,
        None,
        None,
        "",
    );
    b.boxm(
        [30.2, -107.15, uz + 0.1],
        [31.6, -107.05, ut - 0.25],
        "metal_galv",
        0.006,
        None,
        None,
        "",
    );
    b.boxm(
        [30.35, -106.95, zf],
        [31.45, -106.4, ut - 0.5],
        "metal_galv",
        0.015,
        None,
        None,
        "",
    );
    for (x, rr, mt) in [
        (28.85f32, 0.06f32, "metal_rust"),
        (29.05, 0.045, "metal_galv"),
        (29.25, 0.05, "metal_rust_dark"),
    ] {
        b.tube(
            &[
                [x, -107.0, zf + 0.25],
                [x, -115.8 - x * 0.02, zf + 0.25],
                [x + 0.3, -116.4, zf + 0.25],
                [x + 0.3, -116.4, zf - 0.05],
            ],
            rr,
            mt,
            10,
            Some(0.18),
            true,
            None,
        );
        for y in arange(-115.0, -107.0, 1.6) {
            b.boxm(
                [x - 0.09, y - 0.03, zf],
                [x + 0.09, y + 0.03, zf + 0.2],
                "metal_rust",
                0.0,
                None,
                None,
                "",
            );
        }
    }
    for k in 0..8 {
        let y = -108.5 - k as f32 * 0.76;
        let z1 = zf + 0.6 + 0.3 * r.random();
        let z2 = zf + 0.6 + 0.5 * r.random();
        b.tube(
            &[[29.25, y, zf + 0.25], [29.25, y, z1], [29.9, y, z2]],
            0.03,
            "metal_galv",
            7,
            None,
            true,
            None,
        );
        let mat = ["metal_rust", "paint_red", "metal_dark"][k % 3];
        b.cbox(
            [29.25, y, zf + 0.3],
            [0.16, 0.16, 0.16],
            mat,
            0.02,
            0.0,
            None,
            "",
        );
    }
    for _k in 0..46 {
        let s = 0.04 + 0.1 * r.random();
        let cx = 28.7 + 3.5 * r.random();
        let cy = -117.8 + 3.4 * r.random();
        let mat = ["concrete_dirty", "metal_rust", "wood_plank", "metal_galv"][r.integers(0, 4)];
        let rot = r.random() * 180.0;
        b.cbox(
            [cx, cy, zf + s * 0.25],
            [s * 1.6, s, s * 0.5],
            mat,
            0.0,
            rot,
            None,
            "",
        );
    }
    b.tube(
        &[
            [32.0, -114.6, zf + 0.6],
            [32.0, -116.5, zf + 0.6],
            [32.0, -116.9, zf + 0.3],
            [32.0, -116.9, zf - 0.1],
        ],
        0.09,
        "metal_galv_dirty",
        12,
        None,
        true,
        None,
    );
}

fn trestle(b: &mut Builder) {
    let (m_mat, d_mat) = ("metal_rust", "metal_rust_dark");
    let mut r = rng("trestle");
    let z = [ZR + 0.12, 97.15, 98.75, 100.28];
    let n = 7usize;
    let ys = linspace(0.0, 1.0, n);
    let b0 = [27.6f32, -120.1];
    let b1 = [31.2f32, -105.7];
    let t0 = [28.75f32, -117.8];
    let t1 = [31.35f32, -106.4];
    let nd = |i: usize, j: usize, k: usize| -> V3 {
        let tv = (z[k] - z[0]) / (z[3] - z[0]);
        let f = i as f32 / 2.0;
        let y = ys[j];
        let x = (b0[0] + (b1[0] - b0[0]) * f) * (1.0 - tv) + (t0[0] + (t1[0] - t0[0]) * f) * tv;
        let yy = (b0[1] + (b1[1] - b0[1]) * y) * (1.0 - tv) + (t0[1] + (t1[1] - t0[1]) * y) * tv;
        [x, yy, z[k]]
    };
    let lace = |b: &mut Builder, p: V3, q: V3, w: f32, m: &str| {
        b.angle(p, q, w, m, 0.012, [0.0, 0.0, 1.0], None);
    };
    for j in 0..n {
        for i in 0..3 {
            let p = nd(i, j, 0);
            b.cbox(
                [p[0], p[1], ZR + 0.05],
                [0.42, 0.42, 0.12],
                "concrete_dirty",
                0.02,
                r.normal(3.0),
                None,
                "",
            );
            b.cbox(
                [p[0], p[1], ZR + 0.115],
                [0.26, 0.26, 0.02],
                d_mat,
                0.0,
                0.0,
                None,
                "",
            );
            let mat = if (i + j) % 2 == 0 { m_mat } else { d_mat };
            b.ibeam(
                p,
                nd(i, j, 3),
                0.15,
                0.15,
                mat,
                0.016,
                [0.0, 1.0, 0.0],
                None,
            );
            for k in 1..4 {
                if i < 2 {
                    b.angle(
                        nd(i, j, k),
                        nd(i + 1, j, k),
                        0.09,
                        m_mat,
                        0.014,
                        [0.0, 0.0, 1.0],
                        None,
                    );
                }
                if j < n - 1 {
                    b.angle(
                        nd(i, j, k),
                        nd(i, j + 1, k),
                        0.09,
                        d_mat,
                        0.014,
                        [0.0, 0.0, 1.0],
                        None,
                    );
                }
            }
            for k in 0..3 {
                let kk = k + 1;
                b.cbox(nd(i, j, kk), [0.03, 0.26, 0.26], d_mat, 0.0, 0.0, None, "");
                if j < n - 1 {
                    lace(b, nd(i, j, k), nd(i, j + 1, kk), 0.065, m_mat);
                    lace(b, nd(i, j + 1, k), nd(i, j, kk), 0.065, d_mat);
                }
                if i < 2 {
                    let mat = if k % 2 == 0 { m_mat } else { d_mat };
                    lace(b, nd(i, j, k), nd(i + 1, j, kk), 0.06, mat);
                    lace(b, nd(i + 1, j, k), nd(i, j, kk), 0.06, m_mat);
                }
            }
        }
    }
    for j in 0..n - 1 {
        for k in 0..3 {
            let a0 = nd(0, j, k);
            let a1 = nd(0, j + 1, k);
            let a = [
                (a0[0] + a1[0]) / 2.0,
                (a0[1] + a1[1]) / 2.0,
                (a0[2] + a1[2]) / 2.0,
            ];
            let c0 = nd(0, j, k + 1);
            let c1 = nd(0, j + 1, k + 1);
            let c = [
                (c0[0] + c1[0]) / 2.0,
                (c0[1] + c1[1]) / 2.0,
                (c0[2] + c1[2]) / 2.0,
            ];
            for q in [c0, c1] {
                let mid = [
                    (q[0] + c[0]) / 2.0,
                    (q[1] + c[1]) / 2.0,
                    (q[2] + c[2]) / 2.0,
                ];
                let mat = if r.integers(0, 2) == 0 { m_mat } else { d_mat };
                lace(b, a, mid, 0.045, mat);
            }
            lace(b, a, c, 0.045, d_mat);
        }
    }
    for _ in 0..34 {
        let i1 = r.integers(0, 3);
        let j1 = r.integers(0, n);
        let k1 = r.integers(0, 3);
        let a = nd(i1, j1, k1);
        let i2 = r.integers(0, 3);
        let j2 = r.integers(0, n).min(n - 1);
        let k2 = r.integers(1, 4);
        let c = nd(i2, j2, k2);
        let dx = a[0] - c[0];
        let dy = a[1] - c[1];
        let dz = a[2] - c[2];
        if (dx * dx + dy * dy + dz * dz).sqrt() < 4.2 {
            let rad = 0.02 + 0.025 * r.random();
            let mat = [m_mat, d_mat, "metal_dark"][r.integers(0, 3)];
            b.cyl(a, c, rad, mat, 7, None, true, None, true);
        }
    }
    for x in [28.9f32, 30.1, 31.3] {
        b.ibeam(
            [x, -118.1, 100.4 - 0.02],
            [x, -106.1, 100.4 - 0.02],
            0.14,
            0.2,
            d_mat,
            0.016,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    for j in linspace(-117.8, -106.4, 10) {
        b.ibeam(
            [28.45, j, 100.22],
            [32.45, j, 100.22],
            0.1,
            0.14,
            m_mat,
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    for (p, q) in [
        ([27.6f32, -120.1, ZR + 0.1], [28.8f32, -117.6, 100.1]),
        ([29.4, -121.2, ZR + 0.1], [29.8, -117.9, 100.1]),
        ([31.1, -121.0, ZR + 0.1], [30.6, -117.9, 100.1]),
        ([27.6, -120.1, ZR + 0.12], [31.1, -121.0, ZR + 0.12]),
        ([27.6, -120.1, ZR + 0.2], [30.6, -117.9, 99.4]),
        ([31.1, -121.0, ZR + 0.2], [28.8, -117.6, 99.2]),
    ] {
        b.angle(p, q, 0.09, d_mat, 0.014, [0.0, 0.0, 1.0], None);
    }
    for q in [0.0f32, 0.42] {
        b.beam(
            [27.95, -110.2 - q, ZR],
            [28.42, -110.2 - q, 101.8],
            0.05,
            0.03,
            d_mat,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for k in 0..21 {
        let t = (k as f32 + 0.5) / 21.0;
        b.cyl(
            [27.95 + 0.47 * t, -110.2, ZR + 6.3 * t],
            [27.95 + 0.47 * t, -110.62, ZR + 6.3 * t],
            0.012,
            d_mat,
            6,
            None,
            true,
            None,
            true,
        );
    }
    for _k in 0..40 {
        let cx = 27.4 + 3.4 * r.random();
        let cy = -121.0 + 15.0 * r.random();
        let sx = 0.05 + 0.3 * r.random();
        let sy = 0.04 + 0.1 * r.random();
        let mat = [m_mat, "concrete_dirty", "wood_plank"][r.integers(0, 3)];
        let rot = r.random() * 180.0;
        b.cbox([cx, cy, ZR + 0.02], [sx, sy, 0.04], mat, 0.0, rot, None, "");
    }
}

// ---------------------------------------------------------------- P2

fn neighbour(b: &mut Builder, _b2: Option<()>) -> Vec<Mat4> {
    let (x0, y0, _x1, y1) = P2R;
    let (zf, zt) = (112.1f32, 112.95f32);
    let w_mat = "stucco_white_dirty";
    let b_mat = "brick_brown";
    let mut r = rng("p2");
    let c = rect2(P2R, 0.0);
    let rows: Vec<f32> = arange(96.6, 111.0, 3.45);
    let wins = wall(
        b,
        c[0],
        c[1],
        ZR,
        zt - 0.05,
        b_mat,
        &[3.6, 6.2, 8.8],
        &rows,
        1.15,
        1.8,
        &[],
        None,
    );
    wall(
        b,
        c[1],
        c[2],
        70.0,
        zt - 0.05,
        b_mat,
        &[],
        &[],
        1.15,
        1.8,
        &[],
        None,
    );
    wall(
        b,
        c[2],
        c[3],
        60.0,
        zt - 0.05,
        b_mat,
        &[],
        &[],
        1.15,
        1.8,
        &[],
        None,
    );
    wall(
        b,
        c[3],
        c[0],
        105.6,
        zt - 0.05,
        w_mat,
        &[],
        &[],
        1.15,
        1.8,
        &[],
        None,
    );
    let lo: Vec<P2> = vec![[x0, y1], [x0 - 0.18, y1], [x0 - 0.18, y0], [x0, y0]];
    wall(
        b,
        lo[1],
        lo[2],
        ZR,
        105.5,
        "stucco_grey",
        &[],
        &[],
        1.15,
        1.8,
        &[],
        None,
    );
    wall(
        b,
        lo[2],
        lo[3],
        ZR,
        105.5,
        "stucco_grey",
        &[],
        &[],
        1.15,
        1.8,
        &[],
        None,
    );
    mold(
        b,
        &lo[1..3],
        &[
            (-0.19, 105.5),
            (0.04, 105.5),
            (0.04, 105.56),
            (-0.19, 105.68),
        ],
        "metal_galv_dirty",
        false,
        Some(2.2),
        0.008,
        0.004,
        None,
    );
    b.prism(
        &rect2(P2R, 0.1),
        zf - 0.2,
        zf,
        "roof_silver",
        true,
        false,
        false,
        None,
        None,
    );
    let p = rp(-0.3, 0.0, zf - 0.1, zt - 0.04);
    mold(b, &c, &p, w_mat, true, None, 0.008, 0.0, None);
    mold(
        b,
        &c,
        &[
            (-0.36, zt - 0.04),
            (0.05, zt - 0.04),
            (0.06, zt + 0.03),
            (0.02, zt + 0.06),
            (-0.33, zt + 0.07),
            (-0.37, zt + 0.02),
        ],
        LS,
        true,
        Some(1.5),
        0.009,
        0.004,
        None,
    );
    mold(
        b,
        &c,
        &[(-0.45, zf), (-0.3, zf), (-0.3, zf + 0.3), (-0.33, zf + 0.3)],
        "roof_tar",
        true,
        None,
        0.008,
        0.0,
        None,
    );
    for z in arange(98.7, 111.5, 3.45) {
        let p = rp(-0.01, 0.03, z, z + 0.12);
        mold(b, &c[..3], &p, LS, false, Some(1.4), 0.008, 0.0, None);
    }
    b.boxm(
        [x0 - 0.02, y0 - 0.06, zt - 1.2],
        [x0 + 0.9, y0 + 0.02, zt - 0.04],
        LS,
        0.015,
        None,
        None,
        "",
    );
    b.boxm(
        [x0 - 0.06, y0 - 0.02, zt - 1.2],
        [x0 + 0.02, y0 + 0.55, zt - 0.04],
        LS,
        0.015,
        None,
        None,
        "",
    );
    for k in 0..40 {
        let s = 0.3 + r.random() * 1.3;
        let mut a: Vec<f32> = (0..10).map(|_| r.random()).collect();
        a.sort_by(|x, y| x.partial_cmp(y).unwrap());
        let angs: Vec<f32> = a.iter().map(|&v| v * 2.0 * std::f32::consts::PI).collect();
        let rx: Vec<f32> = (0..10).map(|_| r.random()).collect();
        let ry: Vec<f32> = (0..10).map(|_| r.random()).collect();
        let q: Vec<(f32, f32)> = (0..10)
            .map(|i| {
                (
                    angs[i].cos() * s * (0.6 + 0.5 * rx[i]),
                    angs[i].sin() * s * (0.7 + 0.6 * ry[i]),
                )
            })
            .collect();
        let t = 0.006 + 0.005 * r.random();
        let z = 106.8 + r.random() * 5.0;
        let mut pts: Vec<V3> = Vec::with_capacity(10);
        for &(a_, b_) in &q {
            let _zero = r.random() * 0.0;
            let yy = -108.0 - 0.0 - 19.0 * ((k as f32 * 0.618) % 1.0) - a_;
            pts.push([x0 - t, yy, (z + b_).min(zt - 0.1)]);
            let _ = _zero;
        }
        let mat = ["stucco_grey", w_mat, "stucco_cream", "concrete_clean"][r.integers(0, 4)];
        b.add(pts, vec![(0..10u32).collect()], mat, None, None, false);
    }
    for (y, z) in [(-109.5f32, 109.5f32), (-115.4, 110.6), (-122.7, 108.6)] {
        b.boxm(
            [x0 - 0.06, y - 0.25, z - 0.2],
            [x0 + 0.01, y + 0.25, z + 0.2],
            "metal_galv_dirty",
            0.01,
            None,
            None,
            "",
        );
        for q in 0..5 {
            let zz = z - 0.16 + q as f32 * 0.06;
            b.boxm(
                [x0 - 0.08, y - 0.22, zz],
                [x0 - 0.05, y + 0.22, zz + 0.03],
                "metal_dark",
                0.0,
                None,
                None,
                "",
            );
        }
    }
    for y in [-112.6f32, -119.0] {
        b.tube(
            &[
                [x0 - 0.05, y, 112.7],
                [x0 - 0.05, y, 106.1],
                [x0 - 0.25, y - 0.1, 105.8],
                [x0 - 0.25, y - 0.1, ZR],
            ],
            0.03,
            "metal_galv_dirty",
            8,
            None,
            true,
            None,
        );
    }
    b.tube(
        &[[x0 - 0.05, -127.6, 112.2], [x0 - 0.05, -107.0, 111.4]],
        0.016,
        "rubber_black",
        6,
        None,
        true,
        None,
    );
    let (px, py) = (48.35f32, y0 - 0.36);
    b.tube(
        &[
            [px, y0 + 0.1, 112.2],
            [px, py, 112.3],
            [px, py, 111.6],
            [px, py, ZR],
        ],
        0.25,
        "metal_dark",
        18,
        Some(0.3),
        true,
        None,
    );
    for z in arange(96.4, 111.8, 1.25) {
        b.cyl(
            [px, py, z],
            [px, py, z + 0.07],
            0.275,
            "metal_rust_dark",
            18,
            None,
            true,
            None,
            true,
        );
        b.boxm(
            [px - 0.04, py, z],
            [px + 0.04, y0 + 0.02, z + 0.07],
            "metal_rust",
            0.0,
            None,
            None,
            "",
        );
    }
    for (z, sx, ex) in [
        (111.0f32, 51.2f32, 54.8f32),
        (107.0, 55.6, 52.0),
        (103.0, 51.2, 54.8),
        (99.0, 55.6, 52.0),
    ] {
        let hole = if sx < ex {
            (sx.min(ex) - 0.1, sx.min(ex) + 1.9, y0 - 0.95, y0 - 0.1)
        } else {
            (sx.max(ex) - 1.9, sx.max(ex) + 0.1, y0 - 0.95, y0 - 0.1)
        };
        platform(
            b,
            50.3,
            57.0,
            y0,
            1.7,
            z,
            Some(hole),
            "xyX",
            "metal_rust_dark",
            true,
        );
        let z1 = z - 4.0 + if z > 99.5 { 0.0 } else { 0.5 };
        stair(b, sx, z, ex, z1, y0 - 0.5, 0.72, "metal_rust_dark");
    }
    wins
}

// ---------------------------------------------------------------- build

/// Contrato de `assets::build`: gera R1 completo como `Vec<Part>` em coordenadas de mundo.
/// Params opcionais: `roof_pipes_on` (bool, padrão true). `seed` é ignorado (o script não usa).
pub fn build(params: &Value, _seed: i64) -> Vec<Part> {
    let roof_pipes_on = params
        .get("roof_pipes_on")
        .or_else(|| params.get("roof_pipes"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let mut c = Collection::new("r1");
    let mut body_b = Builder::new("r1_body");
    let (wa, wb) = body(&mut body_b, &mut c);
    let mut clutter_b = Builder::new("r1_clutter");
    wall_clutter(&mut clutter_b);
    let mut p1_b = Builder::new("r1_p1");
    penthouse(&mut p1_b);
    let mut annex_b = Builder::new("r1_annex");
    annexes(&mut annex_b);
    let mut box_b = Builder::new("r1_box");
    steel_box(&mut box_b);
    let mut trestle_b = Builder::new("r1_trestle");
    trestle(&mut trestle_b);
    let mut p2_b = Builder::new("r1_p2");
    let wc = neighbour(&mut p2_b, None);
    let mut parts_builders: Vec<(&str, Builder)> = vec![
        ("body", body_b),
        ("clutter", clutter_b),
        ("p1", p1_b),
        ("annex", annex_b),
        ("box", box_b),
        ("trestle", trestle_b),
        ("p2", p2_b),
    ];
    if roof_pipes_on {
        let mut pipes_b = Builder::new("r1_pipes");
        roof_pipes(&mut pipes_b);
        parts_builders.push(("pipes", pipes_b));
    }
    for (name, b) in parts_builders.iter_mut() {
        b.obj(&format!("r1_{}", name), &mut c, Some(X));
    }
    put_windows("r1_winA", &wa, 1.15, 1.8, &mut c);
    put_windows("r1_winB", &wb, 1.3, 1.95, &mut c);
    put_windows("r1_winC", &wc, 1.15, 1.8, &mut c);
    c.to_parts()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material;
    use serde_json::json;
    use std::collections::BTreeSet;

    fn summary(ps: &[Part]) -> (usize, usize, usize, usize, usize, [f32; 3], [f32; 3]) {
        let verts: usize = ps.iter().map(|p| p.mesh.verts.len()).sum();
        let faces: usize = ps.iter().map(|p| p.mesh.faces.len()).sum();
        let tris: usize = ps.iter().map(|p| p.mesh.ntris()).sum();
        let mats: BTreeSet<String> = ps
            .iter()
            .flat_map(|p| p.mesh.slots.iter().cloned())
            .collect();
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in ps {
            let (a, b) = p.mesh.bounds();
            for i in 0..3 {
                lo[i] = lo[i].min(a[i]);
                hi[i] = hi[i].max(b[i]);
            }
        }
        (ps.len(), verts, faces, tris, mats.len(), lo, hi)
    }

    #[test]
    fn build_completo_deterministico_e_materiais() {
        let a = build(&json!({}), 7);
        let b = build(&json!({}), 7);
        assert!(!a.is_empty());
        let sa = summary(&a);
        let sb = summary(&b);
        println!("r1 stats: {:?}", sa);
        assert_eq!(sa, sb, "estatísticas devem ser idênticas");
        assert_eq!(a.len(), b.len());
        for (pa, pb) in a.iter().zip(b.iter()) {
            assert_eq!(pa.name, pb.name);
            assert_eq!(pa.mesh.verts, pb.mesh.verts, "{}", pa.name);
            assert_eq!(pa.mesh.ntris(), pb.mesh.ntris(), "{}", pa.name);
            assert_eq!(pa.mesh.slots, pb.mesh.slots, "{}", pa.name);
        }
        let names: BTreeSet<&str> = a.iter().map(|p| p.name.as_str()).collect();
        for n in [
            "r1_body",
            "r1_clutter",
            "r1_p1",
            "r1_annex",
            "r1_box",
            "r1_trestle",
            "r1_p2",
            "r1_pipes",
        ] {
            assert!(names.contains(n), "falta parte {n}");
        }
        assert!(names.iter().any(|n| n.starts_with("r1_winA_")));
        assert!(names.iter().any(|n| n.starts_with("r1_winB_")));
        assert!(names.iter().any(|n| n.starts_with("r1_winC_")));
        // 8 builders + 753 janelas instanciadas (Python imprime windows 753; aqui expandidas)
        assert_eq!(a.len(), 8 + 753, "partes {}", a.len());
        // referência Python (Blender offline, r1.build()): 279.880 tris nos builders + janelas
        assert!(sa.3 > 300_000 && sa.3 < 1_200_000, "tris {}", sa.3);
        // Python direto tem 31 materiais; expandir as janelas acrescenta interior_dark -> 32
        assert!(sa.4 >= 31 && sa.4 <= 40, "materiais {}", sa.4);
        let tris_of = |name: &str| -> usize {
            a.iter()
                .filter(|p| p.name == name)
                .map(|p| p.mesh.ntris())
                .sum()
        };
        // Contagens de referência do Python (Blender offline, seed padrão):
        // body 186436, clutter 19128, p1 25540, annex 2652, box 12308,
        // trestle 12696, p2 16184, pipes 4936.
        // Os builders sem ramos aleatórios de contagem batem exatamente:
        assert_eq!(tris_of("r1_annex"), 2652, "annex");
        assert_eq!(tris_of("r1_box"), 12308, "box");
        assert_eq!(tris_of("r1_p2"), 16184, "p2");
        assert_eq!(tris_of("r1_pipes"), 4936, "pipes");
        // Os demais variam só pela distribuição do RNG (saltos/ramos de ~1%):
        assert!(
            (tris_of("r1_body") as i32 - 186_436).abs() <= 1200,
            "body {}",
            tris_of("r1_body")
        );
        assert!(
            (tris_of("r1_clutter") as i32 - 19_128).abs() <= 700,
            "clutter {}",
            tris_of("r1_clutter")
        );
        assert!(
            (tris_of("r1_p1") as i32 - 25_540).abs() <= 100,
            "p1 {}",
            tris_of("r1_p1")
        );
        assert!(
            (tris_of("r1_trestle") as i32 - 12_696).abs() <= 300,
            "trestle {}",
            tris_of("r1_trestle")
        );
        for p in &a {
            for s in &p.mesh.slots {
                assert!(
                    material::has(s),
                    "material {s} fora do registry ({})",
                    p.name
                );
            }
            let (l, h) = p.mesh.bounds();
            assert!(
                l.iter().chain(h.iter()).all(|v| v.is_finite()),
                "{}",
                p.name
            );
            assert_eq!(p.mesh.slots.len() > 0, true, "{}", p.name);
        }
        // bounds de mundo do bloco (local x 18..72, y -175..-89, z 0..115)
        assert!(sa.5[0] > 5.0 && sa.5[0] < 25.0, "lo={:?}", sa.5);
        assert!(sa.5[1] > -185.0 && sa.5[1] < -165.0, "lo={:?}", sa.5);
        assert!(sa.5[2] > -1.0 && sa.5[2] < 1.0, "lo={:?}", sa.5);
        assert!(sa.6[0] > 65.0 && sa.6[0] < 80.0, "hi={:?}", sa.6);
        assert!(sa.6[1] > -95.0 && sa.6[1] < -80.0, "hi={:?}", sa.6);
        assert!(sa.6[2] > 110.0 && sa.6[2] < 120.0, "hi={:?}", sa.6);
    }

    #[test]
    fn roof_pipes_e_opcional() {
        let a = build(&json!({}), 0);
        let b = build(&json!({"roof_pipes_on": false}), 0);
        assert!(a.iter().any(|p| p.name == "r1_pipes"));
        assert!(!b.iter().any(|p| p.name == "r1_pipes"));
        assert_eq!(a.len(), b.len() + 1);
        let ta: usize = a.iter().map(|p| p.mesh.ntris()).sum();
        let tb: usize = b.iter().map(|p| p.mesh.ntris()).sum();
        assert!(ta > tb, "{ta} vs {tb}");
    }

    #[test]
    fn roofs_registry_tem_poligonos_de_mundo_e_keepouts() {
        assert_eq!(roofs().len(), 11);
        for r in roofs() {
            assert!(r.poly.len() >= 4, "{}", r.name);
            assert!(r.poly.iter().flatten().all(|v| v.is_finite()), "{}", r.name);
            // polígonos em mundo (rotação de 1 grau em torno de (-30, 110) + translação)
            assert!(
                r.poly.iter().all(|p| p[0] > 10.0 && p[0] < 80.0),
                "{}",
                r.name
            );
            assert!(
                r.poly.iter().all(|p| p[1] > -180.0 && p[1] < -80.0),
                "{}",
                r.name
            );
        }
        assert_eq!(roof("R1_main").z, ZR);
        assert_eq!(roof("P2").z, 112.1);
        assert_eq!(roof("BOX_tray").z, 103.2);
        assert_eq!(roof("R1_main").keepout.len(), 6);
        assert_eq!(roof("P1_base").keepout.len(), 2);
        // X aplica a rotação de 1 grau: vetor local (1,0) vira ~(cos1, sin1)
        let p = X.point([1.0, 0.0, 0.0]);
        let q = X.point([0.0, 0.0, 0.0]);
        let d = [p[0] - q[0], p[1] - q[1]];
        assert!((d[0] - 0.9998477).abs() < 1e-4, "{d:?}");
        assert!((d[1] - 0.0174524).abs() < 1e-4, "{d:?}");
    }
    #[test]
    fn janelas_tem_as_contagens_do_python() {
        // Referência do Python (Blender offline): 14 malhas de janela, w=1.15 h=1.8, seeds 0..13
        let expected: [usize; 14] = [
            752, 776, 752, 824, 752, 776, 754, 778, 754, 1306, 1234, 1258, 948, 420,
        ];
        assert_eq!(KINDS.len(), expected.len());
        let sum: f32 = PROB.iter().sum();
        assert!((sum - 1.0).abs() < 1e-5, "PROB soma {sum}");
        for (i, &k) in KINDS.iter().enumerate() {
            let b = window(1.15, 1.8, k, i);
            assert_eq!(b.ntris(), expected[i], "janela {i} ({k})");
            let mesh = b.mesh("w");
            for s in &mesh.slots {
                assert!(material::has(s), "material {s} da janela {k}");
            }
        }
    }
}
