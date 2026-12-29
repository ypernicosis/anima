//! Bark grown from girth growth.
//!
//! A trunk widens every year, but its dead outer bark cannot stretch. The hoop strain in a
//! plate grows with the plate's width, so the widest plates split first, at their weakest
//! point, and the split runs along the trunk (the stress is around it) until it reaches bark
//! that an earlier split already relieved, where it ends or joins that split. Old splits keep
//! opening as the tree grows, so they end up as the wide deep furrows; young splits are the
//! narrow ones between them. That is why the furrows interlace in long diamonds.
//!
//! On top, the outer bark peels in fibrous flakes along the grain (willow, oak) that overlap
//! like shingles, and fine fibres run along the trunk.
//!
//! Texture x = around the trunk (wraps), y = along the trunk (wraps).
use crate::field::{par_rows, Field};
use crate::material::Material;
use crate::noise::{fbm, fbm_aniso, lerp3, smooth};
use crate::rng::Rng;

/// Everything that shapes a bark. Distances in texels at the output size unless noted.
#[derive(Debug, Clone)]
pub struct BarkParams {
    /// Seed.
    pub seed: u64,
    /// Tile size in metres.
    pub size_m: f32,
    /// Growth years simulated.
    pub years: u32,
    /// Trunk radius at the first simulated year relative to today.
    pub r0: f32,
    /// Plate width (texels, at today's size) above which bark splits.
    pub crit_width: f32,
    /// How strongly a running split follows the middle of its plate (0..1 per row).
    pub follow: f32,
    /// Random sideways wander of a running split (texels per row).
    pub wander: f32,
    /// Mean split length in texels.
    pub mean_len: f32,
    /// How far the wood grain (and so every split) leans and waves off the trunk axis.
    pub lean: f32,
    /// Share of a free split's length over which it tapers shut (lens-shaped fissures ~0.4).
    pub tip: f32,
    /// Half-width of the oldest furrows in texels.
    pub open_max: f32,
    /// Depth of the oldest furrows in metres.
    pub depth_max: f32,
    /// Plate crown height per texel of plate width (metres).
    pub crown: f32,
    /// Flakes per 1000 texels of plate.
    pub flake_density: f32,
    /// Flake length (texels).
    pub flake_len: f32,
    /// Flake width (texels).
    pub flake_wid: f32,
    /// Lift of a flake's free end (metres).
    pub flake_lift: f32,
    /// Scale width (texels).
    pub scale_wid: f32,
    /// Scale length (texels).
    pub scale_len: f32,
    /// Scale lift (metres).
    pub scale_lift: f32,
    /// Shingle shards per 1000 texels of plate: lens-shaped pieces of outer bark that lie
    /// along the grain, pointed at both ends, attached at the top and lifted at the free
    /// lower end, overlapping like roof tiles (willow, poplar, old oak). 0 = none.
    pub shards: f32,
    /// Shard length (texels).
    pub shard_len: f32,
    /// Shard width (texels).
    pub shard_wid: f32,
    /// Lift of a shard's free end (metres).
    pub shard_lift: f32,
    /// Old branch scars per square metre. Fibres flow around each like water around a rock,
    /// so splits bend around it; a raised callus ring surrounds a cut stub or a dark hole.
    pub knots: f32,
    /// Callus ring radius (texels at 1k).
    pub knot_r: f32,
    /// Callus ring height (metres).
    pub knot_h: f32,
    /// Exposed wood of a cut stub (linear colour).
    pub col_wood: [f32; 3],
    /// Algae and moss: how far they spread over the damp parts (0 none .. 1 lush).
    pub moss: f32,
    /// Stemflow channels around the tile: rain runs down the trunk in wandering bands.
    pub runoff: f32,
    /// Moss colour (linear).
    pub col_moss: [f32; 3],
    /// Long ridges along the grain between shallow furrows (metres): the low-frequency relief
    /// that groups shards into rows.
    pub ridge: f32,
    /// Broad bulges of the bark surface (metres).
    pub bulge: f32,
    /// Fibre relief (metres).
    pub fibre: f32,
    /// Colours (linear): weathered plate face, furrow floor, fresh inner bark, lifted flake edge.
    pub col_face: [f32; 3],
    /// Furrow floor colour.
    pub col_furrow: [f32; 3],
    /// Fresh inner-bark colour that shows in young splits.
    pub col_inner: [f32; 3],
    /// Weathered flake edge colour.
    pub col_edge: [f32; 3],
}

