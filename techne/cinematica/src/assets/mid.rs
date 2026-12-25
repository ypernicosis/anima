//! Port fiel de `source/assets/mid.py` (kit cinematic-city-blender, MIT).
//!
//! MID: bloco comercial de 2-3 pavimentos sob as torres LED (x -57..-18, y 3.6..66, telhado
//! ~8.3, parapeitos ~9). Terço oeste = baías brancas com lanternins nervurados; centro =
//! reboco tan com a faixa azul SUPERDRIP; leste = entrada do teatro NOCTURNE.

#![allow(clippy::too_many_arguments)]

use super::signs::{self, letters, panel, storefront, WALL_E, WALL_S, WALL_W};
use crate::assets::kit_roof as K;
use crate::math::*;
use crate::mesh::{collection, Builder, Collection, Part};
use serde_json::{json, Value};

pub const XW: f32 = -57.0;
pub const XT: f32 = -48.5;
pub const XE: f32 = -25.4;
pub const XR: f32 = -18.0;
pub const YF: f32 = 3.6;
pub const YB: f32 = 66.0;
pub const ZR: f32 = 8.25;
pub const ZP: f32 = 9.0;
pub const TAN: &str = "paint_ochre";
pub const CRM: &str = "trim_cream";
pub const WH: &str = "paint_cream";

#[inline]
fn bx(
    b: &mut Builder,
    lo: V3,
    hi: V3,
    mat: &str,
    bevel: f32,
    m: Option<Mat4>,
    rnd: Option<f32>,
    skip: &str,
) {
    b.boxm(lo, hi, mat, bevel, m, rnd, skip);
}

#[inline]
fn tr(x: f32, y: f32, z: f32, deg: f32) -> Mat4 {
    Mat4::t(x, y, z).mul(Mat4::r(deg, 2))
}

/// `wallbox(b, lo, hi, m, bv=.02)` do Python (`m` é o material).
pub fn wallbox(b: &mut Builder, lo: V3, hi: V3, mat: &str, bv: f32) {
    b.boxm(lo, hi, mat, bv, None, None, "");
}

/// Parapeito em polilinha com pedras de coroamento independentes e faixa de arremate no pé.
pub fn parapet(
    b: &mut Builder,
    pts: &[[f32; 2]],
    z0: f32,
    z1: f32,
    w: f32,
    wall_mat: &str,
    cap: &str,
    capz: f32,
    over: f32,
    step: f32,
    r: Option<&mut Rng>,
) {
    let mut local = rng("par");
    let r = match r {
        Some(v) => v,
        None => &mut local,
    };
    for seg in pts.windows(2) {
        let (x0, y0) = (seg[0][0], seg[0][1]);
        let (x1, y1) = (seg[1][0], seg[1][1]);
        let l = (x1 - x0).hypot(y1 - y0);
        let a = (y1 - y0).atan2(x1 - x0).to_degrees();
        let m = tr(x0, y0, 0.0, a);
        bx(
            b,
            [-w * 0.5, -w * 0.5, z0],
            [l + w * 0.5, w * 0.5, z1],
            wall_mat,
            0.0,
            Some(m),
            None,
            "",
        );
        bx(
            b,
            [0.0, -w * 0.5 - 0.02, z0],
            [l, w * 0.5 + 0.02, z0 + 0.22],
            "metal_galv_dirty",
            0.0,
            Some(m),
            None,
            "",
        );
        let n = ((l / step) as i64).max(1) as usize;
        for k in 0..n {
            let j = r.normal(0.004);
            let dz = r.normal(0.004);
            let xa = -w * 0.5 - over + k as f32 * (l + w + 2.0 * over) / n as f32 + 0.005;
            let xb = -w * 0.5 - over + (k + 1) as f32 * (l + w + 2.0 * over) / n as f32 - 0.005;
            bx(
                b,
                [xa, -w * 0.5 - over + j, z1],
                [xb, w * 0.5 + over + j, z1 + capz + dz],
                cap,
                0.012,
                Some(m),
                None,
                "",
            );
        }
    }
}

/// Telhado laminado: chapas sobrepostas alguns mm acima umas das outras, com emendas.
pub fn roof_sheets(
    b: &mut Builder,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z: f32,
    mat: &str,
    sw: f32,
    r: Option<&mut Rng>,
    along: &str,
) {
    let mut local = rng("sheet");
    let r = match r {
        Some(v) => v,
        None => &mut local,
    };
    let n = if along == "y" {
        (K::py_round((x1 - x0) / sw) as i64).max(1) as usize
    } else {
        (K::py_round((y1 - y0) / sw) as i64).max(1) as usize
    };
    for k in 0..n {
        let (l0, l1) = if along == "y" { (y0, y1) } else { (x0, x1) };
        let mut a = l0;
        while a < l1 - 0.05 {
            let mut e = (a + r.uniform(5.0, 9.0)).min(l1);
            if l1 - e < 1.5 {
                e = l1;
            }
            let zz = z + 0.006 * (k % 2) as f32 + r.uniform(0.0, 0.004);
            if along == "y" {
                let xa = x0 + k as f32 * (x1 - x0) / n as f32 - 0.04;
                let xb = x0 + (k + 1) as f32 * (x1 - x0) / n as f32 + 0.04;
                b.boxm(
                    [xa, a - 0.06, z - 0.06],
                    [xb, e + 0.02, zz],
                    mat,
                    0.0,
                    None,
                    None,
                    "z",
                );
            } else {
                let ya = y0 + k as f32 * (y1 - y0) / n as f32 - 0.04;
                let yb = y0 + (k + 1) as f32 * (y1 - y0) / n as f32 + 0.04;
                b.boxm(
                    [a - 0.06, ya, z - 0.06],
                    [e + 0.02, yb, zz],
                    mat,
                    0.0,
                    None,
                    None,
                    "z",
                );
            }
            a = e;
        }
    }
}

