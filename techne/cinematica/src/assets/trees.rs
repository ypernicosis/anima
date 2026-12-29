//! Port fiel de `source/assets/trees.py`: árvores de rua (4 variantes, 5.2–8.8 m), folhas
//! instanciadas (cachos de 13–15 folhas dobradas), arbustos e sebes densas (`hedge_bed`).
//!
//! API pública: [`TREES`], [`leaf_cluster`], [`clusters`], [`variant`], [`plant`],
//! [`hedge`], [`hedge_bed`] e [`build`]. `_wind` (Geometry Nodes, rotação por noise 4-D no
//! tempo) não é geometria: o motor estático não tem modificadores de nodes, então fica como
//! nota de paridade (sem efeito na malha, como no bake do script).

use super::street::{linspace, PED_POTS};
use crate::math::*;
use crate::mesh::{collection, instances, place, Builder, Collection, Mesh, Part};
use serde_json::Value;
use std::f32::consts::PI;
use std::sync::{Arc, OnceLock};

/// `TREES`: (x, y, z do chão, variante 0..3, escala, yaw em graus).
pub const TREES: [(f32, f32, f32, usize, f32, f32); 23] = [
    (-13.8, -24.0, 0.15, 2, 0.95, 10.0),
    (-12.75, -18.8, 0.15, 1, 1.0, 140.0),
    (-15.9, -66.6, 0.15, 1, 1.0, 250.0),
    (-44.6, -29.0, 0.45, 0, 0.88, 40.0),
    (-35.6, 1.1, 0.15, 0, 0.92, 80.0),
    (8.6, 12.0, 0.50, 0, 0.95, 200.0),
    (-13.3, 110.0, 0.15, 1, 0.95, 30.0),
    (-13.2, 124.0, 0.15, 2, 0.9, 100.0),
    (-13.4, 137.5, 0.15, 2, 1.0, 310.0),
    (-13.3, 152.0, 0.15, 1, 1.05, 220.0),
    (-13.4, 168.0, 0.15, 3, 0.85, 10.0),
    (-13.2, 185.0, 0.15, 2, 1.0, 60.0),
    (-13.4, 200.0, 0.15, 1, 1.0, 120.0),
    (9.6, 108.0, 0.15, 1, 0.9, 20.0),
    (9.7, 143.0, 0.15, 2, 0.9, 170.0),
    (9.6, 158.0, 0.15, 1, 1.0, 260.0),
    (9.7, 174.0, 0.15, 2, 0.95, 90.0),
    (9.6, 192.0, 0.15, 2, 1.0, 330.0),
    (-46.5, 100.5, 0.15, 1, 0.9, 45.0),
    (-60.0, 100.6, 0.15, 0, 1.0, 15.0),
    (-32.0, 100.6, 0.15, 1, 0.85, 75.0),
    (-74.0, 100.6, 0.15, 1, 0.9, 5.0),
    (-27.5, -84.0, 0.15, 1, 0.9, 15.0),
];

// ================================================================= leaves
/// Um pé de árvore detalhado: `(x, y, z do chão, variante 0..=3, escala, yaw em graus)`.
pub type PlantSpot = (f32, f32, f32, usize, f32, f32);

/// Matriz de plantio de uma árvore (mesma convenção de [`plant`]: base 2 cm abaixo do chão).
pub fn tree_matrix(x: f32, y: f32, z: f32, scale: f32, yaw: f32) -> Mat4 {
    Mat4::t(x, y, z - 0.02)
        .mul(Mat4::r(yaw, 2))
        .mul(Mat4::s(scale, scale, scale))
}

