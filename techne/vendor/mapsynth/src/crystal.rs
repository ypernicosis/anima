// SPDX-License-Identifier: MPL-2.0
//! Resolution-invariant 3D cleavage crystal and angular gravel holographic engine.
//!
//! Generates multi-scale packed polyhedral clasts (primary gravel/crystals plus
//! interstitial fine chips), per-grain rotated cleavage half-space SDFs (cubic,
//! hexagonal, conchoidal glassy fracture, and angular plagioclase), conchoidal
//! ripple bands, grain-local crazing micro-cracks, chipped arris highlights,
//! crevice AO, wetness darkening, and `px`-attenuated micro-facet glints.
//!
//! Every length is in physical metres; `px` is the pixel footprint at the
//! sample point so sub-pixel detail collapses smoothly into perceptual
//! roughness (variance transfer) instead of aliasing.
//!
//! Mirrors `src/shaders/crystal.wgsl` function for function.

use crate::field::Field;
use crate::holo::{
    cross3, dot3, hash3, keep, lerp3, norm3, ss, three_f32, unit_f32, GristGrainDescriptor,
    HoloSample,
};
use crate::material::Material;

/// WGSL twin of this engine (standalone, `cry_`-prefixed helpers, zero bindings).
pub const CRYSTAL_WGSL: &str = include_str!("shaders/crystal.wgsl");

/// Supported crystal and fractured-gravel mineral archetypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum CrystalKind {
    /// Volcanic glassy shards with curved conchoidal fracture, crazing, and razor glints.
    Obsidian = 0,
    /// Dense dark angular volcanic gravel with plagioclase facets and dusty crevices.
    Basalt = 1,
    /// Deep teal/aquamarine cubic-orthorhombic crystal cluster with stepped cleavage ledges.
    TealMineral = 2,
    /// Translucent milky-warm hexagonal prism quartz with growth striations and high sparkle.
    Quartz = 3,
}

impl CrystalKind {
    /// Every archetype in `repr(u32)` order.
    pub const ALL: [CrystalKind; 4] = [
        CrystalKind::Obsidian,
        CrystalKind::Basalt,
        CrystalKind::TealMineral,
        CrystalKind::Quartz,
    ];

    /// Stable lowercase identifier.
    #[inline]
    pub const fn name(self) -> &'static str {
        match self {
            CrystalKind::Obsidian => "obsidian",
            CrystalKind::Basalt => "basalt",
            CrystalKind::TealMineral => "teal_mineral",
            CrystalKind::Quartz => "quartz",
        }
    }

    /// Grain descriptor ready for `foreplay-iguazu::Grist`.
    #[inline]
    pub fn grist_descriptor(self) -> GristGrainDescriptor {
        grist_descriptor(self)
    }
}

/// Physical parameters controlling crystal/gravel packing and surface state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrystalParams {
    /// Primary clast/crystal cell spacing in metres (e.g. `0.025` = 2.5 cm).
    pub grain_scale_m: f32,
    /// Peak-to-trough structural relief in metres (e.g. `0.012` = 1.2 cm).
    pub relief_m: f32,
    /// Internal micro-crack / crazing density in `[0, 1]`.
    pub crack_density: f32,
    /// Surface wetness / pore saturation in `[0, 1]`.
    pub wet: f32,
    /// Edge rounding / tumbler wear in `[0, 1]`.
    pub wear: f32,
    /// Deterministic seed offset.
    pub seed: u32,
}

impl Default for CrystalParams {
    fn default() -> Self {
        Self::preset(CrystalKind::Obsidian)
    }
}

impl CrystalParams {
    /// Archetype-calibrated default physical parameters.
    #[inline]
    pub const fn preset(kind: CrystalKind) -> Self {
        match kind {
            CrystalKind::Obsidian => Self {
                grain_scale_m: 0.024,
                relief_m: 0.012,
                crack_density: 0.58,
                wet: 0.14,
                wear: 0.05,
                seed: 101,
            },
            CrystalKind::Basalt => Self {
                grain_scale_m: 0.026,
                relief_m: 0.012,
                crack_density: 0.22,
                wet: 0.16,
                wear: 0.26,
                seed: 202,
            },
            CrystalKind::TealMineral => Self {
                grain_scale_m: 0.022,
                relief_m: 0.013,
                crack_density: 0.42,
                wet: 0.15,
                wear: 0.05,
                seed: 303,
            },
            CrystalKind::Quartz => Self {
                grain_scale_m: 0.025,
                relief_m: 0.013,
                crack_density: 0.34,
                wet: 0.10,
                wear: 0.10,
                seed: 404,
            },
        }
    }
}

/// Emit the `foreplay-iguazu::Grist` grain descriptor for a crystal archetype.
pub fn grist_descriptor(kind: CrystalKind) -> GristGrainDescriptor {
    match kind {
        CrystalKind::Obsidian => GristGrainDescriptor {
            name: "obsidian_gravel",
            grain_radius_m: 0.014,
            aspect: [1.0, 0.72, 0.55],
            cleavage_planes: 5,
            angularity: 0.94,
            face_rough: 0.12,
            glint_density: 0.82,
            wet_darken: 0.58,
            color_a: [0.022, 0.024, 0.030],
            color_b: [0.068, 0.074, 0.088],
            min_px: 1.5,
        },
        CrystalKind::Basalt => GristGrainDescriptor {
            name: "basalt_gravel",
            grain_radius_m: 0.016,
            aspect: [1.0, 0.82, 0.68],
            cleavage_planes: 5,
            angularity: 0.74,
            face_rough: 0.60,
            glint_density: 0.30,
            wet_darken: 0.42,
            color_a: [0.085, 0.090, 0.098],
            color_b: [0.165, 0.162, 0.155],
            min_px: 1.5,
        },
        CrystalKind::TealMineral => GristGrainDescriptor {
            name: "teal_mineral_crystal",
            grain_radius_m: 0.013,
            aspect: [1.0, 0.92, 0.86],
            cleavage_planes: 3,
            angularity: 0.90,
            face_rough: 0.16,
            glint_density: 0.88,
            wet_darken: 0.62,
            color_a: [0.030, 0.245, 0.265],
            color_b: [0.140, 0.560, 0.545],
            min_px: 1.5,
        },
        CrystalKind::Quartz => GristGrainDescriptor {
            name: "quartz_crystal",
            grain_radius_m: 0.015,
            aspect: [1.0, 0.68, 0.68],
            cleavage_planes: 6,
            angularity: 0.86,
            face_rough: 0.20,
            glint_density: 0.92,
            wet_darken: 0.70,
            color_a: [0.580, 0.565, 0.540],
            color_b: [0.810, 0.825, 0.840],
            min_px: 1.5,
        },
    }
}

