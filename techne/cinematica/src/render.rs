//! The engine's own renderer: pure CPU (rayon), no GPU, no Blender. Builds a BVH over the scene's
//! world triangles, traces jittered primary rays through the shot camera, shades with the
//! procedural material library (`material::shade`), the sun (shadow rays) and the analytic sky
//! (`sky`), and returns an HDR frame plus a depth buffer for the haze.
//!
//! OWNER: artista IMAGEM. Keep `Camera`, `Frame`, `sky`, `render` signatures.
//! Port notes: the kit's `render_pass.py` + Cycles produced Beauty (linear HDR, glass with fake
//! rooms), Mist/Depth, and a sun shadow map; `lib/shot.py` + `templates/shot.py` define camera,
//! sun, sky. Here one tracer replaces them: materials are evaluated per hit, the sky is analytic.
//! [`render_passes`] adds Beauty + Depth + Mist + Sunmap on top of the same integrator.
//!
//! ## Sky model (`sky`)
//! Stand-in for Blender's Multiple-Scattering sky (`sun_disc = False`, aerosol density 1.6) with
//! the sun elevation, sun colour, sky strength and sky saturation of `Shot`. The day lobe is
//! calibrated against the C8 offline Cycles probes (`SKY_PROBES`, plus the low-elevation S1/S3
//! sky patches and an offline sky grid at sun elevation 27°): eight positive linear terms —
//! blue dome + horizon gradient + neutral horizon haze, all with an azimuthal anti-solar
//! back-scatter factor, a broad aureole (μ^3.24), a narrow aureole (μ^40) with a low-elevation
//! boost, a warm horizon glow around the sun azimuth and a thin 2 %-scale horizon glow. Errors
//! against the six probes are 1.2–2.8 % of luminance. The sky is black below the horizon:
//! outdoor ground bounce comes from actual path-traced floor hits, not from an unoccluded
//! hemisphere haze. Weight is `smoothstep(-1°, 8°, el)`; `twilight` (sun below the horizon,
//! weight `(1−day)·smoothstep(−15°, −8.5°, el)`) keeps the cobalt/lavender/warm-band dusk look
//! (`w = 0.5 + 0.5·cos(az_dir − az_sun)`, profile `exp(−11·h)`), and `night` (below −15°) is a
//! faint cobalt. Then the hue/saturation node is `c' = lum + (c − lum)·sky.saturation` and the
//! background strength multiplies: `sky.strength`.
//!
//! ## Light transport (C3/C4 path tracer)
//! Deterministic unidirectional CPU path tracing, Cycles-Rust budgets: total 6 bounces, diffuse 3,
//! glossy 3, transmission 4; indirect radiance clamped at 8 (direct NEE sunlight and camera-visible
//! emission are not clamped); Russian roulette after 3 bounces; caustics off. Each vertex uses
//! Next-Event Estimation for the sun and for emissive triangles and continues through a sampled
//! BSDF:
//!   * **BSDF**: Lambert diffuse (`albedo/π`, cosine pdf) energy-budgeted against the GGX specular
//!     and coat lobes. Dielectric `spec` maps like Principled `Specular IOR Level` (`0.5 → F0
//!     0.04`, `F0 = 0.08·spec`; metals use base colour as F0); GGX NDF half-vector importance
//!     sampling uses exact separable Smith masking (`alpha = rough²`) and Schlick Fresnel, with
//!     diffuse budget `1 − 0.35·f0_avg` calibrated to the Principled white furnace (closure
//!     ~1.000 at normal incidence). Sheen/subsurface are folded into the diffuse albedo (grazing
//!     rim / warm bounce, clamped ≤ 1); translucency is a back-side Lambert lobe sampled by NEE;
//!     glass/transmission keeps the deterministic Fresnel reflection + Snell refraction split
//!     (tinted by `trans_col` on entering the glass, total internal reflection); alpha<1 keeps
//!     the deterministic `alpha·surface + (1−alpha)·background` mix.
//!   * **Sun**: the sun is a disc light of angular diameter 0.53° (radius 0.265°, Ω = 2π(1−cos r),
//!     radiance `sun_e/Ω` so diffuse NEE reduces to the kit's `albedo/π · sun_e · N·L`, with
//!     `SUN_SCALE = 0.55` unchanged). NEE samples directions uniformly in the disc, casts one
//!     shadow ray (soft penumbra) and weights against BSDF sampling with MIS. BSDF/glass rays that
//!     escape into the disc see it with the complementary MIS weight; primary camera miss rays
//!     keep the kit background (`sky().radiance`, sun disc off).
//!   * **Emitters**: triangles whose material emits (`emit · emit_s > 0`) are sampled by a power
//!     CDF (area × luminance, evaluated at the triangle centroid) for NEE at diffuse/glossy/coat
//!     vertices with MIS against BSDF hits on the same emitter (balance heuristic per lobe). The
//!     emitter list is capped deterministically (largest-area candidate triangles first, then
//!     largest power; up to 2048 sampled emitters) so sign/window-heavy scenes stay bounded; a
//!     kept emitter uses its centroid radiance for NEE, while camera/BSDF hits still evaluate the
//!     exact material emission at the hit. The emitter shadow-ray `tmax` is measured along the ray
//!     from the offset origin to the emitter plane (not from the surface point), so a face
//!     parallel to the shading normal is not self-occluded by its own triangle; secondary-vertex
//!     NEE is weighted by the accumulated path throughput.
//!   * **Sky/ambient**: diffuse cosine BSDF sampling that escapes to the sky receives the
//!     directional `sky()` with real geometry visibility (and MIS against the solar disc NEE);
//!     glossy/coat/glass reflections sample `sky()` the same way. There is no unoccluded SH sky
//!     NEE term; `Lighting::ambient` provides a deterministic 256-direction hemisphere quadrature
//!     of the sky (with blue-hour fill gain `1 + 0.9·twilight_weight`) for legacy shading,
//!     translucency and the SH-integral regression test.
//!   * **Caustics off**: a delta specular/transmission bounce (glass reflection/refraction) after
//!     any diffuse/glossy event marks the rest of that branch as a caustic chain; direct light
//!     connections (sun/emitter/sky emission, including a direct emitter hit) are suppressed along
//!     that chain until another diffuse/glossy vertex. This matches "caustics off": no
//!     diffuse/glossy-to-specular/transmission light connection is formed.
//!   * **RR / clamp**: after 3 bounces the path continues with probability `max(throughput)` and
//!     its throughput is divided by that probability; each non-delta BSDF bounce's returned
//!     radiance is clamped per channel at 8. Directly visible/emitted radiance and delta
//!     glass/alpha continuations are not clamped.
//!
//! Everything is seeded per pixel and per sample (no global RNG/thread state); rayon writes
//! fixed pixel indices and all material/emitter ordering is deterministic.

use crate::material::{self, Shade, ShadeAttrs};
use crate::math::*;
use crate::mesh::Mesh;
use crate::project::{Project, Shot};
use crate::scene::Scene;
use crate::texture::{Maps, TextureBank};
use rayon::prelude::*;
use std::collections::{BinaryHeap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Per-hit query passed to the attribute resolver of [`render_with_attrs`]. The default renderer
/// fills [`ShadeAttrs::frame`] with the rendered frame and [`ShadeAttrs::view`] with the unit
/// vector from the surface to the camera; other fields (vehicle object colour/brake/indicators,
/// village `lane`/`wood`, crowd instancer colours) must come from a hook until `Scene`/`Face`
/// carry them (see `material::ShadeAttrs`).
#[derive(Clone, Copy, Debug)]
pub struct AttrQuery<'a> {
    /// object name (`scene::Object::name`, e.g. `veiculo_0`, `pessoa_3`, `bloco_…`)
    pub object: &'a str,
    pub object_ix: usize,
    pub face_ix: usize,
    /// material name of the face (`Mesh::slots[face.mat]`)
    pub material: &'a str,
    pub uv: [f32; 2],
    pub pos: V3,
    pub normal: V3,
    /// unit vector from the shading point toward the viewer/camera (`-ray_dir`)
    pub view: V3,
    pub rnd: f32,
    pub obj_rnd: f32,
    pub frame: f32,
}

impl AttrQuery<'_> {
    /// Default attributes with the render frame and view vector filled in.
    pub fn base_attrs(&self) -> ShadeAttrs {
        ShadeAttrs {
            frame: self.frame,
            view: self.view,
            ..ShadeAttrs::default()
        }
    }
}

/// Resolver hook accepted by [`render_with_attrs`]. Use [`AttrQuery::base_attrs`] as the starting
/// point so LEDs/tickers receive the rendered frame and all materials the view vector.
pub type AttrResolver<'a> = dyn Fn(&AttrQuery<'_>) -> ShadeAttrs + Sync + 'a;

const RAY_EPS: f32 = 1e-3;
const T_MIN: f32 = 1e-4;
/// Cycles-Rust path budgets (docs/CINEMATICA_PARIDADE.md §4, C4).
const MAX_TOTAL_BOUNCES: u32 = 6;
const MAX_DIFFUSE_BOUNCES: u32 = 3;
const MAX_GLOSSY_BOUNCES: u32 = 3;
const MAX_TRANSMISSION_BOUNCES: u32 = 4;
/// Indirect radiance clamp (per channel, direct NEE sun/emission is not clamped).
const INDIRECT_CLAMP: f32 = 8.0;
/// Start Russian roulette once the path has made this many bounces.
const RR_START_BOUNCE: u32 = 3;
/// Angular radius of the sampled sun disc (0.53° diameter → 0.265° radius).
const SUN_RADIUS_RAD: f32 = 0.004_625_123;
/// Deterministic emitter-list caps: at most `EMITTER_EVAL_CAP` candidate triangles are shaded at
/// build time (largest area first), and at most `MAX_EMITTERS` survive by power.
const EMITTER_EVAL_CAP: usize = 8192;
const MAX_EMITTERS: usize = 2048;
/// Shadow-ray origins.
const SUN_SHADOW_OFFSET: f32 = 0.035;
const EMITTER_SHADOW_OFFSET: f32 = 5e-3;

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
        Camera {
            loc,
            fwd,
            right,
            up,
            lens,
            aspect,
        }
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
        norm(add(
            self.fwd,
            add(mul(self.right, 2.0 * x * hw), mul(self.up, 2.0 * y * hh)),
        ))
    }
    /// Direction through normalized image coordinates `fx, fy ∈ [-0.5, 0.5]` (x right, y up):
    /// the same mapping as [`Camera::ray`] at pixel centres, used by the froxel grids.
    #[inline]
    pub fn dir_norm(&self, fx: f32, fy: f32) -> V3 {
        let hw = 18.0 / self.lens;
        let hh = hw / self.aspect;
        norm(add(
            self.fwd,
            add(mul(self.right, 2.0 * fx * hw), mul(self.up, 2.0 * fy * hh)),
        ))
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
        let day_w = smoothstep(-1.0, 8.0, el_deg);
        let tw_w = (1.0 - day_w) * smoothstep(-15.0, -8.5, el_deg);
        let night_w = (1.0 - day_w - tw_w).max(0.0);
        let low_sun = 1.0 - smoothstep(2.0, 30.0, el_deg);
        let depth = ((-el_deg - 1.0) / 10.0).clamp(0.0, 1.0);
        let hl = (s[0] * s[0] + s[1] * s[1]).sqrt().max(1e-6);
        SkyModel {
            strength: shot.sky.strength,
            saturation: shot.sky.saturation,
            s,
            day_w,
            tw_w,
            night_w,
            low_sun,
            depth,
            sun_h: [s[0] / hl, s[1] / hl],
        }
    }

    /// Radiance of the sky in direction `dir` (scene-linear HDR, includes `sky.strength`).
    pub fn radiance(&self, dir: V3) -> [f32; 3] {
        let l = len(dir);
        let d = if l > 1e-9 {
            mul(dir, 1.0 / l)
        } else {
            [0.0, 0.0, 1.0]
        };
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
            // Below the horizon the outdoor sky is occluded by the ground. Actual ground bounce
            // comes from path-traced floor hits, so the analytic background is black there (this
            // keeps hemisphere integrals for walls/facades free of unoccluded horizon glow).
            c = [0.0; 3];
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
        // Pre-saturation day radiance calibrated against the Blender 5.3.1 Cycles
        // Multiple-Scattering sky (sun elevation 27°): C8 `SKY_PROBES`, the S1/S3
        // low-elevation sky patches and an offline sky grid. Eight linear terms:
        //   0/1/2: blue dome `(1-w)` + horizon gradient + neutral horizon haze `w`, all
        //          scaled by the azimuthal back-scatter factor `1 + ba·max(-mu,0)^bp`
        //          (anti-solar side ~7–24 % brighter than the 90° side);
        //   3: broad forward aureole `m^qb`;
        //   4: narrow aureole `m^p`;
        //   5: horizon-enhanced narrow aureole `m^p·exp(-h/Hh)`;
        //   6: warm horizon glow hugging the sun azimuth `exp(-h/Hw)·m^qw`;
        //   7: thin very-low horizon glow `exp(-h/0.02)·m^qw`.
        // `m = max(mu, 0)`, `mu = dot(dir, sun_dir)`, `h = max(dir.z, 0)`.
        let m = mu.max(0.0);
        let nm = (-mu).max(0.0);
        let w = (-h / 0.081_38).exp();
        let back = 1.0 + 0.392_64 * nm.powf(2.552_36);
        let dome = (1.0 - w) * back;
        let grad = dome * (1.0 - h).powf(2.067_47);
        let haze = w * back;
        let broad = m.powf(3.243_97);
        let narrow = m.powf(40.0);
        let narrow_low = narrow * (-h / 0.667_92).exp();
        let warm = (-h / 0.171_29).exp() * m.powf(4.201_53);
        let thin = (-h / 0.02).exp() * m.powf(4.201_53);
        let terms = [dome, grad, haze, broad, narrow, narrow_low, warm, thin];
        let coef = [
            [1.698_6, 2.521_4, 4.330_8],
            [5.479_1, 8.718_2, 12.692_4],
            [9.440_5, 9.166_1, 6.891_6],
            [2.180_6, 2.922_5, 4.359_8],
            [4.777_3, 8.329_9, 2.024_8],
            [31.560_4, 22.973_7, 32.278_2],
            [27.627_8, 31.772_8, 20.032_4],
            [68.427_3, 32.416_2, 20.623_3],
        ];
        let low0 = 1.0 - smoothstep(2.0, 30.0, 27.0);
        let lown = ((self.low_sun - low0) / (1.0 - low0)).clamp(0.0, 1.0);
        let dim = 1.0 - 0.45 * lown;
        let warm_low = [1.0, 1.0 - 0.06 * lown, 1.0 - 0.16 * lown];
        let mut c = [0f32; 3];
        for k in 0..3 {
            let mut v = 0.0f32;
            for j in 0..8 {
                v += terms[j] * coef[j][k];
            }
            c[k] = (v * dim * warm_low[k]).max(0.0);
        }
        c
    }

    #[inline]
    fn twilight(&self, d: V3, h: f32, _mu: f32) -> [f32; 3] {
        // horizontal alignment with the sun's azimuth: 1 toward the sun side, −1 opposite
        let dl = (d[0] * d[0] + d[1] * d[1]).sqrt();
        let a = if dl > 1e-5 {
            ((d[0] * self.sun_h[0] + d[1] * self.sun_h[1]) / dl).clamp(-1.0, 1.0)
        } else {
            0.0
        };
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
    /// source object index (`Accel::obj_names`) and polygon index in its mesh
    obj_ix: u32,
    face_ix: u32,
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
    [
        t.p0[0] + (t.e1[0] + t.e2[0]) * f,
        t.p0[1] + (t.e1[1] + t.e2[1]) * f,
        t.p0[2] + (t.e1[2] + t.e2[2]) * f,
    ]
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
    /// object names indexed by `Tri::obj_ix`
    obj_names: Vec<String>,
    nodes: Vec<Node>,
    order: Vec<u32>,
}

const BINS: usize = 12;
const LEAF_MAX: usize = 4;

