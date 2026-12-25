//! Port fiel de `source/assets/vehicles.py` (biblioteca de veículos original, sem marca, em
//! metros). Eixos locais: +X = frente do veículo, +Y = lado esquerdo, z=0 = asfalto, origem no
//! meio do comprimento.
//!
//! Cobertura: curvas `pch`/`stations`, lofts analíticos (`section`/`cabin`/`loft`/`cap`),
//! painéis/superfícies (`patch`/`line`), rodas (`wheel`, `lathe`, `tyre`, eixos com rodado duplo),
//! toda a família de carros (`car` + `SEDAN`/`SUV`/`HATCH`/`PICKUP`/`VAN`/`MINIVAN`/`TAXI_SUV`),
//! táxis, polícia, picape, van, caminhões (`box`, `cargo`), ônibus (`bus`, `school`), moto e
//! bicicleta, letreiros/placas (`text`/`face`/`plate`/`taxi_bits`), assentos/ocupantes
//! (`seat`/`person`/`rider`/`mirror`/`flare`), registro `KINDS`, `make`/`rig`/`put` e a grade de
//! revisão `build()`.
//!
//! API pública principal:
//! - [`build`] (`generator` "veiculos"/"vehicles"): modo preview (grade fiel do `build()` Python),
//!   modo `kind`/`tipo` (um veículo posicionado) e modo legado de faixas
//!   (`quantidade`/`comprimento`/`faixas`/`largura_faixa`) com os modelos fiéis;
//! - [`make`]/[`build_kind`]/[`put`]/[`add_put`] para reutilização por harbour/village e traffic;
//! - [`text`], [`ell`], [`face`], [`plate`], [`lathe`], [`pch`] helpers geométricos fiéis.
//!
//! Cores/metal/dirt do Python são propriedades de objeto (Object Info) e não alteram a geometria;
//! ficam expostas nas APIs (`color`, `metal`, `dirt`) e nos keyframes de `traffic.rs`.

use crate::math::*;
use crate::mesh::{Builder, Mesh, Part};
use serde_json::Value;
use std::collections::HashMap;
use std::f32::consts::PI;
use std::rc::Rc;

// =====================================================================================
// Curvas e utilidades vetoriais (porte fiel das helpers numpy do veiculos.py)
// =====================================================================================

type Curve = Rc<dyn Fn(f32) -> f32>;
type Surf = Box<dyn Fn(f32, f32) -> V3>;

/// Curva cúbica monótona por (x, y) — `pch(*pts)` do Python.
#[derive(Clone, Debug)]
pub struct Pch {
    xs: Vec<f32>,
    ys: Vec<f32>,
    ms: Vec<f32>,
}

impl Pch {
    pub fn new(pts: &[(f32, f32)]) -> Pch {
        let mut p = pts.to_vec();
        p.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let n = p.len();
        let xs: Vec<f32> = p.iter().map(|q| q.0).collect();
        let ys: Vec<f32> = p.iter().map(|q| q.1).collect();
        let mut hs = Vec::new();
        let mut d = Vec::new();
        for i in 0..n.saturating_sub(1) {
            let h = xs[i + 1] - xs[i];
            hs.push(h);
            d.push((ys[i + 1] - ys[i]) / h);
        }
        let mut ms = vec![0.0f32; n];
        if n >= 2 {
            ms[0] = d[0];
            ms[n - 1] = d[n - 2];
            for i in 1..n - 1 {
                ms[i] = if d[i - 1] * d[i] <= 0.0 {
                    0.0
                } else {
                    2.0 * d[i - 1] * d[i] / (d[i - 1] + d[i])
                };
            }
        }
        Pch { xs, ys, ms }
    }
    pub fn eval(&self, q: f32) -> f32 {
        let n = self.xs.len();
        if n == 0 {
            return 0.0;
        }
        if n == 1 {
            return self.ys[0];
        }
        let q = q.clamp(self.xs[0], self.xs[n - 1]);
        // np.searchsorted(x, q, 'right') - 1, limitado a 0..len(h)-1
        let mut i = match self
            .xs
            .binary_search_by(|v| v.partial_cmp(&q).unwrap_or(std::cmp::Ordering::Equal))
        {
            Ok(pos) => pos,
            Err(pos) => pos.saturating_sub(1),
        };
        if i >= n - 1 {
            i = n - 2;
        }
        let h = self.xs[i + 1] - self.xs[i];
        let t = (q - self.xs[i]) / h;
        let t2 = t * t;
        let t3 = t2 * t;
        (2.0 * t3 - 3.0 * t2 + 1.0) * self.ys[i]
            + (t3 - 2.0 * t2 + t) * h * self.ms[i]
            + (3.0 * t2 - 2.0 * t3) * self.ys[i + 1]
            + (t3 - t2) * h * self.ms[i + 1]
    }
}

/// `pch(*pts)` retornando closure compartilhável.
pub fn pch(pts: &[(f32, f32)]) -> Curve {
    let p = Pch::new(pts);
    Rc::new(move |x| p.eval(x))
}

fn round5(x: f32) -> f32 {
    // np.round(x, 5): arredonda para 5 casas (empate para par é irrelevante nas chaves do kit)
    let s = 1e5f32;
    ((x * s).round()) / s
}

