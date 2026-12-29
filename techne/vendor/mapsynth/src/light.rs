//! Lighting for baked objects: a sun-and-sky model, the cheap runtime shader that reads the
//! baked maps, the plain no-occlusion shader it replaces, and a reference path tracer that
//! solves the rendering equation by brute force (for judging the other two).
//!
//! Every surface is Lambertian, so outgoing radiance is `albedo / pi * E` with `E` the
//! irradiance: sun (a directional light of normal irradiance `sun_e`) plus sky (radiance over
//! the sphere of directions) plus light bounced off other surfaces.
use crate::bvh::Ray;
use crate::mesh::{V3, v3};
use crate::object::{cosine_dir, hammersley, Scene, SurfPt};
use crate::rng::Rng;
use std::f32::consts::PI;

/// Sun and sky.
#[derive(Debug, Clone)]
pub struct Sky {
    /// Direction toward the sun (unit).
    pub sun: V3,
    /// Sun irradiance on a surface facing it.
    pub sun_e: V3,
    /// Sky radiance at the zenith.
    pub zenith: V3,
    /// Sky radiance at (and below) the horizon.
    pub horizon: V3,
    /// `f(n_y)`: cosine-weighted mean of `max(0, w_y)` over the hemisphere about a normal
    /// with height `n_y`, tabulated on [-1, 1].
    table: Vec<f32>,
}

impl Sky {
    /// Sky whose radiance runs linearly in `max(0, w_y)` from horizon to zenith.
    pub fn new(sun: V3, sun_e: V3, zenith: V3, horizon: V3) -> Sky {
        let k = 129;
        let table = (0..k)
            .map(|i| {
                let ny = -1.0 + 2.0 * i as f32 / (k - 1) as f32;
                let n = v3((1.0 - ny * ny).max(0.0).sqrt(), ny, 0.0);
                let m = 4096;
                (0..m).map(|j| {
                    let (a, b) = hammersley(j, m, 0.0, 0.0);
                    cosine_dir(n, a, b).y.max(0.0)
                }).sum::<f32>() / m as f32
            })
            .collect();
        Sky { sun: sun.norm(), sun_e, zenith, horizon, table }
    }

    /// Sky shape term `g(w) = max(0, w_y)`.
    #[inline]
    fn g(d: V3) -> f32 {
        d.y.max(0.0)
    }

    /// Cosine-weighted mean of `g` over the hemisphere of a normal with height `ny`.
    pub fn f(&self, ny: f32) -> f32 {
        let x = (ny.clamp(-1.0, 1.0) + 1.0) * 0.5 * (self.table.len() - 1) as f32;
        let i = (x as usize).min(self.table.len() - 2);
        let t = x - i as f32;
        self.table[i] * (1.0 - t) + self.table[i + 1] * t
    }

    /// Sky radiance toward `d`.
    #[inline]
    pub fn radiance(&self, d: V3) -> V3 {
        self.horizon + (self.zenith - self.horizon) * Self::g(d)
    }

    /// Irradiance from the whole unoccluded sky hemisphere about `n`.
    pub fn sky_open(&self, n: V3) -> V3 {
        (self.horizon + (self.zenith - self.horizon) * self.f(n.y)) * PI
    }
}

/// Plain shading with no occlusion of any kind (what a renderer without shadows or AO does).
/// `sun_shadow` multiplies the sun when a shadow map is available (1 = lit).
pub fn shade_plain(sky: &Sky, albedo: V3, n: V3, sun_shadow: f32) -> V3 {
    let e = sky.sun_e * (n.dot(sky.sun).max(0.0) * sun_shadow) + sky.sky_open(n);
    albedo.hmul(e) / PI
}

/// What the cheap shader reads from the baked maps at one point.
#[derive(Debug, Clone, Copy)]
pub struct BakedTexel {
    /// Albedo.
    pub albedo: V3,
    /// Shading normal.
    pub n: V3,
    /// Sky visibility.
    pub vis: f32,
    /// Bent normal.
    pub bent: V3,
    /// Mean occluder albedo.
    pub occ_albedo: V3,
    /// Mean occluder normal (unnormalised).
    pub occ_n: V3,
    /// Mean occluder sky visibility.
    pub occ_vis: f32,
    /// Mean occluder sun visibility over the year.
    pub occ_sun: f32,
}

