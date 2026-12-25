//! Port fiel de `source/assets/traffic.py`.
//!
//! Cobertura: paths (`Path`, `_ss`, `lane`, `street`, `turn`, todos os `PATHS`), elenco fixo
//! (`CAST`, `PARKED`, cores/`METAL`), modelo IDM com pré-roll (`Car`, `s_of`, `stops`,
//! `simulate`), poses suavizadas (`poses`), footprints, overlaps/`check`, `placement`, e o lado
//! de animação de `build()` (`_curve`, `_spring`, `_blink`, root/body/wheels/brake/indicator).
//!
//! Como o render ainda não anima objetos, a simulação é exposta como dados determinísticos
//! ([`poses`], [`footprints`], [`check`], [`placement`], [`keyframes`]) e [`build`] posiciona os
//! veículos nas ruas exatamente como o script, num frame escolhido (`frame`, padrão 120 = REF):
//! carroceria com yaw/pitch/roll/bounce e rodas com steer/spin do frame.
//!
//! API para a futura animação: [`keyframes`] devolve, por veículo, curvas por frame (0..=241) de
//! posição/yaw do root, rotação X/Y e bounce do corpo, freio, indicador (pass_index), steer/spin
//! das rodas e se é veículo de duas rodas. [`Poses`] guarda também os arrays completos (pré-roll
//! incluso) usados para gerar as curvas. [`footprints`] devolve as caixas orientadas de todos os
//! veículos (incluindo estacionados) para o módulo de pessoas.

use crate::assets::vehicles::{self, VehicleRig};
use crate::math::*;
use crate::mesh::Part;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;
use std::sync::{Mutex, OnceLock};

pub const FPS: f64 = 24.0;
pub const F0: i32 = 0;
pub const F1: i32 = 241;
pub const PRE: i32 = 36;
pub const REF: i32 = 120;
pub const RED_B: i32 = 92;
pub const GREEN_B: i32 = 118;
pub const LINE_NB_B: f64 = 66.4;
pub const LINE_SB_B: f64 = 97.7;
pub const LINE_A: f64 = -23.5;

fn linspace_f64(a: f64, b: f64, n: usize) -> Vec<f64> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![a];
    }
    (0..n)
        .map(|i| a + (b - a) * i as f64 / (n - 1) as f64)
        .collect()
}

fn arange_f64(a: f64, b: f64, step: f64) -> Vec<f64> {
    let mut out = Vec::new();
    let mut i = 0i64;
    loop {
        let v = a + i as f64 * step;
        if v >= b - 1e-12 {
            break;
        }
        out.push(v);
        i += 1;
    }
    out
}

// =====================================================================================
// Paths
// =====================================================================================

/// `Path` do Python: polilinha reamostrada a cada 0.25 m com interpolação linear.
#[derive(Clone, Debug)]
pub struct Path {
    pub s: Vec<f64>,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub n: usize,
}

fn interp_np(q: f64, xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len();
    if n == 0 {
        return 0.0;
    }
    if q <= xs[0] {
        return ys[0];
    }
    if q >= xs[n - 1] {
        return ys[n - 1];
    }
    let idx = xs.partition_point(|&v| v <= q).saturating_sub(1);
    let idx = idx.min(n - 2);
    let t = (q - xs[idx]) / (xs[idx + 1] - xs[idx]);
    ys[idx] + (ys[idx + 1] - ys[idx]) * t
}

impl Path {
    pub fn new(pts: &[(f64, f64)]) -> Path {
        let n0 = pts.len();
        let mut s0 = vec![0.0; n0];
        for i in 1..n0 {
            s0[i] = s0[i - 1] + (pts[i].0 - pts[i - 1].0).hypot(pts[i].1 - pts[i - 1].1);
        }
        let total = *s0.last().unwrap_or(&0.0);
        let count = if total <= 0.0 {
            1
        } else {
            (((total - 1e-12) / 0.25).ceil() as usize).max(1)
        };
        let mut s = Vec::with_capacity(count);
        let mut x = Vec::with_capacity(count);
        let mut y = Vec::with_capacity(count);
        for i in 0..count {
            let k = i as f64 * 0.25;
            if k >= total - 1e-12 && i > 0 {
                break;
            }
            s.push(k);
            let xs: Vec<f64> = pts.iter().map(|p| p.0).collect();
            let ys: Vec<f64> = pts.iter().map(|p| p.1).collect();
            x.push(interp_np(k, &s0, &xs));
            y.push(interp_np(k, &s0, &ys));
        }
        let n = s.len();
        Path { s, x, y, n }
    }
    pub fn at(&self, sv: f64) -> (f64, f64) {
        if self.n == 0 {
            return (0.0, 0.0);
        }
        if self.n == 1 {
            return (self.x[0], self.y[0]);
        }
        let q = (sv / 0.25).clamp(0.0, self.n as f64 - 1.001);
        let i = (q.floor() as usize).min(self.n - 2);
        let t = q - i as f64;
        (
            self.x[i] * (1.0 - t) + self.x[i + 1] * t,
            self.y[i] * (1.0 - t) + self.y[i + 1] * t,
        )
    }
    pub fn at_arr(&self, sv: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let mut xs = Vec::with_capacity(sv.len());
        let mut ys = Vec::with_capacity(sv.len());
        for &q in sv {
            let (a, b) = self.at(q);
            xs.push(a);
            ys.push(b);
        }
        (xs, ys)
    }
    pub fn s_at_x(&self, x: f64) -> f64 {
        let mut best = 0usize;
        let mut bd = f64::INFINITY;
        for (i, &v) in self.x.iter().enumerate() {
            let d = (v - x).abs();
            if d < bd {
                bd = d;
                best = i;
            }
        }
        self.s[best]
    }
    pub fn s_at_y(&self, y: f64) -> f64 {
        let mut best = 0usize;
        let mut bd = f64::INFINITY;
        for (i, &v) in self.y.iter().enumerate() {
            let d = (v - y).abs();
            if d < bd {
                bd = d;
                best = i;
            }
        }
        self.s[best]
    }
}

fn ss(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (6.0 * t - 15.0) + 10.0)
}

/// `lane(pts, rev=False, a=-330, b=400)`.
fn lane(pts: &[(f64, f64, f64, f64)], rev: bool, a: f64, b: f64) -> Path {
    let mut y = Vec::new();
    let mut i = 0i64;
    loop {
        let yy = a + i as f64 * 0.25;
        if yy >= b - 1e-12 {
            break;
        }
        y.push(yy);
        i += 1;
    }
    let mut x = vec![pts[0].1; y.len()];
    for &(y0, xa, y1, xb) in pts {
        for (idx, &yy) in y.iter().enumerate() {
            if yy > y0 {
                x[idx] = xa + (xb - xa) * ss((yy - y0) / (y1 - y0));
            }
        }
    }
    let mut p: Vec<(f64, f64)> = x.into_iter().zip(y).collect();
    if rev {
        p.reverse();
    }
    Path::new(&p)
}

/// `street(y, rev=False, a=-190, b=160)`.
fn street(y: f64, rev: bool, a: f64, b: f64) -> Path {
    let mut x = Vec::new();
    let mut i = 0i64;
    loop {
        let xx = a + i as f64 * 0.25;
        if xx >= b - 1e-12 {
            break;
        }
        x.push(xx);
        i += 1;
    }
    let mut p: Vec<(f64, f64)> = x.into_iter().map(|xx| (xx, y)).collect();
    if rev {
        p.reverse();
    }
    Path::new(&p)
}

fn unwrap_vec(h: &[f64]) -> Vec<f64> {
    let mut out = Vec::with_capacity(h.len());
    if h.is_empty() {
        return out;
    }
    let mut prev = h[0];
    out.push(prev);
    for &v in &h[1..] {
        let mut d = v - prev;
        while d > PI {
            d -= 2.0 * PI;
        }
        while d < -PI {
            d += 2.0 * PI;
        }
        prev = prev + d;
        out.push(prev);
    }
    out
}

/// `turn(legs, rad)`: polilinha com cantos arredondados por blend quíntico de heading.
pub fn turn(legs: &[(f64, f64)], rad: f64) -> Path {
    let p = legs;
    let mut out: Vec<(f64, f64)> = vec![p[0]];
    for k in 1..p.len() - 1 {
        let ux0 = p[k].0 - p[k - 1].0;
        let uy0 = p[k].1 - p[k - 1].1;
        let lu = ux0.hypot(uy0);
        let wx0 = p[k + 1].0 - p[k].0;
        let wy0 = p[k + 1].1 - p[k].1;
        let lw = wx0.hypot(wy0);
        let u = [ux0 / lu, uy0 / lu];
        let w = [wx0 / lw, wy0 / lw];
        let h0 = u[1].atan2(u[0]);
        let h1 = w[1].atan2(w[0]);
        let dh = (h1 - h0 + PI).rem_euclid(2.0 * PI) - PI;
        let n = 120usize;
        let ts = linspace_f64(0.0, 1.0, n + 1);
        let mut d: Vec<[f64; 2]> = Vec::with_capacity(n + 1);
        for &t in &ts {
            let h = h0 + dh * (3.0 * t * t - 2.0 * t * t * t);
            d.push([h.cos(), h.sin()]);
        }
        let mut c = vec![[0.0f64, 0.0]; n + 1];
        for i in 0..n {
            let mx = (d[i + 1][0] + d[i][0]) * 0.5;
            let my = (d[i + 1][1] + d[i][1]) * 0.5;
            c[i + 1][0] = c[i][0] + mx / n as f64;
            c[i + 1][1] = c[i][1] + my / n as f64;
        }
        // solve [[u0, w0], [u1, w1]] * cc = C[-1]
        let det = u[0] * w[1] - w[0] * u[1];
        let cn = c[n];
        let cc0 = (cn[0] * w[1] - w[0] * cn[1]) / det;
        let cc1 = (u[0] * cn[1] - cn[0] * u[1]) / det;
        let cm = (cc0 + cc1) * 0.5;
        let l = rad / cm;
        for ci in &c {
            out.push((
                p[k].0 - u[0] * cc0 * l + ci[0] * l,
                p[k].1 - u[1] * cc0 * l + ci[1] * l,
            ));
        }
    }
    out.push(*p.last().unwrap());
    Path::new(&out)
}