impl Default for BarkParams {
    fn default() -> Self {
        BarkParams {
            seed: 7,
            size_m: 1.0,
            years: 40,
            r0: 0.12,
            crit_width: 190.0,
            follow: 0.0,
            wander: 0.09,
            mean_len: 520.0,
            lean: 0.45,
            tip: 0.18,
            open_max: 26.0,
            depth_max: 0.006,
            crown: 0.000_08,
            flake_density: 2.0,
            flake_len: 62.0,
            flake_wid: 15.0,
            flake_lift: 0.002,
            scale_wid: 26.0,
            scale_len: 95.0,
            scale_lift: 0.0045,
            shards: 0.0,
            shard_len: 90.0,
            shard_wid: 18.0,
            shard_lift: 0.003,
            ridge: 0.0,
            knots: 0.0,
            knot_r: 30.0,
            knot_h: 0.004,
            col_wood: [0.32, 0.25, 0.16],
            moss: 0.0,
            runoff: 2.0,
            col_moss: [0.06, 0.09, 0.02],
            bulge: 0.003,
            fibre: 0.0006,
            col_face: [0.075, 0.052, 0.036],
            col_furrow: [0.030, 0.019, 0.012],
            col_inner: [0.110, 0.045, 0.024],
            col_edge: [0.095, 0.072, 0.056],
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    x: f32,
    crack: u32,
    taper: f32,
}

#[derive(Debug, Clone, Copy)]
struct Crack {
    /// Radius fraction when it formed.
    s_birth: f32,
}

/// Distance from a to b going right around the circumference.
#[inline]
fn fwd(a: f32, b: f32, n: f32) -> f32 {
    (b - a).rem_euclid(n)
}

/// Nearest crack entries left and right of x in a row (wrap). Returns (left, right) indices.
fn neighbours(row: &[Entry], x: f32, n: f32) -> Option<(usize, usize)> {
    if row.is_empty() {
        return None;
    }
    // Row is sorted by x.
    let i = row.partition_point(|e| e.x <= x);
    let r = if i == row.len() { 0 } else { i };
    let l = if i == 0 { row.len() - 1 } else { i - 1 };
    let _ = n;
    Some((l, r))
}

#[inline]
fn ry_peek(y: i32, n: usize) -> i32 {
    y.rem_euclid(n as i32)
}

/// Grow a bark.
pub fn grow(p: &BarkParams, n: usize) -> Material {
    let nf = n as f32;
    let scale = nf / 1024.0; // params are tuned at 1k
    let mut rng = Rng::new(p.seed);
    let mut rows: Vec<Vec<Entry>> = vec![Vec::new(); n];
    let mut cracks: Vec<Crack> = Vec::new();
    let seed32 = p.seed as u32;
    // Bark toughness varies: weak spots split first.
    let tough = Field::from_fn(n, |x, y| 1.0 + 0.35 * fbm(x as f32 / nf, y as f32 / nf, 6, 4, 0.7, seed32 ^ 0xA1));
    let crit = p.crit_width * scale;
    // Wood fibres wave gently; every split follows the fibres, so neighbours run parallel.
    // Branch scars: placed first, because the wood grew around them.
    let knots: Vec<Knot> = {
        let mut kr = Rng::new(p.seed ^ 0x6B07);
        let want = p.knots * p.size_m * p.size_m;
        let count = (want + kr.f()).floor() as usize;
        (0..count)
            .map(|_| Knot { x: kr.f() * nf, y: kr.f() * nf, r: p.knot_r * scale * kr.range(0.6, 1.5), cut: kr.f() < 0.6, tilt: kr.range(-0.4, 0.4) })
            .collect()
    };
    // Wood fibres wave gently and stream around knots (potential flow past a cylinder of
    // twice the callus radius); every split follows the fibres, so neighbours run parallel.
    let base_grain = Field::from_fn(n, |x, y| p.lean * fbm(x as f32 / nf, y as f32 / nf, 4, 3, 0.5, seed32 ^ 0x6A));
    let grain_slope = Field::from_fn(n, |x, y| {
        let mut g = base_grain.at(x as i32, y as i32);
        for k in &knots {
            let (dx, dy) = (wrap_d(x as f32 + 0.5 - k.x, nf), wrap_d(y as f32 + 0.5 - k.y, nf));
            let r2 = dx * dx + dy * dy;
            let a = 1.5 * k.r;
            if r2 > 36.0 * a * a {
                continue;
            }
            let r2 = r2.max(0.25 * a * a);
            let q = a * a / r2;
            let vy = 1.0 - q + 2.0 * q * dx * dx / r2;
            let vx = -2.0 * q * dx * dy / r2;
            g += (vx / vy.max(0.15)).clamp(-1.2, 1.2);
        }
        g
    });
    let in_knot = |x: f32, y: f32| knots.iter().any(|k| {
        let (dx, dy) = (wrap_d(x - k.x, nf), wrap_d(y - k.y, nf));
        dx * dx + dy * dy < (1.1 * k.r) * (1.1 * k.r)
    });
    let wander = p.wander * scale.sqrt();
    let years = p.years.max(1);
    for year in 0..years {
        let s = p.r0 + (1.0 - p.r0) * (year as f32 + 1.0) / years as f32;
        // Probe rows for plates that are now too wide.
        let probes = n / 3;
        for _ in 0..probes {
            let y = rng.below(n);
            let row = &rows[y];
            let (x0, gap) = if row.is_empty() {
                (rng.f() * nf, nf)
            } else {
                // Widest plate in this row.
                let mut best = (0.0, 0.0);
                for i in 0..row.len() {
                    let a = row[i].x;
                    let b = row[(i + 1) % row.len()].x;
                    let g = if row.len() == 1 { nf } else { fwd(a, b, nf) };
                    if g > best.1 {
                        best = (a + g * rng.range(0.35, 0.65), g);
                    }
                }
                (best.0.rem_euclid(nf), best.1)
            };
            let t = tough.at(x0 as i32, y as i32);
            if gap * s <= crit * t {
                continue;
            }
            // Split runs both ways along the trunk.
            let id = cracks.len() as u32;
            cracks.push(Crack { s_birth: s });
            let len_budget = (p.mean_len * scale * (-(rng.f().max(1e-4)).ln())).max(20.0 * scale);
            let mut path: Vec<(usize, f32)> = vec![(y, x0)];
            let mut joined = [false; 2];
            for (di, dir) in [1i32, -1].into_iter().enumerate() {
                let mut x = x0;
                let mut yy = y as i32;
                let mut steps = 0.0;
                let mut drift = 0.0f32;
                loop {
                    yy += dir;
                    steps += 1.0;
                    if steps > len_budget || steps as usize >= n / 2 {
                        break;
                    }
                    let ry = yy.rem_euclid(n as i32) as usize;
                    if !knots.is_empty() && in_knot(x, ry as f32) {
                        break;
                    }
                    let row = &rows[ry];
                    drift = 0.9 * drift + wander * rng.normal() * 0.2;
                    let gs = grain_slope.at(x as i32, ry_peek(yy, n)) * dir as f32;
                    if let Some((l, r)) = neighbours(row, x, nf) {
                        let (lx, rx) = (row[l].x, row[r].x);
                        let gl = fwd(lx, x, nf);
                        let gr = fwd(x, rx, nf);
                        let g = if row.len() == 1 { nf } else { gl + gr };
                        // Ran into an earlier split: join it.
                        if gl < 2.0 * scale || gr < 2.0 * scale {
                            joined[di] = true;
                            break;
                        }
                        // Bark here is already relieved.
                        if g * s < 0.55 * crit * tough.at(x as i32, ry as i32) {
                            break;
                        }
                        let mid = x - gl + g * 0.5;
                        x += (p.follow * (mid - x) + drift + gs).clamp(-0.5, 0.5);
                    } else {
                        x += drift + gs;
                    }
                    x = x.rem_euclid(nf);
                    path.push((ry, x));
                }
                if di == 0 {
                    path.reverse();
                }
            }
            // Free tips taper; joined ends stay open.
            let m = path.len();
            let tl = (p.tip * m as f32).max(6.0);
            for (k, &(ry, x)) in path.iter().enumerate() {
                let from_start = k as f32;
                let from_end = (m - 1 - k) as f32;
                let a = smooth(0.0, if joined[1] { tl * 0.35 } else { tl }, from_start);
                let b = smooth(0.0, if joined[0] { tl * 0.35 } else { tl }, from_end);
                let taper = (a.min(b)).max(0.05);
                let row = &mut rows[ry];
                let i = row.partition_point(|e| e.x < x);
                row.insert(i, Entry { x, crack: id, taper });
            }
        }
    }

    // Opening and depth of each split grow with the girth added since it formed.
    let open_of = |c: &Crack, taper: f32| {
        let age = ((1.0 - c.s_birth) / (1.0 - p.r0)).clamp(0.0, 1.0);
        (p.open_max * scale * age.powf(0.9) * taper.sqrt()).max(0.7 * scale)
    };
    let depth_of = |c: &Crack, taper: f32| {
        let age = ((1.0 - c.s_birth) / (1.0 - p.r0)).clamp(0.0, 1.0);
        p.depth_max * (0.12 + 0.88 * age.powf(0.8)) * taper
    };
    let texel = p.size_m / nf;

    // Base relief: plates and furrows.
    let mut h = vec![0.0f32; n * n];
    let mut furrow = vec![0.0f32; n * n]; // 0 on plate face, 1 at furrow floor
    let mut young = vec![0.0f32; n * n]; // how fresh the split we are in is
    {
        let rows = &rows;
        let cracks = &cracks;
        let mut packed: Vec<(f32, f32, f32)> = vec![(0.0, 0.0, 0.0); n * n];
        par_rows(&mut packed, n, |y, out| {
            let row = &rows[y];
            for (x, o) in out.iter_mut().enumerate() {
                let xf = x as f32 + 0.5;
                let Some((l, r)) = neighbours(row, xf, nf) else {
                    *o = (0.0, 0.0, 0.0);
                    continue;
                };
                let lx = row[l].x;
                let rx = row[r].x;
                let gl = fwd(lx, xf, nf);
                let gr = fwd(xf, rx, nf);
                let w = if row.len() == 1 { nf } else { gl + gr };
                let u = gl / w.max(1e-3);
                // Crowned plate face.
                let crown = p.crown * w * (std::f32::consts::PI * u).sin().max(0.0).powf(0.6);
                let mut hh = crown;
                let mut fur: f32 = 0.0;
                let mut yng: f32 = 0.0;
                // Two neighbours each side.
                let cand = [l, r, (l + row.len() - 1) % row.len(), (r + 1) % row.len()];
                for &ci in &cand {
                    let e = row[ci];
                    let c = &cracks[e.crack as usize];
                    let d = {
                        let a = fwd(e.x, xf, nf);
                        a.min(nf - a)
                    };
                    let rag = 0.55 + 0.9 * (0.5 + 0.5 * fbm(xf / nf, y as f32 / nf, 64, 3, 0.7, seed32 ^ 0x4A6)).clamp(0.0, 1.0);
                    let o = open_of(c, e.taper) * rag;
                    if d < o {
                        let t = 1.0 - d / o;
                        let dep = depth_of(c, e.taper);
                        // U-ish furrow with steep walls.
                        let g = -dep * t.powf(0.7);
                        if g < hh {
                            hh = g + crown * (1.0 - t);
                        }
                        fur = fur.max(t);
                        yng = yng.max(t * ((c.s_birth - p.r0) / (1.0 - p.r0)));
                    }
                }
                *o = (hh, fur, yng);
            }
        });
        for (i, v) in packed.into_iter().enumerate() {
            h[i] = v.0;
            furrow[i] = v.1;
            young[i] = v.2;
        }
    }

    // Bark walls crumble: soften the split edges a little.
    let soft = Field { n, d: h }.blur((1.0 * scale) as usize + 1, 2);
    let mut h = soft.d;
    // Branch scars: a callus ring rolls over the wound; inside it a sawn stub shows wood
    // (a flat disc with growth rings) or a dead stub has rotted to a dark hole.
    let mut core = vec![0.0f32; n * n]; // 1 inside the stub
    let mut wood = vec![0.0f32; n * n]; // growth-ring shade on exposed wood, 0 = not wood
    for k in &knots {
        let reach = (1.8 * k.r) as i32 + 2;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let px = (k.x as i32 + dx).rem_euclid(n as i32) as usize;
                let py = (k.y as i32 + dy).rem_euclid(n as i32) as usize;
                let (fx, fy) = (wrap_d(px as f32 + 0.5 - k.x, nf), wrap_d(py as f32 + 0.5 - k.y, nf));
                // Slightly taller than wide: the callus grows faster along the trunk.
                let r = (fx * fx + (fy * 0.8) * (fy * 0.8)).sqrt() / k.r;
                if r > 1.8 {
                    continue;
                }
                let i = py * n + px;
                let ring = (-((r - 0.85) / 0.32).powi(2)).exp() + 0.35 * (-(r / 1.4).powi(2)).exp();
                let mut z = h[i] * smooth(0.5, 1.1, r) + p.knot_h * ring;
                // The stub: a sawn face shows wood out to 0.45 of the callus radius; a rotted
                // stub leaves a small dark hole the callus has nearly closed over.
                let rc = if k.cut { 0.45 } else { 0.3 };
                if r < rc {
                    let t = 1.0 - smooth(0.7 * rc, rc, r);
                    core[i] = core[i].max(t);
                    let inner = if k.cut {
                        wood[i] = 0.55 + 0.45 * (0.5 + 0.5 * (r * 30.0).sin());
                        p.knot_h * (0.75 + 0.25 * k.tilt * fx / k.r)
                    } else {
                        -p.knot_h * 0.9 * (1.0 - (r / rc).powi(2))
                    };
                    z = z * (1.0 - t) + inner * t;
                    furrow[i] = if k.cut { furrow[i] * (1.0 - t) } else { furrow[i].max(t) };
                }
                h[i] = z;
            }
        }
    }
    // Fibres along the trunk.
    let fib = Field::from_fn(n, |x, y| fbm_aniso(x as f32 / nf, y as f32 / nf, 96, 6, 3, 0.6, seed32 ^ 0xF1));
    let wob = Field::from_fn(n, |x, y| fbm(x as f32 / nf, y as f32 / nf, 4, 4, 0.8, seed32 ^ 0x77));
    // Ridges: noise stretched along the trunk, folded so crests are rounded and furrows sharp.
    let rid = Field::from_fn(n, |x, y| {
        let r = fbm_aniso(x as f32 / nf, y as f32 / nf, 16, 2, 4, 0.55, seed32 ^ 0x2D);
        1.0 - 2.0 * r.abs()
    });
    for i in 0..n * n {
        h[i] += p.fibre * fib.d[i] * (1.0 - 0.7 * furrow[i]) + p.bulge * wob.d[i] + p.ridge * rid.d[i];
    }

