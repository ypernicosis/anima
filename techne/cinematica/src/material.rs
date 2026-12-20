//! Procedural material library — port of the kit's `lib/mats/base.py` (49 base materials) and the
//! roof-kit materials of `lib/mats/kit_roof.py` (13 `kit_*`). A material is a pure function of the
//! shading point: no textures with colour, no photographs; maps carry tone/height/mask and the
//! shader builds the colour (ramps, grime, run-off, per-part random `rnd`, world-anchored breakup).
//!
//! OWNER: artista SUPERFÍCIES. Keep `ShadeCtx`, `Shade`, `shade`, `has`, `names` as they are;
//! add the private helpers each ported material needs.
//!
//! Port notes (what changed relative to the Blender node graphs):
//! - The Python `F`/`G` node DSL becomes straight-line Rust over `f32`/`[f32;3]`; `ramp` is linear,
//!   `mix` clamps its factor, `fmix` likewise, all exactly like the nodes used by the kit.
//! - `g.r = frac(rnd + ObjectRandom * 7.317)`; `g.rr(k) = frac(r*(37.17 + 29.31k) + .137k)`.
//! - `bump` carries the height signal (the Height socket value, dimensionless ~0..1) and `bump_s`
//!   carries `strength * distance` in metres (the depth of the relief the renderer tilts by).
//!   Materials without a Bump node return `bump_s = 0`.
//! - `spec` is 1.0 on metals/glass/manhole and 0.5 (the kit's default) on the others.
//! - `alpha` (extra field, default 1.0) is only lowered by the two decal materials `kit_puddle`
//!   and `kit_stain`; the kit got that from the BSDF Alpha socket.
//! - GLASS: the kit tags every glass polygon with a `pane` corner attribute (pane-local u, v, size,
//!   hash) and traces the fake room from the view direction (`Incoming`). `ShadeCtx` has neither a
//!   pane attribute nor a view vector, so:
//!   * `glass_window`: in the city kit every window is a stamped face with local UVs
//!     (x ∈ −0.6..0.6, z ∈ 0.1..1.8 for the 1.2 × 1.7 m windows) and its own `rnd`; the whole
//!     face is one pane, (u, v) are normalized to that window box and the pane hash comes from
//!     `rnd`, exactly the role the kit gives the pane hash (blinds, curtains, room, lit state).
//!   * `glass_tower` / `glass_curtain`: curtain-wall boxes carry world-space box UVs and one rnd
//!     per face, so a pane is a cell of a fixed floor grid (1.65/1.6 m × 3.6 m) whose hash mixes
//!     the cell index with `rnd` — neighbouring panes differ in blinds, colour and lit state.
//!   * `glass_skylight`: dirty bottom edge every 1.2 m of UV-v.
//!   The room behind the glass is laid out from the pane coordinates (floor at the bottom,
//!   ceiling lights at the top, furniture blocks, shelf pattern) with a depth falloff instead of
//!   true parallax; pane bow/tilt is omitted. Glass returns `spec = 1.0` (the renderer uses it as
//!   reflection weight) and HDR warm emission `emit * emit_s` on lit panes.
//! - `kit_cedar`, `kit_cedar_roof`: the kit's `_tinted` adds an object-space rain streak; we use
//!   the world position as a stand-in for object coordinates.
//! - `kit_*` noise uses `math::noise3` fbm (3-D value noise); the Blender Noise Texture's
//!   `Distortion` input (tarps) is ignored.
//! - BRICKS: the kit fades brick relief to the mean tone on grazing walls using the view vector
//!   (`Incoming`); not available here, so `near = 1` (always head-on).

use crate::math::*;
use crate::texture::{tile as map_tile, Maps};
use std::path::Path;

/// Everything a material may read at one shading point.
pub struct ShadeCtx<'a> {
    /// the part's own UV in metres (box-mapped: walls run v up)
    pub uv: [f32; 2],
    /// world position in metres
    pub pos: V3,
    /// geometric normal (world)
    pub normal: V3,
    /// per-part random 0..1 (`rnd` attribute of the face)
    pub rnd: f32,
    /// per-object random 0..1 (instances differ even when they share a mesh); added as rnd + obj*7.317
    pub obj_rnd: f32,
    /// true on horizontal faces (world-anchored patterns switch to x,y there)
    pub flat: bool,
    pub maps: &'a Maps,
}

/// What a material returns at one point.
#[derive(Clone, Copy, Debug)]
pub struct Shade {
    pub col: [f32; 3],
    pub rough: f32,
    pub metal: f32,
    /// emission colour and strength (HDR, scene-linear)
    pub emit: [f32; 3],
    pub emit_s: f32,
    /// height signal for bump (Height socket value, ~0..1; 0 = flat) and the effective relief depth
    /// in metres (`strength * distance` of the kit's Bump node; 0 = no bump)
    pub bump: f32,
    pub bump_s: f32,
    /// reflection weight (1.0 for metals/glass; 0.5 default for dielectric surfaces)
    pub spec: f32,
    /// opacity 0..1; only the decal materials `kit_puddle` / `kit_stain` return less than 1
    pub alpha: f32,
}

impl Default for Shade {
    fn default() -> Self {
        Shade { col: [0.18, 0.18, 0.18], rough: 0.6, metal: 0.0, emit: [0.0; 3], emit_s: 0.0, bump: 0.0, bump_s: 0.0, spec: 0.5, alpha: 1.0 }
    }
}

/// Material names the library knows: the kit's 49 base names + the 13 roof-kit `kit_*` families.
pub const BUILTIN: &[&str] = &[
    "brick_tan", "brick_brown", "brick_red", "brick_grey", "limestone", "terracotta", "concrete_clean", "concrete_dirty", "concrete_fin", "curb_stone",
    "stucco_white_dirty", "stucco_grey", "stucco_cream", "roof_silver", "roof_tar", "roof_membrane_grey", "roof_gravel", "soil",
    "metal_galv", "metal_galv_dirty", "metal_alu", "metal_white", "metal_grey", "metal_dark", "metal_black", "metal_rust", "metal_rust_dark", "metal_louvre_dark", "metal_green", "paint_yellow",
    "wood_tank", "wood_tank_roof", "wood_plank", "rubber_black", "plastic_white", "glass_window", "glass_tower", "glass_curtain", "glass_skylight", "interior_dark",
    "asphalt", "asphalt_patch", "paint_white_worn", "paint_yellow_worn", "paint_red", "paint_blue", "concrete_sidewalk", "pavers_brick", "manhole",
    // roof-kit materials (`lib/mats/kit_roof.py`); the kit's props reference them by these names
    "kit_radome", "kit_insul", "kit_tarp_blue", "kit_tarp_green", "kit_tarp_grey", "kit_cardboard", "kit_leaf", "kit_paper", "kit_puddle", "kit_stain", "kit_cedar", "kit_cedar_roof", "kit_board",
];

pub fn names() -> &'static [&'static str] {
    BUILTIN
}
pub fn has(name: &str) -> bool {
    BUILTIN.contains(&name)
}

// =================================================================================================
// scalar / colour helpers (the Math and Mix nodes of the kit)
// =================================================================================================
type C = [f32; 3];

#[inline]
fn ss(x: f32, a: f32, b: f32) -> f32 {
    smoothstep(a, b, x)
}
/// Float mix node (clamp factor, like Blender's Mix node default).
#[inline]
fn fmix(a: f32, b: f32, t: f32) -> f32 {
    let t = sat(t);
    a + (b - a) * t
}
#[inline]
fn scale3(a: C, s: f32) -> C {
    [a[0] * s, a[1] * s, a[2] * s]
}
/// Element-wise product (colour MULTIPLY mix with factor 1).
#[inline]
fn cmul(a: C, b: C) -> C {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}
/// Colour mix with blend type MULTIPLY and factor `t`: `a*(1-t) + a*b*t`.
#[inline]
fn mulmix(a: C, b: C, t: f32) -> C {
    let t = sat(t);
    [a[0] * (1.0 - t + b[0] * t), a[1] * (1.0 - t + b[1] * t), a[2] * (1.0 - t + b[2] * t)]
}
/// Colour ramp with LINEAR interpolation and clamped input (`ShaderNodeValToRGB`).
fn ramp(t: f32, stops: &[(f32, C)]) -> C {
    if stops.is_empty() {
        return [0.0; 3];
    }
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let (p0, c0) = w[0];
        let (p1, c1) = w[1];
        if t <= p1 {
            let k = ((t - p0) / (p1 - p0).max(1e-9)).clamp(0.0, 1.0);
            return lerp3(c0, c1, k);
        }
    }
    stops[stops.len() - 1].1
}

/// Blender White Noise (3-D): value in [0,1) and three independent colour channels.
#[inline]
fn white3(x: f32, y: f32, z: f32) -> (f32, C) {
    let v = hash3(x, y, z);
    let c = [hash3(x + 13.7, y + 5.3, z + 31.1), hash3(x + 43.9, y + 11.1, z + 7.3), hash3(x + 71.3, y + 23.9, z + 3.7)];
    (v, c)
}

/// A material under construction: the shading point, the combined random `r` and cached `wuv`.
struct G<'a> {
    c: &'a ShadeCtx<'a>,
    /// `frac(rnd + obj_rnd * 7.317)` — per part AND per instance
    r: f32,
    /// world metres: `(x*.83 + y*1.07, z)` on walls, `(x, y)` on flat faces
    wuv: [f32; 2],
    /// 1 on horizontal faces
    flat: f32,
}

