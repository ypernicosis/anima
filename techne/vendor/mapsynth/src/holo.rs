// SPDX-License-Identifier: MPL-2.0
//! Shared contract for resolution-invariant, SEM-scale holographic materials.
//!
//! Designed to stay pure-Rust, zero-dependency, and layout-aligned with
//! Foreplay's `Tessera` (`micromesh` RTIN meshlets) and `Iguazu` (`Grist` GPU
//! grain expansion). Every length is in physical metres; `px` is the width of a
//! pixel at the sample point so detail finer than `px` collapses smoothly into
//! roughness and glint density instead of aliasing.

/// One evaluated sample of a holographic material at a point in physical metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoloSample {
    /// Linear RGB albedo in `[0, 1]`.
    pub albedo: [f32; 3],
    /// Unit surface normal in local tangent/piece space.
    pub normal: [f32; 3],
    /// Perceptual GGX roughness in `[0, 1]` (includes sub-pixel slope variance).
    pub rough: f32,
    /// Metallic factor in `[0, 1]`.
    pub metal: f32,
    /// Surface height in metres relative to the nominal plane.
    pub height: f32,
    /// Approximate signed distance to the nearest structural edge (metres; `> 0` inside).
    pub edge_sdf: f32,
    /// Ambient / cavity openness in `[0, 1]` (`1` = fully open sky).
    pub open: f32,
    /// Sub-pixel micro-facet glint intensity in `[0, 1]` (crystal cleavage, mica, oil, copper).
    pub glint: f32,
    /// Discrete layer/part ID (e.g. stone/crystal ID, PCB copper/mask/silk/FR4, yarn ply ID).
    pub layer_id: u32,
}

impl Default for HoloSample {
    fn default() -> Self {
        Self {
            albedo: [0.5, 0.5, 0.5],
            normal: [0.0, 0.0, 1.0],
            rough: 0.5,
            metal: 0.0,
            height: 0.0,
            edge_sdf: 0.0,
            open: 1.0,
            glint: 0.0,
            layer_id: 0,
        }
    }
}

/// Grain descriptor emitted by holographic engines so `foreplay-iguazu::Grist`
/// can expand coarse clumps into up to 1,024 faceted sub-millimetre grains on
/// the GPU instead of drawing smooth spheres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GristGrainDescriptor {
    /// Short stable material label (e.g. `"obsidian_gravel"`).
    pub name: &'static str,
    /// Mean grain radius in metres (matches `iguazu::GristConfig::grain`).
    pub grain_radius_m: f32,
    /// Width:height:depth elongation ratios (normalised so max = 1.0).
    pub aspect: [f32; 3],
    /// Dominant crystal/fracture cleavage plane count (0 = rounded pebble, 3 = cubic, 6 = hexagonal).
    pub cleavage_planes: u32,
    /// Angularity in `[0, 1]` (`0` = river-tumbled sphere, `1` = razor fracture shard).
    pub angularity: f32,
    /// Face roughness inside a single grain `[0, 1]`.
    pub face_rough: f32,
    /// Micro-facet glint probability/strength `[0, 1]`.
    pub glint_density: f32,
    /// Porosity darkening multiplier when saturated (`wet = 1`).
    pub wet_darken: f32,
    /// Primary linear RGB grain colour.
    pub color_a: [f32; 3],
    /// Secondary/cleavage linear RGB grain colour.
    pub color_b: [f32; 3],
    /// Minimum screen-space radius clamp in pixels (matches `GristConfig::pixels`).
    pub min_px: f32,
}

impl GristGrainDescriptor {
    /// Render as standalone JSON ready to feed `foreplay-iguazu` or tooling.
    pub fn to_json(&self) -> String {
        format!(
            concat!(
                "{{\n",
                "  \"name\": \"{}\",\n",
                "  \"grain_radius_m\": {:.6},\n",
                "  \"aspect\": [{:.4}, {:.4}, {:.4}],\n",
                "  \"cleavage_planes\": {},\n",
                "  \"angularity\": {:.4},\n",
                "  \"face_rough\": {:.4},\n",
                "  \"glint_density\": {:.4},\n",
                "  \"wet_darken\": {:.4},\n",
                "  \"color_a\": [{:.4}, {:.4}, {:.4}],\n",
                "  \"color_b\": [{:.4}, {:.4}, {:.4}],\n",
                "  \"min_px\": {:.3}\n",
                "}}"
            ),
            self.name,
            self.grain_radius_m,
            self.aspect[0], self.aspect[1], self.aspect[2],
            self.cleavage_planes,
            self.angularity,
            self.face_rough,
            self.glint_density,
            self.wet_darken,
            self.color_a[0], self.color_a[1], self.color_a[2],
            self.color_b[0], self.color_b[1], self.color_b[2],
            self.min_px,
        )
    }
}