/// Todos os caminhos de `PATHS` do Python (mesmos nomes e definições).
pub fn paths() -> &'static HashMap<&'static str, Path> {
    static PATHS: OnceLock<HashMap<&'static str, Path>> = OnceLock::new();
    PATHS.get_or_init(|| {
        let mut m = HashMap::new();
        m.insert(
            "N1",
            lane(
                &[(-22.0, -2.45, 12.0, -3.6), (72.0, -3.6, 100.0, -3.8)],
                false,
                -330.0,
                400.0,
            ),
        );
        m.insert(
            "N2",
            lane(
                &[(-22.0, 1.55, 12.0, 0.25), (72.0, 0.25, 104.0, 0.9)],
                false,
                -330.0,
                400.0,
            ),
        );
        m.insert(
            "N3",
            lane(
                &[(-17.0, 1.55, 13.0, 4.65), (72.0, 4.65, 102.0, 4.1)],
                false,
                -330.0,
                400.0,
            ),
        );
        m.insert(
            "N12",
            lane(
                &[
                    (-70.0, -2.45, -38.0, 1.55),
                    (-22.0, 1.55, 12.0, 0.25),
                    (72.0, 0.25, 104.0, 0.9),
                ],
                false,
                -330.0,
                400.0,
            ),
        );
        m.insert(
            "N21",
            lane(
                &[(10.0, 0.25, 42.0, -3.6), (72.0, -3.6, 100.0, -3.8)],
                false,
                -330.0,
                400.0,
            ),
        );
        m.insert(
            "NR",
            turn(&[(1.55, -330.0), (1.55, -8.9), (160.0, -8.9)], 8.5),
        );
        m.insert(
            "NP",
            turn(
                &[
                    (8.6, -29.1),
                    (4.05, -25.61),
                    (4.75, -8.0),
                    (4.65, 13.0),
                    (4.65, 72.0),
                    (4.1, 102.0),
                    (4.1, 400.0),
                ],
                4.5,
            ),
        );
        m.insert(
            "S1",
            lane(
                &[(-22.0, -10.6, 0.0, -10.75), (72.0, -10.75, 98.0, -11.1)],
                true,
                -330.0,
                400.0,
            ),
        );
        m.insert(
            "S2",
            lane(
                &[(-24.0, -6.6, 6.0, -7.35), (72.0, -7.35, 98.0, -7.6)],
                true,
                -330.0,
                400.0,
            ),
        );
        m.insert(
            "S21",
            lane(
                &[
                    (-62.0, -10.6, -30.0, -6.6),
                    (-24.0, -6.6, 6.0, -7.35),
                    (72.0, -7.35, 98.0, -7.6),
                ],
                true,
                -330.0,
                400.0,
            ),
        );
        m.insert(
            "CN",
            lane(&[(-24.0, -4.55, 8.0, -5.5)], false, -330.0, 400.0),
        );
        m.insert(
            "CR",
            lane(
                &[(-26.0, 3.15, 4.0, 6.75), (70.0, 6.75, 100.0, 6.8)],
                false,
                -330.0,
                400.0,
            ),
        );
        m.insert("A1", street(-2.45, false, -190.0, 160.0));
        m.insert("A2", street(-5.55, false, -190.0, 160.0));
        m.insert("A3", street(-8.7, false, -190.0, 160.0));
        m.insert(
            "AR",
            turn(&[(-190.0, -8.7), (-10.6, -8.7), (-10.6, -330.0)], 5.6),
        );
        m.insert("E1", street(76.4, false, -190.0, 160.0));
        m.insert("E2", street(81.5, false, -190.0, 160.0));
        m.insert("W1", street(88.1, true, -190.0, 160.0));
        m.insert("W2", street(93.0, true, -190.0, 160.0));
        m.insert(
            "BR",
            turn(
                &[
                    (-190.0, 76.4),
                    (-10.75, 76.4),
                    (-10.75, 0.0),
                    (-10.6, -22.0),
                    (-10.6, -330.0),
                ],
                5.2,
            ),
        );
        m
    })
}

fn path_of(name: &str) -> &'static Path {
    paths().get(name).expect("path do traffic.py")
}

// =====================================================================================
// DIM, CAST, PARKED
// =====================================================================================

/// Dimensões do traffic.py: (comprimento, largura, eixo dianteiro, eixo traseiro).
pub fn dim(kind: &str) -> Option<(f64, f64, f64, f64)> {
    Some(match kind {
        "sedan" => (5.06, 1.92, 1.46, -1.36),
        "taxi" => (5.06, 1.92, 1.46, -1.36),
        "hatch" => (4.28, 1.84, 1.22, -1.28),
        "suv" => (4.90, 1.96, 1.45, -1.36),
        "taxi_suv" => (4.90, 1.96, 1.45, -1.36),
        "minivan" => (5.18, 2.0, 1.55, -1.50),
        "police" => (4.96, 1.96, 1.45, -1.36),
        "pickup" => (6.02, 2.08, 1.92, -1.75),
        "van" => (5.98, 2.08, 1.95, -1.55),
        "box" => (7.95, 2.50, 2.97, -2.15),
        "cargo" => (11.3, 2.64, 4.67, -3.40),
        "bus" => (12.9, 2.62, 3.55, -2.75),
        "school" => (11.9, 2.52, 4.72, -3.10),
        "moto" => (2.1, 0.85, 0.72, -0.70),
        "cycle" => (1.75, 0.64, 0.52, -0.50),
        _ => return None,
    })
}

const WH: [f64; 3] = [0.74, 0.74, 0.72];
const PE: [f64; 3] = [0.62, 0.60, 0.55];
const SI: [f64; 3] = [0.48, 0.49, 0.50];
const GR: [f64; 3] = [0.20, 0.21, 0.22];
const CH: [f64; 3] = [0.040, 0.043, 0.048];
const BK: [f64; 3] = [0.0045, 0.0045, 0.0055];
const RE: [f64; 3] = [0.37, 0.012, 0.009];
const BL: [f64; 3] = [0.014, 0.046, 0.17];
const NV: [f64; 3] = [0.012, 0.022, 0.06];
const BG: [f64; 3] = [0.36, 0.30, 0.22];
const GN: [f64; 3] = [0.02, 0.07, 0.045];
const YE: [f64; 3] = [0.76, 0.285, 0.003];
const OR: [f64; 3] = [0.74, 0.185, 0.003];
const SCHOOL_COL: [f64; 3] = [0.76, 0.24, 0.004];

fn metal_of(col: [f64; 3]) -> f64 {
    let entries: [([f64; 3], f64); 9] = [
        (PE, 0.3),
        (SI, 0.9),
        (GR, 0.8),
        (CH, 0.7),
        (BK, 0.25),
        (BL, 0.6),
        (NV, 0.6),
        (BG, 0.8),
        (GN, 0.5),
    ];
    for (c, m) in entries {
        if (c[0] - col[0]).abs() < 1e-9
            && (c[1] - col[1]).abs() < 1e-9
            && (c[2] - col[2]).abs() < 1e-9
        {
            return m;
        }
    }
    0.0
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CastOptions {
    pub go: Option<f64>,
    pub init: Option<f64>,
    pub ind: Option<i32>,
    pub vt: Option<f64>,
    pub thin: bool,
    pub stop: Option<f64>,
    pub line: Option<f64>,
    pub ax: Option<char>,
}

impl CastOptions {
    pub const fn new() -> Self {
        CastOptions {
            go: None,
            init: None,
            ind: None,
            vt: None,
            thin: false,
            stop: None,
            line: None,
            ax: None,
        }
    }
    pub const fn go(mut self, v: f64) -> Self {
        self.go = Some(v);
        self
    }
    pub const fn init(mut self, v: f64) -> Self {
        self.init = Some(v);
        self
    }
    pub const fn ind(mut self, v: i32) -> Self {
        self.ind = Some(v);
        self
    }
    pub const fn vt(mut self, v: f64) -> Self {
        self.vt = Some(v);
        self
    }
    pub const fn thin(mut self) -> Self {
        self.thin = true;
        self
    }
    pub const fn stop(mut self, v: f64) -> Self {
        self.stop = Some(v);
        self
    }
    pub const fn line(mut self, v: f64) -> Self {
        self.line = Some(v);
        self
    }
    pub const fn ax(mut self, v: char) -> Self {
        self.ax = Some(v);
        self
    }
}

#[derive(Clone, Debug)]
pub struct CastSpec {
    pub path: &'static str,
    pub kind: &'static str,
    pub variant: i64,
    pub col: [f64; 3],
    pub ref_pos: f64,
    pub v0: f64,
    pub o: CastOptions,
}

const fn cs(
    path: &'static str,
    kind: &'static str,
    variant: i64,
    col: [f64; 3],
    ref_pos: f64,
    v0: f64,
    o: CastOptions,
) -> CastSpec {
    CastSpec {
        path,
        kind,
        variant,
        col,
        ref_pos,
        v0,
        o,
    }
}

/// Os 128 veículos móveis de `CAST` (mesma ordem, variantes, cores, referências, velocidades).
pub fn cast() -> &'static [CastSpec] {
    static CAST: OnceLock<Vec<CastSpec>> = OnceLock::new();
    CAST.get_or_init(build_cast)
}

