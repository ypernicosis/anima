//! Port fiel de `source/assets/r2.py`: bloco mid-right R2, marquise da rua, outdoor
//! da rua e o vizinho cinza.
//!
//! API pública: [`build`] (contrato de `assets::build`) devolve todas as partes da
//! coleção `r2` com as instâncias expandidas (como `Collection::to_parts`). As
//! constantes de altura (`Z_MAIN`, `Z_PIT`, `Z_RIM`, `Z_ST`, `Z_REAR`, `Z_GRAV`,
//! `Z_MID`) e os dados de planta/alçados (`ROOFS`, `ANCHORS`, `FX`, `FY`, `FX2`,
//! `BB`, `CAN`, `BAY`) ficam públicos para o módulo `r2_roof` e para consulta.
//!
//! Observação de fidelidade: o gerador de números aleatórios é o `math::Rng`
//! determinístico do crate (SplitMix64 com semente CRC-32, como nos demais
//! ports), então ramos aleatórios de contagem (ex.: posição dos ralos de
//! parapeito, escolha de estilos de janela/ar-condicionado) podem variar em
//! relação ao numpy PCG64 do Python; toda a geometria, materiais, UVs,
//! transforms, hierarquia de blocos e parâmetros são os originais.

#![allow(clippy::too_many_arguments)]

use super::kit_roof::py_round;
use crate::math::*;
use crate::mesh::{collection, instances, Builder, Collection, Mesh, Part};
use serde_json::Value;
use std::sync::Arc;

pub const BR: &str = "brick_tan";
pub const BR2: &str = "brick_brown";
pub const LS: &str = "limestone";
pub const RU: &str = "metal_rust";
pub const RD: &str = "metal_rust_dark";
pub const GA: &str = "metal_galv";
pub const GD: &str = "metal_galv_dirty";
pub const DK: &str = "metal_dark";

pub const Z_MAIN: f32 = 78.3;
pub const Z_PIT: f32 = 76.0;
pub const Z_RIM: f32 = 84.6;
pub const Z_ST: f32 = 88.9;
pub const Z_REAR: f32 = 59.3;
pub const Z_GRAV: f32 = 57.5;
pub const Z_MID: f32 = 72.8;

pub const FX: [f32; 6] = [27.0, 28.5, 30.2, 33.9, 35.6, 37.4];
pub const FY: [f32; 2] = [-84.5, -74.5];
pub const FX2: [f32; 8] = [39.0, 40.4, 42.0, 44.2, 46.3, 48.6, 50.4, 52.2];

pub const BB_X: f32 = 19.35;
pub const BB_Y0: f32 = -84.4;
pub const BB_Y1: f32 = -65.8;
pub const BB_Z0: f32 = 85.0;
pub const BB_Z1: f32 = 95.0;

pub const CAN: [[f32; 2]; 7] = [
    [13.7, -60.5],
    [16.2, -60.5],
    [17.9, -41.3],
    [18.5, -14.0],
    [18.5, -7.9],
    [17.9, -7.9],
    [13.2, -11.5],
];

pub const BAY: [[f32; 2]; 6] = [
    [19.4, -32.1],
    [22.4, -35.9],
    [24.2, -35.9],
    [24.2, -20.7],
    [22.1, -20.7],
    [19.8, -23.5],
];

/// Faixa de telhado com polígono CCW em mundo, cota e keepouts (dados de `ROOFS`).
#[derive(Clone, Debug)]
pub struct RoofSpec {
    pub name: &'static str,
    pub poly: Vec<[f32; 2]>,
    pub z: f32,
    pub keepout: Vec<[f32; 4]>,
}

/// `ROOFS` do Python (as superfícies livres para o artista de telhado).
pub fn roofs() -> Vec<RoofSpec> {
    vec![
        RoofSpec {
            name: "main_west",
            poly: rect(19.4, -83.0, 24.3, -62.8),
            z: Z_MAIN,
            keepout: vec![[19.3, -84.4, 24.2, -65.2]],
        },
        RoofSpec {
            name: "pit_floor",
            poly: rect(24.9, -85.0, 53.6, -71.6),
            z: Z_PIT,
            keepout: vec![],
        },
        RoofSpec {
            name: "rim_west",
            poly: rect(24.6, -69.8, 28.3, -61.8),
            z: Z_RIM,
            keepout: vec![[24.5, -69.8, 28.4, -62.6]],
        },
        RoofSpec {
            name: "plant_room",
            poly: rect(28.8, -69.2, 38.7, -63.7),
            z: Z_ST,
            keepout: vec![],
        },
        RoofSpec {
            name: "fan_slab",
            poly: rect(40.8, -71.0, 50.4, -64.4),
            z: 89.0,
            keepout: vec![],
        },
        RoofSpec {
            name: "mid_well",
            poly: rect(57.9, -84.0, 66.7, -60.8),
            z: Z_MID,
            keepout: vec![],
        },
        RoofSpec {
            name: "mid_west",
            poly: rect(54.1, -84.0, 57.6, -60.0),
            z: 74.5,
            keepout: vec![],
        },
        RoofSpec {
            name: "rear",
            poly: rect(46.6, -58.0, 76.0, -17.4),
            z: Z_REAR,
            keepout: vec![
                [64.1, -44.1, 76.2, -30.4],
                [64.3, -29.7, 73.2, -22.5],
                [59.0, -25.6, 67.6, -20.2],
            ],
        },
        RoofSpec {
            name: "gravel",
            poly: rect(30.0, -60.5, 45.9, -17.4),
            z: Z_GRAV,
            keepout: vec![],
        },
        RoofSpec {
            name: "nw_room",
            poly: rect(24.4, -34.4, 29.3, -25.0),
            z: 62.6,
            keepout: vec![],
        },
        RoofSpec {
            name: "bay",
            poly: BAY.to_vec(),
            z: 51.4,
            keepout: vec![[23.2, -39.7, 28.3, -29.5]],
        },
        RoofSpec {
            name: "low_nw",
            poly: rect(19.5, -34.0, 30.0, -14.8),
            z: 43.9,
            keepout: vec![[19.3, -36.0, 30.0, -17.0]],
        },
        RoofSpec {
            name: "upper_tier",
            poly: rect(19.1, -61.6, 24.2, -49.8),
            z: 62.4,
            keepout: vec![],
        },
        RoofSpec {
            name: "neighbour",
            poly: rect(77.4, -37.1, 85.6, -17.4),
            z: 58.6,
            keepout: vec![],
        },
    ]
}

/// `rect(x0, y0, x1, y1)`: polígono retangular CCW.
pub fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<[f32; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// `rp(a, c, z0, z1)`: perfil (out, z) de um retângulo.
pub fn rp(a: f32, c: f32, z0: f32, z1: f32) -> Vec<[f32; 2]> {
    vec![[a, z0], [c, z0], [c, z1], [a, z1]]
}

fn arange(start: f32, stop: f32, step: f32) -> Vec<f32> {
    let (a, b, s) = (start as f64, stop as f64, step as f64);
    if s <= 0.0 || b <= a {
        return Vec::new();
    }
    let n = ((b - a) / s).ceil() as usize;
    (0..n).map(|i| (a + i as f64 * s) as f32).collect()
}

fn linspace(a: f32, b: f32, n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![a];
    }
    (0..n)
        .map(|i| a + (b - a) * i as f32 / (n - 1) as f32)
        .collect()
}

/// `_seg(p0, p1)`: (p0, direção unitária, comprimento, normal à direita).
fn seg(p0: [f32; 2], p1: [f32; 2]) -> ([f32; 2], [f32; 2], f32, [f32; 2]) {
    let vx = p1[0] - p0[0];
    let vy = p1[1] - p0[1];
    let l = (vx * vx + vy * vy).sqrt().max(1e-9);
    let d = [vx / l, vy / l];
    (p0, d, l, [d[1], -d[0]])
}

/// Matriz local de fachada/parapeito: colunas X=d, Y=-r, Z=+Z, translação (x,y,z).
fn d_frame(d: [f32; 2], r: [f32; 2], x: f32, y: f32, z: f32) -> Mat4 {
    Mat4([
        d[0], -r[0], 0.0, x, d[1], -r[1], 0.0, y, 0.0, 0.0, 1.0, z, 0.0, 0.0, 0.0, 1.0,
    ])
}

// ================================================================ helpers
/// Sweep com cantos mitrados de um perfil (out, z) sobre um caminho CCW no plano.
pub fn sweep(
    b: &mut Builder,
    path: &[[f32; 2]],
    prof: &[[f32; 2]],
    mat: &str,
    closed: bool,
    piece: Option<f32>,
    gap: f32,
    jit: f32,
) {
    if path.len() < 2 || prof.is_empty() {
        return;
    }
    let p: Vec<[f32; 2]> = path.to_vec();
    let n = p.len();
    let e_count = if closed { n } else { n - 1 };
    let k = prof.len();
    let g: Vec<([f32; 2], [f32; 2], f32, [f32; 2])> =
        (0..e_count).map(|e| seg(p[e], p[(e + 1) % n])).collect();
    let mit = |a: usize, c: usize| -> [f32; 2] {
        let ra = g[a].3;
        let rc = g[c].3;
        let den = (1.0 + ra[0] * rc[0] + ra[1] * rc[1]).max(0.2);
        [(ra[0] + rc[0]) / den, (ra[1] + rc[1]) / den]
    };
    for e in 0..e_count {
        let (pp, d, l, r) = g[e];
        let m0 = if closed || e > 0 {
            mit((e + e_count - 1) % e_count, e)
        } else {
            r
        };
        let m1 = if closed || e + 1 < e_count {
            mit(e, (e + 1) % e_count)
        } else {
            r
        };
        let n_piece = match piece {
            Some(pc) => (py_round(l / pc) as i32).max(1) as usize,
            None => 1,
        };
        let mut cut = linspace(0.0, l, n_piece + 1);
        if n_piece > 2 {
            let scale = 0.12 * l / n_piece as f32;
            for q in 1..n_piece {
                cut[q] += (b.rng.random() - 0.5) * scale;
            }
        }
        for q in 0..n_piece {
            let s0 = cut[q] + if q > 0 { gap / 2.0 } else { 0.0 };
            let s1 = cut[q + 1] - if q < n_piece - 1 { gap / 2.0 } else { 0.0 };
            let dz = (b.rng.random() - 0.5) * 2.0 * jit;
            let d_o = (b.rng.random() - 0.5) * 2.0 * jit;
            let ring = |s: f32, m: [f32; 2]| -> Vec<V3> {
                (0..k)
                    .map(|i| {
                        let o = prof[i][0] + d_o;
                        [
                            pp[0] + d[0] * s + o * m[0],
                            pp[1] + d[1] * s + o * m[1],
                            prof[i][1] + dz,
                        ]
                    })
                    .collect()
            };
            let m_start = if q == 0 { m0 } else { r };
            let m_end = if q == n_piece - 1 { m1 } else { r };
            let mut v = ring(s0, m_start);
            v.extend(ring(s1, m_end));
            let mut faces: Vec<Vec<u32>> = Vec::with_capacity(k);
            for i in 0..k {
                let j = (i + 1) % k;
                faces.push(vec![i as u32, (i + k) as u32, (j + k) as u32, j as u32]);
            }
            let rnd = b.rng.random();
            b.add(v.clone(), faces, mat, None, Some(rnd), false);
            if q > 0 || (e == 0 && !closed) {
                b.add(
                    v.clone(),
                    vec![(0..k as u32).collect()],
                    mat,
                    None,
                    Some(rnd),
                    false,
                );
            }
            if q < n_piece - 1 || (e == e_count - 1 && !closed) {
                let cap: Vec<u32> = (k..2 * k).rev().map(|i| i as u32).collect();
                b.add(v, vec![cap], mat, None, Some(rnd), false);
            }
        }
    }
}

/// Parapeito sobre um caminho: parede, capeamento com pingadeira, rufo e escupidores.
pub fn parapet(
    b: &mut Builder,
    p: &[[f32; 2]],
    z: f32,
    h: f32,
    w: f32,
    wall: &str,
    cap: &str,
    closed: bool,
    over: f32,
    t: f32,
    piece: f32,
) {
    sweep(b, p, &rp(-w, 0.0, z, z + h), wall, closed, None, 0.007, 0.0);
    let c = z + h;
    sweep(
        b,
        p,
        &[
            [-w - over, c],
            [over, c],
            [over, c + t * 0.72],
            [over - 0.02, c + t],
            [-w - over + 0.02, c + t],
            [-w - over, c + t * 0.72],
        ],
        cap,
        closed,
        Some(piece),
        0.007,
        0.004,
    );
    let hh = (0.24f32).min(h * 0.6);
    sweep(
        b,
        p,
        &[
            [-w - 0.10, z],
            [-w, z],
            [-w, z + hh],
            [-w - 0.012, z + hh],
            [-w - 0.02, z + 0.09],
        ],
        "roof_membrane_grey",
        closed,
        Some(3.1),
        0.004,
        0.003,
    );
    let n = p.len();
    let e_count = if closed { n } else { n - 1 };
    for e in 0..e_count {
        let (pp, d, l, r) = seg(p[e], p[(e + 1) % n]);
        for s in arange(3.0 + 2.0 * b.rng.random(), l - 1.2, 7.5) {
            let q = [pp[0] + d[0] * s, pp[1] + d[1] * s];
            let m = d_frame(d, r, q[0], q[1], z);
            b.boxm(
                [-0.14, -0.015, 0.02],
                [0.14, w + 0.02, 0.16],
                "interior_dark",
                0.0,
                Some(m),
                None,
                "",
            );
            b.boxm(
                [-0.17, -0.05, 0.0],
                [0.17, -0.005, 0.02],
                GD,
                0.0,
                Some(m),
                None,
                "",
            );
            b.boxm(
                [-0.17, -0.03, 0.0],
                [-0.14, -0.004, 0.2],
                GD,
                0.0,
                Some(m),
                None,
                "",
            );
            b.boxm(
                [0.14, -0.03, 0.0],
                [0.17, -0.004, 0.2],
                GD,
                0.0,
                Some(m),
                None,
                "",
            );
        }
    }
}

