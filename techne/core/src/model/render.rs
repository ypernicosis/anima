//! The viewport renderer: a small software rasterizer for the evaluated
//! scene. It knows about world matrices, per-face materials, smooth normals,
//! the grid, the axes and a three-light studio rig. The UI draws selection
//! dots and gizmos on top with egui, using the same camera projection.

use super::bmesh::BMesh;
use motor::math::{v3, M4, V3};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub target: V3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fov: f32,
    pub ortho: bool,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { target: v3(0.0, 0.0, 0.0), yaw: 0.65, pitch: 0.38, distance: 9.0, fov: 42.0, ortho: false }
    }
}

impl Camera {
    pub fn eye(&self) -> V3 {
        let cp = self.pitch.cos();
        self.target + v3(cp * self.yaw.sin(), -cp * self.yaw.cos(), self.pitch.sin()) * self.distance.max(0.05)
    }

    /// A view matrix with **+z forward**, the convention the projection,
    /// clipping and picking below use. (`motor::M4::look_at` is OpenGL-style,
    /// with −z forward, so it cannot be used here directly.)
    pub fn view(&self) -> M4 {
        let eye = self.eye();
        let f = (self.target - eye).norm();
        let r = f.cross(v3(0.0, 0.0, 1.0)).norm();
        let u = r.cross(f).norm();
        M4 { m: [r.x, r.y, r.z, -r.dot(eye), u.x, u.y, u.z, -u.dot(eye), f.x, f.y, f.z, -f.dot(eye), 0.0, 0.0, 0.0, 1.0] }
    }

    fn aspect(&self, w: f32, h: f32) -> f32 {
        w.max(1.0) / h.max(1.0)
    }

    /// Project a world point to pixels inside `w`×`h`. `None` behind the camera.
    pub fn project(&self, p: V3, w: f32, h: f32) -> Option<[f32; 2]> {
        let v = self.view().point(p);
        if v.z <= 0.02 {
            return None;
        }
        let a = self.aspect(w, h);
        let tan = (self.fov.to_radians() * 0.5).tan().max(0.001);
        let (nx, ny) = if self.ortho {
            let hh = self.distance.max(0.05) * tan;
            (v.x / (hh * a), v.y / hh)
        } else {
            (v.x / (v.z * tan * a), v.y / (v.z * tan))
        };
        Some([(nx * 0.5 + 0.5) * w, (0.5 - ny * 0.5) * h])
    }

