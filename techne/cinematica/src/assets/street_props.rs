//! Props de rua (mobiliário, veículos de apoio, placas, trabalho de rua) — port fiel de
//! `source/assets/street.py` linhas 512–752.

use super::*;
use crate::math::{rng, Mat4};
use crate::mesh::{Builder, Mesh};
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

#[inline]
fn b0<'a>(b: &'a mut Builder, lo: V3, hi: V3, mat: &str) -> &'a mut Builder {
    b.boxm(lo, hi, mat, 0.0, None, None, "")
}

#[inline]
fn bm<'a>(
    b: &'a mut Builder,
    lo: V3,
    hi: V3,
    mat: &str,
    bev: f32,
    m: Option<Mat4>,
    rnd: Option<f32>,
    skip: &str,
) -> &'a mut Builder {
    b.boxm(lo, hi, mat, bev, m, rnd, skip)
}

#[inline]
fn c0<'a>(b: &'a mut Builder, p0: V3, p1: V3, r: f32, mat: &str, seg: usize) -> &'a mut Builder {
    b.cyl(p0, p1, r, mat, seg, None, true, None, true)
}

#[inline]
fn cr<'a>(
    b: &'a mut Builder,
    p0: V3,
    p1: V3,
    r: f32,
    mat: &str,
    seg: usize,
    r2: f32,
) -> &'a mut Builder {
    b.cyl(p0, p1, r, mat, seg, Some(r2), true, None, true)
}

#[inline]
fn ccr<'a>(
    b: &'a mut Builder,
    p0: V3,
    p1: V3,
    r: f32,
    mat: &str,
    seg: usize,
    r2: Option<f32>,
    caps: bool,
) -> &'a mut Builder {
    b.cyl(p0, p1, r, mat, seg, r2, caps, None, true)
}

#[inline]
fn bm0<'a>(b: &'a mut Builder, p0: V3, p1: V3, w: f32, h: f32, mat: &str) -> &'a mut Builder {
    b.beam(p0, p1, w, h, mat, [0.0, 0.0, 1.0], 0.0, None)
}

#[inline]
fn bmb<'a>(
    b: &'a mut Builder,
    p0: V3,
    p1: V3,
    w: f32,
    h: f32,
    mat: &str,
    bev: f32,
) -> &'a mut Builder {
    b.beam(p0, p1, w, h, mat, [0.0, 0.0, 1.0], bev, None)
}

#[inline]
fn t0<'a>(
    b: &'a mut Builder,
    pts: &[V3],
    r: f32,
    mat: &str,
    seg: usize,
    bend: Option<f32>,
) -> &'a mut Builder {
    b.tube(pts, r, mat, seg, bend, true, None)
}

#[inline]
fn r0<'a>(
    b: &'a mut Builder,
    c: V3,
    ro: f32,
    ri: f32,
    h: f32,
    mat: &str,
    seg: usize,
) -> &'a mut Builder {
    b.ring(c, ro, ri, h, mat, seg, None, None)
}

#[inline]
fn rm<'a>(
    b: &'a mut Builder,
    c: V3,
    ro: f32,
    ri: f32,
    h: f32,
    mat: &str,
    seg: usize,
    m: Option<Mat4>,
) -> &'a mut Builder {
    b.ring(c, ro, ri, h, mat, seg, m, None)
}

fn unit_uv() -> Vec<Vec<[f32; 2]>> {
    vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]]
}

/// `_ad(b, x, y, z0, z1, w, yaw=0)` — painel de anúncio com UV unitário virado para -Y local.
pub fn ad(b: &mut Builder, x: f32, y: f32, z0: f32, z1: f32, w: f32, yaw: f32) {
    let m = Mat4::t(x, y, 0.0).mul(Mat4::r(yaw, 2));
    let v: Vec<V3> = [(-w / 2.0, z0), (w / 2.0, z0), (w / 2.0, z1), (-w / 2.0, z1)]
        .iter()
        .map(|&(a, z)| m.point([a, 0.0, z]))
        .collect();
    b.add(
        v,
        vec![vec![0, 1, 2, 3]],
        "st_poster",
        Some(unit_uv()),
        None,
        false,
    );
}

fn p_lamp(b: &mut Builder) {
    bm(
        b,
        [-0.24, -0.24, 0.0],
        [0.24, 0.24, 0.06],
        "metal_dark",
        0.01,
        None,
        None,
        "",
    );
    cr(
        b,
        [0.0, 0.0, 0.05],
        [0.0, 0.0, 0.95],
        0.15,
        "metal_galv_dirty",
        8,
        0.12,
    );
    cr(
        b,
        [0.0, 0.0, 0.9],
        [0.0, 0.0, 8.6],
        0.10,
        "metal_galv_dirty",
        8,
        0.065,
    );
    t0(
        b,
        &[
            [0.0, 0.0, 8.3],
            [0.0, 0.0, 9.3],
            [0.8, 0.0, 9.75],
            [2.5, 0.0, 9.85],
        ],
        0.04,
        "metal_galv",
        8,
        Some(0.7),
    );
    t0(
        b,
        &[[0.0, 0.0, 7.6], [0.5, 0.0, 8.7], [1.25, 0.0, 9.72]],
        0.018,
        "metal_galv",
        5,
        Some(0.3),
    );
    bm(
        b,
        [2.35, -0.13, 9.74],
        [2.62, 0.13, 9.93],
        "metal_grey",
        0.04,
        None,
        None,
        "",
    );
    bm(
        b,
        [2.6, -0.17, 9.78],
        [3.15, 0.17, 9.93],
        "metal_grey",
        0.05,
        None,
        None,
        "",
    );
    cr(
        b,
        [2.86, 0.0, 9.80],
        [2.86, 0.0, 9.70],
        0.15,
        "st_c_cream",
        12,
        0.09,
    );
    c0(b, [2.5, 0.0, 9.93], [2.5, 0.0, 10.0], 0.05, "metal_dark", 8);
    for z in [2.6f32, 2.95] {
        b.cbox(
            [0.0, 0.14, z],
            [0.32, 0.012, 0.26],
            "st_c_white",
            0.0,
            0.0,
            None,
            "",
        );
        let c = if z < 2.8 { "st_c_red" } else { "st_c_green" };
        b.cbox([0.0, 0.15, z], [0.24, 0.012, 0.12], c, 0.0, 0.0, None, "");
    }
    bm(
        b,
        [-0.09, -0.17, 1.2],
        [0.09, -0.09, 1.6],
        "metal_grey",
        0.01,
        None,
        None,
        "",
    );
}

fn head(b: &mut Builder, x: f32, y: f32, z: f32, n: usize, lit: usize, yaw: f32) {
    let m = Mat4::t(x, y, z).mul(Mat4::r(yaw, 2));
    let nf = n as f32;
    b.boxm(
        [-0.17, -0.12, -0.36 * nf / 2.0],
        [0.17, 0.10, 0.36 * nf / 2.0],
        "st_c_yellow",
        0.02,
        Some(m),
        None,
        "",
    );
    for k in 0..n {
        let h = 0.36 * (n - 1) as f32 / 2.0 - 0.36 * k as f32;
        let lens = if k == lit {
            ["st_e_red", "st_e_amber", "st_e_green"][k]
        } else {
            "st_glass_dark"
        };
        let v = m.point([0.0, 0.10, h]);
        let v2 = m.point([0.0, 0.115, h]);
        c0(b, v, v2, 0.12, lens, 12);
        for a0 in arange(20.0, 161.0, 28.0) {
            let a = a0.to_radians();
            let c = (a0 + 28.0).to_radians();
            let q = |t: f32, yy: f32| -> V3 { m.point([0.135 * t.cos(), yy, h + 0.135 * t.sin()]) };
            b.add(
                vec![q(a, 0.10), q(c, 0.10), q(c, 0.34), q(a, 0.34)],
                vec![vec![0, 1, 2, 3], vec![3, 2, 1, 0]],
                "st_c_black",
                None,
                None,
                false,
            );
        }
    }
}