/// `stations(a, b, step, keys=())` do Python.
pub fn stations(a: f32, b: f32, step: f32, keys: &[f32]) -> Vec<f32> {
    let mut k: Vec<f32> = keys
        .iter()
        .copied()
        .filter(|&q| q >= a - 1e-6 && q <= b + 1e-6)
        .chain([a, b])
        .map(round5)
        .collect();
    k.sort_by(|x, y| x.partial_cmp(y).unwrap());
    k.dedup();
    let n = ((b - a) / step).round() as i32 + 1;
    let nu = n.max(2) as usize;
    let mut u = linspace(a, b, nu);
    let lim = step * 0.3;
    u.retain(|&q| {
        k.iter()
            .map(|&kk| (q - kk).abs())
            .fold(f32::INFINITY, f32::min)
            > lim
    });
    k.extend(u);
    k.sort_by(|x, y| x.partial_cmp(y).unwrap());
    k.dedup_by(|x, y| (*x - *y).abs() < 1e-5);
    k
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

fn arange(a: f32, b: f32, step: f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut k = 0i64;
    loop {
        let x = a + k as f32 * step;
        if x >= b - 1e-7 {
            break;
        }
        out.push(x);
        k += 1;
    }
    out
}

fn uniq_sorted(v: Vec<f32>) -> Vec<f32> {
    let mut out = v;
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    out
}

/// `faces(nx, nv, flip=False)` do Python: grade de quads `(nx-1)×(nv-1)`.
fn faces(nx: usize, nv: usize, flip: bool) -> Vec<Vec<u32>> {
    let mut out = Vec::with_capacity(nx.saturating_sub(1) * nv.saturating_sub(1));
    for i in 0..nx.saturating_sub(1) {
        for j in 0..nv.saturating_sub(1) {
            let a = (i * nv + j) as u32;
            let b = a + nv as u32;
            let f = if flip {
                vec![a + 1, b + 1, b, a]
            } else {
                vec![a, b, b + 1, a + 1]
            };
            out.push(f);
        }
    }
    out
}

// =====================================================================================
// VB: MB com transformação corrente (porte de VB em vehicles.py)
// =====================================================================================

struct VB {
    b: Builder,
    m: Option<Mat4>,
}

impl VB {
    fn new(seed: &str) -> Self {
        VB {
            b: Builder::new(seed),
            m: None,
        }
    }
    /// Executa um primitivo do Builder em espaço local e aplica a transformação corrente `VB.M`
    /// aos vértices, preservando o stream rng exatamente como `VB.add`.
    fn local<F: FnOnce(&mut Builder)>(&mut self, f: F) {
        let mut tmp = Builder::with_rng(&self.b.seed, self.b.rng.clone());
        f(&mut tmp);
        self.b.rng = tmp.rng;
        for mut blk in tmp.blocks.drain(..) {
            if let Some(m) = self.m {
                for p in &mut blk.v {
                    *p = m.point(*p);
                }
            }
            self.b.blocks.push(blk);
        }
    }
    fn add(
        &mut self,
        mut verts: Vec<V3>,
        faces: Vec<Vec<u32>>,
        mat: &str,
        uv: Option<Vec<Vec<[f32; 2]>>>,
        rnd: Option<f32>,
        smooth: bool,
    ) {
        if let Some(m) = self.m {
            for p in &mut verts {
                *p = m.point(*p);
            }
        }
        self.b.add(verts, faces, mat, uv, rnd, smooth);
    }
    fn box_(&mut self, lo: V3, hi: V3, mat: &str, bevel: f32) {
        self.local(|b| {
            b.boxm(lo, hi, mat, bevel, None, None, "");
        });
    }
    fn box_m(&mut self, lo: V3, hi: V3, mat: &str, bevel: f32, m: Mat4) {
        self.local(|b| {
            b.boxm(lo, hi, mat, bevel, Some(m), None, "");
        });
    }
    fn beam(&mut self, p0: V3, p1: V3, w: f32, h: f32, mat: &str, up: V3, bevel: f32) {
        self.local(|b| {
            b.beam(p0, p1, w, h, mat, up, bevel, None);
        });
    }
    #[allow(clippy::too_many_arguments)]
    fn cyl(&mut self, p0: V3, p1: V3, r: f32, mat: &str, seg: usize, r2: Option<f32>) {
        self.local(|b| {
            b.cyl(p0, p1, r, mat, seg, r2, true, None, true);
        });
    }
    fn tube(&mut self, pts: &[V3], r: f32, mat: &str, seg: usize, bend: Option<f32>) {
        self.local(|b| {
            b.tube(pts, r, mat, seg, bend, true, None);
        });
    }
    fn ring(
        &mut self,
        c: V3,
        r_out: f32,
        r_in: f32,
        h: f32,
        mat: &str,
        seg: usize,
        m: Option<Mat4>,
    ) {
        self.local(|b| {
            b.ring(c, r_out, r_in, h, mat, seg, m, None);
        });
    }
    fn quad(&mut self, a: V3, b: V3, c: V3, d: V3, mat: &str) {
        self.local(|bld| {
            bld.quad(a, b, c, d, mat, None, None);
        });
    }
    fn text(&mut self, s: &str, m: Mat4, h: f32, mat: &str, wide: f32, bold: f32, bend: f32) {
        let mm = match self.m {
            Some(bm) => bm.mul(m),
            None => m,
        };
        text(&mut self.b, s, mm, h, mat, wide, bold, bend);
    }
    fn build(&mut self) -> Mesh {
        self.b.build()
    }
}

// =====================================================================================
// Loft, cap, patch, line (porte vetorial fiel)
// =====================================================================================

const VS: [f32; 20] = [
    0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0, 1.2, 1.4, 1.6, 1.8, 2.0, 2.1666667,
    2.3333333, 2.5, 2.6666667, 2.8333333, 3.0,
];

fn emit(b: &mut VB, v: &[V3], fs: &[Vec<u32>], mats: &[&'static str], rnd: f32, smooth: bool) {
    let mut names: Vec<&'static str> = mats.iter().copied().filter(|m| !m.is_empty()).collect();
    names.sort_unstable();
    names.dedup();
    for name in names {
        let selected: Vec<&Vec<u32>> = fs
            .iter()
            .zip(mats.iter())
            .filter(|(_, m)| **m == name)
            .map(|(f, _)| f)
            .collect();
        if selected.is_empty() {
            continue;
        }
        let mut idx: Vec<u32> = selected.iter().flat_map(|f| f.iter().copied()).collect();
        idx.sort_unstable();
        idx.dedup();
        let verts: Vec<V3> = idx.iter().map(|&i| v[i as usize]).collect();
        let out_fs: Vec<Vec<u32>> = selected
            .iter()
            .map(|f| {
                f.iter()
                    .map(|&i| idx.binary_search(&i).unwrap() as u32)
                    .collect()
            })
            .collect();
        b.add(verts, out_fs, name, None, Some(rnd), smooth);
    }
}

/// `loft(b, P, xs, matfn, vs=VS, rnd=.5)`.
fn loft(
    b: &mut VB,
    p: &dyn Fn(f32, f32) -> V3,
    xs: &[f32],
    vs: &[f32],
    matfn: &dyn Fn(f32, f32) -> &'static str,
    rnd: f32,
) {
    if xs.len() < 2 || vs.len() < 2 {
        return;
    }
    let mut v: Vec<f32> = Vec::with_capacity(2 * vs.len() - 1);
    for &q in vs {
        v.push(-q);
    }
    for &q in vs.iter().rev().skip(1) {
        v.push(q);
    }
    let nx = xs.len();
    let nv = v.len();
    let mut qv = Vec::with_capacity(nx * nv);
    for &x in xs {
        for &vv in &v {
            qv.push(p(x, vv));
        }
    }
    let mut mv: Vec<f32> = (0..nv - 1).map(|j| 0.5 * (v[j] + v[j + 1])).collect();
    if vs.len() >= 1 {
        mv[vs.len() - 1] = 0.5 * (vs[vs.len() - 1] + vs[vs.len() - 2]);
    }
    let mut mats: Vec<&'static str> = Vec::with_capacity((nx - 1) * (nv - 1));
    for i in 0..nx - 1 {
        let xc = 0.5 * (xs[i] + xs[i + 1]);
        for &vc in &mv {
            mats.push(matfn(xc, vc));
        }
    }
    let fs = faces(nx, nv, false);
    emit(b, &qv, &fs, &mats, rnd, true);
}

/// `cap(b, P, x, sign, bulge, matfn, vs=VS, n=14, rnd=.5)`.
fn cap(
    b: &mut VB,
    p: &dyn Fn(f32, f32) -> V3,
    x: f32,
    sign: f32,
    bulge: f32,
    vs: &[f32],
    n: usize,
    matfn: &dyn Fn(f32, f32) -> &'static str,
    rnd: f32,
) {
    let s = linspace(-1.0, 1.0, n + 1);
    let e: Vec<V3> = vs.iter().map(|&vv| p(x, vv)).collect();
    let mut verts = Vec::with_capacity(vs.len() * (n + 1));
    for i in 0..vs.len() {
        let hv = vs[i].clamp(0.0, 2.0) / 2.0;
        let sinv = (PI * (hv * 0.9 + 0.08).clamp(0.0, 1.0)).sin();
        for &sj in &s {
            let xx = e[i][0] + sign * bulge * (1.0 - sj * sj) * sinv;
            verts.push([xx, e[i][1] * sj, e[i][2]]);
        }
    }
    let mut mats = Vec::with_capacity((vs.len() - 1) * n);
    for i in 0..vs.len() - 1 {
        let vc = 0.5 * (vs[i] + vs[i + 1]);
        for j in 0..n {
            let sc = 0.5 * (s[j] + s[j + 1]);
            mats.push(matfn(vc, sc));
        }
    }
    let fs = faces(vs.len(), n + 1, sign > 0.0);
    emit(b, &verts, &fs, &mats, rnd, true);
}

fn normal(p: &dyn Fn(f32, f32) -> V3, x: f32, v: f32) -> V3 {
    let e = 1e-3;
    let a = sub(p(x + e, v), p(x - e, v));
    let w = v.clamp(-2.995, 2.995);
    let b = sub(p(x, w + e), p(x, w - e));
    let mut n = cross(a, b);
    let l = len(n);
    for c in &mut n {
        *c /= l + 1e-12;
    }
    let s = if v < 0.0 { 1.0 } else { -1.0 };
    mul(n, s)
}

fn out_normal(p: &dyn Fn(f32, f32) -> V3, x: f32, v: f32) -> (V3, V3) {
    let mut n = normal(p, x, v);
    let q = p(x, v);
    let mut w = sub(q, [0.0, 0.0, 0.6]);
    w[0] = 0.0;
    if dot(n, w) < 0.0 {
        n = neg(n);
    }
    (q, n)
}

#[allow(clippy::too_many_arguments)]
fn patch(
    b: &mut VB,
    p: &dyn Fn(f32, f32) -> V3,
    x0: f32,
    x1: f32,
    v0: f32,
    v1: f32,
    off: f32,
    mat: &str,
    nx: Option<usize>,
    nv: usize,
    sym: Option<f32>,
    rnd: f32,
    slant: f32,
) {
    let nx = nx.unwrap_or_else(|| {
        let q = ((x1 - x0).abs() / 0.08) as i32 + 1;
        q.max(2) as usize
    });
    let xs = linspace(x0, x1, nx + 1);
    let ws = linspace(v0, v1, nv + 1);
    let sides: Vec<f32> = match sym {
        None => vec![1.0, -1.0],
        Some(s) => vec![s],
    };
    for sg in sides {
        let mut verts = Vec::with_capacity((nx + 1) * (nv + 1));
        for &xi in &xs {
            for &wj in &ws {
                let xx = xi + slant * (wj - v0) / (v1 - v0);
                let (q, n) = out_normal(p, xx, sg * wj);
                verts.push(add(q, mul(n, off)));
            }
        }
        let fs = faces(nx + 1, nv + 1, sg > 0.0);
        b.add(verts, fs, mat, None, Some(rnd), true);
    }
}

#[allow(clippy::too_many_arguments)]
fn line(
    b: &mut VB,
    p: &dyn Fn(f32, f32) -> V3,
    pts: &[(f32, f32)],
    w: f32,
    mat: &str,
    off: f32,
    sym: Option<f32>,
    step: f32,
) {
    if pts.is_empty() {
        return;
    }
    let mut a: Vec<[f32; 2]> = vec![[pts[0].0, pts[0].1]];
    for seg in pts.windows(2) {
        let p0 = seg[0];
        let p1 = seg[1];
        let n = 2.max((((p1.0 - p0.0).abs() + 0.5 * (p1.1 - p0.1).abs()) / step) as i32) as usize;
        for t in linspace(0.0, 1.0, n + 1).into_iter().skip(1) {
            a.push([p0.0 + (p1.0 - p0.0) * t, p0.1 + (p1.1 - p0.1) * t]);
        }
    }
    let sides: Vec<f32> = match sym {
        None => vec![1.0, -1.0],
        Some(s) => vec![s],
    };
    let n = a.len();
    for sg in sides {
        let mut q = Vec::with_capacity(n);
        let mut nn = Vec::with_capacity(n);
        for pt in &a {
            let (qq, nnn) = out_normal(p, pt[0], sg * pt[1]);
            q.push(qq);
            nn.push(nnn);
        }
        let mut t = Vec::with_capacity(n);
        for i in 0..n {
            t.push(if n == 1 {
                [0.0; 3]
            } else if i == 0 {
                sub(q[1], q[0])
            } else if i == n - 1 {
                sub(q[n - 1], q[n - 2])
            } else {
                mul(sub(q[i + 1], q[i - 1]), 0.5)
            });
        }
        let mut verts = Vec::with_capacity(n * 2);
        for i in 0..n {
            let mut s = cross(nn[i], t[i]);
            let l = len(s);
            for c in &mut s {
                *c /= l + 1e-12;
            }
            let qq = add(q[i], mul(nn[i], off));
            verts.push(sub(qq, mul(s, w / 2.0)));
            verts.push(add(qq, mul(s, w / 2.0)));
        }
        let fs = faces(n, 2, false);
        b.add(verts, fs, mat, None, Some(0.5), true);
    }
}

fn at(p: &dyn Fn(f32, f32) -> V3, x: f32, v: f32) -> V3 {
    p(x, v)
}

// =====================================================================================
// Superfícies analíticas: section e cabin
// =====================================================================================

#[allow(clippy::too_many_arguments)]
fn section(
    zd: Curve,
    w: Curve,
    zs: Curve,
    r: f32,
    tuck: (f32, f32),
    crown: f32,
    arches: Vec<(f32, f32, f32)>,
    crease: f32,
) -> Surf {
    let sp_max = if arches.is_empty() {
        0.0
    } else {
        arches
            .iter()
            .map(|a| a.1 + a.2)
            .fold(f32::NEG_INFINITY, f32::max)
            + 0.02
    };
    Box::new(move |x: f32, v: f32| {
        let a = v.abs();
        let sg = if v < 0.0 { -1.0 } else { 1.0 };
        let zt = zd(x);
        let hw = w(x);
        let base = zs(x);
        let zb = base;
        let mut z0 = base;
        for &(xc, zc, rr) in &arches {
            let k = rr * rr - (x - xc) * (x - xc);
            if k > 0.0 {
                z0 = z0.max(zc + k.max(0.0).sqrt());
            }
        }
        let rr = r.min(0.42 * (zt - z0).max(0.01));
        let ze = zt - rr;
        let t = a.clamp(0.0, 1.0);
        let mut z = z0 + t * (ze - z0);
        if !arches.is_empty() {
            let sp = sp_max.min(zb + 0.97 * (ze - zb));
            let ts = (sp - zb) / (ze - zb);
            z = if t < ts {
                z0 + t / ts * (sp - z0)
            } else {
                zb + t * (ze - zb)
            };
        }
        let k = ((z - 0.18) / (zt - 0.18).max(0.05)).clamp(0.0, 1.0);
        let mut y = hw
            - tuck.0 * (((0.42 - k).clamp(0.0, 1.0) / 0.42).powi(2))
            - tuck.1 * (((k - 0.5) / 0.5).clamp(0.0, 1.0)).powf(1.5)
            + crease * (-((k - 0.70) / 0.07).powi(2)).exp();
        let ye = hw
            - tuck.1
                * ((((ze - 0.18) / (zt - 0.18).max(0.05) - 0.5) / 0.5).clamp(0.0, 1.0)).powf(1.5);
        let c = (a - 1.0).clamp(0.0, 1.0) * PI / 2.0;
        if a > 1.0 {
            y = ye - rr * 1.5 * (1.0 - c.cos());
            z = ze + rr * c.sin();
        }
        let yt = ye - 1.5 * rr;
        let q = (a - 2.0).clamp(0.0, 1.0);
        if a > 2.0 {
            y = yt * (1.0 - q);
            z = zt + crown * (1.0 - (1.0 - q).powi(2));
        }
        let xo = x; // section() do carro não usa bow
        [xo, sg * y, z]
    })
}

#[allow(clippy::too_many_arguments)]
fn cabin(
    zd: Curve,
    roof: Curve,
    w: Curve,
    inset: f32,
    tumble: f32,
    h_cabin: f32,
    r: f32,
    crown: f32,
    bow: Curve,
) -> Surf {
    Box::new(move |x: f32, v: f32| {
        let a = v.abs();
        let sg = if v < 0.0 { -1.0 } else { 1.0 };
        let zb = zd(x) - 0.03;
        let zt = roof(x).max(zb + 0.004);
        let h = zt - zb;
        let hb = w(x) - inset;
        let rr = r.min(0.42 * h);
        let hc = (h_cabin - zb).max(0.2);
        let mut z = zb + a.clamp(0.0, 1.0) * (h - rr);
        let mut y = hb - tumble * (z - zb) / hc;
        let ye = hb - tumble * (h - rr) / hc;
        let c = (a - 1.0).clamp(0.0, 1.0) * PI / 2.0;
        if a > 1.0 {
            y = ye - rr * 1.3 * (1.0 - c.cos());
            z = zt - rr + rr * c.sin();
        }
        let yt = ye - 1.3 * rr;
        let q = (a - 2.0).clamp(0.0, 1.0);
        if a > 2.0 {
            y = yt * (1.0 - q);
            z = zt + crown * (1.0_f32).min(h / 0.35) * (1.0 - (1.0 - q).powi(2));
        }
        let xo = x + bow(x) * (1.0 - (y / hb).powi(2));
        [xo, sg * y, z]
    })
}

// =====================================================================================
// Pequenas peças: lathe, ell, text, face, plate, wheel, seat, person, mirror, flare
// =====================================================================================

fn lathe_geom(prof: &[(f32, f32)], seg: usize, m: Option<Mat4>) -> (Vec<V3>, Vec<Vec<u32>>) {
    let mut verts = Vec::with_capacity(prof.len() * (seg + 1));
    for &(r, h) in prof {
        for j in 0..=seg {
            let a = j as f32 * 2.0 * PI / seg as f32;
            verts.push([r * a.cos(), h, r * a.sin()]);
        }
    }
    if let Some(mm) = m {
        for p in &mut verts {
            *p = mm.point(*p);
        }
    }
    let fs = faces(prof.len(), seg + 1, false);
    (verts, fs)
}

/// `lathe(b, prof, seg, mat, m=None, rnd=.5)` sobre um [`Builder`] cru.
pub fn lathe(
    b: &mut Builder,
    prof: &[(f32, f32)],
    seg: usize,
    mat: &str,
    m: Option<Mat4>,
    rnd: f32,
) {
    let (v, f) = lathe_geom(prof, seg, m);
    b.add(v, f, mat, None, Some(rnd), true);
}

fn lathe_vb(b: &mut VB, prof: &[(f32, f32)], seg: usize, mat: &str, m: Option<Mat4>, rnd: f32) {
    let (v, f) = lathe_geom(prof, seg, m);
    b.add(v, f, mat, None, Some(rnd), true);
}

fn ell_geom(c: V3, r: V3, n: usize, m: Option<Mat4>) -> (Vec<V3>, Vec<Vec<u32>>) {
    let us = linspace(0.0, 2.0 * PI, n + 1);
    let vnum = n / 2 + 1;
    let vs = linspace(-PI / 2.0, PI / 2.0, vnum);
    let mut verts = Vec::with_capacity((n + 1) * vnum);
    for &u in &us {
        for &vv in &vs {
            let mut p = [
                u.cos() * vv.cos() * r[0] + c[0],
                u.sin() * vv.cos() * r[1] + c[1],
                vv.sin() * r[2] + c[2],
            ];
            if let Some(mm) = m {
                p = mm.point(p);
            }
            verts.push(p);
        }
    }
    let fs = faces(n + 1, vnum, false);
    (verts, fs)
}

/// `ell(b, c, r, mat, n=10, m=None, rnd=None)` sobre um [`Builder`] cru.
#[allow(clippy::too_many_arguments)]
pub fn ell(b: &mut Builder, c: V3, r: V3, mat: &str, n: usize, m: Option<Mat4>, rnd: Option<f32>) {
    let (v, f) = ell_geom(c, r, n, m);
    b.add(v, f, mat, None, rnd, true);
}

#[allow(clippy::too_many_arguments)]
fn ell_vb(b: &mut VB, c: V3, r: V3, mat: &str, n: usize, m: Option<Mat4>, rnd: Option<f32>) {
    let (v, f) = ell_geom(c, r, n, m);
    b.add(v, f, mat, None, rnd, true);
}

// ---------------------------------------------------------------- font vetorial simples
// Traços normalizados em uma caixa de altura 1 (y 0..1) e largura 0.56 (x 0..0.56).
// O Blender usa a fonte Bfont embutida; a engine não tem motor de fonte, então este conjunto de
// traços reproduz a mesma escala/centragem/leitura do `text()` (altura de caixa h, wide, bend).
const GLYPH_W: f32 = 0.56;
const GLYPH_ADVANCE: f32 = 0.72;

fn glyph_segments(ch: char) -> Vec<(f32, f32, f32, f32)> {
    let mut s: Vec<(f32, f32, f32, f32)> = Vec::new();
    let mut add = |x0: f32, y0: f32, x1: f32, y1: f32| s.push((x0 * GLYPH_W, y0, x1 * GLYPH_W, y1));
    match ch {
        ' ' => {}
        'A' => {
            add(0.0, 0.0, 0.0, 0.72);
            add(0.0, 0.72, 0.14, 1.0);
            add(0.14, 1.0, 0.42, 1.0);
            add(0.42, 1.0, 0.56, 0.72);
            add(0.56, 0.72, 0.56, 0.0);
            add(0.0, 0.42, 0.56, 0.42);
        }
        'B' => {
            add(0.0, 0.0, 0.0, 1.0);
            add(0.0, 1.0, 0.40, 1.0);
            add(0.40, 1.0, 0.54, 0.86);
            add(0.54, 0.86, 0.54, 0.62);
            add(0.54, 0.62, 0.40, 0.50);
            add(0.0, 0.50, 0.40, 0.50);
            add(0.40, 0.50, 0.56, 0.36);
            add(0.56, 0.36, 0.56, 0.14);
            add(0.56, 0.14, 0.40, 0.0);
            add(0.40, 0.0, 0.0, 0.0);
        }
        'C' => {
            add(0.56, 0.84, 0.42, 1.0);
            add(0.42, 1.0, 0.14, 1.0);
            add(0.14, 1.0, 0.0, 0.84);
            add(0.0, 0.84, 0.0, 0.16);
            add(0.0, 0.16, 0.14, 0.0);
            add(0.14, 0.0, 0.42, 0.0);
            add(0.42, 0.0, 0.56, 0.16);
        }
        'D' => {
            add(0.0, 0.0, 0.0, 1.0);
            add(0.0, 1.0, 0.34, 1.0);
            add(0.34, 1.0, 0.56, 0.78);
            add(0.56, 0.78, 0.56, 0.22);
            add(0.56, 0.22, 0.34, 0.0);
            add(0.34, 0.0, 0.0, 0.0);
        }
        'E' => {
            add(0.0, 0.0, 0.0, 1.0);
            add(0.0, 1.0, 0.54, 1.0);
            add(0.0, 0.50, 0.46, 0.50);
            add(0.0, 0.0, 0.54, 0.0);
        }
        'F' => {
            add(0.0, 0.0, 0.0, 1.0);
            add(0.0, 1.0, 0.54, 1.0);
            add(0.0, 0.50, 0.44, 0.50);
        }
        'G' => {
            add(0.56, 0.84, 0.42, 1.0);
            add(0.42, 1.0, 0.14, 1.0);
            add(0.14, 1.0, 0.0, 0.84);
            add(0.0, 0.84, 0.0, 0.16);
            add(0.0, 0.16, 0.14, 0.0);
            add(0.14, 0.0, 0.42, 0.0);
            add(0.42, 0.0, 0.56, 0.16);
            add(0.56, 0.16, 0.56, 0.46);
            add(0.56, 0.46, 0.30, 0.46);
        }
        'H' => {
            add(0.0, 0.0, 0.0, 1.0);
            add(0.56, 0.0, 0.56, 1.0);
            add(0.0, 0.50, 0.56, 0.50);
        }
        'I' => {
            add(0.28, 0.0, 0.28, 1.0);
            add(0.08, 1.0, 0.48, 1.0);
            add(0.08, 0.0, 0.48, 0.0);
        }
        'J' => {
            add(0.54, 1.0, 0.54, 0.18);
            add(0.54, 0.18, 0.40, 0.0);
            add(0.40, 0.0, 0.14, 0.0);
            add(0.14, 0.0, 0.0, 0.16);
        }
        'K' => {
            add(0.0, 0.0, 0.0, 1.0);
            add(0.54, 1.0, 0.0, 0.48);
            add(0.18, 0.64, 0.56, 0.0);
        }
        'L' => {
            add(0.0, 0.0, 0.0, 1.0);
            add(0.0, 0.0, 0.52, 0.0);
        }
        'M' => {
            add(0.0, 0.0, 0.0, 1.0);
            add(0.0, 1.0, 0.28, 0.42);
            add(0.28, 0.42, 0.56, 1.0);
            add(0.56, 1.0, 0.56, 0.0);
        }
        'N' => {
            add(0.0, 0.0, 0.0, 1.0);
            add(0.0, 1.0, 0.56, 0.0);
            add(0.56, 0.0, 0.56, 1.0);
        }
        'O' => {
            add(0.14, 0.0, 0.0, 0.16);
            add(0.0, 0.16, 0.0, 0.84);
            add(0.0, 0.84, 0.14, 1.0);
            add(0.14, 1.0, 0.42, 1.0);
            add(0.42, 1.0, 0.56, 0.84);
            add(0.56, 0.84, 0.56, 0.16);
            add(0.56, 0.16, 0.42, 0.0);
            add(0.42, 0.0, 0.14, 0.0);
        }
        'P' => {
            add(0.0, 0.0, 0.0, 1.0);
            add(0.0, 1.0, 0.38, 1.0);
            add(0.38, 1.0, 0.54, 0.86);
            add(0.54, 0.86, 0.54, 0.60);
            add(0.54, 0.60, 0.38, 0.46);
            add(0.38, 0.46, 0.0, 0.46);
        }
        'Q' => {
            add(0.14, 0.0, 0.0, 0.16);
            add(0.0, 0.16, 0.0, 0.84);
            add(0.0, 0.84, 0.14, 1.0);
            add(0.14, 1.0, 0.42, 1.0);
            add(0.42, 1.0, 0.56, 0.84);
            add(0.56, 0.84, 0.56, 0.16);
            add(0.56, 0.16, 0.42, 0.0);
            add(0.42, 0.0, 0.14, 0.0);
            add(0.30, 0.28, 0.58, -0.04);
        }
        'R' => {
            add(0.0, 0.0, 0.0, 1.0);
            add(0.0, 1.0, 0.38, 1.0);
            add(0.38, 1.0, 0.54, 0.86);
            add(0.54, 0.86, 0.54, 0.60);
            add(0.54, 0.60, 0.38, 0.46);
            add(0.38, 0.46, 0.0, 0.46);
            add(0.28, 0.46, 0.56, 0.0);
        }
        'S' => {
            add(0.54, 0.86, 0.40, 1.0);
            add(0.40, 1.0, 0.14, 1.0);
            add(0.14, 1.0, 0.0, 0.86);
            add(0.0, 0.86, 0.0, 0.64);
            add(0.0, 0.64, 0.14, 0.54);
            add(0.14, 0.54, 0.42, 0.46);
            add(0.42, 0.46, 0.56, 0.36);
            add(0.56, 0.36, 0.56, 0.14);
            add(0.56, 0.14, 0.42, 0.0);
            add(0.42, 0.0, 0.14, 0.0);
            add(0.14, 0.0, 0.0, 0.14);
        }
        'T' => {
            add(0.0, 1.0, 0.56, 1.0);
            add(0.28, 1.0, 0.28, 0.0);
        }
        'U' => {
            add(0.0, 1.0, 0.0, 0.16);
            add(0.0, 0.16, 0.14, 0.0);
            add(0.14, 0.0, 0.42, 0.0);
            add(0.42, 0.0, 0.56, 0.16);
            add(0.56, 0.16, 0.56, 1.0);
        }
        'V' => {
            add(0.0, 1.0, 0.28, 0.0);
            add(0.28, 0.0, 0.56, 1.0);
        }
        'W' => {
            add(0.0, 1.0, 0.12, 0.0);
            add(0.12, 0.0, 0.28, 0.58);
            add(0.28, 0.58, 0.44, 0.0);
            add(0.44, 0.0, 0.56, 1.0);
        }
        'X' => {
            add(0.0, 1.0, 0.56, 0.0);
            add(0.0, 0.0, 0.56, 1.0);
        }
        'Y' => {
            add(0.0, 1.0, 0.28, 0.50);
            add(0.56, 1.0, 0.28, 0.50);
            add(0.28, 0.50, 0.28, 0.0);
        }
        'Z' => {
            add(0.0, 1.0, 0.56, 1.0);
            add(0.56, 1.0, 0.0, 0.0);
            add(0.0, 0.0, 0.56, 0.0);
        }
        '0' => {
            add(0.14, 0.0, 0.0, 0.16);
            add(0.0, 0.16, 0.0, 0.84);
            add(0.0, 0.84, 0.14, 1.0);
            add(0.14, 1.0, 0.42, 1.0);
            add(0.42, 1.0, 0.56, 0.84);
            add(0.56, 0.84, 0.56, 0.16);
            add(0.56, 0.16, 0.42, 0.0);
            add(0.42, 0.0, 0.14, 0.0);
            add(0.14, 0.16, 0.42, 0.84);
        }
        '1' => {
            add(0.12, 0.80, 0.30, 1.0);
            add(0.30, 1.0, 0.30, 0.0);
            add(0.10, 0.0, 0.50, 0.0);
        }
        '2' => {
            add(0.0, 0.82, 0.14, 1.0);
            add(0.14, 1.0, 0.42, 1.0);
            add(0.42, 1.0, 0.56, 0.84);
            add(0.56, 0.84, 0.56, 0.64);
            add(0.56, 0.64, 0.0, 0.0);
            add(0.0, 0.0, 0.56, 0.0);
        }
        '3' => {
            add(0.0, 0.86, 0.14, 1.0);
            add(0.14, 1.0, 0.42, 1.0);
            add(0.42, 1.0, 0.56, 0.84);
            add(0.56, 0.84, 0.56, 0.64);
            add(0.56, 0.64, 0.40, 0.50);
            add(0.40, 0.50, 0.56, 0.36);
            add(0.56, 0.36, 0.56, 0.16);
            add(0.56, 0.16, 0.42, 0.0);
            add(0.42, 0.0, 0.14, 0.0);
            add(0.14, 0.0, 0.0, 0.14);
            add(0.24, 0.50, 0.40, 0.50);
        }
        '4' => {
            add(0.44, 0.0, 0.44, 1.0);
            add(0.44, 1.0, 0.0, 0.34);
            add(0.0, 0.34, 0.56, 0.34);
        }
        '5' => {
            add(0.54, 1.0, 0.08, 1.0);
            add(0.08, 1.0, 0.06, 0.54);
            add(0.06, 0.54, 0.40, 0.58);
            add(0.40, 0.58, 0.56, 0.42);
            add(0.56, 0.42, 0.56, 0.16);
            add(0.56, 0.16, 0.42, 0.0);
            add(0.42, 0.0, 0.14, 0.0);
            add(0.14, 0.0, 0.0, 0.14);
        }
        '6' => {
            add(0.52, 0.90, 0.38, 1.0);
            add(0.38, 1.0, 0.14, 0.92);
            add(0.14, 0.92, 0.0, 0.72);
            add(0.0, 0.72, 0.0, 0.16);
            add(0.0, 0.16, 0.14, 0.0);
            add(0.14, 0.0, 0.42, 0.0);
            add(0.42, 0.0, 0.56, 0.16);
            add(0.56, 0.16, 0.56, 0.40);
            add(0.56, 0.40, 0.42, 0.54);
            add(0.42, 0.54, 0.14, 0.54);
            add(0.14, 0.54, 0.0, 0.40);
        }
        '7' => {
            add(0.0, 1.0, 0.56, 1.0);
            add(0.56, 1.0, 0.22, 0.0);
        }
        '8' => {
            add(0.14, 0.50, 0.0, 0.66);
            add(0.0, 0.66, 0.0, 0.84);
            add(0.0, 0.84, 0.14, 1.0);
            add(0.14, 1.0, 0.42, 1.0);
            add(0.42, 1.0, 0.56, 0.84);
            add(0.56, 0.84, 0.56, 0.66);
            add(0.56, 0.66, 0.42, 0.50);
            add(0.14, 0.50, 0.42, 0.50);
            add(0.42, 0.50, 0.56, 0.36);
            add(0.56, 0.36, 0.56, 0.16);
            add(0.56, 0.16, 0.42, 0.0);
            add(0.42, 0.0, 0.14, 0.0);
            add(0.14, 0.0, 0.0, 0.16);
            add(0.0, 0.16, 0.0, 0.36);
            add(0.0, 0.36, 0.14, 0.50);
        }
        '9' => {
            add(0.56, 0.60, 0.42, 0.46);
            add(0.42, 0.46, 0.14, 0.46);
            add(0.14, 0.46, 0.0, 0.60);
            add(0.0, 0.60, 0.0, 0.84);
            add(0.0, 0.84, 0.14, 1.0);
            add(0.14, 1.0, 0.42, 1.0);
            add(0.42, 1.0, 0.56, 0.84);
            add(0.56, 0.84, 0.56, 0.16);
            add(0.56, 0.16, 0.42, 0.0);
            add(0.42, 0.0, 0.14, 0.0);
        }
        '+' => {
            add(0.28, 0.22, 0.28, 0.78);
            add(0.02, 0.50, 0.54, 0.50);
        }
        '-' => add(0.08, 0.50, 0.48, 0.50),
        '.' => add(0.24, 0.02, 0.32, 0.10),
        _ => {
            // fallback: caixa vazada
            add(0.04, 0.04, 0.04, 0.96);
            add(0.04, 0.96, 0.52, 0.96);
            add(0.52, 0.96, 0.52, 0.04);
            add(0.52, 0.04, 0.04, 0.04);
        }
    }
    s
}

/// `text(b, s, m, h, mat, wide=1.0, bold=.02, bend=0.)` do Python: letreiro de altura de caixa
/// `h`, centrado, no plano XY local da matriz `m`; `bend` desce com X² para acompanhar teto
/// coroado. Sem o motor de fonte do Blender, usa o font vetorial de traços acima, na mesma
/// convenção de escala/centragem.
pub fn text(b: &mut Builder, s: &str, m: Mat4, h: f32, mat: &str, wide: f32, bold: f32, bend: f32) {
    if s.is_empty() {
        return;
    }
    let chars: Vec<char> = s.chars().collect();
    let total_w = (chars.len() as f32 * GLYPH_ADVANCE - (GLYPH_ADVANCE - GLYPH_W)) * h * wide;
    let x_start = -total_w / 2.0;
    let hw = (0.045 + bold * 0.8) * h;
    let mut verts: Vec<V3> = Vec::new();
    let mut fs: Vec<Vec<u32>> = Vec::new();
    for (ci, ch) in chars.iter().enumerate() {
        let gx0 = x_start + ci as f32 * GLYPH_ADVANCE * h * wide;
        for (x0, y0, x1, y1) in glyph_segments(*ch) {
            let ax = gx0 + x0 * h * wide;
            let ay = (y0 - 0.5) * h;
            let bx = gx0 + x1 * h * wide;
            let by = (y1 - 0.5) * h;
            let dx = bx - ax;
            let dy = by - ay;
            let l = (dx * dx + dy * dy).sqrt().max(1e-6);
            let nx = -dy / l * hw;
            let ny = dx / l * hw;
            let base = verts.len() as u32;
            for (x, y) in [
                (ax - nx, ay - ny),
                (bx - nx, by - ny),
                (bx + nx, by + ny),
                (ax + nx, ay + ny),
            ] {
                let z = -bend * x * x;
                let p = m.point([x, y, z]);
                verts.push(p);
            }
            fs.push(vec![base, base + 1, base + 2, base + 3]);
        }
    }
    if verts.is_empty() {
        return;
    }
    b.add(verts, fs, mat, None, Some(0.5), false);
}

/// `face(x, y, z, d)` do Python: 4x4 para arte plana legível.
pub fn face(x: f32, y: f32, z: f32, d: char) -> Mat4 {
    let (xx, yy): (V3, V3) = match d {
        'L' => ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        'R' => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        'F' => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        'B' => ([0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
        'T' => ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
        _ => ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]),
    };
    let zz = cross(xx, yy);
    Mat4([
        xx[0], yy[0], zz[0], x, xx[1], yy[1], zz[1], y, xx[2], yy[2], zz[2], z, 0.0, 0.0, 0.0, 1.0,
    ])
}

fn plate(b: &mut VB, x: f32, z: f32, d: char, s: &str) {
    let m = face(x, 0.0, z, d);
    b.box_m(
        [-0.155, -0.08, -0.004],
        [0.155, 0.08, 0.006],
        "veh_cream",
        0.0,
        m,
    );
    b.text(
        s,
        m.mul(Mat4::t(0.0, 0.0, 0.009)),
        0.062,
        "veh_navy",
        0.95,
        0.02,
        0.0,
    );
}

// =====================================================================================
// Rodas, assentos, ocupantes, espelhos e alargadores
// =====================================================================================

/// `wheel(r, w, style)`: uma roda com eixo ao longo de Y, face externa +Y.
fn wheel(r: f32, w: f32, style: &str) -> VB {
    let mut b = VB::new(&format!("w{style}"));
    let t = w / 2.0;
    let sh = 0.035 * r / 0.33;
    let ri = r * if style.starts_with('T') { 0.60 } else { 0.70 };
    lathe_vb(
        &mut b,
        &[
            (ri, -t * 0.9),
            (ri + 0.01, -t),
            (r - sh, -t),
            (r - sh * 0.3, -t + sh * 0.3),
            (r, -t + sh),
            (r, -0.012),
            (r - 0.008, -0.010),
            (r - 0.008, 0.010),
            (r, 0.012),
            (r, t - sh),
            (r - sh * 0.3, t - sh * 0.3),
            (r - sh, t),
            (ri + 0.01, t),
            (ri, t * 0.9),
        ],
        30,
        "veh_tyre",
        None,
        0.5,
    );
    if style.starts_with('T') {
        lathe_vb(
            &mut b,
            &[
                (ri, t * 0.92),
                (ri - 0.02, t * 0.8),
                (ri - 0.03, t * 0.3),
                (0.17, t * 0.42),
                (0.15, t * 0.55),
                (0.09, t * 0.60),
                (0.085, t * 0.95),
                (0.001, t * 1.0),
            ],
            24,
            if style == "TW" {
                "veh_white"
            } else {
                "veh_alu"
            },
            None,
            0.5,
        );
        for k in 0..8 {
            let a = k as f32 * PI / 4.0;
            b.cyl(
                [0.135 * a.cos(), t * 0.5, 0.135 * a.sin()],
                [0.135 * a.cos(), t * 0.66, 0.135 * a.sin()],
                0.014,
                "veh_chrome",
                6,
                None,
            );
            let a2 = a + 0.3;
            b.cyl(
                [0.22 * a2.cos(), t * 0.30, 0.22 * a2.sin()],
                [0.22 * a2.cos(), t * 0.385, 0.22 * a2.sin()],
                0.028,
                "veh_gap",
                10,
                None,
            );
        }
        lathe_vb(
            &mut b,
            &[(ri, -t * 0.9), (0.05, -t * 0.2)],
            18,
            "veh_under",
            None,
            0.5,
        );
    } else {
        let rim = if style.contains('D') {
            "veh_rim_dark"
        } else {
            "veh_rim"
        };
        let n = match style.chars().next().unwrap_or('5') {
            '5' => 5,
            '7' => 7,
            _ => 10,
        };
        lathe_vb(
            &mut b,
            &[
                (ri, t * 0.92),
                (ri - 0.012, t * 0.9),
                (ri - 0.02, t * 0.55),
                (ri - 0.03, -t * 0.4),
            ],
            30,
            rim,
            None,
            0.5,
        );
        lathe_vb(
            &mut b,
            &[(ri - 0.03, -t * 0.4), (0.06, -t * 0.4), (0.001, -t * 0.4)],
            20,
            "veh_under",
            None,
            0.5,
        );
        lathe_vb(
            &mut b,
            &[(ri - 0.06, 0.0), (0.07, 0.012), (0.06, 0.012)],
            24,
            "veh_steel",
            None,
            0.5,
        );
        let offsets: Vec<f32> = if style.starts_with('5') {
            vec![-0.12, 0.12]
        } else {
            vec![0.0]
        };
        for k in 0..n {
            for &s in &offsets {
                let a = k as f32 * 2.0 * PI / n as f32;
                let e = a + s;
                let p0 = [0.045 * a.cos(), t * 0.62, 0.045 * a.sin()];
                let p1 = [(ri - 0.012) * e.cos(), t * 0.78, (ri - 0.012) * e.sin()];
                b.beam(
                    p0,
                    p1,
                    if !style.starts_with('5') {
                        0.030
                    } else {
                        0.024
                    },
                    0.03,
                    rim,
                    [0.0, 1.0, 0.0],
                    0.005,
                );
            }
        }
        lathe_vb(
            &mut b,
            &[
                (0.066, t * 0.5),
                (0.066, t * 0.72),
                (0.04, t * 0.78),
                (0.001, t * 0.78),
            ],
            16,
            rim,
            None,
            0.5,
        );
    }
    b
}

fn seat(b: &mut VB, x: f32, y: f32, z: f32, mat: &str, w: f32, head: f32) {
    b.box_(
        [x - 0.26, y - w / 2.0, z],
        [x + 0.27, y + w / 2.0, z + 0.16],
        mat,
        0.035,
    );
    let m = Mat4::t(x - 0.27, y, z + 0.10).mul(Mat4::r(-14.0, 1));
    b.box_m([-0.06, -w / 2.0, 0.0], [0.07, w / 2.0, 0.60], mat, 0.035, m);
    if head > 0.0 {
        b.box_(
            [x - 0.47, y - 0.13, z + 0.72],
            [x - 0.37, y + 0.13, z + 0.72 + head],
            mat,
            0.03,
        );
    }
}

fn person(b: &mut VB, x: f32, y: f32, z: f32, cloth: &str, drive: bool) {
    ell_vb(
        b,
        [x - 0.16, y, z + 0.38],
        [0.13, 0.21, 0.30],
        cloth,
        10,
        None,
        None,
    );
    ell_vb(
        b,
        [x - 0.15, y, z + 0.80],
        [0.10, 0.085, 0.125],
        "veh_skin",
        10,
        None,
        None,
    );
    ell_vb(
        b,
        [x - 0.17, y, z + 0.84],
        [0.105, 0.09, 0.10],
        "veh_int",
        10,
        None,
        None,
    );
    for s in [-1.0f32, 1.0] {
        let pts = if drive {
            vec![
                [x - 0.12, y + s * 0.21, z + 0.55],
                [x + 0.10, y + s * 0.24, z + 0.34],
                [x + 0.36, y + s * 0.15, z + 0.42],
            ]
        } else {
            vec![
                [x - 0.12, y + s * 0.21, z + 0.55],
                [x + 0.05, y + s * 0.24, z + 0.28],
                [x + 0.22, y + s * 0.08, z + 0.22],
            ]
        };
        b.tube(&pts, 0.045, cloth, 7, Some(0.05));
    }
    b.beam(
        [x - 0.1, y - 0.1, z + 0.17],
        [x + 0.36, y - 0.1, z + 0.19],
        0.14,
        0.13,
        "veh_int",
        [0.0, 0.0, 1.0],
        0.03,
    );
    b.beam(
        [x - 0.1, y + 0.1, z + 0.17],
        [x + 0.36, y + 0.1, z + 0.19],
        0.14,
        0.13,
        "veh_int",
        [0.0, 0.0, 1.0],
        0.03,
    );
}

fn mirror(b: &mut VB, x: f32, y: f32, z: f32, s: f32, mat: &str, k: f32) {
    b.box_(
        [x - 0.09 * k, s * (y + 0.05), z],
        [x + 0.07 * k, s * (y + 0.25 * k), z + 0.15 * k],
        mat,
        0.03 * k,
    );
    b.box_(
        [x - 0.095 * k, s * (y + 0.065), z + 0.015],
        [x - 0.088 * k, s * (y + 0.235 * k), z + 0.135 * k],
        "veh_chrome",
        0.0,
    );
    b.beam(
        [x, s * (y - 0.04), z + 0.01],
        [x, s * (y + 0.09), z + 0.03],
        0.07,
        0.03,
        "veh_trim",
        [0.0, 0.0, 1.0],
        0.0,
    );
}

fn flare(b: &mut VB, x: f32, y: f32, z: f32, r_: f32, sg: f32, w: f32, t: f32) {
    let a = linspace((-14.0f32).to_radians(), (194.0f32).to_radians(), 27);
    let profiles = [
        (r_ + w, 0.0),
        (r_ + w - 0.012, t),
        (r_ + 0.004, t),
        (r_ - 0.006, -0.03),
    ];
    let mut verts = Vec::with_capacity(4 * 27);
    for &(q, h) in &profiles {
        for &ai in &a {
            verts.push([x + q * ai.cos(), y + sg * h, z + q * ai.sin()]);
        }
    }
    let fs = faces(4, 27, sg > 0.0);
    b.add(verts, fs, "veh_trim", None, Some(0.5), true);
}

// =====================================================================================
// Especificação do carro e gerador lofted (`car`)
// =====================================================================================

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fin {
    Off,
    Auto,
    At(f32),
}

#[derive(Clone, Debug)]
struct CarSpec {
    x_f: f32,
    x_r: f32,
    ax_f: f32,
    ax_r: f32,
    h: f32,
    w: f32,
    deck: &'static [(f32, f32)],
    plan: &'static [(f32, f32)],
    roof: &'static [(f32, f32)],
    cab: (f32, f32),
    wx: (f32, f32),
    bx: Option<(f32, f32)>,
    sides: &'static [(f32, f32)],
    doors: &'static [(f32, f32)],
    trunk: Option<(f32, f32)>,
    seats: &'static [(f32, i32)],
    smat: &'static str,
    driver: Option<&'static str>,
    crown: f32,
    deckopen: Option<(f32, f32)>,
    grille: Option<&'static str>,
    tail: Option<&'static str>,
    clad: bool,
    pano: Option<(f32, f32)>,
    rails: Option<(f32, f32)>,
    rc: f32,
    tint: &'static str,
    back_glass: bool,
    hood_v: f32,
    fin: Fin,
    plates: String,
    ztuck: (f32, f32),
    pillar_black: bool,
    mirrors: bool,
    hoodcut: bool,
    endcap: bool,
    r: f32,
    tumble: f32,
    inset: f32,
    tyre: f32,
    arch: f32,
    bow: f32,
    rbow: f32,
}

impl CarSpec {
    fn defaults() -> CarSpec {
        CarSpec {
            x_f: 0.0,
            x_r: 0.0,
            ax_f: 0.0,
            ax_r: 0.0,
            h: 1.45,
            w: 0.93,
            deck: &[],
            plan: &[],
            roof: &[],
            cab: (0.0, 0.0),
            wx: (0.0, 0.0),
            bx: None,
            sides: &[],
            doors: &[],
            trunk: None,
            seats: &[(-0.05, 2), (-0.74, 3)],
            smat: "veh_int",
            driver: Some("veh_cloth_a"),
            crown: 0.034,
            deckopen: None,
            grille: Some("wide"),
            tail: Some("wide"),
            clad: false,
            pano: None,
            rails: None,
            rc: 0.10,
            tint: "veh_glass_tint",
            back_glass: true,
            hood_v: 2.12,
            fin: Fin::Auto,
            plates: "T4K 7129".into(),
            ztuck: (0.055, 0.035),
            pillar_black: true,
            mirrors: true,
            hoodcut: true,
            endcap: false,
            r: 0.10,
            tumble: 0.17,
            inset: 0.085,
            tyre: 0.335,
            arch: 0.385,
            bow: 0.10,
            rbow: -0.07,
        }
    }
}

const SEDAN_DECK: &[(f32, f32)] = &[
    (2.42, 0.60),
    (2.36, 0.70),
    (2.15, 0.785),
    (1.7, 0.865),
    (1.05, 0.945),
    (0.0, 0.955),
    (-1.0, 0.985),
    (-1.7, 1.045),
    (-2.15, 1.06),
    (-2.34, 1.03),
    (-2.42, 0.93),
];
const SEDAN_PLAN: &[(f32, f32)] = &[
    (2.42, 0.66),
    (2.30, 0.79),
    (2.05, 0.875),
    (1.4, 0.91),
    (0.0, 0.92),
    (-1.4, 0.915),
    (-2.0, 0.88),
    (-2.28, 0.81),
    (-2.42, 0.70),
];
const SEDAN_ROOF: &[(f32, f32)] = &[
    (1.10, 0.93),
    (0.82, 1.07),
    (0.35, 1.315),
    (0.12, 1.405),
    (-0.25, 1.45),
    (-0.75, 1.425),
    (-1.05, 1.36),
    (-1.45, 1.20),
    (-1.86, 1.03),
];
const SEDAN_SIDES: &[(f32, f32)] = &[(-0.22, 0.86), (-1.00, -0.32), (-1.30, -1.07)];
const SEDAN_DOORS: &[(f32, f32)] = &[(-0.27, 0.82), (-1.06, -0.27)];

const SUV_DECK: &[(f32, f32)] = &[
    (2.36, 0.74),
    (2.30, 0.88),
    (2.1, 0.965),
    (1.6, 1.03),
    (1.0, 1.08),
    (0.0, 1.07),
    (-1.2, 1.10),
    (-2.0, 1.12),
    (-2.22, 1.10),
    (-2.30, 1.02),
];
const SUV_PLAN: &[(f32, f32)] = &[
    (2.36, 0.72),
    (2.25, 0.84),
    (2.0, 0.91),
    (1.4, 0.935),
    (0.0, 0.94),
    (-1.5, 0.94),
    (-2.05, 0.90),
    (-2.22, 0.85),
    (-2.30, 0.78),
];
const SUV_ROOF: &[(f32, f32)] = &[
    (1.08, 1.06),
    (0.78, 1.24),
    (0.36, 1.52),
    (0.10, 1.645),
    (-0.4, 1.70),
    (-1.2, 1.69),
    (-1.72, 1.64),
    (-1.98, 1.42),
    (-2.20, 1.10),
];
const SUV_SIDES: &[(f32, f32)] = &[(-0.20, 0.84), (-1.06, -0.30), (-1.66, -1.14)];
const SUV_DOORS: &[(f32, f32)] = &[(-0.25, 0.82), (-1.08, -0.25)];
const SUV_SEATS: &[(f32, i32)] = &[(-0.02, 2), (-0.95, 3)];

const HATCH_DECK: &[(f32, f32)] = &[
    (2.02, 0.66),
    (1.96, 0.78),
    (1.75, 0.865),
    (1.3, 0.94),
    (0.95, 0.985),
    (0.0, 0.98),
    (-1.0, 1.01),
    (-1.75, 1.03),
    (-1.93, 1.0),
    (-2.0, 0.92),
];
const HATCH_PLAN: &[(f32, f32)] = &[
    (2.02, 0.64),
    (1.9, 0.77),
    (1.65, 0.85),
    (1.1, 0.875),
    (0.0, 0.88),
    (-1.2, 0.88),
    (-1.75, 0.83),
    (-1.92, 0.77),
    (-2.0, 0.70),
];
const HATCH_ROOF: &[(f32, f32)] = &[
    (1.02, 0.97),
    (0.72, 1.14),
    (0.32, 1.37),
    (0.05, 1.465),
    (-0.4, 1.50),
    (-1.1, 1.465),
    (-1.45, 1.40),
    (-1.68, 1.22),
    (-1.90, 1.02),
];
const HATCH_SIDES: &[(f32, f32)] = &[(-0.24, 0.78), (-1.02, -0.34), (-1.36, -1.10)];
const HATCH_DOORS: &[(f32, f32)] = &[(-0.29, 0.76), (-1.02, -0.29)];
const HATCH_SEATS: &[(f32, i32)] = &[(-0.08, 2), (-0.95, 2)];

const PICKUP_DECK: &[(f32, f32)] = &[
    (2.85, 0.84),
    (2.78, 1.0),
    (2.55, 1.08),
    (2.0, 1.15),
    (1.35, 1.18),
    (0.0, 1.17),
    (-0.9, 1.18),
    (-2.8, 1.20),
    (-2.95, 1.17),
];
const PICKUP_PLAN: &[(f32, f32)] = &[
    (2.85, 0.84),
    (2.7, 0.93),
    (2.4, 0.975),
    (0.0, 0.985),
    (-2.7, 0.985),
    (-2.95, 0.93),
];
const PICKUP_ROOF: &[(f32, f32)] = &[
    (1.42, 1.16),
    (1.14, 1.36),
    (0.74, 1.67),
    (0.50, 1.80),
    (0.1, 1.855),
    (-0.45, 1.84),
    (-0.72, 1.78),
    (-0.88, 1.50),
    (-1.0, 1.16),
];
const PICKUP_SIDES: &[(f32, f32)] = &[(0.18, 1.16), (-0.60, 0.08)];
const PICKUP_DOORS: &[(f32, f32)] = &[(0.12, 1.14), (-0.64, 0.12)];
const PICKUP_SEATS: &[(f32, i32)] = &[(0.32, 2), (-0.42, 2)];

const VAN_DECK: &[(f32, f32)] = &[
    (2.85, 0.74),
    (2.80, 0.92),
    (2.6, 1.03),
    (2.2, 1.13),
    (1.8, 1.20),
    (0.0, 1.2),
    (-2.75, 1.2),
    (-2.85, 1.2),
];
const VAN_PLAN: &[(f32, f32)] = &[
    (2.85, 0.78),
    (2.72, 0.88),
    (2.4, 0.955),
    (1.8, 0.99),
    (-2.7, 1.0),
    (-2.85, 0.97),
];
const VAN_ROOF: &[(f32, f32)] = &[
    (2.30, 1.12),
    (2.0, 1.36),
    (1.55, 1.79),
    (1.25, 2.06),
    (0.95, 2.20),
    (0.3, 2.265),
    (-1.5, 2.265),
    (-2.65, 2.22),
    (-2.79, 2.15),
    (-2.85, 2.04),
];
const VAN_SIDES: &[(f32, f32)] = &[(0.98, 2.02)];
const VAN_DOORS: &[(f32, f32)] = &[(0.90, 1.98)];
const VAN_SEATS: &[(f32, i32)] = &[(1.0, 2)];

const MINIVAN_DECK: &[(f32, f32)] = &[
    (2.50, 0.72),
    (2.42, 0.86),
    (2.2, 0.95),
    (1.75, 1.03),
    (1.3, 1.07),
    (0.0, 1.05),
    (-2.2, 1.08),
    (-2.42, 1.07),
    (-2.5, 1.0),
];
const MINIVAN_PLAN: &[(f32, f32)] = &[
    (2.50, 0.74),
    (2.35, 0.86),
    (2.0, 0.94),
    (1.4, 0.965),
    (-1.7, 0.965),
    (-2.25, 0.92),
    (-2.42, 0.87),
    (-2.5, 0.80),
];
const MINIVAN_ROOF: &[(f32, f32)] = &[
    (1.42, 1.04),
    (1.05, 1.27),
    (0.60, 1.55),
    (0.28, 1.69),
    (-0.3, 1.75),
    (-1.6, 1.735),
    (-2.0, 1.68),
    (-2.24, 1.42),
    (-2.42, 1.08),
];
const MINIVAN_SIDES: &[(f32, f32)] = &[(0.10, 1.12), (-1.05, 0.0), (-1.98, -1.15)];
const MINIVAN_DOORS: &[(f32, f32)] = &[(0.05, 1.10), (-1.08, 0.05)];
const MINIVAN_SEATS: &[(f32, i32)] = &[(0.25, 2), (-0.75, 2), (-1.55, 3)];

const TAXI_SUV_ROOF: &[(f32, f32)] = &[
    (1.08, 1.09),
    (0.78, 1.33),
    (0.36, 1.61),
    (0.10, 1.735),
    (-0.4, 1.79),
    (-1.2, 1.78),
    (-1.72, 1.73),
    (-1.98, 1.51),
    (-2.20, 1.13),
];

const CAB_DECK: &[(f32, f32)] = &[
    (1.55, 0.98),
    (1.50, 1.20),
    (1.35, 1.31),
    (0.95, 1.39),
    (0.65, 1.42),
    (-1.15, 1.42),
];
const CAB_PLAN: &[(f32, f32)] = &[(1.55, 0.86), (1.40, 0.95), (1.1, 1.01), (-1.15, 1.02)];
const CAB_ROOF: &[(f32, f32)] = &[
    (0.95, 1.38),
    (0.75, 1.62),
    (0.48, 1.98),
    (0.28, 2.20),
    (0.0, 2.32),
    (-0.7, 2.34),
    (-1.02, 2.29),
    (-1.15, 2.15),
];
const CAB_SIDES: &[(f32, f32)] = &[(-0.50, 0.72)];
const CAB_DOORS: &[(f32, f32)] = &[(-0.58, 0.70)];
const CAB_SEATS: &[(f32, i32)] = &[(-0.30, 2)];

fn sedan_spec() -> CarSpec {
    let mut s = CarSpec::defaults();
    s.x_f = 2.42;
    s.x_r = -2.42;
    s.ax_f = 1.46;
    s.ax_r = -1.36;
    s.h = 1.45;
    s.w = 0.92;
    s.deck = SEDAN_DECK;
    s.plan = SEDAN_PLAN;
    s.roof = SEDAN_ROOF;
    s.cab = (-1.86, 1.10);
    s.wx = (0.28, 1.00);
    s.bx = Some((-1.68, -1.06));
    s.sides = SEDAN_SIDES;
    s.doors = SEDAN_DOORS;
    s.trunk = Some((-2.30, -1.80));
    s.seats = &[(-0.05, 2), (-0.74, 3)];
    s
}

fn suv_spec() -> CarSpec {
    let mut s = CarSpec::defaults();
    s.x_f = 2.36;
    s.x_r = -2.30;
    s.ax_f = 1.45;
    s.ax_r = -1.36;
    s.h = 1.71;
    s.w = 0.94;
    s.tyre = 0.36;
    s.arch = 0.41;
    s.deck = SUV_DECK;
    s.plan = SUV_PLAN;
    s.roof = SUV_ROOF;
    s.cab = (-2.20, 1.08);
    s.wx = (0.27, 0.99);
    s.bx = Some((-2.12, -1.78));
    s.sides = SUV_SIDES;
    s.doors = SUV_DOORS;
    s.trunk = None;
    s.rbow = -0.05;
    s.seats = SUV_SEATS;
    s.clad = true;
    s.grille = Some("tall");
    s.rails = Some((-1.5, 0.05));
    s.tumble = 0.15;
    s
}

fn hatch_spec() -> CarSpec {
    let mut s = CarSpec::defaults();
    s.x_f = 2.02;
    s.x_r = -2.0;
    s.ax_f = 1.22;
    s.ax_r = -1.28;
    s.h = 1.50;
    s.w = 0.88;
    s.tyre = 0.315;
    s.arch = 0.36;
    s.deck = HATCH_DECK;
    s.plan = HATCH_PLAN;
    s.roof = HATCH_ROOF;
    s.cab = (-1.90, 1.02);
    s.wx = (0.22, 0.93);
    s.bx = Some((-1.82, -1.50));
    s.sides = HATCH_SIDES;
    s.doors = HATCH_DOORS;
    s.trunk = None;
    s.seats = HATCH_SEATS;
    s.inset = 0.07;
    s
}

fn pickup_spec() -> CarSpec {
    let mut s = suv_spec();
    s.x_f = 2.85;
    s.x_r = -2.95;
    s.ax_f = 1.92;
    s.ax_r = -1.75;
    s.h = 1.86;
    s.w = 0.99;
    s.tyre = 0.39;
    s.arch = 0.45;
    s.deck = PICKUP_DECK;
    s.plan = PICKUP_PLAN;
    s.roof = PICKUP_ROOF;
    s.cab = (-1.0, 1.42);
    s.wx = (0.65, 1.33);
    s.bx = Some((-0.94, -0.78));
    s.sides = PICKUP_SIDES;
    s.doors = PICKUP_DOORS;
    s.seats = PICKUP_SEATS;
    s.rails = None;
    s.deckopen = Some((-2.82, -1.06));
    s.r = 0.08;
    s
}

fn van_spec() -> CarSpec {
    let mut s = CarSpec::defaults();
    s.x_f = 2.85;
    s.x_r = -2.85;
    s.ax_f = 1.95;
    s.ax_r = -1.55;
    s.h = 2.28;
    s.w = 1.0;
    s.tyre = 0.35;
    s.arch = 0.40;
    s.deck = VAN_DECK;
    s.plan = VAN_PLAN;
    s.roof = VAN_ROOF;
    s.cab = (-2.85, 2.30);
    s.wx = (1.36, 2.20);
    s.bx = None;
    s.sides = VAN_SIDES;
    s.doors = VAN_DOORS;
    s.trunk = None;
    s.seats = VAN_SEATS;
    s.inset = 0.02;
    s.tumble = 0.08;
    s.rc = 0.15;
    s.pillar_black = false;
    s.crown = 0.02;
    s.rbow = -0.0;
    s.endcap = true;
    s.grille = Some("tall");
    s.fin = Fin::At(0.5);
    s.hood_v = 2.10;
    s.r = 0.09;
    s
}

fn minivan_spec() -> CarSpec {
    let mut s = suv_spec();
    s.x_f = 2.50;
    s.x_r = -2.50;
    s.ax_f = 1.55;
    s.ax_r = -1.50;
    s.h = 1.76;
    s.w = 0.97;
    s.tyre = 0.345;
    s.arch = 0.39;
    s.deck = MINIVAN_DECK;
    s.plan = MINIVAN_PLAN;
    s.roof = MINIVAN_ROOF;
    s.cab = (-2.42, 1.42);
    s.wx = (0.46, 1.30);
    s.bx = Some((-2.35, -2.06));
    s.sides = MINIVAN_SIDES;
    s.doors = MINIVAN_DOORS;
    s.clad = false;
    s.rails = None;
    s.seats = MINIVAN_SEATS;
    s
}

fn taxi_suv_spec() -> CarSpec {
    let mut s = suv_spec();
    s.h = 1.80;
    s.roof = TAXI_SUV_ROOF;
    s.clad = false;
    s.rails = None;
    s.grille = Some("wide");
    s
}

fn cab_spec() -> CarSpec {
    let mut s = CarSpec::defaults();
    s.x_f = 1.55;
    s.x_r = -1.15;
    s.ax_f = 0.72;
    s.ax_r = -9.0;
    s.h = 2.35;
    s.w = 1.02;
    s.tyre = 0.47;
    s.arch = 0.54;
    s.deck = CAB_DECK;
    s.plan = CAB_PLAN;
    s.roof = CAB_ROOF;
    s.cab = (-1.15, 0.95);
    s.wx = (0.35, 0.87);
    s.bx = Some((-9.0, -8.0));
    s.sides = CAB_SIDES;
    s.doors = CAB_DOORS;
    s.trunk = None;
    s.seats = CAB_SEATS;
    s.inset = 0.03;
    s.tumble = 0.10;
    s.rc = 0.14;
    s.pillar_black = false;
    s.grille = Some("tall");
    s.fin = Fin::Off;
    s.mirrors = false;
    s.r = 0.10;
    s.bow = 0.14;
    s.rbow = 0.0;
    s.back_glass = false;
    s.endcap = true;
    s
}

struct CarGeom {
    p: Surf,
    gp: Surf,
    g: CarSpec,
}

/// `car(b, s)` — carroceria lofted + cabine com aberturas, interior, lâmpadas e acabamento.
fn car(b: &mut VB, spec: &CarSpec) -> CarGeom {
    let g = spec.clone();
    let (x_f, x_r, f, rr) = (g.x_f, g.x_r, g.ax_f, g.ax_r);
    let ax: Vec<f32> = [f, rr].iter().copied().filter(|&c| c > x_r).collect();
    let zd = pch(g.deck);
    let w0 = pch(g.plan);
    let roof = pch(g.roof);
    let r_ = g.arch;
    let zc = g.tyre;
    let fl = move |x: f32| {
        0.022 * (-((x - f) / 0.42).powi(4)).exp() + 0.020 * (-((x - rr) / 0.42).powi(4)).exp()
    };
    let w: Curve = {
        let w0c = w0.clone();
        Rc::new(move |x| w0c(x) + fl(x))
    };
    let a_arch: Vec<(f32, f32, f32)> = ax.iter().map(|&c| (c, zc, r_)).collect();
    let zs2 = pch(&[
        (x_r, 0.30),
        (x_r + 0.35, 0.24),
        (x_r + 0.9, 0.20),
        (f - 0.5, 0.20),
        (x_f - 0.35, 0.20),
        (x_f, 0.22),
    ]);
    let p = section(
        zd.clone(),
        w.clone(),
        zs2,
        g.r,
        g.ztuck,
        g.crown,
        a_arch.clone(),
        0.008,
    );
    let bow: Curve = {
        let (cb, cf) = g.cab;
        let (rbow, bowv) = (g.rbow, g.bow);
        Rc::new(move |x| interp(x, &[cb, cb + 0.5, cf - 0.7, cf], &[rbow, 0.0, 0.0, bowv]))
    };
    let gp = cabin(
        zd.clone(),
        roof.clone(),
        w.clone(),
        g.inset,
        g.tumble,
        g.h,
        g.rc,
        g.crown + 0.006,
        bow,
    );
    let mut arch: Vec<f32> = Vec::new();
    for &c in &ax {
        for k in [
            -1.004f32, -1.0, -0.97, -0.9, -0.78, -0.62, -0.42, -0.2, 0.0, 0.2, 0.42, 0.62, 0.78,
            0.9, 0.97, 1.0, 1.004,
        ] {
            arch.push(c + r_ * k);
        }
    }
    let (cb, cf) = g.cab;
    let mut xs_keys = arch.clone();
    xs_keys.push(cb + 0.06);
    xs_keys.push(cf - 0.06);
    if let Some((d0, d1)) = g.deckopen {
        xs_keys.push(d0);
        xs_keys.push(d1);
    }
    xs_keys.extend_from_slice(&[
        x_r + 0.03,
        x_r + 0.07,
        x_r + 0.13,
        x_r + 0.2,
        x_f - 0.03,
        x_f - 0.07,
        x_f - 0.13,
        x_f - 0.2,
    ]);
    let xs = stations(x_r, x_f, 0.10, &xs_keys);
    let g_mb = g.clone();
    let mat_body = move |x: f32, v: f32| -> &'static str {
        let a = v.abs();
        if (a > 2.0) && (x > cb + 0.06) && (x < cf - 0.06) {
            return "";
        }
        if let Some((d0, d1)) = g_mb.deckopen {
            if a > 2.0 && x > d0 && x < d1 {
                return "";
            }
        }
        if g_mb.clad && a < 0.22 {
            return "veh_trim";
        }
        "veh_paint"
    };
    loft(b, &*p, &xs, &VS, &mat_body, 0.5);
    let grille_tall = g.grille == Some("tall");
    cap(
        b,
        &*p,
        x_f,
        1.0,
        0.10,
        &VS,
        14,
        &|v, _t| {
            if v < if g.grille.is_some() { 0.30 } else { 0.15 } {
                "veh_trim"
            } else {
                "veh_paint"
            }
        },
        0.5,
    );
    let _ = grille_tall;
    cap(
        b,
        &*p,
        x_r,
        -1.0,
        0.06,
        &VS,
        14,
        &|v, _t| if v < 0.16 { "veh_trim" } else { "veh_paint" },
        0.5,
    );
    // ------------------------------------------------ cabine com aberturas
    let (w0x, w1x) = g.wx;
    let mut keys = vec![w0x, w1x];
    for &(q0, q1) in g.sides {
        keys.push(q0);
        keys.push(q1);
    }
    if let Some((b0, b1)) = g.bx {
        keys.push(b0);
        keys.push(b1);
    }
    let gx = stations(cb, cf, 0.085, &keys);
    let mut gv: Vec<f32> = VS.to_vec();
    gv.extend_from_slice(&[0.10, 0.90, 2.06]);
    let gv = uniq_sorted(gv);
    let g_mg = g.clone();
    let mat_glass = move |x: f32, v: f32| -> &'static str {
        let a = v.abs();
        let mut m = "veh_paint";
        let sd = (a > 0.10) && (a < 0.90);
        if g_mg.pillar_black && !g_mg.sides.is_empty() {
            let last0 = g_mg.sides[g_mg.sides.len() - 1].0;
            let first1 = g_mg.sides[0].1;
            if a < 0.9 && x > last0 && x < first1 {
                m = "veh_black";
            }
        }
        for &(q0, q1) in g_mg.sides {
            if sd && x > q0 && x < q1 {
                m = "";
            }
        }
        if a > 2.06 && x > w0x && x < w1x {
            m = "";
        }
        if let Some((b0, b1)) = g_mg.bx {
            if g_mg.back_glass && a > 2.06 && x > b0 && x < b1 {
                m = "";
            }
        }
        m
    };
    loft(b, &*gp, &gx, &gv, &mat_glass, 0.5);
    if g.endcap {
        cap(
            b,
            &*gp,
            cb,
            -1.0,
            0.015,
            &VS,
            14,
            &|_v, _t| "veh_paint",
            0.5,
        );
    }
    patch(
        b,
        &*gp,
        w0x - 0.005,
        w1x + 0.012,
        2.03,
        3.0,
        -0.004,
        "veh_glass",
        Some(9),
        8,
        None,
        0.5,
        0.0,
    );
    line(
        b,
        &*gp,
        &[(w0x, 2.06), (w0x, 3.0)],
        0.05,
        "veh_gap",
        0.002,
        None,
        0.06,
    );
    line(
        b,
        &*gp,
        &[(w0x, 2.05), (w1x, 2.05)],
        0.035,
        "veh_gap",
        0.002,
        None,
        0.06,
    );
    if let Some((b0, b1)) = g.bx {
        if g.back_glass {
            patch(
                b,
                &*gp,
                b0 - 0.012,
                b1 + 0.005,
                2.03,
                3.0,
                -0.004,
                g.tint,
                Some(7),
                8,
                None,
                0.5,
                0.0,
            );
            line(
                b,
                &*gp,
                &[(b1, 2.06), (b1, 3.0)],
                0.05,
                "veh_gap",
                0.002,
                None,
                0.06,
            );
            line(
                b,
                &*gp,
                &[(b0, 2.05), (b1, 2.05)],
                0.03,
                "veh_gap",
                0.002,
                None,
                0.06,
            );
            patch(
                b,
                &*gp,
                b1 + 0.03,
                b1 + 0.055,
                2.7,
                3.0,
                0.004,
                "veh_stop",
                Some(1),
                3,
                None,
                0.5,
                0.0,
            );
        }
    }
    for (k, &(q0, q1)) in g.sides.iter().enumerate() {
        patch(
            b,
            &*gp,
            q0 - 0.004,
            q1 + 0.004,
            0.08,
            0.92,
            -0.004,
            if k == 0 { "veh_glass" } else { g.tint },
            None,
            4,
            None,
            0.5,
            0.0,
        );
        line(
            b,
            &*gp,
            &[(q0, 0.10), (q1, 0.10)],
            0.018,
            if !g.clad { "veh_chrome" } else { "veh_trim" },
            0.004,
            None,
            0.06,
        );
    }
    // ------------------------------------------------ capô, limpadores, frisos, maçanetas
    let c0 = cf - 0.10;
    patch(
        b,
        &*p,
        c0 - 0.04,
        c0 + 0.13,
        2.10,
        3.0,
        0.006,
        "veh_trim",
        Some(3),
        8,
        None,
        0.5,
        0.0,
    );
    for (y0, y1) in [(0.52f32, -0.04f32), (-0.06, -0.60)] {
        let k = 8usize;
        let ys = linspace(y0, y1, k);
        let xw = w1x - 0.02;
        let hb = w(xw) - g.inset;
        let mut pts: Vec<V3> = Vec::new();
        for (i, &y) in ys.iter().enumerate() {
            let xx = xw - 0.10 * ((i as f32) / (k as f32 - 1.0) * 1.2).sin();
            let zz = roof(xx);
            pts.push([
                xx + g.bow * 0.9 * (1.0 - (y / hb).powi(2)) + 0.015,
                y,
                zz + 0.030,
            ]);
        }
        b.tube(&pts, 0.008, "veh_gap", 5, Some(0.01));
        let p0 = pts[0];
        let plast = pts[pts.len() - 1];
        b.beam(
            [p0[0] + 0.10, p0[1] * 0.3 + plast[1] * 0.7, p0[2] - 0.035],
            pts[4],
            0.018,
            0.012,
            "veh_gap",
            [0.0, 0.0, 1.0],
            0.0,
        );
    }
    if g.hoodcut {
        let hf = x_f - 0.13;
        line(
            b,
            &*p,
            &[
                (c0 + 0.05, g.hood_v),
                (hf - 0.10, g.hood_v),
                (hf, g.hood_v + 0.12),
                (hf + 0.01, 3.0),
            ],
            0.014,
            "veh_gap",
            0.004,
            None,
            0.06,
        );
        line(
            b,
            &*p,
            &[(c0 + 0.1, 2.42), (x_f - 0.28, 2.52)],
            0.03,
            "veh_paint",
            0.006,
            None,
            0.06,
        );
    }
    for &(x0, x1) in g.doors {
        line(
            b,
            &*p,
            &[
                (x0, 2.0),
                (x0, 0.7),
                (x0 + if x0 > rr + 0.6 { 0.0 } else { 0.16 }, 0.12),
            ],
            0.013,
            "veh_gap",
            0.004,
            None,
            0.06,
        );
        line(
            b,
            &*p,
            &[(x1, 2.0), (x1, 0.12)],
            0.013,
            "veh_gap",
            0.004,
            None,
            0.06,
        );
        line(
            b,
            &*p,
            &[(x0 + 0.02, 0.12), (x1, 0.12)],
            0.012,
            "veh_gap",
            0.004,
            None,
            0.06,
        );
        let pp = at(&*p, x0 + 0.16, 0.80);
        for y in [1.0f32, -1.0] {
            b.box_(
                [pp[0] - 0.10, y * (pp[1] - 0.012), pp[2] - 0.012],
                [pp[0] + 0.10, y * (pp[1] + 0.028), pp[2] + 0.014],
                "veh_paint",
                0.010,
            );
        }
    }
    if let Some((t0, t1)) = g.trunk {
        line(
            b,
            &*p,
            &[(t1, 3.0), (t1, g.hood_v), (t0, g.hood_v), (t0, 3.0)],
            0.013,
            "veh_gap",
            0.004,
            None,
            0.06,
        );
    }
    line(
        b,
        &*p,
        &[(x_f - 0.22, 0.05), (x_f - 0.20, 1.0)],
        0.010,
        "veh_gap",
        0.004,
        None,
        0.06,
    );
    line(
        b,
        &*p,
        &[(x_r + 0.24, 0.05), (x_r + 0.22, 0.9)],
        0.010,
        "veh_gap",
        0.004,
        None,
        0.06,
    );
    if g.deckopen.is_none() && ax.len() > 1 {
        let pp = at(&*p, rr - 0.02, 0.93);
        b.box_(
            [pp[0] - 0.075, pp[1] - 0.010, pp[2] - 0.075],
            [pp[0] + 0.075, pp[1] + 0.004, pp[2] + 0.06],
            "veh_paint",
            0.004,
        );
    }
    // ------------------------------------------------ lâmpadas, grade, placas, para-choques
    let _zf = at(&*p, x_f, 1.5)[2];
    patch(
        b,
        &*p,
        x_f - 0.36,
        x_f - 0.02,
        0.62,
        1.75,
        0.005,
        "veh_lens",
        Some(5),
        6,
        None,
        0.5,
        -0.10,
    );
    patch(
        b,
        &*p,
        x_f - 0.22,
        x_f - 0.05,
        0.86,
        1.32,
        0.011,
        "veh_head",
        Some(3),
        4,
        None,
        0.5,
        -0.05,
    );
    patch(
        b,
        &*p,
        x_f - 0.335,
        x_f - 0.28,
        0.70,
        1.0,
        0.010,
        "veh_ind_l",
        Some(1),
        3,
        Some(1.0),
        0.5,
        0.0,
    );
    patch(
        b,
        &*p,
        x_f - 0.335,
        x_f - 0.28,
        0.70,
        1.0,
        0.010,
        "veh_ind_r",
        Some(1),
        3,
        Some(-1.0),
        0.5,
        0.0,
    );
    let e = at(&*p, x_f, 0.5);
    let hw = e[1];
    let zt = at(&*p, x_f, 1.2)[2];
    for sg in [1.0f32, -1.0] {
        b.box_(
            [x_f - 0.05, sg * hw * 0.60, zt - 0.13],
            [x_f + 0.055, sg * hw * 0.99, zt - 0.01],
            "veh_lens",
            0.02,
        );
        b.box_(
            [x_f, sg * hw * 0.68, zt - 0.10],
            [x_f + 0.068, sg * hw * 0.93, zt - 0.05],
            "veh_head",
            0.008,
        );
        b.box_(
            [x_f - 0.02, sg * hw * 0.74, 0.34],
            [x_f + 0.06, sg * hw * 0.92, 0.41],
            "veh_trim",
            0.01,
        );
    }
    if let Some(gr) = g.grille {
        let (z0, z1) = if gr == "tall" {
            (0.50, zt - 0.03)
        } else {
            (zt - 0.17, zt - 0.04)
        };
        b.box_(
            [x_f, -hw * 0.56, z0],
            [x_f + 0.105, hw * 0.56, z1],
            "veh_black",
            0.02,
        );
        let n = if gr != "tall" { 4 } else { 6 };
        for z in linspace(z0 + 0.03, z1 - 0.03, n) {
            b.box_(
                [x_f + 0.02, -hw * 0.53, z],
                [x_f + 0.113, hw * 0.53, z + 0.012],
                "veh_chrome",
                0.0,
            );
        }
    }
    b.box_(
        [x_f, -hw * 0.80, 0.29],
        [x_f + 0.105, hw * 0.80, 0.43],
        "veh_trim",
        0.02,
    );
    plate(b, x_f + 0.113, 0.47, 'F', &g.plates);
    patch(
        b,
        &*p,
        x_r + 0.02,
        x_r + 0.24,
        0.72,
        1.75,
        0.005,
        "veh_tail",
        Some(4),
        6,
        None,
        0.5,
        0.03,
    );
    patch(
        b,
        &*p,
        x_r + 0.25,
        x_r + 0.30,
        0.78,
        1.2,
        0.006,
        "veh_ind_l",
        Some(1),
        3,
        Some(1.0),
        0.5,
        0.0,
    );
    patch(
        b,
        &*p,
        x_r + 0.25,
        x_r + 0.30,
        0.78,
        1.2,
        0.006,
        "veh_ind_r",
        Some(1),
        3,
        Some(-1.0),
        0.5,
        0.0,
    );
    let e = at(&*p, x_r, 0.5);
    let hw = e[1];
    let zt = at(&*p, x_r, 1.0)[2].min(1.12);
    for sg in [1.0f32, -1.0] {
        b.box_(
            [x_r - 0.035, sg * hw * 0.62, zt - 0.15],
            [x_r + 0.05, sg * hw * 0.995, zt + 0.01],
            "veh_tail",
            0.015,
        );
        b.box_(
            [x_r - 0.042, sg * hw * 0.66, zt - 0.115],
            [x_r, sg * hw * 0.78, zt - 0.035],
            "veh_lens",
            0.005,
        );
    }
    if g.tail == Some("bar") {
        b.box_(
            [x_r - 0.060, -hw * 0.62, zt - 0.065],
            [x_r, hw * 0.62, zt - 0.025],
            "veh_tail",
            0.006,
        );
    }
    b.box_(
        [x_r - 0.075, -hw * 0.92, 0.42],
        [x_r + 0.02, hw * 0.92, 0.60],
        if !g.clad { "veh_paint" } else { "veh_trim" },
        0.03,
    );
    b.box_(
        [x_r - 0.070, -hw * 0.70, 0.27],
        [x_r, hw * 0.70, 0.41],
        "veh_trim",
        0.02,
    );
    plate(
        b,
        x_r - 0.082,
        if g.deckopen.is_none() { 0.68 } else { 0.52 },
        'B',
        &g.plates,
    );
    for y in [-0.52f32, 0.52] {
        b.cyl(
            [x_r - 0.07, y * hw / 0.75, 0.27],
            [x_r + 0.15, y * hw / 0.75, 0.27],
            0.035,
            "veh_chrome",
            10,
            None,
        );
    }
    if g.mirrors {
        let pp = at(&*gp, g.sides[0].1 - 0.18, 0.05);
        for q in [1.0f32, -1.0] {
            mirror(
                b,
                pp[0] + 0.02,
                pp[1] - 0.01,
                pp[2] + 0.03,
                q,
                "veh_paint",
                1.0,
            );
        }
    }
    if g.fin != Fin::Off {
        let xfin = match g.fin {
            Fin::Auto => g.bx.map(|b| b.1).unwrap_or(cb) + 0.22,
            Fin::At(x) => x,
            Fin::Off => 0.0,
        };
        let pp = at(&*gp, xfin, 3.0);
        let m = Mat4::t(pp[0], 0.0, pp[2] - 0.003);
        let mut verts = vec![
            [0.09, 0.0, 0.0],
            [-0.07, 0.022, 0.0],
            [-0.07, -0.022, 0.0],
            [-0.075, 0.0, 0.06],
        ];
        for p in &mut verts {
            *p = m.point(*p);
        }
        b.add(
            verts,
            vec![vec![0, 1, 3], vec![1, 2, 3], vec![2, 0, 3]],
            "veh_trim",
            None,
            None,
            false,
        );
    }
    if let Some((p0, p1)) = g.pano {
        patch(
            b,
            &*gp,
            p0,
            p1,
            2.16,
            3.0,
            0.005,
            "veh_black",
            Some(5),
            6,
            None,
            0.5,
            0.0,
        );
    }
    if let Some((r0, r1)) = g.rails {
        for v in [1.9f32, -1.9] {
            let pts = vec![
                sub(at(&*gp, r0, v), [0.0, 0.0, 0.01]),
                add(at(&*gp, r0 + 0.12, v), [0.0, 0.0, 0.045]),
                add(at(&*gp, (r0 + r1) / 2.0, v), [0.0, 0.0, 0.05]),
                add(at(&*gp, r1 - 0.12, v), [0.0, 0.0, 0.045]),
                sub(at(&*gp, r1, v), [0.0, 0.0, 0.01]),
            ];
            b.tube(&pts, 0.016, "veh_alu", 7, Some(0.05));
        }
    }
    if g.clad {
        for &c in &ax {
            for sg in [1.0f32, -1.0] {
                flare(b, c, sg * (w(c) - 0.004), zc, r_, sg, 0.055, 0.024);
            }
        }
    }
    // ------------------------------------------------ estrutura inferior, caixas de roda, cabine
    b.box_(
        [x_r + 0.30, -g.w + 0.16, 0.19],
        [x_f - 0.30, g.w - 0.16, 0.34],
        "veh_under",
        0.0,
    );
    b.box_(
        [cb + 0.05, -g.w + 0.10, 0.33],
        [cf, g.w - 0.10, 0.40],
        g.smat,
        0.0,
    );
    let segs = [
        (f + r_ + 0.02, x_f - 0.06),
        (x_r + 0.06, rr - r_ - 0.02),
        (
            (if ax.len() > 1 { rr + r_ } else { x_r }) + 0.02,
            f - r_ - 0.02,
        ),
    ];
    for (x0, x1) in segs {
        if x1 > x0 {
            let h = w0(x0).min(w0(x1)) - 0.085;
            b.box_([x0, -h, 0.24], [x1, h, 0.60], "veh_under", 0.0);
        }
    }
    for &c in &ax {
        b.box_(
            [c - r_, -0.55, 0.25],
            [c + r_, 0.55, 0.78],
            "veh_under",
            0.0,
        );
    }
    let zb = zd((cf + cb) / 2.0);
    for y in [1.0f32, -1.0] {
        b.box_(
            [cb + 0.1, y * (g.w - 0.10), 0.40],
            [cf - 0.1, y * (g.w - 0.145), zb - 0.04],
            g.smat,
            0.01,
        );
    }
    b.box_(
        [cf - 0.62, -g.w + 0.14, 0.62],
        [cf - 0.12, g.w - 0.14, zb - 0.045],
        "veh_int",
        0.05,
    );
    b.box_(
        [cf - 0.80, -0.12, 0.40],
        [cf - 0.3, 0.12, 0.72],
        "veh_int",
        0.02,
    );
    b.box_(
        [cf - 0.63, -0.11, zb - 0.10],
        [cf - 0.60, 0.13, zb - 0.01],
        "veh_dash",
        0.004,
    );
    for &(x, n) in g.seats {
        let ys: Vec<f32> = if n == 2 {
            vec![-0.37, 0.37]
        } else {
            vec![-0.42, 0.0, 0.42]
        };
        for y in ys {
            seat(
                b,
                x,
                y,
                if g.h < 1.6 { 0.40 } else { 0.55 },
                g.smat,
                if n == 2 { 0.50 } else { 0.42 },
                if n == 2 { 0.19 } else { 0.07 },
            );
        }
    }
    let x = g.seats[0].0;
    let z = if g.h < 1.6 { 0.40 } else { 0.55 };
    if let Some(drv) = g.driver {
        person(b, x, 0.37, z + 0.02, drv, true);
        let rr_m = Mat4::r(65.0, 1);
        b.ring(
            [x + 0.42, 0.37, z + 0.42],
            0.185,
            0.155,
            0.025,
            "veh_int_grey",
            18,
            Some(rr_m),
        );
    }
    CarGeom { p, gp, g }
}

