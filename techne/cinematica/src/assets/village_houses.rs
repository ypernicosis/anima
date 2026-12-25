//! Port fiel de `examples/village/assets/houses.py`: casas de madeira e estuque com neve
//! profunda nos telhados, 15 projetos (cada tábua, balaústre, veneziana e pingente é uma parte),
//! colocadas nos lotes de `valley.py`.

#![allow(clippy::too_many_arguments)]

use std::sync::{Arc, OnceLock};

use crate::math::*;
use crate::mesh::{collection, place, Builder, Collection, Mesh, Part};

use super::util::{arange, gamma, linspace, sign, ss};
use super::valley::{self, fb, Seed};

/// Estrutura de uma casa (`design(i)` do Python): malha única, topos de chaminé (locais),
/// dimensões (L, W, ov) e posição local da porta.
#[derive(Clone)]
pub struct HouseDesign {
    pub mesh: Arc<Mesh>,
    pub tops: Vec<V3>,
    pub dims: (f32, f32, f32),
    pub door_at: V3,
}

static DESIGNS: [OnceLock<Arc<HouseDesign>>; 15] = [const { OnceLock::new() }; 15];

/// `design(i)` cacheado (o `lru_cache` do Python).
pub fn design(i: usize) -> Arc<HouseDesign> {
    DESIGNS[i].get_or_init(|| Arc::new(build_design(i))).clone()
}

pub fn design_dims(i: usize) -> (f32, f32, f32) {
    design(i).dims
}

pub fn design_door_at(i: usize) -> V3 {
    design(i).door_at
}

fn slope_frame(s: f32, zr: f32, p: f32) -> Mat4 {
    let (c, n) = p.sin_cos();
    Mat4([
        s,
        0.0,
        0.0,
        0.0,
        0.0,
        s * c,
        s * n,
        0.0,
        0.0,
        -n,
        c,
        zr,
        0.0,
        0.0,
        0.0,
        1.0,
    ])
}

fn snow_blanket(
    b: &mut Builder,
    lr: f32,
    a: f32,
    zr: f32,
    p: f32,
    depth: f32,
    seed: &str,
    holes: &[(f32, f32, f32)],
    slid: f32,
) {
    let x_half = lr / 2.0 + 0.14;
    let s_half = a + 0.20;
    let nu = ((2.0 * x_half / 0.13) as usize).max(1);
    let nv = ((2.0 * s_half / 0.13) as usize).max(1);
    let (c, n) = p.sin_cos();
    let mut rk = rng(seed);
    let k0 = rk.uniform(0.0, 400.0);
    let k1 = rk.uniform(0.0, 400.0);
    let edge = |e: f32, w: f32| -> f32 {
        let t = (e / w).clamp(0.0, 1.0);
        (1.0 - (1.0 - t) * (1.0 - t)).clamp(0.0, 1.0).sqrt()
    };
    let f = move |u: f32, v: f32| -> V3 {
        let x = (u * 2.0 - 1.0) * x_half;
        let s = (v * 2.0 - 1.0) * s_half;
        let wob = 0.10 * fb(x + k0, s + k1, 1.7, Seed::Edge, 2, 0.5);
        let ee = s_half - s.abs() + wob;
        let eg = x_half - x.abs() + wob * 0.7;
        let mut th = depth
            * (1.0
                + 0.30 * fb(x + k0, s + k1, 4.2, Seed::Th, 3, 0.5)
                + 0.10 * fb(x + k1, s, 0.9, Seed::Th2, 2, 0.5))
            * edge(ee, 0.42)
            * edge(eg, 0.36);
        th *= 1.0
            + 0.10
                * (6.3 * (s.abs() * 0.55 + 0.35 * fb(x + k0, s + k1, 3.1, Seed::Rip, 2, 0.5)))
                    .sin()
                * ss(0.2, 1.5, ee);
        let mut bare = 0.0f32;
        if slid != 0.0 {
            let e = fb(x + k0, 3.0 * sign(s) + k1, 5.5, Seed::Slid, 3, 0.5);
            let lim = s_half * (1.0 - slid * (0.5 + e).clamp(0.0, 1.2));
            bare = bare.max(ss(
                0.0,
                0.28,
                s.abs() - lim + 0.10 * fb(x, s, 0.7, Seed::Rag, 2, 0.5),
            ));
        }
        for &(hx, hs, rad) in holes {
            let factor = if s * sign(hs) > hs.abs() { 0.55 } else { 1.0 };
            let d = (x - hx).powi(2) + ((s - hs) * factor).powi(2);
            bare = bare.max(
                1.0 - ss(
                    rad * 0.8,
                    rad * 1.35,
                    d.sqrt() + 0.16 * fb(x + k0, s, 0.8, Seed::Hole, 2, 0.5),
                ),
            );
        }
        th = th * (1.0 - bare) - 0.10 * bare;
        let sm = (s * s + 0.09).sqrt() - 0.3;
        let ny = n * (s / 0.4).tanh();
        let nz = c + (1.0 - c) * (-(s / 0.4).powi(2)).exp();
        let sag = 0.10 * (1.0 - ee / 0.6).clamp(0.0, 1.0).powi(2);
        [x, s * c + ny * th, zr - sm * n + nz * th - sag]
    };
    b.grid(
        [0.0, 0.0, 0.0],
        [1e-9, 0.0, 0.0],
        [0.0, 1e-9, 0.0],
        nu,
        nv,
        "snow_roof",
        Some(&f),
        false,
        true,
        None,
    );
}