    /// A ray from the eye through a pixel (origin, unit direction).
    pub fn ray(&self, x: f32, y: f32, w: f32, h: f32) -> (V3, V3) {
        let a = self.aspect(w, h);
        let tan = (self.fov.to_radians() * 0.5).tan().max(0.001);
        let ndx = x / w.max(1.0) * 2.0 - 1.0;
        let ndy = 1.0 - y / h.max(1.0) * 2.0;
        let inv = self.view().inv_rigid();
        if self.ortho {
            // In an orthographic view every pixel has its own parallel ray;
            // starting them all at the eye would make picking lean.
            let hh = self.distance.max(0.05) * tan;
            let right = inv.dir(v3(1.0, 0.0, 0.0)).norm();
            let up = inv.dir(v3(0.0, 1.0, 0.0)).norm();
            let fwd = inv.dir(v3(0.0, 0.0, 1.0)).norm();
            (self.eye() + right * (ndx * hh * a) + up * (ndy * hh), fwd)
        } else {
            let dir = inv.dir(v3(ndx * a * tan, ndy * tan, 1.0)).norm();
            (self.eye(), dir)
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MeshView {
    pub verts: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
    /// Base colour per triangle.
    pub colors: Vec<[f32; 3]>,
    /// Whether a triangle uses the interpolated (smooth) normals.
    pub smooth: Vec<bool>,
    /// Per-vertex normals for smooth triangles.
    pub normals: Vec<V3>,
    pub edges: Vec<[u32; 2]>,
    pub model: M4,
    pub selected: bool,
    /// Draw the wire on top of this object.
    pub wire: bool,
}

impl MeshView {
    pub fn from_bmesh(bm: &BMesh, palette: &[[f32; 3]], selected_faces: &HashSet<usize>, selected_color: [f32; 3], model: M4) -> MeshView {
        let normals = bm.vert_normals();
        let mut out = MeshView {
            verts: bm.verts.iter().map(|v| v.co).collect(),
            tris: Vec::with_capacity(bm.faces.len() * 2),
            colors: Vec::with_capacity(bm.faces.len() * 2),
            smooth: Vec::with_capacity(bm.faces.len() * 2),
            normals,
            edges: bm.edges.iter().map(|e| [e.a, e.b]).collect(),
            model,
            selected: false,
            wire: false,
        };
        for (fi, f) in bm.faces.iter().enumerate() {
            if f.verts.len() < 3 {
                continue;
            }
            let c = if selected_faces.contains(&fi) { selected_color } else { palette.get(f.material as usize).copied().unwrap_or([0.64, 0.68, 0.74]) };
            for i in 1..f.verts.len() - 1 {
                out.tris.push([f.verts[0], f.verts[i], f.verts[i + 1]]);
                out.colors.push(c);
                out.smooth.push(f.smooth);
            }
        }
        out
    }

    pub fn empty() -> MeshView {
        MeshView { model: M4::identity(), ..Default::default() }
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Straight RGBA background. Alpha 0 leaves the frame transparent for the
    /// UI to composite over a reference picture.
    pub background: [f32; 4],
    pub grid: bool,
    pub axes: bool,
    /// Draw the wires on top of the shaded faces (the viewport's "fios").
    pub wireframe: bool,
    /// Draw only the wires: no faces are rasterised. The Blender wireframe
    /// shading, as opposed to the wire overlay.
    pub wire_only: bool,
    /// Slight transparency of unselected objects in edit mode.
    pub dim_unselected: bool,
    /// The techne theme is dark: the grid is drawn with light-on-dark values
    /// instead of the paper's ink.
    pub dark: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { background: [0.058, 0.062, 0.072, 1.0], grid: true, axes: true, wireframe: false, wire_only: false, dim_unselected: false, dark: true }
    }
}

fn norm(v: V3) -> V3 {
    if v.len() > 1e-12 {
        v.norm()
    } else {
        v3(0.0, 0.0, 1.0)
    }
}

/// Renders the views into a straight-alpha RGBA frame.
pub fn render(views: &[MeshView], cam: &Camera, w: u32, h: u32, opts: &Options) -> Vec<u8> {
    let w = w.max(1) as usize;
    let h = h.max(1) as usize;
    let bg = opts.background;
    let mut color = vec![0u8; w * h * 4];
    let ba = (bg[3].clamp(0.0, 1.0) * 255.0) as u8;
    for p in color.chunks_exact_mut(4) {
        p[0] = (bg[0].clamp(0.0, 1.0) * 255.0) as u8;
        p[1] = (bg[1].clamp(0.0, 1.0) * 255.0) as u8;
        p[2] = (bg[2].clamp(0.0, 1.0) * 255.0) as u8;
        p[3] = ba;
    }
    let mut depth = vec![0.0f32; w * h];
    let view = cam.view();
    let tan = (cam.fov.to_radians() * 0.5).tan().max(0.001);
    let aspect = w as f32 / h as f32;
    let light_key = view.dir(v3(-0.46, 0.62, 0.72).norm()).norm();
    let light_fill = view.dir(v3(0.75, -0.25, 0.28).norm()).norm();

    let screen = |v: V3| -> (f32, f32) {
        let (nx, ny) = if cam.ortho {
            let hh = cam.distance.max(0.05) * tan;
            (v.x / (hh * aspect), v.y / hh)
        } else {
            (v.x / (v.z * tan * aspect), v.y / (v.z * tan))
        };
        ((nx * 0.5 + 0.5) * w as f32, (0.5 - ny * 0.5) * h as f32)
    };

    if opts.grid {
        let ground = 0.0;
        let span = 14.0f32;
        for i in -14..=14 {
            let v = i as f32;
            let major = i % 5 == 0;
            let c = if opts.dark {
                if i == 0 {
                    [0.36, 0.38, 0.42]
                } else if major {
                    [0.20, 0.22, 0.25]
                } else {
                    [0.12, 0.13, 0.15]
                }
            } else if i == 0 {
                [0.46, 0.48, 0.51]
            } else if major {
                [0.63, 0.64, 0.64]
            } else {
                [0.78, 0.78, 0.76]
            };
            line3(&mut color, &mut depth, w, h, &view, &screen, v3(v, -span, ground), v3(v, span, ground), c, 1.0);
            line3(&mut color, &mut depth, w, h, &view, &screen, v3(-span, v, ground), v3(span, v, ground), c, 1.0);
        }
    }
    if opts.axes {
        line3(&mut color, &mut depth, w, h, &view, &screen, V3::default(), v3(2.0, 0.0, 0.0), [0.82, 0.26, 0.26], 1.0);
        line3(&mut color, &mut depth, w, h, &view, &screen, V3::default(), v3(0.0, 2.0, 0.0), [0.30, 0.76, 0.38], 1.0);
        line3(&mut color, &mut depth, w, h, &view, &screen, V3::default(), v3(0.0, 0.0, 2.0), [0.28, 0.52, 0.92], 1.0);
    }

    for view_obj in views {
        // model → world; the view matrix then puts us in camera space
        let mvp = view.mul(&view_obj.model);
        let tint = if view_obj.selected {
            1.02
        } else if opts.dim_unselected {
            0.55
        } else {
            1.0
        };
        for (ti, tri) in view_obj.tris.iter().enumerate().filter(|_| !opts.wire_only) {
            let mut poly: Vec<(V3, V3)> = Vec::with_capacity(3); // view pos, world normal
            let mut ok = true;
            for &i in tri {
                let p = match view_obj.verts.get(i as usize) {
                    Some(p) => *p,
                    None => {
                        ok = false;
                        break;
                    }
                };
                let world_n = view_obj.normals.get(i as usize).copied().unwrap_or(v3(0.0, 0.0, 1.0));
                poly.push((mvp.point(p), view.dir(world_n).norm()));
            }
            if !ok {
                continue;
            }
            let smooth = view_obj.smooth.get(ti).copied().unwrap_or(false);
            // Flat faces shade with their own face normal, not the average of
            // the shared vertex normals (which made a cube show diagonals).
            let face_n = if smooth { norm(poly[0].1 + poly[1].1 + poly[2].1) } else { norm((poly[1].0 - poly[0].0).cross(poly[2].0 - poly[0].0)) };
            let poly = clip_near(&poly, 0.02);
            if poly.len() < 3 {
                continue;
            }
            let c = view_obj.colors.get(ti).copied().unwrap_or([0.64, 0.68, 0.74]);
            for k in 1..poly.len() - 1 {
                let a = poly[0];
                let b = poly[k];
                let d = poly[k + 1];
                let n = if smooth {
                    [a.1, b.1, d.1]
                } else {
                    // flip the view normal toward the eye, so an open plane is
                    // lit from whichever side we look at
                    let n = if face_n.z > 0.0 { face_n } else { -face_n };
                    [n, n, n]
                };
                raster_tri(&mut color, &mut depth, w, h, &screen, [a.0, b.0, d.0], n, c, tint, light_key, light_fill);
            }
        }
        if opts.wire_only || opts.wireframe || view_obj.wire || view_obj.selected {
            let wc = if view_obj.selected {
                if opts.dark {
                    [0.95, 0.63, 0.22]
                } else {
                    [0.78, 0.43, 0.12]
                }
            } else if opts.dark {
                [0.72, 0.76, 0.80]
            } else {
                [0.45, 0.47, 0.49]
            };
            let offset: f32 = if view_obj.selected { 1.0 } else { 0.7 };
            for e in &view_obj.edges {
                if let (Some(a), Some(b)) = (view_obj.verts.get(e[0] as usize), view_obj.verts.get(e[1] as usize)) {
                    // `line3` expects world positions and applies the view
                    line3(&mut color, &mut depth, w, h, &view, &screen, view_obj.model.point(*a), view_obj.model.point(*b), wc, offset.min(1.0));
                }
            }
        }
    }
    color
}

fn clip_near(poly: &[(V3, V3)], near: f32) -> Vec<(V3, V3)> {
    let mut out = Vec::with_capacity(4);
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let (ain, bin) = (a.0.z >= near, b.0.z >= near);
        if ain {
            out.push(a);
        }
        if ain != bin {
            let t = (near - a.0.z) / (b.0.z - a.0.z).max(1e-8);
            out.push((a.0.lerp(b.0, t), a.1.lerp(b.1, t)));
        }
    }
    out
}

fn edge_fn(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

#[allow(clippy::too_many_arguments)]
fn raster_tri(
    color: &mut [u8],
    depth: &mut [f32],
    w: usize,
    h: usize,
    screen: &impl Fn(V3) -> (f32, f32),
    p: [V3; 3],
    normals: [V3; 3],
    base: [f32; 3],
    tint: f32,
    light_key: V3,
    light_fill: V3,
) {
    let s = [screen(p[0]), screen(p[1]), screen(p[2])];
    let area = edge_fn(s[0], s[1], s[2]);
    if area.abs() < 1e-6 {
        return;
    }
    let minx = s[0].0.min(s[1].0).min(s[2].0).floor().max(0.0) as i32;
    let maxx = s[0].0.max(s[1].0).max(s[2].0).ceil().min(w as f32 - 1.0) as i32;
    let miny = s[0].1.min(s[1].1).min(s[2].1).floor().max(0.0) as i32;
    let maxy = s[0].1.max(s[1].1).max(s[2].1).ceil().min(h as f32 - 1.0) as i32;
    if maxx < minx || maxy < miny {
        return;
    }
    let inv = [1.0 / p[0].z.max(0.0001), 1.0 / p[1].z.max(0.0001), 1.0 / p[2].z.max(0.0001)];
    let inv_area = 1.0 / area;
    for y in miny..=maxy {
        for x in minx..=maxx {
            let q = (x as f32 + 0.5, y as f32 + 0.5);
            let w0 = edge_fn(s[1], s[2], q) * inv_area;
            let w1 = edge_fn(s[2], s[0], q) * inv_area;
            let w2 = edge_fn(s[0], s[1], q) * inv_area;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let iz = w0 * inv[0] + w1 * inv[1] + w2 * inv[2];
            let i = y as usize * w + x as usize;
            if iz <= depth[i] {
                continue;
            }
            depth[i] = iz;
            // View space is enough for the light: the camera sits at the origin.
            let wp = p[0] * w0 + p[1] * w1 + p[2] * w2;
            let mut n = norm(normals[0] * w0 + normals[1] * w1 + normals[2] * w2);
            let to_eye = (-wp).norm();
            if n.dot(to_eye) < 0.0 {
                n = -n; // double-sided shading for planes and open meshes
            }
            let key = n.dot(light_key).max(0.0);
            let fill = n.dot(light_fill).max(0.0);
            let head = n.dot(to_eye).max(0.0);
            let rim = (1.0 - n.dot(to_eye).abs()).powi(3) * 0.18;
            let amb = 0.32;
            let cb = base;
            let lit = amb + key * 0.62 + fill * 0.24 + head * 0.24 + rim;
            let out = [cb[0] * lit * tint, cb[1] * lit * tint, cb[2] * lit * tint];
            let px = &mut color[i * 4..i * 4 + 4];
            px[0] = (out[0].clamp(0.0, 1.0) * 255.0) as u8;
            px[1] = (out[1].clamp(0.0, 1.0) * 255.0) as u8;
            px[2] = (out[2].clamp(0.0, 1.0) * 255.0) as u8;
            px[3] = 255;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn line3(color: &mut [u8], depth: &mut [f32], w: usize, h: usize, view: &M4, screen: &impl Fn(V3) -> (f32, f32), a: V3, b: V3, c: [f32; 3], alpha: f32) {
    let va = view.point(a);
    let vb = view.point(b);
    // clip near
    let (va, vb) = if va.z < 0.02 && vb.z < 0.02 {
        return;
    } else if va.z < 0.02 {
        let t = (0.02 - va.z) / (vb.z - va.z).max(1e-8);
        (va.lerp(vb, t), vb)
    } else if vb.z < 0.02 {
        let t = (0.02 - vb.z) / (va.z - vb.z).max(1e-8);
        (va, vb.lerp(va, t))
    } else {
        (va, vb)
    };
    let sa = screen(va);
    let sb = screen(vb);
    let dx = sb.0 - sa.0;
    let dy = sb.1 - sa.1;
    let steps = dx.abs().max(dy.abs()).ceil().max(1.0);
    let ia = 1.0 / va.z.max(0.0001);
    let ib = 1.0 / vb.z.max(0.0001);
    for i in 0..=steps as i32 {
        let t = i as f32 / steps;
        let x = sa.0 + dx * t;
        let y = sa.1 + dy * t;
        if x < 0.0 || y < 0.0 || x >= w as f32 || y >= h as f32 {
            continue;
        }
        let idx = (y as usize) * w + x as usize;
        let iz = ia + (ib - ia) * t;
        // a line drawn on a surface passes with the small epsilon
        if iz + 0.00002 < depth[idx] {
            continue;
        }
        let px = &mut color[idx * 4..idx * 4 + 4];
        let src = [c[0] * alpha, c[1] * alpha, c[2] * alpha];
        px[0] = ((px[0] as f32 / 255.0) * (1.0 - alpha) + src[0]).clamp(0.0, 1.0).mul_add(255.0, 0.5) as u8;
        px[1] = ((px[1] as f32 / 255.0) * (1.0 - alpha) + src[1]).clamp(0.0, 1.0).mul_add(255.0, 0.5) as u8;
        px[2] = ((px[2] as f32 / 255.0) * (1.0 - alpha) + src[2]).clamp(0.0, 1.0).mul_add(255.0, 0.5) as u8;
        px[3] = 255;
    }
}

/// Ray/triangle intersection (Möller–Trumbore). Returns the distance along
/// the ray.
pub fn ray_triangle(orig: V3, dir: V3, a: V3, b: V3, c: V3) -> Option<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-8 {
        return None;
    }
    let inv = 1.0 / det;
    let t = orig - a;
    let u = t.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = t.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let d = e2.dot(q) * inv;
    (d > 0.0).then_some(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::bmesh::BMesh;

    #[test]
    fn uma_face_aparece_no_centro() {
        let bm = BMesh::plane(2.0);
        let view = MeshView::from_bmesh(&bm, &[[1.0, 0.0, 0.0]], &HashSet::new(), [1.0, 0.6, 0.2], M4::identity());
        let cam = Camera { target: v3(0.0, 0.0, 0.0), yaw: 0.0, pitch: 0.0, distance: 6.0, ..Default::default() };
        let img = render(&[view], &cam, 120, 120, &Options::default());
        let i = (60 * 120 + 60) * 4;
        assert!(img[i] > 40, "red face pixel: {:?}", &img[i..i + 4]);
        assert_eq!(img[i + 3], 255);
    }

    #[test]
    fn a_frente_da_camera_fica_em_z_positivo() {
        let cam = Camera::default();
        let v = cam.view().point(cam.target);
        assert!(v.z > 0.0, "the projection assumes +z forward, got {v:?}");
        let (_, d) = cam.ray(60.0, 60.0, 120.0, 120.0);
        assert!(d.dot((cam.target - cam.eye()).norm()) > 0.9, "ray should point at the target");
    }

    #[test]
    fn um_cubo_deslocado_aparece_onde_o_transform_o_põe() {
        let bm = BMesh::cube(2.0);
        let mut view = MeshView::from_bmesh(&bm, &[[0.7, 0.4, 0.3]], &HashSet::new(), [1.0, 0.6, 0.2], M4::trs(v3(4.0, 0.0, 0.0), [0.0, 0.0, 0.0, 1.0], v3(1.0, 1.0, 1.0)));
        view.wire = true;
        let cam = Camera { target: v3(4.0, 0.0, 0.0), yaw: 0.6, pitch: 0.4, distance: 8.0, ..Default::default() };
        let img = render(&[view], &cam, 160, 120, &Options::default());
        let solid = img.chunks_exact(4).filter(|p| p[3] > 0 && p[0] > p[3] / 4).count();
        assert!(solid > 500, "the cube should cover a good part of the frame, got {solid}");
    }

    #[test]
    fn um_raio_acha_o_plano() {
        // look down at the XY plane, otherwise the ray lies in the plane
        let cam = Camera { yaw: 0.0, pitch: 1.2, distance: 6.0, ..Default::default() };
        let (o, d) = cam.ray(60.0, 60.0, 120.0, 120.0);
        let t = ray_triangle(o, d, v3(-1.0, -1.0, 0.0), v3(1.0, -1.0, 0.0), v3(1.0, 1.0, 0.0));
        assert!(t.is_some(), "ray should hit the plane");
    }
}
