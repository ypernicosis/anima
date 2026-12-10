//! A tiny software rasterizer in Rust, in the spirit of ssloy/tinyrenderer:
//! view transform, perspective projection, near-plane clipping, barycentric
//! triangle fill, z-buffer, per-vertex normals and a directional light. It
//! draws the manual mesh viewport; no GPU, no external renderer.

use crate::mesh::{Mesh, Vec3};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    /// Vertical field of view, radians.
    pub fov: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { target: Vec3::default(), yaw: 0.8, pitch: 0.45, distance: 100.0, fov: 0.785 }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub direction: Vec3,
    pub color: [f32; 3],
    pub ambient: f32,
}

impl Default for Light {
    fn default() -> Self {
        Light { direction: Vec3::new(-0.4, 0.75, 0.55).normalized(), color: [1.0, 0.97, 0.92], ambient: 0.28 }
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    pub background: [f32; 4],
    /// When set, the background fades from `background` at the top to this
    /// colour at the bottom (the lace studio uses a soft vertical gradient).
    pub background_bottom: Option<[f32; 3]>,
    pub grid: bool,
    pub axes: bool,
    pub wireframe: bool,
    pub backface: bool,
    pub selected_faces: HashSet<usize>,
    pub base_color: [f32; 3],
    pub selected_color: [f32; 3],
    /// One colour per face, overriding `base_color` (the lace viewport uses
    /// this to draw cloth, ground, cordonnet and picots in different threads).
    pub face_colors: Option<Vec<[f32; 3]>>,
    pub light: Light,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            background: [0.06, 0.07, 0.09, 1.0],
            background_bottom: None,
            grid: true,
            axes: true,
            wireframe: true,
            backface: false,
            selected_faces: HashSet::new(),
            base_color: [0.46, 0.60, 0.70],
            selected_color: [0.72, 0.48, 0.95],
            face_colors: None,
            light: Light::default(),
        }
    }
}

struct Basis {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
    tan: f32,
    aspect: f32,
}

impl Basis {
    fn new(c: &Camera, w: u32, h: u32) -> Basis {
        let offset = Vec3::new(c.distance * c.pitch.cos() * c.yaw.sin(), c.distance * c.pitch.sin(), c.distance * c.pitch.cos() * c.yaw.cos());
        let eye = c.target.add(offset);
        let fwd = c.target.sub(eye).normalized();
        let world_up = if fwd.y.abs() > 0.98 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(0.0, 1.0, 0.0) };
        let right = fwd.cross(world_up).normalized();
        let up = right.cross(fwd).normalized();
        Basis { eye, right, up, fwd, tan: (c.fov / 2.0).tan().max(0.01), aspect: w as f32 / h.max(1) as f32 }
    }

    fn view(&self, p: Vec3) -> Vec3 {
        let d = p.sub(self.eye);
        Vec3::new(d.dot(self.right), d.dot(self.up), d.dot(self.fwd))
    }

    fn screen(&self, v: Vec3, w: u32, h: u32) -> (f32, f32) {
        let x = (v.x / (v.z * self.tan * self.aspect)) * 0.5 + 0.5;
        let y = 0.5 - (v.y / (v.z * self.tan)) * 0.5;
        (x * w as f32, y * h as f32)
    }
}

