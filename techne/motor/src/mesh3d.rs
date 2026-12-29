//! Malhas para a engine 3D: primitivas, `.glb` (glTF 2.0) e `.tmodel` do techne.
//!
//! O preview software trabalha com triângulos soltos (`[Vertex3d; 3]`) já com
//! cor por vértice. Aqui também ficam os loaders de asset usados pelo `World`.
//! Texturas de `.glb` não são amostradas no preview (só a cor base do material).

use serde_json::Value;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::path::Path;

use super::cena::PrimitiveDef;
use super::gltf::Glb;
use super::math::{v3, M4, V3};
use super::project::resolve_existing;

/// Vértice pronto para o rasterizador.
#[derive(Clone, Copy, Debug)]
pub struct Vertex3d {
    pub pos: V3,
    pub normal: V3,
    pub color: [f32; 4],
    /// Coordenada de textura (u para a direita, v para baixo, como no glTF).
    pub uv: [f32; 2],
}

/// Malha de triângulos.
#[derive(Clone, Debug, Default)]
pub struct Mesh3d {
    pub tris: Vec<[Vertex3d; 3]>,
}

impl Mesh3d {
    pub fn is_empty(&self) -> bool {
        self.tris.is_empty()
    }

    fn push_flat_uv(&mut self, a: V3, b: V3, c: V3, uv: [[f32; 2]; 3], color: [f32; 4]) {
        let n = (b - a).cross(c - a);
        let len = n.len();
        if len < 1e-9 {
            return;
        }
        let n = n * (1.0 / len);
        let va = Vertex3d {
            pos: a,
            normal: n,
            color,
            uv: uv[0],
        };
        let vb = Vertex3d {
            pos: b,
            normal: n,
            color,
            uv: uv[1],
        };
        let vc = Vertex3d {
            pos: c,
            normal: n,
            color,
            uv: uv[2],
        };
        self.tris.push([va, vb, vc]);
    }

    fn push_quad_uv(&mut self, a: V3, b: V3, c: V3, d: V3, uv: [[f32; 2]; 4], color: [f32; 4]) {
        self.push_flat_uv(a, b, c, [uv[0], uv[1], uv[2]], color);
        self.push_flat_uv(a, c, d, [uv[0], uv[2], uv[3]], color);
    }

    fn push_quad(&mut self, a: V3, b: V3, c: V3, d: V3, color: [f32; 4]) {
        self.push_quad_uv(
            a,
            b,
            c,
            d,
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            color,
        );
    }

    /// Nova malha com todas as posições/normais transformadas por `m`.
    pub fn transformed(&self, m: &M4) -> Mesh3d {
        let mut out = Mesh3d {
            tris: Vec::with_capacity(self.tris.len()),
        };
        for tri in &self.tris {
            let mut nt = [Vertex3d {
                pos: V3::default(),
                normal: V3::default(),
                color: [0.0; 4],
                uv: [0.0, 0.0],
            }; 3];
            for (i, v) in tri.iter().enumerate() {
                let n = m.dir(v.normal);
                let nl = n.len();
                nt[i] = Vertex3d {
                    pos: m.point(v.pos),
                    normal: if nl > 1e-9 { n * (1.0 / nl) } else { v.normal },
                    color: v.color,
                    uv: v.uv,
                };
            }
            out.tris.push(nt);
        }
        out
    }

    /// Nova malha com a cor trocada (mantém o alfa do vértice multiplicado).
    pub fn tinted(&self, color: [f32; 4]) -> Mesh3d {
        let mut out = self.clone();
        for tri in &mut out.tris {
            for v in tri.iter_mut() {
                v.color = [color[0], color[1], color[2], color[3] * v.color[3]];
            }
        }
        out
    }

    /// Caixa envolvente `(min, max)` ou `None` se vazia.
    pub fn bounds(&self) -> Option<(V3, V3)> {
        let mut lo = v3(f32::MAX, f32::MAX, f32::MAX);
        let mut hi = v3(f32::MIN, f32::MIN, f32::MIN);
        for tri in &self.tris {
            for v in tri {
                lo.x = lo.x.min(v.pos.x);
                lo.y = lo.y.min(v.pos.y);
                lo.z = lo.z.min(v.pos.z);
                hi.x = hi.x.max(v.pos.x);
                hi.y = hi.y.max(v.pos.y);
                hi.z = hi.z.max(v.pos.z);
            }
        }
        (!self.tris.is_empty()).then_some((lo, hi))
    }
}