/// `slab(b, q, t, mat, rnd=None)` — sólido fino a partir de quatro cantos empurrados por `t`.
pub fn slab(b: &mut Builder, q: [V3; 4], t: V3, mat: &str, rnd: Option<f32>) {
    let mut verts = Vec::with_capacity(8);
    for &p in &q {
        verts.push(p);
    }
    for &p in &q {
        verts.push(add(p, t));
    }
    let faces = vec![
        vec![3, 2, 1, 0],
        vec![4, 5, 6, 7],
        vec![0, 1, 5, 4],
        vec![1, 2, 6, 5],
        vec![2, 3, 7, 6],
        vec![3, 0, 4, 7],
    ];
    b.add(verts, faces, mat, None, rnd, false);
}

pub fn window(
    b: &mut Builder,
    m_base: Mat4,
    x: f32,
    z: f32,
    w: f32,
    h: f32,
    shut: Option<&str>,
    frame: &str,
    snow: bool,
    y: f32,
) {
    let m = m_base.mul(Mat4::t(x, y, z));
    let k = b.rng.random();
    let t = 0.07f32;
    b.quad_unit(
        m.point([-w / 2.0, -0.015, 0.0]),
        m.point([w / 2.0, -0.015, 0.0]),
        m.point([w / 2.0, -0.015, h]),
        m.point([-w / 2.0, -0.015, h]),
        "win",
        Some(k),
    );
    let boxes = [
        ([-w / 2.0 - t, -0.08, -t], [w / 2.0 + t, 0.02, 0.0]),
        ([-w / 2.0 - t, -0.08, h], [w / 2.0 + t, 0.02, h + t]),
        ([-w / 2.0 - t, -0.08, 0.0], [-w / 2.0, 0.02, h]),
        ([w / 2.0, -0.08, 0.0], [w / 2.0 + t, 0.02, h]),
        ([-0.028, -0.06, 0.0], [0.028, 0.0, h]),
        (
            [-w / 2.0, -0.055, h * 0.62],
            [w / 2.0, 0.0, h * 0.62 + 0.045],
        ),
    ];
    for (lo, hi) in boxes {
        b.boxm(lo, hi, frame, 0.0, Some(m), Some(k), "");
    }
    b.boxm(
        [-w / 2.0 - 0.16, -0.22, -t - 0.06],
        [w / 2.0 + 0.16, 0.02, -t],
        frame,
        0.0,
        Some(m),
        None,
        "",
    );
    if snow {
        let ztop = -t + 0.05 + 0.08 * b.rng.random();
        b.boxm(
            [-w / 2.0 - 0.15, -0.23, -t],
            [w / 2.0 + 0.15, -0.05, ztop],
            "snow_roof",
            0.02,
            Some(m),
            None,
            "",
        );
    }
    if let Some(sh) = shut {
        for s in [-1.0f32, 1.0] {
            let sw = (w * 0.5).min(0.55);
            let x0 = s * (w / 2.0 + t + 0.02);
            let q = b.rng.random();
            for j in 0..4usize {
                let jf = j as f32;
                b.boxm(
                    [x0 + s * sw * jf / 4.0, -0.075, -0.03],
                    [x0 + s * (sw * (jf + 1.0) / 4.0 - 0.012), -0.03, h + 0.03],
                    sh,
                    0.0,
                    Some(m),
                    Some(q + 0.05 * jf),
                    "",
                );
            }
            for zz in [0.18f32, h - 0.25] {
                b.boxm(
                    [x0, -0.095, zz],
                    [x0 + s * sw, -0.075, zz + 0.09],
                    sh,
                    0.0,
                    Some(m),
                    Some(q),
                    "",
                );
            }
        }
    }
}

