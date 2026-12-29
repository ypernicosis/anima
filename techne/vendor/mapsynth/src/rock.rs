//! Rock faces grown from joint fracture and weathering.
//!
//! Tectonic stress cracks rock along a few families of parallel joints. The first family runs
//! long and straight; later families start between them and stop where they meet an older
//! joint (T-junctions), which is why rock faces break into blocks. Each block's face is a
//! fracture surface: a few tilted facets with self-affine roughness (Hurst exponent ~0.8, as
//! measured on real fractures). Weathering then rounds the block edges, widens the joints,
//! fills them with grit and spalled chips, and stains the rock darker where water runs.
use crate::field::{par_rows, Field};
use crate::material::Material;
use crate::noise::{fbm, lerp3, smooth, worley};
use crate::rng::Rng;

/// One family of parallel joints.
#[derive(Debug, Clone)]
pub struct JointSet {
    /// Mean direction (radians, 0 = along x).
    pub angle: f32,
    /// Spread of directions (radians).
    pub spread: f32,
    /// Joints in the tile.
    pub count: usize,
    /// Mean length in texels (0 = until they meet another joint).
    pub length: f32,
    /// Opening (half width, texels).
    pub aperture: f32,
}

/// Parameters of a rock face.
#[derive(Debug, Clone)]
pub struct RockParams {
    /// Seed.
    pub seed: u64,
    /// Tile size in metres.
    pub size_m: f32,
    /// Joint families, oldest first.
    pub sets: Vec<JointSet>,
    /// Step between neighbouring blocks (metres).
    pub block_step: f32,
    /// Facet tilt (metres per texel).
    pub facet_tilt: f32,
    /// Facets per block side.
    pub facets: i32,
    /// Fracture roughness amplitude (metres).
    pub rough_amp: f32,
    /// Edge rounding radius (texels).
    pub round_r: f32,
    /// Edge rounding depth (metres).
    pub round_d: f32,
    /// Joint depth (metres).
    pub joint_d: f32,
    /// Width of the dark damp band along joints (texels at 1k).
    pub stain_w: f32,
    /// Chips per m^2 near joints.
    pub chips: f32,
    /// Rock colours (linear): dark, mid, crust.
    pub rock: [[f32; 3]; 3],
    /// Chip colours: grey, tan.
    pub chip: [[f32; 3]; 2],
}

/// Preset like a weathered brown sandstone/siltstone face.
pub fn rock_face(seed: u64) -> RockParams {
    RockParams {
        seed,
        size_m: 2.0,
        sets: vec![
            JointSet { angle: -0.72, spread: 0.06, count: 4, length: 0.0, aperture: 0.9 },
            JointSet { angle: 0.75, spread: 0.2, count: 10, length: 0.0, aperture: 0.5 },
            JointSet { angle: -0.2, spread: 0.6, count: 14, length: 160.0, aperture: 0.45 },
        ],
        block_step: 0.04,
        facet_tilt: 0.000_06,
        facets: 9,
        rough_amp: 0.022,
        round_r: 6.0,
        round_d: 0.004,
        joint_d: 0.003,
        stain_w: 5.0,
        chips: 1800.0,
        rock: [[0.050, 0.037, 0.025], [0.090, 0.064, 0.041], [0.150, 0.100, 0.061]],
        chip: [[0.16, 0.12, 0.085], [0.26, 0.21, 0.15]],
    }
}

