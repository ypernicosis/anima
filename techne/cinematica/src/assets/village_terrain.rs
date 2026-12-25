//! Port fiel de `examples/village/assets/terrain.py`: vale com pistas escavadas, encostas,
//! serra distante e a crista atrás da câmera que coloca a vila na sombra.

#![allow(clippy::too_many_arguments)]

use std::sync::{Arc, OnceLock};

use crate::math::*;
use crate::mesh::{collection, place, Builder, Collection, Mesh, Part};

use super::houses;
use super::util::{linspace, ss};
use super::valley::{self, fb, Seed, SQUARE};

/// Constantes do `examples/village/shot.json` que o terreno lê.
pub const RIDGE_FAR: f32 = 1500.0;
pub const RIDGE_HEIGHT: f32 = 330.0;
pub const SUN_SHADOW_DIRECTION: f32 = 55.0;

/// `terrain.mounds(x, y)`: a neve que escorregou dos telhados forma montes compridos sob os
/// beirais (0..1.2).
pub fn mounds(x: f32, y: f32) -> f32 {
    let mut out = 0.0f32;
    for (k, plot) in valley::plots().iter().enumerate() {
        if (x - plot.x).abs() >= 13.0 || (y - plot.y).abs() >= 13.0 {
            continue;
        }
        let (l, w, ov) = houses::design_dims(plot.d);
        let a = plot.yaw.to_radians();
        let (s, c) = a.sin_cos();
        let u = (x - plot.x) * c + (y - plot.y) * s;
        let v = -(x - plot.x) * s + (y - plot.y) * c;
        let e = (-(((v.abs() - w / 2.0 - ov - 0.15) / 0.75).powi(2))).exp()
            * (1.0 - ss(l / 2.0 - 0.5, l / 2.0 + 1.6, u.abs()));
        let mul = if plot.d == 12 || plot.d == 13 {
            0.45
        } else {
            1.0
        };
        let val = mul * e * (0.55 + 0.45 * fb(u + k as f32 * 9.0, v, 2.6, Seed::Heap, 3, 0.5));
        out = out.max(val);
    }
    out.clamp(0.0, 1.2) * ss(0.1, 1.2, valley::lane_dist(x, y))
}

/// `terrain.lane_value(co)`: valor do atributo `lane` do material `snow_ground`; os caminhos
/// das portas ficam claros (pisados, sem cascalho) e a praça não tem marcas de rodas.
pub fn lane_value(x: f32, y: f32) -> f32 {
    let with_paths = valley::lane_dist(x, y).min(50.0);
    let without_paths = valley::lane_dist_base(x, y).min(50.0);
    let mut d = without_paths.min(with_paths.max(0.12));
    let sq = ((x - SQUARE.0).powi(2) + (y - SQUARE.1).powi(2)).sqrt() < SQUARE.2 + 0.6;
    if sq {
        d = d.max(-0.6);
    }
    d
}

fn patch_mesh(
    name: &str,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    cell: f32,
    mt: &str,
    hole: Option<(f32, f32, f32, f32)>,
    sink: f32,
    lanes: bool,
) -> Arc<Mesh> {
    let nu = ((x1 as f64 - x0 as f64) / cell as f64) as usize;
    let nv = ((y1 as f64 - y0 as f64) / cell as f64) as usize;
    let mut b = Builder::new(name);
    let f = move |u: f32, v: f32| -> V3 {
        let x = x0 + u * (x1 - x0);
        let y = y0 + v * (y1 - y0);
        let mut z = valley::height(x, y, lanes);
        if lanes {
            z += mounds(x, y);
        }
        if let Some((a, b_, c, d)) = hole {
            if x > a && x < b_ && y > c && y < d {
                z -= sink;
            }
        }
        [0.0, 0.0, z]
    };
    b.grid(
        [x0, y0, 0.0],
        [x1 - x0, 0.0, 0.0],
        [0.0, y1 - y0, 0.0],
        nu,
        nv,
        mt,
        Some(&f),
        false,
        true,
        None,
    );
    Arc::new(b.mesh(name))
}

