//! Tileable lattice noise written for MapSynth: gradient noise, fBm, cellular (Worley).
//! Every function takes coordinates in "cells" and a `period` in cells so results tile.
use crate::rng::{hash2, hashf};

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn grad(ix: i32, iy: i32, p: i32, seed: u32, dx: f32, dy: f32) -> f32 {
    let h = hash2(ix.rem_euclid(p), iy.rem_euclid(p), seed);
    let a = (h >> 8) as f32 / (1u32 << 24) as f32 * std::f32::consts::TAU;
    a.cos() * dx + a.sin() * dy
}

/// Tileable gradient noise, roughly in [-1, 1], period `p` cells.
pub fn gnoise(x: f32, y: f32, p: i32, seed: u32) -> f32 {
    let x0 = x.floor();
    let y0 = y.floor();
    let (fx, fy) = (x - x0, y - y0);
    let (ix, iy) = (x0 as i32, y0 as i32);
    let u = fade(fx);
    let v = fade(fy);
    let a = grad(ix, iy, p, seed, fx, fy);
    let b = grad(ix + 1, iy, p, seed, fx - 1.0, fy);
    let c = grad(ix, iy + 1, p, seed, fx, fy - 1.0);
    let d = grad(ix + 1, iy + 1, p, seed, fx - 1.0, fy - 1.0);
    1.414 * (a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v)
}

/// Fractal sum of gradient noise over uv in [0,1). `base` = cells across the tile at octave 0,
/// `hurst` sets the roughness (amplitude falls as 2^-hurst per octave).
pub fn fbm(u: f32, v: f32, base: i32, octaves: u32, hurst: f32, seed: u32) -> f32 {
    let mut s = 0.0;
    let mut amp = 1.0;
    let mut norm = 0.0;
    let mut p = base;
    for o in 0..octaves {
        s += amp * gnoise(u * p as f32, v * p as f32, p, seed.wrapping_add(o * 7919));
        norm += amp;
        amp *= 2f32.powf(-hurst);
        p *= 2;
    }
    s / norm
}

/// Anisotropic fBm: `bx`, `by` cells across the tile in x and y (stretch features).
pub fn fbm_aniso(u: f32, v: f32, bx: i32, by: i32, octaves: u32, hurst: f32, seed: u32) -> f32 {
    let mut s = 0.0;
    let mut amp = 1.0;
    let mut norm = 0.0;
    let (mut px, mut py) = (bx, by);
    for o in 0..octaves {
        s += amp * gnoise_xy(u * px as f32, v * py as f32, px, py, seed.wrapping_add(o * 7919));
        norm += amp;
        amp *= 2f32.powf(-hurst);
        px *= 2;
        py *= 2;
    }
    s / norm
}

/// Gradient noise with separate periods in x and y.
pub fn gnoise_xy(x: f32, y: f32, px: i32, py: i32, seed: u32) -> f32 {
    let x0 = x.floor();
    let y0 = y.floor();
    let (fx, fy) = (x - x0, y - y0);
    let (ix, iy) = (x0 as i32, y0 as i32);
    let g = |gx: i32, gy: i32, dx: f32, dy: f32| {
        let h = hash2(gx.rem_euclid(px), gy.rem_euclid(py), seed);
        let a = (h >> 8) as f32 / (1u32 << 24) as f32 * std::f32::consts::TAU;
        a.cos() * dx + a.sin() * dy
    };
    let u = fade(fx);
    let v = fade(fy);
    let a = g(ix, iy, fx, fy);
    let b = g(ix + 1, iy, fx - 1.0, fy);
    let c = g(ix, iy + 1, fx, fy - 1.0);
    let d = g(ix + 1, iy + 1, fx - 1.0, fy - 1.0);
    1.414 * (a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v)
}

/// Result of a cellular lookup.
#[derive(Debug, Clone, Copy)]
pub struct Cell {
    /// Distance to the nearest feature point.
    pub f1: f32,
    /// Distance to the second nearest.
    pub f2: f32,
    /// Stable id of the nearest cell.
    pub id: u32,
    /// Offset from the nearest feature point to the sample (in cells).
    pub dx: f32,
    /// Offset y.
    pub dy: f32,
}

/// Tileable Worley noise with separate periods; `sx`, `sy` scale distances (anisotropy).
pub fn worley(x: f32, y: f32, px: i32, py: i32, sx: f32, sy: f32, jitter: f32, seed: u32) -> Cell {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let mut best = Cell { f1: f32::MAX, f2: f32::MAX, id: 0, dx: 0.0, dy: 0.0 };
    for j in -2..=2 {
        for i in -2..=2 {
            let cx = ix + i;
            let cy = iy + j;
            let (wx, wy) = (cx.rem_euclid(px), cy.rem_euclid(py));
            let fx = cx as f32 + 0.5 + jitter * (hashf(wx, wy, seed) - 0.5);
            let fy = cy as f32 + 0.5 + jitter * (hashf(wx, wy, seed ^ 0x5bd1) - 0.5);
            let dx = (x - fx) * sx;
            let dy = (y - fy) * sy;
            let d = (dx * dx + dy * dy).sqrt();
            if d < best.f1 {
                best.f2 = best.f1;
                best.f1 = d;
                best.id = hash2(wx, wy, seed ^ 0x1234);
                best.dx = dx;
                best.dy = dy;
            } else if d < best.f2 {
                best.f2 = d;
            }
        }
    }
    best
}

/// Smoothstep.
#[inline]
pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Linear interpolation.
#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Linear interpolation of colours.
#[inline]
pub fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}
