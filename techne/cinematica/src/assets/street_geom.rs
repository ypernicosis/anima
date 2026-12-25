//! Geometria 2-D, `Flat` (acumulador de polígonos planos), `tiles` e letras/faixas de rua.
//! Port fiel de `source/assets/street.py` linhas 14–186 (`_half` … `arrow`).

use crate::math::{rng, Mat4, Rng};
use crate::mesh::{Block, Builder, FaceMeta};

pub const E: f32 = 1e-9;

pub type P2 = (f32, f32);

// ================================================================= 2-D polygon tools (convex, CCW)
pub fn half(p: &[P2], a: P2, b: P2, inside: bool) -> Vec<P2> {
    let sg = if inside { 1.0f32 } else { -1.0f32 };
    let nx = -(b.1 - a.1) * sg;
    let ny = (b.0 - a.0) * sg;
    let n = p.len();
    if n == 0 {
        return Vec::new();
    }
    let d: Vec<f32> = p
        .iter()
        .map(|q| (q.0 - a.0) * nx + (q.1 - a.1) * ny)
        .collect();
    let mut out = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        if d[i] >= -E {
            out.push(p[i]);
        }
        if (d[i] > E && d[j] < -E) || (d[i] < -E && d[j] > E) {
            let t = d[i] / (d[i] - d[j]);
            out.push((
                p[i].0 + t * (p[j].0 - p[i].0),
                p[i].1 + t * (p[j].1 - p[i].1),
            ));
        }
    }
    if out.len() > 2 {
        out
    } else {
        Vec::new()
    }
}

pub fn area(p: &[P2]) -> f32 {
    let n = p.len();
    if n == 0 {
        return 0.0;
    }
    let mut s = 0.0f32;
    for i in 0..n {
        let j = (i + 1) % n;
        s += p[i].0 * p[j].1 - p[j].0 * p[i].1;
    }
    0.5 * s
}

pub fn ccw(p: &[P2]) -> Vec<P2> {
    let mut v: Vec<P2> = p.to_vec();
    if area(&v) > 0.0 {
        v
    } else {
        v.reverse();
        v
    }
}

pub fn inter(p: &[P2], c: &[P2]) -> Vec<P2> {
    let mut cur = p.to_vec();
    for i in 0..c.len() {
        cur = half(&cur, c[i], c[(i + 1) % c.len()], true);
        if cur.is_empty() {
            return Vec::new();
        }
    }
    cur
}

pub fn minus(p: &[P2], h: &[P2]) -> Vec<Vec<P2>> {
    let mut out = Vec::new();
    let mut cur = p.to_vec();
    for i in 0..h.len() {
        let a = h[i];
        let b = h[(i + 1) % h.len()];
        let o = half(&cur, a, b, false);
        if !o.is_empty() && area(&o).abs() > 1e-4 {
            out.push(o);
        }
        cur = half(&cur, a, b, true);
        if cur.is_empty() {
            break;
        }
    }
    out
}

