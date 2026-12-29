// SPDX-License-Identifier: MPL-2.0
//! Hairs that leave the cloth: stray fuzz, the tangle on felt, and the cut pile of a carpet.
//!
//! A strand is a bent line with a thickness. [`fuzz`] strews strays over a patch, [`tuft`] stands
//! the yarn of one knot upright with its plies untwisting towards the cut end. [`ribbons`] and
//! [`tubes`] turn strands into triangles: ribbons for a renderer that draws thousands of patches,
//! tubes for the reference pictures. [`thin`] makes the coarser levels: fewer hairs, each wider by
//! as much, so a patch keeps covering the same share of the picture.
use crate::rng::Rng;
use std::f32::consts::TAU;

type V = [f32; 3];

/// One hair: points from root to tip (y up, the cloth in x and z), half thickness, tone 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Strand {
    /// Root to tip, metres.
    pub at: Vec<V>,
    /// Half the thickness at the root, metres. The tip is thinner.
    pub r: f32,
    /// A random number of the hair, for its colour.
    pub tone: f32,
}

/// Triangles.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hairs {
    /// Corners, metres.
    pub pos: Vec<V>,
    /// Normals.
    pub nrm: Vec<V>,
    /// The way the hair runs at each corner.
    pub along: Vec<V>,
    /// 0 at the root to 1 at the tip, and the tone of the hair.
    pub uv: Vec<[f32; 2]>,
    /// Three corners to a triangle.
    pub tris: Vec<[u32; 3]>,
}

/// How the strays of a cloth stand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fuzz {
    /// Hairs to the square metre.
    pub dense: f32,
    /// Shortest and longest, metres.
    pub long: [f32; 2],
    /// Half thickness, metres.
    pub r: f32,
    /// How far they rise: 0 lying, 1 standing.
    pub rise: f32,
    /// How much they curl.
    pub curl: f32,
    /// How strongly they gather into wisps: 0 each for itself, 1 almost one.
    pub clump: f32,
}

impl Fuzz {
    /// Coarse goat hair: few, long, stiff.
    pub const GOAT: Fuzz = Fuzz { dense: 420_000.0, long: [0.004, 0.018], r: 0.000028, rise: 0.40, curl: 0.55, clump: 0.25 };
    /// Woollen yarn, woven.
    pub const WOOL: Fuzz = Fuzz { dense: 2_400_000.0, long: [0.0015, 0.007], r: 0.000011, rise: 0.40, curl: 1.4, clump: 0.35 };
    /// The tangle on felt.
    pub const FELT: Fuzz = Fuzz { dense: 2_600_000.0, long: [0.003, 0.012], r: 0.000013, rise: 0.30, curl: 2.0, clump: 0.7 };
}

#[allow(clippy::too_many_arguments)]
fn walk(rng: &mut Rng, root: V, mut az: f32, mut el: f32, long: f32, curl: f32, down: f32, n: usize) -> Vec<V> {
    let step = long / n as f32;
    let bend = rng.normal() * curl * 1.1;
    let mut p = root;
    let mut at = vec![p];
    for k in 0..n {
        let d = [el.cos() * az.cos(), el.sin(), el.cos() * az.sin()];
        p = [p[0] + d[0] * step, (p[1] + d[1] * step).max(0.3 * step.min(0.0003)), p[2] + d[2] * step];
        at.push(p);
        let f = 4.0 / n as f32;
        az += f * (bend + 0.7 * curl * rng.normal());
        el += f * (0.45 * curl * rng.normal() - down * (0.35 + 0.65 * k as f32 / n as f32) * (el + 0.25));
        el = el.clamp(-1.2, 1.5);
    }
    at
}

/// Strays over a patch of cloth `size` metres, centred on the origin. `top` is how high the cloth
/// stands at a place, so hairs start on the crests of the yarn.
pub fn fuzz(f: &Fuzz, size: [f32; 2], seed: u64, top: &dyn Fn(f32, f32) -> f32) -> Vec<Strand> {
    let mut rng = Rng::new(seed);
    let n = (f.dense * size[0] * size[1]).round().max(1.0) as usize;
    let mut hairs: Vec<Strand> = (0..n)
        .map(|_| {
            let (x, z) = ((rng.f() - 0.5) * size[0], (rng.f() - 0.5) * size[1]);
            let t = rng.f();
            let long = f.long[0] + (f.long[1] - f.long[0]) * t * t;
            let el = (f.rise * (0.4 + 1.2 * rng.f())).min(1.0) * 1.35;
            let az = rng.f() * TAU;
            Strand { at: walk(&mut rng, [x, 0.0, z], az, el, long, f.curl, 1.0 - f.rise, 10), r: f.r * (0.7 + 0.6 * rng.f()), tone: rng.f() }
        })
        .collect();
    // wisps of wisps: first large and tight, then small and loose
    clump(&mut hairs, 40, 0.85 * f.clump);
    clump(&mut hairs, 8, 0.55 * f.clump);
    for h in &mut hairs {
        let base = top(h.at[0][0], h.at[0][2]);
        // lying parts follow the cloth, free ends leave it
        for p in &mut h.at {
            p[1] += base.max(top(p[0], p[2]));
        }
    }
    hairs
}