    // Flakes: peel along the grain and overlap like shingles (z-buffer).
    let mut edge = vec![0.0f32; n * n]; // lifted-edge weathering
    let mut tone = vec![0.0f32; n * n]; // per-flake tone
    let area_plate = furrow.iter().filter(|&&f| f < 0.3).count() as f32;
    let count = (p.flake_density * area_plate / 1000.0) as usize;
    let fl = p.flake_len * scale;
    let fw = p.flake_wid * scale;
    for _ in 0..count {
        let cx = rng.f() * nf;
        let cy = rng.f() * nf;
        let ci = (cy as usize % n) * n + (cx as usize % n);
        if furrow[ci] > 0.5 || core[ci] > 0.0 {
            continue;
        }
        let len = fl * rng.range(0.45, 1.8);
        let wid = fw * rng.range(0.6, 1.4);
        let ang = 0.14 * rng.normal() + 0.25 * wob.d[ci];
        let (sa, ca) = ang.sin_cos();
        let lift = p.flake_lift * rng.range(0.4, 1.3);
        let t0 = rng.range(-0.5, 0.5);
        let base = h[ci];
        let rx = (wid * 0.6 + len * sa.abs()) as i32 + 2;
        let ry = (len * 0.6) as i32 + 2;
        for dy in -ry..=ry {
            for dx in -rx..=rx {
                let px = (cx as i32 + dx).rem_euclid(n as i32) as usize;
                let py = (cy as i32 + dy).rem_euclid(n as i32) as usize;
                let lx = dx as f32 * ca - dy as f32 * sa;
                let ly = dx as f32 * sa + dy as f32 * ca;
                let v = ly / len + 0.5; // 0 top (attached) .. 1 bottom (free end)
                if !(0.0..=1.0).contains(&v) {
                    continue;
                }
                let ragged = 1.0 + 0.35 * fbm(px as f32 / nf, py as f32 / nf, 64, 2, 0.5, seed32 ^ 0x3D);
                let half = 0.5 * wid * ragged * (std::f32::consts::PI * v).sin().powf(0.35);
                if lx.abs() > half {
                    continue;
                }
                let across = 1.0 - (lx / half.max(1e-3)).powi(2);
                let z = base + lift * v.powf(1.6) * across.sqrt() + 0.25 * lift * across;
                let k = py * n + px;
                if z > h[k] && furrow[k] < 0.7 {
                    h[k] = z;
                    edge[k] = v.powf(3.0) * (1.0 - across).max(v - 0.8).clamp(0.0, 1.0) + 0.6 * v.powi(4);
                    tone[k] = t0;
                }
            }
        }
    }
    // Shards: lens-shaped shingles along the (leaning) grain. Each is pointed at both ends,
    // widest a little below its middle, attached at the top and lifted toward its free lower
    // end, and tilted across so one long edge stands proud. Later shards tuck under or lie
    // over earlier ones by height (z-buffer), which is what makes the shingled overlap.
    if p.shards > 0.0 {
        let area_plate = furrow.iter().filter(|&&f| f < 0.5).count() as f32;
        let count = (p.shards * area_plate / 1000.0) as usize;
        let sl = p.shard_len * scale;
        let sw = p.shard_wid * scale;
        for _ in 0..count {
            let cx = rng.f() * nf;
            let cy = rng.f() * nf;
            let ci = (cy as usize % n) * n + (cx as usize % n);
            if furrow[ci] > 0.6 {
                continue;
            }
            let len = sl * rng.range(0.5, 1.6);
            let wid = (sw * rng.range(0.6, 1.4)).min(len * 0.6);
            // Shards follow the grain, which leans and waves; split along it.
            let ang = grain_slope.at(cx as i32, cy as i32).atan() + 0.06 * rng.normal();
            let (sa, ca) = ang.sin_cos();
            let lift = p.shard_lift * rng.range(0.4, 1.4);
            let tilt = rng.range(-1.0, 1.0);
            let t0 = rng.range(-0.5, 0.5);
            let base = h[ci] - 0.3 * lift;
            let rx = (wid * 0.6 + len * 0.5 * sa.abs()) as i32 + 2;
            let ry = (len * 0.55) as i32 + 2;
            for dy in -ry..=ry {
                for dx in -rx..=rx {
                    let lx = dx as f32 * ca - dy as f32 * sa;
                    let ly = dx as f32 * sa + dy as f32 * ca;
                    let v = ly / len + 0.5; // 0 attached top .. 1 free bottom
                    if !(0.0..=1.0).contains(&v) {
                        continue;
                    }
                    // Lens: pointed at both ends, widest at v ~ 0.6.
                    let vv = v.powf(1.25);
                    let half = 0.5 * wid * (std::f32::consts::PI * vv).sin().powf(0.85);
                    if lx.abs() > half {
                        continue;
                    }
                    let a = lx / half.max(1e-3);
                    let across = 1.0 - a * a;
                    let z = base + lift * (v.powf(1.3) * across.powf(0.25) + 0.7 * tilt * a * v.sqrt());
                    let px = (cx as i32 + dx).rem_euclid(n as i32) as usize;
                    let py = (cy as i32 + dy).rem_euclid(n as i32) as usize;
                    let k = py * n + px;
                    if z > h[k] && furrow[k] < 0.8 {
                        h[k] = z;
                        edge[k] = edge[k].max(0.5 * v.powi(4) * (1.0 - across).max(0.3));
                        tone[k] = t0;
                    }
                }
            }
        }
    }
    // Strips: between the furrows the outer bark is a mat of fibre strips that tore loose at
    // random lengths. Each torn piece curls up at its lower end (a lit lip and a shadow below
    // it); the seams between strips are thin dark crevices.
    if p.scale_lift > 0.0 {
        let lanes = (nf / (p.scale_wid * scale)).round().max(1.0) as i32;
        let lane_w = nf / lanes as f32;
        let warp = &base_grain;
        // Streamline coordinate around branch scars: fibres part around each knot (potential
        // flow past a cylinder), so the strips bend around it instead of running through.
        let part = |x: f32, y: f32| -> f32 {
            let mut off = 0.0;
            for k in &knots {
                let a = 1.5 * k.r;
                let (dx, dy) = (wrap_d(x - k.x, nf), wrap_d(y - k.y, nf));
                let r2 = (dx * dx + dy * dy).max(1.0);
                off -= dx * (a * a / r2).min(1.0);
            }
            off
        };
        let mut add = vec![0.0f32; n * n];
        let mut crev = vec![0.0f32; n * n];
        let mut lip = vec![0.0f32; n * n];
        {
            let mut packed = vec![(0.0f32, 0.0f32, 0.0f32); n * n];
            par_rows(&mut packed, n, |y, row| {
                for (x, o) in row.iter_mut().enumerate() {
                    let (u, v) = (x as f32 / nf, y as f32 / nf);
                    // Seams follow the fibres and wander a little.
                    let xs = x as f32 + part(x as f32, y as f32) + 0.45 * lane_w * fbm(u, v, 8, 3, 0.6, seed32 ^ 0x51) + 6.0 * warp.at(x as i32, y as i32) * lane_w;
                    let lf = xs / lane_w;
                    let lane = lf.floor() as i32;
                    let across = lf - lane as f32;
                    let li = lane.rem_euclid(lanes);
                    let hsh = |k: u32| crate::rng::hashf(li, k as i32, seed32 ^ 0x77A);
                    let segs = (nf / (p.scale_len * scale * (0.6 + 0.8 * hsh(1)))).round().max(1.0);
                    let slant = (hsh(3) - 0.5) * 1.6;
                    let t = v * segs + hsh(2) + slant * (across - 0.5) * lane_w / nf * segs * 4.0 + 0.35 * fbm(u, v, 32, 3, 0.6, seed32 ^ 0x52);
                    let seg = t.floor();
                    let fr = t - seg;
                    // Wrap the segment index so the strips repeat across the tile's top edge.
                    let si = (seg as i32).rem_euclid(segs as i32);
                    let r = crate::rng::hashf(li, si, seed32 ^ 0x5E6);
                    let lift = p.scale_lift * (0.3 + 1.2 * r);
                    let edge = (across.min(1.0 - across) * lane_w).min(99.0);
                    let open = crate::rng::hashf(li, si * 31 + (fr * 3.0) as i32, seed32 ^ 0x5EA);
                    let seam = (1.0 - smooth(0.0, (0.5 + 1.8 * open) * scale, edge)) * smooth(0.35, 0.6, open);
                    let ht = lift * fr.powf(2.2) + 0.6 * p.scale_lift * r - p.scale_lift * 0.9 * seam;
                    *o = (ht, seam, fr.powf(6.0) * (0.5 + r));
                }
            });
            for (i, v) in packed.into_iter().enumerate() {
                add[i] = v.0;
                crev[i] = v.1;
                lip[i] = v.2;
            }
        }
        for i in 0..n * n {
            let k = (1.0 - smooth(0.2, 0.8, furrow[i])) * (1.0 - core[i]);
            h[i] += add[i] * k;
            edge[i] = edge[i].max(0.2 * lip[i] * k);
            furrow[i] = furrow[i].max(0.45 * crev[i] * k);
        }
    }
    // Grit: the surface of old bark is crumbly at every scale.
    let grit = Field::from_fn(n, |x, y| fbm(x as f32 / nf, y as f32 / nf, 128, 3, 0.4, seed32 ^ 0x9E));
    for i in 0..n * n {
        h[i] += 0.0005 * grit.d[i];
    }
    let height = Field { n, d: h };
    let ao = Material { n, size_m: p.size_m, albedo: Vec::new(), height: height.clone(), rough: Field::new(1, 0.0) }.ao();