/// Caixa centrada na origem.
pub fn box_mesh(size: [f32; 3], color: [f32; 4]) -> Mesh3d {
    let hx = size[0].abs() * 0.5;
    let hy = size[1].abs() * 0.5;
    let hz = size[2].abs() * 0.5;
    let c = [
        v3(-hx, -hy, -hz),
        v3(hx, -hy, -hz),
        v3(hx, hy, -hz),
        v3(-hx, hy, -hz),
        v3(-hx, -hy, hz),
        v3(hx, -hy, hz),
        v3(hx, hy, hz),
        v3(-hx, hy, hz),
    ];
    let mut m = Mesh3d::default();
    // +Z, -Z, +X, -X, +Y, -Y (a ordem escolhe a normal para fora).
    // Nas laterais os vértices vão de baixo para cima; o v=0 fica no topo
    // para a textura não sair de cabeça para baixo.
    let side_uv = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    let top_uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    for (a, b, cc, d, uv) in [
        (4, 5, 6, 7, side_uv),
        (1, 0, 3, 2, side_uv),
        (5, 1, 2, 6, side_uv),
        (0, 4, 7, 3, side_uv),
        (7, 6, 2, 3, top_uv),
        (0, 1, 5, 4, side_uv),
    ] {
        m.push_quad_uv(c[a], c[b], c[cc], c[d], uv, color);
    }
    m
}