/// Soft sun occlusion from the visibility cone: the unoccluded directions are modelled as a
/// cone about the bent normal holding cosine-weighted fraction `V` of the hemisphere, so its
/// half-angle has `cos a = sqrt(1 - V)`. The sun is visible when it lies inside the cone,
/// faded over a band (real openings are not circular).
pub fn cone_sun(vis: f32, bent: V3, sun: V3) -> f32 {
    let c = (1.0 - vis).max(0.0).sqrt();
    let w = 0.12 + 0.25 * (1.0 - vis);
    crate::noise::smooth(c - w, c + 0.5 * w, bent.dot(sun))
}

/// The cheap runtime shader: a handful of texture reads and no rays. `sun_shadow` = `None`
/// uses the cone test for the sun; `Some(s)` uses a shadow map's answer instead.
/// `bounce` adds first-bounce light from the bounce maps.
pub fn shade_baked(sky: &Sky, t: &BakedTexel, sun_shadow: Option<f32>, bounce: bool) -> V3 {
    let s = sky.sun;
    let sun_vis = sun_shadow.unwrap_or_else(|| cone_sun(t.vis, t.bent, s));
    let direct = sky.sun_e * (t.n.dot(s).max(0.0) * sun_vis);
    // Sky through the unoccluded part. Mean sky radiance over the visible directions: when the
    // opening is the whole hemisphere it is the cosine mean f(n_y); when it narrows to a
    // cone it tends to the radiance along the bent normal.
    let shape = Sky::g(t.bent) + (sky.f(t.bent.y) - Sky::g(t.bent)) * t.vis;
    let sky_e = (sky.horizon + (sky.zenith - sky.horizon) * shape) * (PI * t.vis);
    let mut e = direct + sky_e;
    if bounce {
        // The blocked fraction (1 - V) of the hemisphere sees occluders of albedo a_o whose
        // own irradiance is sun on their mean normal (times how often the sun reaches them)
        // plus the sky they see. Lambertian occluders of radiosity a_o E_o / pi seen over a
        // cosine-weighted fraction (1 - V) give irradiance (1 - V) a_o E_o.
        let on = t.occ_n;
        let e_occ = sky.sun_e * (on.dot(s).max(0.0) * t.occ_sun) + sky.sky_open(on.norm()) * t.occ_vis;
        e += t.occ_albedo.hmul(e_occ) * (1.0 - t.vis);
    }
    t.albedo.hmul(e) / PI
}

/// Reference: unidirectional path tracer with next-event estimation of the sun. Lambertian
/// BRDF, cosine-weighted bounces (throughput gains exactly the albedo), Russian roulette
/// after three bounces. `mat` gives (albedo, shading normal) at a hit.
pub fn path_trace(scene: &Scene, sky: &Sky, mut ray: Ray, rng: &mut Rng, max_depth: u32, mat: &dyn Fn(&SurfPt) -> (V3, V3)) -> V3 {
    let mut l = V3::default();
    let mut tp = V3::splat(1.0);
    for depth in 0..max_depth {
        let Some(sp) = scene.trace(&ray, 1e4) else {
            l += tp.hmul(sky.radiance(ray.d));
            break;
        };
        let (albedo, mut ns) = mat(&sp);
        let mut gn = sp.gn;
        if gn.dot(ray.d) > 0.0 {
            gn = -gn;
            ns = -ns;
        }
        let eps = 1e-3 * (1.0 + sp.pos.len());
        let o = sp.pos + gn * eps;
        let cs = ns.dot(sky.sun);
        if cs > 0.0 && gn.dot(sky.sun) > 0.0 && !scene.bvh.occluded(&Ray { o, d: sky.sun }, 1e4) {
            l += tp.hmul(albedo).hmul(sky.sun_e) * (cs / PI);
        }
        let d = cosine_dir(ns, rng.f(), rng.f());
        if d.dot(gn) <= 0.0 {
            break;
        }
        tp = tp.hmul(albedo);
        if depth >= 2 {
            let p = tp.x.max(tp.y).max(tp.z).clamp(0.05, 0.95);
            if rng.f() > p {
                break;
            }
            tp = tp / p;
        }
        ray = Ray { o, d };
    }
    l
}
