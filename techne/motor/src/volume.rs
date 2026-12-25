//! The fog precomputed into a 3-D grid — the froxel idea from Godot's
//! `volumetric_fog`, in CPU.
//!
//! Calling the noise twice per raymarch step (and four more times for the sun
//! taps) is 14k hashes per pixel: that is what made the preview slow. Here the
//! *same* density is built once per frame into a 96×32×96 volume, the sun
//! visibility is baked into a second channel, and the march does two trilinear
//! fetches per step. Same picture, a fraction of the work.

use rayon::prelude::*;

use crate::fluid::Fluid;
use crate::math::{v3, V3};
use crate::render::{fbm3, terrain_h, Look, ShadowQuery};

pub struct Volume {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub min: V3,
    pub max: V3,
    /// Extinction per world unit, quantised to 0..=255 (4× less traffic: the
    /// raymarch is memory bound long before it is math bound).
    pub dens: Vec<u8>,
    /// Baked sun transmittance × the character's shadow, 0..=255.
    pub vis: Vec<u8>,
    inv_cell: V3,
}

impl Default for Volume {
    fn default() -> Self {
        Volume::new()
    }
}

impl Volume {
    pub fn new() -> Volume {
        let (nx, ny, nz) = (160usize, 48usize, 160usize);
        let min = v3(-15.0, -1.0, -15.0);
        let max = v3(15.0, 9.0, 15.0);
        Volume {
            nx,
            ny,
            nz,
            min,
            max,
            dens: vec![0; nx * ny * nz],
            vis: vec![255; nx * ny * nz],
            inv_cell: v3(
                nx as f32 / (max.x - min.x),
                ny as f32 / (max.y - min.y),
                nz as f32 / (max.z - min.z),
            ),
        }
    }

    #[inline]
    fn cell(&self) -> V3 {
        v3(
            1.0 / self.inv_cell.x,
            1.0 / self.inv_cell.y,
            1.0 / self.inv_cell.z,
        )
    }

    #[inline]
    #[allow(dead_code)]
    fn at(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.ny + y) * self.nx + x
    }

    /// Trilinear fetch of both channels at once, sharing the index math.
    #[inline(always)]
    pub fn sample_both(&self, p: V3) -> (f32, f32) {
        let fx = (p.x - self.min.x) * self.inv_cell.x - 0.5;
        let fy = (p.y - self.min.y) * self.inv_cell.y - 0.5;
        let fz = (p.z - self.min.z) * self.inv_cell.z - 0.5;
        if fx < -1.0 || fy < -1.0 || fz < -1.0 {
            return (0.0, 1.0);
        }
        if fx > self.nx as f32 || fy > self.ny as f32 || fz > self.nz as f32 {
            return (0.0, 1.0);
        }
        let x0 = (fx.floor().max(0.0) as usize).min(self.nx - 1);
        let y0 = (fy.floor().max(0.0) as usize).min(self.ny - 1);
        let z0 = (fz.floor().max(0.0) as usize).min(self.nz - 1);
        let x1 = (x0 + 1).min(self.nx - 1);
        let y1 = (y0 + 1).min(self.ny - 1);
        let z1 = (z0 + 1).min(self.nz - 1);
        let tx = (fx - x0 as f32).clamp(0.0, 1.0);
        let ty = (fy - y0 as f32).clamp(0.0, 1.0);
        let tz = (fz - z0 as f32).clamp(0.0, 1.0);
        let nyx = self.nx * self.ny;
        let i000 = z0 * nyx + y0 * self.nx + x0;
        let i100 = z0 * nyx + y0 * self.nx + x1;
        let i010 = z0 * nyx + y1 * self.nx + x0;
        let i110 = z0 * nyx + y1 * self.nx + x1;
        let i001 = z1 * nyx + y0 * self.nx + x0;
        let i101 = z1 * nyx + y0 * self.nx + x1;
        let i011 = z1 * nyx + y1 * self.nx + x0;
        let i111 = z1 * nyx + y1 * self.nx + x1;
        let (a, b) = (&self.dens, &self.vis);
        let lerp = |c: [usize; 8], ch: &[u8]| -> f32 {
            let g = |i: usize| ch[i] as f32;
            let c00 = g(c[0]) * (1.0 - tx) + g(c[1]) * tx;
            let c10 = g(c[2]) * (1.0 - tx) + g(c[3]) * tx;
            let c01 = g(c[4]) * (1.0 - tx) + g(c[5]) * tx;
            let c11 = g(c[6]) * (1.0 - tx) + g(c[7]) * tx;
            let c0 = c00 * (1.0 - ty) + c10 * ty;
            let c1 = c01 * (1.0 - ty) + c11 * ty;
            c0 * (1.0 - tz) + c1 * tz
        };
        let idx = [i000, i100, i010, i110, i001, i101, i011, i111];
        (lerp(idx, a) * (1.0 / 255.0), lerp(idx, b) * (1.0 / 255.0))
    }

    /// Trilinear density, for the build pass.
    #[inline]
    pub fn sample_d(&self, p: V3) -> f32 {
        self.sample_both(p).0
    }

    /// Rebuilds density and sun visibility for the frame.
    pub fn build(&mut self, look: &Look, fluid: &Fluid, time: f32, shadow: Option<&ShadowQuery>) {
        let c = self.cell();
        let nx = self.nx;
        // density, in parallel over depth slices
        self.dens
            .par_chunks_mut(nx * self.ny)
            .enumerate()
            .for_each(|(z, slice)| {
                let wz = self.min.z + (z as f32 + 0.5) * c.z;
                for y in 0..self.ny {
                    let wy = self.min.y + (y as f32 + 0.5) * c.y;
                    let row = y * nx;
                    for x in 0..nx {
                        let wx = self.min.x + (x as f32 + 0.5) * c.x;
                        let d = density_at(look, fluid, v3(wx, wy, wz), time);
                        slice[row + x] = (d.clamp(0.0, 1.0) * 255.0) as u8;
                    }
                }
            });
        // sun visibility: march four taps through the grid we just built
        let sun = look.sun;
        let dens = std::mem::take(&mut self.dens);
        let (nx_, ny_, nz_) = (self.nx, self.ny, self.nz);
        let min = self.min;
        let cell = self.cell();
        let sample = |p: V3| -> f32 {
            let c = cell;
            let fx = (p.x - min.x) / c.x - 0.5;
            let fy = (p.y - min.y) / c.y - 0.5;
            let fz = (p.z - min.z) / c.z - 0.5;
            if fx < -1.0
                || fy < -1.0
                || fz < -1.0
                || fx > nx_ as f32
                || fy > ny_ as f32
                || fz > nz_ as f32
            {
                return 0.0;
            }
            let x0 = (fx.floor().max(0.0) as usize).min(nx_ - 1);
            let y0 = (fy.floor().max(0.0) as usize).min(ny_ - 1);
            let z0 = (fz.floor().max(0.0) as usize).min(nz_ - 1);
            let x1 = (x0 + 1).min(nx_ - 1);
            let y1 = (y0 + 1).min(ny_ - 1);
            let z1 = (z0 + 1).min(nz_ - 1);
            let tx = (fx - x0 as f32).clamp(0.0, 1.0);
            let ty = (fy - y0 as f32).clamp(0.0, 1.0);
            let tz = (fz - z0 as f32).clamp(0.0, 1.0);
            let g = |x: usize, y: usize, z: usize| dens[(z * ny_ + y) * nx_ + x] as f32;
            let c00 = g(x0, y0, z0) * (1.0 - tx) + g(x1, y0, z0) * tx;
            let c10 = g(x0, y1, z0) * (1.0 - tx) + g(x1, y1, z0) * tx;
            let c01 = g(x0, y0, z1) * (1.0 - tx) + g(x1, y0, z1) * tx;
            let c11 = g(x0, y1, z1) * (1.0 - tx) + g(x1, y1, z1) * tx;
            let c0 = c00 * (1.0 - ty) + c10 * ty;
            let c1 = c01 * (1.0 - ty) + c11 * ty;
            c0 * (1.0 - tz) + c1 * tz
        };
        let dref = &dens;
        self.vis.par_iter_mut().enumerate().for_each(|(i, out)| {
            let z = i / (nx * self.ny);
            let rem = i % (nx * self.ny);
            let y = rem / nx;
            let x = rem % nx;
            if dref[i] <= 1 {
                *out = 255;
                return;
            }
            let p = v3(
                self.min.x + (x as f32 + 0.5) * c.x,
                self.min.y + (y as f32 + 0.5) * c.y,
                self.min.z + (z as f32 + 0.5) * c.z,
            );
            let mut occ = 0.0;
            for k in 0..4 {
                let o = (k as f32 + 0.5) * 0.55;
                occ += sample(p + sun * o);
            }
            let mut v = (-occ * 1.5).exp();
            if let Some(s) = shadow {
                v *= s.visible(p);
            }
            *out = (v.clamp(0.0, 1.0) * 255.0) as u8;
        });
        self.dens = dens;
    }
}

