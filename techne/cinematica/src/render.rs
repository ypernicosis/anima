//! The engine's own renderer: pure CPU (rayon), no GPU, no Blender. Builds a BVH over the scene's
//! world triangles, traces jittered primary rays through the shot camera, shades with the
//! procedural material library (`material::shade`), the sun (shadow rays) and the analytic sky
//! (`sky`), and returns an HDR frame plus a depth buffer for the haze.
//!
//! OWNER: artista IMAGEM. Keep `Camera`, `Frame`, `sky`, `render` signatures.
//! Port notes: the kit's `render_pass.py` + Cycles produced Beauty (linear HDR, glass with fake
//! rooms), Mist/Depth, and a sun shadow map; `lib/shot.py` + `templates/shot.py` define camera,
//! sun, sky. Here one tracer replaces them: materials are evaluated per hit, the sky is analytic.
//!
//! ## Sky model (`sky`)
//! Stand-in for Blender's Multiple-Scattering sky (`sun_disc = False`, aerosol density 1.6) with
//! the sun elevation, sun colour, sky strength and sky saturation of `Shot`. Radiometry is
//! scene-linear and calibrated so that the film's default look (sun 27°, strength 6.9, sky 0.115 /
//! saturation 0.52, grade exposure 1.95) renders a well-exposed daylight city, while a blue hour
//! (sun −2.4°, strength 0.5, colour [1, .48, .24], sky 0.5 / saturation 1.3) renders dusk:
//!   * `day` (sun above the horizon; weight `smoothstep(-1°, 8°, el)`):
//!       gradient `horizon → zenith` with height `t = 1 − exp(−3.4·h)` (`h = dir.z`),
//!       horizon `[0.95, 1.28, 1.95]` → zenith `[0.40, 0.78, 1.95]` (warmer and dimmer as the sun
//!       nears the horizon: `[1.05, 0.90, 0.95]` → `[0.30, 0.45, 1.10]`), plus forward scattering
//!       around the sun direction `s`:
//!       `(1−t)·0.55·μ^2.5` (broad warm horizon glow) + `0.45·μ^10 + 0.85·μ^48 + 2.2·μ^350`
//!       (`μ = max(dir·s, 0)`), tinted by the sun colour (the sun disc itself is off, as in the kit).
//!   * `twilight` (weight `(1−day)·smoothstep(−15°, −8.5°, el)`), even though the sun is below
//!       the horizon: cobalt zenith `[0.060, 0.095, 0.30]`, lavender mid sky
//!       `[0.25, 0.22, 0.48] → [0.12, 0.135, 0.36]`, dusty violet horizon opposite the sun
//!       `[0.28, 0.20, 0.46]`, and a warm pink-orange band `[1.35, 0.56, 0.34] → [0.86, 0.43, 0.44]`
//!       hugging the horizon around the sun's azimuth (`w = 0.5 + 0.5·cos(az_dir − az_sun)`,
//!       weight `w^2.2`, vertical profile `exp(−11·h)`); it deepens and dims as the sun sinks.
//!   * `night` (below −15°): faint cobalt.
//!   Then the hue/saturation node is `c' = lum + (c − lum)·sky.saturation` and the background
//!   strength multiplies: `sky.strength`. Below the horizon the result fades to 45 % so the world
//!   gives some ground bounce to the SH ambient (see `Lighting`).
//!
//! ## Light transport
//! One bounce, direct only: Lambert diffuse + GGX-lite specular from the sun (with one shadow ray),
//! sky ambient from an order-2 spherical-harmonic projection of `sky()` (hemisphere integral
//! `∫ L·max(N·L,0) dω / π`), a sky reflection `sky(reflect(−V, N))` weighted by Fresnel and
//! `Shade::spec`, plus emission `emit · emit_s`. There is no inter-reflection between buildings
//! and no refraction (the kit's glass panes are opaque, emissive surfaces); the `alpha < 1` decal
//! materials (`kit_puddle`, `kit_stain`) are drawn opaque. At blue hour the SH ambient gets a
//! fill gain `1 + 0.9·twilight_weight` so facades keep a visible blue-violet sky light (the
//! visible sky itself is untouched).

use crate::material;
use crate::math::*;
use crate::mesh::Mesh;
use crate::project::Shot;
use crate::scene::Scene;
use crate::texture::Maps;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Pinhole camera of one frame (36 mm sensor, horizontal fit, lens in mm).
#[derive(Clone, Debug)]
pub struct Camera {
    pub loc: V3,
    pub fwd: V3,
    pub right: V3,
    pub up: V3,
    pub lens: f32,
    pub aspect: f32,
}

impl Camera {
    /// Pose at `frame` from `shot.camera_keys` (linear interpolation, smoothstep when `ease`).
    pub fn from_pose(loc: V3, look: V3, lens: f32, aspect: f32) -> Camera {
        let fwd = norm(sub(look, loc));
        let world_up = [0.0, 0.0, 1.0];
        let right = norm(cross(fwd, world_up));
        let up = cross(right, fwd);
        Camera { loc, fwd, right, up, lens, aspect }
    }
    pub fn from_shot(shot: &Shot, cams: &crate::project::Project, frame: f32) -> Camera {
        let (loc, look) = cams.camera_at(frame);
        Camera::from_pose(loc, look, shot.lens, shot.aspect)
    }
    /// World direction of the ray through pixel (`px`, `py`) in a `w × h` picture, with jitter
    /// `j` in [-0.6, 0.6] pixels. x grows right, y grows down.
    #[inline]
    pub fn ray(&self, px: f32, py: f32, w: f32, h: f32, j: [f32; 2]) -> V3 {
        let x = ((px + j[0]) + 0.5) / w - 0.5;
        let y = 0.5 - ((py + j[1]) + 0.5) / h;
        let hw = 18.0 / self.lens;
        let hh = hw / self.aspect;
        norm(add(self.fwd, add(mul(self.right, 2.0 * x * hw), mul(self.up, 2.0 * y * hh))))
    }
    /// Direction through normalized image coordinates `fx, fy ∈ [-0.5, 0.5]` (x right, y up):
    /// the same mapping as [`Camera::ray`] at pixel centres, used by the froxel grids.
    #[inline]
    pub fn dir_norm(&self, fx: f32, fy: f32) -> V3 {
        let hw = 18.0 / self.lens;
        let hh = hw / self.aspect;
        norm(add(self.fwd, add(mul(self.right, 2.0 * fx * hw), mul(self.up, 2.0 * fy * hh))))
    }
}

const PI: f32 = std::f32::consts::PI;

// ================================================================== analytic sky

/// Precomputed parameters of the analytic sky (`sky` / `SkyModel::radiance`).
#[derive(Clone, Debug)]
pub struct SkyModel {
    strength: f32,
    saturation: f32,
    /// unit vector toward the sun
    s: V3,
    /// sun colour normalised to max channel 1 (warm tint of the glow)
    tint: V3,
    /// weights of the day / twilight / night components
    day_w: f32,
    tw_w: f32,
    night_w: f32,
    /// smoothstep(2°, 30°, elevation): 1 when the sun is low
    low_sun: f32,
    /// (sun below the horizon: −el − 1)/10, clamped
    depth: f32,
    /// horizontal unit vectors of the sun azimuth (for twilight alignment)
    sun_h: [f32; 2],
}

