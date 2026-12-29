//! Forest floor and leaf litter grown by deposition and decay.
//!
//! The ground is built the way it forms: soil crumbs settle into a bumpy bed; every autumn
//! leaves, needles, straw and twigs fall onto it and drape over what is already there; older
//! layers darken, fragment and skeletonise as they rot until they become humus; living grass
//! and small plants grow up through the litter in clumps that spread from parent plants.
//! Every piece is stamped into a height field with a z-buffer, so later pieces lie on top of
//! earlier ones exactly as they would on a real floor.
use crate::field::Field;
use crate::material::Material;
use crate::noise::{fbm, lerp, lerp3, smooth};
use crate::rng::Rng;

/// Kinds of leaf outline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LeafShape {
    /// Pointed ellipse (beech, willow, birch).
    Ellipse,
    /// Lobed (oak).
    Lobed,
    /// Palmate with five points (maple).
    Palmate,
    /// Three round leaflets around a point (clover, wood sorrel).
    Trefoil,
}

/// One group of fallen or growing things.
#[derive(Debug, Clone)]
pub struct Fall {
    /// What falls.
    pub kind: Kind,
    /// How many per square metre.
    pub per_m2: f32,
    /// Size range in metres (length).
    pub size: (f32, f32),
    /// Age range 0 = fresh .. 1 = nearly humus.
    pub age: (f32, f32),
    /// Patchiness: 0 = even, 1 = only in clumps.
    pub clump: f32,
    /// Clump size in metres.
    pub clump_m: f32,
    /// Fresh colour (linear).
    pub fresh: [f32; 3],
    /// Dead / dry colour.
    pub dry: [f32; 3],
}

/// Piece types.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// Soil crumb or pebble (ellipsoid).
    Crumb,
    /// Small stone.
    Pebble,
    /// Bent stick.
    Twig,
    /// Conifer needle or dry grass straw.
    Straw,
    /// Living grass tuft (several blades from one root).
    Tuft,
    /// Fallen leaf.
    Leaf(LeafShape),
    /// Low plant rosette of leaflets (clover).
    Rosette,
}

/// Parameters of a ground.
#[derive(Debug, Clone)]
pub struct GroundParams {
    /// Seed.
    pub seed: u64,
    /// Tile size in metres.
    pub size_m: f32,
    /// Soil colour (linear) dry and damp.
    pub soil: [f32; 3],
    /// Damp soil colour.
    pub soil_damp: [f32; 3],
    /// Relief of the soil bed (metres).
    pub bed_relief: f32,
    /// Soil roughness.
    pub soil_rough: f32,
    /// What falls and grows, in order (bottom first).
    pub falls: Vec<Fall>,
}

struct Canvas {
    n: usize,
    texel: f32,
    h: Vec<f32>,
    col: Vec<[f32; 3]>,
    rough: Vec<f32>,
    top: Vec<Top>,
}

/// What lies on top of a texel once the ground has grown: bare soil or the kind of piece that
/// landed last there. The event engine (`events.rs`) uses it to know which texels hold living
/// plants that a tyre or a boot can flatten and which hold loose litter it can churn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Top {
    /// Bare soil bed.
    Soil,
    /// Soil crumb.
    Crumb,
    /// Small stone.
    Pebble,
    /// Stick.
    Twig,
    /// Needle or dry straw (already lying flat).
    Straw,
    /// Living grass blade.
    Tuft,
    /// Fallen leaf.
    Leaf,
    /// Living low plant (clover).
    Rosette,
}

impl Top {
    /// Living plant that stands up and can be pressed flat.
    pub fn is_plant(self) -> bool {
        matches!(self, Top::Tuft | Top::Rosette)
    }
}

fn top_of(k: Kind) -> Top {
    match k {
        Kind::Crumb => Top::Crumb,
        Kind::Pebble => Top::Pebble,
        Kind::Twig => Top::Twig,
        Kind::Straw => Top::Straw,
        Kind::Tuft => Top::Tuft,
        Kind::Leaf(_) => Top::Leaf,
        Kind::Rosette => Top::Rosette,
    }
}

