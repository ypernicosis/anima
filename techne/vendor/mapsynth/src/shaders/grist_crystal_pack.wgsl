// SPDX-License-Identifier: MPL-2.0
// GPU compute adapter translating `foreplay-iguazu/shaders/grist.wgsl:143`
// 32-byte simulation `Grain` output buffers into MapSynth's 32-byte
// `GristCrystalBuffer` layout consumed by `src/shaders/grist_crystal_draw.wgsl`.
//
// Zero CPU readback on the hot path.
//
// Input `InGrain` (32 B, matches `foreplay-iguazu/shaders/grist.wgsl`):
//   at:       vec3f (offset 0)  world position (m)
//   radius:   f32   (offset 12) grain radius (m)
//   packed.x: u32   (offset 16) bitcast<u32>(speed)
//   packed.y: u32   (offset 20) oct_pack_normal(vel_dir)  (2x16snorm)
//   packed.z: u32   (offset 24) oct_pack_normal(up)       (2x16snorm)
//   packed.w: u32   (offset 28) pack4x8unorm(wet, l2_y_seed, clear, heaped_times_open)
//
// Output `OutGrain` (32 B, matches `src/grist_bridge.rs::GristGrainPacked`):
//   at:       vec3f (offset 0)  world position (m)
//   radius:   f32   (offset 12) grain radius (m)
//   packed.x: u32   (offset 16) oct_pack_normal(faceted_normal) (2x16snorm)
//   packed.y: u32   (offset 20) pack4x8unorm(r, g, b, wet)
//   packed.z: u32   (offset 24) deterministic per-grain seed
//   packed.w: u32   (offset 28) cleavage_planes | (angularity<<8) | (glint<<16) | (rough<<24)

struct InGrain {
    at: vec3f,
    radius: f32,
    packed: vec4u,
}

struct OutGrain {
    at: vec3f,
    radius: f32,
    packed: vec4u,
}

struct Desc {
    color_a: vec4f,  // xyz linear color A, w = wet_darken
    color_b: vec4f,  // xyz linear color B, w = reserved
    shape_bits: u32, // cleavage_planes | (angularity<<8) | (glint<<16) | (rough<<24)
    count: u32,
    seed_salt: u32,
    _pad: u32,
}

@group(0) @binding(0) var<storage, read> in_grains: array<InGrain>;
@group(0) @binding(1) var<storage, read_write> out_grains: array<OutGrain>;
@group(0) @binding(2) var<uniform> desc: Desc;

const GCP_MAX_FINITE: f32 = 3.4028234e38;

fn gcp_is_finite(x: f32) -> bool {
    return (x == x) && (abs(x) <= GCP_MAX_FINITE);
}

fn gcp_clamp01(x: f32) -> f32 {
    return clamp(select(0.0, x, gcp_is_finite(x)), 0.0, 1.0);
}

fn gcp_norm3(v: vec3f) -> vec3f {
    if (!gcp_is_finite(v.x) || !gcp_is_finite(v.y) || !gcp_is_finite(v.z)) {
        return vec3f(0.0, 0.0, 1.0);
    }
    let len2 = dot(v, v);
    if (!gcp_is_finite(len2) || len2 < 1.0e-16) {
        return vec3f(0.0, 0.0, 1.0);
    }
    return v * inverseSqrt(len2);
}

fn gcp_oct_unpack(p: u32) -> vec3f {
    let e = unpack2x16snorm(p);
    var n = vec3f(e, 1.0 - abs(e.x) - abs(e.y));
    if (n.z < 0.0) {
        let s = select(vec2f(-1.0), vec2f(1.0), n.xy >= vec2f(0.0));
        n = vec3f((vec2f(1.0) - abs(n.yx)) * s, n.z);
    }
    return gcp_norm3(n);
}

fn gcp_oct_pack(n_in: vec3f) -> u32 {
    let u = gcp_norm3(n_in);
    let denom = max(abs(u.x) + abs(u.y) + abs(u.z), 1.0e-8);
    var e = u.xy / denom;
    if (u.z < 0.0) {
        let s = select(vec2f(-1.0), vec2f(1.0), e >= vec2f(0.0));
        e = (vec2f(1.0) - abs(e.yx)) * s;
    }
    return pack2x16snorm(clamp(e, vec2f(-1.0), vec2f(1.0)));
}

