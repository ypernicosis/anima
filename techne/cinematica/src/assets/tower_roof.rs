//! Port fiel de `source/assets/tower_roof.py`: tudo o que fica no poço de cobertura da TORRE
//! (casca em `assets/tower.py`, props em `assets/kit_roof.py`).
//!
//! API pública:
//! - [`build`]: contrato de `assets::build` (`params`, `seed`); o script não usa parâmetros nem
//!   seed externos (sementes nominais fixas, como no Python).
//! - [`TANK`], [`MAST1`], [`MAST2`] (posições dos props heróis), [`STEEL_Z`], [`NS_LINES`],
//!   [`cross_y`], [`ROOFS`], [`SOLIDS`];
//! - kinds registrados no kit de telhado (`register_kind`): `tr_tank`, `tr_deck`, `tr_box`,
//!   `tr_pipe_frame`, `tr_mastgear` — ver [`register_kinds`];
//! - partes da montagem: [`hero`], [`steel`], [`pipes`], [`ducts`], [`left_masts`],
//!   [`ribbed_slab`], [`walkways`], [`trusswork`], [`fill`], [`floor`];
//! - helpers públicos equivalentes aos `_` do Python: [`valve_tree`], [`radome`],
//!   [`antenna_panel`], [`microwave_drum`], [`tube_beam`].

use crate::assets::kit_roof as K;
use crate::assets::kit_roof::{ConeOn, LadderOpt, LouvreOpt, PanelOpt, RotorPart, StandOpt};
use crate::assets::tower as TW;
use crate::math::*;
use crate::mesh::{collection, Builder, Collection, Part};
use serde_json::{json, Value};
use std::sync::OnceLock;

pub const Z0: f32 = TW::ROOF_Z;
pub const X0: f32 = TW::ROOF_RECT[0];
pub const Y0: f32 = TW::ROOF_RECT[1];
pub const X1: f32 = TW::ROOF_RECT[2];
pub const Y1: f32 = TW::ROOF_RECT[3];
pub const TANK: V3 = [-59.3, -118.1, Z0];
pub const MAST1: V3 = [-55.0, -98.2, Z0];
pub const MAST2: V3 = [-55.8, -77.25, Z0];
pub const STEEL_Z: f32 = 126.30;
pub const COAT: &str = "tr_coat";
pub const SKIN: &str = "tr_tank";
pub const LATTICE: &str = "tr_lattice";
pub const GALV: &str = "metal_galv";
pub const DIRTY: &str = "metal_galv_dirty";
pub const WHITE: &str = "metal_white";
pub const DARK: &str = "interior_dark";
pub const NS_LINES: [f32; 3] = [-71.6, -68.2, -64.6];

/// `CROSS_Y = [y for y in TW.FIN_Y if y > -90]` — tubos transversais sobre os blocos do parapeito.
pub fn cross_y() -> Vec<f32> {
    TW::FIN_Y.iter().copied().filter(|&y| y > -90.0).collect()
}

/// `ROOFS`: (x0, y0, x1, y1, top z) — footprint e altura de cada unidade grande.
pub const ROOFS: [[f32; 5]; 10] = [
    [-80.6, -109.6, -70.3, -96.4, 122.60],
    [-74.0, -92.2, -69.4, -83.7, 122.80],
    [-65.7, -96.3, -59.2, -89.4, 124.40],
    [-62.9, -83.4, -57.9, -73.6, 122.90],
    [-56.9, -91.2, -52.9, -84.2, 121.75],
    [-85.2, -88.7, -77.0, -68.0, 125.60],
    [-69.7, -73.2, -63.4, -61.8, 124.70],
    [-56.8, -75.5, -51.7, -64.5, 125.30],
    [-66.4, -108.9, -52.0, -103.1, 124.10],
    [-67.5, -101.2, -61.0, -96.5, 122.30],
];

/// `SOLIDS`: footprints das unidades + volumes das fileiras de tanques/fans (evita plantar colunas).
pub const SOLIDS: [[f32; 4]; 14] = [
    [-80.6, -109.6, -70.3, -96.4],
    [-74.0, -92.2, -69.4, -83.7],
    [-65.7, -96.3, -59.2, -89.4],
    [-62.9, -83.4, -57.9, -73.6],
    [-56.9, -91.2, -52.9, -84.2],
    [-85.2, -88.7, -77.0, -68.0],
    [-69.7, -73.2, -63.4, -61.8],
    [-56.8, -75.5, -51.7, -64.5],
    [-66.4, -108.9, -52.0, -103.1],
    [-67.5, -101.2, -61.0, -96.5],
    [-77.4, -122.9, -64.5, -113.0],
    [-77.6, -129.0, -57.3, -124.4],
    [-63.4, -122.6, -55.4, -114.6],
    [-56.6, -99.8, -53.4, -96.6],
];

// ================================================================ helpers
fn linspace(a: f32, b: f32, n: usize) -> Vec<f32> {
    if n == 0 {
        Vec::new()
    } else if n == 1 {
        vec![a]
    } else {
        (0..n)
            .map(|i| a + (b - a) * i as f32 / (n - 1) as f32)
            .collect()
    }
}

fn arange(a: f32, b: f32, step: f32) -> Vec<f32> {
    if step <= 0.0 || b <= a {
        return Vec::new();
    }
    let n = ((b - a) / step).ceil() as i64;
    (0..n.max(0)).map(|i| a + i as f32 * step).collect()
}

/// `np.arange` em precisão dupla (para chamadas cujo limite cai num múltiplo exato em
/// aritmética de ponto flutuante do Python, onde o arredondamento f32 mudaria a contagem).
fn arange64(a: f64, b: f64, step: f64) -> Vec<f32> {
    if step <= 0.0 || b <= a {
        return Vec::new();
    }
    let n = ((b - a) / step).ceil() as i64;
    (0..n.max(0))
        .map(|i| (a + i as f64 * step) as f32)
        .collect()
}

fn round_nd(x: f32, nd: i32) -> f32 {
    let m = 10f32.powi(nd);
    K::py_round(x * m) / m
}

fn round2(x: f32) -> f32 {
    round_nd(x, 2)
}

fn round3(x: f32) -> f32 {
    round_nd(x, 3)
}

#[inline]
fn bx(b: &mut Builder, lo: V3, hi: V3, mat: &str) {
    b.boxm(lo, hi, mat, 0.0, None, None, "");
}

#[inline]
fn bxv(b: &mut Builder, lo: V3, hi: V3, mat: &str, bevel: f32) {
    b.boxm(lo, hi, mat, bevel, None, None, "");
}

#[inline]
fn bxm(b: &mut Builder, lo: V3, hi: V3, mat: &str, bevel: f32, m: Mat4) {
    b.boxm(lo, hi, mat, bevel, Some(m), None, "");
}

#[inline]
fn cyl0(b: &mut Builder, p0: V3, p1: V3, r: f32, mat: &str, seg: usize) {
    b.cyl(p0, p1, r, mat, seg, None, true, None, true);
}

fn parse_fans(p: &Value) -> Vec<(f32, f32, f32)> {
    match p.get("fans") {
        Some(Value::Array(a)) if !a.is_empty() => a
            .iter()
            .filter_map(|it| {
                let v = it.as_array()?;
                if v.len() < 3 {
                    return None;
                }
                Some((
                    v[0].as_f64().unwrap_or(0.0) as f32,
                    v[1].as_f64().unwrap_or(0.0) as f32,
                    v[2].as_f64().unwrap_or(0.0) as f32,
                ))
            })
            .collect(),
        _ => vec![(0.0, 0.0, 2.0)],
    }
}

fn fans_json(fans: &[[f32; 3]]) -> Value {
    Value::Array(fans.iter().map(|f| json!([f[0], f[1], f[2]])).collect())
}

fn put0(coll: &mut Collection, kind: &str, m: Mat4, seed: i64) {
    K::put(coll, kind, m, seed, &json!({}));
}

fn put(coll: &mut Collection, kind: &str, m: Mat4, seed: i64, params: Value) {
    K::put(coll, kind, m, seed, &params);
}

// ================================================================ building blocks registered as kit kinds
/// Um lado de uma carcaça. `how`: 'l' louvres, 'r' chapa nervurada, 'p' painéis aparafusados,
/// 'm' grade aberta grossa sobre fundo escuro. Equivale a `_skin()`.
#[allow(clippy::too_many_arguments)]
pub fn skin_side(
    mb: &mut Builder,
    lo: V3,
    hi: V3,
    s: char,
    how: char,
    mat_case: &str,
    rr: &mut Rng,
) {
    let (f, lu, lv) = K::bf(lo, hi, s);
    let n = ((K::py_round(lu / 1.25) as i32).max(2)) as usize;
    let us = linspace(0.1, lu - 0.1, n + 1);
    if how == 'l' || how == 'm' {
        let nv = ((K::py_round(lv / 1.45) as i32).max(1)) as usize;
        let vs = linspace(0.06, lv - 0.30, nv + 1);
        bxm(
            mb,
            [0.1, lv - 0.30, -0.12],
            [lu - 0.1, lv, -0.004],
            mat_case,
            0.01,
            f,
        );
        let bf = f;
        for i in 0..n {
            let (a, b) = (us[i], us[i + 1]);
            for j in 0..nv {
                let (c, d) = (vs[j], vs[j + 1]);
                if how == 'l' {
                    let mut o = LouvreOpt::default_dark();
                    o.depth = 0.15;
                    o.back_d = 0.2;
                    let ns = ((d - c) / 0.14) as i32;
                    K::louvre(
                        mb,
                        (
                            bf.mul(Mat4::t(a + 0.03, c + 0.02, -0.03)),
                            b - a - 0.06,
                            d - c - 0.05,
                        ),
                        ns.max(5) as usize,
                        &o,
                    );
                } else {
                    let p: [V3; 4] =
                        [(a, c), (b, c), (b, d), (a, d)].map(|(u, v)| bf.point([u, v, -0.18]));
                    mb.quad(p[0], p[1], p[2], p[3], "metal_louvre_dark", None, None);
                    for q in arange(c + 0.20, d - 0.04, 0.30) {
                        bxm(
                            mb,
                            [a + 0.03, q - 0.035, -0.10],
                            [b - 0.03, q + 0.035, -0.03],
                            WHITE,
                            0.0,
                            bf,
                        );
                    }
                    for q in arange(a + 0.22, b - 0.08, 0.30) {
                        bxm(
                            mb,
                            [q - 0.035, c, -0.05],
                            [q + 0.035, d, -0.005],
                            WHITE,
                            0.0,
                            bf,
                        );
                    }
                    let parity = (K::py_round(a / (b - a)) + K::py_round(c / (d - c))) as i32;
                    if parity % 2 == 0 {
                        let p0 = bf.point([a, c, 0.012]);
                        let p1 = bf.point([b, d, 0.012]);
                        mb.beam(p0, p1, 0.06, 0.03, WHITE, m_col(bf, 2), 0.0, None);
                    }
                }
                bxm(
                    mb,
                    [a, d - 0.035, -0.09],
                    [b, d + 0.03, 0.016],
                    if how == 'l' { GALV } else { WHITE },
                    0.006,
                    bf,
                );
            }
        }
        for &u in &us {
            bxm(
                mb,
                [u - 0.04, 0.0, -0.12],
                [u + 0.04, lv - 0.02, 0.035],
                GALV,
                0.008,
                f,
            );
        }
        return;
    }
    let mut opt = PanelOpt {
        th: 0.04,
        drop: 0.10,
        mat2: Some(DIRTY.to_string()),
        ..PanelOpt::default()
    };
    opt.th = 0.04;
    K::panels(
        mb,
        (f.mul(Mat4::t(0.1, 0.0, -0.05)), lu - 0.2, lv),
        n,
        if lv > 2.4 { 2 } else { 1 },
        mat_case,
        &opt,
    );
    if how == 'r' {
        let mut sub = Builder::new("rib");
        bxv(
            &mut sub,
            [-0.03, 0.08, -0.02],
            [0.03, lv - 0.10, 0.03],
            mat_case,
            0.012,
        );
        let mut mats: Vec<Mat4> = Vec::with_capacity(n * 4);
        for i in 0..n {
            let (a, b) = (us[i], us[i + 1]);
            for k in 0..4 {
                mats.push(f.mul(Mat4::t(a + (b - a) * (k as f32 + 0.5) / 4.0, 0.0, -0.004)));
            }
        }
        K::copies(mb, &sub, &mats);
    }
    for &u in &us[1..n] {
        bxm(
            mb,
            [u - 0.035, 0.0, -0.03],
            [u + 0.035, lv, 0.025],
            GALV,
            0.008,
            f,
        );
    }
    let k = rr.integers(0, n);
    if lv > 1.9 {
        let w = 0.8f32.min(us[k + 1] - us[k] - 0.3);
        let h = 1.75f32.min(lv - 0.4);
        K::door(
            mb,
            f,
            us[k] + 0.14,
            0.12,
            w,
            h,
            mat_case,
            true,
            true,
            Some(GALV),
        );
    }
    let m_opts = ["plastic_white", "paint_yellow"];
    let pm = m_opts[rr.choice(2)];
    K::placard(
        mb,
        f.mul(Mat4::t(0.0, 0.0, 0.02)),
        us[(k + 1) % n] + 0.3,
        lv * 0.6,
        0.30,
        0.2,
        pm,
    );
}