pub fn balcony(b: &mut Builder, m: Mat4, l: f32, z: f32, r: &mut Rng, wood: &str, d: f32) {
    b.boxm(
        [-l / 2.0, -d, z - 0.16],
        [l / 2.0, 0.0, z],
        wood,
        0.0,
        Some(m),
        None,
        "",
    );
    let n = (l / 1.6) as usize + 1;
    for x in linspace(-l / 2.0 + 0.2, l / 2.0 - 0.2, n) {
        b.boxm(
            [x - 0.07, -d - 0.12, z - 0.34],
            [x + 0.07, 0.0, z - 0.16],
            wood,
            0.0,
            Some(m),
            None,
            "",
        );
    }
    for x in arange(-l / 2.0 + 0.06, l / 2.0 - 0.05, 0.155) {
        b.boxm(
            [x - 0.055, -d - 0.02, z + 0.05],
            [x + 0.055, -d + 0.015, z + 0.95],
            wood,
            0.0,
            Some(m),
            None,
            "",
        );
    }
    b.boxm(
        [-l / 2.0 - 0.04, -d - 0.06, z + 0.93],
        [l / 2.0 + 0.04, -d + 0.08, z + 1.02],
        wood,
        0.0,
        Some(m),
        None,
        "",
    );
    for s in [-1.0f32, 1.0] {
        for y in arange(-d + 0.1, -0.05, 0.16) {
            b.boxm(
                [s * l / 2.0 - 0.02, y - 0.055, z + 0.05],
                [s * l / 2.0 + 0.02, y + 0.055, z + 0.95],
                wood,
                0.0,
                Some(m),
                None,
                "",
            );
        }
        b.boxm(
            [s * l / 2.0 - 0.06, -d, z + 0.93],
            [s * l / 2.0 + 0.06, 0.0, z + 1.02],
            wood,
            0.0,
            Some(m),
            None,
            "",
        );
    }
    let mut x = -l / 2.0;
    while x < l / 2.0 - 0.3 {
        let w = r.uniform(0.6, 1.9);
        let e = (x + w).min(l / 2.0);
        let ztop = z + 1.02 + r.uniform(0.09, 0.20);
        b.boxm(
            [x, -d - 0.09, z + 1.02],
            [e - 0.01, -d + 0.11, ztop],
            "snow_roof",
            0.035,
            Some(m),
            None,
            "",
        );
        let cond = r.random() < 0.25;
        x = e + if cond { r.uniform(0.1, 0.5) } else { 0.0 };
    }
    let ztop = z + r.uniform(0.08, 0.22);
    b.boxm(
        [-l / 2.0 + 0.05, -d + 0.1, z],
        [l / 2.0 - 0.05, -0.2, ztop],
        "snow_roof",
        0.04,
        Some(m),
        None,
        "",
    );
}

pub fn icicles(b: &mut Builder, x0: f32, x1: f32, y: f32, z: f32, r: &mut Rng, n: usize) {
    let count = (n / 9).max(2);
    let cs: Vec<f32> = (0..count).map(|_| r.uniform(x0, x1)).collect();
    let idxs: Vec<usize> = (0..n).map(|_| r.integers(0, cs.len())).collect();
    let norms: Vec<f32> = (0..n).map(|_| r.normal(0.55)).collect();
    for i in 0..n {
        let x = (cs[idxs[i]] + norms[i]).clamp(x0, x1);
        let h = gamma(r, 2.2, 0.12) + 0.06;
        let p = [x, y + r.normal(0.03), z];
        b.cyl(
            add(p, [0.0, 0.0, 0.05]),
            sub(p, [0.0, 0.0, h.min(0.95)]),
            0.014 + 0.018 * h,
            "ice",
            5,
            Some(0.0),
            false,
            None,
            true,
        );
    }
}

