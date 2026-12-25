//! Port fiel de `source/assets/triple.py` (kit cinematic-city-blender, MIT).
//!
//! TRIPLE: edifício loft de tijolo tan dos anos 1920 com o anúncio de hambúrguer que envolve a
//! esquina (x 14.6..46.7, y 8.5..28.6, z 66.5) e o prédio irmão atrás (y 31.8..60).
//! Público: `build()` e `facade(...)` (que acrescenta matrizes de janela à lista `inst`).

#![allow(clippy::too_many_arguments)]

use super::mid::{parapet, roof_sheets};
use super::signs::{self, catwalk, panel, storefront, WALL_S, WALL_W};
use crate::assets::kit_roof as K;
use crate::math::*;
use crate::mesh::{collection, instances, Builder, Collection, Mesh, Part};
use serde_json::{json, Value};
use std::sync::Arc;

pub const BR: &str = "brick_loft";
pub const BB: &str = "brick_loft_dark";
pub const LS: &str = "limestone";
pub const WHT: &str = "metal_white";
pub const GLV: &str = "metal_galv";
pub const DRK: &str = "metal_dark";

pub const X0: f32 = 14.6;
pub const X1: f32 = 46.7;
pub const Y0: f32 = 8.5;
pub const Y1: f32 = 28.6;
pub const ZT: f32 = 66.5;
pub const AY: f32 = 7.2;
pub const AX: f32 = 13.0;
pub const AZ0: f32 = 14.3;
pub const AZ1: f32 = 41.5;
pub const PITCH: f32 = 5.22;
pub const WTOP: f32 = 64.55;
pub const SW: f32 = 2.5;

/// (coluna, linha) das caixas de ar-condicionado na fachada sul.
pub const AC_CELLS: [(i32, i32); 9] = [
    (2, 0),
    (4, 0),
    (5, 1),
    (6, 1),
    (2, 2),
    (1, 3),
    (4, 3),
    (5, 3),
    (7, 3),
];

#[inline]
fn bx(b: &mut Builder, lo: V3, hi: V3, mat: &str, bevel: f32, m: Option<Mat4>, rnd: Option<f32>) {
    b.boxm(lo, hi, mat, bevel, m, rnd, "");
}

#[inline]
fn tr(x: f32, y: f32, z: f32, deg: f32) -> Mat4 {
    Mat4::t(x, y, z).mul(Mat4::r(deg, 2))
}

/// `np.arange` avaliado em f64 (evita a divergência de arredondamento f32 em passos como 3.4).
fn arange_py(a: f64, b: f64, step: f64) -> Vec<f32> {
    if step <= 0.0 || b <= a {
        return Vec::new();
    }
    let n = ((b - a) / step).ceil() as usize;
    (0..n).map(|i| (a + i as f64 * step) as f32).collect()
}

