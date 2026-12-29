//! Built stone: walls and pavements laid by hand, then weathered.
//!
//! A mason lays stones in a pattern (ashlar courses, square setts, rounded cobbles), beds
//! them in mortar or sand, and time does the rest: arrises chip, faces wear to a dome under
//! feet and rain, mortar recedes from the joints, lime plaster is spread over a wall and later
//! falls away in patches, and rain leaves puddles in the low joints of a pavement. Each step
//! is simulated in that order, so the plaster breaks where the stones under it stand proud and
//! water lies where the stones have sunk.
//!
//! Texture x = along the courses (wraps), y = across them (wraps).
use crate::field::{par_rows, Field};
use crate::material::Material;
use crate::noise::{fbm, lerp, lerp3, smooth, worley};
use crate::rng::hashf;

/// How the stones are laid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bond {
    /// Rectangular blocks in courses, joints staggered (ashlar, brick, sandstone blocks).
    Ashlar,
    /// Square setts in rows, offset every other row.
    Setts,
    /// Rounded stones packed at random (cobbles, rubble walls).
    Cobble,
}

/// Parameters of a masonry surface.
#[derive(Debug, Clone)]
pub struct MasonryParams {
    /// Seed.
    pub seed: u64,
    /// Tile size in metres.
    pub size_m: f32,
    /// How the stones are laid.
    pub bond: Bond,
    /// Courses (rows of stones) across the tile.
    pub courses: f32,
    /// Stone length relative to course height (ashlar, setts).
    pub aspect: f32,
    /// Random spread of stone lengths (0..1).
    pub irregular: f32,
    /// Mortar joint half-width (texels at 1k).
    pub joint_w: f32,
    /// How far the mortar has receded below the stone faces (metres).
    pub joint_d: f32,
    /// Rounding of each stone's edge (texels at 1k).
    pub round_r: f32,
    /// Rounding of each stone's corners in plan (texels at 1k): worn setts lose their corners.
    pub corner: f32,
    /// How far stone outlines wander from the laid shape (texels at 1k).
    pub wobble: f32,
    /// Dome of each stone face from wear (metres).
    pub dome: f32,
    /// Tilt of each stone out of the wall plane (metres across a stone).
    pub tilt: f32,
    /// Surface roughness of the stone (metres, self-affine).
    pub rough_amp: f32,
    /// Chipping of the arrises (0..1).
    pub chip: f32,
    /// Share of the surface still covered by lime plaster (0..1).
    pub plaster: f32,
    /// Plaster thickness (metres).
    pub plaster_d: f32,
    /// Water level in the low joints (0 = dry .. 1 = flooded).
    pub wet: f32,
    /// Stone colours (linear): dark, mid, light.
    pub stone: [[f32; 3]; 3],
    /// Mortar or bedding sand colour.
    pub mortar: [f32; 3],
    /// Plaster colour.
    pub plaster_col: [f32; 3],
    /// Stone kinds by colour, with their shares: each stone draws one (setts laid from mixed
    /// quarries are pink, buff, blue-grey...). Empty: stones vary along `stone` instead.
    pub swatches: Vec<([f32; 3], f32)>,
}

/// Template: limestone ashlar.
pub fn ashlar(seed: u64) -> MasonryParams {
    MasonryParams {
        seed,
        size_m: 2.0,
        bond: Bond::Ashlar,
        courses: 7.0,
        aspect: 2.2,
        irregular: 0.35,
        joint_w: 3.0,
        joint_d: 0.008,
        round_r: 10.0,
        dome: 0.006,
        tilt: 0.004,
        rough_amp: 0.004,
        chip: 0.4,
        plaster: 0.0,
        plaster_d: 0.006,
        wet: 0.0,
        stone: [[0.22, 0.20, 0.16], [0.36, 0.33, 0.27], [0.50, 0.47, 0.40]],
        mortar: [0.30, 0.28, 0.24],
        plaster_col: [0.55, 0.53, 0.48],
        swatches: Vec::new(),
        corner: 0.0,
        wobble: 3.0,
    }
}

