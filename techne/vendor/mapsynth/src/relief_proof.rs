//! The proof that micro-geometry beats parallax: one tile of a grown material, a ball resting
//! on it and a low sun, rendered twice by the same CPU ray tracer.
//!
//! - **Parallax (POM):** a flat quad at the top of the relief. Each pixel marches the height
//!   map in 32 steps plus one refinement (as a game shader does), with pixel-depth offset so
//!   the ball can sink behind stones, and self-shadows marched through the height map. The
//!   quad still has a straight outline, the ball rests on the flat quad, and nothing in the
//!   relief can shade the ball.
//! - **Micro-mesh:** the displaced mesh from `micromesh::build`, traced through a BVH; the
//!   ball rests on the stones under it, and shadows are traced against everything.
//!
//! Both shade with the same albedo, the same height-map normals and the same sky term, so
//! every difference in the pictures comes from geometry.
use crate::bvh::{Bvh, Ray};
use crate::field::{par_rows, Field};
use crate::material::{to_srgb, Material};
use crate::mesh::{v3, V3};
use crate::micromesh::{self, MicroMesh, Options};

/// The scene's camera and light.
#[derive(Debug, Clone, Copy)]
pub struct Shot {
    /// Width in pixels.
    pub w: usize,
    /// Height in pixels.
    pub h: usize,
    /// Camera height above the tile top, metres.
    pub eye_h: f32,
    /// Camera distance in front of the tile's far edge, metres.
    pub eye_back: f32,
    /// Vertical field of view, degrees.
    pub fov: f32,
    /// Sun elevation and azimuth, degrees.
    pub sun_elev: f32,
    /// Sun azimuth, degrees (0 = from +x, 90 = from +z, the far side).
    pub sun_azim: f32,
    /// Ball radius, metres.
    pub ball_r: f32,
}

impl Default for Shot {
    fn default() -> Self {
        Shot { w: 1280, h: 720, eye_h: 0.05, eye_back: 0.55, fov: 28.0, sun_elev: 10.0, sun_azim: 215.0, ball_r: 0.022 }
    }
}

/// Statistics of the mesh used.
#[derive(Debug, Clone, Copy)]
pub struct Stats {
    /// Triangles.
    pub tris: usize,
    /// Vertices.
    pub verts: usize,
    /// Meshlets (each at least one 128-byte block).
    pub meshlets: usize,
    /// Largest height error, metres.
    pub max_err: f32,
    /// Height range of the relief, metres.
    pub relief: f32,
}

struct Scene<'a> {
    m: &'a Material,
    nor: Vec<[f32; 3]>,
    cav: Field,
    top: f32,
    lo: f32,
}

impl Scene<'_> {
    fn uvw(&self, x: f32, z: f32) -> (f32, f32) {
        let n = self.m.n as f32;
        (x / self.m.size_m * n - 0.5, z / self.m.size_m * n - 0.5)
    }
    fn height(&self, x: f32, z: f32) -> f32 {
        let (u, v) = self.uvw(x, z);
        self.m.height.sample(u, v) - self.top
    }
    fn shade_surface(&self, p: V3, l: V3, lit: f32) -> V3 {
        let n = self.m.n as i32;
        let (u, v) = self.uvw(p.x, p.z);
        // Bilinear albedo, normal and sky term (the tile is close to the camera).
        let (x0, y0) = (u.floor(), v.floor());
        let (fx, fy) = (u - x0, v - y0);
        let (x0, y0) = (x0 as i32, y0 as i32);
        let mut a = [0.0f32; 3];
        let mut t = [0.0f32; 3];
        let mut cav = 0.0;
        for (dx, dy, w) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
            let i = ((y0 + dy).rem_euclid(n) * n + (x0 + dx).rem_euclid(n)) as usize;
            for k in 0..3 {
                a[k] += w * self.m.albedo[i][k];
                t[k] += w * self.nor[i][k];
            }
            cav += w * self.cav.d[i];
        }
        // GL tangent space: +x = +x world, +y up the texture = -z world, +z = up.
        let nw = v3(t[0], t[2], -t[1]).norm();
        let k = 1.7 * nw.dot(l).max(0.0) * lit + 0.22 * cav;
        v3(a[0] * k, a[1] * k, a[2] * k)
    }
}

