//! Preview software da cena 3D: um quadro RGBA em CPU, sem janela, sem GPU.
//!
//! Rasterizador de triângulos com z-buffer, corte no plano próximo, luz
//! direcional simples e piso quadriculado + eixos. Desenha primitivas, malhas
//! `.glb`/`.tmodel` referenciadas pelos nós e uma cápsula/caixa de depuração
//! para corpos sem malha (o personagem aparece em laranja).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use super::cena::{CollisionShape, NodeKind, PrimitiveDef};
use super::gltf::Tex;
use super::material::Material;
use super::math::{v3, M4, V3};
use super::mesh3d::{self, Mesh3d};
use super::project::resolve_existing;
use super::world::{Shape, World};
use super::Frame;

const SKY_TOP: [f32; 3] = [0.30, 0.43, 0.58];
const SKY_BOTTOM: [f32; 3] = [0.72, 0.78, 0.84];

fn default_color(kind: NodeKind) -> [f32; 4] {
    match kind {
        NodeKind::CharacterBody => [0.86, 0.47, 0.20, 1.0],
        NodeKind::RigidBody => [0.32, 0.52, 0.82, 1.0],
        NodeKind::StaticBody | NodeKind::CollisionShape => [0.44, 0.46, 0.48, 1.0],
        _ => [0.72, 0.73, 0.76, 1.0],
    }
}

fn material_color(mat: Option<&Material>, fallback: [f32; 4]) -> [f32; 4] {
    match mat {
        Some(m) => [
            (m.albedo[0] + m.emission[0] * 0.6).clamp(0.0, 1.5),
            (m.albedo[1] + m.emission[1] * 0.6).clamp(0.0, 1.5),
            (m.albedo[2] + m.emission[2] * 0.6).clamp(0.0, 1.5),
            m.albedo[3].clamp(0.0, 1.0),
        ],
        None => fallback,
    }
}

fn shape_debug_mesh(shape: Shape, color: [f32; 4]) -> Mesh3d {
    match shape {
        Shape::Box { half } => mesh3d::box_mesh([half.x * 2.0, half.y * 2.0, half.z * 2.0], color),
        Shape::Sphere { radius } => mesh3d::sphere_mesh(radius, color, 14, 8),
        Shape::Capsule { radius, height } => mesh3d::capsule_mesh(radius, height, color, 14, 3),
    }
}

fn node_visibility(world: &World) -> Vec<bool> {
    let by_id: HashMap<&str, usize> = world
        .nodes
        .iter()
        .enumerate()
        .map(|(i, s)| (s.node.id.as_str(), i))
        .collect();
    world
        .nodes
        .iter()
        .enumerate()
        .map(|(i, _)| {
            let mut cur = Some(i);
            let mut steps = 0usize;
            while let Some(idx) = cur {
                let node = &world.nodes[idx].node;
                if !node.visible {
                    return false;
                }
                steps += 1;
                if steps > world.nodes.len() {
                    return false;
                }
                cur = node.parent.as_deref().and_then(|p| by_id.get(p).copied());
            }
            true
        })
        .collect()
}

fn primitive_lift(prim: &PrimitiveDef) -> f32 {
    match prim {
        PrimitiveDef::Box { size } => size[1].abs() * 0.5,
        PrimitiveDef::Sphere { radius } => radius.abs(),
        PrimitiveDef::Capsule { height, .. } => height.abs() * 0.5,
        PrimitiveDef::Plane { .. } => 0.0,
    }
}

struct DrawCall {
    mesh: Mesh3d,
    tex: Option<Arc<Tex>>,
}

struct TextureCache<'a> {
    root: &'a Path,
    assets_dir: &'a str,
    loaded: HashMap<String, Option<Arc<Tex>>>,
}