impl SkyModel {
    pub fn new(shot: &Shot) -> SkyModel {
        let el_deg = shot.sun.elevation;
        let el = el_deg.to_radians();
        let az = (shot.sun.shadow_direction + 180.0).to_radians();
        let s = [az.cos() * el.cos(), az.sin() * el.cos(), el.sin()];
        let sc = shot.sun.color;
        let sm = sc[0].max(sc[1]).max(sc[2]).max(1e-3);
        let tint = [sc[0] / sm, sc[1] / sm, sc[2] / sm];
        let day_w = smoothstep(-1.0, 8.0, el_deg);
        let tw_w = (1.0 - day_w) * smoothstep(-15.0, -8.5, el_deg);
        let night_w = (1.0 - day_w - tw_w).max(0.0);
        let low_sun = 1.0 - smoothstep(2.0, 30.0, el_deg);
        let depth = ((-el_deg - 1.0) / 10.0).clamp(0.0, 1.0);
        let hl = (s[0] * s[0] + s[1] * s[1]).sqrt().max(1e-6);
        SkyModel { strength: shot.sky.strength, saturation: shot.sky.saturation, s, tint, day_w, tw_w, night_w, low_sun, depth, sun_h: [s[0] / hl, s[1] / hl] }
    }

    /// Radiance of the sky in direction `dir` (scene-linear HDR, includes `sky.strength`).
    pub fn radiance(&self, dir: V3) -> [f32; 3] {
        let l = len(dir);
        let d = if l > 1e-9 { mul(dir, 1.0 / l) } else { [0.0, 0.0, 1.0] };
        let h = d[2].min(1.0).max(0.0);
        let mu = dot(d, self.s).max(-1.0);
        let mut c = [0.0f32; 3];
        if self.day_w > 0.0 {
            let day = self.day(d, h, mu);
            for k in 0..3 {
                c[k] += self.day_w * day[k];
            }
        }
        if self.tw_w > 0.0 {
            let tw = self.twilight(d, h, mu);
            for k in 0..3 {
                c[k] += self.tw_w * tw[k];
            }
        }
        if self.night_w > 0.0 {
            let t = 1.0 - (-3.0 * h).exp();
            let night = mixc([0.010, 0.013, 0.026], [0.004, 0.006, 0.016], t);
            for k in 0..3 {
                c[k] += self.night_w * night[k];
            }
        }
        if d[2] < 0.0 {
            // below the horizon: fade to a dim ground-haze tone (also feeds the SH ground bounce)
            let g = (-d[2] * 3.0).min(1.0);
            let f = 1.0 - 0.55 * g;
            for k in 0..3 {
                c[k] *= f;
            }
        }
        // Hue/Saturation node (saturation only) and background strength
        let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let sat = self.saturation;
        for k in 0..3 {
            c[k] = (lum + (c[k] - lum) * sat).max(0.0) * self.strength;
        }
        c
    }

    #[inline]
    fn day(&self, _d: V3, h: f32, mu: f32) -> [f32; 3] {
        let low = self.low_sun;
        let t = 1.0 - (-3.4 * h).exp(); // 0 at the horizon → 1 at the zenith
        let zen = lerp3([0.40, 0.78, 1.95], [0.30, 0.45, 1.10], low);
        let hor = lerp3([0.95, 1.28, 1.95], [1.05, 0.90, 0.95], low);
        let mut c = lerp3(hor, zen, t);
        let m = mu.max(0.0);
        let t0 = self.tint;
        let warm = mixc([1.0, 0.86, 0.68], [t0[0], 0.5 + 0.5 * t0[1], 0.45 + 0.55 * t0[2]], 0.5);
        let horizon_glow = m.powf(2.5) * (1.0 - t) * 0.55;
        let halo = m.powf(10.0) * 0.45 + m.powf(48.0) * 0.85 + m.powf(350.0) * 2.2;
        let gl = horizon_glow + halo * (0.7 + 0.3 * (1.0 - low));
        for k in 0..3 {
            c[k] += warm[k] * gl;
        }
        c
    }

    #[inline]
    fn twilight(&self, d: V3, h: f32, _mu: f32) -> [f32; 3] {
        // horizontal alignment with the sun's azimuth: 1 toward the sun side, −1 opposite
        let dl = (d[0] * d[0] + d[1] * d[1]).sqrt();
        let a = if dl > 1e-5 { ((d[0] * self.sun_h[0] + d[1] * self.sun_h[1]) / dl).clamp(-1.0, 1.0) } else { 0.0 };
        let w = 0.5 + 0.5 * a;
        let ws = w.powf(2.2);
        let depth = self.depth;
        let zen = lerp3([0.060, 0.095, 0.30], [0.045, 0.07, 0.25], depth);
        let violet = [0.28, 0.20, 0.46];
        let warm = [1.35, 0.56, 0.34];
        let pink = [0.86, 0.43, 0.44];
        let low = (-h * 5.0).exp();
        // cobalt zenith → lavender mid sky → dusty violet horizon; brighter than the zenith dome of
        // a real twilight so facades still catch blue ambient light
        let upper = lerp3([0.12, 0.135, 0.36], zen, smoothstep(0.30, 0.80, h));
        let base_hi = lerp3([0.25, 0.22, 0.48], upper, smoothstep(0.12, 0.45, h));
        let horizon = mixc(violet, warm, ws);
        let mut c = lerp3(base_hi, horizon, low);
        // hot pink-orange band hugging the horizon around the sun azimuth
        let band = (-h * 11.0).exp();
        let glow = ws * (0.30 + 0.70 * band) * (0.90 - 0.35 * depth);
        let wc = lerp3(warm, pink, smoothstep(0.02, 0.25, h));
        for k in 0..3 {
            c[k] += wc[k] * glow * 0.5;
        }
        let spill = ws * (1.0 - h).powi(2) * 0.15;
        for k in 0..3 {
            c[k] += pink[k] * spill;
        }
        c
    }
}

/// Analytic sky in direction `dir` (scene-linear HDR radiance): the stand-in for Blender's
/// Multiple Scattering world (`lib/shot.py`). See the module docs for the model.
pub fn sky(dir: V3, shot: &Shot) -> [f32; 3] {
    SkyModel::new(shot).radiance(dir)
}

// ================================================================== frame

/// HDR frame: `rgb` scene-linear (display-referred only after `grade`), `depth` = ray distance in
/// metres per pixel (for the haze; sky pixels carry a large distance ≥ 1e5), plus the camera it
/// was traced with.
#[derive(Clone)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<[f32; 3]>,
    pub depth: Vec<f32>,
    pub cam: Camera,
    pub frame: f32,
}

// ================================================================== geometry: triangles + BVH

