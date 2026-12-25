//! Port fiel de `examples/village/assets/forest.py`: abetos carregados de neve (seis projetos
//! construídos galho a galho), milhares de cópias nas encostas; projetos leves ao longe; algumas
//! árvores nuas entre as casas.

#![allow(clippy::too_many_arguments)]

use std::sync::{Arc, OnceLock};

use crate::math::*;
use crate::mesh::{collection, instances, Builder, Collection, InstanceSet, Mesh, Part};

use super::util::{interp, linspace};
use super::valley::{self, CHURCH};

const PI: f32 = std::f32::consts::PI;

/// Câmera/lente do `examples/village/shot.json` (usados por `in_view`).
pub const CAM_LOC: [f32; 2] = [3.0, -68.0];
pub const CAM_LOOK: [f32; 2] = [-4.0, 120.0];
pub const LENS: f32 = 25.0;

fn frond(b: &mut Builder, m: Mat4, l: f32, r: &mut Rng, snow: f32, fine: bool) {
    let n = if fine { 9usize } else { 3 };
    let t = linspace(0.0, 1.0, n + 1);
    let mut dz = Vec::with_capacity(n + 1);
    let mut w = Vec::with_capacity(n + 1);
    for &ti in &t {
        dz.push(-(0.16 + 0.22 * ti) * ti * l);
        let s = ((ti * 1.05 + 0.10).clamp(0.0, 1.0) * PI).sin().max(0.0);
        w.push(l * 0.30 * s.powf(0.8) + 0.03);
    }
    let mut p: Vec<V3> = Vec::with_capacity(n + 1);
    for i in 0..=n {
        p.push([0.0, t[i] * l, dz[i]]);
    }
    let mut v0: Vec<V3> = Vec::new();
    let mut f0: Vec<Vec<u32>> = Vec::new();
    let k = r.random();
    for i in 0..n {
        for s in [-1.0f32, 1.0] {
            let a = p[i];
            let e = p[i + 1];
            let out = [
                s * w[i] * r.uniform(0.8, 1.3),
                l * if fine { 0.20 } else { 0.17 },
                -0.30 * w[i] - 0.04,
            ];
            let o = v0.len() as u32;
            v0.push(a);
            v0.push(e);
            v0.push(add(e, mul(out, if fine { 0.28 } else { 0.75 })));
            v0.push(add(a, mul(out, 1.12)));
            f0.push(vec![o, o + 1, o + 2, o + 3]);
            if fine {
                let o = v0.len() as u32;
                let h = [s * w[i] * 0.45, l * 0.05, -0.34 * w[i] - 0.10];
                v0.push(a);
                v0.push(e);
                v0.push(add(e, h));
                v0.push(add(a, mul(h, 1.1)));
                f0.push(vec![o, o + 1, o + 2, o + 3]);
            }
        }
    }
    let verts: Vec<V3> = v0.iter().map(|&q| m.point(q)).collect();
    b.add(verts, f0, "spruce", None, Some(k), false);
    if snow > 0.0 {
        let q = linspace(0.04, 0.95, if fine { 6 } else { 3 });
        let mut rv: Vec<V3> = Vec::new();
        for &u in &q {
            let ww = interp(u, &t, &w) * snow * r.uniform(0.7, 1.05);
            let zz = interp(u, &t, &dz);
            let hgt = l * 0.07 * snow * (1.15 - u) + 0.03;
            if fine {
                for (s, h) in [
                    (-1.0f32, 0.05f32),
                    (-0.55, 1.0),
                    (0.0, 1.35),
                    (0.55, 1.0),
                    (1.0, 0.05),
                ] {
                    rv.push([s * ww, u * l, zz + h * hgt - s.abs() * ww * 0.25]);
                }
            } else {
                rv.push([-ww, u * l, zz - 0.2 * ww]);
                rv.push([0.0, u * l, zz + hgt * 1.3]);
                rv.push([ww, u * l, zz - 0.2 * ww]);
            }
        }
        let c = if fine { 5usize } else { 3 };
        let nr = q.len();
        let mut faces: Vec<Vec<u32>> = Vec::new();
        for i in 0..nr.saturating_sub(1) {
            for j in 0..c - 1 {
                let kk = (i * c + j) as u32;
                faces.push(vec![kk, kk + 1, kk + c as u32 + 1, kk + c as u32]);
            }
        }
        let verts: Vec<V3> = rv.iter().map(|&x| m.point(x)).collect();
        b.add(verts, faces, "snow_roof", None, Some(k), true);
    }
}