// Exact mirror of `src/grist_bridge.rs::mixed3` and `foreplay-iguazu/shaders/grist.wgsl::mixed`.
fn gcp_mixed3(a: u32, b: u32, c: u32) -> vec3u {
    var v = vec3u(a, b, c) * 1664525u + 1013904223u;
    v.x = v.x + v.y * v.z;
    v.y = v.y + v.z * v.x;
    v.z = v.z + v.x * v.y;
    v = v ^ (v >> vec3u(16u));
    v.x = v.x + v.y * v.z;
    v.y = v.y + v.z * v.x;
    v.z = v.z + v.x * v.y;
    return v;
}

@compute @workgroup_size(64)
fn main(
    @builtin(global_invocation_id) gid: vec3u,
    @builtin(num_workgroups) nwg: vec3u,
) {
    let idx = gid.y * nwg.x * 64u + gid.x;
    if (idx >= desc.count || idx >= arrayLength(&in_grains) || idx >= arrayLength(&out_grains)) {
        return;
    }

    let g = in_grains[idx];
    let speed = bitcast<f32>(g.packed.x);
    let vel_dir = gcp_oct_unpack(g.packed.y);
    let up_dir = gcp_oct_unpack(g.packed.z);
    let wto = unpack4x8unorm(g.packed.w);
    let wet = gcp_clamp01(wto.x);
    let seed_b = u32(round(wto.y * 255.0));

    let m = gcp_mixed3(idx ^ desc.seed_salt, seed_b, g.packed.z ^ g.packed.y);
    let grain_seed = m.x;
    let l = vec3f(m >> vec3u(8u)) * (1.0 / 16777216.0);

    let planes = desc.shape_bits & 0xffu;
    let angularity = f32((desc.shape_bits >> 8u) & 0xffu) / 255.0;
    let glint_base = f32((desc.shape_bits >> 16u) & 0xffu) / 255.0;
    let rough_base = f32((desc.shape_bits >> 24u) & 0xffu) / 255.0;

    // Subtle velocity alignment for moving grains, plus angularity-scaled cleavage jitter.
    let speed_safe = select(0.0, clamp(speed, 0.0, 20.0), gcp_is_finite(speed));
    let base_axis = gcp_norm3(up_dir + vel_dir * (0.05 * min(speed_safe, 1.0)));
    let jitter_scale = 0.18 + 0.85 * angularity;
    let nj = (l - vec3f(0.5)) * (2.0 * jitter_scale);
    let faceted_n = gcp_norm3(base_axis + nj);

    // Blend mineral colors and apply physical wetness darkening.
    let wet_darken = min(gcp_clamp01(desc.color_a.w), 0.95);
    let wet_dark = 1.0 - wet * wet_darken;
    let rgb = clamp(mix(desc.color_a.xyz, desc.color_b.xyz, l.y) * wet_dark, vec3f(0.0), vec3f(1.0));

    // Per-grain glint & roughness variation matching `src/grist_bridge.rs::expand_clump_cpu`.
    let glint = gcp_clamp01(glint_base * (0.65 + 0.70 * l.z));
    let rough = gcp_clamp01(rough_base * (0.85 + 0.30 * l.x));

    let ang_u = u32(round(gcp_clamp01(angularity) * 255.0));
    let glint_u = u32(round(glint * 255.0));
    let rough_u = u32(round(rough * 255.0));
    let out_shape = (planes & 0xffu) | (ang_u << 8u) | (glint_u << 16u) | (rough_u << 24u);

    let out_at = vec3f(
        select(0.0, g.at.x, gcp_is_finite(g.at.x)),
        select(0.0, g.at.y, gcp_is_finite(g.at.y)),
        select(0.0, g.at.z, gcp_is_finite(g.at.z)),
    );
    let out_r = select(0.001, g.radius, gcp_is_finite(g.radius) && g.radius > 0.0 && g.radius < 1.0e6);

    var out: OutGrain;
    out.at = out_at;
    out.radius = out_r;
    out.packed = vec4u(
        gcp_oct_pack(faceted_n),
        pack4x8unorm(vec4f(rgb, wet)),
        grain_seed,
        out_shape,
    );
    out_grains[idx] = out;
}