/// Convés de chapa: painéis separados, travessas sobrepostas, borda dobrada, olhais de içamento.
pub fn deck_top(mb: &mut Builder, w: f32, d: f32, h: f32, mat_: &str, rr: &mut Rng, drop: f32) {
    let f = K::bf(
        [-w / 2.0 - 0.03, -d / 2.0 - 0.03, 0.0],
        [w / 2.0 + 0.03, d / 2.0 + 0.03, h - 0.02],
        'Z',
    );
    let nu = ((w / 1.5) as i32).max(2) as usize;
    let nv = ((d / 1.5) as i32).max(2) as usize;
    let opt = PanelOpt {
        gap: 0.014,
        th: 0.035,
        screws: true,
        drop,
        mat2: Some(DIRTY.to_string()),
        ..PanelOpt::default()
    };
    K::panels(mb, f, nu, nv, mat_, &opt);
    for s in ['x', 'X', 'y', 'Y'] {
        let (fm, lu, lv) = K::bf(
            [-w / 2.0 - 0.05, -d / 2.0 - 0.05, h - 0.14],
            [w / 2.0 + 0.05, d / 2.0 + 0.05, h + 0.06],
            s,
        );
        let start = mb.blocks.len();
        bxv(mb, [0.0, 0.0, -0.006], [lu, lv, 0.014], GALV, 0.004);
        for blk in &mut mb.blocks[start..] {
            for p in &mut blk.v {
                *p = fm.point(*p);
            }
        }
    }
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            let ang = rr.uniform(0.0, 90.0);
            let mm = Mat4::r(90.0, 0).mul(Mat4::r(ang, 1));
            K::torus(
                mb,
                [sx * (w / 2.0 - 0.2), sy * (d / 2.0 - 0.2), h + 0.09],
                0.06,
                0.014,
                "metal_dark",
                14,
                5,
                Some(mm),
            );
        }
    }
    let nplates = ((w * d / 14.0) as i32).max(0);
    for _ in 0..nplates {
        let x = rr.uniform(-w / 2.0 + 0.5, w / 2.0 - 0.5);
        let y = rr.uniform(-d / 2.0 + 0.4, d / 2.0 - 0.4);
        let ux = rr.uniform(0.3, 0.8);
        let uy = rr.uniform(0.25, 0.6);
        let ms = [DIRTY, GALV, mat_];
        let m = ms[rr.choice(3)];
        let rot = rr.uniform(-8.0, 8.0);
        mb.cbox([x, y, h + 0.028], [ux, uy, 0.012], m, 0.003, rot, None, "");
    }
}

/// Convés de ventiladores sobre uma carcaça. `fans` = ((x,y,r),...) local;
/// `sides` = tratamento de x X y Y; `hoops` = lados envoltos por guardas de tubo.
#[allow(clippy::too_many_arguments)]
pub fn tr_deck(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = K::pf(p, "w", 8.0);
    let d = K::pf(p, "d", 5.0);
    let h = K::pf(p, "h", 3.6);
    let fans = parse_fans(p);
    let sh = K::pf(p, "sh", 0.85);
    let sides = K::ps(p, "sides", "rrll");
    let blades = K::psz(p, "blades", 9);
    let guard = K::pb(p, "guard", false);
    let blade_mat = K::ps(p, "blade_mat", DIRTY);
    let mat_case = K::ps(p, "mat_case", WHITE);
    let hoops = K::ps(p, "hoops", "");
    let clutter = K::pb(p, "clutter", true);
    let mut rot: Vec<RotorPart> = Vec::new();
    let (bx_half, by_half, zs) = (w / 2.0, d / 2.0, 0.32f32);
    K::skid(
        mb,
        w,
        d,
        zs,
        "metal_dark",
        ((w / 1.8) as i32).max(3) as usize,
    );
    bxv(
        mb,
        [-bx_half - 0.06, -by_half - 0.06, zs],
        [bx_half + 0.06, by_half + 0.06, zs + 0.42],
        &mat_case,
        0.02,
    );
    bx(
        mb,
        [-bx_half + 0.34, -by_half + 0.34, zs + 0.3],
        [bx_half - 0.34, by_half - 0.34, h - 0.08],
        DARK,
    );
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            let lx = sx * bx_half - if sx > 0.0 { 0.14 } else { 0.0 };
            let hx = sx * bx_half + if sx < 0.0 { 0.14 } else { 0.0 };
            let ly = sy * by_half - if sy > 0.0 { 0.14 } else { 0.0 };
            let hy = sy * by_half + if sy < 0.0 { 0.14 } else { 0.0 };
            bxv(mb, [lx, ly, zs + 0.42], [hx, hy, h], GALV, 0.02);
        }
    }
    let lo = [-bx_half, -by_half, zs + 0.42];
    let hi = [bx_half, by_half, h - 0.02];
    for (s, how) in ['x', 'X', 'y', 'Y'].into_iter().zip(sides.chars()) {
        skin_side(mb, lo, hi, s, how, &mat_case, rr);
    }
    deck_top(mb, w, d, h, COAT, rr, 0.14);
    let zd = h + 0.015;
    for (x, y, r) in fans {
        K::add_fan(
            mb,
            &mut rot,
            rr,
            [x, y, zd],
            r,
            sh,
            blades,
            None,
            guard,
            GALV,
            &blade_mat,
            true,
            0.29,
        );
        if clutter && r > 1.2 {
            let aopts = [40.0f32, 140.0, 220.0, 320.0];
            let a = aopts[rr.choice(4)] + rr.uniform(-8.0, 8.0);
            let ppos = add([x, y, zd], K::p_at(a, r + 0.45, 0.0));
            if ppos[0].abs() < bx_half - 0.25 && ppos[1].abs() < by_half - 0.2 {
                bxv(
                    mb,
                    sub(ppos, [0.22, 0.17, 0.0]),
                    add(ppos, [0.22, 0.17, 0.12]),
                    "metal_dark",
                    0.01,
                );
                let mopts = ["metal_green", "metal_grey", "metal_dark"];
                let m = mopts[rr.choice(3)];
                cyl0(
                    mb,
                    add(ppos, [-0.24, 0.0, 0.27]),
                    add(ppos, [0.24, 0.0, 0.27]),
                    0.15,
                    m,
                    14,
                );
                let sy = if ppos[1] == 0.0 {
                    1.0
                } else if ppos[1] > 0.0 {
                    1.0
                } else {
                    -1.0
                };
                mb.tube(
                    &[
                        add(ppos, [0.1, 0.0, 0.15]),
                        add(ppos, [0.1, 0.0, 0.05]),
                        [ppos[0] + 0.1, sy * (by_half - 0.06), zd + 0.05],
                    ],
                    0.018,
                    "metal_dark",
                    6,
                    Some(0.06),
                    true,
                    None,
                );
            }
        }
    }
    if clutter {
        let e = -by_half + 0.16;
        mb.tube(
            &[
                [-bx_half + 0.1, e, zd + 0.06],
                [bx_half - 0.2, e, zd + 0.06],
                [bx_half - 0.2, e, zd + 0.06 + 0.001],
                [bx_half - 0.2, by_half - 0.3, zd + 0.06],
            ],
            0.022,
            "metal_dark",
            6,
            Some(0.15),
            true,
            None,
        );
        let nj = ((w / 3.0) as i32).max(2);
        for _ in 0..nj {
            let cx = rr.uniform(-bx_half + 0.5, bx_half - 0.5);
            mb.cbox(
                [cx, e, zd + 0.12],
                [0.26, 0.18, 0.2],
                "metal_grey",
                0.01,
                0.0,
                None,
                "",
            );
        }
    }
    for s in hoops.chars() {
        let (fm, lu, lv) = K::bf([-bx_half, -by_half, 0.0], [bx_half, by_half, h], s);
        let n = ((K::py_round(lu / 3.6) as i32).max(2)) as usize;
        for u in linspace(0.35, lu - 0.35, n + 1) {
            let pts: Vec<V3> = [
                (lv + 0.02, -0.75),
                (lv + 0.62, -0.75),
                (lv + 0.62, 0.55),
                (lv * 0.30, 0.95),
                (0.02, 0.95),
            ]
            .iter()
            .map(|&(v, o)| fm.point([u, v, o]))
            .collect();
            mb.tube(&pts, 0.06, "metal_grey", 12, Some(0.28), true, None);
            let pts2 = [
                fm.point([u, lv * 0.62, 0.02]),
                fm.point([u, lv * 0.62, 0.74]),
            ];
            mb.tube(&pts2, 0.03, "metal_grey", 8, None, true, None);
        }
        for (v, o) in [(lv * 0.62, 0.74), (lv * 0.30, 0.95)] {
            let pts = [fm.point([0.1, v, o]), fm.point([lu - 0.1, v, o])];
            mb.tube(&pts, 0.035, "metal_grey", 8, None, true, None);
        }
    }
    rot
}

/// Carcaça de casa de máquinas / pequena sala técnica com cobertura de membrana sobreposta,
/// rufo, escotilha e penetrações.
pub fn tr_box(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = K::pf(p, "w", 5.0);
    let d = K::pf(p, "d", 8.0);
    let h = K::pf(p, "h", 3.0);
    let sides = K::ps(p, "sides", "rrrr");
    let mat_case = K::ps(p, "mat_case", WHITE);
    let top = K::ps(p, "top", "tr_coat");
    let lip = K::pf(p, "lip", 0.16);
    let skid = K::pb(p, "skid", true);
    let (hx, hy) = (w / 2.0, d / 2.0);
    let z = if skid { 0.3f32 } else { 0.0f32 };
    if skid {
        K::skid(
            mb,
            w,
            d,
            z,
            "metal_dark",
            ((w / 1.8) as i32).max(3) as usize,
        );
        bxv(
            mb,
            [-hx - 0.03, -hy - 0.03, z],
            [hx + 0.03, hy + 0.03, z + 0.14],
            "metal_dark",
            0.015,
        );
    } else {
        bxv(
            mb,
            [-hx - 0.06, -hy - 0.06, -0.02],
            [hx + 0.06, hy + 0.06, 0.22],
            "concrete_dirty",
            0.02,
        );
    }
    bx(
        mb,
        [-hx + 0.33, -hy + 0.33, z + 0.1],
        [hx - 0.33, hy - 0.33, h - 0.1],
        DARK,
    );
    let lo = [-hx, -hy, z + 0.14];
    let hi = [hx, hy, h];
    for (s, how) in ['x', 'X', 'y', 'Y'].into_iter().zip(sides.chars()) {
        skin_side(mb, lo, hi, s, how, &mat_case, rr);
    }
    bxv(
        mb,
        [-hx - 0.08, -hy - 0.08, h - 0.06],
        [hx + 0.08, hy + 0.08, h + 0.05],
        &top,
        0.015,
    );
    let edges = [
        ((-hx - 0.1, -hy - 0.1), (hx + 0.1, -hy + 0.04)),
        ((-hx - 0.1, hy - 0.04), (hx + 0.1, hy + 0.1)),
        ((-hx - 0.1, -hy + 0.04), (-hx + 0.04, hy - 0.04)),
        ((hx - 0.04, -hy + 0.04), (hx + 0.1, hy - 0.04)),
    ];
    for (lo2, hi2) in edges {
        bxv(
            mb,
            [lo2.0, lo2.1, h - 0.10],
            [hi2.0, hi2.1, h + 0.05 + lip],
            GALV,
            0.014,
        );
    }
    for x in arange(-hx + 1.0, hx - 0.2, 1.02) {
        let up = rr.uniform(0.0, 0.004);
        let m_opts = [top.as_str(), "roof_membrane_grey"];
        let m = m_opts[rr.choice(2)];
        let rn = rr.random();
        mb.boxm(
            [x - 0.05, -hy + 0.05, h + 0.05],
            [x + 0.05, hy - 0.05, h + 0.056 + up],
            m,
            0.0,
            None,
            Some(rn),
            "",
        );
    }
    let n_patches = ((w * d / 7.0) as i32).max(0);
    for _ in 0..n_patches {
        let cx = rr.uniform(-hx + 0.6, hx - 0.6);
        let cy = rr.uniform(-hy + 0.6, hy - 0.6);
        let sx = rr.uniform(0.3, 1.2);
        let sy = rr.uniform(0.3, 1.4);
        let m_opts = ["roof_tar", "roof_membrane_grey", top.as_str()];
        let m = m_opts[rr.choice(3)];
        let rot = rr.uniform(-4.0, 4.0);
        mb.cbox([cx, cy, h + 0.062], [sx, sy, 0.006], m, 0.0, rot, None, "");
    }
    let n_pockets = ((w * d / 9.0) as i32).max(0);
    for _ in 0..n_pockets {
        let x = rr.uniform(-hx + 0.5, hx - 0.5);
        let y = rr.uniform(-hy + 0.5, hy - 0.5);
        let r = rr.uniform(0.03, 0.08);
        let rot = rr.uniform(0.0, 45.0);
        mb.cbox(
            [x, y, h + 0.08],
            [r * 5.0, r * 5.0, 0.07],
            "metal_dark",
            0.01,
            rot,
            None,
            "",
        );
        let zp = h + rr.uniform(0.3, 0.8);
        let m_opts = [GALV, "metal_rust_dark"];
        let m = m_opts[rr.choice(2)];
        cyl0(mb, [x, y, h + 0.05], [x, y, zp], r, m, 12);
    }
    let hx2 = rr.uniform(-hx + 0.9, hx - 0.9);
    let hy2 = rr.uniform(-hy + 1.0, hy - 1.0);
    bxv(
        mb,
        [hx2 - 0.45, hy2 - 0.55, h + 0.04],
        [hx2 + 0.45, hy2 + 0.55, h + 0.34],
        GALV,
        0.015,
    );
    bxv(
        mb,
        [hx2 - 0.50, hy2 - 0.60, h + 0.34],
        [hx2 + 0.50, hy2 + 0.60, h + 0.40],
        DIRTY,
        0.015,
    );
    mb.tube(
        &[
            [hx2 - 0.1, hy2 - 0.5, h + 0.40],
            [hx2 - 0.1, hy2 - 0.5, h + 0.47],
            [hx2 + 0.1, hy2 - 0.5, h + 0.47],
            [hx2 + 0.1, hy2 - 0.5, h + 0.40],
        ],
        0.012,
        "metal_dark",
        6,
        Some(0.02),
        true,
        None,
    );
    Vec::new()
}