// =====================================================================================
// Variantes de carroceria (k_sedan, k_taxi, k_suv, ...)
// =====================================================================================

fn taxi_bits(
    b: &mut VB,
    gp: &dyn Fn(f32, f32) -> V3,
    p: &dyn Fn(f32, f32) -> V3,
    g: &CarSpec,
    v: i64,
) {
    let nums = [
        "5H72", "8K14", "3Y96", "6N31", "2T58", "9B05", "4W63", "7L20", "1D87",
    ];
    let num = nums[(v.rem_euclid(9)) as usize];
    let mut x = g.wx.0 - 0.32;
    let pp = at(gp, x, 3.0);
    let z = pp[2] - 0.01;
    b.box_(
        [x - 0.10, -0.30, z],
        [x + 0.10, 0.30, z + 0.035],
        "veh_trim",
        0.01,
    );
    b.box_(
        [x - 0.075, -0.26, z + 0.03],
        [x + 0.075, 0.26, z + 0.17],
        if v % 2 != 0 {
            "veh_taxi_lit"
        } else {
            "veh_taxi_off"
        },
        0.025,
    );
    for (d, q) in [('F', 0.079f32), ('B', -0.079)] {
        b.text(
            num,
            face(x + q, 0.0, z + 0.10, d),
            0.085,
            "veh_gap",
            1.0,
            0.02,
            0.0,
        );
    }
    for q in [0.21f32, -0.21] {
        b.box_(
            [x - 0.08, q - 0.035, z + 0.035],
            [x + 0.08, q + 0.035, z + 0.165],
            "veh_marker",
            0.02,
        );
    }
    if v % 3 != 0 {
        let pp = at(gp, g.wx.0 - 0.78, 2.6);
        b.text(
            num,
            face(g.wx.0 - 0.78, 0.0, pp[2] + 0.015, 'T'),
            0.22,
            "veh_gap",
            1.0,
            0.03,
            0.10,
        );
    }
    if v % 3 == 0 {
        x -= 0.62;
        b.box_(
            [x - 0.42, -0.10, z + 0.02],
            [x + 0.42, 0.10, z + 0.05],
            "veh_trim",
            0.0,
        );
        for s in [1.0f32, -1.0] {
            let verts = vec![
                [x - 0.42, s * 0.15, z + 0.05],
                [x + 0.42, s * 0.15, z + 0.05],
                [x + 0.42, s * 0.05, z + 0.37],
                [x - 0.42, s * 0.05, z + 0.37],
            ];
            let f = if s < 0.0 {
                vec![0, 1, 2, 3]
            } else {
                vec![3, 2, 1, 0]
            };
            b.add(verts, vec![f], "veh_black", None, None, false);
        }
        let cmat = ["veh_cream", "veh_blue", "veh_red"][(v.rem_euclid(3)) as usize];
        for s in [1.0f32, -1.0] {
            let verts = vec![
                [x - 0.39, s * 0.147, z + 0.08],
                [x + 0.39, s * 0.147, z + 0.08],
                [x + 0.39, s * 0.064, z + 0.345],
                [x - 0.39, s * 0.064, z + 0.345],
            ];
            let f = if s < 0.0 {
                vec![0, 1, 2, 3]
            } else {
                vec![3, 2, 1, 0]
            };
            b.add(verts, vec![f], cmat, None, None, false);
        }
        b.box_(
            [x - 0.43, -0.055, z + 0.365],
            [x + 0.43, 0.055, z + 0.385],
            "veh_alu",
            0.0,
        );
        for q in [x - 0.425, x + 0.425] {
            let verts = vec![
                [q, -0.155, z + 0.04],
                [q, 0.155, z + 0.04],
                [q, 0.055, z + 0.375],
                [q, -0.055, z + 0.375],
            ];
            let f = if q > x {
                vec![0, 1, 2, 3]
            } else {
                vec![3, 2, 1, 0]
            };
            b.add(verts, vec![f], "veh_white", None, None, false);
        }
    }
    for (d, s) in [('L', 1.0f32), ('R', -1.0)] {
        let y = at(p, -0.55, 0.62);
        b.text(
            "TAXI",
            face(0.30, s * (y[1] + 0.016), y[2], d),
            0.17,
            "veh_gap",
            1.05,
            0.03,
            0.0,
        );
        b.text(
            num,
            face(-0.62, s * (y[1] + 0.016), y[2], d),
            0.12,
            "veh_gap",
            1.0,
            0.02,
            0.0,
        );
        let base = [
            (-1.02f32, 0.42f32),
            (0.78, 0.42),
            (0.78, 0.47),
            (-1.02, 0.47),
        ];
        let mut pts: Vec<V3> = base
            .iter()
            .map(|&(xx, zz)| [xx, s * (y[1] + 0.015), zz])
            .collect();
        if s > 0.0 {
            pts.reverse();
        }
        b.quad(pts[0], pts[1], pts[2], pts[3], "veh_gap");
    }
}

