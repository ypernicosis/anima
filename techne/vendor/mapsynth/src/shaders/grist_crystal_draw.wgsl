// SPDX-License-Identifier: MPL-2.0
// Faceted polyhedral crystal grain draw shader consuming the exact 32-byte
// `foreplay-iguazu::Grist` vertex-instance layout (`[0 => Float32x4, 1 => Uint32x4]`):
//   @location(0) at_radius: vec4f  (xyz world position, w grain radius in metres)
//   @location(1) packed:    vec4u  (x: oct 2x16snorm normal, y: RGB8 + wet in top byte,
//                                   z: grain seed, w: cleavage | angularity | glint | rough)
//
// Draw 6 vertices per grain instance (one camera-facing billboard quad). The fragment
// stage clips to an angular cleavage-plane polygon and reconstructs crisp flat/chamfered
// polyhedral facet normals with Fresnel rim, pinpoint glint, and physical wet darkening.
//
// Single-source optics composition: this shader expects `src/shaders/optics.wgsl` to be
// prepended (exposed pre-composed as `grist_bridge::GRIST_CRYSTAL_DRAW_WGSL`) and calls
// `opt_ggx_specular` and `opt_fresnel_schlick` directly — no duplicated Fresnel/GGX math.

struct GristCamera {
    view_proj: mat4x4f,
    eye_pos: vec4f,      // xyz world eye position, w unused/min-px hint
    light_dir: vec4f,    // xyz unit vector toward key light, w ambient strength
    light_color: vec4f,  // xyz key light linear RGB, w glint strength scale
}

@group(0) @binding(0) var<uniform> cam: GristCamera;

struct GristIn {
    @location(0) at_radius: vec4f,
    @location(1) packed: vec4u,
}

struct GristOut {
    @builtin(position) clip_pos: vec4f,
    @location(0) local_uv: vec2f,
    @location(1) color_wet: vec4f,
    @location(2) @interpolate(flat) grain_seed: u32,
    @location(3) @interpolate(flat) shape: vec4f, // x: cleavage planes, y: angularity, z: glint, w: rough
    @location(4) grain_normal: vec3f,
    @location(5) world_pos: vec3f,
}

const GC_TAU: f32 = 6.283185307;

fn gc_unpack_oct_normal(p: u32) -> vec3f {
    let e = unpack2x16snorm(p);
    var n = vec3f(e, 1.0 - abs(e.x) - abs(e.y));
    if (n.z < 0.0) {
        let s = select(vec2f(-1.0), vec2f(1.0), n.xy >= vec2f(0.0));
        n = vec3f((1.0 - abs(n.yx)) * s, n.z);
    }
    let l = max(length(n), 1e-8);
    return n / l;
}

fn gc_unpack_shape(p: u32) -> vec4f {
    let planes = f32(p & 0xffu);
    let ang = f32((p >> 8u) & 0xffu) / 255.0;
    let glint = f32((p >> 16u) & 0xffu) / 255.0;
    let rough = f32((p >> 24u) & 0xffu) / 255.0;
    return vec4f(planes, ang, glint, rough);
}

