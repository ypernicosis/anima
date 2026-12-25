//! Núcleo geométrico do port de `source/assets/kit_roof.py`: port fiel das funções auxiliares
//! privadas do módulo Python (que os módulos irmãos acessam como `K._lathe`, `K._panels`, ...).
//!
//! Todas as funções recebem `Builder` (o `MB` do kit) e, quando o Python usa o gerador `rr`,
//! recebem `&mut crate::math::Rng` (o `rng(seed)` determinístico do crate). Os nomes espelham o
//! Python; em `kit_roof.rs` também há aliases com underscore (`_lathe`, `_bf`, ...).

use crate::math::*;
use crate::mesh::{Block, Builder, FaceMeta, Mat4};
use serde_json::Value;

pub const F0: f32 = 0.0;
pub const F1: f32 = 241.0;
pub const DARK: &str = "interior_dark";
pub const GALV: &str = "metal_galv";
pub const RUST: &str = "metal_rust_dark";

// =====================================================================================
// utilidades numéricas / parâmetros JSON
// =====================================================================================

/// `np.arange(start, stop, step)` para passo positivo.
pub fn arange_f32(start: f32, stop: f32, step: f32) -> Vec<f32> {
    if step <= 0.0 || stop <= start {
        return Vec::new();
    }
    let n = ((stop - start) / step).ceil() as usize;
    (0..n).map(|i| start + i as f32 * step).collect()
}

/// `np.linspace(a, b, n)` (n >= 1; n=0 devolve vazio).
pub fn linspace_f32(a: f32, b: f32, n: usize) -> Vec<f32> {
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

/// `round()` do Python (empates para o par, positivo/negativo).
pub fn py_round(x: f32) -> f32 {
    let f = x.floor();
    let d = x - f;
    if (d - 0.5).abs() < 1e-6 {
        if (f as i64) % 2 == 0 {
            f
        } else {
            f + 1.0
        }
    } else if (d + 0.5).abs() < 1e-6 {
        let g = f - 1.0;
        if (g as i64) % 2 == 0 {
            g
        } else {
            f
        }
    } else {
        x.round()
    }
}

/// `int(x)` do Python para valores positivos (truncamento).
pub fn py_int(x: f32) -> i32 {
    x as i32
}

fn pobj(p: &Value) -> Option<&serde_json::Map<String, Value>> {
    p.as_object()
}

pub fn has_param(p: &Value, k: &str) -> bool {
    pobj(p)
        .and_then(|o| o.get(k))
        .map(|v| !v.is_null())
        .unwrap_or(false)
}

/// `float` de um parâmetro JSON.
pub fn pf(p: &Value, k: &str, def: f32) -> f32 {
    match pobj(p).and_then(|o| o.get(k)) {
        Some(Value::Number(n)) => n.as_f64().map(|v| v as f32).unwrap_or(def),
        Some(Value::String(s)) => s.trim().parse::<f32>().unwrap_or(def),
        Some(Value::Bool(b)) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        _ => def,
    }
}

/// `float` de um parâmetro JSON em double (como o Python usa em contas de contagem).
pub fn pfd(p: &Value, k: &str, def: f64) -> f64 {
    match pobj(p).and_then(|o| o.get(k)) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(def),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(def),
        Some(Value::Bool(b)) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        _ => def,
    }
}

/// parâmetro opcional (`None` quando ausente/null).
pub fn popt_f32(p: &Value, k: &str) -> Option<f32> {
    if !has_param(p, k) {
        return None;
    }
    Some(pf(p, k, 0.0))
}

pub fn pi(p: &Value, k: &str, def: i32) -> i32 {
    match pobj(p).and_then(|o| o.get(k)) {
        Some(Value::Number(n)) => n
            .as_i64()
            .map(|v| v as i32)
            .or_else(|| n.as_f64().map(|v| v as i32))
            .unwrap_or(def),
        Some(Value::String(s)) => s.trim().parse::<f32>().map(|v| v as i32).unwrap_or(def),
        Some(Value::Bool(b)) => {
            if *b {
                1
            } else {
                0
            }
        }
        _ => def,
    }
}

pub fn psz(p: &Value, k: &str, def: usize) -> usize {
    pi(p, k, def as i32).max(0) as usize
}

pub fn pb(p: &Value, k: &str, def: bool) -> bool {
    match pobj(p).and_then(|o| o.get(k)) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|v| v != 0.0).unwrap_or(def),
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "sim" | "on" => true,
            "false" | "0" | "no" | "nao" | "off" | "" => false,
            _ => def,
        },
        _ => def,
    }
}

pub fn ps(p: &Value, k: &str, def: &str) -> String {
    match pobj(p).and_then(|o| o.get(k)) {
        Some(Value::String(s)) => s.clone(),
        _ => def.to_string(),
    }
}

/// `Some(String)` só se o parâmetro existir e não for null.
pub fn popt_s(p: &Value, k: &str) -> Option<String> {
    match pobj(p).and_then(|o| o.get(k)) {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

/// Par `[x, y]` (array JSON) ou escalar repetido.
pub fn p2(p: &Value, k: &str, def: (f32, f32)) -> (f32, f32) {
    match pobj(p).and_then(|o| o.get(k)) {
        Some(Value::Array(a)) if a.len() == 2 => (
            a[0].as_f64().map(|v| v as f32).unwrap_or(def.0),
            a[1].as_f64().map(|v| v as f32).unwrap_or(def.1),
        ),
        Some(Value::Number(n)) => {
            let v = n.as_f64().unwrap_or(0.0) as f32;
            (v, v)
        }
        _ => def,
    }
}

/// n = (nx, ny) ou inteiro (para `chiller_bank.n`).
pub fn pn2(p: &Value, k: &str, def: (usize, usize)) -> (usize, usize) {
    match pobj(p).and_then(|o| o.get(k)) {
        Some(Value::Array(a)) if a.len() >= 2 => (
            a[0].as_f64().unwrap_or(def.0 as f64).max(1.0) as usize,
            a[1].as_f64().unwrap_or(def.1 as f64).max(1.0) as usize,
        ),
        Some(Value::Array(a)) if a.len() == 1 => {
            let v = a[0].as_f64().unwrap_or(def.0 as f64).max(1.0) as usize;
            (v, (def.1).max(1))
        }
        Some(Value::Number(n)) => {
            let v = n.as_f64().unwrap_or(1.0).max(1.0) as usize;
            (v, 1)
        }
        _ => def,
    }
}

pub fn opt_param_str<'a>(p: &'a Value, k: &str) -> Option<String> {
    popt_s(p, k)
}

pub fn ps_or_null(p: &Value, k: &str, def: &str) -> Option<String> {
    match pobj(p).and_then(|o| o.get(k)) {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::Bool(b)) => Some(b.to_string()),
        _ => Some(def.to_string()),
    }
}

// =====================================================================================
// vetores / matrizes (T/S/R do kit)
// =====================================================================================

#[inline]
pub fn v3(a: f32, b: f32, c: f32) -> V3 {
    [a, b, c]
}

#[inline]
pub fn unit(v: V3) -> V3 {
    let l = len(v);
    mul(v, 1.0 / l.max(1e-9))
}

#[inline]
pub fn tmat(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::t(x, y, z)
}

#[inline]
pub fn tv(p: V3) -> Mat4 {
    Mat4::tv(p)
}

#[inline]
pub fn rmat(deg: f32, axis: u8) -> Mat4 {
    Mat4::r(deg, axis)
}

#[inline]
pub fn smat(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::s(x, y, z)
}

/// `_x(V, m)` do core.py: aplica 4x4 a um array de pontos.
pub fn xverts(verts: &[V3], m: Option<Mat4>) -> Vec<V3> {
    match m {
        Some(mm) => verts.iter().map(|&p| mm.point(p)).collect(),
        None => verts.to_vec(),
    }
}

/// `_p(ang, r, z=0)` (graus, eixo Z).
pub fn p_at(ang: f32, r: f32, z: f32) -> V3 {
    let a = ang.to_radians();
    [r * a.cos(), r * a.sin(), z]
}

/// `_q(ang, r)` (2-D).
pub fn q_at(ang: f32, r: f32) -> (f32, f32) {
    let a = ang.to_radians();
    (r * a.cos(), r * a.sin())
}

/// `_facing(p, n)`: 4x4 em p cujo +Z é n.
pub fn facing(p: V3, n: V3) -> Mat4 {
    let (m, _) = frame(p, add(p, n), [0.0, 0.0, 1.0]);
    m
}

/// `_face(O, U, V)`: frame local de um retângulo; devolve (matriz, largura, altura).
pub fn face(o: V3, u: V3, v: V3) -> (Mat4, f32, f32) {
    let lu = len(u).max(1e-9);
    let lv = len(v).max(1e-9);
    let x = mul(u, 1.0 / lu);
    let y = mul(v, 1.0 / lv);
    let z = cross(x, y);
    let m = Mat4([
        x[0], y[0], z[0], o[0], x[1], y[1], z[1], o[1], x[2], y[2], z[2], o[2], 0.0, 0.0, 0.0, 1.0,
    ]);
    (m, lu, lv)
}

/// `_bf(lo, hi, s)`: face de uma caixa alinhada aos eixos (`x X y Y Z`).
pub fn bf(lo: V3, hi: V3, s: char) -> (Mat4, f32, f32) {
    let (a, b, c) = (lo[0], lo[1], lo[2]);
    let (d, e, f) = (hi[0], hi[1], hi[2]);
    let (o, u, vv) = match s {
        'y' => ([a, b, c], [d - a, 0.0, 0.0], [0.0, 0.0, f - c]),
        'Y' => ([d, e, c], [a - d, 0.0, 0.0], [0.0, 0.0, f - c]),
        'X' => ([d, b, c], [0.0, e - b, 0.0], [0.0, 0.0, f - c]),
        'x' => ([a, e, c], [0.0, b - e, 0.0], [0.0, 0.0, f - c]),
        _ => ([a, b, f], [d - a, 0.0, 0.0], [0.0, e - b, 0.0]),
    };
    face(o, u, vv)
}

/// `_legs(P)`: pernas retas de uma polilinha (início, fim, direção unitária, comprimento).
pub fn legs(p: &[V3]) -> Vec<(V3, V3, V3, f32)> {
    let mut out = Vec::new();
    for w in p.windows(2) {
        let l = len(sub(w[1], w[0]));
        if l > 1e-4 {
            out.push((w[0], w[1], mul(sub(w[1], w[0]), 1.0 / l), l));
        }
    }
    out
}

/// `_sides(P)`: vetor horizontal unitário à direita de cada perna (pernas verticais herdam).
pub fn sides(p: &[V3]) -> Vec<V3> {
    let ls = legs(p);
    let mut s: Vec<Option<V3>> = Vec::with_capacity(ls.len());
    for (_, _, d, _) in &ls {
        if d[2].abs() < 0.95 {
            s.push(Some(cross(*d, [0.0, 0.0, 1.0])));
        } else {
            s.push(None);
        }
    }
    let mut good = s.iter().find_map(|x| *x).unwrap_or([1.0, 0.0, 0.0]);
    let mut out = Vec::with_capacity(s.len());
    for x in s {
        if let Some(v) = x {
            good = unit(v);
        }
        out.push(good);
    }
    out
}