/// Guarda-corpo de tubo com montantes e bases (helper de `r2.py`).
pub fn rail(b: &mut Builder, pts: &[V3], h: f32, mat_: &str, dp: f32, r: f32, bars: usize) {
    for pair in pts.windows(2) {
        let a = pair[0];
        let c = pair[1];
        let len = (c[0] - a[0]).hypot(c[1] - a[1]).hypot(c[2] - a[2]);
        let n = ((py_round(len / dp) as i32).max(1)) as usize;
        for k in 1..=bars {
            let off = h * k as f32 / bars as f32;
            b.cyl(
                [a[0], a[1], a[2] + off],
                [c[0], c[1], c[2] + off],
                r,
                mat_,
                8,
                None,
                false,
                None,
                true,
            );
        }
        for t in linspace(0.0, 1.0, n + 1) {
            let q = add(a, mul(sub(c, a), t));
            b.cyl(q, add(q, [0.0, 0.0, h]), r, mat_, 8, None, true, None, true);
            b.cyl(
                q,
                add(q, [0.0, 0.0, 0.015]),
                0.06,
                mat_,
                8,
                None,
                true,
                None,
                true,
            );
        }
    }
}

/// Treliça plana (dois banzos, montantes e diagonais alternadas).
pub fn lattice(
    b: &mut Builder,
    p0: V3,
    p1: V3,
    down: V3,
    n: usize,
    w: f32,
    mat_: &str,
    chord: f32,
    flip: i32,
) {
    let rr = b.rng.random();
    for o in [[0.0, 0.0, 0.0], down] {
        b.beam(
            add(p0, o),
            add(p1, o),
            chord,
            chord,
            mat_,
            [0.0, 0.0, 1.0],
            0.0,
            Some(rr),
        );
    }
    for k in 0..=n {
        let a = add(p0, mul(sub(p1, p0), k as f32 / n as f32));
        b.beam(a, add(a, down), w, w, mat_, [0.0, 0.0, 1.0], 0.0, None);
        if k < n {
            let c = add(p0, mul(sub(p1, p0), (k + 1) as f32 / n as f32));
            let (from, to) = if (k as i32 + flip) % 2 != 0 {
                (a, add(c, down))
            } else {
                (add(a, down), c)
            };
            b.beam(
                from,
                to,
                w * 0.85,
                w * 0.85,
                mat_,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
}

/// Escada de mão simples sobre uma linha.
pub fn ladder(b: &mut Builder, p0: V3, p1: V3, side: V3, mat_: &str, w: f32) {
    let l = len(sub(p1, p0));
    for k in [-w / 2.0, w / 2.0] {
        let off = mul(side, k);
        b.beam(
            add(p0, off),
            add(p1, off),
            0.05,
            0.02,
            mat_,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    // np.arange(.2, L, .3) com L f32 (~9.800003) vs 9.8 do Python: a pequena
    // tolerância evita degrau extra em comprimento exato (mesma convenção do
    // np.arange no limite).
    let ratio = (l - 0.2) / 0.3;
    let n_rungs = (ratio - 1e-5 * ratio.abs().max(1.0)).ceil().max(0.0) as usize;
    for i in 0..n_rungs {
        let t = 0.2 + i as f32 * 0.3;
        let q = add(p0, mul(sub(p1, p0), t / l));
        b.cyl(
            sub(q, mul(side, w / 2.0)),
            add(q, mul(side, w / 2.0)),
            0.011,
            mat_,
            6,
            None,
            false,
            None,
            true,
        );
    }
}

/// Grade metálica aberta (barras longas em Y).
pub fn grating(
    b: &mut Builder,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    z: f32,
    mat_: &str,
    pitch: f32,
) {
    for x in arange(x0, x1 + 0.001, pitch) {
        b.boxm(
            [x - 0.004, y0, z - 0.035],
            [x + 0.004, y1, z],
            mat_,
            0.0,
            None,
            None,
            "yY",
        );
    }
    for y in arange(y0, y1 + 0.001, pitch * 2.0) {
        b.boxm(
            [x0, y - 0.006, z - 0.016],
            [x1, y + 0.006, z + 0.002],
            mat_,
            0.0,
            None,
            None,
            "xX",
        );
    }
}

/// Parâmetros de `facade`/`volume` para uma aresta ventilada.
#[derive(Clone, Debug)]
pub struct FacadeParams {
    pub bay: f32,
    pub fl: f32,
    pub w: f32,
    pub h: f32,
    pub first: f32,
    pub margin: f32,
    pub belts: Vec<f32>,
    pub piers: usize,
}

impl FacadeParams {
    pub fn new(bay: f32, fl: f32, w: f32, h: f32) -> Self {
        FacadeParams {
            bay,
            fl,
            w,
            h,
            first: 1.0,
            margin: 0.55,
            belts: Vec::new(),
            piers: 0,
        }
    }
    pub fn first(mut self, v: f32) -> Self {
        self.first = v;
        self
    }
    pub fn belts(mut self, v: &[f32]) -> Self {
        self.belts = v.to_vec();
        self
    }
    pub fn piers(mut self, v: usize) -> Self {
        self.piers = v;
        self
    }
    pub fn margin(mut self, v: f32) -> Self {
        self.margin = v;
        self
    }
}

/// Parede com vãos reais de janela (quadros em `w`).
pub fn facade(
    b: &mut Builder,
    w_out: &mut Vec<Mat4>,
    p0: [f32; 2],
    p1: [f32; 2],
    z0: f32,
    z1: f32,
    mat_: &str,
    fp: &FacadeParams,
) {
    let (p, d, l, r) = seg(p0, p1);
    let rn = b.rng.random();
    // Comprimento em float64 (como o numpy no Python) para não trocar a
    // contagem de bayes em múltiplos exatos (ex.: 18.8/2.3).
    let l64 =
        ((p1[0] as f64 - p0[0] as f64).powi(2) + (p1[1] as f64 - p0[1] as f64).powi(2)).sqrt();
    let n = (((l64 - 2.0 * fp.margin as f64) / fp.bay as f64) as i32).max(1) as usize;
    let cx: Vec<f32> = (0..n)
        .map(|i| l / 2.0 + (i as f32 - (n as f32 - 1.0) / 2.0) * fp.bay)
        .collect();
    let rows = arange(z0 + fp.first, z1 - fp.h - 0.45, fp.fl);
    let mut qverts: Vec<V3> = Vec::new();
    let mut quad = |u0: f32, u1: f32, a: f32, c: f32| {
        let x0 = p[0] + d[0] * u0;
        let y0 = p[1] + d[1] * u0;
        let x1 = p[0] + d[0] * u1;
        let y1 = p[1] + d[1] * u1;
        qverts.push([x0, y0, a]);
        qverts.push([x1, y1, a]);
        qverts.push([x1, y1, c]);
        qverts.push([x0, y0, c]);
    };
    let mut z = z0;
    for &zi in &rows {
        quad(0.0, l, z, zi);
        let mut u = 0.0;
        for &c in &cx {
            quad(u, c - fp.w / 2.0, zi, zi + fp.h);
            u = c + fp.w / 2.0;
            w_out.push(d_frame(d, r, p[0] + d[0] * c, p[1] + d[1] * c, zi));
        }
        quad(u, l, zi, zi + fp.h);
        z = zi + fp.h;
    }
    quad(0.0, l, z, z1);
    let faces: Vec<Vec<u32>> = (0..qverts.len() / 4)
        .map(|i| {
            let b0 = (i * 4) as u32;
            vec![b0, b0 + 1, b0 + 2, b0 + 3]
        })
        .collect();
    b.add(qverts, faces, mat_, None, Some(rn), false);
    for &bz in &fp.belts {
        sweep(
            b,
            &[p0, p1],
            &[
                [0.0, bz],
                [0.09, bz + 0.05],
                [0.13, bz + 0.16],
                [0.13, bz + 0.24],
                [0.0, bz + 0.28],
            ],
            LS,
            false,
            Some(1.3),
            0.007,
            0.0,
        );
    }
    if fp.piers > 0 {
        let mut us = vec![0.22f32];
        if n > 1 {
            for k in ((fp.piers - 1)..(n - 1)).step_by(fp.piers) {
                us.push((cx[k] + cx[k + 1]) / 2.0);
            }
        }
        us.push(l - 0.22);
        for u in us {
            let a = [p[0] + d[0] * u, p[1] + d[1] * u];
            let m = d_frame(d, r, a[0], a[1], 0.0);
            b.boxm(
                [-0.2, -0.11, z0],
                [0.2, -0.002, z1],
                mat_,
                0.0,
                Some(m),
                None,
                "Y",
            );
        }
    }
}

/// Volume fechado de um edifício (arestas visíveis com fachada opcional e laje).
pub fn volume(
    b: &mut Builder,
    w_out: &mut Vec<Mat4>,
    poly: &[[f32; 2]],
    z0: f32,
    z1: f32,
    mat_: &str,
    win: Option<&[(usize, FacadeParams)]>,
    skip: &[usize],
    roof: Option<&str>,
) {
    let n = poly.len();
    let rn = b.rng.random();
    for e in 0..n {
        if skip.contains(&e) {
            continue;
        }
        let p0 = poly[e];
        let p1 = poly[(e + 1) % n];
        if let Some(list) = win {
            if let Some((_, fp)) = list.iter().find(|(idx, _)| *idx == e) {
                facade(b, w_out, p0, p1, z0, z1, mat_, fp);
                continue;
            }
        }
        b.quad(
            [p0[0], p0[1], z0],
            [p1[0], p1[1], z0],
            [p1[0], p1[1], z1],
            [p0[0], p0[1], z1],
            mat_,
            None,
            Some(rn),
        );
    }
    if let Some(rm) = roof {
        let verts: Vec<V3> = poly.iter().map(|p| [p[0], p[1], z1]).collect();
        let face: Vec<u32> = (0..n as u32).collect();
        b.add(verts, vec![face], rm, None, None, false);
    }
}

// ================================================================ instanced windows and wall units
/// Janela guilhotina com vergas, peitoril e caixilho. Origem no centro do peitoril.
pub fn window_mesh(
    name: &str,
    w: f32,
    h: f32,
    brick: &str,
    frame: &str,
    style: i32,
    seed: usize,
) -> Mesh {
    let mut b = Builder::new(&format!("{}{}", name, seed));
    let x = w / 2.0;
    let d = 0.26f32;
    let e = 0.05f32;
    b.quad(
        [-x, 0.0, 0.0],
        [-x, d, 0.0],
        [-x, d, h],
        [-x, 0.0, h],
        brick,
        None,
        None,
    );
    b.quad(
        [x, d, 0.0],
        [x, 0.0, 0.0],
        [x, 0.0, h],
        [x, d, h],
        brick,
        None,
        None,
    );
    b.quad(
        [-x, d, h],
        [x, d, h],
        [x, 0.0, h],
        [-x, 0.0, h],
        brick,
        None,
        None,
    );
    let sill_mat = if style == 2 {
        LS
    } else if style == 1 {
        "terracotta"
    } else {
        brick
    };
    b.boxm(
        [-x - 0.06, -0.045, -0.09],
        [x + 0.06, d, 0.0],
        sill_mat,
        0.01,
        None,
        None,
        "",
    );
    for k in 0..7 {
        let u = -x - 0.1 + (2.0 * x + 0.2) * k as f32 / 7.0;
        b.boxm(
            [u + 0.004, -0.012, h],
            [u + (2.0 * x + 0.2) / 7.0 - 0.004, 0.03, h + 0.215],
            brick,
            0.004,
            None,
            None,
            "",
        );
    }
    let y = d - 0.10;
    for (lo, hi) in [
        ([-x, 0.0], [-x + e, h]),
        ([x - e, 0.0], [x, h]),
        ([-x, h - e], [x, h]),
        ([-x, 0.0], [x, e]),
    ] {
        b.boxm(
            [lo[0], y - 0.05, lo[1]],
            [hi[0], d, hi[1]],
            frame,
            0.0,
            None,
            None,
            "",
        );
    }
    let zm = h * if style != 1 { 0.5 } else { 0.42 };
    let opened = if style == 3 { 0.28 * h } else { 0.0 };
    let sash = |b: &mut Builder, z0: f32, z1: f32, yy: f32| {
        for (lo, hi) in [
            ([-x + e, z0], [-x + e + 0.04, z1]),
            ([x - e - 0.04, z0], [x - e, z1]),
            ([-x + e, z0], [x - e, z0 + 0.05]),
            ([-x + e, z1 - 0.04], [x - e, z1]),
        ] {
            b.boxm(
                [lo[0], yy - 0.02, lo[1]],
                [hi[0], yy + 0.02, hi[1]],
                frame,
                0.0,
                None,
                None,
                "",
            );
        }
        b.quad(
            [-x + e, yy, z0],
            [x - e, yy, z0],
            [x - e, yy, z1],
            [-x + e, yy, z1],
            "glass_window",
            None,
            None,
        );
        if w > 1.4 {
            b.boxm(
                [-0.02, yy - 0.018, z0],
                [0.02, yy + 0.018, z1],
                frame,
                0.0,
                None,
                None,
                "",
            );
        }
    };
    sash(&mut b, zm - 0.02, h - e, y + 0.03);
    sash(&mut b, e + opened, zm + 0.03 + opened, y - 0.02);
    if opened != 0.0 {
        b.quad(
            [-x, d - 0.01, 0.0],
            [x, d - 0.01, 0.0],
            [x, d - 0.01, opened + e],
            [-x, d - 0.01, opened + e],
            "interior_dark",
            None,
            None,
        );
    }
    b.mesh(&format!("{}_{}", name, seed))
}

/// Ar-condicionado de janela com aletas, bandeja e suporte.
pub fn ac_mesh(seed: usize, case: &str) -> Mesh {
    let mut b = Builder::new(&format!("r2ac{}", seed));
    let w = 0.62 + 0.12 * b.rng.random();
    let d = 0.5 + 0.14 * b.rng.random();
    let h = 0.42 + 0.06 * b.rng.random();
    let x = w / 2.0;
    b.boxm([-x, -d, 0.02], [x, 0.12, h], case, 0.018, None, None, "");
    b.boxm(
        [-x - 0.02, -d - 0.012, h - 0.02],
        [x + 0.02, 0.02, h + 0.015],
        case,
        0.006,
        None,
        None,
        "",
    );
    b.boxm(
        [-x + 0.05, -d - 0.004, 0.07],
        [x - 0.05, -d + 0.01, h - 0.06],
        "interior_dark",
        0.0,
        None,
        None,
        "",
    );
    for z in arange(0.09, h - 0.07, 0.035) {
        b.boxm(
            [-x + 0.04, -d - 0.014, z],
            [x - 0.04, -d - 0.002, z + 0.012],
            case,
            0.0,
            None,
            None,
            "",
        );
    }
    for s in [-1.0f32, 1.0] {
        for z in arange(0.14, h - 0.1, 0.04) {
            b.boxm(
                [s * x - 0.004, -d + 0.06, z],
                [s * x + 0.004, -d + 0.3, z + 0.015],
                "metal_dark",
                0.0,
                None,
                None,
                "",
            );
        }
        b.beam(
            [s * x * 0.7, -d * 0.8, 0.0],
            [s * x * 0.7, -0.0, -0.38],
            0.03,
            0.03,
            RD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [s * x * 0.7, -d * 0.95, 0.0],
            [s * x * 0.7, 0.0, 0.0],
            0.035,
            0.03,
            RD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        let (lx, hx) = if s > 0.0 {
            (s * x, 0.55)
        } else {
            (-0.55, s * x)
        };
        b.boxm(
            [lx, 0.06, 0.0],
            [hx, 0.09, h],
            "plastic_white",
            0.0,
            None,
            None,
            "",
        );
    }
    b.mesh(&format!("r2_ac_{}", seed))
}

// ================================================================ parts
/// Coleções de matrizes de janelas por alçado (equivalente ao dict W do Python).
#[derive(Default)]
pub struct ShellW {
    pub tan: Vec<Mat4>,
    pub south: Vec<Mat4>,
    pub upper: Vec<Mat4>,
}

/// Volumes de alvenaria, faixas de rua e parapeitos.
pub fn shell(b: &mut Builder, w: &mut ShellW) {
    let st = FacadeParams::new(2.3, 3.5, 1.05, 1.8);
    // street tier, south to north
    volume(
        b,
        &mut w.tan,
        &[[16.5, -84.0], [18.8, -84.0], [18.8, -62.2], [16.5, -62.2]],
        7.5,
        47.3,
        BR,
        Some(&[(3, st.clone().belts(&[9.2, 37.4, 46.6]).piers(3))]),
        &[1, 2],
        Some("stucco_white_dirty"),
    );
    volume(
        b,
        &mut w.tan,
        &[[16.5, -62.2], [18.9, -62.2], [18.9, -56.5], [16.96, -56.5]],
        7.5,
        46.9,
        BR,
        Some(&[(3, st.clone().belts(&[9.2, 37.4]))]),
        &[0, 1],
        None,
    );
    volume(
        b,
        &mut w.tan,
        &[[16.96, -56.5], [25.5, -56.5], [25.5, -41.0], [18.2, -41.0]],
        7.5,
        36.6,
        BR,
        Some(&[(3, st.clone().belts(&[9.2]).piers(3))]),
        &[0, 1],
        Some("stucco_white_dirty"),
    );
    volume(
        b,
        &mut w.tan,
        &[[19.2, -41.0], [24.0, -41.0], [24.0, -34.3], [19.2, -34.3]],
        7.5,
        39.5,
        BR,
        Some(&[(3, st.clone().belts(&[9.2]))]),
        &[2],
        Some("roof_silver"),
    );
    volume(
        b,
        &mut w.tan,
        &[
            [19.2, -34.3],
            [21.4, -34.3],
            [21.4, -36.2],
            [30.0, -36.2],
            [30.0, -14.5],
            [19.15, -14.5],
        ],
        7.5,
        43.9,
        BR,
        Some(&[(5, st.clone().belts(&[9.2, 36.0, 43.0]).piers(2))]),
        &[],
        Some("roof_gravel"),
    );
    b.prism(
        &[
            [16.35, -62.35],
            [18.6, -62.35],
            [18.6, -56.35],
            [16.85, -56.35],
        ],
        46.9,
        47.35,
        LS,
        true,
        false,
        true,
        None,
        None,
    );
    b.prism(
        &[[16.7, -61.9], [18.6, -61.9], [18.6, -56.8], [17.2, -56.8]],
        47.35,
        47.6,
        "stucco_white_dirty",
        true,
        false,
        true,
        None,
        None,
    );
    parapet(
        b,
        &[[16.5, -62.35], [16.5, -84.0], [18.4, -84.0]],
        47.3,
        0.34,
        0.38,
        BR,
        LS,
        false,
        0.05,
        0.13,
        1.15,
    );
    parapet(
        b,
        &[[18.2, -41.0], [16.96, -56.4]],
        36.6,
        0.4,
        0.34,
        BR,
        LS,
        false,
        0.05,
        0.13,
        1.15,
    );
    parapet(
        b,
        &[[19.2, -34.5], [19.2, -41.0], [20.5, -41.0]],
        39.5,
        0.95,
        0.26,
        BR,
        LS,
        false,
        0.05,
        0.1,
        1.15,
    );
    parapet(
        b,
        &[[30.0, -14.5], [19.15, -14.5], [19.2, -34.3], [21.4, -34.3]],
        43.9,
        1.15,
        0.34,
        BR,
        LS,
        false,
        0.05,
        0.1,
        1.15,
    );
    // ground floor storefronts below the canopy
    for (p0, p1) in [
        ([19.15, -14.5], [19.2, -41.0]),
        ([18.2, -41.0], [16.5, -62.2]),
        ([16.5, -62.2], [16.5, -84.0]),
    ] {
        let (p, d, l, r) = seg(p0, p1);
        let m = d_frame(d, r, p[0], p[1], 0.0);
        let n = (py_round(l / 4.4) as i32).max(1) as usize;
        b.boxm([0.0, 0.0, 0.0], [l, 0.3, 0.5], LS, 0.0, Some(m), None, "");
        b.boxm(
            [0.0, -0.02, 5.2],
            [l, 0.3, 7.5],
            "metal_dark",
            0.0,
            Some(m),
            None,
            "",
        );
        let q = |u: f32, z: f32| m.point([u, 0.32, z]);
        b.quad(
            q(0.0, 0.5),
            q(l, 0.5),
            q(l, 5.2),
            q(0.0, 5.2),
            "glass_window",
            None,
            None,
        );
        for k in 0..=n {
            let u = l * k as f32 / n as f32;
            b.boxm(
                [(u - 0.35).max(0.0), -0.08, 0.0],
                [(u + 0.35).min(l), 0.35, 7.5],
                LS,
                0.02,
                Some(m),
                None,
                "",
            );
            if k < n {
                let sign_mat = ["paint_red", "metal_black", "paint_blue", "metal_green"][k % 4];
                b.boxm(
                    [u + 0.5, -0.14, 5.5],
                    [u + l / n as f32 - 0.5, -0.0, 6.8],
                    sign_mat,
                    0.02,
                    Some(m),
                    None,
                    "",
                );
                for qq in 1..4 {
                    let x = u + l / n as f32 * qq as f32 / 4.0;
                    b.boxm(
                        [x - 0.03, 0.22, 0.5],
                        [x + 0.03, 0.33, 5.2],
                        DK,
                        0.0,
                        Some(m),
                        None,
                        "",
                    );
                }
            }
        }
    }
    // polygon bay (stone coping), cream rooms behind it
    volume(
        b,
        &mut w.tan,
        &BAY,
        43.9,
        51.4,
        BR,
        None,
        &[2],
        Some("roof_gravel"),
    );
    let bay_path: Vec<[f32; 2]> = [4usize, 5, 0, 1].iter().map(|&k| BAY[k]).collect();
    parapet(
        b, &bay_path, 51.4, 1.0, 0.34, "r2_cream", LS, false, 0.07, 0.14, 1.15,
    );
    parapet(
        b,
        &[BAY[3], BAY[4]],
        51.4,
        1.0,
        0.34,
        "r2_cream",
        LS,
        false,
        0.05,
        0.1,
        1.15,
    );
    let bay_sweep: Vec<[f32; 2]> = [3usize, 4, 5, 0, 1].iter().map(|&k| BAY[k]).collect();
    sweep(
        b,
        &bay_sweep,
        &[
            [0.0, 50.5],
            [0.1, 50.6],
            [0.16, 50.8],
            [0.16, 50.95],
            [0.0, 51.05],
        ],
        LS,
        false,
        Some(1.2),
        0.007,
        0.0,
    );
    volume(
        b,
        &mut w.tan,
        &[[23.3, -29.6], [26.6, -39.6], [28.2, -39.6], [28.2, -29.6]],
        36.6,
        56.5,
        "r2_cream",
        None,
        &[],
        Some("roof_silver"),
    );
    let cream_path = [[23.3, -29.6], [26.6, -39.6], [28.2, -39.6]];
    sweep(
        b,
        &cream_path,
        &rp(-0.25, 0.03, 56.5, 56.95),
        "r2_cream",
        false,
        Some(3.0),
        0.007,
        0.0,
    );
    sweep(
        b,
        &cream_path,
        &rp(-0.29, 0.07, 56.95, 57.02),
        LS,
        false,
        Some(1.6),
        0.007,
        0.0,
    );
    volume(
        b,
        &mut w.tan,
        &rect(24.1, -34.7, 29.6, -24.7),
        43.9,
        62.6,
        "r2_cream",
        None,
        &[],
        Some("roof_silver"),
    );
    parapet(
        b,
        &rect(24.1, -34.7, 29.6, -24.7),
        62.6,
        0.42,
        0.2,
        "r2_cream",
        LS,
        true,
        0.05,
        0.07,
        1.15,
    );
    for y in [-31.6f32, -27.2] {
        b.boxm(
            [24.02, y - 0.7, 56.2],
            [24.12, y + 0.7, 61.2],
            "stucco_white_dirty",
            0.01,
            None,
            None,
            "",
        );
        b.boxm(
            [24.0, y - 0.55, 56.4],
            [24.03, y + 0.55, 61.0],
            DK,
            0.0,
            None,
            None,
            "",
        );
    }
    // upper tiers
    let up = FacadeParams::new(2.75, 3.7, 1.1, 1.85);
    volume(
        b,
        &mut w.upper,
        &[[18.5, -61.8], [24.5, -61.8], [24.5, -49.5], [18.8, -49.5]],
        36.6,
        62.4,
        BR,
        Some(&[(3, up.clone().first(2.2).belts(&[61.3]))]),
        &[0],
        Some("roof_silver"),
    );
    parapet(
        b,
        &[[24.5, -49.5], [18.8, -49.5], [18.5, -61.8]],
        62.4,
        0.62,
        0.3,
        BR,
        LS,
        false,
        0.05,
        0.13,
        1.15,
    );
    volume(
        b,
        &mut w.upper,
        &[[18.35, -84.0], [24.5, -84.0], [24.5, -61.8], [18.35, -61.8]],
        47.3,
        Z_MAIN,
        BR,
        Some(&[(3, up.clone().first(1.6))]),
        &[0, 1],
        Some("roof_silver"),
    );
    facade(
        b,
        &mut w.south,
        [18.35, -84.0],
        [24.5, -84.0],
        0.0,
        Z_MAIN,
        BR2,
        &FacadeParams::new(1.95, 3.5, 1.5, 2.0)
            .first(1.5)
            .margin(0.1),
    );
    b.boxm(
        [18.30, -84.06, 48.2],
        [18.75, -83.62, Z_MAIN - 0.02],
        LS,
        0.02,
        None,
        None,
        "",
    );
    let path = [[24.5, -61.8], [18.35, -61.8], [18.35, -84.0], [24.5, -84.0]];
    sweep(
        b,
        &path,
        &rp(-0.85, 0.0, Z_MAIN, Z_MAIN + 0.22),
        "stucco_white_dirty",
        false,
        None,
        0.007,
        0.0,
    );
    sweep(
        b,
        &path,
        &[
            [-0.9, Z_MAIN + 0.22],
            [0.08, Z_MAIN + 0.22],
            [0.08, Z_MAIN + 0.33],
            [-0.88, Z_MAIN + 0.37],
        ],
        LS,
        false,
        Some(1.25),
        0.007,
        0.004,
    );
    sweep(
        b,
        &path[1..],
        &[[0.0, 77.2], [0.12, 77.35], [0.12, 77.6], [0.0, 77.7]],
        LS,
        false,
        Some(1.4),
        0.007,
        0.0,
    );
    // south light court between R2 and R1
    b.boxm(
        [16.8, -97.0, 0.0],
        [54.0, -84.0, 6.2],
        "roof_tar",
        0.0,
        None,
        None,
        "zYX",
    );
    b.boxm(
        [16.7, -97.0, 0.0],
        [17.0, -84.0, 7.2],
        BR,
        0.0,
        None,
        None,
        "",
    );
    parapet(
        b,
        &[[16.7, -84.0], [16.7, -97.0]],
        7.2,
        0.2,
        0.3,
        BR,
        LS,
        false,
        0.05,
        0.1,
        1.15,
    );
    for k in 0..9 {
        let x = 19.0 + 4.0 * k as f32 * b.rng.random();
        let y = -94.0 + 8.0 * b.rng.random();
        let s = 0.8 + b.rng.random();
        b.boxm(
            [x, y, 6.2],
            [x + s * 1.3, y + s, 6.2 + s * 0.8],
            GD,
            0.03,
            None,
            None,
            "",
        );
    }
}

/// Muros da fossa/rim, casa de máquinas, slab dos ventiladores, decks e telhados traseiros.
pub fn plant_block(b: &mut Builder, w: &mut ShellW) {
    let big = FacadeParams::new(3.0, 3.5, 1.5, 2.0).first(1.5);
    volume(
        b,
        &mut w.south,
        &rect(24.5, -85.6, 54.0, -61.5),
        0.0,
        Z_PIT,
        BR2,
        Some(&[(0, big.clone())]),
        &[],
        Some("roof_tar"),
    );
    parapet(
        b,
        &[[24.5, -84.0], [24.5, -85.6], [54.0, -85.6]],
        Z_PIT,
        2.5,
        0.35,
        BR2,
        LS,
        false,
        0.05,
        0.1,
        1.15,
    );
    b.boxm(
        [24.2, -84.0, Z_PIT],
        [24.5, -61.6, Z_MAIN + 0.02],
        "stucco_grey",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [24.5, -70.2, Z_PIT],
        [39.6, -61.5, Z_RIM],
        "concrete_dirty",
        0.0,
        None,
        None,
        "z",
    );
    b.boxm(
        [39.6, -70.2, Z_PIT],
        [54.0, -64.3, Z_RIM],
        "concrete_dirty",
        0.0,
        None,
        None,
        "z",
    );
    b.boxm(
        [24.4, -70.75, Z_RIM - 0.75],
        [54.1, -70.15, Z_RIM + 0.05],
        "concrete_clean",
        0.03,
        None,
        None,
        "",
    );
    b.boxm(
        [24.55, -70.24, Z_PIT],
        [54.0, -70.21, Z_RIM - 0.8],
        "interior_dark",
        0.0,
        None,
        None,
        "",
    );
    for x in arange(25.6, 54.0, 2.35) {
        b.boxm(
            [x - 0.14, -70.6, Z_PIT],
            [x + 0.14, -70.2, Z_RIM - 0.75],
            RD,
            0.0,
            None,
            None,
            "",
        );
        b.boxm(
            [x + 0.5, -70.36, Z_PIT + 0.6],
            [x + 1.8, -70.22, Z_PIT + 3.4],
            "metal_louvre_dark",
            0.02,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [24.5, -70.7, Z_RIM + 0.05],
        [28.6, -61.5, Z_RIM + 0.1],
        "roof_membrane_grey",
        0.0,
        None,
        None,
        "",
    );
    // stucco plant room
    let (x0, y0, x1, y1) = (28.5f32, -69.5f32, 39.0f32, -63.4f32);
    b.boxm(
        [x0, y0, Z_RIM],
        [x1, y1, Z_ST],
        "r2_cream",
        0.0,
        None,
        None,
        "zZ",
    );
    let roof_verts: Vec<V3> = rect(x0, y0, x1, y1)
        .iter()
        .map(|p| [p[0], p[1], Z_ST])
        .collect();
    b.add(
        roof_verts,
        vec![vec![0, 1, 2, 3]],
        "roof_membrane_grey",
        None,
        None,
        false,
    );
    parapet(
        b,
        &rect(x0, y0, x1, y1),
        Z_ST,
        0.34,
        0.18,
        "r2_cream",
        LS,
        true,
        0.035,
        0.07,
        1.8,
    );
    b.boxm(
        [x0 - 0.04, y0 - 0.04, Z_RIM],
        [x1 + 0.04, y1, Z_RIM + 0.35],
        "concrete_dirty",
        0.0,
        None,
        None,
        "",
    );
    for x in [32.6f32, 33.45] {
        b.boxm(
            [x, y0 - 0.05, 85.5],
            [x + 0.72, y0 + 0.02, 86.2],
            DK,
            0.01,
            None,
            None,
            "",
        );
        for z in arange(85.56, 86.15, 0.08) {
            b.boxm(
                [x + 0.05, y0 - 0.07, z],
                [x + 0.67, y0 - 0.04, z + 0.03],
                GD,
                0.0,
                None,
                None,
                "",
            );
        }
    }
    for x in [30.3f32, 36.4] {
        b.tube(
            &[
                [x, y0 - 0.09, Z_ST + 0.05],
                [x, y0 - 0.09, Z_RIM + 0.2],
                [x, y0 - 0.7, Z_RIM + 0.1],
            ],
            0.05,
            GD,
            10,
            None,
            true,
            None,
        );
    }
    b.boxm(
        [x0 - 0.07, -67.2, Z_RIM + 0.35],
        [x0 + 0.02, -66.2, Z_RIM + 2.45],
        "metal_grey",
        0.015,
        None,
        None,
        "",
    );
    b.cyl(
        [x0 - 0.09, -66.4, Z_RIM + 1.3],
        [x0 - 0.16, -66.4, Z_RIM + 1.3],
        0.03,
        GA,
        8,
        None,
        true,
        None,
        true,
    );
    // fan slab: dark louvre wall, pale mullions, thick pale deck with standing seams
    let (fx0, fy0, fx1, fy1) = (40.6f32, -71.2f32, 50.6f32, -64.2f32);
    b.boxm(
        [fx0 + 0.15, fy0 + 0.25, Z_RIM],
        [fx1 - 0.15, fy1, 88.6],
        "interior_dark",
        0.0,
        None,
        None,
        "zZ",
    );
    for z in arange(Z_RIM + 0.7, 88.55, 0.145) {
        b.boxm(
            [fx0 + 0.06, fy0 + 0.05, z],
            [fx1 - 0.06, fy0 + 0.2, z + 0.022],
            "metal_louvre_dark",
            0.0,
            None,
            None,
            "",
        );
        b.boxm(
            [fx1 - 0.2, fy0 + 0.2, z],
            [fx1 - 0.05, fy1, z + 0.022],
            "metal_louvre_dark",
            0.0,
            None,
            None,
            "",
        );
    }
    for x in linspace(fx0 + 0.1, fx1 - 0.1, 11) {
        b.boxm(
            [x - 0.045, fy0 - 0.02, Z_RIM + 0.4],
            [x + 0.045, fy0 + 0.24, 88.6],
            GD,
            0.0,
            None,
            None,
            "",
        );
    }
    for y in linspace(fy0 + 0.8, fy1 - 0.1, 9) {
        b.boxm(
            [fx1 - 0.22, y - 0.045, Z_RIM + 0.4],
            [fx1 + 0.02, y + 0.045, 88.6],
            GD,
            0.0,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [fx0 - 0.12, fy0 - 0.5, Z_RIM + 0.05],
        [fx1 + 0.15, fy0 + 0.3, Z_RIM + 0.55],
        "concrete_clean",
        0.03,
        None,
        None,
        "",
    );
    b.boxm(
        [fx0, fy0 - 0.1, 88.6],
        [fx1, fy1, 88.96],
        "metal_white",
        0.02,
        None,
        None,
        "",
    );
    b.boxm(
        [fx0 + 0.03, fy0 - 0.07, 88.955],
        [fx1 - 0.03, fy1 - 0.03, 89.0],
        "metal_white",
        0.0,
        None,
        None,
        "",
    );
    for (k, y) in linspace(fy0 + 0.02, fy1, 7).into_iter().take(6).enumerate() {
        b.boxm(
            [fx0 - 0.03, y + 0.012, Z_RIM + 0.5],
            [fx0 + 0.08, y + (fy1 - fy0) / 6.0 - 0.012, 88.6],
            "metal_white",
            0.012,
            None,
            None,
            "",
        );
        b.boxm(
            [fx0 - 0.05, y + 0.25, Z_RIM + 1.1 + 0.4 * (k % 2) as f32],
            [fx0 - 0.02, y + 0.85, Z_RIM + 1.8],
            GD,
            0.008,
            None,
            None,
            "",
        );
    }
    for x in arange(fx0 + 0.9, fx1, 1.18) {
        b.boxm(
            [x - 0.012, fy0 - 0.07, 88.99],
            [x + 0.012, fy1 - 0.05, 89.035],
            GA,
            0.0,
            None,
            None,
            "",
        );
    }
    sweep(
        b,
        &rect(fx0, fy0 - 0.1, fx1, fy1),
        &rp(-0.09, 0.02, 88.93, 89.07),
        GA,
        true,
        Some(2.4),
        0.007,
        0.0,
    );
    // mid deck and the sunken fan well with its wide pale rim
    for r_ in [
        (54.0f32, -85.6f32, 57.8f32, -59.7f32),
        (66.8, -85.6, 67.5, -59.7),
        (57.8, -60.6, 66.8, -59.7),
    ] {
        b.boxm(
            [r_.0, r_.1, Z_MID - 1.0],
            [r_.2, r_.3, 74.46],
            "stucco_white_dirty",
            0.0,
            None,
            None,
            "z",
        );
    }
    for r_ in [
        (54.2f32, -85.4f32, 57.6f32, -59.9f32),
        (66.95, -85.4, 67.35, -59.9),
        (57.8, -60.45, 66.8, -59.85),
    ] {
        b.boxm(
            [r_.0, r_.1, 74.455],
            [r_.2, r_.3, 74.49],
            "stucco_white_dirty",
            0.0,
            None,
            None,
            "z",
        );
    }
    sweep(
        b,
        &[[67.5, -85.6], [67.5, -59.7], [54.0, -59.7]],
        &rp(-0.12, 0.04, 74.4, 74.62),
        LS,
        false,
        Some(1.9),
        0.007,
        0.0,
    );
    b.boxm(
        [54.0, -85.6, 0.0],
        [67.5, -59.7, Z_MID],
        "stucco_grey",
        0.0,
        None,
        None,
        "z",
    );
    b.boxm(
        [57.7, -85.6, Z_MID],
        [66.9, -60.5, Z_MID + 0.012],
        "roof_membrane_grey",
        0.0,
        None,
        None,
        "z",
    );
    sweep(
        b,
        &[[57.8, -84.0], [57.8, -60.6], [66.8, -60.6]],
        &rp(0.0, 0.03, Z_MID, Z_MID + 0.3),
        "roof_membrane_grey",
        false,
        Some(3.0),
        0.007,
        0.0,
    );
    // rear roofs
    volume(
        b,
        &mut w.south,
        &[[46.2, -59.7], [77.45, -59.7], [76.35, -17.0], [46.2, -17.0]],
        0.0,
        Z_REAR,
        "r2_cream",
        None,
        &[],
        Some("stucco_white_dirty"),
    );
    parapet(
        b,
        &[[77.45, -59.6], [76.35, -17.0], [46.2, -17.0], [46.2, -59.6]],
        Z_REAR,
        0.78,
        0.34,
        "r2_cream",
        LS,
        false,
        0.05,
        0.1,
        1.15,
    );
    volume(
        b,
        &mut w.south,
        &rect(24.2, -61.5, 46.2, -17.0),
        43.0,
        Z_GRAV,
        "r2_cream",
        None,
        &[1],
        Some("roof_gravel"),
    );
    parapet(
        b,
        &[[46.2, -17.0], [29.6, -17.0]],
        Z_GRAV,
        0.9,
        0.3,
        "r2_cream",
        LS,
        false,
        0.05,
        0.1,
        1.15,
    );
    let keep = b.rng.clone();
    b.rng = Rng::from_str("r2nwgravel");
    parapet(
        b,
        &[[29.6, -17.0], [24.2, -17.0], [24.2, -24.68]],
        Z_GRAV,
        0.9,
        0.3,
        "r2_cream",
        LS,
        false,
        0.05,
        0.1,
        1.15,
    );
    b.rng = keep;
    // pass  # neighbour(b): replaced by backdrop.low_finned
}

/// Telhados metálicos baixos do fundo (x0,y0,x1,y1,z0,z1,kind).
pub fn panel_roofs(b: &mut Builder) {
    let list: [(f32, f32, f32, f32, f32, f32, &str); 6] = [
        (64.5, -38.9, 67.45, -30.6, Z_REAR, 60.75, "slit"),
        (67.75, -39.15, 71.95, -30.45, Z_REAR, 61.0, "slit"),
        (72.15, -38.8, 76.0, -30.6, Z_REAR, 60.85, "bars"),
        (64.6, -28.45, 68.45, -23.8, Z_REAR, 61.0, "deep"),
        (68.9, -29.45, 72.8, -22.7, Z_REAR, 60.55, "plain"),
        (59.2, -25.35, 64.9, -20.45, Z_REAR, 60.15, "plain"),
    ];
    for (x0, y0, x1, y1, z0, z1, kind) in list {
        let t = 0.14f32;
        let mt = if kind != "plain" {
            "metal_white"
        } else {
            "metal_galv"
        };
        b.boxm([x0, y0, z1 - t], [x1, y1, z1], mt, 0.018, None, None, "");
        let inner_mat = if kind != "plain" { "interior_dark" } else { GD };
        b.boxm(
            [x0 + 0.12, y0 + if kind != "deep" { 0.15 } else { 1.1 }, z0],
            [x1 - 0.12, y1 - 0.12, z1 - t],
            inner_mat,
            0.0,
            None,
            None,
            "zZ",
        );
        for k in arange(x0 + 0.62, x1 - 0.3, 0.62) {
            b.boxm(
                [k - 0.012, y0 + 0.03, z1 - 0.005],
                [k + 0.012, y1 - 0.03, z1 + 0.035],
                mt,
                0.0,
                None,
                None,
                "",
            );
        }
        for k in arange(y0 + 2.4, y1 - 0.8, 2.6) {
            b.boxm(
                [x0 + 0.02, k - 0.05, z1 - 0.004],
                [x1 - 0.02, k + 0.05, z1 + 0.008],
                GA,
                0.0,
                None,
                None,
                "",
            );
        }
        for x in [x0 + 0.06, x1 - 0.06] {
            for y in linspace(y0 + 0.1, y1 - 0.1, 4) {
                b.boxm(
                    [x - 0.05, y - 0.05, z0],
                    [x + 0.05, y + 0.05, z1 - t],
                    GD,
                    0.0,
                    None,
                    None,
                    "",
                );
            }
        }
        if kind == "slit" {
            b.boxm(
                [x0 + 0.12, y0 + 0.1, z0],
                [x1 - 0.12, y0 + 0.16, z0 + 0.55],
                mt,
                0.0,
                None,
                None,
                "",
            );
            for z in arange(z0 + 0.62, z1 - t - 0.04, 0.07) {
                b.boxm(
                    [x0 + 0.12, y0 + 0.06, z],
                    [x1 - 0.12, y0 + 0.15, z + 0.02],
                    DK,
                    0.0,
                    None,
                    None,
                    "",
                );
            }
        }
        if kind == "bars" {
            for x in arange(x0 + 0.2, x1 - 0.1, 0.42) {
                b.boxm(
                    [x - 0.03, y0 + 0.04, z0],
                    [x + 0.03, y0 + 0.12, z1 - t],
                    "metal_rust",
                    0.0,
                    None,
                    None,
                    "",
                );
            }
        }
    }
    b.boxm(
        [64.4, -43.85, Z_REAR],
        [68.35, -39.5, Z_REAR + 0.42],
        "roof_membrane_grey",
        0.03,
        None,
        None,
        "",
    );
    sweep(
        b,
        &rect(64.4, -43.85, 68.35, -39.5),
        &rp(-0.06, 0.02, Z_REAR + 0.3, Z_REAR + 0.46),
        GD,
        true,
        Some(2.0),
        0.007,
        0.0,
    );
    b.boxm(
        [70.2, -43.9, Z_REAR],
        [72.35, -40.2, Z_REAR + 0.55],
        GD,
        0.02,
        None,
        None,
        "",
    );
    b.boxm(
        [70.5, -43.5, Z_REAR + 0.55],
        [72.05, -40.7, Z_REAR + 0.6],
        "glass_skylight",
        0.0,
        None,
        None,
        "",
    );
    for y in [-43.6f32, -42.6, -41.6, -40.6] {
        b.boxm(
            [70.4, y - 0.03, Z_REAR + 0.55],
            [72.15, y + 0.03, Z_REAR + 0.64],
            "metal_alu",
            0.0,
            None,
            None,
            "",
        );
    }
    for x in [70.42f32, 72.12] {
        b.boxm(
            [x - 0.05, -43.65, Z_REAR + 0.55],
            [x + 0.05, -40.55, Z_REAR + 0.66],
            "metal_alu",
            0.0,
            None,
            None,
            "",
        );
    }
    for y in [-18.9f32, -18.1] {
        b.boxm(
            [60.5, y - 0.16, Z_REAR + 0.12],
            [66.2, y + 0.16, Z_REAR + 0.42],
            GD,
            0.02,
            None,
            None,
            "",
        );
        for x in arange(60.8, 66.0, 1.1) {
            b.boxm(
                [x, y - 0.2, Z_REAR],
                [x + 0.12, y + 0.2, Z_REAR + 0.12],
                "wood_plank",
                0.0,
                None,
                None,
                "",
            );
        }
    }
}

/// Bloco cinza mais baixo a leste do R2 (não é chamado pelo build atual).
pub fn neighbour(b: &mut Builder) {
    let (x0, y0, x1, y1, z) = (77.2f32, -37.5f32, 86.0f32, -17.0f32, 58.6f32);
    b.boxm(
        [x0, y0, 0.0],
        [x1, y1, z],
        "glass_curtain",
        0.0,
        None,
        None,
        "zZ",
    );
    let verts: Vec<V3> = rect(x0, y0, x1, y1)
        .iter()
        .map(|p| [p[0], p[1], z])
        .collect();
    b.add(
        verts,
        vec![vec![0, 1, 2, 3]],
        "roof_membrane_grey",
        None,
        None,
        false,
    );
    parapet(
        b,
        &rect(x0, y0, x1, y1),
        z,
        0.75,
        0.28,
        "metal_dark",
        "metal_grey",
        true,
        0.04,
        0.06,
        2.5,
    );
    for x in arange(x0 + 0.1, x1, 0.74) {
        b.boxm(
            [x - 0.05, y0 - 0.32, 0.0],
            [x + 0.05, y0 - 0.004, z + 0.6],
            "metal_grey",
            0.0,
            None,
            None,
            "",
        );
    }
    for y in arange(y0 + 0.4, y1, 0.95) {
        b.boxm(
            [x0 - 0.16, y - 0.04, 30.0],
            [x0 - 0.004, y + 0.04, z + 0.6],
            "metal_grey",
            0.0,
            None,
            None,
            "",
        );
    }
    for q in arange(3.0, z, 3.4) {
        b.boxm(
            [x0, y0 - 0.06, q],
            [x1, y0 - 0.002, q + 0.7],
            "metal_dark",
            0.0,
            None,
            None,
            "",
        );
    }
    for (cx, cy) in [(79.6f32, -33.4f32), (82.6, -33.6), (80.5, -27.5)] {
        b.boxm(
            [cx - 0.9, cy - 0.7, z + 0.2],
            [cx + 0.9, cy + 0.7, z + 1.2],
            "metal_grey",
            0.04,
            None,
            None,
            "",
        );
        b.ring([cx, cy, z + 1.2], 0.5, 0.42, 0.14, DK, 20, None, None);
        b.boxm(
            [cx - 1.0, cy - 0.8, z],
            [cx + 1.0, cy + 0.8, z + 0.2],
            DK,
            0.0,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [78.2, -23.5, z],
        [84.8, -19.0, z + 1.6],
        "metal_grey",
        0.04,
        None,
        None,
        "",
    );
}

/// Estrutura aberta de aço sobre a fossa, passarelas, tanque e torre.
pub fn steel(b: &mut Builder) {
    let (ys, yn, zt) = (FY[0], FY[1], 87.0f32);
    for xs in [&FX[..], &FX2[..]] {
        let a = xs[0];
        let c = xs[xs.len() - 1];
        for y in [ys, yn] {
            b.ibeam(
                [a - 0.18, y, zt - 0.22],
                [c + 0.18, y, zt - 0.22],
                0.34,
                0.44,
                RU,
                0.035,
                [0.0, 0.0, 1.0],
                None,
            );
        }
        for (k, &x) in xs.iter().enumerate() {
            let edge = k == 0 || k == xs.len() - 1;
            let s = if edge { 0.42 } else { 0.27 };
            let mat = if edge { RU } else { [RD, RD, RU][k % 3] };
            b.ibeam(
                [x, ys + 0.19, zt - s / 2.0 - 0.004],
                [x, yn - 0.19, zt - s / 2.0 - 0.004],
                if edge { 0.30 } else { 0.17 },
                s,
                mat,
                if edge { 0.03 } else { 0.018 },
                [0.0, 0.0, 1.0],
                None,
            );
        }
        let xs_mid = xs[xs.len() / 2];
        let ym = (ys + yn) / 2.0;
        for x in [a, c, xs_mid] {
            for y in [ys, yn, ym] {
                if (y == ym) && x != a && x != c {
                    continue;
                }
                b.ibeam(
                    [x, y, Z_PIT],
                    [x, y, zt - 0.44],
                    0.3,
                    0.3,
                    RD,
                    0.03,
                    [1.0, 0.0, 0.0],
                    None,
                );
                b.boxm(
                    [x - 0.3, y - 0.3, Z_PIT],
                    [x + 0.3, y + 0.3, Z_PIT + 0.05],
                    RD,
                    0.0,
                    None,
                    None,
                    "",
                );
                b.boxm(
                    [x - 0.24, y - 0.24, Z_PIT],
                    [x + 0.24, y + 0.24, Z_PIT + 0.16],
                    "concrete_dirty",
                    0.0,
                    None,
                    None,
                    "",
                );
                for q in [-1.0f32, 1.0] {
                    b.boxm(
                        [x + q * 0.17 - 0.06, y - 0.012, zt - 0.85],
                        [x + q * 0.17 + 0.06, y + 0.012, zt - 0.44],
                        RD,
                        0.0,
                        None,
                        None,
                        "",
                    );
                }
            }
        }
        for y in [ys, yn] {
            let m = xs[xs.len() / 2];
            for (p, q) in [(a, m), (m, c)] {
                b.angle(
                    [p, y + 0.03, zt - 0.7],
                    [q, y + 0.03, 80.2],
                    0.13,
                    RD,
                    0.012,
                    [0.0, 0.0, 1.0],
                    None,
                );
                b.angle(
                    [p, y - 0.03, 80.2],
                    [q, y - 0.03, zt - 0.7],
                    0.13,
                    RU,
                    0.012,
                    [0.0, 0.0, 1.0],
                    None,
                );
                b.beam(
                    [p, y, 80.1],
                    [q, y, 80.1],
                    0.2,
                    0.24,
                    RD,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
                b.boxm(
                    [(p + q) / 2.0 - 0.2, y - 0.05, 83.0],
                    [(p + q) / 2.0 + 0.2, y + 0.05, 83.4],
                    RD,
                    0.0,
                    None,
                    None,
                    "",
                );
                b.angle(
                    [p, y, 79.9],
                    [q, y, Z_PIT + 0.2],
                    0.1,
                    RD,
                    0.012,
                    [0.0, 0.0, 1.0],
                    None,
                );
            }
        }
        for x in [a, c] {
            let m = (ys + yn) / 2.0;
            for (p, q) in [(ys, m), (m, yn)] {
                b.angle(
                    [x + 0.03, p, zt - 0.7],
                    [x + 0.03, q, 80.2],
                    0.12,
                    RD,
                    0.012,
                    [0.0, 0.0, 1.0],
                    None,
                );
                b.angle(
                    [x - 0.03, p, 80.2],
                    [x - 0.03, q, zt - 0.7],
                    0.12,
                    RU,
                    0.012,
                    [0.0, 0.0, 1.0],
                    None,
                );
                b.beam(
                    [x, p, 80.1],
                    [x, q, 80.1],
                    0.18,
                    0.22,
                    RD,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
        for x in linspace(a, c, 5).into_iter().skip(1).take(3) {
            lattice(
                b,
                [x, ys, 81.6],
                [x, yn, 81.6],
                [0.0, 0.0, -1.1],
                8,
                0.06,
                RD,
                0.11,
                0,
            );
        }
    }
    b.beam(
        [37.4, yn, zt - 0.22],
        [39.0, yn, zt - 0.22],
        0.3,
        0.36,
        RU,
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
    b.ibeam(
        [24.3, yn, zt - 0.3],
        [27.0, yn, zt - 0.3],
        0.28,
        0.4,
        RD,
        0.03,
        [0.0, 0.0, 1.0],
        None,
    );
    b.beam(
        [37.4, ys + 2.2, 80.1],
        [39.0, ys + 2.2, 80.1],
        0.2,
        0.2,
        RD,
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
    // short joists landing on the rim beam
    for (k, x) in arange(24.9, 53.5, 1.06).into_iter().enumerate() {
        if matches!(k, 7 | 16 | 17 | 22) {
            continue;
        }
        let y1 = if x < 40.0 { -69.55 } else { -71.0 };
        b.ibeam(
            [x, yn - 0.1, 86.55],
            [x, y1, 86.55],
            0.14,
            0.24,
            [RU, RD, GD][k % 3],
            0.016,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    b.ibeam(
        [24.5, -70.4, 86.3],
        [28.4, -70.4, 86.3],
        0.24,
        0.34,
        RU,
        0.03,
        [0.0, 0.0, 1.0],
        None,
    );
    b.ibeam(
        [28.35, -74.4, 86.5],
        [28.35, -68.7, 86.5],
        0.3,
        0.42,
        RU,
        0.03,
        [0.0, 0.0, 1.0],
        None,
    );
    for x in arange(25.0, 53.0, 3.1) {
        b.beam(
            [x, -70.45, Z_RIM],
            [x, -70.45, 86.25],
            0.16,
            0.16,
            RD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    // tank platform: timber + steel grillage on four stub legs
    let (x0, y0, x1, y1, z) = (33.7f32, -79.9f32, 39.5f32, -74.2f32, 88.2f32);
    for x in [x0, x1] {
        b.ibeam(
            [x, y0 - 0.15, z - 0.17],
            [x, y1 + 0.15, z - 0.17],
            0.24,
            0.34,
            RU,
            0.03,
            [0.0, 0.0, 1.0],
            None,
        );
        for y in [y0, y1] {
            b.ibeam(
                [x, y, 80.1],
                [x, y, z - 0.34],
                0.24,
                0.24,
                RD,
                0.025,
                [1.0, 0.0, 0.0],
                None,
            );
            b.angle(
                [x, y, z - 1.2],
                [x + if x == x0 { 0.95 } else { -0.95 }, y, z - 0.34],
                0.1,
                RU,
                0.012,
                [0.0, 0.0, 1.0],
                None,
            );
        }
        b.angle(
            [x, y0, 83.0],
            [x, y1, z - 0.4],
            0.1,
            RU,
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
        b.angle(
            [x, y1, 83.0],
            [x, y0, z - 0.4],
            0.1,
            RD,
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    for y in [y0, y1] {
        b.ibeam(
            [x0, y, z - 0.17],
            [x1, y, z - 0.17],
            0.24,
            0.34,
            RU,
            0.03,
            [0.0, 0.0, 1.0],
            None,
        );
        b.angle(
            [x0, y + 0.05, 83.0],
            [x1, y + 0.05, z - 0.4],
            0.1,
            RD,
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
        b.angle(
            [x1, y - 0.05, 83.0],
            [x0, y - 0.05, z - 0.4],
            0.1,
            RU,
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
        b.beam(
            [x0, y, 83.0],
            [x1, y, 83.0],
            0.14,
            0.16,
            RD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for x in arange(x0 + 0.55, x1 - 0.2, 0.62) {
        b.beam(
            [x, y0, z - 0.1],
            [x, y1, z - 0.1],
            0.12,
            0.18,
            "wood_plank",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    // catwalks across the pit, with ladders down
    for (xa, xc, y, zc) in [
        (27.0f32, 52.2f32, -80.2f32, 81.95f32),
        (39.2, 52.0, -73.2, 84.7),
    ] {
        for q in [-0.42f32, 0.42] {
            b.beam(
                [xa, y + q, zc - 0.1],
                [xc, y + q, zc - 0.1],
                0.06,
                0.16,
                RD,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        for x in arange(xa, xc, 0.12) {
            b.boxm(
                [x, y - 0.4, zc - 0.04],
                [x + 0.008, y + 0.4, zc],
                GD,
                0.0,
                None,
                None,
                "yY",
            );
        }
        for yy in arange(y - 0.4, y + 0.41, 0.2) {
            b.boxm(
                [xa, yy - 0.003, zc - 0.014],
                [xc, yy + 0.003, zc + 0.002],
                GD,
                0.0,
                None,
                None,
                "xX",
            );
        }
        rail(
            b,
            &[[xa, y - 0.42, zc], [xc, y - 0.42, zc]],
            1.05,
            RD,
            1.5,
            0.022,
            2,
        );
        rail(
            b,
            &[[xa, y + 0.42, zc], [xc, y + 0.42, zc]],
            1.05,
            RD,
            1.5,
            0.022,
            2,
        );
    }
    ladder(
        b,
        [31.8, -80.75, Z_PIT],
        [31.8, -80.75, 83.1],
        [1.0, 0.0, 0.0],
        RD,
        0.42,
    );
    ladder(
        b,
        [33.4, -77.3, Z_PIT + 4.0],
        [33.4, -77.3, 89.3],
        [0.0, 1.0, 0.0],
        RD,
        0.42,
    );
    ladder(
        b,
        [52.0, -73.8, Z_PIT],
        [52.0, -73.8, 85.8],
        [1.0, 0.0, 0.0],
        RD,
        0.42,
    );
    b.tube(
        &[[30.5, -84.6, 87.06], [34.0, -83.2, 87.06]],
        0.06,
        RD,
        10,
        None,
        true,
        None,
    );
    b.beam(
        [33.5, -85.2, 84.2],
        [36.5, -84.9, 85.5],
        0.11,
        0.11,
        RU,
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
    // derrick-like tower carrying the slab corner
    let lp = [
        [50.2f32, -73.6f32],
        [55.0, -72.8],
        [54.6, -69.4],
        [50.9, -69.9],
    ];
    let top = [51.5f32, -71.0f32];
    let z_of = |q: [f32; 2]| -> f32 {
        if q[0] > 54.0 {
            74.5
        } else if q[1] > -70.0 {
            Z_RIM
        } else {
            Z_PIT
        }
    };
    for k in 0..4 {
        let p = lp[k];
        let q = lp[(k + 1) % 4];
        let a = [p[0], p[1], z_of(p)];
        let t = [
            top[0] + (p[0] - top[0]) * 0.28,
            top[1] + (p[1] - top[1]) * 0.28,
            86.4,
        ];
        let a2 = [q[0], q[1], z_of(q)];
        let t2 = [
            top[0] + (q[0] - top[0]) * 0.28,
            top[1] + (q[1] - top[1]) * 0.28,
            86.4,
        ];
        b.beam(a, t, 0.16, 0.16, DK, [0.0, 0.0, 1.0], 0.0, None);
        let n = 4;
        for i in 0..n {
            let u = i as f32 / n as f32;
            let v = (i + 1) as f32 / n as f32;
            b.beam(
                lerp3(a, t, u),
                lerp3(a2, t2, v),
                0.08,
                0.08,
                DK,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
            b.beam(
                lerp3(a2, t2, u),
                lerp3(a, t, v),
                0.07,
                0.07,
                DK,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
            b.beam(
                lerp3(a, t, v),
                lerp3(a2, t2, v),
                0.09,
                0.09,
                DK,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
}

/// Maquinário da fossa: tambores, dutos, racks, bombas e entulho.
pub fn pit_machinery(b: &mut Builder) {
    let z = Z_PIT;
    for k in 0..16 {
        let x = 25.5 + b.rng.random() * 25.0;
        let y = -84.6 + b.rng.random() * 11.0;
        let w = 1.0 + 2.6 * b.rng.random();
        let d = 0.8 + 1.8 * b.rng.random();
        b.boxm(
            [x, y, z + 0.004 + 0.002 * k as f32],
            [
                (x + w).min(53.8),
                (y + d).min(-71.0),
                z + 0.012 + 0.002 * k as f32,
            ],
            ["roof_silver", "roof_membrane_grey", "roof_silver"][k % 3],
            0.0,
            None,
            None,
            "z",
        );
    }
    for (x, y, l, rd) in [
        (29.2f32, -78.6f32, 4.4f32, 0.72f32),
        (29.2, -76.6, 4.4, 0.72),
        (42.5, -81.5, 5.2, 0.85),
        (42.5, -78.8, 5.2, 0.85),
    ] {
        b.cyl(
            [x, y, z + 1.25],
            [x + l, y, z + 1.25],
            rd,
            if x > 40.0 { "metal_green" } else { GD },
            24,
            None,
            true,
            None,
            true,
        );
        for q in [0.0, l * 0.33, l * 0.66, l] {
            b.cyl(
                [x + q - 0.05, y, z + 1.25],
                [x + q + 0.05, y, z + 1.25],
                rd + 0.06,
                RD,
                24,
                None,
                true,
                None,
                true,
            );
        }
        for q in [0.6f32, l - 0.6] {
            b.boxm(
                [x + q - 0.1, y - 0.7, z],
                [x + q + 0.1, y + 0.7, z + 0.6],
                DK,
                0.0,
                None,
                None,
                "",
            );
        }
    }
    for (pts, w) in [
        (
            [[25.4f32, -83.2f32, z + 1.4], [25.4, -72.5, z + 1.4]],
            0.95f32,
        ),
        ([[35.2, -83.8, z + 2.3], [35.2, -72.3, z + 2.3]], 1.1),
        ([[50.2, -84.0, z + 1.3], [50.2, -72.3, z + 1.3]], 1.0),
        ([[26.0, -73.2, z + 3.4], [49.6, -73.2, z + 3.4]], 0.8),
    ] {
        let a = pts[0];
        let c = pts[1];
        b.beam(a, c, w, w * 0.72, GD, [0.0, 0.0, 1.0], 0.0, None);
        let l = len(sub(c, a));
        let n = (l / 1.25) as i32;
        let dir = mul(sub(c, a), 1.0 / l);
        for k in 0..=n {
            let q = lerp3(a, c, k as f32 / n as f32);
            let u = mul(dir, 0.025);
            b.beam(
                sub(q, u),
                add(q, u),
                w + 0.07,
                w * 0.72 + 0.07,
                GA,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        let mut k = 0i32;
        while k <= n {
            let q = lerp3(a, c, k as f32 / n as f32);
            b.boxm(
                [q[0] - 0.05, q[1] - 0.05, z],
                [q[0] + 0.05, q[1] + 0.05, q[2] - w * 0.36],
                RD,
                0.0,
                None,
                None,
                "",
            );
            k += 3;
        }
    }
    for k in 0..9 {
        let y = -83.5 + k as f32 * 0.34;
        let h = z + 3.3 + 0.02 * (k % 3) as f32;
        let x0 = 26.4 + 0.1 * k as f32;
        let x1 = 52.6 - 0.12 * k as f32;
        b.tube(
            &[[x0, y, z], [x0, y, h], [x1, y, h], [x1, y, z]],
            if k % 3 == 0 { 0.10 } else { 0.05 },
            [RD, GA, "metal_rust", GD][k % 4],
            10,
            None,
            true,
            None,
        );
    }
    for k in 0..11 {
        let x = 26.5 + 2.3 * k as f32 + 0.6 * b.rng.random();
        let y = -74.6 - 8.5 * b.rng.random();
        let s = 0.6 + 0.7 * b.rng.random();
        b.boxm(
            [x, y, z + 0.15],
            [x + s * 1.4, y + s, z + 0.15 + s * 1.1],
            ["metal_grey", GD, "metal_green", RD][k % 4],
            0.03,
            None,
            None,
            "",
        );
        b.boxm(
            [x - 0.1, y - 0.1, z],
            [x + s * 1.4 + 0.1, y + s + 0.1, z + 0.15],
            "concrete_dirty",
            0.0,
            None,
            None,
            "",
        );
        b.cyl(
            [x + s * 0.7, y + s * 0.5, z + 0.15 + s * 1.1],
            [x + s * 0.7, y + s * 0.5, z + 0.35 + s * 1.1],
            s * 0.32,
            DK,
            14,
            None,
            true,
            None,
            true,
        );
    }
    for k in 0..60 {
        let x = 25.5 + b.rng.random() * 27.0;
        let y = -84.8 + b.rng.random() * 12.5;
        let a = 180.0 * b.rng.random();
        let lox = -0.5 - b.rng.random();
        let hix = 0.5 + b.rng.random();
        let m = Mat4::t(x, y, z + 0.03 + 0.01 * (k % 9) as f32).mul(Mat4::r(a, 2));
        b.boxm(
            [lox, -0.05, 0.0],
            [hix, 0.05, 0.06],
            [RD, "wood_plank", GD][k % 3],
            0.0,
            Some(m),
            None,
            "",
        );
    }
}

/// Decks escalonados de grade/tábua a oeste da casa de máquinas.
pub fn junk_deck(b: &mut Builder) {
    let list: [(f32, f32, f32, f32, f32); 4] = [
        (24.7, -69.6, 28.2, -68.2, 86.35),
        (25.5, -67.7, 28.3, -66.5, 86.5),
        (25.2, -66.0, 28.2, -64.9, 86.25),
        (26.0, -64.4, 28.3, -62.6, 86.6),
    ];
    for (k, &(x0, y0, x1, y1, z)) in list.iter().enumerate() {
        for y in [y0, y1] {
            b.ibeam(
                [x0, y, z - 0.2],
                [x1, y, z - 0.2],
                0.12,
                0.22,
                RD,
                0.016,
                [0.0, 0.0, 1.0],
                None,
            );
        }
        for x in [x0, x1, (x0 + x1) / 2.0] {
            b.ibeam(
                [x, y0, z - 0.2],
                [x, y1, z - 0.2],
                0.12,
                0.22,
                GD,
                0.016,
                [0.0, 0.0, 1.0],
                None,
            );
            for y in [y0, y1] {
                b.beam(
                    [x, y, Z_RIM + 0.1],
                    [x, y, z - 0.3],
                    0.1,
                    0.1,
                    RD,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
        if k % 2 == 1 {
            grating(b, x0, y0, x1, y1, z - 0.05, GD, 0.11);
        } else {
            for x in arange(x0, x1 - 0.1, 0.235) {
                let loy = y0 - 0.06 * b.rng.random();
                let hiy = y1 + 0.08 * b.rng.random();
                b.boxm(
                    [x, loy, z - 0.09],
                    [x + 0.22, hiy, z - 0.045],
                    "wood_plank",
                    0.006,
                    None,
                    None,
                    "",
                );
            }
        }
        rail(
            b,
            &[[x0, y0, z - 0.09], [x0, y1, z - 0.09]],
            1.05,
            GD,
            1.3,
            0.022,
            2,
        );
    }
    b.boxm(
        [24.8, -64.6, Z_RIM + 0.1],
        [25.1, -62.2, Z_RIM + 2.3],
        "metal_grey",
        0.02,
        None,
        None,
        "",
    );
    for k in 0..5 {
        let x = 25.0 + 0.13 * k as f32;
        b.tube(
            &[
                [x, -69.8, Z_RIM + 0.2],
                [x, -62.4, Z_RIM + 0.2 + 0.02 * k as f32],
            ],
            0.035,
            if k % 2 == 0 { GA } else { RD },
            8,
            None,
            true,
            None,
        );
    }
}

/// Outdoor da rua: face impressa, fundo nervurado, treliças e passarela com refletores.
pub fn billboard(b: &mut Builder, f: &mut Builder) {
    let (x, y0, y1, z0, z1) = (BB_X, BB_Y0, BB_Y1, BB_Z0, BB_Z1);
    let n = 7usize;
    let ys = linspace(y0 + 0.35, y1 - 0.35, n);
    f.quad_unit(
        [x, y1, z0],
        [x, y0, z0],
        [x, y0, z1],
        [x, y1, z1],
        "r2_billboard",
        Some(0.5),
    );
    for yy in linspace(y0, y1, 9).into_iter().skip(1).take(7) {
        f.boxm(
            [x - 0.006, yy - 0.006, z0],
            [x - 0.001, yy + 0.006, z1],
            "metal_grey",
            0.0,
            None,
            None,
            "X",
        );
    }
    for (lo, hi) in [
        ([x - 0.05, y0 - 0.1, z0 - 0.1], [x + 0.22, y0, z1 + 0.1]),
        ([x - 0.05, y1, z0 - 0.1], [x + 0.22, y1 + 0.1, z1 + 0.1]),
        ([x - 0.05, y0, z1], [x + 0.34, y1, z1 + 0.1]),
        ([x - 0.05, y0, z0 - 0.1], [x + 0.22, y1, z0]),
    ] {
        f.boxm(lo, hi, "metal_white", 0.012, None, None, "");
    }
    f.boxm(
        [x + 0.02, y0, z0],
        [x + 0.05, y1, z1],
        GD,
        0.0,
        None,
        None,
        "x",
    );
    for yy in arange(y0 + 0.3, y1, 0.62) {
        f.boxm(
            [x + 0.05, yy - 0.025, z0],
            [x + 0.10, yy + 0.025, z1],
            GD,
            0.0,
            None,
            None,
            "x",
        );
    }
    for z in linspace(z0 + 0.3, z1 - 0.3, 6) {
        b.beam(
            [x + 0.17, y0, z],
            [x + 0.17, y1, z],
            0.12,
            0.14,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let (x1, x2, zb) = (x + 0.34, 22.35f32, Z_MAIN);
    for (k, &y) in ys.iter().enumerate() {
        lattice(
            b,
            [x1, y, z1 - 0.2],
            [x1, y, zb],
            [x2 - x1, 0.0, 0.0],
            7,
            0.075,
            GD,
            0.13,
            (k % 2) as i32,
        );
        b.beam(
            [x2, y, 88.0],
            [24.0, y, zb + 0.05],
            0.11,
            0.11,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [x1, y, zb + 0.2],
            [24.0, y, zb + 0.2],
            0.1,
            0.12,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        for xx in [x1, x2, 24.0] {
            b.boxm(
                [xx - 0.22, y - 0.22, zb],
                [xx + 0.22, y + 0.22, zb + 0.14],
                "concrete_clean",
                0.02,
                None,
                None,
                "",
            );
            b.boxm(
                [xx - 0.15, y - 0.15, zb + 0.14],
                [xx + 0.15, y + 0.15, zb + 0.17],
                GD,
                0.0,
                None,
                None,
                "",
            );
        }
    }
    for z in [z1 - 0.25, 91.6, 88.4, z0, 81.6] {
        b.beam(
            [x2, ys[0] - 0.6, z],
            [x2, ys[n - 1] + 0.3, z],
            0.10,
            0.12,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [x1, ys[0], z],
            [x1, ys[n - 1], z],
            0.08,
            0.08,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for k in 0..(n - 1) {
        let a = ys[k];
        let c = ys[k + 1];
        for (zz0, zz1) in [(z1 - 0.25, 91.6), (91.6, 88.4), (88.4, z0), (z0, zb + 0.3)] {
            b.beam(
                [x2 + 0.06, a, zz0],
                [x2 + 0.06, c, zz1],
                0.055,
                0.055,
                GD,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
            b.beam(
                [x2 - 0.06, c, zz0],
                [x2 - 0.06, a, zz1],
                0.055,
                0.055,
                GD,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        b.beam(
            [x1, a, z0 - 0.1],
            [x1, c, zb + 0.3],
            0.06,
            0.06,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [x1, c, z1 - 0.3],
            [x2, a, 91.6],
            0.05,
            0.05,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for zc in [z0 - 0.15, 90.2] {
        if zc > 86.0 {
            grating(b, x1 + 0.15, ys[0], x2 - 0.6, ys[n - 1], zc, GD, 0.14);
        }
        rail(
            b,
            &[[x2 - 0.05, ys[0], zc], [x2 - 0.05, ys[n - 1], zc]],
            1.0,
            GD,
            1.6,
            0.022,
            2,
        );
    }
    // west catwalk on outriggers, flood lamps aimed back at the print
    let (zc, xw) = (83.5f32, 17.15f32);
    for y in arange(y0 + 0.1, y1 + 0.1, 1.16) {
        b.beam(
            [xw - 0.05, y, zc - 0.09],
            [x + 0.5, y, zc - 0.09],
            0.07,
            0.12,
            DK,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for xx in [xw, 18.3f32, x - 0.12] {
        b.beam(
            [xx, y0, zc - 0.03],
            [xx, y1, zc - 0.03],
            0.05,
            0.07,
            DK,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for y in arange(y0 + 0.7, y1, 2.32) {
        b.beam(
            [xw + 0.3, y, zc - 0.1],
            [x + 0.1, y, zc - 1.9],
            0.05,
            0.05,
            DK,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for xx in arange(xw + 0.1, x - 0.1, 0.16) {
        b.boxm(
            [xx - 0.003, y0, zc - 0.03],
            [xx + 0.003, y1, zc],
            GD,
            0.0,
            None,
            None,
            "yY",
        );
    }
    rail(b, &[[xw, y0, zc], [xw, y1, zc]], 1.0, DK, 2.32, 0.016, 2);
    for y in arange(y0 + 1.3, y1, 2.32) {
        b.tube(
            &[
                [xw, y, zc],
                [xw - 0.5, y, zc + 0.35],
                [xw - 0.75, y, zc + 0.7],
            ],
            0.025,
            DK,
            8,
            None,
            true,
            None,
        );
        let m = Mat4::t(xw - 0.8, y, zc + 0.78).mul(Mat4::r(38.0, 1));
        b.boxm(
            [-0.09, -0.3, -0.12],
            [0.14, 0.3, 0.12],
            DK,
            0.02,
            Some(m),
            None,
            "",
        );
        b.boxm(
            [0.14, -0.26, -0.09],
            [0.152, 0.26, 0.09],
            "glass_skylight",
            0.0,
            Some(m),
            None,
            "",
        );
        b.tube(
            &[
                [xw - 0.5, y, zc + 0.33],
                [xw - 0.1, y + 0.2, zc - 0.05],
                [xw - 0.02, y + 1.2, zc - 0.07],
            ],
            0.010,
            "rubber_black",
            6,
            None,
            true,
            None,
        );
    }
    ladder(
        b,
        [x1 + 0.5, ys[0] - 0.1, zb],
        [x1 + 0.5, ys[0] - 0.1, z1 + 0.6],
        [1.0, 0.0, 0.0],
        GD,
        0.42,
    );
    b.boxm(
        [20.6, -84.0 + 0.9, zb + 0.05],
        [21.5, -82.6, zb + 1.3],
        "metal_grey",
        0.03,
        None,
        None,
        "",
    );
    b.tube(
        &[
            [21.0, -82.6, zb + 0.9],
            [21.0, -81.0, zb + 0.3],
            [x1, -80.6, zb + 0.3],
            [x1 - 0.05, -80.6, z0],
        ],
        0.03,
        GD,
        8,
        None,
        true,
        None,
    );
}

/// Marquise da calçada: tábuas, caibros, calha, vigas, montantes e entulho.
pub fn canopy(b: &mut Builder) {
    let z = 9.0f32;
    let xw = |y: f32| -> f32 {
        if y < -11.5 {
            interp(y, &[-60.5, -11.5], &[13.7, 13.2])
        } else {
            interp(y, &[-11.5, -7.9], &[13.2, 17.9])
        }
    };
    let xe = |y: f32| -> f32 {
        if y < -14.0 {
            interp(y, &[-60.5, -41.3, -14.0], &[16.2, 17.75, 18.0])
        } else {
            18.45
        }
    };
    let mut y = -60.5f32;
    while y < -8.05 {
        let y2 = (y + 0.192).min(-7.92);
        let s = b.rng.random();
        let dz = 0.012 * b.rng.random();
        let cut = xw(y) + (xe(y) - xw(y)) * (0.3 + 0.4 * s);
        for (a, c) in [(xw(y), cut - 0.004), (cut + 0.004, xe(y))] {
            if c - a > 0.15 {
                b.boxm(
                    [a, y, z - 0.09],
                    [c, y2 - 0.012, z - 0.05 + dz],
                    "r2_boards",
                    0.0,
                    None,
                    None,
                    "z",
                );
            }
        }
        y += 0.192;
    }
    b.prism(&CAN, z - 0.13, z - 0.1, DK, true, true, true, None, None);
    let mut ys = vec![-60.3f32];
    ys.extend(arange(-57.3, -15.0, 2.83));
    ys.push(-12.1);
    for y in ys {
        b.boxm(
            [xw(y), y - 0.085, z - 0.05],
            [xe(y), y + 0.085, z + 0.07],
            "r2_boards",
            0.012,
            None,
            Some(0.97),
            "",
        );
        b.beam(
            [xw(y) + 0.1, y, z - 0.3],
            [xe(y), y, z - 0.3],
            0.12,
            0.30,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let w_: Vec<[f32; 2]> = [
        [16.2, -60.5],
        [13.7, -60.5],
        [13.2, -11.5],
        [17.9, -7.9],
        [18.5, -7.9],
    ]
    .iter()
    .rev()
    .copied()
    .collect();
    sweep(
        b,
        &w_,
        &rp(-0.14, 0.0, z - 0.55, z + 0.42),
        GD,
        false,
        None,
        0.007,
        0.0,
    );
    sweep(
        b,
        &w_,
        &rp(-0.18, 0.04, z + 0.42, z + 0.48),
        "metal_alu",
        false,
        Some(2.83),
        0.007,
        0.0,
    );
    sweep(
        b,
        &w_,
        &[
            [0.0, z - 0.35],
            [0.16, z - 0.35],
            [0.19, z - 0.16],
            [0.165, z - 0.16],
            [0.145, z - 0.32],
            [0.0, z - 0.32],
        ],
        GA,
        false,
        Some(2.83),
        0.007,
        0.0,
    );
    let e_ = [[16.2f32, -60.5f32], [17.75, -41.3], [18.0, -14.0]];
    sweep(
        b,
        &e_,
        &rp(-0.12, 0.0, z - 0.5, z + 0.34),
        GD,
        false,
        None,
        0.007,
        0.0,
    );
    sweep(
        b,
        &e_,
        &rp(-0.15, 0.03, z + 0.34, z + 0.39),
        "metal_alu",
        false,
        Some(2.83),
        0.007,
        0.0,
    );
    for y in arange(-13.6, -8.4, 0.22) {
        b.boxm(
            [17.75, y - 0.03, z - 0.04],
            [18.45, y + 0.03, z + 0.18],
            "metal_alu",
            0.0,
            None,
            None,
            "",
        );
    }
    for y in arange(-59.0, -11.0, 5.66) {
        for x in [xw(y) + 0.25, xe(y) - 0.25] {
            b.boxm(
                [x - 0.09, y - 0.09, 0.0],
                [x + 0.09, y + 0.09, z - 0.45],
                "metal_green",
                0.012,
                None,
                None,
                "",
            );
            b.boxm(
                [x - 0.2, y - 0.2, 0.0],
                [x + 0.2, y + 0.2, 0.05],
                DK,
                0.0,
                None,
                None,
                "",
            );
            b.beam(
                [x, y, 6.9],
                [x, y + 1.3, z - 0.45],
                0.07,
                0.07,
                "metal_green",
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
            b.beam(
                [x, y, 6.9],
                [x, y - 1.3, z - 0.45],
                0.07,
                0.07,
                "metal_green",
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        b.beam(
            [xe(y), y, z - 0.25],
            [xe(y) + 0.9, y, z - 0.25],
            0.09,
            0.09,
            GD,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.boxm(
            [xw(y) + 0.9, y - 0.12, z - 0.62],
            [xw(y) + 2.2, y + 0.12, z - 0.5],
            "metal_white",
            0.0,
            None,
            None,
            "",
        );
    }
    for k in 0..70 {
        let y = -60.0 + 51.0 * b.rng.random();
        let x = xw(y) + 0.3 + b.rng.random() * ((xe(y) - xw(y) - 0.7).max(0.3));
        let s = 0.05 + 0.12 * b.rng.random();
        let ang = 360.0 * b.rng.random();
        let m = Mat4::t(x, y, z - 0.035).mul(Mat4::r(ang, 2));
        b.boxm(
            [-s, -s * 0.6, 0.0],
            [s, s * 0.6, 0.03],
            ["plastic_white", "wood_plank", "metal_alu", "rubber_black"][k % 4],
            0.0,
            Some(m),
            None,
            "",
        );
    }
}

/// Detalhes integrais de telhado: chapas de reparo, mastiques, ralos, caixas e tubulações.
pub fn roof_detail(b: &mut Builder) {
    let j: [(f32, f32, f32, f32, f32, usize); 9] = [
        (46.8, -58.5, 75.9, -17.6, Z_REAR, 46),
        (30.1, -60.5, 45.8, -17.5, Z_GRAV, 12),
        (19.5, -82.9, 24.1, -62.8, Z_MAIN, 14),
        (28.9, -69.1, 38.6, -63.8, Z_ST, 9),
        (58.0, -73.0, 66.6, -60.9, Z_MID + 0.012, 9),
        (54.2, -73.0, 57.5, -60.0, 74.49, 6),
        (24.5, -34.2, 29.2, -25.2, 62.6, 9),
        (19.2, -61.4, 24.2, -49.9, 62.4, 6),
        (77.6, -36.9, 85.4, -17.5, 58.6, 8),
    ];
    for (x0, y0, x1, y1, z, n) in j {
        for k in 0..n {
            let (mut w, mut d) = if k % 2 == 1 {
                (0.7 + 2.6 * b.rng.random(), 0.7 + 1.6 * b.rng.random())
            } else {
                (0.5 + 0.9 * b.rng.random(), 1.5 + 3.5 * b.rng.random())
            };
            w = w.min((x1 - x0) * 0.6);
            d = d.min((y1 - y0) * 0.6);
            let x = x0 + w / 2.0 + b.rng.random() * (x1 - x0 - w);
            let y = y0 + d / 2.0 + b.rng.random() * (y1 - y0 - d);
            let h = 0.006 + 0.0016 * k as f32;
            let a = b.rng.normal(0.9);
            let mut m = Mat4::t(x, y, z).mul(Mat4::r(a, 2));
            let lim = a.to_radians().sin().abs() * w.max(d) / 2.0;
            if x - w / 2.0 - lim < x0 - 0.2 || x + w / 2.0 + lim > x1 + 0.2 {
                m = Mat4::t(x, y, z);
            }
            b.boxm(
                [-w / 2.0, -d / 2.0, 0.0],
                [w / 2.0, d / 2.0, h],
                [
                    "roof_silver",
                    "roof_membrane_grey",
                    "roof_silver",
                    "stucco_white_dirty",
                ][k % 4],
                0.0,
                Some(m),
                None,
                "z",
            );
            for s in [-1.0f32, 1.0] {
                b.boxm(
                    [-w / 2.0 - 0.03, s * d / 2.0 - 0.03, h],
                    [w / 2.0 + 0.03, s * d / 2.0 + 0.03, h + 0.004],
                    if k % 3 == 0 {
                        "rubber_black"
                    } else {
                        "roof_membrane_grey"
                    },
                    0.0,
                    Some(m),
                    None,
                    "z",
                );
            }
        }
        for _ in 0..(n / 2).max(2) {
            let qx = x0 + 0.4 + b.rng.random() * (x1 - x0 - 0.8);
            let qy = y0 + 0.4 + b.rng.random() * (y1 - y0 - 0.8);
            let mut q = [qx, qy];
            let mut a = [0.0f32, 90.0][b.rng.choice(2)] + b.rng.normal(12.0);
            for _ in 0..5 {
                let l = 0.25 + 0.5 * b.rng.random();
                let e = [
                    q[0] + l * a.to_radians().cos(),
                    q[1] + l * a.to_radians().sin(),
                ];
                a += b.rng.normal(22.0);
                if !(x0 < e[0] && e[0] < x1 && y0 < e[1] && e[1] < y1) {
                    break;
                }
                let ww = 0.035 + 0.03 * b.rng.random();
                let zz = z + 0.014 + 0.0016 * n as f32;
                b.beam(
                    [q[0], q[1], zz],
                    [e[0], e[1], zz],
                    ww,
                    0.012,
                    "rubber_black",
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
                q = e;
            }
        }
        for _ in 0..(n / 7).max(1) {
            let x = x0 + 0.8 + b.rng.random() * (x1 - x0 - 1.6);
            let y = y0 + 0.8 + b.rng.random() * (y1 - y0 - 1.6);
            b.cyl(
                [x, y, z],
                [x, y, z + 0.03],
                0.24,
                GD,
                20,
                None,
                true,
                None,
                true,
            );
            b.cyl(
                [x, y, z + 0.03],
                [x, y, z + 0.12],
                0.13,
                RD,
                12,
                Some(0.06),
                true,
                None,
                true,
            );
            for t in 0..6 {
                let tf = t as f32;
                b.beam(
                    [x + 0.13 * tf.cos(), y + 0.13 * tf.sin(), z + 0.03],
                    [x, y, z + 0.15],
                    0.015,
                    0.015,
                    RD,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
        for _ in 0..(n / 4) {
            let x = x0 + 0.6 + b.rng.random() * (x1 - x0 - 1.2);
            let y = y0 + 0.6 + b.rng.random() * (y1 - y0 - 1.2);
            b.boxm(
                [x - 0.12, y - 0.12, z],
                [x + 0.12, y + 0.12, z + 0.1],
                GD,
                0.01,
                None,
                None,
                "",
            );
            let ztop = z + 0.28 + 0.06 * b.rng.random();
            b.cyl(
                [x, y, z + 0.1],
                [x, y, ztop],
                0.035,
                RD,
                10,
                None,
                true,
                None,
                true,
            );
        }
    }
    let runs: [(&[[f32; 3]], f32, f32, &str); 7] = [
        (
            &[[75.5, -58.0, 0.0], [75.2, -18.2, 0.0], [47.2, -18.2, 0.0]],
            Z_REAR,
            0.06,
            GD,
        ),
        (
            &[[75.25, -58.0, 0.0], [74.95, -18.5, 0.0], [47.2, -18.5, 0.0]],
            Z_REAR,
            0.035,
            RD,
        ),
        (&[[46.9, -55.0, 0.0], [46.9, -19.0, 0.0]], Z_REAR, 0.05, GA),
        (&[[45.6, -60.0, 0.0], [45.6, -18.0, 0.0]], Z_GRAV, 0.07, RD),
        (&[[19.5, -82.5, 0.0], [19.5, -63.0, 0.0]], Z_MAIN, 0.05, GD),
        (
            &[[29.1, -69.0, 0.0], [29.1, -64.0, 0.0], [38.4, -64.0, 0.0]],
            Z_ST,
            0.04,
            GD,
        ),
        (&[[57.2, -84.0, 0.0], [57.2, -60.3, 0.0]], 74.49, 0.05, RD),
    ];
    for (pts, z, rd, mt) in runs {
        let p: Vec<V3> = pts.iter().map(|q| [q[0], q[1], z + 0.1 + rd]).collect();
        b.tube(&p, rd, mt, 10, None, true, None);
        for pair in p.windows(2) {
            let (a, c) = (pair[0], pair[1]);
            let l = len(sub(c, a));
            let n = ((l / 1.9) as i32).max(1) as usize;
            let u = mul(sub(c, a), 1.0 / l);
            let v = [-u[1], u[0], 0.0];
            for k in 0..n {
                let q = add(a, mul(sub(c, a), (k as f32 + 0.5) / n as f32));
                b.beam(
                    sub(sub(q, mul(v, 0.16)), [0.0, 0.0, rd + 0.05]),
                    sub(add(q, mul(v, 0.16)), [0.0, 0.0, rd + 0.05]),
                    0.1,
                    0.1,
                    "wood_plank",
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
                b.beam(
                    sub(q, mul(u, 0.02)),
                    add(q, mul(u, 0.02)),
                    rd * 2.3,
                    rd * 2.3,
                    GA,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
    }
}

/// Condutores, tubulações de queda, suportes e grelhas na fachada da rua.
pub fn wall_services(b: &mut Builder) {
    for (x, y, z0, z1) in [
        (18.30f32, -62.4f32, 47.3f32, 78.2f32),
        (16.44, -62.0, 8.0, 47.2),
        (19.05, -33.6, 8.0, 44.8),
        (16.95, -55.9, 8.0, 37.4),
        (18.22, -73.1, 47.3, 78.0),
    ] {
        b.cyl(
            [x - 0.09, y, z0],
            [x - 0.09, y, z1],
            0.075,
            GD,
            12,
            None,
            true,
            None,
            true,
        );
        b.boxm(
            [x - 0.24, y - 0.16, z1 - 0.1],
            [x + 0.02, y + 0.16, z1 + 0.25],
            GD,
            0.02,
            None,
            None,
            "",
        );
        for z in arange(z0 + 1.5, z1, 2.6) {
            b.boxm(
                [x - 0.19, y - 0.11, z],
                [x + 0.05, y + 0.11, z + 0.05],
                RD,
                0.0,
                None,
                None,
                "",
            );
        }
    }
    for (y, z0, z1) in [(-69.7f32, 49.0f32, 77.5f32), (-80.6, 52.0, 77.5)] {
        b.tube(
            &[
                [18.29, y, z0],
                [18.29, y, z1 - 8.0],
                [18.29, y + 0.6, z1 - 7.4],
                [18.29, y + 0.6, z1],
            ],
            0.022,
            "rubber_black",
            6,
            None,
            true,
            None,
        );
    }
    for y in [-66.0f32, -71.3, -78.0] {
        b.tube(
            &[[18.3, y, 77.2], [18.05, y, 77.2], [18.05, y - 0.3, 70.0]],
            0.02,
            DK,
            6,
            None,
            true,
            None,
        );
    }
}

fn weighted_choice(r: &mut Rng, probs: &[f32]) -> usize {
    let u = r.random();
    let mut acc = 0.0f32;
    for (i, &p) in probs.iter().enumerate() {
        acc += p;
        if u < acc {
            return i;
        }
    }
    probs.len().saturating_sub(1)
}

fn nearest_vertical(mats: &[Mat4], target: [f32; 3]) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, m) in mats.iter().enumerate() {
        let p = [m.0[3], m.0[7], m.0[11]];
        let d = (p[0] - target[0]).abs() + (p[1] - target[1]).abs() + (p[2] - target[2]).abs();
        if best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// Gera a coleção `r2` (objetos-base e lotes de instância) sem expandir.
pub fn build_collection(_params: &Value, _seed: i64) -> Collection {
    let mut c = collection("r2");
    let mut w = ShellW::default();

    let mut m = Builder::new("r2shell");
    shell(&mut m, &mut w);
    wall_services(&mut m);
    m.obj("r2_shell", &mut c, None);

    let mut p = Builder::new("r2plant");
    plant_block(&mut p, &mut w);
    panel_roofs(&mut p);
    roof_detail(&mut p);
    p.obj("r2_plant", &mut c, None);

    let mut s = Builder::new("r2steel");
    steel(&mut s);
    junk_deck(&mut s);
    s.obj("r2_steel", &mut c, None);

    let mut q = Builder::new("r2pit");
    pit_machinery(&mut q);
    q.obj("r2_pit", &mut c, None);

    let mut bs = Builder::new("r2bb");
    let mut bf = Builder::new("r2face");
    billboard(&mut bs, &mut bf);
    bs.obj("r2_billboard_steel", &mut c, None);
    bf.obj("r2_billboard_face", &mut c, None);

    let mut k = Builder::new("r2canopy");
    canopy(&mut k);
    k.obj("r2_canopy", &mut c, None);

    let mut r = rng("r2win");
    let ac_mats = [
        "plastic_white",
        "metal_grey",
        "metal_white",
        "plastic_white",
    ];
    let ac: Vec<Arc<Mesh>> = ac_mats
        .iter()
        .enumerate()
        .map(|(i, n)| Arc::new(ac_mesh(i, n)))
        .collect();
    let mut a_mats: Vec<Mat4> = Vec::new();
    for (key, ww, hh, br) in [
        ("tan", 1.05f32, 1.8f32, BR),
        ("upper", 1.1, 1.85, BR),
        ("south", 1.5, 2.0, BR2),
    ] {
        let m_mats: Vec<Mat4> = match key {
            "tan" => w.tan.clone(),
            "upper" => w.upper.clone(),
            _ => w.south.clone(),
        };
        let styles = [
            ("metal_dark", 0),
            ("metal_grey", 0),
            ("metal_green", 1),
            ("metal_dark", 2),
            ("metal_grey", 3),
            ("plastic_white", 0),
        ];
        let ms: Vec<Arc<Mesh>> = styles
            .iter()
            .enumerate()
            .map(|(i, (fr, st))| {
                Arc::new(window_mesh(&format!("r2w_{}", key), ww, hh, br, fr, *st, i))
            })
            .collect();
        let probs = [0.30f32, 0.24, 0.12, 0.14, 0.10, 0.10];
        let which: Vec<usize> = (0..m_mats.len())
            .map(|_| weighted_choice(&mut r, &probs))
            .collect();
        instances(
            &format!("r2_win_{}", key),
            &ms,
            &m_mats,
            &mut c,
            Some(&which),
        );
        for mm in &m_mats {
            let rv = r.random();
            if rv < 0.035 && mm.0[11] > 9.0 {
                a_mats.push(mm.mul(Mat4::t(0.0, 0.0, 0.06)));
            }
        }
    }
    let fixed = [
        [18.35f32, -65.0f32, 55.6f32],
        [18.35, -70.7, 65.3],
        [18.35, -75.5, 63.8],
        [18.35, -66.7, 58.8],
    ];
    for f in fixed {
        if let Some(i) = nearest_vertical(&w.upper, f) {
            a_mats.push(w.upper[i].mul(Mat4::t(0.0, 0.0, 0.06)));
        }
    }
    if let Some(i) = nearest_vertical(&w.south, [20.6, -84.0, 70.5]) {
        a_mats.push(
            w.south[i]
                .mul(Mat4::t(0.0, 0.0, 0.06))
                .mul(Mat4::s(1.35, 1.35, 1.35)),
        );
    }
    instances("r2_ac", &ac, &a_mats, &mut c, None);
    c
}

/// Contrato de `assets::build`: todas as partes da coleção `r2` com instâncias
/// expandidas (equivale a `Collection::to_parts`).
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
    fn sweep_e_parapet_geram_geometria_e_materiais_do_registry() {
        let mut b = Builder::new("t");
        parapet(
            &mut b,
            &[[0.0, 0.0], [10.0, 0.0], [10.0, 6.0]],
            10.0,
            0.8,
            0.3,
            BR,
            LS,
            false,
            0.05,
            0.1,
            1.15,
        );
        let m = b.mesh("t");
        assert!(m.ntris() > 100);
        for s in &m.slots {
            assert!(material::has(s), "material {s} fora do registry");
        }
        let (lo, hi) = m.bounds();
        assert!(lo[0].abs() < 1e-4 && hi[0] > 10.0, "lo={lo:?} hi={hi:?}");
        assert!(
            (lo[2] - 10.0).abs() < 0.01 && hi[2] > 10.89,
            "lo={lo:?} hi={hi:?}"
        );
    }

    #[test]
    fn malhas_unitarias_batem_com_a_referencia_do_python() {
        // Contagens do Blender/Python (seed 0): estilos 0..5 das janelas e ACs.
        let ms: Vec<Mesh> = [
            ("metal_dark", 0),
            ("metal_grey", 0),
            ("metal_green", 1),
            ("metal_dark", 2),
            ("metal_grey", 3),
            ("plastic_white", 0),
        ]
        .iter()
        .enumerate()
        .map(|(i, (fr, st))| window_mesh("r2w_tan", 1.05, 1.8, BR, fr, *st, i))
        .collect();
        let expected_tris = [506usize, 506, 506, 506, 508, 506];
        let expected_verts = [500usize, 500, 500, 500, 504, 500];
        let expected_faces = [285usize, 285, 285, 285, 286, 285];
        for (i, m) in ms.iter().enumerate() {
            assert_eq!(m.ntris(), expected_tris[i], "janela {i}");
            assert_eq!(m.verts.len(), expected_verts[i], "janela {i}");
            assert_eq!(m.faces.len(), expected_faces[i], "janela {i}");
            let (lo, hi) = m.bounds();
            assert!(lo.iter().chain(hi.iter()).all(|v| v.is_finite()));
        }
        let ac = ac_mesh(0, "plastic_white");
        // referência Python (seed 0): 424 tris, 320 vértices, 220 faces
        assert!(ac.ntris() > 380 && ac.ntris() < 480, "ac: {}", ac.ntris());
        assert_eq!(ac.verts.len(), 320);
        assert_eq!(ac.faces.len(), 220);
        for s in &ac.slots {
            assert!(material::has(s));
        }
    }

    #[test]
    fn build_e_deterministico_com_materiais_registrados() {
        let a = build(&json!({}), 0);
        let b = build(&json!({}), 0);
        assert_eq!(a.len(), b.len());
        assert_eq!(stats(&a), stats(&b));
        assert!(a.len() > 600, "parts: {}", a.len());
        let mut mats = BTreeSet::new();
        for (pa, pb) in a.iter().zip(b.iter()) {
            assert_eq!(pa.name, pb.name);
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
        // peças-base presentes e contagens de triângulos dos MBs (referência Python)
        let by_name = |n: &str| {
            a.iter()
                .find(|p| p.name == n)
                .unwrap_or_else(|| panic!("peça {n} ausente"))
        };
        // Referência do Python/Blender (seed 0). O RNG do crate é SplitMix64,
        // não o PCG64 do numpy: em `shell`/`plant` o ramo aleatório de escupidores
        // e de linhas de mastique pode variar em poucos blocos; o restante bate
        // exatamente. As janelas (591) e os vãos são geométricos e fixos.
        let win_count = a.iter().filter(|p| p.name.starts_with("r2_win_")).count();
        assert_eq!(win_count, 591, "janelas: referência Python 256+255+80");
        let ac_count = a.iter().filter(|p| p.name.starts_with("r2_ac_")).count();
        assert!(
            (18..=28).contains(&ac_count),
            "ACs: {ac_count} (referência Python ~23)"
        );
        let shell_p = by_name("r2_shell");
        assert!(
            (shell_p.mesh.verts.len() as i64 - 20148).abs() <= 64
                && (shell_p.mesh.faces.len() as i64 - 6495).abs() <= 48
                && (shell_p.mesh.ntris() as i64 - 13566).abs() <= 96,
            "shell diverge demais do Python: v={} f={} t={}",
            shell_p.mesh.verts.len(),
            shell_p.mesh.faces.len(),
            shell_p.mesh.ntris()
        );
        let plant_p = by_name("r2_plant");
        assert!(
            (plant_p.mesh.verts.len() as i64 - 30256).abs() <= 32
                && (plant_p.mesh.faces.len() as i64 - 13245).abs() <= 24
                && (plant_p.mesh.ntris() as i64 - 27878).abs() <= 48,
            "plant diverge demais do Python: v={} f={} t={}",
            plant_p.mesh.verts.len(),
            plant_p.mesh.faces.len(),
            plant_p.mesh.ntris()
        );
        let steel_p = by_name("r2_steel");
        assert_eq!(
            (
                steel_p.mesh.verts.len(),
                steel_p.mesh.faces.len(),
                steel_p.mesh.ntris()
            ),
            (17684, 8380, 17604),
            "steel deve bater exatamente com o Python"
        );
        let pit_p = by_name("r2_pit");
        assert_eq!(
            (
                pit_p.mesh.verts.len(),
                pit_p.mesh.faces.len(),
                pit_p.mesh.ntris()
            ),
            (9432, 3144, 7328),
            "pit deve bater exatamente com o Python"
        );
        let face_p = by_name("r2_billboard_face");
        assert_eq!(
            (
                face_p.mesh.verts.len(),
                face_p.mesh.faces.len(),
                face_p.mesh.ntris()
            ),
            (500, 295, 558),
            "face do outdoor deve bater com o Python"
        );
        let bb_p = by_name("r2_billboard_steel");
        assert_eq!(
            (
                bb_p.mesh.verts.len(),
                bb_p.mesh.faces.len(),
                bb_p.mesh.ntris()
            ),
            (11284, 4724, 9840),
            "estrutura do outdoor deve bater com o Python"
        );
        let can_p = by_name("r2_canopy");
        assert_eq!(
            (
                can_p.mesh.verts.len(),
                can_p.mesh.faces.len(),
                can_p.mesh.ntris()
            ),
            (9182, 5167, 10132),
            "marquise deve bater com o Python"
        );
        // bounds do conjunto (mundo R2: x 16..54, y -97..-7, z 0..96)
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &a {
            let (ql, qh) = p.mesh.bounds();
            for i in 0..3 {
                lo[i] = lo[i].min(ql[i]);
                hi[i] = hi[i].max(qh[i]);
            }
        }
        assert!(lo[0] > 13.0 && lo[0] < 17.0, "lo={lo:?}");
        assert!(hi[0] > 84.0 && hi[0] < 87.0, "hi={hi:?}");
        assert!(lo[1] > -100.0 && lo[1] < -90.0, "lo={lo:?}");
        assert!(hi[1] > -10.0 && hi[1] < -5.0, "hi={hi:?}");
        assert!(lo[2] > -0.01 && lo[2] < 1.0, "lo={lo:?}");
        assert!(hi[2] > 94.0 && hi[2] < 97.0, "hi={hi:?}");
        // materiais r2 específicos usados
        for m in ["r2_billboard", "r2_boards", "r2_cream"] {
            assert!(mats.contains(m), "material {m} não usado");
        }
        // determinismo não depende do seed do contrato (o script tem seeds fixas)
        let c = build(&json!({}), 7);
        assert_eq!(stats(&a), stats(&c));
        assert_eq!(a[0].mesh.verts, c[0].mesh.verts);
    }
}