    // Colour from how weathered each spot is.
    let cav = height.cavity((4.0 * scale) as usize + 1);
    let mottle = Field::from_fn(n, |x, y| fbm(x as f32 / nf, y as f32 / nf, 8, 5, 0.6, seed32 ^ 0xC0));
    let mut albedo = vec![[0.0f32; 3]; n * n];
    let mut rough = Field::new(n, 0.0);
    let moss = moss_cover(p, &knots, &furrow, &core, &cav, n);
    let colony = Field::from_fn(n, |x, y| fbm(x as f32 / nf, y as f32 / nf, 48, 3, 0.6, seed32 ^ 0x3055));
    for i in 0..n * n {
        let f = furrow[i];
        let mut c = lerp3(p.col_face, p.col_furrow, smooth(0.35, 0.95, f));
        c = lerp3(c, p.col_inner, (young[i] * 1.6).clamp(0.0, 1.0) * smooth(0.1, 0.6, f));
        c = lerp3(c, p.col_edge, 0.2 * edge[i].clamp(0.0, 1.0));
        // Crevices darken fully; crests lighten only a little (no pale blobs on lifted ends).
        let cv = (cav.d[i] / (0.15 * p.depth_max)).clamp(-1.0, if p.shards > 0.0 { 0.3 } else { 1.0 });
        let m = (1.0 + 0.28 * mottle.d[i] + 0.25 * tone[i] + 0.35 * cv).max(0.15) * (0.35 + 0.65 * ao.d[i]);
        let mut a = [c[0] * m, c[1] * m, c[2] * m * (1.0 - 0.05 * mottle.d[i])];
        if wood[i] > 0.0 {
            // Exposed wood: pale, with growth rings, weathering grey toward the callus.
            let w = p.col_wood.map(|v| v * wood[i] * (0.8 + 0.2 * mottle.d[i]));
            a = lerp3(a, w, core[i]);
        }
        let mc = moss[i];
        if mc > 0.0 {
            let g = 0.75 + 0.5 * (0.5 + 0.5 * colony.d[i]);
            let mo = p.col_moss.map(|v| v * g * (0.55 + 0.45 * ao.d[i]));
            a = lerp3(a, mo, mc);
        }
        albedo[i] = a;
        rough.d[i] = (0.80 + 0.12 * f - 0.06 * edge[i] + 0.04 * mottle.d[i] + 0.08 * mc - 0.1 * core[i] * (wood[i] > 0.0) as u8 as f32).clamp(0.0, 1.0);
    }
    let _ = texel;
    Material { n, size_m: p.size_m, albedo, height, rough }
}