/// `_leaf_cluster(seed, mat_name, n, leaf, spread)`: raminho com `n` folhas pontudas.
pub fn leaf_cluster(seed: &str, mat_name: &str, n: usize, leaf: f32, spread: f32) -> Mesh {
    let mut r = rng(seed);
    let mut b = Builder::new(seed);
    let tip = [r.normal(0.05), r.normal(0.05), spread * 1.15];
    if mat_name == "st_leaf" {
        b.beam(
            [0.0, 0.0, -0.06],
            tip,
            0.008,
            0.008,
            "st_bark",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let shape: [[f32; 3]; 7] = [
        [0.0, 0.0, 0.0],
        [0.36, 0.32, 0.07],
        [0.0, 0.5, 0.0],
        [-0.36, 0.32, 0.07],
        [0.30, 0.72, 0.05],
        [0.0, 1.12, -0.10],
        [-0.30, 0.72, 0.05],
    ];
    let faces_idx: [[u32; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 3],
        [1, 4, 2],
        [3, 2, 6],
        [2, 4, 5],
        [2, 5, 6],
    ];
    for _ in 0..n {
        let s = leaf * r.uniform(0.75, 1.3);
        let u_at = r.uniform(0.1, 1.0);
        let nx = r.normal(spread * 0.22);
        let ny = r.normal(spread * 0.22);
        let nz = r.normal(spread * 0.22);
        let at = [tip[0] * u_at + nx, tip[1] * u_at + ny, tip[2] * u_at + nz];
        let out = r.uniform(0.0, 360.0);
        let rx = -8.0 + r.normal(26.0);
        let ry = r.normal(28.0);
        let m = Mat4::t(at[0], at[1], at[2])
            .mul(Mat4::r(out, 2))
            .mul(Mat4::r(rx, 0))
            .mul(Mat4::r(ry, 1))
            .mul(Mat4::s(s, s, s));
        let v: Vec<V3> = shape.iter().map(|&p| m.point(p)).collect();
        let faces: Vec<Vec<u32>> = faces_idx.iter().map(|f| f.to_vec()).collect();
        let uvs: Vec<Vec<[f32; 2]>> = faces_idx
            .iter()
            .map(|f| {
                f.iter()
                    .map(|&i| [shape[i as usize][0], shape[i as usize][1]])
                    .collect()
            })
            .collect();
        b.add(v, faces, mat_name, Some(uvs), None, false);
    }
    b.mesh(seed)
}

fn tree_cluster_meshes() -> &'static Vec<Arc<Mesh>> {
    static C: OnceLock<Vec<Arc<Mesh>>> = OnceLock::new();
    C.get_or_init(|| {
        (0..5)
            .map(|i| {
                Arc::new(leaf_cluster(
                    &format!("leafT{i}"),
                    "st_leaf",
                    13,
                    0.115,
                    0.44,
                ))
            })
            .collect()
    })
}

fn hedge_cluster_meshes() -> &'static Vec<Arc<Mesh>> {
    static C: OnceLock<Vec<Arc<Mesh>>> = OnceLock::new();
    C.get_or_init(|| {
        (0..5)
            .map(|i| {
                Arc::new(leaf_cluster(
                    &format!("leafH{i}"),
                    "st_leaf_hedge",
                    15,
                    0.085,
                    0.17,
                ))
            })
            .collect()
    })
}

/// `_clusters(kind)` — 5 malhas de cacho (`"tree"` ou qualquer outra = sebe).
pub fn clusters(kind: &str) -> Vec<Arc<Mesh>> {
    if kind == "tree" {
        tree_cluster_meshes().clone()
    } else {
        hedge_cluster_meshes().clone()
    }
}

// ================================================================= branching
struct Limb {
    pts: Vec<V3>,
    r0: f32,
    r1: f32,
}

/// `_skeleton(seed, height, crown_r, clear)` — galhos e âncoras de folhas.
pub fn skeleton(
    seed: &str,
    height: f32,
    crown_r: f32,
    clear: f32,
) -> (Vec<(Vec<V3>, f32, f32)>, Vec<(V3, V3)>) {
    let mut r = rng(seed);
    let mut limbs: Vec<Limb> = Vec::new();
    let mut leaves: Vec<(V3, V3)> = Vec::new();
    let mid = [0.0, 0.0, clear + (height - clear) * 0.52];
    let half = (height - clear) * 0.56;
    #[allow(clippy::too_many_arguments)]
    fn grow(
        r: &mut Rng,
        p: V3,
        d: V3,
        length: f32,
        rad: f32,
        level: usize,
        mid: V3,
        crown_r: f32,
        half: f32,
        limbs: &mut Vec<Limb>,
        leaves: &mut Vec<(V3, V3)>,
    ) {
        let reach = r.uniform(0.72, 1.12);
        let n: usize = if level < 2 { 5 } else { 4 };
        let mut pts: Vec<V3> = vec![p];
        let mut q = p;
        let mut v = norm(d);
        for _ in 0..n {
            let sd = 0.13 + 0.05 * level as f32;
            let nv = [r.normal(sd), r.normal(sd), r.normal(sd)];
            let mut vv = [
                v[0] + nv[0],
                v[1] + nv[1],
                v[2] + nv[2] + if level > 0 { 0.10 } else { 0.0 },
            ];
            let e = [
                (q[0] - mid[0]) / crown_r,
                (q[1] - mid[1]) / crown_r,
                (q[2] - mid[2]) / half,
            ];
            let out = len(e);
            if out > reach {
                vv = sub(vv, mul(e, 0.45 / out));
            }
            v = norm(vv);
            q = add(q, mul(v, length / n as f32));
            pts.push(q);
        }
        limbs.push(Limb {
            pts: pts.clone(),
            r0: rad,
            r1: rad * if level < 3 { 0.62 } else { 0.35 },
        });
        if level >= 2 {
            let count = if level > 2 { 5 } else { 3 };
            let start = if level > 2 { 0.25 } else { 0.5 };
            for t in linspace(start, 1.0, count) {
                let k = ((t * n as f32) as i32).min(n as i32 - 1) as usize;
                let at = add(
                    pts[k],
                    mul(sub(pts[k + 1], pts[k]), t * n as f32 - k as f32),
                );
                leaves.push((at, v));
            }
        }
        if level >= 3 {
            return;
        }
        let kids = [7usize, 5, 5][level];
        for c in 0..kids {
            let t = if level > 0 {
                r.uniform(0.45, 1.0)
            } else {
                0.42 + 0.58 * (c as f32 + 0.5) / kids as f32
            };
            let k = ((t * n as f32) as i32).min(n as i32 - 1) as usize;
            let at = add(
                pts[k],
                mul(sub(pts[k + 1], pts[k]), t * n as f32 - k as f32),
            );
            let a = c as f32 * 137.5 * PI / 180.0 + r.uniform(-0.4, 0.4);
            let deg = if level > 0 {
                r.uniform(38.0, 68.0)
            } else {
                r.uniform(42.0, 74.0) * (1.15 - 0.4 * (t - 0.42))
            };
            let spread = deg.to_radians();
            let axis = v;
            let mut u = if axis[2].abs() < 0.9 {
                cross(axis, [0.0, 0.0, 1.0])
            } else {
                cross(axis, [1.0, 0.0, 0.0])
            };
            let ul = len(u);
            if ul > 1e-12 {
                u = mul(u, 1.0 / ul);
            }
            let w = cross(axis, u);
            let dn = add(
                mul(axis, spread.cos()),
                mul(add(mul(u, a.cos()), mul(w, a.sin())), spread.sin()),
            );
            let ln = if level > 0 {
                length * r.uniform(0.5, 0.72)
            } else {
                crown_r * r.uniform(0.62, 0.95) * (1.15 - 0.35 * t)
            };
            grow(
                r,
                at,
                dn,
                ln,
                rad * if level == 0 { 0.46 } else { 0.5 },
                level + 1,
                mid,
                crown_r,
                half,
                limbs,
                leaves,
            );
        }
    }
    let d0 = [r.normal(0.03), r.normal(0.03), 1.0];
    grow(
        &mut r,
        [0.0, 0.0, 0.0],
        d0,
        height * 0.80,
        0.035 + 0.0165 * height,
        0,
        mid,
        crown_r,
        half,
        &mut limbs,
        &mut leaves,
    );
    (
        limbs.into_iter().map(|l| (l.pts, l.r0, l.r1)).collect(),
        leaves,
    )
}