fn p_signal(b: &mut Builder) {
    bm(
        b,
        [-0.28, -0.28, 0.0],
        [0.28, 0.28, 0.05],
        "metal_dark",
        0.01,
        None,
        None,
        "",
    );
    cr(
        b,
        [0.0, 0.0, 0.04],
        [0.0, 0.0, 1.1],
        0.17,
        "metal_galv_dirty",
        8,
        0.14,
    );
    cr(
        b,
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 6.6],
        0.12,
        "metal_galv_dirty",
        8,
        0.085,
    );
    cr(
        b,
        [0.0, 0.0, 6.6],
        [0.0, 0.0, 6.72],
        0.10,
        "metal_galv",
        8,
        0.02,
    );
    t0(
        b,
        &[[0.0, 0.0, 5.2], [1.0, 0.0, 5.75], [6.8, 0.0, 6.0]],
        0.052,
        "metal_galv",
        8,
        Some(0.6),
    );
    bm0(
        b,
        [0.0, 0.0, 6.5],
        [4.2, 0.0, 5.9],
        0.016,
        0.016,
        "metal_galv",
    );
    bm0(
        b,
        [0.0, 0.0, 6.5],
        [6.6, 0.0, 6.0],
        0.014,
        0.014,
        "metal_galv",
    );
    for x in [3.9f32, 6.6] {
        bm0(
            b,
            [x, 0.0, 5.95],
            [x, 0.02, 5.5],
            0.035,
            0.035,
            "metal_dark",
        );
        head(b, x, 0.05, 5.25, 3, 0, 0.0);
    }
    head(b, 0.05, 0.28, 3.5, 3, 0, 0.0);
    bm0(
        b,
        [0.0, 0.0, 3.5],
        [0.05, 0.2, 3.5],
        0.05,
        0.05,
        "metal_dark",
    );
    for (a, x, y) in [(0.0f32, 1.55f32, 0.0f32), (90.0, 0.0, -0.0)] {
        let m = Mat4::t(x, y, if a == 0.0 { 5.62 } else { 4.75 }).mul(Mat4::r(a, 2));
        b.boxm(
            [-0.62, -0.012, -0.15],
            [0.62, 0.012, 0.15],
            "st_c_green",
            0.0,
            Some(m),
            None,
            "",
        );
        for i in 0..7 {
            for s in [-1.0f32, 1.0] {
                b.boxm(
                    [-0.5 + i as f32 * 0.16, s * 0.014 - 0.003, -0.07],
                    [-0.40 + i as f32 * 0.16, s * 0.014 + 0.003, 0.07],
                    "st_text",
                    0.0,
                    Some(m),
                    None,
                    "",
                );
            }
        }
    }
    for (yaw, x, y) in [(-90.0f32, 0.26f32, 0.0f32), (0.0, 0.0, 0.26)] {
        let m = Mat4::t(x, y, 2.75).mul(Mat4::r(yaw, 2));
        b.boxm(
            [-0.22, -0.10, -0.22],
            [0.22, 0.10, 0.22],
            "st_c_black",
            0.02,
            Some(m),
            None,
            "",
        );
        let mat = if yaw != 0.0 { "st_e_hand" } else { "st_e_walk" };
        b.boxm(
            [-0.15, 0.10, -0.15],
            [0.15, 0.108, 0.15],
            mat,
            0.0,
            Some(m),
            None,
            "",
        );
    }
    bm(
        b,
        [-0.07, 0.10, 1.0],
        [0.07, 0.17, 1.25],
        "st_c_yellow",
        0.01,
        None,
        None,
        "",
    );
    bm(
        b,
        [-0.16, -0.34, 1.5],
        [0.16, -0.10, 2.2],
        "metal_grey",
        0.02,
        None,
        None,
        "",
    );
}

fn p_ped(b: &mut Builder) {
    cr(
        b,
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 0.3],
        0.12,
        "metal_dark",
        8,
        0.08,
    );
    c0(
        b,
        [0.0, 0.0, 0.2],
        [0.0, 0.0, 3.0],
        0.055,
        "metal_galv_dirty",
        8,
    );
    for yaw in [0.0f32, 90.0] {
        let m = Mat4::t(0.0, 0.0, 2.75).mul(Mat4::r(yaw, 2));
        b.boxm(
            [-0.2, 0.07, -0.2],
            [0.2, 0.27, 0.2],
            "st_c_black",
            0.02,
            Some(m),
            None,
            "",
        );
        let mat = if yaw != 0.0 { "st_e_walk" } else { "st_e_hand" };
        b.boxm(
            [-0.14, 0.27, -0.14],
            [0.14, 0.278, 0.14],
            mat,
            0.0,
            Some(m),
            None,
            "",
        );
    }
}

fn p_hydrant(b: &mut Builder) {
    c0(b, [0.0, 0.0, 0.0], [0.0, 0.0, 0.04], 0.17, "st_c_black", 12);
    c0(
        b,
        [0.0, 0.0, 0.04],
        [0.0, 0.0, 0.58],
        0.105,
        "st_c_black",
        12,
    );
    c0(b, [0.0, 0.0, 0.56], [0.0, 0.0, 0.62], 0.15, "metal_alu", 12);
    cr(
        b,
        [0.0, 0.0, 0.62],
        [0.0, 0.0, 0.74],
        0.13,
        "metal_alu",
        12,
        0.05,
    );
    c0(b, [0.0, 0.0, 0.74], [0.0, 0.0, 0.80], 0.03, "metal_alu", 6);
    for d in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0)] {
        c0(
            b,
            [0.0, 0.0, 0.42],
            [0.19 * d.0, 0.19 * d.1, 0.42],
            0.06,
            "metal_alu",
            8,
        );
    }
}

fn p_mailbox(b: &mut Builder) {
    for x in [-0.23f32, 0.23] {
        for y in [-0.2f32, 0.2] {
            b0(
                b,
                [x - 0.03, y - 0.03, 0.0],
                [x + 0.03, y + 0.03, 0.16],
                "st_c_usps",
            );
        }
    }
    bm(
        b,
        [-0.27, -0.26, 0.15],
        [0.27, 0.26, 0.98],
        "st_c_usps",
        0.02,
        None,
        None,
        "",
    );
    let n = 8usize;
    let a = linspace(0.0, std::f32::consts::PI, n + 1);
    let mut v: Vec<V3> = Vec::new();
    for x in [-0.27f32, 0.27] {
        for &t in &a {
            v.push([x, 0.26 * t.cos(), 0.97 + 0.26 * t.sin()]);
        }
    }
    let faces: Vec<Vec<u32>> = (0..n)
        .map(|k| {
            let k = k as u32;
            vec![k, k + 1, k + n as u32 + 2, k + n as u32 + 1]
        })
        .collect();
    b.add(v.clone(), faces, "st_c_usps", None, Some(0.5), true);
    let caps = vec![
        (0..=n as u32).rev().collect::<Vec<u32>>(),
        (0..=n as u32).map(|i| i + n as u32 + 1).collect(),
    ];
    b.add(v, caps, "st_c_usps", None, None, false);
    bm(
        b,
        [-0.2, 0.24, 0.98],
        [0.2, 0.275, 1.10],
        "metal_galv",
        0.01,
        None,
        None,
        "",
    );
    b0(b, [-0.2, 0.262, 0.62], [0.2, 0.268, 0.78], "st_c_white");
}