pub fn chimney(
    b: &mut Builder,
    x: f32,
    s: f32,
    zr: f32,
    p: f32,
    r: &mut Rng,
    mat: &str,
    tall: f32,
    w: f32,
) -> V3 {
    let y = s * p.cos();
    let z0 = zr - s.abs() * p.sin();
    let top = zr + tall;
    let k = r.random();
    b.boxm(
        [x - w / 2.0, y - w / 2.0, z0 - 1.0],
        [x + w / 2.0, y + w / 2.0, top],
        mat,
        0.02,
        None,
        Some(k),
        "",
    );
    b.boxm(
        [x - w / 2.0 - 0.07, y - w / 2.0 - 0.07, top - 0.22],
        [x + w / 2.0 + 0.07, y + w / 2.0 + 0.07, top - 0.06],
        "limestone",
        0.02,
        None,
        None,
        "",
    );
    for (a, c) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        b.boxm(
            [x + a * w * 0.36 - 0.07, y + c * w * 0.36 - 0.07, top],
            [x + a * w * 0.36 + 0.07, y + c * w * 0.36 + 0.07, top + 0.26],
            mat,
            0.0,
            None,
            Some(k),
            "",
        );
    }
    b.boxm(
        [x - w / 2.0 - 0.10, y - w / 2.0 - 0.10, top + 0.26],
        [x + w / 2.0 + 0.10, y + w / 2.0 + 0.10, top + 0.34],
        "limestone",
        0.015,
        None,
        None,
        "",
    );
    let e = w / 2.0 + 0.10;
    let snow = move |u: f32, v: f32| -> V3 {
        let a = (1.0 - (2.0 * u - 1.0).powi(4)).clamp(0.0, 1.0);
        let b = (1.0 - (2.0 * v - 1.0).powi(4)).clamp(0.0, 1.0);
        [0.0, 0.0, 0.30 * (a * b).sqrt()]
    };
    b.grid(
        [x - e, y - e, top + 0.335],
        [2.0 * e, 0.0, 0.0],
        [0.0, 2.0 * e, 0.0],
        12,
        12,
        "snow_roof",
        Some(&snow),
        false,
        true,
        None,
    );
    b.boxm(
        [x - w / 2.0 + 0.05, y - w / 2.0 + 0.05, top - 0.05],
        [x + w / 2.0 - 0.05, y + w / 2.0 - 0.05, top + 0.02],
        "interior_dark",
        0.0,
        None,
        None,
        "",
    );
    [x, y, top + 0.18]
}

#[allow(clippy::too_many_arguments)]
pub fn roof(
    b: &mut Builder,
    l: f32,
    w: f32,
    zr: f32,
    p: f32,
    ov: f32,
    og: f32,
    r: &mut Rng,
    depth: f32,
    slid: f32,
    holes: &[(f32, f32, f32)],
    seed: &str,
    wood: &str,
) -> f32 {
    let a = (w / 2.0 + ov) / p.cos();
    let lr = l + 2.0 * og;
    for s in [-1.0f32, 1.0] {
        let m = slope_frame(s, zr, p);
        b.boxm(
            [-lr / 2.0, 0.0, -0.17],
            [lr / 2.0, a, -0.03],
            wood,
            0.0,
            Some(m),
            None,
            "",
        );
        for x in arange(-lr / 2.0 + 0.25, lr / 2.0 - 0.1, 0.85) {
            b.boxm(
                [x - 0.06, a - ov / p.cos() - 0.1, -0.33],
                [x + 0.06, a - 0.02, -0.17],
                wood,
                0.0,
                Some(m),
                None,
                "",
            );
        }
        for x in [-lr / 2.0, lr / 2.0] {
            b.boxm(
                [x - 0.035, 0.0, -0.32],
                [x + 0.035, a + 0.04, 0.05],
                wood,
                0.0,
                Some(m),
                None,
                "",
            );
            b.boxm(
                [x - 0.06, 0.0, -0.10],
                [x + 0.06, a + 0.04, 0.07],
                wood,
                0.0,
                Some(m),
                None,
                "",
            );
        }
        let hs: Vec<(f32, f32, f32)> = holes
            .iter()
            .copied()
            .filter(|h| sign(h.1) == s || h.1.abs() < 0.5)
            .collect();
        for y in arange(0.1, a - 0.1, 0.30) {
            let mut x = -lr / 2.0 + r.uniform(0.0, 0.25);
            while x < lr / 2.0 {
                let wd = r.uniform(0.17, 0.34);
                let near_slid = slid != 0.0 && y > a * (1.0 - slid * 1.3) - 0.6;
                let near_hole = hs.iter().any(|h| {
                    ((s * (x + wd / 2.0) - h.0).powi(2) + (y - h.1.abs()).powi(2)).sqrt()
                        < h.2 * 2.4
                });
                if near_slid || near_hole {
                    let dz = r.uniform(0.0, 0.014);
                    let x1 = (x + wd - 0.012).min(lr / 2.0);
                    let pts = [
                        m.point([x, y, -0.02 + dz]),
                        m.point([x1, y, -0.02 + dz]),
                        m.point([x1, y + 0.38, 0.012 + dz]),
                        m.point([x, y + 0.38, 0.012 + dz]),
                    ];
                    slab(b, pts, mul(m.dir([0.0, 0.0, 1.0]), 0.022), "shingle", None);
                }
                x += wd;
            }
        }
        for y in [0.25, a * 0.5, a - ov / p.cos() - 0.15] {
            for x in [-1.0f32, 1.0] {
                b.boxm(
                    [x * (l / 2.0 - 0.2), y - 0.10, -0.42],
                    [x * (lr / 2.0 - 0.12), y + 0.10, -0.17],
                    wood,
                    0.0,
                    Some(m),
                    None,
                    "",
                );
            }
        }
        let e = m.point([0.0, a + 0.10, -0.03]);
        icicles(
            b,
            -lr / 2.0 + 0.1,
            lr / 2.0 - 0.1,
            e[1],
            e[2],
            r,
            (lr * 5.5) as usize,
        );
    }
    snow_blanket(b, lr, a, zr, p, depth, seed, holes, slid);
    a
}