/// World-space triangle with everything shading needs.
#[derive(Clone, Copy)]
struct Tri {
    p0: V3,
    e1: V3,
    e2: V3,
    uv0: [f32; 2],
    uv1: [f32; 2],
    uv2: [f32; 2],
    rnd: f32,
    obj_rnd: f32,
    /// material name index into `Accel::names`
    mat: u32,
    /// index into `Accel::normals` (per-corner smoothed normals), `u32::MAX` = flat
    nrm: u32,
}

impl Tri {
    #[inline]
    fn intersect(&self, o: V3, d: V3, tmin: f32, tmax: f32) -> Option<(f32, f32, f32)> {
        // Möller–Trumbore, two-sided
        let pv = cross(d, self.e2);
        let det = dot(self.e1, pv);
        if det.abs() < 1e-12 {
            return None;
        }
        let inv = 1.0 / det;
        let tv = sub(o, self.p0);
        let u = dot(tv, pv) * inv;
        if u < 0.0 || u > 1.0 {
            return None;
        }
        let qv = cross(tv, self.e1);
        let v = dot(d, qv) * inv;
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        let t = dot(self.e2, qv) * inv;
        if t > tmin && t < tmax {
            Some((t, u, v))
        } else {
            None
        }
    }
}

#[derive(Clone, Copy)]
struct Node {
    bmin: V3,
    bmax: V3,
    /// leaf (`b > 0`): first triangle index in `order`, `b` = count; inner (`b == 0`): left child
    a: u32,
    b: u32,
    right: u32,
}

#[inline]
fn half_area(lo: V3, hi: V3) -> f32 {
    let dx = (hi[0] - lo[0]).max(0.0);
    let dy = (hi[1] - lo[1]).max(0.0);
    let dz = (hi[2] - lo[2]).max(0.0);
    dx * dy + dy * dz + dz * dx
}

#[inline]
fn tri_centroid(t: &Tri) -> V3 {
    let f = 1.0 / 3.0;
    [t.p0[0] + (t.e1[0] + t.e2[0]) * f, t.p0[1] + (t.e1[1] + t.e2[1]) * f, t.p0[2] + (t.e1[2] + t.e2[2]) * f]
}

#[derive(Clone, Copy)]
struct Hit {
    t: f32,
    tri: u32,
    u: f32,
    v: f32,
}

struct Accel {
    tris: Vec<Tri>,
    normals: Vec<[V3; 3]>,
    names: Vec<String>,
    nodes: Vec<Node>,
    order: Vec<u32>,
}

const BINS: usize = 12;
const LEAF_MAX: usize = 4;

fn build_rec(tris: &[Tri], order: &mut [u32], offset: usize, nodes: &mut Vec<Node>, depth: u32) -> u32 {
    let n = order.len();
    let mut bmin = [f32::INFINITY; 3];
    let mut bmax = [f32::NEG_INFINITY; 3];
    let mut cmin = [f32::INFINITY; 3];
    let mut cmax = [f32::NEG_INFINITY; 3];
    for &ti in order.iter() {
        let t = &tris[ti as usize];
        for k in 0..3 {
            let a = t.p0[k];
            let b = a + t.e1[k];
            let d = a + t.e2[k];
            bmin[k] = bmin[k].min(a).min(b).min(d);
            bmax[k] = bmax[k].max(a).max(b).max(d);
        }
        let c = tri_centroid(t);
        for k in 0..3 {
            cmin[k] = cmin[k].min(c[k]);
            cmax[k] = cmax[k].max(c[k]);
        }
    }
    let id = nodes.len() as u32;
    nodes.push(Node { bmin, bmax, a: offset as u32, b: n as u32, right: 0 });
    if n <= LEAF_MAX || depth >= 48 {
        return id;
    }
    let mut best_cost = f32::INFINITY;
    let mut best_axis = 0usize;
    let mut best_split = 0usize;
    let mut best_valid = false;
    let mut long_axis = 0usize;
    let mut long_ext = -1.0f32;
    for ax in 0..3 {
        let ext = cmax[ax] - cmin[ax];
        if ext > long_ext {
            long_ext = ext;
            long_axis = ax;
        }
        if ext <= 1e-9 {
            continue;
        }
        let mut cnt = [0u32; BINS];
        let mut bbmin = [[f32::INFINITY; 3]; BINS];
        let mut bbmax = [[f32::NEG_INFINITY; 3]; BINS];
        let scale = BINS as f32 / ext;
        for &ti in order.iter() {
            let t = &tris[ti as usize];
            let c = tri_centroid(t);
            let b = (((c[ax] - cmin[ax]) * scale) as usize).min(BINS - 1);
            cnt[b] += 1;
            for k in 0..3 {
                let a = t.p0[k];
                let e1 = a + t.e1[k];
                let e2 = a + t.e2[k];
                bbmin[b][k] = bbmin[b][k].min(a).min(e1).min(e2);
                bbmax[b][k] = bbmax[b][k].max(a).max(e1).max(e2);
            }
        }
        let mut area_l = [0f32; BINS];
        let mut cnt_l = [0u32; BINS];
        let (mut amin, mut amax, mut ac) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3], 0u32);
        for i in 0..BINS - 1 {
            ac += cnt[i];
            for k in 0..3 {
                amin[k] = amin[k].min(bbmin[i][k]);
                amax[k] = amax[k].max(bbmax[i][k]);
            }
            cnt_l[i] = ac;
            area_l[i] = if ac > 0 { half_area(amin, amax) } else { 0.0 };
        }
        let (mut amin, mut amax, mut ac) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3], 0u32);
        for i in (1..BINS).rev() {
            ac += cnt[i];
            for k in 0..3 {
                amin[k] = amin[k].min(bbmin[i][k]);
                amax[k] = amax[k].max(bbmax[i][k]);
            }
            if cnt_l[i - 1] == 0 || ac == 0 {
                continue;
            }
            let area_r = half_area(amin, amax);
            let cost = area_l[i - 1] * cnt_l[i - 1] as f32 + area_r * ac as f32;
            if cost < best_cost {
                best_cost = cost;
                best_axis = ax;
                best_split = i;
                best_valid = true;
            }
        }
    }
    let leaf_cost = half_area(bmin, bmax) * n as f32;
    if !best_valid || long_ext <= 1e-9 || (best_cost >= leaf_cost && n <= 16) {
        return id;
    }
    // partition in place
    let mut mid = 0usize;
    let ext = (cmax[best_axis] - cmin[best_axis]).max(1e-9);
    let scale = BINS as f32 / ext;
    for i in 0..n {
        let c = tri_centroid(&tris[order[i] as usize]);
        let b = (((c[best_axis] - cmin[best_axis]) * scale) as usize).min(BINS - 1);
        if b < best_split {
            order.swap(i, mid);
            mid += 1;
        }
    }
    if mid == 0 || mid == n {
        // degenerate distribution: median by centroid along the longest axis
        let ax = long_axis;
        order.sort_unstable_by(|&a, &b| {
            let ca = tri_centroid(&tris[a as usize])[ax];
            let cb = tri_centroid(&tris[b as usize])[ax];
            ca.partial_cmp(&cb).unwrap_or(std::cmp::Ordering::Equal)
        });
        mid = n / 2;
    }
    let left = build_rec(tris, &mut order[..mid], offset, nodes, depth + 1);
    let right = build_rec(tris, &mut order[mid..], offset + mid, nodes, depth + 1);
    let nd = &mut nodes[id as usize];
    nd.a = left;
    nd.b = 0;
    nd.right = right;
    id
}