impl<'a> TextureCache<'a> {
    fn new(world: &'a World) -> TextureCache<'a> {
        TextureCache {
            root: &world.root,
            assets_dir: &world.project.assets_dir,
            loaded: HashMap::new(),
        }
    }

    fn get(&mut self, rel: &str) -> Option<Arc<Tex>> {
        if let Some(hit) = self.loaded.get(rel) {
            return hit.clone();
        }
        let tex = resolve_existing(self.root, self.assets_dir, rel)
            .and_then(|path| load_preview_texture(&path));
        self.loaded.insert(rel.to_string(), tex.clone());
        tex
    }
}

/// Decodifica a textura para o preview: sRGB 0..1 (o preview compõe direto
/// em sRGB, como as cores dos materiais).
fn load_preview_texture(path: &Path) -> Option<Arc<Tex>> {
    let img = image::open(path).ok()?.to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 {
        return None;
    }
    let mut px = Vec::with_capacity(w * h);
    for p in img.pixels() {
        px.push([
            p[0] as f32 / 255.0,
            p[1] as f32 / 255.0,
            p[2] as f32 / 255.0,
            p[3] as f32 / 255.0,
        ]);
    }
    Some(Arc::new(Tex { w, h, px }))
}

fn collect_draws(world: &World) -> Vec<DrawCall> {
    let mut draws: Vec<DrawCall> = Vec::new();
    let mut textures = TextureCache::new(world);
    let mut push = |mesh: Mesh3d, tex: Option<Arc<Tex>>| {
        if !mesh.is_empty() {
            draws.push(DrawCall { mesh, tex });
        }
    };

    // piso padrão e eixos do mundo
    push(mesh3d::ground_grid_mesh(8, 2.5, -0.02), None);
    let axis_len = 1.6f32;
    let axis_thick = 0.035f32;
    let axes = [
        (
            [axis_len, axis_thick, axis_thick],
            v3(axis_len * 0.5, 0.01, 0.0),
            [0.90, 0.16, 0.12, 1.0],
        ),
        (
            [axis_thick, axis_len, axis_thick],
            v3(0.0, axis_len * 0.5, 0.0),
            [0.16, 0.82, 0.24, 1.0],
        ),
        (
            [axis_thick, axis_thick, axis_len],
            v3(0.0, 0.01, axis_len * 0.5),
            [0.18, 0.36, 0.92, 1.0],
        ),
    ];
    for (size, at, color) in axes {
        let m = M4::trs(at, [0.0, 0.0, 0.0, 1.0], v3(1.0, 1.0, 1.0));
        push(mesh3d::box_mesh(size, color).transformed(&m), None);
    }

    let visible = node_visibility(world);
    for (idx, state) in world.nodes.iter().enumerate() {
        if !visible[idx] {
            continue;
        }
        let kind = state.node.kind;
        let mut drew = false;
        let mat_tex = state
            .material
            .as_ref()
            .and_then(|m| m.albedo_texture.as_deref())
            .and_then(|rel| textures.get(rel));

        if let Some(mesh) = state.mesh.and_then(|mi| world.meshes.get(mi)) {
            let mut wm = mesh.transformed(&state.world);
            if let Some(mat) = &state.material {
                wm = wm.tinted(material_color(Some(mat), [1.0; 4]));
            }
            if !wm.tris.is_empty() {
                push(wm, mat_tex.clone());
                drew = true;
            }
        }

        if let Some(prim) = state.node.primitive.as_ref().filter(|_| !drew) {
            let color = material_color(state.material.as_ref(), default_color(kind));
            let lift_y = if kind == NodeKind::CharacterBody {
                primitive_lift(prim)
            } else {
                0.0
            };
            let xform = if lift_y != 0.0 {
                let lift = M4::trs(
                    v3(0.0, lift_y, 0.0),
                    [0.0, 0.0, 0.0, 1.0],
                    v3(1.0, 1.0, 1.0),
                );
                state.world.mul(&lift)
            } else {
                state.world
            };
            push(
                mesh3d::primitive_mesh(prim, color).transformed(&xform),
                mat_tex.clone(),
            );
            drew = true;
        }

        if !drew && kind == NodeKind::CharacterBody {
            let color = material_color(state.material.as_ref(), default_color(kind));
            let col = state.node.collision.as_ref();
            let is_box = matches!(col.map(|c| c.shape), Some(CollisionShape::Box));
            let (local_mesh, lift_y) = if is_box {
                let sz = col.map(|c| c.box_size()).unwrap_or([0.7, 1.8, 0.7]);
                (mesh3d::box_mesh(sz, color), sz[1] * 0.5)
            } else {
                let (r, h) = match (&world.character, col) {
                    (Some(c), _) if c.node == idx => (c.radius, c.height),
                    (_, Some(c)) => {
                        let r = c.radius_value().max(0.01);
                        (r, c.height_value().max(2.0 * r))
                    }
                    _ => (0.35, 1.8),
                };
                (mesh3d::capsule_mesh(r, h, color, 14, 3), h * 0.5)
            };
            let lift = M4::trs(
                v3(0.0, lift_y, 0.0),
                [0.0, 0.0, 0.0, 1.0],
                v3(1.0, 1.0, 1.0),
            );
            push(local_mesh.transformed(&state.world.mul(&lift)), None);
            drew = true;
        }

        if !drew {
            let color = default_color(kind);
            match kind {
                NodeKind::RigidBody => {
                    if let Some(rb) = world.rigid_bodies.iter().find(|r| r.node == idx) {
                        let m = M4::trs(rb.pos, [0.0, 0.0, 0.0, 1.0], v3(1.0, 1.0, 1.0));
                        push(shape_debug_mesh(rb.shape, color).transformed(&m), None);
                    }
                }
                NodeKind::StaticBody | NodeKind::CollisionShape => {
                    if let Some(c) = world.static_colliders.iter().find(|c| c.node == idx) {
                        let m = M4::trs(c.center, [0.0, 0.0, 0.0, 1.0], v3(1.0, 1.0, 1.0));
                        push(shape_debug_mesh(c.shape, color).transformed(&m), None);
                    }
                }
                _ => {}
            }
        }
    }
    draws
}

#[derive(Clone, Copy)]
struct ClipVert {
    world: V3,
    normal: V3,
    color: [f32; 4],
    uv: [f32; 2],
}

fn near_dist(v: &ClipVert, view: &M4, near: f32) -> f32 {
    -view.point(v.world).z - near
}

fn lerp_clip(a: ClipVert, b: ClipVert, t: f32) -> ClipVert {
    let n = (a.normal + (b.normal - a.normal) * t).norm();
    ClipVert {
        world: a.world + (b.world - a.world) * t,
        normal: if n.len() > 1e-6 { n } else { a.normal },
        color: [
            a.color[0] + (b.color[0] - a.color[0]) * t,
            a.color[1] + (b.color[1] - a.color[1]) * t,
            a.color[2] + (b.color[2] - a.color[2]) * t,
            a.color[3] + (b.color[3] - a.color[3]) * t,
        ],
        uv: [
            a.uv[0] + (b.uv[0] - a.uv[0]) * t,
            a.uv[1] + (b.uv[1] - a.uv[1]) * t,
        ],
    }
}

fn clip_near(poly: &[ClipVert], view: &M4, near: f32) -> Vec<ClipVert> {
    let mut out: Vec<ClipVert> = Vec::with_capacity(poly.len() + 1);
    if poly.is_empty() {
        return out;
    }
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let da = near_dist(&a, view, near);
        let db = near_dist(&b, view, near);
        let ia = da >= 0.0;
        let ib = db >= 0.0;
        if ia && ib {
            out.push(b);
        } else if ia && !ib {
            out.push(lerp_clip(a, b, da / (da - db)));
        } else if !ia && ib {
            let t = da / (da - db);
            out.push(lerp_clip(a, b, t));
            out.push(b);
        }
    }
    out
}