#[allow(clippy::too_many_arguments)]
pub fn walls(
    b: &mut Builder,
    l: f32,
    w: f32,
    h1: f32,
    h: f32,
    zr: f32,
    p: f32,
    r: &mut Rng,
    wood: &str,
    log: bool,
    plast: &str,
) -> Vec<(Mat4, f32)> {
    let frames_ = vec![
        (Mat4::t(0.0, -w / 2.0, 0.0), l),
        (Mat4::t(l / 2.0, 0.0, 0.0).mul(Mat4::r(90.0, 2)), w),
        (Mat4::t(0.0, w / 2.0, 0.0).mul(Mat4::r(180.0, 2)), l),
        (Mat4::t(-l / 2.0, 0.0, 0.0).mul(Mat4::r(-90.0, 2)), w),
    ];
    b.boxm(
        [-l / 2.0, -w / 2.0, -4.0],
        [l / 2.0, w / 2.0, h1],
        plast,
        0.03,
        None,
        None,
        "",
    );
    b.boxm(
        [-l / 2.0 - 0.06, -w / 2.0 - 0.06, -4.0],
        [l / 2.0 + 0.06, w / 2.0 + 0.06, 0.55],
        "limestone",
        0.03,
        None,
        None,
        "",
    );
    b.boxm(
        [-l / 2.0 + 0.06, -w / 2.0 + 0.06, h1 - 0.1],
        [l / 2.0 - 0.06, w / 2.0 - 0.06, h],
        wood,
        0.0,
        None,
        None,
        "",
    );
    for (i, &(m, ll)) in frames_.iter().enumerate() {
        let bh = if log { 0.235f32 } else { 0.19f32 };
        let x1 = ll / 2.0 + if log { 0.30 } else { 0.03 };
        for z in arange(h1, h - 0.02, bh) {
            let mut x = -x1;
            while x < x1 - 0.01 {
                let mut e = (x + r.uniform(3.0, 5.5)).min(x1);
                if x1 - e < 1.0 {
                    e = x1;
                }
                let y = r.uniform(0.0, 0.012);
                let zoff = if log && i % 2 == 1 { bh / 2.0 } else { 0.0 };
                b.boxm(
                    [x, -0.055 - y - if log { 0.03 } else { 0.0 }, z + zoff],
                    [e - 0.006, 0.07, z + bh - 0.014 + zoff],
                    wood,
                    if log { 0.03 } else { 0.0 },
                    Some(m),
                    None,
                    "",
                );
                x = e;
            }
        }
        b.boxm(
            [-ll / 2.0 - 0.1, -0.12, h1 - 0.14],
            [ll / 2.0 + 0.1, 0.05, h1],
            wood,
            0.02,
            Some(m),
            None,
            "",
        );
        if i % 2 == 1 {
            for x in arange(-ll / 2.0 + 0.04, ll / 2.0 - 0.05, 0.205) {
                let z0 = h - 0.1;
                let za = zr - 0.2 - x.abs() * p.tan();
                let zb = zr - 0.2 - (x + 0.195).abs() * p.tan();
                if za.min(zb) > z0 {
                    let y = -0.04 - r.uniform(0.0, 0.02);
                    let pts = [
                        m.point([x, y, z0]),
                        m.point([x + 0.195, y, z0]),
                        m.point([x + 0.195, y, zb]),
                        m.point([x, y, za]),
                    ];
                    slab(b, pts, mul(m.dir([0.0, 1.0, 0.0]), 0.06), wood, None);
                }
            }
            let core = vec![
                m.point([-ll / 2.0, 0.03, h]),
                m.point([ll / 2.0, 0.03, h]),
                m.point([0.0, 0.03, zr - 0.1]),
            ];
            b.add(core, vec![vec![0, 1, 2]], wood, None, None, false);
        }
    }
    frames_
}