fn gc_hash3(seed: u32, k: u32) -> vec3f {
    var v = vec3u(seed, k, seed ^ 0x9e3779b9u) * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3u(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3f(v >> vec3u(8u)) / 16777216.0;
}

fn gc_quad_corner(vid: u32) -> vec2f {
    switch (vid % 6u) {
        case 0u: { return vec2f(-1.0, -1.0); }
        case 1u: { return vec2f( 1.0, -1.0); }
        case 2u: { return vec2f(-1.0,  1.0); }
        case 3u: { return vec2f(-1.0,  1.0); }
        case 4u: { return vec2f( 1.0, -1.0); }
        default: { return vec2f( 1.0,  1.0); }
    }
}

fn gc_basis_from_dir(z_axis: vec3f, twist: f32) -> mat3x3f {
    let z = z_axis / max(length(z_axis), 1e-8);
    let up_ref = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), abs(z.y) < 0.92);
    let x0 = normalize(cross(up_ref, z));
    let y0 = cross(z, x0);
    let ct = cos(twist);
    let st = sin(twist);
    let x = x0 * ct + y0 * st;
    let y = -x0 * st + y0 * ct;
    return mat3x3f(x, y, z);
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, in: GristIn) -> GristOut {
    let center = in.at_radius.xyz;
    let radius = max(in.at_radius.w, 1e-5);
    let corner = gc_quad_corner(vid);

    let to_eye = cam.eye_pos.xyz - center;
    let dist = max(length(to_eye), 1e-5);
    let view_dir = to_eye / dist;
    let up_ref = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), abs(view_dir.y) < 0.92);
    let right = normalize(cross(up_ref, view_dir));
    let up = cross(view_dir, right);

    // Slight margin so sharp crystal vertices stay inside the billboard quad.
    let world_pos = center + (right * corner.x + up * corner.y) * (radius * 1.12);

    var out: GristOut;
    out.clip_pos = cam.view_proj * vec4f(world_pos, 1.0);
    out.local_uv = corner * 1.12;
    out.color_wet = unpack4x8unorm(in.packed.y);
    out.grain_seed = in.packed.z;
    out.shape = gc_unpack_shape(in.packed.w);
    out.grain_normal = gc_unpack_oct_normal(in.packed.x);
    out.world_pos = world_pos;
    return out;
}

struct FacetHit {
    inside: f32,      // > 0 inside the crystal silhouette
    normal_l: vec3f,  // faceted crystal-local normal
    ridge: f32,       // distance to nearest arris edge between two cleavage planes
    facet_id: u32,
}

fn gc_crystal_facets(uv: vec2f, planes_f: f32, angularity: f32, seed: u32) -> FacetHit {
    let planes = clamp(u32(round(planes_f)), 0u, 8u);
    let r0 = gc_hash3(seed, 11u);
    let r1 = gc_hash3(seed, 23u);
    let rot = r0.x * GC_TAU;

    // Rounded pebble fallback (when planes == 0 or angularity is near 0).
    let rad2 = dot(uv, uv);
    let sphere_z = sqrt(max(1.0 - min(rad2, 1.0), 0.0));
    let sphere_n = normalize(vec3f(uv.x, uv.y, max(sphere_z, 0.05)));
    let sphere_inside = 1.0 - length(uv);

    if (planes == 0u) {
        return FacetHit(sphere_inside, sphere_n, 1.0, 0u);
    }

    // Evaluate convex cleavage half-spaces in 2D+crown space to form sharp angular facets.
    let n_sides = max(planes, 3u);
    var max_edge = -10.0;
    var best_d = -10.0;
    var second_d = -10.0;
    var best_n = vec3f(0.0, 0.0, 1.0);
    var second_n = vec3f(0.0, 0.0, 1.0);
    var best_id = 0u;

    // Crown cleavage top plane tilts slightly per grain so flat tops catch distinct glints.
    let crown_tilt = vec2f(r1.x - 0.5, r1.y - 0.5) * (0.28 + 0.34 * angularity);
    let crown_n = normalize(vec3f(crown_tilt.x, crown_tilt.y, 1.0));
    let crown_d = dot(uv, crown_tilt) - (0.48 + 0.16 * r1.z);
    best_d = crown_d;
    best_n = crown_n;
    best_id = 99u;

    let side_step = GC_TAU / f32(n_sides);
    let slope_tilt = mix(0.55, 0.92, angularity);
    for (var i = 0u; i < 8u; i = i + 1u) {
        if (i >= n_sides) {
            break;
        }
        let jitter = gc_hash3(seed, 40u + i);
        let ang = rot + f32(i) * side_step + (jitter.x - 0.5) * side_step * 0.28 * angularity;
        let dir = vec2f(cos(ang), sin(ang));
        let ext = 0.72 + 0.28 * jitter.y;
        let edge_sd = dot(uv, dir) - ext;
        max_edge = max(max_edge, edge_sd);

        // Angled cleavage side facet sloping sharply down toward the grain silhouette.
        let face_n = normalize(vec3f(dir.x * slope_tilt, dir.y * slope_tilt, mix(0.68, 0.34, angularity)));
        let face_d = dot(uv, dir) * 0.95 - (0.14 + 0.14 * jitter.z);
        if (face_d > best_d) {
            second_d = best_d;
            second_n = best_n;
            best_d = face_d;
            best_n = face_n;
            best_id = i + 1u;
        } else if (face_d > second_d) {
            second_d = face_d;
            second_n = face_n;
        }
    }

    let poly_inside = -max_edge;
    let inside = mix(sphere_inside, poly_inside, smoothstep(0.05, 0.45, angularity));
    let ridge = max(best_d - second_d, 0.0);

    // Narrow chamfer across the arris ridge so edges gleam sharply instead of disappearing.
    let chamfer = mix(0.18, 0.025, angularity);
    let edge_mix = 0.5 + 0.5 * smoothstep(0.0, chamfer, ridge);
    let faceted_n = normalize(mix(second_n, best_n, edge_mix));
    let final_n = normalize(mix(sphere_n, faceted_n, angularity));

    return FacetHit(inside, final_n, ridge, best_id);
}