impl<'a> G<'a> {
    fn new(c: &'a ShadeCtx<'a>) -> G<'a> {
        let r = frac(c.rnd + c.obj_rnd * 7.317);
        let (x, y, z) = (c.pos[0], c.pos[1], c.pos[2]);
        let f = if c.flat { 1.0 } else { 0.0 };
        let wuv = [fmix(x * 0.83 + y * 1.07, x, f), fmix(z, y, f)];
        G { c, r, wuv, flat: f }
    }
    /// derived per-part random `rr(k)`
    #[inline]
    fn rr(&self, k: f32) -> f32 {
        frac(self.r * (37.17 + 29.31 * k) + 0.137 * k)
    }
    /// `g.img`: sample a shared map at `v` metres.
    #[inline]
    fn img(&self, name: &str, v: [f32; 2], tile_m: f32, aspect: f32, shift: [f32; 2], rot: f32) -> C {
        self.c.maps.lookup(name, v, tile_m, aspect, shift, rot)
    }
    /// `g.grime(tile, vec=None, shift)`: big soft patches rotated per tile size (never repeats).
    #[inline]
    fn grime(&self, tile_m: f32, v: Option<[f32; 2]>, shift: [f32; 2]) -> C {
        self.img("grime", v.unwrap_or(self.wuv), tile_m, 1.0, shift, 0.4 + tile_m * 2.399)
    }
    /// `g.streak(tile=8, vec=None)`: run-off masks, zero on flat faces.
    #[inline]
    fn streak(&self, tile_m: f32, v: Option<[f32; 2]>) -> C {
        let a = self.img("streaks", v.unwrap_or(self.wuv), tile_m, 0.5, [0.0, 0.0], 0.0);
        let w = 1.0 - self.flat;
        [a[0] * w, a[1] * w, a[2] * w]
    }
    /// `g.scatter(tile, step)`: world metres with every tile-sized cell shifted by whole steps.
    fn scatter(&self, tile_m: f32, step: f32) -> [f32; 2] {
        let (x, y) = (self.wuv[0], self.wuv[1]);
        let xa = (x / tile_m + 0.0003).floor();
        let ya = (y / tile_m + 0.0003).floor();
        let (_, col) = white3(xa, ya, 2.0);
        let n = 64.0f32;
        [x + (col[0] * n).floor() * step, y + (col[1] * n).floor() * step]
    }
    /// `g.uvr(du, dv, nu, nv)`: UV shifted per part by whole modules.
    fn uvr(&self, du: f32, dv: f32, nu: f32, nv: f32) -> [f32; 2] {
        [self.c.uv[0] + (self.r * nu).floor() * du, self.c.uv[1] + (self.rr(1.0) * nv).floor() * dv]
    }
    /// `metal_uv(g)`: `uv + (r*13.7, rr(2)*9.1)` (not whole modules, like the kit).
    fn metal_uv(&self) -> [f32; 2] {
        [self.c.uv[0] + self.r * 13.7, self.c.uv[1] + self.rr(2.0) * 9.1]
    }
}

/// Finish a shaded point (`G.done`).
#[inline]
fn mk(col: C, rough: f32, metal: f32, bump: f32, bump_s: f32, spec: f32) -> Shade {
    Shade { col, rough, metal, bump, bump_s, spec, ..Shade::default() }
}

const RUST: C = [0.17, 0.066, 0.026];
const SOOT: C = [0.030, 0.029, 0.030];

// =================================================================================================
// masonry
// =================================================================================================
const BRICK_TAN: &[(f32, C)] = &[(0.0, [0.085, 0.041, 0.019]), (0.30, [0.212, 0.108, 0.048]), (0.55, [0.310, 0.168, 0.076]), (0.80, [0.395, 0.236, 0.118]), (1.0, [0.49, 0.330, 0.188])];
const BRICK_BROWN: &[(f32, C)] = &[(0.0, [0.045, 0.028, 0.021]), (0.30, [0.110, 0.064, 0.043]), (0.55, [0.170, 0.100, 0.066]), (0.80, [0.245, 0.155, 0.105]), (1.0, [0.34, 0.24, 0.17])];
const BRICK_RED: &[(f32, C)] = &[(0.0, [0.060, 0.022, 0.016]), (0.30, [0.175, 0.060, 0.038]), (0.55, [0.255, 0.092, 0.058]), (0.80, [0.330, 0.145, 0.095]), (1.0, [0.40, 0.22, 0.16])];
const BRICK_GREY: &[(f32, C)] = &[(0.0, [0.060, 0.058, 0.057]), (0.30, [0.150, 0.143, 0.136]), (0.55, [0.220, 0.210, 0.198]), (0.80, [0.300, 0.288, 0.272]), (1.0, [0.40, 0.385, 0.36])];

/// Shared ageing for vertical masonry: macro tone, soot clouds, run-off, rust trails, lime bloom,
/// street splash zone. Returns `(colour, dirt)`.
fn weather(g: &G, mut col: C, soot: f32, rust: f32, pale: f32, base: bool) -> (C, f32) {
    let a = g.grime(23.0, None, [0.0, 0.0]);
    let b = g.grime(6.3, None, [0.37, 0.11]);
    let s = g.streak(8.0, None);
    let mut d = (ss(b[1], 0.50, 0.86) * 0.55 + ss(a[1], 0.46, 0.80) * 0.5 + s[0] * 0.75) * soot;
    if base {
        d += (1.0 - ss(g.c.pos[2], 0.0, 5.0)) * 0.25 * (1.0 - g.flat);
    }
    col = mixc(col, mixc(col, SOOT, 0.72), sat(d));
    col = scale3(col, a[0] * 0.62 + 0.69);
    if pale > 0.0 {
        col = mixc(col, [0.52, 0.49, 0.44], ss(a[2] * 0.3 + b[0], 0.80, 1.05) * pale + ss(s[2], 0.45, 1.0) * pale * 0.45);
    }
    if rust > 0.0 {
        col = mixc(col, RUST, s[1] * rust);
    }
    (col, d)
}

fn m_bricks(name: &str, g: &G) -> Shade {
    let (stops, mortar, soot): (&[(f32, C)], C, f32) = match name {
        "brick_tan" => (BRICK_TAN, [0.275, 0.208, 0.140], 0.50),
        "brick_brown" => (BRICK_BROWN, [0.24, 0.21, 0.175], 0.60),
        "brick_red" => (BRICK_RED, [0.32, 0.28, 0.235], 0.55),
        _ => (BRICK_GREY, [0.27, 0.26, 0.245], 0.55),
    };
    let m = g.img("brick", g.uvr(0.2, 0.52, 26.0, 10.0), map_tile("brick"), 1.0, [0.0, 0.0], 0.0);
    let (mut rr, h, b) = (m[0], m[1], m[2]);
    // view-angle fade on grazing walls needs the view vector (not in ShadeCtx): always head-on
    let near = 1.0f32;
    if name == "brick_tan" {
        rr = rr.max(0.36);
    }
    rr = fmix(0.52, rr, near * 0.8 + 0.2);
    let tone = rr + (g.r - 0.5) * 0.12 + (g.grime(11.0, None, [0.6, 0.2])[0] - 0.5) * 0.22;
    let col = mixc(scale3(mortar, rr * 0.9 + 0.5), ramp(tone, stops), b);
    let (col, d) = weather(g, col, soot, 0.30, 0.16, true);
    mk(col, 0.84 + d * 0.1 - b * 0.04, 0.0, h, 0.011 * (near * 0.8 + 0.2), 0.5)
}

fn m_stone(name: &str, g: &G) -> Shade {
    let m = g.img("limestone", g.uvr(1.2, 0.6, 3.0, 6.0), map_tile("limestone"), 1.0, [0.0, 0.0], 0.0);
    let tone = m[0] + (g.r - 0.5) * 0.10;
    let mut col = if name == "limestone" {
        ramp(tone, &[(0.0, [0.13, 0.118, 0.100]), (0.4, [0.33, 0.30, 0.255]), (0.62, [0.46, 0.425, 0.365]), (1.0, [0.60, 0.57, 0.51])])
    } else {
        ramp(tone, &[(0.0, [0.12, 0.070, 0.045]), (0.4, [0.33, 0.215, 0.145]), (0.62, [0.45, 0.315, 0.22]), (1.0, [0.58, 0.45, 0.34])])
    };
    col = mixc(col, [0.055, 0.052, 0.050], m[2] * 0.55);
    let (col, d) = weather(g, col, 0.62, 0.28, 0.10, true);
    mk(col, (if name == "limestone" { 0.72 } else { 0.5 }) + d * 0.2, 0.0, m[1], 0.007, 0.5)
}

fn m_concretes(name: &str, g: &G) -> Shade {
    let v = [g.c.uv[0] + (g.r * 20.0).floor() * 0.15, g.c.uv[1] + g.rr(1.0) * 3.0];
    let m = g.img("concrete", v, map_tile("concrete"), 1.0, [0.0, 0.0], 0.0);
    let (lo, midc, hi, soot, rust): (C, C, C, f32, f32) = match name {
        "concrete_clean" => ([0.16, 0.155, 0.146], [0.335, 0.325, 0.302], [0.47, 0.46, 0.435], 0.28, 0.10),
        "concrete_dirty" => ([0.065, 0.062, 0.058], [0.185, 0.177, 0.162], [0.31, 0.30, 0.28], 0.85, 0.35),
        "concrete_fin" => ([0.085, 0.078, 0.068], [0.200, 0.180, 0.153], [0.295, 0.270, 0.234], 0.55, 0.14),
        _ => ([0.09, 0.09, 0.088], [0.22, 0.216, 0.205], [0.35, 0.345, 0.33], 0.45, 0.05),
    };
    let mut col = ramp(m[0] + (g.r - 0.5) * 0.12, &[(0.1, lo), (0.55, midc), (0.95, hi)]);
    col = mixc(col, scale3(col, 0.42), m[2] * if name != "concrete_clean" { 0.75 } else { 0.45 });
    let (mut col, d) = weather(g, col, soot, rust, 0.12, name != "curb_stone");
    if name == "curb_stone" {
        col = mixc(col, [0.03, 0.03, 0.032], ss(g.grime(1.7, None, [0.0, 0.0])[1], 0.50, 0.75) * 0.6);
    }
    mk(col, 0.80 + d * 0.1 - m[2] * 0.05, 0.0, m[1], 0.006, 0.5)
}

fn m_stuccos(name: &str, g: &G) -> Shade {
    let v = [g.c.uv[0] + g.r * 6.0, g.c.uv[1] + g.rr(1.0) * 6.0];
    let m = g.img("stucco", v, map_tile("stucco"), 1.0, [0.0, 0.0], 0.0);
    let (lo, midc, hi, under): (C, C, C, C) = match name {
        "stucco_white_dirty" => ([0.27, 0.252, 0.225], [0.56, 0.528, 0.470], [0.74, 0.705, 0.640], [0.25, 0.212, 0.170]),
        "stucco_grey" => ([0.085, 0.086, 0.087], [0.20, 0.20, 0.197], [0.31, 0.31, 0.305], [0.13, 0.118, 0.105]),
        _ => ([0.18, 0.150, 0.105], [0.385, 0.325, 0.238], [0.53, 0.47, 0.365], [0.21, 0.17, 0.13]),
    };
    let grey = name == "stucco_grey";
    let t = (if grey { fmix(0.55, m[0], 0.6) } else { m[0] }) + (g.r - 0.5) * 0.10;
    let mut col = ramp(t, &[(0.15, lo), (0.55, midc), (0.95, hi)]);
    let a = g.grime(14.0, None, [0.2, 0.7]);
    col = mixc(col, under, if grey { m[2] * ss(a[1], 0.62, 0.92) * 0.45 } else { m[2] * 0.85 });
    let b = g.grime(3.9, None, [0.0, 0.0]);
    let s = g.streak(8.0, None);
    let s2 = g.streak(19.0, None);
    let leak = g.img("grime", [g.wuv[0], g.wuv[1] * 0.12], 9.0, 1.0, [0.21, 0.4], 0.4 + 9.0 * 2.399);
    let gate = ss(a[0] * 0.6 + leak[1] * 0.9, 0.62, 0.92);
    let blots = if grey { ss(a[1], 0.38, 0.95) * 0.22 + ss(b[1], 0.42, 0.95) * 0.08 } else { ss(a[1], 0.50, 0.78) * 0.40 + ss(b[1], 0.55, 0.80) * 0.22 };
    let stain = sat(blots + (s[0] * 0.85 + s2[0] * 0.80) * (if grey { 1.25 } else { 1.0 }) * (gate * 1.15 + 0.16) + gate * 0.38);
    col = mixc(col, mixc(col, [0.060, 0.062, 0.070], 0.82), stain * 0.95);
    let ru = sat(s[1] * 0.9 + s2[1] * 0.8 + ss(b[2], 0.62, 0.9) * ss(a[0], 0.58, 0.75) * 0.5);
    col = mixc(col, [0.27, 0.135, 0.065], ru * 0.62);
    let pale = (if grey { ss(a[0], 0.50, 1.0) * 0.07 } else { ss(a[0], 0.66, 0.80) * 0.3 }) + ss(s[2], 0.5, 1.0) * 0.12;
    col = mixc(col, [0.72, 0.71, 0.69], pale);
    col = scale3(col, g.grime(31.0, None, [0.0, 0.0])[0] * 0.5 + 0.75);
    mk(col, 0.80 + stain * 0.1, 0.0, m[1], 0.012, 0.5)
}

