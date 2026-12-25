//! Port fiel de `source/assets/r1_roof.py`: o vestuário dos telhados de R1 (P1, P2, anexos,
//! tray da BOX e terraços): patches, seams, washes, drenos, botas, entulho, tábuas, unidades
//! hero (plant room, vent cluster, torre ribbed, hoods), potes, cadeiras, escadas, pombos.
//!
//! Usa as APIs públicas de [`crate::assets::kit_roof`] (`put`, runs, helpers) e as constantes/
//! telhados de [`crate::assets::r1`]. Tudo em coordenadas locais do bloco; a matriz [`X`] leva
//! para o mundo.

#![allow(clippy::too_many_arguments)]
#![allow(clippy::needless_range_loop)]
#![allow(non_snake_case)]
#![allow(dead_code)]

use crate::assets::kit_roof as K;
use crate::assets::r1::{self, X, Z1, Z2, ZR};
use crate::math::*;
use crate::mesh::{instances, round_polyline, Builder, Collection, Mesh, Part};
use serde_json::{json, Value};
use std::sync::Arc;

pub const ZP1: f32 = 112.05;
pub const ZP2: f32 = 112.1;
pub const ZB: f32 = 100.0;
pub const ZA: f32 = 98.6;
pub const ZC: f32 = 97.75;
pub const ZT: f32 = 103.2;

pub const HERO_TANK1: (f32, f32) = (36.25, -118.71);
pub const HERO_TANK2: (f32, f32) = (41.61, -118.30);
pub const HERO_TANK_P2: (f32, f32) = (50.53, -111.26);
pub const HERO_TANK_S: (f32, f32) = (44.70, -142.95);
pub const HERO_PLANT: (f32, f32, f32, f32) = (34.88, 38.7, -114.7, -107.75);
pub const HERO_TOWER: (f32, f32) = (52.6, -121.3);
pub const HERO_SPLIT1: (f32, f32) = (25.05, -99.75);
pub const HERO_SPLIT2: (f32, f32) = (29.15, -99.75);

pub const MEMBRANE: [&str; 8] = [
    "roof_silver",
    "roof_silver",
    "roof_membrane_grey",
    "roof_silver",
    "stucco_cream",
    "roof_silver",
    "roof_tar",
    "roof_silver",
];

type P2 = [f32; 2];

/// `M(x, y, z=0, rot=0) = X @ T(x,y,z) @ R(rot)`.
pub fn m_world(x: f32, y: f32, z: f32, rot: f32) -> Mat4 {
    X.mul(Mat4::t(x, y, z)).mul(Mat4::r(rot, 2))
}

/// `W(pts)`: pontos locais -> mundo por [`X`].
pub fn w_points(pts: &[V3]) -> Vec<V3> {
    pts.iter().map(|&p| X.point(p)).collect()
}

/// `W2(x0,x1,y0,y1)`: retângulo local -> polígono no mundo.
pub fn w2(x0: f32, x1: f32, y0: f32, y1: f32) -> Vec<[f32; 2]> {
    let pts = w_points(&[[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]]);
    pts.iter().map(|p| [p[0], p[1]]).collect()
}

fn sseed(s: &str) -> i64 {
    crc32(s.as_bytes()) as i64
}

fn arange(a: f32, b: f32, step: f32) -> Vec<f32> {
    if step == 0.0 {
        return Vec::new();
    }
    let n = ((b - a) / step).ceil();
    if !n.is_finite() || n <= 0.0 {
        return Vec::new();
    }
    (0..n as usize).map(|i| a + i as f32 * step).collect()
}

// ---------------------------------------------------------------- Dress

/// Coleção + saco de builders cozidos em espaço local (equivalente à classe `Dress`).
pub struct Dress {
    pub c: Collection,
    pub b: Vec<(String, Builder)>,
}

fn ensure_idx(b: &mut Vec<(String, Builder)>, name: &str) -> usize {
    if let Some(i) = b.iter().position(|(n, _)| n == name) {
        i
    } else {
        let i = b.len();
        b.push((name.to_string(), Builder::new(&format!("r1r_{}", name))));
        i
    }
}

fn bld<'a>(b: &'a mut Vec<(String, Builder)>, name: &str) -> &'a mut Builder {
    let i = ensure_idx(b, name);
    &mut b[i].1
}

fn bld_pair<'a>(
    b: &'a mut Vec<(String, Builder)>,
    n1: &str,
    n2: &str,
) -> (&'a mut Builder, &'a mut Builder) {
    let i = ensure_idx(b, n1);
    let j = ensure_idx(b, n2);
    assert_ne!(i, j, "bld_pair com o mesmo builder");
    if i < j {
        let (l, r) = b.split_at_mut(j);
        (&mut l[i].1, &mut r[0].1)
    } else {
        let (l, r) = b.split_at_mut(i);
        (&mut r[0].1, &mut l[j].1)
    }
}

fn put(
    coll: &mut Collection,
    kind: &str,
    x: f32,
    y: f32,
    z: f32,
    rot: f32,
    seed: i64,
    params: &Value,
) {
    K::put(coll, kind, m_world(x, y, z, rot), seed, params);
}

impl Dress {
    pub fn new(coll: Collection) -> Self {
        Dress {
            c: coll,
            b: Vec::new(),
        }
    }
    pub fn mb(&mut self, name: &str) -> &mut Builder {
        bld(&mut self.b, name)
    }
    pub fn put(&mut self, kind: &str, x: f32, y: f32, z: f32, rot: f32, seed: i64, params: &Value) {
        put(&mut self.c, kind, x, y, z, rot, seed, params);
    }
    pub fn flush(&mut self) {
        let Dress { c, b } = self;
        for (n, bu) in b.iter_mut() {
            bu.obj(&format!("r1r_{}", n), c, Some(X));
        }
    }
}

/// `_blob` chamado com `rr` sendo o mesmo stream de `mb.r` (como no Python de r1_roof).
fn blob_shared(
    b: &mut Builder,
    c: V3,
    rad: V3,
    mat: &str,
    n_param: usize,
    jit: f32,
    flat: Option<f32>,
) {
    let n = n_param.max(3);
    let nt = (n / 2 + 2).max(2);
    let nv = 2 + nt.saturating_sub(2) * n;
    let mut rr = b.rng.clone();
    let mut end = b.rng.clone();
    for _ in 0..nv {
        end.random();
    }
    let rnd = end.random();
    K::blob(b, c, rad, mat, &mut rr, n_param, jit, flat, Some(rnd));
    b.rng = end;
}

/// `_arc(P, step)`: pontos + tangentes a cada `step` ao longo de uma polilinha arredondada.
fn arc_points(p: &[V3], step: f32) -> Vec<(V3, V3)> {
    let q = round_polyline(p, 0.5, 5);
    let mut d: Vec<V3> = Vec::new();
    for w in q.windows(2) {
        d.push(sub(w[1], w[0]));
    }
    let mut lens: Vec<f32> = Vec::new();
    for v in &d {
        lens.push(len(*v));
    }
    let mut s = vec![0.0f32; q.len()];
    for i in 1..q.len() {
        s[i] = s[i - 1] + lens[i - 1];
    }
    let slast = *s.last().unwrap_or(&0.0);
    let mut out = Vec::new();
    for t in arange(step * 0.5, slast - 0.1, step) {
        let idx = s.partition_point(|&v| v < t);
        let ii = ((idx as i32) - 1).min((d.len() as i32) - 1).max(0) as usize;
        let l = lens[ii].max(1e-12);
        let f = (t - s[ii]) / l;
        let pt = add(q[ii], mul(d[ii], f));
        let tan = mul(d[ii], 1.0 / l);
        out.push((pt, tan));
    }
    out
}

// ---------------------------------------------------------------- roofing: patches, seams, drains

/// `patch`: torch-on repair sheet: rectangle with ragged edges and real thickness.
fn patch(
    b: &mut Builder,
    x: f32,
    y: f32,
    w: f32,
    d: f32,
    z: f32,
    mat: &str,
    rot: f32,
    t: f32,
    wob: f32,
) {
    let r = &mut b.rng;
    let mut p: Vec<P2> = Vec::new();
    let edges = [
        ((-1.0f32, -1.0f32), (1.0f32, -1.0f32)),
        ((1.0, -1.0), (1.0, 1.0)),
        ((1.0, 1.0), (-1.0, 1.0)),
        ((-1.0, 1.0), (-1.0, -1.0)),
    ];
    for ((ax, ay), (bx, by)) in edges {
        let dist = (((bx - ax) * w / 2.0).powi(2) + ((by - ay) * d / 2.0).powi(2)).sqrt();
        let n = ((dist / 0.35) as i32).max(2) as usize;
        for i in 0..n {
            let s = i as f32 / n as f32;
            let px = (ax + (bx - ax) * s) * w / 2.0 + r.normal(wob * 0.5);
            let py = (ay + (by - ay) * s) * d / 2.0 + r.normal(wob * 0.5);
            p.push([px, py]);
        }
    }
    let m = Mat4::t(x, y, 0.0).mul(Mat4::r(rot, 2));
    let p: Vec<P2> = p
        .iter()
        .map(|&q| {
            let t = m.point([q[0], q[1], 0.0]);
            [t[0], t[1]]
        })
        .collect();
    b.prism(&p, z - 0.02, z + t, mat, true, false, true, None, None);
}

fn patch0(b: &mut Builder, x: f32, y: f32, w: f32, d: f32, z: f32, mat: &str, rot: f32) {
    patch(b, x, y, w, d, z, mat, rot, 0.008, 0.035);
}

/// `seam`: hand-mopped tar line with a wandering edge; some stretches are missing.
fn seam(b: &mut Builder, p0: P2, p1: P2, z: f32, w: f32, mat: &str, t: f32, step: f32) {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let l = (dx * dx + dy * dy).sqrt().max(1e-12);
    let d = [dx / l, dy / l];
    let n_ = [-d[1], d[0]];
    let k = ((l / step) as i32).max(2) as usize;
    let r = &mut b.rng;
    let s = linspace_f32_local(0.0, l, k + 1);
    let mut wl = Vec::with_capacity(k + 1);
    for _ in 0..=k {
        wl.push(w * 0.5 * (1.0 + r.normal(0.28)));
    }
    let mut wr = Vec::with_capacity(k + 1);
    for _ in 0..=k {
        wr.push(w * 0.5 * (1.0 + r.normal(0.28)));
    }
    let mut c = vec![0.0f32; k + 1];
    let mut acc = 0.0f32;
    for i in 0..=k {
        acc += r.normal(0.008);
        c[i] = acc;
    }
    let c_last = c[k];
    for i in 0..=k {
        c[i] -= c_last * i as f32 / k as f32;
    }
    let m = k / 6 + 2;
    let mut keep: Vec<bool> = Vec::with_capacity(k);
    let mut idx = 0usize;
    for _ in 0..m {
        let v = r.random() > 0.07;
        for _ in 0..6 {
            if idx < k {
                keep.push(v);
                idx += 1;
            }
        }
    }
    let mut v: Vec<V3> = Vec::with_capacity(2 * (k + 1));
    for i in 0..=k {
        let off = c[i] + wl[i];
        v.push([
            p0[0] + d[0] * s[i] + n_[0] * off,
            p0[1] + d[1] * s[i] + n_[1] * off,
            z + t,
        ]);
    }
    for i in 0..=k {
        let off = c[i] - wr[i];
        v.push([
            p0[0] + d[0] * s[i] + n_[0] * off,
            p0[1] + d[1] * s[i] + n_[1] * off,
            z + t,
        ]);
    }
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for i in 0..k {
        if keep[i] {
            faces.push(vec![
                (i + k + 1) as u32,
                (i + k + 2) as u32,
                (i + 1) as u32,
                i as u32,
            ]);
        }
    }
    b.add(v, faces, mat, None, None, false);
}