struct Special {
    l: Option<f32>,
    w: Option<f32>,
    h: Option<f32>,
    h1: Option<f32>,
    barn: bool,
}

fn special(i: usize) -> Special {
    match i {
        10 => Special {
            l: Some(19.5),
            w: Some(12.2),
            h: Some(8.4),
            h1: None,
            barn: false,
        },
        11 => Special {
            l: Some(13.0),
            w: Some(8.4),
            h: Some(4.2),
            h1: Some(0.9),
            barn: true,
        },
        12 => Special {
            l: Some(9.0),
            w: Some(6.4),
            h: Some(3.0),
            h1: Some(0.5),
            barn: true,
        },
        13 => Special {
            l: Some(5.2),
            w: Some(4.0),
            h: Some(2.2),
            h1: Some(0.3),
            barn: true,
        },
        14 => Special {
            l: Some(17.0),
            w: Some(11.0),
            h: Some(8.2),
            h1: None,
            barn: false,
        },
        _ => Special {
            l: None,
            w: None,
            h: None,
            h1: None,
            barn: false,
        },
    }
}

const SLID: [f32; 15] = [
    0.0, 0.0, 0.38, 0.0, 0.22, 0.0, 0.0, 0.55, 0.0, 0.3, 0.0, 0.3, 0.0, 0.0, 0.25,
];