impl Canvas {
    #[inline]
    fn idx(&self, x: i32, y: i32) -> usize {
        let n = self.n as i32;
        (y.rem_euclid(n) * n + x.rem_euclid(n)) as usize
    }
    fn hat(&self, x: f32, y: f32) -> f32 {
        let (x0, y0) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let a = lerp(self.h[self.idx(x0, y0)], self.h[self.idx(x0 + 1, y0)], fx);
        let b = lerp(self.h[self.idx(x0, y0 + 1)], self.h[self.idx(x0 + 1, y0 + 1)], fx);
        lerp(a, b, fy)
    }
    /// Plane the piece rests on: highest support among samples over its footprint.
    fn rest(&self, cx: f32, cy: f32, r: f32, sag: f32) -> (f32, f32, f32) {
        // Fit z = a + bx*dx + by*dy through the top of the support, then let it sag.
        let mut best = f32::MIN;
        let (mut gx, mut gy) = (0.0, 0.0);
        let pts = [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (0.7, 0.7), (-0.7, -0.7), (0.7, -0.7), (-0.7, 0.7)];
        let mut zs = [0.0f32; 9];
        for (k, (dx, dy)) in pts.iter().enumerate() {
            zs[k] = self.hat(cx + dx * r, cy + dy * r);
            best = best.max(zs[k]);
        }
        gx += (zs[1] - zs[2]) / (2.0 * r.max(1.0));
        gy += (zs[3] - zs[4]) / (2.0 * r.max(1.0));
        let mean = zs.iter().sum::<f32>() / 9.0;
        (lerp(best, mean, sag), gx, gy)
    }
}

/// Decay colour: fresh -> dry -> dark humus, with the age 0..1.
fn decay(fresh: [f32; 3], dry: [f32; 3], age: f32) -> [f32; 3] {
    let humus = [dry[0] * 0.35, dry[1] * 0.3, dry[2] * 0.28];
    if age < 0.5 { lerp3(fresh, dry, smooth(0.0, 0.5, age)) } else { lerp3(dry, humus, smooth(0.5, 1.0, age)) }
}

/// Grow a ground.
pub fn grow(p: &GroundParams, n: usize) -> Material {
    grow_layers(p, n).0
}

/// Grow a ground and also return what lies on top of each texel (row-major, `n * n`).
pub fn grow_layers(p: &GroundParams, n: usize) -> (Material, Vec<Top>) {
    let nf = n as f32;
    let texel = p.size_m / nf;
    let seed32 = p.seed as u32;
    let mut rng = Rng::new(p.seed);
    // Soil bed: clods at several scales (self-affine), damp in the hollows.
    let bed = Field::from_fn(n, |x, y| {
        let (u, v) = (x as f32 / nf, y as f32 / nf);
        p.bed_relief * (0.7 * fbm(u, v, 4, 7, 0.75, seed32 ^ 0xB0) + 0.3 * fbm(u, v, 48, 3, 0.5, seed32 ^ 0xB1))
    });
    let damp = bed.blur(12, 2).zip(&bed, |b, h| smooth(0.0, 0.4 * p.bed_relief, b - h));
    let mut cv = Canvas {
        n,
        texel,
        h: bed.d.clone(),
        col: damp.d.iter().map(|&d| lerp3(p.soil, p.soil_damp, d)).collect(),
        rough: damp.d.iter().map(|&d| p.soil_rough - 0.25 * d).collect(),
        top: vec![Top::Soil; n * n],
    };
    let area = p.size_m * p.size_m;
    for (fi, f) in p.falls.iter().enumerate() {
        let count = (f.per_m2 * area) as usize;
        let fs = seed32 ^ (0x1000 + fi as u32 * 77);
        // Clumps: parents scattered, children spread around them (colonisation).
        let mask = |x: f32, y: f32| {
            if f.clump <= 0.0 {
                return 1.0;
            }
            let cells = (p.size_m / f.clump_m).round().max(1.0) as i32;
            let m = 0.5 + 0.5 * fbm(x / nf, y / nf, cells, 4, 0.6, fs);
            lerp(1.0, smooth(0.45, 0.62, m), f.clump)
        };
        let mut placed = 0;
        let mut tries = 0;
        while placed < count && tries < count * 8 {
            tries += 1;
            let (cx, cy) = (rng.f() * nf, rng.f() * nf);
            if rng.f() > mask(cx, cy) {
                continue;
            }
            placed += 1;
            let len = rng.range(f.size.0, f.size.1) / texel;
            let age = rng.range(f.age.0, f.age.1);
            stamp(&mut cv, &mut rng, f, cx, cy, len, age, fs);
        }
    }
    // Pieces are thin: a texel-sharp step is softer in reality (and in any scan).
    let height = Field { n, d: cv.h }.blur(1, 1);
    // Shade the floor: pieces deep in the pile get less light (baked into albedo lightly).
    let tmp = Material { n, size_m: p.size_m, albedo: Vec::new(), height: height.clone(), rough: Field::new(1, 0.0) };
    let ao = tmp.ao();
    let albedo = cv.col.iter().zip(&ao.d).map(|(c, a)| c.map(|v| v * (0.7 + 0.3 * a))).collect();
    (Material { n, size_m: p.size_m, albedo, height, rough: Field { n, d: cv.rough } }, cv.top)
}