#[inline]
fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn mul3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn basis_from_hash(h: u32) -> [[f32; 3]; 3] {
    let r0 = three_f32(h);
    let r1 = three_f32(h.wrapping_mul(0x9e37_79b1) ^ (h >> 11));
    let mut a = [r0[0] * 2.0 - 1.0, r0[1] * 2.0 - 1.0, r0[2] * 2.0 - 1.0];
    if dot3(a, a) < 1e-4 {
        a = [1.0, 0.0, 0.0];
    }
    let u = norm3(a);
    let mut raw_v = [r1[0] * 2.0 - 1.0, r1[1] * 2.0 - 1.0, r1[2] * 2.0 - 1.0];
    if cross3(u, raw_v).iter().map(|c| c * c).sum::<f32>() < 1e-4 {
        raw_v = if u[2].abs() < 0.8 {
            [0.0, 0.0, 1.0]
        } else {
            [0.0, 1.0, 0.0]
        };
    }
    let w = norm3(cross3(u, raw_v));
    let v = cross3(w, u);
    [u, v, w]
}

#[inline]
fn to_local(b: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [dot3(b[0], v), dot3(b[1], v), dot3(b[2], v)]
}

#[inline]
fn to_world(b: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        b[0][0] * v[0] + b[1][0] * v[1] + b[2][0] * v[2],
        b[0][1] * v[0] + b[1][1] * v[1] + b[2][1] * v[2],
        b[0][2] * v[0] + b[1][2] * v[1] + b[2][2] * v[2],
    ]
}

#[inline]
fn clamp01_finite(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_normal(n: [f32; 3]) -> [f32; 3] {
    if !n[0].is_finite() || !n[1].is_finite() || !n[2].is_finite() {
        return [0.0, 0.0, 1.0];
    }
    let m = n[0].abs().max(n[1].abs()).max(n[2].abs());
    if !m.is_finite() || m < 1e-8 {
        return [0.0, 0.0, 1.0];
    }
    norm3([n[0] / m, n[1] / m, n[2] / m])
}

#[inline]
fn safe_coord(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(-1.0e15, 1.0e15)
    } else {
        0.0
    }
}

#[inline]
fn safe_cell(ix: f32) -> i32 {
    if ix.is_finite() {
        (ix.clamp(-1.0e15, 1.0e15) as i64) as i32
    } else {
        0
    }
}

#[inline]
fn hash_corner(x: i32, y: i32, z: i32, f: [f32; 3], ox: i32, oy: i32, oz: i32) -> f32 {
    let g = three_f32(hash3(x.wrapping_add(ox), y.wrapping_add(oy), z.wrapping_add(oz)));
    2.6 * ((g[0] - 0.5) * (f[0] - ox as f32)
        + (g[1] - 0.5) * (f[1] - oy as f32)
        + (g[2] - 0.5) * (f[2] - oz as f32))
}

#[inline]
fn noise3(p: [f32; 3]) -> f32 {
    let p = [safe_coord(p[0]), safe_coord(p[1]), safe_coord(p[2])];
    let ix = p[0].floor();
    let iy = p[1].floor();
    let iz = p[2].floor();
    let f = [p[0] - ix, p[1] - iy, p[2] - iz];
    let ux = f[0] * f[0] * f[0] * (f[0] * (f[0] * 6.0 - 15.0) + 10.0);
    let uy = f[1] * f[1] * f[1] * (f[1] * (f[1] * 6.0 - 15.0) + 10.0);
    let uz = f[2] * f[2] * f[2] * (f[2] * (f[2] * 6.0 - 15.0) + 10.0);
    let (cx, cy, cz) = (safe_cell(ix), safe_cell(iy), safe_cell(iz));

    let c000 = hash_corner(cx, cy, cz, f, 0, 0, 0);
    let c100 = hash_corner(cx, cy, cz, f, 1, 0, 0);
    let c010 = hash_corner(cx, cy, cz, f, 0, 1, 0);
    let c110 = hash_corner(cx, cy, cz, f, 1, 1, 0);
    let c001 = hash_corner(cx, cy, cz, f, 0, 0, 1);
    let c101 = hash_corner(cx, cy, cz, f, 1, 0, 1);
    let c011 = hash_corner(cx, cy, cz, f, 0, 1, 1);
    let c111 = hash_corner(cx, cy, cz, f, 1, 1, 1);

    let a0 = c000 + (c100 - c000) * ux;
    let a1 = c010 + (c110 - c010) * ux;
    let b0 = c001 + (c101 - c001) * ux;
    let b1 = c011 + (c111 - c011) * ux;
    let a = a0 + (a1 - a0) * uy;
    let b = b0 + (b1 - b0) * uy;
    a + (b - a) * uz
}

#[inline]
fn fbm3(p: [f32; 3]) -> f32 {
    noise3(p)
        + 0.5 * noise3([p[0] * 2.03 + 17.3, p[1] * 2.03 + 5.1, p[2] * 2.03 + 9.7])
        + 0.25 * noise3([p[0] * 4.11 + 3.7, p[1] * 4.11 + 41.3, p[2] * 4.11 + 23.9])
}

/// 3D Voronoi cell returning `(edge_plane_dist, local_vec_from_center, cell_hash)`.
/// `edge_plane_dist` is the exact signed distance to the nearest bisector wall in cell units.
#[inline]
fn voronoi3(q: [f32; 3], seed: i32, jitter: f32) -> (f32, [f32; 3], u32) {
    let q = [safe_coord(q[0]), safe_coord(q[1]), safe_coord(q[2])];
    let ix = q[0].floor();
    let iy = q[1].floor();
    let iz = q[2].floor();
    let f = [q[0] - ix, q[1] - iy, q[2] - iz];
    let (cx, cy, cz) = (safe_cell(ix), safe_cell(iy), safe_cell(iz));

    let mut d0 = 9.0f32;
    let mut r0 = [0.0f32; 3];
    let mut h0 = 0u32;
    let mut idx0 = 0usize;
    let base_off = 0.5 * (1.0 - jitter);
    let fx = f[0] - base_off;
    let fy = f[1] - base_off;
    let fz = f[2] - base_off;

    // Store cell vectors and squared distances to evaluate planar bisector distances
    // without calling sqrt() in either loop (only one sqrt() at return).
    let mut pts = [[0.0f32; 3]; 27];
    let mut d2s = [0.0f32; 27];
    let mut idx = 0usize;

    for oz in -1..=1 {
        let ozf = oz as f32 - fz;
        for oy in -1..=1 {
            let oyf = oy as f32 - fy;
            for ox in -1..=1 {
                let h = hash3(
                    cx.wrapping_add(ox),
                    cy.wrapping_add(oy),
                    cz.wrapping_add(oz).wrapping_add(seed),
                );
                let g = three_f32(h);
                let px = ox as f32 + g[0] * jitter - fx;
                let py = oyf + g[1] * jitter;
                let pz = ozf + g[2] * jitter;
                let r = [px, py, pz];
                let d2 = dot3(r, r);
                pts[idx] = r;
                d2s[idx] = d2;
                if d2 < d0 {
                    d0 = d2;
                    r0 = r;
                    h0 = h;
                    idx0 = idx;
                }
                idx += 1;
            }
        }
    }

    let mut edge_sq = 81.0f32;
    for i in 0..27 {
        if i == idx0 {
            continue;
        }
        let r = pts[i];
        let diff = sub3(r, r0);
        let dl2 = dot3(diff, diff);
        if dl2 > 1e-6 {
            // Exact identity: 0.5 * (r + r0) . (r - r0) == 0.5 * (|r|^2 - |r0|^2).
            let num = 0.5 * (d2s[i] - d0).max(0.0);
            let num2 = num * num;
            if num2 < edge_sq * dl2 {
                edge_sq = num2 / dl2;
            }
        }
    }

    // Vector from cell center to sample point is -r0.
    (edge_sq.sqrt().min(9.0), [-r0[0], -r0[1], -r0[2]], h0)
}

