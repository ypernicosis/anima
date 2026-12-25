//! Volumetric haze — port of the kit's `pipeline/atmos.py`: single-scattering air lit by the sun
//! (through real shadow rays) and by the sky, with height falloff
//! `floor + (1-floor)·exp(-(z-h0)/hs)`, a bank along +Y (`lo`, `y0`, `y1`), drifting clumps
//! (`noise`, `cell`), the phase function toward the sun (`g`), and per-pixel depth compositing:
//! `final = picture · T + I`. Reflections get no haze of their own; lamps make no halo (see ch. 9).
//!
//! OWNER: artista IMAGEM. Keep `apply(frame, shot, haze, scene, project, maps)`.
//!
//! ## Port notes (what changed for speed, and why)
//! The kit ray-marches a 640×268×128 froxel grid and asks a 8192² sun depth map four times per
//! froxel. Here:
//!   * the froxel grid is `W = 384` (or `2·frame_w` for tiny previews below 192 px) × `W/aspect` rows
//!     × `D = 96` slices from `haze.near` to `haze.far` (the same camera mapping as `Camera::ray`),
//!     parallel over row bands per slice;
//!   * the sun visibility `S` is traced with **shadow rays** against the scene BVH on a 2× coarser
//!     grid (`W/2 × H/2 × D/2`), 4 stratified jittered rays per coarse voxel (sub-slice positions
//!     `e_k + dz·(j + jit_j)/4`, `jit` fixed per column so the shafts do not flicker), smoothed
//!     with a 3-D Gaussian (σ = 0.8 coarse voxels) and read trilinearly by the fine grid.
//!     When the sun is below the horizon (`elevation ≤ 0`), has no strength or the haze's `sun`
//!     colour is black, no shadow ray and no BVH are built at all (`S = 0`);
//!   * `rho = dens · r(z) · bank · clip(1 + noise·n, 0.15, 3)` with `r(z)` and `bank` exactly as in
//!     `atmos.py` (`clip(1 − (x − x_clear)/45, .35, 1)` for `x > x_clear`); `n` is a precomputed
//!     tileable 64³ noise field (three octaves of periodic value noise at 8, 4 and 2 voxels —
//!     ≈ 60, 30, 15 m clumps — standardised to mean 0, std 1, trilinear with wrap, like the kit's
//!     blurred-noise cube), sampled at `(Q + [−2.2, 1.1, −0.25]·t) / cell` with `t = frame / fps`;
//!   * `ph = (1−g²)/(1+g²−2g·μ)^1.5`, `μ = dir·sun_dir`, `src = S·ph·haze.sun + haze.sky`,
//!     front-to-back accumulation `τ += ρ·dz`, `T0 = exp(−τ_prev)`, `I += src·ρ·dz·T0`,
//!     `Tm = exp(−τ)`; then `I` and `Tm` are smoothed over the image plane (Gaussian σ = 1.4
//!     froxels) as in the kit;
//!   * per pixel `k = (depth − near)/(far − near)·D − 1` clamped to `[−1, D−1]`,
//!     `fade = clip(k+1, 0, 1)`, `T = 1 + (Tm(k) − 1)·fade`, `out = picture·T + I(k)·fade`,
//!     all sampled trilinearly with clamped coordinates. Sky pixels (`depth ≥ 1e5`) receive the
//!     full path to the far slice.
//!
//! Froxel lighting here is linear in `haze.sun`/`haze.sky` like the kit; the haze does not follow
//! `shot.sun` automatically (the kit's ch. 9 explains how to rescale `sun` when the sun changes).

use crate::math::*;
use crate::project::{Haze, Project, Shot};
use crate::render::{Camera, Frame, ShadowBvh};
use crate::scene::Scene;
use crate::texture::Maps;
use rayon::prelude::*;
use std::sync::OnceLock;

/// Fine froxel grid: columns across the picture, depth slices between `near` and `far`.
const W_FROX: usize = 384;
const D_FROX: usize = 96;
/// Coarse sun-visibility grid divisor (2 → half resolution in every axis).
const SUN_COARSE: usize = 2;
/// Clump noise cube edge (voxels, wraps).
const NOISE_N: usize = 64;