#[allow(clippy::too_many_arguments)]
fn stamp(cv: &mut Canvas, rng: &mut Rng, f: &Fall, cx: f32, cy: f32, len: f32, age: f32, fs: u32) {
    let texel = cv.texel;
    let nf = cv.n as f32;
    let tint = 1.0 + 0.18 * rng.normal();
    let hue = 0.06 * rng.normal();
    let base_col = decay(f.fresh, f.dry, age);
    let col0 = [base_col[0] * tint * (1.0 + hue), base_col[1] * tint, base_col[2] * tint * (1.0 - hue)];
    match f.kind {
        Kind::Crumb | Kind::Pebble => {
            let r = (0.5 * len).max(0.7);
            let (z0, _, _) = cv.rest(cx, cy, r, 0.7);
            let flat = if f.kind == Kind::Pebble { 0.5 } else { 0.25 };
            let e = rng.range(0.6, 1.0);
            let a = rng.f() * std::f32::consts::TAU;
            let (sa, ca) = a.sin_cos();
            let ri = r.ceil() as i32 + 1;
            for dy in -ri..=ri {
                for dx in -ri..=ri {
                    let lx = (dx as f32 * ca - dy as f32 * sa) / r;
                    let ly = (dx as f32 * sa + dy as f32 * ca) / (r * e);
                    let q = lx * lx + ly * ly;
                    if q >= 1.0 {
                        continue;
                    }
                    let z = z0 - 0.3 * r * texel * flat + (1.0 - q).sqrt() * r * texel * flat;
                    let k = cv.idx(cx as i32 + dx, cy as i32 + dy);
                    if z > cv.h[k] {
                        cv.h[k] = z;
                        let sh = 0.85 + 0.3 * (1.0 - q);
                        cv.col[k] = col0.map(|c| c * sh);
                        cv.rough[k] = if f.kind == Kind::Pebble { 0.55 } else { 0.9 };
                        cv.top[k] = top_of(f.kind);
                    }
                }
            }
        }
        Kind::Twig | Kind::Straw => {
            // A bent line; twigs are round, straw flat.
            let rad = if f.kind == Kind::Twig { rng.range(0.6, 1.0) * (len * 0.025).clamp(0.7, 4.0) } else { rng.range(0.5, 0.9) };
            let a0 = rng.f() * std::f32::consts::TAU;
            let bend = rng.normal() * 0.6 / len.max(4.0);
            let steps = (len as usize).max(2);
            let (z0, _, _) = cv.rest(cx, cy, len * 0.5, 0.35);
            let mut a = a0;
            let (mut x, mut y) = (cx - a0.cos() * len * 0.5, cy - a0.sin() * len * 0.5);
            let ri = rad.ceil() as i32 + 1;
            for s in 0..steps {
                let t = s as f32 / steps as f32;
                a += bend;
                x += a.cos();
                y += a.sin();
                // Twigs hold their own line (rigid); straw drapes.
                let support = if f.kind == Kind::Twig { z0 } else { cv.hat(x, y) };
                let thin = if f.kind == Kind::Twig { 1.0 - 0.5 * t } else { 1.0 - 0.3 * t };
                let rr = rad * thin;
                for dy in -ri..=ri {
                    for dx in -ri..=ri {
                        let d = ((dx * dx + dy * dy) as f32).sqrt();
                        if d > rr {
                            continue;
                        }
                        let prof = (1.0 - (d / rr).powi(2)).max(0.0).sqrt();
                        let z = support + rr * texel * (if f.kind == Kind::Twig { 0.7 + prof } else { 0.3 + 0.5 * prof });
                        let k = cv.idx(x as i32 + dx, y as i32 + dy);
                        if z > cv.h[k] {
                            cv.h[k] = z;
                            let stripe = 1.0 + 0.12 * (((s as f32) * 0.9).sin());
                            cv.col[k] = col0.map(|c| c * (0.7 + 0.45 * prof) * stripe);
                            cv.rough[k] = 0.7;
                            cv.top[k] = top_of(f.kind);
                        }
                    }
                }
            }
        }
        Kind::Tuft => {
            // Blades from one root, leaning out and arching; seen from above they are short
            // strokes radiating from the clump. Tips are drier than bases.
            let blades = 4 + rng.below(9);
            let (z0, _, _) = cv.rest(cx, cy, 2.0, 0.5);
            let lean = rng.f() * std::f32::consts::TAU;
            for _ in 0..blades {
                let a = lean + rng.normal() * 0.9;
                let bl = len * rng.range(0.5, 1.2);
                let w = rng.range(0.6, 1.1) * (bl / 25.0).clamp(0.6, 1.5);
                let curve = rng.normal() * 0.03;
                let tall = bl * texel * rng.range(0.1, 0.3);
                let dead = rng.chance(0.18);
                let bcol = if dead { f.dry } else { f.fresh };
                let bcol = bcol.map(|c| c * (1.0 + 0.2 * rng.normal()));
                let (mut x, mut y, mut aa) = (cx, cy, a);
                let steps = bl as usize + 1;
                for s in 0..steps {
                    let t = s as f32 / steps as f32;
                    aa += curve;
                    x += aa.cos();
                    y += aa.sin();
                    let rr = (w * (1.0 - 0.8 * t)).max(0.5);
                    let ri = rr.ceil() as i32;
                    // Height: rises then arches over.
                    let z = z0 + tall * (std::f32::consts::PI * (0.15 + 0.7 * t)).sin();
                    let c = lerp3(bcol, f.dry, smooth(0.6, 1.0, t) * 0.6);
                    for dy in -ri..=ri {
                        for dx in -ri..=ri {
                            let d = ((dx * dx + dy * dy) as f32).sqrt();
                            if d > rr {
                                continue;
                            }
                            let k = cv.idx(x as i32 + dx, y as i32 + dy);
                            let zz = z + 0.2 * rr * texel * (1.0 - d / rr);
                            if zz > cv.h[k] {
                                cv.h[k] = zz;
                                cv.col[k] = c.map(|v| v * (0.75 + 0.35 * (1.0 - d / rr)));
                                cv.rough[k] = 0.6;
                                cv.top[k] = top_of(f.kind);
                            }
                        }
                    }
                }
            }
        }
        Kind::Leaf(_) | Kind::Rosette => {
            let rosette = f.kind == Kind::Rosette;
            let shape = if let Kind::Leaf(s) = f.kind { s } else { LeafShape::Trefoil };
            let n_leaf = if rosette { 1 + rng.below(4) } else { 1 };
            let (zr, gx, gy) = cv.rest(cx, cy, len * 0.5, if rosette { 0.2 } else { 0.55 });
            let lift = if rosette { len * texel * rng.range(0.1, 0.3) } else { 0.0 };
            for li in 0..n_leaf {
                let (ox, oy) = if rosette && li > 0 { (rng.normal() * len * 0.6, rng.normal() * len * 0.6) } else { (0.0, 0.0) };
                let lx0 = cx + ox;
                let ly0 = cy + oy;
                let a = rng.f() * std::f32::consts::TAU;
                let (sa, ca) = a.sin_cos();
                let half = len * 0.5;
                let wid = match shape {
                    LeafShape::Ellipse => rng.range(0.3, 0.45),
                    LeafShape::Lobed => rng.range(0.45, 0.6),
                    LeafShape::Palmate => 0.95,
                    LeafShape::Trefoil => 1.0,
                };
                let curl = rng.range(-0.1, 0.25) * len * texel * (0.3 + 0.7 * age);
                let holes = smooth(0.45, 1.0, age);
                let leaf_seed = rng.next_u64() as u32;
                let ri = half.ceil() as i32 + 1;
                let lcol = col0;
                for dy in -ri..=ri {
                    for dx in -ri..=ri {
                        let u = (dx as f32 * ca + dy as f32 * sa) / half; // along midrib -1..1
                        let v = (-dx as f32 * sa + dy as f32 * ca) / half; // across
                        let (inside, vein) = leaf_shape(shape, u, v, wid);
                        if inside <= 0.0 {
                            continue;
                        }
                        let px = lx0 + dx as f32;
                        let py = ly0 + dy as f32;
                        // Rot eats holes between the veins first.
                        if holes > 0.0 {
                            let hn = 0.5 + 0.5 * fbm(px / nf, py / nf, (nf / (len * 0.4)).max(4.0) as i32, 2, 0.5, leaf_seed);
                            if hn < holes * (1.0 - vein) * 0.9 {
                                continue;
                            }
                        }
                        let k = cv.idx(px as i32, py as i32);
                        let plane = zr + gx * dx as f32 + gy * dy as f32;
                        let cup = curl * (v * v + 0.3 * u * u);
                        let z = plane.max(cv.h[k] - 0.4 * texel) + 0.12 * texel + cup + lift * (1.0 - 0.5 * (u * u + v * v)) + 0.15 * texel * vein;
                        if z > cv.h[k] - 0.05 * texel {
                            cv.h[k] = z.max(cv.h[k] + 0.08 * texel);
                            let edge_dry = smooth(0.6, 0.0, inside) * 0.35;
                            let c = lerp3(lcol, f.dry, edge_dry);
                            let vc = 1.0 + 0.18 * vein;
                            cv.col[k] = c.map(|x| x * vc);
                            cv.rough[k] = lerp(0.45, 0.85, age);
                            cv.top[k] = top_of(f.kind);
                        }
                    }
                }
                let _ = fs;
            }
        }

    }
}