fn build_cast() -> Vec<CastSpec> {
    use CastOptions as O;
    vec![
        // away from camera, left lane
        cs("N1", "sedan", 0, SI, 214.0, 9.5, O::new()),
        cs("N1", "taxi", 3, YE, 199.0, 9.4, O::new()),
        cs("N1", "suv", 0, WH, 184.0, 9.2, O::new()),
        cs("N1", "van", 2, WH, 168.0, 9.0, O::new()),
        cs("N1", "suv", 1, WH, 151.0, 8.8, O::new()),
        cs("N1", "taxi", 2, OR, 137.5, 8.6, O::new()),
        cs("N1", "taxi_suv", 1, OR, 129.0, 8.6, O::new()),
        cs("N1", "van", 0, WH, 111.7, 8.8, O::new()),
        cs("N1", "van", 2, WH, 62.2, 8.6, O::new()),
        cs("N1", "taxi_suv", 0, OR, 43.5, 8.8, O::new()),
        cs("N1", "taxi", 0, OR, 33.2, 8.8, O::new()),
        cs("N1", "minivan", 0, WH, 19.6, 9.0, O::new()),
        cs("N1", "taxi_suv", 2, OR, -2.0, 9.0, O::new()),
        cs("N1", "taxi", 1, OR, -14.5, 9.0, O::new()),
        cs("N1", "taxi", 4, YE, -33.0, 8.8, O::new()),
        cs("N1", "van", 1, WH, -47.5, 8.8, O::new()),
        cs("N1", "bus", 0, WH, -67.0, 8.2, O::new()),
        cs("N1", "sedan", 1, BK, -84.0, 8.8, O::new()),
        cs("N12", "hatch", 0, BL, -95.0, 9.0, O::new()),
        cs("N1", "taxi_suv", 3, YE, -108.0, 9.0, O::new()),
        cs("N1", "box", 1, WH, -122.0, 8.6, O::new()),
        cs("N1", "sedan", 2, GR, -137.0, 9.0, O::new()),
        // middle lane
        cs("N2", "taxi", 1, YE, 205.0, 9.5, O::new()),
        cs("N2", "suv", 2, BK, 190.0, 9.3, O::new()),
        cs("N2", "sedan", 0, WH, 172.0, 9.2, O::new()),
        cs("N2", "taxi_suv", 3, OR, 156.0, 9.0, O::new()),
        cs("N2", "suv", 0, WH, 143.3, 8.8, O::new()),
        cs("N2", "taxi_suv", 0, OR, 125.5, 8.8, O::new()),
        cs("N2", "taxi", 4, OR, 114.5, 9.0, O::new()),
        cs("N2", "taxi", 3, OR, 95.6, 9.3, O::new()),
        cs("N2", "hatch", 1, GR, 55.0, 8.8, O::new()),
        cs("N2", "van", 0, WH, 12.7, 9.0, O::new()),
        cs("N2", "sedan", 1, WH, 2.4, 9.0, O::new()),
        cs("N2", "sedan", 0, WH, -13.5, 9.0, O::new()),
        cs("N2", "moto", 0, RE, -60.0, 9.2, O::new()),
        cs("N2", "taxi_suv", 1, OR, -41.6, 8.8, O::new()),
        cs("N2", "taxi", 2, YE, -51.6, 8.8, O::new()),
        cs("N3", "sedan", 2, SI, -68.0, 9.0, O::new()),
        cs("N2", "taxi", 0, YE, -82.0, 9.0, O::new()),
        cs("N3", "suv", 2, WH, -94.0, 9.0, O::new()),
        cs("N2", "police", 0, WH, -107.0, 9.0, O::new()),
        cs("N3", "taxi", 3, YE, -121.0, 9.0, O::new()),
        cs("N2", "minivan", 0, CH, -134.0, 9.0, O::new()),
        // right lane north of street A
        cs("N3", "school", 0, SCHOOL_COL, 43.0, 8.2, O::new()),
        cs(
            "NP",
            "sedan",
            2,
            RE,
            1.6,
            8.8,
            O::new().go(-14.0).init(-27.4).ind(1),
        ),
        cs("N3", "pickup", 0, NV, 118.0, 8.8, O::new()),
        cs("N3", "suv", 1, BK, 150.0, 9.0, O::new()),
        cs("N3", "box", 2, WH, 182.0, 9.0, O::new()),
        cs("NR", "sedan", 1, NV, -27.5, 8.8, O::new().vt(5.2).ind(2)),
        // toward camera, kerb lane
        cs("S1", "van", 1, WH, 212.0, 8.5, O::new()),
        cs("S1", "sedan", 2, BG, 198.0, 8.5, O::new()),
        cs("S1", "taxi_suv", 2, YE, 181.0, 8.5, O::new()),
        cs("S1", "suv", 2, CH, 166.0, 8.3, O::new()),
        cs("S1", "sedan", 0, WH, 149.7, 8.2, O::new()),
        cs("S1", "suv", 0, WH, 123.2, 8.0, O::new()),
        cs("S1", "minivan", 0, RE, 109.5, 8.0, O::new()),
        cs("S1", "suv", 1, WH, 100.7, 8.0, O::new()),
        cs("S1", "van", 2, WH, 79.5, 7.5, O::new()),
        cs("S1", "sedan", 1, WH, 68.0, 6.2, O::new()),
        cs("S1", "suv", 1, RE, 56.2, 5.5, O::new()),
        cs("S1", "sedan", 0, WH, 48.2, 5.4, O::new()),
        cs("S1", "sedan", 1, BK, 27.0, 6.8, O::new()),
        cs("S1", "sedan", 2, WH, 7.5, 7.4, O::new()),
        cs("S1", "van", 0, WH, -44.0, 8.4, O::new()),
        cs("S1", "taxi", 4, OR, -65.6, 8.6, O::new()),
        cs("S1", "sedan", 0, GR, -86.0, 8.8, O::new()),
        cs("S1", "suv", 2, WH, -103.0, 8.8, O::new()),
        cs("S1", "taxi", 2, YE, -121.0, 9.0, O::new()),
        // toward camera, inner lane
        cs("S2", "taxi", 0, YE, 218.0, 8.6, O::new()),
        cs("S2", "box", 0, WH, 196.0, 8.2, O::new()),
        cs("S2", "sedan", 1, GR, 176.0, 8.4, O::new()),
        cs("S2", "taxi_suv", 0, YE, 141.0, 8.2, O::new()),
        cs("S2", "hatch", 0, WH, 116.0, 8.0, O::new()),
        cs("S2", "cargo", 0, OR, 48.0, 7.2, O::new()),
        cs("S21", "suv", 0, GR, 20.0, 7.6, O::new()),
        cs("S2", "sedan", 2, BL, -26.0, 8.2, O::new()),
        cs("S2", "taxi_suv", 3, YE, -88.0, 8.6, O::new()),
        cs("S2", "van", 1, SI, -108.0, 8.8, O::new()),
        cs("S2", "sedan", 0, BK, -126.0, 9.0, O::new()),
        // bicycles filter between the lanes
        cs("CN", "cycle", 0, RE, -24.0, 5.2, O::new().thin()),
        cs("CN", "cycle", 1, BK, 74.0, 5.8, O::new().thin()),
        cs("CR", "cycle", 2, BL, -48.0, 5.0, O::new().thin()),
        cs("CR", "cycle", 3, WH, 22.0, 5.6, O::new().thin()),
        cs("CN", "cycle", 2, GN, -92.0, 6.2, O::new().thin()),
        // cross street A: the queue, creeping up to the line
        cs("A1", "van", 1, WH, -31.0, 1.2, O::new().stop(LINE_A)),
        cs("A1", "sedan", 0, BK, -41.5, 1.1, O::new().stop(LINE_A)),
        cs("A1", "taxi", 1, YE, -52.0, 1.2, O::new().stop(LINE_A)),
        cs("A2", "van", 0, WH, -30.0, 1.0, O::new().stop(LINE_A)),
        cs("A2", "sedan", 1, WH, -39.5, 1.2, O::new().stop(LINE_A)),
        cs("A2", "sedan", 2, WH, -50.4, 1.3, O::new().stop(LINE_A)),
        cs(
            "AR",
            "taxi",
            4,
            YE,
            -31.5,
            5.2,
            O::new().ax('x').vt(3.6).go(98.0).ind(2),
        ),
        cs(
            "A3",
            "taxi_suv",
            2,
            OR,
            -42.6,
            1.2,
            O::new().stop(LINE_A - 0.6),
        ),
        cs(
            "A3",
            "sedan",
            0,
            WH,
            -51.2,
            1.2,
            O::new().stop(LINE_A - 0.6),
        ),
        cs("A2", "suv", 2, GR, -61.0, 1.4, O::new().stop(LINE_A)),
        cs("A3", "pickup", 1, RE, -62.0, 1.4, O::new().stop(LINE_A)),
        cs("A1", "minivan", 0, GR, -64.0, 1.4, O::new().stop(LINE_A)),
        cs(
            "A2",
            "taxi_suv",
            1,
            OR,
            17.0,
            3.0,
            O::new().stop(60.0).go(58.0),
        ),
        cs("A3", "suv", 1, WH, 30.0, 3.0, O::new().stop(60.0).go(36.0)),
        cs(
            "A1",
            "sedan",
            1,
            SI,
            22.0,
            3.0,
            O::new().stop(60.0).go(44.0),
        ),
        cs("A2", "box", 2, WH, 29.0, 3.0, O::new().stop(60.0).go(40.0)),
        // cross street B
        cs("E2", "bus", 1, WH, -50.6, 7.5, O::new().line(-21.2)),
        cs("E1", "suv", 0, BK, -24.2, 7.5, O::new().line(-21.2)),
        cs(
            "BR",
            "taxi",
            3,
            YE,
            -31.5,
            6.0,
            O::new().line(-21.2).ax('x').vt(3.6).ind(2),
        ),
        cs("E2", "sedan", 2, WH, -24.0, 7.5, O::new().line(-21.2)),
        cs("E2", "taxi_suv", 3, OR, -32.5, 7.5, O::new().line(-21.2)),
        cs("E1", "sedan", 1, SI, -40.0, 7.5, O::new().line(-21.2)),
        cs("E1", "van", 2, WH, -49.0, 7.5, O::new().line(-21.2)),
        cs("E2", "sedan", 0, GR, -64.0, 7.5, O::new().line(-21.2)),
        cs("E2", "sedan", 1, WH, 8.6, 6.0, O::new().go(114.0)),
        cs("E2", "suv", 0, CH, 17.0, 6.0, O::new().go(107.0)),
        cs("E2", "taxi", 0, YE, 25.0, 6.0, O::new().go(100.0)),
        cs("W1", "sedan", 0, WH, -15.4, 4.0, O::new().go(128.0)),
        cs("W1", "taxi_suv", 1, OR, -45.0, 4.5, O::new().go(112.0)),
        cs("W1", "taxi", 2, OR, -52.5, 4.5, O::new().go(106.0)),
        cs("W1", "hatch", 0, WH, -37.0, 4.2, O::new().go(117.0)),
        cs("W1", "minivan", 0, BG, -24.5, 4.0, O::new().go(122.0)),
        cs("W1", "sedan", 2, BK, -62.0, 5.0, O::new().go(100.0)),
        cs("W2", "bus", 0, WH, -43.5, 4.5, O::new().go(112.0)),
        cs("W2", "sedan", 1, WH, -18.6, 4.0, O::new().go(127.0)),
        cs("W2", "suv", 2, SI, -29.0, 4.2, O::new().go(120.0)),
        cs("W2", "van", 0, WH, -55.0, 4.6, O::new().go(106.0)),
        cs("W2", "taxi", 1, OR, -63.0, 5.0, O::new().go(100.0)),
        cs("W1", "box", 1, WH, 17.5, 7.0, O::new().line(13.0)),
        cs("W2", "taxi_suv", 0, YE, 16.2, 7.0, O::new().line(13.0)),
        cs("W1", "suv", 1, BK, 26.0, 7.0, O::new().line(13.0)),
        cs("W2", "sedan", 2, NV, 24.0, 7.0, O::new().line(13.0)),
        cs("W1", "taxi", 4, YE, 34.0, 7.0, O::new().line(13.0)),
        cs("W2", "minivan", 0, WH, 32.0, 7.0, O::new().line(13.0)),
    ]
}

#[derive(Clone, Debug)]
pub struct ParkedSpec {
    pub kind: &'static str,
    pub variant: i64,
    pub col: [f64; 3],
    pub x: f64,
    pub y: f64,
    pub heading_deg: f64,
}

