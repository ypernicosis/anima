// SPDX-License-Identifier: MPL-2.0
//! Layout-aligned bridge from MapSynth crystal descriptors to `foreplay-iguazu::Grist`.
//!
//! `Grist` expands coarse simulated clumps into faceted sub-millimetre grains on the GPU
//! using a compact 32-byte per-instance layout:
//! - `@location(0) at_radius`: `vec4f` (`xyz` world position, `w` grain radius in metres)
//! - `@location(1) packed`: `vec4u`
//!   - `x`: octahedral `2×16snorm` unit normal
//!   - `y`: linear `RGB8` colour + `wet` factor in the top byte (`R | G<<8 | B<<16 | wet<<24`)
//!   - `z`: deterministic per-grain `u32` seed
//!   - `w`: `cleavage_planes (u8) | angularity (u8<<8) | glint (u8<<16) | face_rough (u8<<24)`
//!
//! Matches `foreplay-iguazu::grist::GRIST_STRIDE` (`32` bytes) and
//! `GRIST_ATTRIBUTES` (`[0 => Float32x4, 1 => Uint32x4]`), **NOT** the semantic meaning
//! of `packed[0..3]`. See [`GristCrystalBuffer`] for the exact field-by-field divergence
//! from `foreplay-iguazu::grist::GRIST_WGSL` and the required GPU adapter pass.
//!
//! Zero extra dependencies: `bytemuck` is optional behind `gpu`, so [`GristGrainPacked`]
//! provides explicit little-endian [`Self::to_bytes`] and [`Self::from_bytes`] helpers.

use crate::holo::GristGrainDescriptor;

/// Exact byte stride of one packed `Grist` grain (`foreplay-iguazu::grist::GRIST_STRIDE`).
pub const GRIST_STRIDE: usize = 32;

/// Complete composed vertex + fragment WGSL shader (prepends
/// [`crate::optics::OPTICS_WGSL`] as the single source of truth for Fresnel and
/// height-correlated GGX micro-facet optics) consuming [`GristGrainPacked`] instances
/// and reconstructing faceted polyhedral crystal facets with Fresnel rim, pinpoint
/// glints, and physical wetness darkening.
///
/// # Single-Source Composition Usage
///
/// `src/shaders/grist_crystal_draw.wgsl` intentionally contains no local Fresnel/GGX
/// math and calls `opt_fresnel_schlick` / `opt_ggx_specular` from `OPTICS_WGSL`
/// directly. Pass this pre-composed constant straight to `wgpu::ShaderModuleDescriptor`
/// (or prepend `OPTICS_WGSL` manually if loading the `.wgsl` files from disk).
pub const GRIST_CRYSTAL_DRAW_WGSL: &str = concat!(
    include_str!("shaders/optics.wgsl"),
    "\n",
    include_str!("shaders/grist_crystal_draw.wgsl"),
);

/// Standalone GPU compute adapter WGSL shader translating raw
/// `foreplay-iguazu::grist::GRIST_WGSL` 32-byte simulation `Grain` buffers into
/// MapSynth's 32-byte [`GristGrainPacked`] layout consumed by
/// [`GRIST_CRYSTAL_DRAW_WGSL`], with zero CPU readback on the hot path.
pub const GRIST_CRYSTAL_PACK_WGSL: &str = include_str!("shaders/grist_crystal_pack.wgsl");

/// One packed crystal/mineral grain matching `foreplay-iguazu::Grist`'s 32-byte
/// instance stride (`[0 => Float32x4, 1 => Uint32x4]`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GristGrainPacked {
    /// World-space position `[x, y, z]` and grain radius `w` (metres).
    pub at_radius: [f32; 4],
    /// `[oct_normal, rgb8_wet, seed, cleavage_angularity_glint_rough]`.
    pub packed: [u32; 4],
}

const _: () = assert!(std::mem::size_of::<GristGrainPacked>() == GRIST_STRIDE);
const _: () = assert!(std::mem::align_of::<GristGrainPacked>() == 4);