/// Janela de guilhotina de loft: revele de tijolo, peitoril de pedra, caixilho, travessas, um
/// vidro por módulo e uma folha entreaberta. Origem = centro inferior no plano da parede,
/// voltada para -Y. `drawn`: por coluna, quanto a persiana desce (0 aberta .. 1 fechada);
/// `big` = escala da caixa de AC.
pub fn window(
    seed: i64,
    w: f32,
    h: f32,
    blind: bool,
    cols: usize,
    ac: bool,
    drawn: Option<&[f32]>,
    big: f32,
) -> Arc<Mesh> {
    let mut b = Builder::new(&format!("win{}{}{}", seed, w, h));
    let mut r = rng(format!("w{}", seed));
    let d = 0.34f32;
    let s = if seed % 4 != 0 {
        "loft_sash"
    } else {
        "metal_green"
    };
    let gl = if blind { "blind_tan" } else { "glass_window" };
    let rw = r.random();
    bx(
        &mut b,
        [-w * 0.5 - 0.16, -0.10, -0.16],
        [w * 0.5 + 0.16, d, 0.0],
        LS,
        0.02,
        None,
        None,
    );
    bx(
        &mut b,
        [-w * 0.5 - 0.10, -0.03, h],
        [w * 0.5 + 0.10, 0.02, h + 0.28],
        if !blind { BB } else { BR },
        0.01,
        None,
        None,
    );
    for (x0, x1) in [(-w * 0.5, -w * 0.5 + 0.08), (w * 0.5 - 0.08, w * 0.5)] {
        bx(
            &mut b,
            [x0, d - 0.12, 0.0],
            [x1, d, h],
            s,
            0.008,
            None,
            None,
        );
    }
    for z in [0.0f32, h - 0.08] {
        bx(
            &mut b,
            [-w * 0.5, d - 0.12, z],
            [w * 0.5, d, z + 0.08],
            s,
            0.008,
            None,
            None,
        );
    }
    let zs = [0.08f32, h * 0.36, h * 0.69, h - 0.08];
    let cw = (w - 0.16) / cols as f32;
    for z in [zs[1], zs[2]] {
        bx(
            &mut b,
            [-w * 0.5 + 0.08, d - 0.11, z - 0.03],
            [w * 0.5 - 0.08, d - 0.02, z + 0.03],
            s,
            0.0,
            None,
            None,
        );
    }
    for k in 1..cols {
        let x = -w * 0.5 + 0.08 + k as f32 * cw;
        bx(
            &mut b,
            [x - 0.035, d - 0.12, 0.08],
            [x + 0.035, d - 0.01, h - 0.08],
            s,
            0.006,
            None,
            None,
        );
    }
    let op: i64 = if r.random() < 0.6 {
        r.integers(0, cols * 3) as i64
    } else {
        -1
    };
    let blank: i64 = if r.random() < 0.35 {
        r.integers(0, cols * 3) as i64
    } else {
        -1
    };
    for k in 0..cols {
        for j in 0..3 {
            let x = -w * 0.5 + 0.08 + k as f32 * cw + 0.035;
            let e = -w * 0.5 + 0.08 + (k + 1) as f32 * cw - 0.035;
            let z = zs[j] + 0.03;
            let t = zs[j + 1] - 0.03;
            let i = (k * 3 + j) as i64;
            let mut tilt = if i == op && !blind { 0.16f32 } else { 0.0 };
            let m = if i == blank { "metal_galv" } else { gl };
            let zc_opt = drawn.map(|dd| h * (1.0 - dd[k % dd.len()]));
            if let Some(zc0) = zc_opt {
                if i != blank && zc0 > z {
                    let zc = zc0.min(t);
                    tilt = 0.0;
                    b.quad(
                        [x, d - 0.05, z],
                        [e, d - 0.05, z],
                        [e, d - 0.05, zc],
                        [x, d - 0.05, zc],
                        "glass_window",
                        None,
                        Some(rw),
                    );
                    if zc < t {
                        b.quad(
                            [x, d - 0.05, zc],
                            [e, d - 0.05, zc],
                            [e, d - 0.05, t],
                            [x, d - 0.05, t],
                            gl,
                            None,
                            Some((rw + 0.13 * k as f32) % 1.0),
                        );
                        bx(
                            &mut b,
                            [x, d - 0.075, zc - 0.025],
                            [e, d - 0.052, zc + 0.012],
                            "wood_plank",
                            0.0,
                            None,
                            None,
                        );
                    }
                } else {
                    let rv =
                        (rw + if drawn.is_some() {
                            0.13 * k as f32
                        } else {
                            0.0
                        }) % 1.0;
                    b.quad(
                        [x, d - 0.05 - tilt, z],
                        [e, d - 0.05 - tilt, z],
                        [e, d - 0.05, t],
                        [x, d - 0.05, t],
                        m,
                        None,
                        Some(rv),
                    );
                }
            } else {
                b.quad(
                    [x, d - 0.05 - tilt, z],
                    [e, d - 0.05 - tilt, z],
                    [e, d - 0.05, t],
                    [x, d - 0.05, t],
                    m,
                    None,
                    Some(rw),
                );
            }
            if i != blank && tilt == 0.0 {
                bx(
                    &mut b,
                    [(x + e) * 0.5 - 0.012, d - 0.065, z],
                    [(x + e) * 0.5 + 0.012, d - 0.035, t],
                    s,
                    0.0,
                    None,
                    None,
                );
            }
            if tilt != 0.0 {
                for q in [x, e] {
                    b.beam(
                        [q, d - 0.05, t],
                        [q, d - 0.05 - tilt, z],
                        0.03,
                        0.03,
                        s,
                        [0.0, 0.0, 1.0],
                        0.0,
                        None,
                    );
                }
            }
        }
    }
    if ac {
        let w_ = 0.78 * big;
        let h_ = 0.58 * big;
        let x = r.uniform(-w * 0.5 + 0.15, w * 0.5 - 0.2 - w_);
        let z = if r.random() < 0.6 { zs[1] + 0.03 } else { 0.06 };
        bx(
            &mut b,
            [x, -0.42, z + 0.02],
            [x + w_, d - 0.06, z + 0.02 + h_],
            WHT,
            0.025,
            None,
            None,
        );
        bx(
            &mut b,
            [x + 0.05, -0.43, z + 0.07],
            [x + w_ - 0.05, -0.42, z + h_ - 0.03],
            "metal_galv_dirty",
            0.0,
            None,
            None,
        );
        for q in 0..6 {
            bx(
                &mut b,
                [x + 0.06, -0.445, z + 0.10 + q as f32 * 0.07 * big],
                [x + w_ - 0.06, -0.43, z + 0.13 + q as f32 * 0.07 * big],
                "metal_white",
                0.0,
                None,
                None,
            );
        }
        bx(
            &mut b,
            [x - 0.10, d - 0.09, z],
            [x + w_ + 0.10, d - 0.055, z + h_ + 0.16],
            "plastic_white",
            0.0,
            None,
            None,
        );
        b.beam(
            [x + 0.1, -0.35, z],
            [x + 0.1, 0.0, z - 0.35],
            0.03,
            0.03,
            DRK,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [x + w_ - 0.1, -0.35, z],
            [x + w_ - 0.1, 0.0, z - 0.35],
            0.03,
            0.03,
            DRK,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let name = format!("lw_{}_{}", seed, (w * 100.0).round() as i64);
    Arc::new(b.mesh(&name))
}

/// Parede de tijolo no referencial `m` (local +X ao longo da parede, -Y para fora, largura W)
/// com vãos de janela de bordas `xs`, largura `w` e topos `wtops`. Revele reais: pilares e
/// faixas entre andares.
pub fn facade(
    b: &mut Builder,
    inst: &mut Vec<(Mat4, usize)>,
    m: Mat4,
    width: f32,
    z0: f32,
    z1: f32,
    xs: &[f32],
    w: f32,
    h: f32,
    wtops: &[f32],
    seed: i64,
    brick: &str,
    kinds: Option<&dyn Fn(f32, f32, &mut Rng) -> usize>,
    pier: f32,
) {
    let mut r = rng(format!("fac{}", seed));
    let mut e: Vec<f32> = vec![0.0];
    for &x in xs {
        e.push(x);
        e.push(x + w);
    }
    e.push(width);
    let mut tops: Vec<f32> = wtops.to_vec();
    tops.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let npairs = e.len() / 2;
    for i in 0..npairs {
        let a = e[2 * i];
        let c = e[2 * i + 1];
        let mut starts: Vec<f32> = vec![z0];
        let mut ends: Vec<f32> = Vec::new();
        for &t in &tops {
            starts.push(t - h);
            ends.push(t - h);
        }
        ends.push(z1);
        for (zz, zh) in starts.into_iter().zip(ends.into_iter()) {
            if zh - zz > 0.01 {
                let ylo = if i > 0 && i < xs.len() {
                    -pier
                } else {
                    -pier * 1.25
                };
                bx(b, [a, ylo, zz], [c, 0.55, zh], brick, 0.01, Some(m), None);
            }
        }
        bx(
            b,
            [a + 0.10, -pier - 0.05, z1 - 1.15],
            [c - 0.10, -pier, z1 - 0.55],
            LS,
            0.02,
            Some(m),
            None,
        );
    }
    for &x in xs {
        let mut z = z0;
        let mut ts: Vec<f32> = tops.clone();
        ts.push(z1 + h);
        for t in ts {
            let hi = (t - h).min(z1);
            if hi - z > 0.02 {
                bx(b, [x, 0.0, z], [x + w, 0.55, hi], brick, 0.0, Some(m), None);
                if hi - z > 1.2 {
                    bx(
                        b,
                        [x + 0.25, -0.035, z + 0.62],
                        [x + w - 0.25, 0.0, hi - 0.42],
                        BB,
                        0.01,
                        Some(m),
                        None,
                    );
                }
            }
            z = t;
        }
        for &t in &tops {
            if t > z1 + 0.1 || t - h < z0 - 0.6 {
                continue;
            }
            let k = match kinds {
                Some(f) => f(x, t, &mut r),
                None => r.integers(0, 5),
            };
            inst.push((m.mul(Mat4::t(x + w * 0.5, 0.0, t - h)), k));
        }
    }
    for &t in &tops {
        if t < z1 - 1.0 && t > z0 {
            bx(
                b,
                [0.0, -pier - 0.07, t + 0.52],
                [width, -pier + 0.02, t + 0.66],
                LS,
                0.015,
                Some(m),
                None,
            );
        }
    }
}

/// Cornija de pedra em degraus com dentículos.
pub fn cornice(b: &mut Builder, m: Mat4, width: f32, z: f32, deep: f32) {
    bx(
        b,
        [-0.2, -0.30, z - 0.95],
        [width + 0.2, 0.3, z - 0.72],
        LS,
        0.02,
        Some(m),
        None,
    );
    bx(
        b,
        [-0.3, -0.42, z - 0.50],
        [width + 0.3, 0.3, z - 0.28],
        LS,
        0.02,
        Some(m),
        None,
    );
    bx(
        b,
        [-0.38, -deep, z - 0.28],
        [width + 0.38, 0.3, z - 0.10],
        LS,
        0.02,
        Some(m),
        None,
    );
    let n = (width / 0.48) as i64;
    for k in 0..n.max(0) {
        bx(
            b,
            [k as f32 * 0.48 + 0.08, -0.40, z - 0.72],
            [k as f32 * 0.48 + 0.30, -0.18, z - 0.50],
            LS,
            0.01,
            Some(m),
            None,
        );
    }
}

fn tower(c: &mut Collection, b: &mut Builder, inst: &mut Vec<(Mat4, usize)>, r: &mut Rng) -> f32 {
    let width = X1 - X0;
    let depth = Y1 - Y0;
    let tops: Vec<f32> = (0..5).map(|k| WTOP - PITCH * k as f32).collect();
    let xs: Vec<f32> = (0..8).map(|k| 1.395 + 3.83 * k as f32).collect();
    let south = |x: f32, t: f32, r: &mut Rng| -> usize {
        let col = K::py_round((x - 1.395) / 3.83) as i32;
        let row = K::py_round((WTOP - t) / PITCH) as i32;
        let u = r.random();
        let v = r.random();
        if AC_CELLS.contains(&(col, row)) {
            return 24 + (v * 3.0) as usize + if col < 3 { 3 } else { 0 };
        }
        if u < if col < 3 { 0.62 } else { 0.10 } {
            return 19 + (v * 5.0) as usize;
        }
        (v * 5.0) as usize
    };
    bx(
        b,
        [X0 + 0.5, Y0 + 0.36, 0.0],
        [X1 - 0.4, Y1 - 0.4, ZT - 1.3],
        "interior_dark",
        0.0,
        None,
        None,
    );
    let ms = Mat4::t(X0, Y0, 0.0);
    facade(
        b,
        inst,
        ms,
        width,
        39.0,
        ZT - 0.35,
        &xs,
        SW,
        3.30,
        &tops,
        1,
        BR,
        Some(&south),
        0.16,
    );
    cornice(b, ms, width, ZT - 0.25, 0.55);
    let mw = tr(X0, Y1, 0.0, -90.0);
    let wx: Vec<f32> = (0..5).map(|k| 1.2 + 3.83 * k as f32).collect();
    let west = |_x: f32, _t: f32, r: &mut Rng| -> usize {
        if r.random() < 0.28 {
            7 + r.integers(0, 2)
        } else {
            r.integers(0, 5)
        }
    };
    let west_k = |x: f32, t: f32, r: &mut Rng| -> usize { west(x, t, r) + 10 };
    facade(
        b,
        inst,
        mw,
        depth,
        39.0,
        ZT - 0.35,
        &wx,
        2.6,
        3.30,
        &tops,
        2,
        BR,
        Some(&west_k),
        0.16,
    );
    cornice(b, mw, depth, ZT - 0.25, 0.75);
    bx(
        b,
        [X1 - 0.4, Y0, 0.0],
        [X1, Y1, ZT - 0.35],
        BR,
        0.0,
        None,
        None,
    );
    bx(
        b,
        [X0, Y1 - 0.4, 0.0],
        [X1, Y1, ZT - 0.35],
        BR,
        0.0,
        None,
        None,
    );
    for k in 0..5 {
        bx(
            b,
            [X1 - 0.02, Y0 + 2.0 + k as f32 * 3.8, 30.0],
            [X1 + 0.04, Y0 + 3.4 + k as f32 * 3.8, 62.0],
            BB,
            0.0,
            None,
            None,
        );
    }
    for (xq, n) in [(X0 - 0.17, 46), (X1 - 1.0, 46)] {
        for k in 0..n {
            let z = 41.6 + k as f32 * 0.52;
            let l = if k % 2 != 0 { 0.95 } else { 0.6 };
            if z < ZT - 1.6 {
                bx(
                    b,
                    [xq, Y0 - 0.23, z],
                    [xq + l, Y0 + 0.1, z + 0.46],
                    if k % 2 != 0 { LS } else { BR },
                    0.015,
                    None,
                    None,
                );
            }
        }
    }
    for k in 0..46 {
        let z = 41.6 + k as f32 * 0.52;
        let l = if k % 2 != 0 { 0.6 } else { 0.95 };
        if z < ZT - 1.6 {
            bx(
                b,
                [X0 - 0.22, Y0 - 0.22, z],
                [X0 + 0.1, Y0 - 0.22 + l, z + 0.46],
                if k % 2 != 0 { LS } else { BR },
                0.015,
                None,
                None,
            );
        }
    }
    // parapeito, coroamento e contrafortes internos (padrão de escada)
    let zr = ZT - 1.25;
    let pp = [
        [X0 + 0.15, Y0 + 0.15],
        [X1 - 0.15, Y0 + 0.15],
        [X1 - 0.15, Y1 - 0.15],
        [X0 + 0.15, Y1 - 0.15],
        [X0 + 0.15, Y0 + 0.15],
    ];
    parapet(
        b,
        &pp,
        zr - 0.1,
        ZT - 0.06,
        0.42,
        BR,
        "trim_cream",
        0.10,
        0.07,
        1.25,
        Some(r),
    );
    for y in K::arange_f32(Y0 + 1.3, Y1 - 0.6, 1.32) {
        for (x, s) in [(X0 + 0.36, 1.0f32), (X1 - 0.36, -1.0f32)] {
            let poly = [
                [x, y],
                [x + s * 1.15, y],
                [x + s * 1.15, y + 0.36],
                [x, y + 0.36],
            ];
            b.prism(
                &poly,
                zr,
                zr + 0.42,
                LS,
                true,
                false,
                true,
                None,
                Some(r.random()),
            );
            bx(
                b,
                [x, y, zr + 0.4],
                [x + s * 0.45, y + 0.36, ZT - 0.1],
                BR,
                0.02,
                None,
                None,
            );
        }
    }
    for x in K::arange_f32(X0 + 2.0, X1 - 1.5, 1.9) {
        bx(
            b,
            [x, Y1 - 0.75, zr],
            [x + 0.36, Y1 - 0.3, ZT - 0.15],
            BR,
            0.02,
            None,
            None,
        );
    }
    b.boxm(
        [X0 + 0.3, Y0 + 0.3, zr - 0.8],
        [X1 - 0.3, Y1 - 0.3, zr - 0.07],
        "roof_membrane_grey",
        0.0,
        None,
        None,
        "z",
    );
    roof_sheets(
        b,
        X0 + 0.4,
        X1 - 0.4,
        Y0 + 0.4,
        Y1 - 0.4,
        zr,
        "roof_silver",
        1.15,
        Some(r),
        "y",
    );
    for y in [Y0 + 4.6, Y1 - 1.2] {
        b.cyl(
            [X0 - 0.30, y, 41.0],
            [X0 - 0.30, y, ZT - 1.0],
            0.07,
            GLV,
            10,
            None,
            true,
            None,
            true,
        );
    }
    let _ = c;
    zr
}

fn roof_plant(c: &mut Collection, zr: f32, r: &mut Rng) {
    let z = zr + 0.01;
    let t = |x: f32, y: f32, a: f32, zz: f32| -> Mat4 { Mat4::t(x, y, zz).mul(Mat4::r(a, 2)) };
    let t0 = |x: f32, y: f32| -> Mat4 { t(x, y, 0.0, z) };
    let mut b = Builder::new("triple_plant");
    bx(
        &mut b,
        [21.2, 22.6, zr],
        [36.6, 27.2, zr + 2.1],
        "paint_cream",
        0.03,
        None,
        None,
    );
    bx(
        &mut b,
        [21.0, 22.4, zr + 2.1],
        [36.8, 27.4, zr + 2.28],
        "metal_white",
        0.03,
        None,
        None,
    );
    roof_sheets(
        &mut b,
        21.3,
        36.5,
        22.7,
        27.1,
        zr + 2.31,
        "roof_silver",
        1.2,
        Some(r),
        "y",
    );
    for k in 0..4 {
        bx(
            &mut b,
            [21.9 + k as f32 * 0.62, 22.9, zr + 2.3],
            [22.3 + k as f32 * 0.62, 24.5, zr + 2.85],
            "metal_dark",
            0.02,
            None,
            None,
        );
    }
    for k in 0..5 {
        let x = 24.8 + k as f32 * 2.2;
        bx(
            &mut b,
            [x, 22.55, zr + 0.5],
            [x + 1.2, 22.6, zr + 1.7],
            "metal_louvre_dark",
            0.0,
            None,
            None,
        );
    }
    bx(
        &mut b,
        [35.6, 10.6, zr],
        [43.6, 21.4, zr + 2.9],
        "metal_grey",
        0.04,
        None,
        None,
    );
    bx(
        &mut b,
        [35.4, 10.4, zr + 2.9],
        [43.8, 21.6, zr + 3.06],
        "metal_white",
        0.03,
        None,
        None,
    );
    roof_sheets(
        &mut b,
        35.6,
        43.6,
        10.6,
        21.4,
        zr + 3.09,
        "roof_silver",
        1.3,
        Some(r),
        "y",
    );
    for k in 0..26 {
        bx(
            &mut b,
            [35.7 + k as f32 * 0.302, 10.54, zr + 0.1],
            [35.82 + k as f32 * 0.302, 10.6, zr + 2.85],
            "metal_dark",
            0.0,
            None,
            None,
        );
    }
    for k in 0..34 {
        bx(
            &mut b,
            [35.54, 10.8 + k as f32 * 0.31, zr + 0.1],
            [35.6, 10.92 + k as f32 * 0.31, zr + 2.85],
            "metal_dark",
            0.0,
            None,
            None,
        );
    }
    bx(
        &mut b,
        [38.6, 10.50, zr],
        [39.6, 10.56, zr + 2.1],
        "metal_green",
        0.01,
        None,
        None,
    );
    b.obj("triple_plant", c, None);
    K::put(
        c,
        "chiller_bank",
        t0(30.6, 16.6),
        61,
        &json!({"w": 7.2, "d": 6.4, "h": 2.5, "n": [3, 2]}),
    );
    K::put(
        c,
        "tank_steel",
        t0(39.6, 24.9),
        62,
        &json!({"r": 1.75, "h": 3.7, "leg": 3.0, "courses": 5}),
    );
    K::put(
        c,
        "skylight_pyramid",
        t(41.6, 18.6, 45.0, zr + 3.1),
        63,
        &json!({"w": 1.6}),
    );
    K::put(c, "sat_dish", t(42.6, 12.2, 20.0, zr + 3.1), 64, &json!({}));
    K::put(c, "rtu", t0(18.9, 12.6), 65, &json!({"w": 1.9, "d": 3.6}));
    K::put(c, "split_unit", t(22.2, 10.6, 8.0, z), 66, &json!({}));
    K::put(c, "split_unit", t(23.8, 10.5, -4.0, z), 67, &json!({}));
    K::put(c, "condenser", t0(21.8, 13.0), 68, &json!({}));
    K::put(c, "condenser", t(23.2, 13.2, 9.0, z), 69, &json!({}));
    K::put(c, "condenser", t0(21.7, 15.2), 68, &json!({}));
    for k in 0..4 {
        let y = 18.0 + k as f32 * 1.5;
        K::duct_run(
            c,
            &[
                [17.2, y, zr + 0.1],
                [17.2, y, zr + 1.7],
                [19.6, y, zr + 1.7],
                [19.6, y, zr + 0.1],
            ],
            0.7,
            0.7,
            70 + k as i64,
            None,
            "metal_galv",
        );
    }
    K::put(c, "vent_mushroom", t0(25.4, 19.8), 75, &json!({}));
    K::put(c, "vent_mushroom", t0(25.6, 12.2), 75, &json!({"r": 0.28}));
    K::put(c, "vent_goose", t(34.6, 11.4, 120.0, z), 76, &json!({}));
    K::put(c, "hatch", t0(45.0, 12.6), 77, &json!({}));
    K::put(c, "stack", t0(33.9, 21.6), 78, &json!({"n": 2, "h": 3.4}));
    K::put(c, "whips", t(36.2, 26.4, 0.0, zr + 2.3), 79, &json!({}));
    K::put(c, "tv_aerial", t0(16.6, 27.0), 80, &json!({}));
    K::put(c, "elec_box", t0(26.6, 22.2), 81, &json!({}));
    let vp = [
        (20.2f32, 21.0f32),
        (27.5, 10.6),
        (33.0, 10.2),
        (45.2, 22.0),
        (44.9, 26.2),
        (24.4, 17.6),
    ];
    for (k, (x, y)) in vp.iter().enumerate() {
        K::put(
            c,
            "vent_pipe",
            t0(*x, *y),
            82 + (k % 3) as i64,
            &json!({"h": 0.7 + 0.2 * (k % 3) as f32}),
        );
    }
    K::pipe_run(
        c,
        &[
            [26.6, 21.8, zr + 0.3],
            [26.6, 17.5, zr + 0.3],
            [27.0, 17.5, zr + 0.3],
        ],
        0.09,
        3,
        85,
        None,
        Some(z),
        "metal_galv",
        true,
        false,
    );
    K::pipe_run(
        c,
        &[[34.2, 14.0, zr + 0.3], [35.3, 14.0, zr + 0.3]],
        0.10,
        2,
        86,
        None,
        None,
        "metal_galv",
        true,
        false,
    );
    K::pipe_run(
        c,
        &[
            [39.6, 23.0, zr + 0.3],
            [39.6, 22.0, zr + 0.3],
            [44.4, 22.0, zr + 0.3],
            [44.4, 10.4, zr + 0.3],
        ],
        0.07,
        2,
        87,
        None,
        Some(z),
        "metal_galv",
        true,
        false,
    );
    K::cable_run(
        c,
        &[
            [20.0, 10.6, z + 0.01],
            [24.5, 11.6, z + 0.01],
            [26.5, 13.4, z + 0.01],
        ],
        0.016,
        4,
        88,
        false,
        0.25,
    );
    K::debris(
        c,
        &[[16.0, 9.6], [45.6, 9.6], [45.6, 27.6], [16.0, 27.6]],
        z + 0.004,
        0.6,
        89,
        0.02,
        &[
            [21.0, 22.4, 36.8, 27.4],
            [35.4, 10.4, 43.8, 21.6],
            [27.0, 13.4, 34.2, 19.8],
        ],
    );
}

fn sheet(b: &mut Builder, m: Mat4, w: f32, h: f32, face: &str, n: usize, nz: usize, r: &mut Rng) {
    let q = signs::linspace(0.0, 1.0, 5);
    let nv = 5usize;
    for i in 0..n {
        for j in 0..nz {
            let u0 = i as f32 / n as f32;
            let u1 = (i + 1) as f32 / n as f32;
            let v0 = j as f32 / nz as f32;
            let v1 = (j + 1) as f32 / nz as f32;
            let a = r.uniform(0.0, 0.022);
            let mut verts: Vec<V3> = Vec::with_capacity(nv * nv);
            let mut uvs_all: Vec<[f32; 2]> = Vec::with_capacity(nv * nv);
            for jj in 0..nv {
                for ii in 0..nv {
                    let u = q[ii];
                    let v = q[jj];
                    let uu = u0 + (u1 - u0) * u;
                    let vv = v0 + (v1 - v0) * v;
                    let zz = 0.02 + a * 16.0 * (u * (1.0 - u) * v * (1.0 - v));
                    verts.push(m.point([uu * w, vv * h, zz]));
                    uvs_all.push([uu, vv]);
                }
            }
            let mut faces: Vec<Vec<u32>> = Vec::new();
            let mut uvs: Vec<Vec<[f32; 2]>> = Vec::new();
            for jj in 0..4 {
                for ii in 0..4 {
                    let k = (jj * 5 + ii) as u32;
                    let f = vec![k, k + 1, k + 6, k + 5];
                    let uv = f.iter().map(|&idx| uvs_all[idx as usize]).collect();
                    faces.push(f);
                    uvs.push(uv);
                }
            }
            b.add(verts, faces, face, Some(uvs), None, true);
        }
    }
}

fn ads(_c: &mut Collection, b: &mut Builder, r: &mut Rng) {
    let xe = X1 - 0.1;
    let mid = (AX + 40.6) * 0.5;
    b.boxm(
        [AX + 0.12, AY + 0.10, AZ0],
        [xe, Y0 - 0.02, AZ1 - 0.12],
        "metal_grey",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [AX + 0.12, Y0 - 0.1, AZ0],
        [X0 + 0.1, Y1 - 1.0, AZ1 - 0.12],
        "metal_grey",
        0.0,
        None,
        None,
        "",
    );
    for (x0, x1, f) in [(AX, mid, "print_triple_ad"), (mid, 40.6, "print_double_ad")] {
        let m = Mat4::t(x0, AY + 0.08, AZ0).mul(WALL_S);
        sheet(b, m, x1 - x0, AZ1 - AZ0, f, 5, 6, r);
    }
    bx(
        b,
        [40.6, AY + 0.04, AZ0],
        [xe, AY + 0.1, AZ1 - 0.1],
        "trim_cream",
        0.0,
        None,
        None,
    );
    sheet(
        b,
        Mat4::t(AX + 0.08, Y1 - 1.0, AZ0).mul(WALL_W),
        Y1 - 1.0 - AY,
        AZ1 - AZ0,
        "print_wrap_ad",
        7,
        6,
        r,
    );
    for (lo, hi) in [
        (
            [AX - 0.03, AY - 0.02, AZ1 - 0.14],
            [xe, AY + 0.16, AZ1 + 0.02],
        ),
        (
            [AX - 0.03, AY - 0.02, AZ0 - 0.12],
            [xe, AY + 0.16, AZ0 + 0.02],
        ),
        (
            [AX - 0.03, AY - 0.02, AZ1 - 0.14],
            [AX + 0.16, Y1 - 1.0, AZ1 + 0.02],
        ),
        (
            [AX - 0.03, AY - 0.02, AZ0 - 0.12],
            [AX + 0.16, Y1 - 1.0, AZ0 + 0.02],
        ),
        ([AX - 0.05, AY - 0.05, AZ0], [AX + 0.10, AY + 0.10, AZ1]),
        ([mid - 0.05, AY - 0.01, AZ0], [mid + 0.05, AY + 0.1, AZ1]),
        ([AX - 0.03, Y1 - 1.1, AZ0], [AX + 0.2, Y1 - 0.95, AZ1]),
    ] {
        bx(b, lo, hi, WHT, 0.02, None, None);
    }
    // tampa: chapa dobrada entre o anúncio e a parede, nervuras, cabos
    b.boxm(
        [AX + 0.1, AY + 0.1, AZ1 - 0.13],
        [xe, Y0 + 0.02, AZ1 - 0.06],
        "metal_galv_dirty",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [AX + 0.1, Y0, AZ1 - 0.13],
        [X0 + 0.02, Y1 - 1.0, AZ1 - 0.06],
        "metal_galv_dirty",
        0.0,
        None,
        None,
        "",
    );
    for x in K::arange_f32(AX + 1.2, xe, 2.4) {
        b.boxm(
            [x, AY + 0.1, AZ1 - 0.06],
            [x + 0.05, Y0, AZ1 - 0.01],
            GLV,
            0.0,
            None,
            None,
            "",
        );
    }
    for y in K::arange_f32(Y0 + 1.0, Y1 - 1.0, 2.4) {
        b.boxm(
            [AX + 0.1, y, AZ1 - 0.06],
            [X0, y + 0.05, AZ1 - 0.01],
            GLV,
            0.0,
            None,
            None,
            "",
        );
    }
    for x in K::arange_f32(AX + 1.5, 40.0, 3.3) {
        b.tube(
            &[
                [x, AY + 0.2, AZ1],
                [x, AY + 0.2, AZ1 + 0.45],
                [x, AY - 1.1, AZ1 + 0.45],
                [x, AY - 1.2, AZ1 + 0.25],
            ],
            0.03,
            DRK,
            7,
            None,
            true,
            None,
        );
        bx(
            b,
            [x - 0.28, AY - 1.36, AZ1 + 0.10],
            [x + 0.28, AY - 1.08, AZ1 + 0.27],
            "metal_black",
            0.03,
            None,
            None,
        );
    }
    for y in K::arange_f32(AY + 2.0, Y1 - 2.0, 3.6) {
        b.tube(
            &[
                [AX + 0.2, y, AZ1],
                [AX + 0.2, y, AZ1 + 0.45],
                [AX - 1.1, y, AZ1 + 0.45],
                [AX - 1.2, y, AZ1 + 0.25],
            ],
            0.03,
            DRK,
            7,
            None,
            true,
            None,
        );
        bx(
            b,
            [AX - 1.36, y - 0.28, AZ1 + 0.10],
            [AX - 1.08, y + 0.28, AZ1 + 0.27],
            "metal_black",
            0.03,
            None,
            None,
        );
    }
    catwalk(
        b,
        &[[AX, AY], [40.5, AY]],
        &[[AX, AY - 0.75], [40.5, AY - 0.75]],
        AZ0 - 0.25,
        1.5,
        0.35,
        0.0,
        GLV,
        0.0,
        true,
    );
    // prédio base: pilares de pedra, caixas VR/vermelha, marquise FINANCE, vitrines
    let y = AY + 0.35;
    bx(
        b,
        [X0 - 0.3, y, 8.4],
        [X1, Y0 + 0.6, AZ0 - 0.1],
        BB,
        0.02,
        None,
        None,
    );
    bx(
        b,
        [X0 - 0.3, y, 3.4],
        [X1, Y0 + 0.6, 8.4],
        BR,
        0.02,
        None,
        None,
    );
    bx(
        b,
        [X0 - 0.45, y - 0.12, 13.55],
        [X1, y + 0.05, 13.9],
        LS,
        0.03,
        None,
        None,
    );
    panel(
        b,
        Mat4::t(13.75, y, 8.95).mul(WALL_S),
        5.9,
        4.1,
        "box_vr",
        0.42,
        0.10,
        DRK,
        true,
        ((0.0, 0.0), (1.0, 1.0)),
        true,
    );
    panel(
        b,
        Mat4::t(13.65, y, 5.2).mul(WALL_S),
        5.7,
        3.5,
        "box_red_sign",
        0.42,
        0.10,
        DRK,
        true,
        ((0.0, 0.0), (1.0, 1.0)),
        true,
    );
    for k in 0..4 {
        let x = 21.6 + k as f32 * 6.2;
        b.boxm(
            [x, y - 0.05, 5.0],
            [x + 4.6, y + 0.02, 8.0],
            DRK,
            0.0,
            None,
            None,
            "",
        );
        for q in 0..4 {
            let xq = x + 0.08 + q as f32 * 1.13;
            b.quad(
                [xq, y - 0.06, 5.08],
                [xq + 1.04, y - 0.06, 5.08],
                [xq + 1.04, y - 0.06, 7.92],
                [xq, y - 0.06, 7.92],
                "glass_window",
                None,
                Some(0.2 + 0.17 * k as f32),
            );
        }
        bx(
            b,
            [x - 0.1, y - 0.15, 4.82],
            [x + 4.7, y, 5.0],
            LS,
            0.02,
            None,
            None,
        );
    }
    let cy = 5.6f32;
    bx(
        b,
        [13.2, cy, 2.5],
        [21.3, y, 4.85],
        "metal_black",
        0.03,
        None,
        None,
    );
    bx(
        b,
        [13.1, cy - 0.05, 4.85],
        [21.4, y, 4.93],
        "metal_alu",
        0.02,
        None,
        None,
    );
    panel(
        b,
        Mat4::t(13.2, cy, 2.48).mul(WALL_S),
        8.1,
        2.40,
        "box_finance_blue",
        0.16,
        0.07,
        DRK,
        true,
        ((0.0, 0.0), (1.0, 1.0)),
        true,
    );
    roof_sheets(
        b,
        13.3,
        21.2,
        cy + 0.1,
        y - 0.05,
        4.96,
        "roof_membrane_grey",
        1.2,
        Some(r),
        "y",
    );
    bx(
        b,
        [13.16, cy - 0.02, 2.40],
        [21.34, y, 2.5],
        "metal_alu",
        0.02,
        None,
        None,
    );
    for k in 0..8 {
        let x = 14.1 + k as f32 * 0.92;
        b.cyl(
            [x, cy + 0.9, 2.40],
            [x, cy + 0.9, 2.36],
            0.09,
            "shop_cool",
            12,
            None,
            true,
            None,
            true,
        );
    }
    storefront(
        b,
        X0 - 0.2,
        21.2,
        y + 0.1,
        0.05,
        2.4,
        5.0,
        Some(4),
        31,
        Some(1),
        None,
        DRK,
        "shop_cool",
        0.35,
    );
    let xs = signs::linspace(21.5, X1, 6);
    for k in 0..5 {
        storefront(
            b,
            xs[k] + 0.25,
            xs[k + 1] - 0.1,
            y + 0.1,
            0.05,
            3.4,
            4.0,
            Some(3),
            40 + k as i64,
            Some(k % 3),
            None,
            DRK,
            "shop_warm",
            0.35,
        );
        bx(
            b,
            [xs[k] - 0.25, y - 0.05, 0.0],
            [xs[k] + 0.25, Y0 + 0.6, 3.45],
            LS,
            0.02,
            None,
            None,
        );
        let j = (k + 2) % 8;
        panel(
            b,
            Mat4::t(xs[k] + 0.3, y, 3.5).mul(WALL_S),
            xs[1] - xs[0] - 0.6,
            0.85,
            "print_shops",
            0.22,
            0.04,
            DRK,
            true,
            (
                (0.0, 1.0 - (j + 1) as f32 / 8.0),
                (1.0, 1.0 - j as f32 / 8.0),
            ),
            true,
        );
    }
    b.boxm(
        [X0 - 0.3, y, 0.0],
        [X0 - 0.2, Y0 + 0.6, 3.45],
        LS,
        0.0,
        None,
        None,
        "",
    );
    // base oeste: vitrines e placas salientes ao longo da avenida
    let xw = X0 - 0.35;
    bx(
        b,
        [xw, y, 4.3],
        [X0 + 0.6, Y1, AZ0 - 0.1],
        LS,
        0.02,
        None,
        None,
    );
    let n = 4;
    let w = (Y1 - y - 0.3) / n as f32;
    for k in 0..n {
        let a = y + 0.2 + k as f32 * w;
        bx(
            b,
            [xw - 0.06, a - 0.3, 0.0],
            [X0 + 0.4, a + 0.3, 4.3],
            LS,
            0.02,
            None,
            None,
        );
        storefront(
            b,
            0.0,
            w - 0.6,
            0.1,
            0.05,
            4.1,
            3.2,
            Some(3),
            60 + k as i64,
            Some(k % 3),
            Some(tr(xw, a + w - 0.3, 0.0, -90.0)),
            DRK,
            if k % 2 != 0 { "shop_warm" } else { "shop_cool" },
            0.35,
        );
        let j = (k * 3 + 2) % 8;
        panel(
            b,
            Mat4::t(xw, a + w - 0.35, 4.4).mul(WALL_W),
            w - 0.7,
            0.85,
            "print_shops",
            0.20,
            0.03,
            DRK,
            true,
            (
                (0.0, 1.0 - (j + 1) as f32 / 8.0),
                (1.0, 1.0 - j as f32 / 8.0),
            ),
            true,
        );
        for q in 0..2 {
            for f in 0..2 {
                let x = xw - 0.02;
                let ya = a + 0.7 + q as f32 * 1.8;
                let z = 6.4 + f as f32 * 3.6;
                b.quad(
                    [x, ya + 1.3, z],
                    [x, ya, z],
                    [x, ya, z + 2.5],
                    [x, ya + 1.3, z + 2.5],
                    "glass_window",
                    None,
                    None,
                );
            }
        }
    }
    for (yy, z0, h, f, uv) in [
        (
            11.2f32,
            6.0f32,
            5.2f32,
            "box_red_sign",
            ((0.0f32, 0.5f32), (0.45f32, 1.0f32)),
        ),
        (19.5, 5.8, 6.0, "box_vr", ((0.2, 0.2), (0.8, 0.75))),
    ] {
        bx(
            b,
            [xw - 1.35, yy - 0.15, z0],
            [xw - 0.15, yy + 0.15, z0 + h],
            DRK,
            0.02,
            None,
            None,
        );
        let (u0, v0) = uv.0;
        let (u1, v1) = uv.1;
        b.quad(
            [xw - 1.3, yy - 0.16, z0 + 0.06],
            [xw - 0.2, yy - 0.16, z0 + 0.06],
            [xw - 0.2, yy - 0.16, z0 + h - 0.06],
            [xw - 1.3, yy - 0.16, z0 + h - 0.06],
            f,
            Some([[u0, v0], [u1, v0], [u1, v1], [u0, v1]]),
            None,
        );
        for q in [z0 + 0.5, z0 + h - 0.5] {
            b.beam(
                [xw, yy, q],
                [xw - 0.2, yy, q],
                0.06,
                0.06,
                DRK,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
}

fn neighbour(c: &mut Collection, inst: &mut Vec<(Mat4, usize)>, r: &mut Rng) {
    let mut b = Builder::new("triple2");
    let (x0, x1, y0, y1, zt) = (13.2f32, 46.9f32, 31.8f32, 60.0f32, 67.2f32);
    let zr = zt - 1.3;
    let width = x1 - x0;
    let depth = y1 - y0;
    let tops: Vec<f32> = (0..12).map(|k| zt - 2.3 - 5.0 * k as f32).collect();
    bx(
        &mut b,
        [x0 + 0.5, y0 + 0.4, 0.0],
        [x1 - 0.4, y1 - 0.4, zr - 0.1],
        "interior_dark",
        0.0,
        None,
        None,
    );
    let ms = Mat4::t(x0, y0, 0.0);
    let south_k = |_x: f32, _t: f32, r: &mut Rng| -> usize { 10 + r.integers(0, 5) };
    let xs: Vec<f32> = (0..8).map(|k| 1.5 + 3.95 * k as f32).collect();
    let f_tops: Vec<f32> = (0..5).map(|k| zt - 2.4 - 5.22 * k as f32).collect();
    facade(
        &mut b,
        inst,
        ms,
        width,
        40.0,
        zt - 0.35,
        &xs,
        2.6,
        3.30,
        &f_tops,
        3,
        BR,
        Some(&south_k),
        0.16,
    );
    cornice(&mut b, ms, width, zt - 0.25, 0.55);
    bx(
        &mut b,
        [x0, y0, 0.0],
        [x1, y0 + 0.4, 40.0],
        BR,
        0.0,
        None,
        None,
    );
    bx(
        &mut b,
        [x1 - 0.4, y0, 0.0],
        [x1, y1, zt - 0.35],
        BR,
        0.0,
        None,
        None,
    );
    bx(
        &mut b,
        [x0, y1 - 0.4, 0.0],
        [x1, y1, zt - 0.35],
        BR,
        0.0,
        None,
        None,
    );
    let mw = tr(x0, y1, 0.0, -90.0);
    let xs2: Vec<f32> = (0..8).map(|k| 1.1 + 3.42 * k as f32).collect();
    let west_k = |_x: f32, _t: f32, r: &mut Rng| -> usize {
        10 + if r.random() < 0.22 {
            7 + r.integers(0, 2)
        } else {
            r.integers(0, 5)
        }
    };
    let tops_w: Vec<f32> = tops.iter().copied().filter(|&t| t > 9.0).collect();
    facade(
        &mut b,
        inst,
        mw,
        depth,
        5.2,
        zt - 0.35,
        &xs2,
        2.6,
        3.30,
        &tops_w,
        4,
        LS,
        Some(&west_k),
        0.30,
    );
    cornice(&mut b, mw, depth, zt - 0.25, 0.95);
    cornice(&mut b, mw, depth, 11.0, 0.7);
    let n = 5;
    let w = depth / n as f32;
    for k in 0..n {
        let a = k as f32 * w;
        bx(
            &mut b,
            [a, -0.32, 0.0],
            [a + 0.7, 0.5, 5.2],
            LS,
            0.02,
            Some(mw),
            None,
        );
        storefront(
            &mut b,
            a + 0.7,
            a + w,
            0.05,
            0.05,
            4.2,
            3.2,
            Some(3),
            80 + k as i64,
            Some(k % 3),
            Some(mw),
            DRK,
            if k % 2 != 0 { "shop_warm" } else { "shop_cool" },
            0.35,
        );
        let j = (k * 5 + 1) % 8;
        panel(
            &mut b,
            mw.mul(Mat4::t(a + 0.8, 0.0, 4.3)).mul(WALL_S),
            w - 0.2,
            0.85,
            "print_shops",
            0.22,
            0.03,
            DRK,
            true,
            (
                (0.0, 1.0 - (j + 1) as f32 / 8.0),
                (1.0, 1.0 - j as f32 / 8.0),
            ),
            true,
        );
    }
    let pp = [
        [x0 + 0.15, y0 + 0.15],
        [x1 - 0.15, y0 + 0.15],
        [x1 - 0.15, y1 - 0.15],
        [x0 + 0.15, y1 - 0.15],
        [x0 + 0.15, y0 + 0.15],
    ];
    parapet(
        &mut b,
        &pp,
        zr - 0.1,
        zt - 0.06,
        0.45,
        BR,
        "trim_cream",
        0.10,
        0.08,
        1.3,
        Some(r),
    );
    b.boxm(
        [x0 + 0.3, y0 + 0.3, zr - 0.8],
        [x1 - 0.3, y1 - 0.3, zr - 0.05],
        "gravel_pale",
        0.0,
        None,
        None,
        "z",
    );
    roof_sheets(
        &mut b,
        18.5,
        28.6,
        y0 + 0.5,
        y1 - 0.5,
        zr + 0.02,
        "roof_tar",
        1.1,
        Some(r),
        "y",
    );
    roof_sheets(
        &mut b,
        43.2,
        x1 - 0.4,
        y0 + 0.5,
        y1 - 0.5,
        zr + 0.02,
        "roof_membrane_grey",
        1.1,
        Some(r),
        "y",
    );
    for x in [19.6f32, 23.2] {
        bx(
            &mut b,
            [x, 36.6, zr],
            [x + 2.4, 42.4, zr + 2.4],
            WHT,
            0.05,
            None,
            None,
        );
        bx(
            &mut b,
            [x + 0.2, 36.55, zr + 0.3],
            [x + 2.2, 36.6, zr + 2.1],
            "metal_louvre_dark",
            0.0,
            None,
            None,
        );
        bx(
            &mut b,
            [x - 0.05, 36.5, zr + 2.4],
            [x + 2.45, 42.5, zr + 2.5],
            "metal_galv",
            0.02,
            None,
            None,
        );
    }
    bx(
        &mut b,
        [32.6, 34.6, zr - 0.5],
        [42.2, 41.2, zr + 0.06],
        "interior_dark",
        0.0,
        None,
        None,
    );
    for (lo, hi) in [
        ([32.3, 34.3, zr - 0.1], [42.5, 34.65, zr + 0.9]),
        ([32.3, 41.2, zr - 0.1], [42.5, 41.5, zr + 0.9]),
        ([32.3, 34.6, zr - 0.1], [32.65, 41.2, zr + 0.9]),
        ([42.2, 34.6, zr - 0.1], [42.5, 41.2, zr + 0.9]),
    ] {
        bx(&mut b, lo, hi, BR, 0.02, None, None);
    }
    for k in 0..8 {
        let x = 33.6 + k as f32 * 1.1;
        b.ibeam(
            [x, 34.5, zr + 0.95],
            [x, 41.4, zr + 0.95],
            0.14,
            0.2,
            "metal_rust",
            0.03,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    b.ibeam(
        [32.4, 38.0, zr + 1.1],
        [42.4, 38.0, zr + 1.1],
        0.2,
        0.28,
        "metal_rust",
        0.03,
        [0.0, 0.0, 1.0],
        None,
    );
    b.obj("triple2", c, None);
    let t = |x: f32, y: f32, a: f32| -> Mat4 { tr(x, y, zr + 0.02, a) };
    K::put(c, "bulkhead", t(30.4, 44.6, 0.0), 90, &json!({}));
    K::put(
        c,
        "cooling_tower",
        t(36.6, 48.6, 0.0),
        91,
        &json!({"w": 7.0, "d": 5.0, "h": 2.6, "nx": 2, "ny": 1}),
    );
    K::put(c, "tank_wood", t(23.4, 50.2, 0.0), 92, &json!({}));
    K::put(c, "vent_mushroom", t(16.6, 35.4, 0.0), 93, &json!({}));
    K::put(c, "hatch", t(16.4, 39.2, 0.0), 94, &json!({}));
    K::put(c, "vent_goose", t(29.8, 34.2, 40.0), 95, &json!({}));
    K::put(c, "condenser", t(44.8, 35.0, 0.0), 96, &json!({}));
    K::put(c, "condenser", t(44.8, 36.6, 0.0), 97, &json!({}));
    K::debris(
        c,
        &[[14.6, 33.0], [31.5, 33.0], [31.5, 58.0], [14.6, 58.0]],
        zr + 0.03,
        0.5,
        98,
        0.02,
        &[[19.0, 36.0, 26.2, 43.0], [20.5, 47.5, 26.5, 53.0]],
    );
    K::pipe_run(
        c,
        &[
            [17.6, 34.6, zr + 0.35],
            [17.6, 45.0, zr + 0.35],
            [28.6, 45.0, zr + 0.35],
        ],
        0.08,
        2,
        99,
        None,
        Some(zr + 0.02),
        "metal_galv",
        true,
        false,
    );
    // placa lâmina azul alta perto do canto norte, em aço saliente
    let mut s = Builder::new("blade");
    let (x0b, x1b, yb, z0b, z1b) = (9.85f32, 12.0f32, 57.6f32, 6.8f32, 35.2f32);
    s.boxm(
        [x0b, yb - 0.22, z0b],
        [x1b, yb + 0.22, z1b],
        "paint_blue",
        0.04,
        None,
        None,
        "",
    );
    for q in [-1.0f32, 1.0f32] {
        let v = if q < 0.0 {
            [
                [x0b + 0.06, yb - 0.235, z0b + 0.08],
                [x1b - 0.06, yb - 0.235, z0b + 0.08],
                [x1b - 0.06, yb - 0.235, z1b - 0.08],
                [x0b + 0.06, yb - 0.235, z1b - 0.08],
            ]
        } else {
            [
                [x1b - 0.06, yb + 0.235, z0b + 0.08],
                [x0b + 0.06, yb + 0.235, z0b + 0.08],
                [x0b + 0.06, yb + 0.235, z1b - 0.08],
                [x1b - 0.06, yb + 0.235, z1b - 0.08],
            ]
        };
        s.quad_unit(v[0], v[1], v[2], v[3], "box_blade", None);
    }
    for x in [x0b, x1b] {
        s.boxm(
            [x - 0.07, yb - 0.27, z0b - 0.05],
            [x + 0.07, yb + 0.27, z1b + 0.05],
            WHT,
            0.02,
            None,
            None,
            "",
        );
    }
    for z in arange_py(6.8 + 1.2, 35.2, 3.4) {
        s.ibeam(
            [x1b, yb, z],
            [x0 + 0.1, yb, z],
            0.14,
            0.2,
            DRK,
            0.02,
            [0.0, 0.0, 1.0],
            None,
        );
        s.beam(
            [x1b - 0.3, yb, z],
            [x0, yb + 1.8, z + 0.9],
            0.05,
            0.05,
            DRK,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    s.obj("blade_sign", c, None);
}

/// Porto de `triple.build()`: corpo TRIPLE, letreiros, parque de telhado, vizinho e janelas
/// instanciadas.
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    let mut c = collection("triple");
    let mut r = rng("triple");
    let mut b = Builder::new("triple");
    let mut inst: Vec<(Mat4, usize)> = Vec::new();
    let zr = tower(&mut c, &mut b, &mut inst, &mut r);
    ads(&mut c, &mut b, &mut r);
    b.obj("triple_body", &mut c, None);
    roof_plant(&mut c, zr, &mut r);
    neighbour(&mut c, &mut inst, &mut r);
    let mut s: Vec<Arc<Mesh>> = Vec::new();
    for k in 0..5 {
        s.push(window(k, SW, 3.30, false, 3, false, None, 1.0));
    }
    for k in 0..2 {
        s.push(window(20 + k, SW, 3.30, true, 3, false, None, 1.0));
    }
    for k in 0..2 {
        s.push(window(30 + k, SW, 3.30, false, 3, true, None, 1.0));
    }
    s.push(s[0].clone());
    for k in 0..5 {
        s.push(window(40 + k, 2.6, 3.30, false, 3, false, None, 1.0));
    }
    for k in 0..2 {
        s.push(window(50 + k, 2.6, 3.30, true, 3, false, None, 1.0));
    }
    for k in 0..2 {
        s.push(window(60 + k, 2.6, 3.30, false, 3, true, None, 1.0));
    }
    let draws = [
        [1.0f32, 1.0, 1.0],
        [0.62, 0.62, 0.62],
        [1.0, 0.35, 1.0],
        [0.8, 0.8, 0.3],
        [0.45, 1.0, 1.0],
    ];
    for (k, d) in draws.iter().enumerate() {
        s.push(window(
            70 + k as i64,
            SW,
            3.30,
            true,
            3,
            false,
            Some(d),
            1.0,
        ));
    }
    for k in 0..3 {
        s.push(window(80 + k, SW, 3.30, false, 3, true, None, 1.5));
    }
    let draws2 = [[1.0f32, 1.0, 0.6], [0.7, 0.7, 0.7], [0.5, 1.0, 1.0]];
    for (k, d) in draws2.iter().enumerate() {
        s.push(window(90 + k as i64, SW, 3.30, true, 3, true, Some(d), 1.5));
    }
    let mats: Vec<Mat4> = inst.iter().map(|(m, _)| *m).collect();
    let which: Vec<usize> = inst.iter().map(|(_, k)| *k).collect();
    instances("triple_windows", &s, &mats, &mut c, Some(&which));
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

    #[test]
    fn facade_emite_matrizes_de_janela_e_geometria() {
        let mut b = Builder::new("fac_test");
        let mut inst: Vec<(Mat4, usize)> = Vec::new();
        facade(
            &mut b,
            &mut inst,
            Mat4::IDENTITY,
            10.0,
            0.0,
            10.0,
            &[2.0, 6.0],
            2.0,
            3.0,
            &[7.0],
            1,
            BR,
            None,
            0.16,
        );
        assert_eq!(inst.len(), 2, "2 vãos × 1 topo");
        assert!((inst[0].0 .0[3] - 3.0).abs() < 1e-5);
        assert!((inst[0].0 .0[11] - 4.0).abs() < 1e-5);
        assert!((inst[1].0 .0[3] - 7.0).abs() < 1e-5);
        let m = b.mesh("fac");
        assert!(m.ntris() > 100);
        assert!(m.slots.contains(&BR.to_string()));
        assert!(m.slots.contains(&LS.to_string()));
        assert!(m.slots.contains(&BB.to_string()));
    }

    #[test]
    fn build_triple_deterministico_estatisticas_e_materiais_vs_python() {
        let a = build(&json!({}), 0);
        let b = build(&json!({}), 0);
        let sa = stats_of(&a);
        let sb = stats_of(&b);
        assert_eq!(sa, sb, "determinístico");
        // Referência Python expandida (incluindo windows e lixo): parts 803, verts 664300,
        // faces 354150, tris 622264. O stream RNG do crate varia vitrines/lixo do kit_roof.
        assert!(sa.0 >= 750 && sa.0 <= 950, "parts: {}", sa.0);
        assert!(sa.1 >= 620_000 && sa.1 <= 730_000, "verts: {}", sa.1);
        assert!(sa.2 >= 330_000 && sa.2 <= 390_000, "faces: {}", sa.2);
        assert!(sa.3 >= 580_000 && sa.3 <= 680_000, "tris: {}", sa.3);
        let expected_mats: BTreeSet<&str> = [
            "blind_tan",
            "box_blade",
            "box_finance_blue",
            "box_red_sign",
            "box_vr",
            "brick_loft",
            "brick_loft_dark",
            "brick_tan",
            "concrete_clean",
            "concrete_dirty",
            "glass_skylight",
            "glass_window",
            "gravel_pale",
            "interior_dark",
            "kit_board",
            "kit_cardboard",
            "kit_cedar",
            "kit_cedar_roof",
            "kit_insul",
            "kit_leaf",
            "kit_paper",
            "kit_puddle",
            "kit_stain",
            "kit_tarp_grey",
            "limestone",
            "loft_sash",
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
            "paint_blue",
            "paint_cream",
            "paint_red",
            "paint_yellow",
            "plastic_white",
            "print_double_ad",
            "print_shops",
            "print_triple_ad",
            "print_wrap_ad",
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
        for m in &expected_mats {
            assert!(got.contains(m), "material Python ausente: {m}");
        }
        let extras: BTreeSet<&str> = got.difference(&expected_mats).copied().collect();
        for e in &extras {
            assert!(
                *e == "kit_radome" || *e == "brick_red",
                "material extra inesperado: {e}"
            );
        }
        assert!(got.len() <= 62);
        for p in &a {
            for s in &p.mesh.slots {
                assert!(crate::material::has(s), "material {s:?} fora do registry");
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
        // Bounds Python: lo [9.78, 5.425, 0], hi [47.28, 60.38, 74.337]
        assert!((lo[0] - 9.78).abs() < 2e-2, "lo={lo:?}");
        assert!((lo[1] - 5.425).abs() < 2e-2, "lo={lo:?}");
        assert!(lo[2].abs() < 1e-4);
        assert!((hi[0] - 47.28).abs() < 2e-2, "hi={hi:?}");
        assert!((hi[1] - 60.38).abs() < 2e-2, "hi={hi:?}");
        assert!((hi[2] - 74.337).abs() < 2e-2, "hi={hi:?}");
        // subconjuntos determinísticos / quase determinísticos
        let get = |name: &str| a.iter().find(|p| p.name == name).expect(name);
        let blade = get("blade_sign");
        assert_eq!(blade.mesh.verts.len(), 440, "blade_sign Python");
        assert_eq!(blade.mesh.faces.len(), 296);
        assert_eq!(blade.mesh.ntris(), 568);
        let (bl, bh) = blade.mesh.bounds();
        assert!((bl[0] - 9.78).abs() < 1e-3 && (bh[2] - 36.1233).abs() < 2e-2);
        let plt = get("triple_plant");
        assert_eq!(plt.mesh.verts.len(), 1152, "triple_plant Python");
        assert_eq!(plt.mesh.faces.len(), 749);
        assert_eq!(plt.mesh.ntris(), 1426);
        let (pl, ph) = plt.mesh.bounds();
        assert!((pl[0] - 21.0).abs() < 1e-3 && (ph[2] - 68.3491).abs() < 5e-3);
        let body = get("triple_body");
        let (blo, bhi) = body.mesh.bounds();
        assert!((blo[0] - 11.64).abs() < 2e-2 && (bhi[2] - 66.5521).abs() < 4e-2);
        assert!(body.mesh.verts.len() >= 60_000 && body.mesh.verts.len() <= 76_000);
        let nbr = get("triple2");
        let (nlo, nhi) = nbr.mesh.bounds();
        assert!((nlo[0] - 12.25).abs() < 2e-2 && (nhi[1] - 60.38).abs() < 2e-2);
        assert!(nbr.mesh.verts.len() >= 42_000 && nbr.mesh.verts.len() <= 52_000);
        let windows = a
            .iter()
            .filter(|p| p.name.starts_with("triple_windows_"))
            .count();
        assert_eq!(windows, 201, "40+25+40+96 janelas instanciadas (Python)");
    }
}