fn gradient3(pts: &[V3]) -> Vec<V3> {
    let n = pts.len();
    let mut d = vec![[0.0f32; 3]; n];
    if n < 2 {
        return d;
    }
    d[0] = sub(pts[1], pts[0]);
    d[n - 1] = sub(pts[n - 1], pts[n - 2]);
    for i in 1..n - 1 {
        d[i] = mul(sub(pts[i + 1], pts[i - 1]), 0.5);
    }
    for v in &mut d {
        let l = len(*v);
        if l > 0.0 {
            *v = mul(*v, 1.0 / l);
        }
    }
    d
}

pub struct VariantData {
    pub wood: Arc<Mesh>,
    pub lv: Vec<Mat4>,
}

fn build_variant(i: usize) -> VariantData {
    let (h, cr, cl) = [
        (5.2f32, 1.75f32, 1.9f32),
        (6.3, 2.5, 2.1),
        (7.4, 3.0, 2.4),
        (8.8, 3.5, 2.8),
    ][i];
    let (limbs, anchors) = skeleton(&format!("tree{i}"), h, cr, cl);
    let mut b = Builder::new(&format!("wood{i}"));
    let mut r = rng(&format!("lv{i}"));
    for (p, r0, r1) in limbs {
        let n = p.len();
        let seg = if r0 > 0.06 {
            9
        } else if r0 > 0.02 {
            5
        } else {
            3
        };
        let d = gradient3(&p);
        let mut rad = linspace(r0, r1, n);
        if p[0][2] < 0.01 {
            rad[0] *= 1.45;
        }
        let mut u = cross(d[0], [0.2, 0.97, 0.1]);
        let mut verts: Vec<V3> = Vec::with_capacity(n * seg);
        for k in 0..n {
            let ud = dot(u, d[k]);
            u = sub(u, mul(d[k], ud));
            let ul = len(u);
            if ul > 1e-12 {
                u = mul(u, 1.0 / ul);
            }
            let w = cross(d[k], u);
            for j in 0..seg {
                let a = j as f32 * 2.0 * PI / seg as f32;
                let off = add(mul(u, a.cos()), mul(w, a.sin()));
                verts.push(add(p[k], mul(off, rad[k])));
            }
        }
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity((n - 1) * seg);
        for k in 0..n - 1 {
            for j in 0..seg {
                let jj = (j + 1) % seg;
                faces.push(vec![
                    (j + k * seg) as u32,
                    (jj + k * seg) as u32,
                    (jj + (k + 1) * seg) as u32,
                    (j + (k + 1) * seg) as u32,
                ]);
            }
        }
        b.add(verts, faces, "st_bark", None, None, true);
    }
    let mut mats: Vec<Mat4> = Vec::new();
    let per = [3usize, 3, 3, 4][i];
    for (at, v) in anchors {
        for _ in 0..per {
            let nd = [r.normal(0.75), r.normal(0.75), r.normal(0.75)];
            let d = [v[0] + nd[0], v[1] + nd[1], v[2] + nd[2] + 0.25];
            let np = [r.normal(0.17), r.normal(0.17), r.normal(0.17)];
            let p = add(at, np);
            let (m, _l) = frame(p, add(p, d), [0.0, 0.0, 1.0]);
            let yaw = r.uniform(0.0, 360.0);
            let sc = r.uniform(0.75, 1.25);
            mats.push(m.mul(Mat4::r(yaw, 2)).mul(Mat4::s(sc, sc, sc)));
        }
    }
    VariantData {
        wood: Arc::new(b.mesh(&format!("tree_wood_{i}"))),
        lv: mats,
    }
}