const fn pk(
    kind: &'static str,
    variant: i64,
    col: [f64; 3],
    x: f64,
    y: f64,
    heading_deg: f64,
) -> ParkedSpec {
    ParkedSpec {
        kind,
        variant,
        col,
        x,
        y,
        heading_deg,
    }
}

const EC: f64 = 142.6;

/// Os 22 veículos estacionados de `PARKED`.
pub fn parked() -> &'static [ParkedSpec] {
    static PARKED: OnceLock<Vec<ParkedSpec>> = OnceLock::new();
    PARKED.get_or_init(|| {
        vec![
            pk("suv", 0, RE, 6.45, -39.9, EC),
            pk("taxi_suv", 1, OR, 6.5, -48.9, EC + 1.0),
            pk("sedan", 0, BK, 6.4, -56.2, EC - 2.0),
            pk("taxi_suv", 3, OR, 6.6, -67.0, EC + 0.5),
            pk("minivan", 0, CH, 6.6, -76.2, EC - 1.0),
            pk("sedan", 2, BK, 6.3, -33.2, EC + 2.0),
            pk("van", 1, WH, 6.9, -82.4, EC),
            pk("hatch", 1, SI, 6.4, -88.1, EC + 1.0),
            pk("suv", 1, WH, 6.6, -93.5, EC),
            pk("taxi", 2, YE, 6.5, -99.4, EC),
            pk("sedan", 0, GR, -29.0, 73.15, 0.0),
            pk("suv", 2, WH, -36.2, 73.1, 0.6),
            pk("hatch", 0, BL, -42.6, 73.1, -0.5),
            pk("van", 0, WH, -49.6, 73.2, 0.0),
            pk("sedan", 1, SI, -57.5, 73.1, 0.5),
            pk("sedan", 2, BG, -27.2, 96.75, 180.0),
            pk("minivan", 0, WH, -34.2, 96.75, 180.6),
            pk("box", 0, WH, -43.0, 96.55, 180.0),
            pk("taxi", 0, YE, -51.5, 96.75, 179.5),
            pk("suv", 1, CH, 20.0, 73.15, 0.0),
            pk("hatch", 1, RE, 26.5, 73.1, 0.0),
            pk("van", 1, WH, 22.0, 96.7, 180.0),
        ]
    })
}

// =====================================================================================
// Simulação
// =====================================================================================

#[derive(Clone, Debug)]
pub struct Car {
    pub index: usize,
    pub path: &'static str,
    pub kind: &'static str,
    pub variant: i64,
    pub col: [f64; 3],
    pub ref_pos: f64,
    pub v0: f64,
    pub o: CastOptions,
    pub l: f64,
    pub w: f64,
    pub f: f64,
    pub r: f64,
    pub dir: f64,
    pub hold: Option<f64>,
    pub ax: char,
    pub sref: f64,
    pub vn: f64,
    pub t_head: f64,
    pub a: f64,
    pub b: f64,
    pub s0: f64,
}

fn s_at_axis(p: &Path, ax: char, q: f64) -> f64 {
    if ax == 'x' {
        p.s_at_x(q)
    } else {
        p.s_at_y(q)
    }
}

impl Car {
    fn new(c: &CastSpec, i: usize) -> Car {
        let (l, w, f, r) = dim(c.kind).expect("kind do CAST");
        let first = c.path.chars().next().unwrap_or('N');
        let dir = if first == 'S' { -1.0 } else { 1.0 };
        let hold = if let Some(g) = c.o.go {
            Some(g)
        } else if c.o.line.is_some() {
            Some(GREEN_B as f64 + 4.0)
        } else {
            None
        };
        let ax = c.o.ax.unwrap_or(if matches!(first, 'A' | 'E' | 'W') {
            'x'
        } else {
            'y'
        });
        let p = path_of(c.path);
        let sref = s_of_parts(p, c.path, ax, c.ref_pos);
        let vn = if first == 'N' { 8.5 } else { c.v0 * 0.9 };
        let mut rng = crate::math::rng(format!("('drv', {i})"));
        let t_head = rng.uniform(0.85, 1.25) as f64;
        let mut a = rng.uniform(1.5, 2.1) as f64;
        let b = rng.uniform(2.0, 2.6) as f64;
        let s0 = rng.uniform(1.7, 2.5) as f64;
        if matches!(c.kind, "bus" | "cargo" | "school" | "box") {
            a *= 0.72;
        }
        Car {
            index: i,
            path: c.path,
            kind: c.kind,
            variant: c.variant,
            col: c.col,
            ref_pos: c.ref_pos,
            v0: c.v0,
            o: c.o,
            l,
            w,
            f,
            r,
            dir,
            hold,
            ax,
            sref,
            vn,
            t_head,
            a,
            b,
            s0,
        }
    }
    fn s_of(&self, q: f64) -> f64 {
        s_of_parts(path_of(self.path), self.path, self.ax, q)
    }
    fn stops(&self, f_frame: i32) -> Vec<f64> {
        let mut out = Vec::new();
        if let Some(st) = self.o.stop {
            out.push(self.s_of(st));
        }
        if let Some(ln) = self.o.line {
            if (f_frame as f64) < GREEN_B as f64 {
                out.push(self.s_of(ln));
            }
        }
        let p = path_of(self.path);
        let ff = f_frame as f64;
        if self.path.starts_with('N') && self.path != "NR" && ff > (RED_B - 20) as f64 {
            out.push(p.s_at_y(LINE_NB_B));
        }
        if self.path.starts_with('S') && ff > (RED_B - 20) as f64 {
            out.push(p.s_at_y(LINE_SB_B));
        }
        out
    }
}

fn s_of_parts(p: &Path, path: &str, ax: char, q: f64) -> f64 {
    if path == "NR" {
        return p.s_at_y(q);
    }
    if path == "AR" || path == "BR" {
        let yref = if path != "BR" { -8.8 } else { 76.4 };
        let mut best = 0usize;
        let mut bd = f64::INFINITY;
        for i in 0..p.n {
            let d = (p.x[i] - q).abs()
                + if (p.y[i] - yref).abs() > 0.6 {
                    1e3
                } else {
                    0.0
                };
            if d < bd {
                bd = d;
                best = i;
            }
        }
        return p.s[best];
    }
    s_at_axis(p, ax, q)
}

fn rect(c: &Car, p: &Path, s: f64) -> [f64; 3] {
    let (x1, y1) = p.at(s + c.f);
    let (x0, y0) = p.at(s + c.r);
    let yaw = (y1 - y0).atan2(x1 - x0);
    let m = c.r / (c.f - c.r);
    [x0 - (x1 - x0) * m, y0 - (y1 - y0) * m, yaw]
}

fn start_s(c: &Car) -> f64 {
    if c.hold.is_some() {
        if let Some(init) = c.o.init {
            return c.s_of(init);
        }
        return c.sref;
    }
    c.sref - c.vn * (PRE + REF) as f64 / FPS
}

/// Resultado bruto de `simulate(shift)` (frames completos 0..NF, com pré-roll).
#[derive(Clone, Debug)]
pub struct SimData {
    pub cars: Vec<Car>,
    pub s: Vec<Vec<f64>>,
    pub v: Vec<Vec<f64>>,
    pub x: Vec<Vec<[f64; 3]>>,
}