/// Plano XZ em `y = 0`, virado para cima.
pub fn plane_mesh(size: [f32; 2], color: [f32; 4]) -> Mesh3d {
    let hx = size[0].abs() * 0.5;
    let hz = size[1].abs() * 0.5;
    let mut m = Mesh3d::default();
    m.push_quad_uv(
        v3(-hx, 0.0, -hz),
        v3(-hx, 0.0, hz),
        v3(hx, 0.0, hz),
        v3(hx, 0.0, -hz),
        [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
        color,
    );
    m
}

/// Piso quadriculado padrão do preview (não faz parte da cena).
pub fn ground_grid_mesh(half_tiles: i32, tile: f32, y: f32) -> Mesh3d {
    let mut m = Mesh3d::default();
    let dark = [0.15, 0.16, 0.17, 1.0];
    let light = [0.20, 0.21, 0.22, 1.0];
    for iz in -half_tiles..half_tiles {
        for ix in -half_tiles..half_tiles {
            let x0 = ix as f32 * tile;
            let z0 = iz as f32 * tile;
            let x1 = x0 + tile;
            let z1 = z0 + tile;
            let color = if (ix + iz).rem_euclid(2) == 0 {
                dark
            } else {
                light
            };
            m.push_quad(
                v3(x0, y, z0),
                v3(x0, y, z1),
                v3(x1, y, z1),
                v3(x1, y, z0),
                color,
            );
        }
    }
    m
}

/// Esfera centrada na origem.
pub fn sphere_mesh(radius: f32, color: [f32; 4], segs: usize, rings: usize) -> Mesh3d {
    let segs = segs.max(3);
    let rings = rings.max(2);
    let r = radius.abs();
    let mut verts: Vec<Vertex3d> = Vec::with_capacity((rings + 1) * (segs + 1));
    for i in 0..=rings {
        let phi = -FRAC_PI_2 + PI * (i as f32 / rings as f32);
        let (sp, cp) = phi.sin_cos();
        for j in 0..=segs {
            let theta = TAU * (j as f32 / segs as f32);
            let (st, ct) = theta.sin_cos();
            let n = v3(cp * ct, sp, cp * st);
            verts.push(Vertex3d {
                pos: n * r,
                normal: n,
                color,
                uv: [j as f32 / segs as f32, i as f32 / rings as f32],
            });
        }
    }
    let mut m = Mesh3d::default();
    let row = segs + 1;
    for i in 0..rings {
        for j in 0..segs {
            let a = verts[i * row + j];
            let b = verts[i * row + j + 1];
            let c = verts[(i + 1) * row + j];
            let d = verts[(i + 1) * row + j + 1];
            m.tris.push([a, c, b]);
            m.tris.push([b, c, d]);
        }
    }
    m
}

/// Cápsula vertical centrada na origem, `height` é a altura total (inclui as calotas).
pub fn capsule_mesh(
    radius: f32,
    height: f32,
    color: [f32; 4],
    segs: usize,
    cap_rings: usize,
) -> Mesh3d {
    let segs = segs.max(3);
    let cap_rings = cap_rings.max(1);
    let r = radius.abs();
    let h = height.abs().max(2.0 * r);
    let half = (h * 0.5 - r).max(0.0);
    let total_stacks = 2 * cap_rings + 1;
    let mut verts: Vec<Vertex3d> = Vec::with_capacity((total_stacks + 1) * (segs + 1));
    for s in 0..=total_stacks {
        let (y, ring_r, n_r, ny) = if s <= cap_rings {
            let phi = -FRAC_PI_2 + FRAC_PI_2 * (s as f32 / cap_rings as f32);
            let (sp, cp) = phi.sin_cos();
            (-half + r * sp, r * cp, cp, sp)
        } else {
            let phi = FRAC_PI_2 * ((s - cap_rings - 1) as f32 / cap_rings as f32);
            let (sp, cp) = phi.sin_cos();
            (half + r * sp, r * cp, cp, sp)
        };
        for j in 0..=segs {
            let theta = TAU * (j as f32 / segs as f32);
            let (st, ct) = theta.sin_cos();
            let n = v3(n_r * ct, ny, n_r * st);
            let nl = n.len();
            let normal = if nl > 1e-9 {
                n * (1.0 / nl)
            } else {
                v3(0.0, 1.0, 0.0)
            };
            verts.push(Vertex3d {
                pos: v3(ring_r * ct, y, ring_r * st),
                normal,
                color,
                uv: [j as f32 / segs as f32, s as f32 / total_stacks as f32],
            });
        }
    }
    let mut m = Mesh3d::default();
    let row = segs + 1;
    for i in 0..total_stacks {
        for j in 0..segs {
            let a = verts[i * row + j];
            let b = verts[i * row + j + 1];
            let c = verts[(i + 1) * row + j];
            let d = verts[(i + 1) * row + j + 1];
            m.tris.push([a, c, b]);
            m.tris.push([b, c, d]);
        }
    }
    m
}

/// Malha de uma primitiva da cena (centrada na origem do nó).
pub fn primitive_mesh(prim: &PrimitiveDef, color: [f32; 4]) -> Mesh3d {
    match prim {
        PrimitiveDef::Box { size } => box_mesh(*size, color),
        PrimitiveDef::Sphere { radius } => sphere_mesh(*radius, color, 16, 10),
        PrimitiveDef::Plane { size } => plane_mesh(*size, color),
        PrimitiveDef::Capsule { radius, height } => capsule_mesh(*radius, *height, color, 16, 4),
    }
}

fn parse_vec3(v: &Value, default: V3) -> V3 {
    let Some(a) = v.as_array() else {
        return default;
    };
    if a.len() < 3 {
        return default;
    }
    v3(
        a[0].as_f64().unwrap_or(default.x as f64) as f32,
        a[1].as_f64().unwrap_or(default.y as f64) as f32,
        a[2].as_f64().unwrap_or(default.z as f64) as f32,
    )
}

fn parse_color(v: &Value, default: [f32; 4]) -> [f32; 4] {
    let Some(a) = v.as_array() else {
        return default;
    };
    if a.len() < 3 {
        return default;
    }
    [
        a[0].as_f64().unwrap_or(default[0] as f64) as f32,
        a[1].as_f64().unwrap_or(default[1] as f64) as f32,
        a[2].as_f64().unwrap_or(default[2] as f64) as f32,
        a.get(3).and_then(|x| x.as_f64()).unwrap_or(1.0) as f32,
    ]
}

fn tmodel_matrix(loc: V3, rot_deg: V3, scale: V3) -> M4 {
    let (sx, cx) = rot_deg.x.to_radians().sin_cos();
    let (sy, cy) = rot_deg.y.to_radians().sin_cos();
    let (sz, cz) = rot_deg.z.to_radians().sin_cos();
    let r = [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ];
    let mut m = M4::identity();
    let sc = [scale.x, scale.y, scale.z];
    for row in 0..3 {
        for col in 0..3 {
            m.m[row * 4 + col] = r[row][col] * sc[col];
        }
    }
    m.m[3] = loc.x;
    m.m[7] = loc.y;
    m.m[11] = loc.z;
    m
}

fn load_tmodel_mesh(path: &Path) -> Result<Mesh3d, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("não consegui ler {}: {e}", path.display()))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("tmodel inválido: {e}"))?;
    if let Some(fmt) = doc["format"].as_str() {
        if fmt != "techne.tmodel" {
            return Err(format!("formato inesperado no tmodel: {fmt}"));
        }
    }
    let mut out = Mesh3d::default();
    let default_color = [0.62, 0.64, 0.68, 1.0];
    if let Some(objects) = doc["objects"].as_array() {
        for obj in objects {
            if !obj["visible"].as_bool().unwrap_or(true) {
                continue;
            }
            let Some(verts_json) = obj["verts"].as_array() else {
                continue;
            };
            let verts: Vec<V3> = verts_json
                .iter()
                .map(|v| parse_vec3(v, v3(0.0, 0.0, 0.0)))
                .collect();
            if verts.len() < 3 {
                continue;
            }
            let loc = parse_vec3(&obj["location"], v3(0.0, 0.0, 0.0));
            let rot = parse_vec3(&obj["rotation"], v3(0.0, 0.0, 0.0));
            let scale = parse_vec3(&obj["scale"], v3(1.0, 1.0, 1.0));
            let m = tmodel_matrix(loc, rot, scale);
            let color = parse_color(&obj["color"], default_color);
            let world: Vec<V3> = verts.iter().map(|v| m.point(*v)).collect();
            if let Some(faces) = obj["faces"].as_array() {
                for face in faces {
                    let Some(idx) = face.as_array() else { continue };
                    let id: Vec<usize> = idx
                        .iter()
                        .filter_map(|i| i.as_u64().map(|u| u as usize))
                        .collect();
                    if id.len() < 3 {
                        continue;
                    }
                    the_fan(&mut out, &world, &id, color);
                }
            }
        }
    }
    Ok(out)
}