// =================================================================================================
// roofs
// =================================================================================================
fn m_roofs(name: &str, g: &G) -> Shade {
    let w = g.scatter(10.0, 1.0);
    let m = g.img("roof", w, 10.0, 1.0, [0.0, 0.0], 0.0);
    let a = g.grime(27.0, None, [0.0, 0.0]);
    let b = g.grime(5.1, None, [0.31, 0.77]);
    let c = g.grime(1.3, None, [0.0, 0.0]);
    let big = g.grime(58.0, None, [0.12, 0.45]);
    let field = ss(a[1] * 0.55 + big[0] * 0.75 - 0.65 + b[1] * 0.35, -0.02, 0.36);
    let (rr, h, bm) = (m[0], m[1], m[2]);
    let (col, ro, me) = if name == "roof_silver" {
        let mut col = ramp(rr + (a[0] - 0.5) * 0.45, &[(0.20, [0.066, 0.068, 0.071]), (0.42, [0.160, 0.160, 0.159]), (0.60, [0.272, 0.268, 0.258]), (0.90, [0.47, 0.463, 0.447])]);
        let dirt = sat(bm * (field * 0.62 + 0.42) + field * 0.62 * (1.5 - rr) + ss(b[1], 0.54, 0.72) * (field * 0.30 + 0.12));
        col = mixc(col, ramp(c[1], &[(0.3, [0.036, 0.037, 0.039]), (0.7, [0.098, 0.092, 0.082])]), dirt * 0.80);
        col = mixc(col, [0.17, 0.105, 0.062], ss(b[0], 0.66, 0.84) * 0.30);
        (col, 0.50 + dirt * 0.35, (1.0 - dirt) * 0.15)
    } else if name == "roof_tar" {
        let mut col = ramp(rr + (a[0] - 0.5) * 0.3, &[(0.15, [0.018, 0.018, 0.020]), (0.5, [0.050, 0.050, 0.053]), (0.95, [0.115, 0.112, 0.108])]);
        col = mixc(col, [0.155, 0.147, 0.132], sat(field * 0.45 + ss(b[1], 0.50, 0.80) * 0.35 + ss(c[2], 0.6, 0.9) * 0.2));
        col = mixc(col, [0.010, 0.010, 0.011], bm * 0.7);
        (col, 0.62 + rr * 0.3 - bm * 0.28, 0.0)
    } else {
        let mut col = ramp(rr + (a[0] - 0.5) * 0.3, &[(0.15, [0.062, 0.064, 0.067]), (0.5, [0.140, 0.143, 0.146]), (0.95, [0.26, 0.262, 0.262])]);
        let dirt = sat(bm * 0.85 + field * 0.62 + ss(b[1], 0.52, 0.75) * 0.35);
        col = mixc(col, ramp(c[1], &[(0.3, [0.020, 0.021, 0.023]), (0.7, [0.060, 0.056, 0.050])]), dirt * 0.8);
        (col, 0.66 + dirt * 0.2, 0.0)
    };
    mk(col, ro, me, h, 0.016, if me > 0.0 { 1.0 } else { 0.5 })
}

fn m_gravels(name: &str, g: &G) -> Shade {
    let w = g.wuv;
    let m = g.img("gravel", w, map_tile("gravel"), 1.0, [0.0, 0.0], 0.0);
    let a = g.grime(19.0, None, [0.0, 0.0]);
    let b = g.grime(4.3, None, [0.0, 0.0]);
    if name == "roof_gravel" {
        let mut col = ramp(m[0] + (a[0] - 0.5) * 0.25, &[(0.1, [0.065, 0.062, 0.058]), (0.45, [0.185, 0.176, 0.160]), (0.7, [0.28, 0.267, 0.245]), (1.0, [0.46, 0.45, 0.42])]);
        col = mixc(col, [0.022, 0.022, 0.023], m[2] * 0.8);
        col = mixc(col, [0.055, 0.053, 0.050], sat(ss(b[1], 0.50, 0.74) * 0.65 + ss(a[1], 0.5, 0.75) * 0.4));
        mk(col, 0.88, 0.0, m[1], 0.014, 0.5)
    } else {
        let col = ramp(b[1] * 0.7 + m[0] * 0.3, &[(0.2, [0.018, 0.012, 0.008]), (0.55, [0.052, 0.035, 0.023]), (0.9, [0.12, 0.088, 0.06])]);
        mk(col, 0.95, 0.0, m[1] * 0.5 + b[1], 0.03, 0.5)
    }
}

// =================================================================================================
// metals
// =================================================================================================
fn m_zinc(name: &str, g: &G) -> Shade {
    let v = g.metal_uv();
    let m = g.img("galv", v, map_tile("galv"), 1.0, [0.0, 0.0], 0.0);
    let gr = g.grime(3.1, Some(v), [0.0, 0.0]);
    let s = g.streak(3.0, Some(v));
    let (col, d, ru) = if name == "metal_alu" {
        let col = ramp(m[0] * 0.35 + gr[0] * 0.65, &[(0.2, [0.46, 0.465, 0.47]), (0.8, [0.68, 0.685, 0.69])]);
        let d = sat(m[2] * 0.25 + ss(gr[1], 0.55, 0.85) * 0.3 + s[0] * 0.25);
        (col, d, s[1] * 0.05)
    } else if name == "metal_galv" {
        let col = ramp(m[0] + (g.r - 0.5) * 0.2, &[(0.1, [0.24, 0.252, 0.265]), (0.5, [0.375, 0.388, 0.40]), (0.9, [0.55, 0.56, 0.57])]);
        let d = sat(m[2] * 0.55 + ss(gr[1], 0.52, 0.82) * 0.4 + s[0] * 0.45);
        (col, d, s[1] * 0.35)
    } else {
        let col = ramp(m[0] * 0.6 + gr[0] * 0.4 + (g.r - 0.5) * 0.2, &[(0.1, [0.125, 0.128, 0.132]), (0.5, [0.245, 0.248, 0.248]), (0.9, [0.39, 0.39, 0.38])]);
        let d = sat(m[2] * 0.6 + ss(gr[1], 0.42, 0.74) * 0.75 + s[0] * 0.8);
        let rt = g.img("rust", v, map_tile("rust"), 1.0, [0.0, 0.0], 0.0);
        let ru = sat(s[1] * 0.9 + ss(rt[2], 0.64, 0.72) * 0.7);
        (col, d, ru)
    };
    let col = mixc(col, [0.115, 0.108, 0.098], d * 0.7);
    let col = mixc(col, [0.20, 0.085, 0.036], ru);
    let rough = 0.34 + m[0] * 0.10 + d * 0.3 + ru * 0.2;
    mk(col, rough, (0.88 - d * 0.55) * (1.0 - ru), m[1], 0.006, 1.0)
}

fn paint_row(name: &str) -> (C, f32, f32, f32, f32) {
    // colour, roughness, rust amount, dirt amount, chalk (fading)
    match name {
        "metal_white" => ([0.55, 0.54, 0.51], 0.42, 0.34, 0.62, 0.0),
        "metal_grey" => ([0.175, 0.182, 0.187], 0.45, 0.28, 0.5, 0.10),
        "metal_dark" => ([0.062, 0.064, 0.067], 0.42, 0.22, 0.45, 0.12),
        "metal_black" => ([0.017, 0.017, 0.018], 0.38, 0.16, 0.35, 0.08),
        "metal_green" => ([0.085, 0.155, 0.118], 0.48, 0.32, 0.55, 0.22),
        "metal_louvre_dark" => ([0.060, 0.054, 0.047], 0.46, 0.06, 0.5, 0.15),
        "paint_yellow" => ([0.62, 0.36, 0.028], 0.40, 0.24, 0.4, 0.10),
        "paint_red" => ([0.42, 0.030, 0.022], 0.38, 0.22, 0.38, 0.12),
        _ => ([0.030, 0.105, 0.33], 0.38, 0.20, 0.38, 0.12),
    }
}

fn m_paints(name: &str, g: &G) -> Shade {
    let (c, ro, rust, dirt, chalk) = paint_row(name);
    let v = g.metal_uv();
    let m = g.grime(3.7, Some(v), [0.0, 0.0]);
    let f = g.grime(0.9, Some(v), [0.0, 0.0]);
    let s = g.streak(4.0, Some(v));
    let r = g.img("rust", v, map_tile("rust"), 1.0, [0.0, 0.0], 0.0);
    let (tone_map, h, loss_map) = (r[0], r[1], r[2]);
    let mut col = scale3(c, m[0] * 0.5 + 0.75 + (g.rr(3.0) - 0.5) * 0.18);
    if chalk > 0.0 {
        col = mixc(col, [0.38, 0.38, 0.37], ss(m[0], 0.45, 0.85) * chalk + ss(f[2], 0.6, 1.0) * chalk * 0.4);
    }
    let e = 0.80 - rust * 0.30;
    let loss = sat(ss(loss_map + (g.rr(4.0) - 0.5) * 0.12 + s[1] * 0.22, e, e + 0.05) * rust * 2.2);
    let halo = sat(ss(loss_map + s[1] * 0.22, e - 0.13, e) * rust * 0.9 + s[1] * rust * 1.2);
    let d = sat((ss(m[1], 0.48, 0.80) * 0.6 + ss(f[1], 0.5, 0.8) * 0.35 + s[0] * 0.75) * dirt);
    col = mixc(col, [0.062, 0.058, 0.052], d * 0.8);
    col = mixc(col, [0.26, 0.12, 0.052], halo * 0.55);
    col = mixc(col, ramp(tone_map, &[(0.2, [0.040, 0.018, 0.010]), (0.5, [0.125, 0.048, 0.020]), (0.85, [0.27, 0.125, 0.055])]), loss);
    mk(col, ro + d * 0.3 + loss * 0.4, 0.0, h * loss * 0.8 - loss * 0.5 + m[0] * 0.2, 0.004, 0.5)
}

