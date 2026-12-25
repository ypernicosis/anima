//! Port fiel de `source/assets/r2_roof.py`: o vestuário de telhado do R2, do MID,
//! da TRIPLE e (levemente) dos telhados do backdrop — tudo que fica sobre os
//! cascos construídos por `r2.py`, `mid.py`, `triple.py` e `backdrop.py`.
//!
//! API pública: [`build`] (contrato de `assets::build`; `params.pigeons` pode
//! desligar os pombos, como `build(pigeons=False)` no Python) devolve todas as
//! partes da coleção `r2_roof` com instâncias expandidas. As funções `zone_*`
//! também são públicas e podem ser chamadas isoladamente sobre um [`Dress`],
//! como no script original.
//!
//! Observação de fidelidade: os geradores aleatórios são os `math::Rng`
//! determinísticos do crate (SplitMix64 com CRC-32), como no restante do port;
//! a geometria, materiais, UVs, transforms, hierarquia de blocos, parâmetros e
//! ordem de montagem seguem o original. O `kinds` vêm de [`super::kit_roof`], e
//! os pombos usam a mesma receita de `r1_roof.pigeon` localmente (o módulo
//! `r1_roof` ainda é stub neste crate).

#![allow(clippy::too_many_arguments)]

use super::kit_roof::{self, p_at, py_round, unit};
use crate::assets::r2::{Z_GRAV, Z_MAIN, Z_MID, Z_PIT, Z_REAR, Z_RIM, Z_ST};
use crate::math::*;
use crate::mesh::{collection, instances, place, Builder, Collection, Mesh, Part, Placed};
use serde_json::{json, Value};
use std::sync::Arc;

pub const GA: &str = "metal_galv";
pub const GD: &str = "metal_galv_dirty";
pub const WH: &str = "metal_white";
pub const DK: &str = "metal_dark";
pub const RU: &str = "metal_rust";
pub const RD: &str = "metal_rust_dark";

pub const Z_SLAB: f32 = 89.0;
pub const Z_NW: f32 = 62.6;
pub const Z_UP: f32 = 62.4;
pub const Z_WEST: f32 = 74.49;

pub const ZM: f32 = 8.27; // piso do telhado do MID
pub const ZT1: f32 = 65.26; // piso do telhado da TRIPLE
pub const ZT2: f32 = 65.92; // vizinho da TRIPLE

pub const RUBBLE: [&str; 6] = [
    "concrete_dirty",
    "stucco_white_dirty",
    "brick_brown",
    "limestone",
    "kit_board",
    "roof_tar",
];

fn arange(start: f32, stop: f32, step: f32) -> Vec<f32> {
    let (a, b, s) = (start as f64, stop as f64, step as f64);
    if s <= 0.0 || b <= a {
        return Vec::new();
    }
    let n = ((b - a) / s).ceil() as usize;
    (0..n).map(|i| (a + i as f64 * s) as f32).collect()
}

fn linspace_f64(a: f32, b: f32, n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![a];
    }
    let (a, b) = (a as f64, b as f64);
    (0..n)
        .map(|i| (a + (b - a) * i as f64 / (n - 1) as f64) as f32)
        .collect()
}

fn debris_with_seed(
    coll: &mut Collection,
    poly: &[[f32; 2]],
    z: f32,
    density: f32,
    seed: &str,
    puddles: f32,
    avoid: &[[f32; 4]],
) -> Vec<Placed> {
    // O helper de kit_roof_runs aceita seed numérico; derivamos um i64 estável
    // do texto (os nomes de seed do Python são strings como 'r2mw').
    let sid = crc32(seed.as_bytes()) as i64;
    kit_roof::debris(coll, poly, z, density, sid, puddles, avoid)
}

/// Coleção + sacos de malha nomeados que viram um objeto cada (`Dress`).
pub struct Dress {
    pub coll: Collection,
    pub bags: Vec<(String, Builder)>,
}

impl Dress {
    pub fn new(coll: Collection) -> Self {
        Dress {
            coll,
            bags: Vec::new(),
        }
    }
    pub fn mb(&mut self, name: &str) -> &mut Builder {
        mb(&mut self.bags, name)
    }
    pub fn put(&mut self, kind: &str, x: f32, y: f32, z: f32, rot: f32, seed: i64, params: Value) {
        put_prop(&mut self.coll, kind, x, y, z, rot, seed, params);
    }
    /// Emite os sacos como objetos `r2rf_<nome>` e devolve a soma de triângulos.
    pub fn flush(&mut self) -> usize {
        let mut tris = 0usize;
        let bags = std::mem::take(&mut self.bags);
        for (name, mut b) in bags {
            tris += b.ntris();
            b.obj(&format!("r2rf_{}", name), &mut self.coll, None);
        }
        tris
    }
}

fn mb<'a>(bags: &'a mut Vec<(String, Builder)>, name: &str) -> &'a mut Builder {
    if let Some(pos) = bags.iter().position(|(n, _)| n == name) {
        return &mut bags[pos].1;
    }
    bags.push((name.to_string(), Builder::new(&format!("r2rf_{}", name))));
    &mut bags.last_mut().unwrap().1
}

fn put_prop(
    coll: &mut Collection,
    kind: &str,
    x: f32,
    y: f32,
    z: f32,
    rot: f32,
    seed: i64,
    params: Value,
) {
    let p = if params.is_null() { json!({}) } else { params };
    kit_roof::put(coll, kind, Mat4::t(x, y, z).mul(Mat4::r(rot, 2)), seed, &p);
}

// ---------------------------------------------------------------- small shared pieces
/// Dormente de madeira com cinta sob um tubo de raio `r` centrado em `p`.
pub fn saddle(b: &mut Builder, p: V3, rot: f32, w: f32, z0: f32, r: f32) {
    let m = Mat4::t(p[0], p[1], z0).mul(Mat4::r(rot, 2));
    let h = p[2] - r - z0;
    if h > 0.02 {
        b.boxm(
            [-w / 2.0, -0.07, 0.0],
            [w / 2.0, 0.07, h],
            "kit_board",
            0.008,
            Some(m),
            None,
            "",
        );
    }
    let hz = h.max(0.0);
    b.boxm(
        [-r - 0.05, -0.02, hz],
        [-r * 0.9, 0.02, hz + r * 1.1],
        GD,
        0.0,
        Some(m),
        None,
        "",
    );
    b.boxm(
        [r * 0.9, -0.02, hz],
        [r + 0.05, 0.02, hz + r * 1.1],
        GD,
        0.0,
        Some(m),
        None,
        "",
    );
}

type Spot = (f32, f32, f32, usize, f32, f32);

/// Entulho instanciado em manchas (x, y, z, n, sx, sy).
pub fn drift(coll: &mut Collection, name: &str, spots: &[Spot], big: f32) {
    let mut r = rng(format!("drift{}", name));
    let mut ms: Vec<Arc<Mesh>> = Vec::new();
    for (i, mt) in RUBBLE.iter().cycle().take(12).enumerate() {
        let mut b = Builder::new(&format!("chunk{}", i));
        if i % 2 == 1 {
            let ry = 0.62 + 0.3 * r.random();
            kit_roof::blob(
                &mut b,
                [0.0, 0.0, 0.42],
                [1.0, ry, 0.55],
                mt,
                &mut r,
                7,
                0.28,
                Some(-0.42),
                None,
            );
        } else {
            b.boxm(
                [-1.0, -0.55, 0.0],
                [1.0, 0.55, 0.55],
                mt,
                0.12,
                None,
                None,
                "",
            );
        }
        ms.push(Arc::new(b.mesh(&format!("r2rf_chunk{}", i))));
    }
    let mut mats: Vec<Mat4> = Vec::new();
    for &(x, y, z, n, sx, sy) in spots {
        for _ in 0..n {
            let dx = r.normal(sx);
            let dy = r.normal(sy);
            let ang = 360.0 * r.random();
            let pitch = r.normal(7.0);
            let sc = big * (0.16 + 0.85 * r.random().powf(2.6));
            let m = Mat4::t(x + dx, y + dy, z - 0.004)
                .mul(Mat4::r(ang, 2))
                .mul(Mat4::r(pitch, 0))
                .mul(Mat4::s(sc, sc, sc));
            mats.push(m);
        }
    }
    let which: Vec<usize> = (0..mats.len()).map(|_| r.integers(0, ms.len())).collect();
    instances(
        &format!("r2rf_drift_{}", name),
        &ms,
        &mats,
        coll,
        Some(&which),
    );
}

/// Linha de mato: linhas = (xa, ya, xb, yb, z, n, spread).
pub fn tufts(
    coll: &mut Collection,
    name: &str,
    lines: &[((f32, f32), (f32, f32), f32, usize, f32)],
) {
    let mut r = rng(format!("tuft{}", name));
    let mut ms: Vec<Arc<Mesh>> = Vec::new();
    for i in 0..4 {
        let mut b = Builder::new(&format!("tuft{}", i));
        for _ in 0..26 {
            let a = r.uniform(0.0, 6.28);
            let l = r.uniform(0.10, 0.34);
            let o = r.uniform(0.0, 0.07);
            let d = [a.cos(), a.sin(), 0.0];
            let s = [-d[1] * 0.009, d[0] * 0.009, 0.0];
            let p = [d[0] * o, d[1] * o, 0.0];
            let q = [p[0] + d[0] * l * 0.22, p[1] + d[1] * l * 0.22, l * 0.7];
            let t = [
                q[0] + d[0] * l * 0.35,
                q[1] + d[1] * l * 0.35,
                q[2] + l * 0.12,
            ];
            b.add(
                vec![
                    [p[0] - s[0], p[1] - s[1], p[2] - s[2]],
                    [p[0] + s[0], p[1] + s[1], p[2] + s[2]],
                    [q[0] + s[0], q[1] + s[1], q[2] + s[2]],
                    [q[0] - s[0], q[1] - s[1], q[2] - s[2]],
                ],
                vec![vec![0, 1, 2, 3]],
                "kit_leaf",
                None,
                None,
                false,
            );
            b.add(
                vec![
                    [q[0] - s[0], q[1] - s[1], q[2] - s[2]],
                    [q[0] + s[0], q[1] + s[1], q[2] + s[2]],
                    t,
                ],
                vec![vec![0, 1, 2]],
                "kit_leaf",
                None,
                None,
                false,
            );
        }
        ms.push(Arc::new(b.mesh(&format!("r2rf_tuft{}", i))));
    }
    let mut mats: Vec<Mat4> = Vec::new();
    for &((xa, ya), (xb, yb), z, n, sp) in lines {
        let c = [r.random(), r.random(), r.random()];
        for _ in 0..n {
            let u = if r.random() < 0.7 {
                let ci = r.integers(0, 3);
                (c[ci] + r.normal(0.07)).clamp(0.0, 1.0)
            } else {
                r.random()
            };
            let nx = r.normal(sp);
            let ny = r.normal(sp);
            let ang = 360.0 * r.random();
            let sc = r.uniform(0.5, 1.25);
            let m = Mat4::t(xa + (xb - xa) * u + nx, ya + (yb - ya) * u + ny, z)
                .mul(Mat4::r(ang, 2))
                .mul(Mat4::s(sc, sc, sc));
            mats.push(m);
        }
    }
    instances(&format!("r2rf_tufts_{}", name), &ms, &mats, coll, None);
}

/// Caixa de ar-condicionado embalada: pés, laterais em louvre, tampa e alças.
pub fn acbox(b: &mut Builder, x: f32, y: f32, z: f32, w: f32, d: f32, h: f32, rot: f32, fan: bool) {
    let m = Mat4::t(x, y, z).mul(Mat4::r(rot, 2));
    let (xx, yy, f) = (w / 2.0, d / 2.0, 0.12f32);
    for sx in [-1.0f32, 1.0] {
        b.boxm(
            [sx * (xx - 0.16) - 0.05, -yy - 0.05, 0.0],
            [sx * (xx - 0.16) + 0.05, yy + 0.05, f],
            GD,
            0.01,
            Some(m),
            None,
            "",
        );
    }
    b.boxm(
        [-xx + 0.05, -yy + 0.05, f],
        [xx - 0.05, yy - 0.05, h - 0.06],
        "interior_dark",
        0.0,
        Some(m),
        None,
        "",
    );
    b.boxm(
        [-xx, -yy, f],
        [xx, yy, f + 0.09],
        WH,
        0.012,
        Some(m),
        None,
        "",
    );
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            b.boxm(
                [
                    sx * (xx - 0.035) - 0.035,
                    sy * (yy - 0.035) - 0.035,
                    f + 0.09,
                ],
                [
                    sx * (xx - 0.035) + 0.035,
                    sy * (yy - 0.035) + 0.035,
                    h - 0.06,
                ],
                WH,
                0.01,
                Some(m),
                None,
                "",
            );
        }
    }
    for s in "xXyY".chars() {
        let (f_local, lu, lv) = kit_roof::bf([-xx, -yy, f + 0.09], [xx, yy, h - 0.06], s);
        let fr = m.mul(f_local);
        let l_mat = if s == 'y' || s == 'Y' {
            "metal_louvre_dark"
        } else {
            GD
        };
        let mut o = kit_roof::LouvreOpt::new(l_mat);
        o.depth = 0.07;
        o.th = 0.006;
        o.ang = 34.0;
        o.back_d = 0.08;
        kit_roof::louvre(
            b,
            (fr.mul(Mat4::t(0.07, 0.02, -0.01)), lu - 0.14, lv - 0.04),
            (((lv / 0.085) as i32).max(5)) as usize,
            &o,
        );
        if lu > 1.5 {
            b.boxm(
                [lu / 2.0 - 0.03, 0.0, -0.05],
                [lu / 2.0 + 0.03, lv, 0.008],
                WH,
                0.006,
                Some(fr),
                None,
                "",
            );
        }
    }
    b.boxm(
        [-xx - 0.05, -yy - 0.05, h - 0.06],
        [xx + 0.05, yy + 0.05, h - 0.015],
        WH,
        0.012,
        Some(m),
        None,
        "",
    );
    b.boxm(
        [-xx - 0.02, -yy - 0.02, h - 0.015],
        [xx + 0.02, yy + 0.02, h + 0.012],
        WH,
        0.01,
        Some(m),
        None,
        "",
    );
    let nrt = (((d / 0.75) as i32).max(2) + 1) as usize;
    let ts = linspace_f64(-yy, yy, nrt);
    for &t in &ts[1..ts.len() - 1] {
        b.boxm(
            [-xx - 0.02, t - 0.012, h + 0.011],
            [xx + 0.02, t + 0.012, h + 0.032],
            GA,
            0.0,
            Some(m),
            None,
            "",
        );
    }
    for sx in [-1.0f32, 1.0] {
        let pts: Vec<V3> = [
            (-0.12f32, 0.005f32),
            (-0.12, 0.09),
            (0.12, 0.09),
            (0.12, 0.005),
        ]
        .iter()
        .map(|&(q, e)| m.point([sx * xx * 0.6, q, h + e]))
        .collect();
        b.tube(&pts, 0.012, DK, 6, Some(0.03), true, None);
    }
    if fan {
        let c = m.point([0.0, 0.0, h + 0.01]);
        b.ring(c, xx * 0.62, xx * 0.56, 0.09, GA, 28, None, None);
        let c2 = m.point([0.0, 0.0, h + 0.02]);
        b.cyl(
            c,
            c2,
            xx * 0.56,
            "interior_dark",
            28,
            None,
            true,
            None,
            true,
        );
    }
}