/// Strongly-typed boundary wrapper for MapSynth crystal-draw instance buffers consumed by
/// [`GRIST_CRYSTAL_DRAW_WGSL`].
///
/// # Explicit Schema Boundary vs. `foreplay-iguazu::grist::GRIST_WGSL`
///
/// Both layouts share the exact 32-byte vertex-instance stride (`GRIST_STRIDE = 32`) and
/// attribute descriptors (`[0 => Float32x4, 1 => Uint32x4]`), **but their `packed[0..3]`
/// payloads are NOT interchangeable**:
///
/// | Word        | `GristCrystalBuffer` (MapSynth crystal draw)                  | `foreplay-iguazu::grist::GRIST_WGSL` (raw sim)       |
/// |-------------|---------------------------------------------------------------|------------------------------------------------------|
/// | `packed[0]` | `oct_normal` (`2×16snorm` unit normal)                        | `speed_bits` (`f32::to_bits`)                        |
/// | `packed[1]` | `RGB8 | wet<<24` (linear albedo + wetness)                    | `oct_velocity` (`2×16snorm` velocity direction)      |
/// | `packed[2]` | `grain_seed` (`u32` deterministic facet seed)                 | `oct_up` (`2×16snorm` local up axis)                 |
/// | `packed[3]` | `cleavage_planes | angularity<<8 | glint<<16 | face_rough<<24`| `wet | tone<<8 | open<<16 | heaped<<24` (`4×u8`)     |
///
/// # Required Adapter Step for Live GPU Hookup
///
/// **Do not bind a raw `foreplay-iguazu::grist::GRIST_WGSL` output buffer directly to
/// [`GRIST_CRYSTAL_DRAW_WGSL`].** A live GPU integration must first dispatch the compute
/// repack/adapter pass in [`GRIST_CRYSTAL_PACK_WGSL`] to translate
/// `(speed_bits, oct_velocity, oct_up, wet_tone_open_heaped)` plus a crystal material
/// descriptor into this struct's `(oct_normal, rgb8_wet, grain_seed, shape)` payload
/// (zero CPU readback on the hot path).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GristCrystalBuffer(pub Vec<GristGrainPacked>);

impl GristCrystalBuffer {
    /// Validate every grain in this buffer against [`GRIST_CRYSTAL_DRAW_WGSL`]'s
    /// runtime contract (finite world coordinates, positive radius, near-unit normal,
    /// and cleavage plane count `<= 8` so the shader does not silently clamp facets).
    /// Returns the index and reason of the first invalid grain, or `Ok(())`.
    pub fn validate(&self) -> Result<(), (usize, &'static str)> {
        for (idx, g) in self.0.iter().enumerate() {
            if !g.position().iter().all(|c| c.is_finite()) {
                return Err((idx, "non-finite grain position"));
            }
            let r = g.radius_m();
            if !r.is_finite() || r <= 0.0 {
                return Err((idx, "non-positive or non-finite grain radius"));
            }
            let n = g.normal();
            let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if !nl.is_finite() || (nl - 1.0).abs() > 1e-2 {
                return Err((idx, "decoded octahedral normal is not unit length"));
            }
            let (planes, _, _, _) = g.shape();
            if planes > 8 {
                return Err((idx, "cleavage_planes exceeds grist_crystal_draw.wgsl max (8)"));
            }
        }
        Ok(())
    }

    /// Byte length of the packed instance buffer (`self.0.len() * GRIST_STRIDE`).
    #[inline]
    pub fn byte_len(&self) -> usize {
        self.0.len() * GRIST_STRIDE
    }
}