/// `_offset(P, off, dz=0)`: cópia paralela de uma polilinha com cantos mitrados.
pub fn offset_polyline(p: &[V3], off: f32, dz: f32) -> Vec<V3> {
    if p.is_empty() {
        return Vec::new();
    }
    let s = sides(p);
    if s.is_empty() {
        return p.iter().map(|q| add(*q, [0.0, 0.0, dz])).collect();
    }
    let mut out = Vec::with_capacity(p.len());
    for k in 0..p.len() {
        let a = s[k.saturating_sub(1).min(s.len() - 1)];
        let b = s[k.min(s.len() - 1)];
        let m = add(a, b);
        let q = dot(m, a);
        let dir = if q.abs() > 0.2 { mul(m, 1.0 / q) } else { b };
        out.push(add(add(p[k], mul(dir, off)), [0.0, 0.0, dz]));
    }
    out
}

// =====================================================================================
// primitivas do MB estendido (`mb.add` com rnd por face)
// =====================================================================================

/// Bloco com `rnd` (e opcionalmente material/smooth) por face — o `MB.add(V, F, mat, uv, rnd_array, smooth)`
/// do Python, que o `Builder::add` escalar do crate não cobre.
pub fn add_face_rnds(
    b: &mut Builder,
    verts: Vec<V3>,
    faces: Vec<Vec<u32>>,
    mat: &str,
    rnds: &[f32],
    smooth: bool,
) {
    add_face_rnds_uv(b, verts, faces, mat, None, rnds, smooth);
}

pub fn add_face_rnds_uv(
    b: &mut Builder,
    verts: Vec<V3>,
    faces: Vec<Vec<u32>>,
    mat: &str,
    uvs: Option<Vec<Vec<[f32; 2]>>>,
    rnds: &[f32],
    smooth: bool,
) {
    if faces.is_empty() {
        return;
    }
    let meta: Vec<FaceMeta> = (0..faces.len())
        .map(|i| FaceMeta {
            mat: mat.to_string(),
            rnd: *rnds.get(i).unwrap_or(&0.0),
            smooth,
        })
        .collect();
    b.blocks.push(Block {
        v: verts,
        f: faces,
        uv: uvs,
        mat: String::new(),
        rnd: 0.0,
        smooth: false,
        meta: Some(meta),
    });
}

/// `_copies(mb, sub, mats)`: cozinha cópias de todos os blocos de `sub` em `mb`, com
/// `(rnd_face + r_cópia) % 1` (vetor `r` sorteado antes, um por cópia).
pub fn copies(b: &mut Builder, sub: &Builder, mats: &[Mat4]) {
    let n = mats.len();
    if n == 0 {
        return;
    }
    let r: Vec<f32> = (0..n).map(|_| b.rng.random()).collect();
    for blk in &sub.blocks {
        let nv = blk.v.len();
        if nv == 0 || blk.f.is_empty() {
            continue;
        }
        let nf = blk.f.len();
        let mut verts: Vec<V3> = Vec::with_capacity(n * nv);
        for m in mats {
            for p in &blk.v {
                verts.push(m.point(*p));
            }
        }
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity(n * nf);
        let mut meta: Vec<FaceMeta> = Vec::with_capacity(n * nf);
        let mut uv: Option<Vec<Vec<[f32; 2]>>> =
            blk.uv.as_ref().map(|_| Vec::with_capacity(n * nf));
        for (ci, m) in mats.iter().enumerate() {
            let flip = crate::mesh::det3(*m) < 0.0;
            let base = (ci * nv) as u32;
            for fi in 0..nf {
                let face = &blk.f[fi];
                let mut idx: Vec<u32> = face.iter().map(|&i| i + base).collect();
                if flip {
                    idx.reverse();
                }
                faces.push(idx);
                let (fmat, frnd, fsm) = match &blk.meta {
                    Some(mt) => {
                        let fm = &mt[fi.min(mt.len() - 1)];
                        (fm.mat.clone(), fm.rnd, fm.smooth)
                    }
                    None => (blk.mat.clone(), blk.rnd, blk.smooth),
                };
                meta.push(FaceMeta {
                    mat: fmat,
                    rnd: frac(frnd + r[ci]),
                    smooth: fsm,
                });
                if let (Some(o), Some(src)) = (uv.as_mut(), blk.uv.as_ref()) {
                    let mut row = src[fi.min(src.len() - 1)].clone();
                    if flip {
                        row.reverse();
                    }
                    o.push(row);
                }
            }
        }
        b.blocks.push(Block {
            v: verts,
            f: faces,
            uv,
            mat: String::new(),
            rnd: 0.0,
            smooth: false,
            meta: Some(meta),
        });
    }
}

/// `_lathe(mb, prof, mat, seg=32, m=None, rnd=None, a0=0, a1=360, smooth=True)`.
pub fn lathe_opt(
    b: &mut Builder,
    prof: &[(f32, f32)],
    mat: &str,
    seg: usize,
    m: Option<Mat4>,
    rnd: Option<f32>,
    a0: f32,
    a1: f32,
    smooth: bool,
) {
    if prof.len() < 2 || seg == 0 {
        return;
    }
    let rnd = rnd.unwrap_or_else(|| b.rng.random());
    let full = a1 - a0 >= 359.9;
    let n = if full { seg } else { seg + 1 };
    let ang: Vec<f32> = (0..n)
        .map(|i| (a0 + i as f32 * (a1 - a0) / seg as f32).to_radians())
        .collect();
    let cs: Vec<[f32; 2]> = ang.iter().map(|a| [a.cos(), a.sin()]).collect();
    let mut s = 0.0f32;
    for w in prof.windows(2) {
        let (ra, za) = w[0];
        let (rb, zb) = w[1];
        let l = ((rb - ra) * (rb - ra) + (zb - za) * (zb - za)).sqrt();
        if l < 1e-6 {
            continue;
        }
        let mut v: Vec<V3> = Vec::with_capacity(2 * n);
        for c in &cs {
            v.push([c[0] * ra, c[1] * ra, za]);
        }
        for c in &cs {
            v.push([c[0] * rb, c[1] * rb, zb]);
        }
        let ww = (a1 - a0).to_radians() / seg as f32 * ra.max(rb);
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity(seg);
        let mut uvr: Vec<Vec<[f32; 2]>> = Vec::with_capacity(seg);
        for i in 0..seg {
            let j = if full { (i + 1) % n } else { i + 1 };
            let (idx, base_uv): (Vec<u32>, Vec<[f32; 2]>) = if ra < 1e-6 {
                (
                    vec![i as u32, (j + n) as u32, (i + n) as u32],
                    vec![[0.5 * ww, 0.0], [ww, l], [0.0, l]],
                )
            } else if rb < 1e-6 {
                (
                    vec![i as u32, j as u32, (i + n) as u32],
                    vec![[0.0, 0.0], [ww, 0.0], [0.5 * ww, l]],
                )
            } else {
                (
                    vec![i as u32, j as u32, (j + n) as u32, (i + n) as u32],
                    vec![[0.0, 0.0], [ww, 0.0], [ww, l], [0.0, l]],
                )
            };
            let du = i as f32 * ww;
            let row: Vec<[f32; 2]> = base_uv.into_iter().map(|q| [q[0] + du, q[1] + s]).collect();
            faces.push(idx);
            uvr.push(row);
        }
        s += l;
        let wverts = xverts(&v, m);
        b.add(wverts, faces, mat, Some(uvr), Some(rnd), smooth);
    }
}

/// Conveniência: lathe completo (360°, rnd do stream, smooth).
pub fn lathe(b: &mut Builder, prof: &[(f32, f32)], mat: &str, seg: usize, m: Option<Mat4>) {
    lathe_opt(b, prof, mat, seg, m, None, 0.0, 360.0, true);
}

/// Conveniência: lathe com rnd explícito, 360°, smooth.
pub fn lathe_rnd(
    b: &mut Builder,
    prof: &[(f32, f32)],
    mat: &str,
    seg: usize,
    m: Option<Mat4>,
    rnd: Option<f32>,
) {
    lathe_opt(b, prof, mat, seg, m, rnd, 0.0, 360.0, true);
}

/// Conveniência: lathe em arco parcial (rnd do stream, smooth).
pub fn lathe_arc(
    b: &mut Builder,
    prof: &[(f32, f32)],
    mat: &str,
    seg: usize,
    m: Option<Mat4>,
    a0: f32,
    a1: f32,
) {
    lathe_opt(b, prof, mat, seg, m, None, a0, a1, true);
}

/// `_torus(mb, c, R_, r, mat, seg=48, rs=5, m=None, rnd=None)`.
pub fn torus_opt(
    b: &mut Builder,
    c: V3,
    big_r: f32,
    r: f32,
    mat: &str,
    seg: usize,
    rs: usize,
    m: Option<Mat4>,
    rnd: Option<f32>,
) {
    if seg == 0 || rs == 0 {
        return;
    }
    let mut verts: Vec<V3> = Vec::with_capacity(seg * rs);
    for i in 0..seg {
        let a = i as f32 * 2.0 * std::f32::consts::PI / seg as f32;
        for j in 0..rs {
            let bb = j as f32 * 2.0 * std::f32::consts::PI / rs as f32;
            let rr = big_r + r * bb.cos();
            verts.push([rr * a.cos(), rr * a.sin(), r * bb.sin()]);
        }
    }
    let mut faces: Vec<Vec<u32>> = Vec::with_capacity(seg * rs);
    for i in 0..seg {
        let i2 = (i + 1) % seg;
        for j in 0..rs {
            let j2 = (j + 1) % rs;
            faces.push(vec![
                (i * rs + j) as u32,
                (i2 * rs + j) as u32,
                (i2 * rs + j2) as u32,
                (i * rs + j2) as u32,
            ]);
        }
    }
    let mm = match m {
        None => tv(c),
        Some(mm) => tv(c).mul(mm),
    };
    let tvrt = verts.iter().map(|&p| mm.point(p)).collect();
    b.add(tvrt, faces, mat, None, rnd, true);
}

/// Conveniência: torus 360°, sem transformação local extra.
pub fn torus(
    b: &mut Builder,
    c: V3,
    big_r: f32,
    r: f32,
    mat: &str,
    seg: usize,
    rs: usize,
    m: Option<Mat4>,
) {
    torus_opt(b, c, big_r, r, mat, seg, rs, m, None);
}