/// Chaminé de caldeira aberta: base, seções flangeadas, borda e escada.
pub fn flue(b: &mut Builder, x: f32, y: f32, z0: f32, z1: f32, r: f32) {
    b.boxm(
        [x - r - 0.22, y - r - 0.22, z0],
        [x + r + 0.22, y + r + 0.22, z0 + 0.34],
        GD,
        0.02,
        None,
        None,
        "",
    );
    b.ring(
        [x, y, z0 + 0.34],
        r + 0.14,
        r - 0.02,
        0.06,
        GA,
        32,
        None,
        None,
    );
    kit_roof::lathe(
        b,
        &[
            (r, z0 + 0.34),
            (r, z1 - 0.05),
            (r + 0.05, z1 - 0.04),
            (r + 0.05, z1 + 0.03),
            (r - 0.05, z1 + 0.03),
            (r - 0.05, z1 - 1.5),
        ],
        GA,
        40,
        Some(Mat4::t(x, y, 0.0)),
    );
    b.cyl(
        [x, y, z1 - 1.5],
        [x, y, z1 - 1.48],
        r - 0.045,
        "interior_dark",
        32,
        None,
        true,
        None,
        true,
    );
    kit_roof::lathe(
        b,
        &[(r - 0.052, z1 - 0.12), (r - 0.052, z1 - 1.48)],
        "interior_dark",
        40,
        Some(Mat4::t(x, y, 0.0)),
    );
    for z in arange(z0 + 1.3, z1 - 0.4, 1.15) {
        for e in [-0.025f32, 0.025] {
            b.ring(
                [x, y, z + e - 0.012],
                r + 0.055,
                r - 0.01,
                0.024,
                GD,
                32,
                None,
                None,
            );
        }
        b.beam(
            [x - r - 0.07, y - 0.04, z],
            [x - r - 0.07, y + 0.04, z],
            0.05,
            0.09,
            RD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
}

type StainRect = (f32, f32, f32, f32, f32, usize, f32, f32);

/// Manchas e poças secas como decalques finos (x0,y0,x1,y1,z,n,smin,smax).
pub fn stains(coll: &mut Collection, rects: &[StainRect], seed: &str) {
    let mut r = rng(format!("stain{}", seed));
    let me = Arc::new(kit_roof::decal_mesh("kit_stain"));
    for &(x0, y0, x1, y1, z, n, a, c) in rects {
        for i in 0..n {
            let s = r.uniform(a, c);
            let t = s * r.uniform(0.5, 1.0);
            let x = r.uniform(x0 + s / 2.0, x1 - s / 2.0);
            let y = r.uniform(y0 + t / 2.0, y1 - t / 2.0);
            let m = Mat4::t(x, y, z + 0.004 + 0.0012 * (i % 9) as f32).mul(Mat4::s(s, t, 1.0));
            place(&me, m, coll, Some("r2rf_stain"));
        }
    }
}

/// Pombo do `r1_roof.py` (mesma receita, necessário para `flock`).
fn pigeon(pose: &str, seed: usize) -> Mesh {
    let mut b = Builder::new(&format!("pig{}{}", pose, seed));
    let g = b.rng.random();
    let m = if pose != "peck" {
        Mat4::IDENTITY
    } else {
        Mat4::t(0.0, 0.0, 0.12)
            .mul(Mat4::r(24.0, 1))
            .mul(Mat4::t(0.0, 0.0, -0.12))
    };
    let f = if pose == "puff" { 1.12 } else { 1.0 };
    let ell = |b: &mut Builder, c: [f32; 4], rad: [f32; 3], n: usize, rnd: f32| {
        let mut s = Builder::new("e");
        kit_roof::blob(
            &mut s,
            [0.0, 0.0, 0.0],
            rad,
            "r1r_pigeon",
            &mut b.rng,
            n,
            0.0,
            None,
            Some(rnd),
        );
        let mat = m.mul(Mat4::t(c[0], c[1], c[2])).mul(Mat4::r(c[3], 1));
        b.stamp_mb(&s, &[mat], false);
    };
    ell(
        &mut b,
        [0.0, 0.0, 0.135, -14.0],
        [0.115, 0.062 * f, 0.062 * f],
        12,
        g,
    );
    ell(
        &mut b,
        [0.085, 0.0, 0.205, -62.0],
        [0.065, 0.036, 0.036],
        8,
        (g + 0.3) % 1.0,
    );
    let (hx0, hx1) = if pose != "puff" {
        (0.115f32, 0.24f32)
    } else {
        (0.105f32, 0.215f32)
    };
    ell(
        &mut b,
        [hx0, 0.0, hx1, 0.0],
        [0.034, 0.026, 0.027],
        8,
        (g + 0.3) % 1.0,
    );
    let hp0 = m.point([hx0 + 0.028, 0.0, hx1]);
    let hp1 = m.point([hx0 + 0.058, 0.0, hx1 - 0.008]);
    b.cyl(
        hp0,
        hp1,
        0.008,
        "metal_dark",
        5,
        Some(0.0),
        true,
        None,
        true,
    );
    for s in [-1.0f32, 1.0] {
        let pts = [
            [0.05, s * 0.058 * f, 0.165],
            [-0.06, s * 0.066 * f, 0.15],
            [-0.17, s * 0.02, 0.115],
            [-0.05, s * 0.06 * f, 0.11],
        ];
        let vv: Vec<V3> = pts.iter().map(|&p| m.point(p)).collect();
        let face = if s < 0.0 {
            vec![0, 1, 2, 3]
        } else {
            vec![3, 2, 1, 0]
        };
        b.add(
            vv,
            vec![face],
            "r1r_pigeon",
            None,
            Some((g + 0.12) % 1.0),
            false,
        );
        b.cyl(
            [0.012, s * 0.022, 0.0],
            [0.0, s * 0.024, 0.085],
            0.005,
            "metal_rust",
            5,
            None,
            true,
            None,
            true,
        );
        b.boxm(
            [-0.012, s * 0.022 - 0.014, 0.0],
            [0.032, s * 0.022 + 0.014, 0.005],
            "metal_rust",
            0.0,
            None,
            None,
            "",
        );
    }
    let tail = [
        [-0.09, -0.03, 0.125],
        [-0.21, -0.045, 0.095],
        [-0.21, 0.045, 0.095],
        [-0.09, 0.03, 0.125],
        [-0.09, 0.0, 0.108],
        [-0.2, 0.0, 0.083],
    ];
    let tv: Vec<V3> = tail.iter().map(|&p| m.point(p)).collect();
    b.add(
        tv,
        vec![vec![0, 3, 2, 1], vec![0, 1, 5, 4], vec![4, 5, 2, 3]],
        "r1r_pigeon",
        None,
        Some((g + 0.5) % 1.0),
        false,
    );
    b.mesh(&format!("r1r_pigeon_{}{}", pose, seed))
}

/// Pombos pousados em beirais e agrupados nos telhados.
pub fn flock(
    coll: &mut Collection,
    perches: &[((f32, f32), (f32, f32), f32, usize)],
    crowds: &[(f32, f32, f32, usize, f32)],
    seed: &str,
) {
    let mut r = rng(format!("r2flock{}", seed));
    let poses = ["stand", "stand", "puff", "peck", "puff", "stand"];
    let ms: Vec<Arc<Mesh>> = poses
        .iter()
        .enumerate()
        .map(|(i, p)| Arc::new(pigeon(p, 10 + i)))
        .collect();
    let mut mats: Vec<Mat4> = Vec::new();
    let mut wh: Vec<usize> = Vec::new();
    let choices_p = [0usize, 1, 2, 4, 5];
    let choices_c = [0usize, 3, 3, 5];
    for &((xa, ya), (xb, yb), z, n) in perches {
        let l = (xb - xa).hypot(yb - ya);
        let loc = r.random();
        let n1 = n - n / 3;
        let n2 = n / 3;
        let mut t: Vec<f32> = Vec::with_capacity(n);
        for _ in 0..n1 {
            t.push(loc + r.normal(0.1));
        }
        for _ in 0..n2 {
            t.push(r.random());
        }
        for v in &mut t {
            *v = v.clamp(0.0, 1.0);
        }
        t.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        for k in 1..n {
            let step = (0.19 + 0.14 * r.random()) / l.max(1e-9);
            t[k] = t[k].max(t[k - 1] + step);
        }
        let a0 = (yb - ya).atan2(xb - xa).to_degrees();
        for &s in &t {
            if s <= 1.0 {
                let turn_rand = r.random();
                let turn = if turn_rand < 0.6 { 90.0 } else { -90.0 };
                let heading = a0 + turn + r.normal(28.0);
                let sc = 0.92 + 0.16 * r.random();
                let m = Mat4::t(xa + (xb - xa) * s, ya + (yb - ya) * s, z)
                    .mul(Mat4::r(heading, 2))
                    .mul(Mat4::s(sc, sc, sc));
                mats.push(m);
                wh.push(choices_p[r.choice(5)]);
            }
        }
    }
    for &(x, y, z, n, s) in crowds {
        for _ in 0..n {
            let dx = r.normal(s);
            let dy = r.normal(s);
            let ang = 360.0 * r.random();
            let sc = 0.92 + 0.16 * r.random();
            let m = Mat4::t(x + dx, y + dy, z + 0.01)
                .mul(Mat4::r(ang, 2))
                .mul(Mat4::s(sc, sc, sc));
            mats.push(m);
            wh.push(choices_c[r.choice(4)]);
        }
    }
    instances(
        &format!("r2rf_pigeons_{}", seed),
        &ms,
        &mats,
        coll,
        Some(&wh),
    );
}

/// Refletor de telhado num mastro com eletroduto e lastro.
pub fn lamp(b: &mut Builder, x: f32, y: f32, z: f32, rot: f32, h: f32) {
    let m = Mat4::t(x, y, z).mul(Mat4::r(rot, 2));
    b.boxm(
        [-0.22, -0.22, 0.0],
        [0.22, 0.22, 0.10],
        "concrete_dirty",
        0.015,
        Some(m),
        None,
        "",
    );
    b.cyl(
        m.point([0.0, 0.0, 0.1]),
        m.point([0.0, 0.0, h]),
        0.03,
        GD,
        8,
        None,
        true,
        None,
        true,
    );
    b.tube(
        &[m.point([0.05, 0.0, 0.1]), m.point([0.05, 0.0, h - 0.2])],
        0.012,
        DK,
        6,
        None,
        true,
        None,
    );
    b.boxm(
        [-0.1, 0.04, 0.9],
        [0.1, 0.15, 1.2],
        "metal_grey",
        0.01,
        Some(m),
        None,
        "",
    );
    let q = m.mul(Mat4::t(0.0, -0.12, h)).mul(Mat4::r(48.0, 0));
    b.boxm(
        [-0.2, -0.15, -0.05],
        [0.2, 0.15, 0.05],
        DK,
        0.015,
        Some(q),
        None,
        "",
    );
    b.boxm(
        [-0.17, -0.12, -0.062],
        [0.17, 0.12, -0.05],
        "glass_skylight",
        0.0,
        Some(q),
        None,
        "",
    );
}

/// Rack de tubulações de bitolas diferentes sobre dormentes de aço.
pub fn pipe_rack(
    b: &mut Builder,
    pts: &[V3],
    radii: &[f32],
    mats: &[&str],
    floor: f32,
    gap: f32,
    step: f32,
) {
    let p = pts.to_vec();
    let mut x = -(radii.iter().sum::<f32>() * 2.0 + gap * (radii.len() as f32 - 1.0)) / 2.0;
    for (i, (&q, &mt)) in radii.iter().zip(mats.iter()).enumerate() {
        x += q;
        let mut qpoly = kit_roof::offset_polyline(&p, x, 0.0);
        for v in &mut qpoly {
            v[2] = floor + 0.16 + q;
        }
        let seg = if q > 0.06 { 14 } else { 9 };
        kit_roof::pipe(b, &qpoly, q, mt, seg, 2.4, None, false);
        x += q + gap;
        if i == 0 {
            let a = qpoly[0];
            let c = qpoly[1];
            let d = unit(sub(c, a));
            kit_roof::valve(
                b,
                add(a, mul(sub(c, a), 0.37)),
                d,
                q,
                DK,
                "paint_red",
                [0.0, 0.0, 1.0],
            );
        }
    }
    let w = x.abs() + 0.1;
    for pair in p.windows(2) {
        let (a, c) = (pair[0], pair[1]);
        let l = len(sub(c, a));
        if l < 1e-6 {
            continue;
        }
        let d = mul(sub(c, a), 1.0 / l);
        let s = [d[1], -d[0], 0.0];
        for t in arange((0.5f32).min(l / 3.0), l, step) {
            let mut pp = add(a, mul(d, t));
            pp[2] = floor + 0.10;
            let mt = if b.rng.random() < 0.6 {
                GD
            } else {
                "kit_board"
            };
            b.beam(
                sub(pp, mul(s, w)),
                add(pp, mul(s, w)),
                0.10,
                0.12,
                mt,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
            for e in [-0.9f32, 0.9] {
                let pos = add(pp, mul(s, w * e));
                b.cbox(
                    [pos[0], pos[1], floor + 0.02],
                    [0.22, 0.22, 0.04],
                    "rubber_black",
                    0.0,
                    0.0,
                    None,
                    "",
                );
            }
        }
    }
}

/// Torre de resfriamento induzida a ar (carcaça, louvres, deck, fan stack e arco).
pub fn ctower(
    coll: &mut Collection,
    name: &str,
    x: f32,
    y: f32,
    z0: f32,
    w: f32,
    d: f32,
    h: f32,
    fan: (f32, f32),
    fr: f32,
    sh: f32,
    arch: Option<(f32, f32, f32, f32)>,
    intake: &str,
    seed: i64,
    with_ladder: bool,
    rail_mode: &str,
) {
    let mut b = Builder::new(&format!("ct{}", name));
    let (xx, yy) = (w / 2.0, d / 2.0);
    let zs = 0.32f32;
    let zb = zs + 0.62;
    kit_roof::skid(
        &mut b,
        w,
        d,
        zs,
        "metal_dark",
        ((w / 1.6) as i32).max(3) as usize,
    );
    b.boxm(
        [-xx - 0.06, -yy - 0.06, zs],
        [xx + 0.06, yy + 0.06, zb],
        WH,
        0.02,
        None,
        None,
        "",
    );
    for z in [zs + 0.02, zb - 0.03] {
        b.boxm(
            [-xx - 0.11, -yy - 0.11, z],
            [xx + 0.11, yy + 0.11, z + 0.05],
            GD,
            0.012,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [-xx + 0.2, -yy + 0.2, zb],
        [xx - 0.2, yy - 0.2, h - 0.06],
        "interior_dark",
        0.0,
        None,
        None,
        "",
    );
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            b.boxm(
                [sx * (xx - 0.07) - 0.08, sy * (yy - 0.07) - 0.08, zb],
                [sx * (xx - 0.07) + 0.08, sy * (yy - 0.07) + 0.08, h - 0.01],
                GA,
                0.015,
                None,
                None,
                "",
            );
        }
    }
    for s in "xXyY".chars() {
        let (f, lu, lv) = kit_roof::bf([-xx, -yy, zb], [xx, yy, h - 0.02], s);
        let n = (py_round(lu / 1.28) as i32).max(2) as usize;
        let us = linspace_f64(0.12, lu - 0.12, n + 1);
        if intake.contains(s.to_ascii_lowercase()) {
            b.boxm(
                [0.1, lv - 0.42, -0.12],
                [lu - 0.1, lv, -0.004],
                WH,
                0.01,
                Some(f),
                None,
                "",
            );
            for pair in us.windows(2) {
                let (a, c) = (pair[0], pair[1]);
                for (v0, v1) in [(0.05f32, lv * 0.46), (lv * 0.46, lv - 0.44)] {
                    let mut o = kit_roof::LouvreOpt::new(if s == 'x' || s == 'X' {
                        GD
                    } else {
                        "metal_louvre_dark"
                    });
                    o.depth = 0.17;
                    o.th = 0.012;
                    o.ang = 40.0;
                    o.back_d = 0.19;
                    kit_roof::louvre(
                        &mut b,
                        (
                            f.mul(Mat4::t(a + 0.04, v0 + 0.03, -0.02)),
                            c - a - 0.08,
                            v1 - v0 - 0.06,
                        ),
                        (((v1 - v0) / 0.155) as i32).max(5) as usize,
                        &o,
                    );
                }
                b.boxm(
                    [a, lv * 0.46 - 0.035, -0.1],
                    [c, lv * 0.46 + 0.035, 0.02],
                    GA,
                    0.006,
                    Some(f),
                    None,
                    "",
                );
            }
            for &u in &us {
                b.boxm(
                    [u - 0.04, 0.0, -0.12],
                    [u + 0.04, lv, 0.03],
                    GA,
                    0.008,
                    Some(f),
                    None,
                    "",
                );
            }
        } else {
            let mut po = kit_roof::PanelOpt::default();
            po.th = 0.035;
            po.drop = 0.14;
            po.mat2 = Some(GD.to_string());
            kit_roof::panels(
                &mut b,
                (f.mul(Mat4::t(0.12, 0.0, -0.05)), lu - 0.24, lv),
                n,
                3,
                WH,
                &po,
            );
            for pair in us.windows(2) {
                let (a, c) = (pair[0], pair[1]);
                for kk in [1.0f32, 2.0, 3.0] {
                    let x = a + (c - a) * kk / 4.0;
                    b.boxm(
                        [x - 0.02, 0.12, -0.012],
                        [x + 0.02, lv - 0.1, 0.022],
                        WH,
                        0.008,
                        Some(f),
                        None,
                        "",
                    );
                }
            }
            for &u in &us[1..us.len() - 1] {
                b.boxm(
                    [u - 0.045, 0.0, -0.03],
                    [u + 0.045, lv, 0.035],
                    GA,
                    0.01,
                    Some(f),
                    None,
                    "",
                );
            }
            kit_roof::door(
                &mut b,
                f,
                us[0] + 0.2,
                0.15,
                0.75,
                1.6,
                GD,
                true,
                true,
                Some(GA),
            );
            kit_roof::placard(
                &mut b,
                f.mul(Mat4::t(0.0, 0.0, 0.02)),
                us[us.len() - 2] + 0.3,
                lv * 0.6,
                0.34,
                0.22,
                "plastic_white",
            );
            kit_roof::placard(
                &mut b,
                f.mul(Mat4::t(0.0, 0.0, 0.02)),
                us[us.len() - 2] + 0.32,
                lv * 0.6 - 0.28,
                0.2,
                0.2,
                "paint_yellow",
            );
        }
    }
    let mut po2 = kit_roof::PanelOpt::default();
    po2.gap = 0.014;
    po2.th = 0.035;
    po2.drop = 0.16;
    po2.mat2 = Some(GA.to_string());
    let n_px = (py_round(w / 1.35) as i32).max(3) as usize;
    let n_py = (py_round(d / 1.35) as i32).max(2) as usize;
    let (f_pan, lu_p, lv_p) = kit_roof::bf(
        [-xx - 0.04, -yy - 0.04, 0.0],
        [xx + 0.04, yy + 0.04, h - 0.02],
        'Z',
    );
    kit_roof::panels(&mut b, (f_pan, lu_p, lv_p), n_px, n_py, WH, &po2);
    for s in "xXyY".chars() {
        let (f, lu, lv) = kit_roof::bf(
            [-xx - 0.06, -yy - 0.06, h - 0.14],
            [xx + 0.06, yy + 0.06, h + 0.045],
            s,
        );
        b.boxm(
            [0.0, 0.0, -0.006],
            [lu, lv, 0.012],
            GA,
            0.004,
            Some(f),
            None,
            "",
        );
    }
    let zd = h + 0.016;
    let (fx, fy) = fan;
    let free = (-xx + 0.3, fx - fr - 0.35);
    if free.1 - free.0 > 1.0 {
        let n = (py_round((free.1 - free.0) / 1.5) as i32).max(1) as usize;
        let q = linspace_f64(free.0, free.1, n + 1);
        for pair in q.windows(2) {
            let (a, c) = (pair[0], pair[1]);
            for (e0, e1) in [(-yy + 0.3, -0.12f32), (0.12, yy - 0.3)] {
                b.boxm(
                    [a + 0.06, e0, zd],
                    [c - 0.06, e1, zd + 0.17],
                    WH,
                    0.015,
                    None,
                    None,
                    "",
                );
                let t = b.rng.uniform(0.0, 0.03);
                let mat_lid = if b.rng.random() < 0.7 { WH } else { GA };
                b.boxm(
                    [a + 0.03, e0 - 0.03 + t, zd + 0.17],
                    [c - 0.03, e1 + 0.03 + t, zd + 0.2],
                    mat_lid,
                    0.008,
                    None,
                    None,
                    "",
                );
                kit_roof::handle(
                    &mut b,
                    Mat4::t(0.0, 0.0, zd + 0.2),
                    (a + c) / 2.0,
                    (e0 + e1) / 2.0,
                    0.2,
                    "metal_dark",
                    false,
                );
            }
        }
    }
    kit_roof::torus(
        &mut b,
        [fx, fy, zd + sh * 0.42],
        fr + 0.075,
        0.03,
        GA,
        48,
        6,
        None,
    );
    kit_roof::torus(
        &mut b,
        [fx, fy, zd + sh * 0.78],
        fr + 0.07,
        0.022,
        GA,
        48,
        6,
        None,
    );
    for k in 0..8 {
        let a = k as f32 * 45.0 + 22.0;
        b.beam(
            add(p_at(a, fr + 0.62, zd), [fx, fy, 0.0]),
            add(p_at(a, fr + 0.08, zd + sh * 0.42), [fx, fy, 0.0]),
            0.05,
            0.05,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let rpts: Vec<V3> = match rail_mode {
        "yX" => vec![
            [-xx + 0.05, -yy + 0.04, h],
            [xx - 0.04, -yy + 0.04, h],
            [xx - 0.04, yy - 0.05, h],
        ],
        "all" => vec![
            [-xx + 0.04, yy - 0.05, h],
            [-xx + 0.04, -yy + 0.04, h],
            [xx - 0.04, -yy + 0.04, h],
            [xx - 0.04, yy - 0.05, h],
        ],
        "X" => vec![[xx - 0.04, -yy + 0.05, h], [xx - 0.04, yy - 0.05, h]],
        other => panic!("ctower: rail {other:?} desconhecido"),
    };
    let mut ro = kit_roof::RailOpt::new(GA);
    ro.h = 0.95;
    ro.r = 0.02;
    ro.dp = 1.25;
    kit_roof::rail(&mut b, &rpts, &ro);
    if let Some((xl, xr, za, ay)) = arch {
        let pr = 0.145f32;
        let xo = xx + 0.72;
        kit_roof::pipe(
            &mut b,
            &[
                [xl, ay, 0.12],
                [xl, ay, za],
                [xr, ay, za],
                [xr, ay, h + 0.62],
                [xo, ay, h + 0.62],
                [xo, ay, 0.12],
            ],
            pr,
            GA,
            18,
            2.1,
            Some(0.42),
            false,
        );
        for (p, n) in [
            ([xl, ay, 0.5], [0.0, 0.0, 1.0]),
            ([xl, ay, h * 0.55], [0.0, 0.0, 1.0]),
            ([(xl + xr) / 2.0, ay, za], [1.0, 0.0, 0.0]),
            ([xo, ay, h * 0.5], [0.0, 0.0, 1.0]),
            ([xo - 0.3, ay, h + 0.62], [1.0, 0.0, 0.0]),
        ] {
            kit_roof::flange(&mut b, p, n, pr, GA, 0.028, 18, 8);
        }
        kit_roof::valve(
            &mut b,
            [xo, ay, h * 0.72],
            [0.0, 0.0, 1.0],
            pr,
            DK,
            RU,
            [1.0, 0.0, 0.0],
        );
        kit_roof::valve(
            &mut b,
            [xl, ay, 1.6],
            [0.0, 0.0, 1.0],
            pr,
            DK,
            "paint_blue",
            [-1.0, 0.0, 0.0],
        );
        let tx = xl + 1.75;
        kit_roof::pipe(
            &mut b,
            &[[tx, ay, za - 0.05], [tx, ay, h + 0.55], [tx, ay, h + 0.2]],
            0.115,
            GA,
            14,
            2.6,
            None,
            false,
        );
        kit_roof::valve(
            &mut b,
            [tx, ay, za - 1.2],
            [0.0, 0.0, 1.0],
            0.115,
            DK,
            RU,
            [0.0, -1.0, 0.0],
        );
        kit_roof::flange(
            &mut b,
            [tx, ay, h + 0.27],
            [0.0, 0.0, 1.0],
            0.115,
            GA,
            0.03,
            18,
            8,
        );
        for px in [xl, xo] {
            b.boxm(
                [px - 0.3, ay - 0.3, 0.0],
                [px + 0.3, ay + 0.3, 0.14],
                "concrete_dirty",
                0.02,
                None,
                None,
                "",
            );
            b.beam(
                [px, ay, h * 0.33],
                [xx.copysign(px), ay, h * 0.33],
                0.07,
                0.07,
                GD,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
            b.beam(
                [px, ay, h * 0.85],
                [xx.copysign(px), ay, h * 0.85],
                0.07,
                0.07,
                GD,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        for px in [xl + 0.9, xr - 0.9] {
            let z_bot = if px > -xx { h } else { 0.0 };
            b.cyl(
                [px, ay + 0.02, z_bot],
                [px, ay + 0.02, za - 0.12],
                0.03,
                GD,
                8,
                None,
                true,
                None,
                true,
            );
        }
        for (q, e) in [(0.035f32, 0.26f32), (0.022, 0.34)] {
            b.tube(
                &[
                    [xl - 0.05, ay + e, 0.1],
                    [xl - 0.05, ay + e, za - 0.2],
                    [xr - 0.4, ay + e, za - 0.2],
                    [xr - 0.4, ay + e, h + 0.3],
                ],
                q,
                if q > 0.03 { GD } else { DK },
                8,
                Some(0.2),
                true,
                None,
            );
        }
    }
    b.boxm(
        [xx + 0.05, -yy * 0.2 - 0.3, h * 0.3],
        [xx + 0.3, -yy * 0.2 + 0.3, h * 0.3 + 0.95],
        "metal_grey",
        0.015,
        None,
        None,
        "",
    );
    b.tube(
        &[
            [xx + 0.16, -yy * 0.2, h * 0.3],
            [xx + 0.16, -yy * 0.2, 0.08],
            [xx + 1.2, -yy * 0.2, 0.08],
        ],
        0.025,
        DK,
        6,
        None,
        true,
        None,
    );
    for (k, (yq, q)) in [(yy * 0.75, 0.07f32), (yy * 0.5, 0.05)]
        .into_iter()
        .enumerate()
    {
        kit_roof::pipe(
            &mut b,
            &[
                [-xx - 0.02, yq, zs + 0.25],
                [-xx - 0.34, yq, zs + 0.25],
                [-xx - 0.34, yq, 0.02],
            ],
            q,
            if k == 0 { GD } else { DK },
            10,
            2.6,
            None,
            false,
        );
        kit_roof::valve(
            &mut b,
            [-xx - 0.34, yq, 0.28],
            [0.0, 0.0, 1.0],
            q * 0.8,
            DK,
            "paint_red",
            [-1.0, 0.0, 0.0],
        );
    }
    if with_ladder {
        let mut lo = kit_roof::LadderOpt::new(GA);
        lo.cage = true;
        lo.cage_z = 2.2;
        lo.standoff = 0.2;
        lo.ext = 1.0;
        kit_roof::ladder_fixed(
            &mut b,
            [-xx - 0.24, -yy * 0.45, 0.0],
            [-xx - 0.24, -yy * 0.45, h + 0.05],
            [-1.0, 0.0, 0.0],
            &lo,
        );
    }
    b.obj(&format!("r2rf_ct_{}", name), coll, Some(Mat4::t(x, y, z0)));
    kit_roof::put(
        coll,
        "fan",
        Mat4::t(x + fx, y + fy, z0 + zd),
        seed,
        &json!({
            "r": fr,
            "sh": sh,
            "guard": true,
            "blades": 8,
            "blade_mat": "metal_grey",
            "shroud_mat": "metal_galv_dirty"
        }),
    );
}

// ---------------------------------------------------------------- R2
/// Tanque de aço na plataforma da fossa, tubulações e o que está preso ao frame.
pub fn zone_tank(d: &mut Dress) {
    let Dress { coll, bags } = d;
    put_prop(
        coll,
        "tank_steel",
        36.35,
        -76.85,
        88.2,
        0.0,
        1,
        json!({
            "r": 2.6,
            "h": 5.4,
            "leg": 0.62,
            "ladder_side": 287,
            "cage": false,
            "courses": 6,
            "body_mat": "metal_galv_dirty",
            "roof_mat": "metal_galv_dirty",
            "steel_mat": RU
        }),
    );
    let b = mb(bags, "frame");
    kit_roof::pipe(
        b,
        &[
            [34.3, -74.6, 88.5],
            [34.3, -74.0, 88.5],
            [34.3, -74.0, 80.4],
            [34.3, -71.2, 80.4],
        ],
        0.11,
        GD,
        12,
        2.6,
        None,
        false,
    );
    kit_roof::pipe(
        b,
        &[
            [38.7, -74.5, 88.4],
            [38.7, -73.85, 88.4],
            [38.7, -73.85, 87.35],
            [38.7, -70.9, 87.35],
            [38.7, -70.9, 85.0],
        ],
        0.07,
        RD,
        10,
        2.6,
        None,
        false,
    );
    kit_roof::valve(
        b,
        [34.3, -74.0, 85.2],
        [0.0, 0.0, 1.0],
        0.11,
        DK,
        "paint_red",
        [0.0, -1.0, 0.0],
    );
    // plank walk and rail round the tank foot, catwalk plates on the truss top flange
    for k in 0..6 {
        let y = -80.97 + 0.105 * k as f32;
        b.boxm(
            [33.35, y, 88.24],
            [39.8, y + 0.012, 88.275],
            RD,
            0.0,
            None,
            None,
            "",
        );
    }
    for x in arange(33.4, 39.8, 0.14) {
        b.boxm(
            [x, -80.97, 88.255],
            [x + 0.012, -80.43, 88.27],
            RD,
            0.0,
            None,
            None,
            "",
        );
    }
    cone_patches(b, 36.35, -76.85, 94.325, 2.64, 1.46);
    let mut ro = kit_roof::RailOpt::new(RD);
    ro.h = 1.05;
    ro.r = 0.022;
    ro.dp = 1.35;
    kit_roof::rail(
        b,
        &[
            [33.2, -80.4, 88.27],
            [33.2, -81.0, 88.27],
            [39.9, -81.0, 88.27],
            [39.9, -80.4, 88.27],
        ],
        &ro,
    );
    for x in [33.5f32, 35.4, 37.3, 39.6] {
        b.beam(
            [x, -81.05, 88.17],
            [x, -79.7, 88.17],
            0.08,
            0.14,
            RD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for k in 0..3 {
        let wdt = 3.25 + r_(b, 0.15);
        let xx = 45.9 + r_(b, 0.12);
        let yy = -76.4 + k as f32 * 0.25;
        let zz = 87.02 + if k == 2 { 0.05 } else { 0.0 };
        let ang = b.rng.normal(1.6);
        let m = Mat4::t(xx, yy, zz).mul(Mat4::r(ang, 0));
        b.boxm(
            [0.0, 0.0, 0.0],
            [wdt, 0.225, 0.045],
            "r1r_deck",
            0.006,
            Some(m),
            None,
            "",
        );
    }
    // conduits, sagging cables and a chain hoist
    for (y, q, m) in [
        (-74.25f32, 0.05f32, GD),
        (-74.12, 0.035, RD),
        (-84.75, 0.05, GD),
    ] {
        kit_roof::pipe(
            b,
            &[[27.0, y, 87.08], [52.0, y, 87.08]],
            q,
            m,
            8,
            3.1,
            None,
            false,
        );
        for x in arange(27.6, 52.0, 2.7) {
            b.boxm(
                [x - 0.03, y - q - 0.02, 87.0],
                [x + 0.03, y + q + 0.02, 87.03 + q],
                DK,
                0.0,
                None,
                None,
                "",
            );
        }
    }
    for (x0, x1, y0, y1, s) in [
        (28.5f32, 33.9f32, -84.0f32, -80.0f32, 0.9f32),
        (42.0, 48.6, -83.0, -75.0, 1.3),
        (33.9, 42.0, -82.6, -83.6, 1.1),
    ] {
        let pts: Vec<V3> = linspace_f64(0.0, 1.0, 12)
            .into_iter()
            .map(|t| {
                [
                    x0 + (x1 - x0) * t,
                    y0 + (y1 - y0) * t,
                    86.55 - s * 4.0 * t * (1.0 - t),
                ]
            })
            .collect();
        b.tube(&pts, 0.016, "rubber_black", 6, Some(0.02), true, None);
    }
    b.boxm(
        [44.0, -79.4, 86.2],
        [44.4, -79.1, 86.55],
        "paint_yellow",
        0.02,
        None,
        None,
        "",
    );
    for k in [0usize, 1] {
        b.cyl(
            [44.1 + 0.18 * k as f32, -79.25, 83.6 + 0.5 * k as f32],
            [44.1 + 0.18 * k as f32, -79.25, 86.3],
            0.014,
            DK,
            6,
            None,
            true,
            None,
            true,
        );
    }
    b.boxm(
        [44.02, -79.33, 83.3],
        [44.2, -79.17, 83.6],
        "paint_red",
        0.02,
        None,
        None,
        "",
    );
    for (x, y) in [(30.2f32, -84.28f32), (46.3, -84.28), (39.0, -74.3)] {
        b.boxm(
            [x - 0.17, y - 0.14, 87.0],
            [x + 0.17, y + 0.02, 87.42],
            "metal_grey",
            0.015,
            None,
            None,
            "",
        );
    }
    // chimney vents, ducts and tanks standing in the pit
    let items: [(f32, f32, &str, Value); 5] = [
        (
            31.0,
            -82.2,
            "cooling_tower",
            // `frame=None` no Python desliga o guarda-corpo; o parser do
            // kit_roof.rs traduz `false` para None (null cairia no default rail).
            json!({"w": 3.4, "d": 2.6, "h": 2.6, "frame": false, "hoops": false, "ladder": false}),
        ),
        (46.8, -76.2, "rtu", json!({"w": 2.0, "d": 4.2, "h": 1.7})),
        (39.9, -82.6, "rtu", json!({"w": 1.9, "d": 3.6})),
        (
            50.9,
            -80.4,
            "chiller_bank",
            json!({"w": 2.2, "d": 4.2, "h": 1.8, "n": [1, 2]}),
        ),
        (27.0, -79.8, "vent_mushroom", json!({"r": 0.5, "h": 1.4})),
    ];
    let rots = [0.0f32, 90.0, 90.0, 0.0, 0.0];
    for (i, (x, y, kind, kw)) in items.into_iter().enumerate() {
        put_prop(coll, kind, x, y, Z_PIT + 0.05, rots[i], 2 + i as i64, kw);
    }
}

/// Chapas rebitadas, manchas de mastique e colar que acompanham o cone do tanque.
pub fn cone_patches(b: &mut Builder, x: f32, y: f32, z: f32, r: f32, rise: f32) {
    let p = |a: f32, t: f32, o: f32| -> V3 {
        let rr = r * (1.0 - t);
        [x + rr * a.cos(), y + rr * a.sin(), z + rise * t + o]
    };
    for k in 0..11 {
        let a = b.rng.uniform(0.0, 6.28);
        let w = b.rng.uniform(0.08, 0.24);
        let u1 = b.rng.uniform(0.03, 0.52);
        let u2 = b.rng.uniform(0.03, 0.52);
        let (lo, hi) = if u1 < u2 { (u1, u2) } else { (u2, u1) };
        let (t0, t1) = (lo, hi + 0.10);
        let n = 5usize;
        let aa: Vec<f32> = linspace_f64(a - w, a + w, n);
        let o = 0.022 + 0.0025 * k as f32;
        let mt = [
            "roof_silver",
            GD,
            "stucco_white_dirty",
            "roof_membrane_grey",
            GA,
        ][k % 5];
        let ts = [t0, (t0 + t1) / 2.0, t1];
        let mut v: Vec<V3> = Vec::with_capacity(15);
        for &t in &ts {
            for &q in &aa {
                v.push(p(q, t, o));
            }
        }
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity(8);
        for j in 0..2 {
            for i in 0..(n - 1) {
                let b0 = (j * n + i) as u32;
                let n0 = n as u32;
                faces.push(vec![b0, b0 + 1, b0 + n0 + 1, b0 + n0]);
            }
        }
        b.add(v, faces, mt, None, None, true);
        for &e in &[t0, t1] {
            for i in 0..(n - 1) {
                b.beam(
                    p(aa[i], e, o + 0.004),
                    p(aa[i + 1], e, o + 0.004),
                    0.05,
                    0.012,
                    "r1r_seam",
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
    }
    for _ in 0..9 {
        let a = b.rng.uniform(0.0, 6.28);
        let t = b.rng.uniform(0.05, 0.5);
        let t2 = t + b.rng.uniform(0.15, 0.4);
        b.beam(
            p(a, t, 0.05),
            p(a + 0.06, t2, 0.05),
            0.07,
            0.012,
            "r1r_seam",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
}

#[inline]
fn r_(b: &mut Builder, s: f32) -> f32 {
    (b.rng.random() - 0.5) * 2.0 * s
}

/// Casa de máquinas de reboco: caixas brancas, pirâmide de vidro e slab dos fans.
pub fn zone_plant(d: &mut Dress) {
    let Dress { coll, bags } = d;
    let z = Z_ST + 0.03;
    {
        let b = mb(bags, "plant");
        b.boxm(
            [30.2, -69.1, z + 0.02],
            [34.1, -66.75, z + 0.30],
            DK,
            0.02,
            None,
            None,
            "",
        );
        for k in 0..14 {
            let x = 30.25 + 0.28 * k as f32;
            b.boxm(
                [x, -69.08, z + 0.30],
                [x + 0.04, -66.8, z + 0.34],
                GD,
                0.0,
                None,
                None,
                "",
            );
        }
        for k in 0..3 {
            let rots = [0.0f32, 0.8, -0.5];
            acbox(
                b,
                30.40 + 1.43 * k as f32,
                -65.55 + 0.02 * k as f32,
                z,
                1.36,
                2.3,
                1.45 + 0.03 * k as f32,
                rots[k],
                false,
            );
        }
        for k in 0..2 {
            let rots = [-0.8f32, 0.6];
            acbox(
                b,
                31.62 + 1.28 * k as f32,
                -68.25,
                z + 0.34,
                1.2,
                1.45,
                1.05,
                rots[k],
                false,
            );
        }
        put_prop(
            coll,
            "skylight_pyramid",
            35.9,
            -66.85,
            z,
            0.0,
            5,
            json!({"w": 2.9, "h": 1.75}),
        );
        kit_roof::pipe(
            b,
            &[
                [34.45, -65.2, z + 0.5],
                [34.9, -65.2, z + 0.5],
                [34.9, -64.1, z + 0.5],
                [38.1, -64.1, z + 0.5],
                [38.1, -64.1, z + 0.12],
            ],
            0.055,
            GA,
            10,
            2.6,
            None,
            false,
        );
        kit_roof::pipe(
            b,
            &[
                [33.6, -69.3, z + 0.55],
                [34.6, -69.3, z + 0.55],
                [34.6, -69.3, z + 0.1],
                [37.9, -69.0, z + 0.1],
                [37.9, -65.4, z + 0.1],
            ],
            0.035,
            "kit_insul",
            9,
            2.6,
            None,
            true,
        );
        for (x, y, kind, kw) in [
            (38.1, -66.6, "vent_mushroom", json!({"r": 0.24, "h": 0.6})),
            (29.3, -68.6, "vent_pipe", json!({"h": 0.8})),
            (37.9, -68.6, "vent_goose", json!({"r": 0.11, "h": 0.8})),
            (29.35, -67.4, "vent_pipe", json!({"h": 0.5})),
        ] {
            put_prop(coll, kind, x, y, z, 30.0, 1, kw);
        }
        // walls: conduits, lamps, split units on brackets, cable drop
        for (x, y, zz) in [(31.0f32, -69.56f32, 86.2f32), (35.2, -69.56, 86.4)] {
            put_prop(coll, "split_unit", x, y - 0.28, zz, 0.0, 3, Value::Null);
            for e in [-0.3f32, 0.3] {
                b.boxm(
                    [x + e - 0.02, y - 0.5, zz - 0.05],
                    [x + e + 0.02, y, zz],
                    GD,
                    0.0,
                    None,
                    None,
                    "",
                );
            }
            for e in [-0.3f32, 0.3] {
                b.beam(
                    [x + e, y - 0.45, zz - 0.05],
                    [x + e, y, zz - 0.45],
                    0.03,
                    0.03,
                    GD,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
            b.tube(
                &[
                    [x + 0.45, y - 0.2, zz + 0.3],
                    [x + 0.6, y - 0.03, zz + 0.3],
                    [x + 0.6, y - 0.03, 88.8],
                ],
                0.022,
                "kit_insul",
                6,
                None,
                true,
                None,
            );
        }
        for (q, (x, m)) in [(29.2f32, GD), (29.32, DK), (34.1, GD), (38.2, RD)]
            .into_iter()
            .enumerate()
        {
            let rr = 0.022 + 0.012 * (q % 2) as f32;
            b.tube(
                &[[x, -69.55, 84.8], [x, -69.55, 89.35], [x, -69.2, 89.42]],
                rr,
                m,
                8,
                None,
                true,
                None,
            );
            for zz in arange(85.4, 89.0, 1.1) {
                b.boxm(
                    [x - 0.06, -69.58, zz],
                    [x + 0.06, -69.52, zz + 0.03],
                    GD,
                    0.0,
                    None,
                    None,
                    "",
                );
            }
        }
        b.tube(
            &[
                [28.44, -68.6, 84.8],
                [28.44, -68.6, 88.1],
                [28.44, -64.2, 88.1],
                [28.44, -64.2, 89.4],
            ],
            0.03,
            GD,
            8,
            None,
            true,
            None,
        );
        b.boxm(
            [28.3, -65.6, 86.0],
            [28.48, -65.0, 86.9],
            "metal_grey",
            0.015,
            None,
            None,
            "",
        );
        b.tube(
            &[[28.4, -65.3, 86.9], [28.4, -65.3, 88.1]],
            0.02,
            DK,
            6,
            None,
            true,
            None,
        );
        let mut lo = kit_roof::LadderOpt::new(GD);
        lo.standoff = 0.22;
        lo.ext = 0.9;
        kit_roof::ladder_fixed(
            b,
            [28.26, -63.9, Z_RIM + 0.1],
            [28.26, -63.9, 89.35],
            [-1.0, 0.0, 0.0],
            &lo,
        );
    }
    // the fan slab
    let zs = Z_SLAB + 0.035;
    {
        let s = mb(bags, "slab");
        for (i, x) in [43.4f32, 48.5].into_iter().enumerate() {
            put_prop(
                coll,
                "fan",
                x,
                -67.4,
                zs - 0.01,
                12.0 * i as f32,
                2 + i as i64,
                json!({"r": 1.56, "sh": 0.86, "blades": 10}),
            );
            s.ring([x, -67.4, zs - 0.02], 2.02, 1.66, 0.05, GD, 48, None, None);
            for k in 0..16 {
                let a = k as f32 * 22.5 + 8.0;
                let pos = add(p_at(a, 1.72, zs), [x, -67.4, 0.0]);
                s.boxm(
                    [-0.03, -0.012, 0.0],
                    [0.03, 0.012, 0.45],
                    GA,
                    0.0,
                    Some(Mat4::tv(pos).mul(Mat4::r(a + 90.0, 2))),
                    None,
                    "",
                );
            }
        }
        let pipe_pts = |x: f32, y0: f32, y1: f32| -> Vec<V3> {
            vec![
                [x, y0, zs],
                [x, y0, zs + 1.55],
                [x, y1, zs + 1.55],
                [x, y1, zs + 0.3],
            ]
        };
        for (x, q) in [(42.2f32, 0.09f32), (46.0, 0.11), (49.4, 0.09)] {
            kit_roof::pipe(s, &pipe_pts(x, -65.1, -64.55), q, GA, 12, 2.6, None, false);
            kit_roof::flange(
                s,
                [x, -65.1, zs + 0.12],
                [0.0, 0.0, 1.0],
                q,
                GA,
                0.03,
                18,
                8,
            );
            kit_roof::valve(
                s,
                [x, -65.1, zs + 0.85],
                [0.0, 0.0, 1.0],
                q,
                DK,
                "paint_red",
                [0.0, -1.0, 0.0],
            );
        }
        kit_roof::pipe(
            s,
            &[[41.2, -64.75, zs + 0.16], [50.2, -64.75, zs + 0.16]],
            0.08,
            GD,
            12,
            1.9,
            None,
            false,
        );
        for x in [41.8f32, 44.4, 47.2, 49.9] {
            saddle(s, [x, -64.75, zs + 0.16], 90.0, 0.5, zs, 0.08);
        }
        for x in [43.4f32, 48.5] {
            s.tube(
                &[[x + 0.3, -65.0, zs + 0.05], [x + 0.3, -65.65, zs + 0.05]],
                0.03,
                "rubber_black",
                8,
                None,
                true,
                None,
            );
            s.boxm(
                [x + 2.0, -69.1, zs],
                [x + 2.35, -68.8, zs + 0.55],
                "metal_grey",
                0.015,
                None,
                None,
                "",
            );
            s.tube(
                &[[x + 2.17, -68.95, zs + 0.02], [x + 1.4, -68.6, zs + 0.03]],
                0.02,
                DK,
                6,
                None,
                true,
                None,
            );
        }
        for (x, y, w, d) in [
            (45.95f32, -69.9f32, 0.9f32, 0.7f32),
            (41.35, -70.2, 0.6, 0.6),
        ] {
            s.boxm(
                [x - w / 2.0, y - d / 2.0, zs - 0.01],
                [x + w / 2.0, y + d / 2.0, zs + 0.12],
                GD,
                0.012,
                None,
                None,
                "",
            );
            s.boxm(
                [x - w / 2.0 - 0.03, y - d / 2.0 - 0.03, zs + 0.12],
                [x + w / 2.0 + 0.03, y + d / 2.0 + 0.03, zs + 0.15],
                WH,
                0.01,
                None,
                None,
                "",
            );
            kit_roof::handle(
                s,
                Mat4::t(0.0, 0.0, zs + 0.15),
                x,
                y,
                0.2,
                "metal_dark",
                false,
            );
        }
        let mut ro = kit_roof::RailOpt::new(GD);
        ro.h = 1.0;
        ro.r = 0.02;
        ro.dp = 1.5;
        kit_roof::rail(
            s,
            &[[50.4, -71.0, zs - 0.02], [50.4, -64.35, zs - 0.02]],
            &ro,
        );
        for x in [41.5f32, 44.2, 47.0, 49.7] {
            s.boxm(
                [x - 0.2, -71.36, 86.3],
                [x + 0.2, -71.22, 86.62],
                "metal_grey",
                0.015,
                None,
                None,
                "",
            );
            s.tube(
                &[[x, -71.3, 86.3], [x, -71.3, 85.25]],
                0.02,
                DK,
                6,
                None,
                true,
                None,
            );
        }
        kit_roof::pipe(
            s,
            &[
                [40.9, -71.55, 85.4],
                [50.4, -71.55, 85.4],
                [50.4, -71.55, 84.4],
            ],
            0.07,
            GD,
            10,
            2.2,
            None,
            false,
        );
    }
    // rim strip and junk decks west of the plant room
    {
        let j = mb(bags, "rim");
        let zr = Z_RIM + 0.1;
        for (x, y, w, d, h) in [
            (25.6f32, -62.4f32, 0.9f32, 0.6f32, 1.5f32),
            (27.4, -62.3, 1.2, 0.7, 0.9),
        ] {
            j.boxm(
                [x - w / 2.0, y - d / 2.0, zr],
                [x + w / 2.0, y + d / 2.0, zr + h],
                "metal_grey",
                0.03,
                None,
                None,
                "",
            );
            j.boxm(
                [x - w / 2.0 - 0.03, y - d / 2.0 - 0.03, zr + h],
                [x + w / 2.0 + 0.03, y + d / 2.0 + 0.03, zr + h + 0.04],
                GD,
                0.01,
                None,
                None,
                "",
            );
        }
        put_prop(coll, "condenser", 27.3, -65.4, 86.3, 8.0, 1, Value::Null);
        put_prop(
            coll,
            "plank_pile",
            26.6,
            -68.9,
            86.33,
            4.0,
            1,
            json!({"l": 2.4}),
        );
        put_prop(coll, "bucket_junk", 26.2, -65.5, 86.22, 0.0, 1, Value::Null);
        put_prop(coll, "gas_bottle", 25.5, -69.3, 86.33, 0.0, 1, Value::Null);
    }
}

/// Nível leste do MID: banco de seis ventiladores na fossa, tubulações e clutter.
pub fn zone_mid(d: &mut Dress) {
    let Dress { coll, bags } = d;
    let z = Z_MID + 0.012;
    put_prop(
        coll,
        "chiller_bank",
        61.05,
        -67.95,
        z,
        0.0,
        6,
        json!({"w": 8.5, "d": 6.15, "h": 4.15, "n": [3, 2], "guard": false, "blades": 9}),
    );
    {
        let b = mb(bags, "mid");
        let qs = [0.11f32, 0.085, 0.06];
        let mats = [GA, "kit_insul", RD];
        for (k, &q) in qs.iter().enumerate() {
            let e = 0.3 * k as f32;
            kit_roof::pipe(
                b,
                &[
                    [64.9 + e, -71.2, z + 1.0],
                    [64.9 + e, -72.6 - e, z + 1.0],
                    [64.9 + e, -72.6 - e, z + 0.3 + q],
                    [64.9 + e, -83.6, z + 0.3 + q],
                ],
                q,
                mats[k],
                12,
                2.6,
                None,
                k == 1,
            );
        }
        kit_roof::pipe(
            b,
            &[
                [58.4, -71.1, z + 2.6],
                [58.4, -72.1, z + 2.6],
                [58.4, -72.1, 74.9],
                [56.2, -72.1, 74.9],
                [56.2, -84.2, 74.9],
            ],
            0.10,
            GA,
            12,
            2.6,
            None,
            false,
        );
        kit_roof::valve(
            b,
            [57.3, -72.1, 74.9],
            [1.0, 0.0, 0.0],
            0.10,
            DK,
            "paint_red",
            [0.0, 0.0, 1.0],
        );
        for y in [-74.5f32, -78.0, -82.0] {
            b.boxm(
                [55.95, y - 0.06, 74.49],
                [56.45, y + 0.06, 74.8],
                "kit_board",
                0.0,
                None,
                None,
                "",
            );
            b.boxm(
                [64.6, y - 0.06, z],
                [66.0, y + 0.06, z + 0.3],
                GD,
                0.0,
                None,
                None,
                "",
            );
        }
        put_prop(
            coll,
            "rtu",
            61.2,
            -76.8,
            z,
            90.0,
            1,
            json!({"w": 2.1, "d": 4.4}),
        );
        put_prop(
            coll,
            "rtu",
            61.2,
            -80.6,
            z,
            90.0,
            2,
            json!({"w": 2.1, "d": 4.4}),
        );
        put_prop(coll, "vent_mushroom", 59.0, -74.0, z, 0.0, 1, Value::Null);
        put_prop(coll, "exhaust_hood", 64.2, -74.3, z, 180.0, 1, Value::Null);
        for (k, (x, y)) in [(55.3f32, -63.4f32), (56.6, -63.5), (55.3, -65.0)]
            .into_iter()
            .enumerate()
        {
            put_prop(
                coll,
                "condenser",
                x,
                y,
                Z_WEST,
                4.0 * k as f32,
                (k % 2) as i64,
                Value::Null,
            );
        }
        put_prop(coll, "elec_box", 55.0, -67.6, Z_WEST, 90.0, 1, Value::Null);
        put_prop(coll, "hatch", 56.2, -69.6, Z_WEST, 0.0, 1, Value::Null);
        put_prop(
            coll,
            "vent_goose",
            54.9,
            -80.5,
            Z_WEST,
            60.0,
            1,
            Value::Null,
        );
        put_prop(coll, "vent_pipe", 56.9, -75.9, Z_WEST, 0.0, 1, Value::Null);
        put_prop(coll, "pallet", 55.2, -77.2, Z_WEST, 14.0, 0, Value::Null);
        put_prop(
            coll,
            "crates",
            55.2,
            -77.2,
            Z_WEST + 0.15,
            14.0,
            1,
            Value::Null,
        );
        kit_roof::cable_run(
            coll,
            &[
                [55.0, -67.0, Z_WEST + 0.01],
                [55.9, -65.8, Z_WEST + 0.01],
                [57.2, -62.0, Z_WEST + 0.01],
                [59.0, -60.2, Z_WEST + 0.01],
            ],
            0.016,
            4,
            301,
            false,
            0.25,
        );
        let mut ro = kit_roof::RailOpt::new(GD);
        ro.h = 1.05;
        ro.r = 0.022;
        ro.dp = 1.6;
        kit_roof::rail(b, &[[57.65, -84.0, 74.49], [57.65, -73.0, 74.49]], &ro);
    }
    debris_with_seed(
        coll,
        &[[54.3, -84.0], [57.5, -84.0], [57.5, -60.2], [54.3, -60.2]],
        74.5,
        0.7,
        "r2mw",
        0.02,
        &[],
    );
    debris_with_seed(
        coll,
        &[[58.0, -84.0], [66.6, -84.0], [66.6, -72.5], [58.0, -72.5]],
        z + 0.02,
        0.6,
        "r2mm",
        0.02,
        &[],
    );
}

/// Três torres no telhado de cascalho, uma de três células no fundo e as chaminés.
pub fn zone_towers(d: &mut Dress) {
    let Dress { coll, bags } = d;
    let (h, zg) = (6.45f32, Z_GRAV + 0.02);
    ctower(
        coll,
        "A",
        35.7,
        -20.15,
        zg,
        8.5,
        3.95,
        h,
        (0.5, -0.02),
        1.72,
        1.5,
        Some((-5.2, 2.65, 9.15, -0.05)),
        "y",
        11,
        true,
        "yX",
    );
    ctower(
        coll,
        "B",
        39.75,
        -27.3,
        zg,
        8.0,
        4.1,
        h,
        (1.3, -0.05),
        1.72,
        1.5,
        Some((-4.9, 3.1, 9.15, 0.3)),
        "y",
        12,
        true,
        "yX",
    );
    ctower(
        coll,
        "C",
        39.65,
        -33.95,
        zg,
        8.2,
        4.0,
        h,
        (1.45, 0.1),
        1.72,
        1.5,
        Some((-4.8, 3.3, 9.15, 0.3)),
        "y",
        13,
        true,
        "yX",
    );
    for (k, y) in [-24.5f32, -28.6, -32.7].into_iter().enumerate() {
        ctower(
            coll,
            &format!("D{}", k),
            52.4,
            y,
            Z_REAR + 0.02,
            7.3,
            4.02,
            5.7,
            (0.95, 0.05),
            1.66,
            1.5,
            Some((-5.1, 3.0, 8.1, -0.1)),
            if k == 2 { "yx" } else { "x" },
            14 + (k % 2) as i64,
            k == 1,
            if k < 2 { "X" } else { "yX" },
        );
    }
    let b = mb(bags, "towers");
    pipe_rack(
        b,
        &[[45.15, -18.6, 0.0], [45.15, -59.5, 0.0]],
        &[0.17, 0.13, 0.06],
        &[GA, "kit_insul", RD],
        Z_GRAV,
        0.13,
        2.2,
    );
    for (y, x) in [(-20.2f32, 40.7f32), (-27.0, 44.45), (-33.65, 44.5)] {
        if 45.0 - x > 0.4 {
            kit_roof::pipe(
                b,
                &[[x, y, Z_GRAV + 0.33], [45.0, y, Z_GRAV + 0.33]],
                0.12,
                GA,
                12,
                2.6,
                None,
                false,
            );
        }
    }
    // roof pipes with upturned bright ends left of the three-cell tower
    for (k, (x, ya, yb)) in [
        (47.9f32, -21.5f32, -27.2f32),
        (48.2, -29.6, -35.9),
        (47.55, -23.0, -34.0),
    ]
    .into_iter()
    .enumerate()
    {
        let q = [0.11f32, 0.11, 0.075][k];
        let zz = Z_REAR + 0.14 + q;
        let mt = [DK, GD, RD][k];
        kit_roof::pipe(
            b,
            &[
                [x, ya, zz + 0.75],
                [x, ya, zz],
                [x, yb, zz],
                [x, yb, zz + 0.75],
            ],
            q,
            mt,
            12,
            2.6,
            None,
            false,
        );
        for y in arange(yb + 0.7, ya - 0.4, 1.7) {
            saddle(b, [x, y, zz], 0.0, 0.6, Z_REAR, q);
        }
        for y in [ya, yb] {
            kit_roof::flange(b, [x, y, zz + 0.74], [0.0, 0.0, 1.0], q, GA, 0.03, 18, 8);
        }
    }
    // three open flues behind it, on one steel curb, with a breeching duct
    for (k, x) in [54.95f32, 56.75, 58.6].into_iter().enumerate() {
        flue(b, x, -19.55, Z_REAR, 64.75 - 0.12 * k as f32, 0.74);
    }
    for z in [61.3f32, 63.6] {
        b.beam(
            [53.9, -20.42, z],
            [59.6, -20.42, z],
            0.09,
            0.12,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [53.9, -18.68, z],
            [59.6, -18.68, z],
            0.09,
            0.12,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for x in [53.95f32, 59.55] {
        for y in [-20.42f32, -18.68] {
            b.beam(
                [x, y, Z_REAR],
                [x, y, 63.7],
                0.12,
                0.12,
                GD,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        b.angle(
            [x, -20.42, 61.3],
            [x, -18.68, 63.6],
            0.07,
            GD,
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    kit_roof::ladder(
        coll,
        [53.75, -19.5, Z_REAR],
        [53.75, -19.5, 64.0],
        false,
        [-1.0, 0.0, 0.0],
        302,
        GD,
        0.9,
    );
    put_prop(
        coll,
        "chiller_bank",
        32.5,
        -33.5,
        zg,
        0.0,
        8,
        json!({"w": 1.9, "d": 1.0, "h": 1.25, "n": [2, 1], "blades": 7}),
    );
    put_prop(coll, "elec_box", 31.0, -24.2, zg, 270.0, 2, Value::Null);
    put_prop(
        coll,
        "elec_box",
        31.0,
        -25.1,
        zg,
        270.0,
        3,
        json!({"w": 0.5, "h": 0.9}),
    );
    put_prop(coll, "vent_mushroom", 32.4, -25.6, zg, 0.0, 2, Value::Null);
    put_prop(
        coll,
        "vent_goose",
        33.6,
        -30.5,
        zg,
        200.0,
        2,
        json!({"r": 0.2, "h": 1.2}),
    );
    put_prop(coll, "pallet", 31.9, -29.2, zg, 20.0, 0, json!({"n": 2}));
    put_prop(
        coll,
        "tarp",
        31.6,
        -36.4,
        zg,
        8.0,
        1,
        json!({"w": 1.6, "d": 2.2, "h": 0.8, "mat": "kit_tarp_grey"}),
    );
    kit_roof::cable_run(
        coll,
        &[
            [31.5, -24.6, zg + 0.01],
            [33.2, -24.4, zg + 0.01],
            [34.6, -25.6, zg + 0.01],
        ],
        0.016,
        6,
        303,
        false,
        0.25,
    );
    kit_roof::cable_run(
        coll,
        &[[31.2, -25.6, zg + 0.01], [31.6, -32.8, zg + 0.01]],
        0.016,
        4,
        304,
        false,
        0.25,
    );
    debris_with_seed(
        coll,
        &[[30.2, -42.0], [45.6, -42.0], [45.6, -17.6], [30.2, -17.6]],
        zg + 0.005,
        1.0,
        "r2g",
        0.01,
        &[[31.2, -22.4, 40.2, -17.9], [35.5, -36.2, 44.0, -25.0]],
    );
    drift(
        coll,
        "gravel",
        &[
            (31.2, -23.2, zg, 90, 0.5, 0.5),
            (33.0, -27.4, zg, 120, 0.9, 0.9),
            (30.9, -30.5, zg, 80, 0.3, 1.6),
            (34.2, -37.6, zg, 90, 1.8, 0.6),
            (44.6, -24.2, zg, 50, 0.3, 0.7),
            (42.6, -19.4, zg, 90, 1.0, 0.7),
        ],
        0.16,
    );
    tufts(
        coll,
        "gravel",
        &[
            ((30.4, -17.7), (45.4, -17.7), zg, 60, 0.12),
            ((30.3, -18.0), (30.3, -40.0), zg, 60, 0.12),
            ((45.8, -18.0), (45.8, -40.0), zg, 40, 0.08),
        ],
    );
}

/// Ilhas irregulares onde o banho prateado virou feltro ou foi reaplicado.
pub fn worn_coat(
    b: &mut Builder,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    z: f32,
    n: usize,
    avoid: &[[f32; 4]],
    big: f32,
) {
    let mut k = 0usize;
    for _ in 0..n * 6 {
        if k >= n {
            break;
        }
        let s = big * (0.25 + 0.75 * b.rng.random().powf(1.6));
        let x = b.rng.uniform(x0 + s * 0.5, x1 - s * 0.5);
        let y = b.rng.uniform(y0 + s * 0.5, y1 - s * 0.5);
        if avoid.iter().any(|a| {
            a[0] - s * 0.4 < x && x < a[2] + s * 0.4 && a[1] - s * 0.4 < y && y < a[3] + s * 0.4
        }) {
            continue;
        }
        let m = 26usize;
        let r2 = b.rng.random() * 6.0;
        let r3 = b.rng.random() * 6.0;
        let r5 = b.rng.random() * 6.0;
        let mut noise = Vec::with_capacity(m);
        for _ in 0..m {
            noise.push(b.rng.uniform(-0.05, 0.05));
        }
        let st = b.rng.uniform(0.5, 1.0);
        let h = z + 0.004 + 0.0011 * (k % 14) as f32;
        let mut verts: Vec<V3> = Vec::with_capacity(m);
        for j in 0..m {
            let a = j as f32 * 2.0 * std::f32::consts::PI / m as f32;
            let rad = s
                * 0.5
                * (0.55
                    + 0.25 * (a * 2.0 + r2).sin()
                    + 0.16 * (a * 3.0 + r3).sin()
                    + 0.10 * (a * 5.0 + r5).sin()
                    + noise[j]);
            let rc = rad.clamp(0.04, 9.0);
            verts.push([x + rc * a.cos(), y + st * rc * a.sin(), h]);
        }
        let mat = [
            "roof_silver",
            "roof_tar",
            "roof_silver",
            "roof_membrane_grey",
        ][k % 4];
        b.add(verts, vec![(0..m as u32).collect()], mat, None, None, false);
        k += 1;
    }
}

/// Largo telhado traseiro: entulho nos parapeitos, escotilhas, vents e tubulações.
pub fn zone_rear(d: &mut Dress) {
    let Dress { coll, bags } = d;
    let z = Z_REAR + 0.01;
    let b = mb(bags, "rear");
    worn_coat(
        b,
        56.6,
        -58.5,
        75.8,
        -18.3,
        Z_REAR + 0.012,
        70,
        &[[64.2, -44.0, 76.0, -22.5], [59.0, -25.5, 68.6, -20.0]],
        2.4,
    );
    worn_coat(b, 46.9, -58.0, 56.0, -36.0, Z_REAR + 0.012, 24, &[], 2.4);
    put_prop(
        coll,
        "turbine",
        58.3,
        -27.6,
        z,
        0.0,
        1,
        json!({"r": 0.55, "h": 1.5}),
    );
    put_prop(
        coll,
        "vent_mushroom",
        57.6,
        -30.6,
        z,
        0.0,
        1,
        json!({"r": 0.45, "h": 0.8}),
    );
    put_prop(
        coll,
        "vent_goose",
        57.8,
        -33.4,
        z,
        90.0,
        1,
        json!({"r": 0.18, "h": 1.1}),
    );
    put_prop(
        coll,
        "vent_goose",
        58.9,
        -33.6,
        z,
        80.0,
        2,
        json!({"r": 0.14, "h": 0.9}),
    );
    put_prop(
        coll,
        "rtu",
        60.8,
        -33.0,
        z,
        0.0,
        3,
        json!({"w": 2.1, "d": 4.2}),
    );
    put_prop(
        coll,
        "rtu",
        61.4,
        -41.3,
        z,
        90.0,
        3,
        json!({"w": 2.1, "d": 4.2}),
    );
    put_prop(coll, "condenser", 63.4, -29.3, z, 4.0, 0, Value::Null);
    put_prop(coll, "condenser", 63.5, -30.8, z, -3.0, 1, Value::Null);
    put_prop(coll, "split_unit", 57.6, -36.4, z, 12.0, 1, Value::Null);
    put_prop(coll, "hatch", 61.9, -27.4, z, 0.0, 2, json!({"open": true}));
    put_prop(
        coll,
        "skylight_ridge",
        54.6,
        -41.6,
        z,
        90.0,
        1,
        json!({"w": 2.0, "d": 5.0}),
    );
    put_prop(
        coll,
        "bulkhead",
        50.5,
        -47.4,
        z,
        0.0,
        2,
        json!({"w": 3.2, "d": 4.0, "h": 2.7, "mat_wall": "stucco_cream"}),
    );
    put_prop(coll, "exhaust_hood", 57.0, -46.0, z, 0.0, 2, Value::Null);
    put_prop(
        coll,
        "stack",
        66.2,
        -47.0,
        z,
        0.0,
        2,
        json!({"n": 3, "h": 2.4}),
    );
    put_prop(
        coll,
        "rtu",
        71.0,
        -48.2,
        z,
        0.0,
        4,
        json!({"w": 2.2, "d": 4.6}),
    );
    put_prop(
        coll,
        "rtu",
        74.0,
        -48.0,
        z,
        0.0,
        3,
        json!({"w": 2.2, "d": 4.2}),
    );
    put_prop(coll, "vent_mushroom", 62.5, -46.6, z, 0.0, 2, Value::Null);
    put_prop(coll, "turbine", 69.0, -54.2, z, 0.0, 2, json!({"r": 0.3}));
    put_prop(coll, "condenser", 72.6, -54.8, z, 10.0, 1, Value::Null);
    put_prop(coll, "condenser", 74.0, -54.6, z, 0.0, 0, Value::Null);
    put_prop(coll, "hatch", 60.6, -54.6, z, 90.0, 1, Value::Null);
    put_prop(coll, "sat_dish", 75.2, -44.6, z, 20.0, 1, Value::Null);
    put_prop(coll, "tv_aerial", 46.9, -40.2, z, 0.0, 0, Value::Null);
    kit_roof::duct_run(
        coll,
        &[
            [62.6, -41.3, z + 1.0],
            [64.0, -41.3, z + 0.95],
            [64.0, -46.4, z + 0.95],
            [70.9, -46.4, z + 0.95],
        ],
        0.8,
        0.55,
        305,
        Some(z),
        GA,
    );
    kit_roof::duct_run(
        coll,
        &[
            [60.8, -35.2, z + 0.9],
            [60.8, -38.0, z + 0.9],
            [57.0, -38.0, z + 0.9],
            [57.0, -40.2, z + 0.9],
        ],
        0.7,
        0.5,
        306,
        Some(z),
        GA,
    );
    pipe_rack(
        b,
        &[[74.2, -42.5, 0.0], [74.2, -57.6, 0.0], [48.0, -57.6, 0.0]],
        &[0.09, 0.07, 0.045],
        &[GA, RD, GD],
        z,
        0.12,
        2.2,
    );
    kit_roof::pipe_run(
        coll,
        &[
            [59.0, -29.5, z + 0.2],
            [59.0, -36.8, z + 0.2],
            [48.6, -36.8, z + 0.2],
        ],
        0.07,
        2,
        307,
        None,
        Some(z),
        GD,
        true,
        false,
    );
    kit_roof::cable_run(
        coll,
        &[
            [63.5, -30.0, z + 0.01],
            [62.4, -31.5, z + 0.01],
            [62.2, -38.4, z + 0.01],
            [58.4, -39.0, z + 0.01],
        ],
        0.016,
        5,
        308,
        false,
        0.25,
    );
    kit_roof::cable_run(
        coll,
        &[
            [60.2, -23.0, z + 0.01],
            [58.6, -24.2, z + 0.01],
            [57.2, -26.4, z + 0.01],
        ],
        0.016,
        3,
        309,
        false,
        0.25,
    );
    for (k, (x, y)) in [
        (75.0f32, -22.6f32),
        (75.1, -32.8),
        (48.0, -42.4),
        (59.4, -43.8),
        (66.9, -51.6),
        (54.0, -52.4),
        (63.6, -20.0),
        (74.6, -40.8),
    ]
    .into_iter()
    .enumerate()
    {
        put_prop(
            coll,
            "vent_pipe",
            x,
            y,
            z,
            0.0,
            (k % 3) as i64,
            json!({"h": 0.6 + 0.15 * (k % 4) as f32}),
        );
    }
    let t = linspace_f64(0.0, 9.4, 60);
    let pts: Vec<V3> = t
        .iter()
        .map(|&tv| {
            let rad = 0.42 - 0.012 * tv;
            [
                68.4 + rad * (tv * 2.0).cos(),
                -52.9 + rad * (tv * 2.0).sin(),
                z + 0.03 + 0.004 * tv,
            ]
        })
        .collect();
    b.tube(&pts, 0.018, "metal_green", 6, Some(0.01), true, None);
    put_prop(coll, "plank_pile", 73.6, -50.9, z, 12.0, 2, Value::Null);
    put_prop(coll, "bucket_junk", 58.4, -43.0, z, 0.0, 2, Value::Null);
    put_prop(coll, "sandbags", 75.2, -36.2, z, 90.0, 1, Value::Null);
    put_prop(coll, "crates", 48.2, -50.0, z, 10.0, 0, Value::Null);
    put_prop(coll, "ac_pad", 69.0, -50.8, z, 0.0, 0, Value::Null);
    for (x, y, a) in [
        (76.6f32, -24.0f32, 90.0f32),
        (76.8, -41.5, 90.0),
        (60.5, -17.9, 180.0),
    ] {
        let lx = x - 0.5 * if a == 90.0 { 1.0 } else { 0.0 };
        let ly = y - 0.4 * if a == 180.0 { 1.0 } else { 0.0 };
        lamp(b, lx, ly, z, a, 2.4);
    }
    debris_with_seed(
        coll,
        &[[47.0, -59.0], [76.6, -59.0], [75.6, -18.2], [47.0, -18.2]],
        z + 0.012,
        0.75,
        "r2r",
        0.015,
        &[
            [48.2, -35.0, 59.6, -18.4],
            [64.2, -44.0, 76.0, -22.5],
            [59.0, -25.5, 68.6, -20.0],
            [59.5, -35.5, 62.2, -30.6],
            [49.0, -49.8, 52.4, -45.0],
        ],
    );
    drift(
        coll,
        "rear",
        &[
            (74.9, -19.4, z, 160, 0.6, 0.8),
            (74.7, -25.6, z, 130, 0.35, 1.3),
            (70.4, -19.2, z, 90, 1.4, 0.4),
            (67.2, -18.8, z, 50, 1.0, 0.35),
            (63.4, -27.0, z, 60, 0.6, 0.7),
            (58.6, -22.2, z, 60, 0.5, 0.6),
            (75.6, -42.0, z, 60, 0.3, 0.6),
            (47.4, -38.0, z, 60, 0.2, 1.4),
            (58.0, -35.0, z, 50, 0.6, 0.6),
            (69.6, -41.5, z, 60, 0.5, 0.8),
        ],
        0.17,
    );
    tufts(
        coll,
        "rear",
        &[
            ((75.8, -18.4), (76.5, -40.0), z, 70, 0.12),
            ((47.0, -18.0), (75.5, -18.0), z, 60, 0.10),
            ((46.9, -20.0), (46.9, -56.0), z, 50, 0.08),
        ],
    );
}

/// Lado da rua: deck atrás do outdoor (z 78.3), upper tier, sala noroeste e bay.
pub fn zone_west(d: &mut Dress) {
    let Dress { coll, bags } = d;
    let b = mb(bags, "west");
    for (i, y) in [-66.6f32, -68.4].into_iter().enumerate() {
        put_prop(
            coll,
            "condenser",
            23.4,
            y,
            Z_MAIN,
            5.0 * i as f32,
            i as i64,
            Value::Null,
        );
    }
    put_prop(coll, "elec_box", 23.7, -71.2, Z_MAIN, 270.0, 1, Value::Null);
    put_prop(
        coll,
        "elec_box",
        23.7,
        -72.4,
        Z_MAIN,
        270.0,
        2,
        json!({"h": 1.5}),
    );
    put_prop(
        coll,
        "vent_mushroom",
        23.4,
        -75.6,
        Z_MAIN,
        0.0,
        1,
        Value::Null,
    );
    put_prop(
        coll,
        "vent_goose",
        23.5,
        -78.8,
        Z_MAIN,
        150.0,
        1,
        Value::Null,
    );
    put_prop(
        coll,
        "cable_spool",
        23.2,
        -81.2,
        Z_MAIN,
        30.0,
        0,
        Value::Null,
    );
    put_prop(
        coll,
        "plank_pile",
        23.3,
        -63.7,
        Z_MAIN,
        80.0,
        1,
        json!({"l": 2.4}),
    );
    kit_roof::cable_run(
        coll,
        &[
            [23.2, -71.2, Z_MAIN + 0.02],
            [22.6, -74.0, Z_MAIN + 0.02],
            [22.5, -82.4, Z_MAIN + 0.02],
        ],
        0.016,
        6,
        310,
        false,
        0.25,
    );
    kit_roof::cable_run(
        coll,
        &[
            [23.2, -70.6, Z_MAIN + 0.02],
            [22.7, -67.8, Z_MAIN + 0.02],
            [22.7, -63.2, Z_MAIN + 0.02],
        ],
        0.016,
        4,
        311,
        false,
        0.25,
    );
    debris_with_seed(
        coll,
        &[[19.6, -82.9], [24.2, -82.9], [24.2, -62.9], [19.6, -62.9]],
        Z_MAIN + 0.02,
        1.1,
        "r2w",
        0.01,
        &[],
    );
    drift(
        coll,
        "west",
        &[
            (23.6, -77.2, Z_MAIN, 60, 0.3, 0.9),
            (20.2, -70.5, Z_MAIN, 60, 0.3, 1.8),
            (21.6, -83.0, Z_MAIN, 30, 0.8, 0.15),
            (22.6, -59.9, Z_UP, 60, 0.6, 0.4),
            (20.1, -52.6, Z_UP, 50, 0.3, 1.2),
            (22.4, -28.4, 51.42, 260, 0.8, 2.6),
            (22.6, -33.6, 51.42, 120, 0.7, 0.8),
            (28.4, -32.8, Z_NW, 40, 0.3, 0.6),
        ],
        0.15,
    );
    let kinds: [(f32, f32, &str, Value, f32); 5] = [
        (
            22.4,
            -57.6,
            "rtu",
            json!({"w": 1.6, "d": 2.6, "h": 1.3, "fans": 1}),
            0.0,
        ),
        (20.6, -55.2, "vent_mushroom", Value::Null, 0.0),
        (22.8, -53.6, "condenser", Value::Null, 8.0),
        (20.4, -59.4, "vent_goose", Value::Null, 120.0),
        (21.6, -51.2, "hatch", Value::Null, 0.0),
    ];
    for (x, y, kind, kw, a) in kinds {
        put_prop(coll, kind, x, y, Z_UP, a, 1, kw);
    }
    kit_roof::pipe_run(
        coll,
        &[[23.7, -60.8, Z_UP + 0.2], [23.7, -50.6, Z_UP + 0.2]],
        0.06,
        2,
        312,
        None,
        Some(Z_UP),
        GD,
        true,
        false,
    );
    put_prop(
        coll,
        "skylight_pyramid",
        27.0,
        -26.2,
        Z_NW,
        0.0,
        6,
        json!({"w": 1.7, "h": 0.95}),
    );
    put_prop(coll, "vent_pipe", 25.2, -27.9, Z_NW, 0.0, 1, Value::Null);
    put_prop(coll, "condenser", 28.0, -19.2, Z_GRAV, 6.0, 1, Value::Null);
    put_prop(
        coll,
        "vent_mushroom",
        25.6,
        -30.2,
        Z_NW,
        0.0,
        2,
        json!({"r": 0.3}),
    );
    put_prop(coll, "split_unit", 28.6, -30.6, Z_NW, 96.0, 1, Value::Null);
    put_prop(
        coll,
        "whips",
        25.2,
        -18.6,
        Z_GRAV,
        0.0,
        1,
        json!({"n": 3, "h": 3.2}),
    );
    put_prop(
        coll,
        "elec_box",
        28.8,
        -28.2,
        Z_NW,
        270.0,
        2,
        json!({"w": 0.5, "h": 0.9}),
    );
    kit_roof::cable_run(
        coll,
        &[
            [28.2, -28.4, Z_NW + 0.02],
            [26.2, -28.8, Z_NW + 0.02],
            [25.2, -25.5, Z_NW + 0.02],
        ],
        0.016,
        3,
        313,
        false,
        0.25,
    );
    debris_with_seed(
        coll,
        &[[24.7, -34.0], [29.0, -34.0], [29.0, -25.4], [24.7, -25.4]],
        Z_NW + 0.02,
        0.8,
        "r2nw",
        0.02,
        &[],
    );
    tufts(
        coll,
        "west",
        &[
            ((20.2, -31.6), (23.6, -35.4), 51.4, 40, 0.2),
            ((20.4, -24.2), (22.4, -21.4), 51.4, 30, 0.15),
            ((19.5, -61.0), (19.5, -50.4), Z_UP, 26, 0.06),
        ],
    );
    put_prop(coll, "vent_pipe", 22.0, -30.6, 51.4, 0.0, 2, Value::Null);
    put_prop(coll, "vent_goose", 23.2, -24.0, 51.4, 100.0, 1, Value::Null);
    lamp(b, 23.6, -62.9 + 0.5, Z_MAIN, 0.0, 2.0);
}

// ---------------------------------------------------------------- MID
/// Extras do telhado do MID: tubulações, exaustão, bandejas, calhas e antenas.
pub fn zone_retail(d: &mut Dress) {
    let Dress { coll, bags } = d;
    let z = ZM;
    let b = mb(bags, "retail");
    let zd = z + 2.62;
    kit_roof::pipe(
        b,
        &[
            [-45.75, 34.6, z],
            [-45.75, 34.6, zd + 1.1],
            [-40.6, 34.6, zd + 1.1],
            [-40.6, 34.6, zd + 0.05],
        ],
        0.09,
        GA,
        12,
        2.6,
        None,
        false,
    );
    kit_roof::valve(
        b,
        [-45.75, 34.6, z + 1.2],
        [0.0, 0.0, 1.0],
        0.09,
        DK,
        "paint_red",
        [-1.0, 0.0, 0.0],
    );
    for x in [-44.0f32, -42.0] {
        kit_roof::flange(
            b,
            [x, 34.6, zd + 1.1],
            [1.0, 0.0, 0.0],
            0.09,
            GA,
            0.03,
            18,
            8,
        );
    }
    for x in [-43.0f32, -38.3] {
        b.tube(
            &[[x, 34.9, zd], [x, 34.9, zd + 0.55], [x, 34.1, zd + 0.55]],
            0.05,
            GD,
            8,
            None,
            true,
            None,
        );
    }
    put_prop(coll, "exhaust_hood", -41.0, 10.6, z, 180.0, 11, Value::Null);
    put_prop(
        coll,
        "stack",
        -39.4,
        9.9,
        z,
        0.0,
        11,
        json!({"n": 1, "h": 2.2, "r": 0.3}),
    );
    put_prop(
        coll,
        "vent_mushroom",
        -43.2,
        8.2,
        z,
        0.0,
        12,
        json!({"r": 0.3}),
    );
    kit_roof::duct_run(
        coll,
        &[
            [-41.0, 11.6, z + 0.75],
            [-41.9, 11.6, z + 0.75],
            [-41.9, 19.6, z + 0.75],
        ],
        0.5,
        0.4,
        320,
        Some(z),
        GA,
    );
    put_prop(
        coll,
        "rtu",
        -42.6,
        41.4,
        z + 0.05,
        90.0,
        11,
        json!({"w": 1.8, "d": 3.4, "h": 1.4}),
    );
    put_prop(
        coll,
        "condenser",
        -38.6,
        42.0,
        z + 0.05,
        5.0,
        0,
        Value::Null,
    );
    put_prop(
        coll,
        "condenser",
        -37.3,
        41.9,
        z + 0.05,
        -4.0,
        1,
        Value::Null,
    );
    put_prop(
        coll,
        "condenser",
        -38.5,
        40.5,
        z + 0.05,
        0.0,
        1,
        Value::Null,
    );
    put_prop(
        coll,
        "elec_box",
        -34.6,
        41.6,
        z + 0.05,
        270.0,
        2,
        Value::Null,
    );
    put_prop(
        coll,
        "vent_goose",
        -44.6,
        38.6,
        z + 0.05,
        30.0,
        2,
        Value::Null,
    );
    kit_roof::cable_run(
        coll,
        &[
            [-37.9, 41.2, z + 0.06],
            [-36.4, 40.4, z + 0.06],
            [-35.0, 41.4, z + 0.06],
        ],
        0.016,
        5,
        321,
        false,
        0.25,
    );
    kit_roof::cable_run(
        coll,
        &[[-47.7, 12.6, z + 0.05], [-47.7, 39.4, z + 0.05]],
        0.016,
        4,
        322,
        true,
        0.3,
    );
    for y in [16.55f32, 21.55] {
        kit_roof::pipe(
            b,
            &[[-56.2, y + 0.1, 8.97], [-49.2, y + 0.1, 8.97]],
            0.035,
            GD,
            8,
            2.6,
            None,
            false,
        );
        for x in [-54.6f32, -52.4, -50.2] {
            b.boxm(
                [x, y - 0.18, 8.84],
                [x + 0.16, y - 0.04, 9.02],
                "metal_grey",
                0.01,
                None,
                None,
                "",
            );
        }
    }
    for (y0, zt) in [(12.2f32, 10.6f32), (17.1, 10.6), (22.1, 10.6)] {
        b.tube(
            &[[-56.4, y0 + 3.6, zt + 0.16], [-48.8, y0 + 3.6, zt + 0.16]],
            0.02,
            GA,
            6,
            None,
            true,
            None,
        );
        for x in linspace_f64(-56.3, -48.9, 6) {
            b.cyl(
                [x, y0 + 3.6, zt - 0.02],
                [x, y0 + 3.6, zt + 0.16],
                0.014,
                GA,
                6,
                None,
                true,
                None,
                true,
            );
        }
    }
    put_prop(coll, "vent_mushroom", -54.4, 46.9, z, 0.0, 11, Value::Null);
    put_prop(coll, "pallet", -50.6, 47.6, z, 8.0, 1, json!({"n": 3}));
    put_prop(
        coll,
        "rtu",
        -53.0,
        62.6,
        z,
        90.0,
        12,
        json!({"w": 1.7, "d": 3.0, "h": 1.3}),
    );
    put_prop(coll, "turbine", -50.3, 55.0, z, 0.0, 11, Value::Null);
    put_prop(coll, "hatch", -54.2, 60.0, z, 0.0, 11, Value::Null);
    put_prop(coll, "gas_bottle", -49.9, 45.6, z, 0.0, 11, Value::Null);
    put_prop(coll, "condenser", -50.4, 64.6, z, 8.0, 0, Value::Null);
    kit_roof::pipe_run(
        coll,
        &[
            [-55.1, 37.0, z + 0.2],
            [-55.1, 64.4, z + 0.2],
            [-51.2, 64.4, z + 0.2],
        ],
        0.055,
        2,
        323,
        None,
        Some(z),
        GD,
        true,
        false,
    );
    kit_roof::cable_run(
        coll,
        &[
            [-52.2, 62.2, z + 0.01],
            [-50.2, 58.8, z + 0.01],
            [-49.8, 52.2, z + 0.01],
        ],
        0.016,
        4,
        324,
        false,
        0.25,
    );
    put_prop(coll, "whips", -48.5, 56.4, 12.2, 0.0, 11, Value::Null);
    put_prop(coll, "sat_dish", -47.4, 49.4, 12.2, 40.0, 11, Value::Null);
    put_prop(
        coll,
        "sat_dish",
        -44.9,
        48.7,
        12.2,
        25.0,
        12,
        json!({"r": 0.6}),
    );
    put_prop(coll, "vent_pipe", -47.4, 53.4, 12.2, 0.0, 1, Value::Null);
    put_prop(coll, "hatch", -46.4, 55.2, 12.2, 0.0, 12, Value::Null);
    kit_roof::cable_run(
        coll,
        &[
            [-47.4, 49.8, 12.21],
            [-46.9, 52.6, 12.21],
            [-48.2, 55.8, 12.21],
        ],
        0.016,
        4,
        325,
        false,
        0.25,
    );
    // strip behind and beside the LED tower
    let strip: [(f32, f32, &str, f32, Value); 9] = [
        (-22.6, 15.2, "condenser", 4.0, Value::Null),
        (-21.2, 15.1, "condenser", -5.0, Value::Null),
        (-23.9, 13.8, "vent_mushroom", 0.0, Value::Null),
        (
            -20.0,
            34.6,
            "rtu",
            0.0,
            json!({"w": 1.8, "d": 3.2, "h": 1.4}),
        ),
        (-23.4, 38.0, "vent_goose", 40.0, Value::Null),
        (-21.4, 41.6, "exhaust_hood", 90.0, Value::Null),
        (-23.2, 45.2, "stack", 0.0, json!({"n": 2, "h": 1.8})),
        (-20.2, 48.6, "hatch", 0.0, Value::Null),
        (-22.0, 52.6, "turbine", 0.0, Value::Null),
    ];
    for (k, (x, y, kind, a, kw)) in strip.into_iter().enumerate() {
        put_prop(coll, kind, x, y, z - 0.02, a, 10 + (k % 3) as i64, kw);
    }
    kit_roof::pipe_run(
        coll,
        &[[-19.2, 13.6, z + 0.18], [-19.2, 31.0, z + 0.18]],
        0.06,
        2,
        326,
        None,
        Some(z - 0.02),
        GD,
        true,
        false,
    );
    kit_roof::cable_run(
        coll,
        &[[-21.8, 15.8, z], [-22.6, 17.4, z], [-20.6, 19.0, z]],
        0.016,
        4,
        327,
        false,
        0.25,
    );
    debris_with_seed(
        coll,
        &[[-25.0, 13.0], [-18.6, 13.0], [-18.6, 53.0], [-25.0, 53.0]],
        z,
        0.7,
        "r2m1",
        0.02,
        &[[-31.0, 18.5, -18.0, 31.0]],
    );
    for (x, y, a) in [
        (-47.3f32, 9.2f32, 200.0f32),
        (-27.2, 11.4, 160.0),
        (-47.4, 43.8, 270.0),
        (-19.1, 32.4, 90.0),
    ] {
        lamp(b, x, y, z, a, 2.6);
    }
    for x in arange(-46.8, -26.5, 2.9) {
        b.beam(
            [x, 4.35, 8.3],
            [x, 5.2, 8.3],
            0.06,
            0.06,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.boxm(
            [x - 0.18, 5.0, 8.28],
            [x + 0.18, 5.5, 8.4],
            "concrete_dirty",
            0.015,
            None,
            None,
            "",
        );
        b.cyl(
            [x, 4.4, 8.3],
            [x, 4.4, 8.85],
            0.025,
            GD,
            6,
            None,
            true,
            None,
            true,
        );
    }
    drift(
        coll,
        "mid",
        &[
            (-47.0, 5.3, z, 80, 0.5, 0.5),
            (-26.6, 6.2, z, 60, 0.25, 1.0),
            (-38.0, 5.0, z, 80, 3.0, 0.25),
            (-47.2, 41.6, z, 60, 0.2, 1.8),
            (-54.2, 55.4, z, 90, 0.6, 1.6),
            (-49.9, 49.6, z, 60, 0.25, 1.4),
            (-34.6, 45.4, z, 60, 0.6, 0.5),
            (-24.4, 20.0, z, 40, 0.3, 1.2),
        ],
        0.12,
    );
    tufts(
        coll,
        "mid",
        &[
            ((-47.9, 5.0), (-47.9, 24.0), z, 50, 0.08),
            ((-48.0, 4.8), (-26.5, 4.8), z, 40, 0.08),
            ((-55.2, 37.0), (-55.2, 65.0), z, 60, 0.10),
            ((-49.0, 48.0), (-49.0, 64.0), z, 30, 0.08),
        ],
    );
}

// ---------------------------------------------------------------- TRIPLE e vizinho
/// Extras do telhado da TRIPLE e do prédio atrás.
pub fn zone_triple(d: &mut Dress) {
    let Dress { coll, bags } = d;
    let z = ZT1;
    let (zp, zh) = (z + 2.31, z + 3.10);
    let b = mb(bags, "triple");
    let mut ro = kit_roof::RailOpt::new(GD);
    ro.h = 1.0;
    ro.r = 0.02;
    // No Python, L/dp = 15.2/1.6 = 9.499999999999998 -> round = 9 (10 postes).
    // Com f32 o quociente vira 9.5 exato e round() daria 10 (11 postes); o
    // deslocamento mínimo de dp restaura a contagem do Python sem alterar a
    // geometria (só `n` participa das posições).
    ro.dp = 1.6001;
    kit_roof::rail(b, &[[21.3, 22.65, zp], [36.5, 22.65, zp]], &ro);
    {
        let mut lo = kit_roof::LadderOpt::new(GD);
        lo.ext = 0.8;
        kit_roof::ladder_fixed(
            b,
            [20.86, 24.6, z],
            [20.86, 24.6, zp],
            [-1.0, 0.0, 0.0],
            &lo,
        );
        kit_roof::ladder_fixed(
            b,
            [35.38, 12.2, z],
            [35.38, 12.2, zh],
            [-1.0, 0.0, 0.0],
            &lo,
        );
    }
    for k in 0..3 {
        let mats = [GA, "kit_insul", GD];
        kit_roof::pipe(
            b,
            &[
                [33.9, 15.3 + 0.32 * k as f32, z + 1.7],
                [34.75, 15.3 + 0.32 * k as f32, z + 1.7],
                [34.75, 15.3 + 0.32 * k as f32, z + 2.4 + 0.1 * k as f32],
                [35.62, 15.3 + 0.32 * k as f32, z + 2.4 + 0.1 * k as f32],
            ],
            0.09 - 0.015 * k as f32,
            mats[k],
            10,
            2.6,
            None,
            k == 1,
        );
    }
    kit_roof::pipe(
        b,
        &[
            [38.3, 23.4, z + 0.3],
            [38.3, 22.0, z + 0.3],
            [38.3, 22.0, zh + 0.25],
            [38.3, 20.2, zh + 0.25],
            [37.0, 20.2, zh + 0.25],
            [37.0, 20.2, zh],
        ],
        0.085,
        GA,
        12,
        2.6,
        None,
        false,
    );
    kit_roof::valve(
        b,
        [38.3, 22.0, z + 1.4],
        [0.0, 0.0, 1.0],
        0.085,
        DK,
        "paint_red",
        [0.0, 1.0, 0.0],
    );
    for (x, y, kind, kw, a) in [
        (36.8, 12.0, "vent_mushroom", Value::Null, 0.0),
        (38.6, 12.3, "turbine", Value::Null, 0.0),
        (37.2, 17.4, "hatch", Value::Null, 0.0),
        (
            40.2,
            14.6,
            "rtu",
            json!({"w": 1.5, "d": 2.6, "h": 1.1, "fans": 2}),
            90.0,
        ),
    ] {
        put_prop(coll, kind, x, y, zh, a, 21, kw);
    }
    for (x, y, kind, kw, a) in [
        (27.6, 24.6, "condenser", Value::Null, 5.0),
        (29.0, 24.7, "condenser", Value::Null, -3.0),
        (31.8, 25.2, "vent_mushroom", Value::Null, 0.0),
        (
            33.6,
            24.4,
            "skylight_ridge",
            json!({"w": 1.3, "d": 2.2, "h": 0.6}),
            90.0,
        ),
        (25.8, 26.2, "vent_goose", Value::Null, 200.0),
    ] {
        put_prop(coll, kind, x, y, zp, a, 22, kw);
    }
    for (x, y, kind, kw, a) in [
        (17.2, 15.2, "elec_box", Value::Null, 90.0),
        (24.6, 15.6, "exhaust_hood", Value::Null, 0.0),
        (44.6, 24.2, "condenser", Value::Null, 0.0),
        (26.0, 10.6, "elec_box", json!({"w": 0.5, "h": 0.9}), 0.0),
        (42.6, 27.0, "pallet", Value::Null, 6.0),
        (29.4, 10.8, "bucket_junk", Value::Null, 0.0),
        (20.0, 25.6, "vent_mushroom", Value::Null, 0.0),
    ] {
        put_prop(coll, kind, x, y, z, a, 23, kw);
    }
    kit_roof::cable_run(
        coll,
        &[
            [17.5, 15.4, z + 0.01],
            [19.8, 16.0, z + 0.01],
            [21.6, 13.8, z + 0.01],
        ],
        0.016,
        5,
        330,
        false,
        0.25,
    );
    kit_roof::cable_run(
        coll,
        &[
            [28.4, 25.0, zp + 0.01],
            [30.5, 26.4, zp + 0.01],
            [36.0, 26.6, zp + 0.01],
        ],
        0.016,
        4,
        331,
        false,
        0.25,
    );
    kit_roof::cable_run(
        coll,
        &[[36.6, 11.0, zh + 0.01], [42.4, 11.4, zh + 0.01]],
        0.016,
        3,
        332,
        false,
        0.25,
    );
    for x in [16.65f32, 25.6, 33.2, 41.4] {
        b.boxm(
            [x - 0.35, 9.6, z],
            [x + 0.35, 10.5, z + 0.12],
            "concrete_dirty",
            0.02,
            None,
            None,
            "",
        );
        kit_roof::pipe(
            b,
            &[[x, 10.2, z + 0.1], [x, 10.2, z + 1.7], [x, 8.35, z + 2.0]],
            0.05,
            "paint_yellow",
            8,
            2.6,
            None,
            false,
        );
        b.beam(
            [x, 10.0, z + 0.12],
            [x, 9.3, z + 1.2],
            0.05,
            0.05,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    drift(
        coll,
        "triple",
        &[
            (16.8, 11.2, z, 60, 0.5, 0.7),
            (27.0, 20.6, z, 50, 0.6, 0.4),
            (45.0, 18.0, z, 60, 0.2, 2.0),
            (34.6, 18.6, z, 40, 0.2, 0.9),
            (19.6, 22.6, z, 50, 0.4, 1.4),
        ],
        0.12,
    );
    tufts(
        coll,
        "triple",
        &[
            ((16.2, 9.6), (44.0, 9.6), z, 40, 0.06),
            ((45.6, 10.0), (45.6, 27.0), z, 30, 0.06),
        ],
    );
    // building behind
    let z2 = ZT2;
    put_prop(
        coll,
        "rtu",
        16.8,
        43.0,
        z2,
        0.0,
        24,
        json!({"w": 2.0, "d": 4.0}),
    );
    put_prop(
        coll,
        "rtu",
        16.9,
        49.4,
        z2,
        0.0,
        25,
        json!({"w": 2.0, "d": 4.0}),
    );
    put_prop(
        coll,
        "chiller_bank",
        29.2,
        38.4,
        z2,
        0.0,
        24,
        json!({"w": 3.6, "d": 4.6, "h": 1.8, "n": [2, 3]}),
    );
    put_prop(
        coll,
        "stack",
        44.6,
        43.8,
        z2,
        0.0,
        21,
        json!({"n": 3, "h": 2.6}),
    );
    put_prop(coll, "skylight_ridge", 29.0, 53.6, z2, 0.0, 21, Value::Null);
    put_prop(coll, "whips", 45.6, 33.2, z2, 0.0, 21, Value::Null);
    put_prop(coll, "sat_dish", 44.0, 55.0, z2, 30.0, 21, Value::Null);
    put_prop(coll, "condenser", 27.4, 33.6, z2, 0.0, 0, Value::Null);
    put_prop(coll, "condenser", 28.8, 33.5, z2, 7.0, 1, Value::Null);
    put_prop(
        coll,
        "bulkhead",
        42.4,
        55.6,
        z2,
        0.0,
        22,
        json!({"w": 3.0, "d": 3.6, "mat_wall": "brick_tan"}),
    );
    kit_roof::duct_run(
        coll,
        &[
            [20.8, 42.6, z2 + 1.2],
            [20.8, 45.8, z2 + 1.2],
            [27.4, 45.8, z2 + 1.2],
        ],
        0.8,
        0.6,
        333,
        Some(z2),
        GA,
    );
    kit_roof::pipe_run(
        coll,
        &[[45.4, 37.6, z2 + 0.2], [45.4, 53.0, z2 + 0.2]],
        0.08,
        3,
        334,
        None,
        Some(z2),
        GA,
        true,
        false,
    );
    debris_with_seed(
        coll,
        &[[31.0, 43.0], [46.0, 43.0], [46.0, 59.0], [31.0, 59.0]],
        z2 + 0.01,
        0.5,
        "r2t2",
        0.01,
        &[[32.8, 45.8, 40.4, 51.4], [28.5, 42.0, 32.4, 47.0]],
    );
    drift(
        coll,
        "triple2",
        &[
            (30.6, 34.4, z2, 50, 0.8, 0.4),
            (45.2, 47.0, z2, 60, 0.3, 2.0),
            (25.4, 34.2, z2, 50, 1.4, 0.4),
        ],
        0.13,
    );
}

/// Manchas de sujeira dos telhados (R2 e MID/TRIPLE).
pub fn zone_stains(d: &mut Dress) {
    let Dress { coll, .. } = d;
    let r2: [StainRect; 14] = [
        (40.8, -71.1, 50.5, -64.4, Z_SLAB + 0.004, 14, 0.7, 2.6),
        (64.6, -38.7, 67.3, -30.8, 60.79, 2, 0.5, 1.2),
        (67.9, -39.0, 71.8, -30.6, 61.04, 3, 0.5, 1.6),
        (72.3, -38.6, 75.8, -30.8, 60.89, 2, 0.6, 1.4),
        (64.7, -28.3, 68.3, -24.0, 61.04, 2, 0.5, 1.2),
        (69.0, -29.3, 72.6, -22.9, 60.59, 6, 0.6, 2.4),
        (59.3, -25.2, 64.8, -20.6, 60.19, 6, 0.6, 2.4),
        (46.8, -58.0, 76.0, -18.0, Z_REAR + 0.03, 60, 0.8, 3.4),
        (28.9, -69.1, 38.7, -63.8, Z_ST + 0.03, 10, 0.5, 2.0),
        (30.2, -40.0, 45.6, -18.0, Z_GRAV + 0.03, 16, 0.8, 2.6),
        (54.2, -84.0, 57.5, -60.2, 74.51, 10, 0.6, 2.0),
        (57.9, -84.0, 66.7, -72.4, Z_MID + 0.03, 10, 0.7, 2.4),
        (24.6, -34.0, 29.0, -25.2, Z_NW + 0.03, 9, 0.6, 2.0),
        (19.5, -61.0, 24.0, -50.0, Z_UP + 0.03, 8, 0.6, 2.0),
    ];
    stains(coll, &r2, "r2");
    let mt: [StainRect; 7] = [
        (21.3, 22.8, 36.4, 27.0, ZT1 + 2.35, 12, 0.6, 2.2),
        (35.7, 10.7, 43.5, 21.3, ZT1 + 3.13, 12, 0.6, 2.4),
        (-45.4, 39.6, -34.0, 46.6, ZM + 0.06, 8, 0.6, 2.0),
        (-41.0, 12.8, -31.4, 16.1, 9.79, 8, 0.5, 1.6),
        (-41.0, 16.5, -31.4, 23.6, 9.6, 12, 0.5, 1.8),
        (-45.0, 29.4, -36.2, 35.8, ZM + 2.66, 8, 0.5, 1.5),
        (-47.0, 47.6, -38.0, 57.0, 12.2, 10, 0.6, 2.0),
    ];
    stains(coll, &mt, "mt");
}

/// Canto do bloco tan a oeste do MID (só a borda leste aparece).
pub fn zone_backdrop(d: &mut Dress) {
    let Dress { coll, .. } = d;
    let z = 10.26;
    drift(
        coll,
        "tan",
        &[
            (-67.4, 34.0, z, 120, 0.5, 2.4),
            (-67.2, 46.0, z, 90, 0.4, 2.6),
            (-70.5, 30.0, z, 90, 1.6, 0.5),
            (-67.2, 62.0, z, 70, 0.4, 2.6),
        ],
        0.2,
    );
    tufts(
        coll,
        "tan",
        &[
            ((-66.4, 29.0), (-66.4, 76.0), z, 90, 0.10),
            ((-80.0, 28.8), (-66.6, 28.8), z, 40, 0.10),
        ],
    );
}

/// Pombos nos beirais e agrupados nos telhados do R2, MID e TRIPLE.
pub fn zone_birds(d: &mut Dress) {
    let Dress { coll, .. } = d;
    flock(
        coll,
        &[
            ((19.5, -83.6), (19.5, -66.8), 95.11, 22),
            ((27.4, -84.5), (36.8, -84.5), 87.0, 9),
            ((39.6, -74.5), (46.0, -74.5), 87.0, 7),
            ((28.6, -69.4), (38.8, -69.4), 89.32, 10),
            ((28.6, -69.0), (28.6, -64.0), 89.32, 7),
            ((50.0, -17.15), (75.0, -17.15), 60.19, 16),
            ((76.6, -30.0), (77.2, -56.0), 60.19, 12),
            ((46.0, -24.0), (46.0, -40.0), 60.19, 6),
            ((41.0, -71.2), (50.0, -71.2), 89.08, 8),
        ],
        &[
            (70.6, -27.0, 60.57, 9, 0.7),
            (62.0, -22.6, 60.17, 7, 0.6),
            (70.0, -34.4, 61.02, 8, 0.8),
            (49.2, -39.0, Z_REAR + 0.01, 12, 0.8),
            (57.0, -54.6, Z_REAR + 0.01, 8, 0.6),
            (21.6, -55.0, Z_UP, 5, 0.4),
        ],
        "r2",
    );
    flock(
        coll,
        &[
            ((-48.38, 8.0), (-48.38, 42.0), 9.10, 20),
            ((-47.0, 4.2), (-27.0, 4.2), 9.03, 14),
            ((-56.2, 40.0), (-56.2, 64.0), 9.07, 14),
            ((-49.2, 47.4), (-38.0, 47.4), 12.70, 8),
            ((-56.4, 12.0), (-49.0, 12.0), 8.98, 0),
        ],
        &[
            (-31.6, 8.0, ZM + 0.02, 12, 0.7),
            (-51.6, 49.0, ZM, 10, 0.6),
            (-35.6, 10.0, 10.0, 0, 0.4),
        ],
        "mid",
    );
    flock(
        coll,
        &[
            ((16.0, 8.65), (44.0, 8.65), 66.52, 16),
            ((14.75, 10.0), (14.75, 27.0), 66.52, 8),
            ((15.0, 31.95), (45.0, 31.95), 67.23, 12),
        ],
        &[(28.6, 21.0, ZT1, 8, 0.5), (40.0, 18.6, ZT1 + 3.11, 7, 0.6)],
        "triple",
    );
}

/// Gera a coleção `r2_roof` (objetos-base, lotes de instância e props).
pub fn build_collection(params: &Value, _seed: i64) -> Collection {
    let pigeons = params
        .get("pigeons")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let mut d = Dress::new(collection("r2_roof"));
    zone_tank(&mut d);
    zone_plant(&mut d);
    zone_mid(&mut d);
    zone_towers(&mut d);
    zone_rear(&mut d);
    zone_west(&mut d);
    zone_retail(&mut d);
    zone_triple(&mut d);
    zone_backdrop(&mut d);
    zone_stains(&mut d);
    if pigeons {
        zone_birds(&mut d);
    }
    d.flush();
    d.coll
}

/// Contrato de `assets::build`: todas as partes da coleção `r2_roof` com
/// instâncias expandidas (equivale a `Collection::to_parts`). `params.pigeons`
/// (bool, padrão true) controla os pombos, como `build(pigeons=...)`.
pub fn build(params: &Value, seed: i64) -> Vec<Part> {
    build_collection(params, seed).to_parts()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material;
    use serde_json::json;
    use std::collections::BTreeSet;

    fn stats(ps: &[Part]) -> (usize, usize, usize, usize) {
        let verts: usize = ps.iter().map(|p| p.mesh.verts.len()).sum();
        let faces: usize = ps.iter().map(|p| p.mesh.faces.len()).sum();
        let tris: usize = ps.iter().map(|p| p.mesh.ntris()).sum();
        (ps.len(), verts, faces, tris)
    }

    #[test]
    fn helpers_basicos_tem_geometria_e_materiais_registrados() {
        let mut b = Builder::new("t");
        saddle(&mut b, [0.0, 0.0, 1.0], 0.0, 0.5, 0.5, 0.08);
        flue(&mut b, 0.0, 0.0, 10.0, 15.0, 0.4);
        lamp(&mut b, 0.0, 0.0, 20.0, 30.0, 2.4);
        let m = b.mesh("t");
        assert!(m.ntris() > 500);
        for s in &m.slots {
            assert!(material::has(s), "material {s} fora do registry");
        }
        let (lo, hi) = m.bounds();
        assert!(lo.iter().chain(hi.iter()).all(|v| v.is_finite()));
        assert!(hi[2] > 22.3);
    }

    #[test]
    fn build_e_deterministico_com_materiais_registrados() {
        let a = build(&json!({}), 0);
        let b = build(&json!({}), 0);
        assert_eq!(a.len(), b.len());
        assert_eq!(stats(&a), stats(&b));
        assert!(a.len() > 4000, "parts: {}", a.len());
        let mut mats = BTreeSet::new();
        for (pa, pb) in a.iter().zip(b.iter()) {
            // Os runs de kit_roof têm contador global (como `_N` no Python):
            // objetos KR_* ganham sufixo novo a cada build no mesmo processo,
            // mas a geometria/estatística é idêntica.
            if !pa.name.starts_with("KR_") {
                assert_eq!(pa.name, pb.name);
            }
            assert_eq!(pa.mesh.verts.len(), pb.mesh.verts.len());
            assert_eq!(pa.mesh.faces.len(), pb.mesh.faces.len());
            assert_eq!(pa.mesh.ntris(), pb.mesh.ntris());
            for s in &pa.mesh.slots {
                mats.insert(s.clone());
                assert!(material::has(s), "material {s} fora do registry");
            }
            let (lo, hi) = pa.mesh.bounds();
            assert!(lo.iter().chain(hi.iter()).all(|v| v.is_finite()));
        }
        assert!(mats.contains("r1r_pigeon"));
        assert!(mats.contains("kit_tarp_grey"));
        assert!(mats.contains("stucco_cream"));
        assert!(mats.contains("kit_stain"));
        // bounds gerais do conjunto de telhados (R2/MID/TRIPLE/backdrop)
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &a {
            let (ql, qh) = p.mesh.bounds();
            for i in 0..3 {
                lo[i] = lo[i].min(ql[i]);
                hi[i] = hi[i].max(qh[i]);
            }
        }
        assert!(lo[0] > -85.0 && lo[0] < -75.0, "lo={lo:?}");
        assert!(hi[0] > 75.0 && hi[0] < 90.0, "hi={hi:?}");
        assert!(lo[1] > -90.0 && lo[1] < -80.0, "lo={lo:?}");
        assert!(hi[1] > 70.0 && hi[1] < 80.0, "hi={hi:?}");
        assert!(lo[2] > 7.0 && lo[2] < 9.0, "lo={lo:?}");
        assert!(hi[2] > 90.0 && hi[2] < 100.0, "hi={hi:?}");
        // determinismo independente do seed do contrato
        let c = build(&json!({}), 3);
        assert_eq!(stats(&a), stats(&c));
        assert_eq!(a[0].mesh.verts, c[0].mesh.verts);
        // opção pigeons=False remove os pombos
        let np = build(&json!({"pigeons": false}), 0);
        assert!(np.len() < a.len());
        let names: BTreeSet<&str> = np.iter().map(|p| p.name.as_str()).collect();
        assert!(!names.iter().any(|n| n.starts_with("r2rf_pigeons")));
    }

    #[test]
    fn contagens_dos_sacos_e_props_batem_com_o_python() {
        // Referência Python (Blender seed 0):
        //  - `[r2_roof] baked tris` dos 10 sacos = 78.218
        //  - `r2rf_ct_*` (6 torres) = 203.384 vértices / 97.630 faces / 198.048 tris
        //  - contagem de props e rotores por kind (já expandida)
        let ps = build(&json!({}), 0);
        let bag_ref = [
            ("r2rf_frame", 9242usize),
            ("r2rf_plant", 13380),
            ("r2rf_slab", 8654),
            ("r2rf_rim", 176),
            ("r2rf_mid", 4994),
            ("r2rf_towers", 18738),
            ("r2rf_rear", 11910),
            ("r2rf_west", 192),
            ("r2rf_retail", 4698),
            ("r2rf_triple", 6234),
        ];
        let mut bag_sum = 0usize;
        let names: BTreeSet<&str> = ps.iter().map(|p| p.name.as_str()).collect();
        for &(n, want) in &bag_ref {
            let p = ps
                .iter()
                .find(|p| p.name == n)
                .unwrap_or_else(|| panic!("saco {n} ausente"));
            assert_eq!(p.mesh.ntris(), want, "tris do saco {n} vs Python");
            bag_sum += want;
            assert!(names.contains(n));
        }
        assert_eq!(bag_sum, 78218, "soma dos sacos vs [r2_roof] baked tris");
        for n in [
            "r2rf_ct_A",
            "r2rf_ct_B",
            "r2rf_ct_C",
            "r2rf_ct_D0",
            "r2rf_ct_D1",
            "r2rf_ct_D2",
        ] {
            assert!(names.contains(n), "objeto {n} ausente");
        }
        let (mut ctv, mut ctf, mut ctt) = (0usize, 0usize, 0usize);
        for p in ps.iter().filter(|p| p.name.starts_with("r2rf_ct_")) {
            ctv += p.mesh.verts.len();
            ctf += p.mesh.faces.len();
            ctt += p.mesh.ntris();
        }
        assert_eq!(
            (ctv, ctf, ctt),
            (203384, 97630, 198048),
            "torres de resfriamento vs Python"
        );
        let count = |kind: &str| ps.iter().filter(|p| p.name == kind).count();
        for (kind, want) in [
            ("tank_steel", 1usize),
            ("fan", 8),
            ("fan_rotor", 8),
            ("rtu", 15),
            ("rtu_rotor", 29),
            ("chiller_bank", 4),
            ("chiller_bank_rotor", 16),
            ("cooling_tower", 1),
            ("cooling_tower_rotor", 1),
            ("condenser", 23),
            ("condenser_rotor", 23),
            ("turbine", 5),
            ("turbine_rotor", 5),
            ("vent_goose", 11),
            ("vent_mushroom", 15),
            ("vent_pipe", 14),
            ("exhaust_hood", 5),
            ("hatch", 8),
            ("sat_dish", 4),
            ("stack", 4),
        ] {
            assert_eq!(count(kind), want, "contagem de {kind} vs Python");
        }
        // Referência: 228 decalques das manchas de r2_roof + decalques de debris.
        assert!(ps.iter().filter(|p| p.name == "r2rf_stain").count() == 228);
        assert!(ps.iter().any(|p| p.name.starts_with("r2rf_pigeons_r2_")));
        assert!(ps
            .iter()
            .any(|p| p.mesh.slots.iter().any(|s| s == "r1r_pigeon")));
    }
}