#[inline]
fn slab(n: &Node, o: V3, inv: V3, tmin: f32, tmax: f32) -> bool {
    let mut t0 = tmin;
    let mut t1 = tmax;
    for k in 0..3 {
        let a = (n.bmin[k] - o[k]) * inv[k];
        let b = (n.bmax[k] - o[k]) * inv[k];
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    t0 <= t1
}

impl Accel {
    fn build(scene: &Scene) -> Accel {
        let mut tris: Vec<Tri> = Vec::with_capacity(scene.ntris());
        let mut normals: Vec<[V3; 3]> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        let mut intern: HashMap<String, u32> = HashMap::new();
        for o in &scene.objects {
            let mesh: &Mesh = &o.mesh;
            let nv = mesh.verts.len();
            if nv == 0 || mesh.faces.is_empty() {
                continue;
            }
            let wv: Vec<V3> = mesh.verts.iter().map(|v| o.matrix.point(*v)).collect();
            // smoothed vertex normals (world space, area weighted) when the mesh has smooth faces
            let need_smooth = mesh.faces.iter().any(|f| f.smooth);
            let mut vn: Vec<V3> = if need_smooth { vec![[0.0; 3]; nv] } else { Vec::new() };
            if need_smooth {
                for f in &mesh.faces {
                    if !f.smooth || f.v.len() < 3 {
                        continue;
                    }
                    let i0 = f.v[0] as usize;
                    if i0 >= nv {
                        continue;
                    }
                    for k in 1..f.v.len() - 1 {
                        let (a, b) = (f.v[k] as usize, f.v[k + 1] as usize);
                        if a >= nv || b >= nv {
                            continue;
                        }
                        let n = cross(sub(wv[a], wv[i0]), sub(wv[b], wv[i0]));
                        for &vi in &[i0, a, b] {
                            vn[vi] = add(vn[vi], n);
                        }
                    }
                }
            }
            // slot → global material name index
            let slot_ix: Vec<u32> = mesh
                .slots
                .iter()
                .map(|s| {
                    *intern.entry(s.clone()).or_insert_with(|| {
                        names.push(s.clone());
                        (names.len() - 1) as u32
                    })
                })
                .collect();
            let empty_mat = *intern.entry(String::new()).or_insert_with(|| {
                names.push(String::new());
                (names.len() - 1) as u32
            });
            for f in &mesh.faces {
                let n = f.v.len();
                if n < 3 {
                    continue;
                }
                let mat = slot_ix.get(f.mat as usize).copied().unwrap_or(empty_mat);
                let uv_at = |k: usize| -> [f32; 2] { f.uv.get(k).copied().unwrap_or([0.0, 0.0]) };
                let v_at = |k: usize| -> Option<usize> { f.v.get(k).map(|&i| i as usize).filter(|&i| i < nv) };
                let Some(i0) = v_at(0) else { continue };
                for k in 1..n - 1 {
                    let (Some(i1), Some(i2)) = (v_at(k), v_at(k + 1)) else { continue };
                    let p0 = wv[i0];
                    let e1 = sub(wv[i1], p0);
                    let e2 = sub(wv[i2], p0);
                    let g = cross(e1, e2);
                    if !(dot(g, g) > 1e-20) || !g[0].is_finite() || !g[1].is_finite() || !g[2].is_finite() {
                        continue;
                    }
                    let nrm = if f.smooth {
                        let gn = norm(g);
                        let mut nn = [norm(vn[i0]), norm(vn[i1]), norm(vn[i2])];
                        for v in nn.iter_mut() {
                            if dot(*v, gn) < 0.05 {
                                *v = gn;
                            }
                        }
                        let ix = normals.len() as u32;
                        normals.push(nn);
                        ix
                    } else {
                        u32::MAX
                    };
                    tris.push(Tri { p0, e1, e2, uv0: uv_at(0), uv1: uv_at(k), uv2: uv_at(k + 1), rnd: f.rnd, obj_rnd: o.obj_rnd, mat, nrm });
                }
            }
        }
        let mut order: Vec<u32> = (0..tris.len() as u32).collect();
        let mut nodes: Vec<Node> = Vec::new();
        if !tris.is_empty() {
            nodes.reserve(tris.len().min(1 << 22) * 2 / 3 + 16);
            build_rec(&tris, &mut order, 0, &mut nodes, 0);
        }
        Accel { tris, normals, names, nodes, order }
    }

    #[inline]
    fn intersect(&self, o: V3, d: V3, tmin: f32, tmax: f32) -> Option<Hit> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        let mut best = tmax;
        let mut hit: Option<Hit> = None;
        let mut id = 0u32;
        loop {
            let nd = &self.nodes[id as usize];
            if slab(nd, o, inv, tmin, best) {
                if nd.b > 0 {
                    let end = nd.a + nd.b;
                    for k in nd.a..end {
                        let ti = self.order[k as usize];
                        if let Some((t, u, v)) = self.tris[ti as usize].intersect(o, d, tmin, best) {
                            best = t;
                            hit = Some(Hit { t, tri: ti, u, v });
                        }
                    }
                } else if sp + 2 <= stack.len() {
                    stack[sp] = nd.right;
                    stack[sp + 1] = nd.a;
                    sp += 2;
                }
            }
            if sp == 0 {
                break;
            }
            sp -= 1;
            id = stack[sp];
        }
        hit
    }

    /// Sun shadow ray: any triangle intersected for `t ∈ (tmin, tmax)`?
    #[inline]
    fn occluded(&self, o: V3, d: V3, tmin: f32, tmax: f32) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        let mut id = 0u32;
        loop {
            let nd = &self.nodes[id as usize];
            if slab(nd, o, inv, tmin, tmax) {
                if nd.b > 0 {
                    let end = nd.a + nd.b;
                    for k in nd.a..end {
                        let ti = self.order[k as usize];
                        if self.tris[ti as usize].intersect(o, d, tmin, tmax).is_some() {
                            return true;
                        }
                    }
                } else if sp + 2 <= stack.len() {
                    stack[sp] = nd.right;
                    stack[sp + 1] = nd.a;
                    sp += 2;
                }
            }
            if sp == 0 {
                return false;
            }
            sp -= 1;
            id = stack[sp];
        }
    }
}

/// Shadow-only acceleration structure (the same world BVH), reused by `atmos` for the sun
/// visibility of its froxels without going through materials.
pub(crate) struct ShadowBvh {
    accel: Accel,
}

impl ShadowBvh {
    pub(crate) fn build(scene: &Scene) -> ShadowBvh {
        ShadowBvh { accel: Accel::build(scene) }
    }
    /// Any geometry between `o + tmin·d` and `o + tmax·d`?
    pub(crate) fn occluded(&self, o: V3, d: V3, tmin: f32, tmax: f32) -> bool {
        self.accel.occluded(o, d, tmin, tmax)
    }
}