fn build_spruce(i: usize, fine: bool) -> Arc<Mesh> {
    let fstr = if fine { "True" } else { "False" };
    let seed = format!("('spruce', {}, {})", i, fstr);
    let bseed = format!("('sp', {}, {})", i, fstr);
    let mut r = rng(&seed);
    let h = r.uniform(13.0, 23.0);
    let r0 = h * r.uniform(0.17, 0.23);
    let mut b = Builder::new(&bseed);
    b.cyl(
        [0.0, 0.0, -1.0],
        [0.0, 0.0, h * 0.96],
        0.016 * h,
        "bark",
        7,
        Some(0.02),
        true,
        None,
        true,
    );
    let mut z = h * 0.07;
    let load = r.uniform(0.75, 1.15);
    let dz_step = if fine { 0.40f32 } else { 1.0 };
    while z < h * 0.985 {
        let u = (z / h - 0.07) / 0.93;
        let l = r0 * (1.0 - u).powf(0.85) * r.uniform(0.9, 1.08) + 0.12;
        let n = if fine {
            ((5.0 + 6.0 * (1.0 - u)) as usize).max(4)
        } else {
            6
        };
        let a0 = r.uniform(0.0, 360.0);
        for k in 0..n {
            if r.random() < 0.07 {
                continue;
            }
            let zr = z + r.uniform(-0.2, 0.2);
            let yaw = a0 + k as f32 * 360.0 / n as f32 + r.normal(9.0);
            let tilt = (22.0 * u - 4.0) + r.normal(6.0);
            let m = Mat4::t(0.0, 0.0, zr)
                .mul(Mat4::r(yaw, 2))
                .mul(Mat4::r(tilt, 0));
            let fl = l * r.uniform(0.72, 1.15);
            let snow = if r.random() < 0.92 {
                load * r.uniform(0.5, 1.1)
            } else {
                0.0
            };
            frond(&mut b, m, fl, &mut r, snow, fine);
        }
        z += dz_step * (1.0 - 0.45 * u);
    }
    b.cyl(
        [0.0, 0.0, h * 0.94],
        [0.0, 0.0, h * 1.02],
        0.05,
        "snow_roof",
        5,
        Some(0.0),
        true,
        None,
        true,
    );
    Arc::new(b.mesh(&format!("spruce_{}_{}", i, fine)))
}

fn build_bare(i: usize) -> Arc<Mesh> {
    let (h, cr, cl) = [(6.5f32, 2.6f32, 1.7f32), (8.5, 3.4, 2.0), (10.0, 4.2, 2.3)][i];
    let (limbs, _leaves) = crate::assets::trees::skeleton(&format!("bare{}", i), h, cr, cl);
    let mut b = Builder::new(&format!("('bare', {})", i));
    for (p, r0, r1) in limbs {
        if p.len() < 2 {
            continue;
        }
        let denom = (p.len() - 1) as f32;
        for k in 0..p.len() - 1 {
            let f = k as f32 / denom;
            let q = r0 + (r1 - r0) * f;
            let r2 = r0 + (r1 - r0) * (k + 1) as f32 / denom;
            b.cyl(
                p[k],
                p[k + 1],
                q,
                "bark",
                if r0 > 0.04 { 6 } else { 3 },
                Some(r2),
                false,
                None,
                true,
            );
            let d = sub(p[k + 1], p[k]);
            if d[2].abs() < 0.85 * len(d) && r0 > 0.008 {
                b.beam(
                    add(p[k], [0.0, 0.0, q * 0.8]),
                    add(p[k + 1], [0.0, 0.0, q * 0.8]),
                    (q * 1.5).max(0.022),
                    (q * 1.2).max(0.03),
                    "snow_roof",
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
    }
    Arc::new(b.mesh(&format!("bare_{}", i)))
}

/// Meshes-fonte dos abetos próximos (6 projetos) cacheados.
pub fn near_sources() -> &'static Vec<Arc<Mesh>> {
    static S: OnceLock<Vec<Arc<Mesh>>> = OnceLock::new();
    S.get_or_init(|| (0..6).map(|i| build_spruce(i, true)).collect())
}

/// Meshes-fonte dos abetos distantes (5 projetos).
pub fn far_sources() -> &'static Vec<Arc<Mesh>> {
    static S: OnceLock<Vec<Arc<Mesh>>> = OnceLock::new();
    S.get_or_init(|| (0..5).map(|i| build_spruce(i, false)).collect())
}

/// Meshes-fonte das árvores nuas (3 projetos).
pub fn bare_sources() -> &'static Vec<Arc<Mesh>> {
    static S: OnceLock<Vec<Arc<Mesh>>> = OnceLock::new();
    S.get_or_init(|| (0..3).map(build_bare).collect())
}