/// `simulate(shift=0.)` — IDM com pré-roll e sincronização na referência.
pub fn simulate(shift: f64) -> SimData {
    let cast = cast();
    let cars: Vec<Car> = cast
        .iter()
        .enumerate()
        .map(|(i, c)| Car::new(c, i))
        .collect();
    let n = cars.len();
    let nf = (F1 + PRE + 1) as usize;
    let dt = 1.0 / FPS;
    let pmap = paths();
    let mut svec: Vec<f64> = cars.iter().map(|c| start_s(c) + shift).collect();
    let mut vvec: Vec<f64> = cars
        .iter()
        .map(|c| if c.hold.is_none() { c.v0 * 0.9 } else { 0.0 })
        .collect();
    let parked = parked();
    let np = parked.len();
    let mut px = vec![0.0; np];
    let mut py = vec![0.0; np];
    let mut ph = vec![0.0; np];
    let mut pl = vec![0.0; np];
    let mut pw = vec![0.0; np];
    for (j, k) in parked.iter().enumerate() {
        let (l, w, _, _) = dim(k.kind).unwrap();
        px[j] = k.x;
        py[j] = k.y;
        ph[j] = k.heading_deg.to_radians();
        pl[j] = l / 2.0;
        pw[j] = w / 2.0;
    }
    let mut sv = vec![vec![0.0; nf]; n];
    let mut vv = vec![vec![0.0; nf]; n];
    let mut xv = vec![vec![[0.0; 3]; nf]; n];
    let look: Vec<f64> = (0..46).map(|i| i as f64).collect();
    let mut committed: HashSet<(usize, i64)> = HashSet::new();
    let total = n + np;
    let mut bx = vec![0.0; total];
    let mut by = vec![0.0; total];
    let mut bh = vec![0.0; total];
    let mut bl = vec![0.0; total];
    let mut bw = vec![0.0; total];
    let mut bv = vec![0.0; total];
    let mut cb = vec![0.0; total];
    let mut sb = vec![0.0; total];

    for k in 0..nf {
        let f = k as i32 - PRE;
        let mut rcur = vec![[0.0; 3]; n];
        for i in 0..n {
            let p = pmap.get(cars[i].path).expect("path");
            rcur[i] = rect(&cars[i], p, svec[i]);
            sv[i][k] = svec[i];
            vv[i][k] = vvec[i];
            xv[i][k] = rcur[i];
            bx[i] = rcur[i][0];
            by[i] = rcur[i][1];
            bh[i] = rcur[i][2];
            bl[i] = cars[i].l / 2.0;
            bw[i] = cars[i].w / 2.0;
            bv[i] = vvec[i];
        }
        for j in 0..np {
            let idx = n + j;
            bx[idx] = px[j];
            by[idx] = py[j];
            bh[idx] = ph[j];
            bl[idx] = pl[j];
            bw[idx] = pw[j];
            bv[idx] = 0.0;
        }
        for j in 0..total {
            cb[j] = bh[j].cos();
            sb[j] = bh[j].sin();
        }
        let mut acc = vec![0.0; n];
        for i in 0..n {
            let c = &cars[i];
            let p = pmap.get(c.path).expect("path");
            let vi = vvec[i];
            let mut v0 = c.v0;
            if let Some(h) = c.hold {
                if (f as f64) < h {
                    continue;
                }
            }
            let mut tt = c.t_head;
            let mut sg = c.s0;
            if c.hold.is_none() {
                let kk = ((f as f64 - REF as f64) / 100.0).clamp(0.0, 1.0);
                tt = c.t_head * (0.42 + 0.58 * kk);
                sg = c.s0 * (0.65 + 0.35 * kk);
                if f < REF {
                    v0 = (c.vn + 0.7 * (c.sref - c.vn * (REF - f) as f64 / FPS - svec[i]))
                        .clamp(0.3 * c.vn, 1.3 * c.vn);
                }
            }
            if let Some(vt) = c.o.vt {
                let d = arange_f64(-4.0, 34.0, 2.0);
                let ats: Vec<f64> = d.iter().map(|q| svec[i] + q).collect();
                let (pdx, pdy) = p.at_arr(&ats);
                let mut h = Vec::with_capacity(d.len() - 1);
                for j in 0..d.len() - 1 {
                    h.push((pdy[j + 1] - pdy[j]).atan2(pdx[j + 1] - pdx[j]));
                }
                let h = unwrap_vec(&h);
                let mut qs = Vec::new();
                for j in 0..h.len() - 1 {
                    if (h[j + 1] - h[j]).abs() > 0.07 {
                        qs.push(j);
                    }
                }
                if let Some(&q0) = qs.first() {
                    v0 = v0.min((vt * vt + 2.0 * 1.7 * (d[q0] - 1.0).max(0.0)).sqrt());
                }
            }
            let mut a = (c.a * (1.0 - (vi.max(0.0) / v0).powi(4))).max(-2.4);
            let near: Vec<usize> = (0..total)
                .filter(|&j| {
                    j != i && (bx[j] - rcur[i][0]).abs() + (by[j] - rcur[i][1]).abs() < 75.0
                })
                .collect();
            let mut gap = 1e9f64;
            let mut vl = vi;
            if !near.is_empty() {
                let d: Vec<f64> = look.iter().map(|q| q + 0.01).collect();
                let ats: Vec<f64> = d.iter().map(|q| svec[i] + q).collect();
                let (pdx, pdy) = p.at_arr(&ats);
                let m = if c.o.thin { 0.12 } else { 0.22 };
                for &j in &near {
                    let th_j = if j < n && cars[j].o.thin { 0.08 } else { m };
                    let mut t_hit = None;
                    for t in 0..d.len() {
                        let dx = pdx[t] - bx[j];
                        let dy = pdy[t] - by[j];
                        let lx = dx * cb[j] + dy * sb[j];
                        let ly = -dx * sb[j] + dy * cb[j];
                        if lx.abs() < bl[j] + 0.3 && ly.abs() < bw[j] + c.w / 2.0 + th_j {
                            t_hit = Some(t);
                            break;
                        }
                    }
                    if let Some(t) = t_hit {
                        let (px1, py1) = p.at(svec[i] + d[t] + 0.5);
                        let hh = (py1 - pdy[t]).atan2(px1 - pdx[t]);
                        let co = (hh - bh[j]).cos();
                        let dx = pdx[t] - bx[j];
                        let dy = pdy[t] - by[j];
                        let lxq = dx * cb[j] + dy * sb[j];
                        let ent = if co.abs() > 0.5 {
                            d[t] - ((lxq * (if co > 0.0 { 1.0 } else { -1.0 }) + bl[j]) / co.abs())
                        } else {
                            d[t] - 1.0
                        };
                        let g = ent - c.l / 2.0;
                        if ent < -bl[j] {
                            continue;
                        }
                        if g < gap {
                            gap = g;
                            vl = (bv[j] * co).max(0.0);
                        }
                    }
                }
            }
            for q in c.stops(f) {
                let g = q - svec[i] - c.l / 2.0;
                let key = (i, (q * 10.0).round() as i64);
                if g < -0.3 || committed.contains(&key) {
                    continue;
                }
                if c.o.stop.is_none() && vi * vi / (2.0 * 3.2) > g + 0.5 {
                    committed.insert(key);
                    continue;
                }
                if g - 0.4 < gap {
                    gap = g - 0.2;
                    vl = 0.0;
                }
            }
            if gap < 1e8 {
                let ss_idm = sg * (if c.o.thin { 0.55 } else { 1.0 })
                    + (vi * tt + vi * (vi - vl) / (2.0 * (c.a * c.b).sqrt())).max(0.0);
                a = a.min(
                    (c.a * (1.0 - (vi.max(0.0) / v0).powi(4))).max(-2.4)
                        - c.a * (ss_idm / gap.max(0.15)).powi(2),
                );
            }
            acc[i] = a.clamp(-5.0, c.a);
        }
        let mut vn = vec![0.0; n];
        for i in 0..n {
            vn[i] = (vvec[i] + acc[i] * dt).max(0.0);
        }
        for i in 0..n {
            svec[i] += (vvec[i] + vn[i]) * 0.5 * dt;
        }
        vvec = vn;
    }
    SimData {
        cars,
        s: sv,
        v: vv,
        x: xv,
    }
}

fn gradient_row(v: &[f64], spacing: f64) -> Vec<f64> {
    let n = v.len();
    let mut out = vec![0.0; n];
    if n == 0 {
        return out;
    }
    if n == 1 {
        return out;
    }
    out[0] = (v[1] - v[0]) / spacing;
    out[n - 1] = (v[n - 1] - v[n - 2]) / spacing;
    for i in 1..n - 1 {
        out[i] = (v[i + 1] - v[i - 1]) / (2.0 * spacing);
    }
    out
}

fn smooth5(a: &[f64]) -> Vec<f64> {
    let n = a.len();
    let mut out = vec![0.0; n];
    for j in 0..n {
        let mut s = 0.0;
        for k in -2i32..=2 {
            let idx = (j as i32 + k).clamp(0, n as i32 - 1) as usize;
            s += a[idx];
        }
        out[j] = s / 5.0;
    }
    out
}

/// Poses processadas de `poses()`: arrays por (veículo, frame). Arrays `s/v/a/x` começam no
/// frame 0 (sem pré-roll), 242 frames; `full_*` incluem os 36 frames de pré-roll (278).
#[derive(Clone, Debug)]
pub struct Poses {
    pub cars: Vec<Car>,
    pub s: Vec<Vec<f64>>,
    pub v: Vec<Vec<f64>>,
    pub a: Vec<Vec<f64>>,
    pub x: Vec<Vec<[f64; 3]>>,
    pub full_s: Vec<Vec<f64>>,
    pub full_v: Vec<Vec<f64>>,
    pub full_x: Vec<Vec<[f64; 3]>>,
    pub full_a: Vec<Vec<f64>>,
}

/// `poses()` cacheado (determinístico).
pub fn poses() -> &'static Poses {
    static POSES: OnceLock<Poses> = OnceLock::new();
    POSES.get_or_init(|| {
        let sim = simulate(0.0);
        let n = sim.cars.len();
        let nf = sim.v[0].len();
        let pre = PRE as usize;
        let mut a_full = Vec::with_capacity(n);
        for i in 0..n {
            let g = gradient_row(&sim.v[i], 1.0 / FPS);
            // np.gradient(V, 1/FPS, axis=1) => divisions por spacing acima
            a_full.push(smooth5(&g));
        }
        let slice_rows = |rows: &Vec<Vec<f64>>| -> Vec<Vec<f64>> {
            rows.iter().map(|r| r[pre..nf].to_vec()).collect()
        };
        let slice_x = |rows: &Vec<Vec<[f64; 3]>>| -> Vec<Vec<[f64; 3]>> {
            rows.iter().map(|r| r[pre..nf].to_vec()).collect()
        };
        Poses {
            cars: sim.cars,
            s: slice_rows(&sim.s),
            v: slice_rows(&sim.v),
            a: slice_rows(&a_full),
            x: slice_x(&sim.x),
            full_s: sim.s,
            full_v: sim.v,
            full_x: sim.x,
            full_a: a_full,
        }
    })
}

/// `footprints(frame)` — caixas orientadas de todos os veículos (móveis + estacionados).
#[derive(Clone, Debug)]
pub struct Footprint {
    pub x: f64,
    pub y: f64,
    pub yaw: f64,
    pub length: f64,
    pub width: f64,
    pub speed: f64,
    pub parked: bool,
    pub index: usize,
    pub kind: &'static str,
}

pub fn footprints(frame: f64) -> Vec<Footprint> {
    let p = poses();
    let f = frame.clamp(F0 as f64, F1 as f64);
    let fi = (f as i32).min(F1 - 1).max(0) as usize;
    let t = f - fi as f64;
    let mut out = Vec::new();
    for (k, c) in p.cars.iter().enumerate() {
        let x = p.x[k][fi][0] * (1.0 - t) + p.x[k][fi + 1][0] * t;
        let y = p.x[k][fi][1] * (1.0 - t) + p.x[k][fi + 1][1] * t;
        out.push(Footprint {
            x,
            y,
            yaw: p.x[k][fi][2],
            length: c.l,
            width: c.w,
            speed: p.v[k][fi],
            parked: false,
            index: k,
            kind: c.kind,
        });
    }
    for (j, k) in parked().iter().enumerate() {
        let (l, w, _, _) = dim(k.kind).unwrap();
        out.push(Footprint {
            x: k.x,
            y: k.y,
            yaw: k.heading_deg.to_radians(),
            length: l,
            width: w,
            speed: 0.0,
            parked: true,
            index: j,
            kind: k.kind,
        });
    }
    out
}

// =====================================================================================
// Overlaps / check / placement
// =====================================================================================

#[derive(Clone, Debug)]
pub struct Overlap {
    pub a: String,
    pub b: String,
    pub frame0: i32,
    pub frame1: i32,
    pub clearance: f64,
}