#[inline]
fn update_plane(
    n: [f32; 3],
    p: [f32; 3],
    offset: f32,
    best_d: &mut f32,
    second_d: &mut f32,
    best_n: &mut [f32; 3],
    second_n: &mut [f32; 3],
) {
    let d = dot3(p, n) - offset;
    if d > *best_d {
        *second_d = *best_d;
        *second_n = *best_n;
        *best_d = d;
        *best_n = n;
    } else if d > *second_d {
        *second_d = d;
        *second_n = n;
    }
}

/// Cleavage half-space SDF evaluated in the grain's crystal-lattice frame.
/// Returns `(half_space_d, ridge_dist, facet_normal_local, stepped_height, facet_id)`.
#[inline]
fn cleavage_sdf(
    kind: CrystalKind,
    v: [f32; 3],
    h_grain: u32,
    wear: f32,
) -> (f32, f32, [f32; 3], f32, u32) {
    let r = three_f32(h_grain.wrapping_mul(0x85eb_ca6b) ^ (h_grain >> 13));
    let mut best_d = -9.0f32;
    let mut second_d = -9.0f32;
    let mut best_n = [0.0f32, 0.0, 1.0];
    let mut second_n = [0.0f32, 0.0, 1.0];

    match kind {
        CrystalKind::TealMineral => {
            // Cubic cleavage planes + subtle octahedral corner chamfer.
            let sx = 0.24 + 0.09 * r[0];
            let sy = 0.24 + 0.09 * r[1];
            let sz = 0.22 + 0.08 * r[2];
            update_plane([1.0, 0.0, 0.0], v, sx, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([-1.0, 0.0, 0.0], v, sx, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([0.0, 1.0, 0.0], v, sy, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([0.0, -1.0, 0.0], v, sy, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([0.0, 0.0, 1.0], v, sz, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([0.0, 0.0, -1.0], v, sz, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            // Octahedral truncation.
            let s111 = 0.34 + 0.07 * r[2];
            let inv_s3 = 0.577_350_26;
            update_plane([inv_s3, inv_s3, inv_s3], v, s111, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([-inv_s3, inv_s3, inv_s3], v, s111, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([inv_s3, -inv_s3, inv_s3], v, s111, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([-inv_s3, -inv_s3, inv_s3], v, s111, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
        }
        CrystalKind::Quartz => {
            // 6-fold hexagonal prism + rhombohedral pyramid cap.
            let pr = 0.21 + 0.07 * r[0];
            let c60 = 0.5f32;
            let s60 = 0.866_025_4f32;
            update_plane([1.0, 0.0, 0.0], v, pr, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([-1.0, 0.0, 0.0], v, pr, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([c60, s60, 0.0], v, pr, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([-c60, s60, 0.0], v, pr, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([c60, -s60, 0.0], v, pr, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([-c60, -s60, 0.0], v, pr, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            // Rhombohedral termination cap.
            let cap = 0.28 + 0.08 * r[1];
            let cr = 0.625f32;
            let sr = 0.780_624_7f32;
            update_plane([sr, 0.0, cr], v, cap, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([-sr * 0.5, sr * 0.866_025_4, cr], v, cap, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([-sr * 0.5, -sr * 0.866_025_4, cr], v, cap, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane([0.0, 0.0, -1.0], v, 0.30, &mut best_d, &mut second_d, &mut best_n, &mut second_n);
        }
        CrystalKind::Obsidian => {
            // Sharp conchoidal glassy shards (5 asymmetric acute fracture planes).
            let p0 = norm3([0.12 + 0.25 * (r[0] - 0.5), 0.10 + 0.25 * (r[1] - 0.5), 0.94]);
            let p1 = norm3([0.82, 0.36 * (r[1] - 0.5), 0.48 + 0.20 * r[2]]);
            let p2 = norm3([-0.74, 0.48, 0.46]);
            let p3 = norm3([-0.24, -0.84, 0.49]);
            let p4 = norm3([0.52, -0.68, 0.52]);
            update_plane(p0, v, 0.22 + 0.06 * r[0], &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane(p1, v, 0.20 + 0.07 * r[1], &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane(p2, v, 0.21 + 0.06 * r[2], &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane(p3, v, 0.20 + 0.05 * r[0], &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane(p4, v, 0.22 + 0.05 * r[1], &mut best_d, &mut second_d, &mut best_n, &mut second_n);
        }
        CrystalKind::Basalt => {
            // Angular plagioclase/columnar rock facets (5 broader planes).
            let p0 = norm3([0.08 * (r[0] - 0.5), 0.08 * (r[1] - 0.5), 0.99]);
            let p1 = norm3([0.62, 0.24, 0.74]);
            let p2 = norm3([-0.58, 0.38, 0.72]);
            let p3 = norm3([-0.20, -0.64, 0.74]);
            let p4 = norm3([0.42, -0.52, 0.74]);
            update_plane(p0, v, 0.24 + 0.06 * r[2], &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane(p1, v, 0.23 + 0.06 * r[0], &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane(p2, v, 0.23 + 0.06 * r[1], &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane(p3, v, 0.24 + 0.05 * r[2], &mut best_d, &mut second_d, &mut best_n, &mut second_n);
            update_plane(p4, v, 0.24 + 0.05 * r[0], &mut best_d, &mut second_d, &mut best_n, &mut second_n);
        }
    }

    let ridge = (best_d - second_d).max(0.0);
    // Discrete facet id from dominant normal direction signs.
    let fid = (if best_n[0] > 0.25 { 1u32 } else if best_n[0] < -0.25 { 2 } else { 0 })
        | (if best_n[1] > 0.25 { 4 } else if best_n[1] < -0.25 { 8 } else { 0 })
        | (if best_n[2] > 0.25 { 16 } else if best_n[2] < -0.25 { 32 } else { 0 });

    // Micro-chamfer ridge normal blend so edges catch light organically instead of razor-cut steps.
    let chamfer_w = match kind {
        CrystalKind::Basalt => 0.032 + 0.055 * wear,
        CrystalKind::Obsidian => 0.010 + 0.025 * wear,
        CrystalKind::Quartz => 0.012 + 0.024 * wear,
        CrystalKind::TealMineral => 0.008 + 0.020 * wear,
    };
    let ridge_mix = 0.5 * ss(0.0, chamfer_w, ridge) + 0.5;
    let out_n = norm3(lerp3(second_n, best_n, ridge_mix));

    // Stepped cleavage ledge height for TealMineral; smooth facet height for others.
    let stepped = match kind {
        CrystalKind::TealMineral => {
            let phase = (best_d + 0.4) * 14.0;
            let base = phase.floor();
            let frac = (phase - base).clamp(0.0, 1.0);
            let f2 = frac * frac;
            base / 14.0 + (f2 * f2) / 14.0
        }
        CrystalKind::Obsidian => {
            // Concave glassy conchoidal dish across the face.
            let cup = 0.22 * (dot3(v, v) - best_d * best_d).max(0.0);
            best_d - cup
        }
        _ => best_d,
    };

    (best_d, ridge, out_n, stepped, fid)
}

/// Evaluate 3D grain-local internal crazing/micro-crack network.
/// Returns `(crack_depth, crack_grad_local)`.
#[inline]
fn craze_cracks(
    v_local: [f32; 3],
    grain_seed: i32,
    density: f32,
    scale_m: f32,
    px: f32,
) -> (f32, [f32; 3]) {
    if density <= 0.01 {
        return (0.0, [0.0; 3]);
    }
    let k1 = keep(scale_m * 0.09, px);
    if k1 <= 0.0 {
        return (0.0, [0.0; 3]);
    }
    let freq = 2.4 + 2.2 * density;
    // Domain-warp local coords so fracture lines curve & jag naturally like real obsidian/mineral crazing.
    let warp_p = mul3(v_local, 5.8);
    let warp = [
        noise3(add3(warp_p, [1.7, 9.2, 3.1])),
        noise3(add3(warp_p, [8.3, 2.8, 5.7])),
        noise3(add3(warp_p, [4.1, 6.4, 1.9])),
    ];
    let warped = add3(v_local, mul3(warp, 0.11));
    let p = mul3(warped, freq);
    let (e1, r1, h1) = voronoi3_fast(p, grain_seed.wrapping_add(991));
    let w1 = 0.020 + 0.020 * density;
    // Gate fractures sparsely so clean glassy facets remain dramatic alongside hairline cracks.
    let crack_gate = ss(0.32, 0.68, unit_f32(h1.wrapping_mul(0x27d4_eb2d)) + density * 0.42);
    let c1 = (1.0 - ss(0.0, w1, e1)) * crack_gate * k1;

    // Fine secondary craze web inside shattered blocks.
    let k2 = keep(scale_m * 0.028, px);
    let mut c2 = 0.0f32;
    if k2 > 0.0 {
        let p2 = mul3([warped[0] + 3.1, warped[1] - 1.7, warped[2] + 0.9], freq * 2.25);
        let (e2, _, h2) = voronoi3_fast(p2, grain_seed.wrapping_add(2311));
        let active2 = ss(0.45, 0.80, unit_f32(h2.wrapping_mul(0x1656_67b1)) + density * 0.35);
        c2 = (1.0 - ss(0.0, w1 * 0.78, e2)) * active2 * k2 * 0.50;
    }

    let depth = (c1 + c2 * (1.0 - 0.5 * c1)).clamp(0.0, 1.0);
    // Tilt normal gently outward from the nearest Voronoi crack wall along local center direction.
    let grad = mul3(norm3(r1), c1 * 0.38 + c2 * 0.18);
    (depth, grad)
}

/// Fast 27-cell Voronoi returning approximate `(f2 - f1, r0, h0)` for micro-crack networks.
#[inline]
fn voronoi3_fast(q: [f32; 3], seed: i32) -> (f32, [f32; 3], u32) {
    let q = [safe_coord(q[0]), safe_coord(q[1]), safe_coord(q[2])];
    let ix = q[0].floor();
    let iy = q[1].floor();
    let iz = q[2].floor();
    let f = [q[0] - ix, q[1] - iy, q[2] - iz];
    let (cx, cy, cz) = (safe_cell(ix), safe_cell(iy), safe_cell(iz));

    let mut d0 = 9.0f32;
    let mut d1 = 9.0f32;
    let mut r0 = [0.0f32; 3];
    let mut h0 = 0u32;

    for oz in -1..=1 {
        for oy in -1..=1 {
            for ox in -1..=1 {
                let h = hash3(
                    cx.wrapping_add(ox),
                    cy.wrapping_add(oy),
                    cz.wrapping_add(oz).wrapping_add(seed),
                );
                let g = three_f32(h);
                let r = [
                    ox as f32 + g[0] - f[0],
                    oy as f32 + g[1] - f[1],
                    oz as f32 + g[2] - f[2],
                ];
                let d2 = dot3(r, r);
                if d2 < d0 {
                    d1 = d0;
                    d0 = d2;
                    r0 = r;
                    h0 = h;
                } else if d2 < d1 {
                    d1 = d2;
                }
            }
        }
    }
    ((d1.sqrt() - d0.sqrt()).max(0.0), [-r0[0], -r0[1], -r0[2]], h0)
}

#[inline]
fn max_plane(n: [f32; 3], p: [f32; 3], offset: f32, best_d: &mut f32) {
    let d = dot3(p, n) - offset;
    if d > *best_d {
        *best_d = d;
    }
}

/// Height-only cleavage half-space SDF (skips normals, ridges, chamfers, and facet IDs).
#[inline]
fn cleavage_sdf_height(kind: CrystalKind, v: [f32; 3], h_grain: u32) -> (f32, f32) {
    let r = three_f32(h_grain.wrapping_mul(0x85eb_ca6b) ^ (h_grain >> 13));
    let mut best_d = -9.0f32;

    match kind {
        CrystalKind::TealMineral => {
            // Exact algebraic fold of the 6 cubic + 4 octahedral half-space planes.
            let sx = 0.24 + 0.09 * r[0];
            let sy = 0.24 + 0.09 * r[1];
            let sz = 0.22 + 0.08 * r[2];
            let ax = v[0].abs();
            let ay = v[1].abs();
            let d_cube = (ax - sx).max(ay - sy).max(v[2].abs() - sz);
            let s111 = 0.34 + 0.07 * r[2];
            let d_oct = (ax + ay + v[2]) * 0.577_350_26 - s111;
            best_d = d_cube.max(d_oct);
        }
        CrystalKind::Quartz => {
            // Exact algebraic fold of the 6 hexagonal prism planes + 4 cap planes.
            let pr = 0.21 + 0.07 * r[0];
            let ax = v[0].abs();
            let ay = v[1].abs();
            let d_hex = ax.max(ax * 0.5 + ay * 0.866_025_4) - pr;
            best_d = d_hex.max(-v[2] - 0.30);
            let cap = 0.28 + 0.08 * r[1];
            let cr = 0.625f32;
            let sr = 0.780_624_7f32;
            let cz = v[2] * cr - cap;
            let d_cap = (v[0] * sr + cz)
                .max((-0.5 * v[0] + 0.866_025_4 * v[1]) * sr + cz)
                .max((-0.5 * v[0] - 0.866_025_4 * v[1]) * sr + cz);
            if d_cap > best_d {
                best_d = d_cap;
            }
        }
        CrystalKind::Obsidian => {
            let p0 = norm3([0.12 + 0.25 * (r[0] - 0.5), 0.10 + 0.25 * (r[1] - 0.5), 0.94]);
            let p1 = norm3([0.82, 0.36 * (r[1] - 0.5), 0.48 + 0.20 * r[2]]);
            let p2 = norm3([-0.74, 0.48, 0.46]);
            let p3 = norm3([-0.24, -0.84, 0.49]);
            let p4 = norm3([0.52, -0.68, 0.52]);
            max_plane(p0, v, 0.22 + 0.06 * r[0], &mut best_d);
            max_plane(p1, v, 0.20 + 0.07 * r[1], &mut best_d);
            max_plane(p2, v, 0.21 + 0.06 * r[2], &mut best_d);
            max_plane(p3, v, 0.20 + 0.05 * r[0], &mut best_d);
            max_plane(p4, v, 0.22 + 0.05 * r[1], &mut best_d);
        }
        CrystalKind::Basalt => {
            let p0 = norm3([0.08 * (r[0] - 0.5), 0.08 * (r[1] - 0.5), 0.99]);
            let p1 = norm3([0.62, 0.24, 0.74]);
            let p2 = norm3([-0.58, 0.38, 0.72]);
            let p3 = norm3([-0.20, -0.64, 0.74]);
            let p4 = norm3([0.42, -0.52, 0.74]);
            max_plane(p0, v, 0.24 + 0.06 * r[2], &mut best_d);
            max_plane(p1, v, 0.23 + 0.06 * r[0], &mut best_d);
            max_plane(p2, v, 0.23 + 0.06 * r[1], &mut best_d);
            max_plane(p3, v, 0.24 + 0.05 * r[2], &mut best_d);
            max_plane(p4, v, 0.24 + 0.05 * r[0], &mut best_d);
        }
    }

    let stepped = match kind {
        CrystalKind::TealMineral => {
            const INV_14: f32 = 1.0 / 14.0;
            let phase = (best_d + 0.4) * 14.0;
            let base = phase.floor();
            let frac = (phase - base).clamp(0.0, 1.0);
            let f2 = frac * frac;
            (base + f2 * f2) * INV_14
        }
        CrystalKind::Obsidian => {
            let cup = 0.22 * (dot3(v, v) - best_d * best_d).max(0.0);
            best_d - cup
        }
        _ => best_d,
    };

    (best_d, stepped)
}

#[inline]
fn clast_h_frac(
    kind: CrystalKind,
    best_d: f32,
    stepped: f32,
    edge_u: f32,
    r_local_w: [f32; 3],
    rand3_0: f32,
    wear: f32,
) -> (f32, f32) {
    let crown_var = 0.72 + 0.34 * rand3_0;
    let bevel_w = 0.045 + 0.14 * wear;
    let wall_mask = ss(0.0, bevel_w, edge_u);
    let dome = (1.0 - (dot3(r_local_w, r_local_w) * 1.45).min(1.0)).max(0.0);
    let facet_lift = match kind {
        CrystalKind::TealMineral => 0.56 - stepped * 0.85,
        CrystalKind::Quartz => 0.52 - best_d * 0.90 + 0.12 * dome,
        CrystalKind::Obsidian => 0.50 - stepped * 1.05 + 0.14 * dome,
        CrystalKind::Basalt => 0.54 - best_d * 0.72 + 0.16 * dome,
    };
    ((facet_lift.clamp(0.08, 1.05) * wall_mask * crown_var).clamp(0.0, 1.05), wall_mask)
}

#[inline]
fn eval_clast_height(kind: CrystalKind, p: [f32; 3], scale_m: f32, seed_off: i32, wear: f32) -> f32 {
    let inv_s = 1.0 / scale_m.max(1e-5);
    let q = [p[0] * inv_s, p[1] * inv_s, p[2] * inv_s];
    let jitter = match kind {
        CrystalKind::TealMineral => 0.72,
        CrystalKind::Quartz => 0.78,
        _ => 0.88,
    };
    let (edge_u, r_local_w, h_grain) = voronoi3(q, seed_off, jitter);
    let rand3_0 = ((h_grain.wrapping_mul(0x9e37_79b1) ^ (h_grain >> 17)) & 1023) as f32 / 1023.0;
    let basis = basis_from_hash(h_grain);
    let v_local = to_local(&basis, r_local_w);
    let (best_d, stepped) = cleavage_sdf_height(kind, v_local, h_grain);
    clast_h_frac(kind, best_d, stepped, edge_u, r_local_w, rand3_0, wear).0
}

struct ClastBase {
    /// Local height fraction in `[0, 1.05]` relative to this scale's maximum height.
    h_frac: f32,
    /// Exact planar Voronoi edge distance in metres.
    edge_m: f32,
    /// Ridge distance between top two cleavage planes in cell units.
    ridge: f32,
    /// Analytical cleavage normal in world space.
    normal_w: [f32; 3],
    /// Grain rotation basis.
    basis: [[f32; 3]; 3],
    /// Local vector in grain crystal-lattice space.
    v_local: [f32; 3],
    /// Grain random tuple.
    rand3: [f32; 3],
    /// Grain hash.
    h_grain: u32,
    /// Dominant facet id.
    facet_id: u32,
    /// Grain tonal variation `[0, 1]`.
    tone: f32,
}

#[inline]
fn eval_clast_base(
    kind: CrystalKind,
    p: [f32; 3],
    scale_m: f32,
    seed_off: i32,
    wear: f32,
) -> ClastBase {
    let inv_s = 1.0 / scale_m.max(1e-5);
    let q = [p[0] * inv_s, p[1] * inv_s, p[2] * inv_s];
    let jitter = match kind {
        CrystalKind::TealMineral => 0.72,
        CrystalKind::Quartz => 0.78,
        _ => 0.88,
    };
    let (edge_u, r_local_w, h_grain) = voronoi3(q, seed_off, jitter);
    let edge_m = edge_u * scale_m;
    let rand3 = three_f32(h_grain.wrapping_mul(0x9e37_79b1) ^ (h_grain >> 17));
    let basis = basis_from_hash(h_grain);
    let v_local = to_local(&basis, r_local_w);

    let (best_d, ridge, n_local, stepped, facet_id) = cleavage_sdf(kind, v_local, h_grain, wear);
    let facet_n_w = norm3(to_world(&basis, n_local));
    let (h_frac, wall_mask) = clast_h_frac(kind, best_d, stepped, edge_u, r_local_w, rand3[0], wear);

    // Blend cleavage facet normal with rounded wall slope only close to the cell bevel.
    let wall_dir_w = norm3(mul3(r_local_w, 1.0));
    let wall_tilt = (1.0 - wall_mask) * (0.52 + 0.22 * (1.0 - wear));
    let base_n = norm3(add3(
        mul3(facet_n_w, 1.0 - wall_tilt * 0.45),
        mul3(wall_dir_w, wall_tilt * 0.72),
    ));

    ClastBase {
        h_frac,
        edge_m,
        ridge,
        normal_w: base_n,
        basis,
        v_local,
        rand3,
        h_grain,
        facet_id,
        tone: rand3[2],
    }
}

/// Evaluate ripple bands and grain-local crazing micro-cracks ONLY for the winning clast.
#[inline]
fn eval_clast_detail(
    kind: CrystalKind,
    base: &ClastBase,
    scale_m: f32,
    crack_density: f32,
    px: f32,
) -> (f32, [f32; 3], f32, [f32; 3]) {
    let ripple_amp = match kind {
        CrystalKind::Obsidian => 0.34,
        CrystalKind::Quartz => 0.22,
        CrystalKind::TealMineral => 0.22,
        CrystalKind::Basalt => 0.10,
    };
    let k_rip = keep(scale_m * 0.075, px);
    let mut ripple = 0.0f32;
    let mut ripple_n = [0.0f32; 3];
    if k_rip > 0.0 {
        let origin = [
            (base.rand3[0] - 0.5) * 0.9,
            (base.rand3[1] - 0.5) * 0.9,
            (base.rand3[2] - 0.5) * 0.9,
        ];
        let dv = sub3(base.v_local, origin);
        let dist = dot3(dv, dv).sqrt().max(1e-4);
        let freq = match kind {
            CrystalKind::Quartz => 48.0, // crisp growth striations
            CrystalKind::Obsidian => 34.0,
            CrystalKind::TealMineral => 28.0,
            CrystalKind::Basalt => 22.0,
        };
        let coord = match kind {
            CrystalKind::Quartz => base.v_local[2] * freq + base.rand3[0] * std::f32::consts::TAU,
            _ => dist * freq + 0.9 * noise3(mul3(base.v_local, 7.0)),
        };
        let wave = coord.sin();
        let dwave = coord.cos();
        ripple = wave * ripple_amp * k_rip;
        let dir_l = match kind {
            CrystalKind::Quartz => [0.0, 0.0, 1.0],
            _ => [dv[0] / dist, dv[1] / dist, dv[2] / dist],
        };
        let rip_n_gain = if matches!(kind, CrystalKind::Obsidian) { 0.22 } else { 0.20 };
        ripple_n = mul3(to_world(&base.basis, dir_l), -dwave * ripple_amp * k_rip * rip_n_gain);
    }

    let (crack, crack_n_l) = craze_cracks(
        base.v_local,
        (base.h_grain & 0x7fff_ffff) as i32,
        crack_density,
        scale_m,
        px,
    );
    let crack_n = to_world(&base.basis, crack_n_l);

    (ripple, ripple_n, crack, crack_n)
}

/// Fast height-only evaluation returning the exact macro/meso cleavage height
/// in physical metres without computing crazing cracks, ripples, glint, albedo,
/// roughness, or normals.
///
/// Matches `look(...).height` within `< 0.002 m` (differs only by the micro
/// ripple/crack `detail_h` perturbation).
pub fn height_only(
    kind: CrystalKind,
    p: [f32; 3],
    px: f32,
    params: &CrystalParams,
) -> f32 {
    if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
        return 0.0;
    }
    let px = if px.is_finite() {
        px.clamp(1e-7, 1e3)
    } else {
        1e-3
    };
    let scale0 = if params.grain_scale_m.is_finite() {
        params.grain_scale_m.clamp(1e-4, 1e3)
    } else {
        0.025
    };
    let scale1 = scale0 * 0.27;
    let relief = if params.relief_m.is_finite() {
        params.relief_m.clamp(1e-5, 1e2)
    } else {
        0.012
    };
    let wear = clamp01_finite(params.wear);
    let seed_i = params.seed as i32;

    let h0_frac = eval_clast_height(kind, p, scale0, seed_i, wear);
    let h0_m = h0_frac * relief;
    let k_s1 = keep(scale1 * 0.65, px);
    let macro_h = if k_s1 > 1e-4 && h0_frac < 0.50 * k_s1 {
        let h1_frac = eval_clast_height(
            kind,
            add3(p, [scale0 * 0.37, scale0 * 0.61, scale0 * 0.19]),
            scale1,
            seed_i.wrapping_add(7919),
            wear * 0.8,
        );
        let h1_m = h1_frac * relief * 0.56;
        h0_m.max(h1_m * 0.85 * k_s1)
    } else {
        h0_m
    };

    macro_h - 0.35 * relief
}

/// Evaluate the crystal/gravel holographic material at physical 3D point `p` (metres),
/// macro surface normal `n`, pixel footprint `px` (metres), and `params`.
pub fn look(
    kind: CrystalKind,
    p: [f32; 3],
    n: [f32; 3],
    px: f32,
    params: &CrystalParams,
) -> HoloSample {
    let nn = sanitize_normal(n);
    if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
        return HoloSample {
            normal: nn,
            ..HoloSample::default()
        };
    }
    let px = if px.is_finite() {
        px.clamp(1e-7, 1e3)
    } else {
        1e-3
    };
    let scale0 = if params.grain_scale_m.is_finite() {
        params.grain_scale_m.clamp(1e-4, 1e3)
    } else {
        0.025
    };
    let scale1 = scale0 * 0.27;
    let relief = if params.relief_m.is_finite() {
        params.relief_m.clamp(1e-5, 1e2)
    } else {
        0.012
    };
    let wear = clamp01_finite(params.wear);
    let wet = clamp01_finite(params.wet);
    let crack_d = clamp01_finite(params.crack_density);
    let seed_i = params.seed as i32;

    // Orthonormal surface basis for orienting cleavage normals cleanly around arbitrary `n`.
    let up_ref = if nn[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let t_vec = norm3(cross3(up_ref, nn));
    let b_vec = cross3(nn, t_vec);

    // Primary gravel/crystal clasts (detail evaluated only for the winning scale).
    let c0 = eval_clast_base(kind, p, scale0, seed_i, wear);

    let k_s0 = keep(scale0 * 0.72, px);
    let k_s1 = keep(scale1 * 0.65, px);
    let k_micro = keep(scale0 * 0.06, px);

    // Secondary chips dominate deep interstitial valleys; gate c1 strictly so we never
    // run Voronoi, cleavage, crazing cracks, or ripples on discarded fine chips.
    let h0_m = c0.h_frac * relief;
    let use_chip = ss(0.0022 * (scale0 / 0.025), 0.0005 * (scale0 / 0.025), c0.edge_m)
        * (1.0 - ss(0.55, 0.85, c0.h_frac))
        * k_s1;
    let c1_pos = add3(p, [scale0 * 0.37, scale0 * 0.61, scale0 * 0.19]);
    let c1_seed = seed_i.wrapping_add(7919);

    let (c1_base, h1_m, is_chip) = if k_s1 > 1e-4 && use_chip > 0.18 {
        let c1 = eval_clast_base(kind, c1_pos, scale1, c1_seed, wear * 0.8);
        let h1 = c1.h_frac * relief * 0.56;
        let wins = h1 > h0_m * 0.78 && use_chip > 0.45;
        (Some(c1), h1, wins)
    } else if k_s1 > 1e-4 && c0.h_frac < 0.50 * k_s1 {
        let h1 = eval_clast_height(kind, c1_pos, scale1, c1_seed, wear * 0.8) * relief * 0.56;
        (None, h1, false)
    } else {
        (None, 0.0, false)
    };

    let (win_edge_m, win_ridge, win_grain_h, win_facet_id, win_ripple, win_crack, win_tone, raw_n_w) =
        if is_chip {
            let c1 = c1_base.as_ref().expect("c1_base present when is_chip");
            let (ripple, ripple_n, crack, crack_n) =
                eval_clast_detail(kind, c1, scale1, crack_d * 0.7, px);
            (
                c1.edge_m,
                c1.ridge,
                c1.h_grain,
                c1.facet_id,
                ripple,
                crack,
                c1.tone,
                add3(c1.normal_w, add3(ripple_n, crack_n)),
            )
        } else {
            let (ripple, ripple_n, crack, crack_n) =
                eval_clast_detail(kind, &c0, scale0, crack_d, px);
            (
                c0.edge_m,
                c0.ridge,
                c0.h_grain,
                c0.facet_id,
                ripple,
                crack,
                c0.tone,
                add3(c0.normal_w, add3(ripple_n, crack_n)),
            )
        };

    // Macro-invariant physical height: primary clasts always anchor height across zooms.
    let detail_h = (win_ripple * 0.00045 - win_crack * 0.00085) * (relief / 0.012);
    let macro_h = h0_m.max(h1_m * 0.85 * k_s1);
    let height = macro_h - 0.35 * relief + detail_h;

    // Fine grit sparkle / micro-dust noise.
    let grit_n = if k_micro > 0.0 {
        fbm3(mul3(p, 1.0 / (scale0 * 0.055))) * k_micro
    } else {
        0.0
    };

    // Arris (chipped ridge / polyhedral edge) mask — razor-thin on crystalline bevels.
    let edge_norm = win_edge_m / if is_chip { scale1 } else { scale0 };
    let k_edge = keep(scale0 * 0.035, px);
    let (border_w, ridge_w, arris_mix) = match kind {
        CrystalKind::TealMineral => (0.020 + 0.022 * wear, 0.011 + 0.012 * wear, 0.36),
        CrystalKind::Obsidian => (0.030 + 0.028 * wear, 0.016 + 0.015 * wear, 0.26),
        CrystalKind::Quartz => (0.036 + 0.030 * wear, 0.020 + 0.016 * wear, 0.34),
        CrystalKind::Basalt => (0.044 + 0.035 * wear, 0.024 + 0.018 * wear, 0.20),
    };
    let arris_border = (1.0 - ss(0.0, border_w, edge_norm)) * k_edge;
    let arris_ridge = (1.0 - ss(0.0, ridge_w, win_ridge)) * k_edge;
    let arris = clamp01_finite(arris_border * 0.80 + arris_ridge);

    // Ambient crevice openness (deep valleys dark, crowns bright).
    let valley_ao = ss(0.0, 0.16, c0.edge_m / scale0);
    let crack_ao = 1.0 - 0.62 * win_crack;
    let height_ao = ss(0.0, 0.72, macro_h / relief);
    let open = (0.14 + 0.86 * (0.45 * valley_ao + 0.55 * height_ao) * crack_ao).clamp(0.04, 1.0);

    // Orient normal in hemisphere of macro `nn` and attenuate smoothly toward `nn` at far `px`.
    let n_sign = if dot3(raw_n_w, nn) < 0.0 { -1.0 } else { 1.0 };
    let oriented = norm3(mul3(raw_n_w, n_sign));
    // Project subtle micro perturbation into tangent basis for rock-solid arbitrary-normal support.
    let tilt_t = dot3(oriented, t_vec);
    let tilt_b = dot3(oriented, b_vec);
    let tilt_n = dot3(oriented, nn).max(0.28);
    let fine_tilt = grit_n * if matches!(kind, CrystalKind::Basalt) { 0.11 } else { 0.05 };
    let detail_gain = k_s0 * 0.86 + 0.14;
    let normal = norm3(add3(
        mul3(nn, tilt_n),
        add3(
            mul3(t_vec, (tilt_t + fine_tilt) * detail_gain),
            mul3(b_vec, (tilt_b - fine_tilt * 0.7) * detail_gain),
        ),
    ));

    // Per-archetype linear PBR albedo palette.
    let (base_a, base_b, arris_col, dust_col, base_rough, metal_base, glint_strength) = match kind {
        CrystalKind::Obsidian => (
            [0.008, 0.009, 0.012],
            [0.020, 0.022, 0.028],
            [0.115, 0.130, 0.165],
            [0.016, 0.016, 0.019],
            0.09,
            0.08,
            0.96,
        ),
        CrystalKind::Basalt => (
            [0.038, 0.040, 0.044],
            [0.072, 0.073, 0.074],
            [0.122, 0.120, 0.116],
            [0.082, 0.073, 0.062],
            0.60,
            0.02,
            0.28,
        ),
        CrystalKind::TealMineral => (
            [0.012, 0.165, 0.188],
            [0.072, 0.515, 0.490],
            [0.240, 0.680, 0.660],
            [0.015, 0.055, 0.062],
            0.13,
            0.05,
            0.94,
        ),
        CrystalKind::Quartz => (
            [0.435, 0.418, 0.392],
            [0.785, 0.798, 0.818],
            [0.920, 0.935, 0.950],
            [0.21, 0.18, 0.15],
            0.16,
            0.02,
            0.96,
        ),
    };

    // Per-grain mineral tone dominates; cleavage plane adds only subtle variation blended across
    // ridges so adjacent faces separate via Fresnel/roughness rather than harsh painted stripes.
    let facet_hash = unit_f32(
        win_grain_h
            .wrapping_mul(0x27d4_eb2d)
            .wrapping_add(win_facet_id.wrapping_mul(0x1656_67b1)),
    );
    let (facet_weight, rip_albedo_gain) = match kind {
        CrystalKind::Obsidian => (0.14, 0.06),
        CrystalKind::Basalt => (0.12, 0.05),
        CrystalKind::TealMineral => (0.18, 0.08),
        CrystalKind::Quartz => (0.16, 0.06),
    };
    let facet_blend = ss(0.0, 0.04, win_ridge);
    let facet_var = clamp01_finite(
        win_tone * (1.0 - facet_weight) + (0.5 + (facet_hash - 0.5) * facet_blend) * facet_weight,
    );
    let mut albedo = lerp3(base_a, base_b, facet_var);

    // Subtle conchoidal ripple shading (main readability comes from curved normal/Fresnel).
    let ripple_shade = 1.0 + win_ripple * rip_albedo_gain;
    albedo = mul3(albedo, ripple_shade.max(0.75));

    if matches!(kind, CrystalKind::TealMineral) {
        let edge_glow = ss(0.0, 0.06, win_ridge) * (1.0 - ss(0.06, 0.18, win_ridge));
        albedo = lerp3(albedo, [0.16, 0.66, 0.62], edge_glow * 0.18 * k_s0);
    }

    // Chipped arris highlight on sharp crystal corners.
    albedo = lerp3(albedo, arris_col, arris * arris_mix);

    // Dusty crevice sediment in deep pockets + crack shadow darkening.
    let dust_mask = (1.0 - valley_ao) * (1.0 - 0.55 * wet) * 0.68;
    albedo = lerp3(albedo, dust_col, dust_mask);
    albedo = mul3(albedo, 1.0 - 0.52 * win_crack);
    albedo = mul3(albedo, (0.48 + 0.52 * open).clamp(0.18, 1.0));

    // Fine mineral grain modulation.
    let grit_albedo = if matches!(kind, CrystalKind::Basalt) { 0.14 } else { 0.09 };
    albedo = mul3(albedo, 1.0 + grit_albedo * grit_n);

    // Wet pore darkening (stronger on porous Basalt, restrained on Obsidian/Quartz glass).
    let wet_factor = match kind {
        CrystalKind::Basalt => 0.52,
        CrystalKind::TealMineral => 0.36,
        CrystalKind::Obsidian => 0.24,
        CrystalKind::Quartz => 0.22,
    };
    let puddle = wet * (0.45 + 0.55 * (1.0 - height_ao));
    albedo = mul3(albedo, 1.0 - wet_factor * puddle);

    // Clamp albedo strictly into [0, 1].
    albedo = [
        clamp01_finite(albedo[0]),
        clamp01_finite(albedo[1]),
        clamp01_finite(albedo[2]),
    ];

    // Variance transfer into roughness: sub-pixel micro-facets, cracks, and ripples
    // smoothly raise perceptual roughness as `px` grows, plus subtle per-facet roughness contrast.
    let lost_macro = (1.0 - k_s0) * 0.38;
    let lost_chip = (1.0 - k_s1) * 0.16;
    let lost_crack = (1.0 - keep(scale0 * 0.09, px)) * crack_d * 0.14;
    let lost_rip = (1.0 - keep(scale0 * 0.075, px)) * 0.09;
    let var_rough = (base_rough * base_rough + lost_macro * lost_macro + lost_chip * lost_chip + lost_crack * lost_crack + lost_rip * lost_rip).sqrt();
    let facet_rough_amp = match kind {
        CrystalKind::Obsidian => 0.075,
        CrystalKind::Basalt => 0.14,
        CrystalKind::TealMineral => 0.065,
        CrystalKind::Quartz => 0.07,
    };
    let facet_rough = (facet_hash - 0.5) * facet_rough_amp * facet_blend * k_s0;

    let mut rough = var_rough + facet_rough + arris * 0.16 + win_crack * 0.28 + dust_mask * 0.22 + 0.10 * wear;
    if matches!(kind, CrystalKind::Basalt) {
        rough += grit_n * 0.06;
    }
    // Wet film smooths roughness sharply.
    rough = rough * (1.0 - 0.62 * puddle) + 0.05 * puddle;
    rough = if rough.is_finite() { rough.clamp(0.04, 0.98) } else { 0.5 };

    // Crisp cleavage & circular pinpoint micro-crystal glint strictly attenuated by `px` (zero blocky squares).
    let gp_scale = 1.0 / (scale0 * 0.055);
    let gp = [
        safe_coord(p[0] * gp_scale),
        safe_coord(p[1] * gp_scale),
        safe_coord(p[2] * gp_scale),
    ];
    let g_cell = [gp[0].floor(), gp[1].floor(), gp[2].floor()];
    let g_frac = [gp[0] - g_cell[0], gp[1] - g_cell[1], gp[2] - g_cell[2]];
    let glint_cell = hash3(
        safe_cell(g_cell[0]),
        safe_cell(g_cell[1]),
        safe_cell(g_cell[2]) ^ seed_i,
    );
    let g_pos = three_f32(glint_cell.wrapping_mul(0x045d_9f3b));
    let dx = g_frac[0] - (0.2 + 0.6 * g_pos[0]);
    let dy = g_frac[1] - (0.2 + 0.6 * g_pos[1]);
    let dz = g_frac[2] - (0.2 + 0.6 * g_pos[2]);
    let g_dist = (dx * dx + dy * dy + dz * dz).sqrt();
    let spark_dot = 1.0 - ss(0.0, 0.16, g_dist);
    let spark = ss(0.84, 0.99, unit_f32(glint_cell)) * spark_dot * spark_dot;
    let plane_catch = ss(0.42, 0.92, dot3(c0.basis[2], [0.55, 0.42, 0.72]).abs());
    let glint_fade = keep(scale0 * 0.28, px);
    let glint = ((plane_catch * 0.52 + spark * 0.95 * k_micro) * glint_strength * glint_fade * (1.0 - 0.55 * win_crack) * (0.35 + 0.65 * open))
        .clamp(0.0, 1.0);

    // Stable deterministic layer ID encoding scale tier (primary vs chip) + grain hash.
    let layer_id = if is_chip {
        (win_grain_h & 0x00ff_ffff) | 0x0200_0000
    } else {
        (win_grain_h & 0x00ff_ffff) | 0x0100_0000
    };

    HoloSample {
        albedo,
        normal,
        rough,
        metal: metal_base,
        height,
        edge_sdf: win_edge_m,
        open,
        glint,
        layer_id,
    }
}

/// Bake a `size x size` PBR `Material` directly in continuous physical metres.
///
/// Evaluates `look` at exact sample coordinates `((x + 0.5) * px, (y + 0.5) * px, 0.0)`
/// with `px = tile_m / size` so the baked tile satisfies resolution invariance.
/// `height` is stored in physical metres relative to the nominal plane.
pub fn bake_tile(kind: CrystalKind, size: usize, tile_m: f32, params: &CrystalParams) -> Material {
    let n = size.max(1);
    let tile_m = if tile_m.is_finite() {
        tile_m.clamp(1e-5, 1e4)
    } else {
        0.25
    };
    let px = tile_m / n as f32;
    let mut albedo = vec![[0.0f32; 3]; n * n];
    let mut height_d = vec![0.0f32; n * n];
    let mut rough_d = vec![0.0f32; n * n];

    let threads = std::thread::available_parallelism()
        .map(|c| c.get())
        .unwrap_or(4);
    let per = n.div_ceil(threads).max(1);
    std::thread::scope(|sc| {
        for (ci, ((a_chunk, h_chunk), r_chunk)) in albedo
            .chunks_mut(per * n)
            .zip(height_d.chunks_mut(per * n))
            .zip(rough_d.chunks_mut(per * n))
            .enumerate()
        {
            sc.spawn(move || {
                for (ri, ((a_row, h_row), r_row)) in a_chunk
                    .chunks_mut(n)
                    .zip(h_chunk.chunks_mut(n))
                    .zip(r_chunk.chunks_mut(n))
                    .enumerate()
                {
                    let y = ci * per + ri;
                    let py = (y as f32 + 0.5) * px;
                    for x in 0..n {
                        let ptx = (x as f32 + 0.5) * px;
                        let s = look(kind, [ptx, py, 0.0], [0.0, 0.0, 1.0], px, params);
                        a_row[x] = s.albedo;
                        h_row[x] = s.height;
                        r_row[x] = s.rough;
                    }
                }
            });
        }
    });

    Material {
        n,
        size_m: tile_m,
        albedo,
        height: Field { n, d: height_d },
        rough: Field { n, d: rough_d },
    }
}