/// `in_view(x, y, m=1.08)` com a câmera/lente do `shot.json`.
pub fn in_view(x: f32, y: f32) -> bool {
    in_view_m(x, y, 1.08)
}

pub fn in_view_m(x: f32, y: f32, m: f32) -> bool {
    let dx = CAM_LOOK[0] - CAM_LOC[0];
    let dy = CAM_LOOK[1] - CAM_LOC[1];
    let dl = (dx * dx + dy * dy).sqrt();
    let (dx, dy) = (dx / dl, dy / dl);
    let px = x - CAM_LOC[0];
    let py = y - CAM_LOC[1];
    let f = px * dx + py * dy;
    let s = px * dy - py * dx;
    f > 4.0 && s.abs() < f * 18.0 / LENS * m + 14.0
}

/// Estatísticas por lote de instâncias (para testes e relatório).
#[derive(Clone, Debug)]
pub struct BatchInfo {
    pub name: String,
    pub copies: usize,
    pub source_tris: Vec<usize>,
    pub source_verts: Vec<usize>,
}

pub fn batch_infos(c: &Collection) -> Vec<BatchInfo> {
    let mut out = Vec::new();
    for item in &c.items {
        if let crate::mesh::CollectionItem::Instances(s) = item {
            out.push(BatchInfo {
                name: s.name.clone(),
                copies: s.mats.len(),
                source_tris: s.sources.iter().map(|m| m.ntris()).collect(),
                source_verts: s.sources.iter().map(|m| m.verts.len()).collect(),
            });
        }
    }
    out
}