fn k_sedan(b: &mut VB, v: i64) {
    let mut s = sedan_spec();
    match v.rem_euclid(3) {
        0 => {}
        1 => {
            s.pano = Some((-0.62, 0.02));
            s.tail = Some("bar");
            s.plates = "JRB 4471".into();
        }
        _ => {
            s.h = 1.43;
            s.grille = Some("tall");
            s.smat = "veh_int_tan";
            s.plates = "KLM 8812".into();
        }
    }
    car(b, &s);
}

fn k_taxi(b: &mut VB, v: i64) {
    let mut s = sedan_spec();
    s.smat = "veh_int_grey";
    s.driver = Some(["veh_cloth_b", "veh_cloth_a", "veh_cloth_c"][v.rem_euclid(3) as usize]);
    let letter = ['H', 'K', 'N', 'T'][v.rem_euclid(4) as usize];
    s.plates = format!("{}{}Y{}", 3 + v, letter, 11 + 7 * v);
    let cg = car(b, &s);
    taxi_bits(b, &*cg.gp, &*cg.p, &cg.g, v);
}

fn k_taxi_suv(b: &mut VB, v: i64) {
    let mut s = taxi_suv_spec();
    s.smat = "veh_int_grey";
    s.driver = Some(["veh_cloth_a", "veh_cloth_c", "veh_cloth_b"][v.rem_euclid(3) as usize]);
    let letter = ['B', 'W', 'L', 'P'][v.rem_euclid(4) as usize];
    s.plates = format!("{}{}Y{}", 5 + v, letter, 23 + 9 * v);
    let cg = car(b, &s);
    taxi_bits(b, &*cg.gp, &*cg.p, &cg.g, v + 5);
}