/// `_overlaps(cars, X, margin, step, f0)` — SAT para todos os pares em cada frame.
pub fn overlaps(margin: f64, step: usize, f0: i32) -> Vec<Overlap> {
    let p = poses();
    let cars = &p.cars;
    let x = &p.full_x;
    let n = cars.len();
    let parked = parked();
    let mut ls: Vec<f64> = cars.iter().map(|c| c.l / 2.0).collect();
    let mut ws: Vec<f64> = cars.iter().map(|c| c.w / 2.0).collect();
    let mut names: Vec<String> = cars
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{i}:{}/{}", c.path, c.kind))
        .collect();
    let mut q = Vec::with_capacity(parked.len());
    for k in parked {
        let (l, w, _, _) = dim(k.kind).unwrap();
        ls.push(l / 2.0);
        ws.push(w / 2.0);
        names.push(format!("parked {}@{}", k.kind, k.y));
        q.push([k.x, k.y, k.heading_deg.to_radians()]);
    }
    let total = n + parked.len();
    let mut out: Vec<Overlap> = Vec::new();
    let mut pos: HashMap<(String, String), usize> = HashMap::new();
    let nf = x[0].len();
    let frame_end = nf as i32;
    let step = step.max(1) as i32;
    let mut k = PRE + f0;
    while k < frame_end {
        let ku = k as usize;
        let mut r = Vec::with_capacity(total);
        for i in 0..n {
            r.push(x[i][ku]);
        }
        r.extend_from_slice(&q);
        for i in 0..total {
            for j in i + 1..total {
                let d = [r[j][0] - r[i][0], r[j][1] - r[i][1]];
                let dist = d[0].hypot(d[1]);
                if dist >= ls[i] + ls[j] + 1.0 {
                    continue;
                }
                let mut sep = -9.0f64;
                for (a, b) in [(i, j), (j, i)] {
                    let c = r[a][2].cos();
                    let s = r[a][2].sin();
                    let rr = r[b][2] - r[a][2];
                    let cr = rr.cos().abs();
                    let sr = rr.sin().abs();
                    let dx = (d[0] * c + d[1] * s).abs();
                    let dy = (-d[0] * s + d[1] * c).abs();
                    let s1 = dx - ls[a] - ls[b] * cr - ws[b] * sr;
                    let s2 = dy - ws[a] - ls[b] * sr - ws[b] * cr;
                    sep = sep.max(s1.max(s2));
                }
                if sep < margin {
                    let key = (names[i].clone(), names[j].clone());
                    let frel = k - PRE;
                    if let Some(&idx) = pos.get(&key) {
                        let o = &mut out[idx];
                        o.frame1 = frel;
                        o.clearance = o.clearance.min(sep);
                    } else {
                        pos.insert(key.clone(), out.len());
                        out.push(Overlap {
                            a: key.0,
                            b: key.1,
                            frame0: frel,
                            frame1: frel,
                            clearance: sep.min(9.0),
                        });
                    }
                }
            }
        }
        k += step;
    }
    out
}

/// `check(margin=.10)` — lista de overlaps (vazia = limpo).
pub fn check(margin: f64) -> Vec<Overlap> {
    overlaps(margin, 1, 0)
}

#[derive(Clone, Debug)]
pub struct Placement {
    pub index: usize,
    pub path: &'static str,
    pub kind: &'static str,
    pub off_ref: f64,
}

/// `placement()` — (índice, path, kind, metros fora do lugar de referência em REF).
pub fn placement() -> Vec<Placement> {
    let p = poses();
    p.cars
        .iter()
        .enumerate()
        .map(|(i, c)| Placement {
            index: i,
            path: c.path,
            kind: c.kind,
            off_ref: ((c.sref - p.s[i][REF as usize]) * 10.0).round() / 10.0,
        })
        .collect()
}

// =====================================================================================
// Keyframes / animação (porte do lado Blender de build(), _curve, _spring, _blink)
// =====================================================================================

#[derive(Clone, Debug)]
pub struct VehicleKeyframes {
    pub index: usize,
    pub name: String,
    pub kind: String,
    pub path: &'static str,
    pub variant: i64,
    pub color: [f64; 3],
    pub metal: f64,
    pub dirt: f64,
    /// posição X/Y do root (frames 0..=241)
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    /// yaw do root em radianos (np.unwrap)
    pub yaw: Vec<f64>,
    /// rotação X do corpo em radianos: roll para carros, lean para moto/cycle
    pub roll: Vec<f64>,
    /// rotação Y do corpo em radianos (pitch; 0 para duas rodas)
    pub pitch: Vec<f64>,
    /// bounce Z do corpo em metros
    pub bounce: Vec<f64>,
    /// alpha do freio (0/1) — curva constante
    pub brake: Vec<f64>,
    /// pass_index do indicador (0/1/2/3) — curva constante; esq=1, dir=2
    pub indicator: Vec<i32>,
    /// steer das rodas dianteiras em radianos (z; fr usa +pi)
    pub steer: Vec<f64>,
    /// spin das rodas em radianos (y; fl=+spin, fr=-spin, rear=+spin)
    pub spin: Vec<f64>,
    pub two_wheel: bool,
    pub big: bool,
    pub wheel_radius: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct KfPose {
    pub x: f64,
    pub y: f64,
    pub yaw: f64,
    pub roll: f64,
    pub pitch: f64,
    pub bounce: f64,
    pub steer: f64,
    pub spin: f64,
    pub brake: f64,
    pub indicator: i32,
}

fn lerp_f(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl VehicleKeyframes {
    /// Amostra as curvas no frame (fracionário, clampado a 0..=241). Curvas geométricas são
    /// lineares (interpolation=1 no Blender); freio/indicador são constantes (interpolation=0).
    pub fn pose_at(&self, frame: f64) -> KfPose {
        let f = frame.clamp(F0 as f64, F1 as f64);
        let i = (f as i32).min(F1 - 1).max(0) as usize;
        let t = f - i as f64;
        KfPose {
            x: lerp_f(self.x[i], self.x[i + 1], t),
            y: lerp_f(self.y[i], self.y[i + 1], t),
            yaw: lerp_f(self.yaw[i], self.yaw[i + 1], t),
            roll: lerp_f(self.roll[i], self.roll[i + 1], t),
            pitch: lerp_f(self.pitch[i], self.pitch[i + 1], t),
            bounce: lerp_f(self.bounce[i], self.bounce[i + 1], t),
            steer: lerp_f(self.steer[i], self.steer[i + 1], t),
            spin: lerp_f(self.spin[i], self.spin[i + 1], t),
            brake: self.brake[i],
            indicator: self.indicator[i],
        }
    }
}

fn spring_response(u: &[f64], w: f64, z: f64) -> Vec<f64> {
    let mut x = 0.0f64;
    let mut y = 0.0f64;
    let mut out = vec![0.0; u.len()];
    let h = 1.0 / FPS / 4.0;
    for (i, &q) in u.iter().enumerate() {
        for _ in 0..4 {
            y += (w * w * (q - x) - 2.0 * z * w * y) * h;
            x += y * h;
        }
        out[i] = x;
    }
    out
}

fn slice_f64(v: &[f64]) -> Vec<f64> {
    v[PRE as usize..].to_vec()
}
fn slice_i32(v: &[i32]) -> Vec<i32> {
    v[PRE as usize..].to_vec()
}

/// `keyframes()` — dados determinísticos de animação por veículo, equivalentes às curvas do
/// `build()` do Python (root location/yaw, corpo pitch/roll/lean/bounce, freio, indicador,
/// steer/spin das rodas). Cacheado.
pub fn keyframes() -> &'static Vec<VehicleKeyframes> {
    static KFS: OnceLock<Vec<VehicleKeyframes>> = OnceLock::new();
    KFS.get_or_init(compute_keyframes)
}

fn compute_keyframes() -> Vec<VehicleKeyframes> {
    let p = poses();
    let n = p.cars.len();
    let nf = p.full_x[0].len();
    let pre = PRE as usize;
    let t: Vec<f64> = (0..nf).map(|k| k as f64 / FPS).collect();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let c = &p.cars[i];
        let path = path_of(c.path);
        let mut r = crate::math::rng(format!("('veh', {i})"));
        let jit = r.uniform(0.93, 1.04) as f64;
        let color = [
            (c.col[0] * jit).clamp(0.0, 0.85),
            (c.col[1] * jit).clamp(0.0, 0.85),
            (c.col[2] * jit).clamp(0.0, 0.85),
        ];
        let metal = metal_of(c.col);
        let dirt = r.uniform(0.1, 0.8) as f64;
        let yaw_raw: Vec<f64> = p.full_x[i].iter().map(|q| q[2]).collect();
        let yaw_full = unwrap_vec(&yaw_raw);
        let yr = gradient_row(&yaw_full, 1.0 / FPS);
        let big = matches!(c.kind, "bus" | "cargo" | "school" | "box" | "van");
        let two = matches!(c.kind, "moto" | "cycle");
        let mv: Vec<f64> = p.full_v[i]
            .iter()
            .map(|v| (v / 4.0).clamp(0.0, 1.0))
            .collect();
        let ph = [
            r.uniform(0.0, 9.0) as f64,
            r.uniform(0.0, 9.0) as f64,
            r.uniform(0.0, 9.0) as f64,
        ];
        let mut roll_f = vec![0.0; nf];
        let mut pitch_f = vec![0.0; nf];
        let mut bounce_f = vec![0.0; nf];
        if two {
            let cycle = c.kind == "cycle";
            for k in 0..nf {
                let osc = if cycle {
                    0.030 * (t[k] * 2.3 + ph[0]).sin() * mv[k]
                } else {
                    0.010 * (t[k] * 1.3 + ph[0]).sin()
                };
                roll_f[k] = -(p.full_v[i][k] * yr[k] / 9.81).atan() + osc;
            }
        } else {
            let kp = if big { 0.0065 } else { 0.0095 };
            let kr = if big { 0.019 } else { 0.014 };
            let pitch_u: Vec<f64> = (0..nf).map(|k| -p.full_a[i][k] * kp).collect();
            let roll_u: Vec<f64> = (0..nf).map(|k| p.full_v[i][k] * yr[k] * kr).collect();
            let pitch_s = spring_response(&pitch_u, 8.5, 0.32);
            let roll_s = spring_response(&roll_u, 7.0, 0.32);
            for k in 0..nf {
                pitch_f[k] = pitch_s[k] + 0.0012 * (t[k] * 7.1 + ph[0]).sin() * mv[k];
                roll_f[k] = roll_s[k] + 0.0016 * (t[k] * 5.3 + ph[1]).sin() * mv[k];
                bounce_f[k] = 0.004 * (t[k] * 8.3 + ph[2]).sin() * mv[k];
            }
        }
        let mut br = vec![0.0; nf];
        let mut on = false;
        for k in 0..nf {
            on = if on {
                p.full_a[i][k] < -0.18 || p.full_v[i][k] < 0.25
            } else {
                p.full_a[i][k] < -0.55 || p.full_v[i][k] < 0.15
            };
            br[k] = if on { 1.0 } else { 0.0 };
        }
        let side = c.o.ind.unwrap_or(match c.path {
            "N12" => 2,
            "N21" => 1,
            "N3" => 2,
            "S21" => 2,
            _ => 0,
        });
        let mut ind = vec![0i32; nf];
        if side != 0 {
            let dlook = arange_f64(0.0, 22.0, 2.0);
            for k in 0..nf {
                let ats: Vec<f64> = dlook.iter().map(|q| p.full_s[i][k] + q).collect();
                let (ax, ay) = path.at_arr(&ats);
                let mut hd = Vec::with_capacity(dlook.len() - 1);
                for j in 0..dlook.len() - 1 {
                    hd.push((ay[j + 1] - ay[j]).atan2(ax[j + 1] - ax[j]));
                }
                let hd = unwrap_vec(&hd);
                let mut mn = f64::INFINITY;
                let mut mx = f64::NEG_INFINITY;
                for &v in &hd {
                    mn = mn.min(v);
                    mx = mx.max(v);
                }
                let act = (mx - mn) > 0.05;
                let blink = act && ((t[k] * 1.45 + ph[0]) % 1.0) < 0.52;
                ind[k] = if blink { side } else { 0 };
            }
        }
        let wheel_radius = vehicles::dims(c.kind).map(|d| d.r as f64).unwrap_or(0.35);
        let mut steer_f = vec![0.0; nf];
        let mut spin_f = vec![0.0; nf];
        if !two {
            let mut spin_raw = vec![0.0; nf];
            for k in 0..nf {
                let s = p.full_s[i][k];
                let (x1, y1) = path.at(s + c.f + 0.4);
                let (x0, y0) = path.at(s + c.f - 0.4);
                let mut st = (y1 - y0).atan2(x1 - x0) - yaw_full[k];
                st = ((st + PI).rem_euclid(2.0 * PI) - PI).clamp(-0.65, 0.65);
                steer_f[k] = st;
                spin_raw[k] = s / wheel_radius;
            }
            let sp0 = spin_raw[pre];
            for k in 0..nf {
                spin_f[k] = spin_raw[k] - sp0;
            }
        }
        let x_s = slice_f64(&p.full_x[i].iter().map(|q| q[0]).collect::<Vec<_>>());
        let y_s = slice_f64(&p.full_x[i].iter().map(|q| q[1]).collect::<Vec<_>>());
        out.push(VehicleKeyframes {
            index: i,
            name: format!("car{i:03}_{}", c.kind),
            kind: c.kind.to_string(),
            path: c.path,
            variant: c.variant,
            color,
            metal,
            dirt,
            x: x_s,
            y: y_s,
            yaw: slice_f64(&yaw_full),
            roll: slice_f64(&roll_f),
            pitch: slice_f64(&pitch_f),
            bounce: slice_f64(&bounce_f),
            brake: slice_f64(&br),
            indicator: slice_i32(&ind),
            steer: slice_f64(&steer_f),
            spin: slice_f64(&spin_f),
            two_wheel: two,
            big,
            wheel_radius,
        });
    }
    out
}

