//! Shared helpers for the extra material ports (noise, Voronoi, colour ramps, HSV and Blender
//! mix/remap conventions used by `backdrop.py`, `people.py`, `signs.py`, `street.py`, `tower.py`,
//! `vehicles.py`, `r1_roof.py`, `r2.py`, `harbour.py` and `winter.py`).

use super::*;

/// Blender `MapRange` with `SMOOTHSTEP` interpolation and clamping (also handles `a > b`).
#[inline]
pub fn remap(x: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    if (b - a).abs() < 1e-9 {
        return if x >= a { d } else { c };
    }
    c + (d - c) * smoothstep(a, b, x)
}

#[inline]
pub fn clamp01(x: f32) -> f32 {
    if x.is_nan() {
        0.0
    } else {
        x.clamp(0.0, 1.0)
    }
}

/// Scalar colour ramp with linear interpolation (like `ShaderNodeValToRGB` for grey stops).
pub fn ramp1(t: f32, stops: &[(f32, f32)]) -> f32 {
    let t = clamp01(t);
    if stops.is_empty() {
        return 0.0;
    }
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let (p0, v0) = w[0];
        let (p1, v1) = w[1];
        if t <= p1 {
            let k = ((t - p0) / (p1 - p0).max(1e-9)).clamp(0.0, 1.0);
            return v0 + (v1 - v0) * k;
        }
    }
    stops[stops.len() - 1].1
}

/// Colour ramp with CONSTANT interpolation (`backdrop.py` blinds, awnings; `tower.py` blinds).
pub fn ramp_step(t: f32, stops: &[(f32, C)]) -> C {
    if stops.is_empty() {
        return [0.0; 3];
    }
    let t = if t.is_nan() { 0.0 } else { t };
    let mut col = stops[0].1;
    for &(p, c) in stops {
        if t >= p {
            col = c;
        } else {
            break;
        }
    }
    col
}

/// Blender Mix node MULTIPLY with factor `f`: `a*(1-f + f*b)`.
#[inline]
pub fn mulmix_f(a: C, b: C, f: f32) -> C {
    mulmix(a, b, clamp01(f))
}

/// Blender Mix node MULTIPLY with factor 1: `a*b`.
#[inline]
pub fn mul_col(a: C, b: C) -> C {
    cmul(a, b)
}

fn overlay_channel(a: f32, b: f32) -> f32 {
    let a = clamp01(a);
    let b = clamp01(b);
    if a < 0.5 {
        2.0 * a * b
    } else {
        1.0 - 2.0 * (1.0 - a) * (1.0 - b)
    }
}

#[inline]
pub fn overlay(a: C, b: C) -> C {
    [
        overlay_channel(a[0], b[0]),
        overlay_channel(a[1], b[1]),
        overlay_channel(a[2], b[2]),
    ]
}

/// `g.mix(f, base, blend, 'OVERLAY')`.
#[inline]
pub fn blend_overlay(base: C, top: C, f: f32) -> C {
    mixc(base, overlay(base, top), clamp01(f))
}

#[inline]
pub fn lum(c: C) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