/// UV planar por eixo dominante (triplanar), em metros: o `.tmodel` não
/// guarda UV e a textura repetível assenta sem esticar demais.
fn planar_uv(p: V3, n: V3) -> [f32; 2] {
    let ax = n.x.abs();
    let ay = n.y.abs();
    let az = n.z.abs();
    if ax >= ay && ax >= az {
        [p.z, p.y]
    } else if ay >= ax && ay >= az {
        [p.x, p.z]
    } else {
        [p.x, p.y]
    }
}

fn the_fan(out: &mut Mesh3d, pos: &[V3], id: &[usize], color: [f32; 4]) {
    if id.iter().any(|i| *i >= pos.len()) {
        return;
    }
    let a = pos[id[0]];
    for k in 1..id.len() - 1 {
        let b = pos[id[k]];
        let c = pos[id[k + 1]];
        let n = (b - a).cross(c - a);
        let nl = n.len();
        if nl < 1e-9 {
            continue;
        }
        let n = n * (1.0 / nl);
        out.push_flat_uv(
            a,
            b,
            c,
            [planar_uv(a, n), planar_uv(b, n), planar_uv(c, n)],
            color,
        );
    }
}

fn load_glb_mesh(path: &Path) -> Result<Mesh3d, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("não consegui ler {}: {e}", path.display()))?;
    let glb = Glb::parse(&bytes, |_, _| None)
        .ok_or_else(|| format!("glb inválido: {}", path.display()))?;
    let world = glb.pose(None, 0.0);
    let mut out = Mesh3d::default();
    for (ni, node) in glb.nodes.iter().enumerate() {
        let Some(mesh_idx) = node.mesh else { continue };
        let xform = world.get(ni).copied().unwrap_or_else(M4::identity);
        for prim in glb.prims.iter().filter(|p| p.mesh == mesh_idx) {
            let color = [prim.color[0], prim.color[1], prim.color[2], 1.0];
            for tri in prim.idx.as_chunks::<3>().0 {
                let mut verts = [Vertex3d {
                    pos: v3(0.0, 0.0, 0.0),
                    normal: v3(0.0, 1.0, 0.0),
                    color,
                    uv: [0.0, 0.0],
                }; 3];
                let mut valid = true;
                for (k, &ii) in tri.iter().enumerate() {
                    let i = ii as usize;
                    let (Some(&p), Some(&n)) = (prim.pos.get(i), prim.nrm.get(i)) else {
                        valid = false;
                        break;
                    };
                    let nw = xform.dir(n);
                    let nl = nw.len();
                    let cor = match prim.vcol.get(i) {
                        Some(vc) => [
                            color[0] * vc[0],
                            color[1] * vc[1],
                            color[2] * vc[2],
                            color[3] * vc[3],
                        ],
                        None => color,
                    };
                    verts[k] = Vertex3d {
                        pos: xform.point(p),
                        normal: if nl > 1e-9 {
                            nw * (1.0 / nl)
                        } else {
                            v3(0.0, 1.0, 0.0)
                        },
                        color: cor,
                        uv: prim.uv.get(i).copied().unwrap_or([0.0, 0.0]),
                    };
                }
                if valid {
                    out.tris.push(verts);
                }
            }
        }
    }
    Ok(out)
}

/// Lê uma malha `.glb` ou `.tmodel` do disco.
pub fn load_mesh(path: &Path) -> Result<Mesh3d, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "glb" => load_glb_mesh(path),
        "tmodel" => load_tmodel_mesh(path),
        other => Err(format!(
            "extensão de malha não suportada: .{other} ({})",
            path.display()
        )),
    }
}

/// Resolve um caminho relativo (raiz do projeto ou `assets_dir`) e lê a malha.
pub fn load_mesh_resolved(root: &Path, assets_dir: &str, rel: &str) -> Result<Mesh3d, String> {
    let path = resolve_existing(root, assets_dir, rel)
        .ok_or_else(|| format!("malha não encontrada: {rel}"))?;
    load_mesh(&path)
}