@fragment
fn fs_main(in: GristOut) -> @location(0) vec4f {
    let planes = in.shape.x;
    let angularity = in.shape.y;
    let glint_strength = in.shape.z;
    let face_rough = in.shape.w;
    let wet = in.color_wet.a;

    let hit = gc_crystal_facets(in.local_uv, planes, angularity, in.grain_seed);
    if (hit.inside < 0.0) {
        discard;
    }

    let r_seed = gc_hash3(in.grain_seed, 7u);
    let basis = gc_basis_from_dir(in.grain_normal, r_seed.x * GC_TAU);
    let n_w = normalize(basis * hit.normal_l);

    let v_dir = normalize(cam.eye_pos.xyz - in.world_pos);
    let l_dir = normalize(cam.light_dir.xyz);
    let h_dir = normalize(v_dir + l_dir);

    let n_dot_l = max(dot(n_w, l_dir), 0.0);
    let n_dot_v = max(dot(n_w, v_dir), 1e-4);
    let n_dot_h = max(dot(n_w, h_dir), 0.0);

    // Per-facet tonal variation separates adjacent flat crystal faces clearly.
    let facet_rand = gc_hash3(in.grain_seed, hit.facet_id * 17u + 3u);
    let facet_tint = 0.86 + 0.28 * facet_rand.x;

    // Wet water film lowers effective roughness and adds subtle internal darkening.
    let albedo = in.color_wet.rgb * facet_tint * mix(1.0, 0.72, wet);
    let rough = clamp(mix(face_rough, 0.06, wet * 0.78), 0.04, 0.98);

    // Single-source cancellation-free GGX + height-correlated Smith G2 + Schlick Fresnel.
    let f0 = mix(0.04, 0.08, angularity * 0.5 + wet * 0.5);
    let spec = opt_ggx_specular(n_w, v_dir, l_dir, rough, vec3f(f0)) * n_dot_l;

    // Crisp Fresnel rim along oblique crystal silhouettes via OPTICS_WGSL.
    let rim_f = opt_fresnel_schlick(n_dot_v, vec3f(0.0)).x * (0.18 + 0.36 * angularity + 0.22 * wet);
    let rim_col = mix(albedo * 1.4, vec3f(0.85, 0.92, 1.0), 0.55) * rim_f;

    // Pinpoint cleavage-plane glint when a flat facet aligns tightly with the half-vector.
    let glint_gate = smoothstep(0.965, 0.999, n_dot_h) * smoothstep(0.35, 0.95, facet_rand.y);
    let arris_flash = (1.0 - smoothstep(0.0, 0.055, hit.ridge)) * angularity * n_dot_l;
    let glint = (glint_gate * 3.2 + arris_flash * 0.45) * glint_strength * max(cam.light_color.w, 0.0);

    let ambient = max(cam.light_dir.w, 0.08);
    let diffuse = albedo * (ambient + n_dot_l * cam.light_color.rgb);
    let color = diffuse + cam.light_color.rgb * (spec + vec3f(glint)) + rim_col;

    return vec4f(max(color, vec3f(0.0)), 1.0);
}