/// Grow a rock face.
pub fn grow(p: &RockParams, n: usize) -> Material {
    let nf = n as f32;
    let ni = n as i32;
    let scale = nf / 1024.0;
    let texel = p.size_m / nf;
    let seed32 = p.seed as u32;
    let mut rng = Rng::new(p.seed);
    // Joint raster: 0 = rock, else aperture of the joint passing here.
    let mut joint = vec![0.0f32; n * n];
    let idx = |x: i32, y: i32| (y.rem_euclid(ni) * ni + x.rem_euclid(ni)) as usize;
    for set in &p.sets {
        for _ in 0..set.count {
            // Start on rock, run both ways until another joint stops it.
            let (mut sx, mut sy);
            let mut guard = 0;
            loop {
                sx = rng.f() * nf;
                sy = rng.f() * nf;
                guard += 1;
                if joint[idx(sx as i32, sy as i32)] == 0.0 || guard > 50 {
                    break;
                }
            }
            let a0 = set.angle + set.spread * rng.normal();
            let max_len = if set.length > 0.0 { set.length * scale * rng.range(0.5, 1.6) } else { 1.6 * nf };
            let mut path: Vec<(f32, f32)> = Vec::new();
            for dir in [1.0f32, -1.0] {
                let (mut x, mut y, mut a) = (sx, sy, a0);
                let mut l = 0.0;
                let mut seg: Vec<(f32, f32)> = Vec::new();
                while l < max_len * 0.5 {
                    a += 0.06 * rng.normal();
                    a = a0 + (a - a0).clamp(-0.35, 0.35);
                    x += dir * a.cos();
                    y += dir * a.sin();
                    l += 1.0;
                    // Stop on meeting an older joint (look a little ahead).
                    let hit = joint[idx((x + dir * a.cos() * 2.0) as i32, (y + dir * a.sin() * 2.0) as i32)] > 0.0;
                    seg.push((x, y));
                    if hit && l > 3.0 {
                        break;
                    }
                }
                if dir > 0.0 {
                    path.extend(seg.iter().rev());
                    path.push((sx, sy));
                } else {
                    path.extend(seg);
                }
            }
            let ap = set.aperture * scale;
            for (k, &(x, y)) in path.iter().enumerate() {
                // Joints pinch out a little toward free ends.
                let t = (k as f32 / path.len().max(1) as f32 - 0.5).abs() * 2.0;
                let w = ap * (1.0 - 0.5 * smooth(0.7, 1.0, t)) * (0.75 + 0.5 * (0.5 + 0.5 * fbm(x / nf, y / nf, 24, 2, 0.5, seed32 ^ 0xA9)));
                let r = w.ceil() as i32;
                for dy in -r..=r {
                    for dx in -r..=r {
                        if ((dx * dx + dy * dy) as f32).sqrt() <= w {
                            let i = idx(x as i32 + dx, y as i32 + dy);
                            joint[i] = joint[i].max(w.max(0.6));
                        }
                    }
                }
            }
        }
    }
    // Distance to the nearest joint (chamfer transform with wrap, two sweeps each way).
    let mut dist = vec![1e6f32; n * n];
    for i in 0..n * n {
        if joint[i] > 0.0 {
            dist[i] = 0.0;
        }
    }
    let d1 = 1.0;
    let d2 = std::f32::consts::SQRT_2;
    for _ in 0..2 {
        for y in 0..ni {
            for x in 0..ni {
                let i = idx(x, y);
                let v = dist[i].min(dist[idx(x - 1, y)] + d1).min(dist[idx(x, y - 1)] + d1).min(dist[idx(x - 1, y - 1)] + d2).min(dist[idx(x + 1, y - 1)] + d2);
                dist[i] = v;
            }
        }
        for y in (0..ni).rev() {
            for x in (0..ni).rev() {
                let i = idx(x, y);
                let v = dist[i].min(dist[idx(x + 1, y)] + d1).min(dist[idx(x, y + 1)] + d1).min(dist[idx(x + 1, y + 1)] + d2).min(dist[idx(x - 1, y + 1)] + d2);
                dist[i] = v;
            }
        }
    }
    // Blocks: connected rock between joints.
    let mut block = vec![u32::MAX; n * n];
    let mut nb = 0u32;
    let mut stack = Vec::new();
    for start in 0..n * n {
        if joint[start] > 0.0 || block[start] != u32::MAX {
            continue;
        }
        block[start] = nb;
        stack.push(start);
        while let Some(i) = stack.pop() {
            let (x, y) = ((i % n) as i32, (i / n) as i32);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let j = idx(x + dx, y + dy);
                if joint[j] == 0.0 && block[j] == u32::MAX {
                    block[j] = nb;
                    stack.push(j);
                }
            }
        }
        nb += 1;
    }
    // Joint pixels take the nearest block (for colour); cheap: copy from a neighbour.
    for _ in 0..8 {
        for i in 0..n * n {
            if block[i] == u32::MAX {
                let (x, y) = ((i % n) as i32, (i / n) as i32);
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let b = block[idx(x + dx, y + dy)];
                    if b != u32::MAX {
                        block[i] = b;
                        break;
                    }
                }
            }
        }
    }
    let bh = |b: u32, k: u32| crate::rng::hashf(b as i32, k as i32, seed32 ^ 0xB10C);
    // Fracture surfaces.
    let mut h = vec![0.0f32; n * n];
    let mut crust = vec![0.0f32; n * n];
    {
        let (dist, block) = (&dist, &block);
        let mut packed = vec![(0.0f32, 0.0f32); n * n];
        par_rows(&mut packed, n, |y, row| {
            for (x, o) in row.iter_mut().enumerate() {
                let i = y * n + x;
                let b = block[i];
                let (u, v) = (x as f32 / nf, y as f32 / nf);
                let off = p.block_step * (bh(b, 1) - 0.5) * 2.0;
                // Facets: planar pieces inside the block, each with its own tilt.
                let c = worley(u * p.facets as f32 + 0.3 * fbm(u, v, 8, 2, 0.5, seed32 ^ 0xFA), v * p.facets as f32, p.facets, p.facets, 1.0, 1.0, 0.9, seed32 ^ 0xFA7);
                let fx = ((c.id >> 4) & 0xFF) as f32 / 255.0 - 0.5;
                let fy = ((c.id >> 12) & 0xFF) as f32 / 255.0 - 0.5;
                let facet = p.facet_tilt * (fx * c.dx + fy * c.dy) * nf / p.facets as f32 * 2.0 * smooth(0.0, 0.35, c.f2 - c.f1);
                let ridge = smooth(0.0, 0.15, c.f2 - c.f1);
                let fr = p.rough_amp * (0.45 * fbm(u, v, 6, 8, 0.8, seed32 ^ 0xF0) + 0.4 * fbm(u, v, 20, 5, 0.65, seed32 ^ 0xF1) + 0.05 * fbm(u, v, 96, 3, 0.5, seed32 ^ 0xF2));
                // Spheroidal weathering: the face wears into rounded knobs.
                let kn = worley(u * 22.0 + 0.4 * fbm(u, v, 8, 2, 0.5, seed32 ^ 0x4B), v * 22.0, 22, 22, 1.0, 1.0, 1.0, seed32 ^ 0x4B1);
                let knobs = 0.009 * (1.0 - kn.f1.min(1.0)).powi(2) * (0.5 + ((kn.id >> 9) & 0xFF) as f32 / 255.0);
                // Per-block tilt, written with periodic ramps so the tile still wraps.
                let tau = std::f32::consts::TAU;
                let tilt = 0.04 / tau * ((bh(b, 6) - 0.5) * (tau * u).sin() + (bh(b, 7) - 0.5) * (tau * v).sin());
                let d = dist[i];
                let rnd = p.round_d * (1.0 - smooth(0.0, p.round_r * scale, d)).powi(2);
                // A V-shaped joint that opens to the surface, not a slot: slots read as ink lines.
                let jd = p.joint_d * (0.6 + 0.4 * bh(b, 3)) * (1.0 - smooth(0.0, 1.0 + 2.5 * scale, d));
                let hh = off + tilt + facet + fr + knobs - rnd - jd;
                let _ = ridge;
                // Exposed tops grow a weathering crust; fresh facets stay darker.
                let cr = (0.5 + 0.5 * fbm(u, v, 12, 4, 0.6, seed32 ^ 0xC2)) * smooth(2.0, 30.0 * scale, d);
                *o = (hh, cr);
            }
        });
        for (i, v) in packed.into_iter().enumerate() {
            h[i] = v.0;
            crust[i] = v.1;
        }
    }
    // Colour before chips.
    let hf = Field { n, d: h.clone() };
    let cav = hf.cavity((10.0 * scale) as usize + 1);
    let mut col = vec![[0.0f32; 3]; n * n];
    let mut rough = vec![0.0f32; n * n];
    for i in 0..n * n {
        let b = block[i];
        let (x, y) = ((i % n) as f32 / nf, (i / n) as f32 / nf);
        let m = 0.5 + 0.5 * fbm(x, y, 5, 5, 0.6, seed32 ^ 0xC0);
        let stain = smooth(0.1, 0.45, fbm(x, y, 9, 5, 0.7, seed32 ^ 0x57A));
        let mut c = lerp3(p.rock[1], p.rock[0], (stain + 0.3 * (bh(b, 5) - 0.5)).clamp(0.0, 1.0));
        let orange = smooth(0.2, 0.6, fbm(x, y, 7, 4, 0.6, seed32 ^ 0x0A6));
        c = lerp3(c, [c[0] * 1.35, c[1] * 1.05, c[2] * 0.8], orange);
        c = lerp3(c, p.rock[2], 0.6 * crust[i] * smooth(0.4, 0.9, m));
        // Water runs along joints and darkens them.
        let wet = 1.0 - smooth(0.0, p.stain_w * scale, dist[i]);
        c = c.map(|v| v * (1.0 - 0.12 * wet));
        let cv = (cav.d[i] / (0.4 * p.round_d)).clamp(-1.0, 1.0);
        let k = 1.0 + 0.25 * cv;
        col[i] = c.map(|v| v * k);
        rough[i] = 0.78 - 0.18 * wet + 0.08 * crust[i];
    }
    // Spalled chips and grit collect in the joints and hollows.
    let count = (p.chips * p.size_m * p.size_m) as usize;
    let mut placed = 0;
    let mut tries = 0;
    while placed < count && tries < count * 30 {
        tries += 1;
        let (cx, cy) = (rng.f() * nf, rng.f() * nf);
        let i = idx(cx as i32, cy as i32);
        let near = (-dist[i] / (6.0 * scale)).exp();
        let hollow = smooth(0.0, -0.5 * p.round_d, cav.d[i]);
        let pocket = smooth(0.1, 0.5, fbm(cx / nf, cy / nf, 10, 3, 0.5, seed32 ^ 0xCB));
        if rng.f() > (0.85 * near + 0.15 * hollow) * pocket {
            continue;
        }
        placed += 1;
        let big = rng.chance(0.08);
        let r = (if big { rng.range(5.0, 14.0) } else { rng.range(1.0, 4.5) }) * scale;
        let e = rng.range(0.5, 1.0);
        let a = rng.f() * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        let cc = lerp3(p.chip[0], p.chip[1], rng.f()).map(|v| v * (0.8 + 0.4 * rng.f()));
        let base = h[i];
        let ri = r.ceil() as i32 + 1;
        // Angular chips: a polygon-ish outline from a few cosine lobes.
        let lob = rng.range(0.0, std::f32::consts::TAU);
        for dy in -ri..=ri {
            for dx in -ri..=ri {
                let lx = (dx as f32 * ca - dy as f32 * sa) / r;
                let ly = (dx as f32 * sa + dy as f32 * ca) / (r * e);
                let ang = ly.atan2(lx);
                let rr = (lx * lx + ly * ly).sqrt() * (1.0 + 0.18 * (3.0 * ang + lob).cos());
                if rr >= 1.0 {
                    continue;
                }
                let z = base + r * texel * 0.35 * (1.0 - rr * rr).sqrt() + 0.0015 * (1.0 - rr);
                let k = idx(cx as i32 + dx, cy as i32 + dy);
                if z > h[k] {
                    h[k] = z;
                    let facet = 0.85 + 0.3 * ((lx * 1.3 + ly * 0.7).signum() * 0.5 + 0.5);
                    col[k] = cc.map(|v| v * facet);
                    rough[k] = 0.85;
                }
            }
        }
    }
    let height = Field { n, d: h };
    let tmp = Material { n, size_m: p.size_m, albedo: Vec::new(), height: height.clone(), rough: Field::new(1, 0.0) };
    let ao = tmp.ao();
    let albedo = col.iter().zip(&ao.d).map(|(c, a)| c.map(|v| v * (0.55 + 0.45 * a))).collect();
    Material { n, size_m: p.size_m, albedo, height, rough: Field { n, d: rough } }
}