/// `_blob(mb, c, rad, mat, rr, n=8, jit=.12, flat=None, rnd=None)`.
pub fn blob(
    b: &mut Builder,
    c: V3,
    rad: V3,
    mat: &str,
    rr: &mut Rng,
    n: usize,
    jit: f32,
    flat: Option<f32>,
    rnd: Option<f32>,
) {
    let n = n.max(3);
    let nt = (n / 2 + 2).max(2);
    let ts = linspace_f32(0.0, std::f32::consts::PI, nt);
    let t_int: Vec<f32> = if nt >= 3 {
        ts[1..nt - 1].to_vec()
    } else {
        Vec::new()
    };
    let mut pts: Vec<V3> = Vec::new();
    pts.push([0.0, 0.0, -1.0]);
    for &p in &t_int {
        for k in 0..n {
            let q = k as f32 * 2.0 * std::f32::consts::PI / n as f32;
            pts.push([p.sin() * q.cos(), p.sin() * q.sin(), -p.cos()]);
        }
    }
    pts.push([0.0, 0.0, 1.0]);
    for p in &mut pts {
        let f = 1.0 + rr.uniform(-jit, jit);
        p[0] *= f * rad[0];
        p[1] *= f * rad[1];
        p[2] *= f * rad[2];
        if let Some(fl) = flat {
            if p[2] < fl {
                p[2] = fl;
            }
        }
        *p = add(*p, c);
    }
    let k = t_int.len();
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for q in 0..k.saturating_sub(1) {
        for i in 0..n {
            let j = (i + 1) % n;
            let qn = (q + 1) * n;
            faces.push(vec![
                (1 + q * n + i) as u32,
                (1 + q * n + j) as u32,
                (1 + qn + j) as u32,
                (1 + qn + i) as u32,
            ]);
        }
    }
    let rnd = rnd.unwrap_or_else(|| b.rng.random());
    if !faces.is_empty() {
        b.add(pts.clone(), faces, mat, None, Some(rnd), true);
    }
    let e = pts.len() - 1;
    // O Python empilha os dois grupos (n triângulos de baixo, depois n de cima) num único add.
    let mut all: Vec<Vec<u32>> = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        all.push(vec![0, (1 + j) as u32, (1 + i) as u32]);
    }
    for i in 0..n {
        let last = (k.saturating_sub(1)) * n;
        let j = (i + 1) % n;
        all.push(vec![e as u32, (1 + last + i) as u32, (1 + last + j) as u32]);
    }
    b.add(pts, all, mat, None, Some(rnd), true);
}

// =====================================================================================
// parafusos / painéis / louvres / molduras / portas
// =====================================================================================

/// `_bolt_mb(r, h, mat)`: parafuso sextavado (aresta viva).
pub fn bolt_mb(r: f32, h: f32, mat: &str) -> Builder {
    let mut b = Builder::new("bolt");
    b.cyl(
        [0.0, 0.0, -0.002],
        [0.0, 0.0, h],
        r,
        mat,
        6,
        None,
        false,
        None,
        false,
    );
    let mut verts: Vec<V3> = Vec::new();
    for i in 0..6 {
        let a = i as f32 * std::f32::consts::PI / 3.0;
        verts.push([a.cos() * r, a.sin() * r, h]);
    }
    b.add(verts, vec![vec![0, 1, 2, 3, 4, 5]], mat, None, None, false);
    b
}

/// `bolts(mb, pts, normal, r=.02, mat=GALV, h=None)`.
pub fn bolts_opt(b: &mut Builder, pts: &[V3], normal: V3, r: f32, mat: &str, h: Option<f32>) {
    if pts.is_empty() {
        return;
    }
    let sub = bolt_mb(r, h.unwrap_or(r * 0.9), mat);
    let ms: Vec<Mat4> = pts.iter().map(|&p| facing(p, normal)).collect();
    copies(b, &sub, &ms);
}

/// Conveniência `bolts(..., h=None)`.
pub fn bolts(b: &mut Builder, pts: &[V3], normal: V3, r: f32, mat: &str) {
    bolts_opt(b, pts, normal, r, mat, None);
}

/// `_panels`: chapa com painéis separados, frestas e parafusos.
#[derive(Clone, Debug)]
pub struct PanelOpt {
    pub gap: f32,
    pub th: f32,
    pub bevel: f32,
    pub screws: bool,
    pub edge: f32,
    pub jit: f32,
    pub drop: f32,
    pub mat2: Option<String>,
}
impl Default for PanelOpt {
    fn default() -> Self {
        PanelOpt {
            gap: 0.016,
            th: 0.022,
            bevel: 0.006,
            screws: true,
            edge: 0.0,
            jit: 0.003,
            drop: 0.0,
            mat2: None,
        }
    }
}

pub fn panels(
    b: &mut Builder,
    f: (Mat4, f32, f32),
    nu: usize,
    nv: usize,
    mat: &str,
    opt: &PanelOpt,
) {
    let (f, lu, lv) = f;
    if nu == 0 || nv == 0 {
        return;
    }
    let us = linspace_f32(opt.edge, lu - opt.edge, nu + 1);
    let vs = linspace_f32(opt.edge, lv - opt.edge, nv + 1);
    let mut pts: Vec<V3> = Vec::new();
    for i in 0..nu {
        for j in 0..nv {
            let u0 = us[i] + opt.gap / 2.0;
            let u1 = us[i + 1] - opt.gap / 2.0;
            let v0 = vs[j] + opt.gap / 2.0;
            let v1 = vs[j + 1] - opt.gap / 2.0;
            let t = opt.th + b.rng.uniform(-opt.jit, opt.jit);
            let mt = if opt.mat2.is_some() && b.rng.random() < opt.drop {
                opt.mat2.clone().unwrap()
            } else {
                mat.to_string()
            };
            let skip = if opt.bevel > 0.0 { "" } else { "z" };
            b.boxm(
                [u0, v0, -0.01],
                [u1, v1, t],
                &mt,
                opt.bevel,
                Some(f),
                None,
                skip,
            );
            if opt.screws {
                let q = 0.035;
                let ny = ((v1 - v0) / 0.45) as i32 + 1;
                let ny = ny.max(2) as usize;
                let ys = linspace_f32(v0 + q, v1 - q, ny);
                for x in [u0 + q, u1 - q] {
                    for y in ys.iter().copied() {
                        pts.push([x, y, t]);
                    }
                }
            }
        }
    }
    if opt.screws && !pts.is_empty() {
        let sub = bolt_mb(0.011, 0.007, mat);
        let ms: Vec<Mat4> = pts.iter().map(|&p| f.mul(tv(p))).collect();
        copies(b, &sub, &ms);
    }
}

/// `_louvre`: aletas reais sobre recesso escuro.
#[derive(Clone, Debug)]
pub struct LouvreOpt {
    pub mat: String,
    pub depth: f32,
    pub th: f32,
    pub ang: f32,
    pub back: bool,
    pub back_d: f32,
    pub vert: bool,
    pub broken: f32,
}
impl LouvreOpt {
    pub fn new(mat: &str) -> Self {
        LouvreOpt {
            mat: mat.to_string(),
            depth: 0.11,
            th: 0.012,
            ang: 42.0,
            back: true,
            back_d: 0.16,
            vert: false,
            broken: 0.02,
        }
    }
    pub fn default_dark() -> Self {
        Self::new("metal_louvre_dark")
    }
}

pub fn louvre(b: &mut Builder, f: (Mat4, f32, f32), n: usize, o: &LouvreOpt) {
    let (f, lu, lv) = f;
    if n == 0 {
        return;
    }
    let (l, h) = if o.vert { (lv, lu) } else { (lu, lv) };
    let mut sub = Builder::new("slat");
    sub.boxm(
        [0.0, -o.depth / 2.0, -o.th / 2.0],
        [l, o.depth / 2.0, o.th / 2.0],
        &o.mat,
        0.0,
        None,
        None,
        "",
    );
    sub.boxm(
        [0.0, o.depth / 2.0 - 0.012, o.th / 2.0],
        [l, o.depth / 2.0, o.th / 2.0 + 0.018],
        &o.mat,
        0.0,
        None,
        None,
        "",
    );
    let mut ms: Vec<Mat4> = Vec::with_capacity(n);
    for k in 0..n {
        let t = (k as f32 + 0.5) / n as f32 * h;
        let mut a = o.ang + b.rng.normal(0.5);
        if b.rng.random() < o.broken {
            a += b.rng.uniform(-18.0, 18.0);
        }
        let (c, s) = (a.to_radians().cos(), a.to_radians().sin());
        let mut m = Mat4::IDENTITY;
        if o.vert {
            // colunas: (0,1,0), (-s,0,c), (c,0,s), trans (t,0,-depth*.42)
            m.0 = [
                0.0,
                -s,
                c,
                t,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                c,
                s,
                -o.depth * 0.42,
                0.0,
                0.0,
                0.0,
                1.0,
            ];
        } else {
            // colunas: (1,0,0), (0,-s,c), (0,-c,-s), trans (0,t,-depth*.42)
            m.0 = [
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -s,
                -c,
                t,
                0.0,
                c,
                -s,
                -o.depth * 0.42,
                0.0,
                0.0,
                0.0,
                1.0,
            ];
        }
        ms.push(f.mul(m));
    }
    copies(b, &sub, &ms);
    if o.back {
        let p = |x: f32, y: f32| f.point([x, y, -o.back_d]);
        b.quad(
            p(0.0, 0.0),
            p(lu, 0.0),
            p(lu, lv),
            p(0.0, lv),
            DARK,
            None,
            None,
        );
    }
}

/// `_frame_rect(mb, f, w, mat, th=.03, bevel=.006, back=.03)`.
pub fn frame_rect(
    b: &mut Builder,
    f: (Mat4, f32, f32),
    w: f32,
    mat: &str,
    th: f32,
    bevel: f32,
    back: f32,
) {
    let (fm, lu, lv) = f;
    for (lo, hi) in [
        ((0.0, 0.0), (lu, w)),
        ((0.0, lv - w), (lu, lv)),
        ((0.0, w), (w, lv - w)),
        ((lu - w, w), (lu, lv - w)),
    ] {
        b.boxm(
            [lo.0, lo.1, -back],
            [hi.0, hi.1, th],
            mat,
            bevel,
            Some(fm),
            None,
            "",
        );
    }
}

/// `_handle(mb, F, u, v, l=.16, mat='metal_dark', vert=True)`.
pub fn handle(b: &mut Builder, f: Mat4, u: f32, v: f32, l: f32, mat: &str, vert: bool) {
    let (a, c) = if vert {
        ((u, v - l / 2.0), (u, v + l / 2.0))
    } else {
        ((u - l / 2.0, v), (u + l / 2.0, v))
    };
    let pts = [
        f.point([a.0, a.1, 0.0]),
        f.point([a.0, a.1, 0.05]),
        f.point([c.0, c.1, 0.05]),
        f.point([c.0, c.1, 0.0]),
    ];
    b.tube(&pts, 0.009, mat, 6, Some(0.02), true, None);
}

/// `_door(mb, F, u, v, w, h, mat, hinge=True, louvre=False, frame_mat=None)`.
pub fn door(
    b: &mut Builder,
    f: Mat4,
    u: f32,
    v: f32,
    w: f32,
    h: f32,
    mat: &str,
    hinge: bool,
    with_louvre: bool,
    frame_mat: Option<&str>,
) {
    b.boxm(
        [u - 0.05, v - 0.05, -0.01],
        [u + w + 0.05, v + h + 0.05, 0.028],
        frame_mat.unwrap_or(mat),
        0.006,
        Some(f),
        None,
        "",
    );
    b.boxm(
        [u, v, 0.0],
        [u + w, v + h, 0.05],
        mat,
        0.008,
        Some(f),
        None,
        "",
    );
    if hinge {
        for t in [0.15f32, 0.5, 0.85] {
            let p0 = f.point([u - 0.012, v + h * t - 0.06, 0.05]);
            let p1 = f.point([u - 0.012, v + h * t + 0.06, 0.05]);
            b.cyl(p0, p1, 0.014, "metal_dark", 6, None, true, None, true);
        }
    }
    handle(b, f, u + w - 0.09, v + h * 0.48, 0.16, "metal_dark", true);
    let f2 = f.mul(tmat(0.0, 0.0, 0.05));
    if with_louvre {
        let mut o = LouvreOpt::new("metal_dark");
        o.depth = 0.05;
        o.th = 0.006;
        o.ang = 40.0;
        o.back = true;
        o.back_d = 0.002;
        o.broken = 0.0;
        louvre(
            b,
            (
                f2.mul(tmat(u + w * 0.2, v + h * 0.62, 0.004)),
                w * 0.6,
                h * 0.25,
            ),
            7,
            &o,
        );
    }
}