/// Monta a coleção `forest`: três lotes de instâncias compactos (`InstanceSet`), com as
/// bibliotecas de malhas compartilhadas por `Arc`.
pub fn build_collection() -> Collection {
    valley::ensure_paths();
    let mut c = collection("forest");
    let mut r = rng("forest");
    let mut near: Vec<Mat4> = Vec::new();
    let mut farr: Vec<Mat4> = Vec::new();
    let pl = valley::plots();
    let specs = [
        (4.6f32, -70.0f32, 420.0f32, 420.0f32),
        (6.5, 420.0, 1010.0, 620.0),
        (8.5, 1010.0, 1900.0, 1300.0),
        (8.5, 420.0, 1010.0, 1300.0),
    ];
    for &(step, y0, y1, w) in &specs {
        let xs = super::util::arange(-w, w, step);
        let ys = super::util::arange(y0, y1, step);
        let count = xs.len() * ys.len();
        let dxs: Vec<f32> = (0..count).map(|_| r.uniform(-0.48, 0.48)).collect();
        let dys: Vec<f32> = (0..count).map(|_| r.uniform(-0.48, 0.48)).collect();
        let mut gx = Vec::with_capacity(count);
        let mut gy = Vec::with_capacity(count);
        for &yy in &ys {
            for &xx in &xs {
                gx.push(xx);
                gy.push(yy);
            }
        }
        let xj: Vec<f32> = (0..count).map(|i| gx[i] + dxs[i] * step).collect();
        let yj: Vec<f32> = (0..count).map(|i| gy[i] + dys[i] * step).collect();
        let rands: Vec<f32> = (0..count).map(|_| r.random()).collect();
        let mut pts: Vec<(f32, f32)> = Vec::new();
        for i in 0..count {
            let x = xj[i];
            let y = yj[i];
            let visible = in_view(x, y) && (x.abs() > 620.0 || step != 8.5 || y0 > 1000.0);
            if visible && rands[i] < valley::wood(x, y) * 0.93 {
                pts.push((x, y));
            }
        }
        pts.retain(|&(x, y)| valley::lane_dist(x, y) > 3.0);
        pts.retain(|&(x, y)| {
            pl.iter()
                .all(|p| (x - p.x).powi(2) + (y - p.y).powi(2) > 10.5f32.powi(2))
        });
        for (a, b) in pts {
            let qz = valley::height(a, b, false);
            let yaw = r.uniform(0.0, 360.0);
            let sbase = r.uniform(0.55, 1.15);
            let mut s = sbase;
            if r.random() <= 0.12 {
                s *= 0.55;
            }
            let sx = s * r.uniform(0.9, 1.12);
            let sy = s * r.uniform(0.9, 1.12);
            let off = if b < 1000.0 && a.abs() < 620.0 {
                0.3
            } else {
                1.8
            };
            let m = Mat4::t(a, b, qz - off)
                .mul(Mat4::r(yaw, 2))
                .mul(Mat4::s(sx, sy, s));
            if (a * a + (b + 70.0) * (b + 70.0)).sqrt() < 330.0 {
                near.push(m);
            } else {
                farr.push(m);
            }
        }
    }
    let mut gard: Vec<Mat4> = Vec::new();
    let mut bares: Vec<Mat4> = Vec::new();
    while gard.len() < 46 || bares.len() < 60 {
        let a = r.uniform(-95.0, 110.0);
        let b = r.uniform(-30.0, 260.0);
        let d = pl
            .iter()
            .map(|p| ((p.x - a).powi(2) + (p.y - b).powi(2)).sqrt())
            .fold(f32::INFINITY, f32::min);
        if d < 10.2
            || d > 20.0
            || valley::lane_dist(a, b) < 2.2
            || ((a - CHURCH.0).powi(2) + (b - CHURCH.1).powi(2)).sqrt() < 21.0
            || (b < -8.0 && a.abs() < 16.0)
        {
            continue;
        }
        let m = Mat4::t(a, b, valley::h(a, b) - 0.15).mul(Mat4::r(r.uniform(0.0, 360.0), 2));
        let cond = r.random() < 0.4;
        if cond && gard.len() < 46 {
            let sc = r.uniform(0.32, 0.75);
            gard.push(m.mul(Mat4::s(sc, sc, sc)));
        } else if bares.len() < 60 {
            let sc = r.uniform(0.75, 1.1);
            bares.push(m.mul(Mat4::s(sc, sc, sc)));
        } else if gard.len() < 46 {
            let sc = r.uniform(0.32, 0.7);
            gard.push(m.mul(Mat4::s(sc, sc, sc)));
        }
    }
    let mut all_near = near;
    all_near.extend(gard);
    instances("spruce_near", near_sources(), &all_near, &mut c, None);
    instances("spruce_far", far_sources(), &farr, &mut c, None);
    instances("bare_trees", bare_sources(), &bares, &mut c, None);
    c
}

/// Versão `Vec<Part>` do módulo floresta: como `Part` possui a malha (sem `Arc`), as ~28 mil
/// instâncias de árvores não são clonadas (seriam ~100M triângulos / vários GB); devolve uma
/// cópia de cada malha-fonte posicionada na sua primeira instância. Para a cena completa com
/// instâncias reais use [`build_collection`] / [`super::build_collection`].
pub fn build() -> Vec<Part> {
    let c = build_collection();
    let mut out = Vec::new();
    for item in &c.items {
        if let crate::mesh::CollectionItem::Instances(set) = item {
            let ds: &InstanceSet = set;
            for (si, src) in ds.sources.iter().enumerate() {
                if let Some(pos) = ds.which.iter().position(|&w| w == si) {
                    let m = ds.mats[pos];
                    let mut mesh = src.as_ref().clone();
                    let flip = crate::mesh::det3(m) < 0.0;
                    for v in &mut mesh.verts {
                        *v = m.point(*v);
                    }
                    if flip {
                        for f in &mut mesh.faces {
                            f.v.reverse();
                            if f.uv.len() == f.v.len() {
                                f.uv.reverse();
                            }
                        }
                    }
                    out.push(Part {
                        name: format!("{}_{:04}", ds.name, pos),
                        mesh,
                        rnd: frac(Rng::from_str(&format!("{}_{:04}", ds.name, pos)).f32()),
                    });
                }
            }
        }
    }
    out
}

/// Ajuda aos testes: nomes e contagens dos lotes de floresta.
pub fn counts() -> Vec<(String, usize)> {
    let c = build_collection();
    batch_infos(&c)
        .into_iter()
        .map(|b| (b.name, b.copies))
        .collect()
}