fn m_rusts(name: &str, g: &G) -> Shade {
    let v = g.metal_uv();
    let r = g.img("rust", v, map_tile("rust"), 1.0, [0.0, 0.0], 0.0);
    let m = g.grime(4.1, Some(v), [0.0, 0.0]);
    let s = g.streak(4.0, Some(v));
    let k = r[0] * 0.75 + m[0] * 0.25 + (g.r - 0.5) * 0.16;
    let col = if name == "metal_rust" {
        let mut col = ramp(k, &[(0.22, [0.042, 0.020, 0.013]), (0.45, [0.135, 0.056, 0.027]), (0.62, [0.215, 0.095, 0.044]), (0.85, [0.34, 0.18, 0.095])]);
        col = mixc(col, [0.16, 0.135, 0.115], ss(r[2], 0.60, 0.78) * 0.45);
        col
    } else {
        let mut col = ramp(k, &[(0.22, [0.014, 0.010, 0.009]), (0.45, [0.042, 0.024, 0.017]), (0.62, [0.078, 0.042, 0.028]), (0.85, [0.16, 0.092, 0.058])]);
        col = mixc(col, [0.030, 0.030, 0.032], ss(r[2], 0.52, 0.66) * 0.75);
        col
    };
    let col = mixc(col, [0.022, 0.019, 0.018], s[0] * 0.5);
    mk(col, 0.70 + r[0] * 0.2, 0.12, r[1], 0.005, 0.6)
}

fn m_manhole(g: &G) -> Shade {
    let u = g.c.uv;
    let k = (u[0] * 157.08).sin() * (u[1] * 157.08).sin();
    let stud = ss(k.abs(), 0.25, 0.55);
    let r = g.img("rust", u, 0.9, 1.0, [0.0, 0.0], 0.0);
    let m = g.grime(1.1, Some(u), [0.0, 0.0]);
    let base = mixc([0.022, 0.021, 0.021], ramp(r[0], &[(0.2, [0.055, 0.045, 0.038]), (0.8, [0.135, 0.118, 0.102])]), stud * 0.6 + 0.25);
    let col = mixc(base, [0.07, 0.062, 0.052], ss(m[1], 0.5, 0.8) * 0.6);
    mk(col, 0.48 + m[1] * 0.25, 0.55, stud + r[1] * 0.2, 0.006, 1.0)
}

// =================================================================================================
// wood, rubber, plastic
// =================================================================================================
fn m_woods(name: &str, g: &G) -> Shade {
    let v = g.uvr(0.15, 0.23, 16.0, 10.0);
    let m = g.img("wood", v, map_tile("wood"), 1.0, [0.0, 0.0], 0.0);
    let gr = g.grime(5.3, Some(v), [0.0, 0.0]);
    let s = g.streak(5.0, Some(v));
    let t = m[0] + (g.r - 0.5) * 0.14 + (gr[0] - 0.5) * 0.25;
    let stops: &[(f32, C)] = match name {
        "wood_tank" => &[(0.05, [0.085, 0.055, 0.034]), (0.35, [0.235, 0.162, 0.100]), (0.60, [0.350, 0.255, 0.165]), (0.95, [0.48, 0.385, 0.275])],
        "wood_tank_roof" => &[(0.05, [0.055, 0.037, 0.025]), (0.35, [0.165, 0.112, 0.071]), (0.60, [0.255, 0.183, 0.120]), (0.95, [0.37, 0.29, 0.205])],
        _ => &[(0.05, [0.055, 0.044, 0.033]), (0.35, [0.150, 0.124, 0.096]), (0.60, [0.235, 0.200, 0.160]), (0.95, [0.35, 0.31, 0.26])],
    };
    let mut col = ramp(t, stops);
    let grey = ss(gr[1], 0.42, 0.82) * (if name == "wood_tank" { 0.26 } else { 0.36 }) + s[2] * 0.10;
    col = mixc(col, [0.20, 0.188, 0.172], grey);
    let d = sat(m[2] * 0.55 + s[0] * 0.75 + ss(gr[1], 0.62, 0.85) * 0.4);
    col = mixc(col, [0.045, 0.036, 0.029], d * 0.72);
    mk(col, 0.80 + d * 0.1, 0.0, m[1], 0.008, 0.5)
}

fn m_simple(name: &str, g: &G) -> Shade {
    let v = g.metal_uv();
    let m = g.grime(1.9, Some(v), [0.0, 0.0]);
    let f = g.grime(0.5, Some(v), [0.0, 0.0]);
    if name == "rubber_black" {
        let t = sat(ss(m[1], 0.45, 0.8) * 0.6 + ss(f[2], 0.55, 0.9) * 0.3);
        let col = mixc([0.018, 0.018, 0.019], [0.085, 0.080, 0.073], t);
        mk(col, 0.62 + m[1] * 0.25, 0.0, f[1], 0.002, 0.5)
    } else {
        let col = scale3(mixc([0.70, 0.70, 0.68], [0.62, 0.58, 0.47], g.rr(2.0) * 0.6), m[0] * 0.3 + 0.85);
        let d = sat(ss(m[1], 0.52, 0.82) * 0.5 + g.streak(3.0, Some(v))[0] * 0.45);
        let col = mixc(col, [0.14, 0.13, 0.115], d * 0.7);
        mk(col, 0.36 + d * 0.35, 0.0, 0.0, 0.0, 0.5)
    }
}

// =================================================================================================
// glass (pane rebuilt from UV + rnd; fake room without parallax — see module notes)
// =================================================================================================
fn m_glass(name: &str, g: &G) -> Shade {
    let (tower, curt) = (name == "glass_tower", name == "glass_curtain");
    let depth = if tower || curt { 6.0f32 } else { 4.2 };
    let dim = if curt { 0.34f32 } else if tower { 0.48 } else { 0.75 };
    let tint: C = if tower { [0.62, 0.74, 0.92] } else if curt { [0.45, 0.52, 0.58] } else { [0.80, 0.88, 0.90] };
    // Pane-local coordinates and per-pane hash:
    // - glass_window: the kit's window polygons are separate stamped faces with local UVs
    //   (x in -0.6..0.6, z in 0.1..1.8 for the 1.2 × 1.7 m windows of the city kit) and their own
    //   `rnd`, so the whole face is one pane: (u, v) normalized to that window box, state from rnd.
    // - glass_tower / glass_curtain: curtain-wall boxes carry world-space box UVs and one rnd per
    //   building, so the pane is a cell of a fixed floor grid (1.65/1.6 m × 3.6 m) whose hash mixes
    //   the cell index with rnd: neighbouring panes differ even inside one face.
    let (u, v, pw, ph, hp, c): (f32, f32, f32, f32, f32, C) = if !(tower || curt) {
        let (pw, ph) = (1.2f32, 1.7f32);
        let u = ((g.c.uv[0] + 0.6) / pw).clamp(0.0, 1.0);
        let v = ((g.c.uv[1] - 0.1) / ph).clamp(0.0, 1.0);
        let (hp, c) = white3((g.r * 63.0).floor(), (g.rr(17.0) * 63.0).floor(), 3.3);
        (u, v, pw, ph, hp, c)
    } else {
        let (pw, ph) = if tower { (1.65f32, 3.6f32) } else { (1.6f32, 3.6f32) };
        let ox = (g.r * 13.0).floor();
        let oy = (g.rr(2.0) * 7.0).floor();
        let u0 = g.c.uv[0] / pw + ox;
        let v0 = g.c.uv[1] / ph + oy;
        let (ix, iy) = (u0.floor(), v0.floor());
        let (hp, c) = white3(ix, iy, (g.r * 61.7 + 3.3).floor());
        (u0 - ix, v0 - iy, pw, ph, hp, c)
    };
    let pr = |k: f32| frac(hp * (37.17 + 29.31 * k) + 0.137 * k);

    // ---- fake room behind the pane
    let w_total = pw + 1.4 + pr(5.0) * 2.5;
    let hx = u * pw + (w_total - pw) * c[0];
    let sill = (3.0 - ph - 0.25).max(0.04).min(0.85);
    let pz = (v * ph + sill).min(3.0 - 0.03);
    let isf = 1.0 - ss(v, 0.22, 0.42); // floor seen through the lower part of the pane
    let isc = ss(v, 0.80, 0.92) * (1.0 - isf); // ceiling
    let isz = (1.0 - isf - isc).clamp(0.0, 1.0); // back wall
    let hn = if isf > 0.0 {
        0.45 + v * 3.2 + c[0] * 0.8
    } else if isc > 0.0 {
        2.4 + (1.0 - v) * 5.0 + c[1] * 1.5
    } else {
        depth * (0.80 + 0.25 * c[2])
    };
    let wall = ramp(pr(6.0), &[(0.0, [0.30, 0.29, 0.27]), (0.5, [0.46, 0.44, 0.40]), (0.8, [0.36, 0.30, 0.23]), (1.0, [0.22, 0.25, 0.29])]);
    let floor = ramp(pr(7.0), &[(0.0, [0.07, 0.065, 0.06]), (0.45, [0.16, 0.13, 0.10]), (0.75, [0.11, 0.12, 0.135]), (1.0, [0.24, 0.21, 0.17])]);
    let mut col = mixc(wall, floor, isf);
    let (cell, fc) = white3((hx * 1.15).floor(), (hn * 1.05).floor(), (g.r * 997.0).floor());
    let desk = if cell > 0.55 { isf * 0.85 } else { 0.0 };
    col = mixc(col, ramp(fc[0], &[(0.0, [0.05, 0.045, 0.04]), (0.5, [0.28, 0.20, 0.13]), (0.8, [0.50, 0.49, 0.46]), (1.0, [0.16, 0.20, 0.27])]), desk);
    let shelf = frac(pz * 2.6) * ((hx * 1.7).floor().sin()).abs();
    col = scale3(col, fmix(shelf * 0.35 + 0.75, 1.0, isz));
    let fall = (-hn * 0.42).exp() * 0.85 + 0.10;
    col = scale3(col, fall);
    let inside = col;
    col = scale3(cmul(col, tint), dim * 0.5);

    // ---- roller blinds / venetians: none, part way, or down
    let k = pr(8.0);
    let share = if tower { 0.46f32 } else if curt { 0.32 } else { 0.50 };
    let mut drop = sat((k - (1.0 - share)) / share).powf(1.5);
    drop = (drop * 1.15).min(1.0) * if k > 1.0 - share { 1.0 } else { 0.0 };
    let isb = if v + drop > 1.0 { 1.0f32 } else { 0.0 };
    let slat = (frac(v * ph / 0.05) - 0.5).abs() * 0.55 + 0.72;
    let bl0 = ramp(pr(9.0), &[(0.0, [0.22, 0.215, 0.20]), (0.35, [0.40, 0.385, 0.35]), (0.7, [0.54, 0.52, 0.475]), (0.86, [0.40, 0.29, 0.19]), (1.0, [0.17, 0.19, 0.22])]);
    let mut bl = scale3(bl0, slat * (c[2] * 0.25 + 0.87) * (if tower { 0.20 } else if curt { 0.16 } else { 0.46 }));
    bl = mulmix(bl, if tower { [0.50, 0.63, 0.90] } else { tint }, if tower { 0.95 } else { 0.5 });
    if tower {
        bl = scale3(bl, 1.25);
    }
    col = mixc(col, bl, isb);

    // ---- curtains (plain windows only)
    if !(tower || curt) {
        let fold = (u * pw * 34.0 + (v * 5.0 + g.r * 30.0).sin() * 0.5).sin() * 0.25 + 0.75;
        let cw = pr(10.0) * 0.22 + 0.12;
        let has = pr(11.0) > 0.72;
        let isc2 = ((u - 0.5).abs() > (0.5 - cw)) && has;
        if isc2 {
            let ccol = scale3(ramp(pr(12.0), &[(0.0, [0.50, 0.48, 0.43]), (0.5, [0.33, 0.27, 0.20]), (0.75, [0.36, 0.15, 0.11]), (1.0, [0.16, 0.22, 0.27])]), fold * 0.65);
            col = mixc(col, ccol, 1.0 - isb);
        }
    }
    // ---- towers: muted blue-grey field with scattered pale and warm panes
    if tower {
        let q = pr(13.0);
        col = mixc(col, ramp(pr(14.0), &[(0.0, [0.014, 0.017, 0.025]), (0.5, [0.026, 0.031, 0.042]), (1.0, [0.046, 0.050, 0.060])]), 0.5);
        if q > 0.87 {
            col = mixc(col, mixc([0.150, 0.146, 0.140], [0.090, 0.100, 0.125], c[1]), 0.8);
        }
        if q < 0.05 {
            col = mixc(col, [0.135, 0.075, 0.052], 0.75);
        }
    }
    // ---- dust
    let d = g.grime(2.3, None, [0.4, 0.9]);
    let dust = ss(d[1], 0.45, 0.85) * 0.05 + (1.0 - ss(v, 0.0, 0.10)) * 0.05 + 0.012;
    col = mixc(col, [0.30, 0.29, 0.27], dust);
    // ---- lit panes: warm light from the room
    let thr = if tower { 0.945f32 } else if curt { 0.992 } else { 0.88 };
    let lit = if pr(15.0) > thr { 1.0 - isb * 0.55 } else { 0.0 };
    let r16 = pr(16.0);
    let mut warm = ramp(r16, &[(0.0, [1.0, 0.55, 0.22]), (0.6, [1.0, 0.72, 0.42]), (1.0, [0.85, 0.93, 1.0])]);
    if curt {
        // office light in daylight: pale, and the room stays readable in it
        let w2 = ramp(r16, &[(0.0, [1.0, 0.82, 0.62]), (1.0, [0.85, 0.93, 1.0])]);
        warm = mulmix(w2, scale3(inside, 2.4), 0.85);
    }
    let lamp = isc * (if frac(hx * 0.55) < 0.35 { 3.0 } else { 0.0 }) + (-hn * 0.25).exp() * 0.30;
    let em = lit * lamp * (if tower { 0.22 } else if curt { 0.12 } else { 0.30 });
    let rough = 0.025 + ss(d[2], 0.6, 1.0) * 0.05;
    Shade { col, rough, metal: 0.0, emit: warm, emit_s: em, bump: 0.0, bump_s: 0.0, spec: 1.0, alpha: 1.0 }
}

