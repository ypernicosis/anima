//! Subconjunto fiel de `source/assets/kit_roof.py` usado por `backdrop.py`.
//!
//! `backdrop.py` chama `kit_roof.put(kind, coll, matrix, seed, **params)` em `prop()` para os
//! telhados. Como o módulo `assets/kit_roof.rs` do crate ainda é um stub, o porte fiel daqueles
//! kinds (e dos helpers de `kit_roof.py` que eles usam) vive aqui, privado de `backdrop.rs`,
//! preservando geometria, materiais, seeds, parâmetros e os rotores animados (`_spin`). Quando o
//! porte completo de `kit_roof.rs` substituir isto, basta trocar `Props::get` por uma chamada ao
//! módulo compartilhado.

use crate::math::*;
use crate::mesh::{Builder, Mesh};
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::Arc;

const DARK: &str = "interior_dark";
const GALV: &str = "metal_galv";
const RUST: &str = "metal_rust_dark";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PropParams {
    pub w: Option<f32>,
    pub d: Option<f32>,
    pub h: Option<f32>,
    pub r: Option<f32>,
    pub leg: Option<f32>,
    pub nx: Option<usize>,
    pub ny: Option<usize>,
    pub panels: Option<usize>,
    pub drums: Option<usize>,
}

impl PropParams {
    pub const fn new() -> Self {
        PropParams {
            w: None,
            d: None,
            h: None,
            r: None,
            leg: None,
            nx: None,
            ny: None,
            panels: None,
            drums: None,
        }
    }
    pub const fn w(mut self, v: f32) -> Self {
        self.w = Some(v);
        self
    }
    pub const fn d(mut self, v: f32) -> Self {
        self.d = Some(v);
        self
    }
    pub const fn h(mut self, v: f32) -> Self {
        self.h = Some(v);
        self
    }
    pub const fn r(mut self, v: f32) -> Self {
        self.r = Some(v);
        self
    }
    pub const fn leg(mut self, v: f32) -> Self {
        self.leg = Some(v);
        self
    }
    pub const fn nx(mut self, v: usize) -> Self {
        self.nx = Some(v);
        self
    }
    pub const fn ny(mut self, v: usize) -> Self {
        self.ny = Some(v);
        self
    }
    pub const fn panels(mut self, v: usize) -> Self {
        self.panels = Some(v);
        self
    }
    pub const fn drums(mut self, v: usize) -> Self {
        self.drums = Some(v);
        self
    }
}

#[derive(Clone)]
pub struct PropPart {
    pub mesh: Arc<Mesh>,
    pub local: Mat4,
    pub rotor: bool,
    /// (rpm com sinal, pás) do rotor animado (`_spin`)
    pub spin: Option<(f32, usize)>,
}

pub struct Props {
    cache: HashMap<String, Vec<PropPart>>,
}

impl Props {
    pub fn new() -> Props {
        Props {
            cache: HashMap::new(),
        }
    }
    pub fn get(&mut self, kind: &str, seed: u32, p: PropParams) -> Vec<PropPart> {
        let key = format!(
            "{kind}|{seed}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
            p.w.map(f32::to_bits),
            p.d.map(f32::to_bits),
            p.h.map(f32::to_bits),
            p.r.map(f32::to_bits),
            p.leg.map(f32::to_bits),
            p.nx,
            p.ny,
            p.panels,
            p.drums
        );
        if let Some(v) = self.cache.get(&key) {
            return v.clone();
        }
        let v = build_prop(kind, seed, p);
        self.cache.insert(key, v.clone());
        v
    }
}

fn build_prop(kind: &str, seed: u32, p: PropParams) -> Vec<PropPart> {
    let mut mb = Builder::new(&format!("kr_{kind}_{seed}"));
    let mut rr = rng(format!("{kind}{seed}"));
    let mut rot: Vec<(Arc<Mesh>, Mat4, (f32, usize))> = Vec::new();
    match kind {
        "rtu" => k_rtu(&mut mb, &mut rr, p, &mut rot),
        "condenser" => k_condenser(&mut mb, &mut rr, p, &mut rot),
        "vent_mushroom" => k_vent_mushroom(&mut mb, &mut rr, p),
        "vent_goose" => k_vent_goose(&mut mb, &mut rr, p),
        "vent_pipe" => k_vent_pipe(&mut mb, &mut rr, p),
        "turbine" => k_turbine(&mut mb, &mut rr, p, &mut rot),
        "hatch" => k_hatch(&mut mb, &mut rr, p),
        "exhaust_hood" => k_exhaust_hood(&mut mb, &mut rr, p),
        "skylight_ridge" => k_skylight_ridge(&mut mb, &mut rr, p),
        "skylight_pyramid" => k_skylight_pyramid(&mut mb, &mut rr, p),
        "ac_pad" => k_ac_pad(&mut mb, &mut rr, p),
        "chiller_bank" => k_chiller_bank(&mut mb, &mut rr, p, &mut rot),
        "fan" => k_fan(&mut mb, &mut rr, p, &mut rot),
        "cooling_tower" => k_cooling_tower(&mut mb, &mut rr, p, &mut rot),
        "lattice_mast" => k_lattice_mast(&mut mb, &mut rr, p),
        "whips" => k_whips(&mut mb, &mut rr, p),
        "tank_wood" => k_tank_wood(&mut mb, &mut rr, p),
        _ => return Vec::new(),
    }
    let mut out = Vec::new();
    if !mb.blocks.is_empty() {
        out.push(PropPart {
            mesh: Arc::new(mb.mesh(&format!("KR_{kind}_{seed}_body"))),
            local: Mat4::IDENTITY,
            rotor: false,
            spin: None,
        });
    }
    for (i, (mesh, local, spin)) in rot.into_iter().enumerate() {
        out.push(PropPart {
            mesh,
            local,
            rotor: true,
            spin: Some(spin),
        });
        let _ = i;
    }
    out
}

// ================================================================ helpers (kit_roof.py)
fn vec2(a: [f32; 2]) -> V3 {
    [a[0], a[1], 0.0]
}

fn unit(v: V3) -> V3 {
    let l = len(v).max(1e-9);
    mul(v, 1.0 / l)
}

fn p_deg(ang: f32, r: f32, z: f32) -> V3 {
    let a = ang.to_radians();
    [r * a.cos(), r * a.sin(), z]
}

fn q_deg(ang: f32, r: f32) -> [f32; 2] {
    let a = ang.to_radians();
    [r * a.cos(), r * a.sin()]
}

fn facing(p: V3, n: V3, spin: f32) -> Mat4 {
    let (m, _) = crate::math::frame(p, add(p, n), [0.0, 0.0, 1.0]);
    if spin != 0.0 {
        m.mul(Mat4::r(spin, 2))
    } else {
        m
    }
}

fn lathe(
    mb: &mut Builder,
    prof: &[(f32, f32)],
    mat: &str,
    seg: usize,
    m: Option<Mat4>,
    rnd: Option<f32>,
    a0: f32,
    a1: f32,
    smooth: bool,
) {
    let rnd = rnd.unwrap_or_else(|| mb.rng.random());
    let full = a1 - a0 >= 359.9;
    let n = seg + if full { 0 } else { 1 };
    let mut c: Vec<[f32; 2]> = Vec::with_capacity(n);
    for i in 0..n {
        let a = (a0 + i as f32 * (a1 - a0) / seg as f32).to_radians();
        c.push([a.cos(), a.sin()]);
    }
    let mut s = 0.0f32;
    for pair in prof.windows(2) {
        let (ra, za) = pair[0];
        let (rb, zb) = pair[1];
        let l = (rb - ra).hypot(zb - za);
        if l < 1e-6 {
            continue;
        }
        let mut verts: Vec<V3> = Vec::with_capacity(2 * n);
        for q in &c {
            verts.push([q[0] * ra, q[1] * ra, za]);
        }
        for q in &c {
            verts.push([q[0] * rb, q[1] * rb, zb]);
        }
        let w = (a1 - a0).to_radians() / seg as f32 * ra.max(rb);
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity(seg);
        let mut uvs: Vec<Vec<[f32; 2]>> = Vec::with_capacity(seg);
        for i in 0..seg {
            let j = if full { (i + 1) % n } else { i + 1 };
            if ra < 1e-6 {
                faces.push(vec![i as u32, (j + n) as u32, (i + n) as u32]);
                uvs.push(vec![
                    [0.5 * w + i as f32 * w, s],
                    [w + i as f32 * w, s + l],
                    [0.0 + i as f32 * w, s + l],
                ]);
            } else if rb < 1e-6 {
                faces.push(vec![i as u32, j as u32, (i + n) as u32]);
                uvs.push(vec![
                    [0.0 + i as f32 * w, s],
                    [w + i as f32 * w, s],
                    [0.5 * w + i as f32 * w, s + l],
                ]);
            } else {
                faces.push(vec![i as u32, j as u32, (j + n) as u32, (i + n) as u32]);
                uvs.push(vec![
                    [0.0 + i as f32 * w, s],
                    [w + i as f32 * w, s],
                    [w + i as f32 * w, s + l],
                    [0.0 + i as f32 * w, s + l],
                ]);
            }
        }
        s += l;
        if let Some(mm) = m {
            for p in &mut verts {
                *p = mm.point(*p);
            }
        }
        mb.add(verts, faces, mat, Some(uvs), Some(rnd), smooth);
    }
}

fn torus(
    mb: &mut Builder,
    c: V3,
    big_r: f32,
    r: f32,
    mat: &str,
    seg: usize,
    rs: usize,
    m: Option<Mat4>,
    rnd: Option<f32>,
) {
    let mut verts: Vec<V3> = Vec::with_capacity(seg * rs);
    for i in 0..seg {
        let a = i as f32 * 2.0 * PI / seg as f32;
        for j in 0..rs {
            let b = j as f32 * 2.0 * PI / rs as f32;
            let rad = big_r + r * b.cos();
            verts.push([rad * a.cos(), rad * a.sin(), r * b.sin()]);
        }
    }
    let mut faces: Vec<Vec<u32>> = Vec::with_capacity(seg * rs);
    for i in 0..seg {
        for j in 0..rs {
            let i2 = (i + 1) % seg;
            let j2 = (j + 1) % rs;
            faces.push(vec![
                (i * rs + j) as u32,
                (i2 * rs + j) as u32,
                (i2 * rs + j2) as u32,
                (i * rs + j2) as u32,
            ]);
        }
    }
    let mm = Mat4::tv(c).mul(m.unwrap_or(Mat4::IDENTITY));
    for p in &mut verts {
        *p = mm.point(*p);
    }
    mb.add(verts, faces, mat, None, rnd, true);
}

fn blob(
    mb: &mut Builder,
    c: V3,
    rad: [f32; 3],
    mat: &str,
    rr: &mut Rng,
    n: usize,
    jit: f32,
    flat: Option<f32>,
    rnd: Option<f32>,
) {
    let ts = linspace_local(0.0, PI, n / 2 + 2);
    let t: Vec<f32> = ts[1..ts.len() - 1].to_vec();
    let mut v: Vec<V3> = Vec::new();
    v.push([0.0, 0.0, -1.0]);
    for &pp in &t {
        for k in 0..n {
            let q = k as f32 * 2.0 * PI / n as f32;
            v.push([pp.sin() * q.cos(), pp.sin() * q.sin(), -pp.cos()]);
        }
    }
    v.push([0.0, 0.0, 1.0]);
    for p in &mut v {
        let j = 1.0 + rr.uniform(-jit, jit);
        for k in 0..3 {
            p[k] = p[k] * j * rad[k];
        }
        if let Some(f) = flat {
            p[2] = p[2].max(f);
        }
        p[0] += c[0];
        p[1] += c[1];
        p[2] += c[2];
    }
    let k = t.len();
    let rnd = rnd.unwrap_or_else(|| mb.rng.random());
    let mut f4: Vec<Vec<u32>> = Vec::new();
    for q in 0..k.saturating_sub(1) {
        for i in 0..n {
            let j = (i + 1) % n;
            let a = 1 + q * n + i;
            let b = 1 + q * n + j;
            let cc = 1 + (q + 1) * n + j;
            let d = 1 + (q + 1) * n + i;
            f4.push(vec![a as u32, b as u32, cc as u32, d as u32]);
        }
    }
    if !f4.is_empty() {
        mb.add(v.clone(), f4, mat, None, Some(rnd), true);
    }
    let e = v.len() - 1;
    let mut f3: Vec<Vec<u32>> = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        f3.push(vec![0, (1 + j) as u32, (1 + i) as u32]);
        f3.push(vec![
            e as u32,
            (1 + (k - 1) * n + i) as u32,
            (1 + (k - 1) * n + j) as u32,
        ]);
    }
    mb.add(v, f3, mat, None, Some(rnd), true);
}

fn linspace_local(a: f32, b: f32, n: usize) -> Vec<f32> {
    if n <= 1 {
        return vec![a];
    }
    (0..n)
        .map(|i| a + (b - a) * i as f32 / (n - 1) as f32)
        .collect()
}

fn bolt_builder(r: f32, h: f32, mat: &str) -> Builder {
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
    let mut verts: Vec<V3> = Vec::with_capacity(6);
    for k in 0..6 {
        let a = k as f32 * PI / 3.0;
        verts.push([a.cos() * r, a.sin() * r, h]);
    }
    b.add(
        verts,
        vec![(0..6).collect::<Vec<u32>>()],
        mat,
        None,
        None,
        false,
    );
    b
}

fn bolts(mb: &mut Builder, pts: &[V3], normal: V3, r: f32, mat: &str, h: Option<f32>) {
    let h = h.unwrap_or(r * 0.9);
    let bb = bolt_builder(r, h, mat);
    let mats: Vec<Mat4> = pts.iter().map(|&p| facing(p, normal, 0.0)).collect();
    mb.stamp_mb(&bb, &mats, true);
}

fn face_frame(o: V3, u: V3, v: V3) -> (Mat4, f32, f32) {
    let lu = len(u).max(1e-9);
    let lv = len(v).max(1e-9);
    let x = mul(u, 1.0 / lu);
    let y = mul(v, 1.0 / lv);
    let z = cross(x, y);
    (
        Mat4([
            x[0], y[0], z[0], o[0], x[1], y[1], z[1], o[1], x[2], y[2], z[2], o[2], 0.0, 0.0, 0.0,
            1.0,
        ]),
        lu,
        lv,
    )
}

fn bf(lo: V3, hi: V3, s: char) -> (Mat4, f32, f32) {
    let (a, b, c) = (lo[0], lo[1], lo[2]);
    let (d, e, f) = (hi[0], hi[1], hi[2]);
    match s {
        'y' => face_frame([a, b, c], [d - a, 0.0, 0.0], [0.0, 0.0, f - c]),
        'Y' => face_frame([d, e, c], [a - d, 0.0, 0.0], [0.0, 0.0, f - c]),
        'X' => face_frame([d, b, c], [0.0, e - b, 0.0], [0.0, 0.0, f - c]),
        'x' => face_frame([a, e, c], [0.0, b - e, 0.0], [0.0, 0.0, f - c]),
        _ => face_frame([a, b, f], [d - a, 0.0, 0.0], [0.0, e - b, 0.0]),
    }
}

fn panels(
    mb: &mut Builder,
    f: (Mat4, f32, f32),
    nu: usize,
    nv: usize,
    mat: &str,
    gap: f32,
    th: f32,
    bevel: f32,
    screws: bool,
    edge: f32,
    jit: f32,
    drop: f32,
    mat2: Option<&str>,
) {
    let (fm, lu, lv) = f;
    let us = linspace_local(edge, lu - edge, nu + 1);
    let vs = linspace_local(edge, lv - edge, nv + 1);
    let mut pts: Vec<V3> = Vec::new();
    for i in 0..nu {
        for j in 0..nv {
            let a = us[i] + gap / 2.0;
            let b = us[i + 1] - gap / 2.0;
            let c = vs[j] + gap / 2.0;
            let d = vs[j + 1] - gap / 2.0;
            let t = th + mb.rng.uniform(-jit, jit);
            let mt = if mat2.is_some() && drop > 0.0 && mb.rng.random() < drop {
                mat2.unwrap()
            } else {
                mat
            };
            mb.boxm(
                [a, c, -0.01],
                [b, d, t],
                mt,
                bevel,
                Some(fm),
                None,
                if bevel > 0.0 { "" } else { "z" },
            );
            if screws {
                let q = 0.035;
                let ny = ((2.0f32).max((d - c) / 0.45) as i32 + 1) as usize;
                let yy = linspace_local(c + q, d - q, ny);
                for &x in &[a + q, b - q] {
                    for &y in &yy {
                        pts.push(fm.point([x, y, t]));
                    }
                }
            }
        }
    }
    if screws && !pts.is_empty() {
        let bb = bolt_builder(0.011, 0.007, mat);
        let mats: Vec<Mat4> = pts.iter().map(|&p| fm.mul(Mat4::tv(p))).collect();
        mb.stamp_mb(&bb, &mats, true);
    }
}

fn louvre(
    mb: &mut Builder,
    f: (Mat4, f32, f32),
    n: usize,
    mat: &str,
    depth: f32,
    th: f32,
    ang: f32,
    back: bool,
    back_d: f32,
    vert: bool,
    broken: f32,
) {
    let (fm, lu, lv) = f;
    let (l, h) = if vert { (lv, lu) } else { (lu, lv) };
    let mut sub = Builder::new("slat");
    sub.boxm(
        [0.0, -depth / 2.0, -th / 2.0],
        [l, depth / 2.0, th / 2.0],
        mat,
        0.0,
        None,
        None,
        "",
    );
    sub.boxm(
        [0.0, depth / 2.0 - 0.012, th / 2.0],
        [l, depth / 2.0, th / 2.0 + 0.018],
        mat,
        0.0,
        None,
        None,
        "",
    );
    let mut ms: Vec<Mat4> = Vec::with_capacity(n);
    for k in 0..n {
        let t = (k as f32 + 0.5) / n as f32 * h;
        let brk = mb.rng.random() < broken;
        let mut a = ang + mb.rng.normal(0.5);
        if brk {
            a += mb.rng.uniform(-18.0, 18.0);
        }
        let (c, s) = (a.to_radians().cos(), a.to_radians().sin());
        let mut m = Mat4::IDENTITY;
        if vert {
            m.0[0] = 0.0;
            m.0[1] = 1.0;
            m.0[2] = 0.0;
            m.0[3] = 0.0;
            m.0[4] = -s;
            m.0[5] = 0.0;
            m.0[6] = c;
            m.0[7] = 0.0;
            m.0[8] = c;
            m.0[9] = 0.0;
            m.0[10] = s;
            m.0[11] = 0.0;
            m.0[12] = t;
            m.0[13] = 0.0;
            m.0[14] = -depth * 0.42;
            m.0[15] = 1.0;
        } else {
            m.0[0] = 1.0;
            m.0[1] = 0.0;
            m.0[2] = 0.0;
            m.0[3] = 0.0;
            m.0[4] = 0.0;
            m.0[5] = -s;
            m.0[6] = c;
            m.0[7] = 0.0;
            m.0[8] = 0.0;
            m.0[9] = -c;
            m.0[10] = -s;
            m.0[11] = 0.0;
            m.0[12] = 0.0;
            m.0[13] = t;
            m.0[14] = -depth * 0.42;
            m.0[15] = 1.0;
        }
        ms.push(fm.mul(m));
    }
    mb.stamp_mb(&sub, &ms, true);
    if back {
        let pts = [(0.0f32, 0.0f32), (lu, 0.0), (lu, lv), (0.0, lv)];
        let p: Vec<V3> = pts
            .iter()
            .map(|&(x, y)| fm.point([x, y, -back_d]))
            .collect();
        mb.quad(p[0], p[1], p[2], p[3], DARK, None, None);
    }
}