fn park_rng(i: usize) -> (f64, f64) {
    // rng(('park', i)): dirt = uniform(.3,1); steer = choice([0,0,8,-14,22])
    let mut r = crate::math::rng(format!("('park', {i})"));
    let dirt = r.uniform(0.3, 1.0) as f64;
    let choices = [0.0f64, 0.0, 8.0, -14.0, 22.0];
    let steer = choices[r.choice(5)];
    (dirt, steer)
}

// =====================================================================================
// build() estático no frame escolhido
// =====================================================================================

fn tv_f32(params: &Value, keys: &[&str]) -> Option<f32> {
    for k in keys {
        if let Some(v) = params.get(*k) {
            match v {
                Value::Number(n) => return n.as_f64().map(|x| x as f32),
                Value::String(s) => return s.trim().replace(',', ".").parse().ok(),
                Value::Bool(b) => return Some(if *b { 1.0 } else { 0.0 }),
                _ => {}
            }
        }
    }
    None
}

fn tv_i64(params: &Value, keys: &[&str]) -> Option<i64> {
    for k in keys {
        if let Some(v) = params.get(*k) {
            match v {
                Value::Number(n) => {
                    if let Some(i) = n.as_i64() {
                        return Some(i);
                    }
                    if let Some(f) = n.as_f64() {
                        return Some(f.round() as i64);
                    }
                }
                Value::String(s) => return s.trim().parse().ok(),
                _ => {}
            }
        }
    }
    None
}

fn tv_bool(params: &Value, keys: &[&str]) -> Option<bool> {
    for k in keys {
        if let Some(v) = params.get(*k) {
            match v {
                Value::Bool(b) => return Some(*b),
                Value::Number(n) => return Some(n.as_f64().unwrap_or(0.0) != 0.0),
                Value::String(s) => {
                    let l = s.trim().to_ascii_lowercase();
                    return Some(matches!(l.as_str(), "1" | "true" | "sim" | "yes" | "on"));
                }
                _ => {}
            }
        }
    }
    None
}

fn cached_rig(kind: &str, variant: i64) -> Option<VehicleRig> {
    static CACHE: OnceLock<Mutex<HashMap<(String, usize), VehicleRig>>> = OnceLock::new();
    let d = vehicles::dims(kind)?;
    let v = variant.rem_euclid(d.variants as i64) as usize;
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = cache.lock().unwrap();
    let key = (kind.to_string(), v);
    if let Some(r) = map.get(&key) {
        return Some(r.clone());
    }
    let rig = vehicles::make(kind, variant)?;
    map.insert(key, rig.clone());
    Some(rig)
}