pub fn rgb_to_hsv(c: C) -> (f32, f32, f32) {
    let (r, g, b) = (c[0], c[1], c[2]);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let mut h = if d < 1e-7 {
        0.0
    } else if mx == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h /= 6.0;
    let s = if mx > 1e-7 { d / mx } else { 0.0 };
    (h, s, mx)
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> C {
    let h = frac(h);
    let s = clamp01(s);
    let v = v.max(0.0);
    let h6 = h * 6.0;
    let i = h6.floor();
    let f = h6 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match (i as i32).rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// Blender `ShaderNodeHueSaturation`: `hue` is the 0..1 Hue input (0.5 = no shift).
pub fn hsv_adj(c: C, hue: f32, sat_k: f32, val: f32) -> C {
    let (h, s, v) = rgb_to_hsv(c);
    let hh = frac(h + (hue - 0.5));
    let out = hsv_to_rgb(hh, s * sat_k, v * val);
    [clamp01(out[0]), clamp01(out[1]), clamp01(out[2])]
}

/// Blender Noise Texture stand-in: 3-D value-noise fbm; `p` is the vector, `scale` the Noise
/// Scale, `detail` the octave count, `rough` the lacunarity falloff and `seed` the decorrelation.
#[inline]
pub fn noise(p: V3, scale: f32, detail: f32, rough: f32, seed: f32) -> f32 {
    bnoise(
        p,
        scale,
        detail.max(1.0).round().max(1.0) as u32,
        rough,
        seed,
    )
}

#[inline]
pub fn noise_s(
    p: V3,
    sx: f32,
    sy: f32,
    sz: f32,
    scale: f32,
    detail: f32,
    rough: f32,
    seed: f32,
) -> f32 {
    noise(
        [p[0] * sx, p[1] * sy, p[2] * sz],
        scale,
        detail,
        rough,
        seed,
    )
}

#[inline]
pub fn noise2(uv: [f32; 2], scale: f32, detail: f32, rough: f32, seed: f32) -> f32 {
    noise([uv[0], uv[1], 0.0], scale, detail, rough, seed)
}

/// White Noise 3D keyed on continuous inputs (hashes 12-bit quantised coordinates so values in
/// 0..1 vary instead of collapsing to one lattice cell). Returns `(value, colour)`.
pub fn white_cont(x: f32, y: f32, z: f32) -> (f32, C) {
    let v = hash3(x * 4099.0 + 1.7, y * 4093.0 + 5.3, z * 4099.0 + 9.1);
    let c = [
        hash3(x * 4099.0 + 13.7, y * 4093.0 + 5.3, z * 4099.0 + 31.1),
        hash3(x * 4099.0 + 43.9, y * 4093.0 + 11.1, z * 4099.0 + 7.3),
        hash3(x * 4099.0 + 71.3, y * 4093.0 + 23.9, z * 4099.0 + 3.7),
    ];
    (v, c)
}

/// White Noise 3D at integer-ish cell coordinates (`g.white(cell)` in `base.py`).
#[inline]
pub fn white_cell(x: f32, y: f32, z: f32) -> (f32, C) {
    white3(x, y, z)
}

/// 1-D white noise (`TexWhiteNoise` 1D in `tower_concrete`).
#[inline]
pub fn white1(x: f32) -> f32 {
    hash1x(x)
}

pub struct Voro {
    pub f1: f32,
    pub edge: f32,
    pub color: C,
}

/// 3-D Voronoi (F1 distance, F2-F1 edge distance, per-cell random colour).
pub fn voro3(p: V3, scale: f32, seed: f32, jitter: f32, cheby: bool) -> Voro {
    let q = [p[0] * scale, p[1] * scale, p[2] * scale];
    let (ix, iy, iz) = (
        q[0].floor() as i32,
        q[1].floor() as i32,
        q[2].floor() as i32,
    );
    let mut f1 = 1e9f32;
    let mut f2 = 1e9f32;
    let mut best = [0.5, 0.5, 0.5];
    let so = [seed * 17.3, -seed * 13.7, seed * 7.1];
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let cx = ix + dx;
                let cy = iy + dy;
                let cz = iz + dz;
                let (_, col) = white_cont(cx as f32 + so[0], cy as f32 + so[1], cz as f32 + so[2]);
                let px = cx as f32 + 0.5 + (col[0] - 0.5) * jitter - q[0];
                let py = cy as f32 + 0.5 + (col[1] - 0.5) * jitter - q[1];
                let pz = cz as f32 + 0.5 + (col[2] - 0.5) * jitter - q[2];
                let d = if cheby {
                    px.abs().max(py.abs()).max(pz.abs())
                } else {
                    (px * px + py * py + pz * pz).sqrt()
                };
                if d < f1 {
                    f2 = f1;
                    f1 = d;
                    best = col;
                } else if d < f2 {
                    f2 = d;
                }
            }
        }
    }
    Voro {
        f1,
        edge: (f2 - f1).max(0.0),
        color: best,
    }
}

/// 2-D Voronoi on `(u, v)` (same semantics as [`voro3`]).
pub fn voro2(uv: [f32; 2], scale: f32, seed: f32, jitter: f32, cheby: bool) -> Voro {
    let q = [uv[0] * scale, uv[1] * scale];
    let (ix, iy) = (q[0].floor() as i32, q[1].floor() as i32);
    let mut f1 = 1e9f32;
    let mut f2 = 1e9f32;
    let mut best = [0.5, 0.5, 0.5];
    let so = [seed * 17.3, -seed * 13.7];
    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx = ix + dx;
            let cy = iy + dy;
            let (_, col) = white_cont(cx as f32 + so[0], cy as f32 + so[1], seed + 0.37);
            let px = cx as f32 + 0.5 + (col[0] - 0.5) * jitter - q[0];
            let py = cy as f32 + 0.5 + (col[1] - 0.5) * jitter - q[1];
            let d = if cheby {
                px.abs().max(py.abs())
            } else {
                (px * px + py * py).sqrt()
            };
            if d < f1 {
                f2 = f1;
                f1 = d;
                best = col;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    Voro {
        f1,
        edge: (f2 - f1).max(0.0),
        color: best,
    }
}

/// Blender `ShaderNodeTexChecker` factor (alternating 0/1 cells).
#[inline]
pub fn checker(u: f32, v: f32) -> f32 {
    let s = u.floor() as i64 + v.floor() as i64;
    if s.rem_euclid(2) == 0 {
        0.0
    } else {
        1.0
    }
}

/// Base palette picker keyed on a deterministic hash (crowd fallback / vehicle paint fallback).
pub fn pick_palette(key: f32, pal: &[C]) -> C {
    if pal.is_empty() {
        return [0.5, 0.5, 0.5];
    }
    let i = ((frac(key) * pal.len() as f32).floor() as usize).min(pal.len() - 1);
    pal[i]
}