// ================================================================== lighting

/// Real spherical harmonics (l ≤ 2), basis order used by `Lighting::sh`.
#[inline]
fn sh_basis(d: V3) -> [f32; 9] {
    let (x, y, z) = (d[0], d[1], d[2]);
    [
        0.282_094_8,
        0.488_602_5 * y,
        0.488_602_5 * z,
        0.488_602_5 * x,
        1.092_548_4 * x * y,
        1.092_548_4 * y * z,
        0.315_391_6 * (3.0 * z * z - 1.0),
        1.092_548_4 * x * z,
        0.546_274_2 * (x * x - y * y),
    ]
}

/// Direct sun calibration (see the module docs): scene-linear sun "irradiance" =
/// `sun.color · sun.strength · SUN_SCALE`; diffuse radiance `= albedo · E · max(N·L,0) / π`.
const SUN_SCALE: f32 = 0.55;

struct Lighting {
    sky: SkyModel,
    sun_dir: V3,
    sun_on: bool,
    /// RGB sun irradiance-like vector (colour · strength · SUN_SCALE, softened near the horizon)
    sun_e: [f32; 3],
    /// order-2 SH coefficients of `sky()` (already including `sky.strength`), per channel
    sh: [[f32; 9]; 3],
    /// Ambient fill: `1 + 0.9·twilight_weight`. The order-2 SH truncates the sharp twilight
    /// horizon band, so this keeps facades visibly lit by the blue-hour sky (the visible sky is
    /// `SkyModel::radiance`, untouched).
    amb_gain: f32,
}

impl Lighting {
    fn new(shot: &Shot, sun_dir: V3) -> Lighting {
        let sky = SkyModel::new(shot);
        // project the sky on the sphere (128 Fibonacci directions; below-horizon values included
        // as a faint ground bounce)
        let n = 128usize;
        let mut sh = [[0f32; 9]; 3];
        let ga = PI * (3.0 - 5.0f32.sqrt());
        for i in 0..n {
            let z = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
            let r = (1.0 - z * z).max(0.0).sqrt();
            let phi = ga * i as f32;
            let d = [r * phi.cos(), r * phi.sin(), z];
            let l = sky.radiance(d);
            let y = sh_basis(d);
            for c in 0..3 {
                for k in 0..9 {
                    sh[c][k] += l[c] * y[k];
                }
            }
        }
        let w = 4.0 * PI / n as f32;
        for c in 0..3 {
            for k in 0..9 {
                sh[c][k] *= w;
            }
        }
        let el = shot.sun.elevation;
        let sun_on = el > 0.0 && sun_dir[2] > 0.0 && shot.sun.strength > 0.0;
        let k = SUN_SCALE * shot.sun.strength.max(0.0) * smoothstep(0.0, 1.5, el);
        let sun_e = [shot.sun.color[0] * k, shot.sun.color[1] * k, shot.sun.color[2] * k];
        let amb_gain = 1.0 + 0.9 * sky.tw_w;
        Lighting { sky, sun_dir, sun_on, sun_e, sh, amb_gain }
    }

    /// `∫ sky(L)·max(N·L, 0) dω / π` from the SH projection.
    #[inline]
    fn ambient(&self, n: V3) -> [f32; 3] {
        let y = sh_basis(n);
        let (a1, a2) = (2.0 / 3.0, 0.25);
        let mut o = [0f32; 3];
        for c in 0..3 {
            let s = &self.sh[c];
            let v = s[0] * y[0] + a1 * (s[1] * y[1] + s[2] * y[2] + s[3] * y[3]) + a2 * (s[4] * y[4] + s[5] * y[5] + s[6] * y[6] + s[7] * y[7] + s[8] * y[8]);
            o[c] = (v * self.amb_gain).max(0.0);
        }
        o
    }

    #[inline]
    fn sky_rad(&self, d: V3) -> [f32; 3] {
        self.sky.radiance(d)
    }
}