/// Inside-ness (>0 inside, ~distance to the edge) and vein strength of a leaf at (u, v),
/// u along the midrib from stem (-1) to tip (1).
fn leaf_shape(shape: LeafShape, u: f32, v: f32, wid: f32) -> (f32, f32) {
    match shape {
        LeafShape::Ellipse | LeafShape::Lobed => {
            if !(-1.0..=1.0).contains(&u) {
                return (0.0, 0.0);
            }
            // Widest a bit below the middle, pointed tip.
            let t = (u + 1.0) * 0.5;
            let mut w = wid * (std::f32::consts::PI * t.powf(0.8)).sin().max(0.0);
            if shape == LeafShape::Lobed {
                w *= 0.75 + 0.25 * (t * 5.0 * std::f32::consts::TAU).sin().abs();
            }
            let inside = w - v.abs();
            let mid = smooth(0.025, 0.0, v.abs());
            let side = smooth(0.03, 0.0, (((u - v.abs() * 0.8) * 7.0).fract() - 0.5).abs() * 0.2) * smooth(0.0, 0.1, inside);
            (inside, mid.max(0.5 * side))
        }
        LeafShape::Palmate => {
            let r = (u * u + v * v).sqrt();
            let a = v.atan2(u);
            let lobes = 0.55 + 0.45 * ((a * 2.5).cos().abs()).powf(0.6);
            let inside = lobes - r;
            let vein = smooth(0.06, 0.0, ((a * 2.5).sin() * r).abs());
            (inside, vein)
        }
        LeafShape::Trefoil => {
            // Three round leaflets around the centre.
            let mut best: f32 = -1.0;
            for k in 0..3 {
                let a = k as f32 * std::f32::consts::TAU / 3.0;
                let (cx, cy) = (0.48 * a.cos(), 0.48 * a.sin());
                let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
                best = best.max(0.46 - d);
            }
            (best, 0.0)
        }
    }
}