/// Draws hairs towards the nearest of every `each`th hair, more so towards the tip. One hair in
/// eight stays a stray.
fn clump(hairs: &mut [Strand], each: usize, pull: f32) {
    let guides: Vec<Vec<V>> = hairs.iter().step_by(each).map(|h| h.at.clone()).collect();
    if guides.len() < 2 || pull <= 0.0 {
        return;
    }
    for (i, h) in hairs.iter_mut().enumerate() {
        if i % 8 == 3 {
            continue;
        }
        let far = |g: &[V]| (g[0][0] - h.at[0][0]).powi(2) + (g[0][2] - h.at[0][2]).powi(2);
        let Some(g) = guides.iter().min_by(|a, b| far(a).total_cmp(&far(b))) else { return };
        let last = h.at.len() - 1;
        for (k, p) in h.at.iter_mut().enumerate() {
            let w = pull * (k as f32 / last as f32).powf(0.7);
            *p = std::array::from_fn(|q| p[q] + (g[k][q] - p[q]) * w);
        }
    }
}

/// The two cut ends of one knot of pile, rooted at the origin, `pitch` metres apart from its
/// neighbours, `tall` metres. The pile leans towards +x by `lean` (0 upright, 1 half over).
pub fn tuft(pitch: [f32; 2], tall: f32, lean: f32, hairs: usize, seed: u64) -> Vec<Strand> {
    let mut rng = Rng::new(seed);
    let r = 0.5 * pitch[0].min(pitch[1]);
    let turn = rng.f() * TAU;
    // together the hairs fill the tuft
    let hr = r * (0.62 / hairs as f32).sqrt();
    (0..hairs)
        .map(|i| {
            let side = if i % 2 == 0 { 0.5 } else { -0.5 };
            let rho = rng.f().sqrt();
            let a = rng.f() * TAU;
            let own = tall * (0.94 + 0.09 * rng.f());
            let sway = [0.18 * r * rng.normal(), 0.18 * r * rng.normal()];
            let n = 6;
            let at = (0..=n)
                .map(|k| {
                    let t = k as f32 / n as f32;
                    // the twist lets go upward, and the tuft fills its place
                    let spin = turn + 2.6 * (1.0 - t);
                    let open = 0.45 + 0.75 * t.powf(1.6);
                    let ply = 0.42 * r * side * 2.0 * (1.0 - 0.35 * t);
                    let c = [ply * spin.cos() + 0.62 * r * rho * open * (a + spin).cos(), ply * spin.sin() + 0.62 * r * rho * open * (a + spin).sin()];
                    let fall = lean * tall * 0.65 * t * t;
                    [c[0] + fall + sway[0] * t, own * t * (1.0 - 0.16 * lean * t), c[1] + sway[1] * t]
                })
                .collect();
            Strand { at, r: hr * (0.8 + 0.4 * rng.f()), tone: rng.f() }
        })
        .collect()
}

/// The coarser level: about `keep` of the hairs, each so much thicker that together they cover as much as before.
pub fn thin(s: &[Strand], keep: f32) -> Vec<Strand> {
    let area = |s: &[Strand]| -> f32 { s.iter().map(|h| h.r * h.at.windows(2).map(|w| len(sub(w[1], w[0]))).sum::<f32>()).sum() };
    let n = ((s.len() as f32 * keep).round() as usize).clamp(1, s.len());
    let mut out: Vec<Strand> = (0..n).map(|i| s[i * s.len() / n].clone()).collect();
    let k = area(s) / area(&out).max(1e-20);
    for h in &mut out {
        h.r *= k;
        // half the joints are enough
        let last = h.at.len() - 1;
        let half = (last / 2).max(1);
        h.at = (0..=half).map(|i| h.at[i * last / half]).collect();
    }
    out
}

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn unit(a: V) -> V {
    let l = len(a).max(1e-12);
    a.map(|v| v / l)
}

fn sweep(s: &[Strand], sides: usize) -> Hairs {
    let mut o = Hairs::default();
    for h in s {
        let n = h.at.len();
        let first = o.pos.len() as u32;
        let yaw = h.tone * TAU;
        for (k, p) in h.at.iter().enumerate() {
            let d = unit(sub(h.at[(k + 1).min(n - 1)], h.at[k.saturating_sub(1)]));
            let a = unit(cross(d, [yaw.cos(), 0.35, yaw.sin()]));
            let b = cross(d, a);
            let t = k as f32 / (n - 1) as f32;
            let r = h.r * (1.0 - 0.65 * t * t);
            for q in 0..sides {
                // two sides make a flat ribbon, more a tube
                let g = TAU * q as f32 / sides as f32;
                let e: V = std::array::from_fn(|i| a[i] * g.cos() + b[i] * g.sin());
                o.pos.push(std::array::from_fn(|i| p[i] + e[i] * r));
                o.nrm.push(if sides == 2 { b } else { e });
                o.along.push(d);
                o.uv.push([t, h.tone]);
            }
        }
        let sides = sides as u32;
        for k in 0..n as u32 - 1 {
            for q in 0..if sides == 2 { 1 } else { sides } {
                let (a, b) = (first + k * sides + q, first + k * sides + (q + 1) % sides);
                o.tris.push([a, b, a + sides]);
                o.tris.push([b, b + sides, a + sides]);
            }
        }
    }
    o
}

/// Flat ribbons, two triangles to a joint; draw them two-sided.
pub fn ribbons(s: &[Strand]) -> Hairs {
    sweep(s, 2)
}
/// Three-sided tubes.
pub fn tubes(s: &[Strand]) -> Hairs {
    sweep(s, 3)
}