fn sky(d: V3) -> V3 {
    let t = d.y.clamp(0.0, 1.0).sqrt();
    v3(0.75, 0.82, 0.92).lerp(v3(0.32, 0.5, 0.82), t)
}

fn sphere_hit(o: V3, d: V3, c: V3, r: f32) -> Option<f32> {
    let oc = v3(o.x - c.x, o.y - c.y, o.z - c.z);
    let b = oc.dot(d);
    let q = oc.dot(oc) - r * r;
    let disc = b * b - q;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    (t > 1e-5).then_some(t)
}

/// Render both pictures; returns (parallax, micro-mesh) as linear RGB, and mesh stats.
pub fn render(m: &Material, stone: Option<&[u32]>, sdf: Option<&[f32]>, shot: Shot, tol: f32) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Stats) {
    let (lo, top) = m.height.range();
    let sc = Scene { m, nor: m.normals(), cav: crate::stack::cavity(m), top, lo: lo - top };
    let s = m.size_m;
    // Micro-mesh, shifted so the top of the relief is y = 0 like the parallax quad.
    let mm: MicroMesh = micromesh::build(&m.height, s, stone, sdf, Options { tol, ..Default::default() });
    let stats = Stats { tris: mm.tris.len(), verts: mm.pos.len(), meshlets: mm.meshlets.len(), max_err: mm.max_error(&m.height, s), relief: top - lo };
    let mut mesh = mm.to_mesh(0.0, 0.0);
    for p in mesh.pos.iter_mut() {
        p.y -= top;
    }
    let bvh = Bvh::new(&mesh);
    let (e, a) = (shot.sun_elev.to_radians(), shot.sun_azim.to_radians());
    let l = v3(e.cos() * a.cos(), e.sin(), e.cos() * a.sin()).norm();
    // Ball: left of centre, a third of the way from the camera to the far edge.
    let (bx, bz) = (0.5 * s - 0.06, s - shot.eye_back * 0.45);
    let r = shot.ball_r;
    // Resting height on the real relief: the highest contact under the ball.
    let mut rest = f32::MIN;
    let steps = 24;
    for j in -steps..=steps {
        for i in -steps..=steps {
            let (dx, dz) = (i as f32 / steps as f32 * r, j as f32 / steps as f32 * r);
            let d2 = dx * dx + dz * dz;
            if d2 <= r * r {
                rest = rest.max(sc.height(bx + dx, bz + dz) + (r * r - d2).sqrt());
            }
        }
    }
    let ball_mesh = v3(bx, rest, bz);
    let ball_pom = v3(bx, r, bz);
    let eye = v3(0.5 * s, shot.eye_h, s - shot.eye_back);
    let look = (v3(0.5 * s, -0.01, s + 0.4) - eye).norm();
    let (right, up) = {
        let rgt = look.cross(v3(0.0, 1.0, 0.0)).norm();
        (rgt, rgt.cross(look).norm())
    };
    let tanf = (shot.fov.to_radians() * 0.5).tan();
    let aspect = shot.w as f32 / shot.h as f32;
    let ray_dir = |px: usize, py: usize| -> V3 {
        let sx = ((px as f32 + 0.5) / shot.w as f32 * 2.0 - 1.0) * tanf * aspect;
        let sy = (1.0 - (py as f32 + 0.5) / shot.h as f32 * 2.0) * tanf;
        v3(look.x + right.x * sx + up.x * sy, look.y + right.y * sx + up.y * sy, look.z + right.z * sx + up.z * sy).norm()
    };
    let inside = |p: V3| p.x >= 0.0 && p.x <= s && p.z >= 0.0 && p.z <= s;
    let ball_col = |p: V3, c: V3, lit: f32| -> V3 {
        let nn = (p - c).norm();
        let k = 1.7 * nn.dot(l).max(0.0) * lit + 0.22 * (0.5 + 0.5 * nn.y);
        v3(0.62 * k, 0.6 * k, 0.56 * k)
    };
    // --- Micro-mesh picture.
    let mut img_mesh = vec![[0.0f32; 3]; shot.w * shot.h];
    par_rows(&mut img_mesh, shot.w, |py, row| {
        for (px, o) in row.iter_mut().enumerate() {
            let d = ray_dir(px, py);
            let hit = bvh.hit(&Ray { o: eye, d }, 100.0);
            let tb = sphere_hit(eye, d, ball_mesh, r);
            let tm = hit.map(|h| h.t).unwrap_or(f32::MAX);
            let c = if let Some(tb) = tb.filter(|tb| *tb < tm) {
                let p = eye + d * tb;
                let po = p + (p - ball_mesh).norm() * 1e-4;
                let lit = if bvh.occluded(&Ray { o: po, d: l }, 10.0) { 0.0 } else { 1.0 };
                ball_col(p, ball_mesh, lit)
            } else if tm < f32::MAX {
                let p = eye + d * tm;
                let po = v3(p.x, p.y + 2e-5, p.z);
                let lit = if bvh.occluded(&Ray { o: po, d: l }, 10.0) || sphere_hit(po, l, ball_mesh, r).is_some() { 0.0 } else { 1.0 };
                sc.shade_surface(p, l, lit)
            } else {
                sky(d)
            };
            *o = c.arr();
        }
    });
    // --- Parallax picture.
    let mut img_pom = vec![[0.0f32; 3]; shot.w * shot.h];
    par_rows(&mut img_pom, shot.w, |py, row| {
        for (px, o) in row.iter_mut().enumerate() {
            let d = ray_dir(px, py);
            let tb = sphere_hit(eye, d, ball_pom, r).unwrap_or(f32::MAX);
            // Quad at y = 0 inside the tile.
            let mut surf: Option<(V3, f32)> = None;
            if d.y < 0.0 {
                let t0 = -eye.y / d.y;
                let p0 = eye + d * t0;
                if inside(p0) {
                    // March from the quad down to the deepest relief in 32 steps (wrapping
                    // texture, like a shader), then one linear refinement.
                    let t1 = (sc.lo - eye.y) / d.y;
                    let nsteps = 32;
                    let mut tp = t0;
                    // The first interval can contain the hit, even below the top plane.
                    let mut prev = (p0.y - sc.height(p0.x, p0.z)).max(0.0);
                    let mut found = t1;
                    for k in 1..=nsteps {
                        let t = t0 + (t1 - t0) * k as f32 / nsteps as f32;
                        let q = eye + d * t;
                        let diff = q.y - sc.height(q.x, q.z);
                        if diff <= 0.0 {
                            let f = prev / (prev - diff).max(1e-9);
                            found = tp + (t - tp) * f;
                            break;
                        }
                        prev = diff;
                        tp = t;
                    }
                    surf = Some((eye + d * found, found));
                }
            }
            let c = match surf {
                Some((p, ts)) if ts < tb => {
                    // Self-shadow: march toward the sun through the height map (16 steps up
                    // to the quad), plus the ball's shadow (a shadow map would catch it).
                    let mut lit = 1.0;
                    if l.y > 0.0 {
                        let tq = -p.y / l.y;
                        for k in 1..=16 {
                            let q = p + l * (tq * k as f32 / 16.0);
                            if q.y < sc.height(q.x, q.z) - 1e-5 {
                                lit = 0.0;
                                break;
                            }
                        }
                    }
                    if sphere_hit(v3(p.x, p.y + 2e-5, p.z), l, ball_pom, r).is_some() {
                        lit = 0.0;
                    }
                    sc.shade_surface(p, l, lit)
                }
                _ if tb < f32::MAX => {
                    let p = eye + d * tb;
                    // The ball is only shadowed by what a shadow map of the scene holds: the
                    // flat quad, which never rises above the ball's contact plane.
                    ball_col(p, ball_pom, 1.0)
                }
                _ => sky(d),
            };
            *o = c.arr();
        }
    });
    (img_pom, img_mesh, stats)
}

/// Side by side (parallax left, micro-mesh right) with a 6 px gap, sRGB.
pub fn sheet(a: &[[f32; 3]], b: &[[f32; 3]], w: usize, h: usize) -> image::RgbImage {
    let gap = 6;
    image::RgbImage::from_fn((2 * w + gap) as u32, h as u32, |x, y| {
        let (x, y) = (x as usize, y as usize);
        let c = if x < w {
            a[y * w + x]
        } else if x >= w + gap {
            b[y * w + x - w - gap]
        } else {
            [1.0; 3]
        };
        image::Rgb([0, 1, 2].map(|i| (to_srgb(c[i]) * 255.0 + 0.5) as u8))
    })
}