fn p_newsbox(b: &mut Builder) {
    let cols = [
        "st_c_red",
        "st_c_blue",
        "st_c_yellow",
        "st_c_green",
        "st_c_white",
    ];
    for (i, c) in cols.iter().enumerate() {
        let x = -1.04 + i as f32 * 0.52;
        let top = 1.0 + 0.05 * (i % 3) as f32;
        let top2 = 1.12 + 0.05 * (i % 3) as f32;
        bm(
            b,
            [x - 0.2, -0.18, 0.0],
            [x + 0.2, 0.18, 0.30],
            "st_c_black",
            0.01,
            None,
            None,
            "",
        );
        bm(
            b,
            [x - 0.23, -0.21, 0.30],
            [x + 0.23, 0.21, top],
            c,
            0.02,
            None,
            None,
            "",
        );
        b0(
            b,
            [x - 0.18, 0.205, 0.62],
            [x + 0.18, 0.216, 0.95],
            "st_glass_dark",
        );
        b0(
            b,
            [x - 0.14, 0.206, 0.40],
            [x + 0.14, 0.214, 0.54],
            "st_text",
        );
        bm(
            b,
            [x - 0.2, -0.16, 1.0],
            [x + 0.2, 0.12, top2],
            c,
            0.02,
            None,
            None,
            "",
        );
    }
}

fn p_bin(b: &mut Builder) {
    let n = 18usize;
    let a: Vec<f32> = (0..n).map(|i| i as f32 * 2.0 * PI / n as f32).collect();
    for &t in &a {
        b.beam(
            [0.21 * t.cos(), 0.21 * t.sin(), 0.04],
            [0.29 * t.cos(), 0.29 * t.sin(), 0.86],
            0.028,
            0.006,
            "st_c_green",
            [t.cos(), t.sin(), 0.0],
            0.0,
            None,
        );
    }
    for (z, rr) in [(0.05f32, 0.23f32), (0.42, 0.262), (0.84, 0.30)] {
        r0(b, [0.0, 0.0, z], rr, rr - 0.016, 0.045, "st_c_green", 18);
    }
    cr(
        b,
        [0.0, 0.0, 0.06],
        [0.0, 0.0, 0.78],
        0.19,
        "st_c_black",
        12,
        0.255,
    );
    let mut r = rng("bin");
    let cols = [
        "st_c_white",
        "st_c_cream",
        "st_c_brown",
        "st_c_red",
        "st_c_white",
    ];
    for _ in 0..16 {
        let x = r.normal(0.10);
        let y = r.normal(0.10);
        let zc = 0.80 + r.uniform(0.0, 0.10);
        let sx = r.uniform(0.06, 0.17);
        let sy = r.uniform(0.06, 0.17);
        let sz = r.uniform(0.06, 0.17);
        let c = cols[r.choice(cols.len())];
        let rot = r.uniform(0.0, 180.0);
        b.cbox([x, y, zc], [sx, sy, sz], c, 0.0, rot, None, "");
    }
}

fn p_bigbelly(b: &mut Builder) {
    for (x, c) in [(-0.36f32, "st_c_green"), (0.36, "st_c_blue")] {
        bm(
            b,
            [x - 0.33, -0.36, 0.03],
            [x + 0.33, 0.34, 1.22],
            "st_c_black",
            0.02,
            None,
            None,
            "",
        );
        bm(
            b,
            [x - 0.30, 0.33, 0.15],
            [x + 0.30, 0.352, 0.80],
            c,
            0.004,
            None,
            None,
            "",
        );
        bm(
            b,
            [x - 0.26, 0.33, 0.92],
            [x + 0.26, 0.37, 1.12],
            "metal_grey",
            0.02,
            None,
            None,
            "",
        );
        b.add(
            vec![
                [x - 0.33, -0.36, 1.36],
                [x + 0.33, -0.36, 1.36],
                [x + 0.33, 0.34, 1.22],
                [x - 0.33, 0.34, 1.22],
            ],
            vec![vec![1, 2, 3, 0]],
            "st_glass_dark",
            None,
            None,
            false,
        );
        b0(
            b,
            [x - 0.33, -0.36, 1.2],
            [x + 0.33, -0.30, 1.36],
            "st_c_black",
        );
    }
}

fn bike(b: &mut Builder, m: Mat4, c: &str) {
    let q = |p: V3| -> V3 { m.point(p) };
    for y in [-0.52f32, 0.52] {
        let wm = m.mul(Mat4::t(0.0, y, 0.34).mul(Mat4::r(90.0, 1)));
        let n = 20usize;
        let a: Vec<f32> = (0..n).map(|i| i as f32 * 2.0 * PI / n as f32).collect();
        rm(
            b,
            [0.0, 0.0, 0.0],
            0.345,
            0.315,
            0.035,
            "rubber_black",
            20,
            Some(wm.mul(Mat4::t(0.0, 0.0, -0.017))),
        );
        rm(
            b,
            [0.0, 0.0, 0.0],
            0.31,
            0.296,
            0.02,
            "metal_alu",
            20,
            Some(wm.mul(Mat4::t(0.0, 0.0, -0.01))),
        );
        for &t in a.iter().step_by(2) {
            bm0(
                b,
                wm.point([0.0, 0.0, 0.0]),
                wm.point([0.30 * t.cos(), 0.30 * t.sin(), 0.0]),
                0.005,
                0.005,
                "metal_alu",
            );
        }
    }
    for (a, b2) in [
        ([0.0, -0.52, 0.34], [0.0, -0.14, 0.34]),
        ([0.0, -0.14, 0.34], [0.0, -0.30, 0.86]),
        ([0.0, -0.52, 0.34], [0.0, -0.25, 0.76]),
        ([0.0, -0.14, 0.34], [0.0, 0.36, 0.78]),
        ([0.0, -0.26, 0.78], [0.0, 0.34, 0.84]),
        ([0.0, 0.52, 0.34], [0.0, 0.33, 0.95]),
    ] {
        c0(b, q(a), q(b2), 0.019, c, 6);
    }
    t0(
        b,
        &[
            q([-0.25, 0.22, 0.98]),
            q([-0.20, 0.36, 1.0]),
            q([0.20, 0.36, 1.0]),
            q([0.25, 0.22, 0.98]),
        ],
        0.013,
        "metal_dark",
        5,
        Some(0.05),
    );
    bmb(
        b,
        q([0.0, -0.43, 0.90]),
        q([0.0, -0.16, 0.92]),
        0.12,
        0.05,
        "rubber_black",
        0.01,
    );
    c0(
        b,
        q([-0.03, -0.14, 0.34]),
        q([0.04, -0.14, 0.34]),
        0.09,
        "metal_dark",
        10,
    );
}

fn p_bikerack(b: &mut Builder) {
    let mut r = rng("bikes");
    let cs = [
        "st_c_red",
        "st_c_blue",
        "st_c_black",
        "st_c_teal",
        "st_c_white",
        "st_c_orange",
        "st_c_lime",
    ];
    b0(b, [-2.5, -0.06, 0.0], [2.5, 0.06, 0.02], "metal_dark");
    for i in 0..7 {
        let x = -2.1 + i as f32 * 0.7;
        t0(
            b,
            &[
                [x, -0.36, 0.0],
                [x, -0.36, 0.86],
                [x, 0.36, 0.86],
                [x, 0.36, 0.0],
            ],
            0.025,
            "metal_galv",
            8,
            Some(0.25),
        );
    }
    for i in 0..7 {
        if i != 3 {
            let y = r.normal(0.08);
            let yaw = r.normal(5.0);
            let pitch = r.normal(3.0);
            let m = Mat4::t(-2.1 + i as f32 * 0.7 + 0.16, y, 0.01)
                .mul(Mat4::r(yaw, 2))
                .mul(Mat4::r(pitch + 4.0, 1));
            bike(b, m, cs[i]);
        }
    }
}

fn p_busdock(b: &mut Builder) {
    bm(
        b,
        [-0.28, -4.9, 0.0],
        [0.28, 4.9, 0.05],
        "metal_grey",
        0.01,
        None,
        None,
        "",
    );
    bm(
        b,
        [-0.2, 4.95, 0.0],
        [0.2, 5.35, 2.2],
        "st_c_grey",
        0.03,
        None,
        None,
        "",
    );
    ad(b, 0.0, 4.943, 1.0, 1.9, 0.34, 0.0);
    for i in 0..12 {
        let y = -4.5 + i as f32 * 0.8;
        bm(
            b,
            [-0.12, y - 0.10, 0.05],
            [0.12, y + 0.10, 0.85],
            "metal_grey",
            0.03,
            None,
            None,
            "",
        );
        if i != 4 && i != 7 {
            bike(b, Mat4::t(0.55, y, 0.05).mul(Mat4::r(90.0, 2)), "st_c_blue");
        }
    }
}