/// Finite-difference bump: tilt the shading normal by `bump_s · ∇bump` along the UV tangent frame.
#[inline]
fn bump_normal(tri: &Tri, n: V3, ng: V3, name: &str, uv0: [f32; 2], rnd: f32, obj_rnd: f32, flat: bool, pos: V3, maps: &Maps, b0v: f32, bs: f32) -> V3 {
    let d1 = [tri.uv1[0] - tri.uv0[0], tri.uv1[1] - tri.uv0[1]];
    let d2 = [tri.uv2[0] - tri.uv0[0], tri.uv2[1] - tri.uv0[1]];
    let det = d1[0] * d2[1] - d2[0] * d1[1];
    let (t0, b0) = if det.abs() > 1e-9 {
        let inv = 1.0 / det;
        (mul(sub(mul(tri.e1, d2[1]), mul(tri.e2, d1[1])), inv), mul(sub(mul(tri.e2, d1[0]), mul(tri.e1, d2[0])), inv))
    } else {
        // any tangent perpendicular to n
        let a = if n[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
        (cross(a, n), cross(n, cross(a, n)))
    };
    let mut t = sub(t0, mul(n, dot(t0, n)));
    if dot(t, t) < 1e-12 {
        t = cross([0.0, 0.0, 1.0], n);
    }
    let t = norm(t);
    let mut b = norm(cross(n, t));
    if dot(b, b0) < 0.0 {
        b = neg(b);
    }
    let h = 0.03f32;
    let su = material::shade(name, &material::ShadeCtx { uv: [uv0[0] + h, uv0[1]], pos, normal: n, rnd, obj_rnd, flat, maps });
    let sv = material::shade(name, &material::ShadeCtx { uv: [uv0[0], uv0[1] + h], pos, normal: n, rnd, obj_rnd, flat, maps });
    let du = ((su.bump - b0v) / h * bs).clamp(-1.6, 1.6);
    let dv = ((sv.bump - b0v) / h * bs).clamp(-1.6, 1.6);
    let nb = norm(sub(sub(n, mul(t, du)), mul(b, dv)));
    if dot(nb, ng) > 0.02 {
        nb
    } else {
        n
    }
}

/// Shade one camera hit: materials + sun + sky ambient + environment reflection.
fn shade_hit(hit: &Hit, ro: V3, d: V3, accel: &Accel, light: &Lighting, maps: &Maps) -> [f32; 3] {
    let tri = &accel.tris[hit.tri as usize];
    let p = add(ro, mul(d, hit.t));
    let w0 = 1.0 - hit.u - hit.v;
    let uv = [
        tri.uv0[0] * w0 + tri.uv1[0] * hit.u + tri.uv2[0] * hit.v,
        tri.uv0[1] * w0 + tri.uv1[1] * hit.u + tri.uv2[1] * hit.v,
    ];
    // geometric normal, oriented toward the viewer (two-sided: winding is not trusted)
    let mut ng = norm(cross(tri.e1, tri.e2));
    if dot(ng, d) > 0.0 {
        ng = neg(ng);
    }
    let mut n = ng;
    let interp = |nn: [V3; 3]| -> V3 { norm([nn[0][0] * w0 + nn[1][0] * hit.u + nn[2][0] * hit.v, nn[0][1] * w0 + nn[1][1] * hit.u + nn[2][1] * hit.v, nn[0][2] * w0 + nn[1][2] * hit.u + nn[2][2] * hit.v]) };
    if tri.nrm != u32::MAX {
        let mut ns = interp(accel.normals[tri.nrm as usize]);
        if dot(ns, d) > 0.0 {
            ns = neg(ns);
        }
        if dot(ns, ng) > 0.0 {
            n = norm(add(mul(ng, 0.15), ns));
        }
    }
    let flat = ng[2].abs() > 0.6;
    let name = accel.names.get(tri.mat as usize).map(String::as_str).unwrap_or("");
    let s0 = material::shade(name, &material::ShadeCtx { uv, pos: p, normal: n, rnd: tri.rnd, obj_rnd: tri.obj_rnd, flat, maps });
    if BUMP_ON && s0.bump_s != 0.0 {
        n = bump_normal(tri, n, ng, name, uv, tri.rnd, tri.obj_rnd, flat, p, maps, s0.bump, s0.bump_s);
    }

    let v = neg(d); // toward the camera
    let ndv = dot(n, v).max(0.0);
    let metal = s0.metal.clamp(0.0, 1.0);
    let col = s0.col;
    // diffuse albedo and F0 (metals use col as F0, dielectrics 4 %)
    let diff = [col[0] * (1.0 - metal), col[1] * (1.0 - metal), col[2] * (1.0 - metal)];
    let f0 = [0.04 + (col[0] - 0.04) * metal, 0.04 + (col[1] - 0.04) * metal, 0.04 + (col[2] - 0.04) * metal];
    let mut out = [0f32; 3];
    // emission (HDR, no light needed)
    let es = s0.emit_s;
    for c in 0..3 {
        let e = s0.emit[c] * es;
        if e.is_finite() {
            out[c] += e.max(0.0);
        }
    }
    // ambient sky (SH hemisphere integral)
    let amb = light.ambient(n);
    for c in 0..3 {
        out[c] += diff[c] * amb[c];
    }
    // environment reflection (sharp sky reflection weighted by Fresnel and spec)
    {
        let r = sub(mul(n, 2.0 * ndv + 1e-4), v);
        let env = light.sky_rad(r);
        let rough = s0.rough.clamp(0.0, 1.0);
        let om = (1.0 - ndv).clamp(0.0, 1.0);
        let om5 = om * om * om * om * om;
        let envw = s0.spec.clamp(0.0, 1.0) * (1.0 - rough).powi(2);
        for c in 0..3 {
            let f = f0[c] + ((1.0 - rough).max(f0[c]) - f0[c]) * om5;
            let add = env[c] * f * envw;
            if add.is_finite() {
                out[c] += add.max(0.0);
            }
        }
    }
    // direct sun
    if light.sun_on {
        let ndl = dot(n, light.sun_dir);
        if ndl > 0.0 {
            let so = add(p, mul(ng, 0.035));
            if !accel.occluded(so, light.sun_dir, 0.0, 1e30) {
                let inv_pi = 1.0 / PI;
                for c in 0..3 {
                    out[c] += diff[c] * light.sun_e[c] * ndl * inv_pi;
                }
                // GGX-lite specular (Smith-Schlick masking, Schlick Fresnel)
                let hvec = norm(add(light.sun_dir, v));
                let ndh = dot(n, hvec).max(0.0);
                let vdh = dot(v, hvec).max(0.0);
                let alpha = (s0.rough * s0.rough).clamp(0.02, 1.0);
                let a2 = alpha * alpha;
                let den = ndh * ndh * (a2 - 1.0) + 1.0;
                let dggx = a2 / (PI * den.max(1e-6) * den.max(1e-6));
                let k = alpha * 0.5;
                let g1l = ndl / (ndl * (1.0 - k) + k);
                let ndvc = ndv.max(0.02);
                let g1v = ndvc / (ndvc * (1.0 - k) + k);
                let com = (1.0 - vdh).clamp(0.0, 1.0);
                let om5 = com * com * com * com * com;
                let sc = s0.spec.clamp(0.0, 1.0) * dggx * g1l * g1v / (4.0 * ndvc);
                for c in 0..3 {
                    let f = f0[c] + (1.0 - f0[c]) * om5;
                    let add = light.sun_e[c] * sc * f;
                    if add.is_finite() {
                        out[c] += add.min(64.0);
                    }
                }
            }
        }
    }
    // guard against NaN/inf from exotic material outputs
    for c in 0..3 {
        if !out[c].is_finite() || out[c] < 0.0 {
            out[c] = 0.0;
        }
    }
    out
}

// ================================================================== primary tracing

const BUMP_ON: bool = true;

#[derive(Clone, Copy)]
struct SampleCtx<'a> {
    w: usize,
    h: usize,
    spp: u32,
    sky_depth: f32,
    maps: &'a Maps,
}