fn build_rec(
    tris: &[Tri],
    order: &mut [u32],
    offset: usize,
    nodes: &mut Vec<Node>,
    depth: u32,
) -> u32 {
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
    nodes.push(Node {
        bmin,
        bmax,
        a: offset as u32,
        b: n as u32,
        right: 0,
    });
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
        let mut obj_names: Vec<String> = Vec::with_capacity(scene.objects.len());
        let mut intern: HashMap<String, u32> = HashMap::new();
        for (oi, o) in scene.objects.iter().enumerate() {
            obj_names.push(o.name.clone());
            let mesh: &Mesh = &o.mesh;
            let nv = mesh.verts.len();
            if nv == 0 || mesh.faces.is_empty() {
                continue;
            }
            let wv: Vec<V3> = mesh.verts.iter().map(|v| o.matrix.point(*v)).collect();
            // smoothed vertex normals (world space, area weighted) when the mesh has smooth faces
            let need_smooth = mesh.faces.iter().any(|f| f.smooth);
            let mut vn: Vec<V3> = if need_smooth {
                vec![[0.0; 3]; nv]
            } else {
                Vec::new()
            };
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
            for (fi, f) in mesh.faces.iter().enumerate() {
                let n = f.v.len();
                if n < 3 {
                    continue;
                }
                let mat = slot_ix.get(f.mat as usize).copied().unwrap_or(empty_mat);
                let uv_at = |k: usize| -> [f32; 2] { f.uv.get(k).copied().unwrap_or([0.0, 0.0]) };
                let v_at = |k: usize| -> Option<usize> {
                    f.v.get(k).map(|&i| i as usize).filter(|&i| i < nv)
                };
                let Some(i0) = v_at(0) else { continue };
                for k in 1..n - 1 {
                    let (Some(i1), Some(i2)) = (v_at(k), v_at(k + 1)) else {
                        continue;
                    };
                    let p0 = wv[i0];
                    let e1 = sub(wv[i1], p0);
                    let e2 = sub(wv[i2], p0);
                    let g = cross(e1, e2);
                    if !(dot(g, g) > 1e-20)
                        || !g[0].is_finite()
                        || !g[1].is_finite()
                        || !g[2].is_finite()
                    {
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
                    tris.push(Tri {
                        p0,
                        e1,
                        e2,
                        uv0: uv_at(0),
                        uv1: uv_at(k),
                        uv2: uv_at(k + 1),
                        rnd: f.rnd,
                        obj_rnd: o.obj_rnd,
                        mat,
                        nrm,
                        obj_ix: oi as u32,
                        face_ix: fi as u32,
                    });
                }
            }
        }
        let mut order: Vec<u32> = (0..tris.len() as u32).collect();
        let mut nodes: Vec<Node> = Vec::new();
        if !tris.is_empty() {
            nodes.reserve(tris.len().min(1 << 22) * 2 / 3 + 16);
            build_rec(&tris, &mut order, 0, &mut nodes, 0);
        }
        Accel {
            tris,
            normals,
            names,
            obj_names,
            nodes,
            order,
        }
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
                        if let Some((t, u, v)) = self.tris[ti as usize].intersect(o, d, tmin, best)
                        {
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
        ShadowBvh {
            accel: Accel::build(scene),
        }
    }
    /// Any geometry between `o + tmin·d` and `o + tmax·d`?
    pub(crate) fn occluded(&self, o: V3, d: V3, tmin: f32, tmax: f32) -> bool {
        self.accel.occluded(o, d, tmin, tmax)
    }
}

// ================================================================== lighting

/// Direct sun calibration (see the module docs): scene-linear sun "irradiance" =
/// `sun.color · sun.strength · SUN_SCALE`; diffuse radiance `= albedo · E · max(N·L,0) / π`.
const SUN_SCALE: f32 = 0.55;

struct Lighting {
    sky: SkyModel,
    sun_dir: V3,
    sun_on: bool,
    /// RGB sun irradiance-like vector (colour · strength · SUN_SCALE, softened near the horizon)
    sun_e: [f32; 3],
    /// Ambient fill: `1 + 0.9·twilight_weight` for the deterministic quadrature ambient (the
    /// blue-hour sky is not a single bright hemisphere; this keeps facades visibly lit while the
    /// visible sky is untouched). Diffuse path tracing samples `sky()` directly.
    amb_gain: f32,
    /// Orthonormal basis around `sun_dir` for sampling the solar disc.
    sun_u: V3,
    sun_v: V3,
    sun_cos: f32,
    /// Solid angle of the sampled solar disc (sr).
    sun_omega: f32,
    /// Radiance of the sampled disc (`sun_e / sun_omega`), zero when the sun is off.
    sun_rad: [f32; 3],
}

impl Lighting {
    fn new(shot: &Shot, sun_dir: V3) -> Lighting {
        let sky = SkyModel::new(shot);
        let el = shot.sun.elevation;
        let sd = norm(sun_dir);
        let sun_on = el > 0.0 && sd[2] > 0.0 && shot.sun.strength > 0.0;
        let k = SUN_SCALE * shot.sun.strength.max(0.0) * smoothstep(0.0, 1.5, el);
        let sun_e = [
            shot.sun.color[0] * k,
            shot.sun.color[1] * k,
            shot.sun.color[2] * k,
        ];
        let helper = if sd[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let sun_u = norm(cross(sd, helper));
        let sun_v = cross(sd, sun_u);
        let sun_cos = SUN_RADIUS_RAD.cos();
        let sun_omega = 2.0 * PI * (1.0 - sun_cos);
        let sun_rad = if sun_on {
            [
                sun_e[0] / sun_omega,
                sun_e[1] / sun_omega,
                sun_e[2] / sun_omega,
            ]
        } else {
            [0.0; 3]
        };
        let amb_gain = 1.0 + 0.9 * sky.tw_w;
        Lighting {
            sky,
            sun_dir: sd,
            sun_on,
            sun_e,
            amb_gain,
            sun_u,
            sun_v,
            sun_cos,
            sun_omega,
            sun_rad,
        }
    }

    /// Uniform solid-angle sample inside the solar disc.
    #[inline]
    fn sample_sun_dir(&self, rng: &mut Rng) -> V3 {
        let cos_t = 1.0 - rng.f32() * (1.0 - self.sun_cos);
        let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
        let phi = 2.0 * PI * rng.f32();
        add(
            add(mul(self.sun_dir, cos_t), mul(self.sun_u, sin_t * phi.cos())),
            mul(self.sun_v, sin_t * phi.sin()),
        )
    }

    #[inline]
    fn in_sun_disc(&self, d: V3) -> bool {
        self.sun_on && dot(d, self.sun_dir) >= self.sun_cos
    }

    #[inline]
    fn sun_pdf(&self) -> f32 {
        1.0 / self.sun_omega
    }

    /// `∫ sky(L)·max(N·L, 0) dω / π` by deterministic hemispherical quadrature (the analytic
    /// sky has a sharp horizon, so low-order SH projection would ring; 256 Fibonacci directions
    /// track the full hemisphere including the bright low sky).
    #[inline]
    fn ambient(&self, n: V3) -> [f32; 3] {
        let mut o = [0f32; 3];
        let n = if len(n) > 1e-9 {
            norm(n)
        } else {
            [0.0, 0.0, 1.0]
        };
        const N: usize = 256;
        let ga = PI * (3.0 - 5.0f32.sqrt());
        for i in 0..N {
            let z = 1.0 - 2.0 * (i as f32 + 0.5) / N as f32;
            let r = (1.0 - z * z).max(0.0).sqrt();
            let phi = ga * i as f32;
            let d = [r * phi.cos(), r * phi.sin(), z];
            let c = dot(n, d);
            if c > 0.0 {
                let l = self.sky.radiance(d);
                o[0] += l[0] * c;
                o[1] += l[1] * c;
                o[2] += l[2] * c;
            }
        }
        let k = 4.0 / N as f32 * self.amb_gain;
        [o[0] * k, o[1] * k, o[2] * k]
    }

    #[inline]
    fn sky_rad(&self, d: V3) -> [f32; 3] {
        self.sky.radiance(d)
    }
}

/// Finite-difference bump: tilt the shading normal by `bump_s · ∇bump` along the UV tangent frame.
#[inline]
fn bump_normal(
    tri: &Tri,
    n: V3,
    ng: V3,
    name: &str,
    uv0: [f32; 2],
    rnd: f32,
    obj_rnd: f32,
    flat: bool,
    pos: V3,
    maps: &Maps,
    attrs: &ShadeAttrs,
    b0v: f32,
    bs: f32,
) -> V3 {
    let d1 = [tri.uv1[0] - tri.uv0[0], tri.uv1[1] - tri.uv0[1]];
    let d2 = [tri.uv2[0] - tri.uv0[0], tri.uv2[1] - tri.uv0[1]];
    let det = d1[0] * d2[1] - d2[0] * d1[1];
    let (t0, b0) = if det.abs() > 1e-9 {
        let inv = 1.0 / det;
        (
            mul(sub(mul(tri.e1, d2[1]), mul(tri.e2, d1[1])), inv),
            mul(sub(mul(tri.e2, d1[0]), mul(tri.e1, d2[0])), inv),
        )
    } else {
        // any tangent perpendicular to n
        let a = if n[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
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
    let su = material::shade_with(
        name,
        &material::ShadeCtx {
            uv: [uv0[0] + h, uv0[1]],
            pos,
            normal: n,
            rnd,
            obj_rnd,
            flat,
            maps,
        },
        attrs,
    );
    let sv = material::shade_with(
        name,
        &material::ShadeCtx {
            uv: [uv0[0], uv0[1] + h],
            pos,
            normal: n,
            rnd,
            obj_rnd,
            flat,
            maps,
        },
        attrs,
    );
    let du = ((su.bump - b0v) / h * bs).clamp(-1.6, 1.6);
    let dv = ((sv.bump - b0v) / h * bs).clamp(-1.6, 1.6);
    let nb = norm(sub(sub(n, mul(t, du)), mul(b, dv)));
    if dot(nb, ng) > 0.02 {
        nb
    } else {
        n
    }
}

/// GGX-lite direct sun specular (kept for the legacy `shade_surface` reference helper used by
/// the regression test of the extended Shade fields; the path tracer uses the BSDF below).
#[inline]
#[allow(dead_code)]
fn ggx_sun_spec(
    light: &Lighting,
    n: V3,
    v: V3,
    ndl: f32,
    ndv: f32,
    rough: f32,
    spec_w: f32,
    f0: V3,
) -> V3 {
    let hvec = norm(add(light.sun_dir, v));
    let ndh = dot(n, hvec).max(0.0);
    let vdh = dot(v, hvec).max(0.0);
    let alpha = (rough * rough).clamp(0.02, 1.0);
    let a2 = alpha * alpha;
    let den = ndh * ndh * (a2 - 1.0) + 1.0;
    let dggx = a2 / (PI * den.max(1e-6) * den.max(1e-6));
    let k = alpha * 0.5;
    let g1l = ndl / (ndl * (1.0 - k) + k);
    let ndvc = ndv.max(0.02);
    let g1v = ndvc / (ndvc * (1.0 - k) + k);
    let com = (1.0 - vdh).clamp(0.0, 1.0);
    let om5 = com * com * com * com * com;
    let sc = spec_w.clamp(0.0, 1.0) * dggx * g1l * g1v / (4.0 * ndvc);
    let mut out = [0f32; 3];
    for c in 0..3 {
        let f = f0[c] + (1.0 - f0[c]) * om5;
        let a = light.sun_e[c] * sc * f;
        if a.is_finite() {
            out[c] = a.min(64.0);
        }
    }
    out
}

// ================================================================== material -> radiance

/// Legacy one-bounce surface radiance reference (kept for the extended Shade-field regression
/// test; the path tracer uses the BSDF below).
#[allow(dead_code)]
fn shade_surface(s: &Shade, n: V3, ng: V3, p: V3, v: V3, light: &Lighting, accel: &Accel) -> V3 {
    let ndv = dot(n, v).max(0.0);
    let metal = s.metal.clamp(0.0, 1.0);
    let col = s.col;
    let diff = [
        col[0] * (1.0 - metal),
        col[1] * (1.0 - metal),
        col[2] * (1.0 - metal),
    ];
    let f0 = [
        0.04 + (col[0] - 0.04) * metal,
        0.04 + (col[1] - 0.04) * metal,
        0.04 + (col[2] - 0.04) * metal,
    ];
    let mut out = [0f32; 3];
    let amb = light.ambient(n);
    for c in 0..3 {
        out[c] += diff[c] * amb[c];
    }
    // environment reflection (sharp sky reflection weighted by Fresnel and spec)
    let r = norm(sub(mul(n, 2.0 * ndv + 1e-4), v));
    let env = light.sky_rad(r);
    let rough = s.rough.clamp(0.0, 1.0);
    let om = (1.0 - ndv).clamp(0.0, 1.0);
    let om5 = om * om * om * om * om;
    let envw = s.spec.clamp(0.0, 1.0) * (1.0 - rough).powi(2);
    for c in 0..3 {
        let f = f0[c] + ((1.0 - rough).max(f0[c]) - f0[c]) * om5;
        let a = env[c] * f * envw;
        if a.is_finite() {
            out[c] += a.max(0.0);
        }
    }
    // clear coat: extra sharp dielectric reflection layer (Coat Weight / Coat Roughness)
    let coat = s.coat.clamp(0.0, 1.0);
    let coat_rough = s.coat_rough.clamp(0.0, 1.0);
    if coat > 0.0 {
        let fcoat = 0.04 + 0.96 * om5;
        let cw = coat * (1.0 - 0.5 * coat_rough);
        for c in 0..3 {
            let a = env[c] * fcoat * cw;
            if a.is_finite() {
                out[c] += a.max(0.0);
            }
        }
    }
    // cloth sheen: grazing-angle rim scatter, roughly white-mixed with the cloth colour
    let sheen = s.sheen.clamp(0.0, 1.0);
    let sheen_rim = if sheen > 0.0 {
        let pwr = 1.0 + 3.0 * (1.0 - s.sheen_rough.clamp(0.0, 1.0));
        let rim = om.powf(pwr);
        let sc = mixc(col, [1.0, 1.0, 1.0], 0.35);
        for c in 0..3 {
            out[c] += sc[c] * amb[c] * sheen * rim * 0.5;
        }
        rim
    } else {
        0.0
    };
    // subsurface scattering approximation: warm wrapped diffuse + stronger sky bleed
    let sss = s.subsurface.clamp(0.0, 1.0);
    let sss_k = if sss > 0.0 {
        sss * (0.45 + 0.55 * (s.subsurface_scale * 40.0).clamp(0.0, 1.0))
    } else {
        0.0
    };
    const SSS_TINT: V3 = [1.12, 0.88, 0.78];
    if sss_k > 0.0 {
        for c in 0..3 {
            out[c] += diff[c] * SSS_TINT[c] * amb[c] * sss_k * 0.35;
        }
    }
    // translucency: sky light diffused through a thin surface (seen from the front)
    let tr = s.translucency.clamp(0.0, 1.0);
    let tcol = s.translucent_col;
    if tr > 0.0 {
        let amb_back = light.ambient(neg(n));
        for c in 0..3 {
            out[c] += tcol[c] * amb_back[c] * tr * 0.5;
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
                let spec = ggx_sun_spec(light, n, v, ndl, ndv, s.rough, s.spec, f0);
                for c in 0..3 {
                    out[c] += spec[c];
                }
                if coat > 0.0 {
                    let coat_spec =
                        ggx_sun_spec(light, n, v, ndl, ndv, coat_rough, coat, [0.04, 0.04, 0.04]);
                    for c in 0..3 {
                        out[c] += coat_spec[c];
                    }
                }
                if sheen > 0.0 {
                    let sc = mixc(col, [1.0, 1.0, 1.0], 0.35);
                    for c in 0..3 {
                        out[c] += sc[c] * light.sun_e[c] * ndl * inv_pi * sheen * sheen_rim * 0.5;
                    }
                }
                if sss_k > 0.0 {
                    for c in 0..3 {
                        out[c] +=
                            diff[c] * SSS_TINT[c] * light.sun_e[c] * ndl * inv_pi * sss_k * 0.35;
                    }
                }
            }
        }
        // backlit translucency: sun on the opposite side of a thin surface (birds, leaves,
        // litter, cloth, blinds). Cast the shadow ray from the back face, accepting the light
        // that passes through the sheet instead of being blocked by it.
        if tr > 0.0 {
            let ndl_back = -ndl;
            if ndl_back > 0.0 {
                let so = sub(p, mul(ng, 0.035));
                if !accel.occluded(so, light.sun_dir, 0.0, 1e30) {
                    let inv_pi = 1.0 / PI;
                    for c in 0..3 {
                        out[c] += tcol[c] * light.sun_e[c] * ndl_back * inv_pi * tr * 0.8;
                    }
                }
            }
        }
    }
    for c in 0..3 {
        if !out[c].is_finite() || out[c] < 0.0 {
            out[c] = 0.0;
        }
    }
    out
}

/// Scene-linear modulation factor between a material's fallback colour (built from the average
/// artwork colour) and the loaded image average. Multiplying the sampled artwork by this ratio
/// keeps the procedural dirt/grade/emission modulation of the material while replacing its flat
/// average with the actual pixels. If the image has no energy in a channel, the factor is 1.
#[inline]
fn image_mod(orig: V3, avg: V3) -> V3 {
    let mut m = [1.0f32; 3];
    for c in 0..3 {
        if avg[c] > 1e-3 {
            m[c] = (orig[c] / avg[c]).clamp(0.0, 4.0);
        }
    }
    m
}

/// Per-material UV handling that differs from raw UV (scrolling LED tickers / side strips have
/// the frame offset baked into the shader graph in the kit).
#[inline]
fn image_uv(name: &str, path: &str, uv: [f32; 2], frame: f32) -> ([f32; 2], bool) {
    let mut u = uv[0];
    let mut v = uv[1];
    let mut wrap = false;
    if path.ends_with("ticker.png") {
        wrap = true;
        match name {
            "led_ticker" => u = u * 0.40 + 0.10 + frame * 0.0036,
            "led_ticker2" => u = u * 0.40 + 0.55 - frame * 0.0025,
            _ => {}
        }
    } else if path.ends_with("bb1_side.png") && name == "led_side" {
        wrap = true;
        v += frame * 0.0007;
    }
    ([u, v], wrap)
}

/// Replace/augment a material's average fallback with the PNG artwork it references.
/// `albedo_image` modulates `Shade::col`, `emission_image` modulates `Shade::emit`, and all
/// `extra_images` are loaded into the cache. If a file is missing or invalid the material's
/// deterministic scene-linear average fallback is kept unchanged.
fn apply_shade_images(s: &mut Shade, bank: &TextureBank, uv: [f32; 2], frame: f32, name: &str) {
    for p in s.extra_images {
        let _ = bank.load(p);
    }
    let mut albedo = s.albedo_image;
    if albedo.is_none() && s.emission_image.is_none() {
        // material exposing only auxiliary images: use the first as its albedo
        albedo = s.extra_images.first().copied();
    }
    if let Some(path) = albedo {
        if let Some(img) = bank.load(path) {
            let (iuv, wrap) = image_uv(name, path, uv, frame);
            let tex = img.sample_wrap(iuv, wrap);
            let m = image_mod(s.col, img.mean());
            for c in 0..3 {
                let v = tex[c] * m[c];
                if v.is_finite() {
                    s.col[c] = v.clamp(0.0, 1.0);
                }
            }
        }
    }
    if let Some(path) = s.emission_image {
        if let Some(img) = bank.load(path) {
            let (iuv, wrap) = image_uv(name, path, uv, frame);
            let tex = img.sample_wrap(iuv, wrap);
            let m = image_mod(s.emit, img.mean());
            for c in 0..3 {
                let v = tex[c] * m[c];
                if v.is_finite() {
                    s.emit[c] = v.clamp(0.0, 32.0);
                }
            }
        }
    }
}

/// Ideal specular reflection of `d` around `n` (n faces the incident side).
#[inline]
fn reflect_dir(d: V3, n: V3) -> V3 {
    norm(sub(d, mul(n, 2.0 * dot(d, n))))
}

/// Snell refraction of `d` through a surface with normal `n` (facing the incident side), with
/// `eta = n_incident / n_transmitted`. Returns `None` for total internal reflection.
fn refract_dir(d: V3, n: V3, eta: f32) -> Option<V3> {
    let cosi = (-dot(n, d)).max(0.0);
    let sin2 = eta * eta * (1.0 - cosi * cosi).max(0.0);
    if sin2 > 1.0 {
        return None;
    }
    let cost = (1.0 - sin2).max(0.0).sqrt();
    let t = add(mul(d, eta), mul(n, eta * cosi - cost));
    if len(t) < 1e-6 {
        return None;
    }
    Some(norm(t))
}

// ================================================================== path tracer (C3/C4)

/// Per-render immutable shading environment (replaces the old one-bounce `TraceCtx`).
#[derive(Clone, Copy)]
struct ShadeEnv<'a> {
    accel: &'a Accel,
    maps: &'a Maps,
    bank: &'a TextureBank,
    frame: f32,
    attrs: &'a AttrResolver<'a>,
}

#[derive(Clone, Copy)]
struct Shaded {
    p: V3,
    n: V3,
    ng: V3,
    shade: Shade,
    tri_ix: u32,
}

/// Material evaluation + bump + attrs at an arbitrary point of a triangle. `d` is the incident
/// ray direction (the shading normal is oriented against it; `view = -d`).
fn shade_tri(env: &ShadeEnv, tri_ix: u32, p: V3, u: f32, v: f32, d: V3) -> Shaded {
    let accel = env.accel;
    let tri = &accel.tris[tri_ix as usize];
    let w0 = 1.0 - u - v;
    let uv = [
        tri.uv0[0] * w0 + tri.uv1[0] * u + tri.uv2[0] * v,
        tri.uv0[1] * w0 + tri.uv1[1] * u + tri.uv2[1] * v,
    ];
    let mut ng = norm(cross(tri.e1, tri.e2));
    if dot(ng, d) > 0.0 {
        ng = neg(ng);
    }
    let mut n = ng;
    if tri.nrm != u32::MAX {
        let nn = &accel.normals[tri.nrm as usize];
        let mut ns = norm([
            nn[0][0] * w0 + nn[1][0] * u + nn[2][0] * v,
            nn[0][1] * w0 + nn[1][1] * u + nn[2][1] * v,
            nn[0][2] * w0 + nn[1][2] * u + nn[2][2] * v,
        ]);
        if dot(ns, d) > 0.0 {
            ns = neg(ns);
        }
        if dot(ns, ng) > 0.0 {
            n = norm(add(mul(ng, 0.15), ns));
        }
    }
    let flat = ng[2].abs() > 0.6;
    let name = accel
        .names
        .get(tri.mat as usize)
        .map(String::as_str)
        .unwrap_or("");
    let object = accel
        .obj_names
        .get(tri.obj_ix as usize)
        .map(String::as_str)
        .unwrap_or("");
    let view = neg(d);
    let q = AttrQuery {
        object,
        object_ix: tri.obj_ix as usize,
        face_ix: tri.face_ix as usize,
        material: name,
        uv,
        pos: p,
        normal: n,
        view,
        rnd: tri.rnd,
        obj_rnd: tri.obj_rnd,
        frame: env.frame,
    };
    let mut attrs = (env.attrs)(&q);
    attrs.view = view;
    let mut s = material::shade_with(
        name,
        &material::ShadeCtx {
            uv,
            pos: p,
            normal: n,
            rnd: tri.rnd,
            obj_rnd: tri.obj_rnd,
            flat,
            maps: env.maps,
        },
        &attrs,
    );
    apply_shade_images(&mut s, env.bank, uv, env.frame, name);
    if BUMP_ON && s.bump_s != 0.0 {
        n = bump_normal(
            tri,
            n,
            ng,
            name,
            uv,
            tri.rnd,
            tri.obj_rnd,
            flat,
            p,
            env.maps,
            &attrs,
            s.bump,
            s.bump_s,
        );
    }
    Shaded {
        p,
        n,
        ng,
        shade: s,
        tri_ix,
    }
}

#[inline]
fn emit_radiance(s: &Shade) -> V3 {
    let mut e = [0f32; 3];
    for c in 0..3 {
        let v = s.emit[c] * s.emit_s;
        if v.is_finite() && v > 0.0 {
            e[c] = v;
        }
    }
    e
}

#[inline]
fn sanitize_radiance(mut v: V3) -> V3 {
    for c in 0..3 {
        if !v[c].is_finite() || v[c] < 0.0 {
            v[c] = 0.0;
        }
    }
    v
}

#[inline]
fn cmul(a: V3, b: V3) -> V3 {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

#[inline]
fn max_channel(v: V3) -> f32 {
    v[0].max(v[1]).max(v[2])
}

/// Indirect radiance clamp (per channel); direct NEE sun/emission is added outside this clamp.
#[inline]
fn clamp_indirect(v: V3) -> V3 {
    let v = sanitize_radiance(v);
    [
        v[0].min(INDIRECT_CLAMP),
        v[1].min(INDIRECT_CLAMP),
        v[2].min(INDIRECT_CLAMP),
    ]
}

// ---------------------------------------------------------------- emitters (power CDF)

#[derive(Clone, Copy)]
struct Emitter {
    tri: u32,
    area: f32,
    emit: V3,
    power: f32,
    /// unit triangle normal (unoriented: emission is two-sided)
    n: V3,
}

struct Emitters {
    list: Vec<Emitter>,
    /// prefix sums of `power` (last = total_power)
    cdf: Vec<f32>,
    total_power: f32,
    /// triangle index → emitter list index (only kept emitters)
    bridge: HashMap<u32, u32>,
}

impl Emitters {
    fn empty() -> Emitters {
        Emitters {
            list: Vec::new(),
            cdf: Vec::new(),
            total_power: 0.0,
            bridge: HashMap::new(),
        }
    }

    /// True if the material might emit at some point (checked with a few deterministic sample
    /// points for the unique material names of the scene; known conditional pane families are
    /// always candidates).
    fn name_may_emit(name: &str, maps: &Maps, frame: f32) -> bool {
        if name.is_empty() || name.starts_with("__const:") {
            return false;
        }
        // Glass panes in the kit carry a per-pane random lit factor (often < 10 %); winter
        // windows are also conditional. Keep their whole family as candidates.
        if name.contains("glass")
            || name.contains("win")
            || name == "bd_lit"
            || name == "bd_lit_cool"
        {
            return true;
        }
        let attrs = ShadeAttrs {
            frame,
            ..ShadeAttrs::default()
        };
        const N: usize = 8;
        for i in 0..N {
            let f = (i as f32 + 0.37) / N as f32;
            let uv = [(f * 3.0 + 0.13).fract(), (f * 5.0 + 0.41).fract()];
            let pos = [f * 13.0 - 4.0, (f * 7.0).sin() * 5.0, f * 4.0 + 0.3];
            let ctx = material::ShadeCtx {
                uv,
                pos,
                normal: [0.0, 0.0, 1.0],
                rnd: (f * 1.7 + 0.21).fract(),
                obj_rnd: (f * 2.3 + 0.61).fract(),
                flat: i % 2 == 0,
                maps,
            };
            let sh = material::shade_with(name, &ctx, &attrs);
            if sh.emission_image.is_some() {
                return true;
            }
            if sh.emit_s.is_finite()
                && sh.emit_s > 1e-6
                && sh.emit.iter().any(|&v| v.is_finite() && v > 1e-6)
            {
                return true;
            }
        }
        false
    }

    /// Build a deterministic power-CDF emitter list: candidate triangles are ranked by area
    /// (top `EMITTER_EVAL_CAP`, deterministic tie-break by triangle index), shaded at their
    /// centroid for radiance, kept by power (top `MAX_EMITTERS`) and ordered by triangle index.
    fn build(env: &ShadeEnv) -> Emitters {
        let accel = env.accel;
        if accel.tris.is_empty() || accel.names.is_empty() {
            return Emitters::empty();
        }
        let mut candidate = vec![false; accel.names.len()];
        let mut any = false;
        for (i, name) in accel.names.iter().enumerate() {
            let ok = Emitters::name_may_emit(name, env.maps, env.frame);
            candidate[i] = ok;
            any |= ok;
        }
        if !any {
            return Emitters::empty();
        }
        // Min-heap of the best candidates by (area, tri) — `Cand::cmp` is reversed so `peek()`
        // is the worst kept candidate.
        #[derive(Clone, Copy)]
        struct Cand {
            area: f32,
            tri: u32,
        }
        impl PartialEq for Cand {
            fn eq(&self, other: &Self) -> bool {
                self.area.to_bits() == other.area.to_bits() && self.tri == other.tri
            }
        }
        impl Eq for Cand {}
        impl Ord for Cand {
            fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                other
                    .area
                    .total_cmp(&self.area)
                    .then_with(|| other.tri.cmp(&self.tri))
            }
        }
        impl PartialOrd for Cand {
            fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(other))
            }
        }
        let mut heap: BinaryHeap<Cand> = BinaryHeap::with_capacity(EMITTER_EVAL_CAP + 1);
        for (ti, tri) in accel.tris.iter().enumerate() {
            if !candidate.get(tri.mat as usize).copied().unwrap_or(false) {
                continue;
            }
            let cross = cross(tri.e1, tri.e2);
            let area = 0.5 * len(cross);
            if !(area.is_finite() && area > 1e-10) {
                continue;
            }
            let c = Cand {
                area,
                tri: ti as u32,
            };
            if heap.len() < EMITTER_EVAL_CAP {
                heap.push(c);
            } else if let Some(worst) = heap.peek().copied() {
                let better = area > worst.area || (area == worst.area && (ti as u32) > worst.tri);
                if better {
                    heap.pop();
                    heap.push(c);
                }
            }
        }
        let mut cands = heap.into_vec();
        cands.sort_by_key(|c| c.tri);
        let mut list: Vec<Emitter> = Vec::with_capacity(cands.len().min(MAX_EMITTERS));
        let inv3 = 1.0f32 / 3.0;
        for c in cands {
            let ti = c.tri;
            let tri = &accel.tris[ti as usize];
            let p = add(tri.p0, mul(add(tri.e1, tri.e2), inv3));
            let cross = cross(tri.e1, tri.e2);
            let area = 0.5 * len(cross);
            if !(area.is_finite() && area > 1e-10) {
                continue;
            }
            let mut n = norm(cross);
            if !n.iter().all(|v| v.is_finite()) {
                n = [0.0, 0.0, 1.0];
            }
            let d = neg(n);
            let sh = shade_tri(env, ti, p, inv3, inv3, d);
            let emit = emit_radiance(&sh.shade);
            let lum = 0.2126 * emit[0] + 0.7152 * emit[1] + 0.0722 * emit[2];
            if !(lum.is_finite() && lum > 1e-7) {
                continue;
            }
            let power = lum * area;
            if !(power.is_finite() && power > 1e-7) {
                continue;
            }
            list.push(Emitter {
                tri: ti,
                area,
                emit,
                power,
                n,
            });
        }
        if list.len() > MAX_EMITTERS {
            list.sort_by(|a, b| b.power.total_cmp(&a.power).then_with(|| a.tri.cmp(&b.tri)));
            list.truncate(MAX_EMITTERS);
            list.sort_by_key(|e| e.tri);
        }
        let mut cdf = Vec::with_capacity(list.len());
        let mut total = 0.0f32;
        let mut bridge = HashMap::with_capacity(list.len());
        for (i, e) in list.iter().enumerate() {
            total += e.power;
            cdf.push(total);
            bridge.insert(e.tri, i as u32);
        }
        if !(total.is_finite() && total > 0.0) {
            return Emitters::empty();
        }
        Emitters {
            list,
            cdf,
            total_power: total,
            bridge,
        }
    }

    #[inline]
    fn sample(&self, u: f32) -> Option<usize> {
        if self.list.is_empty() || !(self.total_power > 0.0) {
            return None;
        }
        let target = u.clamp(0.0, 0.999_999) * self.total_power;
        let idx = self.cdf.partition_point(|&c| c <= target);
        Some(idx.min(self.list.len() - 1))
    }

    /// Solid-angle pdf of sampling `to` (on emitter `idx`) from `from`, with the caller-provided
    /// absolute cosine at the light triangle.
    #[inline]
    fn dir_pdf(&self, idx: usize, from: V3, to: V3, cos_light: f32) -> f32 {
        let Some(e) = self.list.get(idx) else {
            return 0.0;
        };
        let dv = sub(to, from);
        let d2 = dot(dv, dv);
        if d2 <= 1e-12 || cos_light <= 1e-6 || !(self.total_power > 0.0) {
            return 0.0;
        }
        let p_area = (e.power / self.total_power) / e.area;
        let p = p_area * d2 / cos_light;
        if p.is_finite() && p > 0.0 {
            p
        } else {
            0.0
        }
    }
}