fn k_suv(b: &mut VB, v: i64) {
    let mut s = suv_spec();
    match v.rem_euclid(3) {
        0 => {}
        1 => {
            s.pano = Some((-1.0, 0.02));
            s.rails = None;
            s.clad = false;
            s.tail = Some("bar");
            s.plates = "HVD 2069".into();
        }
        _ => {
            s.h = 1.71;
            s.smat = "veh_int_tan";
            s.plates = "GTR 5530".into();
        }
    }
    car(b, &s);
}

fn k_hatch(b: &mut VB, v: i64) {
    let mut s = hatch_spec();
    if v.rem_euclid(2) == 1 {
        s.pano = Some((-0.75, 0.0));
        s.smat = "veh_int_tan";
        s.plates = "LCE 3098".into();
    }
    car(b, &s);
}

fn k_minivan(b: &mut VB, v: i64) {
    let _ = v;
    let mut s = minivan_spec();
    s.plates = "JHN 6640".into();
    car(b, &s);
}

fn k_police(b: &mut VB, v: i64) {
    let _ = v;
    let mut s = taxi_suv_spec();
    s.plates = "4471 26".into();
    s.fin = Fin::Off;
    let cg = car(b, &s);
    let p = &*cg.p;
    let gp = &*cg.gp;
    let g = &cg.g;
    let x = g.wx.0 - 0.30;
    let z = at(gp, x, 3.0)[2];
    b.box_(
        [x - 0.13, -0.56, z + 0.015],
        [x + 0.13, 0.56, z + 0.05],
        "veh_trim",
        0.01,
    );
    b.box_(
        [x - 0.12, -0.55, z + 0.05],
        [x + 0.12, -0.12, z + 0.14],
        "veh_police_b",
        0.03,
    );
    b.box_(
        [x - 0.12, 0.12, z + 0.05],
        [x + 0.12, 0.55, z + 0.14],
        "veh_police_r",
        0.03,
    );
    b.box_(
        [x - 0.11, -0.11, z + 0.05],
        [x + 0.11, 0.11, z + 0.13],
        "veh_lens",
        0.02,
    );
    b.text(
        "2614",
        face(-0.75, 0.0, at(gp, -0.75, 2.6)[2] + 0.016, 'T'),
        0.36,
        "veh_navy",
        1.0,
        0.04,
        0.10,
    );
    for (s, d) in [(1.0f32, 'L'), (-1.0, 'R')] {
        for (v0, v1, m) in [(0.50f32, 0.62f32, "veh_blue"), (0.66, 0.70, "veh_blue")] {
            patch(
                b,
                p,
                -2.0,
                1.9,
                v0,
                v1,
                0.006,
                m,
                Some(40),
                1,
                Some(s),
                0.5,
                0.0,
            );
        }
        let y = at(p, -0.2, 0.86);
        b.text(
            "PATROL",
            face(-0.25, s * (y[1] + 0.02), y[2] - 0.02, d),
            0.13,
            "veh_navy",
            1.0,
            0.02,
            0.0,
        );
    }
    b.box_(
        [g.x_f + 0.10, -0.45, 0.42],
        [g.x_f + 0.20, -0.38, 0.95],
        "veh_trim",
        0.02,
    );
    b.box_(
        [g.x_f + 0.10, 0.38, 0.42],
        [g.x_f + 0.20, 0.45, 0.95],
        "veh_trim",
        0.02,
    );
    b.box_(
        [g.x_f + 0.12, -0.55, 0.60],
        [g.x_f + 0.18, 0.55, 0.67],
        "veh_trim",
        0.02,
    );
}

fn k_pickup(b: &mut VB, v: i64) {
    let mut s = pickup_spec();
    s.plates = "74 118 KD".into();
    let cg = car(b, &s);
    let (x0, x1) = cg.g.deckopen.unwrap();
    let y = 0.86f32;
    let zt = 1.20f32;
    b.box_([x0, -y, 0.70], [x1, y, 0.74], "veh_trim", 0.0);
    for k in arange(-0.78, 0.8, 0.12) {
        b.box_([x0, k - 0.03, 0.74], [x1, k + 0.03, 0.752], "veh_trim", 0.0);
    }
    for sgn in [1.0f32, -1.0] {
        b.box_(
            [x0, sgn * (y - 0.03), 0.72],
            [x1, sgn * y, zt - 0.03],
            "veh_paint",
            0.0,
        );
        b.box_(
            [x0 - 0.08, sgn * (y - 0.05), zt - 0.02],
            [x1 + 0.04, sgn * 0.945, zt + 0.012],
            "veh_trim",
            0.006,
        );
        b.box_(
            [cg.g.ax_r - 0.48, sgn * (y - 0.24), 0.74],
            [cg.g.ax_r + 0.48, sgn * y, 0.98],
            "veh_trim",
            0.05,
        );
    }
    b.box_([x1 - 0.02, -y, 0.72], [x1, y, zt], "veh_paint", 0.0);
    b.box_([x0, -y, 0.72], [x0 + 0.03, y, zt], "veh_paint", 0.0);
    b.box_(
        [x0 - 0.10, -y, zt - 0.02],
        [x0 + 0.03, y, zt + 0.012],
        "veh_trim",
        0.006,
    );
    if v.rem_euclid(2) == 0 {
        b.box_(
            [x1 - 0.50, -0.84, zt - 0.12],
            [x1 - 0.04, 0.84, zt + 0.16],
            "veh_alu",
            0.02,
        );
        b.box_(
            [x1 - 0.52, -0.86, zt + 0.15],
            [x1 - 0.02, 0.86, zt + 0.18],
            "veh_alu",
            0.008,
        );
    }
    let mut r = rng(format!("('pk', {v})"));
    for (k, yy) in [-0.4f32, -0.22, -0.35].into_iter().enumerate() {
        let z = 0.80 + k as f32 * 0.05;
        b.beam(
            [x0 + 0.1, yy, z],
            [x1 - 0.62, yy + r.normal(0.06), z],
            0.14,
            0.04,
            "veh_ply",
            [0.0, 0.0, 1.0],
            0.0,
        );
    }
    b.box_([-2.6, 0.1, 0.75], [-2.0, 0.65, 1.08], "veh_blue", 0.03);
    b.cyl(
        [-1.75, 0.42, 0.75],
        [-1.75, 0.42, 1.12],
        0.16,
        "veh_white",
        14,
        None,
    );
    b.tube(
        &[
            [x0 + 0.2, -0.7, 0.8],
            [-1.9, -0.72, 0.82],
            [-1.4, -0.66, 0.84],
        ],
        0.05,
        "veh_marker",
        8,
        None,
    );
}

fn panel_lines(b: &mut VB, p: &dyn Fn(f32, f32) -> V3, xs: &[f32], v0: f32, v1: f32, w: f32) {
    for &x in xs {
        line(b, p, &[(x, v0), (x, v1)], w, "veh_gap", 0.004, None, 0.06);
    }
}

fn k_van(b: &mut VB, v: i64) {
    let mut s = van_spec();
    let letter = ['M', 'J', 'P'][v.rem_euclid(3) as usize];
    s.plates = format!("{}{} {}V", 48 + v, 203 + 31 * v, letter);
    let cg = car(b, &s);
    let p = &*cg.p;
    let gp = &*cg.gp;
    for y in linspace(-0.68, 0.68, 6) {
        let xs = linspace(-2.6, 0.55, 14);
        let z: Vec<f32> = xs
            .iter()
            .map(|&x| at(gp, x, 3.0 - y.abs() / 0.80)[2])
            .collect();
        let mut verts = Vec::with_capacity(4 * 14);
        for i in 0..14 {
            for (o, h) in [
                (-0.045f32, -0.004f32),
                (-0.03, 0.016),
                (0.03, 0.016),
                (0.045, -0.004),
            ] {
                verts.push([xs[i], y + o, z[i] + h]);
            }
        }
        b.add(
            verts,
            faces(14, 4, false),
            "veh_paint",
            None,
            Some(0.5),
            true,
        );
    }
    panel_lines(b, gp, &[-0.45, 0.82], 0.0, 1.9, 0.012);
    panel_lines(b, p, &[-0.45, 0.82], 0.1, 2.0, 0.012);
    line(
        b,
        p,
        &[(-2.75, 1.0), (0.82, 1.0)],
        0.022,
        "veh_trim",
        0.004,
        None,
        0.06,
    );
    line(
        b,
        p,
        &[(-2.78, 0.42), (-2.0, 0.42)],
        0.08,
        "veh_trim",
        0.012,
        None,
        0.06,
    );
    line(
        b,
        p,
        &[(-1.10, 0.42), (1.50, 0.42)],
        0.08,
        "veh_trim",
        0.012,
        None,
        0.06,
    );
    for (x0, x1) in [(-2.6f32, -0.55f32), (-0.35, 0.72)] {
        line(
            b,
            gp,
            &[(x0, 0.12), (x1, 0.12), (x1, 0.86), (x0, 0.86), (x0, 0.12)],
            0.03,
            "veh_paint",
            0.010,
            None,
            0.06,
        );
    }
    b.box_([-2.875, -0.006, 0.55], [-2.80, 0.006, 2.12], "veh_gap", 0.0);
    for y in [-0.42f32, 0.42] {
        b.box_(
            [-2.868, y - 0.28, 1.30],
            [-2.80, y + 0.28, 1.86],
            "veh_black",
            0.02,
        );
    }
    b.box_([-2.90, 0.05, 1.02], [-2.84, 0.30, 1.06], "veh_trim", 0.01);
    for sg in [1.0f32, -1.0] {
        b.box_(
            [-2.87, sg * 0.86, 1.0],
            [-2.80, sg * 0.98, 1.62],
            "veh_tail",
            0.015,
        );
        mirror(b, 1.95, 0.98, 1.22, sg, "veh_trim", 1.5);
        b.box_(
            [-2.88, sg * 0.70, 0.60],
            [-2.86, sg * 0.90, 0.66],
            "veh_tail",
            0.0,
        );
    }
    b.box_([-2.86, -0.12, 2.10], [-2.83, 0.12, 2.14], "veh_stop", 0.0);
    b.box_([-3.00, -0.85, 0.44], [-2.84, 0.85, 0.52], "veh_trim", 0.02);
    if v.rem_euclid(3) == 1 {
        for x in [-2.3f32, -1.0, 0.3] {
            b.beam(
                [x, -0.86, 2.40],
                [x, 0.86, 2.40],
                0.05,
                0.03,
                "veh_alu",
                [0.0, 0.0, 1.0],
                0.0,
            );
            for sgn in [1.0f32, -1.0] {
                b.beam(
                    [x, sgn * 0.84, 2.14],
                    [x, sgn * 0.84, 2.41],
                    0.04,
                    0.03,
                    "veh_alu",
                    [0.0, 0.0, 1.0],
                    0.0,
                );
            }
        }
        for y in [-0.55f32, -0.17] {
            b.beam(
                [-2.7, y, 2.45],
                [0.75, y, 2.45],
                0.03,
                0.075,
                "veh_yellow",
                [0.0, 0.0, 1.0],
                0.0,
            );
        }
        for x in arange(-2.6, 0.7, 0.28) {
            b.beam(
                [x, -0.55, 2.45],
                [x, -0.17, 2.45],
                0.03,
                0.03,
                "veh_alu",
                [0.0, 0.0, 1.0],
                0.0,
            );
        }
        b.cyl(
            [-2.5, 0.55, 2.48],
            [0.6, 0.55, 2.48],
            0.065,
            "veh_white",
            12,
            None,
        );
        b.beam(
            [-2.4, 0.30, 2.44],
            [0.4, 0.34, 2.44],
            0.14,
            0.05,
            "veh_ply",
            [0.0, 0.0, 1.0],
            0.0,
        );
    } else {
        b.cyl(
            [-1.2, 0.0, 2.25],
            [-1.2, 0.0, 2.36],
            0.17,
            "veh_alu",
            16,
            Some(0.15),
        );
        b.cyl(
            [-1.2, 0.0, 2.36],
            [-1.2, 0.0, 2.40],
            0.21,
            "veh_alu",
            16,
            Some(0.06),
        );
    }
    if v.rem_euclid(3) != 1 {
        let (t, m) = if v.rem_euclid(3) == 0 {
            ("ROSETTI BAKERY", "veh_red")
        } else {
            ("NORTHLINE COURIER", "veh_blue")
        };
        for (sg, d) in [(1.0f32, 'L'), (-1.0, 'R')] {
            let q = at(gp, -1.5, 0.5);
            b.text(
                t,
                face(-1.1, sg * (q[1] + 0.035), q[2], d).mul(Mat4::r(-4.0, 0)),
                0.20,
                m,
                1.0,
                0.025,
                0.0,
            );
            patch(
                b,
                p,
                -2.5,
                0.6,
                0.80,
                0.92,
                0.006,
                m,
                Some(20),
                1,
                Some(sg),
                0.5,
                0.0,
            );
        }
    }
}

// =====================================================================================
// Caminhões e ônibus
// =====================================================================================

#[allow(clippy::too_many_arguments)]
fn big_box(
    b: &mut VB,
    x0: f32,
    x1: f32,
    w: f32,
    z0: f32,
    z1: f32,
    side: &str,
    roofm: &str,
    r: f32,
    ribs: f32,
    rear: &str,
) {
    let _ = r;
    b.box_([x0, -w, z0], [x1, w, z1], side, 0.02);
    let e = "veh_alu";
    for s in [1.0f32, -1.0] {
        b.box_(
            [x0 - 0.01, s * (w - 0.05), z1 - 0.07],
            [x1 + 0.01, s * (w + 0.015), z1 + 0.012],
            e,
            0.01,
        );
        b.box_(
            [x0 - 0.01, s * (w - 0.05), z0 - 0.10],
            [x1 + 0.01, s * (w + 0.015), z0 + 0.07],
            e,
            0.01,
        );
        for x in [x0, x1] {
            let (xa, xb) = if x == x1 {
                (x - 0.035, x + 0.012)
            } else {
                (x - 0.012, x + 0.035)
            };
            b.box_(
                [xa, s * (w - 0.05), z0],
                [xb, s * (w + 0.016), z1],
                e,
                0.008,
            );
        }
        for x in arange(x0 + 0.6, x1 - 0.3, 0.605) {
            b.box_(
                [x - 0.012, s * w, z0 + 0.07],
                [x + 0.012, s * (w + 0.007), z1 - 0.07],
                side,
                0.0,
            );
        }
        for x in arange(x0 + 0.2, x1, 1.2) {
            b.box_(
                [x - 0.05, s * (w + 0.014), z0 - 0.06],
                [x + 0.05, s * (w + 0.022), z0 - 0.025],
                if (x - x1).abs() < 1.3 {
                    "veh_marker"
                } else {
                    "veh_red"
                },
                0.0,
            );
        }
    }
    b.box_(
        [x0 + 0.03, -w + 0.05, z1 - 0.01],
        [x1 - 0.03, w - 0.05, z1 + 0.006],
        roofm,
        0.0,
    );
    for x in arange(x0 + 0.3, x1 - 0.1, ribs) {
        b.box_(
            [x - 0.022, -w + 0.06, z1 + 0.005],
            [x + 0.022, w - 0.06, z1 + 0.024],
            roofm,
            0.008,
        );
        for y in [-w + 0.12, w - 0.12] {
            b.cyl([x, y, z1 + 0.02], [x, y, z1 + 0.029], 0.012, e, 6, None);
        }
    }
    if rear == "door" {
        b.box_(
            [x0 - 0.02, -w + 0.07, z0],
            [x0, w - 0.07, z1 - 0.12],
            "veh_white",
            0.0,
        );
        for z in arange(z0 + 0.30, z1 - 0.2, 0.33) {
            b.box_(
                [x0 - 0.026, -w + 0.07, z],
                [x0 - 0.018, w - 0.07, z + 0.012],
                "veh_gap",
                0.0,
            );
        }
        b.box_(
            [x0 - 0.06, -0.12, z0 + 0.10],
            [x0 - 0.02, 0.12, z0 + 0.16],
            "veh_steel",
            0.01,
        );
        for y in [-0.25f32, 0.0, 0.25, -w + 0.12, w - 0.12] {
            b.box_(
                [x0 - 0.035, y - 0.05, z1 - 0.075],
                [x0 - 0.01, y + 0.05, z1 - 0.03],
                "veh_tail",
                0.0,
            );
        }
    }
}

fn truck_tail(b: &mut VB, x0: f32, w: f32, zf: f32, rr: f32, _tyre: f32) {
    for y in [-0.42f32, 0.42] {
        let xend = if x0 < -4.0 { 4.0 } else { 2.9 };
        b.box_(
            [x0 + 0.05, y - 0.04, zf - 0.28],
            [xend, y + 0.04, zf - 0.10],
            "veh_under",
            0.0,
        );
    }
    b.box_(
        [x0 - 0.08, -w + 0.05, 0.48],
        [x0 + 0.03, w - 0.05, 0.62],
        "veh_steel",
        0.02,
    );
    for y in [-0.55f32, 0.55] {
        b.box_(
            [x0 - 0.04, y - 0.04, 0.50],
            [x0 + 0.02, y + 0.04, zf - 0.1],
            "veh_under",
            0.0,
        );
    }
    b.box_(
        [x0 - 0.02, -w + 0.10, zf - 0.22],
        [x0 + 0.02, w - 0.10, zf - 0.10],
        "veh_steel",
        0.0,
    );
    for s in [1.0f32, -1.0] {
        b.box_(
            [x0 - 0.05, s * (w - 0.42), zf - 0.22],
            [x0 - 0.01, s * (w - 0.14), zf - 0.10],
            "veh_tail",
            0.01,
        );
        b.box_(
            [x0 - 0.052, s * (w - 0.52), zf - 0.21],
            [x0 - 0.01, s * (w - 0.43), zf - 0.11],
            if s > 0.0 { "veh_ind_l" } else { "veh_ind_r" },
            0.01,
        );
        b.box_(
            [rr - 0.70, s * (w - 0.62), 0.18],
            [rr - 0.68, s * (w - 0.04), zf - 0.12],
            "veh_tyre",
            0.0,
        );
        b.box_(
            [rr - 0.56, s * (w - 0.62), zf - 0.13],
            [rr + 0.56, s * (w - 0.02), zf - 0.10],
            "veh_under",
            0.0,
        );
    }
    b.box_(
        [0.2, w - 0.55, 0.45],
        [1.3, w - 0.05, 0.92],
        "veh_steel",
        0.04,
    );
    b.box_(
        [-0.2, -w + 0.08, 0.45],
        [0.7, -w + 0.5, 0.85],
        "veh_trim",
        0.03,
    );
    plate(b, x0 - 0.06, zf - 0.30, 'B', "XK 4420");
}

fn truck_cab(b: &mut VB, x: f32, v: i64) {
    b.m = Some(Mat4::t(x, 0.0, 0.0));
    let mut s = cab_spec();
    s.bx = None;
    car(b, &s);
    for q in [1.0f32, -1.0] {
        b.box_(
            [0.42, q * 1.10, 1.55],
            [0.56, q * 1.32, 2.05],
            "veh_trim",
            0.03,
        );
        b.beam(
            [0.55, q * 0.98, 1.60],
            [0.50, q * 1.15, 1.62],
            0.03,
            0.03,
            "veh_chrome",
            [0.0, 0.0, 1.0],
            0.0,
        );
        b.beam(
            [0.45, q * 0.95, 2.0],
            [0.50, q * 1.15, 1.98],
            0.03,
            0.03,
            "veh_chrome",
            [0.0, 0.0, 1.0],
            0.0,
        );
        b.box_(
            [-0.35, q * 0.9, 0.38],
            [0.12, q * 1.06, 0.46],
            "veh_alu",
            0.01,
        );
    }
    b.box_(
        [1.50, -1.0, 0.44],
        [1.70, 1.0, 0.68],
        if v % 2 != 0 { "veh_chrome" } else { "veh_trim" },
        0.05,
    );
    for y in [-0.7f32, -0.2, 0.0, 0.2, 0.7] {
        b.box_(
            [-0.02, y - 0.06, 2.335],
            [0.06, y + 0.06, 2.39],
            "veh_marker",
            0.015,
        );
    }
    b.m = None;
}

fn k_box(b: &mut VB, v: i64) {
    let _ = v;
    let (x0, x1, w) = (-3.8f32, 1.35f32, 1.20f32);
    let (zf, zt) = (1.02f32, 3.35f32);
    truck_cab(b, 2.25, v);
    big_box(
        b,
        x0,
        x1,
        w,
        zf,
        zt,
        "veh_white",
        "veh_roofwhite",
        0.05,
        0.61,
        "door",
    );
    truck_tail(b, x0, w, zf, -2.15, 0.50);
    b.box_([x0, -0.5, 0.7], [2.6, 0.5, 0.95], "veh_under", 0.0);
    let (t, sub, m, m2) = [
        (
            "BIG ORCHARD",
            "FRESH PRODUCE DAILY",
            "veh_green",
            "veh_yellow",
        ),
        ("HUDLOW", "MOVING + STORAGE", "veh_blue", "veh_red"),
        ("COLDHAUL", "FROZEN FOODS", "veh_navy", "veh_blue"),
    ][v.rem_euclid(3) as usize];
    for (s, d) in [(1.0f32, 'L'), (-1.0, 'R')] {
        let y = s * (w + 0.010);
        let q = [
            [x0 + 0.1, y, 1.15],
            [x1 - 0.1, y, 1.15],
            [x1 - 0.1, y, 1.55],
            [x0 + 0.1, y, 1.40],
        ];
        if s < 0.0 {
            b.quad(q[0], q[1], q[2], q[3], m);
        } else {
            b.quad(q[3], q[2], q[1], q[0], m);
        }
        let q2 = [
            [x0 + 0.1, y, 1.47],
            [x1 - 0.1, y, 1.62],
            [x1 - 0.1, y, 1.70],
            [x0 + 0.1, y, 1.55],
        ];
        if s < 0.0 {
            b.quad(q2[0], q2[1], q2[2], q2[3], m2);
        } else {
            b.quad(q2[3], q2[2], q2[1], q2[0], m2);
        }
        b.text(
            t,
            face(-1.2, y + s * 0.004, 2.55, d),
            0.48,
            m,
            1.0,
            0.03,
            0.0,
        );
        b.text(
            sub,
            face(-1.2, y + s * 0.004, 2.05, d),
            0.18,
            m2,
            1.0,
            0.02,
            0.0,
        );
    }
    b.text(t, face(x0 - 0.030, 0.0, 2.6, 'B'), 0.22, m, 1.0, 0.03, 0.0);
    b.text(
        &format!("{}", 412 + v),
        face(-1.2, 0.0, zt + 0.030, 'T'),
        0.5,
        m,
        1.0,
        0.03,
        0.0,
    );
    if v.rem_euclid(3) == 2 {
        b.box_(
            [x1, -0.82, 2.45],
            [x1 + 0.50, 0.82, 3.30],
            "veh_white",
            0.05,
        );
        b.box_(
            [x1 + 0.06, -0.70, 3.29],
            [x1 + 0.44, 0.70, 3.315],
            "veh_trim",
            0.0,
        );
        for y in [-0.35f32, 0.35] {
            b.cyl(
                [x1 + 0.25, y, 3.31],
                [x1 + 0.25, y, 3.33],
                0.15,
                "veh_gap",
                18,
                None,
            );
        }
    }
}