/// Lanternim em dente de serra: borda branca de aço, vidro nervurado inclinado para a rua,
/// fundo e laterais em chapa.
pub fn skylight(b: &mut Builder, x0: f32, x1: f32, y0: f32, y1: f32, z: f32, r: &mut Rng) {
    let (h, h0) = (1.75f32, 0.38f32);
    let yb = y1;
    let k0 = z;
    bx(
        b,
        [x0 - 0.10, y0 - 0.10, k0 - 0.05],
        [x1 + 0.10, yb + 0.12, k0 + h0],
        "metal_white",
        0.02,
        None,
        None,
        "",
    );
    let p = [
        (y0, k0 + h0),
        (yb - 0.55, k0 + h),
        (yb, k0 + h),
        (yb, k0 + h0),
    ];
    for (x, s) in [(x0, -1.0f32), (x1, 1.0f32)] {
        let v: Vec<V3> = p.iter().map(|&(yy, zz)| [x, yy, zz]).collect();
        let idx = if s > 0.0 {
            vec![vec![0u32, 1, 2, 3]]
        } else {
            vec![vec![3, 2, 1, 0]]
        };
        b.add(v, idx, "metal_white", None, None, false);
    }
    bx(
        b,
        [x0 - 0.03, yb - 0.60, k0 + h - 0.04],
        [x1 + 0.03, yb + 0.06, k0 + h + 0.05],
        "metal_white",
        0.02,
        None,
        None,
        "",
    );
    bx(
        b,
        [x0, yb - 0.02, k0 + h0],
        [x1, yb + 0.02, k0 + h],
        "metal_galv",
        0.0,
        None,
        None,
        "",
    );
    let n = ((x1 - x0) / 0.42) as i64;
    let n = n.max(1) as usize;
    let w = (x1 - x0) / n as f32;
    let d = [0.0f32, yb - 0.55 - y0, h - h0];
    let dl = len(d);
    let u = mul(d, 1.0 / dl);
    let nm = [0.0f32, -u[2], u[1]];
    for k in 0..n {
        let off = 0.01 + r.uniform(0.0, 0.006);
        let a = add([x0 + k as f32 * w + 0.03, y0, k0 + h0], mul(nm, off));
        let a2 = add(a, [w - 0.06, 0.0, 0.0]);
        for q in 0..3 {
            let p0 = mul(d, q as f32 / 3.0 + 0.004);
            let e0 = mul(d, (q + 1) as f32 / 3.0 - 0.004);
            b.quad(
                add(a, p0),
                add(a2, p0),
                add(a2, e0),
                add(a, e0),
                "frosted_rib",
                None,
                None,
            );
        }
    }
    for k in 0..=n {
        let p = [x0 + k as f32 * w, y0, k0 + h0];
        b.beam(
            add(p, mul(nm, 0.03)),
            add(add(p, d), mul(nm, 0.03)),
            0.05,
            0.09,
            "metal_white",
            nm,
            0.0,
            None,
        );
    }
    for t in [0.0f32, 1.0 / 3.0, 2.0 / 3.0, 1.0] {
        let p = add(add([x0, y0, k0 + h0], mul(d, t)), mul(nm, 0.045));
        b.beam(
            p,
            add(p, [x1 - x0, 0.0, 0.0]),
            0.05,
            0.05,
            "metal_white",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    bx(
        b,
        [x0 - 0.12, y0 - 0.22, k0 - 0.02],
        [x1 + 0.12, y0 - 0.10, k0 + 0.10],
        "metal_galv_dirty",
        0.01,
        None,
        None,
        "",
    );
}

/// Baía de telhado elevada com borda branca e cascalho claro.
pub fn bay_roof(b: &mut Builder, x0: f32, x1: f32, y0: f32, y1: f32, z: f32, zt: f32, r: &mut Rng) {
    bx(
        b,
        [x0, y0, ZR - 0.3],
        [x1, y1, z - 0.10],
        WH,
        0.02,
        None,
        None,
        "",
    );
    b.boxm(
        [x0 + 0.30, y0 + 0.30, z - 0.14],
        [x1 - 0.30, y1 - 0.30, z],
        "gravel_pale",
        0.0,
        None,
        None,
        "z",
    );
    for _ in 0..3 {
        let x = r.uniform(x0 + 1.2, x1 - 1.2);
        let y = r.uniform(y0 + 1.0, y1 - 1.0);
        b.cyl(
            [x, y, z],
            [x, y, z + 0.5],
            0.07,
            "metal_galv",
            10,
            None,
            true,
            None,
            true,
        );
        b.cyl(
            [x, y, z + 0.5],
            [x, y, z + 0.62],
            0.15,
            "metal_galv",
            12,
            Some(0.02),
            true,
            None,
            true,
        );
        bx(
            b,
            [x - 0.35, y - 0.35, z],
            [x + 0.35, y + 0.35, z + 0.02],
            "roof_tar",
            0.0,
            None,
            None,
            "",
        );
    }
    for k in 0..5 {
        bx(
            b,
            [x0 + 0.9 + k as f32 * 0.62, y0 + 0.9, z],
            [x0 + 0.9 + k as f32 * 0.62 + 0.58, y0 + 1.5, z + 0.05],
            "concrete_dirty",
            0.01,
            None,
            None,
            "",
        );
    }
    for (lo, hi) in [
        ([x0, y0], [x1, y0 + 0.34]),
        ([x0, y1 - 0.34], [x1, y1]),
        ([x0, y0 + 0.34], [x0 + 0.34, y1 - 0.34]),
        ([x1 - 0.34, y0 + 0.34], [x1, y1 - 0.34]),
    ] {
        bx(
            b,
            [lo[0], lo[1], z - 0.05],
            [hi[0], hi[1], zt - 0.06],
            WH,
            0.015,
            None,
            None,
            "",
        );
        bx(
            b,
            [lo[0] - 0.04, lo[1] - 0.04, zt - 0.06],
            [hi[0] + 0.04, hi[1] + 0.04, zt],
            "metal_white",
            0.015,
            None,
            None,
            "",
        );
    }
}

fn front(b: &mut Builder, _c: &mut Collection, r: &mut Rng) {
    // parte branca: friso profundo, grande vitrine
    bx(
        b,
        [XW, YF + 1.5, 0.0],
        [XT, YF + 2.0, 0.5],
        WH,
        0.02,
        None,
        None,
        "",
    );
    let y = YF + 1.6;
    bx(b, [XW, y, 6.6], [XT, y + 0.6, ZP], WH, 0.03, None, None, "");
    bx(
        b,
        [XW, y, 0.0],
        [XW + 1.7, y + 0.6, 6.6],
        WH,
        0.02,
        None,
        None,
        "",
    );
    bx(
        b,
        [XT - 0.7, y, 0.0],
        [XT, y + 0.6, 6.6],
        WH,
        0.02,
        None,
        None,
        "",
    );
    for z in [7.3f32, 8.2] {
        bx(
            b,
            [XW - 0.04, y - 0.05, z],
            [XT, y, z + 0.07],
            "metal_white",
            0.01,
            None,
            None,
            "",
        );
    }
    storefront(
        b,
        XW + 1.7,
        XT - 0.7,
        y + 0.1,
        0.15,
        6.5,
        5.2,
        Some(4),
        1,
        Some(3),
        None,
        "metal_dark",
        "shop_warm",
        0.35,
    );
    bx(
        b,
        [XW - 0.08, y - 0.1, ZP],
        [XT + 0.05, y + 0.7, ZP + 0.10],
        "metal_white",
        0.02,
        None,
        None,
        "",
    );
    bx(
        b,
        [XW + 1.5, y - 1.25, 6.42],
        [XT - 0.5, y + 0.05, 6.58],
        "metal_white",
        0.02,
        None,
        None,
        "",
    );
    for k in 0..5 {
        let x = XW + 1.7 + k as f32 * 1.5;
        b.beam(
            [x, y, 7.4],
            [x, y - 1.2, 6.58],
            0.025,
            0.025,
            "metal_dark",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    // parte tan: pilares, vãos, letras em faixa de vinil azul
    let y = YF;
    let edges: [f32; 12] = [
        XT, -46.4, -44.4, -42.9, -41.0, -39.5, -36.2, -34.6, -31.2, -29.8, -26.6, XE,
    ];
    let z0 = 4.15f32;
    bx(
        b,
        [XT, y, z0],
        [XE, y + 0.55, ZP - 0.25],
        TAN,
        0.02,
        None,
        None,
        "",
    );
    bx(
        b,
        [XT - 0.08, y - 0.10, ZP - 0.28],
        [XE + 0.06, y + 0.62, ZP - 0.12],
        CRM,
        0.03,
        None,
        None,
        "",
    );
    bx(
        b,
        [XT - 0.04, y - 0.05, ZP - 0.50],
        [XE + 0.03, y, ZP - 0.38],
        CRM,
        0.015,
        None,
        None,
        "",
    );
    let n = 16;
    for k in 0..n {
        let a = XT - 0.1 + k as f32 * (XE - XT + 0.18) / n as f32;
        let dz = r.normal(0.004);
        bx(
            b,
            [a + 0.006, y - 0.13, ZP - 0.12],
            [
                a + (XE - XT + 0.18) / n as f32 - 0.006,
                y + 0.66,
                ZP + 0.02 + dz,
            ],
            CRM,
            0.02,
            None,
            None,
            "",
        );
    }
    for p in (0..6).map(|i| (edges[i * 2], edges[i * 2 + 1])) {
        let (a, e) = p;
        bx(
            b,
            [a, y - 0.04, 0.0],
            [e, y + 0.55, z0],
            TAN,
            0.02,
            None,
            None,
            "",
        );
        bx(
            b,
            [a - 0.05, y - 0.10, 0.0],
            [e + 0.05, y + 0.1, 0.55],
            "limestone",
            0.02,
            None,
            None,
            "",
        );
        bx(
            b,
            [a - 0.04, y - 0.08, z0 - 0.28],
            [e + 0.04, y + 0.02, z0 - 0.1],
            CRM,
            0.015,
            None,
            None,
            "",
        );
    }
    for i in 0..5 {
        let a = edges[i * 2 + 1];
        let e = edges[i * 2 + 2];
        let w = e - a;
        let bays = (K::py_round(w / 1.1) as i64).max(1) as usize;
        storefront(
            b,
            a,
            e,
            y + 0.18,
            0.05,
            z0 - 0.1,
            4.2,
            Some(bays),
            10 + i as i64,
            if i == 0 || i == 4 { Some(0) } else { None },
            None,
            "metal_dark",
            if i != 2 { "shop_warm" } else { "shop_cool" },
            0.3,
        );
        if i == 0 {
            bx(
                b,
                [a + 0.1, y + 0.12, 0.06],
                [e - 0.1, y + 0.14, 3.2],
                "metal_grey",
                0.0,
                None,
                None,
                "",
            );
            for q in 0..20 {
                bx(
                    b,
                    [a + 0.1, y + 0.08, 0.1 + q as f32 * 0.155],
                    [e - 0.1, y + 0.12, 0.23 + q as f32 * 0.155],
                    "metal_galv_dirty",
                    0.01,
                    None,
                    None,
                    "",
                );
            }
        }
    }
    let (f0, f1, fz0, fz1) = (-42.05f32, -25.75f32, 4.28f32, 7.45f32);
    panel(
        b,
        Mat4::t(f0, y - 0.02, fz0).mul(WALL_S),
        f1 - f0,
        fz1 - fz0,
        "print_superdrip_fascia",
        0.26,
        0.06,
        "metal_alu",
        true,
        ((0.0, 0.0), (1.0, 1.0)),
        true,
    );
    letters(
        b,
        "superdrip",
        Mat4::t(f0 + 3.0, y - 0.27, fz0 + 1.20).mul(WALL_S),
        10.5,
        0.16,
        Some(1.18),
        "letter_white",
        "letter_side",
        0.06,
    );
    for k in 0..7 {
        let x = f0 + 1.2 + k as f32 * 2.3;
        b.tube(
            &[
                [x, y - 0.1, fz1 + 0.22],
                [x, y - 1.0, fz1 + 0.42],
                [x, y - 1.12, fz1 + 0.22],
            ],
            0.022,
            "metal_dark",
            7,
            None,
            true,
            None,
        );
        b.cyl(
            [x, y - 1.12, fz1 + 0.26],
            [x, y - 1.06, fz1 + 0.04],
            0.05,
            "metal_dark",
            12,
            Some(0.13),
            true,
            None,
            true,
        );
    }
    for x in [-47.6f32, -45.4] {
        panel(
            b,
            Mat4::t(x - 0.45, y - 0.06, 4.7).mul(WALL_S),
            0.9,
            1.3,
            if x > -46.0 {
                "led_kiosk"
            } else {
                "print_shops"
            },
            0.12,
            0.05,
            "metal_dark",
            true,
            ((0.0, 0.625), (0.4, 0.75)),
            true,
        );
    }
    b.cyl(
        [XT + 0.25, y - 0.12, 0.3],
        [XT + 0.25, y - 0.12, ZP - 0.3],
        0.07,
        "metal_galv",
        10,
        None,
        true,
        None,
        true,
    );
    bx(
        b,
        [XT + 0.10, y - 0.25, ZP - 0.75],
        [XT + 0.42, y - 0.02, ZP - 0.35],
        "metal_galv",
        0.02,
        None,
        None,
        "",
    );
    for z in [1.6f32, 3.6, 5.8] {
        bx(
            b,
            [XT + 0.14, y - 0.2, z],
            [XT + 0.36, y - 0.02, z + 0.05],
            "metal_galv",
            0.0,
            None,
            None,
            "",
        );
    }
    // retorno lateral do bloco tan ao lado do átrio do teatro
    bx(
        b,
        [XE - 0.5, y, 0.0],
        [XE, 11.9, ZP - 0.12],
        TAN,
        0.02,
        None,
        None,
        "",
    );
    b.boxm(
        [XE, y + 0.6, 0.3],
        [XE + 0.05, 11.8, 7.2],
        "navy_panel",
        0.0,
        None,
        None,
        "",
    );
    for k in 0..3 {
        panel(
            b,
            Mat4::t(XE + 0.05, y + 1.2 + k as f32 * 2.4, 1.1).mul(WALL_E),
            1.7,
            2.5,
            if k == 1 { "box_red_sign" } else { "box_vr" },
            0.12,
            0.06,
            "metal_alu",
            true,
            ((0.05 + 0.3 * k as f32, 0.0), (0.35 + 0.3 * k as f32, 1.0)),
            true,
        );
    }
}

fn theatre(b: &mut Builder, _c: &mut Collection, _r: &mut Rng) {
    let (y, zt) = (11.8f32, 8.45f32);
    let (x0, x1) = (XE, XR);
    bx(
        b,
        [x0, y, 4.4],
        [x1, y + 0.6, zt],
        "navy_panel",
        0.03,
        None,
        None,
        "",
    );
    bx(
        b,
        [x0, y, 0.0],
        [x0 + 0.9, y + 0.7, 4.4],
        "navy_panel",
        0.02,
        None,
        None,
        "",
    );
    bx(
        b,
        [x1 - 0.6, y, 0.0],
        [x1, y + 0.7, 4.4],
        "navy_panel",
        0.02,
        None,
        None,
        "",
    );
    bx(
        b,
        [x0 - 0.02, y - 0.12, zt - 0.02],
        [x1 + 0.1, y + 0.7, zt + 0.14],
        "metal_galv",
        0.02,
        None,
        None,
        "",
    );
    for k in 1..5 {
        let x = x0 + k as f32 * (x1 - x0) / 5.0;
        bx(
            b,
            [x - 0.01, y - 0.012, 4.5],
            [x + 0.01, y, zt - 0.1],
            "metal_black",
            0.0,
            None,
            None,
            "",
        );
    }
    panel(
        b,
        Mat4::t(x0 + 0.25, y - 0.02, 6.75).mul(WALL_S),
        6.7,
        1.45,
        "box_marquee",
        0.45,
        0.05,
        "metal_alu",
        true,
        ((0.0, 0.0), (1.0, 1.0)),
        true,
    );
    // dossel saliente com bulbo e lábio superior claro
    bx(
        b,
        [x0 + 0.5, y - 1.7, 4.15],
        [x1 - 0.2, y, 4.75],
        "metal_black",
        0.03,
        None,
        None,
        "",
    );
    bx(
        b,
        [x0 + 0.45, y - 1.75, 4.75],
        [x1 - 0.15, y, 4.84],
        "metal_alu",
        0.02,
        None,
        None,
        "",
    );
    bx(
        b,
        [x0 + 0.75, y - 1.45, 4.84],
        [x1 - 0.45, y - 0.1, 4.86],
        "roof_membrane_grey",
        0.0,
        None,
        None,
        "",
    );
    bx(
        b,
        [x0 + 0.6, y - 1.73, 4.2],
        [x1 - 0.3, y - 1.70, 4.7],
        "led_ticker2",
        0.0,
        None,
        None,
        "",
    );
    for k in 0..12 {
        for q in 0..3 {
            let x = x0 + 0.95 + k as f32 * 0.5;
            let yy = y - 1.35 + q as f32 * 0.5;
            b.cyl(
                [x, yy, 4.15],
                [x, yy, 4.11],
                0.035,
                "shop_warm",
                8,
                None,
                true,
                None,
                true,
            );
        }
    }
    storefront(
        b,
        x0 + 0.9,
        x1 - 0.6,
        y + 0.25,
        0.05,
        4.1,
        5.5,
        Some(5),
        77,
        Some(2),
        None,
        "metal_dark",
        "shop_warm",
        0.12,
    );
    bx(
        b,
        [x0 + 0.9, y + 3.0, 0.05],
        [x1 - 0.6, y + 3.1, 2.6],
        "interior_dark",
        0.0,
        None,
        None,
        "",
    );
    // átrio: faixas embutidas, corrimão de latão
    for k in 0..9 {
        bx(
            b,
            [x0 + 0.1, YF + 0.4 + k as f32 * 0.9, 0.0],
            [
                x1 - 0.05,
                YF + 0.4 + (k + 1) as f32 * 0.9 - 0.012,
                0.18 + 0.004 * (k % 2) as f32,
            ],
            "concrete_dirty",
            0.004,
            None,
            None,
            "",
        );
    }
    for x in [x0 + 1.6, x0 + 3.4, x0 + 5.2] {
        b.tube(
            &[
                [x, y - 2.2, 0.18],
                [x, y - 2.2, 1.1],
                [x, y - 3.6, 1.1],
                [x, y - 3.6, 0.18],
            ],
            0.025,
            "paint_yellow",
            8,
            None,
            true,
            None,
        );
    }
}

fn west_side(b: &mut Builder, _c: &mut Collection, _r: &mut Rng) {
    bx(
        b,
        [XW, YF + 2.2, 4.1],
        [XW + 0.5, YB, ZP - 0.1],
        WH,
        0.02,
        None,
        None,
        "",
    );
    let n = 12;
    let w = (YB - 6.5) / n as f32;
    for k in 0..n {
        let a = 6.5 + k as f32 * w;
        bx(
            b,
            [XW - 0.06, a - 0.3, 0.0],
            [XW + 0.5, a + 0.3, 4.1],
            WH,
            0.02,
            None,
            None,
            "",
        );
        let m = tr(XW, a + w - 0.3, 0.0, -90.0);
        if k % 3 != 2 {
            storefront(
                b,
                0.0,
                w - 0.6,
                0.1,
                0.05,
                4.0,
                3.0,
                Some(3),
                100 + k as i64,
                Some(k % 3),
                Some(m),
                "metal_dark",
                if k % 2 != 0 { "shop_warm" } else { "shop_cool" },
                0.35,
            );
        } else {
            b.boxm(
                [XW + 0.05, a + 0.3, 0.0],
                [XW + 0.1, a + w - 0.3, 4.0],
                "metal_louvre_dark",
                0.0,
                None,
                None,
                "",
            );
        }
        let j = k % 8;
        panel(
            b,
            Mat4::t(XW, a + w - 0.35, 4.15).mul(WALL_W),
            w - 0.7,
            0.78,
            "print_shops",
            0.16,
            0.03,
            "metal_dark",
            true,
            (
                (0.0, 1.0 - (j + 1) as f32 / 8.0),
                (1.0, 1.0 - j as f32 / 8.0),
            ),
            true,
        );
        if k % 2 == 0 {
            let (p0, p1) = (a + 0.4, a + w - 0.4);
            let (z0, z1, o) = (4.1f32, 3.2f32, 1.35f32);
            let mats = ["awning_red", "awning_stripe", "awning_green"];
            let mt = mats[(k / 2) % 3];
            b.add(
                vec![
                    [XW - 0.02, p0, z0],
                    [XW - 0.02, p1, z0],
                    [XW - o, p1, z1],
                    [XW - o, p0, z1],
                ],
                vec![vec![0, 1, 2, 3]],
                mt,
                None,
                None,
                false,
            );
            b.add(
                vec![
                    [XW - o, p0, z1],
                    [XW - o, p1, z1],
                    [XW - o, p1, z1 - 0.28],
                    [XW - o, p0, z1 - 0.28],
                ],
                vec![vec![0, 1, 2, 3]],
                mt,
                None,
                None,
                false,
            );
            for q in [p0, p1] {
                b.beam(
                    [XW, q, z1 - 0.1],
                    [XW - o, q, z1],
                    0.03,
                    0.03,
                    "metal_dark",
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
    }
}

fn back_and_east(b: &mut Builder, _c: &mut Collection, _r: &mut Rng) {
    bx(
        b,
        [XW, YB - 0.5, 0.0],
        [XR, YB, ZP - 0.1],
        TAN,
        0.02,
        None,
        None,
        "",
    );
    for k in 0..9 {
        let x = XW + 1.5 + k as f32 * 4.2;
        b.boxm(
            [x, YB, 0.2],
            [x + 2.8, YB + 0.06, 3.1],
            if k % 3 != 0 {
                "metal_louvre_dark"
            } else {
                "metal_galv"
            },
            0.0,
            None,
            None,
            "",
        );
    }
    bx(
        b,
        [XR - 0.5, 12.4, 4.2],
        [XR, YB, ZR + 0.25],
        "limestone",
        0.02,
        None,
        None,
        "",
    );
    let n = 11;
    let w = (YB - 12.6) / n as f32;
    for k in 0..n {
        let a = 12.6 + k as f32 * w;
        bx(
            b,
            [XR - 0.5, a - 0.28, 0.0],
            [XR + 0.06, a + 0.28, 4.2],
            "limestone",
            0.02,
            None,
            None,
            "",
        );
        storefront(
            b,
            0.0,
            w - 0.56,
            0.08,
            0.05,
            4.1,
            3.0,
            Some(3),
            200 + k as i64,
            Some(k % 3),
            Some(tr(XR, a + 0.28, 0.0, 90.0)),
            "metal_dark",
            if k % 3 != 0 { "shop_warm" } else { "shop_cool" },
            0.35,
        );
        let j = (k * 3 + 1) % 8;
        panel(
            b,
            Mat4::t(XR, a + 0.35, 4.3).mul(WALL_E),
            w - 0.7,
            0.80,
            "print_shops",
            0.18,
            0.03,
            "metal_dark",
            true,
            (
                (0.0, 1.0 - (j + 1) as f32 / 8.0),
                (1.0, 1.0 - j as f32 / 8.0),
            ),
            true,
        );
        if k == 2 || k == 5 || k == 8 {
            let mats = ["awning_green", "awning_red", "awning_stripe"];
            let mt = mats[k % 3];
            b.add(
                vec![
                    [XR + 0.02, a + 0.4, 4.2],
                    [XR + 0.02, a + w - 0.4, 4.2],
                    [XR + 1.3, a + w - 0.4, 3.3],
                    [XR + 1.3, a + 0.4, 3.3],
                ],
                vec![vec![3, 2, 1, 0]],
                mt,
                None,
                None,
                false,
            );
            b.add(
                vec![
                    [XR + 1.3, a + 0.4, 3.3],
                    [XR + 1.3, a + w - 0.4, 3.3],
                    [XR + 1.3, a + w - 0.4, 3.0],
                    [XR + 1.3, a + 0.4, 3.0],
                ],
                vec![vec![3, 2, 1, 0]],
                mt,
                None,
                None,
                false,
            );
        }
    }
}

fn roofs(b: &mut Builder, _c: &mut Collection, r: &mut Rng) {
    b.boxm(
        [XT, YF + 0.3, 5.0],
        [XE - 0.2, YB - 0.3, ZR - 0.07],
        "roof_membrane_grey",
        0.0,
        None,
        None,
        "z",
    );
    b.boxm(
        [XW + 0.3, YF + 2.0, 5.0],
        [XT, YB - 0.3, ZR - 0.07],
        "roof_membrane_grey",
        0.0,
        None,
        None,
        "z",
    );
    b.boxm(
        [XE - 0.2, 12.2, 5.0],
        [XR - 0.3, YB - 0.3, ZR - 0.11],
        "roof_tar",
        0.0,
        None,
        None,
        "z",
    );
    roof_sheets(
        b,
        XT + 0.3,
        XE - 0.4,
        10.2,
        46.6,
        ZR,
        "roof_membrane_grey",
        1.05,
        Some(r),
        "y",
    );
    roof_sheets(
        b,
        XE - 0.2,
        XR - 0.35,
        12.5,
        YB - 0.6,
        ZR - 0.04,
        "roof_tar",
        1.0,
        Some(r),
        "y",
    );
    b.boxm(
        [XT + 0.25, YF + 0.6, ZR - 0.06],
        [XE - 0.25, 10.3, ZR + 0.02],
        "gravel_pale",
        0.0,
        None,
        None,
        "z",
    );
    b.boxm(
        [XT + 0.25, 12.0, ZR - 0.06],
        [XT + 3.2, 40.0, ZR + 0.018],
        "gravel_pale",
        0.0,
        None,
        None,
        "z",
    );
    b.boxm(
        [XW + 1.5, 35.6, ZR - 0.06],
        [XT - 0.1, YB - 0.5, ZR + 0.02],
        "gravel_pale",
        0.0,
        None,
        None,
        "z",
    );
    b.boxm(
        [XT - 0.1, 58.0, ZR - 0.06],
        [-47.0, YB - 0.5, ZR + 0.016],
        "gravel_pale",
        0.0,
        None,
        None,
        "z",
    );
    parapet(
        b,
        &[[XT + 0.12, YF + 0.6], [XT + 0.12, 47.0]],
        ZR - 0.1,
        ZP,
        0.34,
        TAN,
        CRM,
        0.09,
        0.05,
        1.5,
        Some(r),
    );
    parapet(
        b,
        &[[XE - 0.2, 11.9], [XE - 0.2, YF + 0.6]],
        ZR - 0.1,
        ZP - 0.05,
        0.34,
        TAN,
        CRM,
        0.09,
        0.05,
        1.5,
        Some(r),
    );
    parapet(
        b,
        &[[XR - 0.2, YB - 0.3], [XR - 0.2, 12.5]],
        ZR - 0.1,
        ZR + 0.5,
        0.32,
        "limestone",
        CRM,
        0.09,
        0.05,
        1.5,
        Some(r),
    );
    parapet(
        b,
        &[[XR - 0.3, YB - 0.2], [XW + 0.8, YB - 0.2]],
        ZR - 0.1,
        ZP,
        0.36,
        TAN,
        CRM,
        0.09,
        0.05,
        1.5,
        Some(r),
    );
    bx(
        b,
        [XW, 27.0, ZR - 0.2],
        [XW + 1.45, YB, ZP - 0.04],
        WH,
        0.02,
        None,
        None,
        "",
    );
    let n = 16;
    for k in 0..n {
        let a = 27.0 + k as f32 * (YB - 27.0) / n as f32;
        let dz = r.normal(0.005);
        bx(
            b,
            [XW - 0.06, a + 0.006, ZP - 0.04],
            [XW + 1.5, a + (YB - 27.0) / n as f32 - 0.006, ZP + 0.05 + dz],
            "metal_white",
            0.015,
            None,
            None,
            "",
        );
        bx(
            b,
            [XW + 0.35, a + 0.05, ZP + 0.05],
            [XW + 1.1, a + (YB - 27.0) / n as f32 - 0.05, ZP + 0.07],
            "metal_galv",
            0.0,
            None,
            None,
            "",
        );
    }
    bay_roof(b, XW + 0.15, XT - 0.1, 5.9, 11.6, ZP + 0.15, ZP + 0.75, r);
    bay_roof(b, XW + 0.4, XT - 0.1, 27.1, 35.2, ZP + 0.15, ZP + 0.75, r);
    bx(
        b,
        [XW + 0.15, 11.6, ZR - 0.2],
        [XT - 0.1, 27.1, ZR + 0.55],
        WH,
        0.02,
        None,
        None,
        "",
    );
    for (a, e) in [(12.2f32, 16.0f32), (17.1, 21.0), (22.1, 26.2)] {
        skylight(b, XW + 0.45, XT - 0.45, a, e, ZR + 0.6, r);
    }
    for a in [16.55f32, 21.55] {
        bx(
            b,
            [XW + 0.5, a - 0.25, ZR + 0.55],
            [XT - 0.5, a + 0.25, ZR + 0.57],
            "metal_galv_dirty",
            0.0,
            None,
            None,
            "",
        );
    }
    // bloco escada/elevador nos fundos
    let (bx0, bx1, by0, by1, bz) = (-49.4f32, -37.6f32, 47.2f32, 57.2f32, 12.6f32);
    bx(
        b,
        [bx0, by0, ZR - 0.1],
        [bx1, by1, bz - 0.5],
        "brick_tan",
        0.02,
        None,
        None,
        "",
    );
    parapet(
        b,
        &[
            [bx0 + 0.18, by0 + 0.18],
            [bx1 - 0.18, by0 + 0.18],
            [bx1 - 0.18, by1 - 0.18],
            [bx0 + 0.18, by1 - 0.18],
            [bx0 + 0.18, by0 + 0.18],
        ],
        bz - 0.5,
        bz,
        0.36,
        "brick_tan",
        CRM,
        0.09,
        0.05,
        1.5,
        Some(r),
    );
    roof_sheets(
        b,
        bx0 + 0.3,
        bx1 - 0.3,
        by0 + 0.3,
        by1 - 0.3,
        bz - 0.42,
        "roof_membrane_grey",
        1.0,
        Some(r),
        "y",
    );
    bx(
        b,
        [bx0 - 0.06, by0 - 0.06, 9.9],
        [bx1 + 0.06, by0, 10.05],
        CRM,
        0.015,
        None,
        None,
        "",
    );
    bx(
        b,
        [-42.5, by0 - 0.05, ZR],
        [-41.5, by0, ZR + 2.1],
        "metal_green",
        0.02,
        None,
        None,
        "",
    );
    for x in [-47.6f32, -45.4] {
        bx(
            b,
            [x, by0 - 0.02, 10.5],
            [x + 1.3, by0 + 0.1, 11.8],
            "metal_white",
            0.02,
            None,
            None,
            "",
        );
        b.quad(
            [x + 0.08, by0 - 0.03, 10.58],
            [x + 1.22, by0 - 0.03, 10.58],
            [x + 1.22, by0 - 0.03, 11.72],
            [x + 0.08, by0 - 0.03, 11.72],
            "glass_window",
            None,
            None,
        );
    }
    roof_sheets(
        b,
        -47.2,
        -38.4,
        57.6,
        YB - 0.5,
        ZR + 0.35,
        "roof_silver",
        1.1,
        Some(r),
        "y",
    );
    bx(
        b,
        [-47.25, 57.5, ZR - 0.1],
        [-38.3, YB - 0.5, ZR + 0.3],
        WH,
        0.02,
        None,
        None,
        "",
    );
    roof_sheets(
        b,
        -45.5,
        -33.8,
        39.5,
        46.8,
        ZR + 0.03,
        "roof_silver",
        1.0,
        Some(r),
        "y",
    );
    roof_sheets(
        b,
        -38.6,
        -26.2,
        7.6,
        12.8,
        ZR + 0.10,
        "roof_silver",
        1.2,
        Some(r),
        "x",
    );
    for k in 0..15 {
        let x = -47.9 + r.normal(0.02);
        let rnd = r.random();
        bx(
            b,
            [x, 13.5 + k as f32 * 1.9, ZR + 0.02],
            [-47.1, 13.5 + k as f32 * 1.9 + 1.7, ZR + 0.06],
            "concrete_dirty",
            0.01,
            None,
            Some(rnd),
            "",
        );
    }
}

fn plant(c: &mut Collection, _r: &mut Rng) {
    let z = ZR + 0.02;
    let t = |x: f32, y: f32, zz: f32, a: f32| -> Mat4 { Mat4::t(x, y, zz).mul(Mat4::r(a, 2)) };
    K::put(
        c,
        "cooling_tower",
        t(-40.6, 32.6, z, 0.0),
        21,
        &json!({
            "w": 9.2, "d": 6.6, "h": 2.6, "nx": 2, "ny": 1,
            "intake": "y", "fan_r": 1.45, "frame": null, "hoops": false
        }),
    );
    let mut b = Builder::new("midplant");
    let (x0, x1, y0, y1) = (-41.2f32, -31.2f32, 12.6f32, 23.8f32);
    let zd = ZR + 1.15;
    let xs = signs::linspace(x0 + 0.3, x1 - 0.3, 4);
    let ys = signs::linspace(y0 + 0.3, y1 - 0.3, 4);
    for &x in &xs {
        for &y in &ys {
            bx(
                &mut b,
                [x - 0.09, y - 0.09, ZR],
                [x + 0.09, y + 0.09, zd - 0.3],
                "metal_grey",
                0.0,
                None,
                None,
                "",
            );
            bx(
                &mut b,
                [x - 0.25, y - 0.25, ZR],
                [x + 0.25, y + 0.25, ZR + 0.06],
                "metal_galv",
                0.0,
                None,
                None,
                "",
            );
        }
        b.ibeam(
            [x, y0, zd - 0.15],
            [x, y1, zd - 0.15],
            0.18,
            0.3,
            "metal_grey",
            0.03,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    for k in 0..14 {
        let y = y0 + 0.2 + k as f32 * (y1 - y0 - 0.4) / 13.0;
        b.beam(
            [x0, y, zd + 0.03],
            [x1, y, zd + 0.03],
            0.08,
            0.06,
            "metal_galv",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for i in 0..3 {
        let a = x0 + 0.1 + i as f32 * 3.33;
        bx(
            &mut b,
            [a, y0, zd + 0.06],
            [a + 3.2, y0 + 3.6, zd + 1.35],
            "metal_white",
            0.04,
            None,
            None,
            "",
        );
        bx(
            &mut b,
            [a + 0.02, y0 + 3.75, zd + 0.06],
            [a + 3.18, y1, zd + 1.15],
            "metal_white",
            0.04,
            None,
            None,
            "",
        );
        for s in 0..3 {
            bx(
                &mut b,
                [a + 0.1 + s as f32 * 1.02, y0 - 0.03, zd + 0.15],
                [a + 1.06 + s as f32 * 1.02, y0, zd + 1.2],
                "metal_louvre_dark",
                0.0,
                None,
                None,
                "",
            );
            for q in 0..8 {
                bx(
                    &mut b,
                    [
                        a + 0.12 + s as f32 * 1.02,
                        y0 - 0.06,
                        zd + 0.2 + q as f32 * 0.12,
                    ],
                    [
                        a + 1.04 + s as f32 * 1.02,
                        y0 - 0.02,
                        zd + 0.25 + q as f32 * 0.12,
                    ],
                    "metal_galv_dirty",
                    0.0,
                    None,
                    None,
                    "",
                );
            }
        }
        for s in 0..4 {
            bx(
                &mut b,
                [a, y0 + 0.9 * s as f32 + 0.88, zd + 1.35],
                [a + 3.2, y0 + 0.9 * s as f32 + 0.91, zd + 1.375],
                "metal_galv",
                0.0,
                None,
                None,
                "",
            );
        }
        for q in 0..2 {
            let x = a + 0.8 + q as f32 * 1.5;
            let y = y0 + 5.2 + q as f32 * 2.6;
            b.cyl(
                [x, y, zd + 1.15],
                [x, y, zd + 1.35],
                0.36,
                "metal_galv",
                20,
                None,
                true,
                None,
                true,
            );
            b.cyl(
                [x, y, zd + 1.35],
                [x, y, zd + 1.42],
                0.42,
                "metal_grey",
                20,
                None,
                true,
                None,
                true,
            );
            b.tube(
                &[
                    [x + 0.1, y, zd + 1.3],
                    [x + 0.1, y, zd + 2.2],
                    [x + 0.1, y - 0.9, zd + 2.2],
                    [x + 0.1, y - 0.9, zd + 1.15],
                ],
                0.085,
                "metal_white",
                10,
                None,
                true,
                None,
            );
        }
        b.tube(
            &[
                [a + 2.8, y1 - 0.2, zd + 1.1],
                [a + 2.8, y1 - 0.2, zd + 1.7],
                [a + 2.8, y0 + 4.1, zd + 1.7],
                [a + 2.8, y0 + 4.1, zd + 1.3],
            ],
            0.10,
            "metal_galv",
            10,
            None,
            true,
            None,
        );
        for s in 0..5 {
            bx(
                &mut b,
                [a, y0 + 3.75 + s as f32 * 1.5, zd + 1.15],
                [a + 3.2, y0 + 3.78 + s as f32 * 1.5, zd + 1.175],
                "metal_galv",
                0.0,
                None,
                None,
                "",
            );
        }
    }
    bx(
        &mut b,
        [-44.3, 12.0, ZR],
        [-42.5, 18.6, ZR + 2.0],
        "metal_white",
        0.05,
        None,
        None,
        "",
    );
    for k in 0..4 {
        bx(
            &mut b,
            [-44.32, 12.6 + k as f32 * 1.55, ZR + 0.2],
            [-44.30, 13.9 + k as f32 * 1.55, ZR + 1.8],
            "metal_galv_dirty",
            0.0,
            None,
            None,
            "",
        );
    }
    bx(
        &mut b,
        [-44.36, 11.94, ZR + 1.98],
        [-42.44, 18.66, ZR + 2.06],
        "metal_galv",
        0.02,
        None,
        None,
        "",
    );
    for x in [-37.3f32, -35.5] {
        bx(
            &mut b,
            [x, 8.8, ZR + 0.35],
            [x + 1.6, 10.9, ZR + 1.75],
            "metal_white",
            0.05,
            None,
            None,
            "",
        );
        bx(
            &mut b,
            [x + 0.1, 8.77, ZR + 0.5],
            [x + 1.5, 8.8, ZR + 1.6],
            "metal_louvre_dark",
            0.0,
            None,
            None,
            "",
        );
        bx(
            &mut b,
            [x + 0.05, 8.9, ZR + 0.02],
            [x + 1.55, 10.8, ZR + 0.35],
            "metal_grey",
            0.0,
            None,
            None,
            "",
        );
    }
    b.obj("mid_plant", c, None);
    K::put(
        c,
        "chiller_bank",
        t(-41.3, 53.0, 12.2, 0.0),
        22,
        &json!({"w": 6.2, "d": 5.0, "h": 1.7, "n": [3, 2]}),
    );
    K::put(
        c,
        "tank_steel",
        t(-52.6, 43.2, z, 0.0),
        23,
        &json!({"r": 1.55, "h": 3.1, "leg": 1.9, "cage": false, "courses": 4}),
    );
    K::put(
        c,
        "tank_wood",
        t(-53.0, 51.5, z, 0.0),
        24,
        &json!({
            "r": 1.35, "h": 2.4, "leg": 1.2, "roof": "metal",
            "body_mat": "metal_galv", "cage": false
        }),
    );
    K::put(c, "split_unit", t(-27.4, 6.1, z, 12.0), 25, &json!({}));
    K::put(c, "split_unit", t(-29.3, 5.9, z, -5.0), 26, &json!({}));
    K::put(c, "vent_mushroom", t(-46.2, 24.5, z, 0.0), 27, &json!({}));
    K::put(
        c,
        "vent_mushroom",
        t(-46.4, 30.5, z, 0.0),
        27,
        &json!({"r": 0.45}),
    );
    K::put(c, "vent_goose", t(-45.8, 9.5, z, 60.0), 28, &json!({}));
    K::put(c, "turbine", t(-46.6, 36.5, z, 0.0), 29, &json!({}));
    let vents = [
        (-44.5, 7.0),
        (-41.0, 6.1),
        (-32.5, 6.8),
        (-46.3, 18.0),
        (-31.0, 26.5),
        (-28.5, 10.8),
        (-51.0, 37.5),
        (-54.0, 57.0),
        (-50.5, 61.0),
        (-45.5, 44.5),
    ];
    for (k, (x, y)) in vents.iter().enumerate() {
        K::put(
            c,
            "vent_pipe",
            t(*x, *y, z, 0.0),
            30 + (k % 3) as i64,
            &json!({"h": 0.6 + 0.15 * (k % 4) as f32}),
        );
    }
    K::put(
        c,
        "bulkhead",
        t(-44.5, 61.6, ZR + 0.35, 0.0),
        31,
        &json!({"w": 2.6, "d": 3.0, "h": 2.2, "mat_wall": "stucco_cream"}),
    );
    K::put(
        c,
        "hatch",
        t(-29.6, 30.5, z, 0.0),
        32,
        &json!({"open": true}),
    );
    K::put(
        c,
        "skylight_pyramid",
        t(-52.6, 57.2, z, 0.0),
        33,
        &json!({"w": 1.8}),
    );
    K::put(c, "condenser", t(-51.8, 38.4, z, 10.0), 34, &json!({}));
    K::put(c, "condenser", t(-50.5, 38.5, z, 10.0), 35, &json!({}));
    K::put(c, "elec_box", t(-47.6, 40.0, z, 90.0), 36, &json!({}));
    K::put(c, "pallet", t(-45.9, 5.6, z, 24.0), 37, &json!({}));
    K::put(c, "crates", t(-33.8, 5.7, z, 10.0), 38, &json!({}));
    K::put(c, "cable_spool", t(-48.0, 45.2, z, 0.0), 39, &json!({}));
    K::put(c, "tarp", t(-35.2, 27.2, z, 14.0), 40, &json!({}));
    K::put(c, "plank_pile", t(-43.8, 26.3, z, 80.0), 41, &json!({}));
    K::put(c, "sandbags", t(-29.5, 8.4, z, 0.0), 42, &json!({}));
    K::put(c, "bucket_junk", t(-44.2, 10.1, z, 0.0), 43, &json!({}));
    K::duct_run(
        c,
        &[
            [-35.6, 37.5, ZR + 1.1],
            [-35.6, 43.6, ZR + 1.1],
            [-41.0, 43.6, ZR + 1.1],
            [-41.0, 47.3, ZR + 1.1],
        ],
        0.9,
        0.6,
        44,
        Some(z),
        "metal_galv",
    );
    K::duct_run(
        c,
        &[[-36.2, 24.0, ZR + 1.4], [-36.2, 28.8, ZR + 1.4]],
        1.2,
        0.8,
        45,
        Some(z),
        "metal_galv",
    );
    K::pipe_run(
        c,
        &[
            [-46.6, 45.8, ZR + 0.35],
            [-46.6, 24.0, ZR + 0.35],
            [-44.8, 22.0, ZR + 0.35],
            [-41.4, 22.0, ZR + 0.35],
        ],
        0.08,
        3,
        46,
        None,
        Some(z),
        "metal_galv",
        true,
        false,
    );
    K::pipe_run(
        c,
        &[
            [-31.6, 15.0, ZR + 0.3],
            [-27.2, 15.0, ZR + 0.3],
            [-27.2, 5.0, ZR + 0.3],
        ],
        0.06,
        2,
        47,
        None,
        Some(z),
        "metal_galv",
        true,
        false,
    );
    K::pipe_run(
        c,
        &[
            [-31.3, 34.5, ZR + 0.3],
            [-26.5, 34.5, ZR + 0.3],
            [-26.5, 13.5, ZR + 0.3],
        ],
        0.07,
        2,
        48,
        None,
        Some(z),
        "metal_galv",
        true,
        false,
    );
    K::cable_run(
        c,
        &[
            [-43.0, 19.0, z + 0.01],
            [-44.8, 23.0, z + 0.01],
            [-45.1, 29.5, z + 0.01],
        ],
        0.016,
        4,
        49,
        false,
        0.25,
    );
    K::cable_run(
        c,
        &[
            [-30.8, 16.5, z + 0.01],
            [-28.6, 18.8, z + 0.01],
            [-28.4, 23.5, z + 0.01],
        ],
        0.016,
        5,
        50,
        false,
        0.25,
    );
    K::cable_run(
        c,
        &[
            [-55.0, 37.0, z + 0.01],
            [-54.2, 47.0, z + 0.01],
            [-50.4, 50.0, z + 0.01],
        ],
        0.016,
        3,
        51,
        false,
        0.25,
    );
    K::debris(
        c,
        &[[-48.0, 4.5], [-26.0, 4.5], [-26.0, 46.0], [-48.0, 46.0]],
        z + 0.005,
        0.7,
        52,
        0.02,
        &[
            [-45.5, 29.0, -35.5, 36.5],
            [-41.4, 12.4, -31.0, 24.0],
            [-38.0, 8.5, -33.5, 11.2],
        ],
    );
    K::debris(
        c,
        &[[-55.3, 36.0], [-49.0, 36.0], [-49.0, 65.0], [-55.3, 65.0]],
        z + 0.005,
        0.9,
        53,
        0.02,
        &[[-54.5, 41.0, -50.5, 53.5]],
    );
    K::debris(
        c,
        &[[-56.2, 6.5], [-49.0, 6.5], [-49.0, 11.0], [-56.2, 11.0]],
        ZP + 0.155,
        0.7,
        57,
        0.02,
        &[],
    );
    K::debris(
        c,
        &[[-56.0, 27.7], [-49.0, 27.7], [-49.0, 34.6], [-56.0, 34.6]],
        ZP + 0.155,
        0.6,
        58,
        0.02,
        &[],
    );
    K::debris(
        c,
        &[[-25.2, 12.6], [-18.6, 12.6], [-18.6, 30.0], [-25.2, 30.0]],
        z - 0.03,
        0.5,
        54,
        0.02,
        &[],
    );
    K::ladder(
        c,
        [-38.6, 47.0, ZR],
        [-38.6, 47.0, 13.3],
        false,
        [0.0, -1.0, 0.0],
        55,
        "metal_galv",
        0.9,
    );
    K::railing(
        c,
        &[[-48.9, 57.0, 12.65], [-48.9, 47.6, 12.65]],
        0.9,
        56,
        false,
        0.0,
        1.5,
        true,
        "metal_galv",
        0.024,
    );
}

/// Porto de `mid.build()`: bloco MID completo + parque de telhado.
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    let mut c = collection("mid");
    let mut r = rng("mid");
    let mut b = Builder::new("mid");
    front(&mut b, &mut c, &mut r);
    theatre(&mut b, &mut c, &mut r);
    west_side(&mut b, &mut c, &mut r);
    back_and_east(&mut b, &mut c, &mut r);
    roofs(&mut b, &mut c, &mut r);
    b.obj("mid_block", &mut c, None);
    plant(&mut c, &mut r);
    c.to_parts()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeSet;

    fn stats_of(ps: &[Part]) -> (usize, usize, usize, usize) {
        let verts: usize = ps.iter().map(|p| p.mesh.verts.len()).sum();
        let faces: usize = ps.iter().map(|p| p.mesh.faces.len()).sum();
        let tris: usize = ps.iter().map(|p| p.mesh.ntris()).sum();
        (ps.len(), verts, faces, tris)
    }

    fn bounds_of(p: &Part) -> (V3, V3) {
        p.mesh.bounds()
    }

    #[test]
    fn mid_plant_e_bloco_batem_com_a_referencia_do_python() {
        let mut c = collection("mid");
        let mut r = rng("mid");
        let mut b = Builder::new("mid");
        front(&mut b, &mut c, &mut r);
        theatre(&mut b, &mut c, &mut r);
        west_side(&mut b, &mut c, &mut r);
        back_and_east(&mut b, &mut c, &mut r);
        roofs(&mut b, &mut c, &mut r);
        b.obj("mid_block", &mut c, None);
        plant(&mut c, &mut r);
        let ps = c.to_parts();
        let blk = ps
            .iter()
            .find(|p| p.name == "mid_block")
            .expect("mid_block");
        let plt = ps
            .iter()
            .find(|p| p.name == "mid_plant")
            .expect("mid_plant");
        // mid_plant é determinístico no Python: 7092/2756/5924
        assert_eq!(plt.mesh.verts.len(), 7092);
        assert_eq!(plt.mesh.faces.len(), 2756);
        assert_eq!(plt.mesh.ntris(), 5924);
        let (lo, hi) = bounds_of(plt);
        assert!((lo[0] + 44.36).abs() < 1e-3 && (lo[2] - 8.25).abs() < 1e-3);
        assert!((hi[0] + 31.2).abs() < 1e-3 && (hi[2] - 11.6849).abs() < 1e-3);
        // mid_block contém vitrines com ramos aleatórios (RNG do crate ≠ numpy) e folhas
        // de telhado com jitter; contagens ficam perto da referência Python
        // (89356/50738/93306) e os bounds Extremos são os mesmos.
        assert!(
            blk.mesh.verts.len() >= 80_000 && blk.mesh.verts.len() <= 95_000,
            "verts mid_block: {}",
            blk.mesh.verts.len()
        );
        assert!(
            blk.mesh.faces.len() >= 46_000 && blk.mesh.faces.len() <= 54_000,
            "faces mid_block: {}",
            blk.mesh.faces.len()
        );
        assert!(
            blk.mesh.ntris() >= 86_000 && blk.mesh.ntris() <= 98_000,
            "tris mid_block: {}",
            blk.mesh.ntris()
        );
        let (blo, bhi) = bounds_of(blk);
        assert!((blo[0] + 58.3511).abs() < 2e-2);
        assert!((blo[1] - 2.4146).abs() < 2e-2);
        assert!(blo[2].abs() < 1e-4);
        assert!((bhi[0] + 16.7).abs() < 2e-2);
        assert!((bhi[1] - 66.06).abs() < 2e-2);
        assert!((bhi[2] - 12.6982).abs() < 3e-2);
        for p in &ps {
            for s in &p.mesh.slots {
                assert!(
                    crate::material::has(s),
                    "peça {}: material {s:?} fora do registry",
                    p.name
                );
            }
        }
    }

    #[test]
    fn build_mid_deterministico_estatisticas_e_materiais_vs_python() {
        let a = build(&json!({}), 0);
        let b = build(&json!({}), 0);
        let sa = stats_of(&a);
        let sb = stats_of(&b);
        assert_eq!(sa, sb, "determinístico");
        // Referência Python expandida (incluindo instâncias de lixo):
        // parts 981, verts 637215, faces 345595, tris 574574. Este port usa RNG SplitMix64
        // (mesmo do crate) para vitrines/lixo do kit_roof, então contagens variam na faixa.
        assert!(sa.0 >= 850 && sa.0 <= 1150, "parts: {}", sa.0);
        assert!(sa.1 >= 600_000 && sa.1 <= 720_000, "verts: {}", sa.1);
        assert!(sa.2 >= 320_000 && sa.2 <= 380_000, "faces: {}", sa.2);
        assert!(sa.3 >= 540_000 && sa.3 <= 620_000, "tris: {}", sa.3);
        let expected_mats: BTreeSet<&str> = [
            "awning_green",
            "awning_red",
            "awning_stripe",
            "box_marquee",
            "box_red_sign",
            "box_vr",
            "brick_red",
            "brick_tan",
            "concrete_dirty",
            "frosted_rib",
            "glass_skylight",
            "glass_window",
            "gravel_pale",
            "interior_dark",
            "kit_board",
            "kit_cardboard",
            "kit_insul",
            "kit_leaf",
            "kit_paper",
            "kit_puddle",
            "kit_stain",
            "kit_tarp_blue",
            "kit_tarp_grey",
            "led_kiosk",
            "led_ticker2",
            "letter_side",
            "letter_white",
            "limestone",
            "metal_alu",
            "metal_black",
            "metal_dark",
            "metal_galv",
            "metal_galv_dirty",
            "metal_green",
            "metal_grey",
            "metal_louvre_dark",
            "metal_rust",
            "metal_rust_dark",
            "metal_white",
            "navy_panel",
            "paint_blue",
            "paint_cream",
            "paint_ochre",
            "paint_red",
            "paint_yellow",
            "plastic_white",
            "print_shops",
            "print_superdrip_fascia",
            "roof_gravel",
            "roof_membrane_grey",
            "roof_silver",
            "roof_tar",
            "rubber_black",
            "shop_cool",
            "shop_floor",
            "shop_glass",
            "shop_goods",
            "shop_wall",
            "shop_warm",
            "stucco_cream",
            "stucco_grey",
            "trim_cream",
            "wood_plank",
            "wood_tank",
        ]
        .into_iter()
        .collect();
        let got: BTreeSet<&str> = a
            .iter()
            .flat_map(|p| p.mesh.slots.iter().map(|s| s.as_str()))
            .collect();
        assert_eq!(got, expected_mats, "64 materiais do mid.py");
        for p in &a {
            for s in &p.mesh.slots {
                assert!(crate::material::has(s), "{s:?}");
            }
            for f in &p.mesh.faces {
                assert!(f.v.iter().all(|&i| (i as usize) < p.mesh.verts.len()));
                assert_eq!(f.uv.len(), f.v.len());
            }
        }
        assert_eq!(a.len(), b.len());
        for (pa, pb) in a.iter().zip(b.iter()) {
            if !pa.name.starts_with("KR_") {
                assert_eq!(pa.name, pb.name);
            }
            assert_eq!(pa.mesh.verts, pb.mesh.verts);
            assert_eq!(pa.mesh.ntris(), pb.mesh.ntris());
            assert_eq!(pa.mesh.slots, pb.mesh.slots);
        }
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in &a {
            let (l, h) = p.mesh.bounds();
            for i in 0..3 {
                lo[i] = lo[i].min(l[i]);
                hi[i] = hi[i].max(h[i]);
            }
        }
        // Bounds Python: lo [-58.3511, 2.4146, 0], hi [-16.7, 66.06, 14.8582]
        assert!((lo[0] + 58.3511).abs() < 2e-2, "lo={lo:?}");
        assert!((lo[1] - 2.4146).abs() < 2e-2, "lo={lo:?}");
        assert!(lo[2].abs() < 1e-4);
        assert!((hi[0] + 16.7).abs() < 2e-2, "hi={hi:?}");
        assert!((hi[1] - 66.06).abs() < 2e-2, "hi={hi:?}");
        assert!((hi[2] - 14.8582).abs() < 2e-2, "hi={hi:?}");
        assert!(a.iter().any(|p| p.name == "mid_block"));
        assert!(a.iter().any(|p| p.name == "mid_plant"));
    }
}