// ================================================================== clump noise cube

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Periodic value noise on the 64-voxel cube: `period` lattice cells across the cube.
#[inline]
fn pnoise3(x: usize, y: usize, z: usize, period: usize) -> f32 {
    let cell = (NOISE_N / period).max(1);
    let (ix, iy, iz) = (x / cell, y / cell, z / cell);
    let (fx, fy, fz) = (
        (x % cell) as f32 / cell as f32,
        (y % cell) as f32 / cell as f32,
        (z % cell) as f32 / cell as f32,
    );
    let h = |i: usize, j: usize, k: usize| -> f32 {
        hash3(
            (i % period) as f32,
            (j % period) as f32,
            (k % period) as f32,
        )
    };
    let (u, v, w) = (fade(fx), fade(fy), fade(fz));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = l(h(ix, iy, iz), h(ix + 1, iy, iz), u);
    let x10 = l(h(ix, iy + 1, iz), h(ix + 1, iy + 1, iz), u);
    let x01 = l(h(ix, iy, iz + 1), h(ix + 1, iy, iz + 1), u);
    let x11 = l(h(ix, iy + 1, iz + 1), h(ix + 1, iy + 1, iz + 1), u);
    l(l(x00, x10, v), l(x01, x11, v), w)
}

/// 64³ standardised clump field (mean 0, std 1), built once.
fn build_noise_field() -> Vec<f32> {
    let n3 = NOISE_N * NOISE_N * NOISE_N;
    let mut f = vec![0f32; n3];
    // octaves mirroring the kit's blurred-noise scales (features ≈ 8, 4, 2 voxels = 60, 30, 15 m)
    const OCT: [(usize, f32); 3] = [(8, 1.0), (4, 0.55), (2, 0.42)];
    f.par_chunks_mut(NOISE_N * NOISE_N)
        .enumerate()
        .for_each(|(z, slab)| {
            for y in 0..NOISE_N {
                for x in 0..NOISE_N {
                    let mut s = 0.0;
                    for &(p, w) in OCT.iter() {
                        s += w * pnoise3(x, y, z, p);
                    }
                    slab[y * NOISE_N + x] = s;
                }
            }
        });
    let n = n3 as f64;
    let mean = f.iter().map(|&v| v as f64).sum::<f64>() / n;
    let var = f
        .iter()
        .map(|&v| {
            let d = v as f64 - mean;
            d * d
        })
        .sum::<f64>()
        / n;
    let inv = 1.0 / (var.sqrt().max(1e-9));
    for v in f.iter_mut() {
        *v = ((*v as f64 - mean) * inv) as f32;
    }
    f
}

fn noise_field() -> &'static [f32] {
    static F: OnceLock<Vec<f32>> = OnceLock::new();
    F.get_or_init(build_noise_field)
}

/// Trilinear lookup in the wrapped 64³ cube; coordinates in voxels (clump units).
#[inline]
fn sample_noise(f: &[f32], x: f32, y: f32, z: f32) -> f32 {
    let xs = x.rem_euclid(NOISE_N as f32);
    let ys = y.rem_euclid(NOISE_N as f32);
    let zs = z.rem_euclid(NOISE_N as f32);
    // `rem_euclid` can round a tiny negative coordinate up to exactly 64.0: keep the lattice index inside
    let (x0, y0, z0) = (
        (xs as usize).min(NOISE_N - 1),
        (ys as usize).min(NOISE_N - 1),
        (zs as usize).min(NOISE_N - 1),
    );
    let (fx, fy, fz) = (xs - x0 as f32, ys - y0 as f32, zs - z0 as f32);
    let x1 = (x0 + 1) % NOISE_N;
    let y1 = (y0 + 1) % NOISE_N;
    let z1 = (z0 + 1) % NOISE_N;
    let at = |i: usize, j: usize, k: usize| f[(k * NOISE_N + j) * NOISE_N + i];
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let z00 = l(at(x0, y0, z0), at(x1, y0, z0), fx);
    let z10 = l(at(x0, y1, z0), at(x1, y1, z0), fx);
    let z01 = l(at(x0, y0, z1), at(x1, y0, z1), fx);
    let z11 = l(at(x0, y1, z1), at(x1, y1, z1), fx);
    l(l(z00, z10, fy), l(z01, z11, fy), fz)
}