/// `_placard(mb, F, u, v, w=.24, h=.17, mat='paint_yellow')`.
pub fn placard(b: &mut Builder, f: Mat4, u: f32, v: f32, w: f32, h: f32, mat: &str) {
    b.boxm(
        [u, v, 0.0],
        [u + w, v + h, 0.006],
        mat,
        0.0,
        Some(f),
        None,
        "",
    );
}

// =====================================================================================
// flanges, válvulas, tubulações
// =====================================================================================

/// `_flange(mb, p, n, r, mat, t=.03, seg=18, nb=8)`.
pub fn flange(b: &mut Builder, p: V3, n: V3, r: f32, mat: &str, t: f32, seg: usize, nb: usize) {
    let n = unit(n);
    let m = facing(p, n);
    lathe(
        b,
        &[(0.0, -t), (r * 1.65, -t), (r * 1.65, t), (0.0, t)],
        mat,
        seg,
        Some(m),
    );
    let mut q: Vec<V3> = Vec::new();
    let mut q2: Vec<V3> = Vec::new();
    for k in 0..nb {
        let a = k as f32 * 2.0 * std::f32::consts::PI / nb as f32;
        q.push(m.point([a.cos() * r * 1.36, a.sin() * r * 1.36, t]));
        q2.push(m.point([a.cos() * r * 1.36, a.sin() * r * 1.36, -t]));
    }
    let br = (0.008f32).max(r * 0.13);
    bolts(b, &q, n, br, "metal_dark");
    bolts(b, &q2, neg(n), br, "metal_dark");
}

/// `_valve(mb, p, axis, r, mat='metal_dark', wheel='paint_red', up=(0,0,1))`.
pub fn valve(b: &mut Builder, p: V3, axis: V3, r: f32, mat: &str, wheel: &str, up: V3) {
    let d = unit(axis);
    let u = unit(up);
    let m = facing(p, d);
    lathe(
        b,
        &[
            (r * 1.05, -r * 1.9),
            (r * 1.5, -r),
            (r * 1.5, r),
            (r * 1.05, r * 1.9),
        ],
        mat,
        14,
        Some(m),
    );
    for s in [-1.0f32, 1.0] {
        flange(
            b,
            add(p, mul(d, s * r * 2.1)),
            d,
            r,
            mat,
            (0.01f32).max(r * 0.18),
            14,
            6,
        );
    }
    b.cyl(
        p,
        add(p, mul(u, r * 3.0)),
        r * 0.85,
        mat,
        10,
        None,
        true,
        None,
        true,
    );
    b.cyl(
        add(p, mul(u, r * 3.0)),
        add(p, mul(u, r * 5.2)),
        r * 0.22,
        GALV,
        6,
        None,
        true,
        None,
        true,
    );
    let w_center = add(p, mul(u, r * 4.8));
    let w = facing(w_center, u);
    torus(
        b,
        [0.0, 0.0, 0.0],
        r * 1.75,
        r * 0.17,
        wheel,
        18,
        5,
        Some(w),
    );
    for k in 0..3 {
        let rk = rmat(k as f32 * 60.0, 2);
        let e = w.mul(rk).point([r * 1.75, 0.0, 0.0]);
        let g = w.mul(rk).point([-r * 1.75, 0.0, 0.0]);
        b.cyl(g, e, r * 0.13, wheel, 5, None, false, None, true);
    }
}

/// `_pipe(mb, pts, r, mat, seg=12, joint=2.6, bend=None, insul=False)`.
pub fn pipe(
    b: &mut Builder,
    pts: &[V3],
    r: f32,
    mat: &str,
    seg: usize,
    joint: f32,
    bend: Option<f32>,
    insul: bool,
) {
    if pts.len() < 2 {
        return;
    }
    b.tube(pts, r, mat, seg, bend, true, None);
    let bb = bend.unwrap_or(2.5 * r);
    let mut ks: Vec<(V3, V3)> = Vec::new();
    for w in pts.windows(2) {
        let (a, c) = (w[0], w[1]);
        let l = len(sub(c, a));
        if l < 0.25 {
            continue;
        }
        let d = mul(sub(c, a), 1.0 / l);
        let n = if insul {
            (l / 1.0) as i32
        } else {
            (l / joint) as i32
        };
        let mut ts: Vec<f32> = if l > 2.6 * bb {
            vec![bb * 1.05, l - bb * 1.05]
        } else {
            vec![l / 2.0]
        };
        for k in 0..n.max(0) {
            ts.push(l * (k + 1) as f32 / (n + 1) as f32);
        }
        for t in ts {
            ks.push((add(a, mul(d, t)), d));
        }
    }
    for (p, d) in ks {
        let w = if insul { 0.025 } else { r * 0.55 };
        let rr = if insul { r * 1.04 } else { r * 1.2 + 0.003 };
        let mm = if insul { "metal_alu" } else { mat };
        b.cyl(
            sub(p, mul(d, w)),
            add(p, mul(d, w)),
            rr,
            mm,
            seg,
            None,
            true,
            None,
            true,
        );
    }
}

// =====================================================================================
// escada, guarda-corpo, contraventamento, sapatas, berço
// =====================================================================================

/// `_ladder(mb, p0, p1, out, mat=GALV, w=.46, cage=False, cage_z=2.2, standoff=.2, ext=0., brackets=True)`.
#[derive(Clone, Debug)]
pub struct LadderOpt {
    pub mat: String,
    pub w: f32,
    pub cage: bool,
    pub cage_z: f32,
    pub standoff: f32,
    pub ext: f32,
    pub brackets: bool,
}
impl LadderOpt {
    pub fn new(mat: &str) -> Self {
        LadderOpt {
            mat: mat.to_string(),
            w: 0.46,
            cage: false,
            cage_z: 2.2,
            standoff: 0.2,
            ext: 0.0,
            brackets: true,
        }
    }
}

pub fn ladder_fixed(b: &mut Builder, p0: V3, p1: V3, out: V3, opt: &LadderOpt) {
    let o = unit(out);
    let d = unit(sub(p1, p0));
    let l = len(sub(p1, p0));
    let s = unit(cross(d, o));
    for k in [-1.0f32, 1.0] {
        let a = add(p0, mul(s, k * opt.w / 2.0));
        b.beam(
            a,
            add(a, mul(d, l + opt.ext)),
            0.012,
            0.055,
            &opt.mat,
            o,
            0.0,
            Some(0.5),
        );
        if opt.ext != 0.0 {
            let e = add(a, mul(d, l + opt.ext));
            b.tube(
                &[
                    e,
                    add(e, mul(d, 0.12)),
                    add(add(e, neg(mul(o, 0.45))), mul(d, 0.12)),
                    sub(sub(e, mul(o, 0.45)), mul(d, opt.ext)),
                ],
                0.017,
                &opt.mat,
                6,
                Some(0.12),
                true,
                None,
            );
        }
    }
    let n = (l / 0.3) as i32;
    let mut rung_mb = Builder::new("rung");
    rung_mb.cyl(
        [0.0, 0.0, -opt.w / 2.0],
        [0.0, 0.0, opt.w / 2.0],
        0.012,
        &opt.mat,
        6,
        None,
        false,
        None,
        true,
    );
    let (m, _) = frame(neg(s), s, [0.0, 0.0, 1.0]);
    let mut ms: Vec<Mat4> = Vec::new();
    for k in 0..=(n.max(0) as usize) {
        let mut q = m;
        let t = 0.15 + k as f32 * (l - 0.2) / (n.max(1) as f32);
        let pos = add(p0, mul(d, t));
        q.0[3] = pos[0];
        q.0[7] = pos[1];
        q.0[11] = pos[2];
        ms.push(q);
    }
    copies(b, &rung_mb, &ms);
    if opt.brackets {
        for t in arange_f32(0.4, l, 1.8) {
            for k in [-1.0f32, 1.0] {
                let a = add(add(p0, mul(d, t)), mul(s, k * opt.w / 2.0));
                b.beam(
                    a,
                    sub(a, mul(o, opt.standoff)),
                    0.04,
                    0.012,
                    &opt.mat,
                    d,
                    0.0,
                    None,
                );
            }
        }
    }
    if opt.cage && l > opt.cage_z + 0.6 {
        let zs = arange_f32(opt.cage_z, l + opt.ext + 0.05, 0.75);
        let r0 = 0.37f32;
        let an = linspace_f32(-118.0, 118.0, 13)
            .into_iter()
            .map(|a| a.to_radians())
            .collect::<Vec<f32>>();
        let arc = |t: f32, rr: f32| -> Vec<V3> {
            an.iter()
                .map(|&a| {
                    add(
                        add(add(p0, mul(d, t)), mul(o, 0.36 + rr * a.cos())),
                        mul(s, rr * a.sin()),
                    )
                })
                .collect()
        };
        for &t in &zs {
            let mut p: Vec<V3> = Vec::new();
            p.push(sub(add(p0, mul(d, t)), mul(s, opt.w / 2.0)));
            p.extend(arc(t, r0));
            p.push(add(add(p0, mul(d, t)), mul(s, opt.w / 2.0)));
            for w in p.windows(2) {
                let q0 = w[0];
                let q1 = w[1];
                let dq = sub(q1, q0);
                let lq = len(dq).max(1e-9);
                let up = if (dot(dq, o) / lq).abs() < 0.9 { o } else { s };
                b.beam(q0, q1, 0.045, 0.007, &opt.mat, up, 0.0, None);
            }
        }
        if !zs.is_empty() {
            for &i in &[0usize, 2, 4, 6, 8, 10, 12] {
                let a = an[i.min(an.len() - 1)];
                let p = add(
                    add(
                        add(p0, mul(o, 0.36 + (r0 - 0.006) * a.cos())),
                        mul(s, (r0 - 0.006) * a.sin()),
                    ),
                    [0.0, 0.0, 0.0],
                );
                let up = add(mul(o, a.cos()), mul(s, a.sin()));
                b.beam(
                    add(p, mul(d, zs[0])),
                    add(p, mul(d, *zs.last().unwrap())),
                    0.038,
                    0.007,
                    &opt.mat,
                    up,
                    0.0,
                    None,
                );
            }
        }
    }
}