#[derive(Clone, Copy)]
struct ScreenVert {
    x: f32,
    y: f32,
    depth: f32,
    normal: V3,
    color: [f32; 4],
    uv: [f32; 2],
}

fn project_vert(v: &ClipVert, view: &M4, proj: &M4, w: usize, h: usize) -> Option<ScreenVert> {
    let vp = view.point(v.world);
    let clip = proj.point4(vp);
    let cw = clip[3];
    if cw.abs() < 1e-7 {
        return None;
    }
    let ndc_x = clip[0] / cw;
    let ndc_y = clip[1] / cw;
    let ndc_z = clip[2] / cw;
    Some(ScreenVert {
        x: (ndc_x * 0.5 + 0.5) * w as f32,
        y: (1.0 - (ndc_y * 0.5 + 0.5)) * h as f32,
        depth: ndc_z,
        normal: v.normal,
        color: v.color,
        uv: v.uv,
    })
}

struct Canvas {
    w: usize,
    h: usize,
    pixels: Vec<u8>,
    zbuf: Vec<f32>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Canvas {
        let mut pixels = vec![0u8; w * h * 4];
        for y in 0..h {
            let t = if h > 1 {
                y as f32 / (h - 1) as f32
            } else {
                0.0
            };
            for x in 0..w {
                let i = (y * w + x) * 4;
                for k in 0..3 {
                    let c = SKY_TOP[k] + (SKY_BOTTOM[k] - SKY_TOP[k]) * t;
                    pixels[i + k] = (c.clamp(0.0, 1.0) * 255.0) as u8;
                }
                pixels[i + 3] = 255;
            }
        }
        Canvas {
            w,
            h,
            pixels,
            zbuf: vec![f32::INFINITY; w * h],
        }
    }