fn m_skylight(g: &G) -> Shade {
    // pane grid 1.2 m; only the pane-local v (bottom edge gathers dirt) is used, like the kit
    let v = frac(g.c.uv[1] / 1.2);
    let m = g.grime(2.7, None, [0.0, 0.0]);
    let s = g.grime(0.8, None, [0.0, 0.0]);
    let d = sat(ss(m[1], 0.40, 0.78) * 0.6 + ss(s[2], 0.5, 0.9) * 0.25 + (1.0 - ss(v, 0.0, 0.15)) * 0.3);
    let col = ramp(m[0] + (g.r - 0.5) * 0.4, &[(0.2, [0.10, 0.135, 0.15]), (0.8, [0.24, 0.30, 0.32])]);
    let col = mixc(col, [0.36, 0.35, 0.32], d * 0.75);
    Shade { col, rough: 0.06 + d * 0.35, spec: 1.0, ..Shade::default() }
}

fn m_interior(g: &G) -> Shade {
    let m = g.grime(3.3, None, [0.0, 0.0]);
    let col = scale3(mixc([0.020, 0.019, 0.019], [0.052, 0.046, 0.040], ss(m[1], 0.45, 0.8)), g.r * 0.5 + 0.75);
    mk(col, 0.9, 0.0, 0.0, 0.0, 0.5)
}

// =================================================================================================
// ground
// =================================================================================================
/// World-anchored wheel paths (avenue along y, cross streets along x): `(wheel path, oil strip)`.
fn lanes(g: &G) -> (f32, f32) {
    let (x, y) = (g.c.pos[0], g.c.pos[1]);
    let cross = (y + 5.6).abs() < 5.4 || (y - 85.0).abs() < 13.0;
    let t = if cross { (y + 10.6) / 3.33 } else { (x + 12.0) / 3.14 };
    let c = (frac(t) - 0.5).abs();
    let n = g.grime(9.0, None, [0.0, 0.0])[0] * 0.10;
    let wp = 1.0 - ss((c - 0.245 + n - 0.05).abs(), 0.05, 0.16);
    let oil = 1.0 - ss(c + n * 0.6 - 0.03, 0.01, 0.10);
    (wp, oil)
}

fn m_asphalt(name: &str, g: &G) -> Shade {
    let w = g.wuv;
    let m = g.img("asphalt", w, 8.0, 1.0, [0.0, 0.0], 0.61);
    let (rr, h, bm) = (m[0], m[1], m[2]);
    if name == "asphalt_patch" {
        let gr = g.grime(7.7, None, [0.15, 0.6]);
        let col = ramp(rr + (g.r - 0.5) * 0.35 + (gr[0] - 0.5) * 0.2, &[(0.1, [0.010, 0.011, 0.0125]), (0.45, [0.023, 0.0245, 0.027]), (0.85, [0.056, 0.057, 0.060])]);
        let col = mixc(col, [0.070, 0.068, 0.064], ss(gr[1], 0.5, 0.8) * 0.35);
        return mk(col, 0.74 + rr * 0.2, 0.0, h, 0.006, 0.5);
    }
    let a = g.grime(37.0, None, [0.0, 0.0]);
    let gr = g.grime(7.7, None, [0.15, 0.6]);
    let f = g.grime(1.9, None, [0.0, 0.0]);
    let mm = g.img("asph_macro", w, 40.0, 1.0, [0.0, 0.0], 0.0);
    let (wp, oil) = lanes(g);
    let tone = rr * 0.60 + mm[0] * 0.85 + (a[0] - 0.5) * 0.34 + (gr[0] - 0.5) * 0.12 - 0.20;
    let mut col = ramp(tone, &[(0.18, [0.015, 0.0165, 0.0195]), (0.42, [0.037, 0.0385, 0.042]), (0.62, [0.064, 0.065, 0.067]), (0.9, [0.125, 0.123, 0.118])]);
    let worn = ss(a[1], 0.35, 0.7);
    col = mixc(col, [0.098, 0.096, 0.091], sat(wp * worn * 0.05 + ss(gr[1], 0.50, 0.80) * 0.30));
    col = mixc(col, [0.011, 0.011, 0.012], sat(oil * ss(gr[1], 0.48, 0.70) * worn * 0.22 + mm[2] * 0.85 + mm[1] * 0.95 + bm * 0.8) * 0.88);
    col = mixc(col, [0.15, 0.138, 0.118], ss(f[2], 0.72, 0.95) * 0.22);
    let rough = 0.80 + rr * 0.12 - sat(mm[2] + mm[1] * 0.5) * 0.25 - wp * 0.08;
    mk(col, rough, 0.0, h, 0.006, 0.5)
}

fn m_roadpaint(name: &str, g: &G) -> Shade {
    let w = g.wuv;
    let m = g.img("asphalt", w, 8.0, 1.0, [0.0, 0.0], 0.61);
    let (rr, h, bm) = (m[0], m[1], m[2]);
    let b = g.grime(5.9, None, [0.0, 0.0]);
    let f = g.grime(1.1, None, [0.0, 0.0]);
    let c_asph = ramp(rr, &[(0.1, [0.030, 0.032, 0.036]), (0.8, [0.12, 0.12, 0.122])]);
    let (wp, _oil) = lanes(g);
    let gone = ss(f[1] * 0.55 + b[1] * 0.45 + (1.0 - h) * 0.5 + wp * 0.10 + (g.r - 0.5) * 0.14 + bm * 0.4, 0.78, 0.92);
    let p0: C = if name == "paint_white_worn" { [0.60, 0.595, 0.57] } else { [0.55, 0.33, 0.045] };
    let p1 = scale3(p0, b[0] * 0.5 + 0.72);
    let p = mixc(p1, [0.085, 0.083, 0.080], sat(ss(f[0], 0.45, 0.9) * 0.4 + wp * 0.25 + bm * 0.5));
    let col = mixc(p, c_asph, gone * 0.92);
    mk(col, 0.62 + gone * 0.2, 0.0, h, 0.005, 0.5)
}