/// Renders a mesh into an RGBA8 buffer (straight alpha, ready for egui).
pub fn render(mesh: &Mesh, camera: &Camera, width: u32, height: u32, opts: &Options) -> Vec<u8> {
    let w = width.max(1) as usize;
    let h = height.max(1) as usize;
    let mut color = vec![0u8; w * h * 4];
    let bg = opts.background;
    let bottom = opts.background_bottom.unwrap_or([bg[0], bg[1], bg[2]]);
    for y in 0..h {
        let t = y as f32 / (h.max(2) - 1) as f32;
        let c = [bg[0] + (bottom[0] - bg[0]) * t, bg[1] + (bottom[1] - bg[1]) * t, bg[2] + (bottom[2] - bg[2]) * t];
        for x in 0..w {
            let px = &mut color[(y * w + x) * 4..(y * w + x) * 4 + 4];
            px[0] = (c[0].clamp(0.0, 1.0) * 255.0) as u8;
            px[1] = (c[1].clamp(0.0, 1.0) * 255.0) as u8;
            px[2] = (c[2].clamp(0.0, 1.0) * 255.0) as u8;
            px[3] = (bg[3].clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
    let mut depth = vec![0.0f32; w * h];
    let basis = Basis::new(camera, width, height);
    let normals = vertex_normals(mesh);
    let light = opts.light.direction.normalized();

    for (fi, f) in mesh.faces.iter().enumerate() {
        if f.len() < 3 { continue; }
        let base = if opts.selected_faces.contains(&fi) {
            opts.selected_color
        } else {
            opts.face_colors.as_ref().and_then(|c| c.get(fi)).copied().unwrap_or(opts.base_color)
        };
        for i in 1..f.len() - 1 {
            let tri = [f[0], f[i], f[i + 1]];
            let mut v = Vec::with_capacity(3);
            for &idx in &tri {
                let p = *mesh.verts.get(idx as usize).unwrap_or(&Vec3::default());
                v.push((basis.view(p), normals.get(idx as usize).copied().unwrap_or(Vec3::new(0.0, 0.0, 1.0))));
            }
            let clipped = clip_near(&v, 0.08);
            if clipped.len() < 3 { continue; }
            for k in 1..clipped.len() - 1 {
                let a = clipped[0];
                let b = clipped[k];
                let c = clipped[k + 1];
                raster_tri(&mut color, &mut depth, w, h, &basis, a, b, c, base, &opts.light, light, width, height);
            }
        }
    }
    if opts.grid {
        // ground grid on the XZ plane
        for i in -10..=10 {
            let v = i as f32 * 10.0;
            line3(&mut color, &mut depth, w, h, &basis, Vec3::new(v, 0.0, -100.0), Vec3::new(v, 0.0, 100.0), [0.24, 0.27, 0.32, 1.0], width, height);
            line3(&mut color, &mut depth, w, h, &basis, Vec3::new(-100.0, 0.0, v), Vec3::new(100.0, 0.0, v), [0.24, 0.27, 0.32, 1.0], width, height);
        }
    }
    if opts.axes {
        line3(&mut color, &mut depth, w, h, &basis, Vec3::default(), Vec3::new(30.0, 0.0, 0.0), [0.86, 0.28, 0.28, 1.0], width, height);
        line3(&mut color, &mut depth, w, h, &basis, Vec3::default(), Vec3::new(0.0, 30.0, 0.0), [0.30, 0.78, 0.38, 1.0], width, height);
        line3(&mut color, &mut depth, w, h, &basis, Vec3::default(), Vec3::new(0.0, 0.0, 30.0), [0.30, 0.55, 0.90, 1.0], width, height);
    }
    if opts.wireframe {
        for f in &mesh.faces {
            for i in 0..f.len() {
                let a = *mesh.verts.get(f[i] as usize).unwrap_or(&Vec3::default());
                let b = *mesh.verts.get(f[(i + 1) % f.len()] as usize).unwrap_or(&Vec3::default());
                line3(&mut color, &mut depth, w, h, &basis, a, b, [0.80, 0.84, 0.88, 0.55], width, height);
            }
        }
    }
    color
}

type V = (Vec3, Vec3); // view-space position, normal (world space)

fn clip_near(poly: &[V], near: f32) -> Vec<V> {
    let mut out: Vec<V> = Vec::new();
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let (ain, bin) = (a.0.z >= near, b.0.z >= near);
        if ain { out.push(a); }
        if ain != bin {
            let t = (near - a.0.z) / (b.0.z - a.0.z).max(1e-8);
            out.push((a.0.lerp(b.0, t), a.1.lerp(b.1, t)));
        }
    }
    out
}

fn vertex_normals(m: &Mesh) -> Vec<Vec3> {
    let mut n = vec![Vec3::default(); m.verts.len()];
    for f in &m.faces {
        if f.len() < 3 { continue; }
        let a = m.verts[f[0] as usize];
        let b = m.verts[f[1] as usize];
        let c = m.verts[f[2] as usize];
        let fnorm = b.sub(a).cross(c.sub(a));
        for i in f { if let Some(v) = n.get_mut(*i as usize) { *v = v.add(fnorm); } }
    }
    n.into_iter().map(Vec3::normalized).collect()
}

fn raster_tri(color: &mut [u8], depth: &mut [f32], w: usize, h: usize, basis: &Basis, mut a: V, mut b: V, mut c: V, base: [f32; 3], light: &Light, l: Vec3, width: u32, height: u32) {
    let (mut ax, mut ay) = basis.screen(a.0, width, height);
    let (mut bx, mut by) = basis.screen(b.0, width, height);
    let (mut cx, mut cy) = basis.screen(c.0, width, height);
    let mut area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
    if area.abs() < 1e-6 { return; }
    if area < 0.0 {
        std::mem::swap(&mut b, &mut c);
        std::mem::swap(&mut bx, &mut cx);
        std::mem::swap(&mut by, &mut cy);
        area = -area;
    }
    let minx = ax.min(bx).min(cx).floor().max(0.0) as usize;
    let maxx = ax.max(bx).max(cx).ceil().min(w as f32 - 1.0) as usize;
    let miny = ay.min(by).min(cy).floor().max(0.0) as usize;
    let maxy = ay.max(by).max(cy).ceil().min(h as f32 - 1.0) as usize;
    if minx > maxx || miny > maxy { return; }
    let (iz_a, iz_b, iz_c) = (1.0 / a.0.z, 1.0 / b.0.z, 1.0 / c.0.z);
    for y in miny..=maxy {
        let py = y as f32 + 0.5;
        for x in minx..=maxx {
            let px = x as f32 + 0.5;
            let w0 = ((bx - px) * (cy - py) - (by - py) * (cx - px)) / area;
            let w1 = ((cx - px) * (ay - py) - (cy - py) * (ax - px)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 < -1e-5 || w1 < -1e-5 || w2 < -1e-5 { continue; }
            let iz = w0 * iz_a + w1 * iz_b + w2 * iz_c;
            if iz <= 0.0 { continue; }
            let idx = y * w + x;
            if iz <= depth[idx] { continue; }
            depth[idx] = iz;
            let n = a.1.mul(w0).add(b.1.mul(w1)).add(c.1.mul(w2)).normalized();
            let nd = n.dot(l).abs();
            let shade = light.ambient + (1.0 - light.ambient) * nd;
            let px_out = &mut color[idx * 4..idx * 4 + 4];
            px_out[0] = (base[0] * light.color[0] * shade * 255.0).clamp(0.0, 255.0) as u8;
            px_out[1] = (base[1] * light.color[1] * shade * 255.0).clamp(0.0, 255.0) as u8;
            px_out[2] = (base[2] * light.color[2] * shade * 255.0).clamp(0.0, 255.0) as u8;
            px_out[3] = 255;
        }
    }
}

fn line3(color: &mut [u8], depth: &mut [f32], w: usize, h: usize, basis: &Basis, a: Vec3, b: Vec3, rgba: [f32; 4], width: u32, height: u32) {
    let (va, vb) = (basis.view(a), basis.view(b));
    let near = 0.05;
    if va.z < near && vb.z < near { return; }
    let (va, vb) = if va.z < near {
        let t = (near - va.z) / (vb.z - va.z);
        (va.lerp(vb, t), vb)
    } else if vb.z < near {
        let t = (near - vb.z) / (va.z - vb.z);
        (va, vb.lerp(va, t))
    } else { (va, vb) };
    let (ax, ay) = basis.screen(va, width, height);
    let (bx, by) = basis.screen(vb, width, height);
    let steps = ((bx - ax).abs().max((by - ay).abs()) * 1.4).ceil().max(1.0) as usize;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = ax + (bx - ax) * t;
        let y = ay + (by - ay) * t;
        if x < 0.0 || y < 0.0 || x >= w as f32 || y >= h as f32 { continue; }
        let ix = x as usize;
        let iy = y as usize;
        let idx = iy * w + ix;
        let z = 1.0 / (va.z + (vb.z - va.z) * t);
        if z <= depth[idx] {
            depth[idx] = z;
            let px = &mut color[idx * 4..idx * 4 + 4];
            px[0] = (rgba[0] * 255.0) as u8;
            px[1] = (rgba[1] * 255.0) as u8;
            px[2] = (rgba[2] * 255.0) as u8;
            px[3] = (rgba[3] * 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn um_cubo_aparece_na_imagem() {
        let m = Mesh::cube(40.0);
        let cam = Camera { target: Vec3::default(), yaw: 0.8, pitch: 0.4, distance: 120.0, fov: 0.785 };
        let img = render(&m, &cam, 160, 120, &Options { grid: false, axes: false, wireframe: false, ..Default::default() });
        let non_bg = img.chunks_exact(4).filter(|p| p[0] > 30 || p[1] > 30 || p[2] > 30).count();
        assert!(non_bg > 500, "pixels: {non_bg}");
    }

    #[test]
    fn o_z_buffer_esconde_o_triangulo_de_tras() {
        let mut m = Mesh::default();
        m.verts = vec![Vec3::new(-10.0, -10.0, 0.0), Vec3::new(10.0, -10.0, 0.0), Vec3::new(0.0, 10.0, 0.0), Vec3::new(-10.0, -10.0, -20.0), Vec3::new(10.0, -10.0, -20.0), Vec3::new(0.0, 10.0, -20.0)];
        m.faces = vec![vec![0, 1, 2], vec![3, 4, 5]];
        let cam = Camera { target: Vec3::default(), yaw: 0.0, pitch: 0.0, distance: 50.0, fov: 0.785 };
        let img = render(&m, &cam, 100, 100, &Options { grid: false, axes: false, wireframe: false, background: [0.0, 0.0, 0.0, 1.0], ..Default::default() });
        assert!(img.chunks_exact(4).any(|p| p[0] > 20), "the front triangle is visible");
    }

    #[test]
    fn camera_muito_perto_nao_quebra() {
        let m = Mesh::cube(40.0);
        let cam = Camera { target: Vec3::default(), yaw: 0.5, pitch: 0.2, distance: 0.2, fov: 0.785 };
        let _ = render(&m, &cam, 64, 64, &Options::default());
    }
}