    fn draw_triangle(
        &mut self,
        a: ScreenVert,
        b: ScreenVert,
        c: ScreenVert,
        light_dir: V3,
        light_color: [f32; 3],
        tex: Option<&Tex>,
    ) {
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if !area.is_finite() || area.abs() < 1e-6 {
            return;
        }
        let min_x = a.x.min(b.x).min(c.x).floor();
        let max_x = a.x.max(b.x).max(c.x).ceil();
        let min_y = a.y.min(b.y).min(c.y).floor();
        let max_y = a.y.max(b.y).max(c.y).ceil();
        if max_x < 0.0 || max_y < 0.0 || min_x >= self.w as f32 || min_y >= self.h as f32 {
            return;
        }
        let x0 = min_x.max(0.0) as usize;
        let x1 = (max_x as usize).min(self.w.saturating_sub(1));
        let y0 = min_y.max(0.0) as usize;
        let y1 = (max_y as usize).min(self.h.saturating_sub(1));
        if x0 > x1 || y0 > y1 {
            return;
        }
        let inv_area = 1.0 / area;
        for y in y0..=y1 {
            let py = y as f32 + 0.5;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let w0 = ((b.x - px) * (c.y - py) - (b.y - py) * (c.x - px)) * inv_area;
                let w1 = ((c.x - px) * (a.y - py) - (c.y - py) * (a.x - px)) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }
                let depth = w0 * a.depth + w1 * b.depth + w2 * c.depth;
                let idx = y * self.w + x;
                if depth >= self.zbuf[idx] {
                    continue;
                }
                let n = a.normal * w0 + b.normal * w1 + c.normal * w2;
                let nl = n.len();
                let n = if nl > 1e-6 {
                    n * (1.0 / nl)
                } else {
                    v3(0.0, 1.0, 0.0)
                };
                let diffuse = n.dot(light_dir).abs();
                let shade = 0.30 + 0.78 * diffuse;
                let mut cr = a.color[0] * w0 + b.color[0] * w1 + c.color[0] * w2;
                let mut cg = a.color[1] * w0 + b.color[1] * w1 + c.color[1] * w2;
                let mut cb = a.color[2] * w0 + b.color[2] * w1 + c.color[2] * w2;
                if let Some(tex) = tex {
                    let u = a.uv[0] * w0 + b.uv[0] * w1 + c.uv[0] * w2;
                    let v = a.uv[1] * w0 + b.uv[1] * w1 + c.uv[1] * w2;
                    let t = tex.sample_bilinear(u, v);
                    cr *= t[0];
                    cg *= t[1];
                    cb *= t[2];
                }
                let p = idx * 4;
                self.pixels[p] = ((cr * light_color[0] * shade).clamp(0.0, 1.0) * 255.0) as u8;
                self.pixels[p + 1] = ((cg * light_color[1] * shade).clamp(0.0, 1.0) * 255.0) as u8;
                self.pixels[p + 2] = ((cb * light_color[2] * shade).clamp(0.0, 1.0) * 255.0) as u8;
                self.pixels[p + 3] = 255;
                self.zbuf[idx] = depth;
            }
        }
    }
}