// ================================================================== gaussian helpers

fn gauss_kernel(sigma: f32) -> Vec<f32> {
    let r = (4.0 * sigma + 0.5) as usize;
    let mut k = Vec::with_capacity(2 * r + 1);
    let mut sum = 0.0;
    for i in -(r as i32)..=(r as i32) {
        let v = (-0.5 * (i as f32 / sigma).powi(2)).exp();
        k.push(v);
        sum += v;
    }
    for v in k.iter_mut() {
        *v /= sum;
    }
    k
}

/// In-place separable Gaussian (edge-clamped) on a `d × h × w` scalar volume.
fn blur3_inplace(a: &mut [f32], d: usize, h: usize, w: usize, sigma: f32) {
    let k = gauss_kernel(sigma);
    let r = (k.len() / 2) as i32;
    let mut line = vec![0f32; w.max(h).max(d)];
    // along x
    for z in 0..d {
        for y in 0..h {
            let row = &mut a[(z * h + y) * w..(z * h + y + 1) * w];
            line[..w].copy_from_slice(row);
            for x in 0..w {
                let mut acc = 0.0;
                for (t, &kv) in k.iter().enumerate() {
                    let xi = (x as i32 + t as i32 - r).clamp(0, w as i32 - 1) as usize;
                    acc += line[xi] * kv;
                }
                row[x] = acc;
            }
        }
    }
    // along y
    for z in 0..d {
        for x in 0..w {
            for y in 0..h {
                line[y] = a[(z * h + y) * w + x];
            }
            for y in 0..h {
                let mut acc = 0.0;
                for (t, &kv) in k.iter().enumerate() {
                    let yi = (y as i32 + t as i32 - r).clamp(0, h as i32 - 1) as usize;
                    acc += line[yi] * kv;
                }
                a[(z * h + y) * w + x] = acc;
            }
        }
    }
    // along z
    let hw = h * w;
    for y in 0..h {
        for x in 0..w {
            for z in 0..d {
                line[z] = a[z * hw + y * w + x];
            }
            for z in 0..d {
                let mut acc = 0.0;
                for (t, &kv) in k.iter().enumerate() {
                    let zi = (z as i32 + t as i32 - r).clamp(0, d as i32 - 1) as usize;
                    acc += line[zi] * kv;
                }
                a[z * hw + y * w + x] = acc;
            }
        }
    }
}

/// In-place separable Gaussian (edge-clamped) on a `h × w` picture of 4-channel froxels
/// `[T, I_r, I_g, I_b]`.
fn blur2d_inplace4(a: &mut [[f32; 4]], h: usize, w: usize, sigma: f32) {
    let k = gauss_kernel(sigma);
    let r = (k.len() / 2) as i32;
    let mut line = vec![[0f32; 4]; w.max(h)];
    for y in 0..h {
        let row = &mut a[y * w..(y + 1) * w];
        line[..w].copy_from_slice(row);
        for x in 0..w {
            let mut acc = [0f32; 4];
            for (t, &kv) in k.iter().enumerate() {
                let xi = (x as i32 + t as i32 - r).clamp(0, w as i32 - 1) as usize;
                let p = line[xi];
                acc[0] += p[0] * kv;
                acc[1] += p[1] * kv;
                acc[2] += p[2] * kv;
                acc[3] += p[3] * kv;
            }
            row[x] = acc;
        }
    }
    for x in 0..w {
        for y in 0..h {
            line[y] = a[y * w + x];
        }
        for y in 0..h {
            let mut acc = [0f32; 4];
            for (t, &kv) in k.iter().enumerate() {
                let yi = (y as i32 + t as i32 - r).clamp(0, h as i32 - 1) as usize;
                let p = line[yi];
                acc[0] += p[0] * kv;
                acc[1] += p[1] * kv;
                acc[2] += p[2] * kv;
                acc[3] += p[3] * kv;
            }
            a[y * w + x] = acc;
        }
    }
}