/// `_variant(i)` — (malha de madeira, matrizes de folhas) em cache para `i` 0..3.
pub fn variant(i: usize) -> (Arc<Mesh>, Vec<Mat4>) {
    static V: OnceLock<Vec<VariantData>> = OnceLock::new();
    let all = V.get_or_init(|| (0..4).map(build_variant).collect());
    let v = &all[i.min(3)];
    (v.wood.clone(), v.lv.clone())
}

// ================================================================= plant / hedge / bed
/// `plant(name, spots, coll, seed=0)` — madeira via `place`, folhas via `instances`.
/// `spots` = (x, y, z, variante 0..3, escala, yaw_deg).
pub fn plant(
    name: &str,
    spots: &[(f32, f32, f32, usize, f32, f32)],
    coll: &mut Collection,
    seed: i64,
) {
    let mut r = rng(format!("('{}', {})", name, seed));
    let mut m_all: Vec<Mat4> = Vec::new();
    for &(x, y, z, v, s, yaw) in spots {
        let (wood, lv) = variant(v);
        let m = tree_matrix(x, y, z, s, yaw);
        place(&wood, m, coll, Some(&format!("{name}_wood")));
        for lm in &lv {
            if r.random() < 0.96 {
                m_all.push(m.mul(*lm));
            }
        }
    }
    let cl = tree_cluster_meshes();
    instances(&format!("{name}_leaves"), cl, &m_all, coll, None);
}

/// Plantio detalhado determinístico a partir de spots explícitos: cria uma [`Collection`]
/// compartilhando as malhas de madeira (`Arc<Mesh>`) e um único lote `InstanceSet` para todos os
/// cachos de folhas (sem clonar malha por árvore/folha). Reutiliza [`plant`] / [`variant`].
pub fn planting_collection(name: &str, spots: &[PlantSpot], seed: i64) -> Collection {
    let mut c = collection(name);
    plant(name, spots, &mut c, seed);
    c
}

/// API de alto nível do plantio urbano determinístico (gerador de cena `"arvores"`): o layout
/// (modo `calcadas`/`area`, espécie, escala, quantidade) é resolvido em
/// [`crate::city::arvores_collection`], que reutiliza [`planting_collection`].
pub fn build_planting(params: &Value, seed: i64) -> Collection {
    crate::city::arvores_collection(params, seed)
}

fn add_limb_mesh(b: &mut Builder, p: &[V3], r0: f32, r1: f32, seg: usize) {
    let n = p.len();
    if n < 2 || seg < 3 {
        return;
    }
    let d = gradient3(p);
    let mut rad = linspace(r0, r1, n);
    if p[0][2] < 0.01 {
        rad[0] *= 1.45;
    }
    let mut u = cross(d[0], [0.2, 0.97, 0.1]);
    let mut verts: Vec<V3> = Vec::with_capacity(n * seg);
    for k in 0..n {
        let ud = dot(u, d[k]);
        u = sub(u, mul(d[k], ud));
        let ul = len(u);
        if ul > 1e-12 {
            u = mul(u, 1.0 / ul);
        }
        let w = cross(d[k], u);
        for j in 0..seg {
            let a = j as f32 * 2.0 * PI / seg as f32;
            let off = add(mul(u, a.cos()), mul(w, a.sin()));
            verts.push(add(p[k], mul(off, rad[k])));
        }
    }
    let mut faces: Vec<Vec<u32>> = Vec::with_capacity((n - 1) * seg);
    for k in 0..n - 1 {
        for j in 0..seg {
            let jj = (j + 1) % seg;
            faces.push(vec![
                (j + k * seg) as u32,
                (jj + k * seg) as u32,
                (jj + (k + 1) * seg) as u32,
                (j + (k + 1) * seg) as u32,
            ]);
        }
    }
    b.add(verts, faces, "st_bark", None, None, true);
}

