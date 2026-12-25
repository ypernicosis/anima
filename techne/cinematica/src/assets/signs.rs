//! Port fiel de `source/assets/signs.py` (kit cinematic-city-blender, MIT).
//!
//! Dois letreiros LED (BB1 e BB2), o quiosque da praça e os helpers de placas/letreiros que os
//! módulos `mid` e `triple` reutilizam: letras extrudadas a partir de
//! `textures/signs/letters.json` (com tesselação de contornos com furos), painel emoldurado,
//! passarela de serviço (`catwalk`), vitrine/loja (`storefront`), tela LED curva (`screen`),
//! parede com juntas (`wall`), polilinha/offset/Bézier.

#![allow(clippy::too_many_arguments)]
#![allow(non_snake_case)]

use crate::assets::kit_roof as K;
use crate::assets::kit_roof::{arange_f32, py_round};
use crate::math::*;
use crate::mesh::{collection, Builder, Collection, Part};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

pub const WHT: &str = "metal_white";
pub const GRY: &str = "metal_grey";
pub const DRK: &str = "metal_dark";
pub const GLV: &str = "metal_galv";

// ------------------------------------------------------------------ matrizes de parede
/// local x,y,z -> +X, +Z, -Y (parede voltada para a câmera).
pub const WALL_S: Mat4 = Mat4([
    1.0, 0.0, 0.0, 0.0, //
    0.0, 0.0, -1.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
]);
/// texto corre para -Y, face para -X (lado ensolarado da rua).
pub const WALL_W: Mat4 = Mat4([
    0.0, 0.0, -1.0, 0.0, //
    -1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
]);
pub const WALL_E: Mat4 = Mat4([
    0.0, 0.0, 1.0, 0.0, //
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
]);