/// `terrain.ridge_behind(c)`: montanha comprida na direção do sol, atrás da câmera; tudo abaixo
/// da linha de sombra fica no crepúsculo.
fn ridge_mesh() -> Option<Arc<Mesh>> {
    let top = RIDGE_HEIGHT;
    if top == 0.0 {
        return None;
    }
    let a = SUN_SHADOW_DIRECTION.to_radians();
    let d = [a.cos(), a.sin()];
    let n = [-d[1], d[0]];
    let c = [0.0 - d[0] * RIDGE_FAR, 100.0 - d[1] * RIDGE_FAR];
    let t = linspace(-4500.0, 4500.0, 60);
    let h: Vec<f32> = t
        .iter()
        .map(|&ti| top + 70.0 * fb(ti, 0.0, 900.0, Seed::Caster, 4, 0.5))
        .collect();
    let mut b = Builder::new("caster");
    for k in 0..59usize {
        let p = [c[0] + n[0] * t[k], c[1] + n[1] * t[k]];
        let q = [c[0] + n[0] * t[k + 1], c[1] + n[1] * t[k + 1]];
        let verts = vec![
            [p[0], p[1], -50.0],
            [q[0], q[1], -50.0],
            [q[0], q[1], h[k + 1]],
            [p[0], p[1], h[k]],
        ];
        b.add(
            verts,
            vec![vec![0u32, 1, 2, 3]],
            "alp",
            None,
            Some(0.5),
            false,
        );
    }
    Some(Arc::new(b.mesh("ridge_behind")))
}

struct TerrainMeshes {
    near: Arc<Mesh>,
    mid: Arc<Mesh>,
    far: Arc<Mesh>,
    ridge: Option<Arc<Mesh>>,
}

fn meshes() -> &'static TerrainMeshes {
    static M: OnceLock<TerrainMeshes> = OnceLock::new();
    M.get_or_init(|| {
        valley::plots();
        valley::ensure_paths();
        TerrainMeshes {
            near: patch_mesh(
                "near",
                -125.0,
                125.0,
                -70.0,
                240.0,
                0.42,
                "snow_ground",
                None,
                0.0,
                true,
            ),
            mid: patch_mesh(
                "mid",
                -620.0,
                620.0,
                -240.0,
                1000.0,
                2.4,
                "snow_ground",
                Some((-120.0, 120.0, -65.0, 235.0)),
                1.6,
                false,
            ),
            far: patch_mesh(
                "far",
                -4200.0,
                4200.0,
                -240.0,
                6400.0,
                11.0,
                "alp",
                Some((-590.0, 590.0, -240.0, 970.0)),
                25.0,
                false,
            ),
            ridge: ridge_mesh(),
        }
    })
}

/// Monta a coleção `terrain` (`near`, `mid`, `far`, `ridge_behind`).
pub fn build_collection() -> Collection {
    let m = meshes();
    let mut c = collection("terrain");
    place(&m.near, Mat4::IDENTITY, &mut c, Some("near"));
    place(&m.mid, Mat4::IDENTITY, &mut c, Some("mid"));
    place(&m.far, Mat4::IDENTITY, &mut c, Some("far"));
    if let Some(r) = &m.ridge {
        place(r, Mat4::IDENTITY, &mut c, Some("ridge_behind"));
    }
    c
}

pub fn build() -> Vec<Part> {
    build_collection().to_parts()
}

/// Ajuda aos testes: malhas em cache (sem clonar).
pub fn cached_meshes() -> Vec<(String, Arc<Mesh>)> {
    let m = meshes();
    let mut out = vec![
        ("near".into(), m.near.clone()),
        ("mid".into(), m.mid.clone()),
        ("far".into(), m.far.clone()),
    ];
    if let Some(r) = &m.ridge {
        out.push(("ridge_behind".into(), r.clone()));
    }
    out
}