/// Variante compacta mas detalhada (galhos de `skeleton` + cachos de `tree_cluster_meshes`,
/// sem blobs) para as árvores de rua da `cidade`: uma malha combinada por variante, compartilhada
/// por `Arc` entre todas as cópias.
fn build_street_variant(i: usize) -> Arc<Mesh> {
    let i = i.min(3);
    let (h, cr, cl) = [
        (5.2f32, 1.75f32, 1.9f32),
        (6.3, 2.5, 2.1),
        (7.4, 3.0, 2.4),
        (8.8, 3.5, 2.8),
    ][i];
    let (limbs, _) = skeleton(&format!("tree{i}"), h, cr, cl);
    let mut b = Builder::new(&format!("street_tree_{i}"));
    let mut li = 0usize;
    for (p, r0, r1) in limbs {
        li += 1;
        // tronco + galhos primários (r0 >= 0.05) e alguns galhos secundários (amostra 1 em 7);
        // os galhos finos de ponta (r0 < 0.022) ficam de fora para controlar o custo da cidade.
        let keep = if r0 >= 0.05 {
            true
        } else if r0 >= 0.022 {
            li % 13 == 0
        } else {
            false
        };
        if !keep {
            continue;
        }
        let seg = if r0 > 0.09 { 5 } else { 3 };
        add_limb_mesh(&mut b, &p, r0, r1, seg);
    }
    // Reutiliza as matrizes de folhas da variante detalhada, pegando uma amostra espaçada para
    // manter o custo da cidade sob controle (galhos + cachos reais, sem virar milhões de tris).
    let (_, lv) = variant(i);
    let target = [4usize, 5, 5, 6][i];
    let clusters = tree_cluster_meshes();
    if !lv.is_empty() && target > 0 {
        for k in 0..target {
            let idx =
                (((k as f32 + 0.5) * lv.len() as f32 / target as f32) as usize).min(lv.len() - 1);
            b.stamp(&clusters[(k + i) % clusters.len()], &[lv[idx]]);
        }
    }
    Arc::new(b.mesh(&format!("street_tree_{i}")))
}

/// Malhas-fonte compactas das árvores de rua da cidade (4 variantes, compartilhadas por `Arc`).
pub fn street_variants() -> &'static [Arc<Mesh>] {
    static S: OnceLock<Vec<Arc<Mesh>>> = OnceLock::new();
    S.get_or_init(|| (0..4).map(build_street_variant).collect())
        .as_slice()
}

/// Adiciona as árvores de rua compactas como um lote `InstanceSet` (malhas `Arc` compartilhadas).
pub fn add_street_trees(name: &str, spots: &[PlantSpot], coll: &mut Collection) {
    if spots.is_empty() {
        return;
    }
    let mats: Vec<Mat4> = spots
        .iter()
        .map(|&(x, y, z, _, s, yaw)| tree_matrix(x, y, z, s, yaw))
        .collect();
    let which: Vec<usize> = spots
        .iter()
        .map(|&(_, _, _, v, _, _)| v.min(street_variants().len() - 1))
        .collect();
    instances(name, street_variants(), &mats, coll, Some(&which));
}

