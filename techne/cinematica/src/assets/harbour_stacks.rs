//! Port fiel de `examples/harbour/assets/stacks.py`: pátio de containers.
//!
//! Container corrugado 40 ft (12,19 m) e 20 ft (6,06 m) com laterais onduladas, postes,
//! cantoneiras, canaletas de empilhadeira, nervuras do teto, parede frontal, duas portas
//! com quatro hastes de travamento, dobradiças, marcações e letreiros (via `vehicles::text`).
//! O pátio repete 4 blocos de 6 colunas com alturas/torres aleatórias (`rng('yard')`,
//! stream do crate) e caixas soltas perto da câmera; 1.154 containers na referência.

use super::{arange, py_float, py_round, text};
use crate::math::{rng, Mat4, Rng};
use crate::mesh::{instances, Builder, Collection, Mesh, Part};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub const BLOCKS: [f32; 4] = [-53.5, -80.0, -106.5, -133.0];
pub const W: f32 = 2.44;
pub const H: f32 = 2.59;
pub const NAMES: [&str; 6] = [
    "NORDHAVN",
    "OKEAN",
    "TIDEWAY",
    "GULLWING",
    "MARIS",
    "KESTREL LINE",
];
const CODES: [&str; 6] = ["NHVU", "OKNU", "TDWU", "GLWU", "MRSU", "KSTU"];

/// `corr(b, x, sg, y0, y1, z0, z1, pitch=.28, dep=.036)` — chapa ondulada em `x` voltada
/// para `sg`.
#[allow(clippy::too_many_arguments)]
fn corr(
    b: &mut Builder,
    x: f32,
    sg: f32,
    y0: f32,
    y1: f32,
    z0: f32,
    z1: f32,
    pitch: f32,
    dep: f32,
) {
    let mut n = ((y1 - y0) / pitch) as i32;
    if n < 1 {
        n = 1;
    }
    let n = n as usize;
    let p = (y1 - y0) / n as f32;
    let pats = [0.0f64, 0.25, 0.50, 0.75];
    let mut ys: Vec<f32> = Vec::with_capacity(n * 4 + 1);
    let mut ds: Vec<f32> = Vec::with_capacity(n * 4 + 1);
    let pf = p as f64;
    let y0f = y0 as f64;
    let depf = dep as f64;
    for i in 0..n {
        for (j, &pat) in pats.iter().enumerate() {
            // reproduz `(arange(n)[:,None]*p + [0,.25,.5,.75]*p + y0).ravel()`
            let yv = (i as f64 * pf) + (pat * pf) + y0f;
            ys.push(yv as f32);
            ds.push(if j == 2 || j == 3 { depf as f32 } else { 0.0 });
        }
    }
    ys.push(y1);
    ds.push(0.0);
    let m = ys.len();
    let mut verts: Vec<[f32; 3]> = Vec::with_capacity(2 * m);
    for i in 0..m {
        verts.push([x - sg * ds[i], ys[i], z0]);
    }
    for i in 0..m {
        verts.push([x - sg * ds[i], ys[i], z1]);
    }
    let mut faces: Vec<Vec<u32>> = Vec::with_capacity(m - 1);
    for i in 0..m - 1 {
        let f = if sg > 0.0 {
            vec![i as u32, (i + 1) as u32, (i + 1 + m) as u32, (i + m) as u32]
        } else {
            vec![(i + m) as u32, (i + 1 + m) as u32, (i + 1) as u32, i as u32]
        };
        faces.push(f);
    }
    b.add(verts, faces, "hb_cont", None, Some(0.0), false);
}

/// `face(x, y, z, d)` de `stacks.py`: `W`/`E`/`S`/`T` (rodado para letreiros).
pub fn face(x: f32, y: f32, z: f32, d: char) -> Mat4 {
    let r = match d {
        'W' => Mat4::r(-90.0, 2).mul(Mat4::r(90.0, 0)),
        'E' => Mat4::r(90.0, 2).mul(Mat4::r(90.0, 0)),
        'S' => Mat4::r(90.0, 0),
        'T' => Mat4::r(90.0, 2),
        _ => Mat4::IDENTITY,
    };
    Mat4::t(x, y, z).mul(r)
}