/// `_rail(mb, pts, h=1.05, mat=GALV, r=.024, dp=1.5, mid=1, toe=False, closed=False, bars=0., foot=True)`.
#[derive(Clone, Debug)]
pub struct RailOpt {
    pub h: f32,
    pub mat: String,
    pub r: f32,
    pub dp: f32,
    pub mid: usize,
    pub toe: bool,
    pub closed: bool,
    pub bars: f32,
    pub foot: bool,
}
impl RailOpt {
    pub fn new(mat: &str) -> Self {
        RailOpt {
            h: 1.05,
            mat: mat.to_string(),
            r: 0.024,
            dp: 1.5,
            mid: 1,
            toe: false,
            closed: false,
            bars: 0.0,
            foot: true,
        }
    }
}

pub fn rail(b: &mut Builder, pts: &[V3], o: &RailOpt) {
    if pts.len() < 2 {
        return;
    }
    let up = [0.0, 0.0, 1.0];
    let mut q: Vec<V3> = pts.to_vec();
    if o.closed {
        q.push(pts[0]);
    }
    for k in 0..=o.mid {
        let z = o.h * (1.0 - k as f32 / (o.mid + 1) as f32);
        let mut lp: Vec<V3> = q.iter().map(|&p| add(p, mul(up, z))).collect();
        if o.closed && lp.len() >= 2 {
            let sm = add(mul(add(lp[0], lp[1]), 0.5), mul(up, z));
            let mut closed_lp = vec![sm];
            for &p in &lp[1..] {
                closed_lp.push(p);
            }
            closed_lp.push(sm);
            lp = closed_lp;
        }
        let rr = o.r * if k == 0 { 1.0 } else { 0.85 };
        let bend = if k == 0 { 0.09 } else { 0.04 };
        b.tube(&lp, rr, &o.mat, 8, Some(bend), !o.closed, None);
    }
    for w in q.windows(2) {
        let (a, bb) = (w[0], w[1]);
        let l = len(sub(bb, a));
        if l < 0.05 {
            continue;
        }
        let d = mul(sub(bb, a), 1.0 / l);
        let n = ((l / o.dp).round() as i32).max(1) as usize;
        let count = if o.closed { n } else { n + 1 };
        for k in 0..count {
            let base = if k > 0 && k < n {
                0.0
            } else if k == 0 {
                0.06
            } else {
                -0.06
            };
            let p = add(add(a, mul(d, l * k as f32 / n as f32)), mul(d, base));
            b.cyl(
                p,
                add(p, mul(up, o.h - o.r * 0.5)),
                o.r * 0.95,
                &o.mat,
                8,
                None,
                false,
                None,
                true,
            );
            if o.foot {
                b.cbox(
                    add(p, mul(up, 0.006)),
                    [0.12, 0.12, 0.012],
                    &o.mat,
                    0.0,
                    d[1].atan2(d[0]).to_degrees(),
                    None,
                    "",
                );
                lathe(
                    b,
                    &[(o.r * 1.6, 0.01), (o.r * 1.6, 0.05), (o.r, 0.06)],
                    &o.mat,
                    8,
                    Some(tv(p)),
                );
            }
        }
        if o.bars > 0.0 {
            let m = (l / o.bars) as i32;
            if m > 0 {
                let mut sub = Builder::new("bar");
                sub.boxm(
                    [-0.009, -0.009, 0.07],
                    [0.009, 0.009, o.h - o.r],
                    &o.mat,
                    0.0,
                    None,
                    None,
                    "",
                );
                let ms: Vec<Mat4> = (0..m)
                    .map(|k| tv(add(a, mul(d, l * (k as f32 + 0.5) / m as f32))))
                    .collect();
                copies(b, &sub, &ms);
            }
            b.beam(
                add(a, mul(up, 0.08)),
                add(bb, mul(up, 0.08)),
                0.03,
                0.02,
                &o.mat,
                up,
                0.0,
                None,
            );
        }
        if o.toe {
            b.beam(
                add(a, mul(up, 0.07)),
                add(bb, mul(up, 0.07)),
                0.006,
                0.12,
                &o.mat,
                up,
                0.0,
                None,
            );
        }
    }
}

/// `_xbrace(mb, a, b, c, d, w, mat, rod=False, gusset=True, n=None)`.
pub fn xbrace(
    b: &mut Builder,
    a: V3,
    bb: V3,
    c: V3,
    d: V3,
    w: f32,
    mat: &str,
    rod: bool,
    gusset: bool,
    n_in: Option<V3>,
) {
    let n = match n_in {
        Some(v) => unit(v),
        None => unit(cross(sub(bb, a), sub(d, a))),
    };
    for (i, (p, q)) in [(a, c), (bb, d)].iter().enumerate() {
        let o = mul(n, (0.5 - i as f32) * w * 0.5);
        if rod {
            b.cyl(
                add(*p, o),
                add(*q, o),
                w / 2.0,
                mat,
                6,
                None,
                false,
                None,
                true,
            );
            let e = unit(sub(*q, *p));
            let t = add(add(*p, mul(e, len(sub(*q, *p)) * 0.3)), o);
            b.cyl(
                sub(t, mul(e, 0.14)),
                add(t, mul(e, 0.14)),
                w * 0.95,
                mat,
                6,
                None,
                true,
                None,
                true,
            );
        } else {
            b.angle(
                add(*p, o),
                add(*q, o),
                w,
                mat,
                (0.008f32).max(w * 0.13),
                n,
                None,
            );
        }
    }
    if gusset {
        let g = (0.16f32).max(w * 2.6);
        let x = unit(sub(bb, a));
        let y = unit(sub(d, a));
        let o = sub(sub(mul(add(a, c), 0.5), mul(x, g * 0.5)), mul(y, g * 0.5));
        let (f, _, _) = face(o, mul(x, g), mul(y, g));
        b.boxm(
            [0.0, 0.0, -0.006],
            [g, g, 0.006],
            mat,
            0.0,
            Some(f),
            None,
            "",
        );
        for (p, sx, sy) in [
            (a, 1.0f32, 1.0f32),
            (bb, -1.0, 1.0),
            (c, -1.0, -1.0),
            (d, 1.0, -1.0),
        ] {
            let p1 = p;
            let p2 = add(p, mul(x, sx * g * 1.3));
            let p3 = add(p2, mul(y, sy * g * 0.35));
            let p4 = add(add(p, mul(x, sx * g * 0.35)), mul(y, sy * g * 1.3));
            let p5 = add(p, mul(y, sy * g * 1.3));
            let base = [p1, p2, p3, p4, p5];
            let mut vv: Vec<V3> = Vec::with_capacity(10);
            let offp = mul(n, 0.008);
            let offm = mul(n, -0.008);
            for q in base {
                vv.push(add(q, offp));
            }
            for q in base {
                vv.push(add(q, offm));
            }
            let mut f: Vec<u32> = vec![0, 1, 2, 3, 4];
            if sx * sy < 0.0 {
                f.reverse();
            }
            let f2: Vec<u32> = f.iter().rev().map(|&i| i + 5).collect();
            b.add(vv.clone(), vec![f.clone()], mat, None, None, false);
            b.add(vv.clone(), vec![f2], mat, None, None, false);
            let mut quads: Vec<Vec<u32>> = Vec::new();
            for k in 0..5 {
                let i = f[k];
                let j = f[(k + 1) % 5];
                quads.push(vec![j, i, i + 5, j + 5]);
            }
            b.add(vv, quads, mat, None, None, false);
        }
    }
}