fn m_sidewalk(g: &G) -> Shade {
    let w = g.wuv;
    let l = map_tile("sidewalk") / 4.0;
    let sc = g.scatter(l, l);
    let m = g.img("sidewalk", sc, map_tile("sidewalk"), 1.0, [0.0, 0.0], 0.0);
    let a = g.grime(21.0, None, [0.0, 0.0]);
    let b = g.grime(5.3, None, [0.0, 0.0]);
    let (hv, hc) = white3((w[0] / l + 0.0001).floor(), (w[1] / l + 0.0001).floor(), 7.0);
    let tone = m[0] + (hv - 0.5) * 0.13 + if hc[0] > 0.95 { 0.07 } else { 0.0 } - if hc[1] > 0.95 { 0.09 } else { 0.0 } + (a[0] - 0.5) * 0.34;
    let col = ramp(tone, &[(0.2, [0.085, 0.081, 0.073]), (0.5, [0.190, 0.181, 0.163]), (0.75, [0.275, 0.264, 0.240]), (1.0, [0.39, 0.38, 0.35])]);
    let col = mixc(col, [0.040, 0.038, 0.037], sat(m[2] * 0.72 + ss(b[1], 0.50, 0.76) * 0.5 + ss(a[1], 0.5, 0.75) * 0.3) * 0.80);
    mk(col, 0.86 - m[2] * 0.15, 0.0, m[1], 0.008, 0.5)
}

fn m_pavers_brick(g: &G) -> Shade {
    let w = g.wuv;
    let m = g.img("pavers", w, map_tile("pavers"), 1.0, [0.0, 0.0], 0.0);
    let a = g.grime(17.0, None, [0.0, 0.0]);
    let b = g.grime(4.7, None, [0.3, 0.3]);
    let f = g.grime(1.2, None, [0.0, 0.0]);
    let mut col = ramp(m[0] + (a[0] - 0.5) * 0.35 + (b[0] - 0.5) * 0.2, &[(0.1, [0.055, 0.028, 0.022]), (0.4, [0.138, 0.073, 0.055]), (0.65, [0.205, 0.116, 0.088]), (1.0, [0.30, 0.195, 0.155])]);
    let band = sat((if frac(w[0] / 4.8) < 0.042 { 1.0 } else { 0.0 }) + (if frac(w[1] / 4.8) < 0.042 { 1.0 } else { 0.0 }));
    col = mixc(col, [0.058, 0.040, 0.034], band * 0.62);
    col = mixc([0.080, 0.063, 0.052], col, m[2] * 0.9 + 0.1);
    col = mixc(col, [0.062, 0.052, 0.048], sat(ss(b[1], 0.50, 0.80) * 0.5 + ss(a[1], 0.52, 0.78) * 0.35));
    col = mixc(col, [0.23, 0.205, 0.18], ss(f[1], 0.60, 0.85) * 0.18);
    mk(col, 0.84, 0.0, m[1], 0.007, 0.5)
}

// =================================================================================================
// roof-kit shaders (`kit_roof.py`)
// =================================================================================================
/// Blender Noise Texture stand-in: 3-D value-noise fbm, output ~0..1 centred on .5.
fn bnoise(p: V3, scale: f32, detail: u32, rough: f32, seed: f32) -> f32 {
    let det = detail.max(1);
    let g = rough.clamp(0.0, 1.0);
    let (mut sum, mut norm, mut amp, mut f) = (0.0f32, 0.0f32, 1.0f32, 1.0f32);
    for o in 0..det {
        let k = seed + o as f32 * 13.37;
        let x = p[0] * scale * f + k;
        let y = p[1] * scale * f - k * 0.71 + 1.93;
        let z = p[2] * scale * f + k * 0.37 - 3.1;
        sum += amp * noise3(x, y, z);
        norm += amp;
        amp *= g;
        f *= 2.0;
    }
    sum / norm.max(1e-6)
}

/// `_decal`: irregular blot from unit UVs, opaque centre breaking up toward the rim. The kit's
/// decal quads carry unit UVs (`uv='unit'`, 0..1 across the quad).
fn decal(g: &G, inner: f32, outer: f32, scale: f32, amount: f32, seed: f32) -> f32 {
    let x = g.c.uv[0] - 0.5;
    let y = g.c.uv[1] - 0.5;
    let r = (x * x + y * y).sqrt();
    let n = bnoise(g.c.pos, scale, 7, 0.62, seed);
    let e = r * 2.0 + (n - 0.5) * amount;
    ss(e, outer, inner) // MapRange smoothstep outer..inner -> 0..1
}

/// HSV saturation scale (Blender Hue/Saturation node, Value left at 1).
fn hsv_sat(c: C, k: f32) -> C {
    let mx = c[0].max(c[1]).max(c[2]);
    let mn = c[0].min(c[1]).min(c[2]);
    let d = mx - mn;
    if d < 1e-6 || mx <= 1e-6 {
        return c;
    }
    let mut h = if mx == c[0] {
        ((c[1] - c[2]) / d).rem_euclid(6.0)
    } else if mx == c[1] {
        (c[2] - c[0]) / d + 2.0
    } else {
        (c[0] - c[1]) / d + 4.0
    };
    h /= 6.0;
    let s = sat(d / mx * k);
    let v = mx;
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

/// `_tinted`: base material with its colour graded (gain × HSV saturation, clamped) and multiplied
/// by an object-space rain streak (world position used as a stand-in for object coordinates).
fn tinted(g: &G, base: &str, gain: C, sat_k: f32, streak: f32) -> Shade {
    let mut sh = shade(base, g.c);
    let c = hsv_sat(sh.col, sat_k);
    let c = [sat(c[0] * gain[0]), sat(c[1] * gain[1]), sat(c[2] * gain[2])];
    let p = g.c.pos;
    let n = bnoise([p[0] * 4.2, p[1] * 4.2, p[2] * 0.38], 1.0, 6, 0.66, 5.5);
    let rmp = ramp(n, &[(0.43, [0.22, 0.19, 0.17]), (0.62, [1.0, 1.0, 1.0])]);
    sh.col = [c[0] * (1.0 - streak + rmp[0] * streak), c[1] * (1.0 - streak + rmp[1] * streak), c[2] * (1.0 - streak + rmp[2] * streak)];
    sh
}

fn m_kit(name: &str, g: &G) -> Shade {
    let p = g.c.pos;
    match name {
        "kit_radome" => {
            let n = bnoise([p[0] * 9.0, p[1] * 9.0, p[2] * 0.8], 1.0, 6, 0.62, 1.0);
            let streak = sat((n - 0.42) / (0.75 - 0.42));
            let mut c = mixc([0.74, 0.74, 0.70], [0.60, 0.61, 0.59], g.r * 0.5);
            c = mixc(c, [0.33, 0.31, 0.27], streak * 0.55);
            mk(c, 0.42, 0.0, bnoise(p, 40.0, 4, 0.55, 2.0), 0.05 * 0.02, 0.5)
        }
        "kit_insul" => {
            let n = bnoise(p, 6.0, 6, 0.65, 11.0);
            let mut c = mixc([0.52, 0.50, 0.45], [0.44, 0.45, 0.46], sat((g.r - 0.45) / 0.10));
            c = mixc(c, [0.16, 0.14, 0.12], sat((n - 0.45) / 0.25) * 0.75);
            mk(c, 0.55, 0.25, bnoise(p, 14.0, 5, 0.55, 12.0), 0.5 * 0.02, 1.0)
        }
        "kit_tarp_blue" | "kit_tarp_green" | "kit_tarp_grey" => {
            let (a, dk): (C, C) = match name {
                "kit_tarp_blue" => ([0.016, 0.062, 0.17], [0.045, 0.11, 0.21]),
                "kit_tarp_green" => ([0.03, 0.10, 0.06], [0.08, 0.16, 0.10]),
                _ => ([0.30, 0.30, 0.29], [0.18, 0.18, 0.18]),
            };
            let n = bnoise(p, 3.5, 6, 0.6, 21.0);
            let mut c = mixc(a, dk, sat((n - 0.35) / 0.40));
            let n2 = bnoise(p, 22.0, 4, 0.55, 22.0);
            c = mixc(c, [0.35, 0.34, 0.30], sat((n2 - 0.6) / 0.15) * 0.5);
            mk(c, 0.34, 0.0, bnoise(p, 26.0, 4, 0.6, 23.0), 0.35 * 0.02, 0.5)
        }
        "kit_cardboard" => {
            let mut c = mixc([0.27, 0.19, 0.12], [0.19, 0.14, 0.09], g.r);
            let n = bnoise(p, 7.0, 5, 0.55, 31.0);
            c = mixc(c, [0.11, 0.08, 0.06], sat((n - 0.5) / 0.25) * 0.7);
            mk(c, 0.9, 0.0, 0.0, 0.0, 0.5)
        }
        "kit_leaf" => {
            let c = ramp(g.r, &[(0.0, [0.17, 0.09, 0.03]), (0.35, [0.28, 0.16, 0.05]), (0.65, [0.12, 0.07, 0.04]), (1.0, [0.20, 0.17, 0.06])]);
            mk(c, 0.75, 0.0, 0.0, 0.0, 0.5)
        }
        "kit_paper" => {
            let c = ramp(g.r, &[(0.0, [0.72, 0.71, 0.66]), (0.4, [0.60, 0.56, 0.47]), (0.7, [0.70, 0.70, 0.70]), (0.86, [0.45, 0.10, 0.07]), (1.0, [0.10, 0.22, 0.42])]);
            let n = bnoise(p, 30.0, 3, 0.55, 41.0);
            let c = mixc(c, [0.28, 0.25, 0.20], sat((n - 0.5) / 0.3) * 0.6);
            mk(c, 0.8, 0.0, 0.0, 0.0, 0.5)
        }
        "kit_puddle" => {
            let a = decal(g, 0.55, 0.66, 1.6, 1.1, 51.0);
            Shade { col: [0.022, 0.021, 0.019], rough: 0.045, bump: bnoise(p, 5.0, 2, 0.55, 52.0), bump_s: 0.03 * 0.02, alpha: a * 0.9, spec: 0.5, ..Shade::default() }
        }
        "kit_stain" => {
            let a = decal(g, 0.25, 0.95, 2.6, 1.3, 61.0);
            let c = mixc([0.055, 0.048, 0.04], [0.14, 0.075, 0.04], g.r);
            let n = bnoise(p, 9.0, 6, 0.7, 62.0);
            let k = ramp(n, &[(0.35, [0.15, 0.15, 0.15]), (0.7, [0.7, 0.7, 0.7])])[0];
            Shade { col: c, rough: 0.85, alpha: a * k, ..Shade::default() }
        }
        "kit_cedar" => tinted(g, "wood_tank", [2.15, 1.72, 1.28], 0.9, 0.5),
        "kit_cedar_roof" => tinted(g, "wood_tank_roof", [1.35, 1.10, 0.86], 0.95, 0.5),
        _ => {
            // kit_board
            let c = ramp(g.r, &[(0.0, [0.23, 0.19, 0.15]), (0.35, [0.33, 0.26, 0.18]), (0.6, [0.19, 0.17, 0.15]), (0.8, [0.40, 0.30, 0.19]), (1.0, [0.27, 0.25, 0.22])]);
            let n = bnoise(p, 9.0, 7, 0.7, 71.0);
            let c = mixc(c, [0.09, 0.075, 0.06], sat((n - 0.45) / 0.27) * 0.75);
            mk(c, 0.85, 0.0, bnoise(p, 60.0, 5, 0.7, 72.0), 0.25 * 0.01, 0.5)
        }
    }
}

// =================================================================================================
// dispatch
// =================================================================================================
fn parse_const(rest: &str) -> Option<C> {
    let mut it = rest.split(',');
    let a: f32 = it.next()?.trim().parse().ok()?;
    let b: f32 = it.next()?.trim().parse().ok()?;
    let c: f32 = it.next()?.trim().parse().ok()?;
    if it.next().is_some() || !a.is_finite() || !b.is_finite() || !c.is_finite() {
        return None;
    }
    Some([sat(a), sat(b), sat(c)])
}

fn stub(name: &str) -> Shade {
    let mut r = Rng::from_str(name);
    let k = 0.3 + 0.25 * r.f32();
    Shade { col: [k, k * 0.95, k * 0.9], rough: 0.7, ..Shade::default() }
}

/// Evaluate a material at a point. Unknown names give the kit's behaviour: a neutral grey stub
/// derived from the name (never a panic, never magenta). `__const:r,g,b` is a constant colour
/// coming from a `.tmodel` without a kit material.
pub fn shade(name: &str, c: &ShadeCtx) -> Shade {
    if let Some(rest) = name.strip_prefix("__const:") {
        if let Some(col) = parse_const(rest) {
            return Shade { col, rough: 0.62, ..Shade::default() };
        }
    }
    if !has(name) {
        return stub(name);
    }
    let g = G::new(c);
    match name {
        "brick_tan" | "brick_brown" | "brick_red" | "brick_grey" => m_bricks(name, &g),
        "limestone" | "terracotta" => m_stone(name, &g),
        "concrete_clean" | "concrete_dirty" | "concrete_fin" | "curb_stone" => m_concretes(name, &g),
        "stucco_white_dirty" | "stucco_grey" | "stucco_cream" => m_stuccos(name, &g),
        "roof_silver" | "roof_tar" | "roof_membrane_grey" => m_roofs(name, &g),
        "roof_gravel" | "soil" => m_gravels(name, &g),
        "metal_galv" | "metal_galv_dirty" | "metal_alu" => m_zinc(name, &g),
        "metal_white" | "metal_grey" | "metal_dark" | "metal_black" | "metal_green" | "metal_louvre_dark" | "paint_yellow" | "paint_red" | "paint_blue" => m_paints(name, &g),
        "metal_rust" | "metal_rust_dark" => m_rusts(name, &g),
        "manhole" => m_manhole(&g),
        "wood_tank" | "wood_tank_roof" | "wood_plank" => m_woods(name, &g),
        "rubber_black" | "plastic_white" => m_simple(name, &g),
        "glass_window" | "glass_tower" | "glass_curtain" => m_glass(name, &g),
        "glass_skylight" => m_skylight(&g),
        "interior_dark" => m_interior(&g),
        "asphalt" | "asphalt_patch" => m_asphalt(name, &g),
        "paint_white_worn" | "paint_yellow_worn" => m_roadpaint(name, &g),
        "concrete_sidewalk" => m_sidewalk(&g),
        "pavers_brick" => m_pavers_brick(&g),
        "kit_radome" | "kit_insul" | "kit_tarp_blue" | "kit_tarp_green" | "kit_tarp_grey" | "kit_cardboard" | "kit_leaf" | "kit_paper" | "kit_puddle" | "kit_stain" | "kit_cedar" | "kit_cedar_roof" | "kit_board" => m_kit(name, &g),
        _ => stub(name),
    }
}

/// Write a square swatch of one material to `path`: a 2.4 m × 2.4 m wall (UV = metres, fixed
/// `rnd = 0.37`) lit by a simple directional light plus ambient, with the material's emission
/// added and gamma 2.2 — a quick library preview for the dev studio's materials tab.
/// `kit_puddle` and `kit_stain` are shown with their unit-UV decal layout, composited over grey.
pub fn preview_png(name: &str, size: usize, path: &Path) -> Result<(), String> {
    let maps = Maps::generate();
    preview_png_with(name, size, path, &maps)
}

/// Same swatch as [`preview_png`], reusing an already generated map library (fast in a loop).
pub fn preview_png_with(name: &str, size: usize, path: &Path, maps: &Maps) -> Result<(), String> {
    let n = size.max(16);
    let decal_uv = name == "kit_puddle" || name == "kit_stain";
    let l = norm([-0.45, -0.55, 0.70]);
    let mut img = image::ImageBuffer::<image::Rgb<u8>, _>::new(n as u32, n as u32);
    for py in 0..n {
        for px in 0..n {
            let fx = (px as f32 + 0.5) / n as f32;
            let fy = 1.0 - (py as f32 + 0.5) / n as f32;
            let (wx, wz) = ((fx - 0.5) * 2.4, fy * 2.4 + 0.4);
            // decals and the single window pane are shown in their local layouts
            let uv = if decal_uv {
                [fx, fy]
            } else if name == "glass_window" {
                [-0.6 + fx * 1.2, 0.1 + fy * 1.7]
            } else {
                [wx, wz]
            };
            let normal = if decal_uv { [0.0, 0.0, 1.0] } else { [0.0, -1.0, 0.0] };
            let ctx = ShadeCtx { uv, pos: [wx, 3.0, wz], normal, rnd: 0.37, obj_rnd: 0.0, flat: decal_uv, maps };
            let sh = shade(name, &ctx);
            let ndl = dot(normal, l).max(0.0);
            let lit = 0.34 + 0.86 * ndl;
            let mut c = [0.0f32; 3];
            for k in 0..3 {
                let base = 0.42; // backdrop behind semi-transparent decals
                let v = sh.alpha * (sh.col[k] * lit + sh.emit[k] * sh.emit_s) + (1.0 - sh.alpha) * base;
                c[k] = sat(v.max(0.0).powf(1.0 / 2.2));
            }
            img.put_pixel(px as u32, py as u32, image::Rgb([(c[0] * 255.0 + 0.5) as u8, (c[1] * 255.0 + 0.5) as u8, (c[2] * 255.0 + 0.5) as u8]));
        }
    }
    if let Some(d) = path.parent() {
        if !d.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(d);
        }
    }
    img.save(path).map_err(|e| e.to_string())
}