fn build_design(i: usize) -> HouseDesign {
    let seed = format!("('house', {})", i);
    let mut r = rng(&seed);
    let mut l = r.uniform(10.5, 14.5);
    let mut w = r.uniform(8.2, 10.4);
    let log = i % 3 == 0;
    let mut h1 = 2.75f32;
    let mut h = h1 + if i % 4 != 0 { 2.75 } else { 3.1 };
    let sp = special(i);
    if let Some(v) = sp.l {
        l = v;
    }
    if let Some(v) = sp.w {
        w = v;
    }
    if let Some(v) = sp.h {
        h = v;
    }
    if let Some(v) = sp.h1 {
        h1 = v;
    }
    let p = r.uniform(37.0, 47.0).to_radians();
    let zr = h + w / 2.0 * p.tan() + 0.2;
    let ov = r.uniform(0.95, 1.35);
    let og = r.uniform(0.9, 1.4);
    let wood = [
        "timber_dark",
        "timber_warm",
        "timber_dark",
        "timber_grey",
        "timber_warm",
    ][i % 5];
    let shut = [
        Some("shutter_green"),
        Some("shutter_red"),
        None,
        Some("shutter_blue"),
        Some("shutter_green"),
        Some("shutter_red"),
    ][i % 6];
    let mut b = Builder::new(&seed);
    let plast = if i % 7 == 0 { wood } else { "plaster" };
    let frames_ = walls(&mut b, l, w, h1, h, zr, p, &mut r, wood, log, plast);
    let mut ch: Vec<(f32, f32)> = vec![(
        r.uniform(-l * 0.30, l * 0.30),
        (if r.choice(2) == 0 { -1.0 } else { 1.0 }) * r.uniform(0.9, 2.0),
    )];
    if i % 4 == 1 {
        ch.push((-l * 0.34, 1.2));
    }
    let slid = SLID[i];
    if sp.barn {
        ch.clear();
    }
    let holes: Vec<(f32, f32, f32)> = ch.iter().map(|&(x, s)| (x, s, 0.72)).collect();
    let mut door_at = [0.0f32, 0.0, 0.0];
    for (k, &(m, ll)) in frames_.iter().enumerate() {
        if sp.barn {
            if k == 1 {
                for q in 0..8usize {
                    let x0 = -1.3 + q as f32 * 0.325;
                    b.boxm(
                        [x0, -0.13, 0.0],
                        [x0 + 0.31, -0.05, (h - 0.3f32).min(2.6)],
                        "timber_grey",
                        0.0,
                        Some(m),
                        None,
                        "",
                    );
                }
                for z in [0.5f32, (h - 0.7f32).min(2.0)] {
                    b.boxm(
                        [-1.3, -0.17, z],
                        [1.3, -0.12, z + 0.14],
                        "timber_dark",
                        0.0,
                        Some(m),
                        None,
                        "",
                    );
                }
            }
            continue;
        }
        let n = (((ll - 1.6) / 2.55) as usize).max(2);
        let xs: Vec<f32> = (0..n)
            .map(|j| (j as f32 - (n - 1) as f32 / 2.0) * (ll - 1.4) / n as f32)
            .collect();
        let mut floors: Vec<f32> = vec![0.95, h1 + 0.80];
        if h - h1 > 5.0 {
            floors.push(h1 + 3.55);
        }
        for (fl, &z) in floors.iter().enumerate() {
            let door = k == (i % 2) * 2 && fl == 0;
            for (j, &x) in xs.iter().enumerate() {
                if door && j == n / 2 {
                    continue;
                }
                if r.random() < 0.10 {
                    continue;
                }
                let ww = [0.95f32, 1.05, 1.15][r.choice(3)];
                let hh = if fl == 0 { 1.25 } else { 1.3 };
                let frame = if i % 3 != 1 {
                    "paint_cream"
                } else {
                    "timber_dark"
                };
                window(
                    &mut b,
                    m,
                    x,
                    z,
                    ww,
                    hh,
                    shut,
                    frame,
                    true,
                    if fl == 0 { -0.02 } else { -0.085 },
                );
            }
            if door {
                let x = xs[n / 2];
                door_at = m.point([x, -1.4, 0.0]);
                b.boxm(
                    [x - 0.62, -0.10, -0.3],
                    [x + 0.62, 0.02, 2.25],
                    "timber_dark",
                    0.02,
                    Some(m),
                    None,
                    "",
                );
                b.boxm(
                    [x - 0.5, -0.13, 0.05],
                    [x + 0.5, -0.05, 2.12],
                    "timber_warm",
                    0.015,
                    Some(m),
                    None,
                    "",
                );
                b.quad_unit(
                    m.point([x - 0.22, -0.135, 1.35]),
                    m.point([x + 0.22, -0.135, 1.35]),
                    m.point([x + 0.22, -0.135, 1.95]),
                    m.point([x - 0.22, -0.135, 1.95]),
                    "win",
                    Some(0.3),
                );
                b.boxm(
                    [x - 0.9, -1.5, -0.6],
                    [x + 0.9, 0.0, 0.04],
                    "limestone",
                    0.03,
                    Some(m),
                    None,
                    "",
                );
                let q = m.point([x + 0.95, -0.28, 2.15]);
                b.cyl(
                    q,
                    add(q, [0.0, 0.0, 0.24]),
                    0.075,
                    "lamp_glow",
                    8,
                    None,
                    true,
                    None,
                    true,
                );
                b.cyl(
                    add(q, [0.0, 0.0, 0.24]),
                    add(q, [0.0, 0.0, 0.36]),
                    0.13,
                    "iron",
                    8,
                    Some(0.02),
                    true,
                    None,
                    true,
                );
                b.boxm(
                    [x + 0.93, -0.3, 2.42],
                    [x + 0.97, 0.0, 2.46],
                    "iron",
                    0.0,
                    Some(m),
                    None,
                    "",
                );
                let pts = [
                    m.point([x - 1.1, -1.5, 2.55]),
                    m.point([x + 1.1, -1.5, 2.55]),
                    m.point([x + 1.1, 0.0, 3.0]),
                    m.point([x - 1.1, 0.0, 3.0]),
                ];
                slab(&mut b, pts, [0.0, 0.0, 0.08], wood, None);
                let o = m.point([x - 1.15, -1.56, 2.63]);
                let uu = mul(m.dir([1.0, 0.0, 0.0]), 2.3);
                let vv = add(mul(m.dir([0.0, 1.0, 0.0]), 1.5), [0.0, 0.0, 0.45]);
                let f = move |u: f32, v: f32| -> V3 {
                    let a = (1.0 - (2.0 * u - 1.0).powi(6)).clamp(0.0, 1.0);
                    let t = (v / 0.35).clamp(0.0, 1.0);
                    let b = (1.0 - (1.0 - t) * (1.0 - t)).clamp(0.0, 1.0);
                    [0.0, 0.0, 0.34 * (a * b).sqrt()]
                };
                b.grid(o, uu, vv, 16, 10, "snow_roof", Some(&f), false, true, None);
            }
        }
        if k % 2 == 1 {
            let at: Vec<f32> = if zr - h > 3.6 {
                vec![-0.85, 0.85]
            } else {
                vec![0.0]
            };
            for x in at {
                window(
                    &mut b,
                    m,
                    x,
                    h + 0.55,
                    0.85,
                    1.05,
                    None,
                    "paint_cream",
                    true,
                    -0.085,
                );
            }
            if k == 1 + 2 * (i % 2) || i % 5 == 2 {
                balcony(
                    &mut b,
                    m,
                    ll * 0.86,
                    h1 + 0.02,
                    &mut r,
                    wood,
                    if og > 1.1 { 1.2 } else { 1.0 },
                );
            }
            if h - h1 > 5.0 {
                balcony(&mut b, m, ll * 0.86, h1 + 2.77, &mut r, wood, 1.0);
            }
        } else if k == 2 - (i % 2) * 2 && i % 3 != 2 {
            for zz in 0..8usize {
                for x in arange(-ll * 0.36, ll * 0.02, 0.19) {
                    let q = m.point([x + (zz % 2) as f32 * 0.095, -0.08, 0.10 + zz as f32 * 0.165]);
                    let mat = if r.random() < 0.7 {
                        "timber_warm"
                    } else {
                        "timber_grey"
                    };
                    let p1 = sub(q, mul(m.dir([0.0, 1.0, 0.0]), 0.42));
                    b.cyl(q, p1, 0.085, mat, 6, None, true, None, false);
                }
            }
        }
    }
    let mut tops = Vec::new();
    for &(x, s) in &ch {
        let tall = r.uniform(0.9, 1.5);
        let mat = if i % 3 != 0 { "plaster" } else { "brick_brown" };
        tops.push(chimney(&mut b, x, s, zr, p, &mut r, mat, tall, 0.78));
    }
    let depth = r.uniform(0.42, 0.68) * if sp.barn { 0.75 } else { 1.0 };
    let snow_seed = format!("('snow', {})", i);
    let _ = roof(
        &mut b, l, w, zr, p, ov, og, &mut r, depth, slid, &holes, &snow_seed, wood,
    );
    let mesh = Arc::new(b.mesh(&format!("house_{}", i)));
    HouseDesign {
        mesh,
        tops,
        dims: (l, w, ov),
        door_at,
    }
}