/// Template: square granite setts.
pub fn setts(seed: u64) -> MasonryParams {
    MasonryParams { bond: Bond::Setts, courses: 12.0, aspect: 1.1, irregular: 0.15, joint_w: 4.0, joint_d: 0.012, round_r: 14.0, dome: 0.008, tilt: 0.003, ..ashlar(seed) }
}

/// Template: rounded cobbles.
pub fn cobble(seed: u64) -> MasonryParams {
    MasonryParams { bond: Bond::Cobble, courses: 14.0, aspect: 1.0, irregular: 0.8, joint_w: 5.0, joint_d: 0.02, round_r: 30.0, dome: 0.02, tilt: 0.004, ..ashlar(seed) }
}

/// Template: rubble wall half covered by lime plaster.
pub fn plastered(seed: u64) -> MasonryParams {
    MasonryParams { bond: Bond::Cobble, courses: 9.0, irregular: 0.9, plaster: 0.55, joint_w: 4.0, ..ashlar(seed) }
}

/// Template: asphalt, small stones of aggregate in dark binder, with rain in the hollows.
pub fn asphalt(seed: u64) -> MasonryParams {
    MasonryParams {
        bond: Bond::Cobble,
        courses: 200.0,
        irregular: 1.0,
        joint_w: 1.0,
        joint_d: 0.0008,
        round_r: 3.0,
        dome: 0.0004,
        tilt: 0.0002,
        rough_amp: 0.0003,
        chip: 0.0,
        wet: 0.3,
        stone: [[0.05, 0.05, 0.05], [0.10, 0.10, 0.095], [0.20, 0.19, 0.18]],
        mortar: [0.025, 0.025, 0.025],
        ..ashlar(seed)
    }
}

/// Where a texel sits in the bond: stone id, distance to the stone's edge (texels), and the
/// position inside the stone (-1..1 on both axes).
fn locate(p: &MasonryParams, x: f32, y: f32, nf: f32, seed: u32) -> (u32, f32, f32, f32) {
    match p.bond {
        Bond::Ashlar | Bond::Setts => {
            let rows = p.courses.round().max(1.0);
            let ch = nf / rows;
            let row = (y / ch).floor();
            // Wrap the course so samples past the tile edge use the same layout as inside.
            let ri = (row as i32).rem_euclid(rows as i32);
            let fy = y - row * ch;
            // Stones per course: whole number so the course wraps.
            let per = (nf / (ch * p.aspect)).round().max(1.0);
            let len = nf / per;
            let shift = if p.bond == Bond::Setts { 0.5 * len * (ri & 1) as f32 } else { len * hashf(ri, 0, seed) };
            let xs = (x - shift).rem_euclid(nf);
            let k = (xs / len).floor() as i32;
            // Joint positions jitter, keeping their order.
            let jit = |k: i32| p.irregular * 0.45 * len * (hashf(ri, k.rem_euclid(per as i32), seed ^ 0x77) - 0.5);
            let (mut a, mut b) = (k as f32 * len + jit(k), (k + 1) as f32 * len + jit(k + 1));
            let mut kk = k;
            if xs < a {
                kk -= 1;
                b = a;
                a = kk as f32 * len + jit(kk);
            } else if xs > b {
                kk += 1;
                a = b;
                b = (kk + 1) as f32 * len + jit(kk + 1);
            }
            let (dxm, dym) = ((xs - a).min(b - xs), fy.min(ch - fy));
            // Rounded corners: distance to a rounded rectangle.
            let rc = p.corner * nf / 1024.0;
            let q = ((rc - dxm).max(0.0), (rc - dym).max(0.0));
            let d = dxm.min(dym).min(rc - (q.0 * q.0 + q.1 * q.1).sqrt());
            let id = crate::rng::hash2(ri.rem_euclid(rows as i32), kk.rem_euclid(per as i32), seed);
            (id, d, 2.0 * (xs - a) / (b - a).max(1.0) - 1.0, 2.0 * fy / ch - 1.0)
        }
        Bond::Cobble => {
            let cells = p.courses.round().max(1.0) as i32;
            let cs = nf / cells as f32;
            let c = worley(x / cs, y / cs, cells, cells, 1.0, 1.0, 0.6 + 0.4 * p.irregular, seed);
            let d = 0.5 * (c.f2 - c.f1) * cs;
            (c.id, d, (c.dx * 1.6).clamp(-1.0, 1.0), (c.dy * 1.6).clamp(-1.0, 1.0))
        }
    }
}