fn light_rig(world: &World) -> (V3, [f32; 3]) {
    let visible = node_visibility(world);
    for (idx, state) in world.nodes.iter().enumerate() {
        if state.node.kind == NodeKind::DirectionalLight && visible[idx] {
            let travel = state.world.dir(v3(0.0, 0.0, -1.0));
            let l = travel.len();
            let to_light = if l > 1e-6 {
                -(travel * (1.0 / l))
            } else {
                v3(0.45, 0.82, 0.36).norm()
            };
            let color = match &state.node.light {
                Some(l) => [
                    (l.color[0] * l.energy).clamp(0.2, 1.5),
                    (l.color[1] * l.energy).clamp(0.2, 1.5),
                    (l.color[2] * l.energy).clamp(0.2, 1.5),
                ],
                None => [1.0, 1.0, 1.0],
            };
            return (to_light, color);
        }
    }
    (v3(0.45, 0.82, 0.36).norm(), [1.0, 1.0, 1.0])
}

/// Renderiza um quadro RGBA da cena 3D num rasterizador CPU com z-buffer.
pub fn render_preview(world: &World, w: usize, h: usize) -> Frame {
    let w = w.max(1);
    let h = h.max(1);
    let mut canvas = Canvas::new(w, h);
    let cam = world.camera();
    let view = cam.view();
    let proj = cam.projection(w as f32 / h as f32);
    let near = cam.near.max(0.001);
    let (light_dir, light_color) = light_rig(world);
    let draws = collect_draws(world);

    for draw in &draws {
        let tex = draw.tex.as_deref();
        for tri in &draw.mesh.tris {
            let poly = [
                ClipVert {
                    world: tri[0].pos,
                    normal: tri[0].normal,
                    color: tri[0].color,
                    uv: tri[0].uv,
                },
                ClipVert {
                    world: tri[1].pos,
                    normal: tri[1].normal,
                    color: tri[1].color,
                    uv: tri[1].uv,
                },
                ClipVert {
                    world: tri[2].pos,
                    normal: tri[2].normal,
                    color: tri[2].color,
                    uv: tri[2].uv,
                },
            ];
            let clipped = clip_near(&poly, &view, near);
            if clipped.len() < 3 {
                continue;
            }
            let first = clipped[0];
            for pair in clipped[1..].windows(2) {
                let (Some(a), Some(b), Some(c)) = (
                    project_vert(&first, &view, &proj, w, h),
                    project_vert(&pair[0], &view, &proj, w, h),
                    project_vert(&pair[1], &view, &proj, w, h),
                ) else {
                    continue;
                };
                canvas.draw_triangle(a, b, c, light_dir, light_color, tex);
            }
        }
    }

    Frame {
        w,
        h,
        rgba: canvas.pixels,
    }
}

/// Atalho: preview da cena carregada em `World`.
pub fn preview_frame(world: &World, w: usize, h: usize) -> Frame {
    render_preview(world, w, h)
}