/// `hedge(name, shrubs, coll, seed=0)` — núcleo de folhas + folhas instanciadas.
/// `shrubs` = [(x, y, z, rx, ry, rz)].
pub fn hedge(
    name: &str,
    shrubs: &[(f32, f32, f32, f32, f32, f32)],
    coll: &mut Collection,
    seed: i64,
) {
    let mut r = rng(format!("('{}', {})", name, seed));
    let mut m_all: Vec<Mat4> = Vec::new();
    let mut core = Builder::new(name);
    for &(x, y, z, rx, ry, rz) in shrubs {
        let mut a4 = [0.0f32; 4];
        for v in &mut a4 {
            *v = r.uniform(0.0, 6.28);
        }
        let nlat = 7usize;
        let nlon = 12usize;
        let th = linspace(0.0, PI / 2.0, nlat);
        let ph: Vec<f32> = (0..nlon)
            .map(|j| j as f32 * 2.0 * PI / nlon as f32)
            .collect();
        let mut v: Vec<V3> = Vec::with_capacity(nlat * nlon);
        for i in 0..nlat {
            let g = th[i];
            for j in 0..nlon {
                let f = ph[j];
                let w =
                    0.80 * (1.0 + 0.12 * (3.0 * f + a4[0]).sin() + 0.08 * (5.0 * g + a4[1]).sin());
                v.push([
                    x + rx * w * g.sin() * f.cos(),
                    y + ry * w * g.sin() * f.sin(),
                    z + rz * w * g.cos(),
                ]);
            }
        }
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity((nlat - 1) * nlon);
        for i in 0..nlat - 1 {
            for j in 0..nlon {
                let k = (i * nlon + j) as u32;
                let q = (i * nlon + (j + 1) % nlon) as u32;
                let nl = nlon as u32;
                faces.push(vec![k, k + nl, q + nl, q]);
            }
        }
        core.add(v, faces, "st_leaf_core", None, None, true);
        let n = (210.0 * (rx * ry + rx * rz + ry * rz) / 0.75) as usize;
        let mut c = Vec::with_capacity(n);
        for _ in 0..n {
            c.push(r.uniform(0.02, 1.0));
        }
        let mut a = Vec::with_capacity(n);
        for _ in 0..n {
            a.push(r.uniform(0.0, 2.0 * PI));
        }
        let mut p_pts: Vec<V3> = Vec::with_capacity(n);
        let mut nx: Vec<f32> = Vec::with_capacity(n);
        let mut ny: Vec<f32> = Vec::with_capacity(n);
        let mut nz: Vec<f32> = Vec::with_capacity(n);
        for i in 0..n {
            let ci = c[i];
            let si = (1.0 - ci * ci).max(0.0).sqrt();
            let ai = a[i];
            let dx = si * ai.cos();
            let dy = si * ai.sin();
            let dz = ci;
            let lump = 1.0
                + 0.13 * (4.0 * ai + a4[2]).sin() * si
                + 0.10 * (7.0 * ci + a4[3] + 2.0 * ai).sin()
                + r.normal(0.05);
            let sc = lump * 0.93;
            p_pts.push([x + dx * rx * sc, y + dy * ry * sc, z + dz * rz * sc]);
            let mut nn = [dx / rx, dy / ry, dz / rz];
            let nl = len(nn);
            if nl > 1e-12 {
                nn = mul(nn, 1.0 / nl);
            }
            nx.push(nn[0]);
            ny.push(nn[1]);
            nz.push(nn[2]);
        }
        let mut n_pts: Vec<V3> = Vec::with_capacity(n);
        for i in 0..n {
            n_pts.push([
                nx[i] + r.normal(0.42),
                ny[i] + r.normal(0.42),
                nz[i] + r.normal(0.42) + 0.25,
            ]);
        }
        for i in 0..n {
            let p = p_pts[i];
            let vv = n_pts[i];
            let (m, _l) = frame(sub(p, mul(vv, 0.05)), add(p, vv), [0.0, 0.0, 1.0]);
            let yaw = r.uniform(0.0, 360.0);
            let sc = r.uniform(0.8, 1.35);
            m_all.push(m.mul(Mat4::r(yaw, 2)).mul(Mat4::s(sc, sc, sc)));
        }
    }
    core.obj(&format!("{name}_core"), coll, None);
    let cl = hedge_cluster_meshes();
    instances(&format!("{name}_leaves"), cl, &m_all, coll, None);
}

fn weighted_choice4(r: &mut Rng, probs: &[f32; 4]) -> usize {
    let u = r.random();
    let mut acc = 0.0f32;
    for (i, p) in probs.iter().enumerate() {
        acc += *p;
        if u < acc {
            return i;
        }
    }
    3
}

/// `hedge_bed(x0, x1, y0, y1, z, seed, pitch=.95, south=None)` — montes preenchendo um retângulo.
pub fn hedge_bed(
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z: f32,
    seed: &str,
    pitch: f32,
    south: Option<fn(f32) -> f32>,
) -> Vec<(f32, f32, f32, f32, f32, f32)> {
    let mut r = rng(seed);
    let mut out = Vec::new();
    let mut pts: Vec<(f32, f32, f32)> = Vec::new();
    let n = ((x1 - x0) * (y1 - y0) * 14.0) as usize;
    let choices = [0.42f32, 0.55, 0.68, 0.82];
    let probs = [0.25f32, 0.30, 0.28, 0.17];
    for _ in 0..n {
        let s = pitch * choices[weighted_choice4(&mut r, &probs)];
        let x = r.uniform(x0 + s * 0.55, x1 - s * 0.55);
        let y = r.uniform(y0 + s * 0.6, y1 - s * 0.6);
        if let Some(sf) = south {
            if y - s * 0.8 < sf(x) {
                continue;
            }
        }
        let mut hit = false;
        for &(a, b, c) in &pts {
            let dx = x - a;
            let dy = y - b;
            let rmin = 0.60 * (s + c);
            if dx * dx + dy * dy < rmin * rmin {
                hit = true;
                break;
            }
        }
        if hit {
            continue;
        }
        pts.push((x, y, s));
        let ry = s * r.uniform(0.85, 1.2);
        let rz = 0.30 + s * r.uniform(0.75, 1.35);
        out.push((x, y, z - 0.05, s, ry, rz));
    }
    out
}