/// Preset matching a temperate forest floor: grass clumps through brown litter and twigs.
pub fn forest_floor(seed: u64) -> GroundParams {
    let f = |kind, per_m2, size, age, clump, clump_m, fresh, dry| Fall { kind, per_m2, size, age, clump, clump_m, fresh, dry };
    GroundParams {
        seed,
        size_m: 2.0,
        soil: [0.20, 0.15, 0.09],
        soil_damp: [0.14, 0.11, 0.07],
        bed_relief: 0.012,
        soil_rough: 0.95,
        // Component colours measured from the reference (k-means of forrest_ground_01).
        falls: vec![
            f(Kind::Crumb, 9000.0, (0.002, 0.005), (0.8, 1.0), 0.0, 0.2, [0.20, 0.15, 0.09], [0.20, 0.15, 0.09]),
            f(Kind::Leaf(LeafShape::Ellipse), 5500.0, (0.008, 0.025), (0.3, 0.7), 0.3, 0.5, [0.36, 0.26, 0.16], [0.28, 0.21, 0.12]),
            f(Kind::Straw, 2500.0, (0.015, 0.05), (0.3, 0.6), 0.0, 0.2, [0.41, 0.30, 0.19], [0.40, 0.31, 0.19]),
            f(Kind::Tuft, 2800.0, (0.012, 0.035), (0.0, 0.2), 0.6, 0.4, [0.17, 0.26, 0.05], [0.33, 0.26, 0.14]),
            f(Kind::Twig, 90.0, (0.04, 0.16), (0.2, 0.5), 0.0, 0.2, [0.19, 0.15, 0.11], [0.15, 0.12, 0.09]),
            f(Kind::Twig, 40.0, (0.03, 0.10), (0.2, 0.5), 0.0, 0.2, [0.19, 0.15, 0.11], [0.15, 0.12, 0.09]),
            f(Kind::Pebble, 30.0, (0.003, 0.008), (0.0, 0.0), 0.0, 0.2, [0.52, 0.40, 0.27], [0.52, 0.40, 0.27]),
        ],
    }
}