/// Write one swatch per built-in material to `<dir>/<name>.png`, sharing one map library.
pub fn previews_to_dir(dir: &Path, size: usize, maps: &Maps) -> Result<usize, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut n = 0;
    for name in BUILTIN {
        preview_png_with(name, size, &dir.join(format!("{name}.png")), maps)?;
        n += 1;
    }
    Ok(n)
}

// =================================================================================================
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn maps() -> &'static Maps {
        static M: OnceLock<Maps> = OnceLock::new();
        M.get_or_init(Maps::generate)
    }

    #[test]
    fn builtin_catalogue() {
        assert_eq!(BUILTIN.len(), 62, "49 base + 13 kit_*");
        assert_eq!(names().len(), 62);
        for n in BUILTIN {
            assert!(has(n), "has({n})");
        }
        let mut v = BUILTIN.to_vec();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), 62, "nomes duplicados");
        assert!(!has("__const:1,0,0"));
        assert!(!has("inexistente"));
        // every @material name of base.py and kit_roof.py is present
        for n in ["brick_tan", "brick_grey", "terracotta", "curb_stone", "stucco_cream", "roof_membrane_grey", "soil", "metal_louvre_dark", "paint_blue", "metal_rust_dark", "manhole", "wood_tank_roof", "plastic_white", "glass_skylight", "interior_dark", "asphalt_patch", "paint_yellow_worn", "concrete_sidewalk", "pavers_brick", "kit_radome", "kit_insul", "kit_tarp_grey", "kit_cardboard", "kit_leaf", "kit_paper", "kit_puddle", "kit_stain", "kit_cedar", "kit_cedar_roof", "kit_board"] {
            assert!(has(n), "faltando {n}");
        }
    }

    #[test]
    fn const_material_and_unknown_stub() {
        let m = Maps::default();
        let c = ShadeCtx { uv: [0.3, 0.4], pos: [1.0, 2.0, 3.0], normal: [0.0, -1.0, 0.0], rnd: 0.5, obj_rnd: 0.0, flat: false, maps: &m };
        let s = shade("__const:0.1,0.2,0.3", &c);
        assert!((s.col[0] - 0.1).abs() < 1e-6 && (s.col[1] - 0.2).abs() < 1e-6 && (s.col[2] - 0.3).abs() < 1e-6);
        assert_eq!(s.emit_s, 0.0);
        assert_eq!(s.alpha, 1.0);
        let s2 = shade("__const: 0.5 , 0.25 , 1.0 ", &c);
        assert!((s2.col[0] - 0.5).abs() < 1e-6 && (s2.col[2] - 1.0).abs() < 1e-6);
        let a = shade("material_desconhecido_xyz", &c);
        let b = shade("material_desconhecido_xyz", &c);
        assert_eq!(a.col, b.col, "stub deve ser deterministico");
        assert!(a.col[0] > 0.0 && a.col[0] < 1.0 && a.col[0] >= a.col[2]);
        let d = shade("outro_nome_qualquer", &c);
        assert_ne!(a.col, d.col);
        let bad = shade("__const:a,b,c", &c);
        assert!(bad.col.iter().all(|v| v.is_finite()));
        let neg = shade("__const:-1,2,0.5", &c);
        assert_eq!(neg.col, [0.0, 1.0, 0.5]);
    }

    #[test]
    fn all_materials_finite_bounded_and_rnd_sensitive() {
        let m = maps();
        let mut varies: std::collections::BTreeMap<&str, f32> = std::collections::BTreeMap::new();
        for name in BUILTIN {
            let mut first: Option<[f32; 3]> = None;
            let mut diff = 0.0f32;
            for i in 0..8 {
                let rnd = i as f32 / 8.0 + 0.03;
                for &flat in &[false, true] {
                    let c = ShadeCtx {
                        uv: [rnd * 3.1 + 0.4, rnd * 2.3 + 0.9],
                        pos: [1.2 + rnd * 5.0, 2.7 + rnd * 1.3, 0.9 + rnd * 4.0],
                        normal: if flat { [0.0, 0.0, 1.0] } else { [0.0, -1.0, 0.0] },
                        rnd,
                        obj_rnd: rnd * 0.37,
                        flat,
                        maps: m,
                    };
                    let s = shade(name, &c);
                    assert!(s.col.iter().all(|v| v.is_finite()), "{name}: col nao finito");
                    assert!(s.col.iter().all(|&v| (0.0..=1.2).contains(&v)), "{name}: col fora da faixa {:?}", s.col);
                    assert!(s.rough.is_finite() && s.metal.is_finite() && s.emit.iter().all(|v| v.is_finite()) && s.emit_s.is_finite(), "{name}: nao finito");
                    assert!((0.0..=1.0).contains(&s.rough), "{name}: rough {}", s.rough);
                    assert!((0.0..=1.0).contains(&s.metal), "{name}: metal {}", s.metal);
                    assert!((0.0..8.0).contains(&s.emit_s), "{name}: emit_s {}", s.emit_s);
                    assert!((0.0..=1.0).contains(&s.alpha), "{name}: alpha {}", s.alpha);
                    assert!((0.0..=1.0).contains(&s.spec), "{name}: spec {}", s.spec);
                    assert!(s.bump.is_finite() && s.bump_s.is_finite() && s.bump_s >= 0.0, "{name}: bump");
                    if !flat {
                        if let Some(f) = first {
                            diff = diff.max((s.col[0] - f[0]).abs() + (s.col[1] - f[1]).abs() + (s.col[2] - f[2]).abs());
                        } else {
                            first = Some(s.col);
                        }
                    }
                }
            }
            varies.insert(name, diff);
        }
        for n in ["brick_tan", "brick_red", "concrete_clean", "stucco_white_dirty", "roof_silver", "roof_gravel", "metal_galv", "metal_white", "metal_rust", "wood_tank", "plastic_white", "paint_red", "asphalt", "concrete_sidewalk", "pavers_brick", "kit_insul", "kit_cardboard", "kit_leaf", "kit_paper", "kit_board", "kit_cedar"] {
            assert!(varies[n] > 1e-3, "{n}: nao muda com rnd (diff {})", varies[n]);
        }
    }

    #[test]
    fn glass_emits_warm_light_and_panes_differ() {
        let m = maps();
        let mut lit = 0;
        let mut warm = 0;
        for i in 0..60 {
            let rnd = i as f32 / 60.0 + 0.011;
            let c = ShadeCtx { uv: [0.37, 0.61], pos: [rnd * 4.0, 1.0, 2.0], normal: [0.0, -1.0, 0.0], rnd, obj_rnd: rnd * 0.61, flat: false, maps: m };
            let s = shade("glass_window", &c);
            assert!(s.rough < 0.2 && s.spec > 0.9);
            if s.emit_s > 0.01 {
                lit += 1;
                assert!(s.emit[0] > 0.8 && s.emit[1] > 0.5, "cor da luz acesa: {:?}", s.emit);
                // the kit's warm ramp runs from orange to cool white; most panes stay warm
                if s.emit[0] > s.emit[2] {
                    warm += 1;
                }
            } else {
                assert_eq!(s.emit_s, 0.0);
            }
        }
        assert!(lit >= 1, "nenhum vidro aceso em 60 tentativas");
        assert!(warm >= 1 && warm * 2 >= lit, "luz acesa deveria ser predominantemente quente: {warm}/{lit}");
        // tower panes are mostly unlit (threshold .945)
        let mut tower_lit = 0;
        for i in 0..100 {
            let rnd = i as f32 / 100.0 + 0.007;
            let c = ShadeCtx { uv: [0.5, 1.3], pos: [0.0, 0.0, 1.5], normal: [0.0, -1.0, 0.0], rnd, obj_rnd: 0.0, flat: false, maps: m };
            if shade("glass_tower", &c).emit_s > 0.01 {
                tower_lit += 1;
            }
        }
        assert!(tower_lit < 20, "glass_tower aceso demais: {tower_lit}/100");
        // curtain wall: neighbouring cells of one face (same rnd) differ (blind / room / lit state)
        let base = ShadeCtx { uv: [0.5, 0.8], pos: [0.0, 0.0, 1.0], normal: [0.0, -1.0, 0.0], rnd: 0.42, obj_rnd: 0.0, flat: false, maps: m };
        let mut prev = shade("glass_tower", &base);
        let mut distinct = 0;
        for i in 1..10 {
            let c = ShadeCtx { uv: [0.5 + i as f32 * 1.65, 0.8], ..base };
            let s = shade("glass_tower", &c);
            let d: f32 = (0..3).map(|k| (s.col[k] - prev.col[k]).abs()).sum::<f32>() + (s.emit_s - prev.emit_s).abs();
            if d > 0.003 {
                distinct += 1;
            }
            prev = s;
        }
        assert!(distinct >= 5, "panes vizinhos da torre iguais demais: {distinct}");
        // windows: each stamped window face has its own rnd; different rnd values give different
        // blinds / curtains / rooms (local UVs of the 1.2 × 1.7 m window box)
        let wbase = ShadeCtx { uv: [0.3, 1.1], pos: [0.0, 0.0, 1.0], normal: [0.0, -1.0, 0.0], rnd: 0.11, obj_rnd: 0.0, flat: false, maps: m };
        let mut prev = shade("glass_window", &wbase);
        let mut wdistinct = 0;
        for i in 1..10 {
            let c = ShadeCtx { rnd: 0.11 + i as f32 * 0.091, ..wbase };
            let s = shade("glass_window", &c);
            let d: f32 = (0..3).map(|k| (s.col[k] - prev.col[k]).abs()).sum::<f32>() + (s.emit_s - prev.emit_s).abs();
            if d > 0.003 {
                wdistinct += 1;
            }
            prev = s;
        }
        assert!(wdistinct >= 5, "janelas com rnd diferentes iguais demais: {wdistinct}");
    }

    #[test]
    fn decals_have_alpha_and_glass_skylight_roughness() {
        let m = maps();
        let mut c = ShadeCtx { uv: [0.5, 0.5], pos: [0.0, 0.0, 10.0], normal: [0.0, 0.0, 1.0], rnd: 0.3, obj_rnd: 0.0, flat: true, maps: m };
        let ctr = shade("kit_puddle", &c);
        assert!(ctr.alpha > 0.5 && ctr.rough < 0.1, "poca: centro opaco e liso ({})", ctr.alpha);
        let st = shade("kit_stain", &c);
        assert!(st.alpha > 0.2, "mancha: centro visivel");
        c.uv = [0.02, 0.02];
        assert!(shade("kit_puddle", &c).alpha < 0.05, "poca: borda transparente");
        assert!(shade("kit_stain", &c).alpha < 0.05, "mancha: borda transparente");
        let sk = shade("glass_skylight", &c);
        assert!(sk.rough > 0.06 && sk.rough < 0.45);
    }

    #[test]
    fn weather_streaks_and_splash_zone() {
        let m = maps();
        let low = ShadeCtx { uv: [1.2, 2.0], pos: [1.2, 0.0, 1.0], normal: [0.0, -1.0, 0.0], rnd: 0.3, obj_rnd: 0.0, flat: false, maps: m };
        let high = ShadeCtx { pos: [1.2, 0.0, 30.0], ..low };
        let flatc = ShadeCtx { flat: true, normal: [0.0, 0.0, 1.0], ..low };
        // streaks are zero on flat faces and non-zero on walls
        let sf = G::new(&flatc).streak(8.0, None);
        assert_eq!(sf, [0.0, 0.0, 0.0]);
        let mut any = 0.0f32;
        for (x, z) in [(1.2f32, 2.0f32), (3.7, 4.1), (8.2, 1.3), (5.5, 6.6)] {
            let c = ShadeCtx { uv: [x, z], pos: [x, 0.0, z], normal: [0.0, -1.0, 0.0], rnd: 0.3, obj_rnd: 0.0, flat: false, maps: m };
            let s = G::new(&c).streak(8.0, None);
            any += s[0] + s[1] + s[2];
        }
        assert!(any > 1e-4, "streaks zerado em paredes");
        // the splash zone darkens the lowest 5 m (no soot/rust/pale so only the base term acts)
        let g1 = G::new(&low);
        let g2 = G::new(&high);
        let (c1, d1) = weather(&g1, [0.5, 0.5, 0.5], 0.5, 0.0, 0.0, true);
        let (c2, d2) = weather(&g2, [0.5, 0.5, 0.5], 0.5, 0.0, 0.0, true);
        assert!(d1 > d2 && c1[0] < c2[0], "zona de respingo: {d1} vs {d2}");
        // and a real brick differs between z = 1 and z = 30, with bump on both
        let a = shade("brick_red", &low);
        let b = shade("brick_red", &high);
        assert!(a.bump_s > 0.0 && (a.bump_s - b.bump_s).abs() < 1e-9);
        assert!((a.col[0] - b.col[0]).abs() + (a.col[1] - b.col[1]).abs() + (a.col[2] - b.col[2]).abs() > 1e-3);
        // roof materials keep bump depths in metres and can be metallic (clean silver is);
        // galvanised steel is always metallic; glass does not bump
        let r = shade("roof_silver", &flatc);
        assert!(r.bump_s > 0.0 && r.metal >= 0.0);
        let z = shade("metal_galv", &low);
        assert!(z.metal > 0.4 && z.spec > 0.9 && z.bump_s > 0.0);
        let g = shade("glass_window", &low);
        assert_eq!(g.bump_s, 0.0);
    }

    #[test]
    fn png_export_and_preview() {
        let m = maps();
        let dir = std::env::temp_dir().join(format!("cinematica_surf_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let n = previews_to_dir(&dir, 24, m).unwrap();
        assert_eq!(n, BUILTIN.len());
        let p = dir.join("brick_red.png");
        assert!(p.exists() && std::fs::metadata(&p).unwrap().len() > 50);
        let mp = dir.join("grime16.png");
        m.get("grime").unwrap().write_png(&mp).unwrap();
        assert!(mp.exists() && std::fs::metadata(&mp).unwrap().len() > 500);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "benchmark: cargo test --release -p cinematica shade_hot_path -- --ignored --nocapture"]
    fn shade_hot_path_bench() {
        let m = maps();
        let names = ["brick_red", "concrete_clean", "roof_silver", "asphalt", "glass_window", "metal_galv", "kit_cedar", "stucco_white_dirty"];
        let t0 = std::time::Instant::now();
        let mut acc = 0.0f32;
        let n = 200_000usize;
        for i in 0..n {
            let name = names[i % names.len()];
            let f = i as f32 * 0.013;
            let c = ShadeCtx { uv: [f, f * 0.7], pos: [f * 0.5, 3.0, f * 0.9], normal: [0.0, -1.0, 0.0], rnd: (i % 97) as f32 / 97.0, obj_rnd: 0.0, flat: false, maps: m };
            let s = shade(name, &c);
            acc += s.col[0] + s.bump;
        }
        let dt = t0.elapsed().as_secs_f64();
        println!("{n} shade() em {:.1} ms ({:.0} ns/chamada), acc={acc}", dt * 1000.0, dt * 1e9 / n as f64);
    }
}