/// Grow a masonry surface.
pub fn grow(p: &MasonryParams, n: usize) -> Material {
    grow_stack(p, n).material
}

/// Everything masonry knows about its stones, texel by texel: the material plus the stone
/// each texel belongs to and how far it lies inside that stone. Exact, aligned and tiling,
/// because the stones were laid, not segmented from pixels.
#[derive(Debug, Clone)]
pub struct Stack {
    /// Albedo, height, roughness.
    pub material: Material,
    /// Stone id per texel: 0 = joint (mortar, sand), 1.. = stones, dense and stable.
    pub id: Vec<u32>,
    /// Signed distance to the stone's edge in metres: positive inside a stone, negative in the
    /// joint.
    pub sdf: Vec<f32>,
}

/// Grow a masonry surface with its stone ids and edge distances.
pub fn grow_stack(p: &MasonryParams, n: usize) -> Stack {
    let nf = n as f32;
    let scale = nf / 1024.0;
    let seed = p.seed as u32;
    let texel = p.size_m / nf;
    let mut h = vec![0.0f32; n * n];
    let mut stone_w = vec![0.0f32; n * n]; // 1 on stone, 0 in the joint
    let mut sid = vec![0u32; n * n];
    let mut sdf = vec![0.0f32; n * n];
    // Stones and joints.
    {
        let mut packed: Vec<(f32, f32, u32, f32)> = vec![(0.0, 0.0, 0, 0.0); n * n];
        par_rows(&mut packed, n, |y, row| {
            for (x, o) in row.iter_mut().enumerate() {
                let (u, v) = (x as f32 / nf, y as f32 / nf);
                // Edges wander a little; chipped arrises bite into the stone.
                let wob = p.wobble * scale * fbm(u, v, 24, 3, 0.6, seed ^ 0xE1);
                let wob2 = p.wobble * scale * fbm(u, v, 24, 3, 0.6, seed ^ 0xE2);
                let (id, d0, sx, sy) = locate(p, x as f32 + wob, y as f32 - wob2, nf, seed);
                let chips = p.chip * 6.0 * scale * smooth(0.2, 0.7, fbm(u, v, 64, 3, 0.5, seed ^ 0xC4));
                let d = d0 - p.joint_w * scale - chips;
                let on = smooth(-0.8, 0.8, d);
                let rr = (p.round_r * scale).max(1.0);
                let edge = smooth(0.0, rr, d.max(0.0));
                let r2 = sx * sx + sy * sy;
                let ti = hashf(id as i32, 3, seed) - 0.5;
                let tj = hashf(id as i32, 4, seed) - 0.5;
                let face = p.dome * (1.0 - 0.5 * r2).max(0.0) + p.tilt * (ti * sx + tj * sy) + 0.4 * p.dome * (hashf(id as i32, 5, seed) - 0.5);
                let surf = p.rough_amp * fbm(u, v, 32, 6, 0.8, seed ^ (id & 0xFFFF));
                let hs = face + surf - p.joint_d * (1.0 - edge.sqrt());
                let hj = -p.joint_d + 0.25 * p.rough_amp * fbm(u, v, 128, 3, 0.5, seed ^ 0x3A);
                *o = (lerp(hj, hs, on), on, id, d * texel);
            }
        });
        for (i, (a, b, c, e)) in packed.into_iter().enumerate() {
            h[i] = a;
            stone_w[i] = b;
            sid[i] = c;
            sdf[i] = e;
        }
    }
    // Plaster: spread over everything, fallen away where the coverage mask is low; it breaks
    // first over stones that stand proud.
    let mut plaster = vec![0.0f32; n * n];
    if p.plaster > 0.0 {
        let hmax = h.iter().cloned().fold(f32::MIN, f32::max);
        par_rows(&mut plaster, n, |y, row| {
            for (x, o) in row.iter_mut().enumerate() {
                let (u, v) = (x as f32 / nf, y as f32 / nf);
                let i = y * n + x;
                let proud = (h[i] / hmax.max(1e-6)).clamp(0.0, 1.0);
                let m = fbm(u, v, 4, 6, 0.65, seed ^ 0x9A) + p.plaster - 0.5 - 0.25 * proud;
                *o = smooth(-0.01, 0.02, m);
            }
        });
        let top = h.iter().cloned().fold(f32::MIN, f32::max);
        for i in 0..n * n {
            let (u, v) = ((i % n) as f32 / nf, (i / n) as f32 / nf);
            let ph = top + p.plaster_d * (0.7 + 0.3 * fbm(u, v, 16, 4, 0.6, seed ^ 0x9B));
            h[i] = lerp(h[i], ph, plaster[i]);
        }
    }
    let height = Field { n, d: h }.blur((0.6 * scale) as usize + 1, 1);
    let cav = height.cavity((5.0 * scale) as usize + 1);
    // Water lies in the lowest joints.
    let mut sorted = height.d.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let level = sorted[((p.wet.clamp(0.0, 1.0) * 0.35) * (n * n - 1) as f32) as usize];
    let mut albedo = vec![[0.0f32; 3]; n * n];
    let mut rough = Field::new(n, 0.0);
    let mut out_h = height.d.clone();
    for i in 0..n * n {
        let (u, v) = ((i % n) as f32 / nf, (i / n) as f32 / nf);
        let id = sid[i] as i32;
        let t = hashf(id, 9, seed);
        let mut c = if p.swatches.is_empty() {
            if t < 0.5 { lerp3(p.stone[0], p.stone[1], t * 2.0) } else { lerp3(p.stone[1], p.stone[2], t * 2.0 - 1.0) }
        } else {
            // Draw a stone kind by its share, then a little brightness of its own.
            let total: f32 = p.swatches.iter().map(|s| s.1).sum();
            let mut acc = 0.0;
            let mut pick = p.swatches[p.swatches.len() - 1].0;
            for (col, w) in &p.swatches {
                acc += w / total.max(1e-6);
                if t <= acc {
                    pick = *col;
                    break;
                }
            }
            pick.map(|x| x * (0.9 + 0.2 * hashf(id, 10, seed)))
        };
        let mot = fbm(u, v, 20, 5, 0.6, seed ^ 0x5C ^ (id as u32 & 0xFF));
        c = c.map(|x| x * (1.0 + 0.25 * mot));
        c = lerp3(p.mortar, c, stone_w[i]);
        let cv = (cav.d[i] / (0.3 * p.joint_d.max(1e-4))).clamp(-1.0, 1.0);
        c = c.map(|x| x * (1.0 + 0.2 * cv));
        let pl = plaster[i];
        let pc = p.plaster_col.map(|x| x * (1.0 + 0.12 * fbm(u, v, 12, 5, 0.6, seed ^ 0x9C)));
        c = lerp3(c, pc, pl);
        let mut r = lerp(0.9, 0.72 + 0.1 * mot, stone_w[i]);
        r = lerp(r, 0.93, pl);
        // Damp near the water line, mirror-smooth under it.
        let depth = level - height.d[i];
        if p.wet > 0.0 {
            let damp = smooth(-0.004, 0.0, depth);
            c = c.map(|x| x * (1.0 - 0.45 * damp));
            r = lerp(r, 0.05, smooth(0.0, 0.0015, depth));
            // The water surface is flat.
            out_h[i] = height.d[i].max(level);
        }
        albedo[i] = c;
        rough.d[i] = r.clamp(0.0, 1.0);
    }
    // Dense ids: 0 for joint texels, stones numbered in order of first appearance.
    let mut map = std::collections::HashMap::new();
    let id: Vec<u32> = (0..n * n)
        .map(|i| {
            if sdf[i] <= 0.0 {
                return 0;
            }
            let k = map.len() as u32 + 1;
            *map.entry(sid[i]).or_insert(k)
        })
        .collect();
    Stack { material: Material { n, size_m: p.size_m, albedo, height: Field { n, d: out_h }, rough }, id, sdf }
}