/// Porto de `trees.build()`. Params opcionais: `trees` (bool, padrão true) e `hedges`
/// (bool, padrão true). `seed` é reservado — o script não usa seed em `build()`.
pub fn build(params: &Value, _seed: i64) -> Vec<Part> {
    let do_trees = params
        .get("trees")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let do_hedges = params
        .get("hedges")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let mut c = collection("trees");
    if do_trees {
        plant("tree", &TREES, &mut c, 0);
    }
    if do_hedges {
        fn south(x: f32) -> f32 {
            -50.3 + (x + 30.15) * 0.56
        }
        let bed = hedge_bed(-30.15, -25.75, -49.4, -16.6, 1.42, "bed", 0.95, Some(south));
        let west = hedge_bed(-52.4, -49.55, -24.4, -15.6, 1.05, "west", 1.0, None);
        let mut shrubs: Vec<(f32, f32, f32, f32, f32, f32)> = Vec::new();
        for (x, y) in [(-48.9f32, -44.4f32), (-48.9, -33.2)] {
            shrubs.push((x, y, 0.45 + 0.57, 0.64, 0.64, 0.9));
        }
        for y in [19.0f32, 22.4, 25.8, 29.2, 36.0, 39.4, 50.5, 53.9, 57.3] {
            shrubs.push((8.55, y, 0.62, 0.62, 0.62, 0.75));
        }
        let mut all = bed;
        all.extend(west);
        all.extend(shrubs);
        hedge("hedge", &all, &mut c, 0);
        let ped: Vec<(f32, f32, f32, f32, f32, f32)> = PED_POTS
            .iter()
            .map(|&y| (-59.4, y, 0.77, 0.62, 0.62, 0.75))
            .collect();
        hedge("hedge_ped", &ped, &mut c, 0);
    }
    c.to_parts()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;

    #[test]
    fn leaf_cluster_contagens_e_uvs() {
        let m = leaf_cluster("leafT0", "st_leaf", 13, 0.115, 0.44);
        // raminho: 8 vértices / 6 faces (12 tris) + 13 folhas x (7 vértices, 6 tris)
        assert_eq!(m.verts.len(), 8 + 13 * 7);
        assert_eq!(m.faces.len(), 6 + 13 * 6);
        assert_eq!(m.ntris(), 12 + 13 * 6);
        assert_eq!(m.slots, vec!["st_bark".to_string(), "st_leaf".to_string()]);
        // UVs das folhas = coordenadas xy da shape (não combinam por face)
        let lf = m
            .faces
            .iter()
            .find(|f| m.slots[f.mat as usize] == "st_leaf")
            .unwrap();
        assert_eq!(lf.uv.len(), 3);
        assert!(lf.uv.iter().all(|u| u.iter().all(|v| v.is_finite())));

        let h = leaf_cluster("leafH0", "st_leaf_hedge", 15, 0.085, 0.17);
        assert_eq!(h.verts.len(), 15 * 7);
        assert_eq!(h.faces.len(), 15 * 6);
        assert_eq!(h.ntris(), 15 * 6);
        assert_eq!(h.slots, vec!["st_leaf_hedge".to_string()]);
        // 4 tris por folha? o script tem 6 triângulos por folha (shape de 7 pontos)
        assert_eq!(clusters("tree").len(), 5);
        assert_eq!(clusters("hedge").len(), 5);
    }

    #[test]
    fn variantes_tem_madeira_e_folhas_deterministicas() {
        for i in 0..4 {
            let (w, lv) = variant(i);
            assert!(w.ntris() > 100, "variante {i}: {} tris", w.ntris());
            assert_eq!(w.slots, vec!["st_bark".to_string()]);
            assert!(!lv.is_empty(), "variante {i} sem folhas");
            assert!(lv.iter().all(|m| m.0.iter().all(|v| v.is_finite())));
            let (w2, lv2) = variant(i);
            assert_eq!(w.ntris(), w2.ntris());
            assert_eq!(lv.len(), lv2.len());
        }
        // alturas crescentes: variante 3 tem mais madeira que variante 0
        assert!(variant(3).0.verts.len() > variant(0).0.verts.len());
    }

    #[test]
    fn build_trees_completo_deterministico() {
        let a = build(&json!({}), 0);
        let b = build(&json!({}), 0);
        assert_eq!(a.len(), b.len());
        let verts: usize = a.iter().map(|p| p.mesh.verts.len()).sum();
        let verts_b: usize = b.iter().map(|p| p.mesh.verts.len()).sum();
        assert_eq!(verts, verts_b);
        let tris: usize = a.iter().map(|p| p.mesh.ntris()).sum();
        let tris_b: usize = b.iter().map(|p| p.mesh.ntris()).sum();
        assert_eq!(tris, tris_b);
        assert!(a.len() > 23, "árvores + sebes: {}", a.len());
        let names: HashSet<&str> = a.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains("tree_wood"));
        assert!(names.contains("hedge_core"));
        assert!(names.contains("hedge_ped_core"));
        assert!(a.iter().any(|p| p.name.starts_with("tree_leaves_")));
        assert!(a.iter().any(|p| p.name.starts_with("hedge_leaves_")));
        assert!(a.iter().any(|p| p.name.starts_with("hedge_ped_leaves_")));
        let mut mats: HashSet<String> = HashSet::new();
        for p in &a {
            for s in &p.mesh.slots {
                mats.insert(s.clone());
                assert!(crate::material::has(s), "material {s} fora do registry");
            }
        }
        assert!(mats.contains("st_bark"));
        assert!(mats.contains("st_leaf"));
        assert!(mats.contains("st_leaf_hedge"));
        assert!(mats.contains("st_leaf_core"));
        // bounds: árvores espalham do sul (-84) ao norte (200), leste ~10, oeste -74.
        // Referência Blender (Python trees.py): lo [-76.80, -86.67, 0.12], hi [13.22, 202.83, 9.26].
        // O RNG SplitMix64 muda o cacho sorteado por instância e o conjunto de arbustos, então os
        // extremos variam alguns decímetros; o envelope esperado é o mesmo.
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in &a {
            let (p0, p1) = p.mesh.bounds();
            for i in 0..3 {
                lo[i] = lo[i].min(p0[i]);
                hi[i] = hi[i].max(p1[i]);
            }
        }
        assert!(lo[0] < -75.0 && hi[0] > 12.0, "x={lo:?}..{hi:?}");
        assert!(lo[1] < -85.0 && hi[1] > 201.0, "y={lo:?}..{hi:?}");
        assert!(
            lo[2] > -1.0 && hi[2] > 8.0 && hi[2] < 11.0,
            "z={lo:?}..{hi:?}"
        );

        let only_trees = build(&json!({"hedges": false}), 0);
        assert!(only_trees.iter().all(|p| !p.name.starts_with("hedge")));
        let only_hedges = build(&json!({"trees": false}), 0);
        assert!(only_hedges.iter().all(|p| !p.name.starts_with("tree")));
    }

    #[test]
    fn street_variants_e_planting_compartilham_malhas() {
        let sv = street_variants();
        assert_eq!(sv.len(), 4);
        for (i, m) in sv.iter().enumerate() {
            assert!(
                m.ntris() > 500 && m.ntris() < 4000,
                "variante de rua {i}: {} tris",
                m.ntris()
            );
            assert!(m.slots.iter().any(|s| s == "st_bark"));
            assert!(m.slots.iter().any(|s| s == "st_leaf"));
            let (lo, hi) = m.bounds();
            assert!(lo.iter().chain(hi.iter()).all(|v| v.is_finite()));
        }
        assert!(Arc::ptr_eq(&sv[1], &street_variants()[1]));

        let spots = [
            (0.0f32, 0.0f32, 0.15f32, 0usize, 1.0f32, 0.0f32),
            (4.0, 2.0, 0.15, 2, 1.2, 90.0),
        ];
        let a = planting_collection("p", &spots, 5);
        let b = planting_collection("p", &spots, 5);
        let fa = a.flatten();
        let fb = b.flatten();
        assert_eq!(fa.len(), fb.len());
        assert_eq!(fa.iter().filter(|p| p.name == "p_wood").count(), 2);
        let leaves: Vec<_> = fa
            .iter()
            .filter(|p| p.name.starts_with("p_leaves_"))
            .collect();
        assert!(!leaves.is_empty());
        let ptrs: HashSet<usize> = leaves
            .iter()
            .map(|p| Arc::as_ptr(&p.mesh) as usize)
            .collect();
        assert!(ptrs.len() <= 5);
        for (pa, pb) in fa.iter().zip(fb.iter()) {
            assert_eq!(pa.name, pb.name);
            assert_eq!(pa.matrix.0, pb.matrix.0);
        }

        let c = build_planting(&json!({"modo": "area", "quantidade": 1}), 1);
        let f = c.flatten();
        assert!(f.iter().any(|p| p.name == "arvores_wood"));
        assert!(f.iter().any(|p| p.name.starts_with("arvores_leaves_")));
    }

    #[test]
    fn hedge_bed_e_planta_em_spots() {
        let south = |x: f32| -50.3 + (x + 30.15) * 0.56;
        let bed = hedge_bed(-30.15, -25.75, -49.4, -16.6, 1.42, "bed", 0.95, Some(south));
        let bed2 = hedge_bed(-30.15, -25.75, -49.4, -16.6, 1.42, "bed", 0.95, Some(south));
        assert_eq!(bed.len(), bed2.len());
        assert!(!bed.is_empty());
        for &(x, y, z, rx, ry, rz) in &bed {
            assert!((z - (1.42 - 0.05)).abs() < 1e-6);
            assert!(x >= -30.15 && x <= -25.75);
            assert!(y >= -49.4 && y <= -16.6);
            assert!(rx > 0.3 && rx < 0.9 && ry > 0.3 && rz > 0.5);
        }
        // plant com um spot gera madeira + instâncias de folhas
        let mut c = crate::mesh::collection("t");
        plant("unit", &[(1.0, 2.0, 0.15, 0, 1.0, 0.0)], &mut c, 0);
        let parts = c.to_parts();
        assert!(parts.iter().any(|p| p.name == "unit_wood"));
        assert!(parts.iter().any(|p| p.name.starts_with("unit_leaves")));
    }
}