fn p_shelter(b: &mut Builder) {
    for (x, y) in [
        (-0.62f32, -2.1f32),
        (-0.62, 0.0),
        (-0.62, 2.1),
        (0.55, -2.1),
        (0.55, 2.1),
    ] {
        bm(
            b,
            [x - 0.04, y - 0.04, 0.0],
            [x + 0.04, y + 0.04, 2.5],
            "metal_grey",
            0.008,
            None,
            None,
            "",
        );
    }
    b0(b, [-0.8, -2.3, 2.52], [0.85, 2.3, 2.58], "st_glass");
    for y in [-2.28f32, -1.14, 0.0, 1.14, 2.28] {
        b0(
            b,
            [-0.82, y - 0.03, 2.46],
            [0.87, y + 0.03, 2.54],
            "metal_grey",
        );
    }
    bm(
        b,
        [-0.84, -2.32, 2.46],
        [-0.76, 2.32, 2.62],
        "metal_grey",
        0.01,
        None,
        None,
        "",
    );
    bm(
        b,
        [0.80, -2.32, 2.46],
        [0.88, 2.32, 2.62],
        "metal_grey",
        0.01,
        None,
        None,
        "",
    );
    for (y0, y1) in [(-2.05f32, -0.06f32), (0.06, 2.05)] {
        b0(b, [-0.63, y0, 0.2], [-0.615, y1, 2.35], "st_glass");
    }
    bm(
        b,
        [-0.6, -2.16, 0.15],
        [0.55, -2.04, 2.4],
        "metal_dark",
        0.02,
        None,
        None,
        "",
    );
    for (y, s) in [(-2.168f32, -1.0f32), (-2.032, 1.0)] {
        ad(
            b,
            -0.02,
            y,
            0.3,
            2.25,
            0.95,
            if s < 0.0 { 0.0 } else { 180.0 },
        );
    }
    for k in 0..4 {
        bm(
            b,
            [-0.52 + k as f32 * 0.11, -1.5, 0.44],
            [-0.43 + k as f32 * 0.11, 1.4, 0.48],
            "wood_plank",
            0.005,
            None,
            None,
            "",
        );
    }
    for y in [-1.2f32, 0.0, 1.1] {
        b0(
            b,
            [-0.5, y - 0.03, 0.0],
            [-0.12, y + 0.03, 0.44],
            "metal_grey",
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn umbrella(
    b: &mut Builder,
    x: f32,
    y: f32,
    z: f32,
    r_: f32,
    c1: &str,
    c2: &str,
    n: usize,
    h: f32,
) {
    c0(b, [x, y, z - 2.1], [x, y, z + 0.02], 0.022, "metal_alu", 8);
    let a: Vec<f32> = (0..=n)
        .map(|i| i as f32 * 2.0 * PI / n as f32 + 0.2)
        .collect();
    for i in 0..n {
        let t0 = a[i];
        let t1 = a[i + 1];
        let mt = if i % 2 != 0 { c2 } else { c1 };
        let p: Vec<V3> = [
            (0.02f32, t0),
            (0.02, t1),
            (0.55, t1),
            (0.55, t0),
            (1.0, t0),
            (1.0, t1),
        ]
        .iter()
        .map(|&(f, t)| {
            [
                x + r_ * f * t.cos(),
                y + r_ * f * t.sin(),
                z - h * f.powf(1.6),
            ]
        })
        .collect();
        let e = [
            (p[4][0] + p[5][0]) / 2.0,
            (p[4][1] + p[5][1]) / 2.0,
            (p[4][2] + p[5][2]) / 2.0 + 0.035,
        ];
        let lo0 = [p[4][0], p[4][1], p[4][2] - 0.17];
        let lo1 = [p[5][0], p[5][1], p[5][2] - 0.17];
        let mut v = p.clone();
        v.push(e);
        let faces = vec![
            vec![0, 3, 2],
            vec![0, 2, 1],
            vec![3, 4, 6],
            vec![3, 6, 2],
            vec![6, 5, 2],
        ];
        let rn = i as f32 / n as f32;
        b.add(v, faces, mt, None, Some(rn), false);
        b.add(
            vec![p[4], p[5], lo1, lo0],
            vec![vec![0, 3, 2, 1]],
            mt,
            None,
            Some(rn),
            false,
        );
        let a0 = [p[0][0], p[0][1], p[0][2] - 0.02];
        let a4 = [p[4][0], p[4][1], p[4][2] - 0.02];
        bm0(b, a0, a4, 0.012, 0.012, "metal_alu");
    }
    cr(b, [x, y, z], [x, y, z + 0.12], 0.03, "metal_alu", 6, 0.0);
}

fn p_foodcart(b: &mut Builder) {
    let mut r = rng("cart");
    bm(
        b,
        [-0.55, -1.1, 0.45],
        [0.55, 1.1, 1.12],
        "metal_alu",
        0.03,
        None,
        None,
        "",
    );
    bm(
        b,
        [-0.60, -1.15, 1.12],
        [0.60, 1.15, 1.17],
        "metal_alu",
        0.01,
        None,
        None,
        "",
    );
    b0(b, [-0.56, -0.9, 0.52], [-0.565, 0.9, 1.0], "st_c_yellow");
    b0(b, [0.551, -1.0, 0.52], [0.562, 1.0, 1.04], "st_c_red");
    for (x, y) in [(-0.5f32, -0.6f32), (0.5, -0.6), (-0.5, 0.7), (0.5, 0.7)] {
        c0(
            b,
            [x - 0.04, y, 0.25],
            [x + 0.04, y, 0.25],
            0.25,
            "rubber_black",
            16,
        );
        c0(
            b,
            [x - 0.05, y, 0.25],
            [x + 0.05, y, 0.25],
            0.13,
            "metal_alu",
            12,
        );
    }
    for i in 0..3 {
        c0(
            b,
            [-0.2, -0.7 + i as f32 * 0.42, 1.17],
            [-0.2, -0.7 + i as f32 * 0.42, 1.24],
            0.17,
            "metal_galv",
            14,
        );
        c0(
            b,
            [-0.2, -0.7 + i as f32 * 0.42, 1.24],
            [-0.2, -0.7 + i as f32 * 0.42, 1.27],
            0.05,
            "metal_dark",
            8,
        );
    }
    b0(b, [0.15, -1.05, 1.17], [0.5, 1.05, 1.55], "st_glass");
    t0(
        b,
        &[
            [-0.55, 1.1, 0.9],
            [-0.55, 1.45, 1.0],
            [0.55, 1.45, 1.0],
            [0.55, 1.1, 0.9],
        ],
        0.02,
        "metal_alu",
        6,
        None,
    );
    let cols = [
        "st_c_red",
        "st_c_yellow",
        "st_c_green",
        "st_c_white",
        "st_c_orange",
    ];
    for _ in 0..16 {
        let x = r.uniform(0.2, 0.45);
        let y = r.uniform(-1.0, 1.0);
        let h = r.uniform(0.12, 0.26);
        let c = cols[r.choice(cols.len())];
        b.cyl(
            [x, y, 1.17],
            [x, y, 1.17 + h],
            0.03,
            c,
            7,
            None,
            true,
            None,
            true,
        );
    }
    umbrella(
        b,
        0.05,
        0.0,
        2.75,
        1.45,
        "st_cloth_red",
        "st_cloth_white",
        8,
        0.42,
    );
    bm(
        b,
        [-0.9, 0.6, 0.0],
        [-0.62, 1.0, 0.5],
        "st_c_blue",
        0.03,
        None,
        None,
        "",
    );
    c0(
        b,
        [0.75, -1.3, 0.0],
        [0.75, -1.3, 0.6],
        0.17,
        "metal_galv",
        12,
    );
    bm(
        b,
        [-0.95, -0.9, 0.0],
        [-0.62, -0.45, 0.34],
        "st_c_red",
        0.03,
        None,
        None,
        "",
    );
}

fn p_vendor(b: &mut Builder) {
    let mut r = rng("vendor");
    bm(
        b,
        [-0.66, -1.2, 0.35],
        [0.66, 1.2, 2.35],
        "st_c_brown",
        0.04,
        None,
        None,
        "",
    );
    bm(
        b,
        [-0.74, -1.28, 2.35],
        [0.74, 1.28, 2.50],
        "st_c_white",
        0.04,
        None,
        None,
        "",
    );
    bm(
        b,
        [-0.3, -0.5, 2.5],
        [0.2, 0.3, 2.72],
        "metal_alu",
        0.03,
        None,
        None,
        "",
    );
    c0(
        b,
        [0.35, 0.8, 2.5],
        [0.35, 0.8, 2.85],
        0.09,
        "metal_galv",
        10,
    );
    b0(
        b,
        [-0.67, -0.95, 1.15],
        [-0.655, 0.95, 2.1],
        "st_glass_dark",
    );
    bm(
        b,
        [-0.95, -1.0, 1.08],
        [-0.64, 1.0, 1.12],
        "metal_alu",
        0.01,
        None,
        None,
        "",
    );
    b.add(
        vec![
            [-0.67, -1.0, 2.15],
            [-0.67, 1.0, 2.15],
            [-1.3, 1.0, 2.42],
            [-1.3, -1.0, 2.42],
        ],
        vec![vec![0, 1, 2, 3], vec![3, 2, 1, 0]],
        "st_cloth_red",
        None,
        None,
        false,
    );
    for x in [-0.5f32, 0.5] {
        for y in [-0.75f32, 0.75] {
            c0(
                b,
                [x - 0.06, y, 0.3],
                [x + 0.06, y, 0.3],
                0.3,
                "rubber_black",
                16,
            );
        }
    }
    let cols = ["st_c_yellow", "st_c_red", "st_c_white", "st_c_orange"];
    for _ in 0..26 {
        let y = r.uniform(-0.9, 0.9);
        let zs = [0.55f32, 0.82];
        let z = zs[r.choice(2)];
        let c = cols[r.choice(cols.len())];
        b0(b, [-0.69, y, z], [-0.665, y + 0.16, z + 0.2], c);
    }
    ad(b, 0.0, -1.212, 0.6, 2.1, 1.0, 0.0);
    b0(b, [0.66, -0.9, 0.7], [0.672, 0.9, 1.9], "st_c_cream");
}

fn p_newsstand(b: &mut Builder) {
    let mut r = rng("news");
    let (w, l, h) = (1.1f32, 2.4f32, 2.35f32);
    bm(
        b,
        [-w, -l, 0.02],
        [w, l, h],
        "metal_grey",
        0.02,
        None,
        None,
        "",
    );
    let n = 12usize;
    let a = linspace(0.0, std::f32::consts::PI, n + 1);
    let mut v: Vec<V3> = Vec::new();
    for y in [-l - 0.2, l + 0.2] {
        for &t in &a {
            v.push([-(w + 0.18) * t.cos(), y, h + 0.62 * t.sin()]);
        }
    }
    let faces: Vec<Vec<u32>> = (0..n)
        .map(|k| {
            let k = k as u32;
            vec![k + n as u32 + 1, k + n as u32 + 2, k + 1, k]
        })
        .collect();
    b.add(v.clone(), faces, "metal_galv", None, Some(0.4), true);
    let caps = vec![
        (0..=n as u32).rev().collect::<Vec<u32>>(),
        (0..=n as u32).map(|i| i + n as u32 + 1).collect(),
    ];
    b.add(v, caps, "st_glass_dark", None, None, false);
    for y in linspace(-l - 0.2, l + 0.2, 8) {
        let pts: Vec<V3> = a
            .iter()
            .map(|&t| [-(w + 0.19) * t.cos(), y, h + 0.64 * t.sin()])
            .collect();
        t0(b, &pts, 0.02, "metal_galv", 5, Some(0.01));
    }
    bm(
        b,
        [-w - 0.22, -l - 0.22, h - 0.06],
        [w + 0.22, l + 0.22, h + 0.03],
        "metal_galv",
        0.02,
        None,
        None,
        "",
    );
    b0(
        b,
        [-w - 0.012, -l + 0.5, 0.9],
        [-w, l - 0.5, 2.1],
        "interior_dark",
    );
    bm(
        b,
        [-w - 1.2, -l + 0.3, 2.16],
        [-w, l - 0.3, 2.24],
        "metal_dark",
        0.01,
        None,
        None,
        "",
    );
    let cols = [
        "st_c_red",
        "st_c_blue",
        "st_c_yellow",
        "st_c_white",
        "st_c_orange",
        "st_c_teal",
        "st_c_cream",
    ];
    for i in 0..44 {
        let y = -l + 0.4 + (i % 22) as f32 * 0.19;
        let z = 0.25 + 0.34 * (i / 22) as f32;
        let c = cols[r.choice(cols.len())];
        b0(b, [-w - 0.05, y, z], [-w - 0.02, y + 0.15, z + 0.24], c);
    }
    for y0 in [-1.9f32, -0.2] {
        b.add(
            vec![
                [w + 0.012, y0, 0.5],
                [w + 0.012, y0 + 1.5, 0.5],
                [w + 0.012, y0 + 1.5, 2.1],
                [w + 0.012, y0, 2.1],
            ],
            vec![vec![0, 1, 2, 3]],
            "st_poster",
            Some(unit_uv()),
            Some(r.random()),
            false,
        );
    }
    b.add(
        vec![
            [-0.8, -l - 0.012, 0.5],
            [0.8, -l - 0.012, 0.5],
            [0.8, -l - 0.012, 2.1],
            [-0.8, -l - 0.012, 2.1],
        ],
        vec![vec![0, 1, 2, 3]],
        "st_poster",
        Some(unit_uv()),
        Some(0.7),
        false,
    );
}

fn p_booth(b: &mut Builder) {
    let w = 0.66f32;
    bm(
        b,
        [-w - 0.06, -w - 0.06, 0.0],
        [w + 0.06, w + 0.06, 0.12],
        "metal_dark",
        0.01,
        None,
        None,
        "",
    );
    bm(
        b,
        [-w, -w, 0.1],
        [w, w, 2.75],
        "st_c_red",
        0.03,
        None,
        None,
        "",
    );
    bm(
        b,
        [-w - 0.08, -w - 0.08, 2.72],
        [w + 0.08, w + 0.08, 2.92],
        "st_c_red",
        0.04,
        None,
        None,
        "",
    );
    bm(
        b,
        [-0.5, -0.5, 2.9],
        [0.5, 0.5, 3.06],
        "st_c_red",
        0.05,
        None,
        None,
        "",
    );
    for k in 0..4 {
        let m = Mat4::r(90.0 * k as f32, 2);
        b.boxm(
            [-0.5, -w - 0.012, 0.95],
            [0.5, -w + 0.01, 2.2],
            "st_glass_dark",
            0.0,
            Some(m),
            None,
            "",
        );
        for x in [-0.5f32, -0.17, 0.17, 0.5] {
            b.boxm(
                [x - 0.02, -w - 0.03, 0.95],
                [x + 0.02, -w, 2.2],
                "st_c_red",
                0.0,
                Some(m),
                None,
                "",
            );
        }
        for z in [0.95f32, 1.37, 1.78, 2.2] {
            b.boxm(
                [-0.5, -w - 0.03, z - 0.02],
                [0.5, -w, z + 0.02],
                "st_c_red",
                0.0,
                Some(m),
                None,
                "",
            );
        }
        b.boxm(
            [-0.5, -w - 0.02, 2.36],
            [0.5, -w, 2.60],
            "st_c_white",
            0.0,
            Some(m),
            None,
            "",
        );
    }
}

fn p_pillar(b: &mut Builder) {
    bm(
        b,
        [-0.62, -0.45, 0.0],
        [0.62, 0.45, 0.16],
        "metal_dark",
        0.02,
        None,
        None,
        "",
    );
    bm(
        b,
        [-0.58, -0.40, 0.15],
        [0.58, 0.40, 2.75],
        "st_c_black",
        0.03,
        None,
        None,
        "",
    );
    bm(
        b,
        [-0.68, -0.50, 2.74],
        [0.68, 0.50, 2.95],
        "st_c_white",
        0.04,
        None,
        None,
        "",
    );
    for s in [-1.0f32, 1.0] {
        ad(
            b,
            0.0,
            s * 0.408,
            0.5,
            2.5,
            1.0,
            if s < 0.0 { 0.0 } else { 180.0 },
        );
    }
}

fn p_linkkiosk(b: &mut Builder) {
    bm(
        b,
        [-0.42, -0.16, 0.0],
        [0.42, 0.16, 2.85],
        "metal_dark",
        0.03,
        None,
        None,
        "",
    );
    for s in [-1.0f32, 1.0] {
        ad(
            b,
            0.0,
            s * 0.168,
            0.55,
            2.5,
            0.72,
            if s < 0.0 { 0.0 } else { 180.0 },
        );
    }
    bm(
        b,
        [-0.43, -0.17, 2.84],
        [0.43, 0.17, 2.89],
        "st_c_teal",
        0.01,
        None,
        None,
        "",
    );
}

fn p_planter(b: &mut Builder) {
    cr(
        b,
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 0.62],
        0.48,
        "concrete_clean",
        18,
        0.64,
    );
    r0(b, [0.0, 0.0, 0.56], 0.68, 0.56, 0.08, "concrete_clean", 24);
    c0(b, [0.0, 0.0, 0.5], [0.0, 0.0, 0.58], 0.56, "soil", 18);
}

fn p_boxplanter(b: &mut Builder) {
    bm(
        b,
        [-0.95, -0.42, 0.04],
        [0.95, 0.42, 0.68],
        "wood_plank",
        0.02,
        None,
        None,
        "",
    );
    bm(
        b,
        [-0.98, -0.45, 0.62],
        [0.98, 0.45, 0.70],
        "metal_dark",
        0.01,
        None,
        None,
        "",
    );
    b0(b, [-0.88, -0.35, 0.6], [0.88, 0.35, 0.705], "soil");
}

fn p_treebox(b: &mut Builder) {
    for x in [-0.6f32, 0.6] {
        b0(
            b,
            [x - 0.12, -0.8, 0.0],
            [x + 0.12, 0.8, 0.07],
            "metal_dark",
        );
    }
    for k in 0..4 {
        let m = Mat4::r(90.0 * k as f32, 2);
        bm(
            b,
            [-0.90, -0.90, 0.06],
            [0.90, -0.86, 0.56],
            "metal_grey",
            0.006,
            Some(m),
            None,
            "",
        );
        bm(
            b,
            [-0.92, -0.93, 0.53],
            [0.92, -0.83, 0.57],
            "metal_dark",
            0.008,
            Some(m),
            None,
            "",
        );
        bm(
            b,
            [-0.92, -0.93, 0.05],
            [-0.83, -0.84, 0.57],
            "metal_dark",
            0.008,
            Some(m),
            None,
            "",
        );
        for x in [-0.45f32, 0.0, 0.45] {
            b.boxm(
                [x - 0.02, -0.915, 0.08],
                [x + 0.02, -0.90, 0.52],
                "metal_dark",
                0.0,
                Some(m),
                None,
                "",
            );
        }
        b.boxm(
            [-0.80, -0.912, 0.22],
            [0.80, -0.903, 0.34],
            "st_c_yellow",
            0.0,
            Some(m),
            None,
            "",
        );
    }
    b0(b, [-0.87, -0.87, 0.40], [0.87, 0.87, 0.50], "soil");
}

fn p_bollard(b: &mut Builder) {
    c0(b, [0.0, 0.0, 0.0], [0.0, 0.0, 0.95], 0.075, "metal_alu", 12);
    cr(
        b,
        [0.0, 0.0, 0.95],
        [0.0, 0.0, 1.0],
        0.075,
        "metal_alu",
        12,
        0.03,
    );
    c0(b, [0.0, 0.0, 0.0], [0.0, 0.0, 0.03], 0.12, "metal_dark", 12);
    r0(b, [0.0, 0.0, 0.78], 0.079, 0.07, 0.07, "st_c_yellow", 12);
}

fn p_cone(b: &mut Builder) {
    bm(
        b,
        [-0.19, -0.19, 0.0],
        [0.19, 0.19, 0.035],
        "st_c_black",
        0.008,
        None,
        None,
        "",
    );
    cr(
        b,
        [0.0, 0.0, 0.03],
        [0.0, 0.0, 0.72],
        0.14,
        "st_c_orange",
        14,
        0.028,
    );
    for z in [0.32f32, 0.50] {
        let r1 = 0.1445 - 0.162 * z;
        let r2 = 0.1445 - 0.162 * (z + 0.1);
        ccr(
            b,
            [0.0, 0.0, z],
            [0.0, 0.0, z + 0.1],
            r1,
            "st_c_white",
            14,
            Some(r2),
            false,
        );
    }
}

fn p_post(b: &mut Builder) {
    b0(b, [-0.025, -0.012, 0.0], [0.025, 0.012, 3.0], "metal_galv");
    for (z, h, c) in [
        (2.75f32, 0.42f32, "st_c_red"),
        (2.3, 0.42, "st_c_white"),
        (1.95, 0.25, "st_c_green"),
    ] {
        b0(
            b,
            [-0.15, 0.013, z - h / 2.0],
            [0.15, 0.019, z + h / 2.0],
            "st_c_white",
        );
        b0(
            b,
            [-0.12, 0.019, z - h * 0.32],
            [0.12, 0.022, z + h * 0.32],
            c,
        );
    }
}

fn p_stop(b: &mut Builder) {
    c0(b, [0.0, 0.0, 0.0], [0.0, 0.0, 3.1], 0.03, "st_c_blue", 8);
    c0(
        b,
        [0.0, 0.03, 2.8],
        [0.0, 0.045, 2.8],
        0.36,
        "st_c_blue",
        16,
    );
    c0(
        b,
        [0.0, 0.045, 2.8],
        [0.0, 0.05, 2.8],
        0.28,
        "st_c_white",
        16,
    );
    b0(b, [-0.2, 0.03, 1.5], [0.2, 0.05, 2.2], "st_c_white");
}

fn p_jersey(b: &mut Builder) {
    let prof = [
        (-0.30f32, 0.0f32),
        (0.30, 0.0),
        (0.30, 0.08),
        (0.12, 0.30),
        (0.085, 0.81),
        (-0.085, 0.81),
        (-0.12, 0.30),
        (-0.30, 0.08),
    ];
    let mut v: Vec<V3> = Vec::new();
    for x in [-1.5f32, 1.5] {
        for &(y, z) in &prof {
            v.push([y, x, z]);
        }
    }
    let n = 8usize;
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for k in 0..n {
        let j = (k + 1) % n;
        faces.push(vec![(k + n) as u32, (j + n) as u32, j as u32, k as u32]);
    }
    b.add(v.clone(), faces, "concrete_dirty", None, Some(0.4), false);
    let caps = vec![
        (0..n as u32).collect::<Vec<u32>>(),
        (0..n as u32)
            .rev()
            .map(|i| i + n as u32)
            .collect::<Vec<u32>>(),
    ];
    b.add(v, caps, "concrete_dirty", None, None, false);
    b0(b, [-0.1, -1.2, 0.6], [0.0, -1.0, 0.7], "st_c_yellow");
}

fn p_barrier(b: &mut Builder) {
    t0(
        b,
        &[
            [-1.15, 0.0, 0.12],
            [-1.15, 0.0, 1.08],
            [1.15, 0.0, 1.08],
            [1.15, 0.0, 0.12],
            [-1.15, 0.0, 0.13],
        ],
        0.02,
        "metal_galv",
        7,
        Some(0.10),
    );
    for x in arange(-1.0, 1.01, 0.125) {
        ccr(
            b,
            [x, 0.0, 0.15],
            [x, 0.0, 1.06],
            0.008,
            "metal_galv",
            4,
            None,
            false,
        );
    }
    for x in [-0.9f32, 0.9] {
        bm0(b, [x, -0.3, 0.02], [x, 0.3, 0.02], 0.05, 0.02, "metal_galv");
    }
}

fn p_police(b: &mut Builder) {
    bm0(
        b,
        [-1.2, 0.0, 0.95],
        [1.2, 0.0, 0.95],
        0.04,
        0.2,
        "st_c_blue",
    );
    for i in 0..5 {
        b0(
            b,
            [-1.0 + i as f32 * 0.5, -0.026, 0.88],
            [-0.75 + i as f32 * 0.5, 0.026, 1.02],
            "st_c_white",
        );
    }
    for x in [-0.95f32, 0.95] {
        for s in [-1.0f32, 1.0] {
            bm0(
                b,
                [x, s * 0.34, 0.0],
                [x, 0.0, 0.98],
                0.06,
                0.03,
                "st_c_blue",
            );
        }
    }
}

fn p_bench(b: &mut Builder) {
    for k in 0..5 {
        bm(
            b,
            [-0.95, -0.25 + k as f32 * 0.105, 0.43],
            [0.95, -0.16 + k as f32 * 0.105, 0.47],
            "wood_plank",
            0.006,
            None,
            None,
            "",
        );
    }
    for k in 0..3 {
        bm(
            b,
            [-0.95, -0.30 - 0.02 * k as f32, 0.56 + k as f32 * 0.13],
            [0.95, -0.27 - 0.02 * k as f32, 0.66 + k as f32 * 0.13],
            "wood_plank",
            0.006,
            None,
            None,
            "",
        );
    }
    for x in [-0.8f32, 0.0, 0.8] {
        t0(
            b,
            &[
                [x, 0.24, 0.0],
                [x, 0.24, 0.41],
                [x, -0.26, 0.41],
                [x, -0.36, 0.95],
            ],
            0.022,
            "st_c_black",
            6,
            Some(0.05),
        );
        bm0(b, [x, -0.2, 0.4], [x, -0.3, 0.0], 0.04, 0.02, "st_c_black");
    }
}

fn chair(b: &mut Builder, x: f32, y: f32, a: f32, c: &str) {
    let m = Mat4::t(x, y, 0.0).mul(Mat4::r(a, 2));
    bm(
        b,
        [-0.2, -0.2, 0.44],
        [0.2, 0.2, 0.46],
        c,
        0.005,
        Some(m),
        None,
        "",
    );
    for i in [-0.18f32, 0.18] {
        for j in [-0.18f32, 0.18] {
            bm0(
                b,
                m.point([i, j, 0.45]),
                m.point([i * 1.15, j * 1.15, 0.0]),
                0.018,
                0.018,
                c,
            );
        }
    }
    for z in [0.62f32, 0.75, 0.88] {
        b.boxm(
            [-0.2, -0.225, z],
            [0.2, -0.205, z + 0.07],
            c,
            0.0,
            Some(m),
            None,
            "",
        );
    }
    for i in [-0.19f32, 0.19] {
        b.boxm(
            [i - 0.012, -0.225, 0.45],
            [i + 0.012, -0.205, 0.95],
            c,
            0.0,
            Some(m),
            None,
            "",
        );
    }
}

fn cafe(b: &mut Builder, c: &str, parasol: Option<&str>) {
    c0(b, [0.0, 0.0, 0.72], [0.0, 0.0, 0.74], 0.36, c, 20);
    c0(b, [0.0, 0.0, 0.0], [0.0, 0.0, 0.72], 0.025, "metal_dark", 8);
    c0(b, [0.0, 0.0, 0.0], [0.0, 0.0, 0.03], 0.22, "metal_dark", 14);
    let seed = match parasol {
        Some(p) => format!("('{}', '{}')", c, p),
        None => format!("('{}', None)", c),
    };
    let mut r = rng(seed);
    let cnt = if parasol.is_some() { 3 } else { 4 };
    let base = if parasol.is_some() { 120.0 } else { 90.0 };
    for k in 0..cnt {
        let a = k as f32 * base + r.uniform(-25.0, 25.0);
        let ar = a.to_radians();
        let x = 0.62 * ar.cos();
        let y = 0.62 * ar.sin();
        let yaw = a + 90.0 + r.uniform(-20.0, 20.0);
        chair(b, x, y, yaw, c);
    }
    c0(
        b,
        [0.1, 0.08, 0.74],
        [0.1, 0.08, 0.84],
        0.035,
        "st_c_white",
        8,
    );
    b0(b, [-0.2, -0.12, 0.74], [-0.02, 0.04, 0.75], "st_c_cream");
    if let Some(p) = parasol {
        let c2 = if p == "st_cloth_red" {
            "st_cloth_white"
        } else {
            p
        };
        umbrella(b, 0.0, 0.0, 2.5, 1.2, p, c2, 8, 0.38);
    }
}

fn p_mast(b: &mut Builder) {
    c0(b, [0.0, 0.0, 0.0], [0.0, 0.0, 0.05], 0.24, "metal_dark", 14);
    cr(
        b,
        [0.0, 0.0, 0.04],
        [0.0, 0.0, 6.6],
        0.075,
        "metal_dark",
        10,
        0.05,
    );
    for z in [5.4f32, 6.45] {
        bm0(b, [-0.85, 0.0, z], [0.85, 0.0, z], 0.07, 0.07, "metal_dark");
        for x in [-0.75f32, -0.25, 0.25, 0.75] {
            let m = Mat4::t(x, 0.12, z - 0.02).mul(Mat4::r(35.0, 0));
            bm(
                b,
                [-0.14, -0.06, -0.12],
                [0.14, 0.07, 0.12],
                "metal_grey",
                0.02,
                Some(m),
                None,
                "",
            );
            bm(
                b,
                [-0.12, 0.07, -0.10],
                [0.12, 0.076, 0.10],
                "st_c_cream",
                0.0,
                Some(m),
                None,
                "",
            );
        }
    }
}

fn p_steam(b: &mut Builder) {
    c0(b, [0.0, 0.0, 0.0], [0.0, 0.0, 0.06], 0.42, "metal_dark", 18);
    r0(b, [0.0, 0.0, 0.05], 0.25, 0.23, 2.1, "st_c_orange", 18);
    for z in [0.45f32, 1.0, 1.55] {
        r0(b, [0.0, 0.0, z], 0.256, 0.24, 0.22, "st_c_white", 18);
    }
    for a in [0.0f32, 2.1, 4.2] {
        bm0(
            b,
            [0.4 * a.cos(), 0.4 * a.sin(), 0.03],
            [0.24 * a.cos(), 0.24 * a.sin(), 1.1],
            0.03,
            0.03,
            "metal_dark",
        );
    }
}

fn p_manhole(b: &mut Builder) {
    c0(b, [0.0, 0.0, -0.02], [0.0, 0.0, 0.012], 0.41, "st_iron", 28);
    r0(b, [0.0, 0.0, -0.02], 0.47, 0.415, 0.034, "st_iron", 28);
    for x in [-0.2f32, 0.2] {
        c0(b, [x, 0.0, 0.012], [x, 0.0, 0.0135], 0.025, "st_c_black", 8);
    }
}

fn p_manhole2(b: &mut Builder) {
    p_manhole(b);
    r0(b, [0.0, 0.0, -0.02], 0.74, 0.47, 0.0285, "st_seal", 28);
}

fn p_plate(b: &mut Builder) {
    bm(
        b,
        [-1.25, -1.6, 0.012],
        [1.25, 1.6, 0.037],
        "metal_rust_dark",
        0.01,
        None,
        None,
        "",
    );
    for x in [-1.0f32, 1.0] {
        for y in [-1.35f32, 1.35] {
            c0(b, [x, y, 0.037], [x, y, 0.039], 0.05, "st_c_black", 10);
        }
    }
    b0(b, [-1.36, -1.72, 0.0126], [1.36, 1.72, 0.0146], "st_seal");
}

fn p_drain(b: &mut Builder) {
    b0(
        b,
        [-0.26, -0.46, 0.0127],
        [0.26, 0.46, 0.0145],
        "interior_dark",
    );
    for i in 0..13 {
        b0(
            b,
            [-0.26, -0.46 + i as f32 * 0.075, 0.012],
            [0.26, -0.425 + i as f32 * 0.075, 0.026],
            "st_iron",
        );
    }
    for x in [-0.26f32, 0.0, 0.26] {
        b0(
            b,
            [x - 0.02, -0.48, 0.012],
            [x + 0.02, 0.48, 0.028],
            "st_iron",
        );
    }
}

fn p_grate(b: &mut Builder) {
    b0(
        b,
        [-0.75, -0.46, -0.16],
        [0.75, 0.46, -0.155],
        "interior_dark",
    );
    for i in 0..18 {
        b0(
            b,
            [-0.74, -0.45 + i as f32 * 0.052, -0.05],
            [0.74, -0.428 + i as f32 * 0.052, 0.004],
            "metal_galv_dirty",
        );
    }
    for x in arange(-0.74, 0.75, 0.247) {
        b0(
            b,
            [x - 0.012, -0.46, -0.05],
            [x + 0.012, 0.46, 0.005],
            "metal_galv_dirty",
        );
    }
    for lo in [-0.75f32, 0.73] {
        b0(
            b,
            [lo, -0.46, -0.06],
            [lo + 0.02, 0.46, 0.008],
            "metal_dark",
        );
    }
    for s in [-0.46f32, 0.442] {
        b0(b, [-0.75, s, -0.06], [0.75, s + 0.018, 0.008], "metal_dark");
    }
}

fn p_shed(b: &mut Builder) {
    for x in [-1.5f32, 1.5] {
        for y in [-1.5f32, 0.0] {
            c0(b, [x, y, 0.0], [x, y, 2.75], 0.05, "metal_galv_dirty", 8);
            b0(
                b,
                [x - 0.1, y - 0.1, 0.0],
                [x + 0.1, y + 0.1, 0.04],
                "wood_plank",
            );
        }
        b.ibeam(
            [x, -1.5, 2.83],
            [x, 1.5, 2.83],
            0.10,
            0.18,
            "st_c_green",
            0.015,
            [0.0, 0.0, 1.0],
            None,
        );
        bm0(b, [x, -1.5, 1.2], [x, 0.0, 2.6], 0.03, 0.03, "metal_galv");
        bm0(b, [x, 0.0, 1.2], [x, -1.5, 2.6], 0.03, 0.03, "metal_galv");
    }
    for y in [-1.5f32, -0.75, 0.0, 0.75] {
        b.ibeam(
            [-1.65, y, 2.99],
            [1.65, y, 2.99],
            0.08,
            0.14,
            "metal_galv_dirty",
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    for i in 0..12 {
        b0(
            b,
            [-1.7, -1.5 + i as f32 * 0.25 + 0.006, 3.06],
            [1.7, -1.256 + i as f32 * 0.25, 3.11],
            "wood_plank",
        );
    }
    b0(b, [1.62, -1.5, 3.1], [1.66, 1.49, 4.1], "st_c_green");
    for y in [-1.5f32, -0.5, 0.5] {
        b0(b, [1.60, y, 3.1], [1.69, y + 0.07, 4.14], "st_c_green");
    }
    bm(
        b,
        [-0.6, -0.06, 2.66],
        [0.6, 0.06, 2.74],
        "st_c_white",
        0.01,
        None,
        None,
        "",
    );
}

// ================================================================= registry / cache
pub const PROPS: &[&str] = &[
    "lamp",
    "signal",
    "ped",
    "hydrant",
    "mailbox",
    "newsbox",
    "bin",
    "bigbelly",
    "bikerack",
    "busdock",
    "shelter",
    "foodcart",
    "vendor",
    "newsstand",
    "booth",
    "pillar",
    "linkkiosk",
    "planter",
    "boxplanter",
    "treebox",
    "bollard",
    "cone",
    "post",
    "stop",
    "jersey",
    "barrier",
    "police",
    "bench",
    "cafe_red",
    "cafe_green",
    "cafe_um",
    "cafe_um2",
    "mast",
    "steam",
    "manhole",
    "manhole2",
    "plate",
    "drain",
    "grate",
    "shed",
    "ped_cafe_um",
    "ped_cafe_green",
    "ped_cafe_um2",
    "ped_cafe_red",
    "ped_foodcart",
    "ped_vendor",
    "ped_bench",
];

fn build_prop_into(kind: &str, b: &mut Builder) -> bool {
    match kind {
        "lamp" => p_lamp(b),
        "signal" => p_signal(b),
        "ped" => p_ped(b),
        "hydrant" => p_hydrant(b),
        "mailbox" => p_mailbox(b),
        "newsbox" => p_newsbox(b),
        "bin" => p_bin(b),
        "bigbelly" => p_bigbelly(b),
        "bikerack" => p_bikerack(b),
        "busdock" => p_busdock(b),
        "shelter" => p_shelter(b),
        "foodcart" | "ped_foodcart" => p_foodcart(b),
        "vendor" | "ped_vendor" => p_vendor(b),
        "newsstand" => p_newsstand(b),
        "booth" => p_booth(b),
        "pillar" => p_pillar(b),
        "linkkiosk" => p_linkkiosk(b),
        "planter" => p_planter(b),
        "boxplanter" => p_boxplanter(b),
        "treebox" => p_treebox(b),
        "bollard" => p_bollard(b),
        "cone" => p_cone(b),
        "post" => p_post(b),
        "stop" => p_stop(b),
        "jersey" => p_jersey(b),
        "barrier" => p_barrier(b),
        "police" => p_police(b),
        "bench" | "ped_bench" => p_bench(b),
        "cafe_red" | "ped_cafe_red" => cafe(b, "st_c_red", None),
        "cafe_green" | "ped_cafe_green" => cafe(b, "st_c_green", None),
        "cafe_um" | "ped_cafe_um" => cafe(b, "st_c_white", Some("st_cloth_red")),
        "cafe_um2" | "ped_cafe_um2" => cafe(b, "st_c_black", Some("st_cloth_white")),
        "mast" => p_mast(b),
        "steam" => p_steam(b),
        "manhole" => p_manhole(b),
        "manhole2" => p_manhole2(b),
        "plate" => p_plate(b),
        "drain" => p_drain(b),
        "grate" => p_grate(b),
        "shed" => p_shed(b),
        _ => return false,
    }
    true
}

fn prop_cache() -> &'static Mutex<HashMap<String, Arc<Mesh>>> {
    static C: OnceLock<Mutex<HashMap<String, Arc<Mesh>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `prop(kind)` do Python: malha em cache, base no centro, frente para +Y.
/// Constrói com `MB('prop_'+kind)` e retorna `None` para kind desconhecido.
pub fn prop_mesh(kind: &str) -> Option<Arc<Mesh>> {
    if !PROPS.contains(&kind) {
        return None;
    }
    let cache = prop_cache();
    if let Ok(map) = cache.lock() {
        if let Some(m) = map.get(kind) {
            return Some(m.clone());
        }
    }
    let mut b = Builder::new(&format!("prop_{kind}"));
    if !build_prop_into(kind, &mut b) {
        return None;
    }
    let mesh = Arc::new(b.mesh(&format!("st_{kind}")));
    if let Ok(mut map) = cache.lock() {
        map.insert(kind.to_string(), mesh.clone());
    }
    Some(mesh)
}