/// Gerador "trafego"/"traffic" — coloca os veículos nas ruas conforme `traffic.py` no frame
/// pedido (`frame`, 0..=241, padrão 120 = frame de referência). Params opcionais:
/// `quantidade` (limita os móveis, 0..=128; padrão todos), `estacionados` (bool, padrão true).
///
/// Retorna os Parts de todos os veículos (corpo + `_fl`/`_fr`/`_rear`; moto/cycle só corpo):
/// móveis nomeados `car000_kind`, ...; estacionados `stand_kind_N`. Aplica yaw/localização do
/// root, pitch/roll/lean/bounce do corpo e steer/spin das rodas do frame escolhido.
pub fn build(params: &Value, _seed: i64) -> Vec<Part> {
    let frame = tv_f32(params, &["frame", "quadro"])
        .map(|v| v as f64)
        .unwrap_or(REF as f64)
        .clamp(F0 as f64, F1 as f64);
    let limit = match tv_i64(params, &["quantidade", "q"]) {
        Some(q) => q.clamp(0, cast().len() as i64) as usize,
        None => cast().len(),
    };
    let estacionados = tv_bool(params, &["estacionados", "estacionado", "parked"]).unwrap_or(true);
    let kfs = keyframes();
    let mut out = Vec::new();
    for kf in kfs.iter().take(limit) {
        let Some(rig) = cached_rig(&kf.kind, kf.variant) else {
            continue;
        };
        let pose = kf.pose_at(frame);
        let r = pose.yaw.to_degrees() as f32;
        let root = Mat4::t(pose.x as f32, pose.y as f32, 0.0).mul(Mat4::r(r, 2));
        let body_local = if kf.two_wheel {
            Mat4::r((pose.roll.to_degrees()) as f32, 0)
        } else {
            Mat4::t(0.0, 0.0, pose.bounce as f32)
                .mul(Mat4::r(pose.pitch.to_degrees() as f32, 1))
                .mul(Mat4::r(pose.roll.to_degrees() as f32, 0))
        };
        let d = &rig.dims;
        let (fl, fr, rear) = if d.style.is_some() {
            let steer = pose.steer.to_degrees() as f32;
            let spin = pose.spin.to_degrees() as f32;
            (
                Mat4::t(d.ax_f, d.track, d.r)
                    .mul(Mat4::r(steer, 2))
                    .mul(Mat4::r(spin, 1)),
                Mat4::t(d.ax_f, -d.track, d.r)
                    .mul(Mat4::r(steer + 180.0, 2))
                    .mul(Mat4::r(-spin, 1)),
                Mat4::t(d.ax_r, 0.0, d.r).mul(Mat4::r(spin, 1)),
            )
        } else {
            (Mat4::IDENTITY, Mat4::IDENTITY, Mat4::IDENTITY)
        };
        let mut parts = vehicles::parts_from_rig(&rig, &kf.name, root, body_local, fl, fr, rear);
        out.append(&mut parts);
    }
    if estacionados {
        for (j, pk) in parked().iter().enumerate() {
            let Some(rig) = cached_rig(pk.kind, pk.variant) else {
                continue;
            };
            let (_dirt, steer) = park_rng(j);
            let root =
                Mat4::t(pk.x as f32, pk.y as f32, 0.0).mul(Mat4::r(pk.heading_deg as f32, 2));
            let (body_local, fl, fr, rear) = vehicles::static_locals(&rig.dims, steer as f32);
            let name = format!("stand_{}_{}", pk.kind, j + 1);
            let mut parts = vehicles::parts_from_rig(&rig, &name, root, body_local, fl, fr, rear);
            out.append(&mut parts);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material;
    use serde_json::json;
    use std::collections::HashSet;

    #[test]
    fn paths_tem_todos_os_nomes_e_sao_deterministicos() {
        let names = [
            "N1", "N2", "N3", "N12", "N21", "NR", "NP", "S1", "S2", "S21", "CN", "CR", "A1", "A2",
            "A3", "AR", "E1", "E2", "W1", "W2", "BR",
        ];
        let p = paths();
        assert_eq!(p.len(), names.len());
        for n in names {
            let path = p.get(n).unwrap_or_else(|| panic!("faltou {n}"));
            assert!(path.n > 100, "{n}: {} pontos", path.n);
            let (x, y) = path.at(10.0);
            assert!(x.is_finite() && y.is_finite());
            assert_eq!(path.at(10.0), (x, y));
        }
        // N1: em y=-100 a faixa está em -2.45 (fora da troca que começa em y=-22); cruza y=100 em ~-3.8.
        // Em y=214 (depois da segunda troca, y 72..100) a faixa fica em -3.8.
        let n1 = p.get("N1").unwrap();
        let s = n1.s_at_y(214.0);
        let (x, y) = n1.at(s);
        assert!((x + 3.8).abs() < 0.2, "N1 x={x}");
        assert!((y - 214.0).abs() < 0.6, "N1 y={y}");
        let s0 = n1.s_at_y(-100.0);
        let (x0, y0n) = n1.at(s0);
        assert!((x0 + 2.45).abs() < 0.2, "N1 x(y=-100)={x0}");
        assert!((y0n + 100.0).abs() < 0.6, "N1 y(y=-100)={y0n}");
        // S1 é reverso (começa no y alto)
        let s1 = p.get("S1").unwrap();
        let (_, y0) = s1.at(0.0);
        let (_, y1) = s1.at(s1.s[s1.n - 1]);
        assert!(y0 > y1, "S1 deveria ser reverso");
        // turns têm comprimento razoável e chegam ao destino
        let ar = p.get("AR").unwrap();
        let (xa, ya) = ar.at(ar.s[ar.n - 1]);
        assert!(
            (xa + 10.6).abs() < 0.5 && (ya + 330.0).abs() < 2.0,
            "{xa} {ya}"
        );
        let br = p.get("BR").unwrap();
        let (xb, yb) = br.at(br.s[br.n - 1]);
        assert!(
            (xb + 10.6).abs() < 0.9 && (yb + 330.0).abs() < 2.0,
            "{xb} {yb}"
        );
    }

    #[test]
    fn cast_e_parked_batem_com_o_script() {
        assert_eq!(cast().len(), 128);
        assert_eq!(parked().len(), 22);
        assert_eq!(cast().iter().filter(|c| c.kind == "cycle").count(), 5);
        assert_eq!(cast().iter().filter(|c| c.kind == "moto").count(), 1);
        let p = poses();
        assert_eq!(p.cars.len(), 128);
        assert_eq!(p.s[0].len(), 242);
        assert_eq!(p.full_s[0].len(), 278);
        // placement: todos os carros móveis chegam perto da referência no frame 120
        let pl = placement();
        assert_eq!(pl.len(), 128);
        let maxoff = pl.iter().map(|q| q.off_ref.abs()).fold(0.0f64, f64::max);
        assert!(maxoff < 12.0, "maior desvio da referência: {maxoff} m");
        // referência das posições: muitos carros praticamente no lugar (off <= 1.5m)
        let near = pl.iter().filter(|q| q.off_ref.abs() < 1.5).count();
        assert!(near > 90, "só {near} carros perto da referência");
    }

    #[test]
    fn footprints_faixas_e_frames() {
        let fp120 = footprints(120.0);
        assert_eq!(fp120.len(), 150);
        let p = poses();
        let parked_start = p.cars.len();
        // estacionados exatamente em PARKED
        for (j, pk) in parked().iter().enumerate() {
            let f = &fp120[parked_start + j];
            assert!(f.parked);
            assert!((f.x - pk.x).abs() < 1e-6 && (f.y - pk.y).abs() < 1e-6);
            assert!((f.yaw - pk.heading_deg.to_radians()).abs() < 1e-6);
            assert_eq!(f.speed, 0.0);
        }
        // faixas das ruas transversais no frame 120
        for (i, c) in p.cars.iter().enumerate() {
            let f = &fp120[i];
            assert!(
                f.x.is_finite() && f.y.is_finite() && f.yaw.is_finite() && f.speed.is_finite(),
                "{}",
                c.path
            );
            let y = f.y;
            match c.path {
                "A1" => assert!((y + 2.45).abs() < 0.7, "A1 y={y}"),
                "A2" => assert!((y + 5.55).abs() < 0.7, "A2 y={y}"),
                "A3" => assert!((y + 8.7).abs() < 0.7, "A3 y={y}"),
                "E1" => assert!((y - 76.4).abs() < 0.7, "E1 y={y}"),
                "E2" => assert!((y - 81.5).abs() < 0.7, "E2 y={y}"),
                "W1" => assert!((y - 88.1).abs() < 0.7, "W1 y={y}"),
                "W2" => assert!((y - 93.0).abs() < 0.7, "W2 y={y}"),
                _ => {}
            }
            // todos dentro dos limites da cidade do kit
            assert!(f.x > -210.0 && f.x < 175.0, "{} x={}", c.path, f.x);
            assert!(f.y > -345.0 && f.y < 415.0, "{} y={}", c.path, f.y);
        }
        // tráfego varia com o frame (carros móveis andam; estacionados não)
        let fp0 = footprints(0.0);
        let fp60 = footprints(60.0);
        let fp241 = footprints(241.0);
        let mut moved = 0usize;
        let mut max_disp = 0.0f64;
        for i in 0..parked_start {
            let d = (fp0[i].x - fp120[i].x).hypot(fp0[i].y - fp120[i].y);
            let d2 = (fp60[i].x - fp120[i].x).hypot(fp60[i].y - fp120[i].y);
            let d3 = (fp120[i].x - fp241[i].x).hypot(fp120[i].y - fp241[i].y);
            if d > 0.5 || d2 > 0.5 || d3 > 0.5 {
                moved += 1;
            }
            max_disp = max_disp.max(d.max(d2).max(d3));
        }
        assert!(moved > 100, "só {moved} veículos se moveram");
        assert!(max_disp > 20.0, "deslocamento máximo baixo: {max_disp}");
        for j in parked_start..fp120.len() {
            assert_eq!(fp0[j].x, fp120[j].x);
            assert_eq!(fp241[j].x, fp120[j].x);
        }
        // interpolação fracionária
        let f1205 = footprints(120.5);
        assert_eq!(f1205.len(), 150);
        assert!(f1205[0].x.is_finite());
    }

    #[test]
    fn keyframes_e_animacao_coerentes() {
        let kfs = keyframes();
        assert_eq!(kfs.len(), 128);
        assert_eq!(kfs[0].name, "car000_sedan");
        for kf in kfs {
            for key in [
                "x",
                "y",
                "yaw",
                "roll",
                "pitch",
                "bounce",
                "brake",
                "indicator",
                "steer",
                "spin",
            ] {
                let len = match key {
                    "x" => kf.x.len(),
                    "y" => kf.y.len(),
                    "yaw" => kf.yaw.len(),
                    "roll" => kf.roll.len(),
                    "pitch" => kf.pitch.len(),
                    "bounce" => kf.bounce.len(),
                    "brake" => kf.brake.len(),
                    "indicator" => kf.indicator.len(),
                    "steer" => kf.steer.len(),
                    _ => kf.spin.len(),
                };
                assert_eq!(len, 242, "{} {key}", kf.name);
            }
            assert!(kf.color.iter().all(|&c| (0.0..=0.85).contains(&c)));
            assert!((0.1..0.8).contains(&kf.dirt));
            assert!(kf.metal >= 0.0 && kf.metal <= 0.9);
            assert_eq!(kf.two_wheel, matches!(kf.kind.as_str(), "moto" | "cycle"));
            if kf.two_wheel {
                assert!(kf.steer.iter().all(|&s| s == 0.0));
                assert!(kf.spin.iter().all(|&s| s == 0.0));
                assert!(kf.pitch.iter().all(|&s| s == 0.0));
            } else {
                assert!(kf.steer.iter().all(|&s| s.abs() <= 0.6501));
                assert!(kf.spin.iter().all(|v| v.is_finite()));
                assert!(kf.brake.iter().all(|&b| b == 0.0 || b == 1.0));
                assert!(kf.indicator.iter().all(|&i| (0..=3).contains(&i)));
            }
            let p = kf.pose_at(120.0);
            assert!(p.x.is_finite() && p.y.is_finite() && p.yaw.is_finite());
            assert!(p.pitch.is_finite() && p.roll.is_finite() && p.bounce.is_finite());
            // pose_at fracionário interpola linearmente (curvas geométricas)
            let a = kf.pose_at(10.0);
            let b = kf.pose_at(11.0);
            let m = kf.pose_at(10.5);
            assert!((m.x - 0.5 * (a.x + b.x)).abs() < 1e-6);
            assert!((m.y - 0.5 * (a.y + b.y)).abs() < 1e-6);
            // freio/indicador são curvas constantes: frame 10.5 mantém o valor do frame 10
            assert_eq!(m.brake, a.brake);
            assert_eq!(m.indicator, a.indicator);
        }
        // indicadores existem em N3/N12/N21/S21 e nos carros com ind explícito
        let any_ind = kfs.iter().any(|k| k.indicator.iter().any(|&v| v != 0));
        assert!(any_ind, "nenhum indicador animado");
        let any_brake = kfs.iter().any(|k| k.brake.iter().any(|&v| v > 0.0));
        assert!(any_brake, "nenhum freio animado");
    }

    #[test]
    fn check_e_overlaps_sao_finitos_e_estaveis() {
        let bad = check(0.10);
        // o script tolera os overlaps impressos; aqui checamos que a lista é determinística e
        // que folgas são finitas (não deve explodir com dezenas de colisões grosseiras)
        assert!(bad.len() < 40, "overlaps demais: {}", bad.len());
        for o in &bad {
            assert!(o.clearance.is_finite());
            assert!(o.frame0 <= o.frame1);
            assert!(o.frame0 >= 0 && o.frame1 <= F1);
        }
        let clean = check(0.0001);
        assert!(clean.len() <= bad.len());
    }

    #[test]
    fn build_estatico_posiciona_e_varia_com_frame() {
        // subconjunto pequeno dos móveis em duas poses
        let a = build(
            &json!({"frame": 120, "quantidade": 10, "estacionados": false}),
            1,
        );
        // 10 primeiros do CAST são todos de 4 rodas (sedan/taxi/suv/van/taxi_suv)
        assert_eq!(
            a.len(),
            40,
            "nomes: {:?}",
            a.iter().map(|p| &p.name).take(12).collect::<Vec<_>>()
        );
        assert_eq!(a[0].name, "car000_sedan");
        assert_eq!(a[1].name, "car000_sedan_fl");
        assert_eq!(a[2].name, "car000_sedan_fr");
        assert_eq!(a[3].name, "car000_sedan_rear");
        let mats: HashSet<&str> = a
            .iter()
            .flat_map(|p| p.mesh.slots.iter().map(String::as_str))
            .collect();
        for s in mats {
            assert!(material::has(s), "material {s:?} ausente");
        }
        let b = build(
            &json!({"frame": 120, "quantidade": 10, "estacionados": false}),
            1,
        );
        assert_eq!(a.len(), b.len());
        for (pa, pb) in a.iter().zip(b.iter()) {
            assert_eq!(pa.name, pb.name);
            assert_eq!(pa.mesh.verts, pb.mesh.verts);
        }
        let c = build(
            &json!({"frame": 0, "quantidade": 10, "estacionados": false}),
            1,
        );
        assert_eq!(c.len(), a.len());
        assert_ne!(
            a[0].mesh.verts[0], c[0].mesh.verts[0],
            "móveis deveriam mudar de posição entre frames"
        );
        // estacionados entram e ficam fixos entre frames
        let e120 = build(&json!({"frame": 120, "quantidade": 0}), 1);
        let e0 = build(&json!({"frame": 0, "quantidade": 0}), 1);
        assert_eq!(e120.len(), 22 * 4);
        assert_eq!(e120.len(), e0.len());
        for (p, q) in e120.iter().zip(e0.iter()) {
            assert_eq!(p.name, q.name);
            assert_eq!(p.mesh.verts, q.mesh.verts);
        }
        assert!(e120[0].name.starts_with("stand_"));
        let empty = build(
            &json!({"frame": 120, "quantidade": 0, "estacionados": false}),
            1,
        );
        assert!(empty.is_empty());
        // incluindo motos/bicicletas: corpo único por veículo
        let all = build(&json!({"frame": 120, "estacionados": false}), 1);
        assert_eq!(all.len(), 122 * 4 + 6, "partes: {}", all.len());
        let bodies = all
            .iter()
            .filter(|p| {
                p.name.starts_with("car")
                    && !p.name.contains("_fl")
                    && !p.name.contains("_fr")
                    && !p.name.ends_with("_rear")
            })
            .count();
        assert_eq!(bodies, 128);
    }
}