/// O tanque de aço herói: chapas galvanizadas finamente corrugadas, três pares de cintas
/// brilhantes, cone de chapa, dunnage quadrado contraventado.
pub fn tr_tank(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let r = K::pf(p, "r", 3.45);
    let h = K::pf(p, "h", 8.85);
    let leg = K::pf(p, "leg", 4.3);
    let half = K::pf(p, "half", 3.65);
    let rise = K::pf(p, "rise", 2.4);
    let so = StandOpt {
        beam: 0.34,
        col: 0.28,
        joists: 0,
        style: "v".to_string(),
        timber: false,
    };
    let zs = K::stand(mb, half, leg, DIRTY, &so);
    for k in 0..9 {
        let y = -r * 0.94 + 1.88 * r * k as f32 / 8.0;
        mb.ibeam(
            [-half, y, zs - 0.1],
            [half, y, zs - 0.1],
            0.15,
            0.2,
            DIRTY,
            0.016,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    for x in [-half * 0.5, 0.0, half * 0.5] {
        mb.ibeam(
            [x, -half, zs - 0.32],
            [x, half, zs - 0.32],
            0.16,
            0.22,
            DIRTY,
            0.016,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    let zb = zs + 0.02;
    K::lathe(
        mb,
        &[
            (0.0, zb),
            (r + 0.08, zb),
            (r + 0.08, zb + 0.05),
            (r, zb + 0.05),
        ],
        DIRTY,
        96,
        None,
    );
    let courses = 8usize;
    let mut z = zb + 0.05;
    let hh = (h - 0.05) / courses as f32;
    // Contagem de frisos calculada em f64 como no Python (int(H / .0275) em double);
    // em f32, 1.1/0.0275 arredondaria para 40 em vez de 39.
    let h64 = p.get("h").and_then(|v| v.as_f64()).unwrap_or(8.85);
    let n_py = (((h64 - 0.05) / courses as f64) / 0.0275) as i32;
    let mut riv: Vec<(V3, V3)> = Vec::new();
    for c in 0..courses {
        let o = 0.010 * (c % 2) as f32;
        let n = n_py;
        let ts = linspace(0.0, 1.0, (n.max(0)) as usize + 1);
        let prof: Vec<(f32, f32)> = ts
            .iter()
            .map(|&q| {
                (
                    r + o + 0.0038 * (2.0 * std::f32::consts::PI * q * hh / 0.11).sin(),
                    z + q * hh,
                )
            })
            .collect();
        let st = rr.uniform(0.0, 60.0);
        for q in 0..6 {
            let a0 = st + q as f32 * 60.0;
            let rnd = rr.random();
            K::lathe_opt(mb, &prof, SKIN, 14, None, Some(rnd), a0, a0 + 60.02, true);
            K::lathe_opt(
                mb,
                &[
                    (r + o + 0.004, z + 0.01),
                    (r + o + 0.009, z + 0.01),
                    (r + o + 0.009, z + hh - 0.01),
                    (r + o + 0.004, z + hh - 0.01),
                ],
                SKIN,
                2,
                None,
                None,
                a0 - 0.8,
                a0 + 0.8,
                true,
            );
            for e in [-0.5f32, 0.5] {
                for zz in arange(z + 0.07, z + hh - 0.04, 0.12) {
                    riv.push((K::p_at(a0 + e, r + o + 0.008, zz), K::p_at(a0, 1.0, 0.0)));
                }
            }
        }
        if c != 0 {
            let m = (2.0 * std::f32::consts::PI * r / 0.18) as i32;
            for q in 0..m {
                let a = q as f32 * 360.0 / m as f32;
                riv.push((K::p_at(a, r + 0.018, z), K::p_at(a, 1.0, 0.0)));
            }
            K::lathe(
                mb,
                &[
                    (r + 0.004, z - 0.04),
                    (r + 0.017, z - 0.04),
                    (r + 0.017, z + 0.04),
                    (r + 0.004, z + 0.04),
                ],
                SKIN,
                96,
                None,
            );
        }
        z += hh;
    }
    let mut head = Builder::new("rivet");
    K::lathe(
        &mut head,
        &[(0.015, 0.0), (0.010, 0.009), (0.0, 0.012)],
        GALV,
        6,
        None,
    );
    let riv_mats: Vec<Mat4> = riv.iter().map(|&(pos, n)| K::facing(pos, n)).collect();
    K::copies(mb, &head, &riv_mats);
    for f in [0.13f32, 0.20, 0.455, 0.525, 0.785, 0.855] {
        let zz = zb + h * f + rr.uniform(-0.03, 0.03);
        let rx = rr.uniform(-0.25, 0.25);
        let ry = rr.uniform(-0.25, 0.25);
        let tilt = Mat4::r(rx, 0).mul(Mat4::r(ry, 1));
        K::torus(
            mb,
            [0.0, 0.0, zz],
            r + 0.036,
            0.032,
            WHITE,
            120,
            6,
            Some(tilt),
        );
        let a1 = rr.uniform(200.0, 340.0);
        let a2 = rr.uniform(20.0, 160.0);
        for a in [a1, a2] {
            mb.cbox(
                K::p_at(a, r + 0.07, zz),
                [0.09, 0.26, 0.07],
                WHITE,
                0.01,
                a,
                None,
                "",
            );
            let off = K::p_at(a + 90.0, 0.22, 0.0);
            let c = K::p_at(a, r + 0.08, zz);
            cyl0(mb, sub(c, off), add(c, off), 0.012, "metal_dark", 6);
        }
    }
    let zt = zb + h;
    K::lathe(
        mb,
        &[
            (r, zt - 0.16),
            (r + 0.035, zt - 0.16),
            (r + 0.035, zt - 0.02),
            (r + 0.12, zt - 0.02),
            (r + 0.12, zt + 0.03),
        ],
        GALV,
        96,
        None,
    );
    let r0 = r + 0.15;
    let hyp = (rise * rise + r0 * r0).sqrt().max(1e-9);
    let n0 = rise / hyp;
    let n1 = r0 / hyp;
    let ns = 10usize;
    for k in 0..ns {
        let q = rr.uniform(0.0, 0.008);
        let a0 = k as f32 * 360.0 / ns as f32;
        let a1 = (k + 1) as f32 * 360.0 / ns as f32;
        let mt = "tr_cone";
        let prof = [
            (r0, zt - 0.03 + q),
            (r0 + 0.01, zt + 0.02 + q),
            (r0 * 0.72, zt + rise * 0.28 + q - 0.012),
            (r0 * 0.40, zt + rise * 0.6 + q - 0.008),
            (0.10, zt + rise * 0.975 + q),
        ];
        let rnd = rr.random();
        K::lathe_opt(mb, &prof, mt, 9, None, Some(rnd), a0 + 0.2, a1 + 0.1, true);
        let p0 = K::p_at(a0, r0 + n0 * 0.012, zt + 0.012 + n1 * 0.012);
        let p1 = K::p_at(a0, 0.22, zt + rise * 0.95 + 0.01);
        let rn = rr.random();
        mb.beam(p0, p1, 0.05, 0.012, mt, [0.0, 0.0, 1.0], 0.0, Some(rn));
        let off = K::p_at(a0 + 90.0, 0.05, 0.0);
        let pts: Vec<V3> = linspace(0.03, 0.9, 9)
            .into_iter()
            .map(|t| add(add(p0, mul(sub(p1, p0), t)), off))
            .collect();
        let ang = a0.to_radians();
        K::bolts(mb, &pts, [n0 * ang.cos(), n0 * ang.sin(), n1], 0.012, GALV);
    }
    K::lathe(
        mb,
        &[
            (0.30, zt + rise * 0.90),
            (0.17, zt + rise * 0.985),
            (0.14, zt + rise + 0.03),
            (0.0, zt + rise + 0.07),
        ],
        GALV,
        20,
        None,
    );
    K::torus(mb, [0.0, 0.0, zt], r0 + 0.01, 0.022, GALV, 96, 6, None);
    let on = |a: f32, t: f32, off: f32| -> V3 {
        K::p_at(a, r0 * (1.0 - t) + n0 * off, zt + rise * t + n1 * off)
    };
    // grupo da borda esquerda: escotilha, dois respiros pescoço de ganso, aros da escada
    let cone = ConeOn {
        r0,
        rise,
        z: zt,
        n0,
        n1,
    };
    K::roof_hatch(mb, &cone, 203.0, GALV, WHITE);
    let pv = on(168.0, 0.10, 0.0);
    mb.cbox(
        add(pv, [0.0, 0.0, 0.42]),
        [0.62, 0.70, 1.05],
        WHITE,
        0.02,
        -12.0,
        None,
        "",
    );
    mb.cbox(
        add(pv, [0.0, 0.0, 0.97]),
        [0.74, 0.82, 0.05],
        GALV,
        0.01,
        -12.0,
        None,
        "",
    );
    mb.cbox(
        add(pv, [-0.05, -0.37, 0.50]),
        [0.34, 0.03, 0.5],
        DIRTY,
        0.006,
        -12.0,
        None,
        "",
    );
    for (a, s) in [(183.0f32, 1.1f32), (192.0, 0.9)] {
        let pv = on(a, 0.06, 0.0);
        let p0 = sub(pv, [0.0, 0.0, 0.1]);
        let p1 = add(pv, [0.0, 0.0, 0.95 * s]);
        let p2 = add(p1, K::p_at(a, 0.62, 0.0));
        let p3 = add(add(pv, [0.0, 0.0, 0.35 * s]), K::p_at(a, 0.62, 0.0));
        K::pipe(
            mb,
            &[p0, p1, p2, p3],
            0.055,
            if s < 1.0 { "metal_dark" } else { GALV },
            12,
            2.6,
            Some(0.28),
            false,
        );
    }
    let mut lo = LadderOpt::new(GALV);
    lo.cage = true;
    lo.standoff = 0.26;
    lo.ext = 0.9;
    K::ladder_fixed(
        mb,
        K::p_at(203.0, r + 0.26, zb - leg + 0.2),
        K::p_at(203.0, r + 0.26, zt + 0.1),
        K::p_at(203.0, 1.0, 0.0),
        &lo,
    );
    let f = K::facing(
        K::p_at(258.0, r - 0.01, zb + 0.95),
        K::p_at(258.0, 1.0, 0.0),
    );
    K::lathe(
        mb,
        &[
            (0.34, -0.05),
            (0.34, 0.15),
            (0.44, 0.15),
            (0.44, 0.19),
            (0.0, 0.19),
        ],
        GALV,
        24,
        Some(f),
    );
    let mut bpts = Vec::with_capacity(16);
    for i in 0..16 {
        let ang = i as f32 * std::f32::consts::PI / 8.0;
        bpts.push(f.point([ang.cos() * 0.39, ang.sin() * 0.39, 0.19]));
    }
    K::bolts(mb, &bpts, K::p_at(258.0, 1.0, 0.0), 0.018, "metal_dark");
    K::tank_pipes(mb, r + 0.03, zb, h, 72.0, rr, GALV, 0.22);
    valve_tree(mb, [half + 0.25, -half * 0.45, 0.0], 1.6, rr);
    Vec::new()
}

/// Montante com válvula de gaveta, manômetro e dreno: o tipo de coisa que se acumula ao lado de tanques.
pub fn valve_tree(mb: &mut Builder, p: V3, h: f32, _rr: &mut Rng) {
    K::pipe(
        mb,
        &[
            p,
            add(p, [0.0, 0.0, h]),
            add(p, [0.0, 0.9, h]),
            add(p, [0.0, 0.9, 0.0]),
        ],
        0.07,
        "metal_dark",
        12,
        2.6,
        None,
        false,
    );
    K::valve(
        mb,
        add(p, [0.0, 0.0, h * 0.6]),
        [0.0, 0.0, 1.0],
        0.07,
        "metal_dark",
        "paint_red",
        [1.0, 0.0, 0.0],
    );
    cyl0(
        mb,
        add(p, [0.0, 0.45, h]),
        add(p, [0.0, 0.45, h + 0.18]),
        0.016,
        GALV,
        6,
    );
    cyl0(
        mb,
        add(p, [-0.03, 0.45, h + 0.24]),
        add(p, [0.03, 0.45, h + 0.24]),
        0.08,
        "metal_white",
        16,
    );
}

/// Pórticos de tubo dobrado em volta de uma torre de resfriamento, amarrados por travessas.
pub fn tr_pipe_frame(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let _ = rr;
    let w = K::pf(p, "w", 5.0);
    let d = K::pf(p, "d", 8.0);
    let h = K::pf(p, "h", 5.5);
    let n = K::psz(p, "n", 3).max(1);
    let r = K::pf(p, "r", 0.075);
    let (hx, hy) = (w / 2.0, d / 2.0);
    for y in linspace(-hy, hy, n) {
        mb.tube(
            &[[-hx, y, 0.0], [-hx, y, h], [hx, y, h], [hx, y, 0.0]],
            r,
            GALV,
            12,
            Some(0.5),
            true,
            None,
        );
        for s in [-1.0f32, 1.0] {
            bx(
                mb,
                [s * hx - 0.16, y - 0.16, 0.0],
                [s * hx + 0.16, y + 0.16, 0.03],
                DIRTY,
            );
            let mut pts = Vec::with_capacity(4);
            for a in [-1.0f32, 1.0] {
                for b in [-1.0f32, 1.0] {
                    pts.push([s * hx + a * 0.11, y + b * 0.11, 0.03]);
                }
            }
            K::bolts(mb, &pts, [0.0, 0.0, 1.0], 0.016, "metal_dark");
        }
        for x in arange(-hx + 1.1, hx - 0.6, 1.7) {
            cyl0(
                mb,
                [x - 0.05, y, h],
                [x + 0.05, y, h],
                r * 1.35,
                "metal_alu",
                12,
            );
        }
    }
    for s in [-1.0f32, 1.0] {
        for z in [h - 0.9, h * 0.55] {
            mb.tube(
                &[[s * hx, -hy, z], [s * hx, hy, z]],
                r * 0.62,
                GALV,
                10,
                None,
                true,
                None,
            );
        }
    }
    mb.tube(
        &[[0.0, -hy, h], [0.0, hy, h]],
        r * 0.62,
        GALV,
        10,
        None,
        true,
        None,
    );
    Vec::new()
}

// ================================================================ mast 1 antenna gear, at measured places
/// Antena cilíndrica de `p0` (base) a `p1`, com tampas, abraçadeiras e escora até o eixo da torre.
pub fn radome(mb: &mut Builder, p0: V3, p1: V3, r: f32, axis: [f32; 2]) {
    let (m, l) = frame(p0, p1, [0.0, 0.0, 1.0]);
    let l = l.max(1e-9);
    K::lathe(
        mb,
        &[
            (0.0, 0.0),
            (r * 0.86, 0.0),
            (r, 0.05),
            (r, l - 0.10),
            (r * 0.82, l),
            (0.0, l + 0.03),
        ],
        "kit_radome",
        28,
        Some(m),
    );
    for t in [0.12f32, 0.5, 0.88] {
        let z = l * t;
        K::lathe(
            mb,
            &[
                (r, z - 0.045),
                (r + 0.016, z - 0.045),
                (r + 0.016, z + 0.045),
                (r, z + 0.045),
            ],
            GALV,
            28,
            Some(m),
        );
    }
    for t in [0.14f32, 0.86] {
        let q = lerp3(p0, p1, t);
        let c = [axis[0], axis[1], q[2]];
        let d = mul(sub(c, q), 1.0 / len(sub(c, q)).max(1e-9));
        let sd = cross([0.0, 0.0, 1.0], d);
        for s in [-1.0f32, 1.0] {
            mb.beam(
                add(add(q, mul(d, r * 0.8)), mul(sd, s * 0.10)),
                add(sub(c, mul(d, 0.75)), mul(sd, s * 0.42)),
                0.07,
                0.07,
                GALV,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        let base = add(q, mul(d, r + 0.12));
        cyl0(
            mb,
            sub(base, [0.0, 0.0, 0.5]),
            add(base, [0.0, 0.0, 0.5]),
            0.045,
            GALV,
            10,
        );
    }
    for k in 0..5 {
        let a = k as f32 * 72.0 + 20.0;
        let q = add(p0, K::p_at(a, r * 0.6, 0.0));
        let c = [axis[0], axis[1], p0[2]];
        let pts = [
            q,
            sub(q, [0.0, 0.0, 0.35 + 0.05 * k as f32]),
            sub(
                add(mul(q, 0.45), mul(c, 0.55)),
                [0.0, 0.0, 0.75 + 0.06 * k as f32],
            ),
            sub(add(c, mul(sub(q, c), 0.22)), [0.0, 0.0, 1.6]),
        ];
        mb.tube(&pts, 0.016, "rubber_black", 6, Some(0.25), true, None);
    }
}

/// Painel setorial plano com bordas arredondadas, tampas, conectores e tubo de mastro.
/// `face` = azimute em graus.
#[allow(clippy::too_many_arguments)]
pub fn antenna_panel(mb: &mut Builder, p0: V3, p1: V3, w: f32, dp: f32, face: f32, axis: [f32; 2]) {
    let l = p1[2] - p0[2];
    let m = Mat4::tv(p0).mul(Mat4::r(face, 2));
    let b = 0.06f32;
    let poly: Vec<[f32; 2]> = vec![
        [0.0, -w / 2.0],
        [dp - b, -w / 2.0],
        [dp, -w / 2.0 + b],
        [dp, w / 2.0 - b],
        [dp - b, w / 2.0],
        [0.0, w / 2.0],
    ];
    let mut s = Builder::new("tr_panel");
    s.prism(&poly, 0.0, l, "kit_radome", true, true, true, None, None);
    for z in [-0.03f32, l] {
        let scaled: Vec<[f32; 2]> = poly.iter().map(|q| [q[0] * 0.96, q[1] * 0.96]).collect();
        s.prism(
            &scaled,
            z,
            z + 0.03,
            "plastic_white",
            true,
            true,
            true,
            None,
            None,
        );
    }
    cyl0(
        &mut s,
        [-0.16, 0.0, -0.5],
        [-0.16, 0.0, l + 0.4],
        0.05,
        GALV,
        10,
    );
    for z in [l * 0.12, l * 0.88] {
        bxv(
            &mut s,
            [-0.22, -0.14, z - 0.08],
            [0.01, 0.14, z + 0.08],
            GALV,
            0.01,
        );
    }
    for y in linspace(-w * 0.35, w * 0.35, 6) {
        cyl0(
            &mut s,
            [dp * 0.45, y, -0.14],
            [dp * 0.45, y, -0.02],
            0.022,
            "metal_dark",
            6,
        );
        s.tube(
            &[
                [dp * 0.45, y, -0.12],
                [dp * 0.45, y, -0.5],
                [-0.5, y * 0.5, -0.95],
                [-0.9, y * 0.3, -1.8],
            ],
            0.014,
            "rubber_black",
            5,
            Some(0.2),
            true,
            None,
        );
    }
    for z in [l * 0.3, l * 0.62] {
        bxv(
            &mut s,
            [-0.52, -0.2, z],
            [-0.26, 0.2, z + 0.62],
            WHITE,
            0.02,
        );
        for y in linspace(-0.17, 0.17, 8) {
            bx(
                &mut s,
                [-0.58, y - 0.005, z + 0.03],
                [-0.52, y + 0.005, z + 0.59],
                "metal_grey",
            );
        }
    }
    mb.stamp_mb(&s, &[m], true);
    for z in [p0[2] + l * 0.12, p0[2] + l * 0.88] {
        let c = [axis[0], axis[1], z];
        let q = m.point([-0.2, 0.0, z - p0[2]]);
        let sd = norm(cross([0.0, 0.0, 1.0], sub(c, q)));
        for e in [-1.0f32, 1.0] {
            mb.beam(
                add(q, mul(sd, e * 0.05)),
                add(add(q, mul(sub(c, q), 0.55)), mul(sd, e * 0.5)),
                0.07,
                0.07,
                GALV,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
}

/// Tambor de micro-ondas com radome abaulado sobre um garfo.
pub fn microwave_drum(mb: &mut Builder, p: V3, r: f32, az: f32, axis: [f32; 2]) {
    let m = Mat4::tv(p).mul(Mat4::r(az, 2)).mul(Mat4::r(90.0, 1));
    K::lathe(
        mb,
        &[
            (0.0, -r * 0.6),
            (r * 0.42, -r * 0.6),
            (r * 0.97, -r * 0.1),
            (r, r * 0.45),
            (r * 1.03, r * 0.45),
            (r * 1.03, r * 0.52),
            (r * 0.72, r * 0.64),
            (r * 0.35, r * 0.70),
            (0.0, r * 0.72),
        ],
        "kit_radome",
        36,
        Some(m),
    );
    K::lathe(
        mb,
        &[
            (r, r * 0.02),
            (r * 1.04, r * 0.02),
            (r * 1.04, r * 0.1),
            (r, r * 0.1),
        ],
        GALV,
        36,
        Some(m),
    );
    let c = [axis[0], axis[1], p[2]];
    let back = sub(p, K::p_at(az, r * 0.5, 0.0));
    for dz in [-0.28f32, 0.28] {
        mb.beam(
            add(back, [0.0, 0.0, dz * 0.4]),
            add(add(c, mul(sub(back, c), 0.32)), [0.0, 0.0, dz]),
            0.07,
            0.07,
            GALV,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    cyl0(
        mb,
        sub(back, [0.0, 0.0, 0.55]),
        add(back, [0.0, 0.0, 0.55]),
        0.05,
        GALV,
        10,
    );
    mb.tube(
        &[
            back,
            sub(back, [0.0, 0.0, 0.6]),
            sub(add(c, mul(sub(back, c), 0.4)), [0.0, 0.0, 1.2]),
            sub(add(c, mul(sub(back, c), 0.3)), [0.0, 0.0, 2.6]),
        ],
        0.018,
        "rubber_black",
        6,
        Some(0.2),
        true,
        None,
    );
}

/// Conjunto de antenas de mundo do mastro 1 (origem local = origem do mundo).
pub fn tr_mastgear(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let _ = p;
    let mast = MAST1;
    let ax = [mast[0], mast[1]];
    radome(
        mb,
        [-52.15, -100.0, 135.7],
        [-52.1, -100.0, 142.2],
        0.44,
        ax,
    );
    radome(mb, [-51.9, -98.6, 135.2], [-51.9, -98.4, 143.2], 0.34, ax);
    radome(mb, [-52.7, -97.1, 128.9], [-52.6, -97.1, 134.4], 0.21, ax);
    antenna_panel(
        mb,
        [-56.65, -99.5, 136.1],
        [-56.65, -99.5, 141.3],
        0.58,
        0.24,
        248.0,
        ax,
    );
    antenna_panel(
        mb,
        [-57.3, -98.3, 141.2],
        [-57.3, -98.3, 146.4],
        0.52,
        0.24,
        235.0,
        ax,
    );
    antenna_panel(
        mb,
        [-54.2, -95.6, 139.0],
        [-54.2, -95.6, 144.2],
        0.55,
        0.24,
        80.0,
        ax,
    );
    antenna_panel(
        mb,
        [-55.6, -95.9, 130.6],
        [-55.6, -95.9, 134.4],
        0.45,
        0.22,
        100.0,
        ax,
    );
    radome(mb, [-56.3, -100.6, 144.2], [-56.3, -100.6, 149.5], 0.30, ax);
    radome(mb, [-52.9, -100.2, 144.0], [-52.9, -100.2, 149.0], 0.30, ax);
    microwave_drum(mb, [-51.55, -99.3, 133.2], 0.62, -42.0, ax);
    microwave_drum(mb, [-52.45, -97.9, 128.9], 0.50, -55.0, ax);
    microwave_drum(mb, [-57.45, -99.2, 133.2], 0.46, 215.0, ax);
    microwave_drum(mb, [-58.1, -98.3, 129.9], 0.55, 235.0, ax);
    microwave_drum(mb, [-56.7, -96.3, 131.5], 0.42, 140.0, ax);
    for k in 0..5 {
        let z = [128.2f32, 132.0, 135.0, 138.6, 143.0][k];
        let e = 1.55f32;
        let q = [(-e, -e), (e, -e), (e, e), (-e, e)];
        for i in 0..4 {
            let p0 = q[i];
            let p1 = q[(i + 1) % 4];
            mb.beam(
                [mast[0] + p0.0, mast[1] + p0.1, z],
                [mast[0] + p1.0, mast[1] + p1.1, z],
                0.08,
                0.10,
                LATTICE,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
            cyl0(
                mb,
                [mast[0] + p0.0, mast[1] + p0.1, z],
                [mast[0] + p0.0, mast[1] + p0.1, z + 0.9],
                0.025,
                LATTICE,
                8,
            );
            if k % 2 != 0 {
                cyl0(
                    mb,
                    [mast[0] + p0.0, mast[1] + p0.1, z + 0.9],
                    [mast[0] + p1.0, mast[1] + p1.1, z + 0.9],
                    0.022,
                    LATTICE,
                    8,
                );
            }
        }
        let ts = linspace(-e, e, 7);
        for &t in &ts[1..ts.len() - 1] {
            mb.beam(
                [mast[0] + t, mast[1] - e, z],
                [mast[0] + t, mast[1] + e, z],
                0.04,
                0.05,
                LATTICE,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
    for _ in 0..60 {
        let a0 = [0.0f32, 90.0, 180.0, 270.0][rr.choice(4)];
        let z = rr.uniform(123.5, 147.0);
        let a = if rr.random() < 0.4 {
            a0
        } else {
            [270.0f32, 0.0][rr.choice(2)]
        };
        let dy = rr.uniform(-1.0, 1.0);
        let ppos = add(
            add([mast[0], mast[1], z], K::p_at(a, 1.18, 0.0)),
            K::p_at(a + 90.0, dy, 0.0),
        );
        let sx = rr.uniform(0.22, 0.44);
        let sy = rr.uniform(0.34, 0.68);
        let sz = rr.uniform(0.45, 1.0);
        let m_opts = [
            WHITE,
            "metal_grey",
            "metal_grey",
            "metal_rust_dark",
            LATTICE,
            LATTICE,
        ];
        let m = m_opts[rr.choice(6)];
        mb.cbox(ppos, [sx, sy, sz], m, 0.015, a, None, "");
    }
    for k in 0..22 {
        let a0 = [135.0f32, 225.0, 315.0][k % 3];
        let a = a0 + rr.uniform(-5.0, 5.0);
        let z0 = 120.75f32;
        let z1 = rr.uniform(127.0, 147.0);
        let zz = arange(z0, z1, 1.5);
        let mut pts = Vec::with_capacity(zz.len());
        for &z in &zz {
            let rad = 1.34 - 0.018 * (z - 120.0) + rr.uniform(0.0, 0.10);
            let ang = a + 2.0 * (z * 0.7 + k as f32).sin();
            pts.push(add([mast[0], mast[1], z], K::p_at(ang, rad, 0.0)));
        }
        let sleeve = if k % 4 == 3 {
            "rubber_black"
        } else if k % 2 == 0 {
            "metal_grey"
        } else {
            LATTICE
        };
        let rad = [0.018f32, 0.026, 0.038][rr.choice(3)];
        mb.tube(&pts, rad, sleeve, 5, Some(0.3), true, None);
        if let Some(&e) = pts.last() {
            let ang = rr.uniform(30.0, 80.0);
            mb.tube(
                &[
                    e,
                    add(e, [0.0, 0.0, 0.3]),
                    add([mast[0], mast[1], e[2] + 0.2], K::p_at(a + ang, 1.5, 0.0)),
                    add([mast[0], mast[1], e[2] - 0.6], K::p_at(a + 90.0, 1.2, 0.0)),
                ],
                0.016,
                sleeve,
                5,
                Some(0.3),
                true,
                None,
            );
        }
    }
    Vec::new()
}

// ================================================================ parapet-level steel
/// Viga tubular quadrada com chapas de emenda a cada `joint` metros.
pub fn tube_beam(b: &mut Builder, p0: V3, p1: V3, s: f32, mat_: &str, joint: f32) {
    let l = len(sub(p1, p0));
    if l < 1e-9 {
        return;
    }
    let d = mul(sub(p1, p0), 1.0 / l);
    let n = (K::py_round(l / joint) as i32).max(1) as usize;
    for k in 0..n {
        let a = add(p0, mul(d, l * k as f32 / n as f32));
        let c = add(p0, mul(d, l * (k + 1) as f32 / n as f32));
        b.beam(
            add(a, mul(d, 0.004)),
            sub(c, mul(d, 0.004)),
            s,
            s,
            mat_,
            [0.0, 0.0, 1.0],
            0.018,
            None,
        );
        if k != 0 {
            b.beam(
                sub(a, mul(d, 0.17)),
                add(a, mul(d, 0.17)),
                s + 0.03,
                s + 0.03,
                DIRTY,
                [0.0, 0.0, 1.0],
                0.006,
                None,
            );
            let sd = norm(cross(d, [0.0, 0.0, 1.0]));
            let mut pts = Vec::with_capacity(4);
            for e in [-0.11f32, 0.11] {
                for f in [-0.06f32, 0.06] {
                    pts.push(add(
                        add(add(a, mul(d, e)), mul(sd, f)),
                        [0.0, 0.0, s / 2.0 + 0.015],
                    ));
                }
            }
            K::bolts(b, &pts, [0.0, 0.0, 1.0], 0.018, "metal_dark");
        }
    }
}

/// Aço no nível do parapeito: tubos transversais, colunas, contraventamento em planta,
/// passarelas curtas, vigas tubulares sobre a casa de máquinas.
pub fn steel(coll: &mut Collection) {
    let mut b = Builder::new("tr_steel");
    let mut r = rng("tr_steel");
    let z = STEEL_Z;
    let cross_y = cross_y();
    for &y in &cross_y {
        tube_beam(
            &mut b,
            [NS_LINES[0] - 0.4, y, z],
            [X1 + 0.95, y, z],
            0.26,
            "metal_grey",
            6.15,
        );
        bxv(
            &mut b,
            [X1 + 0.60, y - 0.24, z - 0.24],
            [X1 + 0.72, y + 0.24, z + 0.20],
            DIRTY,
            0.01,
        );
        let mut pts = Vec::with_capacity(4);
        for e in [-1.0f32, 1.0] {
            for f in [-1.0f32, 1.0] {
                pts.push([X1 + 0.60, y + e * 0.18, z + f * 0.15]);
            }
        }
        K::bolts(&mut b, &pts, [-1.0, 0.0, 0.0], 0.022, "metal_dark");
    }
    let ys = [-95.9f32, Y1 - 0.3];
    for &x in NS_LINES.iter() {
        tube_beam(
            &mut b,
            [x, ys[0], z - 0.27],
            [x, ys[1], z - 0.27],
            0.24,
            "metal_grey",
            6.15,
        );
        let mut js = vec![ys[0] + 0.2];
        js.extend(cross_y.iter().copied());
        for &y in &js {
            let blocked = SOLIDS.iter().any(|&[x0, y0, x1, y1]| {
                x0 - 0.2 < x && x < x1 + 0.2 && y0 - 0.2 < y && y < y1 + 0.2
            });
            if blocked {
                continue;
            }
            let z0 = K::foot(&mut b, [x, y, Z0], DIRTY, 0.5, 0.16);
            b.ibeam(
                [x, y, z0],
                [x, y, z - 0.40],
                0.20,
                0.20,
                DIRTY,
                0.016,
                [0.0, 1.0, 0.0],
                None,
            );
            for s in [-1.0f32, 1.0] {
                b.angle(
                    [x, y + s * 0.1, z - 1.5],
                    [x, y + s * 1.2, z - 0.42],
                    0.08,
                    DIRTY,
                    0.010,
                    [0.0, 0.0, 1.0],
                    None,
                );
            }
        }
    }
    for pair_y in cross_y.windows(2) {
        let (a, c) = (pair_y[0], pair_y[1]);
        for pair_x in NS_LINES.windows(2) {
            let (x0, x1) = (pair_x[0], pair_x[1]);
            let k = r.random();
            if k < 0.55 {
                b.angle(
                    [x0 + 0.15, a + 0.15, z - 0.28],
                    [x1 - 0.15, c - 0.15, z - 0.28],
                    0.09,
                    DIRTY,
                    0.010,
                    [0.0, 0.0, 1.0],
                    None,
                );
                b.angle(
                    [x1 - 0.15, a + 0.15, z - 0.31],
                    [x0 + 0.15, c - 0.15, z - 0.31],
                    0.09,
                    DIRTY,
                    0.010,
                    [0.0, 0.0, 1.0],
                    None,
                );
            } else if k < 0.8 {
                for t in [0.33f32, 0.67] {
                    b.ibeam(
                        [x0 + 0.12, a + (c - a) * t, z - 0.27],
                        [x1 - 0.12, a + (c - a) * t, z - 0.27],
                        0.12,
                        0.18,
                        DIRTY,
                        0.012,
                        [0.0, 0.0, 1.0],
                        None,
                    );
                }
            }
        }
    }
    // passarelas curtas e tirantes a partir do parapeito
    for &y in cross_y.iter().skip(1).step_by(2) {
        for yy in [y - 0.55, y + 0.55] {
            b.beam(
                [X1 + 0.6, yy, z - 0.12],
                [X1 - 1.9, yy, z - 0.12],
                0.05,
                0.14,
                GALV,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        for x in arange(X1 - 1.85, X1 + 0.55, 0.06) {
            bx(
                &mut b,
                [x - 0.003, y - 0.53, z - 0.09],
                [x + 0.003, y + 0.53, z - 0.05],
                GALV,
            );
        }
        for yy in [y - 0.55, y + 0.55] {
            for x in [X1 + 0.4, X1 - 0.7, X1 - 1.85] {
                cyl0(&mut b, [x, yy, z - 0.05], [x, yy, z + 1.0], 0.022, GALV, 8);
            }
            for h in [0.5f32, 1.0] {
                cyl0(
                    &mut b,
                    [X1 + 0.4, yy, z + h],
                    [X1 - 1.85, yy, z + h],
                    0.022,
                    GALV,
                    8,
                );
            }
        }
    }
    // vigas tubulares que correm para oeste sobre a casa de máquinas, e seus postes
    for (y, x0, x1, s) in [
        (-104.0f32, -82.0f32, -65.3f32, 0.20f32),
        (-94.4, -56.5, X1 + 0.95, 0.22),
        (-100.55, -54.0, X1 + 0.95, 0.16),
    ] {
        tube_beam(
            &mut b,
            [x0, y, z - 0.1],
            [x1, y, z - 0.1],
            s,
            "metal_grey",
            6.15,
        );
        if x1 < -60.0 {
            for x in [x0 + 0.4, x1 - 0.3] {
                let mut top = Z0;
                for &[bx0, by0, bx1, by1, bz] in ROOFS.iter() {
                    if bx0 < x && x < bx1 && by0 < y && y < by1 {
                        top = bz;
                    }
                }
                b.beam(
                    [x, y, top],
                    [x, y, z - 0.2],
                    0.14,
                    0.14,
                    DIRTY,
                    [0.0, 1.0, 0.0],
                    0.01,
                    None,
                );
                bxv(
                    &mut b,
                    [x - 0.22, y - 0.22, top],
                    [x + 0.22, y + 0.22, top + 0.03],
                    DIRTY,
                    0.0,
                );
            }
        }
    }
    b.obj("tr_steel", coll, None);
}

// ================================================================ layout
fn center_of(q: &[f32]) -> Mat4 {
    Mat4::t((q[0] + q[2]) / 2.0, (q[1] + q[3]) / 2.0, Z0)
}

fn wd(q: &[f32]) -> (f32, f32) {
    (round3(q[2] - q[0]), round3(q[3] - q[1]))
}

/// Tudo o que se reconhece nos frames de referência.
pub fn hero(coll: &mut Collection) {
    register_kinds();
    put(coll, "tr_tank", Mat4::tv(TANK), 1, json!({}));
    // fileira frontal de ventiladores ao longo do parapeito sul
    let (cx, cy) = (-67.45f32, -126.35f32);
    let fan_x = [-60.5f32, -65.3, -70.0, -74.7];
    let fans: Vec<[f32; 3]> = fan_x
        .iter()
        .map(|&x| [round2(x - cx), -0.15, 2.05])
        .collect();
    put(
        coll,
        "tr_deck",
        Mat4::t(cx, cy, Z0),
        1,
        json!({
            "w": 20.3, "d": 4.5, "h": 3.65, "sh": 0.95,
            "sides": "llll", "fans": fans_json(&fans)
        }),
    );
    // banco de ventiladores à esquerda do tanque, repetido uma vez mais a oeste
    let mut fans_bank: Vec<[f32; 3]> = Vec::new();
    for x in [-4.0f32, 0.0, 4.0] {
        for y in [-2.35f32, 2.4] {
            fans_bank.push([x, y, 1.6]);
        }
    }
    for (x, s) in [(-70.85f32, 0.0f32), (-85.4, 180.0)] {
        put(
            coll,
            "tr_deck",
            Mat4::t(x, -117.9, Z0).mul(Mat4::r(s, 2)),
            2,
            json!({
                "w": 12.8, "d": 9.7, "h": 3.45, "sh": 0.80,
                "sides": "llll", "fans": fans_json(&fans_bank)
            }),
        );
    }
    let q = &ROOFS[8];
    let cx = (q[0] + q[2]) / 2.0;
    let cy = (q[1] + q[3]) / 2.0;
    let (w, d) = wd(q);
    let fans8: Vec<[f32; 3]> = [-54.2f32, -58.95, -63.7]
        .iter()
        .map(|&x| [round2(x - cx), round2(-105.85 - cy), 2.0])
        .collect();
    put(
        coll,
        "tr_deck",
        center_of(q),
        3,
        json!({
            "w": w, "d": d, "h": q[4] - Z0, "sh": 0.85,
            "sides": "lrlr", "fans": fans_json(&fans8)
        }),
    );
    let q = &ROOFS[9];
    let cx = (q[0] + q[2]) / 2.0;
    let cy = (q[1] + q[3]) / 2.0;
    let (w, d) = wd(q);
    let fans9 = vec![[round2(-63.0 - cx), round2(-98.8 - cy), 1.55]];
    put(
        coll,
        "tr_deck",
        center_of(q),
        4,
        json!({
            "w": w, "d": d, "h": q[4] - Z0, "sh": 0.50,
            "sides": "rllr", "fans": fans_json(&fans9), "blades": 8
        }),
    );
    // torre de resfriamento comprida: uma fileira de aberturas com malha, grade grossa + aros no lado leste
    let q = &ROOFS[5];
    let cx = (q[0] + q[2]) / 2.0;
    let cy = (q[1] + q[3]) / 2.0;
    let (w, d) = wd(q);
    let fans5: Vec<[f32; 3]> = [
        (-80.85f32, -86.75f32, 1.6f32),
        (-80.85, -83.1, 1.6),
        (-80.85, -79.45, 1.6),
        (-80.85, -75.8, 1.6),
        (-80.5, -71.2, 2.6),
    ]
    .iter()
    .map(|&(x, y, r)| [round2(x - cx), round2(y - cy), r])
    .collect();
    put(
        coll,
        "tr_deck",
        center_of(q),
        5,
        json!({
            "w": w, "d": d, "h": q[4] - Z0, "sh": 0.16,
            "sides": "mmrr", "guard": true, "hoops": "X",
            "blade_mat": "metal_black", "fans": fans_json(&fans5)
        }),
    );
    put(
        coll,
        "cooling_tower",
        Mat4::t(-80.6, -63.2, Z0),
        6,
        json!({
            "w": 8.2, "d": 7.6, "h": 6.2, "fan_r": 2.6,
            "frame": "cage", "intake": "xy", "guard": true
        }),
    );
    let q = &ROOFS[6];
    let (w, d) = wd(q);
    put(
        coll,
        "cooling_tower",
        center_of(q),
        7,
        json!({
            "w": w, "d": d, "h": 4.2, "fan_r": 2.45,
            "fan_at": [0.0, 2.2], "frame": "cage", "intake": "y", "guard": true
        }),
    );
    let q = &ROOFS[7];
    let (w, d) = wd(q);
    put(
        coll,
        "cooling_tower",
        center_of(q),
        8,
        json!({
            "w": w, "d": d, "h": 4.8, "fan_r": 2.2,
            "fan_at": [0.0, 2.0], "frame": "cage", "intake": "y", "guard": true
        }),
    );
    // carcaças
    for (k, seed, sides) in [
        (0usize, 1i64, "prrr"),
        (1, 2, "rrrr"),
        (2, 3, "rrrl"),
        (3, 4, "rrpr"),
        (4, 5, "pppp"),
    ] {
        let q = &ROOFS[k];
        let (w, d) = wd(q);
        put(
            coll,
            "tr_box",
            center_of(q),
            seed,
            json!({
                "w": w, "d": d, "h": round3(q[4] - Z0 - 0.05),
                "sides": sides, "skid": k != 0
            }),
        );
    }
    // mastros
    put(
        coll,
        "lattice_mast",
        Mat4::tv(MAST1),
        1,
        json!({
            "h": 29.5, "w": 2.3, "panels": 0, "drums": 0,
            "taper": 0.86, "steel_mat": LATTICE
        }),
    );
    put(
        coll,
        "lattice_mast",
        Mat4::tv(MAST1).mul(Mat4::r(45.0, 2)),
        3,
        json!({
            "h": 28.5, "w": 1.35, "panels": 0, "drums": 0,
            "taper": 0.86, "ladder": false, "steel_mat": LATTICE
        }),
    );
    put(coll, "tr_mastgear", Mat4::IDENTITY, 1, json!({}));
    put(
        coll,
        "lattice_mast",
        Mat4::tv(MAST2),
        2,
        json!({"h": 24.0, "w": 1.2, "panels": 9, "drums": 5, "taper": 0.8}),
    );
}

/// Chapas corrugadas e pequenas unidades sobre a laje nervurada e as carcaças baixas.
pub fn ribbed_slab(coll: &mut Collection) {
    let mut b = Builder::new("tr_ribs");
    let mut r = rng("tr_ribs");
    let q = &ROOFS[3];
    let (x0, y0, x1, _y1, z) = (q[0], q[1], q[2], q[3], q[4]);
    let _ = x0;
    let _ = x1;
    let _ = _y1;
    for k in 0..24 {
        let x = -60.6 + k as f32 * 0.1;
        bx(
            &mut b,
            [x, y0 + 0.3, z + 0.012],
            [x + 0.05, y0 + 3.1, z + 0.055],
            GALV,
        );
    }
    bx(
        &mut b,
        [-60.7, y0 + 0.25, z + 0.006],
        [-58.15, y0 + 3.15, z + 0.02],
        GALV,
    );
    for (x, y, s) in [(-60.2f32, -76.2f32, 1.0f32), (-58.9, -78.2, 0.7)] {
        bxv(
            &mut b,
            [x - 0.8 * s, y - 0.6 * s, z],
            [x + 0.8 * s, y + 0.6 * s, z + 0.55 * s],
            WHITE,
            0.02,
        );
        bxv(
            &mut b,
            [x - 0.85 * s, y - 0.65 * s, z + 0.55 * s],
            [x + 0.85 * s, y + 0.65 * s, z + 0.60 * s],
            GALV,
            0.01,
        );
        cyl0(
            &mut b,
            [x, y, z + 0.6 * s],
            [x, y, z + 0.72 * s],
            0.34 * s,
            "metal_dark",
            20,
        );
        K::guard(&mut b, 0.33 * s, z + 0.73 * s, GALV, 5, 8, 0.006);
    }
    for _ in 0..7 {
        let x = [-72.8f32, -71.0][r.choice(2)];
        let y = r.uniform(-91.0, -85.0);
        let zz = ROOFS[1][4];
        let top = zz + r.uniform(0.3, 0.9);
        cyl0(&mut b, [x, y, zz], [x, y, top], 0.07, GALV, 10);
    }
    b.obj("tr_ribs", coll, None);
    put(
        coll,
        "turbine",
        Mat4::t(-53.75, -86.2, ROOFS[4][4]),
        1,
        json!({"r": 0.5, "h": 1.15}),
    );
    put(
        coll,
        "vent_mushroom",
        Mat4::t(-55.3, -88.6, ROOFS[4][4]),
        1,
        json!({"r": 0.55, "h": 0.8}),
    );
    put(
        coll,
        "vent_mushroom",
        Mat4::t(-61.9, -91.4, ROOFS[2][4]),
        1,
        json!({"r": 0.55, "h": 0.8}),
    );
    put0(coll, "vent_goose", Mat4::t(-63.9, -94.6, ROOFS[2][4]), 1);
    put0(
        coll,
        "elec_box",
        Mat4::t(-60.2, -94.9, ROOFS[2][4]).mul(Mat4::r(90.0, 2)),
        1,
    );
    put0(coll, "condenser", Mat4::t(-64.6, -91.0, ROOFS[2][4]), 1);
    put0(coll, "condenser", Mat4::t(-72.6, -98.9, ROOFS[0][4]), 1);
    put0(coll, "condenser", Mat4::t(-72.6, -100.4, ROOFS[0][4]), 1);
    put0(
        coll,
        "skylight_ridge",
        Mat4::t(-74.9, -103.4, ROOFS[0][4]),
        1,
    );
    put0(
        coll,
        "exhaust_hood",
        Mat4::t(-72.3, -106.6, ROOFS[0][4]).mul(Mat4::r(90.0, 2)),
        1,
    );
    put(
        coll,
        "vent_goose",
        Mat4::t(-75.6, -108.2, ROOFS[0][4]).mul(Mat4::r(180.0, 2)),
        1,
        json!({"r": 0.2, "h": 1.2}),
    );
    let zr = ROOFS[0][4] + 0.2;
    K::railing(
        coll,
        &[
            [-80.4, -109.45, zr],
            [-70.45, -109.45, zr],
            [-70.45, -96.55, zr],
        ],
        1.05,
        31,
        false,
        0.0,
        1.5,
        false,
        GALV,
        0.024,
    );
}

/// Tubulação herói: o par de pórticos, o L com ponta aberta, coletores ao longo da planta, com suportes.
pub fn pipes(coll: &mut Collection) {
    let mut b = Builder::new("tr_pipes");
    // par de pórticos: sobe na fileira B, passa sobre as carcaças, desce ao lado do mastro
    for (x, q, y0, y1, zt, ins) in [
        (-59.75f32, 0.165f32, -110.0f32, -100.9f32, 132.85f32, false),
        (-58.95, 0.30, -110.0, -101.0, 132.70, true),
        (-58.42, 0.085, -109.8, -101.3, 132.55, false),
    ] {
        let bend = if q > 0.1 { 0.75 } else { 0.4 };
        K::pipe(
            &mut b,
            &[[x, y0, 121.2], [x, y0, zt], [x, y1, zt], [x, y1, Z0 + 0.05]],
            q,
            if ins { "kit_insul" } else { GALV },
            20,
            2.6,
            Some(bend),
            ins,
        );
        for y in [y0, y1] {
            K::flange(&mut b, [x, y, 127.4], [0.0, 0.0, 1.0], q, GALV, 0.03, 18, 8);
            K::flange(
                &mut b,
                [x, y, Z0 + 0.10],
                [0.0, 0.0, 1.0],
                q,
                "metal_dark",
                0.03,
                18,
                8,
            );
        }
    }
    K::valve(
        &mut b,
        [-58.95, -101.0, 125.1],
        [0.0, 0.0, 1.0],
        0.24,
        "metal_dark",
        "metal_rust",
        [1.0, -0.3, 0.0],
    );
    K::valve(
        &mut b,
        [-59.75, -100.9, 124.0],
        [0.0, 0.0, 1.0],
        0.15,
        "metal_dark",
        "metal_rust",
        [-1.0, -0.3, 0.0],
    );
    for y in [-110.35f32, -100.55] {
        for x in [-60.3f32, -58.0] {
            let z0 = K::foot(&mut b, [x, y, Z0], DIRTY, 0.45, 0.16);
            b.ibeam(
                [x, y, z0],
                [x, y, 132.3],
                0.16,
                0.16,
                DIRTY,
                0.014,
                [0.0, 0.0, 1.0],
                None,
            );
        }
        for z in [124.6f32, 128.4, 132.2] {
            b.ibeam(
                [-60.45, y, z],
                [-57.85, y, z],
                0.14,
                0.16,
                DIRTY,
                0.012,
                [0.0, 0.0, 1.0],
                None,
            );
        }
        K::xbrace(
            &mut b,
            [-60.3, y, 124.8],
            [-58.0, y, 124.8],
            [-58.0, y, 128.2],
            [-60.3, y, 128.2],
            0.07,
            DIRTY,
            false,
            true,
            None,
        );
        K::xbrace(
            &mut b,
            [-60.3, y, 128.6],
            [-58.0, y, 128.6],
            [-58.0, y, 132.0],
            [-60.3, y, 132.0],
            0.07,
            DIRTY,
            false,
            true,
            None,
        );
    }
    for y in arange64(-109.2, -101.6, 1.9) {
        b.beam(
            [-60.0, y, 132.38],
            [-58.3, y, 132.38],
            0.06,
            0.06,
            GALV,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        for (x, q, zt) in [(-59.75f32, 0.165f32, 132.85f32), (-58.95, 0.30, 132.70)] {
            K::torus(
                &mut b,
                [0.0, 0.0, 0.0],
                q * 1.04,
                0.014,
                "metal_dark",
                16,
                5,
                Some(Mat4::t(x, y, zt).mul(Mat4::r(90.0, 0))),
            );
        }
    }
    // o L: pela frente da fileira B na altura do parapeito, cotovelo para o tanque, ponta flangeada aberta
    let lp = [
        [-60.6, -111.25, 122.0],
        [-60.6, -111.25, 126.55],
        [-54.0, -111.25, 126.55],
        [-54.0, -114.65, 126.45],
    ];
    K::pipe(&mut b, &lp, 0.25, GALV, 20, 2.6, Some(0.62), false);
    K::flange(&mut b, lp[3], [0.0, -1.0, 0.0], 0.25, GALV, 0.035, 18, 8);
    cyl0(
        &mut b,
        [-54.0, -114.70, 126.45],
        [-54.0, -114.71, 126.45],
        0.21,
        DARK,
        16,
    );
    K::flange(
        &mut b,
        [-57.4, -111.25, 126.55],
        [1.0, 0.0, 0.0],
        0.25,
        GALV,
        0.03,
        18,
        8,
    );
    K::pipe(
        &mut b,
        &[
            [-60.0, -110.85, 121.4],
            [-60.0, -110.85, 126.0],
            [-53.0, -110.85, 126.0],
            [-53.0, -110.85, 121.3],
        ],
        0.09,
        GALV,
        12,
        2.6,
        Some(0.3),
        false,
    );
    for x in [-59.2f32, -54.9] {
        let z0 = K::foot(&mut b, [x, -111.05, Z0], DIRTY, 0.4, 0.16);
        b.ibeam(
            [x, -111.05, z0],
            [x, -111.05, 125.85],
            0.14,
            0.14,
            DIRTY,
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
        b.beam(
            [x, -111.6, 125.86],
            [x, -110.5, 125.86],
            0.12,
            0.10,
            DIRTY,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let z0 = K::foot(&mut b, [-54.0, -113.9, Z0], DIRTY, 0.4, 0.16);
    b.ibeam(
        [-54.0, -113.9, z0],
        [-54.0, -113.9, 126.05],
        0.12,
        0.12,
        DIRTY,
        0.012,
        [0.0, 0.0, 1.0],
        None,
    );
    b.beam(
        [-54.4, -113.9, 126.12],
        [-53.6, -113.9, 126.12],
        0.1,
        0.12,
        DIRTY,
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
    bxv(
        &mut b,
        [-61.2, -112.4, Z0],
        [-60.0, -111.1, Z0 + 1.6],
        "metal_grey",
        0.04,
    );
    cyl0(
        &mut b,
        [-60.6, -112.6, Z0 + 0.75],
        [-60.6, -113.5, Z0 + 0.75],
        0.32,
        "metal_green",
        20,
    );
    bxv(
        &mut b,
        [-61.1, -113.7, Z0],
        [-60.1, -111.0, Z0 + 0.25],
        "concrete_dirty",
        0.03,
    );
    // coletores gêmeos a oeste das carcaças, sobre postes
    for (y, q) in [(-97.35f32, 0.15f32), (-97.85, 0.12)] {
        K::pipe(
            &mut b,
            &[
                [-85.5, y, 120.9],
                [-85.5, y, 125.95],
                [-66.0, y, 125.95],
                [-66.0, y, 122.4],
            ],
            q,
            GALV,
            14,
            2.6,
            Some(0.45),
            false,
        );
    }
    for x in [-84.5f32, -81.4, -69.0] {
        b.ibeam(
            [x, -97.6, Z0],
            [x, -97.6, 125.72],
            0.12,
            0.12,
            DIRTY,
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
        b.beam(
            [x, -98.2, 125.74],
            [x, -97.0, 125.74],
            0.10,
            0.08,
            DIRTY,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for x in [-79.2f32, -76.7, -71.4] {
        b.beam(
            [x, -97.6, 122.6],
            [x, -97.6, 125.72],
            0.09,
            0.09,
            DIRTY,
            [0.0, 1.0, 0.0],
            0.0,
            None,
        );
        b.beam(
            [x, -98.2, 125.74],
            [x, -97.0, 125.74],
            0.10,
            0.08,
            DIRTY,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    // coletor longo a oeste da torre de resfriamento, sobre a borda do convés
    K::pipe(
        &mut b,
        &[
            [-84.9, -96.0, 121.0],
            [-84.9, -96.0, 127.35],
            [-84.9, -60.0, 127.35],
            [-84.9, -60.0, 121.0],
        ],
        0.16,
        GALV,
        16,
        2.6,
        Some(0.6),
        false,
    );
    for y in [-87.5f32, -80.8, -73.6] {
        b.beam(
            [-84.9, y, 125.6],
            [-84.9, y, 127.2],
            0.10,
            0.10,
            DIRTY,
            [0.0, 1.0, 0.0],
            0.0,
            None,
        );
    }
    // tubos principais de piso na vala entre os aros e o aço
    for (k, (x, q)) in [(-75.45f32, 0.14f32), (-75.0, 0.14), (-74.62, 0.09)]
        .into_iter()
        .enumerate()
    {
        K::pipe(
            &mut b,
            &[
                [x, -94.5 + k as f32 * 0.3, Z0 + 0.55],
                [x, -62.5, Z0 + 0.55],
            ],
            q,
            if k == 0 { "kit_insul" } else { GALV },
            14,
            2.6,
            None,
            k == 0,
        );
    }
    for y in arange(-93.5, -63.0, 2.4) {
        b.beam(
            [-75.8, y, Z0 + 0.34],
            [-74.35, y, Z0 + 0.34],
            0.12,
            0.08,
            DIRTY,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        for x in [-75.7f32, -74.45] {
            b.beam(
                [x, y, Z0],
                [x, y, Z0 + 0.32],
                0.07,
                0.07,
                DIRTY,
                [0.0, 1.0, 0.0],
                0.0,
                None,
            );
        }
    }
    b.obj("tr_pipes", coll, None);
    let f = Z0;
    K::pipe_run(
        coll,
        &[
            [-52.9, -123.6, f + 0.28],
            [-64.0, -123.6, f + 0.28],
            [-64.0, -111.2, f + 0.28],
            [-69.2, -111.2, f + 0.28],
            [-69.2, -94.9, f + 0.28],
        ],
        0.085,
        3,
        41,
        None,
        Some(f),
        GALV,
        true,
        false,
    );
    K::pipe_run(
        coll,
        &[[-53.1, -113.0, f + 0.35], [-53.1, -123.2, f + 0.35]],
        0.11,
        2,
        42,
        None,
        Some(f),
        GALV,
        true,
        false,
    );
    K::pipe_run(
        coll,
        &[
            [-60.2, -88.2, f + 0.5],
            [-60.2, -84.6, f + 0.5],
            [-63.6, -84.6, f + 0.5],
            [-63.6, -74.2, f + 0.5],
        ],
        0.10,
        3,
        43,
        None,
        Some(f),
        GALV,
        true,
        true,
    );
    K::pipe_run(
        coll,
        &[[-57.35, -95.0, f + 0.3], [-57.35, -64.0, f + 0.3]],
        0.07,
        3,
        44,
        None,
        Some(f),
        GALV,
        true,
        false,
    );
    K::pipe_run(
        coll,
        &[
            [-78.6, -111.3, f + 0.4],
            [-95.6, -111.3, f + 0.4],
            [-95.6, -62.0, f + 0.4],
        ],
        0.12,
        3,
        45,
        None,
        Some(f),
        GALV,
        true,
        true,
    );
    K::pipe_run(
        coll,
        &[[-52.6, -101.9, 123.7], [-59.6, -101.9, 123.7]],
        0.07,
        2,
        46,
        None,
        Some(f),
        GALV,
        true,
        false,
    );
}

pub fn ducts(coll: &mut Collection) {
    let f = Z0;
    K::duct_run(
        coll,
        &[
            [-68.2, -103.0, f + 1.0],
            [-68.2, -95.2, f + 1.0],
            [-67.0, -93.0, f + 1.0],
            [-67.0, -76.5, f + 1.0],
        ],
        1.15,
        0.8,
        51,
        Some(f),
        GALV,
    );
    K::duct_run(
        coll,
        &[
            [-86.8, -108.0, f + 1.5],
            [-86.8, -92.0, f + 1.5],
            [-90.5, -92.0, f + 1.5],
            [-90.5, -62.0, f + 1.5],
        ],
        1.4,
        1.0,
        52,
        Some(f),
        GALV,
    );
    K::duct_run(
        coll,
        &[
            [-72.2, -82.5, f + 0.9],
            [-72.2, -70.5, f + 0.9],
            [-72.2, -70.5, f + 3.4],
        ],
        1.0,
        0.75,
        53,
        Some(f),
        GALV,
    );
    K::duct_run(
        coll,
        &[
            [-58.6, -72.4, f + 0.9],
            [-58.6, -62.0, f + 0.9],
            [-64.0, -59.0, f + 0.9],
            [-76.0, -59.0, f + 0.9],
        ],
        1.1,
        0.8,
        54,
        Some(f),
        GALV,
    );
    K::cable_run(
        coll,
        &[
            [-55.0, -100.2, f + 0.03],
            [-57.6, -102.4, f + 0.03],
            [-67.9, -102.6, f + 0.03],
        ],
        0.016,
        9,
        55,
        false,
        0.4,
    );
    K::cable_run(
        coll,
        &[
            [-54.6, -95.9, f + 0.25],
            [-54.6, -92.2, f + 0.25],
            [-58.2, -92.2, f + 0.25],
            [-58.2, -84.2, f + 0.25],
        ],
        0.016,
        12,
        56,
        true,
        0.45,
    );
    K::cable_run(
        coll,
        &[
            [-52.6, -121.0, f + 0.03],
            [-56.0, -123.6, f + 0.03],
            [-63.8, -124.0, f + 0.03],
        ],
        0.016,
        6,
        57,
        false,
        0.5,
    );
    K::cable_run(
        coll,
        &[[-76.3, -95.2, f + 0.25], [-76.3, -62.0, f + 0.25]],
        0.016,
        10,
        58,
        true,
        0.45,
    );
}

/// Pratos sobre postes acima da sala de máquinas B e a oeste da torre comprida.
pub fn left_masts(coll: &mut Collection) {
    let mut b = Builder::new("tr_leftmast");
    let zb_roof = ROOFS[0][4];
    let entries = [
        (
            (-78.2f64, -95.2, 120.5),
            (0.35f64, -1.1),
            131.0f64,
            0.95f64,
            -62.0f64,
        ),
        ((-79.6, -105.0, 122.60), (0.3, -0.9), 131.4, 0.85, -50.0),
        ((-88.6, -78.4, 120.5), (0.3, -0.8), 128.0, 0.9, -35.0),
    ];
    for ((x64, y64, zb64), (dx64, dy64), z64, r64, az64) in entries {
        let (x, y, zb) = (x64 as f32, y64 as f32, zb64 as f32);
        let (dx, dy) = (dx64 as f32, dy64 as f32);
        let (z, r, az) = (z64 as f32, r64 as f32, az64 as f32);
        cyl0(&mut b, [x, y, zb], [x, y, z + 1.3], 0.11, GALV, 14);
        bxv(
            &mut b,
            [x - 0.3, y - 0.3, zb],
            [x + 0.3, y + 0.3, zb + 0.05],
            DIRTY,
            0.01,
        );
        for k in 0..3 {
            let p = K::p_at(k as f32 * 120.0 + 90.0, 1.0, 0.0);
            cyl0(
                &mut b,
                [x, y, zb + (z - zb) * 0.55],
                [x + p[0], y + p[1], zb + 0.05],
                0.045,
                GALV,
                10,
            );
            bxv(
                &mut b,
                [x + p[0] - 0.15, y + p[1] - 0.15, zb],
                [x + p[0] + 0.15, y + p[1] + 0.15, zb + 0.06],
                "concrete_dirty",
                0.01,
            );
        }
        let axis = [x, y];
        microwave_drum(&mut b, [x + dx, y + dy, z], r, az, axis);
        microwave_drum(
            &mut b,
            [x - 0.6, y + 0.5, z - 1.7],
            r * 0.5,
            az + 150.0,
            axis,
        );
        antenna_panel(
            &mut b,
            [x + 0.25, y + 0.55, z - 0.6],
            [x + 0.25, y + 0.55, z + 1.4],
            0.3,
            0.14,
            60.0,
            axis,
        );
        for k in 0..6 {
            let qs = arange64(zb64 + 0.1, z64 - 0.3 * k as f64, 1.2);
            let pts: Vec<V3> = qs
                .into_iter()
                .map(|q| [x + 0.12 * (k as f32).cos(), y + 0.12 * (k as f32).sin(), q])
                .collect();
            if pts.len() >= 2 {
                b.tube(&pts, 0.016, "rubber_black", 5, Some(0.2), true, None);
            }
        }
    }
    // tambor sobre suporte de quatro pernas
    let (x, y) = (-75.0f32, -98.3f32);
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            b.beam(
                [x + sx * 0.85, y + sy * 0.85, zb_roof],
                [x + sx * 0.45, y + sy * 0.45, zb_roof + 2.5],
                0.08,
                0.08,
                GALV,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
    for (zz, e) in [(zb_roof + 1.2, 0.66f32), (zb_roof + 2.45, 0.46)] {
        let pairs = [
            ((-e, -e), (e, -e)),
            ((e, -e), (e, e)),
            ((e, e), (-e, e)),
            ((-e, e), (-e, -e)),
        ];
        for (p, q) in pairs {
            b.beam(
                [x + p.0, y + p.1, zz],
                [x + q.0, y + q.1, zz],
                0.06,
                0.06,
                GALV,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
    K::lathe(
        &mut b,
        &[
            (0.0, 2.5),
            (0.62, 2.5),
            (0.95, 2.75),
            (0.95, 3.45),
            (0.98, 3.45),
            (0.98, 3.52),
            (0.6, 3.68),
            (0.0, 3.74),
        ],
        "kit_radome",
        36,
        Some(Mat4::t(x, y, zb_roof)),
    );
    b.obj("tr_leftmast", coll, None);
}

fn walk(b: &mut Builder, p0_2d: [f32; 2], p1_2d: [f32; 2], w: f32, z: f32, rail: &str) {
    let p0 = [p0_2d[0], p0_2d[1], z];
    let p1 = [p1_2d[0], p1_2d[1], z];
    let (m, l) = frame(p0, p1, [0.0, 0.0, 1.0]);
    for s in [-1.0f32, 1.0] {
        bxm(
            b,
            [s * w / 2.0 - 0.02, -0.16, 0.0],
            [s * w / 2.0 + 0.02, 0.03, l],
            GALV,
            0.0,
            m,
        );
        let side_char = if s < 0.0 { 'l' } else { 'r' };
        if rail.contains(side_char) {
            for t in arange(0.1, l, 1.6) {
                cyl0(
                    b,
                    m.point([s * w / 2.0, 0.0, t]),
                    m.point([s * w / 2.0, 1.05, t]),
                    0.024,
                    GALV,
                    8,
                );
            }
            for h in [0.52f32, 1.05] {
                cyl0(
                    b,
                    m.point([s * w / 2.0, h, 0.05]),
                    m.point([s * w / 2.0, h, l - 0.05]),
                    0.024,
                    GALV,
                    8,
                );
            }
        }
    }
    for x in arange(-w / 2.0 + 0.04, w / 2.0, 0.045) {
        bxm(
            b,
            [x - 0.0025, -0.035, 0.0],
            [x + 0.0025, 0.0, l],
            DIRTY,
            0.0,
            m,
        );
    }
    for t in arange(0.06, l, 0.13) {
        bxm(
            b,
            [-w / 2.0, -0.012, t - 0.004],
            [w / 2.0, -0.003, t + 0.004],
            DIRTY,
            0.0,
            m,
        );
    }
    for t in arange(0.4, l, 2.2) {
        for s in [-1.0f32, 1.0] {
            let q = m.point([s * w / 2.0 * 0.9, -0.16, t]);
            if q[2] - Z0 > 0.25 {
                b.beam(
                    [q[0], q[1], Z0],
                    q,
                    0.06,
                    0.06,
                    DIRTY,
                    [0.0, 1.0, 0.0],
                    0.0,
                    None,
                );
                bx(
                    b,
                    [q[0] - 0.1, q[1] - 0.1, Z0],
                    [q[0] + 0.1, q[1] + 0.1, Z0 + 0.03],
                    "rubber_black",
                );
            }
        }
    }
}

/// Passarelas galvanizadas enfiadas entre a planta, com guardas, degraus e escadas.
pub fn walkways(coll: &mut Collection) {
    let mut b = Builder::new("tr_walk");
    walk(
        &mut b,
        [-68.75, -95.0],
        [-68.75, -62.0],
        0.9,
        Z0 + 2.35,
        "lr",
    );
    walk(&mut b, [-76.8, -93.9], [-69.5, -93.9], 0.9, Z0 + 0.55, "r");
    walk(&mut b, [-53.4, -83.3], [-53.4, -76.2], 0.9, Z0 + 0.6, "l");
    walk(&mut b, [-62.6, -112.6], [-53.0, -112.6], 0.8, Z0 + 0.5, "");
    walk(
        &mut b,
        [-79.0, -111.9],
        [-65.2, -111.9],
        0.8,
        Z0 + 1.1,
        "lr",
    );
    b.obj("tr_walk", coll, None);
    K::ladder(
        coll,
        [-69.95, -100.0, Z0],
        [-69.95, -100.0, ROOFS[0][4] + 0.2],
        false,
        [1.0, 0.0, 0.0],
        61,
        GALV,
        0.9,
    );
    K::ladder(
        coll,
        [-68.75, -95.3, Z0],
        [-68.75, -95.3, Z0 + 2.4],
        false,
        [0.0, -1.0, 0.0],
        62,
        GALV,
        0.9,
    );
    K::ladder(
        coll,
        [-57.0, -127.2, Z0],
        [-57.0, -127.2, Z0 + 3.7],
        false,
        [1.0, 0.0, 0.0],
        63,
        GALV,
        0.9,
    );
    K::ladder(
        coll,
        [-80.5, -88.95, Z0],
        [-80.5, -88.95, 125.7],
        true,
        [0.0, -1.0, 0.0],
        64,
        GALV,
        0.9,
    );
}

/// Treliça de aço profunda ao norte da torre comprida e entre os tubos N-S.
pub fn trusswork(coll: &mut Collection) {
    let z = STEEL_Z;
    K::truss(
        coll,
        [NS_LINES[0], -93.0, z - 0.42],
        [NS_LINES[0], -60.0, z - 0.42],
        1.5,
        71,
        DIRTY,
        0.16,
    );
    K::truss(
        coll,
        [NS_LINES[2], -93.0, z - 0.42],
        [NS_LINES[2], -74.0, z - 0.42],
        1.2,
        72,
        DIRTY,
        0.16,
    );
    for (k, y) in [-60.4f32, -57.2].into_iter().enumerate() {
        K::truss(
            coll,
            [-96.5, y, 130.2],
            [-72.0, y, 130.2],
            1.9,
            73 + k as i64,
            DIRTY,
            0.16,
        );
    }
    let mut b = Builder::new("tr_bent");
    for x in [-96.0f32, -88.0, -80.2, -72.4] {
        for y in [-60.4f32, -57.2] {
            let z0 = K::foot(&mut b, [x, y, Z0], DIRTY, 0.55, 0.16);
            b.ibeam(
                [x, y, z0],
                [x, y, 130.1],
                0.24,
                0.24,
                DIRTY,
                0.018,
                [0.0, 0.0, 1.0],
                None,
            );
        }
        b.ibeam(
            [x, -60.4, 130.0],
            [x, -57.2, 130.0],
            0.18,
            0.22,
            DIRTY,
            0.014,
            [0.0, 0.0, 1.0],
            None,
        );
        for (q0, q1) in [(121.2f32, 125.6f32), (125.8, 129.8)] {
            K::xbrace(
                &mut b,
                [x, -60.4, q0],
                [x, -57.2, q0],
                [x, -57.2, q1],
                [x, -60.4, q1],
                0.09,
                DIRTY,
                false,
                true,
                None,
            );
        }
    }
    b.obj("tr_bent", coll, None);
}

/// Planta fora da janela herói: refletida no vidro, sombreia, visível nas bordas do movimento.
pub fn fill(coll: &mut Collection) {
    register_kinds();
    for (x, y, rot, seed) in [
        (-90.6f32, -101.5f32, 0.0f32, 1i64),
        (-93.2, -84.5, 90.0, 1),
        (-93.2, -72.5, 90.0, 2),
    ] {
        put(
            coll,
            "chiller_bank",
            Mat4::t(x, y, Z0).mul(Mat4::r(rot, 2)),
            seed,
            json!({"w": 5.4, "d": 3.4, "h": 2.1}),
        );
    }
    put0(coll, "rtu", Mat4::t(-93.5, -94.5, Z0), 1);
    put(
        coll,
        "tr_deck",
        Mat4::t(-86.2, -126.7, Z0),
        1,
        json!({
            "w": 20.3 - 4.0, "d": 4.5, "h": 3.65, "sh": 0.95,
            "sides": "llll",
            "fans": fans_json(&[[-4.75, -0.35, 2.05], [0.0, -0.35, 2.05], [4.75, -0.35, 2.05]])
        }),
    );
    for (x, y, w, d) in [
        (-58.4f32, -54.0f32, 6.0f32, 8.4f32),
        (-58.4, -43.4, 6.0, 8.4),
        (-58.4, -32.4, 6.0, 8.4),
        (-69.5, -50.0, 6.0, 8.4),
    ] {
        put(
            coll,
            "cooling_tower",
            Mat4::t(x, y, Z0),
            9,
            json!({
                "w": w, "d": d, "h": 4.8,
                "frame": "cage", "intake": "xy"
            }),
        );
    }
    put(
        coll,
        "tr_box",
        Mat4::t(-84.5, -45.0, Z0),
        6,
        json!({
            "w": 14.0, "d": 13.0, "h": 5.2,
            "sides": "rrlr", "mat_case": "stucco_grey", "skid": false
        }),
    );
    for (x, y) in [(-88.0f32, -47.5f32), (-81.0, -47.5)] {
        put(
            coll,
            "chiller_bank",
            Mat4::t(x, y, Z0 + 5.22),
            1,
            json!({"w": 5.4, "d": 3.4, "h": 2.1}),
        );
    }
    put(
        coll,
        "stack",
        Mat4::t(-84.5, -40.5, Z0 + 5.22),
        1,
        json!({"r": 0.55, "h": 3.2}),
    );
    for (x, y, rot) in [
        (-70.0f32, -36.0f32, 0.0f32),
        (-74.5, -36.0, 0.0),
        (-70.0, -28.0, 0.0),
        (-74.5, -28.0, 0.0),
        (-94.6, -54.0, 0.0),
        (-94.6, -31.0, 0.0),
    ] {
        put0(
            coll,
            "rtu",
            Mat4::t(x, y, Z0).mul(Mat4::r(rot, 2)),
            if x > -72.0 { 1 } else { 0 },
        );
    }
    put(
        coll,
        "bulkhead",
        Mat4::t(-86.0, -30.5, Z0).mul(Mat4::r(90.0, 2)),
        1,
        json!({"mat_wall": "stucco_grey"}),
    );
    put0(
        coll,
        "sat_dish",
        Mat4::t(-66.2, -57.0, Z0).mul(Mat4::r(40.0, 2)),
        1,
    );
    put0(coll, "whips", Mat4::t(-79.5, -52.6, Z0 + 5.22), 1);
    for (x, y, rot) in [
        (-52.55f32, -93.4f32, 90.0f32),
        (-52.55, -102.6, 90.0),
        (-57.4, -102.7, 0.0),
        (-65.6, -111.0, 0.0),
        (-76.0, -110.6, 180.0),
        (-52.5, -116.5, 90.0),
    ] {
        let seed = ((x * 10.0).abs() as i64) % 2;
        put0(
            coll,
            "elec_box",
            Mat4::t(x, y, Z0).mul(Mat4::r(rot, 2)),
            seed,
        );
    }
    for (x, y, k) in [
        (-62.0f32, -86.6f32, "vent_mushroom"),
        (-70.6, -80.5, "vent_goose"),
        (-57.0, -93.5, "vent_pipe"),
        (-66.3, -112.2, "vent_goose"),
        (-52.4, -119.6, "vent_pipe"),
        (-70.3, -76.4, "turbine"),
    ] {
        put0(coll, k, Mat4::t(x, y, Z0), 1);
    }
}

/// Superfície da cobertura: remendos de piche, faixas sobrepostas, ralos com caixas,
/// poças e lixo.
pub fn floor(coll: &mut Collection) {
    register_kinds();
    let mut b = Builder::new("tr_floor");
    let mut r = rng("tr_floor");
    let [x0, y0, x1, y1] = TW::ROOF_CLEAR;
    for (k, x) in arange(x0 + 0.4, x1, 1.06).into_iter().enumerate() {
        bx(
            &mut b,
            [x - 0.06, y0, Z0 + 0.001],
            [x + 0.06, y1, Z0 + 0.006 + 0.002 * (k % 2) as f32],
            "roof_membrane_grey",
        );
    }
    for k in 0..90 {
        let x = r.uniform(x0 + 1.0, x1 - 1.0);
        let y = r.uniform(y0 + 1.0, -58.0);
        let sx = r.uniform(0.5, 2.8);
        let sy = r.uniform(0.5, 2.4);
        let sz = 0.006 + 0.0012 * (k % 4) as f32;
        let m_opts = [
            "roof_tar",
            "asphalt_patch",
            "roof_silver",
            "roof_membrane_grey",
        ];
        let m = m_opts[r.choice(4)];
        let rot = r.uniform(-5.0, 5.0);
        b.cbox([x, y, Z0 + 0.012], [sx, sy, sz], m, 0.0, rot, None, "");
    }
    for (x, y) in [
        (-53.6f32, -120.6f32),
        (-56.6, -113.2),
        (-61.0, -87.4),
        (-64.6, -123.7),
        (-69.6, -93.5),
        (-82.0, -94.8),
        (-53.4, -94.6),
        (-59.0, -60.8),
    ] {
        K::lathe(
            &mut b,
            &[(0.55, 0.010), (0.30, 0.016)],
            "roof_tar",
            24,
            Some(Mat4::t(x, y, Z0 + 0.008)),
        );
        b.ring(
            [x, y, Z0 + 0.01],
            0.30,
            0.20,
            0.05,
            "metal_dark",
            24,
            None,
            None,
        );
        for a in (0..180).step_by(30) {
            let p = K::p_at(a as f32, 0.19, 0.0);
            b.tube(
                &[
                    [x + p[0], y + p[1], Z0 + 0.05],
                    [x + p[0] * 0.8, y + p[1] * 0.8, Z0 + 0.17],
                    [x - p[0] * 0.8, y - p[1] * 0.8, Z0 + 0.17],
                    [x - p[0], y - p[1], Z0 + 0.05],
                ],
                0.011,
                "metal_dark",
                5,
                Some(0.06),
                true,
                None,
            );
        }
    }
    b.obj("tr_floor", coll, None);
    let avoid = SOLIDS.to_vec();
    K::debris(
        coll,
        &[
            [X0 + 0.3, Y0 + 0.3],
            [X1 - 0.2, Y0 + 0.3],
            [X1 - 0.2, -58.0],
            [X0 + 0.3, -58.0],
        ],
        Z0 + 0.012,
        0.9,
        81,
        0.06,
        &avoid,
    );
    for (k, (i, n)) in [(0usize, 1.4f32), (1, 1.2), (2, 1.4), (3, 1.2), (4, 1.2)]
        .into_iter()
        .enumerate()
    {
        let q = &ROOFS[i];
        K::debris(
            coll,
            &[
                [q[0] + 0.2, q[1] + 0.2],
                [q[2] - 0.2, q[1] + 0.2],
                [q[2] - 0.2, q[3] - 0.2],
                [q[0] + 0.2, q[3] - 0.2],
            ],
            q[4] + 0.012,
            n,
            82 + k as i64,
            0.05,
            &[],
        );
    }
    for (kind_, x, y, rot) in [
        ("pallet", -55.6f32, -112.9f32, 12.0f32),
        ("bucket_junk", -54.6, -119.6, 0.0),
        ("plank_pile", -53.6, -121.7, 78.0),
        ("tarp", -66.0, -87.6, 8.0),
        ("gas_bottle", -59.3, -86.2, 0.0),
        ("crates", -56.0, -93.6, 20.0),
        ("sandbags", -53.2, -96.9, 85.0),
        ("cable_spool", -57.4, -100.9, 0.0),
        ("ac_pad", -66.2, -80.5, 4.0),
        ("bucket_junk", -70.4, -82.0, 40.0),
        ("pallet", -79.0, -94.6, 85.0),
        ("plank_pile", -62.2, -113.2, 5.0),
        ("crates", -66.8, -123.6, 0.0),
        ("cable_spool", -53.5, -110.6, 30.0),
    ] {
        put0(
            coll,
            kind_,
            Mat4::t(x, y, Z0 + 0.02).mul(Mat4::r(rot, 2)),
            1,
        );
    }
}

static REGISTERED: OnceLock<()> = OnceLock::new();

/// Registra os kinds `tr_*` no registry global de `kit_roof` (equivalente aos decoradores
/// `@K.kind` do Python). Idempotente.
pub fn register_kinds() {
    REGISTERED.get_or_init(|| {
        K::register_kind("tr_deck", tr_deck);
        K::register_kind("tr_box", tr_box);
        K::register_kind("tr_tank", tr_tank);
        K::register_kind("tr_pipe_frame", tr_pipe_frame);
        K::register_kind("tr_mastgear", tr_mastgear);
    });
}

/// Contrato de `assets::build`. O script original não usa parâmetros nem seed externos.
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    register_kinds();
    let mut c = collection("tower_roof");
    for part in [
        hero as fn(&mut Collection),
        steel,
        pipes,
        ducts,
        left_masts,
        ribbed_slab,
        walkways,
        trusswork,
        fill,
        floor,
    ] {
        part(&mut c);
    }
    c.to_parts()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn summary(parts: &[Part]) -> (usize, usize, usize, usize, usize) {
        let verts: usize = parts.iter().map(|p| p.mesh.verts.len()).sum();
        let faces: usize = parts.iter().map(|p| p.mesh.faces.len()).sum();
        let tris: usize = parts.iter().map(|p| p.mesh.ntris()).sum();
        let mats: HashSet<String> = parts
            .iter()
            .flat_map(|p| p.mesh.slots.iter().cloned())
            .collect();
        (parts.len(), verts, faces, tris, mats.len())
    }

    #[test]
    fn constantes_e_kinds_registrados() {
        assert!((Z0 - 120.5).abs() < 1e-4);
        assert!((X0 - (-98.05)).abs() < 1e-4);
        assert!((X1 - (-51.45)).abs() < 1e-4);
        assert!(
            (TANK[0] - (-59.3)).abs() < 1e-4
                && (TANK[1] - (-118.1)).abs() < 1e-4
                && (TANK[2] - 120.5).abs() < 1e-4
        );
        assert!((MAST1[0] - (-55.0)).abs() < 1e-4 && (MAST1[1] - (-98.2)).abs() < 1e-4);
        assert!((STEEL_Z - 126.30).abs() < 1e-4);
        assert_eq!(NS_LINES, [-71.6, -68.2, -64.6]);
        let cy = cross_y();
        assert_eq!(cy.len(), 11);
        assert!(cy.iter().all(|&y| y > -90.0));
        register_kinds();
        for k in [
            "tr_deck",
            "tr_box",
            "tr_tank",
            "tr_pipe_frame",
            "tr_mastgear",
        ] {
            assert!(K::has_kind(k), "kind {k} não registrado");
        }
        // kinds externos continuam registrando/rodando via kit_roof
        let ps = K::parts("tr_box", 0, &json!({"w": 2.0, "d": 3.0, "h": 2.0})).unwrap();
        assert!(!ps.is_empty());
        assert!(ps[0].mesh.ntris() > 100);
        let tank = K::parts("tr_tank", 0, &json!({})).unwrap();
        assert!(!tank.is_empty());
        assert!(tank[0].mesh.ntris() > 50_000);
    }

    #[test]
    fn kinds_batem_com_estatisticas_do_python() {
        register_kinds();
        // Contagens de referência extraídas do Python offline (Blender/numpy).
        let cases: Vec<(&str, &str, i64, Value, usize, usize, usize)> = vec![
            ("tr_tank", "tr_tank", 1, json!({}), 126858, 62712, 115976),
            (
                "tr_box_2",
                "tr_box",
                2,
                json!({"w": 4.6, "d": 8.5, "h": 2.25, "sides": "rrrr", "skid": true}),
                11332,
                5536,
                10252,
            ),
            (
                "tr_box_6",
                "tr_box",
                6,
                json!({"w": 14.0, "d": 13.0, "h": 5.2, "sides": "rrlr", "mat_case": "stucco_grey", "skid": false}),
                36908,
                18426,
                36360,
            ),
            (
                "tr_pipe_frame_1",
                "tr_pipe_frame",
                1,
                json!({"w": 5.0, "d": 8.0, "h": 5.5, "n": 3, "r": 0.075}),
                2724,
                822,
                1896,
            ),
        ];
        for (name, kind, seed, p, v, f, t) in cases {
            let ps = K::parts(kind, seed, &p).unwrap_or_else(|e| panic!("{name}: {e}"));
            let m = &ps[0].mesh;
            assert_eq!(m.verts.len(), v, "{name}: vértices");
            assert_eq!(m.faces.len(), f, "{name}: faces");
            assert_eq!(m.ntris(), t, "{name}: triângulos");
        }
    }

    #[test]
    fn build_completo_deterministico_e_estatisticas_do_python() {
        let a = build(&json!({}), 0);
        let b = build(&json!({}), 0);
        let sa = summary(&a);
        let sb = summary(&b);
        assert_eq!(sa, sb, "estatísticas devem ser idênticas");
        // Referência Python (Blender/numpy): 3804 objetos expandidos (inclui ~456 decalques
        // kit_stain/kit_puddle de `debris`, cuja contagem depende do stream aleatório),
        // 3.050.586 vértices, 1.581.703 faces, 2.724.782 triângulos, 44 materiais.
        assert!(
            sa.0 > 3400 && sa.0 < 4200,
            "partes {} fora da faixa de referência (~3804)",
            sa.0
        );
        assert_eq!(sa.4, 44, "materiais usados (referência Python: 44)");
        let (v, f, t) = (sa.1, sa.2, sa.3);
        assert!(
            v > 2_600_000 && v < 3_600_000,
            "vértices {v} fora da faixa de referência (~3.05M)"
        );
        assert!(
            f > 1_300_000 && f < 1_900_000,
            "faces {f} fora da faixa de referência (~1.58M)"
        );
        assert!(
            t > 2_200_000 && t < 3_300_000,
            "triângulos {t} fora da faixa de referência (~2.72M)"
        );
        // bounds da referência Python: [-97.75, -129.75, 0.185] .. [0.336, 0.336, 153.08]
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in &a {
            assert!(!p.mesh.faces.is_empty(), "parte vazia: {}", p.name);
            assert!(!p.mesh.verts.is_empty(), "parte sem vértices: {}", p.name);
            for s in &p.mesh.slots {
                assert!(
                    crate::material::has(s),
                    "{}: material {s} fora do registry",
                    p.name
                );
            }
            let (p0, p1) = p.mesh.bounds();
            for i in 0..3 {
                lo[i] = lo[i].min(p0[i]);
                hi[i] = hi[i].max(p1[i]);
            }
        }
        assert!((lo[0] + 97.75).abs() < 0.3, "lo.x {}", lo[0]);
        assert!((lo[1] + 129.75).abs() < 0.3, "lo.y {}", lo[1]);
        assert!((lo[2] - 0.185).abs() < 0.02, "lo.z {}", lo[2]);
        assert!((hi[0] - 0.336).abs() < 0.05, "hi.x {}", hi[0]);
        assert!((hi[1] - 0.336).abs() < 0.05, "hi.y {}", hi[1]);
        assert!((hi[2] - 153.08).abs() < 1.5, "hi.z {}", hi[2]);
        // determinismo vértice a vértice (objetos emitidos pelo kit de telhado usam um
        // contador global de nomes `KR_*_N`, como `_N` no Python; a geometria é idêntica)
        for (pa, pb) in a.iter().zip(b.iter()) {
            if !pa.name.starts_with("KR_") {
                assert_eq!(pa.name, pb.name);
            }
            assert_eq!(pa.mesh.verts.len(), pb.mesh.verts.len());
            assert_eq!(pa.mesh.ntris(), pb.mesh.ntris());
            assert_eq!(pa.mesh.slots, pb.mesh.slots);
            assert_eq!(pa.mesh.verts, pb.mesh.verts);
        }
        let names: HashSet<&str> = a.iter().map(|p| p.name.as_str()).collect();
        for need in [
            "tr_tank",
            "tr_steel",
            "tr_pipes",
            "tr_leftmast",
            "tr_walk",
            "tr_bent",
            "tr_floor",
            "lattice_mast",
            "cooling_tower",
            "tr_deck",
            "kit_stain",
            "kit_puddle",
        ] {
            assert!(names.contains(need), "objeto esperado ausente: {need}");
        }
        let mut mats: HashSet<String> = HashSet::new();
        for p in &a {
            for s in &p.mesh.slots {
                mats.insert(s.clone());
            }
        }
        for need in [
            "tr_coat",
            "tr_tank",
            "tr_cone",
            "tr_lattice",
            "metal_galv",
            "metal_galv_dirty",
            "metal_white",
            "interior_dark",
            "kit_radome",
            "kit_insul",
            "roof_tar",
            "roof_membrane_grey",
            "stucco_grey",
        ] {
            assert!(mats.contains(need), "material esperado ausente: {need}");
        }
    }
}