/// `_foot(mb, p, mat, s=.42, pad=.16, pad_mat='concrete_dirty')`.
pub fn foot_opt(b: &mut Builder, p: V3, mat: &str, s: f32, pad: f32, pad_mat: &str) -> f32 {
    let (x, y, z) = (p[0], p[1], p[2]);
    if pad != 0.0 {
        b.boxm(
            [x - s * 0.7, y - s * 0.7, z - 0.02],
            [x + s * 0.7, y + s * 0.7, z + pad],
            pad_mat,
            0.03,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [x - s / 2.0, y - s / 2.0, z + pad],
        [x + s / 2.0, y + s / 2.0, z + pad + 0.025],
        mat,
        0.004,
        None,
        None,
        "",
    );
    let q = s * 0.36;
    let mut pts = Vec::with_capacity(4);
    for a in [-1.0f32, 1.0] {
        for bb in [-1.0f32, 1.0] {
            pts.push([x + a * q, y + bb * q, z + pad + 0.025]);
        }
    }
    bolts_opt(b, &pts, [0.0, 0.0, 1.0], 0.022, mat, Some(0.05));
    pad + 0.025
}

/// Conveniência `foot(...)`.
pub fn foot(b: &mut Builder, p: V3, mat: &str, s: f32, pad: f32) -> f32 {
    foot_opt(b, p, mat, s, pad, "concrete_dirty")
}

/// `_stand(mb, half, leg, mat, beam=.24, col=.2, joists=6, style='x', timber=False)`.
#[derive(Clone, Debug)]
pub struct StandOpt {
    pub beam: f32,
    pub col: f32,
    pub joists: usize,
    pub style: String,
    pub timber: bool,
}
impl Default for StandOpt {
    fn default() -> Self {
        StandOpt {
            beam: 0.24,
            col: 0.2,
            joists: 6,
            style: "x".to_string(),
            timber: false,
        }
    }
}

pub fn stand(b: &mut Builder, half: f32, leg: f32, mat: &str, o: &StandOpt) -> f32 {
    let cs = [(-half, -half), (half, -half), (half, half), (-half, half)];
    let zt = leg - if o.joists != 0 { 0.14 } else { 0.0 };
    for &(x, y) in &cs {
        let z0 = foot(b, [x, y, 0.0], mat, 0.42, 0.16);
        b.ibeam(
            [x, y, z0],
            [x, y, zt - o.beam],
            o.col,
            o.col,
            mat,
            0.018,
            [0.0, 1.0, 0.0],
            None,
        );
        b.boxm(
            [x - o.col * 0.7, y - o.col * 0.7, zt - o.beam - 0.02],
            [x + o.col * 0.7, y + o.col * 0.7, zt - o.beam],
            mat,
            0.0,
            None,
            None,
            "",
        );
    }
    let e = half + o.beam * 0.7;
    for s in [-1.0f32, 1.0] {
        b.ibeam(
            [-e, s * half, zt - o.beam / 2.0],
            [e, s * half, zt - o.beam / 2.0],
            o.beam * 0.7,
            o.beam,
            mat,
            0.02,
            [0.0, 0.0, 1.0],
            None,
        );
        b.ibeam(
            [s * half, -half + 0.08, zt - o.beam / 2.0 - 0.004],
            [s * half, half - 0.08, zt - o.beam / 2.0 - 0.004],
            o.beam * 0.7,
            o.beam,
            mat,
            0.02,
            [0.0, 0.0, 1.0],
            None,
        );
        for t in linspace_f32(-0.8, 0.8, 5) {
            b.boxm(
                [
                    t * half - 0.006,
                    s * half - o.beam * 0.33,
                    zt - o.beam + 0.02,
                ],
                [t * half + 0.006, s * half + o.beam * 0.33, zt - 0.02],
                mat,
                0.0,
                None,
                None,
                "",
            );
        }
    }
    for k in 0..o.joists {
        let y = if o.joists > 1 {
            -half * 1.02 + 2.04 * half * k as f32 / (o.joists - 1) as f32
        } else {
            -half * 1.02
        };
        let l = half + 0.16 + b.rng.uniform(-0.04, 0.06);
        if o.timber {
            b.boxm(
                [-l, y - 0.06, zt],
                [l, y + 0.06, zt + 0.14],
                "kit_board",
                0.008,
                None,
                None,
                "",
            );
        } else {
            b.ibeam(
                [-l, y, zt + 0.07],
                [l, y, zt + 0.07],
                0.1,
                0.14,
                mat,
                0.012,
                [0.0, 0.0, 1.0],
                None,
            );
        }
    }
    let zl = 0.42f32;
    let zh = zt - o.beam - 0.05;
    for i in 0..4 {
        let a2 = cs[i];
        let b2 = cs[(i + 1) % 4];
        let a = [a2.0, a2.1, 0.0];
        let bb = [b2.0, b2.1, 0.0];
        let mid = [(a2.0 + b2.0) * 0.5, (a2.1 + b2.1) * 0.5, 0.0];
        let n2 = unit(mid);
        let n = [n2[0], n2[1], 0.0];
        let a3 = add([a[0], a[1], zl], mul(n, o.col * 0.55));
        let b3 = add([bb[0], bb[1], zl], mul(n, o.col * 0.55));
        let up = [0.0, 0.0, zh - zl];
        if zh - zl < 0.5 {
            continue;
        }
        if o.style == "v" {
            let m = add(mul(add(a3, b3), 0.5), up);
            for p in [a3, b3] {
                b.ibeam(p, m, 0.11, 0.11, mat, 0.012, n, None);
            }
            let p0 = sub(sub(m, [0.0, 0.0, 0.14]), mul(n, 0.01));
            let p1 = sub(add(m, [0.0, 0.0, 0.12]), mul(n, 0.01));
            b.beam(p0, p1, 0.5, 0.02, mat, n, 0.0, None);
        } else {
            xbrace(
                b,
                a3,
                b3,
                add(b3, up),
                add(a3, up),
                0.075,
                mat,
                false,
                true,
                Some(n),
            );
        }
        b.angle(
            sub(a3, [0.0, 0.0, 0.02]),
            sub(b3, [0.0, 0.0, 0.02]),
            0.08,
            mat,
            0.01,
            n,
            None,
        );
    }
    for s in [-1.0f32, 1.0] {
        b.angle(
            [-half, -half * s, zt - o.beam * 0.9],
            [half, half * s, zt - o.beam * 0.9],
            0.07,
            mat,
            0.01,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    zt + if o.joists != 0 { 0.14 } else { 0.0 }
}

// =====================================================================================
// telhado cônico / escotilha / tubos do tanque
// =====================================================================================

/// `on(a, t, off=0)` de `_cone_roof` (fechamento capturando R0, n, z, rise).
#[derive(Clone, Copy, Debug)]
pub struct ConeOn {
    pub r0: f32,
    pub rise: f32,
    pub z: f32,
    pub n0: f32,
    pub n1: f32,
}
impl ConeOn {
    pub fn on_off(&self, a: f32, t: f32, off: f32) -> V3 {
        let r = self.r0 * (1.0 - t) + self.n0 * off;
        let z = self.z + self.rise * t + self.n1 * off;
        p_at(a, r, z)
    }
    pub fn on(&self, a: f32, t: f32) -> V3 {
        self.on_off(a, t, 0.0)
    }
}

/// `_cone_roof(...)`: devolve a função `on` do cone.
pub fn cone_roof(
    b: &mut Builder,
    r: f32,
    z: f32,
    rise: f32,
    mat: &str,
    rr: &mut Rng,
    style: &str,
    over: f32,
    batten: Option<&str>,
    seams: usize,
    cap: Option<f32>,
) -> ConeOn {
    let r0 = r + over;
    let nl = (rise * rise + r0 * r0).sqrt().max(1e-9);
    let n0 = rise / nl;
    let n1 = r0 / nl;
    let cone = ConeOn {
        r0,
        rise,
        z,
        n0,
        n1,
    };
    let sl = (r0 * r0 + rise * rise).sqrt();
    lathe(
        b,
        &[
            (r - 0.02, z - 0.05),
            (r0 - 0.02, z - 0.05),
            (r0, z - 0.05),
            (r0, z + 0.012),
        ],
        mat,
        64,
        None,
    );
    if style == "shingle" {
        let nc = ((sl / 0.17) as i32).max(6) as usize;
        for k in 0..nc {
            let t0 = k as f32 / nc as f32;
            let t1 = ((k as f32 + 1.25) / nc as f32).min(1.0);
            let q = ((2.0 * std::f32::consts::PI * r0 * (1.0 - t0) / 0.17) as i32).max(8) as usize;
            let off = rr.random() * 10.0;
            let t0f = t0;
            let _ = t0f;
            for (lift0, lift1, a, bb) in [(0.022f32, 0.004f32, t0, t1)] {
                let e: Vec<f32> = (0..=q)
                    .map(|i| (off + i as f32 * 360.0 / q as f32).to_radians())
                    .collect();
                let j0: Vec<f32> = (0..q).map(|_| rr.uniform(-0.006, 0.012)).collect();
                let ra = r0 * (1.0 - a) + n0 * lift0;
                let rb = r0 * (1.0 - bb) + n0 * lift1;
                let za = z + rise * a + n1 * lift0;
                let zb = z + rise * bb + n1 * lift1;
                let g = 0.006 / (r0 * (1.0 - a)).max(0.1);
                let mut verts: Vec<V3> = Vec::with_capacity(6 * q);
                for i in 0..q {
                    let ea = e[i] + g;
                    let eb = e[i + 1] - g;
                    let a_pt = [ea.cos() * ra, ea.sin() * ra, za - j0[i] * 0.6];
                    let b_pt = [eb.cos() * ra, eb.sin() * ra, za - j0[i] * 0.6];
                    let c_pt = [eb.cos() * rb, eb.sin() * rb, zb];
                    let d_pt = [ea.cos() * rb, ea.sin() * rb, zb];
                    let dn = [0.0, 0.0, -0.022];
                    verts.push(a_pt);
                    verts.push(b_pt);
                    verts.push(c_pt);
                    verts.push(d_pt);
                    verts.push(add(a_pt, dn));
                    verts.push(add(b_pt, dn));
                }
                let mut faces: Vec<Vec<u32>> = Vec::new();
                let rnds_vec: Vec<f32> = (0..q).map(|_| rr.random()).collect();
                let mut rnds: Vec<f32> = Vec::with_capacity(2 * q);
                for i in 0..q {
                    let i0 = (i * 6) as u32;
                    faces.push(vec![i0, i0 + 1, i0 + 2, i0 + 3]);
                    rnds.push(rnds_vec[i]);
                }
                for i in 0..q {
                    let i0 = (i * 6) as u32;
                    faces.push(vec![i0 + 4, i0 + 5, i0 + 1, i0]);
                    rnds.push(rnds_vec[i]);
                }
                add_face_rnds(b, verts, faces, mat, &rnds, false);
            }
        }
        lathe(
            b,
            &[(r0 * 0.985, z), (0.0, z + rise - 0.02)],
            "metal_black",
            48,
            None,
        );
    } else {
        let w = 360.0 / seams.max(1) as f32;
        for k in 0..seams {
            let q = rr.uniform(0.0, 0.006);
            lathe_arc(
                b,
                &[
                    (r0 + 0.015, z - 0.02 + q),
                    (r0 + 0.015, z + 0.01 + q),
                    (r0 * 0.5, z + rise * 0.5 + 0.012 + q),
                    (0.0, z + rise + 0.012 + q),
                ],
                mat,
                4,
                None,
                k as f32 * w + 0.25,
                (k + 1) as f32 * w - 0.25,
            );
            if style == "metal" {
                b.beam(
                    cone.on_off(k as f32 * w, -0.004, 0.02),
                    cone.on_off(k as f32 * w, 0.97, 0.02),
                    0.018,
                    0.045,
                    mat,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            } else {
                b.beam(
                    cone.on_off(k as f32 * w, 0.0, 0.022),
                    cone.on_off(k as f32 * w, 0.95, 0.022),
                    0.07,
                    0.022,
                    batten.unwrap_or(mat),
                    [0.0, 0.0, 1.0],
                    0.004,
                    None,
                );
            }
        }
        if style == "metal" {
            torus(
                b,
                [0.0, 0.0, z - 0.005],
                r0 + 0.015,
                0.022,
                mat,
                64,
                6,
                None,
            );
        } else {
            for _ in 0..3 {
                let a = rr.uniform(0.0, 360.0);
                let t = rr.uniform(0.15, 0.55);
                let o = cone.on_off(a, t, 0.016);
                let u = mul(unit(p_at(a + 90.0, 1.0, 0.0)), 1.0);
                let vv = unit(sub(cone.on(a, t + 0.1), cone.on(a, t)));
                let (f, _, _) = face(o, u, vv);
                let mti = if rr.choice(2) == 0 {
                    "metal_galv_dirty"
                } else {
                    mat
                };
                b.boxm(
                    [-0.25, 0.0, 0.0],
                    [0.25, 0.5, 0.014],
                    mti,
                    0.0,
                    Some(f),
                    None,
                    "",
                );
            }
        }
    }
    let zt = z + rise;
    let c = cap.unwrap_or((r0 * 0.11).min(0.27));
    lathe(
        b,
        &[
            (c * 1.5, zt - rise * 0.17),
            (c * 1.5, zt - rise * 0.04),
            (c * 1.1, zt),
        ],
        GALV,
        20,
        None,
    );
    for k in 0..4 {
        b.cyl(
            p_at(k as f32 * 90.0 + 45.0, c * 0.9, zt - 0.02),
            p_at(k as f32 * 90.0 + 45.0, c * 0.9, zt + 0.16),
            0.014,
            GALV,
            6,
            None,
            true,
            None,
            true,
        );
    }
    lathe(
        b,
        &[
            (c * 0.1, zt + 0.13),
            (c * 1.75, zt + 0.13),
            (c * 1.8, zt + 0.15),
            (c * 0.3, zt + 0.15 + c * 0.8),
            (0.0, zt + 0.15 + c * 0.85),
        ],
        GALV,
        20,
        None,
    );
    b.cyl(
        [0.0, 0.0, zt + 0.12 + c * 0.8],
        [0.0, 0.0, zt + 0.42 + c * 0.8],
        0.016,
        GALV,
        6,
        None,
        true,
        None,
        true,
    );
    blob(
        b,
        [0.0, 0.0, zt + 0.45 + c * 0.8],
        [0.045, 0.045, 0.045],
        GALV,
        rr,
        8,
        0.0,
        None,
        None,
    );
    cone
}

/// `_roof_hatch(mb, on, a, mat, lid)`.
pub fn roof_hatch(b: &mut Builder, on: &ConeOn, a: f32, mat: &str, lid: &str) {
    let p = on.on(a, 0.12);
    let q = on.on(a, 0.42);
    let y = unit(sub(q, p));
    let x = unit(p_at(a + 90.0, 1.0, 0.0));
    let (f, _, _) = face(sub(on.on(a, 0.14), mul(x, 0.36)), x, y);
    b.boxm(
        [0.0, 0.0, -0.04],
        [0.72, 0.72, 0.16],
        mat,
        0.01,
        Some(f),
        None,
        "",
    );
    b.boxm(
        [-0.05, -0.05, 0.16],
        [0.77, 0.77, 0.2],
        lid,
        0.01,
        Some(f),
        None,
        "",
    );
    b.boxm(
        [0.3, 0.68, 0.2],
        [0.42, 0.8, 0.225],
        "metal_dark",
        0.0,
        Some(f),
        None,
        "",
    );
    handle(
        b,
        f.mul(tmat(0.0, 0.0, 0.2)),
        0.36,
        0.12,
        0.2,
        "metal_dark",
        false,
    );
    for k in [-1.0f32, 1.0] {
        b.cyl(
            add(on.on_off(a, -0.02, 0.09), mul(x, k * 0.21)),
            add(on.on_off(a, 0.16, 0.09), mul(x, k * 0.21)),
            0.016,
            GALV,
            6,
            None,
            true,
            None,
            true,
        );
        b.cyl(
            add(on.on_off(a, 0.42, 0.05), mul(x, k * 0.21)),
            add(on.on_off(a, 0.85, 0.05), mul(x, k * 0.21)),
            0.014,
            GALV,
            6,
            None,
            true,
            None,
            true,
        );
    }
    for t in arange_f32(0.46, 0.85, 0.07) {
        b.cyl(
            sub(on.on_off(a, t, 0.05), mul(x, 0.21)),
            add(on.on_off(a, t, 0.05), mul(x, 0.21)),
            0.011,
            GALV,
            5,
            None,
            true,
            None,
            true,
        );
    }
}

/// `_tank_pipes(mb, r, zb, h, la, rr, mat=GALV, riser_r=.17)`.
pub fn tank_pipes(
    b: &mut Builder,
    r: f32,
    zb: f32,
    h: f32,
    la: f32,
    rr: &mut Rng,
    mat: &str,
    riser_r: f32,
) {
    let _ = rr;
    pipe(
        b,
        &[[0.0, 0.0, 0.0], [0.0, 0.0, zb + 0.05]],
        riser_r,
        "kit_insul",
        18,
        2.6,
        None,
        true,
    );
    flange(
        b,
        [0.0, 0.0, 0.28],
        [0.0, 0.0, 1.0],
        riser_r * 0.8,
        "metal_dark",
        0.03,
        18,
        8,
    );
    let y = if la.to_radians().sin() > 0.0 {
        -0.35
    } else {
        0.35
    };
    pipe(
        b,
        &[
            [0.0, 0.0, 0.55],
            [0.7, 0.0, 0.55],
            [0.7, y * 2.2, 0.55],
            [0.7, y * 2.2, 0.0],
        ],
        0.05,
        "metal_dark",
        10,
        2.6,
        None,
        false,
    );
    valve(
        b,
        [0.7, y * 1.1, 0.55],
        [0.0, 1.0, 0.0],
        0.05,
        "metal_dark",
        "paint_red",
        [0.0, 0.0, 1.0],
    );
    let a = la + 38.0;
    let rp = r + 0.12;
    let p = [
        p_at(a, r - 0.05, zb + h * 0.9),
        p_at(a, rp, zb + h * 0.9),
        p_at(a, rp, 0.32),
        p_at(a, rp + 0.35, 0.16),
    ];
    pipe(b, &p, 0.055, mat, 10, 2.6, None, false);
    let a2 = la + 16.0;
    let p2 = [
        p_at(a2, r - 0.02, zb + h * 0.96),
        p_at(a2, rp, zb + h * 0.96),
        p_at(a2, rp, zb - 0.2),
        p_at(a2, r * 0.5, zb - 0.45),
        p_at(a2, r * 0.5, 0.0),
    ];
    pipe(b, &p2, 0.035, "metal_dark", 8, 2.6, None, false);
    for (bb, rr_) in [(a, 0.055f32), (a2, 0.035f32)] {
        for z in arange_f32(zb + 0.4, zb + h * 0.88, 1.1) {
            torus(b, p_at(bb, rp, z), rr_ + 0.012, 0.01, mat, 10, 4, None);
            b.beam(
                p_at(bb, r - 0.01, z),
                p_at(bb, rp - rr_, z),
                0.04,
                0.012,
                mat,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
    let a3 = la - 22.0;
    b.tube(
        &[
            p_at(a3, r * 0.8, zb + h + 0.1),
            p_at(a3, r + 0.06, zb + h - 0.02),
            p_at(a3, r + 0.06, zb + 0.3),
            p_at(a3, r + 0.06, 0.9),
        ],
        0.016,
        "metal_dark",
        6,
        Some(0.08),
        true,
        None,
    );
    let f = facing(p_at(a3, r + 0.05, 1.2), p_at(a3, 1.0, 0.0));
    b.boxm(
        [-0.14, -0.18, 0.0],
        [0.14, 0.18, 0.12],
        "metal_grey",
        0.01,
        Some(f),
        None,
        "",
    );
}

// =====================================================================================
// ventiladores (rotor, guarda, shroud, conjunto)
// =====================================================================================

/// Parte girante extra produzida por um kind (equivalente ao `Part(mesh, m, spin)` do Python).
pub struct RotorPart {
    pub builder: Builder,
    pub matrix: Mat4,
    pub spin: Option<(f32, usize)>,
}

/// `_rotor(r, blades, mat, hand, pitch=(38,20), chord=.29)`: pás torcidas e com camber.
pub fn rotor_builder(
    r: f32,
    blades: usize,
    mat: &str,
    hand: f32,
    pitch: (f32, f32),
    chord: f32,
) -> Builder {
    let key = format!(
        "('rotor', {:.3}, {}, '{}', {}, ({}, {}), {})",
        r, blades, mat, hand, pitch.0, pitch.1, chord
    );
    let mut mb = Builder::new(&key);
    let mut b = Builder::new("blade");
    let ns = 7usize;
    let nc = 5usize;
    let sv = linspace_f32(0.2, 0.965, ns);
    let uv = linspace_f32(-0.5, 0.5, nc);
    let th = r * 0.012;
    let surf = |sgn: f32| -> Vec<V3> {
        let mut out = Vec::with_capacity(ns * nc);
        for i in 0..ns {
            let s = sv[i];
            let q = (s - 0.2) / 0.765;
            let c = chord * r * (0.62 + 0.5 * q - 0.22 * q * q * q);
            let p = (pitch.0 + (pitch.1 - pitch.0) * q).to_radians();
            for j in 0..nc {
                let u = uv[j];
                let cam = 0.11 * c * (1.0 - 4.0 * u * u)
                    + sgn * th * (1.0 - 0.8 * (2.0 * u.abs()).powi(2));
                let y = u * c * p.cos() - cam * p.sin();
                let z = u * c * p.sin() + cam * p.cos();
                let x = s * r - 0.05 * r * (u * u) * 4.0 * if q > 0.9 { 1.0 } else { 0.0 };
                out.push([x, hand * y, z]);
            }
        }
        out
    };
    let top = surf(1.0);
    let bot = surf(-1.0);
    let mut fq: Vec<Vec<u32>> = Vec::new();
    for i in 0..(ns - 1) {
        for j in 0..(nc - 1) {
            let k = (i * nc + j) as u32;
            let face = vec![k, k + nc as u32, k + nc as u32 + 1, k + 1];
            if hand > 0.0 {
                fq.push(face);
            } else {
                let mut f2 = face;
                f2.reverse();
                fq.push(f2);
            }
        }
    }
    // rnd=0 explícito nos adds das pás (como no Python)
    b.add(top.clone(), fq.clone(), mat, None, Some(0.0), true);
    let mut fqb: Vec<Vec<u32>> = fq;
    for f in &mut fqb {
        f.reverse();
    }
    b.add(bot.clone(), fqb, mat, None, Some(0.0), true);
    let n = ns * nc;
    let mut vv: Vec<V3> = Vec::with_capacity(2 * n);
    vv.extend_from_slice(&top);
    vv.extend_from_slice(&bot);
    let mut edge: Vec<u32> = Vec::new();
    for i in (0..n).step_by(nc) {
        edge.push(i as u32);
    }
    for i in (n - nc + 1)..n {
        edge.push(i as u32);
    }
    if n >= nc + 1 {
        let mut i = n - nc - 1;
        loop {
            edge.push(i as u32);
            if i < nc {
                break;
            }
            i -= nc;
        }
    }
    for i in (1..=(nc - 2)).rev() {
        edge.push(i as u32);
    }
    let mut fe: Vec<Vec<u32>> = Vec::new();
    for k in 0..edge.len() {
        let e1 = edge[k];
        let e2 = edge[(k + 1) % edge.len()];
        let face = vec![e1, e2, (e2 as usize + n) as u32, (e1 as usize + n) as u32];
        if hand > 0.0 {
            let mut f2 = face;
            f2.reverse();
            fe.push(f2);
        } else {
            fe.push(face);
        }
    }
    b.add(vv, fe, mat, None, Some(0.0), false);
    b.cyl(
        [r * 0.1, 0.0, 0.0],
        [r * 0.27, 0.0, 0.0],
        r * 0.032,
        "metal_dark",
        8,
        None,
        true,
        None,
        true,
    );
    let mbox = rmat(-hand * pitch.0, 0);
    b.boxm(
        [r * 0.2, -r * 0.05, -r * 0.02],
        [r * 0.3, r * 0.05, r * 0.02],
        mat,
        0.0,
        Some(mbox),
        None,
        "",
    );
    let mut ms: Vec<Mat4> = Vec::with_capacity(blades);
    for k in 0..blades {
        ms.push(rmat(k as f32 * 360.0 / blades as f32, 2));
    }
    copies(&mut mb, &b, &ms);
    let hh = r * 0.15;
    lathe(
        &mut mb,
        &[
            (0.0, -hh * 0.5),
            (hh, -hh * 0.5),
            (hh, hh * 0.35),
            (hh * 0.82, hh * 0.62),
            (hh * 0.4, hh * 0.82),
            (0.0, hh * 0.88),
        ],
        "metal_grey",
        20,
        None,
    );
    lathe(
        &mut mb,
        &[
            (hh * 1.35, -hh * 0.12),
            (hh * 1.35, hh * 0.12),
            (hh, hh * 0.12),
        ],
        "metal_dark",
        20,
        None,
    );
    let an = (0..8)
        .map(|k| k as f32 * std::f32::consts::PI / 4.0)
        .collect::<Vec<f32>>();
    let pts: Vec<V3> = an
        .iter()
        .map(|&a| [a.cos() * hh * 1.17, a.sin() * hh * 1.17, hh * 0.12])
        .collect();
    bolts(
        &mut mb,
        &pts,
        [0.0, 0.0, 1.0],
        (0.008f32).max(r * 0.011),
        GALV,
    );
    mb
}

/// `_guard(mb, r, z, mat, rings=7, spokes=8, wr=.005)`.
pub fn guard(b: &mut Builder, r: f32, z: f32, mat: &str, rings: usize, spokes: usize, wr: f32) {
    for k in 1..=rings {
        let kk = k as f32 / rings as f32;
        torus(
            b,
            [0.0, 0.0, z + 0.04 * (1.0 - kk * kk)],
            r * kk,
            wr,
            mat,
            32,
            4,
            None,
        );
    }
    for k in 0..(spokes / 2) {
        let a = k as f32 * 360.0 / spokes as f32;
        b.tube(
            &[p_at(a, -r, z), [0.0, 0.0, z + 0.045], p_at(a, r, z)],
            wr * 1.5,
            mat,
            4,
            Some(0.05),
            false,
            None,
        );
    }
}

/// `_shroud(mb, r, sh, mat, guard=False, dark=True, struts=True, seg=None)`.
pub fn shroud(
    b: &mut Builder,
    r: f32,
    sh: f32,
    mat: &str,
    with_guard: bool,
    dark: bool,
    struts: bool,
    seg: Option<usize>,
) {
    let seg = seg.unwrap_or(if r > 0.6 { 48 } else { 28 });
    let t = if r > 0.6 { 0.035 } else { 0.018 };
    let ro = r + t + 0.02;
    lathe(
        b,
        &[
            (ro + 0.07 + t, 0.0),
            (ro + 0.07 + t, 0.02),
            (ro + t, 0.035),
            (ro + t * 0.4, sh * 0.45),
            (ro + t * 0.4, sh - 0.07),
            (ro + t * 1.6, sh - 0.03),
            (ro + t * 1.6, sh),
            (r + 0.012, sh),
            (r + 0.006, sh * 0.5),
            (r + 0.05, 0.0),
            (r + 0.05, -0.02),
        ],
        mat,
        seg,
        None,
    );
    if r > 0.6 {
        let nr = 12usize;
        for k in 0..nr {
            let a = k as f32 * 360.0 / nr as f32;
            let (f, _, _) = face(
                p_at(a, ro + t * 0.4, 0.03),
                p_at(a, 1.0, 0.0),
                [0.0, 0.0, 1.0],
            );
            b.boxm(
                [0.0, 0.0, -0.012],
                [0.05, sh - 0.09, 0.012],
                mat,
                0.0,
                Some(f),
                None,
                "",
            );
            if k % 3 == 0 {
                let pts: Vec<V3> = linspace_f32(0.1, sh - 0.14, 4)
                    .into_iter()
                    .map(|z| add(p_at(a, ro + 0.04, z), p_at(a + 90.0, 0.014, 0.0)))
                    .collect();
                bolts(b, &pts, p_at(a + 90.0, 1.0, 0.0), 0.011, "metal_dark");
            }
        }
        let pts: Vec<V3> = (0..24)
            .map(|k| p_at(k as f32 * 15.0 + 7.0, ro + 0.05 + t, 0.02))
            .collect();
        bolts(b, &pts, [0.0, 0.0, 1.0], 0.012, "metal_dark");
    }
    if dark {
        lathe(b, &[(r + 0.05, 0.012), (0.0, 0.012)], DARK, seg, None);
    }
    if struts {
        let zm = sh * 0.22;
        let cnt = if r > 0.6 { 4 } else { 2 };
        for k in 0..cnt {
            let a = k as f32 * if r > 0.6 { 90.0 } else { 180.0 } + 20.0;
            b.cyl(
                p_at(a, r * 0.12, zm),
                p_at(a, r + 0.01, zm),
                r * 0.028 + 0.008,
                "metal_dark",
                8,
                None,
                true,
                None,
                true,
            );
        }
        b.cyl(
            [0.0, 0.0, 0.02],
            [0.0, 0.0, zm + r * 0.1],
            r * 0.13,
            "metal_dark",
            14,
            None,
            true,
            None,
            true,
        );
        if r > 0.6 {
            b.cyl(
                [0.0, 0.0, zm],
                [r + 0.02, 0.0, zm],
                0.04,
                GALV,
                8,
                None,
                true,
                None,
                true,
            );
        }
    }
    if with_guard {
        guard(
            b,
            r + 0.02,
            sh + 0.012,
            "metal_dark",
            if r > 0.6 { 9 } else { 6 },
            8,
            if r > 0.6 { 0.006 } else { 0.004 },
        );
    }
}

/// `_add_fan(mb, rotors, rr, c, r, sh, blades, rpm=None, guard=False, mat=GALV, blade_mat='metal_alu', struts=True, chord=.29)`.
#[allow(clippy::too_many_arguments)]
pub fn add_fan(
    b: &mut Builder,
    rotors: &mut Vec<RotorPart>,
    rr: &mut Rng,
    c: V3,
    r: f32,
    sh: f32,
    blades: usize,
    rpm: Option<f32>,
    with_guard: bool,
    mat: &str,
    blade_mat: &str,
    struts: bool,
    chord: f32,
) {
    let mut sub = Builder::new(&format!("sh{}{}", r, sh));
    shroud(&mut sub, r, sh, mat, with_guard, true, struts, None);
    let ang = rr.integers(0, 4) as f32 * 90.0 + rr.uniform(-4.0, 4.0);
    let m = tv(c).mul(rmat(ang, 2));
    copies(b, &sub, &[m]);
    let hand = if rr.random() < 0.65 { 1.0 } else { -1.0 };
    let rp = match rpm {
        Some(v) if v != 0.0 => v,
        _ => {
            if r > 0.7 {
                rr.uniform(62.0, 84.0)
            } else {
                rr.uniform(95.0, 120.0)
            }
        }
    };
    let rotor = rotor_builder(r, blades, blade_mat, hand, (38.0, 20.0), chord);
    rotors.push(RotorPart {
        builder: rotor,
        matrix: tmat(c[0], c[1], c[2] + sh * 0.58),
        spin: Some((hand * rp, blades)),
    });
}

/// `_skid(mb, w, d, z, mat='metal_dark', n=3)`.
pub fn skid(b: &mut Builder, w: f32, d: f32, z: f32, mat: &str, n: usize) {
    for x in linspace_f32(-w / 2.0 + 0.12, w / 2.0 - 0.12, n) {
        b.ibeam(
            [x, -d / 2.0 - 0.12, z / 2.0 + 0.03],
            [x, d / 2.0 + 0.12, z / 2.0 + 0.03],
            0.14,
            z - 0.06,
            mat,
            0.014,
            [0.0, 0.0, 1.0],
            None,
        );
        let ny = ((d / 1.6) as i32).max(2) as usize;
        for y in linspace_f32(-d / 2.0 + 0.2, d / 2.0 - 0.2, ny) {
            b.boxm(
                [x - 0.16, y - 0.13, -0.01],
                [x + 0.16, y + 0.13, 0.06],
                "rubber_black",
                0.01,
                None,
                None,
                "",
            );
        }
    }
}

/// `_loop(w, d, z, c=0)`: polilinha retangular arredondada (fechada por repetição do início).
pub fn loop_rect(w: f32, d: f32, z: f32) -> Vec<V3> {
    let (a, b) = (w / 2.0, d / 2.0);
    vec![
        [0.0, -b, z],
        [a, -b, z],
        [a, b, z],
        [-a, b, z],
        [-a, -b, z],
        [0.0, -b, z],
    ]
}

/// `_curb(mb, w, d, h=.3, mat='metal_galv_dirty')`.
pub fn curb(b: &mut Builder, w: f32, d: f32, h: f32, mat: &str) {
    b.boxm(
        [-w / 2.0 - 0.22, -d / 2.0 - 0.22, -0.01],
        [w / 2.0 + 0.22, d / 2.0 + 0.22, 0.03],
        "roof_tar",
        0.012,
        None,
        None,
        "",
    );
    b.boxm(
        [-w / 2.0, -d / 2.0, 0.0],
        [w / 2.0, d / 2.0, h],
        mat,
        0.012,
        None,
        None,
        "",
    );
    b.boxm(
        [-w / 2.0 - 0.035, -d / 2.0 - 0.035, h - 0.06],
        [w / 2.0 + 0.035, d / 2.0 + 0.035, h],
        mat,
        0.01,
        None,
        None,
        "",
    );
}

/// `_glazed(mb, quad, nu, nv, mat_bar, rr, bar=.05)`.
pub fn glazed(
    b: &mut Builder,
    quad: [V3; 4],
    nu: usize,
    nv: usize,
    mat_bar: &str,
    rr: &mut Rng,
    bar: f32,
) {
    let [a, bb, c, d] = quad;
    let n = unit(cross(sub(bb, a), sub(d, a)));
    let p = |u: f32, v: f32| -> V3 {
        let top = lerp3(a, bb, u);
        let bot = lerp3(d, c, u);
        lerp3(top, bot, v)
    };
    for i in 0..nu {
        for j in 0..nv {
            let u0 = i as f32 / nu as f32;
            let u1 = (i + 1) as f32 / nu as f32;
            let v0 = j as f32 / nv as f32;
            let v1 = (j + 1) as f32 / nv as f32;
            let o = mul(n, rr.uniform(0.0, 0.004));
            b.quad(
                add(p(u0, v0), o),
                add(p(u1, v0), o),
                add(p(u1, v1), o),
                add(p(u0, v1), o),
                "glass_skylight",
                None,
                None,
            );
        }
    }
    for i in 0..=nu {
        let a2 = add(p(i as f32 / nu as f32, 0.0), mul(n, 0.012));
        let b2 = add(p(i as f32 / nu as f32, 1.0), mul(n, 0.012));
        if len(sub(b2, a2)) > 0.05 {
            b.beam(a2, b2, bar, 0.035, mat_bar, n, 0.005, None);
        }
    }
    for j in 0..=nv {
        let a2 = add(p(0.0, j as f32 / nv as f32), mul(n, 0.008));
        let b2 = add(p(1.0, j as f32 / nv as f32), mul(n, 0.008));
        if len(sub(b2, a2)) > 0.05 {
            b.beam(a2, b2, bar * 0.8, 0.03, mat_bar, n, 0.0, None);
        }
    }
}

/// `_bucket(mb, M, rr, mat, r=.15, h=.36)`.
pub fn bucket(b: &mut Builder, m: Mat4, mat: &str, r: f32, h: f32) {
    let mut sub = Builder::new("bk");
    lathe(
        &mut sub,
        &[
            (0.0, 0.0),
            (r * 0.86, 0.0),
            (r, h * 0.9),
            (r * 1.07, h * 0.9),
            (r * 1.07, h),
            (r * 0.97, h),
            (r * 0.84, 0.03),
            (0.0, 0.03),
        ],
        mat,
        18,
        None,
    );
    sub.tube(
        &[
            p_at(0.0, r * 1.05, h * 0.9),
            p_at(60.0, r * 1.3, h * 0.55),
            p_at(120.0, r * 1.3, h * 0.55),
            p_at(180.0, r * 1.05, h * 0.9),
        ],
        0.004,
        GALV,
        5,
        Some(0.08),
        true,
        None,
    );
    copies(b, &sub, &[m]);
}

/// `_decal_mesh(name)`: quad 1x1 em UV unitário para manchas/poças.
pub fn decal_mesh(name: &str) -> crate::mesh::Mesh {
    let mut mb = Builder::new(name);
    let uv = vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]];
    mb.add(
        vec![
            [-0.5, -0.5, 0.0],
            [0.5, -0.5, 0.0],
            [0.5, 0.5, 0.0],
            [-0.5, 0.5, 0.0],
        ],
        vec![vec![0, 1, 2, 3]],
        name,
        Some(uv),
        None,
        false,
    );
    mb.mesh(&format!("KR_{name}"))
}