// ================================================================== trilinear sampling

/// Trilinear sample of a scalar `d × h × w` volume at grid coordinates (clamped, `order=1`).
#[inline]
fn sample3(a: &[f32], d: usize, h: usize, w: usize, z: f32, y: f32, x: f32) -> f32 {
    let zc = z.clamp(0.0, (d - 1) as f32);
    let yc = y.clamp(0.0, (h - 1) as f32);
    let xc = x.clamp(0.0, (w - 1) as f32);
    let (x0, y0, z0) = (xc as usize, yc as usize, zc as usize);
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let z1 = (z0 + 1).min(d - 1);
    let (fx, fy, fz) = (xc - x0 as f32, yc - y0 as f32, zc - z0 as f32);
    let at = |k: usize, j: usize, i: usize| a[(k * h + j) * w + i];
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c00 = l(at(z0, y0, x0), at(z0, y0, x1), fx);
    let c10 = l(at(z0, y1, x0), at(z0, y1, x1), fx);
    let c01 = l(at(z1, y0, x0), at(z1, y0, x1), fx);
    let c11 = l(at(z1, y1, x0), at(z1, y1, x1), fx);
    l(l(c00, c10, fy), l(c01, c11, fy), fz)
}

/// Trilinear sample of a `d × h × w` volume of 4-channel froxels.
#[inline]
fn sample3x4(a: &[[f32; 4]], d: usize, h: usize, w: usize, z: f32, y: f32, x: f32) -> [f32; 4] {
    let zc = z.clamp(0.0, (d - 1) as f32);
    let yc = y.clamp(0.0, (h - 1) as f32);
    let xc = x.clamp(0.0, (w - 1) as f32);
    let (x0, y0, z0) = (xc as usize, yc as usize, zc as usize);
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let z1 = (z0 + 1).min(d - 1);
    let (fx, fy, fz) = (xc - x0 as f32, yc - y0 as f32, zc - z0 as f32);
    let at = |k: usize, j: usize, i: usize| a[(k * h + j) * w + i];
    let l = |a: [f32; 4], b: [f32; 4], t: f32| {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ]
    };
    let c00 = l(at(z0, y0, x0), at(z0, y0, x1), fx);
    let c10 = l(at(z0, y1, x0), at(z0, y1, x1), fx);
    let c01 = l(at(z1, y0, x0), at(z1, y0, x1), fx);
    let c11 = l(at(z1, y1, x0), at(z1, y1, x1), fx);
    l(l(c00, c10, fy), l(c01, c11, fy), fz)
}

// ================================================================== sun visibility

/// Sun visibility 0..1 on the coarse grid `ws × hs × ds`, four stratified shadow rays per cell.
fn sun_visibility_coarse(
    cam: &Camera,
    sun_dir: V3,
    near: f32,
    far: f32,
    ws: usize,
    hs: usize,
    ds: usize,
    bvh: &ShadowBvh,
) -> Vec<f32> {
    let dz = (far - near) / ds as f32;
    let mut s = vec![0f32; ds * hs * ws];
    s.par_chunks_mut(hs * ws).enumerate().for_each(|(k, slab)| {
        if k >= ds {
            return;
        }
        let mut hit = Vec::with_capacity(ws);
        for j in 0..hs {
            let fy = 0.5 - (j as f32 + 0.5) / hs as f32;
            for i in 0..ws {
                let fx = (i as f32 + 0.5) / ws as f32 - 0.5;
                let d = cam.dir_norm(fx, fy);
                // jitter fixed per column (same for every slice and frame, like the kit's jit[4,H,W])
                hit.clear();
                for jj in 0..4 {
                    hit.push(hash3(i as f32, (j * 4 + jj) as f32 + 0.5, 29.5));
                }
                let mut lit = 0.0f32;
                for jj in 0..4 {
                    let depth = near + (k as f32 + (jj as f32 + hit[jj]) * 0.25) * dz;
                    let p = add(cam.loc, mul(d, depth));
                    if !bvh.occluded(p, sun_dir, 0.05, 1e30) {
                        lit += 1.0;
                    }
                }
                slab[j * ws + i] = lit * 0.25;
            }
        }
    });
    blur3_inplace(&mut s, ds, hs, ws, 0.8);
    s
}