/// Minkowski functionals `(V, S, χ)` of an excursion set `{h >= threshold}`.
///
/// Directly mirrors digital rock physics / SEM porosity analysis:
/// - `area` (`V`): fraction of surface above threshold `[0, 1]`.
/// - `perimeter` (`S`): boundary length per unit area (`m^-1`, normalised to tile width).
/// - `euler` (`χ`): connectivity number per tile (positive = isolated grains/islands,
///   negative = connected pore/crack network).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MinkowskiLevel {
    /// Normalised height threshold in `[0, 1]`.
    pub threshold: f32,
    /// Area fraction `V`.
    pub area: f32,
    /// Normalised boundary length `S` (transitions per texel, scaled by tile side).
    pub perimeter: f32,
    /// Euler characteristic `χ` (components minus holes, normalised per tile).
    pub euler: f32,
}

/// Compact statistical fingerprint of a surface or SEM/micro-CT dataset patch.
///
/// Fits in ~1 KB as plain text (`.mstat`) and compares smooth noise against real
/// faceted crystals, cracked clay, woven yarn, and PCBs far more faithfully than
/// a 1D FFT power spectrum alone.
#[derive(Debug, Clone, PartialEq)]
pub struct MicroStats {
    /// Optional label (material or dataset sample name).
    pub name: String,
    /// Physical width of the sampled patch in metres.
    pub size_m: f32,
    /// Mean height slope magnitude (`|∇h|`).
    pub slope_mean: f32,
    /// Standard deviation of signed slope components (`∂h/∂x`, `∂h/∂y`).
    pub slope_std: f32,
    /// Slope skewness (asymmetry: sharp ridges vs flat troughs).
    pub slope_skew: f32,
    /// Raw Pearson kurtosis of pooled signed slope components (3.0 = Gaussian; high = flat facets + sharp edges; 0.0 = flat).
    pub slope_kurtosis: f32,
    /// 16-bin normal azimuth histogram (sum = 1.0, covers `[0, 2π)`).
    pub azimuth_hist: [f32; 16],
    /// 8-bin surface tilt histogram (sum = 1.0, covers `[0, π/2]`).
    pub tilt_hist: [f32; 8],
    /// 8-bin approximate signed-distance / relief quantile curve (`[0, 1]` normalised height).
    pub relief_quantiles: [f32; 8],
    /// Minkowski functionals evaluated at 5 height quantiles `[0.15, 0.30, 0.50, 0.70, 0.85]`.
    pub minkowski: [MinkowskiLevel; 5],
    /// Multiscale slope variance across 4 dyadic octaves (fine -> coarse), proving cascade behaviour.
    pub octave_slope_var: [f32; 4],
    /// Mean linear perceptual roughness across the patch.
    pub rough_mean: f32,
    /// Standard deviation of roughness across the patch.
    pub rough_std: f32,
}

impl Default for MicroStats {
    fn default() -> Self {
        Self {
            name: String::new(),
            size_m: 1.0,
            slope_mean: 0.0,
            slope_std: 0.0,
            slope_skew: 0.0,
            slope_kurtosis: 0.0,
            azimuth_hist: [1.0 / 16.0; 16],
            tilt_hist: [1.0 / 8.0; 8],
            relief_quantiles: [0.0; 8],
            minkowski: [MinkowskiLevel::default(); 5],
            octave_slope_var: [0.0; 4],
            rough_mean: 0.5,
            rough_std: 0.0,
        }
    }
}

/// Smoothstep matching `tools.wgsl::solid_ss`.
#[inline]
pub fn ss(a: f32, b: f32, x: f32) -> f32 {
    let denom = b - a;
    if denom.abs() < 1e-12 {
        return if x >= b { 1.0 } else { 0.0 };
    }
    let t = ((x - a) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Fade factor for a feature of width `w` viewed at pixel footprint `px` (`tools.wgsl::solid_keep`).
#[inline]
pub fn keep(w: f32, px: f32) -> f32 {
    ss(1.0, 3.0, w / px.max(1e-7))
}

/// Linear interpolation for RGB triplets.
#[inline]
pub fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Dot product of 3-vectors.
#[inline]
pub fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Cross product of 3-vectors.
#[inline]
pub fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Safe normalisation of a 3-vector (falls back to `+Z` on near-zero length).
#[inline]
pub fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = dot3(v, v).sqrt();
    if l < 1e-8 { [0.0, 0.0, 1.0] } else { [v[0] / l, v[1] / l, v[2] / l] }
}

/// Deterministic integer hash matching `tools.wgsl::solid_hash`.
#[inline]
pub fn hash3(x: i32, y: i32, z: i32) -> u32 {
    let mut h = (x as u32)
        .wrapping_mul(0x8da6_b343)
        .wrapping_add((y as u32).wrapping_mul(0xd816_3841))
        .wrapping_add((z as u32).wrapping_mul(0xcb1a_b31f));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

/// Uniform float in `[0, 1)` from a hash.
#[inline]
pub fn unit_f32(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Three uniform floats in `[0, 1]` from a hash matching `tools.wgsl::solid_three`.
#[inline]
pub fn three_f32(h: u32) -> [f32; 3] {
    [
        (h & 1023) as f32 / 1023.0,
        ((h >> 10) & 1023) as f32 / 1023.0,
        ((h >> 20) & 1023) as f32 / 1023.0,
    ]
}