/// The density the volume is built from: a thresholded 3-D billow whose height
/// is set by the stable-fluids field.
pub fn density_at(look: &Look, fluid: &Fluid, p: V3, time: f32) -> f32 {
    let drift = v3(time * 0.35, time * 0.06, time * 0.18);
    let q = v3(p.x * 0.30, p.y * 0.46, p.z * 0.30) + drift;
    let warp = fbm3(q * 0.55 + v3(3.1, 7.7, 1.3));
    let n = fbm3(q + v3(warp * 0.9, warp * 0.4, warp * 0.9));

    let inv = 1.0 / look.span;
    let gx = p.x * inv + 0.5;
    let gz = p.z * inv + 0.5;
    if gx < -0.1 || gx > 1.1 || gz < -0.1 || gz > 1.1 {
        return 0.0;
    }
    let sx = gx - look.wind.x * time * inv * 6.0;
    let sz = gz - look.wind.z * time * inv * 6.0;
    let field = fluid.density_at(sx.clamp(0.0, 1.0), sz.clamp(0.0, 1.0));

    let ground = terrain_h(look, p.x, p.z);
    let h = (p.y - ground).max(0.0) / look.fog_height.max(0.05);
    if h > 1.0 {
        return 0.0;
    }
    let lift = ((h - 0.01) / 0.41).clamp(0.0, 1.0);
    let fade = 1.0 - ((h - 0.86) / 0.14).clamp(0.0, 1.0);
    let lift = lift * lift * (3.0 - 2.0 * lift);
    let fade = fade * fade * (3.0 - 2.0 * fade);
    let vert = lift * fade;

    let iso = field * 0.80 + n * 1.15 - (0.50 + h * 0.86);
    let d = (iso * 3.1).clamp(0.0, 1.0);
    let r = (p.x * p.x + p.z * p.z).sqrt();
    let t2 = ((13.0 - r) / 10.0).clamp(0.0, 1.0);
    let local = t2 * t2 * (3.0 - 2.0 * t2);
    d * vert * local * 0.85 * look.density
}