fn cache() -> &'static Mutex<HashMap<(u32, usize), Arc<Mesh>>> {
    static C: OnceLock<Mutex<HashMap<(u32, usize), Arc<Mesh>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `mesh(L=12.19, v=0)`: container com centro da base em repouso na origem, eixo longo +Y,
/// portas em -Y. Cacheado por `(L, v)` como o `_V` do Python (malha compartilhada entre
/// pátio, guindastes, navio e `far`).
#[allow(non_snake_case)]
pub fn mesh(L: f32, v: usize) -> Arc<Mesh> {
    let key = (L.to_bits(), v);
    if let Ok(m) = cache().lock() {
        if let Some(mesh) = m.get(&key) {
            return mesh.clone();
        }
    }
    let mut b = Builder::new(&format!("('cont', {}, {})", py_float(L), v));
    let c = "hb_cont";
    let h = L / 2.0;
    let w = W / 2.0;
    for sx in [-1.0f32, 1.0] {
        corr(
            &mut b,
            sx * (w - 0.012),
            sx,
            -h + 0.16,
            h - 0.12,
            0.16,
            H - 0.11,
            0.28,
            0.036,
        );
        b.boxm(
            [sx * w, -h, 0.02],
            [sx * (w - 0.10), h, 0.17],
            c,
            0.0,
            None,
            Some(0.0),
            "",
        );
        b.boxm(
            [sx * w, -h, H - 0.12],
            [sx * (w - 0.07), h, H - 0.015],
            c,
            0.0,
            None,
            Some(0.0),
            "",
        );
        for sy in [-1.0f32, 1.0] {
            b.boxm(
                [sx * w, sy * h, 0.02],
                [sx * (w - 0.16), sy * (h - 0.17), H - 0.02],
                c,
                0.0,
                None,
                Some(0.0),
                "",
            );
            for z in [0.0f32, H - 0.12] {
                b.boxm(
                    [sx * (w + 0.004), sy * (h + 0.004), z],
                    [sx * (w - 0.17), sy * (h - 0.18), z + 0.12],
                    c,
                    0.012,
                    None,
                    Some(0.0),
                    "",
                );
            }
        }
        for y in [-1.05f32, 1.05] {
            b.boxm(
                [sx * (w + 0.002), y - 0.18, 0.045],
                [sx * (w - 0.04), y + 0.18, 0.145],
                "interior_dark",
                0.0,
                None,
                None,
                "",
            );
        }
    }
    // nervuras prensadas do teto, vistas do guindaste
    let n = (L / 0.42) as i32 as usize;
    let p = L / n as f32;
    for k in 0..n {
        let y = -h + (k as f32 + 0.5) * p;
        b.boxm(
            [-w + 0.09, y - 0.12, H - 0.045],
            [w - 0.09, y + 0.12, H - 0.020],
            c,
            0.0,
            None,
            Some(0.0),
            "z",
        );
    }
    b.quad(
        [-w + 0.05, -h + 0.05, H - 0.045],
        [w - 0.05, -h + 0.05, H - 0.045],
        [w - 0.05, h - 0.05, H - 0.045],
        [-w + 0.05, h - 0.05, H - 0.045],
        c,
        None,
        Some(0.0),
    );
    // parede frontal
    for k in 0..8 {
        let x = -w + 0.17 + (k as f32 + 0.5) * (W - 0.34) / 8.0;
        b.boxm(
            [x - 0.075, h - 0.06, 0.17],
            [x + 0.075, h - 0.015, H - 0.12],
            c,
            0.0,
            None,
            Some(0.0),
            "",
        );
    }
    b.boxm(
        [-w + 0.1, h - 0.08, 0.1],
        [w - 0.1, h - 0.06, H - 0.1],
        c,
        0.0,
        None,
        Some(0.0),
        "",
    );
    // duas folhas de porta, quatro hastes, cames, puxadores, dobradiças
    for s in [-1.0f32, 1.0] {
        b.boxm(
            [s * 0.012, -h + 0.03, 0.18],
            [s * (w - 0.12), -h + 0.09, H - 0.13],
            c,
            0.01,
            None,
            Some(0.0),
            "",
        );
        for x in [0.28f32, 0.80] {
            b.cyl(
                [s * x, -h - 0.01, 0.10],
                [s * x, -h - 0.01, H - 0.06],
                0.018,
                "metal_galv",
                6,
                None,
                true,
                None,
                true,
            );
            for z in [0.16f32, H - 0.15] {
                b.boxm(
                    [s * x - 0.05, -h - 0.03, z - 0.035],
                    [s * x + 0.05, -h + 0.03, z + 0.035],
                    "metal_galv",
                    0.0,
                    None,
                    None,
                    "",
                );
            }
            for z in [0.75f32, 1.3, 1.9] {
                b.boxm(
                    [s * x - 0.06, -h + 0.0, z - 0.02],
                    [s * x + 0.06, -h + 0.03, z + 0.02],
                    "metal_galv",
                    0.0,
                    None,
                    None,
                    "",
                );
            }
            b.boxm(
                [s * x - 0.02, -h - 0.045, 1.05],
                [s * x + 0.34 * s, -h - 0.025, 1.09],
                "metal_galv",
                0.0,
                None,
                None,
                "",
            );
        }
        for z in [0.35f32, 1.0, 1.65, 2.25] {
            b.boxm(
                [s * (w - 0.17), -h - 0.005, z - 0.05],
                [s * (w - 0.09), -h + 0.035, z + 0.05],
                "metal_galv_dirty",
                0.0,
                None,
                None,
                "",
            );
        }
        for z in [0.75f32, 1.45, 2.05] {
            b.boxm(
                [s * 0.05, -h + 0.018, z],
                [s * (w - 0.2), -h + 0.03, z + 0.03],
                c,
                0.0,
                None,
                Some(0.0),
                "",
            );
        }
    }
    b.boxm(
        [-0.012, -h + 0.02, 0.18],
        [0.012, -h + 0.06, H - 0.13],
        "rubber_black",
        0.0,
        None,
        None,
        "",
    );
    let serial = format!("{}", 204817 + v * 3119);
    text(
        &mut b,
        &format!("{} {}", CODES[v % 6], serial),
        face(0.62, -h + 0.015, 2.22, 'S'),
        0.10,
        "hb_mark",
        1.0,
        0.02,
        0.0,
    );
    if v < 6 {
        let mut sx_list = vec![(-1.0f32, 'W'), (1.0f32, 'E')];
        for (sx, d) in sx_list.drain(..) {
            let y = (L * 0.12) * if v % 2 == 0 { -1.0 } else { 1.0 };
            let z = 1.45 + 0.25 * if v % 3 == 0 { 1.0 } else { 0.0 };
            let scale = [0.95f32, 1.15, 0.8, 0.85, 1.2, 0.7][v] * if L > 8.0 { 1.0 } else { 0.62 };
            text(
                &mut b,
                NAMES[v],
                face(sx * (w + 0.006), y, z, d),
                scale,
                "hb_mark",
                1.0,
                0.03,
                0.0,
            );
            text(
                &mut b,
                &serial,
                face(sx * (w + 0.006), sx * (h - 1.25), 2.26, d),
                0.12,
                "hb_mark",
                1.0,
                0.02,
                0.0,
            );
        }
    }
    let out = Arc::new(b.mesh(&format!("cont_{:.0}_{}", L, v)));
    if let Ok(mut m) = cache().lock() {
        m.insert(key, out.clone());
    }
    out
}