// ================================================================== apply

/// Add the haze to an HDR frame in place (`rgb = rgb·T + I`, scene-linear).
pub fn apply(
    frame: &mut Frame,
    shot: &Shot,
    haze: &Haze,
    scene: &Scene,
    project: &Project,
    maps: &Maps,
) {
    let _ = maps;
    let Frame {
        w,
        h,
        rgb,
        depth,
        cam,
        frame: frame_no,
    } = frame;
    let (w, h, fno) = (*w, *h, *frame_no);
    if w == 0 || h == 0 || rgb.len() < w * h || depth.len() < w * h {
        return;
    }
    if !(haze.dens > 0.0) || !(haze.far > haze.near) {
        return;
    }
    let near = haze.near.max(0.01);
    let far = haze.far.max(near + 0.01);
    let aspect = cam.aspect.max(0.1);

    // ---- froxel grid dimensions (tiny previews use a proportionally smaller grid)
    let wf = W_FROX.min(w.saturating_mul(2).max(96));
    let hf = ((wf as f32 / aspect).round() as usize).max(8);
    let df = D_FROX;
    let hw = hf * wf;
    let dz = (far - near) / df as f32;

    // ---- sun visibility (only when the sun can light the haze)
    let sun_dir = project.sun_dir();
    let sun_active = shot.sun.elevation > 0.0
        && sun_dir[2] > 0.0
        && shot.sun.strength > 0.0
        && (haze.sun[0].abs() + haze.sun[1].abs() + haze.sun[2].abs()) > 1e-6
        && !scene.objects.is_empty();
    let (ws, hs, ds) = (
        (wf + SUN_COARSE - 1) / SUN_COARSE,
        (hf + SUN_COARSE - 1) / SUN_COARSE,
        (df + SUN_COARSE - 1) / SUN_COARSE,
    );
    let s_coarse: Vec<f32> = if sun_active {
        let bvh = ShadowBvh::build(scene);
        sun_visibility_coarse(cam, sun_dir, near, far, ws, hs, ds, &bvh)
    } else {
        Vec::new()
    };

    // ---- per-froxel-column camera rays and phase function
    let mut dirs = vec![[0f32; 3]; hw];
    let mut phs = vec![0f32; hw];
    let g = haze.g.clamp(-0.95, 0.95);
    let g2 = g * g;
    let ph_num = 1.0 - g2;
    for j in 0..hf {
        let fy = 0.5 - (j as f32 + 0.5) / hf as f32;
        for i in 0..wf {
            let fx = (i as f32 + 0.5) / wf as f32 - 0.5;
            let d = cam.dir_norm(fx, fy);
            let mu = dot(d, sun_dir);
            let den = (1.0 + g2 - 2.0 * g * mu).max(1e-4);
            phs[j * wf + i] = ph_num / den.powf(1.5);
            dirs[j * wf + i] = d;
        }
    }
    let xmap: Vec<f32> = (0..wf)
        .map(|i| (i as f32 + 0.5) * (ws as f32 / wf as f32) - 0.5)
        .collect();
    let ymap: Vec<f32> = (0..hf)
        .map(|j| (j as f32 + 0.5) * (hs as f32 / hf as f32) - 0.5)
        .collect();

    // ---- clump noise parameters
    let noise = noise_field();
    let t_anim = fno / shot.fps.max(1e-3);
    let wind = [-2.2 * t_anim, 1.1 * t_anim, -0.25 * t_anim];
    let cell = [
        haze.cell[0].max(1e-3),
        haze.cell[1].max(1e-3),
        haze.cell[2].max(1e-3),
    ];
    let hs_h = haze.hs.max(1e-3);
    let yrange = haze.y1 - haze.y0;
    let y_ok = yrange.abs() > 1e-6;
    let c = cam.loc;

    // ---- front-to-back accumulation: out[k] = [T, I_r, I_g, I_b]
    let mut out = vec![[0f32; 4]; df * hw];
    let mut state = vec![[0f32; 4]; hw]; // [tau, I_r, I_g, I_b] carried across slices
    let threads = rayon::current_num_threads().max(1);
    let band = (hf / (threads * 4)).clamp(1, 8);
    for k in 0..df {
        let depth_mid = near + (k as f32 + 0.5) * dz;
        let sz = (k as f32 + 0.5) * (ds as f32 / df as f32) - 0.5;
        let lo = k * hw;
        let (o_sl, s_sl) = (&mut out[lo..lo + hw], &mut state[..]);
        o_sl.par_chunks_mut(band * wf)
            .zip(s_sl.par_chunks_mut(band * wf))
            .enumerate()
            .for_each(|(bi, (os, ss))| {
                let j0 = bi * band;
                for (r, (o_row, s_row)) in os.chunks_mut(wf).zip(ss.chunks_mut(wf)).enumerate() {
                    let j = j0 + r;
                    let sy = ymap[j];
                    let row_base = j * wf;
                    for i in 0..wf {
                        let idx = row_base + i;
                        let d = dirs[idx];
                        let qx = c[0] + d[0] * depth_mid;
                        let qy = c[1] + d[1] * depth_mid;
                        let qz = c[2] + d[2] * depth_mid;
                        // density profile: height × bank × clumps
                        let r = haze.floor
                            + (1.0 - haze.floor) * (-((qz - haze.h0).max(0.0)) / hs_h).exp();
                        let b: f32 = if y_ok {
                            ((qy - haze.y0) / yrange).clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        let mut bank = haze.lo + (1.0 - haze.lo) * b * b * (3.0 - 2.0 * b);
                        if qx > haze.x_clear {
                            bank *= (1.0 - (qx - haze.x_clear) / 45.0).clamp(0.35, 1.0);
                        }
                        let n = sample_noise(
                            noise,
                            (qx + wind[0]) / cell[0],
                            (qy + wind[1]) / cell[1],
                            (qz + wind[2]) / cell[2],
                        );
                        let rho = haze.dens * r * bank * (1.0 + haze.noise * n).clamp(0.15, 3.0);
                        // in-scattered light of this slice: sun (visibility × phase) + sky
                        let sv = if sun_active {
                            sample3(&s_coarse, ds, hs, ws, sz, sy, xmap[i])
                        } else {
                            0.0
                        };
                        let sp = sv * phs[idx];
                        let mut st = s_row[i];
                        let t0 = (-st[0]).exp();
                        st[0] += rho * dz;
                        let wgt = rho * dz * t0;
                        st[1] += (sp * haze.sun[0] + haze.sky[0]) * wgt;
                        st[2] += (sp * haze.sun[1] + haze.sky[1]) * wgt;
                        st[3] += (sp * haze.sun[2] + haze.sky[2]) * wgt;
                        s_row[i] = st;
                        o_row[i] = [(-st[0]).exp(), st[1], st[2], st[3]];
                    }
                }
            });
    }

    // ---- smooth I and Tm over the image plane (σ = 1.4 froxels, like `atmos.py`)
    out.par_chunks_mut(hw)
        .for_each(|sl| blur2d_inplace4(sl, hf, wf, 1.4));

    // ---- composite every pixel with its own distance
    let inv_dz = 1.0 / dz;
    let kmax = (df - 1) as f32;
    let rows_chunk = 8usize;
    rgb.par_chunks_mut(rows_chunk * w)
        .zip(depth.par_chunks(rows_chunk * w))
        .enumerate()
        .for_each(|(ci, (rb, db))| {
            let y0 = ci * rows_chunk;
            let nrows = rb.len() / w;
            for ry in 0..nrows {
                let y = y0 + ry;
                let fy = (y as f32 + 0.5) * (hf as f32 / h as f32) - 0.5;
                for x in 0..w {
                    let mut dd = db[ry * w + x];
                    if !dd.is_finite() {
                        dd = 1e30;
                    }
                    let k = ((dd - near) * inv_dz - 1.0).clamp(-1.0, kmax);
                    let fade = (k + 1.0).clamp(0.0, 1.0);
                    if fade <= 0.0 {
                        continue;
                    }
                    let fx = (x as f32 + 0.5) * (wf as f32 / w as f32) - 0.5;
                    let v = sample3x4(&out, df, hf, wf, k.max(0.0), fy, fx);
                    let tr = 1.0 + (v[0] - 1.0) * fade;
                    let p = &mut rb[ry * w + x];
                    p[0] = p[0] * tr + v[1] * fade;
                    p[1] = p[1] * tr + v[2] * fade;
                    p[2] = p[2] * tr + v[3] * fade;
                }
            }
        });
}

// ================================================================== tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Mat4;
    use crate::mesh::Builder;
    use crate::project::Project;
    use crate::render::render;
    use crate::scene::Object;
    use std::sync::Arc;

    fn test_frame(w: usize, h: usize, depth: f32) -> Frame {
        let proj = Project::default();
        let cam = Camera::from_shot(&proj.shot, &proj, 1.0);
        Frame {
            w,
            h,
            rgb: vec![[0.25, 0.25, 0.25]; w * h],
            depth: vec![depth; w * h],
            cam,
            frame: 1.0,
        }
    }

    #[test]
    fn noise_field_is_standardised() {
        let f = noise_field();
        assert_eq!(f.len(), NOISE_N * NOISE_N * NOISE_N);
        let n = f.len() as f64;
        let mean = f.iter().map(|&v| v as f64).sum::<f64>() / n;
        let var = f.iter().map(|&v| (v as f64 - mean).powi(2)).sum::<f64>() / n;
        assert!(mean.abs() < 1e-3, "mean {mean}");
        assert!((var.sqrt() - 1.0).abs() < 1e-2, "std {}", var.sqrt());
        // wraps and is continuous
        assert!(
            (sample_noise(f, 1.0, 2.0, 3.0) - sample_noise(f, 65.0, 2.0 - 64.0, 3.0)).abs() < 1e-3
        );
        let a = sample_noise(f, 10.0, 10.0, 10.0);
        let b = sample_noise(f, 10.01, 10.0, 10.0);
        assert!(
            (a - b).abs() < 0.05,
            "clump noise should be smooth: {a} vs {b}"
        );
    }

    #[test]
    fn dens_zero_is_identity_and_near_depth_untouched() {
        let proj = Project::default();
        let scene = Scene::default();
        let maps = Maps::default();
        let mut f = test_frame(48, 20, 300.0);
        let before = f.rgb.clone();
        let mut hz = proj.look.haze;
        hz.dens = 0.0;
        apply(&mut f, &proj.shot, &hz, &scene, &proj, &maps);
        assert_eq!(f.rgb, before);
        // pixels nearer than `near` get no haze
        let mut f2 = test_frame(48, 20, 10.0);
        let before2 = f2.rgb.clone();
        apply(&mut f2, &proj.shot, &proj.look.haze, &scene, &proj, &maps);
        assert_eq!(f2.rgb, before2);
    }

    #[test]
    fn dusk_haze_still_uses_sky_term_without_sun() {
        let mut proj = Project::default();
        proj.shot.sun.elevation = -2.4;
        proj.shot.sun.strength = 0.5;
        proj.shot.sun.color = [1.0, 0.48, 0.24];
        proj.look.haze.sun = [0.0, 0.0, 0.0];
        proj.look.haze.sky = [0.08, 0.092, 0.17];
        let scene = Scene::default();
        let maps = Maps::default();
        let mut f = test_frame(64, 27, 1e5);
        let before = f.rgb.clone();
        apply(&mut f, &proj.shot, &proj.look.haze, &scene, &proj, &maps);
        let p0 = f.rgb[f.rgb.len() / 2];
        assert!(
            (p0[2] - before[0][2]).abs() > 0.01,
            "sky term must tint distant pixels: {p0:?} vs {:?}",
            before[0]
        );
        assert!(p0[2] > p0[0] + 0.01, "dusk haze is blue-violet: {p0:?}");
        assert!(p0.iter().all(|v| v.is_finite()));
        // a pixel just past `near` has barely any haze, a far pixel has much more
        let mut fnear = test_frame(64, 27, proj.look.haze.near + 20.0);
        apply(
            &mut fnear,
            &proj.shot,
            &proj.look.haze,
            &scene,
            &proj,
            &maps,
        );
        let q = fnear.rgb[fnear.rgb.len() / 2];
        let dq = (q[0] - 0.25).abs() + (q[1] - 0.25).abs() + (q[2] - 0.25).abs();
        let dp = (p0[0] - 0.25).abs() + (p0[1] - 0.25).abs() + (p0[2] - 0.25).abs();
        assert!(
            dq < dp * 0.2,
            "near pixel {q:?} should have much less haze than far pixel {p0:?}"
        );
    }

    #[test]
    fn sun_haze_adds_shafts_and_is_deterministic() {
        let proj = Project::default();
        let maps = Maps::default();
        // a wall casting a shadow on the +X side; sun toward -X (shadow_direction 0)
        let mut b = Builder::new("t");
        b.boxx([-3.0, -40.0, 0.0], [-2.0, 40.0, 60.0], "plain");
        let scene = Scene {
            objects: vec![Object {
                name: "wall".into(),
                mesh: Arc::new(b.build()),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        };
        let mut shot = proj.shot.clone();
        shot.sun.elevation = 30.0;
        shot.sun.shadow_direction = 0.0;
        let mut proj2 = proj.clone();
        proj2.shot = shot.clone();
        let mut hz = proj2.look.haze;
        hz.near = 5.0;
        hz.far = 400.0;
        hz.floor = 1.0;
        let mut f = test_frame(96, 40, 1e5);
        let before = f.rgb.clone();
        apply(&mut f, &shot, &hz, &scene, &proj2, &maps);
        assert!(
            f.rgb.iter().all(|p| p.iter().all(|v| v.is_finite())),
            "finite output"
        );
        // some pixels brighter (sunlit air), some darker than the sky-only level → shafts
        let lum = |p: [f32; 3]| p[0] + p[1] + p[2];
        let mx = f.rgb.iter().map(|&p| lum(p)).fold(0.0f32, f32::max);
        let mn = f.rgb.iter().map(|&p| lum(p)).fold(f32::MAX, f32::min);
        assert!(
            mx > mn * 1.2,
            "sunlit and shadowed air must differ: min {mn} max {mx}"
        );
        assert!(mx > lum(before[0]) * 1.05, "sun adds in-scatter");
        // deterministic
        let mut g = test_frame(96, 40, 1e5);
        apply(&mut g, &shot, &hz, &scene, &proj2, &maps);
        assert_eq!(f.rgb, g.rgb);
    }

    #[test]
    fn render_then_haze_end_to_end() {
        let mut b = Builder::new("t");
        b.boxx([-80.0, 0.0, -1.0], [80.0, 300.0, 0.0], "plain");
        b.boxx([-10.0, 120.0, 0.0], [10.0, 140.0, 40.0], "plain");
        let scene = Scene {
            objects: vec![Object {
                name: "c".into(),
                mesh: Arc::new(b.build()),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.5,
            }],
            errors: vec![],
        };
        let proj = Project::default();
        let maps = Maps::default();
        let mut fr = render(&scene, &proj.shot, &proj, &maps, 1.0, 64, 2, &|_| {});
        let before = fr.rgb.clone();
        apply(&mut fr, &proj.shot, &proj.look.haze, &scene, &proj, &maps);
        assert!(fr.rgb.iter().all(|p| p.iter().all(|v| v.is_finite())));
        assert!(
            fr.rgb
                .iter()
                .zip(before.iter())
                .any(|(a, b)| (a[0] - b[0]).abs() > 1e-3),
            "haze changes the frame"
        );
        // far pixels (block at y≈120..140 from y=-23 → ~150 m) get some haze
        let hit_far = fr.depth.iter().cloned().fold(0.0f32, f32::max);
        assert!(hit_far > 30.0);
    }
}