/// Preset matching wet red-brown mud with clover colonies and a few leaves.
pub fn mud_leaves(seed: u64) -> GroundParams {
    let f = |kind, per_m2, size, age, clump, clump_m, fresh, dry| Fall { kind, per_m2, size, age, clump, clump_m, fresh, dry };
    GroundParams {
        seed,
        size_m: 2.0,
        // Measured from brown_mud_leaves_01 (k-means): mud, wet mud, leaf greens.
        soil: [0.17, 0.09, 0.042],
        soil_damp: [0.092, 0.059, 0.026],
        bed_relief: 0.008,
        soil_rough: 0.8,
        falls: vec![
            f(Kind::Crumb, 6000.0, (0.002, 0.006), (0.9, 1.0), 0.0, 0.2, [0.18, 0.10, 0.046], [0.18, 0.10, 0.046]),
            f(Kind::Pebble, 400.0, (0.002, 0.008), (0.0, 0.0), 0.0, 0.2, [0.25, 0.15, 0.08], [0.25, 0.15, 0.08]),
            f(Kind::Straw, 250.0, (0.02, 0.06), (0.4, 0.8), 0.0, 0.2, [0.17, 0.12, 0.06], [0.14, 0.09, 0.05]),
            f(Kind::Leaf(LeafShape::Ellipse), 120.0, (0.015, 0.035), (0.6, 1.0), 0.0, 0.3, [0.16, 0.10, 0.045], [0.14, 0.09, 0.04]),
            f(Kind::Rosette, 1100.0, (0.014, 0.026), (0.0, 0.15), 0.9, 0.5, [0.16, 0.19, 0.035], [0.27, 0.23, 0.054]),
            f(Kind::Rosette, 500.0, (0.012, 0.022), (0.0, 0.3), 0.85, 0.3, [0.24, 0.25, 0.045], [0.27, 0.23, 0.054]),
            f(Kind::Tuft, 300.0, (0.01, 0.025), (0.0, 0.2), 0.8, 0.45, [0.12, 0.13, 0.03], [0.20, 0.17, 0.06]),
        ],
    }
}

/// Template: gravel and pebbles over grit.
pub fn gravel(seed: u64) -> GroundParams {
    let f = |kind, per_m2, size, age, clump, clump_m, fresh, dry| Fall { kind, per_m2, size, age, clump, clump_m, fresh, dry };
    GroundParams {
        seed,
        size_m: 2.0,
        soil: [0.16, 0.14, 0.11],
        soil_damp: [0.10, 0.09, 0.07],
        bed_relief: 0.006,
        soil_rough: 0.9,
        falls: vec![
            f(Kind::Crumb, 20000.0, (0.001, 0.003), (0.9, 1.0), 0.0, 0.2, [0.18, 0.16, 0.13], [0.18, 0.16, 0.13]),
            f(Kind::Pebble, 2500.0, (0.006, 0.018), (0.0, 0.0), 0.0, 0.2, [0.30, 0.27, 0.23], [0.30, 0.27, 0.23]),
            f(Kind::Pebble, 500.0, (0.015, 0.04), (0.0, 0.0), 0.2, 0.4, [0.22, 0.20, 0.17], [0.22, 0.20, 0.17]),
            f(Kind::Leaf(LeafShape::Ellipse), 40.0, (0.015, 0.04), (0.4, 0.8), 0.5, 0.4, [0.30, 0.20, 0.10], [0.22, 0.15, 0.08]),
        ],
    }
}