fn trace_pixel(px: usize, py: usize, accel: &Accel, light: &Lighting, cam: &Camera, frame: f32, cx: &SampleCtx) -> ([f32; 3], f32) {
    let seed = (px as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (py as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ ((frame.to_bits() as u64).wrapping_mul(0x94D0_49BB_1331_11EB)) ^ 0x5EED_1234_5678_9ABC;
    let mut rng = Rng::new(seed);
    let off = [rng.f32(), rng.f32()];
    let mut sum = [0f32; 3];
    let mut dsum = 0.0f32;
    // R2 low-discrepancy sequence with a per-pixel Cranley–Patterson rotation
    const A1: f32 = 0.754_877_66;
    const A2: f32 = 0.569_840_3;
    let (wf, hf) = (cx.w as f32, cx.h as f32);
    let (pxf, pyf) = (px as f32, py as f32);
    for s in 0..cx.spp {
        let u = (off[0] + (s as f32 + 0.5) * A1).fract();
        let v = (off[1] + (s as f32 + 0.5) * A2).fract();
        let d = cam.ray(pxf, pyf, wf, hf, [u - 0.5, v - 0.5]);
        match accel.intersect(cam.loc, d, 0.01, 1e30) {
            Some(hit) => {
                let c = shade_hit(&hit, cam.loc, d, accel, light, cx.maps);
                sum[0] += c[0];
                sum[1] += c[1];
                sum[2] += c[2];
                dsum += hit.t;
            }
            None => {
                let c = light.sky_rad(d);
                sum[0] += c[0];
                sum[1] += c[1];
                sum[2] += c[2];
                dsum += cx.sky_depth;
            }
        }
    }
    let inv = 1.0 / cx.spp as f32;
    ([sum[0] * inv, sum[1] * inv, sum[2] * inv], dsum * inv)
}

/// Render one frame: BVH over `scene`, `spp` jittered samples per pixel (R2 sequence), width in
/// pixels (height = width / shot.aspect), HDR linear RGB + ray distance. `progress` receives
/// 0..1 by row bands (called from worker threads, in roughly increasing order).
pub fn render(scene: &Scene, shot: &Shot, project: &crate::project::Project, maps: &Maps, frame: f32, width: usize, spp: u32, progress: &(dyn Fn(f32) + Sync)) -> Frame {
    let w = width.max(16);
    let h = ((w as f32 / shot.aspect).round() as usize).max(8);
    let cam = Camera::from_shot(shot, project, frame);
    let accel = Arc::new(Accel::build(scene));
    let light = Lighting::new(shot, project.sun_dir());
    let spp = spp.max(1);
    let sky_depth = shot.clip[1].max(1e5);
    let mut rgb = vec![[0f32; 3]; w * h];
    let mut depth = vec![sky_depth; w * h];
    progress(0.0);
    let threads = rayon::current_num_threads().max(1);
    let chunk = (h / (threads * 6)).clamp(1, 16);
    let n_chunks = (h + chunk - 1) / chunk;
    let done = AtomicUsize::new(0);
    let report_every = (n_chunks / 50).max(1);
    let cx = SampleCtx { w, h, spp, sky_depth, maps };
    rgb.par_chunks_mut(chunk * w).zip(depth.par_chunks_mut(chunk * w)).enumerate().for_each(|(ci, (rb, db))| {
        let y0 = ci * chunk;
        let rows = rb.len() / w;
        for ry in 0..rows {
            let py = y0 + ry;
            for px in 0..w {
                let (c, dp) = trace_pixel(px, py, &accel, &light, &cam, frame, &cx);
                rb[ry * w + px] = c;
                db[ry * w + px] = dp;
            }
        }
        let k = done.fetch_add(1, Ordering::Relaxed) + 1;
        if k % report_every == 0 || k == n_chunks {
            progress(k as f32 / n_chunks as f32);
        }
    });
    progress(1.0);
    Frame { w, h, rgb, depth, cam, frame }
}

/// Convenience used by the UI/examples: the material name of a triangle of `mesh` (slot → name).
pub fn slot_name(mesh: &Mesh, slot: u16) -> &str {
    mesh.slots.get(slot as usize).map(String::as_str).unwrap_or("")
}

// ================================================================== tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Mat4;
    use crate::mesh::Builder;
    use crate::project::Project;
    use crate::scene::{Object, Scene};

    fn lum(c: [f32; 3]) -> f32 {
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    }

    #[test]
    fn sky_day_is_blue_and_bright() {
        let shot = Shot::default();
        let z = sky([0.0, 0.0, 1.0], &shot);
        let h = sky([0.0, 1.0, 0.02], &shot);
        assert!(z[2] > z[0] * 1.5 && z[2] > z[1] * 1.3, "zenith must be blue: {z:?}");
        assert!(h[0] > z[0], "horizon red should exceed zenith red: {h:?} vs {z:?}");
        assert!(lum(z) > 0.05 && lum(z) < 0.6, "zenith luminance in a sane HDR range: {}", lum(z));
        // toward the sun is brighter than away from the sun
        let az = (shot.sun.shadow_direction + 180.0).to_radians();
        let s = [az.cos() * 0.92, az.sin() * 0.92, 0.35];
        let away = [-s[0], -s[1], 0.3];
        assert!(lum(sky(s, &shot)) > lum(sky(away, &shot)) * 1.05);
    }

    #[test]
    fn sky_blue_hour_is_dusk() {
        let mut shot = Shot::default();
        shot.sun.elevation = -2.4;
        shot.sun.shadow_direction = -33.0;
        shot.sun.strength = 0.5;
        shot.sun.color = [1.0, 0.48, 0.24];
        shot.sky.strength = 0.5;
        shot.sky.saturation = 1.3;
        let z = sky([0.0, 0.0, 1.0], &shot);
        assert!(z[2] > z[0] * 2.5 && z[2] > z[1] * 1.5, "cobalt zenith: {z:?}");
        let az = (-33.0f32 + 180.0).to_radians();
        let toward = sky([az.cos(), az.sin(), 0.03], &shot);
        let away = sky([-az.cos(), -az.sin(), 0.03], &shot);
        assert!(toward[0] > toward[2] * 1.8, "warm band near the sun azimuth: {toward:?}");
        assert!(toward[0] > away[0] * 1.5, "warm side vs violet side: {toward:?} vs {away:?}");
        assert!(away[2] > away[0], "opposite horizon should be violet: {away:?}");
        // strength scales linearly
        let mut s2 = shot.clone();
        s2.sky.strength *= 2.0;
        let z2 = sky([0.0, 0.0, 1.0], &s2);
        assert!((z2[2] - z[2] * 2.0).abs() < 1e-4);
        // sun below the horizon: no direct sun
        let proj = Project { shot, ..Project::default() };
        let l = Lighting::new(&proj.shot, proj.sun_dir());
        assert!(!l.sun_on);
        // ambient on a wall facing away from the sun is still positive (blue-ish dusk light)
        let amb = l.ambient([1.0, 0.0, 0.0]);
        assert!(lum(amb) > 0.005, "dusk ambient must light facades: {amb:?}");
        assert!(amb[2] > amb[0], "dusk ambient should be bluish");
    }

    #[test]
    fn sky_saturation_and_strength() {
        let shot = Shot::default();
        let mut grey = shot.clone();
        grey.sky.saturation = 0.0;
        let c = sky([0.3, 0.5, 0.8], &grey);
        assert!((c[0] - c[1]).abs() < 1e-4 && (c[1] - c[2]).abs() < 1e-4, "saturation 0 gives grey: {c:?}");
        let mut dark = shot.clone();
        dark.sky.strength = 0.0;
        assert_eq!(sky([0.0, 0.0, 1.0], &dark), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn sh_ambient_tracks_direct_hemisphere_integral() {
        // ~15 % tolerance: order-2 SH resolves gradients and the sun halo, not sharp horizon bands
        let n_fib = 800usize;
        let ga = PI * (3.0 - 5.0f32.sqrt());
        for (el, az) in [(27.0f32, -57.5f32), (6.0, -20.0), (-2.4, -33.0)] {
            let mut shot = Shot::default();
            shot.sun.elevation = el;
            shot.sun.shadow_direction = az;
            if el < 0.0 {
                shot.sun.color = [1.0, 0.48, 0.24];
                shot.sun.strength = 0.5;
                shot.sky.strength = 0.5;
                shot.sky.saturation = 1.3;
            }
            let proj = Project { shot: shot.clone(), ..Project::default() };
            let l = Lighting::new(&shot, proj.sun_dir());
            for n in [[0.0f32, 0.0, 1.0], [0.54, -0.84, 0.0], [-0.54, 0.84, 0.0], [0.84, 0.54, 0.25]] {
                let n = norm(n);
                let mut direct = [0f32; 3];
                for i in 0..n_fib {
                    let z = 1.0 - 2.0 * (i as f32 + 0.5) / n_fib as f32;
                    let r = (1.0 - z * z).max(0.0).sqrt();
                    let phi = ga * i as f32;
                    let d = [r * phi.cos(), r * phi.sin(), z];
                    let c = dot(d, n).max(0.0);
                    if c > 0.0 {
                        let lr = sky(d, &shot);
                        for k in 0..3 {
                            direct[k] += lr[k] * c;
                        }
                    }
                }
                for k in 0..3 {
                    direct[k] *= 4.0 / n_fib as f32;
                }
                let sh = l.ambient(n);
                for k in 0..3 {
                    let want = direct[k] * l.amb_gain;
                    assert!((sh[k] - want).abs() <= 0.16 * want.max(0.02), "el {el} n {n:?} ch {k}: sh {sh:?} vs direct·gain {want} ({direct:?})");
                }
            }
        }
        // the blue-hour fill keeps facades lit; identical to the SH value for daylight
        let mut day = Shot::default();
        day.sky.strength = 0.115;
        let mut dusk = day.clone();
        dusk.sun.elevation = -2.4;
        dusk.sky.strength = 0.5;
        let ld = Lighting::new(&day, Project { shot: day.clone(), ..Project::default() }.sun_dir());
        let lk = Lighting::new(&dusk, Project { shot: dusk.clone(), ..Project::default() }.sun_dir());
        assert_eq!(ld.amb_gain, 1.0);
        assert!(lk.amb_gain > 1.5 && lk.amb_gain <= 1.9);
    }

    #[test]
    fn bvh_hits_triangle_and_reports_depth() {
        let mut b = Builder::new("t");
        b.boxx([-1.0, 10.0, -1.0], [1.0, 11.0, 1.0], "plain");
        let mesh = b.build();
        let scene = Scene { objects: vec![Object { name: "box".into(), mesh: Arc::new(mesh), matrix: Mat4::IDENTITY, obj_rnd: 0.5 }], errors: vec![] };
        let accel = Accel::build(&scene);
        assert!(accel.tris.len() >= 12);
        let hit = accel.intersect([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.01, 1e30).expect("ray hits box front face");
        assert!((hit.t - 10.0).abs() < 1e-3, "t = {}", hit.t);
        // shadow ray from behind the box toward -Y is blocked, from in front toward +Y too
        assert!(accel.occluded([0.0, 9.0, 0.0], [0.0, 1.0, 0.0], 0.0, 1e30));
        assert!(!accel.occluded([0.0, 9.0, 0.0], [0.0, -1.0, 0.0], 0.0, 1e30));
        // miss
        assert!(accel.intersect([5.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.01, 1e30).is_none());
    }

    #[test]
    fn empty_scene_renders_sky_only() {
        let proj = Project::default();
        let scene = Scene::default();
        let maps = Maps::default();
        let fr = render(&scene, &proj.shot, &proj, &maps, 1.0, 64, 2, &|_| {});
        assert_eq!(fr.w, 64);
        assert_eq!(fr.h, ((64.0 / proj.shot.aspect).round() as usize).max(8));
        assert_eq!(fr.rgb.len(), fr.w * fr.h);
        assert!(fr.depth.iter().all(|&d| d >= 1e5 - 1.0));
        // top row (sky zenith) is blue and bright
        let top = fr.rgb[fr.w / 2];
        assert!(top[2] > top[0] && lum(top) > 0.03, "sky pixel: {top:?}");
        // deterministic
        let fr2 = render(&scene, &proj.shot, &proj, &maps, 1.0, 64, 2, &|_| {});
        assert_eq!(fr.rgb, fr2.rgb);
    }

    #[test]
    fn lit_scene_is_deterministic_and_has_shadow() {
        let mut b = Builder::new("t");
        b.boxx([-100.0, -100.0, -1.0], [100.0, 100.0, 0.0], "plain");
        b.boxx([-2.0, 2.0, 0.0], [2.0, 6.0, 8.0], "plain");
        let mesh = b.build();
        let scene = Scene { objects: vec![Object { name: "city".into(), mesh: Arc::new(mesh), matrix: Mat4::IDENTITY, obj_rnd: 0.5 }], errors: vec![] };
        let maps = Maps::default();
        // look down at the box from the front (render's camera comes from `project.camera_at`)
        let mut proj = Project::default();
        proj.shot.camera_keys = vec![crate::project::CameraKey { at: 0.0, loc: [0.0, -30.0, 12.0], look: [0.0, 4.0, 4.0] }, crate::project::CameraKey { at: 1.0, loc: [0.0, -30.0, 12.0], look: [0.0, 4.0, 4.0] }];
        let shot = proj.shot.clone();
        let fr = render(&scene, &shot, &proj, &maps, 1.0, 96, 4, &|_| {});
        assert!(fr.depth.iter().any(|&d| d < 200.0), "some pixels hit the geometry");
        assert!(fr.rgb.iter().all(|c| c.iter().all(|v| v.is_finite())), "no NaN/inf pixels");
        assert!(fr.rgb.iter().any(|c| lum(*c) > 0.05), "the scene is lit");
        let fr2 = render(&scene, &shot, &proj, &maps, 1.0, 96, 4, &|_| {});
        assert_eq!(fr.rgb, fr2.rgb);
    }

    #[test]
    fn shadow_ray_removes_sun() {
        // two shading points: one with a wall between it and the sun, one open
        let mut shot = Shot::default();
        shot.sun.elevation = 30.0;
        shot.sun.shadow_direction = 0.0; // shadows fall toward +X → sun toward -X
        shot.sun.strength = 6.9;
        let proj = Project { shot: shot.clone(), ..Project::default() };
        let l = Lighting::new(&shot, proj.sun_dir());
        assert!(l.sun_on);
        // wall at x = -3..-2, from y -10..10, z 0..10; point (0,0,1) is in its shadow
        let mut b = Builder::new("t");
        b.boxx([-3.0, -10.0, 0.0], [-2.0, 10.0, 10.0], "plain");
        let scene = Scene { objects: vec![Object { name: "wall".into(), mesh: Arc::new(b.build()), matrix: Mat4::IDENTITY, obj_rnd: 0.5 }], errors: vec![] };
        let accel = Accel::build(&scene);
        let sd = proj.sun_dir();
        assert!(sd[0] < 0.0, "sun toward -X: {sd:?}");
        assert!(accel.occluded([0.0, 0.0, 1.0], sd, 0.0, 1e30), "point behind wall is shadowed");
        // the wall is 10 m tall and the sun is 30° up: at x=+5 the shadow reaches z = 10 + 0 → the
        // ray toward the sun clears the wall only above z ≈ 10 + 7·tan(30°) ≈ 14 m
        assert!(!accel.occluded([5.0, 0.0, 30.0], sd, 0.0, 1e30), "point in the open sees the sun");
        assert!(accel.occluded([5.0, 0.0, 5.0], sd, 0.0, 1e30), "low point is still behind the wall");
        // ambient is bluish and nonzero
        let amb = l.ambient([0.0, 0.0, 1.0]);
        assert!(lum(amb) > 0.05 && amb[2] > amb[0], "day ambient: {amb:?}");
        let _ = scene;
    }
}