pub fn bb(p: &[P2]) -> (f32, f32, f32, f32) {
    let mut x0 = f32::MAX;
    let mut y0 = f32::MAX;
    let mut x1 = f32::MIN;
    let mut y1 = f32::MIN;
    for &(x, y) in p {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    if p.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    (x0, y0, x1, y1)
}

pub fn hit(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

pub fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<P2> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// `rounded(P, radii, n=10)` — arredonda cantos do polígono (raio por vértice).
pub fn rounded(poly: &[P2], radii: &[f32], n: usize) -> Vec<P2> {
    let mut out = Vec::new();
    let m = poly.len();
    for i in 0..m {
        let r = radii[i];
        if r == 0.0 {
            out.push(poly[i]);
            continue;
        }
        let p = [poly[i].0, poly[i].1];
        let prev = poly[(i + m - 1) % m];
        let next = poly[(i + 1) % m];
        let mut a = [prev.0 - p[0], prev.1 - p[1]];
        let mut b = [next.0 - p[0], next.1 - p[1]];
        let la = (a[0] * a[0] + a[1] * a[1]).sqrt().max(1e-12);
        let lb = (b[0] * b[0] + b[1] * b[1]).sqrt().max(1e-12);
        a = [a[0] / la, a[1] / la];
        b = [b[0] / lb, b[1] / lb];
        let dotv = (a[0] * b[0] + a[1] * b[1]).clamp(-1.0, 1.0);
        let h = dotv.acos() / 2.0;
        if h.sin().abs() < 1e-6 || h.tan().abs() < 1e-6 {
            out.push(poly[i]);
            continue;
        }
        let d = r / h.tan();
        let mut bis = [a[0] + b[0], a[1] + b[1]];
        let bl = (bis[0] * bis[0] + bis[1] * bis[1]).sqrt();
        if bl < 1e-9 {
            out.push(poly[i]);
            continue;
        }
        bis = [bis[0] / bl, bis[1] / bl];
        let c = [p[0] + bis[0] * r / h.sin(), p[1] + bis[1] * r / h.sin()];
        let s = [p[0] + a[0] * d - c[0], p[1] + a[1] * d - c[1]];
        let e = [p[0] + b[0] * d - c[0], p[1] + b[1] * d - c[1]];
        let t0 = s[1].atan2(s[0]);
        let dt = (e[1].atan2(e[0]) - t0 + std::f32::consts::PI)
            .rem_euclid(2.0 * std::f32::consts::PI)
            - std::f32::consts::PI;
        for k in 0..=n {
            let ang = t0 + dt * k as f32 / n as f32;
            out.push((c[0] + r * ang.cos(), c[1] + r * ang.sin()));
        }
    }
    out
}

pub fn in_poly(p: &[P2], x: f32, y: f32) -> bool {
    let n = p.len();
    if n == 0 {
        return false;
    }
    for i in 0..n {
        let a = p[i];
        let b = p[(i + 1) % n];
        if (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) < -1e-6 {
            return false;
        }
    }
    true
}

pub fn arange(a: f64, b: f64, step: f64) -> Vec<f32> {
    if step == 0.0 {
        return Vec::new();
    }
    let n = ((b - a) / step).ceil();
    if !(n > 0.0) {
        return Vec::new();
    }
    let n = n as i64;
    (0..n).map(|i| (a + i as f64 * step) as f32).collect()
}

pub fn linspace(a: f32, b: f32, n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![a];
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / (n - 1) as f64;
        let v = if i == n - 1 {
            b as f64
        } else {
            a as f64 + (b as f64 - a as f64) * t
        };
        out.push(v as f32);
    }
    out
}

// ================================================================= Flat
struct FlatPoly {
    v: Vec<[f32; 3]>,
    uv: Vec<P2>,
    rnd: f32,
}

struct FlatGroup {
    mat: String,
    k: usize,
    polys: Vec<FlatPoly>,
}

/// Port de `class Flat`: acumula milhares de polígonos planos por material com um rnd por
/// polígono e emite blocos vetorizados (`out(mb)`).
pub struct Flat {
    groups: Vec<FlatGroup>,
    index: std::collections::HashMap<(String, usize), usize>,
    pub r: Rng,
    pub k: i32,
}

impl Flat {
    pub fn new(seed: &str) -> Self {
        Flat {
            groups: Vec::new(),
            index: std::collections::HashMap::new(),
            r: rng(seed),
            k: 0,
        }
    }

    pub fn poly_list(
        &mut self,
        p: &[P2],
        zs: Vec<f32>,
        mat: &str,
        rnd: Option<f32>,
        uv: Option<Vec<P2>>,
    ) -> &mut Self {
        let n = p.len().min(zs.len());
        let v: Vec<[f32; 3]> = (0..n).map(|i| [p[i].0, p[i].1, zs[i]]).collect();
        let u: Vec<P2> = match uv {
            Some(u) => u,
            None => p.iter().map(|&(x, y)| (x, y)).collect(),
        };
        let r = rnd.unwrap_or_else(|| self.r.random());
        let key = (mat.to_string(), p.len());
        let gi = match self.index.get(&key) {
            Some(&i) => i,
            None => {
                let i = self.groups.len();
                self.groups.push(FlatGroup {
                    mat: mat.to_string(),
                    k: p.len(),
                    polys: Vec::new(),
                });
                self.index.insert(key, i);
                i
            }
        };
        self.groups[gi].polys.push(FlatPoly { v, uv: u, rnd: r });
        self
    }

    pub fn poly(
        &mut self,
        p: &[P2],
        z: f32,
        mat: &str,
        rnd: Option<f32>,
        uv: Option<Vec<P2>>,
    ) -> &mut Self {
        let zs = vec![z; p.len()];
        self.poly_list(p, zs, mat, rnd, uv)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn rect(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        z: f32,
        mat: &str,
        rnd: Option<f32>,
        swap: bool,
        m: Option<Mat4>,
    ) -> &mut Self {
        let mnx = x0.min(x1);
        let mny = y0.min(y1);
        let mxx = x0.max(x1);
        let mxy = y0.max(y1);
        let p0 = rect(mnx, mny, mxx, mxy);
        let u: Vec<P2> = if swap {
            p0.iter().map(|q| (q.1, q.0)).collect()
        } else {
            p0.clone()
        };
        let p: Vec<P2> = if let Some(mm) = m {
            p0.iter()
                .map(|q| {
                    (
                        mm.0[0] * q.0 + mm.0[1] * q.1 + mm.0[3],
                        mm.0[4] * q.0 + mm.0[5] * q.1 + mm.0[7],
                    )
                })
                .collect()
        } else {
            p0
        };
        self.poly(&p, z, mat, rnd, Some(u))
    }

    pub fn lift(&mut self, base: f32, step: f32) -> f32 {
        self.k += 1;
        base + (self.k % 12) as f32 * step
    }

    pub fn poly_grad(pts: &[P2]) -> Vec<P2> {
        let n = pts.len();
        let mut d = vec![(0.0f32, 0.0f32); n];
        if n < 2 {
            return d;
        }
        d[0] = (pts[1].0 - pts[0].0, pts[1].1 - pts[0].1);
        d[n - 1] = (pts[n - 1].0 - pts[n - 2].0, pts[n - 1].1 - pts[n - 2].1);
        for i in 1..n - 1 {
            d[i] = (
                (pts[i + 1].0 - pts[i - 1].0) * 0.5,
                (pts[i + 1].1 - pts[i - 1].1) * 0.5,
            );
        }
        for v in &mut d {
            let l = (v.0 * v.0 + v.1 * v.1).sqrt() + 1e-12;
            v.0 /= l;
            v.1 /= l;
        }
        d
    }

    pub fn ribbon_widths(
        &mut self,
        pts: &[P2],
        widths: &[f32],
        z: f32,
        mat: &str,
        rnd: Option<f32>,
    ) -> &mut Self {
        let n = pts.len();
        if n < 2 {
            return self;
        }
        let d = Self::poly_grad(pts);
        let mut a = Vec::with_capacity(n);
        let mut b = Vec::with_capacity(n);
        for i in 0..n {
            let w = if widths.len() == 1 {
                widths[0]
            } else {
                widths[i]
            } / 2.0;
            let nx = -d[i].1 * w;
            let ny = d[i].0 * w;
            a.push((pts[i].0 + nx, pts[i].1 + ny));
            b.push((pts[i].0 - nx, pts[i].1 - ny));
        }
        let rr = rnd.unwrap_or_else(|| self.r.random());
        for i in 0..n - 1 {
            self.poly(&[b[i], b[i + 1], a[i + 1], a[i]], z, mat, Some(rr), None);
        }
        self
    }

    pub fn ribbon(&mut self, pts: &[P2], w: f32, z: f32, mat: &str, rnd: Option<f32>) -> &mut Self {
        let widths = [w];
        self.ribbon_widths(pts, &widths, z, mat, rnd)
    }

    /// `Flat.out(mb)`: emite um bloco por grupo `(mat, len(P))` na ordem de inserção, com
    /// winding corrigido (normal +Z) e rnd por face.
    pub fn out(&mut self, mb: &mut Builder) {
        for g in &self.groups {
            if g.polys.is_empty() {
                continue;
            }
            let k = g.k;
            let mut verts: Vec<[f32; 3]> = Vec::new();
            let mut faces: Vec<Vec<u32>> = Vec::with_capacity(g.polys.len());
            let mut uvs: Vec<Vec<[f32; 2]>> = Vec::with_capacity(g.polys.len());
            let mut meta: Vec<FaceMeta> = Vec::with_capacity(g.polys.len());
            for poly in &g.polys {
                let mut v = poly.v.clone();
                let mut u = poly.uv.clone();
                if v.len() >= 3 {
                    let e1 = [v[1][0] - v[0][0], v[1][1] - v[0][1], v[1][2] - v[0][2]];
                    let e2 = [v[2][0] - v[1][0], v[2][1] - v[1][1], v[2][2] - v[1][2]];
                    let nz = e1[0] * e2[1] - e1[1] * e2[0];
                    if nz < 0.0 {
                        v.reverse();
                        u.reverse();
                    }
                }
                let base = verts.len() as u32;
                verts.extend_from_slice(&v);
                faces.push((base..base + k as u32).collect());
                uvs.push(u.iter().map(|&(a, b)| [a, b]).collect());
                meta.push(FaceMeta {
                    mat: g.mat.clone(),
                    rnd: poly.rnd,
                    smooth: false,
                });
            }
            mb.blocks.push(Block {
                v: verts,
                f: faces,
                uv: Some(uvs),
                mat: String::new(),
                rnd: 0.0,
                smooth: false,
                meta: Some(meta),
            });
        }
    }
}

// ================================================================= tiles
#[derive(Clone, Copy, Debug)]
pub enum Z {
    C(f32),
    Fn(fn(f32, f32) -> f32),
    FnOff(fn(f32, f32) -> f32, f32),
}

impl Z {
    #[inline]
    pub fn at(&self, x: f32, y: f32) -> f32 {
        match *self {
            Z::C(v) => v,
            Z::Fn(f) => f(x, y),
            Z::FnOff(f, o) => f(x, y) + o,
        }
    }
    pub fn sub(self, d: f32) -> Z {
        match self {
            Z::C(v) => Z::C(v - d),
            Z::Fn(f) => Z::FnOff(f, -d),
            Z::FnOff(f, o) => Z::FnOff(f, o - d),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Swap {
    None,
    Rand,
    Fixed(bool),
}

pub struct TilesOpts<'a> {
    pub org: (f32, f32),
    pub holes: &'a [Vec<P2>],
    pub gap: f32,
    pub jit: f32,
    pub stagger: f32,
    pub swap: Swap,
    pub pick: Option<fn(i32, i32, f32) -> (&'static str, f32, bool)>,
}

impl<'a> Default for TilesOpts<'a> {
    fn default() -> Self {
        TilesOpts {
            org: (0.0, 0.0),
            holes: &[],
            gap: 0.012,
            jit: 0.0,
            stagger: 0.0,
            swap: Swap::None,
            pick: None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tiles(f: &mut Flat, region: &[P2], su: f32, sv: f32, z: Z, mat: &str, opts: TilesOpts) {
    let r_ = ccw(region);
    let (x0, y0, x1, y1) = bb(&r_);
    let hs: Vec<(Vec<P2>, (f32, f32, f32, f32))> = opts
        .holes
        .iter()
        .map(|h| {
            let hc = ccw(h);
            let hb = bb(&hc);
            (hc, hb)
        })
        .filter(|(_, hb)| hit(*hb, (x0, y0, x1, y1)))
        .collect();
    let g = opts.gap / 2.0;
    let j0 = ((y0 - opts.org.1) / sv).floor() as i64;
    let j1 = ((y1 - opts.org.1) / sv).ceil() as i64;
    for j in j0..j1 {
        let off = opts.org.0
            + if j.rem_euclid(2) == 1 {
                opts.stagger * su
            } else {
                0.0
            };
        let i0 = ((x0 - off) / su).floor() as i64;
        let i1 = ((x1 - off) / su).ceil() as i64;
        for i in i0..i1 {
            let a = off + i as f32 * su;
            let b = opts.org.1 + j as f32 * sv;
            let p = inter(&rect(a + g, b + g, a + su - g, b + sv - g), &r_);
            if p.is_empty() {
                continue;
            }
            let mut ps = vec![p];
            let bbx = (a, b, a + su, b + sv);
            for (h, hb) in &hs {
                if hit(*hb, bbx) {
                    let mut next = Vec::new();
                    for q in &ps {
                        next.extend(minus(q, h));
                    }
                    ps = next;
                }
            }
            let rn0 = f.r.random();
            let mut m = mat.to_string();
            let mut sw = match opts.swap {
                Swap::Rand => f.r.random() < 0.5,
                Swap::Fixed(v) => v,
                Swap::None => false,
            };
            let mut rn = rn0;
            if let Some(pk) = opts.pick {
                let (mm, rr, ss) = pk(i as i32, j as i32, rn);
                m = mm.to_string();
                rn = rr;
                sw = ss;
            }
            let tl = if opts.jit != 0.0 {
                [
                    f.r.normal(opts.jit),
                    f.r.normal(opts.jit),
                    f.r.normal(opts.jit),
                ]
            } else {
                [0.0, 0.0, 0.0]
            };
            for q in &ps {
                if area(q).abs() < 0.0015 {
                    continue;
                }
                let zs: Vec<f32> = q
                    .iter()
                    .map(|c| {
                        z.at(c.0, c.1)
                            + tl[0] * 0.4
                            + tl[1] * ((c.0 - a) / su - 0.5)
                            + tl[2] * ((c.1 - b) / sv - 0.5)
                    })
                    .collect();
                let uv = if sw {
                    Some(q.iter().map(|c| (c.1, c.0)).collect())
                } else {
                    None
                };
                f.poly_list(q, zs, &m, Some(rn), uv);
            }
        }
    }
}

// ================================================================= letters
pub fn arc(cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, n: usize) -> Vec<P2> {
    linspace(a0, a1, n)
        .into_iter()
        .map(|deg| {
            let t = deg.to_radians();
            (cx + rx * t.cos(), cy + ry * t.sin())
        })
        .collect()
}

/// `GL` — strokes de cada letra (em células .64 x 1).
pub fn gl_letter(ch: char) -> Vec<Vec<P2>> {
    let mut s;
    match ch {
        'B' => {
            let mut b2 = vec![(0.0, 1.0), (0.3, 1.0)];
            b2.extend(arc(0.3, 0.76, 0.3, 0.24, 90.0, -90.0, 8));
            b2.push((0.0, 0.52));
            let mut b3 = vec![(0.3, 0.52)];
            b3.extend(arc(0.32, 0.26, 0.34, 0.26, 90.0, -90.0, 8));
            b3.push((0.0, 0.0));
            vec![vec![(0.0, 0.0), (0.0, 1.0)], b2, b3]
        }
        'U' => {
            let mut u = vec![(0.0, 1.0), (0.0, 0.28)];
            u.extend(arc(0.32, 0.28, 0.32, 0.28, 180.0, 360.0, 8));
            u.push((0.64, 1.0));
            vec![u]
        }
        'S' => {
            s = arc(0.32, 0.74, 0.30, 0.26, 30.0, 270.0, 8);
            s.extend(arc(0.32, 0.25, 0.32, 0.25, 90.0, -150.0, 8));
            vec![s]
        }
        'O' => vec![arc(0.33, 0.5, 0.33, 0.5, 0.0, 360.0, 17)],
        'N' => vec![
            vec![(0.0, 0.0), (0.0, 1.0)],
            vec![(0.0, 1.0), (0.62, 0.0)],
            vec![(0.62, 0.0), (0.62, 1.0)],
        ],
        'L' => vec![vec![(0.0, 1.0), (0.0, 0.0)], vec![(0.0, 0.0), (0.55, 0.0)]],
        'Y' => vec![
            vec![(0.0, 1.0), (0.32, 0.48)],
            vec![(0.64, 1.0), (0.32, 0.48)],
            vec![(0.32, 0.5), (0.32, 0.0)],
        ],
        'T' => vec![
            vec![(0.0, 1.0), (0.64, 1.0)],
            vec![(0.32, 1.0), (0.32, 0.0)],
        ],
        'A' => vec![
            vec![(0.0, 0.0), (0.32, 1.0)],
            vec![(0.32, 1.0), (0.64, 0.0)],
            vec![(0.12, 0.34), (0.52, 0.34)],
        ],
        'X' => vec![vec![(0.0, 0.0), (0.64, 1.0)], vec![(0.0, 1.0), (0.64, 0.0)]],
        'I' => vec![vec![(0.05, 0.0), (0.05, 1.0)]],
        _ => Vec::new(),
    }
}

/// `word(F, s, x, y, w, h, stroke, z, mat, head=180)` — texto de rua centrado em x, base em y.
#[allow(clippy::too_many_arguments)]
pub fn word(
    f: &mut Flat,
    s: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    stroke: f32,
    z: f32,
    mat: &str,
    head: f32,
) {
    let adv = w * 1.42;
    let chars: Vec<char> = s.chars().collect();
    if chars.is_empty() {
        return;
    }
    let tot = adv * (chars.len() - 1) as f32 + w;
    let a = head.to_radians();
    let (c_, s_) = (a.cos(), a.sin());
    for (i, ch) in chars.into_iter().enumerate() {
        for st in gl_letter(ch) {
            let pts: Vec<P2> = st
                .iter()
                .map(|&(px, py)| {
                    let u = -tot / 2.0 + i as f32 * adv + px / 0.64 * w;
                    let v = py * h;
                    (x + c_ * u - s_ * v, y + s_ * u + c_ * v)
                })
                .collect();
            let zz = f.lift(z, 0.0003);
            f.ribbon(&pts, stroke, zz, mat, Some(0.55));
        }
    }
}

pub fn arrow(f: &mut Flat, x: f32, y: f32, head: f32, kind: &str, z: f32, mat: &str) {
    let m = Mat4::t(x, y, 0.0).mul(Mat4::r(head, 2));
    let tr = |a: f32, b: f32| -> P2 {
        (
            m.0[0] * a + m.0[1] * b + m.0[3],
            m.0[4] * a + m.0[5] * b + m.0[7],
        )
    };
    let quad = |f: &mut Flat, pts: &[(f32, f32)], z: f32, mat: &str, rnd: f32| {
        let p: Vec<P2> = pts.iter().map(|&(a, b)| tr(a, b)).collect();
        f.poly(&p, z, mat, Some(rnd), None);
    };
    quad(
        f,
        &[(-0.09, -1.6), (0.09, -1.6), (0.09, 0.5), (-0.09, 0.5)],
        z,
        mat,
        0.6,
    );
    if kind.contains('S') {
        quad(f, &[(-0.38, 0.5), (0.38, 0.5), (0.0, 1.7)], z, mat, 0.5);
    }
    for (s, k) in [(1.0f32, 'R'), (-1.0f32, 'L')] {
        if kind.contains(k) {
            quad(
                f,
                &[(0.0, -0.2), (s * 0.7, 0.18), (s * 0.7, 0.42), (0.0, 0.06)],
                z + 0.0004,
                mat,
                0.5,
            );
            quad(
                f,
                &[(s * 0.65, -0.12), (s * 1.35, 0.42), (s * 0.62, 0.78)],
                z,
                mat,
                0.5,
            );
        }
    }
}