fn linspace_f32_local(a: f32, b: f32, n: usize) -> Vec<f32> {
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

fn seam0(b: &mut Builder, p0: P2, p1: P2, z: f32, w: f32, mat: &str) {
    seam(b, p0, p1, z, w, mat, 0.006, 0.28);
}

/// `splat`: round-ish mastic dab with fingers.
fn splat(b: &mut Builder, x: f32, y: f32, z: f32, s: f32, mat: &str, t: f32) {
    let n = 18usize;
    let mut q = Vec::with_capacity(n);
    for _ in 0..n {
        q.push(s * (0.72 + 0.5 * b.rng.random()));
    }
    let p: Vec<P2> = (0..n)
        .map(|i| {
            let a = i as f32 * 2.0 * std::f32::consts::PI / n as f32;
            [x + a.cos() * q[i], y + a.sin() * q[i] * 0.8]
        })
        .collect();
    b.prism(&p, z - 0.01, z + t, mat, true, false, true, None, None);
}

/// `wash`: worn coating: large island with a fractal shoreline plus loose flakes.
fn wash(
    b: &mut Builder,
    x: f32,
    y: f32,
    z: f32,
    s: f32,
    mat: &str,
    t: f32,
    sy: f32,
    clip_box: Option<[f32; 4]>,
) {
    let n = 72usize;
    let a: Vec<f32> = (0..n)
        .map(|i| i as f32 * 2.0 * std::f32::consts::PI / n as f32)
        .collect();
    let mut q = vec![0.78f32; n];
    for (k, g) in [
        (2i32, 0.17f32),
        (3, 0.13),
        (5, 0.10),
        (9, 0.07),
        (15, 0.05),
        (27, 0.04),
    ] {
        let nrm = b.rng.normal(1.0);
        let ph = b.rng.random() * 6.28;
        for i in 0..n {
            q[i] += g * nrm * (k as f32 * a[i] + ph).sin();
        }
    }
    let g = b.rng.random();
    let mut p: Vec<P2> = (0..n)
        .map(|i| [x + a[i].cos() * q[i] * s, y + a[i].sin() * q[i] * s * sy])
        .collect();
    if let Some(bx) = clip_box {
        for pt in &mut p {
            pt[0] = pt[0].clamp(bx[0], bx[1]);
            pt[1] = pt[1].clamp(bx[2], bx[3]);
        }
    }
    b.prism(&p, z - 0.01, z + t, mat, true, false, true, None, Some(g));
    let nfl = (16.0 * s) as i32;
    for _ in 0..nfl {
        let a0 = b.rng.random() * 6.28;
        let d = s * (0.8 + 0.45 * b.rng.random());
        let c = [x + a0.cos() * d, y + a0.sin() * d * sy];
        let e = 0.03 + 0.13 * b.rng.random().powi(2);
        let m = 9usize;
        let ff: Vec<f32> = (0..m).map(|_| 0.55 + 0.7 * b.rng.random()).collect();
        let inside = match clip_box {
            None => true,
            Some(bx) => {
                bx[0] + 0.2 < c[0] && c[0] < bx[1] - 0.2 && bx[2] + 0.2 < c[1] && c[1] < bx[3] - 0.2
            }
        };
        if inside {
            let poly: Vec<P2> = (0..m)
                .map(|j| {
                    let aa = j as f32 * 2.0 * std::f32::consts::PI / m as f32;
                    [c[0] + aa.cos() * e * ff[j], c[1] + aa.sin() * e * ff[j]]
                })
                .collect();
            b.prism(
                &poly,
                z - 0.01,
                z + t - 0.001,
                mat,
                true,
                false,
                true,
                None,
                Some(g),
            );
        }
    }
}

/// `drain`: roof drain with flashing, sump ring, dome strainer and grime.
fn drain(b: &mut Builder, x: f32, y: f32, z: f32) {
    splat(b, x, y, z, 0.62, "roof_tar", 0.006);
    b.cyl(
        [x, y, z],
        [x, y, z + 0.012],
        0.34,
        "metal_galv_dirty",
        24,
        None,
        true,
        None,
        true,
    );
    b.ring(
        [x, y, z],
        0.19,
        0.13,
        0.05,
        "metal_rust_dark",
        20,
        None,
        None,
    );
    b.cyl(
        [x, y, z],
        [x, y, z + 0.016],
        0.13,
        "interior_dark",
        16,
        None,
        true,
        None,
        true,
    );
    for i in 0..10 {
        let a = i as f32 * std::f32::consts::PI / 5.0;
        let (c, s) = (a.cos(), a.sin());
        b.tube(
            &[
                [x + c * 0.145, y + s * 0.145, z + 0.03],
                [x + c * 0.13, y + s * 0.13, z + 0.13],
                [x + c * 0.03, y + s * 0.03, z + 0.18],
            ],
            0.009,
            "metal_rust_dark",
            5,
            Some(0.05),
            true,
            None,
        );
    }
    b.ring(
        [x, y, z + 0.09],
        0.15,
        0.132,
        0.015,
        "metal_rust_dark",
        16,
        None,
        None,
    );
}

/// `boot`: soil / vent pipe with lead boot and mastic collar.
fn boot(b: &mut Builder, x: f32, y: f32, z: f32, r: f32, h: f32, mat: &str, cap: bool) {
    splat(b, x, y, z, r * 4.5 + 0.07, "r1r_seam", 0.007);
    b.cyl(
        [x, y, z],
        [x, y, z + 0.16],
        r * 2.1,
        "metal_galv_dirty",
        14,
        Some(r * 1.15),
        true,
        None,
        true,
    );
    b.cyl([x, y, z], [x, y, z + h], r, mat, 14, None, true, None, true);
    b.ring(
        [x, y, z + 0.15],
        r * 1.35,
        r,
        0.03,
        "metal_dark",
        14,
        None,
        None,
    );
    b.ring(
        [x, y, z + h - 0.06],
        r * 1.22,
        r * 0.8,
        0.08,
        mat,
        14,
        None,
        None,
    );
    b.cyl(
        [x, y, z + h - 0.02],
        [x, y, z + h - 0.005],
        r * 0.8,
        "interior_dark",
        12,
        None,
        true,
        None,
        true,
    );
    if cap {
        b.cyl(
            [x, y, z + h + 0.08],
            [x, y, z + h + 0.2],
            r * 2.1,
            "metal_galv",
            14,
            Some(0.01),
            true,
            None,
            true,
        );
        for q in [-1.0f32, 1.0] {
            b.beam(
                [x + q * r, y, z + h - 0.03],
                [x + q * r, y, z + h + 0.1],
                0.015,
                0.015,
                "metal_galv",
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
}

/// `_shard`: flat broken slab.
fn shard(b: &mut Builder, p: (f32, f32, f32), s: f32, t: f32, tilt: f32, mat_: &str) {
    let r = &mut b.rng;
    let n = r.integers(5, 8);
    let mut angs: Vec<f32> = (0..n).map(|i| i as f32 + r.uniform(-0.38, 0.38)).collect();
    angs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let angs: Vec<f32> = angs
        .iter()
        .map(|&a| a * 2.0 * std::f32::consts::PI / n as f32)
        .collect();
    let q: Vec<f32> = (0..n).map(|_| s * r.uniform(0.62, 1.08)).collect();
    let asp = r.uniform(0.55, 0.95);
    let o: Vec<[f32; 2]> = (0..n)
        .map(|i| [q[i] * angs[i].cos(), q[i] * angs[i].sin() * asp])
        .collect();
    let under_scale: Vec<f32> = (0..n).map(|_| r.uniform(0.86, 0.98)).collect();
    let rot = r.random() * 360.0;
    let m = Mat4::t(p.0, p.1, p.2 - 0.006)
        .mul(Mat4::r(rot, 2))
        .mul(Mat4::r(tilt, 0));
    let mut v: Vec<V3> = Vec::with_capacity(2 * n);
    for i in 0..n {
        v.push([o[i][0] * under_scale[i], o[i][1] * under_scale[i], 0.0]);
    }
    for i in 0..n {
        v.push([o[i][0], o[i][1], t]);
    }
    for p in &mut v {
        *p = m.point(*p);
    }
    let minz = v.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
    let dz = p.2 - 0.006 - minz;
    for p in &mut v {
        p[2] += dz;
    }
    let g = r.random();
    let mut side: Vec<Vec<u32>> = Vec::with_capacity(n);
    for i in 0..n {
        let j = (i + 1) % n;
        side.push(vec![i as u32, j as u32, (j + n) as u32, (i + n) as u32]);
    }
    b.add(v.clone(), side, mat_, None, Some(g), false);
    let top: Vec<u32> = (n..2 * n).map(|i| i as u32).collect();
    b.add(v.clone(), vec![top], mat_, None, Some(g), false);
    let bottom: Vec<u32> = (0..n).rev().map(|i| i as u32).collect();
    b.add(v, vec![bottom], mat_, None, Some(g), false);
}

/// `rubble`: drift of broken stucco: slabs on each other, half bricks, rounded lumps.
fn rubble(
    b: &mut Builder,
    x: f32,
    y: f32,
    z: f32,
    n: i32,
    sx: f32,
    sy: f32,
    mats: &[&str],
    big: f32,
) {
    for i in 0..n {
        let s = big * (0.22 + 0.9 * b.rng.random().powf(2.2));
        let px = x + b.rng.normal(sx);
        let py = y + b.rng.normal(sy);
        let h = s * (0.35 + 0.5 * b.rng.random());
        let k = b.rng.random();
        let m = mats[b.rng.integers(0, mats.len())];
        if k < 0.15 {
            let rad_y = s * (0.6 + 0.4 * b.rng.random());
            blob_shared(
                b,
                [px, py, z + h * 0.55],
                [s, rad_y, h * 0.7],
                m,
                7,
                0.28,
                Some(-h * 0.55),
            );
        } else if k < 0.32 {
            let extra = if i % 3 == 0 { 0.045 } else { 0.0 };
            let ang = b.rng.random() * 180.0;
            let tilt = b.rng.normal(8.0);
            let mtx = Mat4::t(px, py, z - 0.008)
                .mul(Mat4::r(ang, 2))
                .mul(Mat4::r(tilt, 0));
            b.boxm(
                [-0.055 - extra, -0.05, 0.0],
                [0.055 + extra, 0.05, 0.062],
                "brick_brown",
                0.006,
                Some(mtx),
                None,
                "",
            );
        } else {
            let thick = if s > 0.05 {
                b.rng.uniform(0.02, 0.06)
            } else {
                b.rng.uniform(0.012, 0.025)
            };
            let tilt = b.rng.uniform(5.0, 25.0);
            shard(b, (px, py, z), s * 1.25, thick, tilt, m);
        }
    }
}

fn rubble_def(b: &mut Builder, x: f32, y: f32, z: f32, n: i32, sx: f32, sy: f32) {
    rubble(
        b,
        x,
        y,
        z,
        n,
        sx,
        sy,
        &[
            "stucco_white_dirty",
            "concrete_dirty",
            "limestone",
            "stucco_cream",
        ],
        0.17,
    );
}

fn bx_box(b: &mut Builder, along: &str, lo: V3, hi: V3, mat: &str, bev: f32, m: Option<Mat4>) {
    if along == "x" {
        b.boxm(lo, hi, mat, bev, m, None, "");
    } else {
        b.boxm(
            [lo[1], lo[0], lo[2]],
            [hi[1], hi[0], hi[2]],
            mat,
            bev,
            m,
            None,
            "",
        );
    }
}

/// `boards`: timber deck on sleepers; boards run along `along`.
fn boards(
    b: &mut Builder,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z: f32,
    w: f32,
    gap: f32,
    along: &str,
    mat: &str,
    missing: f32,
    skew: f32,
) {
    let (a0, a1, c0, c1) = if along == "x" {
        (x0, x1, y0, y1)
    } else {
        (y0, y1, x0, x1)
    };
    for s in arange(a0 + 0.12, a1, 0.62) {
        bx_box(
            b,
            along,
            [s - 0.035, c0, z],
            [s + 0.035, c1, z + 0.07],
            "wood_plank",
            0.0,
            None,
        );
    }
    for c in arange(c0, c1 - w * 0.6, w + gap) {
        let mut s = a0 - b.rng.random() * 1.6;
        while s < a1 {
            let l = [2.44f32, 3.05, 3.66][b.rng.choice(3)];
            let u0 = s.max(a0) + 0.003 + b.rng.random() * 0.02;
            let u1 = (s + l).min(a1) - 0.003 - b.rng.random() * 0.02;
            s += l;
            if u1 - u0 < 0.2 {
                continue;
            }
            if b.rng.random() < missing {
                continue;
            }
            let q = if along == "x" {
                let ang = b.rng.normal(skew * 0.25);
                Some(
                    Mat4::t((u0 + u1) / 2.0, c + w / 2.0, 0.0)
                        .mul(Mat4::r(ang, 2))
                        .mul(Mat4::t(-(u0 + u1) / 2.0, -c - w / 2.0, 0.0)),
                )
            } else {
                None
            };
            let h = z + 0.07 + b.rng.random() * 0.006;
            bx_box(b, along, [u0, c, h], [u1, c + w, h + 0.028], mat, 0.004, q);
        }
    }
}

fn linspace_f32(a: f32, b: f32, n: usize) -> Vec<f32> {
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

// ---------------------------------------------------------------- hero units

/// `plant_box`: big white sheet-steel plant room on P1.
fn plant_box(b: &mut Builder) {
    let (x0, x1, y0, y1) = HERO_PLANT;
    let (z0, zt) = (ZP1 + 0.16, 115.97f32);
    let zf = zt - 0.20;
    let (w_mat, g_mat) = ("metal_white", "metal_galv");
    let t = 0.09f32;
    for y in linspace_f32(y0 + 0.15, y1 - 0.15, 6) {
        b.ibeam(
            [x0 - 0.12, y, ZP1 + 0.09],
            [x1 + 0.12, y, ZP1 + 0.09],
            0.13,
            0.16,
            "metal_rust_dark",
            0.014,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    let c: Vec<P2> = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    for (s, i) in (0..4).map(|i| (i, i)) {
        let a = c[i];
        let d = c[(i + 1) % 4];
        let dx = d[0] - a[0];
        let dy = d[1] - a[1];
        let l = (dx * dx + dy * dy).sqrt().max(1e-9);
        let u = [dx / l, dy / l];
        let m = Mat4::t(a[0], a[1], 0.0).mul(Mat4::r(dy.atan2(dx).to_degrees(), 2));
        let n = ((l as f64 / 1.17).round_ties_even() as i32).max(1) as usize;
        for i2 in 0..n {
            let s0 = l * i2 as f32 / n as f32;
            let s1 = l * (i2 + 1) as f32 / n as f32;
            let zz = [z0, z0 + 1.28, z0 + 2.55, zt - 0.03];
            for k in 0..3 {
                let mid = (s0 + s1) / 2.0 / l;
                if s == 0 && 0.25 < mid && mid < 0.97 && k < 2 {
                    continue;
                }
                let ylo = b.rng.random() * 0.005;
                b.boxm(
                    [s0 + 0.004, ylo, zz[k] + 0.004],
                    [s1 - 0.004, t, zz[k + 1] - 0.004],
                    w_mat,
                    0.006,
                    Some(m),
                    None,
                    "",
                );
            }
            if i2 > 0 {
                b.boxm(
                    [s0 - 0.03, -0.016, z0 + 0.02],
                    [s0 + 0.03, 0.004, zt - 0.08],
                    w_mat,
                    0.004,
                    Some(m),
                    None,
                    "",
                );
                let mut pts: Vec<V3> = Vec::new();
                for z in arange(z0 + 0.12, zt - 0.1, 0.24) {
                    pts.push(m.point([s0, -0.016, z]));
                }
                let normal = m.dir([0.0, -1.0, 0.0]);
                K::bolts(b, &pts, normal, 0.012, "metal_rust");
            }
        }
        for z in [z0 + 1.28, z0 + 2.55] {
            b.boxm(
                [0.0, -0.012, z - 0.02],
                [l, 0.004, z + 0.02],
                w_mat,
                0.003,
                Some(m),
                None,
                "",
            );
        }
        b.boxm(
            [-0.02, -0.03, z0 - 0.02],
            [l + 0.02, 0.02, z0 + 0.10],
            "metal_rust",
            0.006,
            Some(m),
            None,
            "",
        );
        b.boxm(
            [-0.045, -0.045, zt - 0.10],
            [l + 0.045, 0.17, zt],
            w_mat,
            0.012,
            Some(m),
            None,
            "",
        );
        b.boxm(
            [-0.03, -0.03, zt - 0.13],
            [l + 0.03, 0.0, zt - 0.10],
            "metal_rust",
            0.0,
            Some(m),
            None,
            "",
        );
        let _ = u;
    }
    // south louvre
    let (lx0, lx1, lz0, lz1) = (x0 + 0.95, x1 - 0.08, z0 + 0.14, z0 + 2.5);
    b.boxm(
        [lx0, y0 + 0.16, lz0],
        [lx1, y0 + 0.2, lz1],
        "interior_dark",
        0.0,
        None,
        None,
        "",
    );
    let n = ((lz1 - lz0) / 0.085) as i32;
    for i in 0..n {
        let z = lz0 + (i as f32 + 0.5) * (lz1 - lz0) / n as f32;
        let mat = if i % 9 != 0 {
            "metal_louvre_dark"
        } else {
            "metal_galv_dirty"
        };
        let rnd = 0.4 + 0.2 * b.rng.random();
        b.boxm(
            [lx0, -0.055, -0.004],
            [lx1, 0.055, 0.004],
            mat,
            0.0,
            Some(Mat4::t(0.0, y0 + 0.07, z).mul(Mat4::r(-38.0, 0))),
            Some(rnd),
            "",
        );
    }
    for x in linspace_f32(lx0, lx1, 4) {
        b.boxm(
            [x - 0.035, y0 - 0.02, lz0 - 0.04],
            [x + 0.035, y0 + 0.12, lz1 + 0.04],
            "metal_galv_dirty",
            0.006,
            None,
            None,
            "",
        );
    }
    for z in [lz0 - 0.04, lz1] {
        b.boxm(
            [lx0 - 0.04, y0 - 0.025, z],
            [lx1 + 0.04, y0 + 0.12, z + 0.05],
            "metal_galv_dirty",
            0.006,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [lx0 - 0.1, y0 - 0.2, lz1 + 0.06],
        [lx1 + 0.1, y0, lz1 + 0.085],
        "metal_galv",
        0.004,
        Some(Mat4::IDENTITY),
        None,
        "",
    );
    // top: membrane tray, felt laps, patches, pyramid cowl
    b.boxm(
        [x0 + 0.1, y0 + 0.1, zf - 0.1],
        [x1 - 0.1, y1 - 0.1, zf],
        "stucco_white_dirty",
        0.0,
        None,
        None,
        "z",
    );
    for y in arange(y0 + 1.0, y1 - 0.3, 1.02) {
        seam(
            b,
            [x0 + 0.18, y],
            [x1 - 0.18, y],
            zf,
            0.05,
            "roof_membrane_grey",
            0.005,
            0.3,
        );
    }
    patch(
        b,
        x0 + 1.35,
        y1 - 2.25,
        1.0,
        0.75,
        zf,
        "stucco_cream",
        18.0,
        0.012,
        0.16,
    );
    patch(
        b,
        x0 + 1.5,
        y0 + 2.9,
        1.5,
        1.05,
        zf,
        "stucco_cream",
        -8.0,
        0.010,
        0.12,
    );
    patch(
        b,
        x0 + 0.7,
        y0 + 0.75,
        0.9,
        1.0,
        zf,
        "roof_membrane_grey",
        4.0,
        0.008,
        0.035,
    );
    let (px, py, pw, ph) = (x1 - 1.22, y0 + 1.95, 1.0f32, 1.0f32);
    b.boxm(
        [px - pw - 0.06, py - pw - 0.06, zf],
        [px + pw + 0.06, py + pw + 0.06, zf + 0.2],
        g_mat,
        0.015,
        None,
        None,
        "",
    );
    let z = zf + 0.2;
    for a in 0..4 {
        let m = Mat4::t(px, py, z).mul(Mat4::r(a as f32 * 90.0, 2));
        let local = [
            [-pw, -pw, 0.0],
            [pw, -pw, 0.0],
            [0.1, -0.1, ph],
            [-0.1, -0.1, ph],
        ];
        let verts: Vec<V3> = local.iter().map(|&p| m.point(p)).collect();
        b.add(
            verts,
            vec![vec![0, 1, 2, 3]],
            "metal_galv_dirty",
            None,
            None,
            false,
        );
        b.beam(
            m.point([-pw, -pw, 0.01]),
            m.point([-0.1, -0.1, ph + 0.01]),
            0.05,
            0.03,
            g_mat,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        for q in [-0.33f32, 0.33] {
            b.beam(
                m.point([q * pw, -pw, 0.015]),
                m.point([q * 0.1, -0.1, ph + 0.012]),
                0.025,
                0.03,
                "metal_galv_dirty",
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
    b.boxm(
        [px - 0.15, py - 0.15, z + ph - 0.03],
        [px + 0.15, py + 0.15, z + ph + 0.1],
        g_mat,
        0.02,
        None,
        None,
        "",
    );
    b.cyl(
        [px, py, z + ph + 0.1],
        [px, py, z + ph + 0.32],
        0.07,
        "metal_rust",
        12,
        None,
        true,
        None,
        true,
    );
    b.cyl(
        [px, py, z + ph + 0.3],
        [px, py, z + ph + 0.4],
        0.16,
        g_mat,
        14,
        Some(0.02),
        true,
        None,
        true,
    );
    // fat segmented pipe
    let cx = x0 + 0.55;
    let big_r = 0.40f32;
    let p: Vec<V3> = vec![
        [cx - 0.12, y1 + 0.62, ZP1 + 1.6],
        [cx - 0.12, y1 + 0.62, zt + 0.15],
        [cx - 0.08, y1 + 0.28, zt + 0.62],
        [cx, y1 - 0.35, zt + 0.78],
        [cx + 0.06, y1 - 0.95, zt + 0.55],
        [cx + 0.1, y1 - 1.3, zt - 0.1],
        [cx + 0.1, y1 - 1.32, zf],
    ];
    b.tube(&p, big_r, w_mat, 26, Some(0.5), true, None);
    for (pp, dd) in arc_points(&p, 0.42) {
        K::torus(
            b,
            [0.0, 0.0, 0.0],
            big_r + 0.012,
            0.03,
            "metal_galv_dirty",
            26,
            6,
            Some(K::facing(pp, dd)),
        );
    }
    b.ring(
        [cx + 0.1, y1 - 1.32, zf],
        big_r + 0.16,
        big_r,
        0.06,
        "metal_galv_dirty",
        26,
        None,
        None,
    );
    splat(b, cx + 0.1, y1 - 1.32, zf, 0.75, "r1r_seam", 0.007);
    for z in [ZP1 + 2.2, ZP1 + 3.3] {
        b.beam(
            [cx - 0.5, y1, z],
            [cx - 0.5, y1 + 0.7, z],
            0.05,
            0.05,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [cx + 0.28, y1, z],
            [cx + 0.28, y1 + 0.7, z],
            0.05,
            0.05,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    // small roof fittings, conduit, gauge holes, service hatch
    for (y, s) in [(y0 + 3.35, 0.5f32), (y0 + 2.35, 0.55)] {
        b.boxm(
            [x0 + 0.75, y - 0.09, zf],
            [x0 + 0.75 + s, y + 0.09, zf + 0.13],
            "metal_dark",
            0.01,
            None,
            None,
            "",
        );
        b.boxm(
            [x0 + 0.72, y - 0.13, zf],
            [x0 + 0.78 + s, y - 0.09, zf + 0.02],
            "r1r_seam",
            0.0,
            None,
            None,
            "",
        );
    }
    b.tube(
        &[
            [x0 + 0.33, y0 + 0.25, zf + 0.08],
            [x0 + 0.33, y1 - 1.9, zf + 0.08],
            [x0 + 0.42, y1 - 2.3, zf + 0.08],
            [x0 + 0.42, y1 - 2.3, zf - 0.05],
        ],
        0.03,
        "metal_galv",
        8,
        None,
        true,
        None,
    );
    b.tube(
        &[
            [x0 + 0.24, y0 + 0.25, zf + 0.06],
            [x0 + 0.24, y1 - 0.4, zf + 0.06],
        ],
        0.018,
        "rubber_black",
        6,
        None,
        true,
        None,
    );
    for y in arange(y0 + 0.6, y1 - 2.2, 1.1) {
        b.cbox(
            [x0 + 0.28, y, zf + 0.02],
            [0.3, 0.09, 0.04],
            "rubber_black",
            0.008,
            0.0,
            None,
            "",
        );
    }
    for (y, z) in [
        (y1 - 1.1, zt - 0.9),
        (y0 + 2.3, zt - 1.15),
        (y0 + 4.4, zt - 2.2),
    ] {
        b.cyl(
            [x0 - 0.02, y, z],
            [x0 + 0.01, y, z],
            0.085,
            "metal_dark",
            14,
            None,
            true,
            None,
            true,
        );
        b.cyl(
            [x0 - 0.024, y, z],
            [x0 - 0.018, y, z],
            0.055,
            "interior_dark",
            12,
            None,
            true,
            None,
            true,
        );
        b.boxm(
            [x0 - 0.014, y - 0.02, z - 0.75],
            [x0 - 0.001, y + 0.02, z - 0.1],
            "metal_rust",
            0.0,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [x0 - 0.035, y0 + 0.7, z0 + 0.35],
        [x0 + 0.01, y0 + 1.5, z0 + 2.1],
        w_mat,
        0.012,
        None,
        None,
        "",
    );
    for z in [z0 + 0.6, z0 + 1.7] {
        b.boxm(
            [x0 - 0.06, y0 + 0.66, z],
            [x0 - 0.02, y0 + 0.78, z + 0.12],
            "metal_dark",
            0.006,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [x0 - 0.07, y0 + 1.36, z0 + 1.15],
        [x0 - 0.03, y0 + 1.42, z0 + 1.32],
        "metal_alu",
        0.006,
        None,
        None,
        "",
    );
    b.boxm(
        [x0 - 0.2, y0 + 5.0, z0 + 0.5],
        [x0, y0 + 5.55, z0 + 1.35],
        "metal_grey",
        0.015,
        None,
        None,
        "",
    );
    b.tube(
        &[
            [x0 - 0.1, y0 + 5.27, z0 + 1.35],
            [x0 - 0.1, y0 + 5.27, zt + 0.1],
            [x0 + 0.33, y0 + 5.27, zt + 0.1],
            [x0 + 0.33, y0 + 5.27, zf + 0.08],
        ],
        0.025,
        g_mat,
        8,
        Some(0.12),
        true,
        None,
    );
    b.tube(
        &[
            [x0 - 0.1, y0 + 5.2, z0 + 0.5],
            [x0 - 0.1, y0 + 5.2, ZP1 + 0.08],
            [x0 - 0.1, y0 + 2.0, ZP1 + 0.08],
        ],
        0.025,
        g_mat,
        8,
        Some(0.1),
        true,
        None,
    );
}

/// `vent_cluster`: 2x2 vents on a galvanised box east of the plant room + cream plenum + ducts.
fn vent_cluster(D: &mut Dress) {
    let Dress { c, b: bv } = D;
    let b = bld(bv, "vents");
    let (x0, x1, y0, y1) = (41.75f32, 44.45f32, -112.1f32, -108.75f32);
    let zt = ZP1 + 1.55;
    let g = "metal_galv_dirty";
    for y in [y0 + 0.2, (y0 + y1) / 2.0, y1 - 0.2] {
        b.ibeam(
            [x0 - 0.1, y, ZP1 + 0.1],
            [x1 + 0.05, y, ZP1 + 0.1],
            0.12,
            0.18,
            "metal_rust_dark",
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    for (ya, yb) in [(y0, (y0 + y1) / 2.0 - 0.006), ((y0 + y1) / 2.0 + 0.006, y1)] {
        b.boxm([x0, ya, ZP1 + 0.2], [x1, yb, zt], g, 0.015, None, None, "");
        b.boxm(
            [x0 - 0.02, ya + 0.1, ZP1 + 0.35],
            [x0 + 0.01, yb - 0.1, zt - 0.15],
            "metal_galv",
            0.008,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [x0 - 0.05, y0 - 0.05, zt - 0.06],
        [x1 + 0.05, y1 + 0.05, zt],
        "metal_galv",
        0.01,
        None,
        None,
        "",
    );
    b.boxm(
        [x0 - 0.06, y0 - 0.03, ZP1 + 0.35],
        [x0 + 0.2, y0 + 0.005, zt - 0.12],
        "metal_dark",
        0.004,
        None,
        None,
        "",
    );
    for i in 0..11 {
        b.boxm(
            [x0 + 0.3, y0 - 0.03, ZP1 + 0.36 + i as f32 * 0.1],
            [x1 - 0.1, y0, ZP1 + 0.40 + i as f32 * 0.1],
            "metal_louvre_dark",
            0.0,
            None,
            Some(0.5),
            "",
        );
    }
    b.boxm(
        [x0 + 1.28, y0, zt],
        [x0 + 1.31, y1, zt + 0.05],
        "metal_dark",
        0.0,
        None,
        None,
        "",
    );
    boards(
        b,
        x0 + 0.1,
        x1,
        y0 - 1.35,
        y0 - 0.2,
        ZP1 + 0.02,
        0.14,
        0.02,
        "x",
        "kit_board",
        0.08,
        0.5,
    );
    for (x, s) in [(42.4f32, 0usize), (43.75, 1)] {
        put(
            c,
            "fan",
            x,
            -111.35,
            zt,
            20.0 * s as f32,
            s as i64,
            &json!({"r": 0.46, "blades": 7, "sh": 0.3, "guard": s == 1}),
        );
    }
    for (x, y) in [(42.45f32, -109.75f32), (43.8, -109.75), (43.1, -109.1)] {
        let seed = (((y * 9.0) as i32).rem_euclid(2)) as i64;
        put(
            c,
            "turbine",
            x,
            y,
            zt,
            x * 40.0,
            seed,
            &json!({"r": 0.36, "h": 0.95}),
        );
    }
    b.boxm(
        [39.35, -113.0, ZP1 + 0.1],
        [40.75, -110.4, ZP1 + 1.95],
        "stucco_cream",
        0.03,
        None,
        None,
        "",
    );
    b.boxm(
        [39.28, -113.07, ZP1 + 1.95],
        [40.82, -110.33, ZP1 + 2.03],
        "stucco_cream",
        0.01,
        None,
        None,
        "",
    );
    b.boxm(
        [39.3, -113.05, ZP1],
        [40.8, -110.35, ZP1 + 0.16],
        "roof_tar",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [39.5, -113.03, ZP1 + 0.5],
        [40.6, -112.98, ZP1 + 1.6],
        "metal_louvre_dark",
        0.0,
        None,
        None,
        "",
    );
    for i in 0..9 {
        b.boxm(
            [39.5, -113.07, ZP1 + 0.52 + i as f32 * 0.12],
            [40.6, -113.02, ZP1 + 0.58 + i as f32 * 0.12],
            "metal_galv_dirty",
            0.0,
            None,
            None,
            "",
        );
    }
    let p1 = w_points(&[[40.0, -111.2, ZP1 + 1.5], [41.8, -111.2, ZP1 + 1.5]]);
    K::duct_run(c, &p1, 0.55, 0.5, 41, None, "metal_galv");
    let p2 = w_points(&[[38.7, -111.6, ZP1 + 1.2], [39.4, -111.6, ZP1 + 1.2]]);
    K::duct_run(c, &p2, 0.6, 0.6, 42, None, "metal_galv");
}

/// `ribbed_tower`: P2 cooling unit (rounded-shoulder casing, ribs, fan deck, pipework, dunnage).
fn ribbed_tower(D: &mut Dress) {
    let Dress { c, b: bv } = D;
    let (cx, cy) = HERO_TOWER;
    let mut b = Builder::new("r1r_tower");
    let (w, d, zb, hgt) = (3.3f32, 7.1f32, 0.95f32, 4.15f32);
    let h = w / 2.0;
    let (c_mat, g_mat) = ("metal_white", "metal_galv");
    let r1 = 0.95f32;
    let r2 = 0.22f32;
    let prof = |e: f32, z0: f32| -> Vec<[f32; 2]> {
        let mut out: Vec<[f32; 2]> = Vec::with_capacity(16);
        out.push([-h - e, z0 + zb]);
        for q in linspace_f32(std::f32::consts::PI, std::f32::consts::FRAC_PI_2, 9) {
            out.push([
                -h + r1 + (r1 + e) * q.cos(),
                hgt - r1 + (r1 + e) * q.sin() + zb,
            ]);
        }
        for q in linspace_f32(std::f32::consts::FRAC_PI_2, 0.0, 5) {
            out.push([
                h - r2 + (r2 + e) * q.cos(),
                hgt - r2 + (r2 + e) * q.sin() + zb,
            ]);
        }
        out.push([h + e, z0 + zb]);
        out
    };
    let shell =
        |b: &mut Builder, ya: f32, yb: f32, e: f32, mat: &str, ends: bool, e0: f32, z0: f32| {
            let p = prof(e, z0);
            let n = p.len();
            let mut v: Vec<V3> = Vec::with_capacity(2 * n);
            for pt in &p {
                v.push([pt[0], ya, pt[1]]);
            }
            for pt in &p {
                v.push([pt[0], yb, pt[1]]);
            }
            let g = b.rng.random();
            let side: Vec<Vec<u32>> = (0..n - 1)
                .map(|t| vec![t as u32, (t + n) as u32, (t + n + 1) as u32, (t + 1) as u32])
                .collect();
            b.add(v, side, mat, None, Some(g), false);
            if ends {
                let q = prof(e0 - 0.02, z0);
                let mut u: Vec<V3> = Vec::with_capacity(2 * n);
                for t in 0..n {
                    u.push([p[t][0], ya, p[t][1]]);
                }
                for t in 0..n {
                    u.push([q[t][0], ya, q[t][1]]);
                }
                let f1: Vec<Vec<u32>> = (0..n - 1)
                    .map(|t| vec![t as u32, (t + 1) as u32, (t + n + 1) as u32, (t + n) as u32])
                    .collect();
                b.add(u.clone(), f1, mat, None, Some(g), false);
                for pt in &mut u {
                    pt[1] = yb;
                }
                let f2: Vec<Vec<u32>> = (0..n - 1)
                    .map(|t| vec![t as u32, (t + n) as u32, (t + n + 1) as u32, (t + 1) as u32])
                    .collect();
                b.add(u, f2, mat, None, Some(g), false);
            }
        };
    let ys = linspace_f32(-d / 2.0, d / 2.0, 8);
    for k in 0..7 {
        let a = ys[k];
        let cc = ys[k + 1];
        shell(&mut b, a + 0.012, cc - 0.012, 0.0, c_mat, true, 0.0, 0.0);
        for q in [0.2f32, 0.4, 0.6, 0.8] {
            let y = a + (cc - a) * q;
            b.boxm(
                [-h - 0.028, y - 0.05, zb + 0.18],
                [-h + 0.01, y + 0.05, zb + hgt - r1 - 0.02],
                c_mat,
                0.012,
                None,
                None,
                "",
            );
            b.boxm(
                [h - 0.01, y - 0.05, zb + 0.18],
                [h + 0.028, y + 0.05, zb + hgt - r2 - 0.1],
                c_mat,
                0.012,
                None,
                None,
                "",
            );
        }
        for q in [0.3f32, 0.7] {
            let y = a + (cc - a) * q;
            let p = prof(0.022, 0.0);
            for j in 1..10 {
                b.beam(
                    [p[j][0], y, p[j][1]],
                    [p[j + 1][0], y, p[j + 1][1]],
                    0.06,
                    0.02,
                    c_mat,
                    [0.0, 1.0, 0.0],
                    0.0,
                    None,
                );
            }
        }
        if k > 0 {
            shell(&mut b, a - 0.035, a + 0.035, 0.03, c_mat, true, 0.0, 0.0);
            let y = a;
            if k == 2 || k == 5 {
                let p = prof(0.085, 0.3);
                let pts: Vec<V3> = p.iter().map(|pt| [pt[0], y, pt[1]]).collect();
                b.tube(&pts, 0.038, g_mat, 10, Some(0.03), true, None);
            }
        }
    }
    b.boxm(
        [-h - 0.05, -d / 2.0 - 0.03, zb - 0.06],
        [h + 0.05, d / 2.0 + 0.03, zb + 0.1],
        g_mat,
        0.015,
        None,
        None,
        "",
    );
    let p = prof(-0.03, 0.0);
    let n = p.len();
    // north end
    {
        let verts: Vec<V3> = p.iter().map(|pt| [pt[0], d / 2.0 - 0.03, pt[1]]).collect();
        b.add(
            verts,
            vec![(0..n as u32).collect()],
            c_mat,
            None,
            None,
            false,
        );
    }
    for x in [-0.8f32, 0.0, 0.8] {
        b.boxm(
            [x - 0.36, d / 2.0 - 0.05, zb + 0.5],
            [x + 0.36, d / 2.0 + 0.02, zb + 2.7],
            "metal_galv_dirty",
            0.012,
            None,
            None,
            "",
        );
    }
    // south intake
    let yf = -d / 2.0;
    {
        let verts: Vec<V3> = p.iter().rev().map(|pt| [pt[0], yf + 0.42, pt[1]]).collect();
        b.add(
            verts,
            vec![(0..n as u32).collect()],
            "interior_dark",
            None,
            None,
            false,
        );
    }
    let p2 = prof(0.0, 0.0);
    let top = zb + hgt - 0.42;
    {
        let mut verts: Vec<V3> = vec![
            [-h, yf, top],
            [h, yf, top],
            [h, yf, zb + hgt - r2],
            [h - 0.07, yf, zb + hgt - 0.07],
            [h - r2, yf, zb + hgt],
        ];
        for i in (1..=9).rev() {
            let pt = p2[i];
            if pt[1] > top {
                verts.push([pt[0], yf, pt[1]]);
            }
        }
        let cnt = verts.len() as u32;
        b.add(verts, vec![(0..cnt).collect()], c_mat, None, None, false);
    }
    for x in [-h + 0.05, -h / 3.0, h / 3.0, h - 0.05] {
        let zhi = if x.abs() < h - 0.1 || x > 0.0 {
            top + 0.02
        } else {
            zb + hgt - r1 + 0.25
        };
        b.boxm(
            [x - 0.05, yf - 0.04, zb + 0.1],
            [x + 0.05, yf + 0.16, zhi],
            c_mat,
            0.012,
            None,
            None,
            "",
        );
    }
    for z in [zb + 0.12, zb + 1.85, top - 0.04] {
        b.boxm(
            [-h + 0.02, yf - 0.03, z - 0.045],
            [h - 0.02, yf + 0.12, z + 0.045],
            c_mat,
            0.01,
            None,
            None,
            "",
        );
    }
    for i in 0..38 {
        let z = zb + 0.24 + i as f32 * (top - zb - 0.32) / 38.0;
        for (a, c_) in [
            (-h + 0.1, -h / 3.0 - 0.05),
            (-h / 3.0 + 0.05, h / 3.0 - 0.05),
            (h / 3.0 + 0.05, h - 0.1),
        ] {
            if b.rng.random() > 0.02 {
                let rot = -40.0 + b.rng.normal(2.0);
                let rnd = 0.3 + 0.3 * b.rng.random();
                let m = Mat4::t(0.0, yf + 0.08, z).mul(Mat4::r(rot, 0));
                b.boxm(
                    [a, -0.05, -0.004],
                    [c_, 0.05, 0.004],
                    "metal_louvre_dark",
                    0.0,
                    Some(m),
                    Some(rnd),
                    "",
                );
            }
        }
    }
    // fan deck ring, rail loops, hatch, conduit on top
    let (fx, fy, fr) = (0.22f32, 0.62f32, 1.40f32);
    let zt = zb + hgt;
    b.cyl(
        [fx, fy, zt - 0.35],
        [fx, fy, zt + 0.1],
        fr + 0.22,
        c_mat,
        48,
        Some(fr + 0.17),
        true,
        None,
        true,
    );
    b.ring(
        [fx, fy, zt + 0.08],
        fr + 0.24,
        fr + 0.05,
        0.05,
        g_mat,
        48,
        None,
        None,
    );
    for a in (0..360).step_by(30) {
        b.boxm(
            [fr + 0.17, -0.02, -0.3],
            [fr + 0.23, 0.02, 0.1],
            c_mat,
            0.0,
            Some(Mat4::t(fx, fy, zt).mul(Mat4::r(a as f32, 2))),
            None,
            "",
        );
    }
    b.boxm(
        [-0.35, -d / 2.0 + 0.35, zt],
        [0.55, -d / 2.0 + 1.15, zt + 0.07],
        c_mat,
        0.02,
        None,
        None,
        "",
    );
    for x in [-0.2f32, 0.4] {
        b.cyl(
            [x, -d / 2.0 + 0.55, zt + 0.07],
            [x, -d / 2.0 + 0.55, zt + 0.13],
            0.02,
            "metal_dark",
            8,
            None,
            true,
            None,
            true,
        );
    }
    b.tube(
        &[
            [-0.9, -d / 2.0 + 0.3, zt],
            [-0.9, -d / 2.0 + 0.3, zt + 0.42],
            [-0.1, -d / 2.0 + 0.3, zt + 0.42],
            [-0.1, -d / 2.0 + 0.3, zt],
        ],
        0.024,
        g_mat,
        8,
        Some(0.14),
        true,
        None,
    );
    b.tube(
        &[
            [-0.75, -d / 2.0 + 1.25, zt],
            [-0.75, -d / 2.0 + 1.25, zt + 0.4],
            [0.9, -d / 2.0 + 1.25, zt + 0.4],
            [0.9, -d / 2.0 + 1.25, zt],
        ],
        0.028,
        g_mat,
        8,
        Some(0.16),
        true,
        None,
    );
    b.tube(
        &[
            [h - 0.35, -d / 2.0 + 0.2, zt + 0.05],
            [h - 0.35, -0.95, zt + 0.05],
            [h - 0.2, -0.8, zt + 0.05],
            [h + 0.07, -0.8, zt - 0.1],
            [h + 0.07, -0.8, zb],
        ],
        0.03,
        g_mat,
        8,
        None,
        true,
        None,
    );
    b.boxm(
        [h - 0.55, -d / 2.0 + 1.6, zt],
        [h - 0.1, -d / 2.0 + 2.0, zt + 0.3],
        "metal_grey",
        0.015,
        None,
        None,
        "",
    );
    for y in [2.35f32, 2.9] {
        b.boxm(
            [-0.9, y - 0.16, zt],
            [1.2, y + 0.16, zt + 0.12],
            "metal_galv_dirty",
            0.015,
            None,
            None,
            "",
        );
        for i in 0..12 {
            b.boxm(
                [-0.85 + i as f32 * 0.17, y - 0.17, zt + 0.02],
                [-0.79 + i as f32 * 0.17, y + 0.17, zt + 0.135],
                "metal_dark",
                0.0,
                None,
                None,
                "",
            );
        }
    }
    b.tube(
        &[
            [-1.0, d / 2.0 - 0.2, zt],
            [-1.0, d / 2.0 - 0.2, zt + 0.85],
            [1.3, d / 2.0 - 0.2, zt + 0.85],
            [1.3, d / 2.0 - 0.2, zt],
        ],
        0.028,
        g_mat,
        8,
        Some(0.14),
        true,
        None,
    );
    b.tube(
        &[
            [-1.0, d / 2.0 - 0.2, zt + 0.45],
            [1.3, d / 2.0 - 0.2, zt + 0.45],
        ],
        0.02,
        g_mat,
        8,
        None,
        true,
        None,
    );
    // mid-height service pipe along the street side
    let (px, pz) = (-h - 0.38, zb + 2.35);
    b.tube(
        &[
            [px, d / 2.0 + 0.35, zb - 0.4],
            [px, d / 2.0 + 0.35, pz],
            [px, -d / 2.0 + 0.15, pz],
            [px, -d / 2.0 + 0.15, pz - 0.55],
            [px + 0.4, -d / 2.0 + 0.15, pz - 0.55],
        ],
        0.068,
        c_mat,
        14,
        Some(0.2),
        true,
        None,
    );
    b.tube(
        &[
            [px - 0.02, d / 2.0 - 0.3, pz - 1.75],
            [px - 0.02, -d / 2.0 + 0.1, pz - 1.75],
        ],
        0.05,
        g_mat,
        12,
        None,
        true,
        None,
    );
    for y in &ys[1..ys.len() - 1] {
        let y = *y;
        b.beam(
            [px, y, pz],
            [-h, y, pz],
            0.05,
            0.05,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.cbox([px, y, pz], [0.17, 0.09, 0.17], g_mat, 0.015, 0.0, None, "");
        b.beam(
            [px, y, pz - 1.75],
            [-h, y, pz - 1.75],
            0.05,
            0.04,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for y in [ys[2], ys[5]] {
        K::valve(
            &mut b,
            [px, y + 0.4, pz],
            [0.0, 1.0, 0.0],
            0.068,
            "metal_dark",
            "paint_red",
            [0.0, 0.0, 1.0],
        );
    }
    // dunnage
    for x in [-h + 0.35, 0.0, h - 0.35] {
        b.ibeam(
            [x, -d / 2.0 - 0.25, zb - 0.18],
            [x, d / 2.0 + 0.25, zb - 0.18],
            0.18,
            0.26,
            "metal_rust_dark",
            0.016,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    for y in linspace_f32(-d / 2.0 + 0.3, d / 2.0 - 0.3, 4) {
        b.ibeam(
            [-h - 0.75, y, zb - 0.4],
            [h + 0.1, y, zb - 0.4],
            0.14,
            0.18,
            "metal_rust_dark",
            0.014,
            [0.0, 0.0, 1.0],
            None,
        );
        for x in [-h - 0.6, -h + 0.35, h - 0.35] {
            b.beam(
                [x, y, 0.0],
                [x, y, zb - 0.48],
                0.12,
                0.12,
                "metal_rust_dark",
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
            b.cbox(
                [x, y, 0.03],
                [0.36, 0.36, 0.06],
                "concrete_dirty",
                0.01,
                0.0,
                None,
                "",
            );
            b.cbox(
                [x, y, 0.07],
                [0.24, 0.24, 0.02],
                "metal_rust",
                0.0,
                0.0,
                None,
                "",
            );
        }
    }
    for x in arange(-h - 0.72, -h - 0.02, 0.085) {
        b.boxm(
            [x - 0.022, -d / 2.0, zb - 0.31],
            [x + 0.022, d / 2.0, zb - 0.285],
            "metal_rust_dark",
            0.0,
            None,
            Some(0.4),
            "",
        );
    }
    let m = X.mul(Mat4::t(cx, cy, ZP2)).mul(Mat4::r(-1.5, 2));
    b.obj("r1r_tower", c, Some(m));
    K::put(
        c,
        "fan",
        m.mul(Mat4::t(fx, fy, zt + 0.06)),
        3,
        &json!({"r": fr, "blades": 10, "sh": 0.62, "shroud_mat": "metal_galv", "blade_mat": "metal_white"}),
    );
    put(c, "ac_pad", cx - 2.6, cy + 2.9, ZP2, 10.0, 0, &json!({}));
    let bb = bld(bv, "p2");
    for x in [-0.45f32, 0.45] {
        bb.beam(
            [cx - 2.75 + x, cy + 2.6, ZP2],
            [cx - 2.75 + x, cy + 3.3, ZP2 + 1.5],
            0.05,
            0.05,
            g_mat,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        bb.beam(
            [cx - 2.75 + x, cy + 3.3, ZP2],
            [cx - 2.75 + x, cy + 2.6, ZP2 + 1.5],
            0.05,
            0.05,
            g_mat,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    bb.boxm(
        [cx - 3.3, cy + 2.5, ZP2 + 1.5],
        [cx - 2.2, cy + 3.4, ZP2 + 1.55],
        "metal_galv_dirty",
        0.01,
        None,
        None,
        "",
    );
    bb.beam(
        [cx - 3.25, cy + 2.6, ZP2 + 0.8],
        [cx - 2.25, cy + 2.6, ZP2 + 0.8],
        0.05,
        0.05,
        g_mat,
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
}

/// `curb_hood`: square duct that rises from a curb and rolls over to an open, dark mouth.
fn curb_hood_into(
    coll: &mut Collection,
    x: f32,
    y: f32,
    z: f32,
    w: f32,
    h: f32,
    face: f32,
    mat: &str,
) {
    let mut b = Builder::new(&format!("r1r_hood{:.1}", x));
    let r_ = w * 0.62;
    let a: Vec<f32> = linspace_f32(0.0, std::f32::consts::FRAC_PI_2, 9);
    let n = a.len();
    let zc = h - r_;
    b.boxm(
        [-w / 2.0 - 0.1, -w / 2.0 - 0.1, 0.0],
        [w / 2.0 + 0.1, w / 2.0 + 0.1, 0.22],
        "metal_rust",
        0.01,
        None,
        None,
        "",
    );
    b.boxm(
        [-w / 2.0 - 0.18, -w / 2.0 - 0.18, 0.0],
        [w / 2.0 + 0.18, w / 2.0 + 0.18, 0.03],
        "roof_tar",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [-w / 2.0, -w / 2.0, 0.2],
        [w / 2.0, w / 2.0, zc],
        mat,
        0.01,
        None,
        None,
        "",
    );
    let mut out = [[[0.0f32; 3]; 9]; 2];
    for s in 0..2 {
        let sx = if s == 0 { -1.0f32 } else { 1.0 };
        for i in 0..n {
            out[s][i] = [
                sx * w / 2.0,
                -w / 2.0 + w * a[i].cos(),
                zc + w * a[i].sin() * 0.86,
            ];
        }
    }
    let inn = [-w / 2.0, zc];
    let g = b.rng.random();
    for i in 0..n - 1 {
        b.add(
            vec![out[0][i], out[1][i], out[1][i + 1], out[0][i + 1]],
            vec![vec![0, 3, 2, 1]],
            mat,
            None,
            Some(g),
            false,
        );
        for s in 0..2 {
            let v = vec![out[s][i], out[s][i + 1], [out[s][0][0], inn[0], inn[1]]];
            let f = if s == 0 { vec![0, 2, 1] } else { vec![0, 1, 2] };
            b.add(v, vec![f], mat, None, Some(g), false);
        }
    }
    let t = zc + w * 0.86;
    b.boxm(
        [-w / 2.0, -w / 2.0 - 0.55, t - 0.02],
        [w / 2.0, -w / 2.0 + 0.02, t],
        mat,
        0.0,
        None,
        Some(g),
        "",
    );
    b.boxm(
        [-w / 2.0, -w / 2.0 - 0.55, zc],
        [w / 2.0, -w / 2.0 + 0.02, zc + 0.02],
        mat,
        0.0,
        None,
        Some(g),
        "",
    );
    for sx in [-1.0f32, 1.0] {
        b.boxm(
            [sx * w / 2.0 - 0.01, -w / 2.0 - 0.55, zc],
            [sx * w / 2.0 + 0.01, -w / 2.0 + 0.02, t],
            mat,
            0.0,
            None,
            Some(g),
            "",
        );
    }
    b.quad(
        [-w / 2.0, -w / 2.0 - 0.12, zc],
        [w / 2.0, -w / 2.0 - 0.12, zc],
        [w / 2.0, -w / 2.0 - 0.12, t],
        [-w / 2.0, -w / 2.0 - 0.12, t],
        "interior_dark",
        None,
        None,
    );
    for q in [-0.17f32, 0.17] {
        b.boxm(
            [q * w - 0.012, -w / 2.0 - 0.5, zc],
            [q * w + 0.012, -w / 2.0 - 0.47, t],
            "metal_dark",
            0.0,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [-w / 2.0, -w / 2.0 - 0.5, (zc + t) / 2.0 - 0.012],
        [w / 2.0, -w / 2.0 - 0.47, (zc + t) / 2.0 + 0.012],
        "metal_dark",
        0.0,
        None,
        None,
        "",
    );
    let trims = [
        (
            [-w / 2.0 - 0.04, -w / 2.0 - 0.58, t - 0.02],
            [w / 2.0 + 0.04, -w / 2.0 - 0.53, t + 0.04],
        ),
        (
            [-w / 2.0 - 0.04, -w / 2.0 - 0.58, zc - 0.04],
            [w / 2.0 + 0.04, -w / 2.0 - 0.53, zc + 0.02],
        ),
        (
            [-w / 2.0 - 0.04, -w / 2.0 - 0.58, zc],
            [-w / 2.0 + 0.02, -w / 2.0 - 0.53, t],
        ),
        (
            [w / 2.0 - 0.02, -w / 2.0 - 0.58, zc],
            [w / 2.0 + 0.04, -w / 2.0 - 0.53, t],
        ),
    ];
    for (lo, hi) in trims {
        b.boxm(lo, hi, "metal_galv", 0.006, None, None, "");
    }
    for zz in [zc, 0.5f32] {
        b.boxm(
            [-w / 2.0 - 0.025, -w / 2.0 - 0.025, zz - 0.025],
            [w / 2.0 + 0.025, w / 2.0 + 0.025, zz + 0.025],
            "metal_galv",
            0.006,
            None,
            None,
            "",
        );
    }
    for sx in [-1.0f32, 1.0] {
        b.beam(
            [sx * (w / 2.0 - 0.1), -w / 2.0 - 0.5, 0.0],
            [sx * (w / 2.0 - 0.1), -w / 2.0 - 0.5, zc],
            0.045,
            0.045,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    b.obj("r1r_hood", coll, Some(m_world(x, y, z, face)));
}

fn curb_hood(D: &mut Dress, x: f32, y: f32, z: f32, w: f32, h: f32, face: f32, mat: &str) {
    curb_hood_into(&mut D.c, x, y, z, w, h, face, mat);
}

// ---------------------------------------------------------------- small props

fn pot(b: &mut Builder, x: f32, y: f32, z: f32, r: f32, h: f32, n: i32, mat: &str) {
    b.cyl(
        [x, y, z],
        [x, y, z + r * 1.5],
        r * 0.72,
        mat,
        14,
        Some(r),
        true,
        None,
        true,
    );
    b.ring(
        [x, y, z + r * 1.4],
        r * 1.1,
        r * 0.86,
        r * 0.28,
        mat,
        14,
        None,
        None,
    );
    b.cyl(
        [x, y, z + r * 1.4],
        [x, y, z + r * 1.5],
        r * 0.88,
        "soil",
        12,
        None,
        true,
        None,
        true,
    );
    for _ in 0..7 {
        let a = b.rng.random() * 6.28;
        let s = r * 1.3 * b.rng.random();
        let zt = z + r * 1.5 + h * (0.5 + 0.5 * b.rng.random());
        b.cyl(
            [x, y, z + r * 1.4],
            [x + a.cos() * s, y + a.sin() * s, zt],
            0.006,
            "kit_leaf",
            4,
            None,
            true,
            None,
            true,
        );
    }
    for _ in 0..n {
        let a = b.rng.random() * 6.28;
        let s = r * (0.3 + 1.5 * b.rng.random());
        let cx = x + a.cos() * s;
        let cy = y + a.sin() * s;
        let zc = z + r * 1.5 + h * b.rng.random();
        let l = 0.05 + 0.07 * b.rng.random();
        let m = Mat4::t(cx, cy, zc)
            .mul(Mat4::r(a.to_degrees(), 2))
            .mul(Mat4::r(20.0 + b.rng.normal(28.0), 1))
            .mul(Mat4::r(b.rng.normal(30.0), 0));
        let base: [V3; 4] = [
            [0.0, 0.0, 0.0],
            [l * 0.5, -l * 0.35, 0.02],
            [l, 0.0, 0.0],
            [l * 0.5, l * 0.35, 0.02],
        ];
        let verts: Vec<V3> = base.iter().map(|&p| m.point(p)).collect();
        b.add(
            verts,
            vec![vec![0, 1, 2], vec![0, 2, 3]],
            "r1r_leaf",
            None,
            None,
            false,
        );
    }
}

fn planter(b: &mut Builder, x: f32, y: f32, z: f32, l: f32, rot: f32, n: usize) {
    let m = Mat4::t(x, y, z).mul(Mat4::r(rot, 2));
    for (lo, hi, mat) in [
        ([-l / 2.0, -0.17, 0.04], [l / 2.0, -0.14, 0.36], "kit_board"),
        ([-l / 2.0, 0.14, 0.04], [l / 2.0, 0.17, 0.36], "kit_board"),
        (
            [-l / 2.0, -0.14, 0.04],
            [-l / 2.0 + 0.03, 0.14, 0.36],
            "kit_board",
        ),
        (
            [l / 2.0 - 0.03, -0.14, 0.04],
            [l / 2.0, 0.14, 0.36],
            "kit_board",
        ),
        ([-l / 2.0, -0.14, 0.04], [l / 2.0, 0.14, 0.30], "soil"),
    ] {
        b.boxm(lo, hi, mat, 0.004, Some(m), None, "");
    }
    for _ in 0..n {
        let u = (b.rng.random() - 0.5) * l;
        let v = b.rng.normal(0.11);
        let w = 0.34 + b.rng.normal(0.18).abs();
        let c = m.point([u, v, w]);
        let s = 0.05 + 0.08 * b.rng.random();
        let k = Mat4::t(c[0], c[1], c[2])
            .mul(Mat4::r(b.rng.random() * 360.0, 2))
            .mul(Mat4::r(10.0 + b.rng.normal(30.0), 1));
        let base: [V3; 4] = [
            [0.0, 0.0, 0.0],
            [s * 0.5, -s * 0.3, 0.02],
            [s, 0.0, 0.0],
            [s * 0.5, s * 0.3, 0.02],
        ];
        let verts: Vec<V3> = base.iter().map(|&p| k.point(p)).collect();
        b.add(
            verts,
            vec![vec![0, 1, 2], vec![0, 2, 3]],
            "r1r_leaf",
            None,
            None,
            false,
        );
    }
}

fn chair(b: &mut Builder, x: f32, y: f32, z: f32, rot: f32, tipped: bool) {
    let tip = if tipped {
        Mat4::t(0.0, 0.25, 0.27)
            .mul(Mat4::r(96.0, 0))
            .mul(Mat4::t(0.0, 0.0, -0.1))
    } else {
        Mat4::IDENTITY
    };
    let m = Mat4::t(x, y, z).mul(Mat4::r(rot, 2)).mul(tip);
    let p = |a: f32, bb: f32, c: f32| m.point([a, bb, c]);
    let g = b.rng.random();
    let a_mat = "metal_alu";
    for s in [-0.26f32, 0.26] {
        b.tube(
            &[p(s, -0.26, 0.0), p(s, 0.2, 0.42), p(s, 0.36, 0.95)],
            0.012,
            a_mat,
            6,
            Some(0.05),
            true,
            None,
        );
        b.tube(
            &[p(s, 0.28, 0.0), p(s, -0.24, 0.42)],
            0.012,
            a_mat,
            6,
            None,
            true,
            None,
        );
        b.tube(
            &[p(s, -0.24, 0.42), p(s, 0.2, 0.42)],
            0.012,
            a_mat,
            6,
            None,
            true,
            None,
        );
        b.tube(
            &[p(s, -0.25, 0.62), p(s, 0.27, 0.62)],
            0.016,
            "kit_board",
            6,
            None,
            true,
            None,
        );
    }
    for (yy, zz) in [
        (-0.24f32, 0.42f32),
        (0.2, 0.42),
        (0.36, 0.95),
        (-0.26, 0.01),
        (0.28, 0.01),
    ] {
        b.cyl(
            p(-0.26, yy, zz),
            p(0.26, yy, zz),
            0.012,
            a_mat,
            6,
            None,
            true,
            None,
            true,
        );
    }
    let up_web = if tipped {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    for i in 0..5 {
        let u = -0.2 + i as f32 * 0.095;
        b.beam(
            p(-0.25, u, 0.425),
            p(0.25, u, 0.425),
            0.066,
            0.006,
            "r1r_web",
            up_web,
            0.0,
            Some(g),
        );
    }
    for i in 0..6 {
        let f = i as f32 / 6.0;
        b.beam(
            p(-0.25, 0.215 + 0.13 * f, 0.5 + 0.42 * f),
            p(0.25, 0.215 + 0.13 * f, 0.5 + 0.42 * f),
            0.062,
            0.006,
            "r1r_web",
            [0.0, 0.0, 1.0],
            0.0,
            Some(g),
        );
    }
}

fn stepladder(b: &mut Builder, x: f32, y: f32, z: f32, rot: f32, h: f32, flat: bool) {
    let fm = if flat {
        Mat4::r(90.0, 0)
    } else {
        Mat4::IDENTITY
    };
    let m = Mat4::t(x, y, z).mul(Mat4::r(rot, 2)).mul(fm);
    let p = |a: f32, bb: f32, c: f32| m.point([a, bb, c]);
    let s = if flat { 0.03f32 } else { 0.34f32 };
    for k in [-1.0f32, 1.0] {
        b.beam(
            p(k * 0.24, -s, 0.0),
            p(k * 0.16, 0.0, h),
            0.06,
            0.025,
            "paint_yellow",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            p(k * 0.24, s, 0.0),
            p(k * 0.16, 0.0, h),
            0.03,
            0.03,
            "metal_alu",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let n = (h / 0.28) as i32;
    for i in 1..n {
        let t = i as f32 * 0.28 / h;
        let w = 0.24 - 0.08 * t;
        b.boxm(
            [-w, -s * (1.0 - t) - 0.05, i as f32 * 0.28],
            [w, -s * (1.0 - t) + 0.05, i as f32 * 0.28 + 0.025],
            "metal_alu",
            0.0,
            Some(m),
            None,
            "",
        );
    }
    b.boxm(
        [-0.2, -0.1, h - 0.02],
        [0.2, 0.1, h + 0.04],
        "paint_yellow",
        0.01,
        Some(m),
        None,
        "",
    );
}

// ---------------------------------------------------------------- pigeons

fn pigeon_ell(b: &mut Builder, m: Mat4, c: (f32, f32, f32, f32), rad: V3, n: usize, rnd: f32) {
    let mut s = Builder::new("e");
    K::blob(
        &mut s,
        [0.0, 0.0, 0.0],
        rad,
        "r1r_pigeon",
        &mut b.rng,
        n,
        0.0,
        None,
        Some(rnd),
    );
    let mat = m.mul(Mat4::t(c.0, c.1, c.2)).mul(Mat4::r(c.3, 1));
    b.stamp_mb(&s, &[mat], false);
}

/// `pigeon(pose, seed)`: pombo de ~500 tris em tamanho real; pose: stand | peck | puff.
pub fn pigeon<S: ToString>(pose: &str, seed: S) -> Mesh {
    let seed_s = seed.to_string();
    let mut b = Builder::new(&format!("pig{}{}", pose, seed_s));
    let g = b.rng.random();
    let m = if pose == "peck" {
        Mat4::t(0.0, 0.0, 0.12)
            .mul(Mat4::r(24.0, 1))
            .mul(Mat4::t(0.0, 0.0, -0.12))
    } else {
        Mat4::IDENTITY
    };
    let f = if pose == "puff" { 1.12f32 } else { 1.0f32 };
    pigeon_ell(
        &mut b,
        m,
        (0.0, 0.0, 0.135, -14.0),
        [0.115, 0.062 * f, 0.062 * f],
        12,
        g,
    );
    pigeon_ell(
        &mut b,
        m,
        (0.085, 0.0, 0.205, -62.0),
        [0.065, 0.036, 0.036],
        8,
        (g + 0.3) % 1.0,
    );
    let hx = if pose != "puff" {
        (0.115f32, 0.24f32)
    } else {
        (0.105, 0.215)
    };
    pigeon_ell(
        &mut b,
        m,
        (hx.0, 0.0, hx.1, 0.0),
        [0.034, 0.026, 0.027],
        8,
        (g + 0.3) % 1.0,
    );
    b.cyl(
        m.point([hx.0 + 0.028, 0.0, hx.1]),
        m.point([hx.0 + 0.058, 0.0, hx.1 - 0.008]),
        0.008,
        "metal_dark",
        5,
        Some(0.0),
        true,
        None,
        true,
    );
    for s in [-1.0f32, 1.0] {
        let local = [
            [0.05, s * 0.058 * f, 0.165],
            [-0.06, s * 0.066 * f, 0.15],
            [-0.17, s * 0.02, 0.115],
            [-0.05, s * 0.06 * f, 0.11],
        ];
        let verts: Vec<V3> = local.iter().map(|&p| m.point(p)).collect();
        let face = if s < 0.0 {
            vec![0, 1, 2, 3]
        } else {
            vec![3, 2, 1, 0]
        };
        b.add(
            verts,
            vec![face],
            "r1r_pigeon",
            None,
            Some((g + 0.12) % 1.0),
            false,
        );
        b.cyl(
            [0.012, s * 0.022, 0.0],
            [0.0, s * 0.024, 0.085],
            0.005,
            "metal_rust",
            5,
            None,
            true,
            None,
            true,
        );
        b.boxm(
            [-0.012, s * 0.022 - 0.014, 0.0],
            [0.032, s * 0.022 + 0.014, 0.005],
            "metal_rust",
            0.0,
            None,
            None,
            "",
        );
    }
    let tail_local = [
        [-0.09, -0.03, 0.125],
        [-0.21, -0.045, 0.095],
        [-0.21, 0.045, 0.095],
        [-0.09, 0.03, 0.125],
        [-0.09, 0.0, 0.108],
        [-0.2, 0.0, 0.083],
    ];
    let tail: Vec<V3> = tail_local.iter().map(|&p| m.point(p)).collect();
    b.add(
        tail,
        vec![vec![0, 3, 2, 1], vec![0, 1, 5, 4], vec![4, 5, 2, 3]],
        "r1r_pigeon",
        None,
        Some((g + 0.5) % 1.0),
        false,
    );
    b.mesh(&format!("r1r_pigeon_{}{}", pose, seed_s))
}

/// `flock`: pigeons on copings and roofs: runs of birds, irregular spacing.
fn flock(D: &mut Dress, seed: i64) {
    let mut r = rng(format!("flock{}", seed));
    let poses = ["stand", "stand", "puff", "peck", "puff", "stand"];
    let ms: Vec<Arc<Mesh>> = poses
        .iter()
        .enumerate()
        .map(|(i, p)| Arc::new(pigeon(p, i)))
        .collect();
    let mut mats: Vec<Mat4> = Vec::new();
    let mut wh: Vec<usize> = Vec::new();
    let perch: [((f32, f32), (f32, f32), f32, i32); 14] = [
        ((23.58, -109.0), (23.58, -113.2), 96.665, 15),
        ((23.58, -116.0), (23.58, -121.0), 96.665, 9),
        ((23.58, -100.6), (23.58, -102.2), 96.665, 5),
        ((32.55, -110.2), (32.55, -114.8), 113.045, 12),
        ((32.55, -117.2), (32.55, -120.2), 113.045, 5),
        ((34.2, -121.32), (39.0, -121.32), 113.045, 10),
        ((28.58, -110.0), (28.58, -116.5), 105.03, 8),
        ((47.84, -115.0), (47.84, -120.6), 113.02, 13),
        ((47.84, -124.0), (47.84, -127.0), 113.02, 5),
        ((32.0, -123.5), (38.0, -123.5), 100.33, 8),
        ((35.2, -114.64), (38.6, -114.64), 115.98, 6),
        ((32.08, -124.5), (32.08, -128.5), 99.16, 5),
        ((38.4, -133.38), (42.7, -133.38), 98.36, 5),
        ((20.7, -101.0), (20.7, -106.0), 85.6, 0),
    ];
    for ((xa, ya), (xb, yb), z, n) in perch {
        let n = n as usize;
        let loc = r.random();
        let m1 = n / 2 + n % 2;
        let m2 = n / 2;
        let mut t: Vec<f32> = Vec::with_capacity(n);
        for _ in 0..m1 {
            t.push(loc + r.normal(0.12));
        }
        for _ in 0..m2 {
            t.push(r.random());
        }
        for v in &mut t {
            *v = v.clamp(0.0, 1.0);
        }
        t.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let l = ((xb - xa).powi(2) + (yb - ya).powi(2)).sqrt();
        let l = l.max(1e-9);
        for k in 1..n {
            let step = (0.2 + 0.12 * r.random()) / l;
            t[k] = t[k].max(t[k - 1] + step);
        }
        for &s in t.iter() {
            if s > 1.0 {
                continue;
            }
            let sign = if r.random() < 0.6 { 90.0 } else { -90.0 };
            let a = (yb - ya).atan2(xb - xa).to_degrees() + sign + r.normal(28.0);
            let scale = 0.92 + 0.16 * r.random();
            let mat = m_world(xa + (xb - xa) * s, ya + (yb - ya) * s, z, a)
                .mul(Mat4::s(scale, scale, scale));
            mats.push(mat);
            let choices = [0usize, 1, 2, 4, 5];
            wh.push(choices[r.choice(5)]);
        }
    }
    for (x, y, z, n, s) in [
        (26.2f32, -104.2f32, ZR, 11i32, 0.55f32),
        (25.9, -123.6, ZR, 14, 0.75),
        (28.9, -129.6, ZR, 7, 0.5),
        (54.6, -114.6, ZP2, 8, 0.7),
        (34.2, -113.8, ZP1, 5, 0.35),
    ] {
        for _ in 0..n {
            let px = x + r.normal(s);
            let py = y + r.normal(s);
            let rot = r.random() * 360.0;
            let scale = 0.92 + 0.16 * r.random();
            mats.push(m_world(px, py, z + 0.008, rot).mul(Mat4::s(scale, scale, scale)));
            let choices = [0usize, 3, 3, 5];
            wh.push(choices[r.choice(4)]);
        }
    }
    let _ = instances("r1r_pigeons", &ms, &mats, &mut D.c, Some(&wh));
}

// ---------------------------------------------------------------- zones

fn zone_p1(D: &mut Dress) {
    put(
        &mut D.c,
        "tank_wood",
        HERO_TANK1.0,
        HERO_TANK1.1,
        ZP1,
        0.0,
        11,
        &json!({"r":1.82,"h":3.75,"leg":2.7,"rise":0.86,"ladder_side":112,"cage":false,"hoops":8,"body_mat":"r1r_cedar","roof_mat":"r1r_cedar_roof"}),
    );
    put(
        &mut D.c,
        "tank_wood",
        HERO_TANK2.0,
        HERO_TANK2.1,
        ZP1,
        4.0,
        12,
        &json!({"r":1.80,"h":3.72,"leg":2.35,"rise":0.86,"ladder_side":74,"cage":false,"hoops":8,"body_mat":"r1r_cedar","roof_mat":"r1r_cedar_roof"}),
    );
    {
        let b = D.mb("plant");
        plant_box(b);
    }
    vent_cluster(D);
    let Dress { c, b: bv } = D;
    let b = bld(bv, "p1");
    let z = ZP1;
    for (x, y, w, d, mt, a) in [
        (
            39.2f32,
            -115.7f32,
            1.6f32,
            1.9f32,
            "roof_membrane_grey",
            5.0f32,
        ),
        (33.75, -118.0, 0.9, 2.6, "roof_tar", 0.0),
        (39.0, -119.8, 1.6, 1.1, "roof_tar", -6.0),
        (43.6, -114.5, 1.1, 1.6, "roof_membrane_grey", 3.0),
        (40.3, -108.8, 1.9, 1.2, "roof_tar", 0.0),
    ] {
        patch(b, x, y, w, d, z, mt, a, 0.022, 0.12);
    }
    let rubble_mats = [
        "stucco_white_dirty",
        "concrete_dirty",
        "brick_brown",
        "stucco_grey",
        "roof_tar",
        "stucco_cream",
    ];
    for (x, y, n, sx, sy) in [
        (34.1f32, -109.6f32, 60i32, 0.28f32, 0.9f32),
        (34.25, -111.7, 46, 0.25, 0.7),
        (34.0, -113.6, 22, 0.2, 0.5),
    ] {
        rubble(b, x, y, z, n, sx, sy, &rubble_mats, 0.10);
    }
    for (x, y, n, sx, sy) in [
        (44.0f32, -117.4f32, 46i32, 0.25f32, 1.0f32),
        (43.9, -119.6, 38, 0.3, 0.5),
        (33.5, -119.9, 16, 0.2, 0.5),
        (39.1, -120.7, 12, 0.6, 0.12),
        (41.0, -107.95, 18, 0.7, 0.12),
    ] {
        rubble_def(b, x, y, z, n, sx, sy);
    }
    rubble_def(b, 43.95, -115.9, z, 18, 0.2, 0.35);
    put(
        c,
        "hatch",
        42.3,
        -114.2,
        z,
        90.0,
        1,
        &json!({"open": false}),
    );
    put(
        c,
        "vent_pipe",
        34.45,
        -116.2,
        z,
        0.0,
        0,
        &json!({"r":0.055,"h":1.0}),
    );
    put(c, "vent_goose", 39.4, -116.6, z, 200.0, 1, &json!({}));
    put(
        c,
        "elec_box",
        39.35,
        -108.55,
        z,
        270.0,
        1,
        &json!({"w":0.6,"h":1.1}),
    );
    boards(
        b,
        33.2,
        34.1,
        -117.4,
        -114.9,
        z + 0.01,
        0.14,
        0.02,
        "y",
        "r1r_deck",
        0.06,
        0.5,
    );
    put(
        c,
        "plank_pile",
        33.95,
        -119.0,
        z,
        86.0,
        1,
        &json!({"l":2.6}),
    );
    put(c, "bucket_junk", 39.05, -117.3, z, 40.0, 1, &json!({}));
    put(c, "pallet", 44.0, -121.0 + 1.0, z, 12.0, 0, &json!({}));
    let pts = w_points(&[
        [36.25, -118.71, z + 0.16],
        [38.6, -118.71, z + 0.16],
        [41.6, -118.3, z + 0.16],
    ]);
    K::pipe_run(
        c,
        &pts,
        0.05,
        2,
        51,
        None,
        Some(z),
        "metal_galv_dirty",
        true,
        false,
    );
    let pts = w_points(&[
        [39.2, -118.5, z + 0.14],
        [39.2, -115.0, z + 0.14],
        [38.95, -114.0, z + 0.14],
        [38.95, -112.0, z + 0.14],
    ]);
    K::pipe_run(
        c,
        &pts,
        0.045,
        2,
        52,
        None,
        Some(z),
        "metal_rust_dark",
        true,
        false,
    );
    let pts = w_points(&[[33.35, -120.6, z + 0.02], [33.35, -108.4, z + 0.02]]);
    K::cable_run(c, &pts, 0.014, 4, 53, false, 0.25);
    let pts = w_points(&[
        [39.0, -108.6, z + 0.02],
        [41.6, -108.3, z + 0.02],
        [44.2, -108.3, z + 0.02],
    ]);
    K::cable_run(c, &pts, 0.014, 3, 54, false, 0.25);
    for (x, y) in [(44.2f32, -113.2f32), (33.3, -108.2)] {
        drain(b, x, y, z + 0.004);
    }
    for _ in 0..700 {
        let s = 0.012 + 0.03 * b.rng.random().powi(2);
        let px = 33.0 + 11.6 * b.rng.random();
        let py = -120.9 + 13.1 * b.rng.random();
        let m = ["limestone", "concrete_dirty", "stucco_white_dirty"][b.rng.integers(0, 3)];
        blob_shared(
            b,
            [px, py, z + s * 0.4],
            [s, s * 0.8, s * 0.6],
            m,
            5,
            0.2,
            Some(-s * 0.4),
        );
    }
    let poly = r1::roof("P1").poly.clone();
    K::debris(
        c,
        &poly,
        z,
        0.9,
        sseed("p1"),
        0.0,
        &[
            [35.0, -114.8, 38.9, -107.0],
            [41.7, -112.2, 44.6, -108.7],
            [39.2, -113.1, 40.9, -110.3],
        ],
    );
}

fn zone_p2(D: &mut Dress) {
    let _ = bld(&mut D.b, "p2");
    let z = ZP2;
    put(
        &mut D.c,
        "tank_wood",
        HERO_TANK_P2.0,
        HERO_TANK_P2.1,
        z,
        0.0,
        21,
        &json!({"r":2.22,"h":4.7,"leg":3.2,"rise":0.80,"roof":"panel","roof_mat":"roof_silver","body_mat":"r1r_cedar","ladder_side":165,"cage":true,"hoops":9}),
    );
    ribbed_tower(D);
    curb_hood(D, 49.75, -121.2, z, 1.2, 1.45, 270.0, "metal_galv_dirty");
    let Dress { c, b: bv } = D;
    let b = bld(bv, "p2");
    boards(
        b,
        48.25,
        57.4,
        -128.0,
        -125.35,
        z + 0.01,
        0.145,
        0.014,
        "x",
        "r1r_deck",
        0.07,
        0.5,
    );
    boards(
        b,
        48.2,
        49.1,
        -119.6,
        -113.2,
        z + 0.01,
        0.14,
        0.018,
        "y",
        "r1r_deck",
        0.10,
        0.5,
    );
    for (x, y, w, d, mt, a) in [
        (
            55.6f32,
            -112.6f32,
            2.4f32,
            3.1f32,
            "roof_membrane_grey",
            2.0f32,
        ),
        (49.4, -124.3, 2.0, 1.4, "roof_tar", -3.0),
        (50.2, -116.6, 1.6, 2.4, "roof_membrane_grey", 4.0),
        (55.9, -116.2, 1.9, 1.6, "roof_tar", 0.0),
        (53.6, -107.3, 2.8, 1.1, "roof_tar", 1.0),
        (48.9, -108.0, 1.1, 2.0, "roof_membrane_grey", 0.0),
    ] {
        patch0(b, x, y, w, d, z, mt, a);
    }
    for y in arange(-124.5, -106.8, 1.04) {
        let p0y = y + b.rng.normal(0.03);
        let p1y = y + b.rng.normal(0.03);
        seam(
            b,
            [48.2, p0y],
            [57.4, p1y],
            z,
            0.05,
            "r1r_seam",
            0.016,
            0.28,
        );
    }
    for (i, y) in arange(-124.4, -106.8, 1.02).iter().enumerate() {
        let y = *y;
        let mt = if i % 3 == 1 {
            "roof_tar"
        } else {
            "roof_membrane_grey"
        };
        patch(
            b,
            52.8,
            y,
            9.0,
            1.06,
            z,
            mt,
            0.0,
            0.010 + 0.003 * (i % 2) as f32,
            0.02,
        );
    }
    for i in 0..34 {
        let x = 48.4 + 8.9 * b.rng.random();
        let y = -124.6 + 18.0 * ((i as f32 * 0.618) % 1.0);
        let s = 0.28 + 0.75 * b.rng.random().powf(1.6);
        let mt = [
            "roof_silver",
            "stucco_white_dirty",
            "roof_silver",
            "concrete_clean",
        ][i % 4];
        let t = 0.018 + 0.0003 * i as f32;
        wash(
            b,
            x,
            y,
            z,
            s,
            mt,
            t,
            0.7,
            Some([48.2, 57.4, -124.8, -106.5]),
        );
    }
    for (x, y) in [(56.9f32, -124.6f32), (48.6, -110.2)] {
        drain(b, x, y, z + 0.03);
    }
    for (x, y, h) in [
        (55.6f32, -108.6f32, 0.9f32),
        (56.3, -110.9, 0.6),
        (49.0, -117.6, 0.8),
        (54.6, -115.9, 0.5),
    ] {
        let rr = 0.05 + 0.02 * b.rng.random();
        let cap = b.rng.random() < 0.4;
        boot(b, x, y, z, rr, h, "metal_rust_dark", cap);
    }
    put(c, "crates", 56.2, -107.3, z, 12.0, 1, &json!({}));
    put(c, "bucket_junk", 55.2, -107.4, z, 80.0, 2, &json!({}));
    put(c, "gas_bottle", 57.0, -108.7, z, 30.0, 1, &json!({}));
    put(c, "plank_pile", 54.4, -107.0, z, 3.0, 2, &json!({}));
    put(c, "cable_spool", 57.0, -110.2, z, 40.0, 1, &json!({}));
    put(
        c,
        "tarp",
        56.1,
        -113.3,
        z,
        8.0,
        3,
        &json!({"w":1.3,"d":1.7,"h":0.55,"mat":"r1r_canvas"}),
    );
    put(
        c,
        "elec_box",
        56.9,
        -118.2,
        z,
        90.0,
        2,
        &json!({"w":0.8,"h":1.3}),
    );
    put(
        c,
        "vent_mushroom",
        55.7,
        -110.3,
        z,
        0.0,
        1,
        &json!({"r":0.32}),
    );
    put(c, "hatch", 48.95, -112.1, z, 0.0, 2, &json!({}));
    put(c, "sat_dish", 57.0, -126.9, z, 200.0, 1, &json!({"r":0.6}));
    put(c, "tv_aerial", 48.45, -106.75, z, 20.0, 1, &json!({}));
    let pts = w_points(&[
        [50.53, -113.3, z + 0.25],
        [50.53, -114.9, z + 0.25],
        [49.85, -115.6, z + 0.25],
        [49.85, -117.7, z + 0.25],
    ]);
    K::pipe_run(
        c,
        &pts,
        0.085,
        2,
        61,
        None,
        Some(z),
        "kit_insul",
        true,
        false,
    );
    let pts = w_points(&[[57.25, -107.0, z + 0.5], [57.25, -124.6, z + 0.5]]);
    K::pipe_run(
        c,
        &pts,
        0.06,
        2,
        62,
        None,
        Some(z),
        "metal_galv",
        true,
        false,
    );
    let pts = w_points(&[
        [54.3, -125.0, z + 0.45],
        [54.3, -126.8, z + 0.45],
        [55.4, -126.8, z + 0.45],
        [55.4, -123.0, z + 0.45],
        [56.4, -122.2, z + 0.45],
        [56.4, -119.0, z + 0.45],
    ]);
    K::pipe_run(
        c,
        &pts,
        0.11,
        2,
        63,
        None,
        Some(z + 0.1),
        "kit_insul",
        true,
        true,
    );
    let pts = w_points(&[
        [48.7, -124.6, z + 0.02],
        [48.7, -109.0, z + 0.02],
        [50.0, -107.2, z + 0.02],
        [54.0, -107.0, z + 0.02],
    ]);
    K::cable_run(c, &pts, 0.015, 5, 64, false, 0.25);
    rubble(
        b,
        49.2,
        -114.6,
        z,
        24,
        0.5,
        0.9,
        &[
            "stucco_white_dirty",
            "concrete_dirty",
            "limestone",
            "stucco_cream",
        ],
        0.1,
    );
    rubble(
        b,
        56.6,
        -115.6,
        z,
        20,
        0.3,
        0.8,
        &[
            "stucco_white_dirty",
            "concrete_dirty",
            "limestone",
            "stucco_cream",
        ],
        0.1,
    );
    rubble(
        b,
        55.9,
        -108.2,
        z,
        30,
        0.7,
        0.5,
        &[
            "stucco_white_dirty",
            "concrete_dirty",
            "limestone",
            "stucco_cream",
        ],
        0.13,
    );
    let poly = r1::roof("P2").poly.clone();
    K::debris(
        c,
        &poly,
        z + 0.028,
        1.0,
        sseed("p2"),
        0.03,
        &[[50.2, -125.2, 54.0, -117.6], [48.0, -129.0, 57.6, -125.2]],
    );
    let poly = w2(48.4, 57.3, -127.9, -125.4);
    K::debris(c, &poly, z + 0.115, 0.8, sseed("p2d"), 0.0, &[]);
}

fn zone_r1(D: &mut Dress) {
    let Dress { c, b: bv } = D;
    let (b, f) = bld_pair(bv, "r1", "r1_felt");
    let z = ZR;
    for i in 0..24 {
        let w = 2.6 * (1.0 - 0.028 * i as f32) * (0.6 + 0.7 * b.rng.random());
        let d = 2.9 * (1.0 - 0.028 * i as f32) * (0.5 + 0.8 * b.rng.random());
        let y = -99.5 - 37.5 * ((i as f32 * 0.618) % 1.0);
        let nar = -121.0 < y && y < -105.0;
        let x = 25.2 + w * 0.3 + b.rng.random() * if nar { 1.6 } else { 4.6 };
        let rot = b.rng.normal(4.0);
        patch(
            f,
            x,
            y,
            w,
            d,
            z,
            MEMBRANE[i % 8],
            rot,
            0.006 + 0.0009 * i as f32,
            0.035,
        );
    }
    for i in 0..30 {
        let y = -98.9 - 39.5 * ((i as f32 * 0.618 + 0.11) % 1.0);
        let nar = -121.0 < y && y < -105.0;
        let x = 25.0 + b.rng.random() * if nar { 1.9 } else { 5.6 };
        let s = 0.7 + 1.1 * b.rng.random();
        let mt = ["stucco_cream", "stucco_white_dirty", "concrete_clean"][i % 3];
        let t = 0.030 + 0.0004 * i as f32;
        let clip = [24.95, if nar { 27.35 } else { 31.45 }, -138.4, -98.5];
        wash(f, x, y, z, s, mt, t, 1.2, Some(clip));
    }
    for (i, y) in arange(-137.8, -99.0, 3.1).iter().enumerate() {
        let y = *y;
        let x1 = if -121.0 < y && y < -105.0 { 27.3 } else { 31.4 };
        let p1y = y + b.rng.normal(0.06);
        let mt = if i % 4 == 1 {
            "r1r_seam"
        } else {
            "roof_membrane_grey"
        };
        seam(f, [24.95, y], [x1, p1y], z + 0.043, 0.06, mt, 0.006, 0.28);
    }
    for (x, a, c_) in [
        (26.35f32, -104.5f32, -99.2f32),
        (26.2, -137.5, -121.5),
        (29.1, -137.8, -123.6),
    ] {
        seam(
            f,
            [x, a],
            [x + 0.05, c_],
            z + 0.044,
            0.055,
            "roof_membrane_grey",
            0.006,
            0.28,
        );
    }
    for i in 0..12 {
        let x = 25.0 + 6.0 * b.rng.random();
        let y = if i % 3 != 0 {
            -122.5 - 15.0 * b.rng.random()
        } else {
            -99.0 - 7.0 * b.rng.random()
        };
        let s = 0.08 + 0.2 * b.rng.random().powi(2);
        splat(f, x, y, z + 0.042, s, "r1r_seam", 0.007);
    }
    for (k, (x, y)) in [HERO_SPLIT1, HERO_SPLIT2].iter().enumerate() {
        let (x, y) = (*x, *y);
        put(
            c,
            "condenser",
            x,
            y,
            z + 0.30,
            90.0 * k as f32,
            3 + k as i64,
            &json!({"w":1.62,"h":1.05}),
        );
        for q in [-0.6f32, 0.6] {
            b.ibeam(
                [x + q, y - 1.05, z + 0.2],
                [x + q, y + 1.05, z + 0.2],
                0.12,
                0.17,
                "metal_rust_dark",
                0.012,
                [0.0, 0.0, 1.0],
                None,
            );
        }
        for q in [-0.85f32, 0.85] {
            b.cbox(
                [x, y + q, z + 0.06],
                [1.75, 0.16, 0.12],
                "wood_plank",
                0.01,
                0.0,
                None,
                "",
            );
        }
        b.boxm(
            [x - 0.5, y - 0.98, z + 0.5],
            [x + 0.1, y - 0.84, z + 1.0],
            "metal_grey",
            0.012,
            None,
            None,
            "",
        );
        b.tube(
            &[
                [x + 0.35, y - 0.82, z + 0.55],
                [x + 0.35, y - 1.15, z + 0.5],
                [x + 0.35, y - 1.3, z + 0.08],
                [x - 0.6, y - 1.6, z + 0.08],
                [24.9, y - 1.9, z + 0.08],
            ],
            0.03,
            "kit_insul",
            8,
            Some(0.15),
            true,
            None,
        );
        b.tube(
            &[
                [x + 0.45, y - 0.82, z + 0.5],
                [x + 0.45, y - 1.1, z + 0.45],
                [x + 0.5, y - 1.4, z + 0.05],
                [x - 0.5, y - 1.72, z + 0.05],
                [24.95, y - 2.05, z + 0.05],
            ],
            0.016,
            "metal_rust",
            6,
            Some(0.15),
            true,
            None,
        );
    }
    put(
        c,
        "tarp",
        27.15,
        -99.75,
        z,
        4.0,
        5,
        &json!({"w":1.25,"d":1.1,"h":0.5,"mat":"r1r_canvas"}),
    );
    put(c, "gas_bottle", 31.3, -98.9, z, 0.0, 2, &json!({"n":2}));
    put(c, "pallet", 32.3, -100.6, z, 20.0, 1, &json!({}));
    b.ring(
        [26.9, -102.1, z + 0.04],
        0.30,
        0.23,
        0.05,
        "metal_rust_dark",
        24,
        None,
        None,
    );
    b.cyl(
        [26.9, -102.1, z + 0.04],
        [26.9, -102.1, z + 0.055],
        0.24,
        "metal_dark",
        20,
        None,
        true,
        None,
        true,
    );
    splat(f, 26.9, -102.1, z + 0.04, 0.6, "r1r_seam", 0.007);
    b.tube(
        &[
            [30.6, -98.75, z + 0.05],
            [30.6, -98.75, z + 0.55],
            [34.0, -98.75, z + 0.55],
            [34.0, -98.75, z + 0.05],
        ],
        0.05,
        "metal_white",
        12,
        Some(0.15),
        true,
        None,
    );
    let pts = w_points(&[[31.9, -104.9, z], [31.9, -101.4, z], [34.2, -101.4, z]]);
    K::railing(
        c,
        &pts,
        1.05,
        71,
        false,
        0.0,
        1.5,
        true,
        "metal_galv_dirty",
        0.024,
    );
    for (x, y) in [(25.75f32, -105.9f32), (26.35, -118.8), (27.1, -131.0)] {
        drain(b, x, y, z + 0.04);
        b.tube(
            &[[24.1, y + 0.2, z + 0.06], [x - 0.35, y + 0.05, z + 0.05]],
            0.025,
            "metal_rust_dark",
            6,
            None,
            true,
            None,
        );
    }
    curb_hood_into(c, 27.55, -134.9, z, 1.25, 1.45, 0.0, "metal_galv_dirty");
    put(
        c,
        "vent_goose",
        26.1,
        -121.75,
        z,
        250.0,
        2,
        &json!({"r":0.115,"h":0.95,"mat":"metal_white"}),
    );
    put(
        c,
        "vent_goose",
        27.35,
        -105.1,
        z,
        120.0,
        2,
        &json!({"r":0.115,"h":0.95,"mat":"metal_white"}),
    );
    let m = Mat4::t(26.85, -110.2, z + 0.04)
        .mul(Mat4::r(34.0, 2))
        .mul(Mat4::r(14.0, 1));
    b.boxm(
        [-0.3, -0.22, 0.0],
        [0.3, 0.22, 0.5],
        "metal_dark",
        0.015,
        Some(m),
        None,
        "",
    );
    b.boxm(
        [-0.26, -0.235, 0.05],
        [0.26, -0.215, 0.45],
        "metal_rust",
        0.004,
        Some(m),
        None,
        "",
    );
    for (x, y, h, cp) in [
        (30.4f32, -125.9f32, 0.8f32, 1),
        (25.55, -127.9, 0.55, 0),
        (29.6, -131.8, 0.9, 1),
        (26.4, -115.6, 0.6, 0),
        (30.7, -103.1, 0.7, 1),
        (28.3, -125.2, 0.4, 0),
        (33.6, -135.2, 0.9, 1),
    ] {
        let rr = 0.045 + 0.03 * b.rng.random();
        boot(b, x, y, z + 0.03, rr, h, "metal_rust_dark", cp != 0);
    }
    put(c, "hatch", 30.55, -134.9, z, 90.0, 3, &json!({}));
    put(
        c,
        "vent_mushroom",
        29.0,
        -137.1,
        z,
        0.0,
        2,
        &json!({"r":0.38,"h":0.75}),
    );
    put(
        c,
        "turbine",
        30.6,
        -129.1,
        z,
        0.0,
        2,
        &json!({"r":0.26,"h":0.75}),
    );
    let p0 = w_points(&[[31.35, -128.1, z]])[0];
    let p1 = w_points(&[[31.62, -128.1, ZA + 0.65]])[0];
    K::ladder(c, p0, p1, false, [-1.0, 0.0, 0.0], 72, "metal_galv", 0.9);
    let p0 = w_points(&[[30.95, -121.9, z]])[0];
    let p1 = w_points(&[[31.2, -121.9, ZB + 0.35]])[0];
    K::ladder(c, p0, p1, false, [-1.0, 0.0, 0.0], 73, "metal_rust", 0.9);
    stepladder(b, 25.35, -125.2, z + 0.04, 94.0, 1.9, true);
    put(c, "plank_pile", 25.6, -130.1, z, 88.0, 3, &json!({"l":3.0}));
    put(c, "bucket_junk", 30.6, -124.3, z, 10.0, 1, &json!({}));
    put(c, "crates", 30.9, -131.6, z, 8.0, 2, &json!({}));
    put(c, "cable_spool", 30.2, -127.3, z, 20.0, 2, &json!({}));
    put(c, "gas_bottle", 31.1, -126.2, z, 90.0, 1, &json!({}));
    put(c, "pallet", 25.75, -133.2, z + 0.03, 84.0, 1, &json!({}));
    chair(b, 26.75, -103.75, z + 0.04, 150.0, false);
    chair(b, 27.7, -103.1, z + 0.04, 205.0, false);
    chair(b, 29.6, -126.9, z + 0.04, 60.0, true);
    stepladder(b, 26.0, -107.9, z + 0.04, 20.0, 1.8, true);
    let pts = w_points(&[
        [25.3, -101.7, z + 0.05],
        [25.45, -110.8, z + 0.05],
        [25.5, -117.0, z + 0.05],
    ]);
    K::cable_run(c, &pts, 0.014, 4, 74, false, 0.25);
    let pts = w_points(&[
        [31.2, -124.2, z + 0.05],
        [30.8, -133.0, z + 0.05],
        [35.2, -137.6, z + 0.05],
        [44.0, -137.9, z + 0.05],
    ]);
    K::cable_run(c, &pts, 0.016, 6, 75, false, 0.25);
    let pts = w_points(&[
        [26.3, -121.0, z + 0.05],
        [29.0, -124.6, z + 0.05],
        [31.8, -125.0, z + 0.05],
    ]);
    K::cable_run(c, &pts, 0.018, 3, 76, false, 0.25);
    let pts = w_points(&[[25.3, -138.9, z + 0.2], [47.0, -138.9, z + 0.2]]);
    K::pipe_run(
        c,
        &pts,
        0.075,
        3,
        77,
        None,
        Some(z),
        "metal_galv_dirty",
        true,
        false,
    );
    let pts = w_points(&[[31.2, -102.2, z + 0.2], [31.2, -105.2, z + 0.2]]);
    K::pipe_run(
        c,
        &pts,
        0.05,
        2,
        78,
        None,
        Some(z),
        "metal_rust",
        true,
        false,
    );
    let b_mats = [
        "stucco_white_dirty",
        "concrete_dirty",
        "limestone",
        "stucco_cream",
    ];
    rubble(b, 27.0, -122.0, z + 0.03, 26, 0.7, 0.8, &b_mats, 0.09);
    rubble(b, 31.0, -124.8, z + 0.02, 34, 0.25, 1.6, &b_mats, 0.10);
    let tan_mats = ["brick_tan", "concrete_dirty", "limestone"];
    rubble(b, 25.0, -110.0, z + 0.02, 26, 0.12, 4.0, &tan_mats, 0.07);
    rubble(b, 25.0, -128.0, z + 0.02, 30, 0.12, 4.5, &tan_mats, 0.07);
    rubble(b, 33.5, -97.6, z, 14, 0.4, 0.2, &b_mats, 0.08);
    let poly = w2(24.1, 27.3, -138.6, -98.4);
    K::debris(c, &poly, z + 0.045, 0.5, sseed("r1w"), 0.03, &[]);
    let poly = w2(27.3, 31.8, -138.6, -121.0);
    K::debris(c, &poly, z + 0.045, 0.6, sseed("r1s"), 0.03, &[]);
    let poly = w2(27.3, 47.3, -105.2, -98.5);
    K::debris(c, &poly, z + 0.03, 0.9, sseed("r1n"), 0.04, &[]);
}

fn zone_east(D: &mut Dress) {
    let Dress { c, b: bv } = D;
    let b = bld(bv, "east");
    let z = ZR;
    for i in 0..16 {
        let x = 47.0 + 24.0 * b.rng.random();
        let y = -138.0 + 7.5 * b.rng.random();
        let w = 1.0 + 2.5 * b.rng.random();
        let d = 1.0 + 2.0 * b.rng.random();
        let mt = MEMBRANE[b.rng.integers(0, 8)];
        let rot = b.rng.normal(4.0);
        patch(b, x, y, w, d, z, mt, rot, 0.007 + 0.002 * i as f32, 0.035);
    }
    for i in 0..12 {
        let x = 59.8 + 11.0 * b.rng.random();
        let y = -129.0 + 11.0 * b.rng.random();
        let w = 1.0 + 2.5 * b.rng.random();
        let d = 1.0 + 2.0 * b.rng.random();
        let mt = MEMBRANE[b.rng.integers(0, 8)];
        let rot = b.rng.normal(4.0);
        patch(b, x, y, w, d, z, mt, rot, 0.007 + 0.002 * i as f32, 0.035);
    }
    for (i, y) in arange(-138.0, -118.0, 3.1).iter().enumerate() {
        let y = *y;
        let x0 = if y > -129.0 { 59.0 } else { 43.5 };
        let mt = if i % 3 == 0 {
            "r1r_seam"
        } else {
            "roof_membrane_grey"
        };
        seam(
            b,
            [x0, y],
            [71.3, y + 0.05],
            z + 0.042,
            0.07,
            mt,
            0.006,
            0.28,
        );
    }
    for (x, y) in [(52.0f32, -134.4f32), (63.0, -121.5), (36.6, -136.0)] {
        drain(b, x, y, z + 0.04);
    }
    put(
        c,
        "chiller_bank",
        64.2,
        -125.6,
        z,
        0.0,
        5,
        &json!({"w":4.4,"d":4.4,"h":1.5,"n":[2,2],"guard":false}),
    );
    put(c, "rtu", 50.2, -135.9, z, 92.0, 2, &json!({}));
    put(c, "rtu", 68.6, -134.6, z, 4.0, 3, &json!({"w":2.0,"d":4.0}));
    put(
        c,
        "bulkhead",
        69.4,
        -121.6,
        z,
        180.0,
        2,
        &json!({"w":3.0,"d":4.0,"h":2.7,"mat_wall":"brick_brown"}),
    );
    put(c, "stack", 59.9, -131.9, z, 12.0, 1, &json!({}));
    put(c, "exhaust_hood", 63.2, -133.8, z, 180.0, 2, &json!({}));
    put(c, "skylight_ridge", 55.6, -136.6, z, 90.0, 1, &json!({}));
    put(
        c,
        "vent_mushroom",
        45.1,
        -135.2,
        z,
        0.0,
        1,
        &json!({"r":0.4}),
    );
    put(c, "vent_goose", 46.5, -132.3, z, 45.0, 1, &json!({}));
    put(c, "turbine", 60.4, -119.2, z, 0.0, 1, &json!({}));
    put(
        c,
        "tarp",
        66.3,
        -130.2,
        z,
        20.0,
        2,
        &json!({"w":2.2,"d":2.6,"mat":"r1r_canvas"}),
    );
    put(c, "crates", 46.2, -130.6, z, 20.0, 3, &json!({}));
    put(c, "plank_pile", 45.0, -127.3, z, 88.0, 1, &json!({}));
    put(c, "pallet", 61.3, -136.2, z, 33.0, 1, &json!({}));
    put(c, "bucket_junk", 57.6, -133.4, z, 0.0, 2, &json!({}));
    put(c, "whips", 70.8, -138.6, z, 0.0, 1, &json!({}));
    let pts = w_points(&[
        [51.9, -136.0, z + 0.75],
        [57.8, -136.0, z + 0.75],
        [57.8, -130.2, z + 0.75],
        [62.0, -130.2, z + 0.75],
        [62.0, -127.8, z + 0.75],
    ]);
    K::duct_run(c, &pts, 0.8, 0.55, 81, Some(z), "metal_galv");
    let pts = w_points(&[[47.9, -132.4, z], [47.9, -138.3, z], [54.4, -138.3, z]]);
    K::railing(
        c,
        &pts,
        1.05,
        82,
        false,
        0.0,
        1.5,
        true,
        "metal_galv_dirty",
        0.024,
    );
    let pts = w_points(&[[59.0, -129.2, z], [59.0, -117.6, z], [71.2, -117.6, z]]);
    K::railing(
        c,
        &pts,
        1.05,
        83,
        false,
        0.0,
        1.5,
        true,
        "metal_galv",
        0.024,
    );
    let pts = w_points(&[
        [60.2, -129.5, z + 0.22],
        [60.2, -120.0, z + 0.22],
        [66.4, -120.0, z + 0.22],
    ]);
    K::pipe_run(c, &pts, 0.09, 3, 84, None, Some(z), "kit_insul", true, true);
    let pts = w_points(&[[40.2, -134.6, z + 0.18], [40.2, -138.0, z + 0.18]]);
    K::pipe_run(
        c,
        &pts,
        0.07,
        3,
        85,
        None,
        Some(z),
        "metal_galv",
        true,
        false,
    );
    let pts = w_points(&[
        [44.0, -136.3, z + 0.2],
        [48.5, -136.3, z + 0.2],
        [48.5, -133.3, z + 0.2],
        [56.0, -133.3, z + 0.2],
    ]);
    K::pipe_run(
        c,
        &pts,
        0.06,
        4,
        86,
        None,
        Some(z),
        "metal_rust_dark",
        true,
        false,
    );
    let origin = X.point([60.6, -129.0, z]);
    let mut opt = K::SteelGridOpt::default();
    opt.beam = 0.2;
    opt.joists = 3;
    opt.plates = 0.2;
    K::steel_grid(c, origin, 2, 1, 2.6, 2.4, 2.6, 87, &opt);
    rubble(
        b,
        47.1,
        -126.0,
        z,
        30,
        0.2,
        2.0,
        &[
            "stucco_white_dirty",
            "concrete_dirty",
            "limestone",
            "stucco_cream",
        ],
        0.1,
    );
    rubble(
        b,
        46.8,
        -114.0,
        z,
        40,
        0.25,
        4.0,
        &["stucco_white_dirty", "concrete_dirty", "brick_brown"],
        0.11,
    );
    let poly = w2(43.2, 71.4, -138.4, -131.0);
    K::debris(c, &poly, z + 0.03, 0.9, sseed("e1"), 0.05, &[]);
    let poly = w2(59.2, 71.4, -130.8, -117.4);
    K::debris(c, &poly, z + 0.03, 0.9, sseed("e2"), 0.05, &[]);
    let poly = w2(32.2, 43.0, -139.2, -134.0);
    K::debris(c, &poly, z + 0.01, 1.1, sseed("e3"), 0.04, &[]);
    put(
        c,
        "tank_wood",
        HERO_TANK_S.0,
        HERO_TANK_S.1,
        z,
        0.0,
        31,
        &json!({"r":2.15,"h":4.4,"leg":3.1,"rise":0.74,"ladder_side":60,"hoops":9,"body_mat":"r1r_cedar","roof_mat":"r1r_cedar_roof"}),
    );
}

fn zone_annex(D: &mut Dress) {
    let Dress { c, b: bv } = D;
    let b = bld(bv, "annex");
    let mut z = ZA;
    for (k, (x, w)) in [(39.2f32, 1.62f32), (41.32, 1.62)].iter().enumerate() {
        let (x, w) = (*x, *w);
        let (y0, y1) = (-127.85f32, -124.65f32);
        let zb = z + 0.22;
        let zt = z + 1.22 - k as f32 * 0.06;
        for y in [y0 + 0.4, y1 - 0.4] {
            b.ibeam(
                [x - w / 2.0 - 0.12, y, z + 0.11],
                [x + w / 2.0 + 0.12, y, z + 0.11],
                0.13,
                0.2,
                "metal_rust_dark",
                0.012,
                [0.0, 0.0, 1.0],
                None,
            );
        }
        b.boxm(
            [x - w / 2.0, y0, zb],
            [x + w / 2.0, y1, zt - 0.05],
            "metal_galv_dirty",
            0.02,
            None,
            None,
            "",
        );
        let n = 3;
        for i in 0..n {
            let a = y0 + (y1 - y0) * i as f32 / n as f32;
            let c_ = y0 + (y1 - y0) * (i + 1) as f32 / n as f32;
            b.boxm(
                [x - w / 2.0 - 0.03, a + 0.004, zt - 0.05],
                [x + w / 2.0 + 0.03, c_ - 0.004, zt],
                "metal_white",
                0.012,
                None,
                None,
                "",
            );
            b.boxm(
                [x - w / 2.0 - 0.012, a + 0.1, zb + 0.12],
                [x - w / 2.0 + 0.01, c_ - 0.1, zt - 0.14],
                "metal_white",
                0.006,
                None,
                None,
                "",
            );
            b.boxm(
                [x - 0.28, a + 0.35, zt],
                [x + 0.28, c_ - 0.35, zt + 0.02],
                "metal_galv",
                0.006,
                None,
                None,
                "",
            );
        }
        b.boxm(
            [x - w / 2.0 + 0.1, y0 - 0.02, zb + 0.1],
            [x + w / 2.0 - 0.1, y0 + 0.02, zt - 0.15],
            "interior_dark",
            0.0,
            None,
            None,
            "",
        );
        for i in 0..9 {
            b.boxm(
                [x - w / 2.0 + 0.1, y0 - 0.045, zb + 0.13 + i as f32 * 0.075],
                [x + w / 2.0 - 0.1, y0 - 0.01, zb + 0.165 + i as f32 * 0.075],
                "metal_louvre_dark",
                0.0,
                None,
                Some(0.5),
                "",
            );
        }
    }
    let pipe_pts = [
        [38.35, -124.5, z + 0.62],
        [37.75, -124.4, z + 0.62],
        [37.45, -125.3, z + 0.62],
        [37.35, -126.7, z + 0.62],
        [37.75, -127.35, z + 0.62],
        [38.4, -127.2, z + 0.62],
    ];
    b.tube(&pipe_pts, 0.27, "metal_galv", 20, Some(0.7), true, None);
    for (p, d) in arc_points(&pipe_pts, 0.42) {
        K::torus(
            b,
            [0.0, 0.0, 0.0],
            0.278,
            0.018,
            "metal_galv_dirty",
            20,
            5,
            Some(K::facing(p, d)),
        );
    }
    for y in [-125.4f32, -126.5] {
        b.beam(
            [37.1, y, z],
            [37.1, y, z + 0.4],
            0.05,
            0.05,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [37.75, y, z],
            [37.75, y, z + 0.4],
            0.05,
            0.05,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [37.05, y, z + 0.36],
            [37.8, y, z + 0.36],
            0.05,
            0.05,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let pts = w_points(&[[43.4, -128.2, z + 0.2], [43.4, -124.2, z + 0.2]]);
    K::pipe_run(
        c,
        &pts,
        0.06,
        3,
        91,
        None,
        Some(z),
        "metal_galv",
        true,
        false,
    );
    put(c, "vent_goose", 44.9, -127.6, z, 30.0, 1, &json!({}));
    put(
        c,
        "vent_mushroom",
        44.8,
        -125.3,
        z,
        0.0,
        1,
        &json!({"r":0.3,"h":0.6}),
    );
    put(
        c,
        "skylight_pyramid",
        34.9,
        -125.7,
        z,
        3.0,
        1,
        &json!({"w":1.4}),
    );
    put(c, "bucket_junk", 33.1, -124.6, z, 0.0, 1, &json!({}));
    put(c, "plank_pile", 34.1, -128.1, z, 2.0, 2, &json!({"l":2.6}));
    for (x, y, w, d, mt) in [
        (34.2f32, -126.6f32, 2.2f32, 2.6f32, "roof_membrane_grey"),
        (36.4, -124.9, 1.3, 1.6, "roof_silver"),
        (44.6, -126.4, 1.8, 2.2, "roof_membrane_grey"),
        (33.0, -128.0, 0.9, 1.0, "roof_silver"),
    ] {
        let rot = b.rng.normal(4.0);
        patch(b, x, y, w, d, z, mt, rot, 0.008 + 0.002 * (x % 3.0), 0.035);
    }
    for y in [-124.7f32, -126.0, -127.4] {
        seam(
            b,
            [32.4, y],
            [45.8, y + 0.05],
            z + 0.016,
            0.08,
            "r1r_seam",
            0.006,
            0.28,
        );
    }
    for (x, y) in [(32.7f32, -126.9f32), (45.6, -124.3)] {
        drain(b, x, y, z + 0.004);
    }
    boot(b, 35.9, -127.6, z, 0.06, 0.8, "metal_rust_dark", true);
    boot(b, 33.3, -126.2, z, 0.045, 0.5, "metal_rust_dark", false);
    // annex B: short brick flue with terracotta pots
    z = ZC;
    let (cx, cy) = (40.0f32, -131.6f32);
    b.boxm(
        [cx - 0.42, cy - 0.42, z],
        [cx + 0.42, cy + 0.42, z + 1.15],
        "stucco_cream",
        0.015,
        None,
        None,
        "",
    );
    b.boxm(
        [cx - 0.5, cy - 0.5, z + 1.15],
        [cx + 0.5, cy + 0.5, z + 1.27],
        "limestone",
        0.02,
        None,
        None,
        "",
    );
    b.boxm(
        [cx - 0.55, cy - 0.55, z],
        [cx + 0.55, cy + 0.55, z + 0.06],
        "roof_tar",
        0.0,
        None,
        None,
        "",
    );
    for (x, y, h) in [
        (-0.2f32, -0.18f32, 0.48f32),
        (0.2, -0.16, 0.36),
        (0.0, 0.2, 0.55),
    ] {
        b.cyl(
            [cx + x, cy + y, z + 1.25],
            [cx + x, cy + y, z + 1.27 + h],
            0.15,
            "terracotta",
            14,
            Some(0.12),
            true,
            None,
            true,
        );
        b.ring(
            [cx + x, cy + y, z + 1.24 + h],
            0.15,
            0.095,
            0.07,
            "terracotta",
            14,
            None,
            None,
        );
        b.cyl(
            [cx + x, cy + y, z + 1.25 + h],
            [cx + x, cy + y, z + 1.28 + h],
            0.096,
            "interior_dark",
            12,
            None,
            true,
            None,
            true,
        );
    }
    patch0(b, 41.3, -130.6, 1.4, 1.9, z, "roof_membrane_grey", 3.0);
    put(
        c,
        "condenser",
        41.9,
        -132.4,
        z,
        0.0,
        5,
        &json!({"w":0.9,"h":0.85}),
    );
    boot(b, 41.9, -130.0, z, 0.05, 0.6, "metal_rust_dark", true);
    let pts = w_points(&[
        [41.9, -131.9, z + 0.02],
        [41.6, -129.6, z + 0.02],
        [38.9, -129.5, z + 0.02],
    ]);
    K::cable_run(c, &pts, 0.014, 3, 92, false, 0.25);
    z = ZB;
    put(c, "split_unit", 33.4, -122.4, z, 0.0, 1, &json!({}));
    put(c, "split_unit", 34.7, -122.4, z, 0.0, 2, &json!({}));
    put(c, "gas_bottle", 36.7, -122.6, z, 0.0, 2, &json!({"n":2}));
    put(c, "crates", 46.6, -120.2, z, 90.0, 1, &json!({}));
    put(c, "plank_pile", 32.2, -117.3, z, 89.0, 1, &json!({"l":2.8}));
    put(c, "vent_pipe", 46.4, -115.0, z, 0.0, 1, &json!({}));
    let pts = w_points(&[[32.15, -121.6, z + 0.16], [32.15, -108.0, z + 0.16]]);
    K::pipe_run(
        c,
        &pts,
        0.05,
        2,
        93,
        None,
        Some(z),
        "metal_galv_dirty",
        true,
        false,
    );
    rubble(
        b,
        32.2,
        -113.0,
        z,
        46,
        0.1,
        3.2,
        &[
            "stucco_white_dirty",
            "concrete_dirty",
            "limestone",
            "stucco_cream",
        ],
        0.08,
    );
    rubble(
        b,
        36.0,
        -122.9,
        z,
        30,
        1.8,
        0.12,
        &[
            "stucco_white_dirty",
            "concrete_dirty",
            "limestone",
            "stucco_cream",
        ],
        0.07,
    );
    rubble(
        b,
        46.3,
        -113.0,
        z,
        40,
        0.4,
        4.0,
        &[
            "stucco_white_dirty",
            "concrete_dirty",
            "limestone",
            "stucco_cream",
        ],
        0.1,
    );
    for (x, y, w, d, mt) in [
        (35.4f32, -122.2f32, 2.6f32, 1.2f32, "roof_tar"),
        (46.2, -110.5, 1.6, 2.4, "roof_tar"),
        (46.2, -118.0, 1.4, 2.0, "roof_silver"),
    ] {
        patch0(b, x, y, w, d, z, mt, 0.0);
    }
    for (nname, dn) in [("ANNEX_A", 1.1f32), ("ANNEX_B", 1.2), ("P1_base", 0.9)] {
        let rf = r1::roof(nname);
        let poly = rf.poly.clone();
        let qz = rf.z;
        let avoid: Vec<[f32; 4]> = match nname {
            "P1_base" => vec![[33.3, -121.2, 44.8, -107.4], [37.2, -123.1, 45.9, -121.0]],
            "ANNEX_A" => vec![[37.1, -128.0, 42.3, -124.4]],
            _ => Vec::new(),
        };
        K::debris(c, &poly, qz + 0.012, dn, sseed(nname), 0.05, &avoid);
    }
    let rf = r1::roof("BOX_tray");
    let poly = rf.poly.clone();
    let qz = rf.z;
    K::debris(
        c,
        &poly,
        qz + 0.004,
        1.2,
        sseed("tray"),
        0.04,
        &[[29.5, -114.5, 32.2, -107.7]],
    );
    let box_mats = [
        "stucco_white_dirty",
        "concrete_dirty",
        "plastic_white",
        "metal_rust",
    ];
    rubble(b, 29.1, -110.5, ZT, 60, 0.16, 2.2, &box_mats, 0.10);
    rubble(b, 30.0, -117.2, ZT, 46, 0.6, 0.35, &box_mats, 0.10);
    put(c, "bucket_junk", 31.5, -115.7, ZT, 0.0, 1, &json!({}));
    let pts = w_points(&[[30.2, -114.6, ZT + 0.02], [29.6, -117.4, ZT + 0.02]]);
    K::cable_run(c, &pts, 0.016, 4, 94, false, 0.25);
}

fn zone_terraces(D: &mut Dress) {
    let Dress { c, b: bv } = D;
    let b = bld(bv, "terraces");
    for (x, y, rr, h, mt) in [
        (21.2f32, -96.0f32, 0.2f32, 0.6f32, "terracotta"),
        (21.25, -95.4, 0.15, 0.4, "terracotta"),
        (22.95, -92.7, 0.22, 0.75, "concrete_dirty"),
        (22.9, -93.4, 0.16, 0.4, "terracotta"),
        (18.75, -90.6, 0.18, 0.55, "terracotta"),
        (18.8, -91.2, 0.14, 0.35, "metal_rust"),
    ] {
        let pz = if x > 20.6 { Z1 } else { Z2 };
        pot(b, x, y, pz, rr, h, 60, mt);
    }
    for y in [-101.2f32, -103.3, -112.9, -121.0, -122.3] {
        let rr = 0.13 + 0.05 * b.rng.random();
        let h = 0.3 + 0.3 * b.rng.random();
        let mt = ["terracotta", "plastic_white", "concrete_dirty"][b.rng.integers(0, 3)];
        pot(b, 21.86, y, Z1, rr, h, 50, mt);
    }
    for (x, y, pz, a) in [
        (21.85f32, -108.6f32, Z1, 90.0f32),
        (21.85, -115.4, Z1, 90.0),
        (21.2, -94.2, Z1, 90.0),
        (18.75, -93.4, Z2, 90.0),
    ] {
        planter(b, x, y, pz, 1.15, a, 110);
    }
    chair(b, 22.2, -94.4, Z1, 250.0, false);
    chair(b, 22.1, -95.6, Z1, 300.0, false);
    chair(b, 19.5, -92.0, Z2, 200.0, false);
    chair(b, 19.6, -94.7, Z2, 20.0, true);
    chair(b, 22.1, -102.4, Z1, 270.0, false);
    chair(b, 22.1, -120.2, Z1, 260.0, false);
    put(c, "crates", 22.55, -97.3, Z1, 12.0, 2, &json!({}));
    put(c, "split_unit", 22.9, -95.9, Z1, 270.0, 1, &json!({}));
    put(c, "split_unit", 20.05, -90.9, Z2, 270.0, 2, &json!({}));
    put(c, "bucket_junk", 19.9, -95.3, Z2, 0.0, 2, &json!({}));
    stepladder(b, 22.35, -110.2, Z1, 88.0, 1.8, false);
    stepladder(b, 19.0, -95.3, Z2, 60.0, 1.7, false);
    for y in [-105.5f32, -118.4, -127.0] {
        let seed = 1 + ((-y) as i32).rem_euclid(2);
        put(
            c,
            "split_unit",
            22.95,
            y,
            Z1 + 0.14,
            270.0,
            seed as i64,
            &json!({}),
        );
    }
    for y in [-100.2f32, -106.2] {
        b.cyl(
            [21.8, y, Z1],
            [21.8, y, Z1 + 1.62],
            0.02,
            "metal_galv",
            8,
            None,
            true,
            None,
            true,
        );
        b.cbox(
            [21.8, y, Z1 + 0.06],
            [0.3, 0.3, 0.12],
            "concrete_dirty",
            0.015,
            0.0,
            None,
            "",
        );
        b.beam(
            [21.8, y - 0.22, Z1 + 1.5],
            [21.8, y + 0.22, Z1 + 1.5],
            0.025,
            0.025,
            "metal_galv",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    b.tube(
        &[
            [21.8, -100.2, Z1 + 1.5],
            [21.8, -103.0, Z1 + 1.35],
            [21.8, -106.2, Z1 + 1.5],
        ],
        0.006,
        "plastic_white",
        5,
        None,
        true,
        None,
    );
    for (y, w_, mt) in [
        (-101.6f32, 0.5f32, "kit_paper"),
        (-102.4, 0.7, "r1r_web"),
        (-104.3, 0.62, "kit_paper"),
    ] {
        let d1 = move |u: f32, v: f32| -> V3 { [0.05 * (u * 9.0 + y).sin() * (1.0 - v), 0.0, 0.0] };
        b.grid(
            [21.8, y, Z1 + 0.72],
            [0.0, -w_, 0.0],
            [0.0, 0.0, 0.66],
            8,
            8,
            mt,
            Some(&d1),
            false,
            true,
            None,
        );
        let d2 = move |u: f32, v: f32| -> V3 {
            [0.05 * ((1.0 - u) * 9.0 + y).sin() * (1.0 - v), 0.0, 0.0]
        };
        b.grid(
            [21.812, y - w_, Z1 + 0.80],
            [0.0, w_, 0.0],
            [0.0, 0.0, 0.58],
            8,
            8,
            mt,
            Some(&d2),
            false,
            true,
            None,
        );
    }
    for (x, n) in [
        ("R1_T1_wing", 1.6f32),
        ("R1_T2_wing", 1.8),
        ("R1_T1", 1.4),
        ("R1_T2", 1.2),
    ] {
        let rf = r1::roof(x);
        let poly = rf.poly.clone();
        let qz = rf.z;
        K::debris(c, &poly, qz, n, sseed(x), 0.03, &[]);
    }
}

// ---------------------------------------------------------------- build

/// Contrato de `assets::build`: gera todo o vestuário do telhado de R1 como `Vec<Part>`.
/// `params.pigeons` (bool, padrão true) controla o bando; `params.seed` (opcional) ou o `seed`
/// da chamada é o seed do bando (o Python usa 7 por padrão).
pub fn build(params: &Value, seed: i64) -> Vec<Part> {
    let pigeons = K::pb(params, "pigeons", true);
    let flock_seed = params.get("seed").and_then(|v| v.as_i64()).unwrap_or(seed);
    let mut d = Dress::new(Collection::new("r1_roof"));
    zone_p1(&mut d);
    zone_p2(&mut d);
    zone_r1(&mut d);
    zone_east(&mut d);
    zone_annex(&mut d);
    zone_terraces(&mut d);
    if pigeons {
        flock(&mut d, flock_seed);
    }
    d.flush();
    d.c.to_parts()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material;
    use serde_json::json;
    use std::collections::BTreeSet;

    fn summary(ps: &[Part]) -> (usize, usize, usize, usize, usize, [f32; 3], [f32; 3]) {
        let verts: usize = ps.iter().map(|p| p.mesh.verts.len()).sum();
        let faces: usize = ps.iter().map(|p| p.mesh.faces.len()).sum();
        let tris: usize = ps.iter().map(|p| p.mesh.ntris()).sum();
        let mats: BTreeSet<String> = ps
            .iter()
            .flat_map(|p| p.mesh.slots.iter().cloned())
            .collect();
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in ps {
            let (a, b) = p.mesh.bounds();
            for i in 0..3 {
                lo[i] = lo[i].min(a[i]);
                hi[i] = hi[i].max(b[i]);
            }
        }
        (ps.len(), verts, faces, tris, mats.len(), lo, hi)
    }

    #[test]
    fn build_completo_deterministico_e_materiais() {
        let a = build(&json!({}), 7);
        let b = build(&json!({}), 7);
        assert!(!a.is_empty());
        let sa = summary(&a);
        let sb = summary(&b);
        println!("r1_roof stats: {:?}", sa);
        assert_eq!(sa, sb, "estatísticas devem ser idênticas");
        assert_eq!(a.len(), b.len());
        for (pa, pb) in a.iter().zip(b.iter()) {
            if !pa.name.starts_with("KR_") {
                assert_eq!(pa.name, pb.name);
            }
            assert_eq!(pa.mesh.verts, pb.mesh.verts, "{}", pa.name);
            assert_eq!(pa.mesh.ntris(), pb.mesh.ntris(), "{}", pa.name);
            assert_eq!(pa.mesh.slots, pb.mesh.slots, "{}", pa.name);
        }
        let names: Vec<&str> = a.iter().map(|p| p.name.as_str()).collect();
        for n in [
            "r1r_p1",
            "r1r_plant",
            "r1r_vents",
            "r1r_p2",
            "r1r_tower",
            "r1r_r1",
            "r1r_r1_felt",
            "r1r_east",
            "r1r_annex",
            "r1r_terraces",
            "r1r_hood",
        ] {
            assert!(names.contains(&n), "falta parte {n}");
        }
        assert!(names.iter().any(|n| n.starts_with("r1r_pigeons")));
        for p in &a {
            for s in &p.mesh.slots {
                assert!(
                    material::has(s),
                    "material {s} fora do registry ({})",
                    p.name
                );
            }
            let (l, h) = p.mesh.bounds();
            assert!(
                l.iter().chain(h.iter()).all(|v| v.is_finite()),
                "{}",
                p.name
            );
        }
        // Python direto (Blender offline): 314 objetos (instâncias de pombos/debris sem malha
        // direta), 563.949 tris; no port Rust as instâncias são expandidas (~1M tris/1750 partes).
        assert!(sa.0 > 1000 && sa.0 < 3000, "partes {}", sa.0);
        assert!(sa.3 > 500_000 && sa.3 < 1_500_000, "tris {}", sa.3);
        // Python direto tem 48 materiais; pombos expandidos acrescentam r1r_pigeon (+ extras)
        assert!(sa.4 >= 48 && sa.4 <= 60, "materiais {}", sa.4);
        let tris_of = |name: &str| -> usize {
            a.iter()
                .filter(|p| p.name == name)
                .map(|p| p.mesh.ntris())
                .sum()
        };
        // Contagens de referência do Python (Blender offline, seed 7):
        // p1 24814, plant 15478, vents 1148, p2 28325, r1 14984, r1_felt 19602,
        // east 8184, annex 15732, terraces 10724, tower 16546, hoods 1012 (2 unid.).
        // Builders sem ramos aleatórios de contagem batem exatamente:
        assert_eq!(tris_of("r1r_plant"), 15_478, "plant");
        assert_eq!(tris_of("r1r_terraces"), 10_724, "terraces");
        assert_eq!(tris_of("r1r_hood"), 1_012, "hoods");
        // Demais variam só pela distribuição do RNG (seams/washes/rubble/boards/louvres):
        assert!(
            (tris_of("r1r_p1") as i32 - 24_814).abs() <= 500,
            "p1 {}",
            tris_of("r1r_p1")
        );
        assert!(
            (tris_of("r1r_vents") as i32 - 1_148).abs() <= 350,
            "vents {}",
            tris_of("r1r_vents")
        );
        assert!(
            (tris_of("r1r_p2") as i32 - 28_325).abs() <= 1500,
            "p2 {}",
            tris_of("r1r_p2")
        );
        assert!(
            (tris_of("r1r_r1") as i32 - 14_984).abs() <= 500,
            "r1 {}",
            tris_of("r1r_r1")
        );
        assert!(
            (tris_of("r1r_r1_felt") as i32 - 19_602).abs() <= 500,
            "felt {}",
            tris_of("r1r_r1_felt")
        );
        assert!(
            (tris_of("r1r_east") as i32 - 8_184).abs() <= 500,
            "east {}",
            tris_of("r1r_east")
        );
        assert!(
            (tris_of("r1r_annex") as i32 - 15_732).abs() <= 500,
            "annex {}",
            tris_of("r1r_annex")
        );
        assert!(
            (tris_of("r1r_tower") as i32 - 16_546).abs() <= 80,
            "tower {}",
            tris_of("r1r_tower")
        );
        assert!(sa.5[0] > 5.0 && sa.5[0] < 25.0, "lo={:?}", sa.5);
        assert!(sa.5[1] > -185.0 && sa.5[1] < -165.0, "lo={:?}", sa.5);
        assert!(sa.5[2] > 70.0 && sa.5[2] < 80.0, "lo={:?}", sa.5);
        assert!(sa.6[0] > 65.0 && sa.6[0] < 80.0, "hi={:?}", sa.6);
        assert!(sa.6[1] > -95.0 && sa.6[1] < -80.0, "hi={:?}", sa.6);
        assert!(sa.6[2] > 110.0 && sa.6[2] < 125.0, "hi={:?}", sa.6);
    }

    #[test]
    fn pigeons_e_opcional_e_deterministico() {
        let a = build(&json!({"pigeons": false}), 7);
        let b = build(&json!({"pigeons": false}), 7);
        assert!(!a.iter().any(|p| p.name.starts_with("r1r_pigeons")));
        assert_eq!(summary(&a), summary(&b));
        let with = build(&json!({}), 7);
        let tw: usize = with.iter().map(|p| p.mesh.ntris()).sum();
        let ta: usize = a.iter().map(|p| p.mesh.ntris()).sum();
        assert!(tw > ta, "pombos devem adicionar triângulos: {tw} <= {ta}");
        let na = with.len();
        assert!(na > a.len(), "pombos instanciados: {} vs {}", na, a.len());
    }

    #[test]
    fn pigeon_poses_diferem_e_sao_validas() {
        let mut ms = std::collections::BTreeMap::new();
        for pose in ["stand", "peck", "puff"] {
            let m = pigeon(pose, 0usize);
            // Referência Python (Blender offline): 351 tris em qualquer pose
            assert_eq!(m.ntris(), 351, "{pose}: {} tris", m.ntris());
            assert!(m.slots.contains(&"r1r_pigeon".to_string()));
            let (lo, hi) = m.bounds();
            assert!(lo.iter().chain(hi.iter()).all(|v| v.is_finite()));
            ms.insert(pose, m.ntris());
        }
        assert!(ms.values().all(|&t| t > 300));
        // determinismo
        let a = pigeon("stand", 0usize);
        let b = pigeon("stand", 0usize);
        assert_eq!(a.verts, b.verts);
        assert_eq!(a.ntris(), b.ntris());
    }

    #[test]
    fn helper_arc_e_patches_geram_geometria() {
        let pts = arc_points(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0]], 0.42);
        assert!(pts.len() >= 4);
        assert!(pts
            .iter()
            .all(|(p, d)| p.iter().chain(d.iter()).all(|v| v.is_finite())));
        let mut b = Builder::new("teste_r1r");
        patch0(&mut b, 0.0, 0.0, 2.0, 1.5, 1.0, "roof_tar", 10.0);
        let mut c = Builder::new("teste_c");
        c.cbox(
            [30.0, -100.0, 95.0],
            [1.0, 1.0, 1.0],
            "metal_dark",
            0.0,
            0.0,
            None,
            "",
        );
        let mut coll = Collection::new("t");
        c.obj("c", &mut coll, Some(X));
        assert!(b.mesh("p").ntris() > 0);
        assert_eq!(coll.flatten().len(), 1);
    }
}