fn frame_rect(
    mb: &mut Builder,
    f: (Mat4, f32, f32),
    w: f32,
    mat: &str,
    th: f32,
    bevel: f32,
    back: f32,
) {
    let (fm, lu, lv) = f;
    for (lo, hi) in [
        ((0.0f32, 0.0f32), (lu, w)),
        ((0.0, lv - w), (lu, lv)),
        ((0.0, w), (w, lv - w)),
        ((lu - w, w), (lu, lv - w)),
    ] {
        mb.boxm(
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

fn handle(mb: &mut Builder, f: Mat4, u: f32, v: f32, l: f32, mat: &str, vert: bool) {
    let (a, b) = if vert {
        ((u, v - l / 2.0), (u, v + l / 2.0))
    } else {
        ((u - l / 2.0, v), (u + l / 2.0, v))
    };
    let pts = [
        f.point([a.0, a.1, 0.0]),
        f.point([a.0, a.1, 0.05]),
        f.point([b.0, b.1, 0.05]),
        f.point([b.0, b.1, 0.0]),
    ];
    mb.tube(&pts, 0.009, mat, 6, Some(0.02), true, None);
}

fn door(
    mb: &mut Builder,
    f: Mat4,
    u: f32,
    v: f32,
    w: f32,
    h: f32,
    mat: &str,
    hinge: bool,
    louvre_: bool,
    frame_mat: Option<&str>,
) {
    mb.boxm(
        [u - 0.05, v - 0.05, -0.01],
        [u + w + 0.05, v + h + 0.05, 0.028],
        frame_mat.unwrap_or(mat),
        0.006,
        Some(f),
        None,
        "",
    );
    mb.boxm(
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
            let a = f.point([u - 0.012, v + h * t - 0.06, 0.05]);
            let b = f.point([u - 0.012, v + h * t + 0.06, 0.05]);
            mb.cyl(a, b, 0.014, "metal_dark", 6, None, true, None, true);
        }
    }
    handle(mb, f, u + w - 0.09, v + h * 0.48, 0.16, "metal_dark", true);
    let f2 = f.mul(Mat4::t(0.0, 0.0, 0.05));
    if louvre_ {
        louvre(
            mb,
            (
                f2.mul(Mat4::t(u + w * 0.2, v + h * 0.62, 0.004)),
                w * 0.6,
                h * 0.25,
            ),
            7,
            "metal_dark",
            0.05,
            0.006,
            40.0,
            true,
            0.002,
            false,
            0.0,
        );
    }
}

fn placard(mb: &mut Builder, f: Mat4, u: f32, v: f32, w: f32, h: f32, mat: &str) {
    mb.boxm(
        [u, v, 0.0],
        [u + w, v + h, 0.006],
        mat,
        0.0,
        Some(f),
        None,
        "",
    );
}

fn flange(mb: &mut Builder, p: V3, n: V3, r: f32, mat: &str, t: f32, seg: usize, nb: usize) {
    let n = unit(n);
    let m = facing(p, n, 0.0);
    lathe(
        mb,
        &[(0.0, -t), (r * 1.65, -t), (r * 1.65, t), (0.0, t)],
        mat,
        seg,
        Some(m),
        None,
        0.0,
        360.0,
        true,
    );
    let mut q1 = Vec::with_capacity(nb);
    let mut q2 = Vec::with_capacity(nb);
    for k in 0..nb {
        let a = k as f32 * 2.0 * PI / nb as f32;
        q1.push(m.point([a.cos() * r * 1.36, a.sin() * r * 1.36, t]));
        q2.push(m.point([a.cos() * r * 1.36, a.sin() * r * 1.36, -t]));
    }
    let br = (r * 0.13).max(0.008);
    bolts(mb, &q1, n, br, "metal_dark", None);
    bolts(
        mb,
        &q2,
        cross([0.0, 0.0, 1.0], [0.0, 0.0, 0.0]),
        br,
        "metal_dark",
        None,
    );
    // Python usa -n; refazemos com -n para manter a orientação dos parafusos.
    let _ = q2;
}

fn valve(mb: &mut Builder, p: V3, axis: V3, r: f32, mat: &str, wheel: &str, up: V3) {
    let d = unit(axis);
    let u = unit(up);
    let m = facing(p, d, 0.0);
    lathe(
        mb,
        &[
            (r * 1.05, -r * 1.9),
            (r * 1.5, -r),
            (r * 1.5, r),
            (r * 1.05, r * 1.9),
        ],
        mat,
        14,
        Some(m),
        None,
        0.0,
        360.0,
        true,
    );
    for s in [-1.0f32, 1.0] {
        flange(
            mb,
            add(p, mul(d, s * r * 2.1)),
            d,
            r,
            mat,
            (r * 0.18).max(0.01),
            14,
            6,
        );
    }
    mb.cyl(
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
    mb.cyl(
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
    let w = facing(add(p, mul(u, r * 4.8)), u, 0.0);
    torus(
        mb,
        w.point([0.0, 0.0, 0.0]),
        r * 1.75,
        r * 0.17,
        wheel,
        18,
        5,
        Some(w),
        None,
    );
    for k in 0..3 {
        let e = w
            .mul(Mat4::r(k as f32 * 60.0, 2))
            .point([r * 1.75, 0.0, 0.0]);
        let g = w
            .mul(Mat4::r(k as f32 * 60.0, 2))
            .point([-r * 1.75, 0.0, 0.0]);
        mb.cyl(g, e, r * 0.13, wheel, 5, None, false, None, true);
    }
}

fn pipe(
    mb: &mut Builder,
    pts: &[V3],
    r: f32,
    mat: &str,
    seg: usize,
    joint: f32,
    bend: Option<f32>,
    insul: bool,
) {
    mb.tube(pts, r, mat, seg, bend, true, None);
    let b = bend.unwrap_or(2.5 * r);
    let mut ks: Vec<(V3, V3)> = Vec::new();
    for w in pts.windows(2) {
        let (a, c) = (w[0], w[1]);
        let l = len(sub(c, a));
        if l < 0.25 {
            continue;
        }
        let d = mul(sub(c, a), 1.0 / l);
        let n = (l / if insul { 1.0 } else { joint }) as usize;
        let mut ts = if l > 2.6 * b {
            vec![b * 1.05, l - b * 1.05]
        } else {
            vec![l / 2.0]
        };
        for k in 0..n {
            ts.push(l * (k as f32 + 1.0) / (n as f32 + 1.0));
        }
        for t in ts {
            ks.push((add(a, mul(d, t)), d));
        }
    }
    for (p, d) in ks {
        let w = if insul { 0.025 } else { r * 0.55 };
        mb.cyl(
            sub(p, mul(d, w)),
            add(p, mul(d, w)),
            if insul { r * 1.04 } else { r * 1.2 + 0.003 },
            if insul { "metal_alu" } else { mat },
            seg,
            None,
            true,
            None,
            true,
        );
    }
}

fn ladder(
    mb: &mut Builder,
    p0: V3,
    p1: V3,
    out: V3,
    mat: &str,
    w: f32,
    cage: bool,
    cage_z: f32,
    standoff: f32,
    ext: f32,
    brackets: bool,
) {
    let o = unit(out);
    let d = unit(sub(p1, p0));
    let l = len(sub(p1, p0));
    let s = unit(cross(d, o));
    for k in [-1.0f32, 1.0] {
        let a = add(p0, mul(s, k * w / 2.0));
        mb.beam(
            a,
            add(a, mul(d, l + ext)),
            0.012,
            0.055,
            mat,
            o,
            0.0,
            Some(0.5),
        );
        if ext > 0.0 {
            let e = add(a, mul(d, l + ext));
            mb.tube(
                &[
                    e,
                    add(e, mul(d, 0.12)),
                    add(sub(e, mul(o, 0.45)), mul(d, 0.12)),
                    sub(e, mul(o, 0.45)),
                ],
                0.017,
                mat,
                6,
                Some(0.12),
                true,
                None,
            );
        }
    }
    let n = (l / 0.3) as usize;
    let mut sub_mb = Builder::new("rung");
    sub_mb.cyl(
        [0.0, 0.0, -w / 2.0],
        [0.0, 0.0, w / 2.0],
        0.012,
        mat,
        6,
        None,
        false,
        None,
        true,
    );
    let (rm, _) = crate::math::frame([0.0, 0.0, 0.0], mul(s, -1.0), [0.0, 0.0, 1.0]);
    let mut ms: Vec<Mat4> = Vec::new();
    for k in 0..=n {
        let mut q = rm;
        q.0[3] = p0[0] + d[0] * (0.15 + k as f32 * (l - 0.2) / n.max(1) as f32);
        q.0[7] = p0[1] + d[1] * (0.15 + k as f32 * (l - 0.2) / n.max(1) as f32);
        q.0[11] = p0[2] + d[2] * (0.15 + k as f32 * (l - 0.2) / n.max(1) as f32);
        ms.push(q);
    }
    mb.stamp_mb(&sub_mb, &ms, true);
    if brackets {
        let mut t = 0.4f32;
        while t < l {
            for k in [-1.0f32, 1.0] {
                let a = add(add(p0, mul(d, t)), mul(s, k * w / 2.0));
                mb.beam(a, sub(a, mul(o, standoff)), 0.04, 0.012, mat, d, 0.0, None);
            }
            t += 1.8;
        }
    }
    if cage && l > cage_z + 0.6 {
        let mut z = cage_z;
        let r0 = 0.37f32;
        let an: Vec<f32> = linspace_local(-118.0, 118.0, 13);
        while z < l + ext + 0.05 {
            let mut pts: Vec<V3> = vec![sub(add(p0, mul(d, z)), mul(s, w / 2.0))];
            for &a in &an {
                let ar = a.to_radians();
                pts.push(add(
                    add(add(p0, mul(d, z)), mul(o, 0.36 + r0 * ar.cos())),
                    mul(s, r0 * ar.sin()),
                ));
            }
            pts.push(add(add(p0, mul(d, z)), mul(s, w / 2.0)));
            for ww in pts.windows(2) {
                let q = sub(ww[1], ww[0]);
                let up = if dot(q, o).abs() < 0.9 * len(q) { o } else { s };
                mb.beam(ww[0], ww[1], 0.045, 0.007, mat, up, 0.0, None);
            }
            z += 0.75;
        }
        for i in [0usize, 2, 4, 6, 8, 10, 12] {
            let ar = an[i].to_radians();
            let a = add(
                add(p0, mul(o, 0.36 + (r0 - 0.006) * ar.cos())),
                mul(s, (r0 - 0.006) * ar.sin()),
            );
            let up = add(mul(o, ar.cos()), mul(s, ar.sin()));
            let z0 = cage_z;
            let z1 = {
                let mut zz = cage_z;
                while zz + 0.75 < l + ext + 0.05 {
                    zz += 0.75;
                }
                zz
            };
            mb.beam(
                add(a, mul(d, z0)),
                add(a, mul(d, z1)),
                0.038,
                0.007,
                mat,
                up,
                0.0,
                None,
            );
        }
    }
}

fn rail(
    mb: &mut Builder,
    pts: &[V3],
    h: f32,
    mat: &str,
    r: f32,
    dp: f32,
    mid: usize,
    toe: bool,
    closed: bool,
    bars: f32,
    foot: bool,
) {
    let p: Vec<V3> = pts.to_vec();
    let mut q: Vec<V3> = p.clone();
    if closed {
        q.push(p[0]);
    }
    let up = [0.0, 0.0, 1.0];
    for k in 0..=mid {
        let z = h * (1.0 - k as f32 / (mid + 1) as f32);
        let mut lp: Vec<V3> = q.iter().map(|&v| add(v, mul(up, z))).collect();
        if closed {
            let s = add(mul(add(q[0], q[1]), 0.5), mul(up, z));
            lp.insert(0, s);
            let s2 = s;
            lp.push(s2);
        }
        mb.tube(
            &lp,
            r * if k == 0 { 1.0 } else { 0.85 },
            mat,
            8,
            Some(if k == 0 { 0.09 } else { 0.04 }),
            !closed,
            None,
        );
    }
    for w in q.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = len(sub(b, a));
        if l < 0.05 {
            continue;
        }
        let d = mul(sub(b, a), 1.0 / l);
        let n = ((l / dp).round() as i32).max(1) as usize;
        let cnt = if closed { n } else { n + 1 };
        for k in 0..cnt {
            let frac = k as f32 / n as f32;
            let off = if k > 0 && k < n {
                0.0
            } else if k == 0 {
                0.06
            } else {
                -0.06
            };
            let pp = add(add(a, mul(d, l * frac)), mul(d, off));
            mb.cyl(
                pp,
                add(pp, mul(up, h - r * 0.5)),
                r * 0.95,
                mat,
                8,
                None,
                false,
                None,
                true,
            );
            if foot {
                mb.cbox(
                    add(pp, mul(up, 0.006)),
                    [0.12, 0.12, 0.012],
                    mat,
                    0.0,
                    d[1].atan2(d[0]).to_degrees(),
                    None,
                    "",
                );
                lathe(
                    mb,
                    &[(r * 1.6, 0.01), (r * 1.6, 0.05), (r, 0.06)],
                    mat,
                    8,
                    Some(Mat4::tv(pp)),
                    None,
                    0.0,
                    360.0,
                    true,
                );
            }
        }
        if bars > 0.0 {
            let m = (l / bars) as usize;
            let mut sub = Builder::new("bar");
            sub.boxm(
                [-0.009, -0.009, 0.07],
                [0.009, 0.009, h - r],
                mat,
                0.0,
                None,
                None,
                "",
            );
            let ms: Vec<Mat4> = (0..m)
                .map(|k| Mat4::tv(add(a, mul(d, l * (k as f32 + 0.5) / m as f32))))
                .collect();
            mb.stamp_mb(&sub, &ms, true);
            mb.beam(
                add(a, mul(up, 0.08)),
                add(b, mul(up, 0.08)),
                0.03,
                0.02,
                mat,
                up,
                0.0,
                None,
            );
        }
        if toe {
            mb.beam(
                add(a, mul(up, 0.07)),
                add(b, mul(up, 0.07)),
                0.006,
                0.12,
                mat,
                up,
                0.0,
                None,
            );
        }
    }
}

fn xbrace(
    mb: &mut Builder,
    a: V3,
    b: V3,
    c: V3,
    d: V3,
    w: f32,
    mat: &str,
    rod: bool,
    gusset: bool,
    n: Option<V3>,
) {
    let n = n.unwrap_or_else(|| unit(cross(sub(b, a), sub(d, a))));
    for (i, &(p, q)) in [(a, c), (b, d)].iter().enumerate() {
        let o = mul(n, (0.5 - i as f32) * w * 0.5);
        if rod {
            mb.cyl(
                add(p, o),
                add(q, o),
                w / 2.0,
                mat,
                6,
                None,
                false,
                None,
                true,
            );
            let e = unit(sub(q, p));
            let t = add(add(p, mul(e, len(sub(q, p)) * 0.3)), o);
            mb.cyl(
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
            mb.angle(
                add(p, o),
                add(q, o),
                w,
                mat,
                0.008f32.max(w * 0.13),
                n,
                None,
            );
        }
    }
    if gusset {
        let g = (w * 2.6).max(0.16);
        let x = unit(sub(b, a));
        let y = unit(sub(d, a));
        let (fm, _, _) = face_frame(
            sub(sub(mul(add(a, c), 0.5), mul(x, g / 2.0)), mul(y, g / 2.0)),
            mul(x, g),
            mul(y, g),
        );
        mb.boxm(
            [0.0, 0.0, -0.006],
            [g, g, 0.006],
            mat,
            0.0,
            Some(fm),
            None,
            "",
        );
        for (p, sx, sy) in [
            (a, 1.0f32, 1.0f32),
            (b, -1.0, 1.0),
            (c, -1.0, -1.0),
            (d, 1.0, -1.0),
        ] {
            let mut v: Vec<V3> = vec![
                p,
                add(p, mul(x, sx * g * 1.3)),
                add(add(p, mul(x, sx * g * 1.3)), mul(y, sy * g * 0.35)),
                add(add(p, mul(x, sx * g * 0.35)), mul(y, sy * g * 1.3)),
                add(p, mul(y, sy * g * 1.3)),
            ]
            .iter()
            .map(|&vv| add(vv, mul(n, 0.008)))
            .collect();
            let front = v.clone();
            for k in 0..5 {
                let back = sub(front[k], mul(n, 0.016));
                v.push(back);
            }
            let mut f: Vec<u32> = (0..5).collect();
            if sx * sy < 0.0 {
                f.reverse();
            }
            mb.add(v.clone(), vec![f.clone()], mat, None, None, false);
            let rev: Vec<u32> = f.iter().rev().map(|&i| i + 5).collect();
            mb.add(v.clone(), vec![rev], mat, None, None, false);
            for k in 0..5 {
                let i = f[k];
                let j = f[(k + 1) % 5];
                mb.add(
                    v.clone(),
                    vec![vec![j, i, i + 5, j + 5]],
                    mat,
                    None,
                    None,
                    false,
                );
            }
        }
    }
}

fn foot(mb: &mut Builder, p: V3, mat: &str, s: f32, pad: f32, pad_mat: &str) -> f32 {
    let (x, y, z) = (p[0], p[1], p[2]);
    if pad > 0.0 {
        mb.boxm(
            [x - s * 0.7, y - s * 0.7, z - 0.02],
            [x + s * 0.7, y + s * 0.7, z + pad],
            pad_mat,
            0.03,
            None,
            None,
            "",
        );
    }
    mb.boxm(
        [x - s / 2.0, y - s / 2.0, z + pad],
        [x + s / 2.0, y + s / 2.0, z + pad + 0.025],
        mat,
        0.004,
        None,
        None,
        "",
    );
    let q = s * 0.36;
    let pts: Vec<V3> = [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .iter()
        .map(|&(a, b)| [x + a * q, y + b * q, z + pad + 0.025])
        .collect();
    bolts(mb, &pts, [0.0, 0.0, 1.0], 0.022, mat, Some(0.05));
    pad + 0.025
}

fn stand(
    mb: &mut Builder,
    half: f32,
    leg: f32,
    mat: &str,
    beam: f32,
    col: f32,
    joists: usize,
    style: &str,
    timber: bool,
) -> f32 {
    let c = [[-half, -half], [half, -half], [half, half], [-half, half]];
    let zt = leg - if joists > 0 { 0.14 } else { 0.0 };
    for &[x, y] in &c {
        let z0 = foot(mb, [x, y, 0.0], mat, 0.42, 0.16, "concrete_dirty");
        mb.ibeam(
            [x, y, z0],
            [x, y, zt - beam],
            col,
            col,
            mat,
            0.018,
            [0.0, 1.0, 0.0],
            None,
        );
        mb.boxm(
            [x - col * 0.7, y - col * 0.7, zt - beam - 0.02],
            [x + col * 0.7, y + col * 0.7, zt - beam],
            mat,
            0.0,
            None,
            None,
            "",
        );
    }
    let e = half + beam * 0.7;
    for s in [-1.0f32, 1.0] {
        mb.ibeam(
            [-e, s * half, zt - beam / 2.0],
            [e, s * half, zt - beam / 2.0],
            beam * 0.7,
            beam,
            mat,
            0.02,
            [0.0, 0.0, 1.0],
            None,
        );
        mb.ibeam(
            [s * half, -half + 0.08, zt - beam / 2.0 - 0.004],
            [s * half, half - 0.08, zt - beam / 2.0 - 0.004],
            beam * 0.7,
            beam,
            mat,
            0.02,
            [0.0, 0.0, 1.0],
            None,
        );
        for t in linspace_local(-0.8, 0.8, 5) {
            mb.boxm(
                [t * half - 0.006, s * half - beam * 0.33, zt - beam + 0.02],
                [t * half + 0.006, s * half + beam * 0.33, zt - 0.02],
                mat,
                0.0,
                None,
                None,
                "",
            );
        }
    }
    for k in 0..joists {
        let y = -half * 1.02 + 2.04 * half * k as f32 / (joists as f32 - 1.0).max(1.0);
        let l = half + 0.16 + mb.rng.uniform(-0.04, 0.06);
        if timber {
            mb.boxm(
                [-l, y - 0.06, zt],
                [l, y + 0.06, zt + 0.14],
                "kit_board",
                0.008,
                None,
                None,
                "",
            );
        } else {
            mb.ibeam(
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
    let (zl, zh) = (0.42f32, zt - beam - 0.05);
    for i in 0..4 {
        let a = c[i];
        let b = c[(i + 1) % 4];
        let nn = unit(vec2([(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]));
        let aa = add([a[0], a[1], zl], mul(nn, col * 0.55));
        let bb = add([b[0], b[1], zl], mul(nn, col * 0.55));
        let up = [0.0, 0.0, zh - zl];
        if zh - zl < 0.5 {
            continue;
        }
        if style == "v" {
            let m = add(mul(add(aa, bb), 0.5), up);
            for p in [aa, bb] {
                mb.ibeam(p, m, 0.11, 0.11, mat, 0.012, nn, None);
            }
            mb.beam(
                sub(sub(m, mul(nn, 0.01)), [0.0, 0.0, 0.14]),
                add(sub(m, mul(nn, 0.01)), [0.0, 0.0, 0.12]),
                0.5,
                0.02,
                mat,
                nn,
                0.0,
                None,
            );
        } else {
            xbrace(
                mb,
                aa,
                bb,
                add(bb, up),
                add(aa, up),
                0.075,
                mat,
                false,
                true,
                Some(nn),
            );
        }
        mb.angle(
            sub(aa, [0.0, 0.0, 0.02]),
            sub(bb, [0.0, 0.0, 0.02]),
            0.08,
            mat,
            0.01,
            nn,
            None,
        );
    }
    for s in [-1.0f32, 1.0] {
        mb.angle(
            [-half, -half * s, zt - beam * 0.9],
            [half, half * s, zt - beam * 0.9],
            0.07,
            mat,
            0.01,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    zt + if joists > 0 { 0.14 } else { 0.0 }
}

fn curb(mb: &mut Builder, w: f32, d: f32, h: f32, mat: &str) {
    mb.boxm(
        [-w / 2.0 - 0.22, -d / 2.0 - 0.22, -0.01],
        [w / 2.0 + 0.22, d / 2.0 + 0.22, 0.03],
        "roof_tar",
        0.012,
        None,
        None,
        "",
    );
    mb.boxm(
        [-w / 2.0, -d / 2.0, 0.0],
        [w / 2.0, d / 2.0, h],
        mat,
        0.012,
        None,
        None,
        "",
    );
    mb.boxm(
        [-w / 2.0 - 0.035, -d / 2.0 - 0.035, h - 0.06],
        [w / 2.0 + 0.035, d / 2.0 + 0.035, h],
        mat,
        0.01,
        None,
        None,
        "",
    );
}

fn glazed(
    mb: &mut Builder,
    quad: [V3; 4],
    nu: usize,
    nv: usize,
    mat_bar: &str,
    rr: &mut Rng,
    bar: f32,
) {
    let [a, b, c, d] = quad;
    let n = unit(cross(sub(b, a), sub(d, a)));
    let p = |u: f32, v: f32| -> V3 {
        add(
            mul(add(mul(a, 1.0 - u), mul(b, u)), 1.0 - v),
            mul(add(mul(d, 1.0 - u), mul(c, u)), v),
        )
    };
    for i in 0..nu {
        for j in 0..nv {
            let (u0, u1) = (i as f32 / nu as f32, (i + 1) as f32 / nu as f32);
            let (v0, v1) = (j as f32 / nv as f32, (j + 1) as f32 / nv as f32);
            let o = mul(n, rr.uniform(0.0, 0.004));
            mb.quad(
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
        let aa = p(i as f32 / nu as f32, 0.0);
        let bb = p(i as f32 / nu as f32, 1.0);
        if len(sub(bb, aa)) > 0.05 {
            mb.beam(
                add(aa, mul(n, 0.012)),
                add(bb, mul(n, 0.012)),
                bar,
                0.035,
                mat_bar,
                n,
                0.005,
                None,
            );
        }
    }
    for j in 0..=nv {
        let aa = p(0.0, j as f32 / nv as f32);
        let bb = p(1.0, j as f32 / nv as f32);
        if len(sub(bb, aa)) > 0.05 {
            mb.beam(
                add(aa, mul(n, 0.008)),
                add(bb, mul(n, 0.008)),
                bar * 0.8,
                0.03,
                mat_bar,
                n,
                0.0,
                None,
            );
        }
    }
}

// ================================================================ small props
fn k_vent_mushroom(mb: &mut Builder, rr: &mut Rng, p: PropParams) {
    let r = p.r.unwrap_or(0.35);
    let h = p.h.unwrap_or(0.7);
    let mat = GALV;
    mb.boxm(
        [-r, -r, -0.01],
        [r, r, 0.22],
        "metal_galv_dirty",
        0.015,
        None,
        None,
        "",
    );
    mb.boxm(
        [-r * 1.5, -r * 1.5, -0.01],
        [r * 1.5, r * 1.5, 0.025],
        "roof_tar",
        0.01,
        None,
        None,
        "",
    );
    lathe(
        mb,
        &[(r * 0.75, 0.2), (r * 0.62, 0.3), (r * 0.62, h * 0.7)],
        mat,
        24,
        None,
        None,
        0.0,
        360.0,
        true,
    );
    for k in 0..6 {
        mb.cyl(
            p_deg(k as f32 * 60.0, r * 0.66, h * 0.5),
            p_deg(k as f32 * 60.0, r * 0.9, h * 0.74),
            0.01,
            mat,
            5,
            None,
            true,
            None,
            true,
        );
    }
    lathe(
        mb,
        &[
            (0.0, h * 0.62),
            (r * 1.22, h * 0.60),
            (r * 1.28, h * 0.60),
            (r * 1.3, h * 0.68),
            (r * 1.1, h * 0.83),
            (r * 0.65, h * 0.95),
            (0.0, h),
        ],
        mat,
        28,
        None,
        None,
        0.0,
        360.0,
        true,
    );
    torus(
        mb,
        [0.0, 0.0, h * 0.62],
        r * 1.29,
        0.012,
        mat,
        28,
        5,
        None,
        None,
    );
    let pts: Vec<V3> = (0..6)
        .map(|k| p_deg(k as f32 * 60.0, r * 0.9, h * 0.89))
        .collect();
    bolts(mb, &pts, [0.0, 0.0, 1.0], 0.012, "metal_dark", None);
    let _ = rr;
}

fn k_vent_goose(mb: &mut Builder, rr: &mut Rng, p: PropParams) {
    let r = p.r.unwrap_or(0.16);
    let h = p.h.unwrap_or(1.0);
    let mat = GALV;
    lathe(
        mb,
        &[
            (r * 2.6, 0.0),
            (r * 2.6, 0.02),
            (r * 1.15, 0.1),
            (r * 1.15, 0.16),
            (r, 0.16),
        ],
        "metal_galv_dirty",
        18,
        None,
        None,
        0.0,
        360.0,
        true,
    );
    let b = r * 2.0;
    let mut pts: Vec<V3> = vec![[0.0, 0.0, 0.0], [0.0, 0.0, h]];
    for a in linspace_local(0.3, PI, 9) {
        pts.push([0.0, -b + b * a.cos(), h + b * a.sin()]);
    }
    pts.push([0.0, -2.0 * b, h - r * 1.2]);
    mb.tube(&pts, r, mat, 18, Some(0.01), true, None);
    for &k in &[1usize, 4, 7] {
        let pp = pts[k];
        let qq = pts[k + 1];
        let m = facing(pp, sub(qq, pp), 0.0);
        lathe(
            mb,
            &[
                (r, -0.018),
                (r * 1.06, -0.018),
                (r * 1.06, 0.018),
                (r, 0.018),
            ],
            mat,
            18,
            Some(m),
            None,
            0.0,
            360.0,
            true,
        );
    }
    let e = *pts.last().unwrap();
    lathe(
        mb,
        &[(0.0, -0.004), (r * 0.95, -0.004)],
        DARK,
        16,
        Some(Mat4::tv(e)),
        None,
        0.0,
        360.0,
        true,
    );
    lathe(
        mb,
        &[
            (r * 1.0, -0.01),
            (r * 1.12, -0.01),
            (r * 1.12, 0.04),
            (r, 0.04),
        ],
        mat,
        18,
        Some(Mat4::tv(e)),
        None,
        0.0,
        360.0,
        true,
    );
    let _ = rr;
}

fn k_vent_pipe(mb: &mut Builder, rr: &mut Rng, p: PropParams) {
    let r = p.r.unwrap_or(0.06);
    let h = p.h.unwrap_or(0.9);
    let mat = "metal_rust_dark";
    lathe(
        mb,
        &[
            (r * 3.2, 0.0),
            (r * 3.2, 0.012),
            (r * 1.5, 0.06),
            (r * 1.2, 0.22),
            (r, 0.24),
        ],
        "roof_tar",
        14,
        None,
        None,
        0.0,
        360.0,
        true,
    );
    let e = [rr.normal(0.02), rr.normal(0.02), h];
    mb.cyl([0.0, 0.0, 0.0], e, r, mat, 14, None, false, None, true);
    lathe(
        mb,
        &[
            (r, -0.05),
            (r * 1.18, -0.05),
            (r * 1.18, 0.0),
            (r * 0.8, 0.0),
            (r * 0.8, -0.1),
        ],
        mat,
        14,
        Some(Mat4::tv(e)),
        None,
        0.0,
        360.0,
        true,
    );
    lathe(
        mb,
        &[(r * 0.8, -0.09), (0.0, -0.09)],
        DARK,
        14,
        Some(Mat4::tv(e)),
        None,
        0.0,
        360.0,
        true,
    );
}

fn k_hatch(mb: &mut Builder, rr: &mut Rng, p: PropParams) {
    let w = p.w.unwrap_or(1.0);
    let d = p.d.unwrap_or(1.2);
    let mat = "metal_galv_dirty";
    let open = false;
    curb(mb, w, d, 0.32, mat);
    let m = Mat4::t(0.0, d / 2.0, 0.33)
        .mul(Mat4::r(if open { -68.0 } else { 0.0 }, 0))
        .mul(Mat4::t(0.0, -d / 2.0, 0.0));
    mb.boxm(
        [-w / 2.0 - 0.05, -d / 2.0 - 0.05, 0.0],
        [w / 2.0 + 0.05, d / 2.0 + 0.05, 0.07],
        mat,
        0.02,
        Some(m),
        None,
        "",
    );
    for x in [-w * 0.2, w * 0.2] {
        mb.boxm(
            [x - 0.02, -d / 2.0, 0.07],
            [x + 0.02, d / 2.0, 0.09],
            mat,
            0.006,
            Some(m),
            None,
            "",
        );
        mb.cyl(
            [x - 0.08, d / 2.0 + 0.05, 0.35],
            [x + 0.08, d / 2.0 + 0.05, 0.35],
            0.02,
            "metal_dark",
            6,
            None,
            true,
            None,
            true,
        );
    }
    handle(
        mb,
        m.mul(Mat4::t(0.0, 0.0, 0.07)),
        0.0,
        -d * 0.38,
        0.16,
        "metal_dark",
        false,
    );
    if open {
        mb.boxm(
            [-w / 2.0 + 0.06, -d / 2.0 + 0.06, 0.30],
            [w / 2.0 - 0.06, d / 2.0 - 0.06, 0.325],
            DARK,
            0.0,
            None,
            None,
            "",
        );
        mb.cyl(
            [w / 2.0 - 0.05, 0.0, 0.3],
            m.point([w / 2.0 - 0.05, 0.0, 0.0]),
            0.012,
            GALV,
            6,
            None,
            true,
            None,
            true,
        );
    }
    for s in [-1.0f32, 1.0] {
        mb.cyl(
            [s * w * 0.3, -d / 2.0 - 0.08, 0.0],
            [s * w * 0.3, -d / 2.0 - 0.08, 1.15],
            0.02,
            "paint_yellow",
            8,
            None,
            true,
            None,
            true,
        );
    }
    let _ = rr;
}

fn k_ac_pad(mb: &mut Builder, rr: &mut Rng, p: PropParams) {
    let w = p.w.unwrap_or(2.4);
    let d = p.d.unwrap_or(2.4);
    let n = ((d / 0.8) as i32).max(2) as usize;
    for y in linspace_local(-d / 2.0 + 0.1, d / 2.0 - 0.1, n) {
        mb.boxm(
            [-w / 2.0 + rr.uniform(-0.06, 0.06), y - 0.09, 0.0],
            [w / 2.0 + rr.uniform(-0.06, 0.06), y + 0.09, 0.16],
            "kit_board",
            0.015,
            None,
            None,
            "",
        );
    }
    for x in [-w * 0.36, w * 0.36] {
        mb.ibeam(
            [x, -d / 2.0, 0.24],
            [x, d / 2.0, 0.24],
            0.12,
            0.16,
            "metal_rust",
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
    }
}

fn k_skylight_ridge(mb: &mut Builder, rr: &mut Rng, p: PropParams) {
    let w = p.w.unwrap_or(2.2);
    let d = p.d.unwrap_or(4.5);
    let h = p.h.unwrap_or(0.95);
    let mat_bar = "metal_galv_dirty";
    curb(mb, w, d, 0.35, mat_bar);
    let (z, x, y, nv) = (
        0.37f32,
        w / 2.0,
        d / 2.0,
        ((d / 0.6) as i32).max(3) as usize,
    );
    glazed(
        mb,
        [[x, -y, z], [x, y, z], [0.0, y, h], [0.0, -y, h]],
        nv,
        2,
        mat_bar,
        rr,
        0.05,
    );
    glazed(
        mb,
        [[-x, y, z], [-x, -y, z], [0.0, -y, h], [0.0, y, h]],
        nv,
        2,
        mat_bar,
        rr,
        0.05,
    );
    for s in [-1.0f32, 1.0] {
        let v = [[-x, s * y, z], [x, s * y, z], [0.0, s * y, h]];
        let verts: Vec<V3> = v.to_vec();
        let f: Vec<u32> = if s < 0.0 {
            vec![0, 1, 2]
        } else {
            vec![2, 1, 0]
        };
        mb.add(verts, vec![f], "glass_skylight", None, None, false);
        for (p1, q1) in [
            (v[0], v[2]),
            (v[1], v[2]),
            (v[0], v[1]),
            ([0.0, s * y, z], v[2]),
        ] {
            mb.beam(
                add(p1, [0.0, s * 0.015, 0.0]),
                add(q1, [0.0, s * 0.015, 0.0]),
                0.06,
                0.05,
                mat_bar,
                [0.0, s, 0.0],
                0.0,
                None,
            );
        }
    }
    mb.cyl(
        [0.0, -y - 0.04, h + 0.02],
        [0.0, y + 0.04, h + 0.02],
        0.05,
        mat_bar,
        10,
        None,
        true,
        None,
        true,
    );
    for yy in linspace_local(-y * 0.6, y * 0.6, 2) {
        lathe(
            mb,
            &[
                (0.07, 0.0),
                (0.07, 0.14),
                (0.14, 0.14),
                (0.14, 0.17),
                (0.0, 0.24),
            ],
            mat_bar,
            12,
            Some(Mat4::t(0.0, yy, h + 0.03)),
            None,
            0.0,
            360.0,
            true,
        );
    }
}

fn k_skylight_pyramid(mb: &mut Builder, rr: &mut Rng, p: PropParams) {
    let w = p.w.unwrap_or(2.0);
    let d = p.d.unwrap_or(w);
    let h = p.h.unwrap_or(0.9);
    let mat_bar = "metal_alu";
    curb(mb, w, d, 0.32, mat_bar);
    let (x, y, z) = (w / 2.0, d / 2.0, 0.34f32);
    let c = [[-x, -y, z], [x, -y, z], [x, y, z], [-x, y, z]];
    let e = 0.04f32;
    let t = [[-e, -e, h], [e, -e, h], [e, e, h], [-e, e, h]];
    for k in 0..4 {
        glazed(
            mb,
            [c[k], c[(k + 1) % 4], t[(k + 1) % 4], t[k]],
            2,
            2,
            mat_bar,
            rr,
            0.045,
        );
    }
    lathe(
        mb,
        &[(0.09, 0.0), (0.09, 0.03), (0.0, 0.06)],
        mat_bar,
        10,
        Some(Mat4::t(0.0, 0.0, h)),
        None,
        0.0,
        360.0,
        true,
    );
}

fn k_exhaust_hood(mb: &mut Builder, rr: &mut Rng, p: PropParams) {
    let w = p.w.unwrap_or(1.3);
    let d = p.d.unwrap_or(1.5);
    let h = p.h.unwrap_or(1.5);
    let mat = GALV;
    curb(mb, w * 0.8, d * 0.8, 0.3, mat);
    mb.boxm(
        [-w * 0.34, -d * 0.34, 0.3],
        [w * 0.34, d * 0.34, h * 0.55],
        mat,
        0.012,
        None,
        None,
        "",
    );
    for z in [0.42f32, h * 0.5] {
        mb.boxm(
            [-w * 0.38, -d * 0.38, z],
            [w * 0.38, d * 0.38, z + 0.035],
            mat,
            0.005,
            None,
            None,
            "",
        );
    }
    let (z0, z1) = (h * 0.55, h);
    let pp = [
        (d * 0.5, z0),
        (d * 0.5, z1 - 0.25),
        (d * 0.3, z1),
        (-d * 0.18, z1),
        (-d * 0.62, z0 + (z1 - z0) * 0.55),
        (-d * 0.62, z0 + 0.03),
        (-d * 0.5, z0),
    ];
    let poly: Vec<[f32; 2]> = pp.iter().map(|&(y, z)| [y, z]).collect();
    let mut sub_mb = Builder::new("hd");
    sub_mb.prism(&poly, -w / 2.0, w / 2.0, mat, true, true, true, None, None);
    let m = Mat4([
        0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
    mb.stamp_mb(&sub_mb, &[m], true);
    let aa = [-w / 2.0 + 0.06, -d * 0.62, z0 + (z1 - z0) * 0.55];
    let bb = [-w / 2.0 + 0.06, -d * 0.18, z1];
    let f = face_frame(
        add(aa, mul(sub(bb, aa), 0.06)),
        [w - 0.12, 0.0, 0.0],
        mul(sub(bb, aa), 0.88),
    );
    louvre(
        mb,
        (f.0.mul(Mat4::t(0.0, 0.0, 0.03)), f.1, f.2),
        7,
        mat,
        0.06,
        0.006,
        60.0,
        true,
        0.02,
        false,
        0.0,
    );
    frame_rect(mb, f, 0.04, mat, 0.05, 0.0, 0.0);
    mb.cyl(
        [w / 2.0, d * 0.1, z0 + 0.28],
        [w / 2.0 + 0.34, d * 0.1, z0 + 0.28],
        0.13,
        "metal_dark",
        14,
        None,
        true,
        None,
        true,
    );
    mb.boxm(
        [w / 2.0, -d * 0.1, z0 + 0.05],
        [w / 2.0 + 0.14, d * 0.3, z0 + 0.16],
        "metal_dark",
        0.01,
        None,
        None,
        "",
    );
    mb.tube(
        &[
            [w / 2.0 + 0.2, d * 0.1, z0 + 0.2],
            [w / 2.0 + 0.25, d * 0.2, 0.4],
            [w / 2.0 + 0.25, d * 0.5, 0.03],
            [w / 2.0 + 0.2, d, 0.02],
        ],
        0.014,
        "rubber_black",
        5,
        Some(0.1),
        true,
        None,
    );
    for s in [-1.0f32, 1.0] {
        mb.boxm(
            [s * w * 0.42 - 0.03, -d * 0.42, 0.0],
            [s * w * 0.42 + 0.03, d * 0.42, 0.06],
            "metal_rust_dark",
            0.005,
            None,
            None,
            "",
        );
    }
    let _ = rr;
}

// ================================================================ tanks / fans / cooling
fn cone_roof(
    mb: &mut Builder,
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
) -> impl Fn(f32, f32, f32) -> V3 {
    let r0 = r + over;
    let n = unit([rise, r0, 0.0]);
    let n2 = [n[0], n[1]];
    let sl = r0.hypot(rise);
    let on = move |a: f32, t: f32, off: f32| -> V3 {
        p_deg(a, r0 * (1.0 - t) + n2[0] * off, z + rise * t + n2[1] * off)
    };
    lathe(
        mb,
        &[
            (r - 0.02, z - 0.05),
            (r0 - 0.02, z - 0.05),
            (r0, z - 0.05),
            (r0, z + 0.012),
        ],
        mat,
        64,
        None,
        None,
        0.0,
        360.0,
        true,
    );
    if style == "shingle" {
        let nc = ((sl / 0.17) as i32).max(6) as usize;
        for k in 0..nc {
            let (t0, t1) = (
                k as f32 / nc as f32,
                ((k as f32 + 1.25) / nc as f32).min(1.0),
            );
            let q = ((2.0 * PI * r0 * (1.0 - t0) / 0.17) as i32).max(8) as usize;
            let off = rr.random() * 10.0;
            let e: Vec<f32> = (0..=q)
                .map(|i| (off + i as f32 * 360.0 / q as f32).to_radians())
                .collect();
            let j0: Vec<f32> = (0..q).map(|_| rr.uniform(-0.006, 0.012)).collect();
            let ra = r0 * (1.0 - t0) + n2[0] * 0.022;
            let rb = r0 * (1.0 - t1) + n2[0] * 0.004;
            let za = z + rise * t0 + n2[1] * 0.022;
            let zb = z + rise * t1 + n2[1] * 0.004;
            let g = 0.006 / (r0 * (1.0 - t0)).max(0.1);
            let mut v: Vec<V3> = Vec::with_capacity(q * 6);
            for pass in 0..2 {
                let dz = if pass == 1 { -0.022 } else { 0.0 };
                for i in 0..q {
                    let a = e[i] + g;
                    v.push([a.cos() * ra, a.sin() * ra, za - j0[i] * 0.6 + dz]);
                }
                for i in 0..q {
                    let a = e[i + 1] - g;
                    v.push([a.cos() * ra, a.sin() * ra, za - j0[i] * 0.6 + dz]);
                }
                for i in 0..q {
                    let a = e[i + 1] - g;
                    v.push([a.cos() * rb, a.sin() * rb, zb + dz]);
                }
                for i in 0..q {
                    let a = e[i] + g;
                    v.push([a.cos() * rb, a.sin() * rb, zb + dz]);
                }
            }
            let mut faces: Vec<Vec<u32>> = Vec::new();
            let mut rqs: Vec<f32> = Vec::new();
            let rq: Vec<f32> = (0..q).map(|_| rr.random()).collect();
            for i in 0..q {
                faces.push(vec![
                    i as u32,
                    (i + q) as u32,
                    (i + 2 * q) as u32,
                    (i + 3 * q) as u32,
                ]);
                rqs.push(rq[i]);
                faces.push(vec![
                    (i + 4 * q) as u32,
                    (i + 5 * q) as u32,
                    (i + q) as u32,
                    i as u32,
                ]);
                rqs.push(rq[i]);
            }
            mb.add(v, faces, mat, None, Some(rqs[0]), false);
        }
        lathe(
            mb,
            &[(r0 * 0.985, z), (0.0, z + rise - 0.02)],
            "metal_black",
            48,
            None,
            None,
            0.0,
            360.0,
            true,
        );
    } else {
        let w = 360.0 / seams as f32;
        for k in 0..seams {
            let q = rr.uniform(0.0, 0.006);
            lathe(
                mb,
                &[
                    (r0 + 0.015, z - 0.02 + q),
                    (r0 + 0.015, z + 0.01 + q),
                    (r0 * 0.5, z + rise * 0.5 + 0.012 + q),
                    (0.0, z + rise + 0.012 + q),
                ],
                mat,
                4,
                None,
                None,
                k as f32 * w + 0.25,
                (k + 1) as f32 * w - 0.25,
                true,
            );
            if style == "metal" {
                mb.beam(
                    on(k as f32 * w, -0.004, 0.02),
                    on(k as f32 * w, 0.97, 0.02),
                    0.018,
                    0.045,
                    mat,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            } else {
                mb.beam(
                    on(k as f32 * w, 0.0, 0.022),
                    on(k as f32 * w, 0.95, 0.022),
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
                mb,
                [0.0, 0.0, z - 0.005],
                r0 + 0.015,
                0.022,
                mat,
                64,
                6,
                None,
                None,
            );
        } else {
            for _ in 0..3 {
                let a = rr.uniform(0.0, 360.0);
                let t = rr.uniform(0.15, 0.55);
                let fx = unit(p_deg(a + 90.0, 1.0, 0.0));
                let fy = unit(sub(on(a, t + 0.1, 0.0), on(a, t, 0.0)));
                let (fm, _, _) = face_frame(on(a, t, 0.016), fx, fy);
                let mt = if rr.random() < 0.5 {
                    "metal_galv_dirty"
                } else {
                    mat
                };
                mb.boxm(
                    [-0.25, 0.0, 0.0],
                    [0.25, 0.5, 0.014],
                    mt,
                    0.0,
                    Some(fm),
                    None,
                    "",
                );
            }
        }
    }
    let zt = z + rise;
    let c = cap.unwrap_or((r0 * 0.11).min(0.27));
    lathe(
        mb,
        &[
            (c * 1.5, zt - rise * 0.17),
            (c * 1.5, zt - rise * 0.04),
            (c * 1.1, zt),
        ],
        GALV,
        20,
        None,
        None,
        0.0,
        360.0,
        true,
    );
    for k in 0..4 {
        mb.cyl(
            p_deg(k as f32 * 90.0 + 45.0, c * 0.9, zt - 0.02),
            p_deg(k as f32 * 90.0 + 45.0, c * 0.9, zt + 0.16),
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
        mb,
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
        None,
        0.0,
        360.0,
        true,
    );
    mb.cyl(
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
        mb,
        [0.0, 0.0, zt + 0.45 + c * 0.8],
        [0.045; 3],
        GALV,
        rr,
        8,
        0.0,
        None,
        None,
    );
    on
}

fn roof_hatch(mb: &mut Builder, on: &dyn Fn(f32, f32, f32) -> V3, a: f32, mat: &str, lid: &str) {
    let pp = on(a, 0.12, 0.0);
    let qq = on(a, 0.42, 0.0);
    let y = unit(sub(qq, pp));
    let x = unit(p_deg(a + 90.0, 1.0, 0.0));
    let (f, _, _) = face_frame(sub(on(a, 0.14, 0.0), mul(x, 0.36)), x, y);
    mb.boxm(
        [0.0, 0.0, -0.04],
        [0.72, 0.72, 0.16],
        mat,
        0.01,
        Some(f),
        None,
        "",
    );
    mb.boxm(
        [-0.05, -0.05, 0.16],
        [0.77, 0.77, 0.2],
        lid,
        0.01,
        Some(f),
        None,
        "",
    );
    mb.boxm(
        [0.3, 0.68, 0.2],
        [0.42, 0.8, 0.225],
        "metal_dark",
        0.0,
        Some(f),
        None,
        "",
    );
    handle(
        mb,
        f.mul(Mat4::t(0.0, 0.0, 0.2)),
        0.36,
        0.12,
        0.2,
        "metal_dark",
        false,
    );
    for k in [-1.0f32, 1.0] {
        mb.cyl(
            add(on(a, -0.02, 0.09), mul(x, k * 0.21)),
            add(on(a, 0.16, 0.09), mul(x, k * 0.21)),
            0.016,
            GALV,
            6,
            None,
            true,
            None,
            true,
        );
        mb.cyl(
            add(on(a, 0.42, 0.05), mul(x, k * 0.21)),
            add(on(a, 0.85, 0.05), mul(x, k * 0.21)),
            0.014,
            GALV,
            6,
            None,
            true,
            None,
            true,
        );
    }
    let mut t = 0.46f32;
    while t < 0.85 {
        mb.cyl(
            sub(on(a, t, 0.05), mul(x, 0.21)),
            add(on(a, t, 0.05), mul(x, 0.21)),
            0.011,
            GALV,
            5,
            None,
            true,
            None,
            true,
        );
        t += 0.07;
    }
}

fn tank_pipes(
    mb: &mut Builder,
    r: f32,
    zb: f32,
    h: f32,
    la: f32,
    rr: &mut Rng,
    mat: &str,
    riser_r: f32,
) {
    pipe(
        mb,
        &[[0.0, 0.0, 0.0], [0.0, 0.0, zb + 0.05]],
        riser_r,
        "kit_insul",
        18,
        2.6,
        None,
        true,
    );
    flange(
        mb,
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
        mb,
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
        mb,
        [0.7, y * 1.1, 0.55],
        [0.0, 1.0, 0.0],
        0.05,
        "metal_dark",
        "paint_red",
        [0.0, 0.0, 1.0],
    );
    let a = la + 38.0;
    let rp = r + 0.12;
    let pp = [
        p_deg(a, r - 0.05, zb + h * 0.9),
        p_deg(a, rp, zb + h * 0.9),
        p_deg(a, rp, 0.32),
        p_deg(a, rp + 0.35, 0.16),
    ];
    pipe(mb, &pp, 0.055, mat, 10, 2.6, None, false);
    let a2 = la + 16.0;
    let pp = [
        p_deg(a2, r - 0.02, zb + h * 0.96),
        p_deg(a2, rp, zb + h * 0.96),
        p_deg(a2, rp, zb - 0.2),
        p_deg(a2, r * 0.5, zb - 0.45),
        p_deg(a2, r * 0.5, 0.0),
    ];
    pipe(mb, &pp, 0.035, "metal_dark", 8, 2.6, None, false);
    for &(b, rr_, m2) in &[(a, 0.055f32, mat), (a2, 0.035, mat)] {
        let mut z = zb + 0.4;
        while z < zb + h * 0.88 {
            torus(
                mb,
                p_deg(b, rp, z),
                rr_ + 0.012,
                0.01,
                m2,
                10,
                4,
                None,
                None,
            );
            mb.beam(
                p_deg(b, r - 0.01, z),
                p_deg(b, rp - rr_, z),
                0.04,
                0.012,
                m2,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
            z += 1.1;
        }
    }
    let a3 = la - 22.0;
    mb.tube(
        &[
            p_deg(a3, r * 0.8, zb + h + 0.1),
            p_deg(a3, r + 0.06, zb + h - 0.02),
            p_deg(a3, r + 0.06, zb + 0.3),
            p_deg(a3, r + 0.06, 0.9),
        ],
        0.016,
        "metal_dark",
        6,
        Some(0.08),
        true,
        None,
    );
    let f = facing(p_deg(a3, r + 0.05, 1.2), p_deg(a3, 1.0, 0.0), 0.0);
    mb.boxm(
        [-0.14, -0.18, 0.0],
        [0.14, 0.18, 0.12],
        "metal_grey",
        0.01,
        Some(f),
        None,
        "",
    );
    let _ = rr;
}

fn k_tank_wood(mb: &mut Builder, rr: &mut Rng, p: PropParams) {
    let r = p.r.unwrap_or(2.1);
    let h = p.h.unwrap_or(4.0);
    let leg = p.leg.unwrap_or(2.2);
    let roof = "panel";
    let ladder_side = 215.0f32;
    let cage = true;
    let pipes = true;
    let body_mat = "kit_cedar";
    let rise = 0.68f32;
    let steel_mat = RUST;
    let half = r * 0.94;
    let zs = stand(
        mb,
        half,
        leg,
        steel_mat,
        0.24,
        0.2,
        (r * 3.4) as i32 as usize,
        "x",
        false,
    );
    let nj = ((r * 3.6) as i32).max(6) as usize;
    for k in 0..nj {
        let x = -r * 0.93 + 1.86 * r * k as f32 / (nj - 1).max(1) as f32;
        let l = ((r * 1.02).powi(2) - x * x).max(0.1).sqrt() + 0.05;
        mb.boxm(
            [x - 0.055, -l, zs],
            [x + 0.055, l, zs + 0.17],
            "kit_board",
            0.01,
            None,
            None,
            "",
        );
    }
    let zb = zs + 0.17;
    lathe(
        mb,
        &[(0.0, zb), (r - 0.05, zb), (r - 0.05, zb + 0.1)],
        body_mat,
        48,
        None,
        None,
        0.0,
        360.0,
        true,
    );
    let n = (2.0 * PI * r / 0.135).round() as usize;
    let wd = PI / n as f32;
    let a: Vec<f32> = (0..n).map(|k| k as f32 * 2.0 * PI / n as f32).collect();
    let off: Vec<f32> = (0..n)
        .map(|_| rr.normal(0.0025) - if rr.random() < 0.05 { 0.008 } else { 0.0 })
        .collect();
    let z0: Vec<f32> = (0..n)
        .map(|_| zb - 0.015 - rr.uniform(0.0, 0.015))
        .collect();
    let z1: Vec<f32> = (0..n).map(|_| zb + h + rr.uniform(0.0, 0.03)).collect();
    let tp = 0.965f32;
    let ch = 0.013 / r;
    let lv = 5usize;
    let ts = linspace_local(0.0, 1.0, lv);
    let rows_n = lv * 4;
    let mut v: Vec<V3> = Vec::with_capacity(n * rows_n);
    for &t in &ts {
        let r1 = r * (1.0 + (tp - 1.0) * t) + 0.012 * (PI * t).sin();
        for &(da, dr) in &[
            (-wd, -0.022f32),
            (-wd + ch, 0.0),
            (wd - ch, 0.0),
            (wd, -0.022),
        ] {
            let q = r1 + dr + if dr == 0.0 { 0.0 } else { 0.0 };
            for k in 0..n {
                let qq = q + if dr == 0.0 { off[k] } else { 0.0 };
                let ang = a[k] + da;
                v.push([qq * ang.cos(), qq * ang.sin(), z0[k] + (z1[k] - z0[k]) * t]);
            }
        }
    }
    // reordena para (k, t, 4): o Python empilha rows em eixo 1
    let mut vv: Vec<V3> = Vec::with_capacity(n * rows_n);
    for k in 0..n {
        for j in 0..rows_n {
            vv.push(v[j * n + k]);
        }
    }
    let rn: Vec<f32> = (0..n).map(|_| rr.random()).collect();
    let w = 2.0 * r * wd;
    let mut faces: Vec<Vec<u32>> = Vec::new();
    let mut rq: Vec<f32> = Vec::new();
    let mut uvs: Vec<Vec<[f32; 2]>> = Vec::new();
    for k in 0..lv - 1 {
        for j in 0..3 {
            let q = k * 4 + j;
            for i in 0..n {
                let base = i * rows_n;
                faces.push(vec![
                    (base + q) as u32,
                    (base + q + 1) as u32,
                    (base + q + 5) as u32,
                    (base + q + 4) as u32,
                ]);
                let u0 = i as f32 * w + j as f32 * w / 3.0;
                let u1 = i as f32 * w + (j + 1) as f32 * w / 3.0;
                uvs.push(vec![
                    [u0, ts[k] * h],
                    [u1, ts[k] * h],
                    [u1, ts[k + 1] * h],
                    [u0, ts[k + 1] * h],
                ]);
                rq.push(rn[i]);
            }
        }
    }
    // Python empilha faces em ordem (k, j, i), com rnd rn[i] e uv (j, t)
    let v2 = vv.clone();
    mb.add(v2, faces, body_mat, Some(uvs), Some(rn[0]), false);
    // substitui o rnd uniforme pelo rnd por coluna (o add acima só aceita um rnd): refaz por stave
    mb.blocks.pop();
    for i in 0..n {
        let mut fv: Vec<Vec<u32>> = Vec::new();
        let mut fu: Vec<Vec<[f32; 2]>> = Vec::new();
        for k in 0..lv - 1 {
            for j in 0..3 {
                let q = k * 4 + j;
                let base = i * rows_n;
                fv.push(vec![
                    (base + q) as u32,
                    (base + q + 1) as u32,
                    (base + q + 5) as u32,
                    (base + q + 4) as u32,
                ]);
                let u0 = (j as f32) * w / 3.0;
                let u1 = ((j + 1) as f32) * w / 3.0;
                fu.push(vec![
                    [u0 + rn[i] * 3.0, ts[k] * h],
                    [u1 + rn[i] * 3.0, ts[k] * h],
                    [u1 + rn[i] * 3.0, ts[k + 1] * h],
                    [u0 + rn[i] * 3.0, ts[k + 1] * h],
                ]);
            }
        }
        // cuba: cada stave adiciona só os seus quads (índices relativos)
        let mut v_st: Vec<V3> = Vec::new();
        let mut map: HashMap<u32, u32> = HashMap::new();
        let mut f_st: Vec<Vec<u32>> = Vec::new();
        for (fi, face) in fv.iter().enumerate() {
            let mut nf: Vec<u32> = Vec::new();
            for &idx in face {
                let nid = *map.entry(idx).or_insert_with(|| {
                    v_st.push(vv[idx as usize]);
                    (v_st.len() - 1) as u32
                });
                nf.push(nid);
            }
            f_st.push(nf);
            let _ = fi;
        }
        mb.add(v_st, f_st, body_mat, Some(fu), Some(rn[i]), false);
    }
    lathe(
        mb,
        &[
            (r * tp, zb + h + 0.005),
            (r * tp - 0.08, zb + h + 0.005),
            (r * tp - 0.08, zb + h - 0.06),
        ],
        body_mat,
        48,
        None,
        None,
        0.0,
        360.0,
        true,
    );
    let nh = ((h * 2.9).round() as i32).max(8) as usize;
    let g: Vec<f32> = linspace_local(0.0, 1.0, nh)
        .iter()
        .map(|t| t.powf(1.38))
        .collect();
    for (k, &t) in g.iter().enumerate() {
        let z = zb + 0.14 + t * (h - 0.4);
        let u = (z - zb) / h;
        let r1 = r * (1.0 + (tp - 1.0) * u) + 0.012 * (PI * u).sin() + 0.010;
        let tilt = Mat4::r(rr.normal(0.12), 0).mul(Mat4::r(rr.normal(0.12), 1));
        let rn1 = rr.random();
        torus(
            mb,
            [0.0, 0.0, z],
            r1,
            0.016,
            steel_mat,
            72,
            5,
            Some(tilt),
            Some(rn1),
        );
        for s in 0..2 {
            let b = ((k * 37 % 90) as f32) + 25.0 + s as f32 * 180.0 + rr.uniform(-4.0, 4.0);
            let mut fm = Mat4::IDENTITY;
            let x = p_deg(b + 90.0, 1.0, 0.0);
            let zz = p_deg(b, -1.0, 0.0);
            let y = cross(zz, x);
            fm.0[0] = x[0];
            fm.0[1] = y[0];
            fm.0[2] = zz[0];
            fm.0[3] = p_deg(b, r1 + 0.006, z)[0];
            fm.0[4] = x[1];
            fm.0[5] = y[1];
            fm.0[6] = zz[1];
            fm.0[7] = p_deg(b, r1 + 0.006, z)[1];
            fm.0[8] = x[2];
            fm.0[9] = y[2];
            fm.0[10] = zz[2];
            fm.0[11] = z;
            fm.0[12] = 0.0;
            fm.0[13] = 0.0;
            fm.0[14] = 0.0;
            fm.0[15] = 1.0;
            mb.boxm(
                [-0.075, -0.03, -0.012],
                [0.075, 0.03, 0.035],
                steel_mat,
                0.008,
                Some(fm),
                Some(rn1),
                "",
            );
            for e in [-1.0f32, 1.0] {
                let q1 = fm.point([e * 0.075, 0.0, 0.014]);
                let q2 = fm.point([e * 0.14, 0.0, 0.010]);
                mb.cyl(q1, q2, 0.016, steel_mat, 6, None, true, Some(rn1), true);
            }
        }
    }
    let rm = "kit_cedar_roof";
    let on = cone_roof(
        mb,
        r * tp,
        zb + h + 0.02,
        r * rise,
        rm,
        rr,
        roof,
        0.14,
        None,
        14,
        Some(0.13),
    );
    roof_hatch(mb, &on, ladder_side, rm, GALV);
    let _o = p_deg(ladder_side, 1.0, 0.0);
    let lmat = if rr.random() < 0.5 { steel_mat } else { GALV };
    ladder(
        mb,
        p_deg(ladder_side, r + 0.2, 0.05),
        p_deg(ladder_side, r + 0.2, zb + h + 0.1),
        _o,
        lmat,
        0.46,
        cage,
        2.2,
        0.2,
        0.55,
        true,
    );
    if pipes {
        tank_pipes(mb, r, zb, h, ladder_side, rr, GALV, 0.17);
    }
}

fn rotor(r: f32, blades: usize, mat: &str, hand: f32, pitch: (f32, f32), chord: f32) -> Arc<Mesh> {
    let mut mb = Builder::new(&format!(
        "rotor_{:.3}_{}_{}_{}_{}_{}",
        r, blades, mat, hand, pitch.0, chord
    ));
    let mut b = Builder::new("blade");
    let (ns, nc) = (7usize, 5usize);
    let s = linspace_local(0.2, 0.965, ns);
    let u = linspace_local(-0.5, 0.5, nc);
    let mut surf = |sgn: f32| -> Vec<V3> {
        let mut out: Vec<V3> = Vec::with_capacity(ns * nc);
        for &ss in &s {
            let q = (ss - 0.2) / 0.765;
            let c = chord * r * (0.62 + 0.5 * q - 0.22 * q * q * q);
            let p = (pitch.0 + (pitch.1 - pitch.0) * q).to_radians();
            for &uu in &u {
                let cam = 0.11 * c * (1.0 - 4.0 * uu * uu)
                    + sgn * r * 0.012 * (1.0 - 0.8 * (2.0 * uu).abs().powi(2));
                let y = uu * c * p.cos() - cam * p.sin();
                let z = uu * c * p.sin() + cam * p.cos();
                let x = ss * r - 0.05 * r * (uu * uu) * 4.0 * if q > 0.9 { 1.0 } else { 0.0 };
                out.push([x, hand * y, z]);
            }
        }
        out
    };
    let n = ns * nc;
    let mut fq: Vec<Vec<u32>> = Vec::new();
    for i in 0..ns - 1 {
        for j in 0..nc - 1 {
            let k = i * nc + j;
            let f = vec![
                k as u32,
                (k + nc) as u32,
                (k + nc + 1) as u32,
                (k + 1) as u32,
            ];
            fq.push(if hand > 0.0 {
                f
            } else {
                f.into_iter().rev().collect()
            });
        }
    }
    let fq_rev: Vec<Vec<u32>> = fq
        .iter()
        .map(|f| f.iter().rev().copied().collect())
        .collect();
    b.add(surf(1.0), fq.clone(), mat, None, Some(0.0), true);
    b.add(surf(-1.0), fq_rev.clone(), mat, None, Some(0.0), true);
    let mut vv = surf(1.0);
    let s2 = surf(-1.0);
    vv.extend_from_slice(&s2);
    let mut edge: Vec<u32> = Vec::new();
    for i in 0..ns {
        edge.push((i * nc) as u32);
    }
    // Python: list(range(0, n, nc)) + list(range(n-nc+1,n)) + list(range(n-nc-1,0,-nc))
    let mut edge2: Vec<u32> = Vec::new();
    for i in 0..ns {
        edge2.push((i * nc) as u32);
    }
    for i in (n - nc + 1)..n {
        edge2.push(i as u32);
    }
    let mut i = n as i32 - nc as i32 - 1;
    while i > 0 {
        edge2.push(i as u32);
        i -= nc as i32;
    }
    for j in (1..=nc - 2).rev() {
        edge2.push(j as u32);
    }
    let mut fe: Vec<Vec<u32>> = Vec::new();
    let m = edge2.len();
    for k in 0..m {
        let e = edge2[k];
        let e_next = edge2[(k + 1) % m];
        let f = vec![e, e_next, e_next + n as u32, e + n as u32];
        fe.push(if hand > 0.0 {
            f.into_iter().rev().collect()
        } else {
            f
        });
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
    b.boxm(
        [r * 0.2, -r * 0.05, -r * 0.02],
        [r * 0.3, r * 0.05, r * 0.02],
        mat,
        0.0,
        Some(Mat4::r(-hand * pitch.0, 0)),
        None,
        "",
    );
    let mats: Vec<Mat4> = (0..blades)
        .map(|k| Mat4::r(k as f32 * 360.0 / blades as f32, 2))
        .collect();
    mb.stamp_mb(&b, &mats, true);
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
        None,
        0.0,
        360.0,
        true,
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
        None,
        0.0,
        360.0,
        true,
    );
    let pts: Vec<V3> = (0..8)
        .map(|k| {
            let a = k as f32 * PI / 4.0;
            [a.cos() * hh * 1.17, a.sin() * hh * 1.17, hh * 0.12]
        })
        .collect();
    bolts(
        &mut mb,
        &pts,
        [0.0, 0.0, 1.0],
        (r * 0.011).max(0.008),
        GALV,
        None,
    );
    Arc::new(mb.mesh("rotor"))
}

fn guard(mb: &mut Builder, r: f32, z: f32, mat: &str, rings: usize, spokes: usize, wr: f32) {
    for k in 1..=rings {
        torus(
            mb,
            [
                0.0,
                0.0,
                z + 0.04 * (1.0 - (k as f32 / rings as f32).powi(2)),
            ],
            r * k as f32 / rings as f32,
            wr,
            mat,
            32,
            4,
            None,
            None,
        );
    }
    for k in 0..spokes / 2 {
        let a = k as f32 * 360.0 / spokes as f32;
        mb.tube(
            &[p_deg(a, -r, z), [0.0, 0.0, z + 0.045], p_deg(a, r, z)],
            wr * 1.5,
            mat,
            4,
            Some(0.05),
            false,
            None,
        );
    }
}

fn shroud(
    mb: &mut Builder,
    r: f32,
    sh: f32,
    mat: &str,
    guard_: bool,
    dark: bool,
    struts: bool,
    seg: Option<usize>,
) {
    let seg = seg.unwrap_or(if r > 0.6 { 48 } else { 28 });
    let t = if r > 0.6 { 0.035 } else { 0.018 };
    let ro = r + t + 0.02;
    lathe(
        mb,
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
        None,
        0.0,
        360.0,
        true,
    );
    if r > 0.6 {
        for k in 0..12 {
            let a = k as f32 * 360.0 / 12.0;
            let (f, _, _) = face_frame(
                p_deg(a, ro + t * 0.4, 0.03),
                p_deg(a, 1.0, 0.0),
                [0.0, 0.0, 1.0],
            );
            mb.boxm(
                [0.0, 0.0, -0.012],
                [0.05, sh - 0.09, 0.012],
                mat,
                0.0,
                Some(f),
                None,
                "",
            );
            if k % 3 == 0 {
                let pts: Vec<V3> = linspace_local(0.1, sh - 0.14, 4)
                    .iter()
                    .map(|&z| add(p_deg(a, ro + 0.04, z), p_deg(a + 90.0, 0.014, 0.0)))
                    .collect();
                bolts(
                    mb,
                    &pts,
                    p_deg(a + 90.0, 1.0, 0.0),
                    0.011,
                    "metal_dark",
                    None,
                );
            }
        }
        let pts: Vec<V3> = (0..24)
            .map(|k| p_deg(k as f32 * 15.0 + 7.0, ro + 0.05 + t, 0.02))
            .collect();
        bolts(mb, &pts, [0.0, 0.0, 1.0], 0.012, "metal_dark", None);
    }
    if dark {
        lathe(
            mb,
            &[(r + 0.05, 0.012), (0.0, 0.012)],
            DARK,
            seg,
            None,
            None,
            0.0,
            360.0,
            true,
        );
    }
    if struts {
        let zm = sh * 0.22;
        let n = if r > 0.6 { 4 } else { 2 };
        for k in 0..n {
            let a = k as f32 * if r > 0.6 { 90.0 } else { 180.0 } + 20.0;
            mb.cyl(
                p_deg(a, r * 0.12, zm),
                p_deg(a, r + 0.01, zm),
                r * 0.028 + 0.008,
                "metal_dark",
                8,
                None,
                true,
                None,
                true,
            );
        }
        mb.cyl(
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
            mb.cyl(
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
    if guard_ {
        guard(
            mb,
            r + 0.02,
            sh + 0.012,
            "metal_dark",
            if r > 0.6 { 9 } else { 6 },
            8,
            if r > 0.6 { 0.006 } else { 0.004 },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn add_fan(
    mb: &mut Builder,
    rotors: &mut Vec<(Arc<Mesh>, Mat4, (f32, usize))>,
    rr: &mut Rng,
    c: V3,
    r: f32,
    sh: f32,
    blades: usize,
    rpm: Option<f32>,
    guard_: bool,
    mat: &str,
    blade_mat: &str,
    struts: bool,
    chord: f32,
) {
    let mut sub = Builder::new(&format!("sh{r}{sh}"));
    shroud(&mut sub, r, sh, mat, guard_, true, struts, None);
    let m = Mat4::tv(c).mul(Mat4::r(
        rr.integers(0, 4) as f32 * 90.0 + rr.uniform(-4.0, 4.0),
        2,
    ));
    mb.stamp_mb(&sub, &[m], true);
    let hand = if rr.random() < 0.65 { 1.0 } else { -1.0 };
    let rp = rpm.unwrap_or_else(|| {
        if r > 0.7 {
            rr.uniform(62.0, 84.0)
        } else {
            rr.uniform(95.0, 120.0)
        }
    });
    let mesh = rotor(r, blades, blade_mat, hand, (38.0, 20.0), chord);
    rotors.push((
        mesh,
        Mat4::t(c[0], c[1], c[2] + sh * 0.58),
        (hand * rp, blades),
    ));
}

fn k_fan(
    mb: &mut Builder,
    rr: &mut Rng,
    p: PropParams,
    rot: &mut Vec<(Arc<Mesh>, Mat4, (f32, usize))>,
) {
    let r = p.r.unwrap_or(1.2);
    add_fan(
        mb,
        rot,
        rr,
        [0.0, 0.0, 0.0],
        r,
        0.42 * r + 0.2,
        9,
        None,
        false,
        GALV,
        "metal_alu",
        true,
        0.29,
    );
}

fn skid(mb: &mut Builder, w: f32, d: f32, z: f32, mat: &str, n: usize) {
    for x in linspace_local(-w / 2.0 + 0.12, w / 2.0 - 0.12, n) {
        mb.ibeam(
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
        for y in linspace_local(-d / 2.0 + 0.2, d / 2.0 - 0.2, ny) {
            mb.boxm(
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

fn loop_pts(w: f32, d: f32, z: f32) -> Vec<V3> {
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

fn k_condenser(
    mb: &mut Builder,
    rr: &mut Rng,
    p: PropParams,
    rot: &mut Vec<(Arc<Mesh>, Mat4, (f32, usize))>,
) {
    let w = p.w.unwrap_or(0.95);
    let h = p.h.unwrap_or(1.0);
    let mat_case = "metal_white";
    let x = w / 2.0;
    mb.boxm(
        [-x - 0.12, -x - 0.12, -0.02],
        [x + 0.12, x + 0.12, 0.09],
        "concrete_dirty",
        0.02,
        None,
        None,
        "",
    );
    mb.boxm(
        [-x, -x, 0.09],
        [x, x, 0.18],
        mat_case,
        0.015,
        None,
        None,
        "",
    );
    mb.boxm(
        [-x + 0.07, -x + 0.07, 0.18],
        [x - 0.07, x - 0.07, h - 0.1],
        DARK,
        0.0,
        None,
        None,
        "",
    );
    for s in ['x', 'X', 'y', 'Y'] {
        let f = bf([-x, -x, 0.18], [x, x, h - 0.12], s);
        louvre(
            mb,
            (f.0.mul(Mat4::t(0.06, 0.0, -0.01)), w - 0.12, h - 0.3),
            ((h - 0.3) / 0.055) as usize,
            mat_case,
            0.035,
            0.005,
            38.0,
            false,
            0.16,
            false,
            0.015,
        );
    }
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            mb.cbox(
                [sx * (x - 0.04), sy * (x - 0.04), h * 0.5 + 0.03],
                [0.09, 0.09, h - 0.24],
                mat_case,
                0.02,
                0.0,
                None,
                "",
            );
        }
    }
    mb.boxm(
        [-x - 0.01, -x - 0.01, h - 0.13],
        [x + 0.01, x + 0.01, h],
        mat_case,
        0.025,
        None,
        None,
        "",
    );
    add_fan(
        mb,
        rot,
        rr,
        [0.0, 0.0, h - 0.012],
        x * 0.8,
        0.07,
        4,
        None,
        true,
        "metal_dark",
        "metal_grey",
        false,
        0.62,
    );
    pipe(
        mb,
        &[
            [x, 0.1, 0.3],
            [x + 0.16, 0.1, 0.3],
            [x + 0.16, 0.1, 0.05],
            [x + 0.16, 1.1, 0.05],
        ],
        0.03,
        "rubber_black",
        8,
        2.6,
        None,
        false,
    );
    pipe(
        mb,
        &[
            [x, 0.22, 0.26],
            [x + 0.1, 0.22, 0.26],
            [x + 0.1, 0.22, 0.04],
            [x + 0.1, 1.1, 0.04],
        ],
        0.012,
        "metal_rust",
        6,
        2.6,
        None,
        false,
    );
    mb.boxm(
        [x, -0.2, 0.4],
        [x + 0.07, 0.04, 0.72],
        "metal_grey",
        0.01,
        None,
        None,
        "",
    );
}

fn k_rtu(
    mb: &mut Builder,
    rr: &mut Rng,
    p: PropParams,
    rot: &mut Vec<(Arc<Mesh>, Mat4, (f32, usize))>,
) {
    let w = p.w.unwrap_or(2.2);
    let d = p.d.unwrap_or(4.6);
    let h = p.h.unwrap_or(1.6);
    let fans = 2usize;
    let mat_case = "metal_white";
    let mat_trim = GALV;
    let (x, y, zc) = (w / 2.0, d / 2.0, 0.3f32);
    mb.boxm(
        [-x + 0.05, -y + 0.05, 0.0],
        [x - 0.05, y - 0.05, zc],
        "metal_galv_dirty",
        0.01,
        None,
        None,
        "",
    );
    mb.boxm(
        [-x - 0.25, -y - 0.25, -0.01],
        [x + 0.25, y + 0.25, 0.035],
        "roof_membrane_grey",
        0.015,
        None,
        None,
        "",
    );
    mb.boxm(
        [-x - 0.03, -y - 0.03, zc],
        [x + 0.03, y + 0.03, zc + 0.13],
        mat_trim,
        0.012,
        None,
        None,
        "",
    );
    for yy in [-0.5f32, 0.5] {
        for s in [-1.0f32, 1.0] {
            mb.boxm(
                [s * (x + 0.032) - 0.004, yy - 0.13, zc + 0.03],
                [s * (x + 0.032) + 0.004, yy + 0.13, zc + 0.1],
                DARK,
                0.0,
                None,
                None,
                "",
            );
        }
    }
    let z0 = zc + 0.13;
    let yc = y - d * 0.42;
    mb.boxm(
        [-x + 0.05, -y + 0.05, z0],
        [x - 0.05, y - 0.05, h - 0.03],
        DARK,
        0.0,
        None,
        None,
        "",
    );
    for s in ['x', 'X', 'y', 'Y'] {
        let f = bf([-x, -y, z0], [x, y, h], s);
        if s == 'x' || s == 'X' {
            let (a, b) = if s == 'x' {
                (0.0, d * 0.42)
            } else {
                (d * 0.58, d)
            };
            louvre(
                mb,
                (
                    f.0.mul(Mat4::t(a + 0.06, 0.08, -0.015)),
                    b - a - 0.12,
                    f.2 - 0.2,
                ),
                ((f.2 - 0.2) / 0.06) as usize,
                "metal_louvre_dark",
                0.05,
                0.006,
                32.0,
                true,
                0.04,
                false,
                0.01,
            );
            frame_rect(
                mb,
                (f.0.mul(Mat4::t(a, 0.0, 0.0)), b - a, f.2),
                0.07,
                mat_case,
                0.012,
                0.0,
                0.05,
            );
            let (c0, c1) = if s == 'x' { (b, f.1) } else { (0.0, a) };
            let m = ((c1 - c0) / 0.85).round().max(2.0) as usize;
            panels(
                mb,
                (f.0.mul(Mat4::t(c0, 0.0, -0.03)), c1 - c0, f.2),
                m,
                1,
                mat_case,
                0.016,
                0.035,
                0.006,
                true,
                0.0,
                0.003,
                0.12,
                Some("metal_galv"),
            );
            for k in 0..m {
                handle(
                    mb,
                    f.0.mul(Mat4::t(c0, 0.0, 0.005)),
                    (k as f32 + 0.88) * (c1 - c0) / m as f32,
                    f.2 * 0.5,
                    0.16,
                    "metal_dark",
                    true,
                );
            }
            let plac = ["paint_yellow", "plastic_white", "paint_red"][rr.choice(3)];
            placard(
                mb,
                f.0.mul(Mat4::t(0.0, 0.0, 0.01)),
                c0 + 0.12,
                f.2 * 0.65,
                0.2,
                0.14,
                plac,
            );
        } else {
            panels(
                mb,
                (f.0.mul(Mat4::t(0.0, 0.0, -0.03)), f.1, f.2),
                2,
                1,
                mat_case,
                0.016,
                0.035,
                0.006,
                true,
                0.0,
                0.003,
                0.0,
                None,
            );
        }
    }
    panels(
        mb,
        bf([-x - 0.02, -y - 0.02, 0.0], [x + 0.02, yc, h - 0.01], 'Z'),
        1,
        ((yc + y) / 0.9) as i32 as usize,
        mat_case,
        0.016,
        0.03,
        0.006,
        true,
        0.0,
        0.003,
        0.1,
        Some("metal_galv"),
    );
    let _ = mat_trim;
    panels(
        mb,
        bf([-x - 0.02, yc, 0.0], [x + 0.02, y + 0.02, h - 0.01], 'Z'),
        1,
        fans,
        mat_case,
        0.016,
        0.022,
        0.006,
        true,
        0.0,
        0.003,
        0.0,
        None,
    );
    let ny = ((yc + y) / 0.9) as i32 as usize;
    for yy in linspace_local(-y, yc, ny.max(2) + 1) {
        mb.boxm(
            [-x - 0.025, yy - 0.02, h + 0.012],
            [x + 0.025, yy + 0.02, h + 0.05],
            mat_case,
            0.008,
            None,
            None,
            "",
        );
    }
    let r = (w * 0.38).min((y - yc) / fans as f32 * 0.42);
    for k in 0..fans {
        let cy = yc + (y - yc) * (k as f32 + 0.5) / fans as f32;
        add_fan(
            mb,
            rot,
            rr,
            [0.0, cy, h + 0.006],
            r,
            0.16,
            5,
            None,
            true,
            mat_trim,
            "metal_alu",
            false,
            0.55,
        );
    }
    let hd = 0.62f32;
    let (zt, zb) = (h - 0.08, h * 0.45);
    for s in [-1.0f32, 1.0] {
        let v = [
            [s * (x - 0.12), -y, zb],
            [s * (x - 0.12), -y, zt],
            [s * (x - 0.12), -y - hd, zt - 0.28],
            [s * (x - 0.12), -y - hd, zb + 0.1],
        ];
        let v2: Vec<V3> = v.iter().map(|&p| [p[0] - s * 0.02, p[1], p[2]]).collect();
        let q: Vec<u32> = if s < 0.0 {
            vec![0, 1, 2, 3]
        } else {
            vec![3, 2, 1, 0]
        };
        let rev: Vec<u32> = q.iter().rev().copied().collect();
        mb.add(v.to_vec(), vec![rev], mat_case, None, None, false);
        mb.add(v2, vec![q], mat_case, None, None, false);
    }
    let w_ = x - 0.12;
    let f = face_frame(
        [-w_, -y - hd, zt - 0.28],
        [2.0 * w_, 0.0, 0.0],
        [0.0, hd, 0.28],
    );
    mb.boxm(
        [-0.03, -0.03, 0.0],
        [f.1 + 0.03, f.2, 0.02],
        mat_case,
        0.004,
        Some(f.0),
        None,
        "",
    );
    mb.boxm(
        [-w_, -y - hd - 0.01, zt - 0.4],
        [w_, -y - hd + 0.01, zt - 0.27],
        mat_case,
        0.0,
        None,
        None,
        "",
    );
    louvre(
        mb,
        face_frame(
            [-w_ + 0.02, -y - hd, zb + 0.1],
            [2.0 * w_ - 0.04, 0.0, 0.0],
            [0.0, 0.0, zt - 0.5 - zb],
        ),
        9,
        "metal_galv_dirty",
        0.09,
        0.008,
        40.0,
        true,
        0.12,
        false,
        0.0,
    );
    pipe(
        mb,
        &[
            [x + 0.02, -y * 0.2, z0 + 0.3],
            [x + 0.22, -y * 0.2, z0 + 0.3],
            [x + 0.22, -y * 0.2, 0.08],
            [x + 0.22, y + 0.5, 0.08],
        ],
        0.03,
        "paint_yellow",
        8,
        2.6,
        None,
        false,
    );
    valve(
        mb,
        [x + 0.22, -y * 0.2, z0 + 0.05],
        [0.0, 0.0, 1.0],
        0.028,
        "metal_dark",
        "paint_red",
        [1.0, 0.0, 0.0],
    );
    pipe(
        mb,
        &[
            [x + 0.02, y * 0.1, z0 + 0.1],
            [x + 0.12, y * 0.1, z0 + 0.1],
            [x + 0.12, y * 0.1, zc * 0.5],
            [x + 0.6, y * 0.1, 0.03],
        ],
        0.022,
        "plastic_white",
        8,
        2.6,
        None,
        false,
    );
    let fx = bf([-x, -y, z0], [x, y, h], 'x');
    mb.boxm(
        [fx.1 * 0.46, fx.2 * 0.35, 0.0],
        [fx.1 * 0.46 + 0.3, fx.2 * 0.35 + 0.42, 0.16],
        "metal_grey",
        0.012,
        Some(fx.0),
        None,
        "",
    );
    let p1 = fx.0.point([fx.1 * 0.46 + 0.15, fx.2 * 0.35, 0.08]);
    let p2 = fx.0.point([fx.1 * 0.46 + 0.15, -z0 + 0.03, 0.08]);
    let p3 = fx.0.point([fx.1 * 0.46 - 0.8, -z0 + 0.03, 0.5]);
    mb.tube(&[p1, p2, p3], 0.02, "metal_dark", 6, Some(0.06), true, None);
    for sx in [-1.0f32, 1.0] {
        for yy in [-y * 0.85, y * 0.85] {
            mb.cyl(
                [sx * (x + 0.03), yy, zc + 0.07],
                [sx * (x + 0.09), yy, zc + 0.07],
                0.035,
                "metal_dark",
                8,
                None,
                true,
                None,
                true,
            );
        }
    }
}

// ================================================================ big props (portas dos restantes)
fn k_chiller_bank(
    mb: &mut Builder,
    rr: &mut Rng,
    p: PropParams,
    rot: &mut Vec<(Arc<Mesh>, Mat4, (f32, usize))>,
) {
    let w = p.w.unwrap_or(4.6);
    let d = p.d.unwrap_or(3.2);
    let h = p.h.unwrap_or(1.5);
    let (mut nx, mut ny) = (p.nx.unwrap_or(3), p.ny.unwrap_or(2));
    let hoops = false;
    let guard_ = true;
    let mat_case = "metal_white";
    let mat_trim = GALV;
    let _ = (&mut nx, &mut ny);
    let x = w / 2.0;
    let y = d / 2.0;
    let zs = 0.24f32;
    skid(
        mb,
        w,
        d,
        zs,
        "metal_dark",
        ((w / 1.6) as i32).max(2) as usize,
    );
    mb.boxm(
        [-x, -y, zs],
        [x, y, zs + 0.14],
        mat_trim,
        0.015,
        None,
        None,
        "",
    );
    mb.boxm(
        [-x + 0.12, -y + 0.12, zs + 0.1],
        [x - 0.12, y - 0.12, h - 0.1],
        DARK,
        0.0,
        None,
        None,
        "",
    );
    let top = h - 0.28f32.min(h * 0.2);
    mb.boxm(
        [-x - 0.02, -y - 0.02, top],
        [x + 0.02, y + 0.02, h - 0.01],
        mat_case,
        0.012,
        None,
        None,
        "",
    );
    let mut svc_side: Option<(char, usize)> = None;
    for s in ['x', 'X', 'y', 'Y'] {
        let f = bf([-x, -y, zs + 0.14], [x, y, top], s);
        let m = ((f.1 / 1.2).round() as i32).max(2) as usize;
        let us = linspace_local(0.0, f.1, m + 1);
        let svc = if s == 'y' || s == 'Y' {
            rr.integers(0, m)
        } else {
            usize::MAX
        };
        svc_side = Some((s, svc));
        for k in 0..m {
            let (a, b) = (us[k], us[k + 1]);
            if k == svc {
                mb.boxm(
                    [a + 0.05, 0.01, -0.08],
                    [b - 0.05, f.2 - 0.01, -0.01],
                    mat_case,
                    0.0,
                    Some(f.0),
                    None,
                    "",
                );
                door(
                    mb,
                    f.0.mul(Mat4::t(0.0, 0.0, -0.01)),
                    a + 0.12,
                    0.08,
                    (b - a) - 0.24,
                    f.2 - 0.16,
                    mat_case,
                    true,
                    false,
                    None,
                );
                placard(
                    mb,
                    f.0.mul(Mat4::t(0.0, 0.0, 0.041)),
                    a + 0.25,
                    f.2 * 0.7,
                    0.16,
                    0.16,
                    "paint_yellow",
                );
            } else {
                louvre(
                    mb,
                    (
                        f.0.mul(Mat4::t(a + 0.05, 0.03, -0.015)),
                        b - a - 0.1,
                        f.2 - 0.06,
                    ),
                    ((f.2 / 0.062) as i32).max(8) as usize,
                    "metal_louvre_dark",
                    0.055,
                    0.006,
                    30.0,
                    true,
                    0.09,
                    false,
                    0.0,
                );
                if f.2 > 1.4 {
                    mb.boxm(
                        [a, f.2 * 0.5 - 0.03, -0.05],
                        [b, f.2 * 0.5 + 0.03, 0.012],
                        mat_trim,
                        0.0,
                        Some(f.0),
                        None,
                        "",
                    );
                }
            }
        }
        for &u in &us {
            let mt = if u == us[0] || u == us[m] {
                mat_case
            } else {
                mat_trim
            };
            mb.boxm(
                [u - 0.045, 0.0, -0.09],
                [u + 0.045, f.2, 0.016],
                mt,
                0.008,
                Some(f.0),
                None,
                "",
            );
        }
        if hoops && (s == 'x' || s == 'X') {
            let n = ((f.1 / 1.25) as i32).max(3) as usize;
            for u in linspace_local(0.2, f.1 - 0.2, n) {
                let pts = [
                    f.0.point([u, -0.3, 0.34]),
                    f.0.point([u, f.2 * 0.97, 0.34]),
                    f.0.point([u, f.2 + (h - top) + 0.12, -0.1]),
                    f.0.point([u, f.2 + (h - top), -0.45]),
                ];
                mb.tube(&pts, 0.04, mat_trim, 8, Some(0.3), true, None);
                mb.cyl(
                    f.0.point([u, f.2 * 0.4, 0.34]),
                    f.0.point([u, f.2 * 0.4, 0.0]),
                    0.025,
                    mat_trim,
                    6,
                    None,
                    false,
                    None,
                    true,
                );
            }
        }
        let _ = svc_side;
    }
    panels(
        mb,
        bf(
            [-x - 0.02, -y - 0.02, 0.0],
            [x + 0.02, y + 0.02, h - 0.012],
            'Z',
        ),
        nx,
        ny,
        mat_case,
        0.016,
        0.022,
        0.006,
        true,
        0.0,
        0.003,
        0.1,
        Some("metal_galv"),
    );
    let r = 0.39 * (w / nx as f32).min(d / ny as f32);
    for j in 0..ny {
        for i in 0..nx {
            let c = [
                (i as f32 + 0.5) * w / nx as f32 - x,
                (j as f32 + 0.5) * d / ny as f32 - y,
                h + 0.006,
            ];
            add_fan(
                mb,
                rot,
                rr,
                c,
                r,
                0.12 + 0.2 * r,
                6,
                None,
                guard_,
                mat_trim,
                "metal_alu",
                true,
                0.5,
            );
        }
    }
    pipe(
        mb,
        &[
            [x - 0.02, y * 0.55, zs + 0.5],
            [x + 0.3, y * 0.55, zs + 0.5],
            [x + 0.3, y * 0.55, 0.08],
            [x + 0.3, -y, 0.08],
        ],
        0.055,
        "kit_insul",
        12,
        2.6,
        None,
        true,
    );
    pipe(
        mb,
        &[
            [x - 0.02, y * 0.75, zs + 0.36],
            [x + 0.45, y * 0.75, zs + 0.36],
            [x + 0.45, y * 0.75, 0.06],
            [x + 0.45, -y, 0.06],
        ],
        0.035,
        "kit_insul",
        10,
        2.6,
        None,
        true,
    );
    valve(
        mb,
        [x + 0.3, 0.0, 0.08],
        [0.0, 1.0, 0.0],
        0.05,
        "metal_dark",
        "paint_red",
        [0.0, 0.0, 1.0],
    );
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            let f = Mat4::t(sx * (x - 0.08), sy * (y + 0.02), h - 0.02);
            mb.boxm(
                [-0.05, -0.008, 0.0],
                [0.05, 0.008, 0.11],
                mat_trim,
                0.0,
                Some(f),
                None,
                "",
            );
        }
    }
}

fn k_cooling_tower(
    mb: &mut Builder,
    rr: &mut Rng,
    p: PropParams,
    rot: &mut Vec<(Arc<Mesh>, Mat4, (f32, usize))>,
) {
    let w = p.w.unwrap_or(4.6);
    let d = p.d.unwrap_or(7.0);
    let h = p.h.unwrap_or(3.6);
    let nx = p.nx.unwrap_or(1);
    let ny = p.ny.unwrap_or(1);
    let frame = "rail";
    let intake = "y";
    let hoops = true;
    let ladder_ = true;
    let pipes = true;
    let guard_ = false;
    let mat_case = "metal_white";
    let mat_trim = GALV;
    let (zs, zb) = (0.32f32, 0.32 + 0.55f32.min(h * 0.16));
    let (x, y) = (w / 2.0, d / 2.0);
    let _ = mat_case;
    skid(
        mb,
        w,
        d,
        zs,
        "metal_dark",
        ((w / 1.5) as i32).max(3) as usize,
    );
    mb.boxm(
        [-x - 0.06, -y - 0.06, zs],
        [x + 0.06, y + 0.06, zb],
        mat_case,
        0.02,
        None,
        None,
        "",
    );
    for z in [zs + 0.02, zb - 0.03] {
        mb.boxm(
            [-x - 0.1, -y - 0.1, z],
            [x + 0.1, y + 0.1, z + 0.05],
            mat_trim,
            0.012,
            None,
            None,
            "",
        );
    }
    mb.boxm(
        [-x + 0.14, -y + 0.14, zb],
        [x - 0.14, y - 0.14, h - 0.06],
        DARK,
        0.0,
        None,
        None,
        "",
    );
    let cp = 0.13f32;
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            let xx = sx * (x - cp / 2.0);
            let yy = sy * (y - cp / 2.0);
            mb.boxm(
                [xx - cp / 2.0, yy - cp / 2.0, zb],
                [xx + cp / 2.0, yy + cp / 2.0, h],
                mat_trim,
                0.02,
                None,
                None,
                "",
            );
        }
    }
    let (lo, hi) = ([-x, -y, zb], [x, y, h - 0.02]);
    for s in ['x', 'X', 'y', 'Y'] {
        let f = bf(lo, hi, s);
        let n = ((f.1 - 2.0 * cp) / 1.15).round().max(2.0) as usize;
        let us = linspace_local(cp, f.1 - cp, n + 1);
        if intake.contains(s.to_ascii_lowercase()) {
            let tp = (f.2 * 0.14).min(0.34);
            mb.boxm(
                [cp, f.2 - tp, -0.14],
                [f.1 - cp, f.2, -0.005],
                mat_case,
                0.01,
                Some(f.0),
                None,
                "",
            );
            for k in 0..n {
                let (a, b) = (us[k], us[k + 1]);
                let nv = if f.2 > 2.6 { 2 } else { 1 };
                let vs = linspace_local(0.05, f.2 - tp, nv + 1);
                for j in 0..nv {
                    let (c0, c1) = (vs[j], vs[j + 1]);
                    louvre(
                        mb,
                        (
                            f.0.mul(Mat4::t(a + 0.03, c0 + 0.02, -0.03)),
                            b - a - 0.06,
                            c1 - c0 - 0.05,
                        ),
                        ((c1 - c0) / 0.135) as i32 as usize,
                        "metal_louvre_dark",
                        0.15,
                        0.012,
                        42.0,
                        true,
                        0.2,
                        false,
                        0.02,
                    );
                    mb.boxm(
                        [a, c1 - 0.035, -0.09],
                        [b, c1 + 0.025, 0.012],
                        mat_trim,
                        0.006,
                        Some(f.0),
                        None,
                        "",
                    );
                }
            }
            for &u in &us {
                mb.boxm(
                    [u - 0.035, 0.0, -0.12],
                    [u + 0.035, f.2 - 0.02, 0.025],
                    mat_trim,
                    0.008,
                    Some(f.0),
                    None,
                    "",
                );
            }
        } else {
            panels(
                mb,
                (f.0.mul(Mat4::t(cp, 0.0, -0.05)), f.1 - 2.0 * cp, f.2),
                n,
                if f.2 > 2.4 { 2 } else { 1 },
                mat_case,
                0.016,
                0.022,
                0.006,
                true,
                0.0,
                0.003,
                0.0,
                None,
            );
            let mut sub = Builder::new("rib");
            sub.boxm(
                [-0.028, 0.1, -0.02],
                [0.028, f.2 - 0.12, 0.016],
                mat_case,
                0.012,
                None,
                None,
                "",
            );
            let mut ks: Vec<Mat4> = Vec::new();
            for k in 0..n {
                let (a, b) = (us[k], us[k + 1]);
                let m = ((b - a) / 0.24).max(2.0) as usize;
                for j in 0..m {
                    ks.push(f.0.mul(Mat4::t(
                        a + (b - a) * (j as f32 + 0.5) / m as f32,
                        0.0,
                        -0.005,
                    )));
                }
            }
            mb.stamp_mb(&sub, &ks, true);
            for &u in &us[1..us.len() - 1] {
                mb.boxm(
                    [u - 0.04, 0.0, -0.03],
                    [u + 0.04, f.2, 0.03],
                    mat_trim,
                    0.01,
                    Some(f.0),
                    None,
                    "",
                );
            }
            if hoops {
                let ins = (w * 0.14).min(0.55);
                for &u in &us {
                    let pts = [
                        f.0.point([u, -0.2, 0.10]),
                        f.0.point([u, f.2 + 0.09, 0.10]),
                        f.0.point([u, f.2 + 0.09, -ins]),
                        f.0.point([u, 0.0, -ins]),
                    ];
                    mb.tube(&pts, 0.035, mat_trim, 8, Some(0.22), true, None);
                    for q in linspace_local(0.3, f.2 - 0.4, 3) {
                        mb.boxm(
                            [u - 0.03, q, 0.0],
                            [u + 0.03, q + 0.05, 0.09],
                            mat_trim,
                            0.0,
                            Some(f.0),
                            None,
                            "",
                        );
                    }
                }
            }
            let k = (n / 2).max(1);
            let dw = 0.75f32.min(us[1] - us[0] - 0.2);
            door(
                mb,
                f.0,
                us[k - 1] + 0.12,
                0.12,
                dw,
                (f.2 - 0.4).min(1.5),
                mat_case,
                true,
                true,
                Some(mat_trim),
            );
            placard(
                mb,
                f.0.mul(Mat4::t(0.0, 0.0, 0.018)),
                us[us.len() - 2] + 0.25,
                f.2 * 0.62,
                0.34,
                0.2,
                "plastic_white",
            );
            placard(
                mb,
                f.0.mul(Mat4::t(0.0, 0.0, 0.018)),
                us[us.len() - 2] + 0.28,
                f.2 * 0.62 - 0.26,
                0.2,
                0.2,
                "paint_yellow",
            );
        }
    }
    let f = bf(
        [-x - 0.03, -y - 0.03, 0.0],
        [x + 0.03, y + 0.03, h - 0.02],
        'Z',
    );
    panels(
        mb,
        f,
        ((w / 1.5) as i32).max(2) as usize,
        ((d / 1.4) as i32).max(2) as usize,
        mat_case,
        0.014,
        0.035,
        0.006,
        true,
        0.0,
        0.003,
        0.12,
        Some("metal_galv"),
    );
    let zd = h + 0.015;
    for s in ['x', 'X', 'y', 'Y'] {
        let ff = bf(
            [-x - 0.05, -y - 0.05, h - 0.12],
            [x + 0.05, y + 0.05, h + 0.05],
            s,
        );
        mb.boxm(
            [0.0, 0.0, -0.006],
            [ff.1, ff.2, 0.012],
            mat_trim,
            0.004,
            Some(ff.0),
            None,
            "",
        );
    }
    let mut cs: Vec<(f32, f32)> = Vec::new();
    let fr;
    if nx * ny == 1 {
        fr = (w * 0.31).min(d * 0.31).min(2.0);
        cs.push((0.0, if d < w * 1.3 { 0.0 } else { y - fr * 1.25 }));
    } else {
        fr = 0.39 * (w / nx as f32).min(d / ny as f32);
        for j in 0..ny {
            for i in 0..nx {
                cs.push((
                    (i as f32 + 0.5) * w / nx as f32 - x,
                    (j as f32 + 0.5) * d / ny as f32 - y,
                ));
            }
        }
    }
    let sh = 0.24 * fr + 0.24;
    for &(cx, cy) in &cs {
        add_fan(
            mb,
            rot,
            rr,
            [cx, cy, zd],
            fr,
            sh,
            if fr > 0.9 { 9 } else { 7 },
            None,
            guard_,
            mat_trim,
            "metal_alu",
            true,
            0.29,
        );
        if fr > 0.9 {
            let a = if cx != 0.0 || cy != 0.0 {
                (-cy).atan2(-cx + 0.01).to_degrees()
            } else {
                45.0
            };
            let pp = add([cx, cy, zd], p_deg(a, fr + 0.42, 0.0));
            if pp[0].abs() < x - 0.3 && pp[1].abs() < y - 0.3 {
                mb.boxm(
                    [pp[0] - 0.2, pp[1] - 0.16, pp[2]],
                    [pp[0] + 0.2, pp[1] + 0.16, pp[2] + 0.12],
                    "metal_dark",
                    0.01,
                    None,
                    None,
                    "",
                );
                let gm = if rr.random() < 0.4 {
                    "metal_green"
                } else {
                    "metal_grey"
                };
                mb.cyl(
                    [pp[0] - 0.22, pp[1], pp[2] + 0.26],
                    [pp[0] + 0.22, pp[1], pp[2] + 0.26],
                    0.14,
                    gm,
                    14,
                    None,
                    true,
                    None,
                    true,
                );
                for k in linspace_local(-0.15, 0.15, 6) {
                    lathe(
                        mb,
                        &[(0.165, -0.006), (0.165, 0.006)],
                        "metal_grey",
                        14,
                        Some(Mat4::tv([pp[0] + k, pp[1], pp[2] + 0.26]).mul(Mat4::r(90.0, 1))),
                        None,
                        0.0,
                        360.0,
                        true,
                    );
                }
            }
        }
    }
    let ymin = cs.iter().map(|c| c.1).fold(f32::MAX, f32::min) - fr - 0.2;
    if ymin - (-y) > 0.9 {
        let l = ymin - (-y) - 0.3;
        for sx in [-1.0f32, 1.0] {
            let (a, b) = {
                let (p1, p2) = (sx * 0.15, sx * (x - 0.55));
                if p1 < p2 {
                    (p1, p2)
                } else {
                    (p2, p1)
                }
            };
            mb.boxm(
                [a, -y + 0.2, zd],
                [b, -y + 0.2 + l, zd + 0.2],
                mat_case,
                0.02,
                None,
                None,
                "",
            );
            let k = ((l / 0.8) as i32).max(2) as usize;
            for i in 0..k {
                let y0 = -y + 0.2 + l * i as f32 / k as f32;
                mb.boxm(
                    [a - 0.03, y0 + 0.012, zd + 0.2],
                    [
                        b + 0.03,
                        y0 + l / k as f32 - 0.012,
                        zd + 0.235 + rr.uniform(0.0, 0.01),
                    ],
                    mat_case,
                    0.01,
                    None,
                    None,
                    "",
                );
                handle(
                    mb,
                    Mat4::t(0.0, 0.0, zd + 0.235),
                    (a + b) / 2.0,
                    y0 + l / k as f32 / 2.0,
                    0.2,
                    "metal_dark",
                    false,
                );
            }
        }
        if pipes {
            let yy = -y + 0.2 + l * 0.5;
            let pr = 0.11;
            pipe(
                mb,
                &[
                    [x + 0.42, yy, 0.3],
                    [x + 0.42, yy, h + 0.62],
                    [-x * 0.45, yy, h + 0.62],
                    [-x * 0.45, yy, h + 0.2],
                ],
                pr,
                mat_trim,
                14,
                2.6,
                Some(0.28),
                false,
            );
            mb.cyl(
                [x * 0.45, yy, h + 0.62],
                [x * 0.45, yy, h + 0.2],
                pr,
                mat_trim,
                14,
                None,
                true,
                None,
                true,
            );
            valve(
                mb,
                [x + 0.42, yy, h * 0.45],
                [0.0, 0.0, 1.0],
                pr,
                "metal_dark",
                "paint_red",
                [1.0, 0.0, 0.0],
            );
            flange(
                mb,
                [x * 0.45, yy, h + 0.3],
                [0.0, 0.0, 1.0],
                pr,
                mat_trim,
                0.03,
                18,
                8,
            );
            flange(
                mb,
                [-x * 0.45, yy, h + 0.3],
                [0.0, 0.0, 1.0],
                pr,
                mat_trim,
                0.03,
                18,
                8,
            );
            for z in [h * 0.25, h * 0.75] {
                mb.beam(
                    [x, yy, z],
                    [x + 0.42, yy, z],
                    0.06,
                    0.04,
                    mat_trim,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
    } else if pipes {
        pipe(
            mb,
            &[
                [x + 0.05, -y * 0.6, h * 0.8],
                [x + 0.42, -y * 0.6, h * 0.8],
                [x + 0.42, -y * 0.6, 0.3],
                [x + 0.42, y * 0.2, 0.3],
            ],
            0.1,
            mat_trim,
            14,
            2.6,
            Some(0.25),
            false,
        );
        valve(
            mb,
            [x + 0.42, -y * 0.6, h * 0.4],
            [0.0, 0.0, 1.0],
            0.1,
            "metal_dark",
            "paint_red",
            [1.0, 0.0, 0.0],
        );
        flange(
            mb,
            [x + 0.07, -y * 0.6, h * 0.8],
            [1.0, 0.0, 0.0],
            0.1,
            mat_trim,
            0.03,
            18,
            8,
        );
    }
    for (k, &(yy, q)) in [(y * 0.72, 0.07f32), (y * 0.5, 0.05), (y * 0.32, 0.035)]
        .iter()
        .enumerate()
    {
        pipe(
            mb,
            &[
                [x + 0.02, yy, zs + 0.2],
                [x + 0.3, yy, zs + 0.2],
                [x + 0.3, yy, 0.0],
            ],
            q,
            if k == 0 { mat_trim } else { "metal_dark" },
            10,
            2.6,
            None,
            false,
        );
        if k > 0 {
            valve(
                mb,
                [x + 0.3, yy, 0.24],
                [0.0, 0.0, 1.0],
                q * 0.8,
                "metal_dark",
                "paint_red",
                [1.0, 0.0, 0.0],
            );
        }
    }
    let fx = bf(lo, hi, 'X');
    mb.boxm(
        [fx.1 * 0.5 - 0.25, fx.2 * 0.4, 0.03],
        [fx.1 * 0.5 + 0.25, fx.2 * 0.4 + 0.7, 0.22],
        "metal_grey",
        0.012,
        Some(fx.0),
        None,
        "",
    );
    handle(
        mb,
        fx.0.mul(Mat4::t(0.0, 0.0, 0.22)),
        fx.1 * 0.5 + 0.17,
        fx.2 * 0.4 + 0.35,
        0.12,
        "metal_dark",
        true,
    );
    let p1 = fx.0.point([fx.1 * 0.5, fx.2 * 0.4, 0.12]);
    let p2 = fx.0.point([fx.1 * 0.5, -zb + 0.05, 0.12]);
    mb.tube(&[p1, p2], 0.02, "metal_dark", 6, None, true, None);
    if frame == "cage" {
        // não usado pelo backdrop
    }
    if ladder_ {
        ladder(
            mb,
            [-x - 0.3, y * 0.45, 0.0],
            [-x - 0.3, y * 0.45, h + 0.05],
            [-1.0, 0.0, 0.0],
            mat_trim,
            0.46,
            h > 3.2,
            2.1,
            0.28,
            1.0,
            true,
        );
    }
}

fn k_lattice_mast(mb: &mut Builder, rr: &mut Rng, p: PropParams) {
    let h = p.h.unwrap_or(22.0);
    let w = p.w.unwrap_or(1.15);
    let panels = p.panels.unwrap_or(9);
    let drums = p.drums.unwrap_or(5);
    let square = true;
    let taper = 0.75f32;
    let ladder_ = true;
    let steel_mat = GALV;
    let ns = if square { 4 } else { 3 };
    let r0 = w / 2.0 / (PI / ns as f32).sin();
    let a0 = if square { 45.0 } else { 90.0 };
    let ang: Vec<f32> = (0..ns).map(|k| a0 + k as f32 * 360.0 / ns as f32).collect();
    let rad = |z: f32| -> f32 { r0 * (1.0 - (1.0 - taper) * z / h) };
    let leg = |k: usize, z: f32| -> V3 { p_deg(ang[k % ns], rad(z), z) };
    mb.boxm(
        [-w * 0.95, -w * 0.95, -0.02],
        [w * 0.95, w * 0.95, 0.3],
        "concrete_dirty",
        0.04,
        None,
        None,
        "",
    );
    let nb = ((h / (w * 1.02)).round() as i32).max(6) as usize;
    let zs = linspace_local(0.3, h, nb + 1);
    for k in 0..ns {
        let bp = p_deg(ang[k], rad(0.0), 0.0);
        mb.cbox(
            [bp[0], bp[1], 0.32],
            [0.34, 0.34, 0.04],
            steel_mat,
            0.005,
            ang[k],
            None,
            "",
        );
        let pts: Vec<V3> = [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .iter()
            .map(|&(a, b)| [bp[0] + a * 0.12, bp[1] + b * 0.12, 0.34])
            .collect();
        bolts(mb, &pts, [0.0, 0.0, 1.0], 0.02, steel_mat, Some(0.05));
        let secs = linspace_local(0.3, h, 5);
        for wsec in secs.windows(2) {
            let (z0, z1) = (wsec[0], wsec[1]);
            if square {
                let _d = mul(p_deg(ang[k], 1.0, 0.0), -1.0);
                mb.angle(
                    leg(k, z0),
                    leg(k, z1),
                    0.11,
                    steel_mat,
                    0.016,
                    p_deg(ang[k] - 45.0, -1.0, 0.0),
                    None,
                );
            } else {
                mb.cyl(
                    leg(k, z0),
                    leg(k, z1),
                    0.055,
                    steel_mat,
                    10,
                    None,
                    true,
                    None,
                    true,
                );
            }
            let pp = leg(k, z1);
            if z1 < h - 0.1 {
                mb.cbox(pp, [0.2, 0.2, 0.05], steel_mat, 0.004, ang[k], None, "");
                let pts2: Vec<V3> = (0..4)
                    .map(|q| add(pp, p_deg(ang[k] + q as f32 * 90.0 + 45.0, 0.1, 0.025)))
                    .collect();
                bolts(mb, &pts2, [0.0, 0.0, 1.0], 0.015, steel_mat, None);
            }
        }
    }
    for (i, wsec) in zs.windows(2).enumerate() {
        let (z0, z1) = (wsec[0], wsec[1]);
        for k in 0..ns {
            let (a, b, c, d) = (leg(k, z0), leg(k + 1, z0), leg(k + 1, z1), leg(k, z1));
            let n = p_deg(ang[k] + 180.0 / ns as f32, 1.0, 0.0);
            let sw = 0.055f32;
            mb.angle(a, b, sw, steel_mat, 0.008, n, None);
            mb.angle(
                add(a, mul(n, 0.012)),
                add(c, mul(n, 0.012)),
                sw,
                steel_mat,
                0.008,
                n,
                None,
            );
            mb.angle(
                sub(b, mul(n, 0.012)),
                sub(d, mul(n, 0.012)),
                sw,
                steel_mat,
                0.008,
                n,
                None,
            );
            let x = unit(sub(b, a));
            for (pp, s) in [(a, 1.0f32), (b, -1.0)] {
                let o = add(
                    add(
                        add(pp, mul(x, if s > 0.0 { 0.02 } else { -0.2 })),
                        [0.0, 0.0, -0.12],
                    ),
                    mul(n, 0.016),
                );
                let (f, _, _) = face_frame(o, mul(x, 0.18), [0.0, 0.0, 0.24]);
                mb.boxm(
                    [0.0, 0.0, 0.0],
                    [0.18, 0.24, 0.01],
                    steel_mat,
                    0.0,
                    Some(f),
                    None,
                    "",
                );
            }
            let center = mul(add(add(a, b), add(c, d)), 0.25);
            mb.beam(
                add(center, [0.0, 0.0, -0.06]),
                add(center, [0.0, 0.0, 0.06]),
                0.12,
                0.02,
                steel_mat,
                n,
                0.0,
                None,
            );
        }
        if i % 3 == 0 {
            for k in 0..ns / 2 {
                mb.angle(
                    leg(k, z0),
                    leg(k + 2, z0),
                    0.05,
                    steel_mat,
                    0.008,
                    [0.0, 0.0, 1.0],
                    None,
                );
            }
        }
    }
    let poly: Vec<[f32; 2]> = (0..ns)
        .map(|k| {
            let pp = leg(k, h);
            [pp[0] * 1.06, pp[1] * 1.06]
        })
        .collect();
    mb.prism(
        &poly,
        h - 0.02,
        h + 0.03,
        steel_mat,
        true,
        true,
        true,
        None,
        None,
    );
    if ladder_ {
        let yy = rad(0.0) * (PI / ns as f32).cos();
        let y1 = rad(h) * (PI / ns as f32).cos();
        ladder(
            mb,
            [0.0, -yy + 0.16, 0.4],
            [0.0, -y1 + 0.13, h],
            [0.0, 1.0, 0.0],
            steel_mat,
            0.38,
            false,
            2.2,
            0.1,
            0.0,
            true,
        );
    }
    let f = if square { ns / 2 } else { 1 };
    let mid = |z: f32, off: f32| -> V3 {
        p_deg(
            ang[f] + 180.0 / ns as f32,
            rad(z) * (PI / ns as f32).cos() + off,
            z,
        )
    };
    let n = p_deg(ang[f] + 180.0 / ns as f32, 1.0, 0.0);
    let t = unit(cross([0.0, 0.0, 1.0], n));
    for s in [-1.0f32, 1.0] {
        mb.beam(
            add(mid(0.5, 0.09), mul(t, s * 0.24)),
            add(mid(h * 0.97, 0.09), mul(t, s * 0.24)),
            0.02,
            0.07,
            steel_mat,
            n,
            0.0,
            None,
        );
    }
    let mut z = 0.8f32;
    while z < h * 0.97 {
        mb.beam(
            sub(mid(z, 0.07), mul(t, 0.24)),
            add(mid(z, 0.07), mul(t, 0.24)),
            0.03,
            0.02,
            steel_mat,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        z += 0.6;
    }
    let zt_: Vec<f32> = arange_local(0.15, h * 0.97, 1.2);
    for k in 0..15 {
        let o = (k % 8) as f32 - 3.5;
        let off = o * 0.055;
        let top_z = h * rr.uniform(0.55, 0.97);
        let zz: Vec<f32> = zt_.iter().copied().filter(|&zz| zz < top_z).collect();
        let pts: Vec<V3> = zz
            .iter()
            .map(|&zz| {
                add(
                    mid(
                        zz.max(0.15),
                        0.13 + if k > 7 { 0.04 } else { 0.0 } + rr.uniform(0.0, 0.015),
                    ),
                    mul(t, off + rr.normal(0.006)),
                )
            })
            .collect();
        let rchoice = [0.012f32, 0.016, 0.022][rr.choice(3)];
        mb.tube(&pts, rchoice, "rubber_black", 5, Some(0.2), true, None);
        if pts.len() > 2 && k < 12 {
            let q = *pts.last().unwrap();
            let e = leg(
                rr.integers(0, ns),
                (h - 0.2).min(q[2] + rr.uniform(0.2, 1.2)),
            );
            mb.tube(
                &[
                    q,
                    add(q, [0.0, 0.0, 0.3]),
                    add(
                        add(mul(q, 0.4), mul(e, 0.6)),
                        mul(sub(e, [0.0, 0.0, e[2]]), 0.25),
                    ),
                    sub(
                        add(mul(q, 0.4), mul(e, 0.6)),
                        [0.0, 0.0, rr.uniform(0.2, 0.6)],
                    ),
                    sub(
                        add(
                            add(mul(q, 0.4), mul(e, 0.6)),
                            mul(sub(e, [0.0, 0.0, e[2]]), 0.25),
                        ),
                        [0.0, 0.0, rr.uniform(0.2, 0.6)],
                    ),
                    e,
                ],
                0.012,
                "rubber_black",
                5,
                Some(0.25),
                true,
                None,
            );
        }
    }
    let rows_n = ((panels as f32 / 4.0).ceil() as usize).max(1);
    for i in 0..panels {
        let row = i / 4;
        let lp = h * 0.2 * rr.uniform(0.55, 1.12);
        let zc = h * (0.955 - 0.20 * row as f32) - lp / 2.0 + rr.uniform(-0.5, 0.9);
        let a = (i % 4) as f32 * 90.0 + rr.uniform(-20.0, 20.0) + row as f32 * 38.0 + 20.0;
        let so = r0 + rr.uniform(0.45, 0.95);
        let c = p_deg(a, so, zc);
        let x = p_deg(a + 90.0, 1.0, 0.0);
        let nn = p_deg(a, 1.0, 0.0);
        mb.cyl(
            sub(sub(c, mul(nn, 0.2)), [0.0, 0.0, lp * 0.56]),
            add(sub(c, mul(nn, 0.2)), [0.0, 0.0, lp * 0.56]),
            0.042,
            steel_mat,
            10,
            None,
            true,
            None,
            true,
        );
        for s in [-1.0f32, 1.0] {
            let zz = zc + s * lp * 0.36;
            let rp = rad(zz.clamp(0.0, h)) * 0.82;
            for e in [-1.0f32, 1.0] {
                mb.beam(
                    add(p_deg(a, rp, zz), mul(x, e * 0.2)),
                    add(add(sub(c, mul(nn, 0.2)), [0.0, 0.0, zz]), mul(x, e * 0.03)),
                    0.05,
                    0.05,
                    steel_mat,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
            mb.cbox(
                add(sub(c, mul(nn, 0.11)), [0.0, 0.0, zz]),
                [0.2, 0.16, 0.12],
                steel_mat,
                0.01,
                a,
                None,
                "",
            );
        }
        if rr.random() < 0.42 {
            let q = rr.uniform(0.14, 0.22);
            lathe(
                mb,
                &[
                    (0.0, -lp / 2.0),
                    (q * 0.9, -lp / 2.0),
                    (q, -lp / 2.0 + 0.05),
                    (q, lp / 2.0 - 0.06),
                    (q * 0.86, lp / 2.0),
                    (0.0, lp / 2.0 + 0.03),
                ],
                "kit_radome",
                20,
                Some(Mat4::tv(add(c, mul(nn, 0.16)))),
                None,
                0.0,
                360.0,
                true,
            );
            for s in [-1.0f32, 1.0] {
                lathe(
                    mb,
                    &[
                        (q, s * lp * 0.36 - 0.03),
                        (q + 0.012, s * lp * 0.36 - 0.03),
                        (q + 0.012, s * lp * 0.36 + 0.03),
                        (q, s * lp * 0.36 + 0.03),
                    ],
                    steel_mat,
                    20,
                    Some(Mat4::tv(add(c, mul(nn, 0.16)))),
                    None,
                    0.0,
                    360.0,
                    true,
                );
            }
        } else {
            let pw = [0.3f32, 0.38, 0.46][rr.choice(3)];
            let pd = 0.16f32;
            let m = Mat4::tv(c)
                .mul(Mat4::r(a, 2))
                .mul(Mat4::r(rr.uniform(1.0, 5.0), 1));
            let b = 0.045f32;
            let poly = [
                [-0.02f32, -pw / 2.0],
                [pd - b, -pw / 2.0],
                [pd - b * 0.3, -pw / 2.0 + b * 0.35],
                [pd, -pw / 2.0 + b],
                [pd, pw / 2.0 - b],
                [pd - b * 0.3, pw / 2.0 - b * 0.35],
                [pd - b, pw / 2.0],
                [-0.02, pw / 2.0],
            ];
            let mut pan_b = Builder::new("pan");
            pan_b.prism(
                &poly,
                -lp / 2.0,
                lp / 2.0,
                "kit_radome",
                true,
                true,
                true,
                None,
                None,
            );
            let poly_scaled: Vec<[f32; 2]> =
                poly.iter().map(|&[x, y]| [x * 0.97, y * 0.97]).collect();
            for zz in [-lp / 2.0 - 0.02, lp / 2.0] {
                pan_b.prism(
                    &poly_scaled,
                    zz,
                    zz + 0.02,
                    "plastic_white",
                    true,
                    true,
                    true,
                    None,
                    None,
                );
            }
            for e in linspace_local(-0.6, 0.6, 5) {
                let yy = e * pw / 2.0;
                pan_b.cyl(
                    [pd * 0.4, yy, -lp / 2.0 - 0.09],
                    [pd * 0.4, yy, -lp / 2.0 - 0.01],
                    0.016,
                    "metal_dark",
                    6,
                    None,
                    true,
                    None,
                    true,
                );
            }
            mb.stamp_mb(&pan_b, &[m], true);
            for e in [-0.1f32, 0.0, 0.1] {
                let q0 = m.point([pd * 0.4, e, -lp / 2.0 - 0.08]);
                mb.tube(
                    &[
                        q0,
                        sub(q0, [0.0, 0.0, rr.uniform(0.2, 0.4)]),
                        p_deg(a, r0 * 1.05, zc - lp / 2.0 - rr.uniform(0.2, 0.9)),
                        p_deg(a, r0 * 0.9, zc - lp / 2.0 - 1.2),
                    ],
                    0.011,
                    "rubber_black",
                    5,
                    Some(0.15),
                    true,
                    None,
                );
            }
        }
        if rr.random() < 0.7 {
            let m = Mat4::tv(sub(
                c,
                add(mul(nn, 0.34), [0.0, 0.0, lp * rr.uniform(0.05, 0.3)]),
            ))
            .mul(Mat4::r(a, 2));
            mb.boxm(
                [-0.1, -0.16, -0.25],
                [0.05, 0.16, 0.25],
                "metal_white",
                0.015,
                Some(m),
                None,
                "",
            );
            let mut fb = Builder::new("fin");
            fb.boxm(
                [-0.13, -0.004, -0.22],
                [-0.1, 0.004, 0.22],
                "metal_grey",
                0.0,
                None,
                None,
                "",
            );
            let ms: Vec<Mat4> = linspace_local(-0.14, 0.14, 9)
                .iter()
                .map(|&y| m.mul(Mat4::t(0.0, y, 0.0)))
                .collect();
            mb.stamp_mb(&fb, &ms, true);
        }
    }
    for i in 0..drums {
        let zz = h * (0.28 + 0.42 * (i as f32 + 0.5) / drums.max(1) as f32) + rr.uniform(-0.5, 0.5);
        let a = rr.uniform(0.0, 360.0);
        let q = [0.3f32, 0.42, 0.55][rr.choice(3)];
        let so = rad(zz) + 0.35 + q * 0.4;
        let m = Mat4::tv(p_deg(a, so, zz))
            .mul(Mat4::r(a, 2))
            .mul(Mat4::r(90.0, 1));
        let dp = q * 0.95;
        lathe(
            mb,
            &[
                (0.0, -dp * 0.45),
                (q * 0.45, -dp * 0.45),
                (q, -dp * 0.12),
                (q, dp * 0.5),
                (q * 1.03, dp * 0.5),
                (q * 1.03, dp * 0.56),
                (q * 0.6, dp * 0.64),
                (0.0, dp * 0.67),
            ],
            "kit_radome",
            28,
            Some(m),
            None,
            0.0,
            360.0,
            true,
        );
        lathe(
            mb,
            &[
                (q * 1.0, dp * 0.1),
                (q * 1.035, dp * 0.1),
                (q * 1.035, dp * 0.16),
                (q, dp * 0.16),
            ],
            steel_mat,
            28,
            Some(m),
            None,
            0.0,
            360.0,
            true,
        );
        mb.cyl(
            p_deg(a, rad(zz) * 0.7, zz),
            p_deg(a, so - dp * 0.4, zz),
            0.05,
            steel_mat,
            8,
            None,
            true,
            None,
            true,
        );
        mb.cyl(
            p_deg(a, rad(zz) * 0.8, zz - 0.6),
            p_deg(a, rad(zz) * 0.8 + 0.2, zz + 0.6),
            0.045,
            steel_mat,
            8,
            None,
            true,
            None,
            true,
        );
        mb.cyl(
            p_deg(a, rad(zz) * 0.8, zz - 0.5),
            p_deg(a, so - dp * 0.3, zz - q * 0.5),
            0.02,
            steel_mat,
            6,
            None,
            true,
            None,
            true,
        );
        mb.tube(
            &[
                p_deg(a, so - dp * 0.45, zz),
                p_deg(a, so - dp * 0.45 - 0.12, zz - 0.3),
                p_deg(a, rad(zz), zz - 0.7),
                p_deg(a, rad(zz) * 0.95, zz - 1.6),
            ],
            0.014,
            "rubber_black",
            5,
            Some(0.1),
            true,
            None,
        );
    }
    for k in 0..3 {
        let pp = leg(k, h);
        let l = rr.uniform(1.2, 3.0);
        mb.cyl(
            pp,
            add(pp, [0.0, 0.0, 0.5]),
            0.03,
            steel_mat,
            8,
            None,
            true,
            None,
            true,
        );
        mb.cyl(
            add(pp, [0.0, 0.0, 0.5]),
            add(pp, [0.0, 0.0, 0.5 + l]),
            0.016,
            "kit_radome",
            6,
            Some(0.008),
            true,
            None,
            true,
        );
    }
    let top = [0.0, 0.0, h];
    mb.cyl(
        top,
        add(top, [0.0, 0.0, 2.2]),
        0.02,
        steel_mat,
        6,
        Some(0.004),
        true,
        None,
        true,
    );
    lathe(
        mb,
        &[
            (0.07, 0.0),
            (0.07, 0.1),
            (0.1, 0.12),
            (0.1, 0.26),
            (0.04, 0.34),
            (0.0, 0.35),
        ],
        "paint_red",
        14,
        Some(Mat4::t(0.16, 0.1, h + 0.03)),
        None,
        0.0,
        360.0,
        true,
    );
    mb.boxm(
        [w * 0.5, -0.35, 0.3],
        [w * 0.5 + 0.4, 0.35, 1.3],
        "metal_grey",
        0.02,
        None,
        None,
        "",
    );
    let df = bf([w * 0.5, -0.35, 0.3], [w * 0.5 + 0.4, 0.35, 1.3], 'X');
    door(
        mb,
        df.0,
        0.06,
        0.08,
        0.58,
        0.84,
        "metal_grey",
        true,
        false,
        None,
    );
    let _ = rows_n;
}

fn arange_local(start: f32, stop: f32, step: f32) -> Vec<f32> {
    if step <= 0.0 || stop <= start {
        return Vec::new();
    }
    let n = ((stop - start) / step).ceil().max(0.0) as usize;
    (0..n).map(|i| start + i as f32 * step).collect()
}

fn k_whips(mb: &mut Builder, rr: &mut Rng, p: PropParams) {
    let n = p.nx.unwrap_or(4);
    let h = p.h.unwrap_or(4.5);
    let spread = p.w.unwrap_or(1.4);
    mb.cyl(
        [-spread / 2.0 - 0.2, 0.0, 0.55],
        [spread / 2.0 + 0.2, 0.0, 0.55],
        0.035,
        GALV,
        8,
        None,
        true,
        None,
        true,
    );
    for s in [-1.0f32, 1.0] {
        let x = s * spread / 2.0;
        mb.cyl(
            [x, 0.0, 0.0],
            [x, 0.0, 1.1],
            0.035,
            GALV,
            8,
            None,
            true,
            None,
            true,
        );
        mb.cyl(
            [x, 0.0, 0.9],
            [x, 0.6, 0.0],
            0.02,
            GALV,
            6,
            None,
            true,
            None,
            true,
        );
        mb.cbox(
            [x, 0.2, 0.05],
            [0.45, 0.95, 0.1],
            "concrete_dirty",
            0.02,
            0.0,
            None,
            "",
        );
    }
    for k in 0..n {
        let x = -spread / 2.0 - 0.1 + (spread + 0.2) * k as f32 / n.saturating_sub(1).max(1) as f32;
        let l = h * rr.uniform(0.55, 1.0);
        let tx = rr.normal(0.02) * l;
        let ty = rr.normal(0.02) * l;
        mb.cyl(
            [x, -0.06, 0.3],
            [x, -0.06, 0.95],
            0.026,
            GALV,
            8,
            None,
            true,
            None,
            true,
        );
        let mat = ["kit_radome", "metal_black"][rr.choice(2)];
        mb.cyl(
            [x, -0.06, 0.95],
            [x + tx, -0.06 + ty, 0.95 + l],
            0.018,
            mat,
            6,
            Some(0.006),
            true,
            None,
            true,
        );
        if rr.random() < 0.5 {
            lathe(
                mb,
                &[(0.04, 0.0), (0.045, 0.25), (0.02, 0.3)],
                "kit_radome",
                10,
                Some(Mat4::t(x, -0.06, 0.95)),
                None,
                0.0,
                360.0,
                true,
            );
        }
        mb.tube(
            &[
                [x, -0.06, 0.34],
                [x, -0.1, 0.16],
                [x + 0.1, 0.1, 0.03],
                [0.0, 0.7, 0.02],
            ],
            0.01,
            "rubber_black",
            5,
            Some(0.08),
            true,
            None,
        );
    }
}

fn k_turbine(
    mb: &mut Builder,
    rr: &mut Rng,
    p: PropParams,
    rot: &mut Vec<(Arc<Mesh>, Mat4, (f32, usize))>,
) {
    let r = p.r.unwrap_or(0.28);
    let h = p.h.unwrap_or(0.8);
    let mat = "metal_alu";
    lathe(
        mb,
        &[
            (r * 1.7, 0.0),
            (r * 1.7, 0.02),
            (r * 0.9, 0.12),
            (r * 0.75, 0.16),
            (r * 0.75, h * 0.45),
        ],
        GALV,
        20,
        None,
        None,
        0.0,
        360.0,
        true,
    );
    // rotor com pás (aproximação fiel da turbina de 24 pás)
    let mut b = Builder::new("turb");
    let hh = r * 1.3;
    let mut v = Builder::new("vane");
    let t = linspace_local(-1.1, 1.1, 8);
    let tw = 0.22f32;
    let mut verts: Vec<V3> = Vec::new();
    for &tt in &t {
        let c = r * tt.cos() * 1.05 + r * 0.12;
        let zz = hh / 2.0 + hh / 2.0 * tt.sin() / 1.1f32.sin();
        verts.push([c, 0.0, zz]);
    }
    for &tt in &t {
        let c = r * tt.cos() * 1.05 + r * 0.12;
        let zz = hh / 2.0 + hh / 2.0 * tt.sin() / 1.1f32.sin();
        verts.push([c * tw.cos() * 0.94, c * tw.sin() * 0.94, zz]);
    }
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for i in 0..7 {
        faces.push(vec![
            i as u32,
            (i + 8) as u32,
            (i + 9) as u32,
            (i + 1) as u32,
        ]);
    }
    v.add(verts.clone(), faces.clone(), mat, None, Some(0.0), true);
    let verts2: Vec<V3> = verts.iter().map(|&p| [p[0] - 0.004, p[1], p[2]]).collect();
    let faces2: Vec<Vec<u32>> = faces
        .iter()
        .map(|f| f.iter().rev().copied().collect())
        .collect();
    v.add(verts2, faces2, mat, None, Some(0.0), true);
    let mut bmats: Vec<Mat4> = Vec::new();
    for k in 0..24 {
        bmats.push(Mat4::r(k as f32 * 360.0 / 24.0, 2));
    }
    b.stamp_mb(&v, &bmats, true);
    lathe(
        &mut b,
        &[
            (0.0, hh - 0.01),
            (r * 0.62, hh - 0.01),
            (r * 0.62, hh + 0.02),
            (r * 0.2, hh + 0.06),
            (0.0, hh + 0.07),
        ],
        mat,
        20,
        None,
        None,
        0.0,
        360.0,
        true,
    );
    lathe(
        &mut b,
        &[(r * 0.7, -0.02), (r * 0.72, 0.03), (r * 0.6, 0.03)],
        mat,
        20,
        None,
        None,
        0.0,
        360.0,
        true,
    );
    lathe(
        &mut b,
        &[(r * 0.5, 0.0), (r * 0.5, hh)],
        DARK,
        12,
        None,
        None,
        0.0,
        360.0,
        true,
    );
    rot.push((
        Arc::new(b.mesh("KR_turbine")),
        Mat4::t(0.0, 0.0, h * 0.45 + 0.03),
        (48.0, 3),
    ));
    let _ = (rr, mat);
}

// ================================================================ end of kit_roof subset