/// An old branch scar.
#[derive(Debug, Clone, Copy)]
struct Knot {
    x: f32,
    y: f32,
    r: f32,
    /// A sawn or broken stub showing wood (else a dark hole).
    cut: bool,
    /// Tilt of the stub face.
    tilt: f32,
}

/// Shortest signed distance on a wrapping axis of length `n`.
#[inline]
fn wrap_d(d: f32, n: f32) -> f32 {
    let d = d.rem_euclid(n);
    if d > 0.5 * n { d - n } else { d }
}

/// Where algae and moss grow: they need water, and on a trunk water comes from stemflow
/// (rain running down in a few wandering channels), from drips off the lower lip of each
/// branch scar, and from crevices that stay damp. Colonies spread in patches; `moss` sets
/// how far into drier bark they reach.
fn moss_cover(p: &BarkParams, knots: &[Knot], furrow: &[f32], core: &[f32], cav: &Field, n: usize) -> Vec<f32> {
    if p.moss <= 0.0 {
        return vec![0.0; n * n];
    }
    let nf = n as f32;
    let seed32 = p.seed as u32;
    let bands = p.runoff.round().max(1.0);
    let mut out = vec![0.0f32; n * n];
    par_rows(&mut out, n, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            let (u, v) = (x as f32 / nf, y as f32 / nf);
            // Stemflow channels wander as they run down (periodic in both axes).
            let wob = 0.9 * fbm(u, v, 2, 3, 0.6, seed32 ^ 0x5F10);
            let b = 0.5 + 0.5 * (std::f32::consts::TAU * (bands * u + wob)).sin();
            let mut wet = smooth(0.35, 0.95, b) * (0.6 + 0.4 * (0.5 + 0.5 * fbm(u, v, 3, 3, 0.6, seed32 ^ 0x5F11)));
            // Drips and trapped water below and around branch scars (+y is down the trunk).
            for k in knots {
                let dx = wrap_d(x as f32 - k.x, nf);
                let dy = wrap_d(y as f32 - k.y, nf);
                let r = (dx * dx + dy * dy).sqrt() / k.r;
                // Water sits in the fold where the callus meets the bark, not on the stub.
                let around = (-((r - 1.1) / 0.45).powi(2)).exp();
                let plume = if dy > 0.0 {
                    let w = k.r * (0.7 + dy / (5.0 * k.r));
                    (-(dx / w).powi(2)).exp() * (-dy / (9.0 * k.r)).exp()
                } else {
                    0.0
                };
                wet = wet.max(around.max(plume));
            }
            let i = y * n + x;
            let crev = smooth(0.2, 0.8, furrow[i]).max(smooth(0.0, -0.002, cav.d[i]));
            let colonies = 0.5 + 0.5 * fbm(u, v, 6, 4, 0.6, seed32 ^ 0x3056);
            let fine = 0.5 + 0.5 * fbm(u, v, 24, 3, 0.6, seed32 ^ 0x3057);
            // Water decides where; crevices and colonies decide how thickly.
            let w = wet * (0.7 + 0.3 * crev) * (0.75 + 0.5 * fine) + 0.25 * colonies * crev + 0.1 * colonies;
            let t = 1.05 - 0.75 * p.moss.min(1.0);
            *o = smooth(t, t + 0.15, w) * (p.moss * 8.0).min(1.0) * (1.0 - 0.85 * core[i]);
        }
    });
    out
}