/// `Q.chimney_tops()`: posição mundial de cada chaminé, na ordem dos lotes.
pub fn chimney_tops() -> Vec<V3> {
    let mut out = Vec::new();
    for plot in valley::plots() {
        let d = design(plot.d);
        let m = Mat4::t(plot.x, plot.y, plot.z).mul(Mat4::r(plot.yaw, 2));
        for &t in &d.tops {
            out.push(m.point(t));
        }
    }
    out
}

/// Monta a coleção `houses` com 102 cópias ligadas (malhas compartilhadas por `Arc`).
pub fn build_collection() -> Collection {
    let mut c = collection("houses");
    for (k, plot) in valley::plots().iter().enumerate() {
        let d = design(plot.d);
        let m = Mat4::t(plot.x, plot.y, plot.z).mul(Mat4::r(plot.yaw, 2));
        place(&d.mesh, m, &mut c, Some(&format!("house_{:02}", k)));
    }
    c
}

pub fn build() -> Vec<Part> {
    build_collection().to_parts()
}

/// Ajuda aos testes: contagem e variedade dos lotes.
pub fn plot_stats() -> (usize, usize) {
    let pl = valley::plots();
    let mut seen = [false; 15];
    for p in pl {
        seen[p.d] = true;
    }
    (pl.len(), seen.iter().filter(|&&v| v).count())
}