impl GristGrainPacked {
    /// Serialize into exact little-endian bytes for direct GPU vertex-buffer upload.
    #[inline]
    pub fn to_bytes(&self) -> [u8; GRIST_STRIDE] {
        let mut out = [0u8; GRIST_STRIDE];
        for (i, v) in self.at_radius.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        for (i, v) in self.packed.iter().enumerate() {
            out[16 + i * 4..20 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        out
    }

    /// Deserialize from exact little-endian bytes.
    #[inline]
    pub fn from_bytes(bytes: [u8; GRIST_STRIDE]) -> Self {
        let f = |off: usize| {
            f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
        };
        let u = |off: usize| {
            u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
        };
        Self {
            at_radius: [f(0), f(4), f(8), f(12)],
            packed: [u(16), u(20), u(24), u(28)],
        }
    }

    /// World-space position `[x, y, z]` (metres).
    #[inline]
    pub fn position(&self) -> [f32; 3] {
        [self.at_radius[0], self.at_radius[1], self.at_radius[2]]
    }

    /// Grain radius in metres.
    #[inline]
    pub fn radius_m(&self) -> f32 {
        self.at_radius[3]
    }

    /// Decode the octahedral unit normal from `packed[0]`.
    #[inline]
    pub fn normal(&self) -> [f32; 3] {
        oct_unpack_normal(self.packed[0])
    }

    /// Decode `(linear_rgb, wet)` from `packed[1]`.
    #[inline]
    pub fn color_wet(&self) -> ([f32; 3], f32) {
        unpack_rgba8(self.packed[1])
    }

    /// Deterministic per-grain seed from `packed[2]`.
    #[inline]
    pub fn seed(&self) -> u32 {
        self.packed[2]
    }

    /// Decode `(cleavage_planes, angularity, glint, face_rough)` from `packed[3]`.
    #[inline]
    pub fn shape(&self) -> (u32, f32, f32, f32) {
        unpack_shape(self.packed[3])
    }
}

#[inline]
fn clamp01(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn quant_unorm8(x: f32) -> u32 {
    (clamp01(x) * 255.0 + 0.5) as u32
}

#[inline]
fn quant_snorm16(x: f32) -> u16 {
    let v = if x.is_finite() {
        x.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    (v * 32_767.0).round() as i16 as u16
}

#[inline]
fn unquant_snorm16(bits: u16) -> f32 {
    let s = bits as i16;
    (s as f32 / 32_767.0).clamp(-1.0, 1.0)
}

#[inline]
fn normalize3(v: [f32; 3]) -> [f32; 3] {
    if !v[0].is_finite() || !v[1].is_finite() || !v[2].is_finite() {
        return [0.0, 0.0, 1.0];
    }
    let len2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len2 < 1e-16 || !len2.is_finite() {
        return [0.0, 0.0, 1.0];
    }
    let inv = 1.0 / len2.sqrt();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

/// Encode a 3D unit normal as octahedral `2×16snorm` (matches WGSL `pack2x16snorm`
/// and `foreplay-iguazu`'s `packed_normal`).
#[inline]
pub fn oct_pack_normal(n: [f32; 3]) -> u32 {
    let u = normalize3(n);
    let denom = u[0].abs() + u[1].abs() + u[2].abs();
    let (mut ex, mut ey) = (u[0] / denom, u[1] / denom);
    if u[2] < 0.0 {
        let sx = if ex >= 0.0 { 1.0 } else { -1.0 };
        let sy = if ey >= 0.0 { 1.0 } else { -1.0 };
        let fx = (1.0 - ey.abs()) * sx;
        let fy = (1.0 - ex.abs()) * sy;
        ex = fx;
        ey = fy;
    }
    let lx = quant_snorm16(ex) as u32;
    let ly = quant_snorm16(ey) as u32;
    lx | (ly << 16)
}

/// Decode an octahedral `2×16snorm` normal (matches WGSL `unpack2x16snorm`
/// and `foreplay-iguazu::GRIST_WGSL::grist_direction`).
#[inline]
pub fn oct_unpack_normal(p: u32) -> [f32; 3] {
    let mut ex = unquant_snorm16((p & 0xffff) as u16);
    let mut ey = unquant_snorm16((p >> 16) as u16);
    let nz = 1.0 - ex.abs() - ey.abs();
    if nz < 0.0 {
        let sx = if ex >= 0.0 { 1.0 } else { -1.0 };
        let sy = if ey >= 0.0 { 1.0 } else { -1.0 };
        let fx = (1.0 - ey.abs()) * sx;
        let fy = (1.0 - ex.abs()) * sy;
        ex = fx;
        ey = fy;
    }
    normalize3([ex, ey, nz])
}

/// Pack linear RGB colour and wetness `[0, 1]` into `R | G<<8 | B<<16 | wet<<24`
/// (compatible with WGSL `unpack4x8unorm`).
#[inline]
pub fn pack_rgba8(rgb: [f32; 3], wet: f32) -> u32 {
    quant_unorm8(rgb[0])
        | (quant_unorm8(rgb[1]) << 8)
        | (quant_unorm8(rgb[2]) << 16)
        | (quant_unorm8(wet) << 24)
}

/// Unpack linear RGB colour and wetness from `R | G<<8 | B<<16 | wet<<24`.
#[inline]
pub fn unpack_rgba8(p: u32) -> ([f32; 3], f32) {
    let inv = 1.0 / 255.0;
    (
        [
            (p & 0xff) as f32 * inv,
            ((p >> 8) & 0xff) as f32 * inv,
            ((p >> 16) & 0xff) as f32 * inv,
        ],
        ((p >> 24) & 0xff) as f32 * inv,
    )
}

/// Pack crystal cleavage plane count (`0..=255`), angularity, glint strength, and
/// face roughness into one `u32`.
#[inline]
pub fn pack_shape(cleavage_planes: u32, angularity: f32, glint: f32, face_rough: f32) -> u32 {
    (cleavage_planes & 0xff)
        | (quant_unorm8(angularity) << 8)
        | (quant_unorm8(glint) << 16)
        | (quant_unorm8(face_rough) << 24)
}

/// Unpack `(cleavage_planes, angularity, glint, face_rough)` from `packed[3]`.
#[inline]
pub fn unpack_shape(p: u32) -> (u32, f32, f32, f32) {
    let inv = 1.0 / 255.0;
    (
        p & 0xff,
        ((p >> 8) & 0xff) as f32 * inv,
        ((p >> 16) & 0xff) as f32 * inv,
        ((p >> 24) & 0xff) as f32 * inv,
    )
}

/// Deterministic 3-lane integer mix matching `foreplay-iguazu/shaders/grist.wgsl::mixed`.
#[inline]
fn mixed3(a: u32, b: u32, c: u32) -> [u32; 3] {
    let mut vx = a.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let mut vy = b.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let mut vz = c.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    vx = vx.wrapping_add(vy.wrapping_mul(vz));
    vy = vy.wrapping_add(vz.wrapping_mul(vx));
    vz = vz.wrapping_add(vx.wrapping_mul(vy));
    vx ^= vx >> 16;
    vy ^= vy >> 16;
    vz ^= vz >> 16;
    vx = vx.wrapping_add(vy.wrapping_mul(vz));
    vy = vy.wrapping_add(vz.wrapping_mul(vx));
    vz = vz.wrapping_add(vx.wrapping_mul(vy));
    [vx, vy, vz]
}

#[inline]
fn luck3(a: u32, b: u32, c: u32) -> [f32; 3] {
    let m = mixed3(a, b, c);
    let inv = 1.0 / 16_777_216.0;
    [
        (m[0] >> 8) as f32 * inv,
        (m[1] >> 8) as f32 * inv,
        (m[2] >> 8) as f32 * inv,
    ]
}

/// Deterministic CPU mirror of `foreplay-iguazu::Grist`'s per-clump expansion.
///
/// Scatters `count` faceted grains inside a golden-angle / hash-jittered sphere around
/// `center` scaled by `spacing_m * 0.5` and `desc.aspect`, applies cleavage-plane normal
/// jitter scaled by `desc.angularity`, blends `desc.color_a..desc.color_b`, and applies
/// physical wetness darkening (`1.0 - wet * desc.wet_darken`).
pub fn expand_clump_cpu(
    center: [f32; 3],
    spacing_m: f32,
    wet: f32,
    seed: u32,
    desc: &GristGrainDescriptor,
    count: usize,
) -> Vec<GristGrainPacked> {
    if count == 0 {
        return Vec::new();
    }
    let cx = if center[0].is_finite() { center[0] } else { 0.0 };
    let cy = if center[1].is_finite() { center[1] } else { 0.0 };
    let cz = if center[2].is_finite() { center[2] } else { 0.0 };
    let spacing = if spacing_m.is_finite() && spacing_m > 0.0 {
        spacing_m
    } else {
        desc.grain_radius_m.max(1e-4) * 4.0
    };
    let wet_c = clamp01(wet);
    let wet_dark = 1.0 - wet_c * clamp01(desc.wet_darken).min(0.95);
    let base_r = if desc.grain_radius_m.is_finite() && desc.grain_radius_m > 0.0 {
        desc.grain_radius_m
    } else {
        0.001
    };
    let aspect_max = desc.aspect[0]
        .abs()
        .max(desc.aspect[1].abs())
        .max(desc.aspect[2].abs())
        .max(1e-4);
    let ax = (desc.aspect[0].abs() / aspect_max).max(0.1);
    let ay = (desc.aspect[1].abs() / aspect_max).max(0.1);
    let az = (desc.aspect[2].abs() / aspect_max).max(0.1);

    let angularity = clamp01(desc.angularity);
    let glint_base = clamp01(desc.glint_density);
    let rough_base = clamp01(desc.face_rough);
    let planes = desc.cleavage_planes;
    let golden_angle = 2.399_963_2_f32;
    let inv_n = 1.0 / count as f32;
    let clump_r = 0.5 * spacing;

    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let k = i as u32;
        let l1 = luck3(seed, k, 1);
        let l2 = luck3(seed, k, 2);
        let grain_seed = mixed3(seed, k, 3)[0];

        // Golden-angle Fibonacci distribution with deterministic hash jitter.
        let t = (i as f32 + 0.5) * inv_n;
        let y = (1.0 - 2.0 * t + (l1[0] - 0.5) * 0.25).clamp(-1.0, 1.0);
        let ring = (1.0 - y * y).max(0.0).sqrt();
        let theta = golden_angle * i as f32 + l1[1] * std::f32::consts::TAU * 0.35;
        let dir = [theta.cos() * ring, y, theta.sin() * ring];

        // Cube-root radial fill matching `grist.wgsl` (`pow(l.z, 1/3)`), slightly shell-biased.
        let rad = (0.15 + 0.85 * l1[2]).cbrt() * clump_r;
        let px = cx + dir[0] * rad * ax;
        let py = cy + dir[1] * rad * ay;
        let pz = cz + dir[2] * rad * az;

        // Per-grain radius jitter matching `grist.wgsl::grind` (`mix(0.68, 1.35, l2.x^2)`).
        let radius = base_r * (0.68 + 0.67 * l2[0] * l2[0]);

        // Cleavage normal jitter: rounded pebbles follow clump outward normal; sharp shards tilt strongly.
        let jitter_scale = 0.18 + 0.85 * angularity;
        let nj = [
            (l2[0] - 0.5) * 2.0 * jitter_scale,
            (l2[1] - 0.5) * 2.0 * jitter_scale,
            (l2[2] - 0.5) * 2.0 * jitter_scale,
        ];
        let normal = normalize3([dir[0] + nj[0], dir[1] + nj[1], dir[2] + nj[2]]);

        // Blend primary/secondary mineral colour and darken for pore saturation.
        let mix_t = l2[1];
        let rgb = [
            (desc.color_a[0] + (desc.color_b[0] - desc.color_a[0]) * mix_t) * wet_dark,
            (desc.color_a[1] + (desc.color_b[1] - desc.color_a[1]) * mix_t) * wet_dark,
            (desc.color_a[2] + (desc.color_b[2] - desc.color_a[2]) * mix_t) * wet_dark,
        ];

        // Slight per-grain glint variation while preserving descriptor density.
        let glint = clamp01(glint_base * (0.65 + 0.70 * l2[2]));
        let rough = clamp01(rough_base * (0.85 + 0.30 * l1[1]));

        out.push(GristGrainPacked {
            at_radius: [px, py, pz, radius],
            packed: [
                oct_pack_normal(normal),
                pack_rgba8(rgb, wet_c),
                grain_seed,
                pack_shape(planes, angularity, glint, rough),
            ],
        });
    }
    out
}

/// Compare GPU memory cost of `Grist` (32 B/grain) against a dense indexed Nanite-style
/// triangle mesh representing the same faceted grains.
///
/// Dense mesh model (conservative shared-vertex closed polyhedron per grain):
/// - Vertices: `V = max(3, tris_per_faceted_grain / 2 + 2)` at `32 B/vert`
///   (`12 B` position + `12 B` normal + `8 B` UV).
/// - Indices: `12 B/tri` (`3 × u32`).
///
/// Note: split-normal flat-shaded crystal facets require up to `3 × tris` vertices, which
/// is even larger than this conservative shared-vertex baseline.
///
/// Returns `(grist_bytes, dense_mesh_bytes, savings_ratio)` where `savings_ratio =
/// dense_mesh_bytes / grist_bytes` (`> 1.0` means `Grist` uses that many times less memory).
pub fn memory_comparison_bytes(grain_count: usize, tris_per_faceted_grain: usize) -> (u64, u64, f64) {
    let grist_bytes = (grain_count as u64).saturating_mul(GRIST_STRIDE as u64);
    if grain_count == 0 || tris_per_faceted_grain == 0 {
        return (grist_bytes, 0, 0.0);
    }
    let verts_per_grain = (tris_per_faceted_grain / 2 + 2).max(3) as u64;
    let bytes_per_vert = 12u64 + 12 + 8; // pos + normal + uv = 32 B
    let bytes_per_tri = 12u64; // 3 x u32 indices
    let bytes_per_grain = verts_per_grain
        .saturating_mul(bytes_per_vert)
        .saturating_add((tris_per_faceted_grain as u64).saturating_mul(bytes_per_tri));
    let dense_mesh_bytes = (grain_count as u64).saturating_mul(bytes_per_grain);
    let savings_ratio = dense_mesh_bytes as f64 / grist_bytes as f64;
    (grist_bytes, dense_mesh_bytes, savings_ratio)
}
