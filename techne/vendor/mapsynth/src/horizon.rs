//! Light memory for a relief: bake, once, how high the surface blocks the sky in a ring of
//! directions around every texel (a horizon map, Max 1988), then answer "is this texel in
//! the sun?" for any sun with two reads and a compare. No rays at run time.
//!
//! What it holds: the surface's shadows on itself, for every light direction. What it cannot
//! hold: anything that is not in the surface when it is baked. A ball rolling over the tile
//! needs its own answer (`ball_blocks` here, an analytic occluder), and a dug hole needs the
//! horizons around it baked again (`rebake`).
use crate::field::{par_rows, Field};

/// Horizon heights as 8-bit sines of elevation: `dirs` bytes per texel, azimuths spaced
/// evenly from +x towards +y (down the image).
#[derive(Debug, Clone)]
pub struct Horizon {
    /// Side in texels.
    pub n: usize,
    /// Azimuths per texel.
    pub dirs: usize,
    /// Row-major, `dirs` bytes per texel; 0 = flat horizon, 255 = straight up.
    pub sin: Vec<u8>,
}

/// Highest tangent of elevation seen from texel (x, y) along `azim`, out to where nothing in
/// the relief can still rise above what was found.
fn max_tan(h: &Field, texel: f32, top: f32, x: f32, y: f32, azim: f32) -> f32 {
    let (dx, dy) = (azim.cos(), azim.sin());
    let h0 = h.sample(x, y);
    let head = top - h0;
    let mut best = 0.0f32;
    let mut t = 1.0f32;
    // Stops when even the tallest point of the tile could not beat the best so far.
    while t < h.n as f32 && best * t * texel < head {
        best = best.max((h.sample(x + dx * t, y + dy * t) - h0) / (t * texel));
        t += if t < 16.0 { 1.0 } else { t / 16.0 };
    }
    best
}

fn encode(tan: f32) -> u8 {
    (tan / (1.0 + tan * tan).sqrt() * 255.0 + 0.5) as u8
}

/// Bake the whole tile (height in metres, tile `size_m` wide, wrapping).
pub fn bake(h: &Field, size_m: f32, dirs: usize) -> Horizon {
    let n = h.n;
    let texel = size_m / n as f32;
    let top = h.range().1;
    let mut sin = vec![0u8; n * n * dirs];
    par_rows(&mut sin, n * dirs, |y, row| {
        for (x, o) in row.chunks_mut(dirs).enumerate() {
            for (k, b) in o.iter_mut().enumerate() {
                let a = k as f32 / dirs as f32 * std::f32::consts::TAU;
                *b = encode(max_tan(h, texel, top, x as f32, y as f32, a));
            }
        }
    });
    Horizon { n, dirs, sin }
}

/// Bake again after the surface changed inside the square `(x0, y0)` to `(x1, y1)` (texels,
/// may run past the edge: the tile wraps), including every texel within `reach` texels whose
/// horizon the change can touch. Texels further off keep a horizon wrong by at most
/// `relief / (reach * texel)` in tangent. Returns how many texels were baked.
pub fn rebake(hz: &mut Horizon, h: &Field, size_m: f32, lo: (i32, i32), hi: (i32, i32), reach: i32) -> usize {
    let n = h.n as i32;
    let texel = size_m / n as f32;
    let top = h.range().1;
    let (w, rows) = (((hi.0 - lo.0) + 2 * reach + 1).min(n) as usize, ((hi.1 - lo.1) + 2 * reach + 1).min(n) as usize);
    let dirs = hz.dirs;
    let mut patch = vec![0u8; w * rows * dirs];
    par_rows(&mut patch, w * dirs, |j, row| {
        let y = (lo.1 - reach + j as i32).rem_euclid(n);
        for (i, o) in row.chunks_mut(dirs).enumerate() {
            let x = (lo.0 - reach + i as i32).rem_euclid(n);
            for (k, b) in o.iter_mut().enumerate() {
                let a = k as f32 / dirs as f32 * std::f32::consts::TAU;
                *b = encode(max_tan(h, texel, top, x as f32, y as f32, a));
            }
        }
    });
    for j in 0..rows {
        let y = (lo.1 - reach + j as i32).rem_euclid(n) as usize;
        for i in 0..w {
            let x = (lo.0 - reach + i as i32).rem_euclid(n) as usize;
            let (d, s) = ((y * hz.n + x) * dirs, (j * w + i) * dirs);
            hz.sin[d..d + dirs].copy_from_slice(&patch[s..s + dirs]);
        }
    }
    w * rows
}