// ------------------------------------------------------------------ utilidades 2-D
#[inline]
fn a2(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] + b[0], a[1] + b[1]]
}
#[inline]
fn s2(a: [f32; 2], k: f32) -> [f32; 2] {
    [a[0] * k, a[1] * k]
}
#[inline]
fn sub2(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
#[inline]
fn dot2(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
#[inline]
fn cross2(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}
#[inline]
fn norm2(a: [f32; 2]) -> f32 {
    dot2(a, a).sqrt()
}

/// `np.linspace(a, b, n)`.
pub fn linspace(a: f32, b: f32, n: usize) -> Vec<f32> {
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

#[inline]
fn bx(b: &mut Builder, lo: V3, hi: V3, mat: &str, bevel: f32, m: Option<Mat4>, rnd: Option<f32>) {
    b.boxm(lo, hi, mat, bevel, m, rnd, "");
}

// ------------------------------------------------------------------ polilinha
/// Polilinha plana reamostrada por comprimento (`polyline(P)` do Python).
#[derive(Clone, Debug)]
pub struct Polyline {
    pts: Vec<[f32; 2]>,
    s: Vec<f32>,
    pub length: f32,
}

impl Polyline {
    pub fn new(pts: &[[f32; 2]]) -> Self {
        let mut s = Vec::with_capacity(pts.len());
        let mut acc = 0.0f32;
        if !pts.is_empty() {
            s.push(0.0);
            for i in 1..pts.len() {
                acc += norm2(sub2(pts[i], pts[i - 1]));
                s.push(acc);
            }
        }
        Polyline {
            pts: pts.to_vec(),
            s,
            length: acc,
        }
    }
    /// `np.interp(q * L, s, P[:, k])` para uma coordenada.
    fn coord(&self, x: f32, k: usize) -> f32 {
        let n = self.pts.len();
        if n == 0 {
            return 0.0;
        }
        if x <= self.s[0] {
            return self.pts[0][k];
        }
        if x >= self.s[n - 1] {
            return self.pts[n - 1][k];
        }
        for i in 0..n - 1 {
            if x <= self.s[i + 1] {
                let d = self.s[i + 1] - self.s[i];
                let t = if d.abs() < 1e-12 {
                    0.0
                } else {
                    (x - self.s[i]) / d
                };
                return self.pts[i][k] + (self.pts[i + 1][k] - self.pts[i][k]) * t;
            }
        }
        self.pts[n - 1][k]
    }
    /// `f(q)` para um q escalar em 0..1 (equivale a `f([q])[0]`).
    pub fn eval(&self, q: f32) -> [f32; 2] {
        let x = q * self.length;
        [self.coord(x, 0), self.coord(x, 1)]
    }
    /// `f(qs)` para um vetor de parâmetros.
    pub fn eval_many(&self, qs: &[f32]) -> Vec<[f32; 2]> {
        qs.iter()
            .map(|&q| {
                let x = q * self.length;
                [self.coord(x, 0), self.coord(x, 1)]
            })
            .collect()
    }
}

/// `polyline(P, n=None)` -> (função interpoladora, comprimento).
pub fn polyline(P: &[[f32; 2]]) -> (Polyline, f32) {
    let pl = Polyline::new(P);
    let l = pl.length;
    (pl, l)
}

fn gradient2(p: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let n = p.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![[0.0, 0.0]];
    }
    let mut g = vec![[0.0f32; 2]; n];
    g[0] = sub2(p[1], p[0]);
    for i in 1..n - 1 {
        g[i] = [
            (p[i + 1][0] - p[i - 1][0]) * 0.5,
            (p[i + 1][1] - p[i - 1][1]) * 0.5,
        ];
    }
    g[n - 1] = sub2(p[n - 1], p[n - 2]);
    g
}

/// Curva quadrática de Bézier amostrada em `n + 1` pontos (`bez`).
pub fn bez(a: [f32; 2], c: [f32; 2], d: [f32; 2], n: usize) -> Vec<[f32; 2]> {
    linspace(0.0, 1.0, n + 1)
        .into_iter()
        .map(|t| {
            let u = 1.0 - t;
            [
                u * u * a[0] + 2.0 * t * u * c[0] + t * t * d[0],
                u * u * a[1] + 2.0 * t * u * c[1] + t * t * d[1],
            ]
        })
        .collect()
}

/// `offset(P, d)`: desloca a polilinha para a direita (para fora quando a frente corre -X -> +X
/// vista da câmera).
pub fn offset(P: &[[f32; 2]], d: f32) -> Vec<[f32; 2]> {
    let t = gradient2(P);
    P.iter()
        .zip(t.iter())
        .map(|(p, t)| {
            let l = norm2(*t) + 1e-9;
            let tx = t[0] / l;
            let ty = t[1] / l;
            [p[0] + d * ty, p[1] - d * tx]
        })
        .collect()
}

// ------------------------------------------------------------------ tesselação (letras)
type Contour = Vec<[f32; 2]>;
type Glyph = Vec<Contour>;

fn area2(c: &[[f32; 2]]) -> f32 {
    let n = c.len();
    let mut a = 0.0f32;
    for i in 0..n {
        let j = (i + 1) % n;
        a += c[i][0] * c[j][1] - c[i][1] * c[j][0];
    }
    a
}

#[derive(Clone, Copy, Debug)]
struct Node {
    idx: usize,
    p: [f32; 2],
}

fn point_in_poly(p: [f32; 2], poly: &[[f32; 2]]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (poly[i][0], poly[i][1]);
        let (xj, yj) = (poly[j][0], poly[j][1]);
        let hit = ((yi > p[1]) != (yj > p[1]))
            && (p[0] < (xj - xi) * (p[1] - yi) / ((yj - yi) + 1e-30) + xi);
        if hit {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn orient(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    cross2(sub2(b, a), sub2(c, a))
}

fn on_seg(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> bool {
    p[0] >= a[0].min(b[0]) - 1e-9
        && p[0] <= a[0].max(b[0]) + 1e-9
        && p[1] >= a[1].min(b[1]) - 1e-9
        && p[1] <= a[1].max(b[1]) + 1e-9
}

fn seg_intersect(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> bool {
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    let e = 1e-9f32;
    if ((o1 > e && o2 < -e) || (o1 < -e && o2 > e)) && ((o3 > e && o4 < -e) || (o3 < -e && o4 > e))
    {
        return true;
    }
    (o1.abs() <= e && on_seg(a, b, c))
        || (o2.abs() <= e && on_seg(a, b, d))
        || (o3.abs() <= e && on_seg(c, d, a))
        || (o4.abs() <= e && on_seg(c, d, b))
}

fn point_in_tri_closed(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2], eps: f32) -> bool {
    orient(a, b, p) >= -eps && orient(b, c, p) >= -eps && orient(c, a, p) >= -eps
}

fn ear_clip(ring: &mut Vec<Node>) -> Vec<[usize; 3]> {
    let mut out: Vec<[usize; 3]> = Vec::new();
    let eps = 1e-14f32;
    let mut guard = 0usize;
    while ring.len() > 3 && guard < ring.len() * ring.len() + 4096 {
        guard += 1;
        let n = ring.len();
        let mut clipped = false;
        for i in 0..n {
            let ip = (i + n - 1) % n;
            let inx = (i + 1) % n;
            let a = ring[ip];
            let b = ring[i];
            let c = ring[inx];
            if orient(a.p, b.p, c.p) <= eps {
                continue;
            }
            let mut contains = false;
            for j in 0..n {
                if j == ip || j == i || j == inx {
                    continue;
                }
                let p = ring[j];
                if p.idx == a.idx || p.idx == b.idx || p.idx == c.idx {
                    continue;
                }
                if point_in_tri_closed(p.p, a.p, b.p, c.p, 1e-12) {
                    contains = true;
                    break;
                }
            }
            if contains {
                continue;
            }
            out.push([a.idx, b.idx, c.idx]);
            ring.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            // fallback: aceita o vértice convexo de maior ângulo (só ocorre em casos numéricos)
            let mut best: Option<(f32, usize)> = None;
            for i in 0..n {
                let ip = (i + n - 1) % n;
                let inx = (i + 1) % n;
                let cr = orient(ring[ip].p, ring[i].p, ring[inx].p);
                if cr > 0.0 {
                    let better = match best {
                        None => true,
                        Some((bc, _)) => cr > bc,
                    };
                    if better {
                        best = Some((cr, i));
                    }
                }
            }
            if let Some((_, i)) = best {
                let ip = (i + n - 1) % n;
                let inx = (i + 1) % n;
                out.push([ring[ip].idx, ring[i].idx, ring[inx].idx]);
                ring.remove(i);
            } else {
                break;
            }
        }
    }
    if ring.len() == 3 {
        out.push([ring[0].idx, ring[1].idx, ring[2].idx]);
    }
    out
}

/// Porte de `mathutils.geometry.tessellate_polygon` para contornos com furos: o contorno de
/// maior área absoluta é o externo; os demais são furos ligados por pontes visíveis e então
/// triangulados por ear clipping. Devolve triângulos com índices no array achatado dos contornos.
pub fn tessellate_polygon(contours: &[Contour]) -> Vec<[usize; 3]> {
    if contours.is_empty() {
        return Vec::new();
    }
    let mut offs = Vec::with_capacity(contours.len());
    let mut acc = 0usize;
    for c in contours {
        offs.push(acc);
        acc += c.len();
    }
    let mut outer_i = 0usize;
    let mut best_a = -1.0f32;
    for (i, c) in contours.iter().enumerate() {
        let a = area2(c).abs();
        if a > best_a {
            best_a = a;
            outer_i = i;
        }
    }
    let mut ring: Vec<Node> = Vec::new();
    // externo em CCW
    let outer = &contours[outer_i];
    let rev = area2(outer) < 0.0;
    let n = outer.len();
    for k in 0..n {
        let j = if rev { n - 1 - k } else { k };
        ring.push(Node {
            idx: offs[outer_i] + j,
            p: outer[j],
        });
    }
    // furos
    let mut holes: Vec<usize> = (0..contours.len()).filter(|&i| i != outer_i).collect();
    if holes.len() > 1 {
        holes.sort_by(|&a, &b| {
            let ax = contours[a].iter().map(|p| p[0]).fold(f32::MIN, f32::max);
            let bx = contours[b].iter().map(|p| p[0]).fold(f32::MIN, f32::max);
            bx.partial_cmp(&ax).unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    // scraps de todos os contornos para o teste de visibilidade
    let all_polys: Vec<Vec<[f32; 2]>> = contours.to_vec();
    let outer_poly: Vec<[f32; 2]> = outer.clone();
    let mut remaining: Vec<usize> = holes.clone();
    while let Some(hi) = remaining.first().copied() {
        remaining.remove(0);
        let hole = &contours[hi];
        if hole.is_empty() {
            continue;
        }
        // furo em CW
        let hrev = area2(hole) > 0.0;
        let hn = hole.len();
        let mut hnodes: Vec<Node> = (0..hn)
            .map(|k| {
                let j = if hrev { hn - 1 - k } else { k };
                Node {
                    idx: offs[hi] + j,
                    p: hole[j],
                }
            })
            .collect();
        // começa no vértice de maior x do furo
        let mut start = 0usize;
        for k in 1..hnodes.len() {
            if hnodes[k].p[0] > hnodes[start].p[0]
                || (hnodes[k].p[0] == hnodes[start].p[0] && hnodes[k].p[1] > hnodes[start].p[1])
            {
                start = k;
            }
        }
        hnodes.rotate_left(start);
        let m = hnodes[0];
        // candidatos do anel atual ordenados pela distância a m
        let mut cands: Vec<usize> = (0..ring.len()).collect();
        cands.sort_by(|&a, &b| {
            let da = {
                let d = sub2(ring[a].p, m.p);
                dot2(d, d)
            };
            let db = {
                let d = sub2(ring[b].p, m.p);
                dot2(d, d)
            };
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut chosen: Option<usize> = None;
        'cand: for &qi in &cands {
            let q = ring[qi];
            if (q.p[0] - m.p[0]).abs() < 1e-12 && (q.p[1] - m.p[1]).abs() < 1e-12 {
                continue;
            }
            let mid = [(m.p[0] + q.p[0]) * 0.5, (m.p[1] + q.p[1]) * 0.5];
            if !point_in_poly(mid, &outer_poly) {
                continue;
            }
            let mut inside_any = false;
            for (ri, poly) in all_polys.iter().enumerate() {
                if ri == outer_i || ri == hi {
                    continue;
                }
                if point_in_poly(mid, poly) {
                    inside_any = true;
                    break;
                }
            }
            if inside_any {
                continue;
            }
            // não pode cruzar arestas do anel atual (exceto as incidentes em q) nem de outros
            // furos ainda não ligados / do próprio furo (exceto as incidentes em m)
            let mut blocked = false;
            let rn = ring.len();
            for e in 0..rn {
                let a = ring[e];
                let b = ring[(e + 1) % rn];
                if a.idx == q.idx || b.idx == q.idx {
                    continue;
                }
                if seg_intersect(m.p, q.p, a.p, b.p) {
                    blocked = true;
                    break;
                }
            }
            if !blocked {
                for &rj in remaining.iter().chain(std::iter::once(&hi)) {
                    let poly = &contours[rj];
                    let pn = poly.len();
                    for e in 0..pn {
                        let a = poly[e];
                        let b = poly[(e + 1) % pn];
                        if rj == hi
                            && ((a[0] == m.p[0] && a[1] == m.p[1])
                                || (b[0] == m.p[0] && b[1] == m.p[1]))
                        {
                            continue;
                        }
                        if seg_intersect(m.p, q.p, a, b) {
                            blocked = true;
                            break;
                        }
                    }
                    if blocked {
                        break;
                    }
                }
            }
            if !blocked {
                chosen = Some(qi);
                break 'cand;
            }
        }
        let qi = chosen.unwrap_or_else(|| {
            // fallback: vértice mais próximo do anel
            cands
                .iter()
                .copied()
                .find(|&i| {
                    (ring[i].p[0] - m.p[0]).abs() > 1e-12 || (ring[i].p[1] - m.p[1]).abs() > 1e-12
                })
                .unwrap_or(0)
        });
        // insere o furo no anel: ... Q, M, furo(CW), M, Q ...
        let mut merged: Vec<Node> = Vec::with_capacity(ring.len() + hnodes.len() + 2);
        merged.extend_from_slice(&ring[..=qi]);
        merged.extend_from_slice(&hnodes);
        merged.push(m);
        merged.extend_from_slice(&ring[qi..]);
        ring = merged;
    }
    ear_clip(&mut ring)
}

struct Font {
    words: HashMap<String, Vec<Glyph>>,
}

fn font() -> &'static Font {
    static F: OnceLock<Font> = OnceLock::new();
    F.get_or_init(|| {
        let raw = include_str!("../../assets/textures/signs/letters.json");
        let v: Value = serde_json::from_str(raw).expect("letters.json inválido");
        let mut words = HashMap::new();
        if let Some(obj) = v.as_object() {
            for (word, glyphs) in obj {
                let mut gs: Vec<Glyph> = Vec::new();
                if let Some(ga) = glyphs.as_array() {
                    for g in ga {
                        let mut gc: Glyph = Vec::new();
                        if let Some(ca) = g.as_array() {
                            for c in ca {
                                let mut pts: Contour = Vec::new();
                                if let Some(pa) = c.as_array() {
                                    for pt in pa {
                                        if let Some(xy) = pt.as_array() {
                                            if xy.len() >= 2 {
                                                pts.push([
                                                    xy[0].as_f64().unwrap_or(0.0) as f32,
                                                    xy[1].as_f64().unwrap_or(0.0) as f32,
                                                ]);
                                            }
                                        }
                                    }
                                }
                                gc.push(pts);
                            }
                        }
                        gs.push(gc);
                    }
                }
                words.insert(word.clone(), gs);
            }
        }
        Font { words }
    })
}

// ------------------------------------------------------------------ helpers de letreiro
/// Letras de canal extrudadas. `m`: 4x4 cujo +X corre ao longo do texto, +Y para cima, +Z para
/// fora da parede; origem = canto inferior esquerdo da linha de base.
pub fn letters(
    b: &mut Builder,
    word: &str,
    m: Mat4,
    width: f32,
    depth: f32,
    height: Option<f32>,
    face: &str,
    side: &str,
    standoff: f32,
) {
    let f = font();
    let g = match f.words.get(word) {
        Some(g) => g,
        None => return,
    };
    let mut lo = [f32::INFINITY; 2];
    let mut hi = [f32::NEG_INFINITY; 2];
    for q in g.iter() {
        for c in q.iter() {
            for p in c.iter() {
                lo[0] = lo[0].min(p[0]);
                lo[1] = lo[1].min(p[1]);
                hi[0] = hi[0].max(p[0]);
                hi[1] = hi[1].max(p[1]);
            }
        }
    }
    if !lo[0].is_finite() {
        return;
    }
    let sx = width / (hi[0] - lo[0]);
    let sy = match height {
        Some(h) => h / (hi[1] - lo[1]),
        None => sx,
    };
    let z1 = standoff + depth;
    for q in g.iter() {
        let cs: Vec<Contour> = q
            .iter()
            .map(|c| {
                c.iter()
                    .map(|p| [(p[0] - lo[0]) * sx, (p[1] - lo[1]) * sy])
                    .collect()
            })
            .collect();
        if cs.is_empty() || cs.iter().all(|c| c.is_empty()) {
            continue;
        }
        let mut p_all: Vec<[f32; 2]> = Vec::new();
        for c in &cs {
            p_all.extend_from_slice(c);
        }
        let tris = tessellate_polygon(&cs);
        let r = b.rng.random();
        // faces (triângulos) em z1
        let v: Vec<V3> = p_all.iter().map(|p| m.point([p[0], p[1], z1])).collect();
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity(tris.len());
        for t in &tris {
            let a = p_all[t[0]];
            let bpt = p_all[t[1]];
            let c = p_all[t[2]];
            let cr = cross2(sub2(bpt, a), sub2(c, a));
            if cr < 0.0 {
                faces.push(vec![t[0] as u32, t[2] as u32, t[1] as u32]);
            } else {
                faces.push(vec![t[0] as u32, t[1] as u32, t[2] as u32]);
            }
        }
        b.add(v, faces, face, None, Some(r), false);
        // laterais por contorno
        let mut big = 0usize;
        let mut best = -1.0f32;
        for (ci, c) in cs.iter().enumerate() {
            let a = area2(c).abs();
            if a > best {
                best = a;
                big = ci;
            }
        }
        for (ci, c0) in cs.iter().enumerate() {
            if c0.is_empty() {
                continue;
            }
            let keep = (area2(c0) > 0.0) == (ci == big);
            let c: Contour = if keep {
                c0.clone()
            } else {
                c0.iter().rev().copied().collect()
            };
            let e = c.len();
            let mut v: Vec<V3> = Vec::with_capacity(2 * e);
            for p in &c {
                v.push(m.point([p[0], p[1], standoff]));
            }
            for p in &c {
                v.push(m.point([p[0], p[1], z1]));
            }
            let mut faces: Vec<Vec<u32>> = Vec::with_capacity(e);
            for j in 0..e {
                let i2 = (j + 1) % e;
                faces.push(vec![j as u32, i2 as u32, (i2 + e) as u32, (j + e) as u32]);
            }
            b.add(v, faces, side, None, Some(r), false);
        }
    }
}

/// Gabinete de letreiro no referencial de parede `m` (origem = canto inferior esquerdo na
/// parede, +Z para fora).
pub fn panel(
    b: &mut Builder,
    m: Mat4,
    w: f32,
    h: f32,
    face: &str,
    depth: f32,
    rim: f32,
    rim_mat: &str,
    back: bool,
    uv: ((f32, f32), (f32, f32)),
    bolts: bool,
) {
    let _ = bolts;
    if back {
        b.boxm(
            [0.0, 0.0, 0.0],
            [w, h, depth - 0.03],
            rim_mat,
            0.0,
            Some(m),
            None,
            "",
        );
    }
    let (u0, v0) = uv.0;
    let (u1, v1) = uv.1;
    let v: Vec<V3> = [
        [rim, rim, depth - 0.025],
        [w - rim, rim, depth - 0.025],
        [w - rim, h - rim, depth - 0.025],
        [rim, h - rim, depth - 0.025],
    ]
    .iter()
    .map(|&p| m.point(p))
    .collect();
    let uvs = vec![vec![[u0, v0], [u1, v0], [u1, v1], [u0, v1]]];
    b.add(v, vec![vec![0, 1, 2, 3]], face, Some(uvs), None, false);
    for (lo, hi) in [
        ((0.0, 0.0), (w, rim)),
        ((0.0, h - rim), (w, h)),
        ((0.0, rim), (rim, h - rim)),
        ((w - rim, rim), (w, h - rim)),
    ] {
        b.boxm(
            [lo.0, lo.1, depth - 0.05],
            [hi.0, hi.1, depth + 0.015],
            rim_mat,
            0.008,
            Some(m),
            None,
            "",
        );
    }
}

/// Passarela de serviço nervurada entre duas polilinhas.
pub fn catwalk(
    b: &mut Builder,
    inner: &[[f32; 2]],
    outer: &[[f32; 2]],
    z: f32,
    step: f32,
    rib: f32,
    rail: f32,
    mat: &str,
    rise: f32,
    grate: bool,
) {
    let (fi, l) = polyline(inner);
    let (fo, lo) = polyline(outer);
    let n = ((py_round(l.max(lo) / step) as i64).max(2)) as usize;
    let t = linspace(0.0, 1.0, n + 1);
    let iv = fi.eval_many(&t);
    let ov = fo.eval_many(&t);
    for k in 0..=n {
        let ip = iv[k];
        let op = ov[k];
        let p = [ip[0], ip[1], z];
        let q = [op[0], op[1], z + rise];
        let d = sub(q, p);
        let ll = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if ll < 0.05 {
            continue;
        }
        let u = [d[0] / ll, d[1] / ll, 0.0];
        let s = [-u[1] * 0.028, u[0] * 0.028, 0.0];
        let base = [
            add(p, [0.0, 0.0, 0.07]),
            add(q, [0.0, 0.0, 0.07]),
            add(q, [0.0, 0.0, -0.10]),
            add(p, [0.0, 0.0, -rib]),
        ];
        let mut v = Vec::with_capacity(8);
        for a in base {
            v.push(add(a, s));
        }
        for a in base {
            v.push(sub(a, s));
        }
        let n0 = dot(cross(sub(v[1], v[0]), sub(v[2], v[0])), s);
        let base_f = [
            vec![0u32, 1, 2, 3],
            vec![7, 6, 5, 4],
            vec![4, 5, 1, 0],
            vec![5, 6, 2, 1],
            vec![6, 7, 3, 2],
            vec![7, 4, 0, 3],
        ];
        let faces: Vec<Vec<u32>> = if n0 > 0.0 {
            base_f.to_vec()
        } else {
            base_f
                .iter()
                .map(|f| f.iter().rev().copied().collect())
                .collect()
        };
        b.add(v, faces, mat, None, None, false);
        if rail != 0.0 {
            b.beam(
                q,
                add(q, [0.0, 0.0, rail]),
                0.045,
                0.045,
                mat,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
    let fine = linspace(0.0, 1.0, n.max(24) + 1);
    let i2 = fi.eval_many(&fine);
    let o2 = fo.eval_many(&fine);
    for k in 0..fine.len() - 1 {
        b.beam(
            [i2[k][0], i2[k][1], z],
            [i2[k + 1][0], i2[k + 1][1], z],
            0.10,
            0.14,
            mat,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [o2[k][0], o2[k][1], z + rise],
            [o2[k + 1][0], o2[k + 1][1], z + rise],
            0.12,
            0.16,
            mat,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        if rail != 0.0 {
            for h in [rail, rail * 0.55] {
                b.beam(
                    [o2[k][0], o2[k][1], z + rise + h],
                    [o2[k + 1][0], o2[k + 1][1], z + rise + h],
                    0.038,
                    0.038,
                    mat,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
        if grate {
            for a in [0.22f32, 0.40, 0.58, 0.76] {
                let p = [
                    i2[k][0] * (1.0 - a) + o2[k][0] * a,
                    i2[k][1] * (1.0 - a) + o2[k][1] * a,
                ];
                let q = [
                    i2[k + 1][0] * (1.0 - a) + o2[k + 1][0] * a,
                    i2[k + 1][1] * (1.0 - a) + o2[k + 1][1] * a,
                ];
                b.beam(
                    [p[0], p[1], z + rise * a + 0.01],
                    [q[0], q[1], z + rise * a + 0.01],
                    0.11,
                    0.025,
                    GLV,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
    }
}

/// Vitrine de loja no plano y voltada para -Y, com sala iluminada e mobiliário atrás.
pub fn storefront(
    b: &mut Builder,
    x0: f32,
    x1: f32,
    y: f32,
    z0: f32,
    z1: f32,
    depth: f32,
    bays: Option<usize>,
    seed: i64,
    door: Option<usize>,
    m: Option<Mat4>,
    frame_mat: &str,
    light: &str,
    sill: f32,
) {
    let z0 = z0.max(0.17);
    let mut r = rng(format!("sf{}{}{}", seed, x0, y));
    let w_tot = x1 - x0;
    let n = bays.unwrap_or_else(|| (py_round(w_tot / 1.9) as i64).max(1) as usize);
    let w = w_tot / n as f32;
    let q = r.random();
    bx(
        b,
        [x0, y + 0.06, z0],
        [x1, y + 0.14, z0 + sill],
        frame_mat,
        0.01,
        m,
        None,
    );
    bx(
        b,
        [x0, y + 0.02, z1 - 0.10],
        [x1, y + 0.16, z1],
        frame_mat,
        0.01,
        m,
        None,
    );
    let zt = z0 + (z1 - z0) * 0.74;
    bx(
        b,
        [x0, y + 0.03, zt - 0.035],
        [x1, y + 0.14, zt + 0.035],
        frame_mat,
        0.01,
        m,
        None,
    );
    for k in 0..=n {
        let x = x0 + k as f32 * w;
        bx(
            b,
            [x - 0.035, y + 0.01, z0],
            [x + 0.035, y + 0.15, z1],
            frame_mat,
            0.01,
            m,
            None,
        );
    }
    for k in 0..n {
        let xl = x0 + k as f32 * w;
        let xr = x0 + (k + 1) as f32 * w;
        for (lo, hi) in [(z0 + sill, zt - 0.03), (zt + 0.03, z1 - 0.1)] {
            let v0 = [xl + 0.03, y + 0.09, lo];
            let v1 = [xr - 0.03, y + 0.09, lo];
            let v2 = [xr - 0.03, y + 0.09, hi];
            let v3 = [xl + 0.03, y + 0.09, hi];
            let vv: Vec<V3> = if let Some(mm) = m {
                vec![mm.point(v0), mm.point(v1), mm.point(v2), mm.point(v3)]
            } else {
                vec![v0, v1, v2, v3]
            };
            b.add(vv, vec![vec![0, 1, 2, 3]], "shop_glass", None, None, false);
        }
        if let Some(d) = door {
            if k % n == d % n {
                bx(
                    b,
                    [xl + 0.2, y + 0.03, z0],
                    [xl + 0.28, y + 0.12, zt],
                    GLV,
                    0.0,
                    m,
                    None,
                );
                bx(
                    b,
                    [xr - 0.28, y + 0.03, z0],
                    [xr - 0.2, y + 0.12, zt],
                    GLV,
                    0.0,
                    m,
                    None,
                );
                bx(
                    b,
                    [(xl + xr) * 0.5 - 0.02, y - 0.03, z0 + 0.8],
                    [(xl + xr) * 0.5 + 0.02, y + 0.02, z0 + 1.6],
                    "metal_alu",
                    0.0,
                    m,
                    None,
                );
            }
        }
    }
    let y0 = y + 0.16;
    let y1 = y + depth;
    bx(
        b,
        [x0, y0, z0 + 0.005],
        [x1, y1, z0 + 0.02],
        "shop_floor",
        0.0,
        m,
        Some(q),
    );
    let r_rand = r.random();
    bx(
        b,
        [x0, y1, z0],
        [x1, y1 + 0.08, z1],
        "shop_wall",
        0.0,
        m,
        Some(r_rand),
    );
    bx(
        b,
        [x0 - 0.04, y0, z0],
        [x0, y1, z1],
        "shop_wall",
        0.0,
        m,
        Some(q),
    );
    bx(
        b,
        [x1, y0, z0],
        [x1 + 0.04, y1, z1],
        "shop_wall",
        0.0,
        m,
        Some(q),
    );
    bx(
        b,
        [x0, y0, z1],
        [x1, y1, z1 + 0.05],
        "shop_wall",
        0.0,
        m,
        Some(0.95),
    );
    let n_light = ((w_tot / 1.6) as i32).max(1) as usize;
    for k in 0..n_light {
        let x = x0 + (k as f32 + 0.5) * w_tot / n_light as f32;
        bx(
            b,
            [x - 0.5, y + 0.5, z1 - 0.07],
            [x + 0.5, y + 0.62, z1 - 0.04],
            light,
            0.0,
            m,
            None,
        );
        bx(
            b,
            [x - 0.3, y1 - 0.6, z1 - 0.07],
            [x + 0.3, y1 - 0.45, z1 - 0.04],
            light,
            0.0,
            m,
            None,
        );
    }
    let n_disp = (w_tot / 0.8) as i32;
    for k in 0..n_disp.max(0) as usize {
        let x = x0 + 0.4 + k as f32 * 0.8;
        if r.random() < 0.75 {
            let h = r.uniform(0.12, 0.4);
            let mats = ["wood_plank", "plastic_white", "metal_grey"];
            let mi = r.integers(0, 3);
            bx(
                b,
                [x - 0.32, y + 0.3, z0 + 0.02],
                [x + 0.30, y + 0.8, z0 + h],
                mats[mi],
                0.01,
                m,
                None,
            );
            let nj = r.integers(2, 7);
            for _ in 0..nj {
                let u = x - 0.24 + r.uniform(0.0, 0.44);
                let v = y + 0.36 + r.uniform(0.0, 0.36);
                let s = r.uniform(0.04, 0.10);
                let hh = r.uniform(0.06, 0.30);
                bx(
                    b,
                    [u - s * 0.5, v - s * 0.5, z0 + h],
                    [u + s * 0.5, v + s * 0.5, z0 + h + hh],
                    "shop_goods",
                    0.01,
                    m,
                    None,
                );
            }
        }
        for s in 0..3 {
            bx(
                b,
                [x - 0.36, y1 - 0.35, z0 + 0.5 + s as f32 * 0.55],
                [x + 0.36, y1 - 0.02, z0 + 0.54 + s as f32 * 0.55],
                "metal_white",
                0.0,
                m,
                None,
            );
            for j in 0..7 {
                if r.random() < 0.8 {
                    let hh = r.uniform(0.10, 0.40);
                    bx(
                        b,
                        [
                            x - 0.35 + j as f32 * 0.10,
                            y1 - 0.30,
                            z0 + 0.54 + s as f32 * 0.55,
                        ],
                        [
                            x - 0.27 + j as f32 * 0.10,
                            y1 - 0.08,
                            z0 + 0.54 + s as f32 * 0.55 + hh,
                        ],
                        "shop_goods",
                        0.0,
                        m,
                        None,
                    );
                }
            }
        }
        if r.random() < 0.35 {
            let hh = r.uniform(0.7, 1.1);
            bx(
                b,
                [x - 0.35, y + 1.4, z0 + 0.02],
                [x + 0.4, y + 2.0, z0 + hh],
                "wood_plank",
                0.015,
                m,
                None,
            );
        }
        if r.random() < 0.25 {
            let u = x + r.uniform(-0.2, 0.2);
            let v = y + 1.1;
            let (px, py) = match m {
                Some(mm) => {
                    let p4 = mm.point([u, v, 0.0]);
                    (p4[0], p4[1])
                }
                None => (u, v),
            };
            b.cyl(
                [px, py, z0 + 0.02],
                [px, py, z0 + 1.45],
                0.19,
                "shop_goods",
                8,
                Some(0.13),
                true,
                None,
                true,
            );
            b.cyl(
                [px, py, z0 + 1.47],
                [px, py, z0 + 1.72],
                0.10,
                "wood_tank",
                8,
                Some(0.09),
                true,
                None,
                true,
            );
        }
    }
}

/// Parede LED curva a partir de uma polilinha no plano; UV 0..1 ao longo do painel.
pub fn screen(
    b: &mut Builder,
    P: &[[f32; 2]],
    z0: f32,
    z1: f32,
    mat: &str,
    nx: usize,
    ny: usize,
    sub: usize,
    jit: f32,
    seed: i64,
    gap: f32,
) {
    let (f, l) = polyline(P);
    let mut r = rng(format!("scr{seed}"));
    for i in 0..nx {
        for j in 0..ny {
            let mut t: Vec<f32> = (0..=sub)
                .map(|k| (i as f32 + k as f32 / sub as f32) / nx as f32)
                .collect();
            t[0] += gap / l;
            t[sub] -= gap / l;
            let v0 = j as f32 / ny as f32 + gap / (z1 - z0);
            let v1 = (j + 1) as f32 / ny as f32 - gap / (z1 - z0);
            let p = f.eval_many(&t);
            let mut d = gradient2(&p);
            for dd in &mut d {
                let l = norm2(*dd);
                if l > 0.0 {
                    dd[0] /= l;
                    dd[1] /= l;
                }
            }
            let nrm: Vec<[f32; 2]> = d.iter().map(|dd| [dd[1], -dd[0]]).collect();
            let o = r.normal(jit);
            let a = r.normal(jit * 0.5);
            let mut lo = Vec::with_capacity(t.len());
            let mut hi = Vec::with_capacity(t.len());
            for k in 0..t.len() {
                lo.push(a2(p[k], s2(nrm[k], o + a)));
                hi.push(a2(p[k], s2(nrm[k], o - a)));
            }
            let zz0 = z0 + v0 * (z1 - z0);
            let zz1 = z0 + v1 * (z1 - z0);
            let n = sub + 1;
            let mut v = Vec::with_capacity(2 * n);
            for q in &lo {
                v.push([q[0], q[1], zz0]);
            }
            for q in &hi {
                v.push([q[0], q[1], zz1]);
            }
            let mut faces = Vec::with_capacity(sub);
            let mut uvs = Vec::with_capacity(sub);
            for k in 0..sub {
                faces.push(vec![
                    k as u32,
                    (k + 1) as u32,
                    (k + 1 + n) as u32,
                    (k + n) as u32,
                ]);
                uvs.push(vec![[t[k], v0], [t[k + 1], v0], [t[k + 1], v1], [t[k], v1]]);
            }
            b.add(v, faces, mat, Some(uvs), None, true);
        }
    }
}

/// Pele vertical ao longo de polilinha aberta (externo = lado direito), com juntas em pé.
pub fn wall(
    b: &mut Builder,
    P: &[[f32; 2]],
    z0: f32,
    z1: f32,
    mat: &str,
    seam: f32,
    seam_mat: Option<&str>,
    smooth: bool,
) {
    let n = P.len();
    if n == 0 {
        return;
    }
    let mut v = Vec::with_capacity(2 * n);
    for p in P {
        v.push([p[0], p[1], z0]);
    }
    for p in P {
        v.push([p[0], p[1], z1]);
    }
    let mut s = vec![0.0f32; n];
    for k in 1..n {
        s[k] = s[k - 1] + norm2(sub2(P[k], P[k - 1]));
    }
    let mut faces = Vec::new();
    let mut uvs = Vec::new();
    for k in 0..n.saturating_sub(1) {
        faces.push(vec![
            k as u32,
            (k + 1) as u32,
            (k + 1 + n) as u32,
            (k + n) as u32,
        ]);
        uvs.push(vec![[s[k], z0], [s[k + 1], z0], [s[k + 1], z1], [s[k], z1]]);
    }
    b.add(v, faces, mat, Some(uvs), None, smooth);
    if seam != 0.0 {
        let (f, l) = polyline(P);
        let m = ((l / seam) as i64).max(1) as usize;
        for t in linspace(0.0, 1.0, m + 1) {
            let p = f.eval(t);
            b.cbox(
                [p[0], p[1], (z0 + z1) * 0.5],
                [0.05, 0.05, z1 - z0],
                seam_mat.unwrap_or(mat),
                0.0,
                0.0,
                None,
                "",
            );
        }
    }
}

// ------------------------------------------------------------------ BB1
const FL: [f32; 2] = [-31.0, 16.9];
const FM: [f32; 2] = [-24.8, 16.3];
const FR: [f32; 2] = [-18.2, 22.6];
const BLP: [f32; 2] = [-34.1, 28.2];
const BRP: [f32; 2] = [-17.9, 29.0];

fn cap(b: &mut Builder, a: &[[f32; 2]], bp: &[[f32; 2]], z: f32, mat: &str, down: bool) {
    let n = a.len();
    if n < 2 {
        return;
    }
    let mut v = Vec::with_capacity(2 * n);
    for p in a {
        v.push([p[0], p[1], z]);
    }
    for p in bp {
        v.push([p[0], p[1], z]);
    }
    let mut faces = Vec::with_capacity(n - 1);
    for k in 0..n - 1 {
        faces.push(vec![
            k as u32,
            (k + 1) as u32,
            (k + 1 + n) as u32,
            (k + n) as u32,
        ]);
    }
    let p0 = v[faces[0][0] as usize];
    let p1 = v[faces[0][1] as usize];
    let p2 = v[faces[0][2] as usize];
    let nz = cross(sub(p1, p0), sub(p2, p0))[2];
    if (nz > 0.0) == down {
        for f in &mut faces {
            f.reverse();
        }
    }
    b.add(v, faces, mat, None, None, false);
}

fn bb1(c: &mut Collection) {
    let mut b = Builder::new("bb1");
    let (z0, z1, zb, zt) = (11.0f32, 35.6f32, 10.3f32, 36.1f32);
    let front = bez(FL, FM, FR, 48);
    let mut r = rng("bb1");
    let left = [BLP, FL];
    let right = [FR, BRP];
    let back = [BRP, BLP];
    wall(
        &mut b,
        &offset(&front, -0.22),
        zb,
        zt,
        DRK,
        0.0,
        None,
        false,
    );
    wall(&mut b, &left, zb, zt, GRY, 1.35, Some(GLV), false);
    wall(&mut b, &right, zb, zt, GRY, 1.1, Some(GLV), false);
    wall(&mut b, &back, zb, zt, GRY, 1.6, Some(GLV), false);
    screen(&mut b, &front, z0, z1, "led_bb1", 9, 16, 6, 0.006, 1, 0.006);
    for (z, h) in [(zb, z0 - zb - 0.02), (z1 + 0.02, zt - z1 - 0.02)] {
        let off = offset(&front, 0.05);
        wall(&mut b, &off, z, z + h, GRY, 1.43, Some(GLV), true);
        let p = offset(&front, 0.05);
        let q = offset(&front, -0.22);
        cap(&mut b, &q, &p, z + h, GRY, false);
        cap(&mut b, &q, &p, z, GRY, true);
    }
    for p in [FL, FR] {
        b.cyl(
            [p[0], p[1], zb],
            [p[0], p[1], zt],
            0.14,
            GRY,
            14,
            None,
            true,
            None,
            true,
        );
    }
    let mut u = sub2(FL, BLP);
    let lf = norm2(u);
    u = s2(u, 1.0 / lf);
    let mut n = [u[1], -u[0]];
    if dot2(n, [-1.0, -1.0]) < 0.0 {
        n = [-n[0], -n[1]];
    }
    let s0 = 0.45f32;
    let s1 = lf - 3.3;
    let a = a2(BLP, a2(s2(u, s0), s2(n, 0.12)));
    let bpt = a2(BLP, a2(s2(u, s1), s2(n, 0.12)));
    screen(
        &mut b,
        &[a, bpt],
        11.3,
        35.2,
        "led_side",
        3,
        24,
        1,
        0.004,
        5,
        0.006,
    );
    for q in [s0 - 0.06, s1 + 0.06] {
        let p = a2(BLP, a2(s2(u, q), s2(n, 0.08)));
        b.cbox(
            [p[0], p[1], 23.2],
            [0.12, 0.12, 24.4],
            GLV,
            0.0,
            0.0,
            None,
            "",
        );
    }
    for z in arange_f32(12.0, 35.0, 2.4) {
        let p = a2(BLP, a2(s2(u, s1 + 0.9), s2(n, 0.05)));
        let q = a2(BLP, a2(s2(u, lf - 0.5), s2(n, 0.05)));
        b.beam(
            [p[0], p[1], z],
            [q[0], q[1], z],
            0.04,
            0.07,
            GLV,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let bp_l = a2(BLP, a2(s2(u, lf - 1.6), s2(n, 0.10)));
    let pts: Vec<V3> = [10.2f32, 22.0, 36.0]
        .iter()
        .map(|&z| [bp_l[0], bp_l[1], z])
        .collect();
    b.tube(&pts, 0.06, GLV, 8, None, true, None);
    // escada + eletrodutos no lado da avenida
    let mut d = sub2(BRP, FR);
    d = s2(d, 1.0 / norm2(d));
    let nn = [1.0f32, 0.0];
    let p0 = a2(FR, a2(s2(d, 2.2), s2(nn, 0.25)));
    let p1 = a2(p0, s2(d, 0.5));
    for p in [p0, p1] {
        b.beam(
            [p[0], p[1], 10.4],
            [p[0], p[1], 37.1],
            0.05,
            0.03,
            GLV,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for z in arange_f32(10.6, 37.0, 0.3) {
        b.cyl(
            [p0[0], p0[1], z],
            [p1[0], p1[1], z],
            0.014,
            GLV,
            6,
            None,
            false,
            None,
            true,
        );
    }
    for k in 0..4 {
        let p = a2(FR, a2(s2(d, 3.6 + 0.16 * k as f32), s2(nn, 0.1)));
        b.cyl(
            [p[0], p[1], 10.0],
            [p[0], p[1], 36.0],
            0.035 + 0.01 * (k % 2) as f32,
            GLV,
            7,
            None,
            false,
            None,
            true,
        );
    }
    // convés do telhado
    let inner = offset(&front, -3.4);
    let mut roof = offset(&front, -0.2);
    roof.push(BRP);
    roof.push(BLP);
    b.prism(
        &roof,
        zt - 0.6,
        zt - 0.45,
        DRK,
        true,
        false,
        true,
        Some("roof_membrane_grey"),
        None,
    );
    let ip: Vec<V3> = inner[4..inner.len() - 3]
        .iter()
        .map(|p| [p[0], p[1], zt - 0.1])
        .collect();
    b.tube(&ip, 0.07, WHT, 8, None, true, None);
    let mut k = 4usize;
    while k < inner.len() - 3 {
        b.beam(
            [inner[k][0], inner[k][1], zt - 0.45],
            [inner[k][0], inner[k][1], zt - 0.1],
            0.05,
            0.05,
            WHT,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        k += 6;
    }
    let mid_ = offset(&front, -1.9);
    let mut mid_rev: Vec<[f32; 2]> = mid_[2..mid_.len() - 2].to_vec();
    mid_rev.reverse();
    wall(
        &mut b,
        &mid_rev,
        zt - 0.45,
        zt - 0.12,
        GRY,
        1.2,
        Some(GLV),
        true,
    );
    let off22 = offset(&front, -0.22);
    cap(&mut b, &off22, &mid_, zt - 0.12, GRY, false);
    let off25 = offset(&front, -0.25);
    let mut k = 0usize;
    while k < front.len() - 1 {
        b.beam(
            [off25[k][0], off25[k][1], zt - 0.08],
            [mid_[k][0], mid_[k][1], zt - 0.08],
            0.05,
            0.07,
            GLV,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        k += 3;
    }
    catwalk(
        &mut b,
        &offset(&front, 0.10),
        &offset(&front, 1.35),
        zt - 0.02,
        0.92,
        0.55,
        0.0,
        WHT,
        0.10,
        true,
    );
    catwalk(
        &mut b,
        &offset(&front, 0.08),
        &offset(&front, 1.15),
        zb + 0.1,
        0.92,
        0.65,
        0.55,
        GRY,
        0.0,
        true,
    );
    let lp = |o: f32| -> Vec<[f32; 2]> {
        vec![
            a2(a2(BLP, s2(u, -0.4)), s2(n, o)),
            a2(a2(FL, s2(u, 0.9)), s2(n, o)),
        ]
    };
    catwalk(
        &mut b,
        &lp(-1.15),
        &lp(0.35),
        zt + 0.25,
        0.62,
        0.4,
        0.0,
        WHT,
        0.35,
        true,
    );
    let rp = |o: f32| -> Vec<[f32; 2]> {
        vec![
            a2(a2(FR, s2(d, -1.0)), s2(nn, o)),
            a2(a2(BRP, s2(d, 0.3)), s2(nn, o)),
        ]
    };
    catwalk(
        &mut b,
        &rp(-0.9),
        &rp(0.5),
        zt + 0.2,
        0.72,
        0.4,
        0.0,
        WHT,
        0.3,
        true,
    );
    let bp =
        |o: f32| -> Vec<[f32; 2]> { vec![[BLP[0] - 0.2, BLP[1] + o], [BRP[0] + 0.2, BRP[1] + o]] };
    catwalk(
        &mut b,
        &bp(-0.9),
        &bp(0.35),
        zt + 0.35,
        0.85,
        0.4,
        0.9,
        WHT,
        0.2,
        true,
    );
    // equipamentos
    for (row, (yy, zz)) in [(26.9f32, 0.9f32), (25.6, 0.35)].into_iter().enumerate() {
        let _ = row;
        let x0 = -31.6f32;
        let w = 0.62f32;
        b.boxm(
            [x0 - 0.1, yy - 0.1, zt - 0.45],
            [x0 + 9.0 * w + 0.1, yy + 0.75, zt + zz - 0.35],
            WHT,
            0.02,
            None,
            None,
            "",
        );
        for k in 0..9 {
            bx(
                &mut b,
                [x0 + k as f32 * w + 0.04, yy - 0.05, zt + zz - 0.33],
                [x0 + (k + 1) as f32 * w - 0.04, yy + 0.70, zt + zz + 0.28],
                "metal_black",
                0.015,
                None,
                None,
            );
            for q in 0..5 {
                bx(
                    &mut b,
                    [
                        x0 + k as f32 * w + 0.07,
                        yy - 0.075,
                        zt + zz - 0.26 + q as f32 * 0.10,
                    ],
                    [
                        x0 + (k + 1) as f32 * w - 0.07,
                        yy - 0.05,
                        zt + zz - 0.21 + q as f32 * 0.10,
                    ],
                    DRK,
                    0.0,
                    None,
                    None,
                );
            }
        }
    }
    for (k, (x, y)) in [(-23.6f32, 26.6f32), (-22.2, 26.9), (-20.8, 27.2)]
        .into_iter()
        .enumerate()
    {
        b.boxm(
            [x, y, zt - 0.45],
            [x + 1.0, y + 0.8, zt + 0.35 + 0.2 * (k % 2) as f32],
            GRY,
            0.03,
            None,
            None,
            "",
        );
        b.boxm(
            [x + 0.1, y - 0.02, zt - 0.2],
            [x + 0.9, y, zt + 0.2],
            DRK,
            0.0,
            None,
            None,
            "",
        );
    }
    b.tube(
        &[
            [-25.9, 26.0, zt - 0.36],
            [-25.0, 24.5, zt - 0.36],
            [-21.0, 25.5, zt - 0.36],
            [-19.0, 27.5, zt - 0.36],
        ],
        0.05,
        GLV,
        8,
        None,
        true,
        None,
    );
    // apoio
    let legs = [
        (-30.2f32, 18.6f32),
        (-25.0, 19.4),
        (-19.4, 23.6),
        (-19.2, 28.0),
        (-26.0, 27.5),
        (-32.8, 27.2),
    ];
    for (k, p) in legs.iter().enumerate() {
        b.ibeam(
            [p.0, p.1, 8.2],
            [p.0, p.1, zb],
            0.42,
            0.42,
            "metal_grey",
            0.05,
            [0.0, 0.0, 1.0],
            None,
        );
        b.cbox([p.0, p.1, 8.36], [0.8, 0.8, 0.08], GRY, 0.01, 0.0, None, "");
        let q = legs[(k + 1) % legs.len()];
        b.ibeam(
            [p.0, p.1, zb - 0.25],
            [q.0, q.1, zb - 0.25],
            0.25,
            0.4,
            GRY,
            0.03,
            [0.0, 0.0, 1.0],
            None,
        );
        b.angle(
            [p.0, p.1, 8.5],
            [q.0, q.1, zb - 0.4],
            0.10,
            GLV,
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    b.prism(&roof, zb - 0.02, zb, GRY, false, true, false, None, None);
    let off11 = offset(&front, 1.1);
    let fx: Vec<f32> = front.iter().map(|p| p[0]).collect();
    let fy: Vec<f32> = off11.iter().map(|p| p[1]).collect();
    for x in [-29.5f32, -27.0, -24.5, -22.0, -20.0] {
        let yy = interp(x, &fx, &fy);
        b.beam(
            [x, yy, zb + 0.15],
            [x, yy - 0.9, zb + 0.25],
            0.05,
            0.05,
            GRY,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.cbox(
            [x, yy - 1.0, zb + 0.28],
            [0.42, 0.3, 0.16],
            "metal_black",
            0.02,
            0.0,
            None,
            "",
        );
    }
    b.obj("bb1", c, None);
    K::put(
        c,
        "sat_dish",
        Mat4::t(-33.2, 27.2, zt + 0.4).mul(Mat4::r(150.0, 2)),
        1,
        &json!({"r": 0.55}),
    );
    K::put(
        c,
        "whips",
        Mat4::t(-18.6, 28.4, zt + 0.3),
        2,
        &json!({"n": 3, "h": 2.6, "spread": 0.8}),
    );
    K::put(
        c,
        "condenser",
        Mat4::t(-28.0, 23.8, zt - 0.45),
        1,
        &json!({}),
    );
    K::put(
        c,
        "condenser",
        Mat4::t(-26.7, 23.9, zt - 0.45),
        2,
        &json!({}),
    );
    K::put(
        c,
        "tv_aerial",
        Mat4::t(-34.3, 28.3, zt + 0.4),
        1,
        &json!({"h": 2.2}),
    );
    let _ = &mut r;
}

// ------------------------------------------------------------------ BB2
fn bb2(c: &mut Collection) {
    let mut b = Builder::new("bb2");
    let y = 57.2f32;
    let (x0, x1) = (-34.2f32, -20.2f32);
    let (z0, z1, zb, zt) = (10.4f32, 34.0f32, 9.6f32, 38.3f32);
    let mut front = Vec::with_capacity(33);
    let xs = linspace(x0, x1, 33);
    let sn = linspace(0.0, std::f32::consts::PI, 33);
    for i in 0..33 {
        front.push([xs[i], y - 0.45 * sn[i].sin()]);
    }
    let rb = bez([-18.3, 57.9], [-20.2, 65.2], [-31.8, 66.4], 30);
    let left = [[-36.9, 66.2], [x0, y]];
    let mut plan: Vec<[f32; 2]> = Vec::new();
    for p in &front[1..front.len() - 1] {
        plan.push([p[0], p[1] + 0.25]);
    }
    plan.push([-18.6, y + 0.1]);
    plan.extend_from_slice(&rb);
    plan.push([-36.9, 66.2]);
    plan.push([x0, y + 0.2]);
    wall(
        &mut b,
        &offset(&front, -0.25),
        zb,
        zt,
        DRK,
        0.0,
        None,
        false,
    );
    wall(&mut b, &left, zb, zt, GRY, 1.35, Some(GLV), false);
    wall(&mut b, &rb, zb, zt, GRY, 1.3, Some(GLV), true);
    wall(
        &mut b,
        &[[-31.8, 66.4], [-36.9, 66.2]],
        zb,
        zt,
        GRY,
        1.3,
        Some(GLV),
        false,
    );
    screen(&mut b, &front, z0, z1, "led_bb2", 8, 14, 6, 0.006, 2, 0.006);
    for (k, (a, h, mt)) in [
        (34.12f32, 0.86f32, "led_ticker"),
        (35.14, 0.70, "led_ticker2"),
    ]
    .into_iter()
    .enumerate()
    {
        let p = offset(&front, 0.22 + 0.12 * k as f32);
        let (v, f) = strip(&p, a, a + h);
        let uv = stripuv(&p);
        b.add(v, f, mt, Some(uv), None, false);
        let mut pr = p.clone();
        pr.reverse();
        wall(&mut b, &pr, a - 0.06, a + h + 0.06, DRK, 0.0, None, false);
        let off2 = offset(&front, -0.2);
        cap(&mut b, &off2, &p, a + h + 0.06, DRK, false);
        cap(&mut b, &off2, &p, a - 0.06, DRK, true);
    }
    let h = (36.0f32, 39.7f32);
    b.boxm(
        [-34.75, y - 1.15, h.0],
        [-20.15, y - 0.6, h.1],
        "metal_grey",
        0.04,
        None,
        None,
        "",
    );
    b.quad_unit(
        [-34.62, y - 1.165, h.0 + 0.12],
        [-20.28, y - 1.165, h.0 + 0.12],
        [-20.28, y - 1.165, h.1 - 0.12],
        [-34.62, y - 1.165, h.1 - 0.12],
        "led_header",
        None,
    );
    for x in arange_f32(-34.2, -20.0, 1.75) {
        b.beam(
            [x, y - 0.6, h.1 - 0.3],
            [x, y + 1.6, zt],
            0.08,
            0.08,
            GLV,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [x, y - 0.6, h.0 + 0.3],
            [x, y + 0.2, h.0 + 0.3],
            0.08,
            0.08,
            GLV,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [x, y - 0.6, h.0],
            [x, y - 0.6, h.1],
            0.09,
            0.12,
            GLV,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    catwalk(
        &mut b,
        &[[-34.7, y - 0.5], [-20.2, y - 0.5]],
        &[[-34.7, y + 0.5], [-20.2, y + 0.5]],
        h.1 - 0.55,
        1.2,
        0.2,
        0.0,
        GLV,
        0.0,
        true,
    );
    // coluna direita e traços; faixa do flanco esquerdo
    b.boxm(
        [-20.12, y - 0.35, zb],
        [-18.95, y + 1.0, zt],
        GRY,
        0.04,
        None,
        None,
        "",
    );
    for z in arange_f32(11.0, 38.0, 1.5) {
        b.boxm(
            [-20.10, y - 0.365, z],
            [-18.97, y - 0.345, z + 0.03],
            DRK,
            0.0,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [-18.94, y - 0.42, zb + 0.4],
        [-18.50, y + 0.5, 35.2],
        DRK,
        0.02,
        None,
        None,
        "",
    );
    b.quad_unit(
        [-18.90, y - 0.43, zb + 0.5],
        [-18.54, y - 0.43, zb + 0.5],
        [-18.54, y - 0.43, 35.1],
        [-18.90, y - 0.43, 35.1],
        "led_dash",
        None,
    );
    let ax = [-36.9f32, 66.2f32];
    let mut u = sub2([x0, y], ax);
    let lf = norm2(u);
    u = s2(u, 1.0 / lf);
    let n = [u[1], -u[0]];
    let a0 = a2(ax, a2(s2(u, 0.4), s2(n, 0.12)));
    let a1 = a2(ax, a2(s2(u, lf - 0.5), s2(n, 0.12)));
    screen(
        &mut b,
        &[a0, a1],
        10.6,
        29.6,
        "led_side",
        3,
        18,
        1,
        0.004,
        7,
        0.006,
    );
    // telhado: bandeja, equipamentos, coroa curva de nervuras
    b.prism(
        &plan,
        zt - 0.75,
        zt - 0.6,
        GRY,
        true,
        false,
        true,
        Some("roof_silver"),
        None,
    );
    catwalk(
        &mut b,
        &offset(&rb, -1.0),
        &offset(&rb, 0.55),
        zt + 0.15,
        0.80,
        0.5,
        0.0,
        WHT,
        0.55,
        true,
    );
    catwalk(
        &mut b,
        &offset(&left, -0.8),
        &offset(&left, 0.55),
        zt + 0.1,
        0.80,
        0.45,
        0.0,
        WHT,
        0.4,
        true,
    );
    catwalk(
        &mut b,
        &[[-20.3, y - 0.6], [-18.0, y + 0.9]],
        &[[-19.0, y - 1.5], [-16.9, y + 0.2]],
        zt - 0.2,
        0.6,
        0.5,
        0.0,
        WHT,
        0.5,
        true,
    );
    catwalk(
        &mut b,
        &offset(&front, 0.1),
        &offset(&front, 1.0),
        zb + 0.1,
        1.0,
        0.5,
        0.9,
        GRY,
        0.0,
        true,
    );
    let mut r = rng("bb2");
    b.tube(
        &[
            [-33.6, 60.0, zt - 0.5],
            [-29.0, 61.5, zt - 0.5],
            [-24.0, 61.0, zt - 0.5],
            [-20.5, 59.5, zt - 0.5],
        ],
        0.06,
        GLV,
        8,
        None,
        true,
        None,
    );
    let mat_opts = [GRY, WHT, "metal_black", "metal_galv_dirty"];
    for k in 0..9 {
        let x = -33.0 + k as f32 * 1.35;
        let yy = interp(x, &[-34.0, -20.0], &[63.8, 59.8]) - r.uniform(0.4, 1.6);
        let w = r.uniform(0.5, 1.05);
        let dd = r.uniform(0.5, 0.9);
        let hh = r.uniform(0.35, 1.1);
        let m = r.choice(4);
        bx(
            &mut b,
            [x, yy, zt - 0.6],
            [x + w, yy + dd, zt - 0.6 + hh],
            mat_opts[m],
            0.03,
            None,
            None,
        );
    }
    let legs = [
        (-33.0f32, 58.2f32),
        (-26.8, 58.0),
        (-20.0, 58.6),
        (-22.5, 62.5),
        (-30.0, 65.0),
        (-35.6, 65.0),
    ];
    for (k, p) in legs.iter().enumerate() {
        b.ibeam(
            [p.0, p.1, 8.2],
            [p.0, p.1, zb],
            0.42,
            0.42,
            GRY,
            0.05,
            [0.0, 0.0, 1.0],
            None,
        );
        let q = legs[(k + 1) % legs.len()];
        b.ibeam(
            [p.0, p.1, zb - 0.22],
            [q.0, q.1, zb - 0.22],
            0.25,
            0.4,
            GRY,
            0.03,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    b.prism(&plan, zb - 0.02, zb, GRY, false, true, false, None, None);
    b.obj("bb2", c, None);
    K::put(
        c,
        "chiller_bank",
        Mat4::t(-29.5, 62.2, zt - 0.6),
        3,
        &json!({"w": 2.6, "d": 1.8, "h": 0.9, "n": [2, 1]}),
    );
    K::put(
        c,
        "whips",
        Mat4::t(-32.4, 65.2, zt - 0.5),
        1,
        &json!({"n": 4, "h": 3.0, "spread": 1.0}),
    );
    K::put(
        c,
        "sat_dish",
        Mat4::t(-22.8, 60.4, zt - 0.6).mul(Mat4::r(200.0, 2)),
        2,
        &json!({"r": 0.6}),
    );
}

fn strip(p: &[[f32; 2]], a: f32, z: f32) -> (Vec<V3>, Vec<Vec<u32>>) {
    let n = p.len();
    let mut v = Vec::with_capacity(2 * n);
    for q in p {
        v.push([q[0], q[1], a]);
    }
    for q in p {
        v.push([q[0], q[1], z]);
    }
    let mut faces = Vec::with_capacity(n.saturating_sub(1));
    for k in 0..n.saturating_sub(1) {
        faces.push(vec![
            k as u32,
            (k + 1) as u32,
            (k + 1 + n) as u32,
            (k + n) as u32,
        ]);
    }
    (v, faces)
}

fn stripuv(p: &[[f32; 2]]) -> Vec<Vec<[f32; 2]>> {
    let n = p.len();
    let t = linspace(0.0, 1.0, n);
    let mut out = Vec::with_capacity(n.saturating_sub(1));
    for k in 0..n.saturating_sub(1) {
        out.push(vec![
            [t[k], 0.0],
            [t[k + 1], 0.0],
            [t[k + 1], 1.0],
            [t[k], 1.0],
        ]);
    }
    out
}

// ------------------------------------------------------------------ KIOSK
fn kiosk(c: &mut Collection) {
    let mut b = Builder::new("kiosk");
    let mut r = rng("kiosk");
    let (y1, y0) = (-74.6f32, -90.0f32);
    for (x0, x1) in [(-42.3f32, -37.0f32), (-20.9, -18.0)] {
        b.boxm(
            [x0 + 0.3, y0 + 0.3, 0.0],
            [x1 - 0.0, y1 - 0.3, 7.55],
            "concrete_clean",
            0.03,
            None,
            None,
            "Z",
        );
        let n = ((y1 - y0) / 3.85) as i32;
        for k in 0..n.max(0) {
            let a = y0 + 0.35 + k as f32 * (y1 - y0 - 0.7) / n as f32;
            bx(
                &mut b,
                [x0 + 0.35, a + 0.012, 7.5],
                [x1 - 0.02, a + (y1 - y0 - 0.7) / n as f32 - 0.012, 7.62],
                "concrete_dirty",
                0.008,
                None,
                None,
            );
        }
        for (lo, hi) in [
            ([x0, y0], [x0 + 0.36, y1]),
            ([x0, y1 - 0.36], [x1, y1]),
            ([x0, y0], [x1, y0 + 0.36]),
        ] {
            bx(
                &mut b,
                [lo[0], lo[1], 7.2],
                [hi[0], hi[1], 8.0],
                "concrete_clean",
                0.03,
                None,
                None,
            );
            bx(
                &mut b,
                [lo[0] - 0.03, lo[1] - 0.03, 8.0],
                [hi[0] + 0.03, hi[1] + 0.03, 8.05],
                "metal_alu",
                0.01,
                None,
                None,
            );
        }
        let s = if x0 < -30.0 { x0 } else { x1 };
        if s == x1 {
            bx(
                &mut b,
                [x1 - 0.36, y0, 7.2],
                [x1, y1, 8.0],
                "concrete_clean",
                0.03,
                None,
                None,
            );
            bx(
                &mut b,
                [x1 - 0.39, y0, 8.0],
                [x1 + 0.03, y1, 8.05],
                "metal_alu",
                0.01,
                None,
                None,
            );
        }
        for k in 0..4 {
            let a = y0 + 1.0 + k as f32 * (y1 - y0 - 2.0) / 3.0;
            bx(
                &mut b,
                [s - 0.03, a - 0.02, 0.0],
                [s + 0.03, a + 0.02, 7.2],
                "rubber_black",
                0.0,
                None,
                None,
            );
        }
        for q in 0..2 {
            let x = (x0 + x1) * 0.5 + r.uniform(-0.5, 0.5);
            let yy = y0 + 3.0 + q as f32 * 6.0;
            b.ring([x, yy, 7.62], 0.16, 0.10, 0.03, GLV, 16, None, None);
            b.cyl(
                [x, yy, 7.60],
                [x, yy, 7.63],
                0.10,
                "interior_dark",
                16,
                None,
                true,
                None,
                true,
            );
        }
    }
    // lanterna central
    let (x0, x1, yf, yb) = (-36.9f32, -21.0f32, -82.4f32, y1);
    let zt = 8.5f32;
    for (lo, hi) in [
        ([x0, yb - 0.7], [x1, yb]),
        ([x0, yf], [x1, yf + 0.55]),
        ([x0, yf + 0.55], [x0 + 0.8, yb - 0.7]),
        ([x1 - 0.8, yf + 0.55], [x1, yb - 0.7]),
    ] {
        bx(
            &mut b,
            [lo[0], lo[1], 7.2],
            [hi[0], hi[1], zt],
            DRK,
            0.03,
            None,
            None,
        );
        bx(
            &mut b,
            [lo[0] + 0.06, lo[1] + 0.06, zt],
            [hi[0] - 0.06, hi[1] - 0.06, zt + 0.02],
            GRY,
            0.008,
            None,
            None,
        );
    }
    for (lo, hi) in [
        ([x0 + 0.8, yf + 0.5, 0.0], [x0 + 0.78, yb - 0.7, 7.3]),
        ([x1 - 0.8, yf + 0.5, 0.0], [x1 - 0.78, yb - 0.7, 7.3]),
    ] {
        bx(&mut b, lo, hi, "glass_curtain", 0.0, None, None);
    }
    bx(
        &mut b,
        [x0 + 0.8, yb - 0.72, 0.0],
        [x1 - 0.8, yb - 0.70, 7.3],
        "glass_curtain",
        0.0,
        None,
        None,
    );
    bx(
        &mut b,
        [x0, yf, 0.0],
        [x1, yf + 0.06, 7.3],
        "interior_dark",
        0.0,
        None,
        None,
    );
    bx(
        &mut b,
        [x0 + 0.8, yf + 0.1, 0.0],
        [x1 - 0.8, yb - 0.7, 0.06],
        "interior_dark",
        0.0,
        None,
        None,
    );
    let ys = -79.6f32;
    b.beam(
        [x0 + 0.8, ys, 7.75],
        [x1 - 0.8, ys, 7.75],
        0.22,
        0.26,
        GLV,
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
    b.boxm(
        [-30.3, ys - 0.85, 7.3],
        [-27.6, ys + 0.75, 8.15],
        "metal_galv_dirty",
        0.05,
        None,
        None,
        "",
    );
    for k in 0..6 {
        bx(
            &mut b,
            [-30.1 + k as f32 * 0.42, ys - 0.65, 8.15],
            [-29.9 + k as f32 * 0.42, ys + 0.55, 8.19],
            GRY,
            0.0,
            None,
            None,
        );
    }
    b.beam(
        [-29.0, yb - 0.7, 7.9],
        [-29.0, ys + 0.8, 7.9],
        0.10,
        0.14,
        GLV,
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
    b.beam(
        [-29.0, yf + 0.5, 7.9],
        [-29.0, ys - 0.8, 7.9],
        0.10,
        0.14,
        GLV,
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
    for k in 1..8 {
        let x = x0 + 0.8 + k as f32 * (x1 - x0 - 1.6) / 8.0;
        bx(
            &mut b,
            [x - 0.03, yb - 0.76, 0.0],
            [x + 0.03, yb - 0.72, 7.2],
            DRK,
            0.0,
            None,
            None,
        );
    }
    for k in 0..12 {
        bx(
            &mut b,
            [x0 + 3.5, yf + 1.2 + k as f32 * 0.32, 0.06],
            [
                x1 - 3.5,
                yf + 1.2 + (k + 1) as f32 * 0.32,
                0.10 + k as f32 * 0.17,
            ],
            "concrete_dirty",
            0.01,
            None,
            None,
        );
    }
    // faixa com letras de canal e entrada envidraçada
    bx(
        &mut b,
        [x0 - 0.02, yf - 0.55, 3.6],
        [x1 + 0.02, yf, zt - 0.3],
        "metal_black",
        0.03,
        None,
        None,
    );
    for k in 1..6 {
        let x = x0 + k as f32 * (x1 - x0) / 6.0;
        bx(
            &mut b,
            [x - 0.008, yf - 0.562, 3.6],
            [x + 0.008, yf - 0.545, zt - 0.32],
            DRK,
            0.0,
            None,
            None,
        );
    }
    letters(
        &mut b,
        "kiosk",
        Mat4::t(-35.0, yf - 0.55, 5.55).mul(WALL_S),
        12.2,
        0.12,
        Some(0.95),
        "letter_white",
        "letter_side",
        0.06,
    );
    bx(
        &mut b,
        [x0 - 0.05, yf - 1.9, 3.35],
        [x1 + 0.05, yf + 0.1, 3.6],
        DRK,
        0.03,
        None,
        None,
    );
    let n = 10;
    for k in 0..n {
        let x = x0 + k as f32 * (x1 - x0) / n as f32;
        bx(
            &mut b,
            [x + 0.04, yf - 0.1, 0.1],
            [x + (x1 - x0) / n as f32 - 0.04, yf - 0.08, 3.35],
            "shop_glass",
            0.0,
            None,
            None,
        );
        bx(
            &mut b,
            [x - 0.03, yf - 0.16, 0.0],
            [x + 0.03, yf - 0.02, 3.35],
            "metal_alu",
            0.006,
            None,
            None,
        );
    }
    b.quad_unit(
        [x0 + 4.0, yf + 0.3, 0.9],
        [x1 - 4.0, yf + 0.3, 0.9],
        [x1 - 4.0, yf + 0.3, 3.1],
        [x0 + 4.0, yf + 0.3, 3.1],
        "led_kiosk",
        None,
    );
    // lâmina de luz ciano
    let v_blade = vec![
        [x1 + 0.08, y0 + 0.5, 7.66],
        [x1 + 1.1, y0 + 0.5, 7.66],
        [x1 + 0.32, y0 + 0.5, 8.9],
        [x1 + 0.08, yb - 1.6, 7.66],
        [x1 + 0.14, yb - 1.6, 7.66],
        [x1 + 0.11, yb - 1.6, 7.75],
    ];
    b.add(
        v_blade,
        vec![vec![1, 4, 5, 2]],
        "led_cyan",
        Some(vec![vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]]),
        None,
        false,
    );
    b.add(
        vec![
            [x1 + 0.08, y0 + 0.5, 7.66],
            [x1 + 0.32, y0 + 0.5, 9.0],
            [x1 + 0.11, yb - 1.6, 7.75],
            [x1 + 0.08, yb - 1.6, 7.66],
        ],
        vec![vec![0, 1, 2, 3]],
        DRK,
        None,
        None,
        false,
    );
    bx(
        &mut b,
        [x0, y0, 0.0],
        [x1, yf - 2.2, 0.18],
        "concrete_sidewalk",
        0.0,
        None,
        None,
    );
    b.obj("kiosk", c, None);
    K::put(
        c,
        "vent_mushroom",
        Mat4::t(-40.6, -79.5, 7.6),
        1,
        &json!({}),
    );
    K::put(
        c,
        "vent_goose",
        Mat4::t(-39.2, -86.5, 7.6).mul(Mat4::r(40.0, 2)),
        2,
        &json!({}),
    );
    K::put(c, "hatch", Mat4::t(-38.6, -76.6, 7.6), 1, &json!({}));
    K::cable_run(
        c,
        &[
            [-41.6, -88.0, 7.66],
            [-41.5, -82.0, 7.66],
            [-40.2, -80.2, 7.66],
            [-37.3, -79.8, 7.66],
        ],
        0.016,
        2,
        0,
        false,
        0.25,
    );
}

/// Porto de `signs.build()`: BB1 + BB2 + KIOSK na coleção `signs`.
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    let mut c = collection("signs");
    bb1(&mut c);
    bb2(&mut c);
    kiosk(&mut c);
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

    fn mats_of(ps: &[Part]) -> BTreeSet<String> {
        ps.iter()
            .flat_map(|p| p.mesh.slots.iter().cloned())
            .collect()
    }

    fn check_mesh(p: &Part) {
        for s in &p.mesh.slots {
            assert!(
                crate::material::has(s),
                "peça {}: material {s:?} fora do registry",
                p.name
            );
        }
        assert!(!p.mesh.faces.is_empty(), "peça {} sem faces", p.name);
        for f in &p.mesh.faces {
            assert!(f.v.iter().all(|&i| (i as usize) < p.mesh.verts.len()));
            assert_eq!(f.uv.len(), f.v.len());
            assert!(f.rnd >= 0.0 && f.rnd < 1.0);
        }
        let (lo, hi) = p.mesh.bounds();
        assert!(lo.iter().chain(hi.iter()).all(|v| v.is_finite()));
    }

    #[test]
    fn tessellacao_das_letras_bate_com_mathutils() {
        const EXPECTED: &[(&str, usize)] = &[("plaza", 1398), ("superdrip", 616), ("kiosk", 211)];
        let f = font();
        for &(word, want) in EXPECTED {
            let g = f.words.get(word).expect("palavra no letters.json");
            let mut total = 0usize;
            for q in g {
                let n: usize = q.iter().map(|c| c.len()).sum();
                let loops = q.len();
                let tris = tessellate_polygon(q);
                // triangulação de polígono com `loops-1` furos: n + 2*(loops-1) - 2
                assert_eq!(tris.len(), n + 2 * loops - 4, "word {word}");
                for t in &tris {
                    assert!(t[0] < n && t[1] < n && t[2] < n);
                    let mut p = Vec::with_capacity(n);
                    for c in q {
                        p.extend_from_slice(c);
                    }
                    let a = p[t[0]];
                    let b = p[t[1]];
                    let c = p[t[2]];
                    assert!(cross2(sub2(b, a), sub2(c, a)) >= 0.0);
                }
                total += tris.len();
            }
            assert_eq!(total, want, "triângulos de {word} (referência Blender)");
        }
    }

    #[test]
    fn bb1_bb2_kiosk_batem_com_a_referencia_do_python() {
        let mut c = collection("signs");
        bb1(&mut c);
        bb2(&mut c);
        kiosk(&mut c);
        let ps = c.to_parts();
        let get = |name: &str| ps.iter().find(|p| p.name == name).expect(name);
        // Referência Python/Blender (objetos bb1/bb2/kiosk, sem props do kit_roof)
        let refs = [
            ("bb1", (19000usize, 11028usize, 21942usize)),
            ("bb2", (11430, 7287, 14608)),
            ("kiosk", (5193, 2519, 4467)),
        ];
        for (name, (v, f, t)) in refs {
            let p = get(name);
            assert_eq!(p.mesh.verts.len(), v, "{name} vértices");
            assert_eq!(p.mesh.faces.len(), f, "{name} faces");
            assert_eq!(p.mesh.ntris(), t, "{name} triângulos");
            check_mesh(p);
        }
        let (lo1, hi1) = get("bb1").mesh.bounds();
        assert!((lo1[0] + 34.6012).abs() < 2e-2 && (hi1[2] - 37.569).abs() < 2e-2);
        let (lo2, hi2) = get("bb2").mesh.bounds();
        assert!((lo2[1] - 55.6534).abs() < 2e-2 && (hi2[2] - 39.7).abs() < 2e-2);
        let (lo3, hi3) = get("kiosk").mesh.bounds();
        assert!((lo3[0] + 42.33).abs() < 2e-2 && (hi3[1] + 74.57).abs() < 2e-2);
        assert!((hi3[2] - 9.0).abs() < 2e-2);
    }

    #[test]
    fn build_signs_deterministico_e_estatisticas_vs_python() {
        let a = build(&json!({}), 0);
        let b = build(&json!({}), 0);
        let sa = stats_of(&a);
        let sb = stats_of(&b);
        assert_eq!(sa, sb, "determinístico");
        assert_eq!(a.len(), 19, "BB1 + BB2 + KIOSK + props do kit");
        assert_eq!(sa.0, 19);
        // Referência Python: faces=41055, tris=81459, verts=80617; o port do kit_roof usa
        // outro stream RNG (whips/cables) então vértices variam um pouco (~±60).
        assert_eq!(sa.2, 41055, "faces (Python)");
        assert_eq!(sa.3, 81459, "triângulos (Python)");
        assert!(
            sa.1 >= 80500 && sa.1 <= 80900,
            "vértices perto da referência 80617: {}",
            sa.1
        );
        let expected_mats: BTreeSet<&str> = [
            "concrete_clean",
            "concrete_dirty",
            "concrete_sidewalk",
            "glass_curtain",
            "interior_dark",
            "kit_board",
            "kit_insul",
            "kit_radome",
            "led_bb1",
            "led_bb2",
            "led_cyan",
            "led_dash",
            "led_header",
            "led_kiosk",
            "led_side",
            "led_ticker",
            "led_ticker2",
            "letter_side",
            "letter_white",
            "metal_alu",
            "metal_black",
            "metal_dark",
            "metal_galv",
            "metal_galv_dirty",
            "metal_grey",
            "metal_louvre_dark",
            "metal_rust",
            "metal_white",
            "paint_red",
            "paint_yellow",
            "plastic_white",
            "roof_membrane_grey",
            "roof_silver",
            "roof_tar",
            "rubber_black",
            "shop_glass",
        ]
        .into_iter()
        .collect();
        let mats_a = mats_of(&a);
        let got_mats: BTreeSet<&str> = mats_a.iter().map(|s| s.as_str()).collect();
        assert_eq!(got_mats, expected_mats, "36 materiais do signs.py");
        assert_eq!(mats_a, mats_of(&b));
        for p in &a {
            check_mesh(p);
        }
        for (pa, pb) in a.iter().zip(b.iter()) {
            // os runs do kit_roof usam um contador global (KR_*) como no Python; o nome
            // pode mudar entre builds, mas a geometria é idêntica.
            if !pa.name.starts_with("KR_") {
                assert_eq!(pa.name, pb.name);
            }
            assert_eq!(pa.mesh.verts, pb.mesh.verts);
            assert_eq!(pa.mesh.faces.len(), pb.mesh.faces.len());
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
        // Bounds Python: lo [-42.33, -90.03, 0], hi [-16.8622, 67.0061, 41.6435]
        // (o topo do whips depende do RNG do kit_roof: 41.048 neste stream).
        assert!((lo[0] + 42.33).abs() < 2e-2);
        assert!((lo[1] + 90.03).abs() < 2e-2);
        assert!(lo[2].abs() < 1e-4);
        assert!((hi[0] + 16.8622).abs() < 2e-2);
        assert!((hi[1] - 67.0061).abs() < 2e-2);
        assert!(hi[2] > 40.5 && hi[2] < 41.8, "topo whips: {}", hi[2]);
        assert!(a.iter().any(|p| p.name == "bb1"));
        assert!(a.iter().any(|p| p.name == "bb2"));
        assert!(a.iter().any(|p| p.name == "kiosk"));
    }
}