fn k_cargo(b: &mut VB, _v: i64) {
    let (x0, x1, w) = (-5.5f32, 3.05f32, 1.25f32);
    let (zf, zt) = (1.10f32, 3.60f32);
    truck_cab(b, 3.95, 1);
    big_box(
        b,
        x0,
        x1,
        w,
        zf,
        zt,
        "veh_orange",
        "veh_orange",
        0.05,
        0.30,
        "door",
    );
    truck_tail(b, x0, w, zf, -3.4, 0.50);
    b.box_([x0, -0.5, 0.7], [3.6, 0.5, 1.0], "veh_under", 0.0);
    for (s, d) in [(1.0f32, 'L'), (-1.0, 'R')] {
        for x in arange(x0 + 0.25, x1 - 0.1, 0.30) {
            b.box_(
                [x - 0.05, s * w, zf + 0.1],
                [x + 0.05, s * (w + 0.028), zt - 0.10],
                "veh_orange",
                0.008,
            );
        }
        b.box_(
            [x0 + 2.0, s * w, 2.0],
            [x0 + 6.5, s * (w + 0.034), 2.85],
            "veh_orange",
            0.0,
        );
        b.text(
            "MERIDIAN",
            face(-1.25, s * (w + 0.040), 2.50, d),
            0.46,
            "veh_cream",
            1.0,
            0.03,
            0.0,
        );
        b.text(
            "ROAD + RAIL",
            face(-1.25, s * (w + 0.040), 2.16, d),
            0.16,
            "veh_cream",
            1.0,
            0.02,
            0.0,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn coach(
    b: &mut VB,
    x0: f32,
    x1: f32,
    w: f32,
    zt: f32,
    r: f32,
    win: &[(f32, f32)],
    wz: (f32, f32),
    mats: (&'static str, &'static str, &'static str),
    doors: &[(f32, f32)],
    axles: &[f32],
    arch: f32,
    fw: (f32, f32),
    rw: (f32, f32),
    zsill: f32,
    crown: f32,
    rnd: f32,
) -> Surf {
    let (side, roof, pill) = mats;
    let zd: Curve = Rc::new(move |_x| zt);
    let wd = pch(&[
        (x0, w - 0.05),
        (x0 + 0.10, w - 0.01),
        (x0 + 0.3, w),
        (x1 - 0.5, w),
        (x1 - 0.15, w - 0.05),
        (x1, w - 0.14),
    ]);
    let zs: Curve = Rc::new(move |_x| zsill);
    let arches: Vec<(f32, f32, f32)> = axles.iter().map(|&a| (a, 0.48, arch)).collect();
    let p = section(zd, wd, zs, r, (0.03, 0.0), crown, arches, 0.0);
    let hz = move |z: f32| (z - zsill) / (zt - r - zsill);
    let v0 = hz(wz.0);
    let v1 = hz(wz.1);
    let mut vsv = VS.to_vec();
    vsv.extend_from_slice(&[v0, v1, v0 - 0.04, (v1 + 0.03).min(1.0)]);
    let vs = uniq_sorted(vsv);
    let mut ks: Vec<f32> = Vec::new();
    for &(a, c) in win {
        ks.push(a);
        ks.push(c);
    }
    for &(a, c) in doors {
        ks.push(a);
        ks.push(c);
    }
    for &a in axles {
        for k in [
            -1.003f32, -1.0, -0.97, -0.9, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75, 0.9, 0.97, 1.0,
            1.003,
        ] {
            ks.push(a + arch * k);
        }
    }
    ks.extend_from_slice(&[x0 + 0.06, x0 + 0.14, x1 - 0.06, x1 - 0.14, x1 - 0.3]);
    let xs = stations(x0, x1, 0.30, &ks);
    let z_of = move |v: f32| zsill + v.clamp(0.0, 1.0) * (zt - r - zsill);
    let win_min = win.iter().map(|q| q.0).fold(f32::INFINITY, f32::min);
    let win_max = win.iter().map(|q| q.1).fold(f32::NEG_INFINITY, f32::max);
    let doors_v = doors.to_vec();
    let mf = move |x: f32, v: f32| -> &'static str {
        let a = v.abs();
        let mut m = side;
        if a > 1.35 {
            m = roof;
        }
        let band =
            a > v0 - 0.04 && a < (v1 + 0.03).min(1.0) && x > win_min - 0.06 && x < win_max + 0.06;
        if band {
            m = pill;
        }
        for &(q0, q1) in win {
            let in_door = doors_v
                .iter()
                .any(|&(d0, d1)| v < 0.0 && x > d0 - 0.01 && x < d1 + 0.01);
            if a > v0 && a < v1 && x > q0 && x < q1 && !in_door {
                m = "";
            }
        }
        for &(d0, d1) in &doors_v {
            if v < 0.0 && a > 0.06 && a < 0.97 && x > d0 && x < d1 {
                m = "veh_black";
            }
        }
        m
    };
    loft(b, &*p, &xs, &vs, &mf, rnd);
    let cm = |zw: (f32, f32), s0: f32| -> Box<dyn Fn(f32, f32) -> &'static str> {
        Box::new(move |v: f32, s: f32| {
            if z_of(v) > zw.0 && z_of(v) < zw.1 && s.abs() < s0 && v < 1.0 {
                "veh_black"
            } else if v > 1.35 {
                roof
            } else {
                side
            }
        })
    };
    let mut vv = vs.clone();
    vv.push(hz(fw.0));
    vv.push(hz(fw.1).min(0.999));
    vv.push(hz(rw.0));
    vv.push(hz(rw.1).min(0.999));
    let vv = uniq_sorted(vv);
    let cmf = cm(fw, 0.93);
    cap(b, &*p, x1, 1.0, 0.16, &vv, 14, &*cmf, rnd);
    let cmr = cm(rw, 0.80);
    cap(b, &*p, x0, -1.0, 0.05, &vv, 14, &*cmr, rnd);
    for &(q0, q1) in win {
        for sg in [1.0f32, -1.0] {
            let mut iv = vec![(q0, q1)];
            if sg < 0.0 {
                for &(d0, d1) in doors {
                    let mut next = Vec::new();
                    for (a, c) in iv {
                        let p1 = (a, c.min(d0));
                        let p2 = (a.max(d1), c);
                        if p1.1 - p1.0 > 0.02 {
                            next.push(p1);
                        }
                        if p2.1 - p2.0 > 0.02 {
                            next.push(p2);
                        }
                    }
                    iv = next;
                }
            }
            for (a, c) in iv {
                patch(
                    b,
                    &*p,
                    a,
                    c,
                    v0,
                    v1,
                    -0.012,
                    "veh_glass_tint",
                    Some(2),
                    4,
                    Some(sg),
                    rnd,
                    0.0,
                );
                if c - a > 0.4 {
                    let zline = v0 + 0.72 * (v1 - v0);
                    line(
                        b,
                        &*p,
                        &[(a + 0.02, zline), (c - 0.02, zline)],
                        0.025,
                        "veh_trim",
                        0.004,
                        Some(sg),
                        0.06,
                    );
                }
            }
        }
    }
    for &(d0, d1) in doors {
        for x in [d0, (d0 + d1) / 2.0, d1] {
            line(
                b,
                &*p,
                &[(x, 0.07), (x, 0.96)],
                0.035,
                "veh_trim",
                0.006,
                Some(-1.0),
                0.06,
            );
        }
        for x in [(d0 * 3.0 + d1) / 4.0, (d0 + d1 * 3.0) / 4.0] {
            patch(
                b,
                &*p,
                x - 0.20,
                x + 0.20,
                0.10,
                0.92,
                0.008,
                "veh_glass_tint",
                Some(1),
                4,
                Some(-1.0),
                rnd,
                0.0,
            );
        }
    }
    b.box_(
        [x0 + 0.2, -w + 0.06, zsill + 0.02],
        [x1 - 0.25, w - 0.06, 0.46],
        "veh_under",
        0.0,
    );
    let zrail = if doors.is_empty() { 1.02 } else { 0.78 };
    b.box_(
        [x0 + 0.12, -w + 0.05, zrail],
        [x1 - 0.3, w - 0.05, zrail + 0.03],
        "veh_int_grey",
        0.0,
    );
    b.box_(
        [x0 + 0.3, -w + 0.55, zt - 0.12],
        [x1 - 0.5, w - 0.55, zt - 0.08],
        "veh_cabin",
        0.0,
    );
    p
}

fn k_bus(b: &mut VB, v: i64) {
    let (x0, x1, w, zt) = (-6.2f32, 6.2f32, 1.275f32, 3.02f32);
    let mut bays: Vec<(f32, f32)> = (0..8)
        .map(|i| {
            let a = x0 + 0.55 + i as f32 * 1.36;
            (a, a + 1.28)
        })
        .collect();
    bays.push((x0 + 0.55 + 8.0 * 1.36, 5.85));
    let p = coach(
        b,
        x0,
        x1,
        w,
        zt,
        0.24,
        &bays,
        (1.28, 2.50),
        ("veh_white", "veh_roofwhite", "veh_black"),
        &[(4.55, 5.80), (-0.55, 0.75)],
        &[3.55, -2.75],
        0.56,
        (1.15, 2.75),
        (1.75, 2.6),
        0.34,
        0.05,
        0.5,
    );
    let mut r = rng(format!("('bus', {v})"));
    patch(
        b,
        &*p,
        x0 + 0.05,
        x1 - 0.25,
        0.02,
        0.10,
        0.006,
        "veh_navy",
        Some(60),
        1,
        None,
        0.5,
        0.0,
    );
    patch(
        b,
        &*p,
        x0 + 0.05,
        x1 - 0.3,
        0.30,
        0.335,
        0.006,
        "veh_blue",
        Some(60),
        1,
        None,
        0.5,
        0.0,
    );
    patch(
        b,
        &*p,
        x0 + 0.05,
        x1 - 0.3,
        0.355,
        0.37,
        0.006,
        "veh_yellow",
        Some(60),
        1,
        None,
        0.5,
        0.0,
    );
    let z = zt + 0.035;
    for (a, c, h, ww) in [
        (3.1f32, 2.05f32, 0.14f32, 0.86f32),
        (-0.35, 2.25, 0.17, 0.90),
        (-4.25, 2.30, 0.22, 0.94),
    ] {
        b.box_(
            [a - c / 2.0 - 0.05, -ww - 0.05, zt - 0.03],
            [a + c / 2.0 + 0.05, ww + 0.05, z + 0.012],
            "veh_trim",
            0.01,
        );
        b.box_(
            [a - c / 2.0, -ww, z],
            [a + c / 2.0, ww, z + h],
            "veh_roofwhite",
            0.045,
        );
        b.box_(
            [a - c / 2.0 + 0.12, -ww + 0.10, z + h - 0.002],
            [a + c / 2.0 - 0.12, ww - 0.10, z + h + 0.012],
            "veh_roofwhite",
            0.01,
        );
        for sx in [-1.0f32, -0.33, 0.33, 1.0] {
            for sy in [-1.0f32, 1.0] {
                b.cyl(
                    [a + sx * (c / 2.0 - 0.07), sy * (ww - 0.06), z + h],
                    [a + sx * (c / 2.0 - 0.07), sy * (ww - 0.06), z + h + 0.008],
                    0.014,
                    "veh_steel",
                    6,
                    None,
                );
            }
        }
    }
    for x in [-5.0f32, -4.25, -3.5] {
        b.cyl(
            [x, 0.0, z + 0.23],
            [x, 0.0, z + 0.250],
            0.27,
            "veh_trim",
            24,
            None,
        );
        b.ring([x, 0.0, z + 0.235], 0.30, 0.26, 0.03, "veh_alu", 24, None);
        for k in 0..4 {
            let m = Mat4::t(x, 0.0, z + 0.252).mul(Mat4::r(45.0 * k as f32, 2));
            b.box_m(
                [-0.25, -0.012, 0.0],
                [0.25, 0.012, 0.012],
                "veh_alu",
                0.0,
                m,
            );
        }
    }
    for y in [-0.5f32, 0.5] {
        for k in 0..8 {
            let xc = -0.35 + y * 0.8 + k as f32 * 0.07;
            b.box_(
                [xc - 0.02, y - 0.28, z + 0.18],
                [xc + 0.02, y + 0.28, z + 0.192],
                "veh_trim",
                0.0,
            );
        }
    }
    for x in [1.45f32, -2.25] {
        b.box_(
            [x - 0.33, -0.33, zt + 0.02],
            [x + 0.33, 0.33, zt + 0.085],
            "veh_roofwhite",
            0.03,
        );
        b.box_(
            [x - 0.37, -0.37, zt + 0.0],
            [x + 0.37, 0.37, zt + 0.045],
            "veh_trim",
            0.01,
        );
        b.box_(
            [x - 0.08, -0.02, zt + 0.085],
            [x + 0.08, 0.02, zt + 0.10],
            "veh_red",
            0.0,
        );
    }
    b.box_(
        [4.6, -0.5, zt + 0.02],
        [5.2, 0.5, zt + 0.07],
        "veh_roofwhite",
        0.02,
    );
    b.cyl(
        [5.45, 0.55, zt + 0.02],
        [5.45, 0.55, zt + 0.09],
        0.07,
        "veh_white",
        12,
        None,
    );
    b.cyl(
        [4.42, -0.6, zt],
        [4.42, -0.6, zt + 0.38],
        0.008,
        "veh_gap",
        5,
        None,
    );
    b.box_(
        [2.0, -0.72, zt + 0.02],
        [2.06, 0.72, zt + 0.045],
        "veh_roofwhite",
        0.0,
    );
    for x in [-5.75f32, -3.0, -1.55, 0.85, 2.0, 4.2, 5.6] {
        b.box_(
            [x - 0.012, -1.02, zt + 0.012],
            [x + 0.012, 1.02, zt + 0.052],
            "veh_roofwhite",
            0.004,
        );
    }
    b.text(
        &format!("{}", 4821 + 37 * v),
        face(3.1, 0.0, z + 0.159, 'T'),
        0.46,
        "veh_navy",
        1.0,
        0.03,
        0.0,
    );
    b.box_(
        [x1 + 0.05, -0.85, 2.60],
        [x1 + 0.165, 0.85, 2.90],
        "veh_black",
        0.02,
    );
    b.text(
        &format!("M{}  UPTOWN", 20 + v),
        face(x1 + 0.172, 0.0, 2.75, 'F'),
        0.17,
        "veh_screen",
        1.0,
        0.02,
        0.0,
    );
    b.text(
        &format!("M{}", 20 + v),
        face(x0 - 0.075, 0.65, 2.72, 'B'),
        0.16,
        "veh_screen",
        1.0,
        0.02,
        0.0,
    );
    b.box_(
        [x0 - 0.06, -0.95, 0.72],
        [x0 - 0.02, 0.95, 1.50],
        "veh_trim",
        0.01,
    );
    for z_ in arange(0.78, 1.46, 0.075) {
        b.box_(
            [x0 - 0.068, -0.9, z_],
            [x0 - 0.055, 0.9, z_ + 0.035],
            "veh_black",
            0.0,
        );
    }
    for s in [1.0f32, -1.0] {
        b.box_(
            [x0 - 0.05, s * 1.0, 0.80],
            [x0 + 0.06, s * 1.22, 1.50],
            "veh_tail",
            0.02,
        );
        b.box_(
            [x0 - 0.055, s * 1.02, 1.55],
            [x0 + 0.05, s * 1.20, 1.70],
            if s > 0.0 { "veh_ind_l" } else { "veh_ind_r" },
            0.02,
        );
        b.box_(
            [x0 - 0.03, s * 0.95, 2.72],
            [x0 + 0.02, s * 1.10, 2.80],
            "veh_tail",
            0.01,
        );
        b.box_(
            [x1 - 0.10, s * 0.72, 0.78],
            [x1 + 0.10, s * 1.08, 0.98],
            "veh_lens",
            0.03,
        );
        b.box_(
            [x1, s * 0.80, 0.83],
            [x1 + 0.112, s * 1.0, 0.93],
            "veh_head",
            0.01,
        );
        b.tube(
            &[
                [x1 - 0.05, s * 1.12, 2.82],
                [x1 + 0.28, s * 1.32, 2.80],
                [x1 + 0.30, s * 1.42, 2.55],
            ],
            0.022,
            "veh_trim",
            7,
            None,
        );
        b.box_(
            [x1 + 0.24, s * 1.33, 2.12],
            [x1 + 0.34, s * 1.52, 2.58],
            "veh_trim",
            0.03,
        );
    }
    b.box_([x1, -1.02, 0.36], [x1 + 0.20, 1.02, 0.70], "veh_trim", 0.05);
    b.box_([x0 - 0.12, -1.15, 0.40], [x0, 1.15, 0.66], "veh_trim", 0.04);
    plate(b, x0 - 0.13, 0.55, 'B', &format!("{} MB", 6120 + v));
    for (y0, y1) in [(-0.1f32, -0.65f32), (0.1, 0.65)] {
        b.beam(
            [x1 + 0.20, y0, 1.22],
            [x1 + 0.20, y1, 1.60],
            0.02,
            0.02,
            "veh_gap",
            [0.0, 0.0, 1.0],
            0.0,
        );
    }
    for x in arange(-5.4, 3.0, 0.86) {
        for y in [-0.98f32, -0.54, 0.54, 0.98] {
            if !(y < 0.0 && x > -0.75 && x < 0.9) && r.random() < 0.93 {
                let z0 = 0.82 + if x < -3.0 { 0.30 } else { 0.0 };
                seat(b, x, y, z0, "veh_blue", 0.42, 0.0);
                if r.random() < 0.5 {
                    let choices = ["veh_cloth_a", "veh_cloth_b", "veh_cloth_c", "veh_denim"];
                    let ci = r.choice(4);
                    person(
                        b,
                        x,
                        y,
                        0.86 + if x < -3.0 { 0.30 } else { 0.0 },
                        choices[ci],
                        false,
                    );
                }
            }
        }
    }
    person(b, 5.35, 0.65, 0.95, "veh_navy", true);
    let q = if v.rem_euclid(2) == 0 {
        "veh_navy"
    } else {
        "veh_red"
    };
    for (s, d) in [(1.0f32, 'L'), (-1.0, 'R')] {
        let a = if s > 0.0 {
            (-1.9f32, 1.6f32)
        } else {
            (1.0, 3.0)
        };
        let y = s * 1.283;
        let p4 = [
            [a.0, y, 0.62],
            [a.1, y, 0.62],
            [a.1, y, 1.18],
            [a.0, y, 1.18],
        ];
        if s < 0.0 {
            b.quad(p4[0], p4[1], p4[2], p4[3], q);
        } else {
            b.quad(p4[3], p4[2], p4[1], p4[0], q);
        }
        let mid = (a.0 + a.1) / 2.0;
        b.text(
            "SUPERDRIP",
            face(mid, y + s * 0.006, 0.95, d),
            0.20,
            "veh_white",
            1.0,
            0.02,
            0.0,
        );
        b.text(
            "WAKE UP LOUD",
            face(mid, y + s * 0.006, 0.75, d),
            0.09,
            "veh_cream",
            1.0,
            0.02,
            0.0,
        );
    }
}

fn k_school(b: &mut VB, v: i64) {
    let (x0, x1, w, zt) = (-5.7f32, 3.75f32, 1.22f32, 3.02f32);
    let n = 11i32;
    let mut bays: Vec<(f32, f32)> = (0..n)
        .map(|i| {
            let a = x0 + 0.42 + i as f32 * 0.72;
            (a, a + 0.64)
        })
        .collect();
    bays.push((2.35, 3.45));
    let p = coach(
        b,
        x0,
        x1,
        w,
        zt,
        0.30,
        &bays,
        (1.72, 2.42),
        ("veh_paint", "veh_paint", "veh_black"),
        &[(2.55, 3.50)],
        &[-3.1],
        0.58,
        (1.65, 2.66),
        (1.70, 2.5),
        0.55,
        0.09,
        0.5,
    );
    for z in [0.95f32, 1.25, 1.55] {
        let k = (z - 0.55) / (zt - 0.30 - 0.55);
        patch(
            b,
            &*p,
            x0 + 0.05,
            2.45,
            k - 0.018,
            k + 0.018,
            0.014,
            "veh_gap",
            Some(50),
            1,
            None,
            0.5,
            0.0,
        );
    }
    for i in 0..(n + 2) {
        let x = x0 + 0.38 + i as f32 * 0.72;
        patch(
            b,
            &*p,
            x - 0.035,
            x + 0.035,
            1.0,
            3.0,
            0.014,
            "veh_paint",
            Some(1),
            14,
            None,
            0.5,
            0.0,
        );
        line(
            b,
            &*p,
            &[(x, 0.02), (x, 0.98)],
            0.02,
            "veh_trim",
            0.005,
            None,
            0.06,
        );
    }
    for x in [-3.4f32, 1.0] {
        b.box_(
            [x - 0.42, -0.36, zt + 0.05],
            [x + 0.42, 0.36, zt + 0.17],
            "veh_roofwhite",
            0.04,
        );
        b.box_(
            [x - 0.46, -0.40, zt + 0.05],
            [x + 0.46, 0.40, zt + 0.11],
            "veh_trim",
            0.01,
        );
    }
    b.cyl(
        [-4.9, 0.0, zt + 0.08],
        [-4.9, 0.0, zt + 0.22],
        0.07,
        "veh_lens",
        12,
        None,
    );
    b.text(
        &format!("{}", 317 + 12 * v),
        face(-1.2, 0.0, zt + 0.096, 'T'),
        0.62,
        "veh_gap",
        1.0,
        0.03,
        0.115,
    );
    patch(
        b,
        &*p,
        x1 - 0.55,
        x1 - 0.04,
        2.1,
        3.0,
        0.02,
        "veh_white",
        Some(5),
        6,
        None,
        0.5,
        0.0,
    );
    for (x, d, q) in [(x1 + 0.10, 'F', 1.0f32), (x0 - 0.07, 'B', -1.0)] {
        b.box_(
            [x - 0.10 * q, -0.72, 2.68],
            [x + 0.03 * q, 0.72, 2.94],
            "veh_paint",
            0.02,
        );
        b.text(
            "SCHOOL BUS",
            face(x + 0.036 * q, 0.0, 2.81, d),
            0.18,
            "veh_gap",
            1.0,
            0.03,
            0.0,
        );
        for (y, m) in [
            (-1.0f32, "veh_red"),
            (1.0, "veh_red"),
            (-0.82, "veh_marker"),
            (0.82, "veh_marker"),
        ] {
            b.cyl(
                [x - 0.08 * q, y, 2.80],
                [x + 0.05 * q, y, 2.80],
                0.085,
                m,
                14,
                None,
            );
        }
    }
    let nose_deck: &[(f32, f32)] = &[
        (5.72, 1.02),
        (5.66, 1.28),
        (5.45, 1.40),
        (4.6, 1.54),
        (3.55, 1.66),
    ];
    let nose_plan: &[(f32, f32)] = &[
        (5.72, 0.72),
        (5.55, 0.86),
        (5.2, 0.96),
        (4.6, 1.06),
        (3.55, 1.12),
    ];
    let zd = pch(nose_deck);
    let wd = pch(nose_plan);
    let nz: Curve = Rc::new(|_x| 0.52);
    let nose = section(
        zd,
        wd,
        nz,
        0.14,
        (0.05, 0.03),
        0.05,
        vec![(4.72, 0.48, 0.56)],
        0.008,
    );
    let mut keys: Vec<f32> = [
        -1.003f32, -1.0, -0.97, -0.9, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75, 0.9, 0.97, 1.0,
        1.003,
    ]
    .iter()
    .map(|k| 4.72 + 0.56 * k)
    .collect();
    keys.extend_from_slice(&[5.69, 5.65, 5.59]);
    let xs = stations(3.6, 5.72, 0.10, &keys);
    loft(b, &*nose, &xs, &VS, &|_, _| "veh_paint", 0.5);
    cap(
        b,
        &*nose,
        5.72,
        1.0,
        0.07,
        &VS,
        14,
        &|v, s| {
            if v > 0.15 && v < 0.95 && s.abs() < 0.62 {
                "veh_trim"
            } else {
                "veh_paint"
            }
        },
        0.5,
    );
    line(
        b,
        &*nose,
        &[(3.8, 1.0), (5.5, 1.0)],
        0.014,
        "veh_gap",
        0.004,
        None,
        0.06,
    );
    line(
        b,
        &*nose,
        &[(3.95, 2.3), (5.4, 2.35)],
        0.05,
        "veh_paint",
        0.012,
        None,
        0.06,
    );
    for z in arange(0.72, 1.15, 0.08) {
        b.box_([5.76, -0.50, z], [5.80, 0.50, z + 0.03], "veh_chrome", 0.0);
    }
    patch(
        b,
        &*nose,
        3.95,
        5.40,
        2.36,
        3.0,
        0.004,
        "veh_black",
        Some(10),
        5,
        None,
        0.5,
        0.0,
    );
    for s in [1.0f32, -1.0] {
        b.cyl(
            [5.60, s * 0.62, 1.0],
            [5.82, s * 0.62, 1.0],
            0.115,
            "veh_chrome",
            16,
            None,
        );
        b.cyl(
            [5.80, s * 0.62, 1.0],
            [5.835, s * 0.62, 1.0],
            0.085,
            "veh_head",
            14,
            None,
        );
        b.box_(
            [5.5, s * 0.80, 0.92],
            [5.66, s * 0.92, 1.06],
            if s > 0.0 { "veh_ind_l" } else { "veh_ind_r" },
            0.02,
        );
        b.tube(
            &[[5.35, s * 0.82, 1.45], [5.75, s * 1.02, 1.85]],
            0.014,
            "veh_trim",
            6,
            None,
        );
        ell_vb(
            b,
            [5.80, s * 1.05, 1.88],
            [0.07, 0.12, 0.16],
            "veh_trim",
            10,
            None,
            None,
        );
        b.tube(
            &[[3.7, s * 1.18, 2.5], [3.95, s * 1.45, 2.45]],
            0.02,
            "veh_trim",
            6,
            None,
        );
        b.box_(
            [3.90, s * 1.36, 1.85],
            [3.98, s * 1.56, 2.50],
            "veh_trim",
            0.03,
        );
        b.box_(
            [x0 - 0.05, s * 0.92, 1.50],
            [x0 + 0.02, s * 1.10, 1.66],
            "veh_tail",
            0.02,
        );
        b.box_(
            [x0 - 0.05, s * 0.92, 1.28],
            [x0 + 0.02, s * 1.10, 1.42],
            if s > 0.0 { "veh_ind_l" } else { "veh_ind_r" },
            0.02,
        );
        b.box_(
            [-3.1 - 0.62, s * 0.62, 0.15],
            [-3.1 - 0.60, s * 1.15, 0.7],
            "veh_tyre",
            0.0,
        );
        let d = if s > 0.0 { 'L' } else { 'R' };
        b.text(
            "WESTHAVEN COACH LINES",
            face(-1.2, s * 1.245, 1.40, d),
            0.15,
            "veh_gap",
            1.0,
            0.02,
            0.0,
        );
    }
    b.box_([5.70, -1.08, 0.48], [5.93, 1.08, 0.74], "veh_trim", 0.05);
    b.box_([x0 - 0.16, -1.18, 0.50], [x0, 1.18, 0.74], "veh_trim", 0.04);
    b.box_(
        [x0 - 0.065, -0.38, 0.80],
        [x0 - 0.04, 0.38, 2.45],
        "veh_paint",
        0.01,
    );
    b.box_(
        [x0 - 0.075, -0.30, 1.72],
        [x0 - 0.06, 0.30, 2.36],
        "veh_black",
        0.01,
    );
    plate(b, x0 - 0.08, 1.05, 'B', &format!("B{} 88", 204 + v));
    for x in arange(-5.0, 2.0, 0.74) {
        for y in [-0.68f32, 0.68] {
            b.box_(
                [x - 0.22, y - 0.46, 1.05],
                [x + 0.2, y + 0.46, 1.50],
                "veh_int",
                0.03,
            );
            b.box_(
                [x - 0.26, y - 0.46, 1.3],
                [x - 0.16, y + 0.46, 2.05],
                "veh_navy",
                0.03,
            );
        }
    }
    person(b, 2.9, 0.62, 1.25, "veh_cloth_b", true);
    b.box_([-3.0, -0.42, 0.60], [5.6, 0.42, 0.95], "veh_under", 0.0);
}

// =====================================================================================
// Duas rodas: moto e bicicleta
// =====================================================================================

fn tyre(b: &mut VB, x: f32, r: f32, w: f32, rim: &str, spokes: usize, disc: bool) {
    let t = w / 2.0;
    let m = Some(Mat4::t(x, 0.0, r));
    lathe_vb(
        b,
        &[
            (r - w, -t * 0.7),
            (r - t, -t),
            (r - 0.004, -t * 0.5),
            (r, 0.0),
            (r - 0.004, t * 0.5),
            (r - t, t),
            (r - w, t * 0.7),
            (r - w, -t * 0.7),
        ],
        28,
        "veh_tyre",
        m,
        0.5,
    );
    lathe_vb(
        b,
        &[
            (r - w * 1.25, -t * 0.6),
            (r - w * 0.9, -t * 0.7),
            (r - w * 0.9, t * 0.7),
            (r - w * 1.25, t * 0.6),
            (r - w * 1.25, -t * 0.6),
        ],
        28,
        rim,
        m,
        0.5,
    );
    b.cyl(
        [x, -0.05, r],
        [x, 0.05, r],
        if !disc { 0.03 } else { 0.06 },
        rim,
        10,
        None,
    );
    for k in 0..spokes {
        let q = k as f32 * 2.0 * PI / spokes as f32;
        let sgn = if k % 2 == 0 { 1.0f32 } else { -1.0 };
        b.beam(
            [x + 0.02 * q.cos(), sgn * 0.03, r + 0.02 * q.sin()],
            [x + (r - w) * q.cos(), 0.0, r + (r - w) * q.sin()],
            if !disc { 0.004 } else { 0.03 },
            if !disc { 0.004 } else { 0.02 },
            rim,
            [0.0, 0.0, 1.0],
            0.0,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn rider(
    b: &mut VB,
    hip: V3,
    sho: V3,
    hand: (f32, f32, f32),
    foot: &[(f32, f32, f32)],
    knee: &[(f32, f32, f32)],
    jacket: &str,
    legs: &str,
    helmet: &str,
    pack: Option<&str>,
) {
    let (m, l) = frame(hip, sho, [1.0, 0.0, 0.0]);
    ell_vb(
        b,
        [0.0, 0.0, l * 0.52],
        [0.125, 0.185, l * 0.66],
        jacket,
        14,
        Some(m),
        None,
    );
    ell_vb(b, hip, [0.16, 0.17, 0.12], legs, 12, None, None);
    let d = mul(sub(sho, hip), 1.0 / l);
    let h = add(add(sho, mul(d, 0.13)), [0.07, 0.0, 0.14]);
    b.cyl(sho, h, 0.055, "veh_skin", 8, None);
    ell_vb(
        b,
        add(h, [0.0, 0.0, -0.02]),
        [0.10, 0.08, 0.12],
        "veh_skin",
        12,
        None,
        None,
    );
    ell_vb(
        b,
        add(h, [-0.01, 0.0, 0.035]),
        [0.145, 0.115, 0.115],
        helmet,
        14,
        None,
        None,
    );
    for s in [1.0f32, -1.0] {
        ell_vb(
            b,
            [sho[0], s * 0.15, sho[2] - 0.04],
            [0.075, 0.085, 0.075],
            jacket,
            8,
            None,
            None,
        );
        let a = [sho[0], s * 0.19, sho[2] - 0.03];
        let hh = [hand.0, s * hand.1, hand.2];
        let e = add(mul(add(a, hh), 0.5), [-0.03, s * 0.09, -0.06]);
        b.tube(&[a, e, hh], 0.048, jacket, 8, Some(0.08));
        ell_vb(b, hh, [0.05, 0.04, 0.04], "veh_int", 8, None, None);
        let ki = if knee.len() == 1 {
            0
        } else if s > 0.0 {
            0
        } else {
            1
        };
        let fi = if foot.len() == 1 {
            0
        } else if s > 0.0 {
            0
        } else {
            1
        };
        let k = knee[ki];
        let ft = foot[fi];
        b.tube(
            &[
                [hip[0] + 0.02, s * 0.10, hip[2]],
                [k.0, s * k.1, k.2],
                [ft.0, s * ft.1, ft.2 + 0.06],
            ],
            0.070,
            legs,
            9,
            Some(0.06),
        );
        b.box_(
            [ft.0 - 0.09, s * ft.1 - 0.045, ft.2],
            [ft.0 + 0.17, s * ft.1 + 0.045, ft.2 + 0.09],
            "veh_int",
            0.025,
        );
    }
    if let Some(pk) = pack {
        let m2 = m.mul(Mat4::t(-0.20, 0.0, l * 0.50));
        b.box_m([-0.12, -0.17, -0.24], [0.06, 0.17, 0.22], pk, 0.04, m2);
    }
}

fn k_moto(b: &mut VB, v: i64) {
    tyre(b, 0.72, 0.31, 0.12, "veh_rim_dark", 10, true);
    tyre(b, -0.70, 0.31, 0.16, "veh_rim_dark", 10, true);
    ell_vb(
        b,
        [0.20, 0.0, 0.80],
        [0.30, 0.17, 0.16],
        "veh_paint",
        14,
        None,
        None,
    );
    b.box_([-0.62, -0.13, 0.70], [0.0, 0.13, 0.82], "veh_int", 0.05);
    b.box_([-0.35, -0.16, 0.32], [0.35, 0.16, 0.66], "veh_steel", 0.05);
    ell_vb(
        b,
        [-0.72, 0.0, 0.80],
        [0.22, 0.11, 0.09],
        "veh_paint",
        10,
        None,
        None,
    );
    b.box_([-0.94, -0.06, 0.74], [-0.90, 0.06, 0.80], "veh_tail", 0.01);
    for s in [1.0f32, -1.0] {
        b.tube(
            &[[0.72, s * 0.10, 0.31], [0.50, s * 0.10, 0.95]],
            0.025,
            "veh_chrome",
            8,
            None,
        );
        b.tube(
            &[
                [0.44, s * 0.05, 1.02],
                [0.36, s * 0.28, 1.05],
                [0.28, s * 0.38, 1.02],
            ],
            0.015,
            "veh_chrome",
            7,
            None,
        );
        b.tube(
            &[[0.30, s * 0.34, 1.04], [0.36, s * 0.40, 1.20]],
            0.007,
            "veh_trim",
            5,
            None,
        );
        b.box_(
            [0.34, s * 0.34, 1.18],
            [0.37, s * 0.46, 1.26],
            "veh_trim",
            0.01,
        );
    }
    ell_vb(
        b,
        [0.64, 0.0, 0.88],
        [0.10, 0.09, 0.10],
        "veh_chrome",
        12,
        None,
        None,
    );
    ell_vb(
        b,
        [0.70, 0.0, 0.88],
        [0.06, 0.07, 0.075],
        "veh_head",
        10,
        None,
        None,
    );
    b.tube(
        &[[0.3, -0.18, 0.40], [0.0, -0.22, 0.30], [-0.75, -0.24, 0.42]],
        0.045,
        "veh_chrome",
        10,
        None,
    );
    ell_vb(
        b,
        [0.72, 0.0, 0.60],
        [0.24, 0.07, 0.05],
        "veh_paint",
        10,
        None,
        None,
    );
    b.box_([-0.95, -0.09, 0.55], [-0.93, 0.09, 0.66], "veh_cream", 0.0);
    if v.rem_euclid(2) != 0 {
        b.box_([-1.02, -0.23, 0.86], [-0.58, 0.23, 1.28], "veh_red", 0.04);
    }
    let jacket = if v.rem_euclid(2) == 0 {
        "veh_int"
    } else {
        "veh_cloth_c"
    };
    let helmet = if v.rem_euclid(2) == 0 {
        "veh_white"
    } else {
        "veh_black"
    };
    rider(
        b,
        [-0.22, 0.0, 0.90],
        [0.10, 0.0, 1.38],
        (0.28, 0.34, 1.06),
        &[(0.02, 0.24, 0.34)],
        &[(0.22, 0.24, 0.74)],
        jacket,
        "veh_denim",
        helmet,
        None,
    );
}

fn k_cycle(b: &mut VB, v: i64) {
    tyre(b, 0.52, 0.34, 0.040, "veh_rim_dark", 20, false);
    tyre(b, -0.50, 0.34, 0.040, "veh_rim_dark", 20, false);
    let bb = [-0.06, 0.0, 0.30];
    let st = [-0.22, 0.0, 0.84];
    let ht = [0.36, 0.0, 0.84];
    let hb = [0.40, 0.0, 0.68];
    for (a, c, q) in [
        (bb, st, 0.018f32),
        (st, ht, 0.017),
        (bb, hb, 0.021),
        (ht, hb, 0.020),
    ] {
        b.tube(&[a, c], q, "veh_paint", 8, None);
    }
    for s in [1.0f32, -1.0] {
        b.tube(
            &[[-0.06, s * 0.02, 0.30], [-0.50, s * 0.06, 0.34]],
            0.010,
            "veh_paint",
            6,
            None,
        );
        b.tube(
            &[[-0.22, s * 0.02, 0.78], [-0.50, s * 0.06, 0.34]],
            0.008,
            "veh_paint",
            6,
            None,
        );
        b.tube(
            &[[0.40, s * 0.04, 0.68], [0.52, s * 0.055, 0.34]],
            0.012,
            "veh_paint",
            6,
            None,
        );
        b.tube(
            &[
                [0.40, 0.0, 0.96],
                [0.42, s * 0.24, 0.97],
                [0.34, s * 0.29, 0.97],
            ],
            0.013,
            "veh_trim",
            7,
            None,
        );
    }
    b.tube(&[ht, [0.40, 0.0, 0.97]], 0.015, "veh_trim", 7, None);
    b.tube(&[st, [-0.25, 0.0, 0.94]], 0.014, "veh_chrome", 7, None);
    b.box_([-0.40, -0.07, 0.93], [-0.12, 0.07, 0.98], "veh_int", 0.02);
    b.ring(
        [-0.06, -0.035, 0.30],
        0.09,
        0.07,
        0.005,
        "veh_steel",
        18,
        Some(Mat4::r(90.0, 0)),
    );
    b.box_([-0.55, -0.02, 0.70], [-0.53, 0.02, 0.74], "veh_tail", 0.0);
    let mut f = [(-0.02f32, 0.11f32, 0.14f32), (-0.10, 0.11, 0.46)];
    let mut k = [(0.20f32, 0.12f32, 0.66f32), (0.24, 0.13, 0.84)];
    if v.rem_euclid(2) != 0 {
        f.reverse();
        k.reverse();
    }
    let jacket = ["veh_cloth_b", "veh_cloth_a", "veh_marker"][(v.rem_euclid(3)) as usize];
    let legs = ["veh_denim", "veh_int"][(v.rem_euclid(2)) as usize];
    let helmet = ["veh_white", "veh_black", "veh_blue"][(v.rem_euclid(3)) as usize];
    let pack = match v.rem_euclid(3) {
        0 => None,
        1 => Some("veh_red"),
        _ => Some("veh_int"),
    };
    rider(
        b,
        [-0.25, 0.0, 1.02],
        [0.12, 0.0, 1.44],
        (0.36, 0.27, 1.01),
        &f,
        &k,
        jacket,
        legs,
        helmet,
        pack,
    );
    if v.rem_euclid(3) == 1 {
        b.box_([-0.78, -0.24, 0.78], [-0.34, 0.24, 1.20], "veh_green", 0.03);
        b.box_([-0.76, -0.18, 0.74], [-0.30, 0.18, 0.78], "veh_trim", 0.0);
    }
}

// =====================================================================================
// Registro KINDS, make, rig/put e build
// =====================================================================================

/// Dimensões e metadados de cada kind (equivalente a `_d(...)` do Python).
#[derive(Clone, Debug)]
pub struct VehicleDims {
    pub l: f32,
    pub w: f32,
    pub ax_f: f32,
    pub ax_r: f32,
    pub track: f32,
    pub r: f32,
    pub tw: f32,
    pub style: Option<&'static str>,
    pub variants: usize,
    pub dual: bool,
    pub h: f32,
}

#[allow(clippy::too_many_arguments)]
fn vd(
    l: f32,
    w: f32,
    ax_f: f32,
    ax_r: f32,
    track: f32,
    r: f32,
    tw: f32,
    style: Option<&'static str>,
    variants: usize,
    dual: bool,
    h: f32,
) -> VehicleDims {
    VehicleDims {
        l,
        w,
        ax_f,
        ax_r,
        track,
        r,
        tw,
        style,
        variants,
        dual,
        h,
    }
}

type KindFn = fn(&mut VB, i64);

fn kind_entry(kind: &str) -> Option<(KindFn, VehicleDims)> {
    Some(match kind {
        "sedan" => (
            k_sedan as KindFn,
            vd(
                5.06,
                1.92,
                1.46,
                -1.36,
                0.795,
                0.335,
                0.225,
                Some("5"),
                3,
                false,
                1.5,
            ),
        ),
        "taxi" => (
            k_taxi as KindFn,
            vd(
                5.06,
                1.92,
                1.46,
                -1.36,
                0.795,
                0.335,
                0.225,
                Some("M"),
                5,
                false,
                1.5,
            ),
        ),
        "hatch" => (
            k_hatch as KindFn,
            vd(
                4.20,
                1.84,
                1.22,
                -1.28,
                0.765,
                0.315,
                0.205,
                Some("7"),
                2,
                false,
                1.5,
            ),
        ),
        "suv" => (
            k_suv as KindFn,
            vd(
                4.84,
                1.96,
                1.45,
                -1.36,
                0.815,
                0.36,
                0.245,
                Some("5D"),
                3,
                false,
                1.5,
            ),
        ),
        "taxi_suv" => (
            k_taxi_suv as KindFn,
            vd(
                4.84,
                1.96,
                1.45,
                -1.36,
                0.815,
                0.36,
                0.245,
                Some("7"),
                4,
                false,
                1.5,
            ),
        ),
        "minivan" => (
            k_minivan as KindFn,
            vd(
                5.18,
                2.0,
                1.55,
                -1.50,
                0.845,
                0.345,
                0.225,
                Some("7"),
                1,
                false,
                1.5,
            ),
        ),
        "police" => (
            k_police as KindFn,
            vd(
                4.92,
                1.96,
                1.45,
                -1.36,
                0.815,
                0.36,
                0.245,
                Some("7D"),
                1,
                false,
                1.5,
            ),
        ),
        "pickup" => (
            k_pickup as KindFn,
            vd(
                6.0,
                2.08,
                1.92,
                -1.75,
                0.85,
                0.39,
                0.27,
                Some("5D"),
                2,
                false,
                1.5,
            ),
        ),
        "van" => (
            k_van as KindFn,
            vd(
                5.94,
                2.08,
                1.95,
                -1.55,
                0.865,
                0.35,
                0.235,
                Some("M"),
                3,
                false,
                2.3,
            ),
        ),
        "box" => (
            k_box as KindFn,
            vd(
                7.95,
                2.45,
                2.97,
                -2.15,
                0.90,
                0.47,
                0.26,
                Some("TW"),
                3,
                true,
                3.4,
            ),
        ),
        "cargo" => (
            k_cargo as KindFn,
            vd(
                11.30,
                2.60,
                4.67,
                -3.40,
                0.93,
                0.47,
                0.28,
                Some("TW"),
                1,
                true,
                3.7,
            ),
        ),
        "bus" => (
            k_bus as KindFn,
            vd(
                12.75,
                2.60,
                3.55,
                -2.75,
                1.08,
                0.48,
                0.28,
                Some("T"),
                2,
                true,
                3.3,
            ),
        ),
        "school" => (
            k_school as KindFn,
            vd(
                11.90,
                2.50,
                4.72,
                -3.10,
                0.95,
                0.48,
                0.28,
                Some("TW"),
                2,
                true,
                3.2,
            ),
        ),
        "moto" => (
            k_moto as KindFn,
            vd(2.1, 0.85, 0.72, -0.70, 0.0, 0.0, 0.0, None, 2, false, 1.75),
        ),
        "cycle" => (
            k_cycle as KindFn,
            vd(1.75, 0.62, 0.52, -0.50, 0.0, 0.0, 0.0, None, 4, false, 1.8),
        ),
        _ => return None,
    })
}

/// Ordem do dicionário `KINDS` do Python.
pub const KIND_NAMES: [&str; 15] = [
    "sedan", "taxi", "hatch", "suv", "taxi_suv", "minivan", "police", "pickup", "van", "box",
    "cargo", "bus", "school", "moto", "cycle",
];

pub fn kinds() -> &'static [&'static str] {
    &KIND_NAMES
}

pub fn dims(kind: &str) -> Option<VehicleDims> {
    kind_entry(kind).map(|(_, d)| d)
}

pub fn variant_count(kind: &str) -> usize {
    kind_entry(kind).map(|(_, d)| d.variants).unwrap_or(0)
}

/// Resultado de `make(kind, variant)`: malhas de carroceria, roda e eixo traseiro (compartilháveis)
/// e dimensões. Equivale ao NS retornado por `vehicles.make`.
#[derive(Clone, Debug)]
pub struct VehicleRig {
    pub kind: String,
    pub variant: usize,
    pub body: Mesh,
    pub wheel: Option<Mesh>,
    pub axle: Option<Mesh>,
    pub dims: VehicleDims,
}

/// `make(kind, variant)` — constrói carroceria + roda/eixos fiéis (sem cache global; o chamador
/// pode cachear por (kind, variant) como traffic.py faz).
pub fn make(kind: &str, variant: i64) -> Option<VehicleRig> {
    let (func, d) = kind_entry(kind)?;
    let v = variant.rem_euclid(d.variants as i64) as usize;
    let mut b = VB::new(&format!("veh_{kind}_{v}"));
    func(&mut b, v as i64);
    let body = b.build();
    let (wheel, axle) = match d.style {
        Some(style) => {
            let wb = wheel(d.r, d.tw, style);
            let wname = format!("wheel_{style}_{}", d.r);
            let wheel_mesh = wb.b.mesh(&wname);
            let mats_single = vec![
                Mat4::t(0.0, d.track, 0.0),
                Mat4::t(0.0, -d.track, 0.0).mul(Mat4::r(180.0, 2)),
            ];
            let mut mats = mats_single.clone();
            if d.dual {
                mats.push(Mat4::t(0.0, d.track - d.tw - 0.03, 0.0));
                mats.push(Mat4::t(0.0, -d.track + d.tw + 0.03, 0.0).mul(Mat4::r(180.0, 2)));
            }
            let mut xb = Builder::new(&format!("{wname}ax"));
            xb.stamp_mb(&wb.b, &mats, false);
            xb.cyl(
                [0.0, -d.track, 0.0],
                [0.0, d.track, 0.0],
                0.045,
                "veh_under",
                8,
                None,
                true,
                None,
                true,
            );
            let mut axle_mesh = xb.build();
            if style == "M" || style == "7" {
                let mut x2 = Builder::new(&format!("{wname}_axle_{}", d.track));
                x2.stamp_mb(&wb.b, &mats_single, false);
                axle_mesh = x2.build();
            }
            (Some(wheel_mesh), Some(axle_mesh))
        }
        None => (None, None),
    };
    Some(VehicleRig {
        kind: kind.to_string(),
        variant: v,
        body,
        wheel,
        axle,
        dims: d,
    })
}

/// Transforma uma malha por uma matriz 4x4 (invertendo a orientação se determinant < 0), como
/// `_x(V, M)` + `MB.stamp` fazem no kit.
pub fn transform_mesh(mesh: &Mesh, m: Mat4) -> Mesh {
    let mut out = mesh.clone();
    let flip = crate::mesh::det3(m) < 0.0;
    for v in &mut out.verts {
        *v = m.point(*v);
    }
    if flip {
        for f in &mut out.faces {
            f.v.reverse();
            if f.uv.len() == f.v.len() {
                f.uv.reverse();
            }
        }
    }
    out
}

fn part_rnd(name: &str) -> f32 {
    frac(Rng::from_str(name).f32())
}

/// Monta os objetos (body, fl, fr, rear) de um rig já construído, aplicando `root` (mundo) e
/// transformações locais dos filhos — `root * body_local` etc. Usado por `put` e por
/// `traffic.rs` para poses animadas (pitch/roll/steer/spin).
pub fn parts_from_rig(
    rig: &VehicleRig,
    name: &str,
    root: Mat4,
    body_local: Mat4,
    fl_local: Mat4,
    fr_local: Mat4,
    rear_local: Mat4,
) -> Vec<Part> {
    let mut parts = Vec::new();
    let body_mesh = transform_mesh(&rig.body, root.mul(body_local));
    parts.push(Part {
        name: name.to_string(),
        mesh: body_mesh,
        rnd: part_rnd(name),
    });
    if let (Some(wheel), Some(axle)) = (&rig.wheel, &rig.axle) {
        let fl_name = format!("{name}_fl");
        let fr_name = format!("{name}_fr");
        let rear_name = format!("{name}_rear");
        parts.push(Part {
            name: fl_name.clone(),
            mesh: transform_mesh(wheel, root.mul(fl_local)),
            rnd: part_rnd(&fl_name),
        });
        parts.push(Part {
            name: fr_name.clone(),
            mesh: transform_mesh(wheel, root.mul(fr_local)),
            rnd: part_rnd(&fr_name),
        });
        parts.push(Part {
            name: rear_name.clone(),
            mesh: transform_mesh(axle, root.mul(rear_local)),
            rnd: part_rnd(&rear_name),
        });
    }
    parts
}

/// Locais padrão de `rig(...)`/`put(...)` para um veículo parado (steer em graus, como no Python).
pub fn static_locals(d: &VehicleDims, steer_deg: f32) -> (Mat4, Mat4, Mat4, Mat4) {
    let body = Mat4::IDENTITY;
    let fl = Mat4::t(d.ax_f, d.track, d.r).mul(Mat4::r(steer_deg, 2));
    let fr = Mat4::t(d.ax_f, -d.track, d.r).mul(Mat4::r(steer_deg + 180.0, 2));
    let rear = Mat4::t(d.ax_r, 0.0, d.r);
    (body, fl, fr, rear)
}

/// Extrai o "root" de `put(kind, coll, matrix, ...)` como o Blender: translação da matriz e
/// apenas o yaw (rotação Z) da matriz.
pub fn root_from_matrix(matrix: Mat4) -> Mat4 {
    let m = matrix.0;
    let yaw = m[4].atan2(m[0]).to_degrees();
    Mat4::t(m[3], m[7], m[11]).mul(Mat4::r(yaw, 2))
}

/// `put(kind, coll, matrix, color, variant, metal, dirt, steer)` — retorna os Parts do veículo
/// (body + `_fl` + `_fr` + `_rear`; moto/cycle só body). Cor/metal/dirt são propriedades de
/// objeto no Python e não alteram a geometria.
#[allow(clippy::too_many_arguments)]
pub fn put(
    kind: &str,
    name: &str,
    matrix: Mat4,
    color: [f32; 3],
    variant: i64,
    metal: f32,
    dirt: f32,
    steer: f32,
) -> Vec<Part> {
    let _ = (color, metal, dirt);
    let Some(rig) = make(kind, variant) else {
        return Vec::new();
    };
    let root = root_from_matrix(matrix);
    let (body_local, fl, fr, rear) = static_locals(&rig.dims, steer);
    parts_from_rig(&rig, name, root, body_local, fl, fr, rear)
}

/// `build_kind`: monta um kind/variante em `matrix` (mesma convenção de `put`).
pub fn build_kind(
    kind: &str,
    variant: i64,
    color: [f32; 3],
    matrix: Mat4,
    steer: f32,
    name: &str,
) -> Option<Vec<Part>> {
    let rig = make(kind, variant)?;
    let _ = color;
    let root = root_from_matrix(matrix);
    let (body_local, fl, fr, rear) = static_locals(&rig.dims, steer);
    Some(parts_from_rig(&rig, name, root, body_local, fl, fr, rear))
}

fn pval<'a>(params: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    for k in keys {
        if let Some(v) = params.get(*k) {
            if !v.is_null() {
                return Some(v);
            }
        }
    }
    None
}

fn p_f32(params: &Value, keys: &[&str]) -> Option<f32> {
    match pval(params, keys)? {
        Value::Number(n) => n.as_f64().map(|x| x as f32),
        Value::String(s) => s.trim().replace(',', ".").parse().ok(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn p_i64(params: &Value, keys: &[&str]) -> Option<i64> {
    match pval(params, keys)? {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|x| x.round() as i64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn p_bool(params: &Value, keys: &[&str]) -> Option<bool> {
    match pval(params, keys)? {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => Some(n.as_f64().unwrap_or(0.0) != 0.0),
        Value::String(s) => {
            let l = s.trim().to_ascii_lowercase();
            Some(matches!(l.as_str(), "1" | "true" | "sim" | "yes" | "on"))
        }
        _ => None,
    }
}

fn p_str<'a>(params: &'a Value, keys: &[&str]) -> Option<&'a str> {
    match pval(params, keys)? {
        Value::String(s) if !s.trim().is_empty() => Some(s.as_str()),
        _ => None,
    }
}

fn preview_color(kind: &str) -> [f32; 3] {
    match kind {
        "taxi" => [0.80, 0.40, 0.012],
        "taxi_suv" | "school" => [0.80, 0.34, 0.010],
        "sedan" => [0.62, 0.63, 0.64],
        "suv" => [0.015, 0.016, 0.018],
        "hatch" => [0.42, 0.02, 0.015],
        "minivan" => [0.25, 0.26, 0.27],
        "police" => [0.75, 0.75, 0.74],
        "pickup" => [0.02, 0.06, 0.18],
        "van" => [0.74, 0.74, 0.72],
        "box" => [0.70, 0.70, 0.68],
        "cargo" => [0.75, 0.28, 0.02],
        "moto" => [0.35, 0.02, 0.02],
        "cycle" => [0.02, 0.12, 0.3],
        _ => [0.7, 0.7, 0.7],
    }
}

fn build_preview(seed: i64) -> Vec<Part> {
    let mut out = Vec::new();
    let mut fb = Builder::new("floor");
    fb.boxm(
        [-40.0, -60.0, -0.1],
        [40.0, 60.0, 0.0],
        "asphalt",
        0.0,
        None,
        None,
        "",
    );
    let floor_mesh = fb.build();
    out.push(Part {
        name: "floor".into(),
        mesh: floor_mesh,
        rnd: frac(Rng::from_str(&format!("floor_{seed}")).f32()),
    });
    let (mut x, mut y) = (0i32, 0i32);
    let mut n = 0usize;
    for &kind in kinds() {
        let d = dims(kind).unwrap();
        for v in 0..d.variants {
            n += 1;
            let name = format!("stand_{kind}_{n}");
            let matrix =
                Mat4::t(x as f32 * 3.4 - 17.0, -(y as f32) * 8.0 + 12.0, 0.0).mul(Mat4::r(90.0, 2));
            let metal = if matches!(kind, "sedan" | "minivan" | "suv") {
                0.8
            } else {
                0.0
            };
            let mut parts = put(
                kind,
                &name,
                matrix,
                preview_color(kind),
                v as i64,
                metal,
                0.4,
                0.0,
            );
            out.append(&mut parts);
            x += 1;
            if x > 10 {
                x = 0;
                y += 1 + if y == 2 { 1 } else { 0 };
            }
        }
    }
    out
}

/// Peso de kinds no modo legado de faixas (compatibilidade com a UI): variedade determinística.
const LEGACY_KINDS: [&str; 20] = [
    "sedan", "taxi", "suv", "van", "hatch", "taxi_suv", "minivan", "pickup", "sedan", "suv",
    "taxi", "van", "box", "hatch", "taxi_suv", "pickup", "police", "bus", "cargo", "school",
];

fn build_legacy(params: &Value, seed: i64) -> Vec<Part> {
    let q = p_f32(params, &["quantidade", "q"])
        .unwrap_or(12.0)
        .round()
        .clamp(1.0, 80.0) as usize;
    let comprimento = p_f32(params, &["comprimento"])
        .unwrap_or(60.0)
        .clamp(4.0, 300.0);
    let faixas = p_f32(params, &["faixas"])
        .unwrap_or(2.0)
        .round()
        .clamp(1.0, 6.0) as usize;
    let largura = p_f32(params, &["largura_faixa"])
        .unwrap_or(3.2)
        .clamp(2.0, 5.0);
    let mut rr = Rng::from_str(&format!("veiculos_{seed}"));
    let base = q / faixas;
    let rem = q % faixas;
    let mut out = Vec::new();
    let mut idx = 0usize;
    let mut cache: HashMap<(String, usize), VehicleRig> = HashMap::new();
    for lane in 0..faixas {
        let m = base + usize::from(lane < rem);
        if m == 0 {
            continue;
        }
        let seg = comprimento / m as f32;
        let y_lane = (lane as f32 - (faixas as f32 - 1.0) * 0.5) * largura;
        let yaw = if lane % 2 == 0 { 0.0 } else { 180.0 };
        for j in 0..m {
            let kind = LEGACY_KINDS[rr.usize(LEGACY_KINDS.len())];
            let d = dims(kind).unwrap();
            let variant = (rr.usize(d.variants) as i64).rem_euclid(d.variants as i64);
            let key = (kind.to_string(), variant as usize);
            if !cache.contains_key(&key) {
                if let Some(rig) = make(kind, variant) {
                    cache.insert(key.clone(), rig);
                }
            }
            let rig = cache.get(&key).unwrap();
            let fit_len = (seg * 0.82) / d.l;
            let fit_w = (largura * 0.80) / d.w;
            let scale = fit_len.min(fit_w).min(1.0).max(0.001);
            let x = -comprimento * 0.5 + (j as f32 + 0.5) * seg;
            let root = Mat4::t(x, y_lane, 0.0)
                .mul(Mat4::r(yaw, 2))
                .mul(Mat4::s(scale, scale, scale));
            let (body_local, fl, fr, rear) = static_locals(&d, 0.0);
            let name = format!("veiculo_{idx}");
            let mut parts = parts_from_rig(rig, &name, root, body_local, fl, fr, rear);
            out.append(&mut parts);
            idx += 1;
        }
    }
    out
}

/// Gerador "veiculos"/"vehicles".
///
/// Modos (params JSON):
/// - **preview** (padrão quando sem `kind`/`tipo` e sem params legados; ou `{"preview":true}`):
///   grade fiel do `build()` do Python — piso `asphalt` + todos os kinds/variantes (`stand_*`).
/// - **kind único**: `{"kind":"police","variant":0,"x":0,"y":0,"z":0,"rot":0,"escala":1,"nome":...}`
///   (aliases `tipo`, `variante`, `seed`); também aceita `color`/`metal`/`dirt` (não alteram a
///   geometria).
/// - **faixas legado** (`quantidade`, `comprimento`, `faixas`, `largura_faixa`): N veículos em
///   faixas paralelas ao longo de X com os modelos fiéis (um Part por objeto: `veiculo_i`,
///   `veiculo_i_fl`, `veiculo_i_fr`, `veiculo_i_rear`).
///
/// `seed` é usado na escolha determinística das faixas legado e no rnd do piso; os modelos em si
/// dependem apenas de (kind, variant+1).
pub fn build(params: &Value, seed: i64) -> Vec<Part> {
    let kind = p_str(params, &["kind", "tipo"]);
    let preview_param = p_bool(params, &["preview", "previa"]);
    let has_legacy = ["quantidade", "q", "comprimento", "faixas", "largura_faixa"]
        .iter()
        .any(|k| params.get(*k).is_some());
    let preview = preview_param.unwrap_or(kind.is_none() && !has_legacy);
    if preview {
        return build_preview(seed);
    }
    if let Some(k) = kind {
        let kind = k.trim().to_ascii_lowercase();
        let Some(rig) = make(&kind, p_i64(params, &["variant", "variante"]).unwrap_or(0)) else {
            return Vec::new();
        };
        let x = p_f32(params, &["x"]).unwrap_or(0.0);
        let y = p_f32(params, &["y"]).unwrap_or(0.0);
        let z = p_f32(params, &["z"]).unwrap_or(0.0);
        let rot = p_f32(params, &["rot", "yaw", "rotacao"]).unwrap_or(0.0);
        let escala = p_f32(params, &["escala", "scale"])
            .unwrap_or(1.0)
            .max(0.001);
        let steer = p_f32(params, &["steer", "direcao"]).unwrap_or(0.0);
        let name = p_str(params, &["nome", "name"])
            .map(str::to_string)
            .unwrap_or_else(|| format!("veiculo_{}", kind));
        let root = Mat4::t(x, y, z)
            .mul(Mat4::r(rot, 2))
            .mul(Mat4::s(escala, escala, escala));
        let (body_local, fl, fr, rear) = static_locals(&rig.dims, steer);
        return parts_from_rig(&rig, &name, root, body_local, fl, fr, rear);
    }
    build_legacy(params, seed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material;
    use serde_json::json;
    use std::collections::HashSet;

    fn total_tris(parts: &[Part]) -> usize {
        parts.iter().map(|p| p.mesh.ntris()).sum()
    }

    fn parts_equal(a: &[Part], b: &[Part]) {
        assert_eq!(a.len(), b.len());
        for (pa, pb) in a.iter().zip(b.iter()) {
            assert_eq!(pa.name, pb.name);
            assert_eq!(pa.mesh.verts, pb.mesh.verts);
            assert_eq!(pa.mesh.slots, pb.mesh.slots);
            assert_eq!(pa.mesh.faces.len(), pb.mesh.faces.len());
            for (fa, fb) in pa.mesh.faces.iter().zip(pb.mesh.faces.iter()) {
                assert_eq!(fa.v, fb.v);
                assert_eq!(fa.mat, fb.mat);
                assert_eq!(fa.uv, fb.uv);
                assert_eq!(fa.smooth, fb.smooth);
            }
        }
    }

    #[test]
    fn helpers_pch_e_stations_fieis() {
        let f = Pch::new(&[(0.0, 0.0), (1.0, 1.0), (2.0, 1.0)]);
        assert!((f.eval(0.0) - 0.0).abs() < 1e-6);
        assert!((f.eval(1.0) - 1.0).abs() < 1e-6);
        assert!((f.eval(2.0) - 1.0).abs() < 1e-6);
        assert!(f.eval(0.5) > 0.0 && f.eval(0.5) < 1.0);
        let st = stations(0.0, 1.0, 0.1, &[0.25, 0.55]);
        assert!(st.windows(2).all(|w| w[0] < w[1]));
        assert!(st.iter().any(|&v| (v - 0.25).abs() < 1e-5));
        assert!((st[0] - 0.0).abs() < 1e-5);
        assert!((st[st.len() - 1] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn todos_kinds_variantes_geram_geometria_e_materiais_registrados() {
        let mut total_variants = 0usize;
        let mut grand_tris = 0usize;
        for &kind in kinds() {
            let d = dims(kind).unwrap();
            assert_eq!(d.variants, variant_count(kind));
            assert!(d.l > 0.0 && d.w > 0.0);
            let mut variant_tris = Vec::new();
            for v in 0..d.variants {
                total_variants += 1;
                let rig = make(kind, v as i64).unwrap();
                let parts = put(
                    kind,
                    &format!("{kind}_{v}"),
                    Mat4::IDENTITY,
                    [0.5, 0.5, 0.5],
                    v as i64,
                    0.0,
                    0.4,
                    0.0,
                );
                let expected_parts = if d.style.is_some() { 4 } else { 1 };
                assert_eq!(parts.len(), expected_parts, "{kind}/{v}");
                let mut tris = 0usize;
                for p in &parts {
                    assert!(
                        !p.mesh.faces.is_empty(),
                        "{kind}/{v}: malha vazia {}",
                        p.name
                    );
                    assert!(!p.mesh.slots.is_empty());
                    for s in &p.mesh.slots {
                        assert!(
                            material::has(s),
                            "{kind}/{v}: material {s:?} ausente no registry"
                        );
                    }
                    let (lo, hi) = p.mesh.bounds();
                    assert!(
                        lo.iter().chain(hi.iter()).all(|x| x.is_finite()),
                        "{kind}/{v}: bounds não finitos {:?} {:?}",
                        lo,
                        hi
                    );
                    tris += p.mesh.ntris();
                }
                // carroceria alta o suficiente e larga/comprida coerente com DIM do Python
                let (lo, hi) = rig.body.bounds();
                let (dx, dy, dz) = (hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
                assert!(
                    dx > d.l * 0.85 && dx < d.l * 1.35,
                    "{kind}/{v}: comprimento {dx} vs {}",
                    d.l
                );
                assert!(
                    dy > d.w * 0.7 && dy < d.w * 1.55,
                    "{kind}/{v}: largura {dy} vs {}",
                    d.w
                );
                assert!(
                    dz > d.h * 0.65 && dz < d.h * 1.35,
                    "{kind}/{v}: altura {dz} vs {}",
                    d.h
                );
                assert!(lo[2].abs() < 0.35, "{kind}/{v}: base z {}", lo[2]);
                // contagem mínima de triângulos por família (carros lofted têm milhares)
                let min_tris = match kind {
                    "moto" | "cycle" => 400,
                    "bus" | "school" | "box" | "cargo" => 5000,
                    _ => 1500,
                };
                assert!(
                    tris >= min_tris,
                    "{kind}/{v}: só {tris} triângulos (mínimo {min_tris})"
                );
                variant_tris.push(tris);
                grand_tris += tris;
            }
            // variantes diferentes não podem ser idênticas em contagem quando o Python varia peças
            if d.variants > 1 {
                let uniq: HashSet<usize> = variant_tris.iter().copied().collect();
                assert!(
                    uniq.len() > 1 || matches!(kind, "moto" | "cycle"),
                    "{kind}: variantes com mesma contagem {variant_tris:?}"
                );
            }
        }
        assert_eq!(total_variants, 38);
        assert!(
            grand_tris > 300_000,
            "poucos triângulos totais: {grand_tris}"
        );
    }

    #[test]
    fn make_e_put_deterministicos_e_com_partes_de_roda() {
        let a = put(
            "taxi_suv",
            "car_teste",
            Mat4::t(3.0, -4.0, 0.0).mul(Mat4::r(37.0, 2)),
            [0.8, 0.3, 0.0],
            2 + 4, // normaliza pelo variant count (4) -> variante 2
            0.5,
            0.3,
            -14.0,
        );
        let b = put(
            "taxi_suv",
            "car_teste",
            Mat4::t(3.0, -4.0, 0.0).mul(Mat4::r(37.0, 2)),
            [0.8, 0.3, 0.0],
            2 + 4,
            0.5,
            0.3,
            -14.0,
        );
        parts_equal(&a, &b);
        assert_eq!(a.len(), 4);
        let names: Vec<&str> = a.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "car_teste",
                "car_teste_fl",
                "car_teste_fr",
                "car_teste_rear"
            ]
        );
        // matriz aplicada: centro do carro perto de (3,-4), yaw 37°
        let (lo, hi) = a[0].mesh.bounds();
        assert!((0.5 * (lo[0] + hi[0]) - 3.0).abs() < 0.6);
        assert!((0.5 * (lo[1] + hi[1]) + 4.0).abs() < 0.6);
        // moto não tem rodas separadas
        let moto = put(
            "moto",
            "m",
            Mat4::IDENTITY,
            [0.3, 0.0, 0.0],
            0,
            0.0,
            0.4,
            0.0,
        );
        assert_eq!(moto.len(), 1);
        // rodas usam os materiais esperados
        let slots: HashSet<&str> = a[1].mesh.slots.iter().map(String::as_str).collect();
        assert!(slots.contains("veh_tyre"));
        assert!(slots.contains("veh_rim"));
    }

    #[test]
    fn build_preview_fiel_e_deterministico() {
        let a = build(&json!({}), 9);
        let b = build(&json!({}), 9);
        parts_equal(&a, &b);
        assert_eq!(a[0].name, "floor");
        assert!(a[0].mesh.slots.iter().any(|s| s == "asphalt"));
        // floor + 38 veículos; 32 com rodas (4 partes) + 6 de duas rodas (1 parte)
        assert_eq!(a.len(), 1 + 32 * 4 + 6, "partes: {}", a.len());
        let names: Vec<&str> = a.iter().map(|p| p.name.as_str()).collect();
        for k in kinds() {
            assert!(
                names.iter().any(|n| n.starts_with(&format!("stand_{k}_"))),
                "{k}"
            );
        }
        let total = total_tris(&a);
        assert!(total > 350_000, "poucos triângulos no preview: {total}");
        // grade dentro do piso (-40..40, -60..60)
        for p in &a[1..] {
            let (lo, hi) = p.mesh.bounds();
            assert!(lo[0] >= -41.0 && hi[0] <= 41.0, "{}", p.name);
            assert!(lo[1] >= -61.0 && hi[1] <= 61.0, "{}", p.name);
            assert!(lo[2] >= -0.5 && hi[2] < 5.0, "{}", p.name);
        }
        let c = build(&json!({"kind": "sedan"}), 1);
        assert_eq!(c.len(), 4);
        assert!(c[0].name == "veiculo_sedan");
    }

    #[test]
    fn build_kind_unitario_e_faixas_legado() {
        let one = build(
            &json!({"kind": "police", "variant": 0, "x": 5.0, "y": -2.0, "rot": 90.0, "nome": "viatura"}),
            1,
        );
        assert_eq!(one.len(), 4);
        assert_eq!(one[0].name, "viatura");
        assert!(!one[0].mesh.faces.is_empty());
        let (lo, hi) = one[0].mesh.bounds();
        // rot 90° em torno de z: comprimento em Y
        assert!((hi[1] - lo[1]) > (hi[0] - lo[0]));
        assert!(build(&json!({"kind": "inexistente"}), 1).is_empty());

        let parts = build(
            &json!({"quantidade": 12, "comprimento": 60.0, "faixas": 2, "largura_faixa": 3.2}),
            5,
        );
        // 12 veículos -> corpo de cada um presente; total de partes >= 12
        let is_body = |n: &str| {
            n.strip_prefix("veiculo_")
                .map(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_digit()))
                .unwrap_or(false)
        };
        let bodies: Vec<&Part> = parts.iter().filter(|p| is_body(&p.name)).collect();
        assert_eq!(
            bodies.len(),
            12,
            "nomes: {:?}",
            parts.iter().map(|p| &p.name).collect::<Vec<_>>()
        );
        for (i, p) in bodies.iter().enumerate() {
            assert_eq!(p.name, format!("veiculo_{i}"));
            let (lo, hi) = p.mesh.bounds();
            assert!(
                lo[0] >= -30.001 && hi[0] <= 30.001,
                "{}: {:?} {:?}",
                p.name,
                lo,
                hi
            );
            assert!(
                lo[1] >= -3.2001 && hi[1] <= 3.2001,
                "{}: {:?} {:?}",
                p.name,
                lo,
                hi
            );
            assert!(
                lo[2] >= -0.01 && hi[2] > 0.8,
                "{}: {:?} {:?}",
                p.name,
                lo,
                hi
            );
        }
        // determinismo e seed muda escolha/geometria
        let parts2 = build(
            &json!({"quantidade": 12, "comprimento": 60.0, "faixas": 2, "largura_faixa": 3.2}),
            5,
        );
        parts_equal(&parts, &parts2);
        let other = build(
            &json!({"quantidade": 12, "comprimento": 60.0, "faixas": 2, "largura_faixa": 3.2}),
            6,
        );
        assert_ne!(total_tris(&parts), total_tris(&other));
        // extremos: quantidade 0 -> 1, 5000 -> 80; faixas 100 -> 6
        assert_eq!(
            build(&json!({"preview": false, "quantidade": 0}), 1)
                .iter()
                .filter(|p| p
                    .name
                    .strip_prefix("veiculo_")
                    .map(|r| r.chars().all(|c| c.is_ascii_digit()))
                    .unwrap_or(false))
                .count(),
            1
        );
        assert_eq!(
            build(&json!({"preview": false, "quantidade": 5000}), 2)
                .iter()
                .filter(|p| p
                    .name
                    .strip_prefix("veiculo_")
                    .map(|r| r.chars().all(|c| c.is_ascii_digit()))
                    .unwrap_or(false))
                .count(),
            80
        );
    }
}