#[inline]
fn emitter_point(tri: &Tri, rng: &mut Rng) -> V3 {
    let r1 = rng.f32().sqrt();
    let r2 = rng.f32();
    let u = r1 * (1.0 - r2);
    let v = r1 * r2;
    add(tri.p0, add(mul(tri.e1, u), mul(tri.e2, v)))
}

// ---------------------------------------------------------------- BSDF (Lambert + GGX + coat)

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lobe {
    Diffuse,
    Spec,
    Coat,
}

#[derive(Clone, Copy)]
struct Bsdf {
    n: V3,
    alb: V3,
    f0: V3,
    alpha: f32,
    ws: f32,
    alpha_c: f32,
    wc: f32,
    p_diff: f32,
    p_spec: f32,
    p_coat: f32,
}

#[inline]
fn lum_v3(v: V3) -> f32 {
    0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]
}

#[inline]
fn onb(n: V3) -> (V3, V3) {
    let a = if n[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let t = norm(cross(a, n));
    let b = cross(n, t);
    (t, b)
}

/// Cosine-weighted hemisphere sample around `n`.
#[inline]
fn cosine_dir(n: V3, u1: f32, u2: f32) -> V3 {
    let (t, b) = onb(n);
    let r = u1.max(0.0).sqrt();
    let phi = 2.0 * PI * u2;
    let x = r * phi.cos();
    let y = r * phi.sin();
    let z = (1.0 - u1.clamp(0.0, 1.0)).max(0.0).sqrt();
    norm(add(add(mul(t, x), mul(b, y)), mul(n, z)))
}

/// GGX NDF half-vector sample around `n` with roughness-parameter `alpha`.
#[inline]
fn sample_ggx_half(n: V3, alpha: f32, u1: f32, u2: f32) -> V3 {
    let a = alpha.max(1e-4);
    let a2 = a * a;
    let u = u1.clamp(0.0, 0.999_999);
    let cos_t = ((1.0 - u) / (1.0 + (a2 - 1.0) * u)).max(0.0).sqrt();
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let phi = 2.0 * PI * u2;
    let (t, b) = onb(n);
    norm(add(
        add(mul(t, sin_t * phi.cos()), mul(b, sin_t * phi.sin())),
        mul(n, cos_t),
    ))
}

#[inline]
fn ggx_d(ndh: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let den = ndh * ndh * (a2 - 1.0) + 1.0;
    let den = den.max(1e-6);
    a2 / (PI * den * den)
}

#[inline]
fn smith_g1(cos: f32, alpha: f32) -> f32 {
    // Exact separable Smith GGX masking for `alpha = roughness²` (NDF uses alpha²).
    let c = cos.max(0.0);
    if c <= 0.0 {
        return 0.0;
    }
    let a2 = alpha * alpha;
    let root = (a2 + (1.0 - a2) * c * c).max(0.0).sqrt();
    2.0 * c / (c + root)
}

#[inline]
fn fresnel_schlick(f0: V3, cos_dh: f32) -> V3 {
    let m = (1.0 - cos_dh.clamp(0.0, 1.0)).max(0.0);
    let m2 = m * m;
    let m5 = m2 * m2 * m;
    [
        f0[0] + (1.0 - f0[0]) * m5,
        f0[1] + (1.0 - f0[1]) * m5,
        f0[2] + (1.0 - f0[2]) * m5,
    ]
}

impl Bsdf {
    fn new(s: &Shade, n: V3, v: V3, allow_d: bool, allow_g: bool) -> Bsdf {
        let col = [
            s.col[0].clamp(0.0, 1.0),
            s.col[1].clamp(0.0, 1.0),
            s.col[2].clamp(0.0, 1.0),
        ];
        let metal = if s.metal.is_finite() {
            s.metal.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let ws = if allow_g && s.spec.is_finite() {
            s.spec.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let wc = if allow_g && s.coat.is_finite() {
            s.coat.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let rough = if s.rough.is_finite() {
            s.rough.clamp(0.0, 1.0)
        } else {
            0.62
        };
        let alpha = (rough * rough).clamp(0.02, 1.0);
        let coat_rough = if s.coat_rough.is_finite() {
            s.coat_rough.clamp(0.0, 1.0)
        } else {
            0.06
        };
        let alpha_c = (coat_rough * coat_rough).clamp(0.02, 1.0);
        let ndv = dot(n, v).clamp(0.0, 1.0);
        let om = (1.0 - ndv).clamp(0.0, 1.0);
        let sheen_w = if allow_d && s.sheen.is_finite() {
            let sr = if s.sheen_rough.is_finite() {
                s.sheen_rough.clamp(0.0, 1.0)
            } else {
                0.45
            };
            let pwr = 1.0 + 3.0 * (1.0 - sr);
            (s.sheen.clamp(0.0, 1.0) * om.powf(pwr) * 0.5).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let sheen_col = [
            0.65 * col[0] + 0.35,
            0.65 * col[1] + 0.35,
            0.65 * col[2] + 0.35,
        ];
        const SSS_TINT: V3 = [1.12, 0.88, 0.78];
        let sss = if s.subsurface.is_finite() {
            s.subsurface.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let sss_scale = if s.subsurface_scale.is_finite() {
            s.subsurface_scale.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let sss_k = sss * (0.45 + 0.55 * (sss_scale * 40.0).clamp(0.0, 1.0));
        let mut f0 = [0f32; 3];
        let mut f0_avg = [0f32; 3];
        let mut alb = [0f32; 3];
        let spec_on = ws > 1e-4;
        let coat_favg = 0.04 + 0.96 * 0.05;
        for c in 0..3 {
            // Principled Specular IOR Level: 0.5 -> F0 0.04; metals use base colour as F0.
            let fd = (0.08 * ws).clamp(0.0, 1.0);
            f0[c] = (fd + (col[c] - fd) * metal).clamp(0.0, 1.0);
            let fa = (f0[c] + (1.0 - f0[c]) * 0.05).clamp(0.0, 1.0);
            f0_avg[c] = if spec_on { fa } else { 0.0 };
            let budget = (1.0 - 0.35 * f0_avg[c] - wc * coat_favg).clamp(0.0, 1.0);
            let mut a = col[c] * (1.0 - metal) * budget;
            if sss_k > 0.0 {
                a = (a * (1.0 + SSS_TINT[c] * sss_k * 0.35)).min(1.0);
            }
            if sheen_w > 0.0 {
                a = (a * (1.0 - sheen_w) + sheen_col[c].clamp(0.0, 1.0) * sheen_w).min(1.0);
            }
            alb[c] = if allow_d { a.clamp(0.0, 1.0) } else { 0.0 };
        }
        let e_d = if allow_d { lum_v3(alb) } else { 0.0 };
        let e_g = if ws > 0.0 { lum_v3(f0_avg) } else { 0.0 };
        let e_c = if wc > 0.0 { wc * coat_favg } else { 0.0 };
        let ed = if e_d > 1e-7 { e_d } else { 0.0 };
        let eg = if e_g > 1e-7 { e_g } else { 0.0 };
        let ec = if e_c > 1e-7 { e_c } else { 0.0 };
        let total = ed + eg + ec;
        let (p_diff, p_spec, p_coat) = if total > 1e-9 {
            (ed / total, eg / total, ec / total)
        } else {
            (0.0, 0.0, 0.0)
        };
        Bsdf {
            n,
            alb,
            f0,
            alpha,
            ws: if allow_g && spec_on { 1.0 } else { 0.0 },
            alpha_c,
            wc: if allow_g { wc } else { 0.0 },
            p_diff,
            p_spec,
            p_coat,
        }
    }

    #[inline]
    fn has_energy(&self) -> bool {
        self.p_diff + self.p_spec + self.p_coat > 1e-7
    }

    #[inline]
    fn lobe_prob(&self, lobe: Lobe) -> f32 {
        match lobe {
            Lobe::Diffuse => self.p_diff,
            Lobe::Spec => self.p_spec,
            Lobe::Coat => self.p_coat,
        }
    }

    /// `(f_j, pdf_j)` for lobe `j` (without the lobe selection probability); f is the BRDF and
    /// pdf is the solid-angle density of sampling directions from that lobe around `n`.
    #[inline]
    fn lobe_f_pdf(&self, v: V3, l: V3, lobe: Lobe) -> (V3, f32) {
        let n = self.n;
        let cos_v = dot(n, v);
        let cos_l = dot(n, l);
        if cos_v <= 1e-6 || cos_l <= 1e-6 {
            return ([0.0; 3], 0.0);
        }
        match lobe {
            Lobe::Diffuse => {
                if self.p_diff <= 0.0 {
                    return ([0.0; 3], 0.0);
                }
                let inv_pi = 1.0 / PI;
                (
                    [
                        self.alb[0] * inv_pi,
                        self.alb[1] * inv_pi,
                        self.alb[2] * inv_pi,
                    ],
                    cos_l * inv_pi,
                )
            }
            Lobe::Spec | Lobe::Coat => {
                let (w, alpha, f0) = if lobe == Lobe::Spec {
                    (self.ws, self.alpha, self.f0)
                } else {
                    (self.wc, self.alpha_c, [0.04f32, 0.04, 0.04])
                };
                if w <= 0.0 || self.lobe_prob(lobe) <= 0.0 {
                    return ([0.0; 3], 0.0);
                }
                let _ = w;
                let h = norm(add(v, l));
                let ndh = dot(n, h);
                let vdh = dot(v, h);
                if ndh <= 1e-6 || vdh <= 1e-6 {
                    return ([0.0; 3], 0.0);
                }
                let d = ggx_d(ndh, alpha);
                let g = smith_g1(cos_l, alpha) * smith_g1(cos_v, alpha) / (4.0 * cos_l * cos_v);
                let f = fresnel_schlick(f0, vdh);
                let w_brdf = if lobe == Lobe::Spec { 1.0 } else { w };
                let common = w_brdf * d * g;
                let brdf = [f[0] * common, f[1] * common, f[2] * common];
                let pdf = d * ndh / (4.0 * vdh.max(1e-6));
                if !(pdf.is_finite() && pdf > 0.0) {
                    return ([0.0; 3], 0.0);
                }
                (brdf, pdf)
            }
        }
    }

    #[inline]
    fn sample_lobe(&self, v: V3, lobe: Lobe, u1: f32, u2: f32) -> Option<V3> {
        match lobe {
            Lobe::Diffuse => Some(cosine_dir(self.n, u1, u2)),
            Lobe::Spec | Lobe::Coat => {
                let (w, alpha) = if lobe == Lobe::Spec {
                    (self.ws, self.alpha)
                } else {
                    (self.wc, self.alpha_c)
                };
                if w <= 0.0 || self.lobe_prob(lobe) <= 0.0 {
                    return None;
                }
                let h = sample_ggx_half(self.n, alpha, u1, u2);
                let vdh = dot(v, h);
                if vdh <= 1e-6 {
                    return None;
                }
                let l = norm(sub(mul(h, 2.0 * vdh), v));
                if dot(self.n, l) <= 1e-6 {
                    return None;
                }
                Some(l)
            }
        }
    }
}

/// NEE contribution of all opaque reflection lobes toward a sampled light direction `l` with
/// light-sampling solid-angle density `p_light` and radiance `rad`: per-lobe balance heuristic
/// `f_j·cos·L/(p_light + q_j)` where `q_j = p_j·pdf_j` (exact MIS between NEE and BSDF sampling).
#[inline]
fn bsdf_nee_sum(bsdf: &Bsdf, v: V3, l: V3, cos_l: f32, p_light: f32, rad: V3) -> V3 {
    let mut out = [0f32; 3];
    if cos_l <= 1e-7 || !(p_light.is_finite() && p_light > 0.0) {
        return out;
    }
    for lobe in [Lobe::Diffuse, Lobe::Spec, Lobe::Coat] {
        let pj = bsdf.lobe_prob(lobe);
        if pj <= 0.0 {
            continue;
        }
        let (f, pdf) = bsdf.lobe_f_pdf(v, l, lobe);
        let q = pj * pdf;
        let den = p_light + q;
        if !(den.is_finite() && den > 0.0) {
            continue;
        }
        let inv = cos_l / den;
        for c in 0..3 {
            let x = f[c] * rad[c] * inv;
            if x.is_finite() && x > 0.0 {
                out[c] += x;
            }
        }
    }
    out
}

// ---------------------------------------------------------------- path state / tracing

#[derive(Clone, Copy, PartialEq, Eq)]
enum PrevLobe {
    Camera,
    Alpha,
    Delta,
    Diffuse,
    Spec,
    Coat,
}

#[derive(Clone, Copy)]
struct PrevSample {
    /// Effective BSDF sampling density `p_lobe · pdf_lobe` of the ray that led here; 0 for
    /// camera / alpha pass-through / glass delta.
    q: f32,
    lobe: PrevLobe,
    /// Previous vertex position (for emitter light-sampling pdf at the hit).
    prev_p: V3,
    /// Primary camera ray.
    camera: bool,
}

#[derive(Clone, Copy)]
struct PathState {
    depth_total: u32,
    depth_diffuse: u32,
    depth_glossy: u32,
    depth_trans: u32,
    /// At least one diffuse/glossy event happened on the camera side (caustic rule).
    seen_nonspecular: bool,
    /// Inside a caustic delta chain after a diffuse/glossy event: suppress light connections.
    block_light: bool,
    inside_glass: bool,
    throughput: V3,
}

impl PathState {
    fn primary() -> PathState {
        PathState {
            depth_total: 0,
            depth_diffuse: 0,
            depth_glossy: 0,
            depth_trans: 0,
            seen_nonspecular: false,
            block_light: false,
            inside_glass: false,
            throughput: [1.0, 1.0, 1.0],
        }
    }
}

/// Deterministic Russian roulette after `RR_START_BOUNCE`; returns false to terminate the path.
#[inline]
fn roulette(st: &mut PathState, rng: &mut Rng) -> bool {
    st.throughput = sanitize_radiance(st.throughput);
    if max_channel(st.throughput) <= 0.0 {
        return false;
    }
    if st.depth_total > RR_START_BOUNCE {
        let q = max_channel(st.throughput).clamp(0.05, 1.0);
        if q < 1.0 {
            if rng.f32() >= q {
                return false;
            }
            let inv = 1.0 / q;
            st.throughput = mul(st.throughput, inv);
        }
    }
    true
}

struct RtCtx<'a, 'b> {
    env: ShadeEnv<'a>,
    light: &'b Lighting,
    emitters: &'b Emitters,
}

/// MIS weight `q/(q + p_light)` for direct emission hit by a BSDF-sampled ray; 1 for camera /
/// delta / non-listed emitters. `tri_ix` identifies the hit emitter in the power CDF.
fn emission_mis_weight(rt: &RtCtx<'_, '_>, sh: &Shaded, prev: &PrevSample) -> f32 {
    if prev.camera || prev.lobe == PrevLobe::Alpha || prev.lobe == PrevLobe::Delta || prev.q <= 0.0
    {
        return 1.0;
    }
    if rt.emitters.total_power <= 0.0 {
        return 1.0;
    }
    let Some(&idx) = rt.emitters.bridge.get(&sh.tri_ix) else {
        return 1.0;
    };
    let tri = &rt.env.accel.tris[sh.tri_ix as usize];
    let mut nt = cross(tri.e1, tri.e2);
    let nl = len(nt);
    if !(nl > 1e-12) {
        return 1.0;
    }
    nt = mul(nt, 1.0 / nl);
    let dir = sub(sh.p, prev.prev_p);
    let d2 = dot(dir, dir);
    if d2 <= 1e-12 {
        return 1.0;
    }
    let l = mul(dir, 1.0 / d2.sqrt());
    let cos_light = dot(nt, l).abs();
    let p_light = rt
        .emitters
        .dir_pdf(idx as usize, prev.prev_p, sh.p, cos_light);
    if !(p_light.is_finite() && p_light > 0.0) {
        return 1.0;
    }
    let q = prev.q.max(0.0);
    let w = q / (q + p_light);
    if w.is_finite() {
        w.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn vertex_emission(rt: &RtCtx<'_, '_>, sh: &Shaded, st: &PathState, prev: &PrevSample) -> V3 {
    if st.block_light {
        return [0.0; 3];
    }
    let e = emit_radiance(&sh.shade);
    if max_channel(e) <= 0.0 {
        return [0.0; 3];
    }
    let w = emission_mis_weight(rt, sh, prev);
    mul(cmul(st.throughput, e), w)
}

/// Environment radiance seen by a secondary ray that escaped (sun disc + sky, with lobe-aware
/// sky sampling and MIS; `block_light` suppresses caustic connections).
fn escape_radiance(rt: &RtCtx<'_, '_>, d: V3, st: &PathState, prev: &PrevSample) -> V3 {
    if st.block_light {
        return [0.0; 3];
    }
    let light = rt.light;
    let sky = light.sky_rad(d);
    let sun_in = light.sun_on && light.in_sun_disc(d);
    let mut env = [0.0; 3];
    match prev.lobe {
        PrevLobe::Camera => {
            // primary camera miss keeps the kit background (sun disc off)
            env = sky;
        }
        PrevLobe::Alpha => {
            // transparent decal pass-through shows the background, still sun-disc-off
            env = sky;
        }
        PrevLobe::Delta => {
            // glass reflection/refraction: delta, no NEE counterpart -> weight 1
            env = sky;
            if sun_in {
                env[0] += light.sun_rad[0];
                env[1] += light.sun_rad[1];
                env[2] += light.sun_rad[2];
            }
        }
        PrevLobe::Diffuse => {
            // diffuse cosine sampling supplies the sky radiance with real visibility; the sun
            // disc is MIS-weighted against the sun NEE at the vertex
            env = sky;
            if sun_in {
                let p_light = light.sun_pdf();
                let q = prev.q.max(0.0);
                let w = if q > 0.0 {
                    (q / (q + p_light)).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                env[0] += light.sun_rad[0] * w;
                env[1] += light.sun_rad[1] * w;
                env[2] += light.sun_rad[2] * w;
            }
        }
        PrevLobe::Spec | PrevLobe::Coat => {
            env = sky; // glossy sky reflection (old env reflection had no ambient fill gain)
            if sun_in {
                let p_light = light.sun_pdf();
                let q = prev.q.max(0.0);
                let w = if q > 0.0 {
                    (q / (q + p_light)).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                env[0] += light.sun_rad[0] * w;
                env[1] += light.sun_rad[1] * w;
                env[2] += light.sun_rad[2] * w;
            }
        }
    }
    sanitize_radiance(cmul(st.throughput, env))
}

/// Trace one ray and return radiance weighted by `st.throughput` (including MIS and RR weights).
fn path_trace(
    rt: &RtCtx<'_, '_>,
    ro: V3,
    d: V3,
    st: PathState,
    rng: &mut Rng,
    prev: PrevSample,
) -> V3 {
    match rt.env.accel.intersect(ro, d, T_MIN, 1e30) {
        Some(hit) => {
            let p = add(ro, mul(d, hit.t));
            let sh = shade_tri(&rt.env, hit.tri, p, hit.u, hit.v, d);
            sanitize_radiance(shade_vertex(rt, &sh, d, st, rng, prev))
        }
        None => escape_radiance(rt, d, &st, &prev),
    }
}

/// Shade one vertex (material already evaluated): alpha blend, emission, NEE, BSDF/glass/alpha
/// continuations. Returns throughput-weighted radiance.
fn shade_vertex(
    rt: &RtCtx<'_, '_>,
    sh: &Shaded,
    d: V3,
    st: PathState,
    rng: &mut Rng,
    prev: PrevSample,
) -> V3 {
    let s = &sh.shade;
    let alpha = if s.alpha.is_finite() {
        s.alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if st.depth_total >= MAX_TOTAL_BOUNCES {
        let mut e = vertex_emission(rt, sh, &st, &prev);
        if alpha < 1.0 {
            e = mul(e, alpha);
        }
        return sanitize_radiance(e);
    }
    if alpha >= 0.999 {
        return shade_vertex_surface(rt, sh, d, st, rng, prev);
    }
    // Deterministic alpha blend: alpha · surface + (1 − alpha) · background ray.
    let mut out = [0.0f32; 3];
    if alpha > 1e-4 {
        let surf = shade_vertex_surface(rt, sh, d, st, rng, prev);
        out = add(out, mul(surf, alpha));
    }
    if alpha < 0.999 {
        let mut child = st;
        child.depth_total += 1;
        child.throughput = mul(st.throughput, 1.0 - alpha);
        if roulette(&mut child, rng) {
            let ro = add(sh.p, mul(d, RAY_EPS));
            let prev_child = PrevSample {
                q: 0.0,
                lobe: PrevLobe::Alpha,
                prev_p: sh.p,
                camera: false,
            };
            let bg = path_trace(rt, ro, d, child, rng, prev_child);
            out = add(out, bg);
        }
    }
    sanitize_radiance(out)
}

/// Surface radiance at this vertex (without the outer alpha blend): emission + opaque lobes
/// (NEE + BSDF sampling) + deterministic glass Fresnel/refraction split.
fn shade_vertex_surface(
    rt: &RtCtx<'_, '_>,
    sh: &Shaded,
    d: V3,
    st: PathState,
    rng: &mut Rng,
    prev: PrevSample,
) -> V3 {
    let s = &sh.shade;
    let light = rt.light;
    let accel = rt.env.accel;
    let p = sh.p;
    let n = sh.n;
    let ng = sh.ng;
    let v = neg(d);
    let inv_pi = 1.0 / PI;

    let mut out = vertex_emission(rt, sh, &st, &prev);
    let tw = if s.transmission.is_finite() {
        s.transmission.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let w_op = (1.0 - tw).clamp(0.0, 1.0);

    // ---------------------------------------------------------------- opaque lobes
    if w_op > 1e-4 {
        let allow_d = st.depth_total < MAX_TOTAL_BOUNCES && st.depth_diffuse < MAX_DIFFUSE_BOUNCES;
        let allow_g = st.depth_total < MAX_TOTAL_BOUNCES && st.depth_glossy < MAX_GLOSSY_BOUNCES;
        let bsdf = Bsdf::new(s, n, v, allow_d, allow_g);
        let has_bsdf = bsdf.has_energy();
        let tr_w = if s.translucency.is_finite() {
            s.translucency.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let tcol = [
            s.translucent_col[0].clamp(0.0, 1.0),
            s.translucent_col[1].clamp(0.0, 1.0),
            s.translucent_col[2].clamp(0.0, 1.0),
        ];
        let has_tr = allow_d && tr_w > 1e-5 && max_channel(tcol) > 1e-5;
        if has_bsdf || has_tr {
            let mut op_direct = [0.0f32; 3];
            let mut op_cont = [0.0f32; 3];

            // translucency: back-side sky through the thin surface (old 0.5 factor)
            if has_tr {
                let amb_b = light.ambient(neg(n));
                let k = tr_w * 0.5;
                for c in 0..3 {
                    op_direct[c] += tcol[c] * k * amb_b[c];
                }
            }

            // --- sun NEE (sampled solar disc, soft shadow ray)
            if light.sun_on {
                let l = light.sample_sun_dir(rng);
                let cos_l = dot(n, l);
                let mut front = [0.0f32; 3];
                let mut back = [0.0f32; 3];
                if has_bsdf && cos_l > 1e-7 {
                    front = bsdf_nee_sum(&bsdf, v, l, cos_l, light.sun_pdf(), light.sun_rad);
                }
                if has_tr && cos_l < -1e-7 {
                    let back_cos = -cos_l;
                    let k = tr_w * 0.8 * inv_pi;
                    for c in 0..3 {
                        back[c] = tcol[c] * k * back_cos * light.sun_e[c];
                    }
                }
                if lum_v3(front) > 1e-9 {
                    let ro = add(p, mul(ng, SUN_SHADOW_OFFSET));
                    if !accel.occluded(ro, l, 0.0, 1e30) {
                        for c in 0..3 {
                            op_direct[c] += front[c];
                        }
                    }
                }
                if lum_v3(back) > 1e-9 {
                    let ro = sub(p, mul(ng, SUN_SHADOW_OFFSET));
                    if !accel.occluded(ro, l, 0.0, 1e30) {
                        for c in 0..3 {
                            op_direct[c] += back[c];
                        }
                    }
                }
            }

            // --- emitter NEE (power-CDF sampled surface light, shadow ray, MIS)
            if rt.emitters.total_power > 0.0 && (has_bsdf || has_tr) {
                if let Some(idx) = rt.emitters.sample(rng.f32()) {
                    let em = &rt.emitters.list[idx];
                    let tri = &accel.tris[em.tri as usize];
                    let x = emitter_point(tri, rng);
                    let to = sub(x, p);
                    let d2 = dot(to, to);
                    if d2 > 1e-10 {
                        let dist = d2.sqrt();
                        let l = mul(to, 1.0 / dist);
                        let cos_l = dot(n, l);
                        let cos_light = dot(em.n, l).abs();
                        if cos_light > 1e-6
                            && ((has_bsdf && cos_l > 1e-7) || (has_tr && cos_l < -1e-7))
                        {
                            let p_area = (em.power / rt.emitters.total_power) / em.area;
                            let p_light = p_area * d2 / cos_light;
                            if p_light.is_finite() && p_light > 0.0 {
                                let mut front = [0.0f32; 3];
                                let mut back = [0.0f32; 3];
                                if has_bsdf && cos_l > 1e-7 {
                                    front = bsdf_nee_sum(&bsdf, v, l, cos_l, p_light, em.emit);
                                }
                                if has_tr && cos_l < -1e-7 {
                                    let back_cos = -cos_l;
                                    let k = tr_w * 0.8 * inv_pi;
                                    for c in 0..3 {
                                        back[c] = tcol[c] * k * back_cos * em.emit[c] / p_light;
                                    }
                                }
                                // The shadow ray starts at `ro = p ± ng·offset`. Its tmax
                                // must be the distance along `l` from `ro` to the emitter's
                                // plane (not measured from `p`): the perpendicular offset moves
                                // the ray to a parallel line that crosses the emitter plane
                                // *before* the sampled point's projection, so the old
                                // `tmax = dist - …` let it hit the emissive triangle itself
                                // whenever the face is parallel to `ng` (NEE self-occlusion).
                                let cos_light_signed = dot(em.n, l);
                                if lum_v3(front) > 1e-9 {
                                    let ro = add(p, mul(ng, EMITTER_SHADOW_OFFSET));
                                    let t_plane = dot(em.n, sub(x, ro)) / cos_light_signed;
                                    let tmax = t_plane - (t_plane.abs() * 1e-4 + 1e-4);
                                    if tmax > 0.0 && !accel.occluded(ro, l, 0.0, tmax) {
                                        for c in 0..3 {
                                            op_direct[c] += front[c];
                                        }
                                    }
                                }
                                if lum_v3(back) > 1e-9 {
                                    let ro = sub(p, mul(ng, EMITTER_SHADOW_OFFSET));
                                    let t_plane = dot(em.n, sub(x, ro)) / cos_light_signed;
                                    let tmax = t_plane - (t_plane.abs() * 1e-4 + 1e-4);
                                    if tmax > 0.0 && !accel.occluded(ro, l, 0.0, tmax) {
                                        for c in 0..3 {
                                            op_direct[c] += back[c];
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // --- BSDF sampling continuation (one lobe chosen by mixture probability)
            if has_bsdf {
                let u = rng.f32();
                let lobe = if u < bsdf.p_diff {
                    Lobe::Diffuse
                } else if u < bsdf.p_diff + bsdf.p_spec {
                    Lobe::Spec
                } else {
                    Lobe::Coat
                };
                let pj = bsdf.lobe_prob(lobe);
                if pj > 0.0 {
                    let u1 = rng.f32();
                    let u2 = rng.f32();
                    if let Some(l) = bsdf.sample_lobe(v, lobe, u1, u2) {
                        let cos_l = dot(n, l);
                        let (f, pdf_j) = bsdf.lobe_f_pdf(v, l, lobe);
                        let q = pj * pdf_j;
                        if cos_l > 1e-7 && q.is_finite() && q > 1e-12 {
                            let mut w = [0.0f32; 3];
                            for c in 0..3 {
                                let x = f[c] * cos_l / q;
                                if x.is_finite() && x > 0.0 {
                                    w[c] = x;
                                }
                            }
                            if max_channel(w) > 0.0 {
                                let mut child = st;
                                child.depth_total += 1;
                                if lobe == Lobe::Diffuse {
                                    child.depth_diffuse += 1;
                                } else {
                                    child.depth_glossy += 1;
                                }
                                child.seen_nonspecular = true;
                                child.block_light = false;
                                child.throughput = cmul(mul(st.throughput, w_op), w);
                                if roulette(&mut child, rng) {
                                    let ro = add(p, mul(ng, RAY_EPS));
                                    let prev_c = PrevSample {
                                        q,
                                        lobe: match lobe {
                                            Lobe::Diffuse => PrevLobe::Diffuse,
                                            Lobe::Spec => PrevLobe::Spec,
                                            Lobe::Coat => PrevLobe::Coat,
                                        },
                                        prev_p: p,
                                        camera: false,
                                    };
                                    let rad = path_trace(rt, ro, l, child, rng, prev_c);
                                    let rad = clamp_indirect(rad);
                                    op_cont = add(op_cont, rad);
                                }
                            }
                        }
                    }
                }
            }

            for c in 0..3 {
                // Direct NEE is generated at this vertex, so it carries the path throughput
                // accumulated before it; BSDF continuations already include the current
                // throughput in their child paths (`op_cont` is fully weighted).
                out[c] += op_direct[c] * w_op * st.throughput[c] + op_cont[c];
            }
        }
    }

    // ---------------------------------------------------------------- glass / transmission
    if tw > 1e-4 && st.depth_total < MAX_TOTAL_BOUNCES {
        let s_col = [
            s.trans_col[0].clamp(0.0, 1.0),
            s.trans_col[1].clamp(0.0, 1.0),
            s.trans_col[2].clamp(0.0, 1.0),
        ];
        let tint = if max_channel(s_col) > 1e-5 {
            s_col
        } else {
            [1.0, 1.0, 1.0]
        };
        let cosi = dot(n, v).clamp(0.0, 1.0);
        let ior = if s.ior.is_finite() && s.ior > 0.1 {
            s.ior
        } else {
            1.45
        };
        let r = (ior - 1.0) / (ior + 1.0);
        let f0s = r * r;
        let f = (f0s + (1.0 - f0s) * (1.0 - cosi).powi(5)).clamp(0.0, 1.0);
        let rdir = reflect_dir(d, n);
        let eta = if st.inside_glass { ior } else { 1.0 / ior };
        let refr = refract_dir(d, n, eta);
        let refl_w = tw * if refr.is_some() { f } else { 1.0 };
        if refl_w > 1e-7 && st.depth_glossy < MAX_GLOSSY_BOUNCES {
            let mut child = st;
            child.depth_total += 1;
            child.depth_glossy += 1;
            child.block_light = st.block_light || st.seen_nonspecular;
            child.throughput = mul(st.throughput, refl_w);
            if roulette(&mut child, rng) {
                let ro = add(p, mul(ng, RAY_EPS));
                let prev_c = PrevSample {
                    q: 0.0,
                    lobe: PrevLobe::Delta,
                    prev_p: p,
                    camera: false,
                };
                let rad = path_trace(rt, ro, rdir, child, rng, prev_c);
                for c in 0..3 {
                    out[c] += rad[c];
                }
            }
        }
        if let Some(tdir) = refr {
            if st.depth_trans < MAX_TRANSMISSION_BOUNCES {
                // The glass tint is a body colour: apply it on entering the glass (outside →
                // inside), not again when exiting the opposite face. Multiplying `tint` at both
                // interfaces of the plate would square it and lose ~16 % (especially red) vs the
                // Principled Transmission reference.
                let mut rw = [0.0f32; 3];
                let k = tw * (1.0 - f);
                for c in 0..3 {
                    let t = if st.inside_glass { 1.0 } else { tint[c] };
                    rw[c] = k * t;
                }
                if max_channel(rw) > 1e-7 {
                    let mut child = st;
                    child.depth_total += 1;
                    child.depth_trans += 1;
                    child.inside_glass = !st.inside_glass;
                    child.block_light = st.block_light || st.seen_nonspecular;
                    child.throughput = cmul(st.throughput, rw);
                    if roulette(&mut child, rng) {
                        let ro = sub(p, mul(ng, RAY_EPS));
                        let prev_c = PrevSample {
                            q: 0.0,
                            lobe: PrevLobe::Delta,
                            prev_p: p,
                            camera: false,
                        };
                        let rad = path_trace(rt, ro, tdir, child, rng, prev_c);
                        for c in 0..3 {
                            out[c] += rad[c];
                        }
                    }
                }
            }
        }
    }

    sanitize_radiance(out)
}

/// Primary camera hit: shade the already-intersected triangle with the primary path state.
fn path_trace_primary(rt: &RtCtx<'_, '_>, ro: V3, d: V3, hit: &Hit, rng: &mut Rng) -> V3 {
    let p = add(ro, mul(d, hit.t));
    let sh = shade_tri(&rt.env, hit.tri, p, hit.u, hit.v, d);
    let st = PathState::primary();
    let prev = PrevSample {
        q: 0.0,
        lobe: PrevLobe::Camera,
        prev_p: ro,
        camera: true,
    };
    sanitize_radiance(shade_vertex(rt, &sh, d, st, rng, prev))
}

/// Sunmap pass sample: direct solar irradiance proxy at the camera-visible surface
/// (`luminance(sun_e) · max(N·L, 0) · visibility`), zero sky/off/sun-shadow.
fn sunmap_sample(light: &Lighting, accel: &Accel, hit: &Hit, ro: V3, d: V3, rng: &mut Rng) -> f32 {
    if !light.sun_on {
        return 0.0;
    }
    let tri = &accel.tris[hit.tri as usize];
    let mut ng = norm(cross(tri.e1, tri.e2));
    if dot(ng, d) > 0.0 {
        ng = neg(ng);
    }
    let l = light.sample_sun_dir(rng);
    let cos = dot(ng, l);
    if cos <= 1e-5 {
        return 0.0;
    }
    let p = add(ro, mul(d, hit.t));
    let ro_s = add(p, mul(ng, SUN_SHADOW_OFFSET));
    if accel.occluded(ro_s, l, 0.0, 1e30) {
        return 0.0;
    }
    let e_lum = lum_v3(light.sun_e);
    (e_lum * cos).max(0.0)
}

// ================================================================== primary tracing

const BUMP_ON: bool = true;

#[derive(Clone, Copy)]
struct SampleCtx {
    w: usize,
    h: usize,
    spp: u32,
    sky_depth: f32,
    collect_sunmap: bool,
}

#[allow(clippy::too_many_arguments)]
fn trace_pixel(
    px: usize,
    py: usize,
    env: &ShadeEnv,
    light: &Lighting,
    emitters: &Emitters,
    cam: &Camera,
    frame: f32,
    cx: &SampleCtx,
) -> ([f32; 3], f32, f32) {
    let seed = (px as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (py as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ ((frame.to_bits() as u64).wrapping_mul(0x94D0_49BB_1331_11EB))
        ^ 0x5EED_1234_5678_9ABC;
    let mut rng = Rng::new(seed);
    let off = [rng.f32(), rng.f32()];
    let mut sum = [0f32; 3];
    let mut dsum = 0.0f32;
    let mut ssum = 0.0f32;
    // R2 low-discrepancy sequence with a per-pixel Cranley–Patterson rotation
    const A1: f32 = 0.754_877_66;
    const A2: f32 = 0.569_840_3;
    let (wf, hf) = (cx.w as f32, cx.h as f32);
    let (pxf, pyf) = (px as f32, py as f32);
    let rt = RtCtx {
        env: *env,
        light,
        emitters,
    };
    let accel = env.accel;
    for s in 0..cx.spp {
        let u = (off[0] + (s as f32 + 0.5) * A1).fract();
        let v = (off[1] + (s as f32 + 0.5) * A2).fract();
        let d = cam.ray(pxf, pyf, wf, hf, [u - 0.5, v - 0.5]);
        // per-sample path RNG (deterministic and independent of the primary jitter sequence)
        let sample_seed = seed
            .wrapping_add((s as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15))
            .wrapping_add(0xA076_1D64_78BD_642F);
        let mut srng = Rng::new(sample_seed);
        match accel.intersect(cam.loc, d, 0.01, 1e30) {
            Some(hit) => {
                let c = path_trace_primary(&rt, cam.loc, d, &hit, &mut srng);
                sum[0] += c[0];
                sum[1] += c[1];
                sum[2] += c[2];
                dsum += hit.t;
                if cx.collect_sunmap {
                    let mut mrng = Rng::new(seed ^ sample_seed ^ 0x51ED_2701_9B4C_FA12);
                    ssum += sunmap_sample(light, accel, &hit, cam.loc, d, &mut mrng);
                }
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
    (
        [sum[0] * inv, sum[1] * inv, sum[2] * inv],
        dsum * inv,
        ssum * inv,
    )
}

/// Preload every image referenced by the materials present in `scene` (single-threaded, before
/// the parallel pixel loop) so worker threads never race to decode the same large PNG.
fn preload_scene_images(scene: &Scene, maps: &Maps, bank: &TextureBank, frame: f32) {
    let mut seen: HashMap<&str, ()> = HashMap::new();
    let attrs = ShadeAttrs {
        frame,
        ..ShadeAttrs::default()
    };
    for o in &scene.objects {
        for slot in &o.mesh.slots {
            if seen.insert(slot.as_str(), ()).is_some() {
                continue;
            }
            let ctx = material::ShadeCtx {
                uv: [0.5, 0.5],
                pos: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
                rnd: 0.5,
                obj_rnd: 0.5,
                flat: true,
                maps,
            };
            let sh = material::shade_with(slot, &ctx, &attrs);
            for p in [sh.albedo_image, sh.emission_image]
                .into_iter()
                .flatten()
                .chain(sh.extra_images.iter().copied())
            {
                let _ = bank.load(p);
            }
        }
    }
}

/// Render one frame with the default attributes (render frame + view vector) and the crate's
/// `assets/textures` bank: BVH over `scene`, `spp` jittered samples per pixel (R2 sequence),
/// width in pixels (height = width / shot.aspect), HDR linear RGB + ray distance. `progress`
/// receives 0..1 by row bands (called from worker threads, in roughly increasing order).
pub fn render(
    scene: &Scene,
    shot: &Shot,
    project: &crate::project::Project,
    maps: &Maps,
    frame: f32,
    width: usize,
    spp: u32,
    progress: &(dyn Fn(f32) + Sync),
) -> Frame {
    let bank = TextureBank::new();
    render_impl(
        scene,
        shot,
        project,
        maps,
        frame,
        width,
        spp,
        progress,
        &bank,
        &|q: &AttrQuery<'_>| q.base_attrs(),
    )
}

/// Render one frame with a custom [`AttrResolver`] (e.g. per-object vehicle paint/brake data or
/// village geometry attributes) and the default texture bank. The hook receives each hit's
/// object/face/material and should start from [`AttrQuery::base_attrs`] to inherit `frame`/`view`.
pub fn render_with_attrs<F>(
    scene: &Scene,
    shot: &Shot,
    project: &crate::project::Project,
    maps: &Maps,
    frame: f32,
    width: usize,
    spp: u32,
    progress: &(dyn Fn(f32) + Sync),
    attrs: &F,
) -> Frame
where
    F: Fn(&AttrQuery<'_>) -> ShadeAttrs + Sync,
{
    let bank = TextureBank::new();
    let hook: &AttrResolver<'_> = attrs;
    render_impl(
        scene, shot, project, maps, frame, width, spp, progress, &bank, hook,
    )
}

/// Render one frame using an explicit [`TextureBank`] (custom assets root or a cache reused across
/// frames). Default attributes (frame + view) are used; use [`render_with_attrs`] for hooks.
pub fn render_with_textures(
    scene: &Scene,
    shot: &Shot,
    project: &crate::project::Project,
    maps: &Maps,
    frame: f32,
    width: usize,
    spp: u32,
    progress: &(dyn Fn(f32) + Sync),
    bank: &TextureBank,
) -> Frame {
    render_impl(
        scene,
        shot,
        project,
        maps,
        frame,
        width,
        spp,
        progress,
        bank,
        &|q: &AttrQuery<'_>| q.base_attrs(),
    )
}

/// Render passes of one frame (Beauty + Depth + Mist + Sunmap), additive to [`render`].
///
/// * `beauty`: the exact frame [`render`] would return for the same arguments.
/// * `depth`: ray distance in metres per pixel (same values as `beauty.depth`; sky = far clip).
/// * `mist`: normalized linear depth fog in `[0, 1]` using the project's haze `near`/`far`
///   (`0` near, `1` at/after far, sky pixels = 1).
/// * `sunmap`: mean direct solar irradiance proxy at the camera-visible surface:
///   `luminance(sun_e) · max(N_geometric·L, 0) · visibility` (sampled inside the 0.53° sun disc
///   with a shadow ray), averaged over `spp`; zero for sky pixels and when the sun is off. This is
///   the shadow/visibility map of the sun in scene-linear units (no indirect light).
#[derive(Clone)]
pub struct RenderPasses {
    pub beauty: Frame,
    pub depth: Vec<f32>,
    pub mist: Vec<f32>,
    pub sunmap: Vec<f32>,
}

/// Render Beauty + Depth + Mist + Sunmap in one pass with the default attributes and texture bank.
#[allow(clippy::too_many_arguments)]
pub fn render_passes(
    scene: &Scene,
    shot: &Shot,
    project: &Project,
    maps: &Maps,
    frame: f32,
    width: usize,
    spp: u32,
    progress: &(dyn Fn(f32) + Sync),
) -> RenderPasses {
    let bank = TextureBank::new();
    let (beauty, sunmap) = render_core(
        scene,
        shot,
        project,
        maps,
        frame,
        width,
        spp,
        progress,
        &bank,
        &|q: &AttrQuery<'_>| q.base_attrs(),
        true,
    );
    let depth = beauty.depth.clone();
    let near = project.look.haze.near;
    let far = project.look.haze.far;
    let span = (far - near).max(1e-3);
    let mist = depth
        .iter()
        .map(|&d| {
            if d >= 1e5 {
                1.0
            } else {
                ((d - near) / span).clamp(0.0, 1.0)
            }
        })
        .collect();
    RenderPasses {
        beauty,
        depth,
        mist,
        sunmap,
    }
}

// ================================================================== C6: adaptive sampling & denoise

/// Opções de amostragem adaptativa (C6).
///
/// O renderer adaptativo começa com `min_spp` amostras por pixel e, para cada pixel cujo erro
/// padrão relativo da média de luminância (`sqrt(var/n) / (média + 1e-4)`) ainda esteja acima de
/// `threshold`, acrescenta `check_every` amostras (em lotes determinísticos) até convergir ou
/// atingir `max_spp`. Cada amostra mantém exatamente a sequência R2/caminho por pixel do tracer
/// clássico, então um pixel que chega a `n` amostras é bit-idêntico ao mesmo pixel de [`render`]
/// com `spp = n`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdaptiveOpts {
    /// Liga a amostragem adaptativa. Quando `false`, [`render_adaptive`] cai no caminho fixo
    /// clássico com `max_spp` amostras (bit-idêntico a [`render`] com os mesmos argumentos).
    pub enabled: bool,
    /// Limite de ruído relativo sobre o erro padrão estimado da média do pixel. O alvo do
    /// Cycles-Rust é `0.02` (2 %).
    pub threshold: f32,
    /// Amostras iniciais por pixel antes do primeiro teste de convergência (limitado a
    /// `1..=max_spp`).
    pub min_spp: u32,
    /// Teto de amostras por pixel (o orçamento fixo do render clássico).
    pub max_spp: u32,
    /// Amostras adicionais dadas a cada pixel ainda ativo entre testes de convergência.
    pub check_every: u32,
}

impl Default for AdaptiveOpts {
    fn default() -> Self {
        AdaptiveOpts {
            enabled: false,
            threshold: 0.02,
            min_spp: 1,
            max_spp: 64,
            check_every: 4,
        }
    }
}

impl AdaptiveOpts {
    /// Amostragem adaptativa ligada com o limiar C6 e orçamento de amostras
    /// (`min_spp..=max_spp`), testando convergência a cada 4 amostras adicionais.
    pub fn new(threshold: f32, min_spp: u32, max_spp: u32) -> AdaptiveOpts {
        AdaptiveOpts {
            enabled: true,
            threshold,
            min_spp,
            max_spp,
            check_every: 4,
        }
    }

    /// Define quantas amostras extras cada pixel ativo recebe entre testes (mínimo 1).
    pub fn with_check_every(mut self, check_every: u32) -> AdaptiveOpts {
        self.check_every = check_every.max(1);
        self
    }
}

/// Opções do denoiser nativo determinístico em Rust (C6), um filtro À-Trous simplificado guiado
/// por variância/bordas (sem OIDN, sem crates extras). `iterations` é limitado a `1..=4` e
/// `strength` a `0..=1`; `enabled = false` é no-op.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DenoiseOpts {
    /// Liga o denoiser (`false` = no-op).
    pub enabled: bool,
    /// Número de passadas À-Trous (2–4 recomendado; limitado a 1–4).
    pub iterations: u32,
    /// Força de mistura com o resultado filtrado em `[0, 1]` (1 = totalmente filtrado).
    pub strength: f32,
}

impl Default for DenoiseOpts {
    fn default() -> Self {
        DenoiseOpts {
            enabled: false,
            iterations: 3,
            strength: 1.0,
        }
    }
}

impl DenoiseOpts {
    /// Denoiser ligado com o número de passadas e a força de mistura dados.
    pub fn new(iterations: u32, strength: f32) -> DenoiseOpts {
        DenoiseOpts {
            enabled: true,
            iterations,
            strength,
        }
    }
}

/// Estatísticas de amostragem de [`render_adaptive`] (determinísticas, independentes do
/// escalonamento de threads).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdaptiveStats {
    /// Total de amostras efetivamente traçadas em todos os pixels.
    pub total_samples: u64,
    /// Orçamento teto fixo `largura * altura * max_spp`.
    pub max_samples: u64,
    /// Número de pixels renderizados.
    pub pixels: usize,
    /// Pixels que pararam porque o ruído relativo atingiu `threshold`.
    pub converged_pixels: usize,
    /// Número de passadas de amostragem (passada inicial + lotes adaptativos).
    pub iterations: u32,
    /// Média de amostras por pixel (`total_samples / pixels`).
    pub avg_spp: f32,
    /// Fração do orçamento fixo efetivamente gasta (`total_samples / max_samples`, ≤ 1).
    pub budget_fraction: f32,
}

/// Resultado de [`render_adaptive`]: o frame (opcionalmente desruidado), as estatísticas de
/// amostragem e se o denoiser nativo rodou.
#[derive(Clone)]
pub struct AdaptiveOutput {
    pub frame: Frame,
    pub stats: AdaptiveStats,
    pub denoised: bool,
}

/// Acumuladores determinísticos por pixel usados por [`render_adaptive`].
#[derive(Clone, Copy)]
struct AdaptivePixel {
    sum: [f32; 3],
    sum_depth: f32,
    lum_sum: f64,
    lum_sq_sum: f64,
    count: u32,
    active: bool,
    converged: bool,
}

/// Semente estável por pixel compartilhada com [`trace_pixel`].
#[inline]
fn pixel_seed(px: usize, py: usize, frame: f32) -> u64 {
    (px as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (py as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ ((frame.to_bits() as u64).wrapping_mul(0x94D0_49BB_1331_11EB))
        ^ 0x5EED_1234_5678_9ABC
}

/// Traça a amostra de índice `s` do pixel `(px, py)` exatamente como a iteração `s` de
/// [`trace_pixel`] (mesmo jitter R2 de Cranley–Patterson e mesmo RNG por amostra do caminho),
/// então pixels que chegam a `n` amostras coincidem bit a bit com o renderer fixo clássico.
#[allow(clippy::too_many_arguments)]
fn trace_sample(
    px: usize,
    py: usize,
    s: u32,
    seed: u64,
    off: [f32; 2],
    env: &ShadeEnv,
    light: &Lighting,
    emitters: &Emitters,
    cam: &Camera,
    cx: &SampleCtx,
) -> ([f32; 3], f32) {
    const A1: f32 = 0.754_877_66;
    const A2: f32 = 0.569_840_3;
    let u = (off[0] + (s as f32 + 0.5) * A1).fract();
    let v = (off[1] + (s as f32 + 0.5) * A2).fract();
    let d = cam.ray(
        px as f32,
        py as f32,
        cx.w as f32,
        cx.h as f32,
        [u - 0.5, v - 0.5],
    );
    let sample_seed = seed
        .wrapping_add((s as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add(0xA076_1D64_78BD_642F);
    let mut srng = Rng::new(sample_seed);
    let rt = RtCtx {
        env: *env,
        light,
        emitters,
    };
    match env.accel.intersect(cam.loc, d, 0.01, 1e30) {
        Some(hit) => (path_trace_primary(&rt, cam.loc, d, &hit, &mut srng), hit.t),
        None => (light.sky_rad(d), cx.sky_depth),
    }
}

/// Erro padrão relativo da média de luminância do pixel (`sqrt(var/n) / (média + 1e-4)`).
/// `None` enquanto houver menos de duas amostras (variância não estimável).
fn relative_noise(p: &AdaptivePixel) -> Option<f64> {
    if p.count < 2 {
        return None;
    }
    let n = p.count as f64;
    let mean = p.lum_sum / n;
    let var = ((p.lum_sq_sum - n * mean * mean) / (n - 1.0)).max(0.0);
    let se = (var / n).sqrt();
    Some(se / (mean.abs() + 1e-4))
}

/// Acrescenta até `batch` amostras (limitado a `max_spp`) a cada pixel ativo em paralelo. Cada
/// pixel atualiza os próprios acumuladores em ordem crescente de amostra, então o resultado é
/// independente do escalonamento de threads.
#[allow(clippy::too_many_arguments)]
fn adaptive_sample_pass(
    pixels: &mut [AdaptivePixel],
    batch: u32,
    max_spp: u32,
    w: usize,
    env: &ShadeEnv,
    light: &Lighting,
    emitters: &Emitters,
    cam: &Camera,
    frame: f32,
    cx: &SampleCtx,
) {
    pixels.par_iter_mut().enumerate().for_each(|(i, p)| {
        if !p.active {
            return;
        }
        let room = max_spp.saturating_sub(p.count);
        if room == 0 {
            return;
        }
        let take = batch.min(room);
        let px = i % w;
        let py = i / w;
        let seed = pixel_seed(px, py, frame);
        let mut rng = Rng::new(seed);
        let off = [rng.f32(), rng.f32()];
        for k in 0..take {
            let s = p.count + k;
            let (c, d) = trace_sample(px, py, s, seed, off, env, light, emitters, cam, cx);
            p.sum[0] += c[0];
            p.sum[1] += c[1];
            p.sum[2] += c[2];
            p.sum_depth += d;
            let l = lum_v3(c) as f64;
            p.lum_sum += l;
            p.lum_sq_sum += l * l;
        }
        p.count += take;
    });
}

/// Atualiza as flags de ativos após uma passada de amostragem; devolve o número de pixels que já
/// convergiram pelo limiar (pixels que atingem `max_spp` sem convergir param, mas não contam).
fn adaptive_update_convergence(
    pixels: &mut [AdaptivePixel],
    max_spp: u32,
    threshold: f64,
) -> usize {
    let mut converged = 0usize;
    for p in pixels.iter_mut() {
        if p.active {
            if p.count >= max_spp {
                p.active = false;
            } else if let Some(rel) = relative_noise(p) {
                if rel <= threshold {
                    p.active = false;
                    p.converged = true;
                }
            }
        }
        if p.converged {
            converged += 1;
        }
    }
    converged
}

/// Renderiza um quadro com amostragem adaptativa (C6) e denoise nativo opcional, usando os
/// atributos padrão (frame + view) e o banco de texturas padrão como [`render`].
///
/// * Adaptativo ligado: começa em `opts.min_spp`, depois continua acrescentando
///   `opts.check_every` amostras a cada pixel ainda ruidoso (`sqrt(var/n)/média >
///   opts.threshold`) até todos convergirem ou atingirem `opts.max_spp`. Determinístico bit a
///   bit entre execuções (a ordem de amostras por pixel é fixa; o rayon só distribui pixels
///   independentes). `progress` é chamado com a fração monotônica do orçamento fixo `max_spp`
///   já traçada, começando em `0.0` e terminando em `1.0`.
/// * Adaptativo desligado: usa o caminho fixo clássico com `opts.max_spp` spp, bit-idêntico a
///   [`render`] com os mesmos argumentos.
/// * `denoise_opts`: se `denoise_opts.enabled`, aplica [`denoise`] ao frame final (depois da
///   amostragem); `AdaptiveOutput::denoised` informa se rodou.
#[allow(clippy::too_many_arguments)]
pub fn render_adaptive(
    scene: &Scene,
    shot: &Shot,
    project: &crate::project::Project,
    maps: &Maps,
    frame: f32,
    width: usize,
    opts: AdaptiveOpts,
    denoise_opts: DenoiseOpts,
    progress: &(dyn Fn(f32) + Sync),
) -> AdaptiveOutput {
    let bank = TextureBank::new();
    let attrs_closure = |q: &AttrQuery<'_>| q.base_attrs();
    let attrs: &AttrResolver<'_> = &attrs_closure;
    let max_spp = opts.max_spp.max(1);

    if !opts.enabled {
        let fr = render_impl(
            scene, shot, project, maps, frame, width, max_spp, progress, &bank, attrs,
        );
        let pixels = fr.w * fr.h;
        let max_samples = pixels as u64 * max_spp as u64;
        let mut out = AdaptiveOutput {
            frame: fr,
            stats: AdaptiveStats {
                total_samples: max_samples,
                max_samples,
                pixels,
                converged_pixels: 0,
                iterations: 1,
                avg_spp: max_spp as f32,
                budget_fraction: 1.0,
            },
            denoised: false,
        };
        if denoise_opts.enabled {
            denoise(&mut out.frame, &denoise_opts);
            out.denoised = true;
        }
        return out;
    }

    let w = width.max(16);
    let h = ((w as f32 / shot.aspect).round() as usize).max(8);
    let cam = Camera::from_shot(shot, project, frame);
    let accel = Arc::new(Accel::build(scene));
    let light = Lighting::new(shot, project.sun_dir());
    let sky_depth = shot.clip[1].max(1e5);
    preload_scene_images(scene, maps, &bank, frame);
    let env = ShadeEnv {
        accel: accel.as_ref(),
        maps,
        bank: &bank,
        frame,
        attrs,
    };
    let emitters = Emitters::build(&env);
    let cx = SampleCtx {
        w,
        h,
        spp: 1,
        sky_depth,
        collect_sunmap: false,
    };

    let min_spp = opts.min_spp.clamp(1, max_spp);
    let check_every = opts.check_every.max(1);
    let threshold = if opts.threshold.is_finite() && opts.threshold >= 0.0 {
        opts.threshold as f64
    } else {
        0.02
    };
    let n = w * h;
    let max_samples = n as u64 * max_spp as u64;
    let mut pixels = vec![
        AdaptivePixel {
            sum: [0.0; 3],
            sum_depth: 0.0,
            lum_sum: 0.0,
            lum_sq_sum: 0.0,
            count: 0,
            active: true,
            converged: false,
        };
        n
    ];
    let mut iterations: u32 = 0;
    progress(0.0);

    // Primeira passada: min_spp amostras em todos os pixels.
    adaptive_sample_pass(
        &mut pixels,
        min_spp,
        max_spp,
        w,
        &env,
        &light,
        &emitters,
        &cam,
        frame,
        &cx,
    );
    iterations += 1;
    let mut done_samples: u64 = pixels.iter().map(|p| p.count as u64).sum();
    let mut converged_pixels = adaptive_update_convergence(&mut pixels, max_spp, threshold);
    let mut active = pixels.iter().filter(|p| p.active).count();
    progress((done_samples as f32 / max_samples as f32).clamp(0.0, 1.0));

    // Lotes adaptativos: só pixels ainda ativos recebem novas amostras.
    while active > 0 {
        adaptive_sample_pass(
            &mut pixels,
            check_every,
            max_spp,
            w,
            &env,
            &light,
            &emitters,
            &cam,
            frame,
            &cx,
        );
        iterations += 1;
        done_samples = pixels.iter().map(|p| p.count as u64).sum();
        converged_pixels = adaptive_update_convergence(&mut pixels, max_spp, threshold);
        active = pixels.iter().filter(|p| p.active).count();
        let frac = (done_samples as f32 / max_samples as f32).clamp(0.0, 0.999_999);
        progress(frac);
    }

    let mut rgb = vec![[0f32; 3]; n];
    let mut depth = vec![sky_depth; n];
    for (i, p) in pixels.iter().enumerate() {
        let inv = 1.0 / p.count.max(1) as f32;
        rgb[i] = [p.sum[0] * inv, p.sum[1] * inv, p.sum[2] * inv];
        depth[i] = p.sum_depth * inv;
    }
    let mut fr = Frame {
        w,
        h,
        rgb,
        depth,
        cam,
        frame,
    };
    let mut denoised = false;
    if denoise_opts.enabled {
        denoise(&mut fr, &denoise_opts);
        denoised = true;
    }
    progress(1.0);
    AdaptiveOutput {
        frame: fr,
        stats: AdaptiveStats {
            total_samples: done_samples,
            max_samples,
            pixels: n,
            converged_pixels,
            iterations,
            avg_spp: done_samples as f32 / n as f32,
            budget_fraction: done_samples as f32 / max_samples as f32,
        },
        denoised,
    }
}

// ================================================================== C6: native denoise

#[inline]
fn finite_or_zero(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// Filtro de mediana 3×3 por canal RGB (bordas limitadas): guia preservador de bordas e
/// supressor de ruído para os pesos de parada de borda do À-Trous.
fn median3x3_rgb(src: &[[f32; 3]], w: usize, h: usize) -> Vec<[f32; 3]> {
    let mut out = vec![[0f32; 3]; w * h];
    for py in 0..h {
        for px in 0..w {
            let i = py * w + px;
            for ch in 0..3 {
                let mut vals = [0f32; 9];
                let mut k = 0usize;
                for dy in -1i32..=1 {
                    let ny = (py as i32 + dy).clamp(0, h as i32 - 1) as usize;
                    for dx in -1i32..=1 {
                        let nx = (px as i32 + dx).clamp(0, w as i32 - 1) as usize;
                        vals[k] = src[ny * w + nx][ch];
                        k += 1;
                    }
                }
                vals.sort_by(|a, b| a.total_cmp(b));
                out[i][ch] = vals[4];
            }
        }
    }
    out
}

/// Aplica o denoiser nativo determinístico (C6) no `rgb` do frame, mantendo `depth`, câmera e
/// metadados do frame intactos. A profundidade serve de guia extra de parada de borda quando o
/// tamanho bate com `w * h` (profundidade de céu ≥ 1e5 nunca se mistura com geometria).
pub fn denoise(frame: &mut Frame, opts: &DenoiseOpts) {
    let n = frame.w * frame.h;
    let depth = if frame.depth.len() == n {
        Some(&frame.depth[..])
    } else {
        None
    };
    denoise_rgb(&mut frame.rgb, frame.w, frame.h, depth, opts);
}

/// Denoiser nativo determinístico (C6): filtro À-Trous simplificado guiado por variância/bordas.
///
/// Algoritmo (sem crates externos, sem RNG, reproduzível bit a bit):
/// 1. Sanitiza valores não finitos para 0 e monta um guia RGB de mediana 3×3 preservador de
///    bordas.
/// 2. Executa `iterations` passadas À-Trous (passo 1, 2, 4… e kernel b3-spline `[1,2,1]`) em que
///    cada vizinho é ponderado por uma parada de borda gaussiana de cor/luminância sobre o
///    **guia mediano** (suaviza ruído mantendo bordas fortes de cor/luminância) e, quando
///    `depth` é fornecido, por uma parada de borda relativa de profundidade (geometria/céu não
///    vazam entre si).
/// 3. Mistura a imagem filtrada com a entrada sanitizada por `strength` (`0..=1`).
///
/// `iterations` é limitado a `1..=4`, `strength` a `0..=1`; `enabled = false` é no-op. Seguro
/// para entradas vazias, gradientes de céu e preto puro (zeros continuam zero, sem NaN/panic).
pub fn denoise_rgb(
    rgb: &mut [[f32; 3]],
    w: usize,
    h: usize,
    depth: Option<&[f32]>,
    opts: &DenoiseOpts,
) {
    if !opts.enabled || w == 0 || h == 0 || rgb.len() < w * h {
        return;
    }
    let strength = if opts.strength.is_finite() {
        opts.strength.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if strength <= 0.0 {
        return;
    }
    let iterations = opts.iterations.clamp(1, 4) as usize;
    let n = w * h;
    let depth = depth.filter(|d| d.len() >= n);

    let mut orig = vec![[0f32; 3]; n];
    for i in 0..n {
        let c = rgb[i];
        let s = [
            finite_or_zero(c[0]),
            finite_or_zero(c[1]),
            finite_or_zero(c[2]),
        ];
        orig[i] = s;
        rgb[i] = s;
    }
    let guide = median3x3_rgb(&orig, w, h);

    const K: [f32; 3] = [1.0, 2.0, 1.0];
    // Sigma relativo de cor/luminância sobre o guia mediano (parada de borda gaussiana).
    const SIGMA_C: f32 = 0.22;
    // Sigma relativo de profundidade (fração da profundidade do pixel) para a parada de borda.
    const SIGMA_D: f32 = 0.03;

    let mut src = orig.clone();
    let mut dst = vec![[0f32; 3]; n];
    for it in 0..iterations {
        let step = 1i32 << it;
        for py in 0..h {
            for px in 0..w {
                let i = py * w + px;
                let gp = guide[i];
                let lp = lum_v3(gp).max(0.0);
                let dp = depth.map(|d| d[i]);
                let mut acc = [0f32; 3];
                let mut wsum = 0f32;
                for ky in 0..3 {
                    let ny = (py as i32 + (ky as i32 - 1) * step).clamp(0, h as i32 - 1) as usize;
                    let wy = K[ky];
                    for kx in 0..3 {
                        let nx =
                            (px as i32 + (kx as i32 - 1) * step).clamp(0, w as i32 - 1) as usize;
                        let j = ny * w + nx;
                        let mut wgt = wy * K[kx] / 16.0;
                        if let (Some(d), Some(depth_slice)) = (dp, depth) {
                            let dq = depth_slice[j];
                            if d.is_finite() && dq.is_finite() {
                                let both_sky = d >= 1e5 && dq >= 1e5;
                                let diff = (d - dq).abs();
                                if !both_sky && diff > 1e-6 {
                                    let sigma_d = SIGMA_D * d.abs().max(1.0);
                                    wgt *= (-diff / sigma_d).exp();
                                }
                            } else {
                                wgt = 0.0;
                            }
                        }
                        if wgt <= 0.0 {
                            continue;
                        }
                        let gq = guide[j];
                        let lq = lum_v3(gq).max(0.0);
                        let mut diff = 0f32;
                        for ch in 0..3 {
                            diff = diff.max((gp[ch] - gq[ch]).abs());
                        }
                        let rel = diff / (lp.max(lq) + 0.05);
                        let tc = rel / SIGMA_C;
                        wgt *= (-tc * tc).exp();
                        let v = src[j];
                        acc[0] += v[0] * wgt;
                        acc[1] += v[1] * wgt;
                        acc[2] += v[2] * wgt;
                        wsum += wgt;
                    }
                }
                dst[i] = if wsum > 1e-8 {
                    [acc[0] / wsum, acc[1] / wsum, acc[2] / wsum]
                } else {
                    src[i]
                };
            }
        }
        std::mem::swap(&mut src, &mut dst);
    }

    for i in 0..n {
        let o = orig[i];
        let f = src[i];
        rgb[i] = [
            o[0] + (f[0] - o[0]) * strength,
            o[1] + (f[1] - o[1]) * strength,
            o[2] + (f[2] - o[2]) * strength,
        ];
    }
}

#[allow(clippy::too_many_arguments)]
fn render_impl<'a>(
    scene: &Scene,
    shot: &Shot,
    project: &crate::project::Project,
    maps: &Maps,
    frame: f32,
    width: usize,
    spp: u32,
    progress: &(dyn Fn(f32) + Sync),
    bank: &'a TextureBank,
    attrs: &'a AttrResolver<'a>,
) -> Frame {
    render_core(
        scene, shot, project, maps, frame, width, spp, progress, bank, attrs, false,
    )
    .0
}

#[allow(clippy::too_many_arguments)]
fn render_core<'a>(
    scene: &Scene,
    shot: &Shot,
    project: &crate::project::Project,
    maps: &Maps,
    frame: f32,
    width: usize,
    spp: u32,
    progress: &(dyn Fn(f32) + Sync),
    bank: &'a TextureBank,
    attrs: &'a AttrResolver<'a>,
    collect_sunmap: bool,
) -> (Frame, Vec<f32>) {
    let w = width.max(16);
    let h = ((w as f32 / shot.aspect).round() as usize).max(8);
    let cam = Camera::from_shot(shot, project, frame);
    let accel = Arc::new(Accel::build(scene));
    let light = Lighting::new(shot, project.sun_dir());
    let spp = spp.max(1);
    let sky_depth = shot.clip[1].max(1e5);
    let mut rgb = vec![[0f32; 3]; w * h];
    let mut depth = vec![sky_depth; w * h];
    let mut sunmap = if collect_sunmap {
        vec![0f32; w * h]
    } else {
        Vec::new()
    };
    progress(0.0);
    preload_scene_images(scene, maps, bank, frame);
    let env = ShadeEnv {
        accel: accel.as_ref(),
        maps,
        bank,
        frame,
        attrs,
    };
    let emitters = Emitters::build(&env);
    let threads = rayon::current_num_threads().max(1);
    let chunk = (h / (threads * 6)).clamp(1, 16);
    let n_chunks = (h + chunk - 1) / chunk;
    let done = AtomicUsize::new(0);
    let report_every = (n_chunks / 50).max(1);
    let cx = SampleCtx {
        w,
        h,
        spp,
        sky_depth,
        collect_sunmap,
    };
    if collect_sunmap {
        rgb.par_chunks_mut(chunk * w)
            .zip(depth.par_chunks_mut(chunk * w))
            .zip(sunmap.par_chunks_mut(chunk * w))
            .enumerate()
            .for_each(|(ci, ((rb, db), sb))| {
                let y0 = ci * chunk;
                let rows = rb.len() / w;
                for ry in 0..rows {
                    let py = y0 + ry;
                    for px in 0..w {
                        let (c, dp, sm) =
                            trace_pixel(px, py, &env, &light, &emitters, &cam, frame, &cx);
                        rb[ry * w + px] = c;
                        db[ry * w + px] = dp;
                        sb[ry * w + px] = sm;
                    }
                }
                let k = done.fetch_add(1, Ordering::Relaxed) + 1;
                if k % report_every == 0 || k == n_chunks {
                    progress(k as f32 / n_chunks as f32);
                }
            });
    } else {
        rgb.par_chunks_mut(chunk * w)
            .zip(depth.par_chunks_mut(chunk * w))
            .enumerate()
            .for_each(|(ci, (rb, db))| {
                let y0 = ci * chunk;
                let rows = rb.len() / w;
                for ry in 0..rows {
                    let py = y0 + ry;
                    for px in 0..w {
                        let (c, dp, _) =
                            trace_pixel(px, py, &env, &light, &emitters, &cam, frame, &cx);
                        rb[ry * w + px] = c;
                        db[ry * w + px] = dp;
                    }
                }
                let k = done.fetch_add(1, Ordering::Relaxed) + 1;
                if k % report_every == 0 || k == n_chunks {
                    progress(k as f32 / n_chunks as f32);
                }
            });
    }
    progress(1.0);
    (
        Frame {
            w,
            h,
            rgb,
            depth,
            cam,
            frame,
        },
        sunmap,
    )
}

/// Convenience used by the UI/examples: the material name of a triangle of `mesh` (slot → name).
pub fn slot_name(mesh: &Mesh, slot: u16) -> &str {
    mesh.slots
        .get(slot as usize)
        .map(String::as_str)
        .unwrap_or("")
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
        assert!(
            z[2] > z[0] * 1.5 && z[2] > z[1] * 1.3,
            "zenith must be blue: {z:?}"
        );
        assert!(
            h[0] > z[0],
            "horizon red should exceed zenith red: {h:?} vs {z:?}"
        );
        assert!(
            lum(z) > 0.05 && lum(z) < 0.6,
            "zenith luminance in a sane HDR range: {}",
            lum(z)
        );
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
        assert!(
            z[2] > z[0] * 2.5 && z[2] > z[1] * 1.5,
            "cobalt zenith: {z:?}"
        );
        let az = (-33.0f32 + 180.0).to_radians();
        let toward = sky([az.cos(), az.sin(), 0.03], &shot);
        let away = sky([-az.cos(), -az.sin(), 0.03], &shot);
        assert!(
            toward[0] > toward[2] * 1.8,
            "warm band near the sun azimuth: {toward:?}"
        );
        assert!(
            toward[0] > away[0] * 1.5,
            "warm side vs violet side: {toward:?} vs {away:?}"
        );
        assert!(
            away[2] > away[0],
            "opposite horizon should be violet: {away:?}"
        );
        // strength scales linearly
        let mut s2 = shot.clone();
        s2.sky.strength *= 2.0;
        let z2 = sky([0.0, 0.0, 1.0], &s2);
        assert!((z2[2] - z[2] * 2.0).abs() < 1e-4);
        // sun below the horizon: no direct sun
        let proj = Project {
            shot,
            ..Project::default()
        };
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
        assert!(
            (c[0] - c[1]).abs() < 1e-4 && (c[1] - c[2]).abs() < 1e-4,
            "saturation 0 gives grey: {c:?}"
        );
        let mut dark = shot.clone();
        dark.sky.strength = 0.0;
        assert_eq!(sky([0.0, 0.0, 1.0], &dark), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn sh_ambient_tracks_direct_hemisphere_integral() {
        // Deterministic 256-direction hemisphere quadrature vs an 800-direction reference; the
        // tightest quadrature/aliasing error is on the sharp horizon, inside the 16 % bound.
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
            let proj = Project {
                shot: shot.clone(),
                ..Project::default()
            };
            let l = Lighting::new(&shot, proj.sun_dir());
            for n in [
                [0.0f32, 0.0, 1.0],
                [0.54, -0.84, 0.0],
                [-0.54, 0.84, 0.0],
                [0.84, 0.54, 0.25],
            ] {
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
                    assert!(
                        (sh[k] - want).abs() <= 0.16 * want.max(0.02),
                        "el {el} n {n:?} ch {k}: sh {sh:?} vs direct·gain {want} ({direct:?})"
                    );
                }
            }
        }
        // the blue-hour fill keeps facades lit; identical to the SH value for daylight
        let mut day = Shot::default();
        day.sky.strength = 0.115;
        let mut dusk = day.clone();
        dusk.sun.elevation = -2.4;
        dusk.sky.strength = 0.5;
        let ld = Lighting::new(
            &day,
            Project {
                shot: day.clone(),
                ..Project::default()
            }
            .sun_dir(),
        );
        let lk = Lighting::new(
            &dusk,
            Project {
                shot: dusk.clone(),
                ..Project::default()
            }
            .sun_dir(),
        );
        assert_eq!(ld.amb_gain, 1.0);
        assert!(lk.amb_gain > 1.5 && lk.amb_gain <= 1.9);
    }

    #[test]
    fn bvh_hits_triangle_and_reports_depth() {
        let mut b = Builder::new("t");
        b.boxx([-1.0, 10.0, -1.0], [1.0, 11.0, 1.0], "plain");
        let mesh = b.build();
        let scene = Scene {
            objects: vec![Object {
                name: "box".into(),
                mesh: Arc::new(mesh),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        };
        let accel = Accel::build(&scene);
        assert!(accel.tris.len() >= 12);
        let hit = accel
            .intersect([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.01, 1e30)
            .expect("ray hits box front face");
        assert!((hit.t - 10.0).abs() < 1e-3, "t = {}", hit.t);
        // shadow ray from behind the box toward -Y is blocked, from in front toward +Y too
        assert!(accel.occluded([0.0, 9.0, 0.0], [0.0, 1.0, 0.0], 0.0, 1e30));
        assert!(!accel.occluded([0.0, 9.0, 0.0], [0.0, -1.0, 0.0], 0.0, 1e30));
        // miss
        assert!(accel
            .intersect([5.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.01, 1e30)
            .is_none());
    }

    #[test]
    fn empty_scene_renders_sky_only() {
        let mut proj = Project::default();
        // Aim above the horizon: the calibrated sky is black below the horizon (ground bounce
        // comes from real geometry), while the default camera looks down at the ground.
        proj.shot.camera_keys = vec![
            crate::project::CameraKey {
                at: 0.0,
                loc: [0.0, 0.0, 0.0],
                look: [0.0, 1.0, 2.0],
            },
            crate::project::CameraKey {
                at: 1.0,
                loc: [0.0, 0.0, 0.0],
                look: [0.0, 1.0, 2.0],
            },
        ];
        let scene = Scene::default();
        let maps = Maps::default();
        let fr = render(&scene, &proj.shot, &proj, &maps, 1.0, 64, 2, &|_| {});
        assert_eq!(fr.w, 64);
        assert_eq!(fr.h, ((64.0 / proj.shot.aspect).round() as usize).max(8));
        assert_eq!(fr.rgb.len(), fr.w * fr.h);
        assert!(fr.depth.iter().all(|&d| d >= 1e5 - 1.0));
        // upper sky is blue and bright
        let top = fr.rgb[fr.w / 2];
        assert!(top[2] > top[0] && lum(top) > 0.03, "sky pixel: {top:?}");
        assert!(fr.rgb.iter().all(|c| c.iter().all(|v| v.is_finite())));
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
        let scene = Scene {
            objects: vec![Object {
                name: "city".into(),
                mesh: Arc::new(mesh),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        };
        let maps = Maps::default();
        // look down at the box from the front (render's camera comes from `project.camera_at`)
        let mut proj = Project::default();
        proj.shot.camera_keys = vec![
            crate::project::CameraKey {
                at: 0.0,
                loc: [0.0, -30.0, 12.0],
                look: [0.0, 4.0, 4.0],
            },
            crate::project::CameraKey {
                at: 1.0,
                loc: [0.0, -30.0, 12.0],
                look: [0.0, 4.0, 4.0],
            },
        ];
        let shot = proj.shot.clone();
        let fr = render(&scene, &shot, &proj, &maps, 1.0, 96, 4, &|_| {});
        assert!(
            fr.depth.iter().any(|&d| d < 200.0),
            "some pixels hit the geometry"
        );
        assert!(
            fr.rgb.iter().all(|c| c.iter().all(|v| v.is_finite())),
            "no NaN/inf pixels"
        );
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
        let proj = Project {
            shot: shot.clone(),
            ..Project::default()
        };
        let l = Lighting::new(&shot, proj.sun_dir());
        assert!(l.sun_on);
        // wall at x = -3..-2, from y -10..10, z 0..10; point (0,0,1) is in its shadow
        let mut b = Builder::new("t");
        b.boxx([-3.0, -10.0, 0.0], [-2.0, 10.0, 10.0], "plain");
        let scene = Scene {
            objects: vec![Object {
                name: "wall".into(),
                mesh: Arc::new(b.build()),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        };
        let accel = Accel::build(&scene);
        let sd = proj.sun_dir();
        assert!(sd[0] < 0.0, "sun toward -X: {sd:?}");
        assert!(
            accel.occluded([0.0, 0.0, 1.0], sd, 0.0, 1e30),
            "point behind wall is shadowed"
        );
        // the wall is 10 m tall and the sun is 30° up: at x=+5 the shadow reaches z = 10 + 0 → the
        // ray toward the sun clears the wall only above z ≈ 10 + 7·tan(30°) ≈ 14 m
        assert!(
            !accel.occluded([5.0, 0.0, 30.0], sd, 0.0, 1e30),
            "point in the open sees the sun"
        );
        assert!(
            accel.occluded([5.0, 0.0, 5.0], sd, 0.0, 1e30),
            "low point is still behind the wall"
        );
        // ambient is bluish and nonzero
        let amb = l.ambient([0.0, 0.0, 1.0]);
        assert!(lum(amb) > 0.05 && amb[2] > amb[0], "day ambient: {amb:?}");
        let _ = scene;
    }

    fn project_at(loc: V3, look: V3) -> Project {
        let mut proj = Project::default();
        proj.shot.camera_keys = vec![
            crate::project::CameraKey { at: 0.0, loc, look },
            crate::project::CameraKey { at: 1.0, loc, look },
        ];
        proj
    }

    fn quad_scene(a: V3, b: V3, c: V3, d: V3, mat: &str) -> Scene {
        let mut q = Builder::new("q");
        q.quad_unit(a, b, c, d, mat, Some(0.5));
        Scene {
            objects: vec![Object {
                name: "quad".into(),
                mesh: Arc::new(q.build()),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        }
    }

    #[test]
    fn image_material_changes_albedo_and_emission_and_falls_back() {
        let maps = Maps::default();
        let ctx = material::ShadeCtx {
            uv: [0.5, 0.5],
            pos: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            rnd: 0.5,
            obj_rnd: 0.5,
            flat: true,
            maps: &maps,
        };
        // albedo_image: printed_* artwork replaces the average fallback colour
        let mut s = material::shade("print_shops", &ctx);
        assert_eq!(s.albedo_image, Some("textures/signs/shops.png"));
        let fallback = s.col;
        let bank = TextureBank::new();
        let img = bank.load(s.albedo_image.unwrap()).expect("PNG bundled");
        let mean = img.mean();
        // choose a UV where the artwork differs clearly from its mean
        let mut probe = [0.5f32, 0.5];
        let mut best = 0.0f32;
        for i in 0..8 {
            for j in 0..8 {
                let uv = [(i as f32 + 0.5) / 8.0, (j as f32 + 0.5) / 8.0];
                let t = img.sample(uv);
                let d = (t[0] - mean[0]).abs() + (t[1] - mean[1]).abs() + (t[2] - mean[2]).abs();
                if d > best {
                    best = d;
                    probe = uv;
                }
            }
        }
        assert!(best > 0.05, "artwork has spatial variation: {best}");
        apply_shade_images(&mut s, &bank, probe, 0.0, "print_shops");
        let delta = (0..3)
            .map(|c| (s.col[c] - fallback[c]).abs())
            .fold(0.0f32, f32::max);
        assert!(
            delta > 0.02,
            "albedo_image changes colour: fallback {fallback:?} vs {:?}",
            s.col
        );
        // missing asset bank keeps the deterministic average fallback
        let mut s_missing = material::shade("print_shops", &ctx);
        let missing = TextureBank::with_root(std::env::temp_dir().join(format!(
            "cinematica_assets_inexistentes_{}",
            std::process::id()
        )));
        apply_shade_images(&mut s_missing, &missing, probe, 0.0, "print_shops");
        assert_eq!(s_missing.col, fallback);

        // emission_image: lightbox artwork replaces the average emission
        let mut sb = material::shade("box_vr", &ctx);
        assert_eq!(sb.emission_image, Some("textures/signs/vr.png"));
        let fb_emit = sb.emit;
        let bank2 = TextureBank::new();
        let vimg = bank2.load("textures/signs/vr.png").unwrap();
        let vmean = vimg.mean();
        let mut probe2 = [0.5f32, 0.5];
        let mut best2 = 0.0f32;
        for i in 0..8 {
            for j in 0..8 {
                let uv = [(i as f32 + 0.5) / 8.0, (j as f32 + 0.5) / 8.0];
                let t = vimg.sample(uv);
                let d = (t[0] - vmean[0]).abs() + (t[1] - vmean[1]).abs() + (t[2] - vmean[2]).abs();
                if d > best2 {
                    best2 = d;
                    probe2 = uv;
                }
            }
        }
        apply_shade_images(&mut sb, &bank2, probe2, 0.0, "box_vr");
        let delta_e = (0..3)
            .map(|c| (sb.emit[c] - fb_emit[c]).abs())
            .fold(0.0f32, f32::max);
        assert!(
            delta_e > 0.001,
            "emission_image changes emit: fallback {fb_emit:?} vs {:?}",
            sb.emit
        );

        // extra_images are preloaded into the bank
        let mut bb = material::shade("led_bb1", &ctx);
        assert!(bb.extra_images.len() >= 2);
        let bank3 = TextureBank::new();
        apply_shade_images(&mut bb, &bank3, [0.5, 0.5], 0.0, "led_bb1");
        for p in bb.extra_images {
            assert!(bank3.load(p).is_some(), "extra image {p} carregada");
        }
    }

    #[test]
    fn refract_dir_bends_and_total_reflects() {
        let n = [0.0f32, 0.0, 1.0];
        let d = norm([0.5f32, 0.0, -0.866_025_4]);
        let t = refract_dir(d, n, 1.0 / 1.5).unwrap();
        assert!((len(t) - 1.0).abs() < 1e-4);
        assert!(
            t[0] > 0.0 && t[0] < d[0] && t[2] < 0.0,
            "bends toward the normal: d {d:?} -> t {t:?}"
        );
        // straight-on ray passes unchanged
        let straight = refract_dir([0.0, 0.0, -1.0], n, 1.0 / 1.5).unwrap();
        assert!((straight[2] + 1.0).abs() < 1e-5);
        // inside glass → air beyond the critical angle is reflected
        let grazing = norm([0.95f32, 0.0, -0.312_249_9]);
        assert!(refract_dir(grazing, n, 1.5).is_none());
    }

    #[test]
    fn glass_cube_transmits_refracts_and_is_deterministic() {
        let proj = project_at([0.0, -10.0, 0.0], [0.0, 0.0, 0.0]);
        let shot = proj.shot.clone();
        let maps = Maps::default();
        // emissive orange wall far behind the camera target
        let wall = quad_scene(
            [-10.0, 8.0, -10.0],
            [10.0, 8.0, -10.0],
            [10.0, 8.0, 10.0],
            [-10.0, 8.0, 10.0],
            "st_e_amber",
        );
        let wall_only = render(&wall, &shot, &proj, &maps, 1.0, 32, 1, &|_| {});
        let ci = (wall_only.h / 2) * wall_only.w + wall_only.w / 2;
        let wall_px = wall_only.rgb[ci];
        assert!(
            wall_px[0] > 1.0 && wall_px[0] > wall_px[2] * 2.0,
            "wall {wall_px:?}"
        );

        // same scene with a glass cube between camera and wall
        let mut b = Builder::new("glass_cube");
        b.boxx([-0.8, 2.0, -0.8], [0.8, 3.2, 0.8], "st_glass");
        let mut scene = wall.clone();
        scene.objects.push(Object {
            name: "cubo_vidro".into(),
            mesh: Arc::new(b.build()),
            matrix: Mat4::IDENTITY,
            obj_rnd: 0.5,
        });
        let fr = render(&scene, &shot, &proj, &maps, 1.0, 32, 1, &|_| {});
        let glass_px = fr.rgb[ci];
        assert!(glass_px.iter().all(|v| v.is_finite()));
        assert!(
            glass_px[0] > 0.05 && glass_px[0] > glass_px[2] * 1.2,
            "vidro transmite a parede laranja (tint trans_col): {glass_px:?}"
        );
        assert!(
            glass_px[0] > wall_px[0] * 0.1,
            "luz transmitida não é zerada: glass {:?} wall {:?}",
            glass_px,
            wall_px
        );
        // opaque reference cube does not transmit the orange wall
        let mut ob = Builder::new("opaque_cube");
        ob.boxx([-0.8, 2.0, -0.8], [0.8, 3.2, 0.8], "st_glass_dark");
        let mut opaque_scene = wall.clone();
        opaque_scene.objects.push(Object {
            name: "cubo_opaco".into(),
            mesh: Arc::new(ob.build()),
            matrix: Mat4::IDENTITY,
            obj_rnd: 0.5,
        });
        let fo = render(&opaque_scene, &shot, &proj, &maps, 1.0, 32, 1, &|_| {});
        let opaque_px = fo.rgb[ci];
        assert!(
            glass_px[0] > opaque_px[0] * 5.0 + 0.05,
            "vidro transmite mais que vidro escuro opaco: glass {glass_px:?} opaque {opaque_px:?}"
        );
        // deterministic glass/refraction transport
        let fr2 = render(&scene, &shot, &proj, &maps, 1.0, 32, 1, &|_| {});
        assert_eq!(fr.rgb, fr2.rgb);
    }

    #[test]
    fn alpha_blends_transparent_surface_with_background() {
        let proj = project_at([0.0, -10.0, 0.0], [0.0, 0.0, 0.0]);
        let shot = proj.shot.clone();
        let maps = Maps::default();
        // emissive warm wall behind
        let wall = quad_scene(
            [-12.0, 8.0, -12.0],
            [12.0, 8.0, -12.0],
            [12.0, 8.0, 12.0],
            [-12.0, 8.0, 12.0],
            "st_e_warm",
        );
        let fr_wall = render(&wall, &shot, &proj, &maps, 1.0, 32, 1, &|_| {});
        let ci = (fr_wall.h / 2) * fr_wall.w + fr_wall.w / 2;
        let bg = fr_wall.rgb[ci];
        assert!(lum(bg) > 0.2, "wall emissiva {bg:?}");
        // bd_ghost always has alpha < 1 (0.04..0.62)
        let maps2 = Maps::default();
        let ctx = material::ShadeCtx {
            uv: [0.3, 0.4],
            pos: [0.0, 0.0, 0.0],
            normal: [0.0, -1.0, 0.0],
            rnd: 0.3,
            obj_rnd: 0.4,
            flat: false,
            maps: &maps2,
        };
        let ghost = material::shade("bd_ghost", &ctx);
        assert!(
            ghost.alpha > 0.0 && ghost.alpha < 0.7,
            "alpha {}",
            ghost.alpha
        );

        let mut scene = wall.clone();
        let ghost_mesh = Arc::new({
            let mut q = Builder::new("ghost");
            q.quad_unit(
                [-6.0, 4.0, -6.0],
                [6.0, 4.0, -6.0],
                [6.0, 4.0, 6.0],
                [-6.0, 4.0, 6.0],
                "bd_ghost",
                Some(0.5),
            );
            q.build()
        });
        scene.objects.push(Object {
            name: "veu".into(),
            mesh: ghost_mesh,
            matrix: Mat4::IDENTITY,
            obj_rnd: 0.5,
        });
        let fr = render(&scene, &shot, &proj, &maps, 1.0, 32, 1, &|_| {});
        let got = fr.rgb[ci];
        let dl = (lum(got) - lum(bg)).abs();
        assert!(dl > 1e-3, "alpha altera o pixel: got {got:?} bg {bg:?}");
        assert!(
            lum(got) > lum(bg) * 0.25 && lum(got) < lum(bg) * 1.5,
            "alpha mistura fundo (não opaco): got {got:?} bg {bg:?}"
        );
        // deterministic
        let fr2 = render(&scene, &shot, &proj, &maps, 1.0, 32, 1, &|_| {});
        assert_eq!(fr.rgb, fr2.rgb);
    }

    #[test]
    fn extended_shade_fields_change_surface_radiance() {
        let shot = Shot::default();
        let proj = Project {
            shot: shot.clone(),
            ..Project::default()
        };
        let light = Lighting::new(&shot, proj.sun_dir());
        let empty = Scene::default();
        let accel = Accel::build(&empty);
        let base = Shade {
            col: [0.5, 0.3, 0.2],
            rough: 0.6,
            spec: 0.5,
            ..Shade::default()
        };
        // Horizontal normal: the back-side translucency term sees the sky hemisphere on the
        // other side (below-horizon sky is black in the calibrated model).
        let n = [1.0f32, 0.0, 0.0];
        // oblique view looking slightly upward so the grazing-angle sheen rim and the clear-coat
        // reflection both sample the positive sky hemisphere above the horizon
        let v = norm([0.8f32, 0.0, -0.6]);
        let p = [0.0f32; 3];
        let base_c = shade_surface(&base, n, n, p, v, &light, &accel);
        let with = |f: &dyn Fn(&mut Shade)| {
            let mut s = base;
            f(&mut s);
            shade_surface(&s, n, n, p, v, &light, &accel)
        };
        let coat = with(&|s| s.coat = 1.0);
        let sheen = with(&|s| s.sheen = 0.5);
        let sss = with(&|s| {
            s.subsurface = 0.5;
            s.subsurface_scale = 0.012;
        });
        let tr = with(&|s| {
            s.translucency = 0.6;
            s.translucent_col = [0.5, 0.3, 0.2];
        });
        for (name, c) in [
            ("coat", coat),
            ("sheen", sheen),
            ("sss", sss),
            ("trans", tr),
        ] {
            assert!(
                lum(c) > lum(base_c) + 1e-4,
                "{name} deve acrescentar radiação: base {base_c:?} vs {c:?}"
            );
        }
    }

    #[test]
    fn attrs_hook_receives_frame_and_drives_material() {
        use std::sync::atomic::{AtomicU32, Ordering as AOrd};
        let proj = project_at([0.0, -10.0, 0.0], [0.0, 0.0, 0.0]);
        let shot = proj.shot.clone();
        let maps = Maps::default();
        let scene = quad_scene(
            [-6.0, 2.0, -6.0],
            [6.0, 2.0, -6.0],
            [6.0, 2.0, 6.0],
            [-6.0, 2.0, 6.0],
            "veh_paint",
        );
        let seen_frame = AtomicU32::new(0);
        let fr_r = render_with_attrs(
            &scene,
            &shot,
            &proj,
            &maps,
            1.0,
            32,
            32,
            &|_| {},
            &|q: &AttrQuery<'_>| {
                seen_frame.store(q.frame.to_bits(), AOrd::Relaxed);
                let mut a = q.base_attrs();
                a.object_color = Some([0.9, 0.04, 0.04]);
                a
            },
        );
        assert_eq!(seen_frame.load(AOrd::Relaxed), 1.0f32.to_bits());
        let fr_b = render_with_attrs(
            &scene,
            &shot,
            &proj,
            &maps,
            1.0,
            32,
            32,
            &|_| {},
            &|q: &AttrQuery<'_>| {
                let mut a = q.base_attrs();
                a.object_color = Some([0.04, 0.06, 0.9]);
                a
            },
        );
        let ci = (fr_r.h / 2) * fr_r.w + fr_r.w / 2;
        let r = fr_r.rgb[ci];
        let bl = fr_b.rgb[ci];
        assert!(r[0] > r[2] * 2.0, "veh_paint vermelho via hook: {r:?}");
        assert!(bl[2] > bl[0] * 2.0, "veh_paint azul via hook: {bl:?}");
        // default render (hook defaults) still works and is deterministic
        let fr_d = render(&scene, &shot, &proj, &maps, 1.0, 32, 1, &|_| {});
        let fr_d2 = render(&scene, &shot, &proj, &maps, 1.0, 32, 1, &|_| {});
        assert_eq!(fr_d.rgb, fr_d2.rgb);
    }

    // ---------------------------------------------------------------- C3/C4 path tracer tests

    fn box_scene(w: f32, h: f32, d: f32, mat: &str) -> Scene {
        let mut b = Builder::new("room");
        b.boxx([-w, -h, -d], [w, h, d], mat);
        Scene {
            objects: vec![Object {
                name: "room".into(),
                mesh: Arc::new(b.build()),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        }
    }

    #[test]
    fn white_furnace_closed_emitter_box_does_not_overbrighten() {
        // Closed box of pure emitters (tower_lamp: col 0, spec 0, L = [5, 4.2, 3.1]) around a
        // white diffuse panel seen head-on. Energy conservation + correct NEE/MIS must give ≈ L,
        // never more than L (a double-counted emission or missing MIS weight would overshoot).
        let mut proj = project_at([0.0, -3.0, 0.0], [0.0, 0.0, 0.0]);
        proj.shot.sun.strength = 0.0;
        proj.shot.sky.strength = 0.0;
        // room walls (pure emitter box) + white panel at y = 0 in front of the camera
        let mut b = Builder::new("furnace");
        b.boxx([-12.0, -12.0, -12.0], [12.0, 12.0, 12.0], "tower_lamp");
        b.quad_unit(
            [-8.0, 0.0, -8.0],
            [8.0, 0.0, -8.0],
            [8.0, 0.0, 8.0],
            [-8.0, 0.0, 8.0],
            "__const:1,1,1",
            Some(0.5),
        );
        let scene = Scene {
            objects: vec![Object {
                name: "furnace".into(),
                mesh: Arc::new(b.build()),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        };
        let maps = Maps::default();
        // Average a central patch over 16 spp so emitter-CDF noise is below 0.5 % when checking
        // energy conservation against the emitted radiance L = [5, 4.2, 3.1].
        let fr = render(&scene, &proj.shot, &proj, &maps, 1.0, 24, 16, &|_| {});
        assert!(
            fr.rgb.iter().all(|c| c.iter().all(|v| v.is_finite())),
            "furnace sem NaN/Inf"
        );
        let l = [5.0f32, 4.2, 3.1];
        let l_lum = lum(l);
        let mut sum = [0.0f32; 3];
        let mut n = 0.0f32;
        for y in 3..7 {
            for x in 8..16 {
                let c = fr.rgb[y * fr.w + x];
                sum[0] += c[0];
                sum[1] += c[1];
                sum[2] += c[2];
                n += 1.0;
            }
        }
        let px = [sum[0] / n, sum[1] / n, sum[2] / n];
        let px_lum = lum(px);
        println!("furnace px {px:?} lum {px_lum} expected {l_lum}");
        assert!(
            px_lum <= l_lum * 1.012,
            "white furnace devolve mais que a entrada: {px:?} lum {px_lum} > {}",
            l_lum * 1.012
        );
        assert!(
            px_lum > l_lum * 0.96,
            "white furnace escuro demais (MIS perdendo energia?): {px:?}"
        );
        let fr2 = render(&scene, &proj.shot, &proj, &maps, 1.0, 24, 16, &|_| {});
        assert_eq!(fr.rgb, fr2.rgb, "furnace determinístico bit a bit");
    }

    fn room_scene(wall_mat: &str) -> Scene {
        let mut b = Builder::new("interref");
        // floor, side walls, back wall (the bounce chamber) use wall_mat; target wall is gray;
        // ceiling is the pure emitter (tower_lamp)
        b.boxx([-4.0, -4.0, -0.2], [4.0, 4.0, 0.0], wall_mat);
        b.boxx([-4.2, -4.0, 0.0], [-4.0, 4.0, 4.0], wall_mat);
        b.boxx([4.0, -4.0, 0.0], [4.2, 4.0, 4.0], wall_mat);
        b.boxx([-4.0, -4.2, 0.0], [4.0, -4.0, 4.0], wall_mat);
        b.boxx([-4.0, 2.0, 0.0], [4.0, 2.2, 4.0], "__const:0.5,0.5,0.5");
        b.boxx([-4.2, -4.0, 4.0], [4.2, 4.0, 4.2], "tower_lamp");
        Scene {
            objects: vec![Object {
                name: "interref".into(),
                mesh: Arc::new(b.build()),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        }
    }

    fn center_lum(fr: &Frame) -> f32 {
        let mut s = 0.0f32;
        let mut n = 0usize;
        for y in (fr.h * 2 / 5)..(fr.h * 3 / 5) {
            for x in (fr.w * 2 / 5)..(fr.w * 3 / 5) {
                s += lum(fr.rgb[y * fr.w + x]);
                n += 1;
            }
        }
        s / n.max(1) as f32
    }

    #[test]
    fn diffuse_interreflection_brightens_walls_beyond_one_bounce() {
        let mut proj = project_at([0.0, -2.5, 2.0], [0.0, 2.0, 2.0]);
        proj.shot.sun.strength = 0.0;
        proj.shot.sky.strength = 0.0;
        let maps = Maps::default();
        let bright = room_scene("__const:0.85,0.85,0.85");
        let dark = room_scene("__const:0.01,0.01,0.01");
        let fb = render(&bright, &proj.shot, &proj, &maps, 1.0, 32, 8, &|_| {});
        let fd = render(&dark, &proj.shot, &proj, &maps, 1.0, 32, 8, &|_| {});
        let lb = center_lum(&fb);
        let ld = center_lum(&fd);
        println!("interref bright {lb} dark {ld}");
        assert!(
            lb.is_finite() && ld.is_finite() && lb > 0.0 && ld > 0.0,
            "paredes iluminadas: {lb} {ld}"
        );
        assert!(
            lb > ld * 1.04,
            "interreflexão difusa deve clarear a parede além do 1-bounce: bright {lb} dark {ld}"
        );
        // deterministic and no NaN on both
        assert!(fb.rgb.iter().all(|c| c.iter().all(|v| v.is_finite())));
        let fb2 = render(&bright, &proj.shot, &proj, &maps, 1.0, 32, 8, &|_| {});
        assert_eq!(fb.rgb, fb2.rgb);
    }

    #[test]
    fn sun_disc_soft_penumbra_and_energy_calibration() {
        let mut shot = Shot::default();
        shot.sun.elevation = 45.0;
        shot.sun.shadow_direction = 180.0; // sun toward +X/+Z, shadows toward -X
        shot.sun.strength = 6.9;
        let proj = Project {
            shot: shot.clone(),
            ..Project::default()
        };
        let sd = proj.sun_dir();
        assert!(sd[0] > 0.5 && sd[2] > 0.5, "sun_dir {sd:?}");
        let light = Lighting::new(&shot, sd);
        assert!(light.sun_on);
        // disc radiance × solid angle equals the calibrated direct-sun vector (old 1-bounce look)
        for c in 0..3 {
            let e = light.sun_rad[c] * light.sun_omega;
            assert!(
                (e - light.sun_e[c]).abs() <= 1e-3 * light.sun_e[c].max(1.0),
                "energia do disco solar ch {c}: {e} vs {}",
                light.sun_e[c]
            );
        }
        let mut rng = Rng::new(0xABCD_1234);
        let mut sx = 0.0f32;
        for _ in 0..256 {
            let l = light.sample_sun_dir(&mut rng);
            assert!(l.iter().all(|v| v.is_finite()));
            assert!((len(l) - 1.0).abs() < 1e-4);
            assert!(
                dot(l, light.sun_dir) >= light.sun_cos - 1e-5,
                "amostra fora do disco solar"
            );
            sx += dot(l, light.sun_dir);
        }
        let mean_mu = sx / 256.0;
        let cap_mu = 1.0 - 0.5 * (1.0 - light.sun_cos);
        assert!(
            (mean_mu - cap_mu).abs() < 0.002,
            "centroide do disco: {mean_mu} vs {cap_mu}"
        );

        // wall at x=0..0.1 with top z=4, ground z=0; at 45° the geometric shadow edge is x=-4
        let mut b = Builder::new("edge");
        b.boxx([0.0, -6.0, 0.0], [0.1, 6.0, 4.0], "plain");
        b.boxx([-12.0, -12.0, -0.5], [12.0, 12.0, 0.0], "plain");
        let scene = Scene {
            objects: vec![Object {
                name: "edge".into(),
                mesh: Arc::new(b.build()),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        };
        let accel = Accel::build(&scene);
        let fraction = |x: f32| -> f32 {
            let mut r = Rng::new(0x9911_2233);
            let p = [x, 0.0f32, 0.035];
            let mut vis = 0usize;
            for _ in 0..512 {
                let l = light.sample_sun_dir(&mut r);
                if !accel.occluded(p, l, 0.0, 1e30) {
                    vis += 1;
                }
            }
            vis as f32 / 512.0
        };
        let lit = fraction(-6.0);
        // with the 0.035 m shadow offset the exact geometric edge is at x = -(4 − 0.035)
        let edge = fraction(-3.965);
        let shadow = fraction(-2.0);
        println!("sun disc fractions lit {lit} edge {edge} shadow {shadow}");
        assert!(lit > 0.98, "ponto aberto visível: {lit}");
        assert!(shadow < 0.02, "ponto na sombra: {shadow}");
        assert!(
            edge > 0.2 && edge < 0.8,
            "penumbra suave no limiar do disco solar: {edge}"
        );
        // deterministic sampling
        assert_eq!(fraction(-3.965), edge);
    }

    #[test]
    fn direct_sun_not_clamped_by_indirect_clamp() {
        assert_eq!(MAX_TOTAL_BOUNCES, 6);
        assert_eq!(MAX_DIFFUSE_BOUNCES, 3);
        assert_eq!(MAX_GLOSSY_BOUNCES, 3);
        assert_eq!(MAX_TRANSMISSION_BOUNCES, 4);
        assert_eq!(RR_START_BOUNCE, 3);
        assert_eq!(INDIRECT_CLAMP, 8.0);
        assert_eq!(clamp_indirect([20.0, 4.0, -1.0]), [8.0, 4.0, 0.0]);

        let mut proj = project_at([0.0, 0.0, 10.0], [0.0, 0.0, 0.0]);
        proj.shot.sun.elevation = 90.0;
        proj.shot.sun.shadow_direction = 0.0;
        proj.shot.sun.strength = 250.0;
        proj.shot.sky.strength = 0.0;
        let scene = box_scene(8.0, 8.0, 0.2, "__const:1,1,1");
        let maps = Maps::default();
        let fr = render(&scene, &proj.shot, &proj, &maps, 1.0, 16, 1, &|_| {});
        let ci = (fr.h / 2) * fr.w + fr.w / 2;
        let px = fr.rgb[ci];
        println!("direct sun strong px {px:?} lum {}", lum(px));
        assert!(px.iter().all(|v| v.is_finite()));
        assert!(
            lum(px) > 8.0,
            "sol direto não deve ser cortado pelo clamp indireto 8: {px:?}"
        );
    }

    #[test]
    fn emitter_cdf_matches_power_and_bounce_limits_are_finite() {
        // Emitter power sampling: two pure-emitter panels of different areas.
        let mut b = Builder::new("emit");
        b.boxx([-3.0, -3.0, -3.0], [3.0, 3.0, 3.0], "tower_lamp");
        b.boxx([-1.0, 0.0, -1.0], [1.0, 0.0, 1.0], "__const:0.8,0.8,0.8");
        let scene = Scene {
            objects: vec![Object {
                name: "emit".into(),
                mesh: Arc::new(b.build()),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        };
        let maps = Maps::default();
        let accel = Accel::build(&scene);
        let bank = TextureBank::new();
        let attrs_closure = |q: &AttrQuery<'_>| q.base_attrs();
        let attrs: &AttrResolver<'_> = &attrs_closure;
        let env = ShadeEnv {
            accel: &accel,
            maps: &maps,
            bank: &bank,
            frame: 1.0,
            attrs,
        };
        let em = Emitters::build(&env);
        assert!(!em.list.is_empty() && em.total_power > 0.0);
        assert!(em.list.len() <= MAX_EMITTERS);
        let mut rng = Rng::new(0x1234_5678);
        let mut hits = vec![0usize; em.list.len()];
        for _ in 0..512 {
            let idx = em.sample(rng.f32()).unwrap();
            hits[idx] += 1;
        }
        for (i, e) in em.list.iter().enumerate() {
            let expect = e.power / em.total_power;
            if expect > 0.05 {
                let got = hits[i] as f32 / 512.0;
                assert!(
                    (got - expect).abs() < 0.12,
                    "CDF de potência emissor {i}: {got} vs {expect}"
                );
            }
        }

        // Facing chrome mirrors + glass inside an emitter box: bounces, RR, delta splits and
        // clamp must stay finite and deterministic at very low spp.
        let mut b = Builder::new("mirrors");
        b.boxx([-4.0, -4.0, -4.0], [4.0, 4.0, 4.0], "tower_lamp");
        b.quad_unit(
            [-2.0, 2.0, -2.0],
            [2.0, 2.0, -2.0],
            [2.0, 2.0, 2.0],
            [-2.0, 2.0, 2.0],
            "veh_chrome",
            Some(0.5),
        );
        b.boxx([-0.6, -1.0, -0.6], [0.6, 1.0, 0.6], "st_glass");
        let scene = Scene {
            objects: vec![Object {
                name: "mirrors".into(),
                mesh: Arc::new(b.build()),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        };
        let mut proj = project_at([0.0, -3.0, 0.0], [0.0, 0.0, 0.0]);
        proj.shot.sun.strength = 0.0;
        proj.shot.sky.strength = 0.0;
        let fr = render(&scene, &proj.shot, &proj, &maps, 1.0, 16, 2, &|_| {});
        assert!(
            fr.rgb.iter().all(|c| c.iter().all(|v| v.is_finite())),
            "limites de rebotes/RR sem NaN/Inf"
        );
        assert!(fr
            .rgb
            .iter()
            .all(|c| c.iter().all(|&v| v >= 0.0 && v < 1e6)));
        let fr2 = render(&scene, &proj.shot, &proj, &maps, 1.0, 16, 2, &|_| {});
        assert_eq!(fr.rgb, fr2.rgb);
    }

    #[test]
    fn white_bsdf_conserves_energy_under_uniform_sky() {
        let s = Shade {
            col: [1.0, 1.0, 1.0],
            rough: 0.62,
            metal: 0.0,
            spec: 0.5,
            ..Shade::default()
        };
        let n = [0.0f32, 0.0, 1.0];
        for (deg, tolerance) in [(0.0f32, 1.005f32), (45.0, 1.02), (70.0, 1.08)] {
            let a = deg.to_radians();
            let v = [a.sin(), 0.0, a.cos()];
            let bsdf = Bsdf::new(&s, n, v, true, true);
            let mut rng = Rng::new(0x1357_9BDF ^ deg.to_bits() as u64);
            let mut sum = 0.0f32;
            const N: usize = 8192;
            for _ in 0..N {
                let u = rng.f32();
                let lobe = if u < bsdf.p_diff {
                    Lobe::Diffuse
                } else if u < bsdf.p_diff + bsdf.p_spec {
                    Lobe::Spec
                } else {
                    Lobe::Coat
                };
                let pj = bsdf.lobe_prob(lobe);
                if pj <= 0.0 {
                    continue;
                }
                let l = match bsdf.sample_lobe(v, lobe, rng.f32(), rng.f32()) {
                    Some(l) => l,
                    None => continue,
                };
                let (f, pdf) = bsdf.lobe_f_pdf(v, l, lobe);
                let q = pj * pdf;
                if q > 1e-12 {
                    // constant environment radiance 1: outgoing sample = f·cos/q
                    sum += lum_v3(mul(f, dot(n, l).max(0.0) / q));
                }
            }
            let reflectance = sum / N as f32;
            println!("white BSDF reflectance at {deg}° = {reflectance}");
            assert!(
                reflectance <= tolerance,
                "refletância direcional branca > 1 em {deg}°: {reflectance} (tol {tolerance})"
            );
            assert!(
                reflectance > 0.55,
                "refletância branca baixa demais: {reflectance}"
            );
        }
        // pure Lambert (spec = 0) is exactly 1 under a uniform sky
        let mut pure = s;
        pure.spec = 0.0;
        let bsdf = Bsdf::new(&pure, n, n, true, true);
        assert!((bsdf.alb[0] - 1.0).abs() < 1e-5);
        assert_eq!(bsdf.p_diff, 1.0);
        let (f, pdf) = bsdf.lobe_f_pdf(n, n, Lobe::Diffuse);
        assert!((f[0] - 1.0 / PI).abs() < 1e-5);
        assert!((pdf - 1.0 / PI).abs() < 1e-5);
    }

    #[test]
    fn passes_sizes_are_finite_coherent_and_deterministic() {
        let mut b = Builder::new("passes");
        b.boxx(
            [-20.0, -20.0, -0.5],
            [20.0, 20.0, 0.0],
            "__const:0.5,0.5,0.5",
        );
        b.boxx([-2.0, 2.0, 0.0], [2.0, 6.0, 5.0], "__const:0.4,0.4,0.4");
        let scene = Scene {
            objects: vec![Object {
                name: "passes".into(),
                mesh: Arc::new(b.build()),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        };
        let proj = project_at([0.0, -26.0, 10.0], [0.0, 4.0, 3.0]);
        let maps = Maps::default();
        let p = render_passes(&scene, &proj.shot, &proj, &maps, 1.0, 32, 4, &|_| {});
        let n = p.beauty.w * p.beauty.h;
        assert_eq!(p.beauty.rgb.len(), n);
        assert_eq!(p.depth.len(), n);
        assert_eq!(p.mist.len(), n);
        assert_eq!(p.sunmap.len(), n);
        assert_eq!(p.depth, p.beauty.depth);
        assert!(p.beauty.rgb.iter().all(|c| c.iter().all(|v| v.is_finite())));
        assert!(p.depth.iter().all(|v| v.is_finite() && *v > 0.0));
        assert!(p.sunmap.iter().all(|v| v.is_finite() && *v >= 0.0));
        assert!(p
            .mist
            .iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
        let smax = p.sunmap.iter().cloned().fold(0.0f32, f32::max);
        assert!(smax > 0.0, "sunmap deve ter áreas iluminadas");
        assert!(
            p.sunmap.iter().any(|&v| v < smax * 0.5),
            "sunmap deve distinguir sombra/penumbra de área aberta"
        );
        // sky pixels: mist = 1; geometry before near: mist = 0
        for i in 0..n {
            if p.depth[i] >= 1e5 {
                assert_eq!(p.mist[i], 1.0);
            }
        }
        // beauty is bit-identical to render() with the same args and deterministic
        let fr = render(&scene, &proj.shot, &proj, &maps, 1.0, 32, 4, &|_| {});
        assert_eq!(p.beauty.rgb, fr.rgb);
        assert_eq!(p.beauty.depth, fr.depth);
        let p2 = render_passes(&scene, &proj.shot, &proj, &maps, 1.0, 32, 4, &|_| {});
        assert_eq!(p.beauty.rgb, p2.beauty.rgb);
        assert_eq!(p.sunmap, p2.sunmap);
        assert_eq!(p.mist, p2.mist);
    }

    fn classic_scene() -> (Scene, Project) {
        let mut b = Builder::new("golden");
        b.boxx(
            [-20.0, -20.0, -0.5],
            [20.0, 20.0, 0.0],
            "__const:0.5,0.5,0.5",
        );
        b.boxx([-2.0, 2.0, 0.0], [2.0, 6.0, 5.0], "__const:0.4,0.4,0.4");
        let scene = Scene {
            objects: vec![Object {
                name: "golden".into(),
                mesh: Arc::new(b.build()),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        };
        let proj = project_at([0.0, -26.0, 10.0], [0.0, 4.0, 3.0]);
        (scene, proj)
    }

    fn frame_hash(fr: &Frame) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut feed = |bytes: [u8; 4]| {
            for byte in bytes {
                h ^= byte as u64;
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        for c in &fr.rgb {
            for v in c {
                feed(v.to_bits().to_le_bytes());
            }
        }
        for d in &fr.depth {
            feed(d.to_bits().to_le_bytes());
        }
        h
    }

    #[test]
    fn classic_render_matches_golden_output() {
        // Hash updated intentionally for the C8 round-2 parity recalibration (calibrated
        // Multiple-Scattering sky, exact Smith GGX + energy budget, secondary-vertex NEE
        // throughput and emitter shadow tmax fix, once-per-entry glass tint). The classic path
        // remains bit-deterministic (sample sequence, accumulation order and RNG unchanged);
        // previous pre-C8 hash was 0xafc5_61ad_e2c8_4f41.
        let (scene, proj) = classic_scene();
        let maps = Maps::default();
        let fr = render(&scene, &proj.shot, &proj, &maps, 1.0, 32, 4, &|_| {});
        assert_eq!(frame_hash(&fr), 0x2775_04e6_b935_e5f3);
    }

    #[test]
    fn adaptive_is_deterministic_reports_progress_and_falls_back() {
        let (scene, proj) = classic_scene();
        let maps = Maps::default();
        let opts = AdaptiveOpts::new(0.02, 1, 8).with_check_every(2);
        let log = std::sync::Mutex::new(Vec::<f32>::new());
        let a = render_adaptive(
            &scene,
            &proj.shot,
            &proj,
            &maps,
            1.0,
            32,
            opts,
            DenoiseOpts::default(),
            &|p| log.lock().unwrap().push(p),
        );
        let b = render_adaptive(
            &scene,
            &proj.shot,
            &proj,
            &maps,
            1.0,
            32,
            opts,
            DenoiseOpts::default(),
            &|_| {},
        );
        // deterministic bit for bit
        assert_eq!(a.frame.rgb, b.frame.rgb);
        assert_eq!(a.frame.depth, b.frame.depth);
        assert_eq!(a.stats, b.stats);
        assert!(!a.denoised);
        assert_eq!(a.frame.rgb.len(), a.frame.w * a.frame.h);
        assert_eq!(a.stats.pixels, a.frame.w * a.frame.h);
        assert_eq!(
            a.stats.max_samples,
            a.stats.pixels as u64 * opts.max_spp as u64
        );
        assert!(a.stats.total_samples > 0 && a.stats.total_samples <= a.stats.max_samples);
        assert!(a.frame.rgb.iter().all(|c| c.iter().all(|v| v.is_finite())));
        assert!(a.stats.iterations >= 2);
        // progress reported: starts at 0, monotonic, ends at 1
        let prog = log.into_inner().unwrap();
        assert!(prog.len() >= 2, "progresso precisa ser reportado");
        assert_eq!(prog[0], 0.0);
        assert_eq!(*prog.last().unwrap(), 1.0);
        assert!(
            prog.windows(2).all(|w| w[1] >= w[0]),
            "progresso monotônico: {prog:?}"
        );
        // disabled fallback is bit-identical to classic render with max_spp
        let off = AdaptiveOpts {
            enabled: false,
            max_spp: 4,
            ..Default::default()
        };
        let c = render_adaptive(
            &scene,
            &proj.shot,
            &proj,
            &maps,
            1.0,
            32,
            off,
            DenoiseOpts::default(),
            &|_| {},
        );
        let classic = render(&scene, &proj.shot, &proj, &maps, 1.0, 32, 4, &|_| {});
        assert_eq!(c.frame.rgb, classic.rgb);
        assert_eq!(c.frame.depth, classic.depth);
    }

    #[test]
    fn adaptive_uses_fewer_samples_with_bounded_error() {
        let (scene, proj) = classic_scene();
        let maps = Maps::default();
        let opts = AdaptiveOpts::new(0.02, 1, 8).with_check_every(2);
        let ad = render_adaptive(
            &scene,
            &proj.shot,
            &proj,
            &maps,
            1.0,
            32,
            opts,
            DenoiseOpts::default(),
            &|_| {},
        );
        let fixed8 = render(&scene, &proj.shot, &proj, &maps, 1.0, 32, 8, &|_| {});
        let reference = render(&scene, &proj.shot, &proj, &maps, 1.0, 32, 32, &|_| {});
        assert!(
            ad.stats.total_samples < ad.stats.max_samples * 3 / 4,
            "adaptive deve gastar menos que o orçamento fixo: {} de {}",
            ad.stats.total_samples,
            ad.stats.max_samples
        );
        assert!(
            ad.stats.converged_pixels > 0,
            "alguns pixels (céu) devem convergir cedo"
        );
        assert!(ad.stats.budget_fraction < 0.75);
        let mse_lum = |fr: &Frame| -> f64 {
            let mut e = 0.0f64;
            for i in 0..fr.rgb.len() {
                let d = (lum(fr.rgb[i]) - lum(reference.rgb[i])) as f64;
                e += d * d;
            }
            e / fr.rgb.len() as f64
        };
        let err_ad = mse_lum(&ad.frame);
        let err_fixed = mse_lum(&fixed8);
        // Adaptive keeps essentially the fixed-max-spp accuracy while tracing far fewer samples;
        // in particular it beats a fixed render with the adaptive average sample count.
        assert!(
            err_ad <= err_fixed * 1.5 + 1e-8,
            "erro adaptive {err_ad} vs fixo 8 spp {err_fixed}"
        );
        let avg_ceil = ad.stats.avg_spp.ceil().max(1.0) as u32;
        let avg_fixed = render(&scene, &proj.shot, &proj, &maps, 1.0, 32, avg_ceil, &|_| {});
        let err_avg_fixed = mse_lum(&avg_fixed);
        let avg_fixed_samples = (avg_fixed.rgb.len() as u64) * avg_ceil as u64;
        assert!(
            ad.stats.total_samples < avg_fixed_samples,
            "orçamento adaptativo {} vs fixo {} spp ({} amostras)",
            ad.stats.total_samples,
            avg_ceil,
            avg_fixed_samples
        );
        assert!(
            err_ad < err_avg_fixed,
            "erro adaptive {err_ad} vs fixo {avg_ceil} spp {err_avg_fixed}"
        );
    }

    #[test]
    fn denoise_reduces_noise_and_preserves_edges() {
        let (w, h) = (64usize, 32usize);
        let mut rgb = vec![[0f32; 3]; w * h];
        let mut rng = Rng::new(0xDEAD_BEEF);
        for y in 0..h {
            for x in 0..w {
                let base = if x < w / 2 { 0.18 } else { 0.82 };
                let mut c = [0f32; 3];
                for ch in 0..3 {
                    c[ch] = base + (rng.f32() - 0.5) * 0.16;
                }
                rgb[y * w + x] = c;
            }
        }
        let orig = rgb.clone();
        let flat_var = |img: &[[f32; 3]]| -> f32 {
            let mut sum = 0f64;
            let mut sq = 0f64;
            let mut n = 0usize;
            for y in 4..h - 4 {
                for x in 4..w / 2 - 4 {
                    let l = lum(img[y * w + x]) as f64;
                    sum += l;
                    sq += l * l;
                    n += 1;
                }
            }
            let mean = sum / n as f64;
            ((sq - n as f64 * mean * mean) / (n as f64 - 1.0)).max(0.0) as f32
        };
        let edge_grad = |img: &[[f32; 3]]| -> f32 {
            let mut sum = 0f32;
            let mut n = 0usize;
            for y in 2..h - 2 {
                let a = lum(img[y * w + w / 2 - 1]);
                let b = lum(img[y * w + w / 2]);
                sum += (b - a).abs();
                n += 1;
            }
            sum / n as f32
        };
        let v0 = flat_var(&orig);
        let e0 = edge_grad(&orig);
        let opts = DenoiseOpts::new(3, 1.0);
        denoise_rgb(&mut rgb, w, h, None, &opts);
        let v1 = flat_var(&rgb);
        let e1 = edge_grad(&rgb);
        assert!(v1 < v0 * 0.35, "variância plana deve cair: {v0} -> {v1}");
        assert!(
            e1 > e0 * 0.6,
            "gradiente de borda forte preservado: {e0} -> {e1}"
        );
        assert!(rgb.iter().all(|c| c.iter().all(|v| v.is_finite())));
        // deterministic
        let mut rgb2 = orig.clone();
        denoise_rgb(&mut rgb2, w, h, None, &opts);
        assert_eq!(rgb, rgb2);
        // disabled is exact no-op
        let mut same = orig.clone();
        denoise_rgb(&mut same, w, h, None, &DenoiseOpts::default());
        assert_eq!(same, orig);
        // strength 0 is exact no-op
        let mut same0 = orig.clone();
        denoise_rgb(&mut same0, w, h, None, &DenoiseOpts::new(3, 0.0));
        assert_eq!(same0, orig);
        // pure black stays pure black
        let mut black = vec![[0f32; 3]; 16 * 16];
        denoise_rgb(&mut black, 16, 16, None, &opts);
        assert!(black.iter().all(|c| *c == [0.0; 3]));
        // non-finite input sanitized, no NaN/panic
        let mut bad = vec![[f32::NAN, f32::INFINITY, 0.5]; 8 * 8];
        denoise_rgb(&mut bad, 8, 8, None, &DenoiseOpts::new(2, 1.0));
        assert!(bad.iter().all(|c| c.iter().all(|v| v.is_finite())));
        // empty input is a safe no-op
        let mut empty: Vec<[f32; 3]> = Vec::new();
        denoise_rgb(&mut empty, 0, 0, None, &opts);
        assert!(empty.is_empty());
    }

    #[test]
    fn adaptive_denoise_integrates_keeps_sky_and_is_deterministic() {
        let (scene, proj) = classic_scene();
        let maps = Maps::default();
        let opts = AdaptiveOpts::new(0.02, 1, 4).with_check_every(2);
        let clean = render_adaptive(
            &scene,
            &proj.shot,
            &proj,
            &maps,
            1.0,
            32,
            opts,
            DenoiseOpts::default(),
            &|_| {},
        );
        let den_opts = DenoiseOpts::new(3, 1.0);
        let a = render_adaptive(
            &scene,
            &proj.shot,
            &proj,
            &maps,
            1.0,
            32,
            opts,
            den_opts,
            &|_| {},
        );
        let b = render_adaptive(
            &scene,
            &proj.shot,
            &proj,
            &maps,
            1.0,
            32,
            opts,
            den_opts,
            &|_| {},
        );
        assert!(a.denoised && !clean.denoised);
        assert_eq!(a.stats, clean.stats);
        assert_eq!(a.frame.depth, clean.frame.depth);
        assert_eq!(a.frame.rgb, b.frame.rgb);
        assert!(a.frame.rgb.iter().all(|c| c.iter().all(|v| v.is_finite())));
        assert_ne!(
            a.frame.rgb, clean.frame.rgb,
            "denoise deve alterar a imagem"
        );

        // Sky-only scene: denoise keeps sky finite, non-black and close in mean luminance.
        // Use an upward-looking camera so every ray sees the positive sky hemisphere.
        let empty = Scene::default();
        let mut sky_proj = proj.clone();
        sky_proj.shot.camera_keys = vec![
            crate::project::CameraKey {
                at: 0.0,
                loc: [0.0, 0.0, 0.0],
                look: [0.0, 1.0, 2.0],
            },
            crate::project::CameraKey {
                at: 1.0,
                loc: [0.0, 0.0, 0.0],
                look: [0.0, 1.0, 2.0],
            },
        ];
        let mut sky = render(
            &empty,
            &sky_proj.shot,
            &sky_proj,
            &maps,
            1.0,
            32,
            2,
            &|_| {},
        );
        let sky_before = sky.rgb.clone();
        let depth_before = sky.depth.clone();
        denoise(&mut sky, &den_opts);
        assert_eq!(sky.depth, depth_before);
        assert!(sky.rgb.iter().all(|c| c.iter().all(|v| v.is_finite())));
        let mean_lum = |img: &[[f32; 3]]| -> f64 {
            img.iter().map(|c| lum(*c) as f64).sum::<f64>() / img.len() as f64
        };
        let l0 = mean_lum(&sky_before);
        let l1 = mean_lum(&sky.rgb);
        assert!(
            l1 > 0.0 && (l1 - l0).abs() <= l0 * 0.05,
            "céu: {l0} -> {l1}"
        );
        assert!(sky.rgb.iter().any(|c| lum(*c) > 0.01));
    }
}