/// A light direction: azimuth (radians, +x towards +y down the image) and sine of elevation.
#[derive(Debug, Clone, Copy)]
pub struct Sun {
    /// Azimuth, radians.
    pub azim: f32,
    /// Sine of the elevation.
    pub sin: f32,
}

impl Horizon {
    /// Sunlight reaching a texel, 0..1. `soft` is the sine width of the penumbra (the real
    /// sun is about 0.009 wide; larger looks like haze).
    #[inline]
    pub fn sun(&self, x: usize, y: usize, s: Sun, soft: f32) -> f32 {
        let f = (s.azim / std::f32::consts::TAU).rem_euclid(1.0) * self.dirs as f32;
        let k = f as usize % self.dirs;
        let t = f - f.floor();
        let i = (y * self.n + x) * self.dirs;
        let a = self.sin[i + k] as f32 / 255.0;
        let b = self.sin[i + (k + 1) % self.dirs] as f32 / 255.0;
        let hz = a + (b - a) * t;
        ((s.sin - hz) / soft + 0.5).clamp(0.0, 1.0)
    }
}

/// The truth to judge against: march the height field towards the sun in quarter-texel steps.
pub fn traced(h: &Field, size_m: f32, top: f32, x: usize, y: usize, s: Sun) -> bool {
    let texel = size_m / h.n as f32;
    let tan = s.sin / (1.0 - s.sin * s.sin).sqrt();
    let (dx, dy) = (s.azim.cos(), s.azim.sin());
    let h0 = h.sample(x as f32, y as f32);
    let mut t = 0.5f32;
    while h0 + tan * t * texel < top {
        if h.sample(x as f32 + dx * t, y as f32 + dy * t) > h0 + tan * t * texel {
            return false;
        }
        t += 0.25;
    }
    true
}

/// Does a ball (centre and radius in metres, tile coordinates, y down the image) block the
/// sun from a surface point? The live part a bake cannot hold.
pub fn ball_blocks(p: [f32; 3], centre: [f32; 3], r: f32, s: Sun) -> bool {
    let c = (1.0 - s.sin * s.sin).sqrt();
    let l = [s.azim.cos() * c, s.azim.sin() * c, s.sin];
    let o = [centre[0] - p[0], centre[1] - p[1], centre[2] - p[2]];
    let along = o[0] * l[0] + o[1] * l[1] + o[2] * l[2];
    let d2 = o[0] * o[0] + o[1] * o[1] + o[2] * o[2] - along * along;
    along > 0.0 && d2 < r * r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(n: usize) -> Field {
        Field::from_fn(n, |x, y| if (x / 16) % 2 == 0 && (y / 16) % 2 == 0 { 0.02 } else { 0.0 })
    }

    #[test]
    fn matches_traced_shadows() {
        let h = blocks(128);
        let hz = bake(&h, 1.0, 16);
        let mut wrong = 0;
        let mut total = 0;
        for k in 0..12 {
            let s = Sun { azim: 0.3 + k as f32 * 0.52, sin: 0.17 + 0.05 * k as f32 };
            for y in 0..128 {
                for x in 0..128 {
                    let t = traced(&h, 1.0, 0.02, x, y, s);
                    wrong += (t != (hz.sun(x, y, s, 1e-4) > 0.5)) as usize;
                    total += 1;
                }
            }
        }
        let e = wrong as f32 / total as f32;
        assert!(e < 0.08, "{:.1}% of texels wrong", e * 100.0);
    }

    #[test]
    fn local_rebake_equals_full_bake() {
        let mut h = blocks(128);
        let mut hz = bake(&h, 1.0, 8);
        for y in 60..68 {
            for x in 60..68 {
                h.d[y * 128 + x] -= 0.01;
            }
        }
        // A 2 cm block seen from beyond the 40-texel reach stands 0.064 above flat: 16 steps
        // of 255 is the most a texel left alone can be off.
        rebake(&mut hz, &h, 1.0, (60, 60), (67, 67), 40);
        let full = bake(&h, 1.0, 8);
        let worst = hz.sin.iter().zip(&full.sin).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(worst <= 16, "worst byte difference {worst}");
    }
}