/// `height(r, x, y, k)`: altura empilhada de uma coluna do pátio (0..5).
pub fn height(r: &mut Rng, x: f32, y: f32, k: usize) -> usize {
    let a = 0.5
        + 0.5 * ((y as f64 * 0.031) + (x as f64 * 0.11)).sin()
        + 0.35 * ((y as f64 * 0.083) + (k as f64 * 0.9) + (x as f64)).sin();
    let v = 1.2 + 2.6 * a + r.normal(0.55) as f64;
    py_round(v).clamp(0.0, 5.0) as usize
}

/// Monta a coleção `stacks` (referência Python: 1.154 containers).
pub fn build_collection() -> Collection {
    let mut c = Collection::new("stacks");
    let big: Vec<Arc<Mesh>> = (0..8).map(|v| mesh(12.19, v)).collect();
    let small: Vec<Arc<Mesh>> = [1usize, 3, 6, 7].iter().map(|&v| mesh(6.06, v)).collect();
    let mut m40: Vec<Mat4> = Vec::new();
    let mut m20: Vec<Mat4> = Vec::new();
    let mut w40: Vec<usize> = Vec::new();
    let mut w20: Vec<usize> = Vec::new();
    let mut r = rng("yard");
    let bay_ys = arange(118.0, 345.0, 12.75);
    for (bi, &x0) in BLOCKS.iter().enumerate() {
        for (b_, &y) in bay_ys.iter().enumerate() {
            if (bi == 0 && b_ == 3) || (bi == 1 && b_ == 6) || (bi == 2 && b_ == 9) {
                continue;
            }
            for k in 0..6 {
                let x = x0 + W / 2.0 + k as f32 * 2.60;
                let mut n = height(&mut r, x0, y, k);
                if b_ == 0 {
                    n = n.min(3);
                }
                let tw = r.random() < 0.16;
                let run = r.integers(0, 8);
                for j in 0..n {
                    let nx = x + r.normal(0.025);
                    let ny = y + 6.1 + r.normal(0.035);
                    let nz = j as f32 * (H + 0.012) + 0.01;
                    let ang = r.normal(0.12) + 180.0 * if r.random() < 0.35 { 1.0 } else { 0.0 };
                    let mat = Mat4::t(nx, ny, nz).mul(Mat4::r(ang, 2));
                    let v = if r.random() < 0.45 {
                        run
                    } else {
                        r.integers(0, 8)
                    };
                    if tw && j < 2 {
                        for s in [-1.0f32, 1.0] {
                            let px = x + r.normal(0.02);
                            let py = y + 6.1 + s * 3.06;
                            let pz = j as f32 * (H + 0.012) + 0.01;
                            m20.push(
                                Mat4::t(px, py, pz)
                                    .mul(Mat4::r(if s > 0.0 { 180.0 } else { 0.0 }, 2)),
                            );
                            w20.push(r.integers(0, 4));
                        }
                    } else {
                        m40.push(mat);
                        w40.push(v);
                    }
                }
            }
        }
    }
    // caixas soltas perto da câmera
    for &(y, x, a, n) in &[
        (97.5f32, -50.8f32, 90.0f32, 1usize),
        (104.0, -46.0, 2.0, 2),
        (104.0, -42.9, -1.0, 1),
        (70.0, -55.5, 0.0, 1),
    ] {
        for j in 0..n {
            m40.push(Mat4::t(x, y, 0.02 + j as f32 * (H + 0.012)).mul(Mat4::r(a, 2)));
            w40.push(r.integers(0, 8));
        }
    }
    instances("yard40", &big, &m40, &mut c, Some(&w40));
    instances("yard20", &small, &m20, &mut c, Some(&w20));
    c
}

/// Contrato do módulo (`params`/`seed` reservados: o script usa os seeds nominais fixos).
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    build_collection().to_parts()
}