/// Template: grass sward with straw thatch.
pub fn grass(seed: u64) -> GroundParams {
    let f = |kind, per_m2, size, age, clump, clump_m, fresh, dry| Fall { kind, per_m2, size, age, clump, clump_m, fresh, dry };
    GroundParams {
        seed,
        size_m: 2.0,
        soil: [0.14, 0.11, 0.07],
        soil_damp: [0.09, 0.07, 0.045],
        bed_relief: 0.008,
        soil_rough: 0.95,
        falls: vec![
            f(Kind::Crumb, 5000.0, (0.002, 0.005), (0.8, 1.0), 0.0, 0.2, [0.14, 0.11, 0.07], [0.14, 0.11, 0.07]),
            f(Kind::Straw, 4000.0, (0.03, 0.08), (0.4, 0.8), 0.2, 0.4, [0.35, 0.30, 0.17], [0.32, 0.27, 0.16]),
            f(Kind::Tuft, 8000.0, (0.02, 0.06), (0.0, 0.25), 0.3, 0.3, [0.10, 0.20, 0.04], [0.30, 0.26, 0.13]),
            f(Kind::Leaf(LeafShape::Trefoil), 400.0, (0.01, 0.02), (0.0, 0.2), 0.7, 0.3, [0.10, 0.18, 0.04], [0.25, 0.22, 0.1]),
        ],
    }
}

/// Template: fine sand or dry soil with a few stones and bits of straw.
pub fn sand(seed: u64) -> GroundParams {
    let f = |kind, per_m2, size, age, clump, clump_m, fresh, dry| Fall { kind, per_m2, size, age, clump, clump_m, fresh, dry };
    GroundParams {
        seed,
        size_m: 2.0,
        soil: [0.40, 0.33, 0.24],
        soil_damp: [0.30, 0.25, 0.18],
        bed_relief: 0.01,
        soil_rough: 0.95,
        falls: vec![
            f(Kind::Crumb, 40000.0, (0.0008, 0.002), (0.9, 1.0), 0.0, 0.2, [0.42, 0.35, 0.26], [0.42, 0.35, 0.26]),
            f(Kind::Pebble, 300.0, (0.003, 0.012), (0.0, 0.0), 0.3, 0.3, [0.35, 0.30, 0.24], [0.35, 0.30, 0.24]),
            f(Kind::Straw, 60.0, (0.02, 0.05), (0.5, 0.9), 0.0, 0.2, [0.40, 0.33, 0.22], [0.35, 0.29, 0.20]),
        ],
    }
}

/// Template: thick autumn leaf litter, several species.
pub fn leaves(seed: u64) -> GroundParams {
    let f = |kind, per_m2, size, age, clump, clump_m, fresh, dry| Fall { kind, per_m2, size, age, clump, clump_m, fresh, dry };
    GroundParams {
        seed,
        size_m: 2.0,
        soil: [0.10, 0.07, 0.045],
        soil_damp: [0.06, 0.045, 0.03],
        bed_relief: 0.01,
        soil_rough: 0.9,
        falls: vec![
            f(Kind::Crumb, 4000.0, (0.002, 0.005), (0.8, 1.0), 0.0, 0.2, [0.10, 0.07, 0.045], [0.10, 0.07, 0.045]),
            f(Kind::Leaf(LeafShape::Lobed), 900.0, (0.05, 0.10), (0.4, 1.0), 0.2, 0.5, [0.40, 0.22, 0.08], [0.25, 0.15, 0.07]),
            f(Kind::Leaf(LeafShape::Ellipse), 1600.0, (0.03, 0.07), (0.3, 0.9), 0.2, 0.4, [0.45, 0.26, 0.09], [0.28, 0.17, 0.08]),
            f(Kind::Leaf(LeafShape::Palmate), 500.0, (0.05, 0.11), (0.2, 0.7), 0.3, 0.5, [0.50, 0.24, 0.07], [0.30, 0.16, 0.07]),
            f(Kind::Twig, 40.0, (0.04, 0.14), (0.2, 0.6), 0.0, 0.2, [0.16, 0.12, 0.08], [0.12, 0.09, 0.06]),
        ],
    }
}
