// SPDX-License-Identifier: MPL-2.0
// Standalone composable GPU 1080p grazing 15-degree holographic 3D crystal shader
// accelerated by a one-time GPU-baked conservative max-height (Hi-Z) mip pyramid
// with hybrid exact analytical Voronoi refinement on steep cliff/silhouette cells.
// MUST be concatenated after `src/shaders/optics.wgsl` and `src/shaders/crystal.wgsl`
// (zero copy-pasted GGX, Airy thin-film, Fresnel, SSS, or Voronoi math).
//
// Entry points:
//   - `bake_height`:   bakes mip 0 exact macro height (r32float, 3 array layers)
//                      plus compact surface G-buffer layers (gbuf_a: rgba16float, gbuf_b: rgba32uint)
//   - `build_max_mip`: builds conservative max-height mip chain (4x4-dilated 0->1, exact 2x2 L-1->L)
//   - `main`:          renders 3 side-by-side panels at 1920x1080 via pure Hi-Z ray-march & shadow
//
// Panels:
//   0 — Obsidian + Iridescent Oil Airy Thin Film
//   1 — TealMineral + Cleavage + SSS Edge Glow
//   2 — Labradorite-Mode Basalt + Schiller Thin-Film Flash

struct HoloConfig {
    dims: vec4u,      // x: width, y: height, z: flags (bit 0 = draw panel dividers), w: frame_seed
    uv_bounds: vec4f, // x: min_x, y: min_y, z: inv_span_x, w: inv_span_y
    bake_info: vec4u, // x: tex_w, y: tex_h, z: mip_count, w: max_mip
}

struct HoloMipParams {
    dst_size: vec4u,  // x: dst_w, y: dst_h, z: src_level, w: is_first_pass (1 = conservative halo)
}

@group(0) @binding(0) var out_tex: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(1) var<uniform> cfg: HoloConfig;
@group(0) @binding(2) var hiz_tex: texture_2d_array<f32>;

// Bake-only bindings (statically referenced only by `bake_height` / `build_max_mip`).
@group(0) @binding(3) var bake_out: texture_storage_2d_array<r32float, write>;
@group(0) @binding(4) var mip_src: texture_2d_array<f32>;
@group(0) @binding(5) var<uniform> mip_cfg: HoloMipParams;
@group(0) @binding(6) var gbuf_a_out: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(7) var gbuf_b_out: texture_storage_2d_array<rgba32uint, write>;

// Trace-only G-buffer bindings (statically referenced only by `main`).
@group(0) @binding(8) var gbuf_a_tex: texture_2d_array<f32>;
@group(0) @binding(9) var gbuf_b_tex: texture_2d_array<u32>;

const HOLO_HIZ_MAX_STEPS: u32 = 72u;
const HOLO_SHADOW_HIZ_STEPS: u32 = 20u;
const HOLO_REFINE_STEPS: u32 = 4u;
const HOLO_CLIFF_RANGE: f32 = 0.0024;
const HOLO_TAU: f32 = 6.283185307;

struct HoloPanelSpec {
    kind: u32,
    labradorite: bool,
    params: CrystalParams,
    exposure: f32,
    height_boost: f32,
    f0_base: f32,
}

fn holo_pow_pos(x: f32, e: f32) -> f32 {
    return pow(max(x, 1.0e-5), e);
}

fn holo_aces(x: f32) -> f32 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), 0.0, 1.0);
}

fn holo_linear_to_srgb_c(c: f32) -> f32 {
    let v = clamp(c, 0.0, 1.0);
    return select(1.055 * holo_pow_pos(v, 1.0 / 2.4) - 0.055, v * 12.92, v <= 0.0031308);
}

fn holo_linear_to_srgb(rgb: vec3f) -> vec3f {
    return vec3f(
        holo_linear_to_srgb_c(rgb.x),
        holo_linear_to_srgb_c(rgb.y),
        holo_linear_to_srgb_c(rgb.z),
    );
}

// Delegate height-only evaluation directly to `crystal.wgsl::cry_height_only`
// (zero duplicate code, exact per-kind jitter, algebraic cleavage folds).
fn holo_height_only(kind: u32, p: vec3f, px_in: f32, params: CrystalParams) -> f32 {
    return cry_height_only(kind, p, px_in, params);
}

fn holo_film_sheen_rgb(cos_i: f32, d_nm: f32, n_film: f32, n_sub: f32) -> vec3f {
    let out = opt_thin_film_rgb(cos_i, d_nm, n_film, n_sub);
    let min_c = min(min(out.x, out.y), out.z) * 0.42;
    return max(out - vec3f(min_c), vec3f(0.0)) * 1.95;
}

fn holo_sample_sky_dome(r: vec3f, sun_dir: vec3f, sun_col: vec3f) -> vec3f {
    let rz = clamp(r.z, -1.0, 1.0);
    let up = max(rz, 0.0);
    let horizon = holo_pow_pos(1.0 - abs(rz), 4.5);
    let zenith_col = vec3f(0.14, 0.25, 0.48);
    let mid_col = vec3f(0.44, 0.56, 0.74);
    let hor_col = vec3f(1.05, 0.76, 0.52);
    let ground_col = vec3f(0.025, 0.030, 0.040);

    var col: vec3f;
    if (rz >= 0.0) {
        let t = holo_pow_pos(up, 0.55);
        col = mix(mid_col, zenith_col, t) + hor_col * (horizon * 0.52);
    } else {
        let g = clamp(-rz, 0.0, 1.0);
        col = ground_col + hor_col * (horizon * 0.25 * (1.0 - g));
    }

    let softbox_b = max(dot(r, vec3f(-0.35, 0.28, 0.88)), 0.0);
    let softbox = holo_pow_pos(softbox_b, 9.0);
    let sun_glow = max(dot(r, sun_dir), 0.0);
    let sun_halo = holo_pow_pos(sun_glow, 28.0) * 0.85 + holo_pow_pos(sun_glow, 180.0) * 4.2;
    return col + vec3f(0.85, 0.92, 1.08) * softbox + sun_col * (sun_halo * 0.42);
}

fn holo_panel_spec(panel_idx: u32, seed_offset: u32) -> HoloPanelSpec {
    if (panel_idx == 0u) {
        return HoloPanelSpec(
            CRY_KIND_OBSIDIAN,
            false,
            CrystalParams(0.024, 0.015, 0.62, 0.24, 0.04, 101u + seed_offset),
            1.02,
            1.04,
            0.068,
        );
    } else if (panel_idx == 1u) {
        return HoloPanelSpec(
            CRY_KIND_TEAL_MINERAL,
            false,
            CrystalParams(0.022, 0.016, 0.42, 0.20, 0.05, 303u + seed_offset),
            1.08,
            1.28,
            0.056,
        );
    }
    return HoloPanelSpec(
        CRY_KIND_BASALT,
        true,
        CrystalParams(0.025, 0.015, 0.24, 0.20, 0.12, 207u + seed_offset),
        1.08,
        1.04,
        0.052,
    );
}

// Primary-clast macro height & cell probe delegating directly to `crystal.wgsl`.
fn holo_eval_height_probe_z(spec: HoloPanelSpec, x: f32, y: f32, ray_z: f32) -> CryHeightProbe {
    var pr = cry_height_macro_probe_z(spec.kind, vec3f(x, y, 0.0), spec.params, ray_z / spec.height_boost);
    pr.h = pr.h * spec.height_boost;
    return pr;
}

fn holo_eval_height_probe(spec: HoloPanelSpec, x: f32, y: f32) -> CryHeightProbe {
    var pr = cry_height_macro_probe(spec.kind, vec3f(x, y, 0.0), spec.params);
    pr.h = pr.h * spec.height_boost;
    return pr;
}

fn holo_eval_crystal(spec: HoloPanelSpec, x: f32, y: f32, px: f32) -> CrystalSample {
    var s = crystal_look(spec.kind, vec3f(x, y, 0.0), vec3f(0.0, 0.0, 1.0), px, spec.params);
    s.height = s.height * spec.height_boost;
    return s;
}

// Fast macro-only crystal bake (1 Voronoi call per texel; zero secondary chip,
// zero sub-texel cracks, zero pinpoint sparks) so the 1024x1024x3 pre-bake stays
// fast AND aliasing-free. Crisp crazing cracks + sparks are evaluated analytically per-pixel.
struct HoloBakeSample {
    macro_h: f32,
    sample: CrystalSample,
}

fn holo_bake_macro(spec: HoloPanelSpec, wx: f32, wy: f32, fp: f32) -> HoloBakeSample {
    let kind = spec.kind;
    let params = spec.params;
    let scale0 = clamp(params.grain_scale_m, 1.0e-4, 1.0e3);
    let relief = clamp(params.relief_m, 1.0e-5, 1.0e2);
    let wear = cry_clamp01_finite(params.wear);
    let wet = cry_clamp01_finite(params.wet);
    let seed_i = i32(params.seed);

    let p = vec3f(wx, wy, 0.0);
    let c0 = cry_eval_clast_base(kind, p, scale0, seed_i, wear);
    // Match `holo_eval_height_probe_z` EXACTLY in `hiz_tex` (same `cry_voronoi3_fast_j` edge distance!).
    let macro_h = holo_eval_height_probe(spec, wx, wy).h;
    let h0_m = macro_h / spec.height_boost + 0.35 * relief;

    // Subtle analytical conchoidal/cleavage ripple (zero noise3 overhead).
    var ripple_amp = 0.08;
    var r_freq = 22.0;
    if (kind == CRY_KIND_OBSIDIAN) {
        ripple_amp = 0.24;
        r_freq = 32.0;
    } else if (kind == CRY_KIND_TEAL_MINERAL) {
        ripple_amp = 0.16;
        r_freq = 26.0;
    }
    let k_rip = cry_keep(scale0 * 0.075, fp);
    var ripple = 0.0;
    var ripple_n = vec3f(0.0);
    if (k_rip > 0.0) {
        let origin = (c0.rand3 - vec3f(0.5)) * 0.9;
        let dv = c0.v_local - origin;
        let dist = max(sqrt(dot(dv, dv)), 1.0e-4);
        let coord = dist * r_freq;
        let dir_l = dv / dist;
        ripple = sin(coord) * ripple_amp * k_rip;
        ripple_n = cry_to_world(c0.basis, dir_l) * (-cos(coord) * ripple_amp * k_rip * 0.18);
    }

    let edge_norm = c0.edge_m / scale0;
    let k_edge = cry_keep(scale0 * 0.035, fp);
    var border_w = 0.044 + 0.035 * wear;
    var ridge_w = 0.024 + 0.018 * wear;
    var arris_mix = 0.20;
    if (kind == CRY_KIND_TEAL_MINERAL) {
        border_w = 0.020 + 0.022 * wear;
        ridge_w = 0.011 + 0.012 * wear;
        arris_mix = 0.36;
    } else if (kind == CRY_KIND_OBSIDIAN) {
        border_w = 0.030 + 0.028 * wear;
        ridge_w = 0.016 + 0.015 * wear;
        arris_mix = 0.26;
    }
    let arris_border = (1.0 - cry_ss(0.0, border_w, edge_norm)) * k_edge;
    let arris_ridge = (1.0 - cry_ss(0.0, ridge_w, c0.ridge)) * k_edge;
    let arris = cry_clamp01_finite(arris_border * 0.80 + arris_ridge);

    let valley_ao = cry_ss(0.0, 0.16, edge_norm);
    let height_ao = cry_ss(0.0, 0.72, h0_m / relief);
    let open = clamp(0.14 + 0.86 * (0.45 * valley_ao + 0.55 * height_ao), 0.04, 1.0);

    let raw_n_w = c0.normal_w + ripple_n;
    let n_sign = select(1.0, -1.0, raw_n_w.z < 0.0);
    let oriented = cry_norm3(raw_n_w * n_sign);
    let normal = cry_norm3(vec3f(oriented.x, oriented.y, max(oriented.z, 0.28)));

    var base_a = vec3f(0.038, 0.040, 0.044);
    var base_b = vec3f(0.072, 0.073, 0.074);
    var arris_col = vec3f(0.122, 0.120, 0.116);
    var dust_col = vec3f(0.082, 0.073, 0.062);
    var base_rough = 0.60;
    var metal_base = 0.02;
    var glint_strength = 0.28;
    var wet_factor = 0.52;
    var facet_weight = 0.12;
    var rip_albedo_gain = 0.05;
    var facet_rough_amp = 0.14;

    if (kind == CRY_KIND_OBSIDIAN) {
        base_a = vec3f(0.008, 0.009, 0.012);
        base_b = vec3f(0.020, 0.022, 0.028);
        arris_col = vec3f(0.115, 0.130, 0.165);
        dust_col = vec3f(0.016, 0.016, 0.019);
        base_rough = 0.09;
        metal_base = 0.08;
        glint_strength = 0.96;
        wet_factor = 0.24;
        facet_weight = 0.14;
        rip_albedo_gain = 0.06;
        facet_rough_amp = 0.075;
    } else if (kind == CRY_KIND_TEAL_MINERAL) {
        base_a = vec3f(0.012, 0.165, 0.188);
        base_b = vec3f(0.072, 0.515, 0.490);
        arris_col = vec3f(0.240, 0.680, 0.660);
        dust_col = vec3f(0.015, 0.055, 0.062);
        base_rough = 0.13;
        metal_base = 0.05;
        glint_strength = 0.94;
        wet_factor = 0.36;
        facet_weight = 0.18;
        rip_albedo_gain = 0.08;
        facet_rough_amp = 0.065;
    }

    let facet_hash = cry_unit(c0.h_grain * 0x27d4eb2du + c0.facet_id * 0x165667b1u);
    let facet_blend = cry_ss(0.0, 0.04, c0.ridge);
    let facet_var = cry_clamp01_finite(
        c0.tone * (1.0 - facet_weight) + (0.5 + (facet_hash - 0.5) * facet_blend) * facet_weight
    );
    var albedo = mix(base_a, base_b, facet_var);
    albedo = albedo * max(1.0 + ripple * rip_albedo_gain, 0.75);

    if (kind == CRY_KIND_TEAL_MINERAL) {
        let edge_glow = cry_ss(0.0, 0.06, c0.ridge) * (1.0 - cry_ss(0.06, 0.18, c0.ridge));
        albedo = mix(albedo, vec3f(0.16, 0.66, 0.62), edge_glow * 0.18);
    }

    albedo = mix(albedo, arris_col, arris * arris_mix);
    let dust_mask = (1.0 - valley_ao) * (1.0 - 0.55 * wet) * 0.68;
    albedo = mix(albedo, dust_col, dust_mask);
    albedo = albedo * clamp(0.48 + 0.52 * open, 0.18, 1.0);

    let puddle = wet * (0.45 + 0.55 * (1.0 - height_ao));
    albedo = clamp(albedo * (1.0 - wet_factor * puddle), vec3f(0.0), vec3f(1.0));

    let facet_rough = (facet_hash - 0.5) * facet_rough_amp * facet_blend;
    var rough = base_rough + facet_rough + arris * 0.16 + dust_mask * 0.22 + 0.10 * wear;
    rough = rough * (1.0 - 0.62 * puddle) + 0.05 * puddle;
    rough = clamp(rough, 0.04, 0.98);

    // Store smooth plane-catch glint only; pinpoint micro-spark runs analytically per-pixel.
    let plane_catch = cry_ss(0.42, 0.92, abs(dot(c0.basis.w, vec3f(0.55, 0.42, 0.72))));
    let glint = clamp(plane_catch * 0.52 * glint_strength * (0.35 + 0.65 * open), 0.0, 1.0);
    let layer_id = (c0.h_grain & 0x00ffffffu) | 0x01000000u;

    return HoloBakeSample(
        macro_h,
        CrystalSample(albedo, normal, rough, metal_base, macro_h, c0.edge_m, open, glint, layer_id),
    );
}

// One-time GPU pre-bake entry point: exact macro surface height at mip 0 plus
// compact aliasing-free surface G-buffer layers for all 3 panels (1 Voronoi/texel!).
@compute @workgroup_size(8, 8, 1)
fn bake_height(@builtin(global_invocation_id) gid: vec3u) {
    let tw = cfg.bake_info.x;
    let th = cfg.bake_info.y;
    if (gid.x >= tw || gid.y >= th || gid.z >= 3u) {
        return;
    }
    let spec = holo_panel_spec(gid.z, cfg.dims.w);
    let u = (f32(gid.x) + 0.5) / f32(tw);
    let v = (f32(gid.y) + 0.5) / f32(th);
    let wx = cfg.uv_bounds.x + u / cfg.uv_bounds.z;
    let wy = cfg.uv_bounds.y + v / cfg.uv_bounds.w;
    let baked = holo_bake_macro(spec, wx, wy, 0.00035);
    let s = baked.sample;
    let coord = vec2i(i32(gid.x), i32(gid.y));
    let layer = i32(gid.z);
    textureStore(bake_out, coord, layer, vec4f(baked.macro_h, 0.0, 0.0, 0.0));
    textureStore(gbuf_a_out, coord, layer, vec4f(s.albedo, s.edge_sdf));
    textureStore(
        gbuf_b_out,
        coord,
        layer,
        vec4u(
            pack2x16snorm(vec2f(s.normal.x, s.normal.y)),
            pack4x8unorm(vec4f(s.rough, s.open, s.glint, s.metal)),
            s.layer_id,
            0u,
        ),
    );
}

// Conservative max-height mip pyramid builder.
// First pass (mip 0 -> mip 1) dilates by a 1-texel border (4x4 window + small safety margin)
// so every coarse cell strictly upper-bounds continuous surface heights including sharp walls.
@compute @workgroup_size(8, 8, 1)
fn build_max_mip(@builtin(global_invocation_id) gid: vec3u) {
    let dw = mip_cfg.dst_size.x;
    let dh = mip_cfg.dst_size.y;
    if (gid.x >= dw || gid.y >= dh || gid.z >= 3u) {
        return;
    }
    let layer = i32(gid.z);
    let sdim = vec2i(textureDimensions(mip_src, 0));
    let max_coord = sdim - vec2i(1, 1);
    let sx = i32(gid.x) * 2;
    let sy = i32(gid.y) * 2;

    var m = -1.0e9;
    if (mip_cfg.dst_size.w != 0u) {
        for (var oy = -1; oy <= 2; oy = oy + 1) {
            for (var ox = -1; ox <= 2; ox = ox + 1) {
                let c = clamp(vec2i(sx + ox, sy + oy), vec2i(0, 0), max_coord);
                m = max(m, textureLoad(mip_src, c, layer, 0).x);
            }
        }
        m = m + 0.00018;
    } else {
        let c00 = clamp(vec2i(sx, sy), vec2i(0, 0), max_coord);
        let c10 = clamp(vec2i(sx + 1, sy), vec2i(0, 0), max_coord);
        let c01 = clamp(vec2i(sx, sy + 1), vec2i(0, 0), max_coord);
        let c11 = clamp(vec2i(sx + 1, sy + 1), vec2i(0, 0), max_coord);
        m = max(
            max(textureLoad(mip_src, c00, layer, 0).x, textureLoad(mip_src, c10, layer, 0).x),
            max(textureLoad(mip_src, c01, layer, 0).x, textureLoad(mip_src, c11, layer, 0).x),
        );
    }
    textureStore(bake_out, vec2i(i32(gid.x), i32(gid.y)), layer, vec4f(m, 0.0, 0.0, 0.0));
}

// Bilinear mip-0 height sample plus local min/max span and twist (non-planarity) to detect Voronoi cliffs.
// Returns vec4f(h_bilinear, h_min, h_max, twist).
fn holo_sample_h0_info(panel: i32, uv: vec2f) -> vec4f {
    let tw = f32(cfg.bake_info.x);
    let th = f32(cfg.bake_info.y);
    let max_c = vec2i(i32(cfg.bake_info.x) - 1, i32(cfg.bake_info.y) - 1);
    let tc = uv * vec2f(tw, th) - vec2f(0.5);
    let i0 = vec2i(floor(tc));
    let f = clamp(tc - floor(tc), vec2f(0.0), vec2f(1.0));
    let c00 = clamp(i0, vec2i(0, 0), max_c);
    let c10 = clamp(i0 + vec2i(1, 0), vec2i(0, 0), max_c);
    let c01 = clamp(i0 + vec2i(0, 1), vec2i(0, 0), max_c);
    let c11 = clamp(i0 + vec2i(1, 1), vec2i(0, 0), max_c);
    let h00 = textureLoad(hiz_tex, c00, panel, 0).x;
    let h10 = textureLoad(hiz_tex, c10, panel, 0).x;
    let h01 = textureLoad(hiz_tex, c01, panel, 0).x;
    let h11 = textureLoad(hiz_tex, c11, panel, 0).x;
    let h_bil = mix(mix(h00, h10, f.x), mix(h01, h11, f.x), f.y);
    let h_lo = min(min(h00, h10), min(h01, h11));
    let h_hi = max(max(h00, h10), max(h01, h11));
    let twist = abs((h00 + h11) - (h10 + h01));
    return vec4f(h_bil, h_lo, h_hi, twist);
}

fn holo_sample_h0_bilinear(panel: i32, wx: f32, wy: f32) -> f32 {
    let uv = (vec2f(wx, wy) - cfg.uv_bounds.xy) * cfg.uv_bounds.zw;
    return holo_sample_h0_info(panel, uv).x;
}

// C^1-continuous 3x3 quadratic B-spline height evaluator (zero Voronoi calls, kills diamond sawtooth).
fn holo_sample_h0_bspline(panel: i32, wx: f32, wy: f32) -> f32 {
    let tw = i32(cfg.bake_info.x);
    let th = i32(cfg.bake_info.y);
    let max_c = vec2i(tw - 1, th - 1);
    let uv = (vec2f(wx, wy) - cfg.uv_bounds.xy) * cfg.uv_bounds.zw;
    let tc = uv * vec2f(f32(tw), f32(th)) - vec2f(0.5);
    let base = vec2i(floor(tc + vec2f(0.5)));
    let u = tc - vec2f(f32(base.x), f32(base.y));

    let wx_m = 0.5 * (0.5 - u.x) * (0.5 - u.x);
    let wx_0 = 0.75 - u.x * u.x;
    let wx_p = 0.5 * (0.5 + u.x) * (0.5 + u.x);
    let wy_m = 0.5 * (0.5 - u.y) * (0.5 - u.y);
    let wy_0 = 0.75 - u.y * u.y;
    let wy_p = 0.5 * (0.5 + u.y) * (0.5 + u.y);

    let x_m = clamp(base.x - 1, 0, max_c.x);
    let x_0 = clamp(base.x, 0, max_c.x);
    let x_p = clamp(base.x + 1, 0, max_c.x);
    let y_m = clamp(base.y - 1, 0, max_c.y);
    let y_0 = clamp(base.y, 0, max_c.y);
    let y_p = clamp(base.y + 1, 0, max_c.y);

    let r_m = wx_m * textureLoad(hiz_tex, vec2i(x_m, y_m), panel, 0).x
        + wx_0 * textureLoad(hiz_tex, vec2i(x_0, y_m), panel, 0).x
        + wx_p * textureLoad(hiz_tex, vec2i(x_p, y_m), panel, 0).x;
    let r_0 = wx_m * textureLoad(hiz_tex, vec2i(x_m, y_0), panel, 0).x
        + wx_0 * textureLoad(hiz_tex, vec2i(x_0, y_0), panel, 0).x
        + wx_p * textureLoad(hiz_tex, vec2i(x_p, y_0), panel, 0).x;
    let r_p = wx_m * textureLoad(hiz_tex, vec2i(x_m, y_p), panel, 0).x
        + wx_0 * textureLoad(hiz_tex, vec2i(x_0, y_p), panel, 0).x
        + wx_p * textureLoad(hiz_tex, vec2i(x_p, y_p), panel, 0).x;
    return wy_m * r_m + wy_0 * r_0 + wy_p * r_p;
}

// Fast per-pixel triplanar 2D cellular crazing crack evaluator (9 cells, zero 3D Voronoi!).
// Keeps cracks razor-sharp and continuous at full 1920x1080 resolution with zero dots/blur.
fn holo_hash2(ix: i32, iy: i32, seed: u32) -> u32 {
    return cry_hash_mix(u32(ix) * 0x8da6b343u + u32(iy) * 0xd8163841u + seed * 0xcb1ab31fu);
}

fn holo_voronoi2_edge(p: vec2f, seed: u32) -> vec3f {
    let i = floor(p);
    let f = p - i;
    let ci = i32(i.x);
    let cj = i32(i.y);
    var r0 = vec2f(0.0);
    var d0 = 9.0;
    var h0 = 0u;
    var o0 = vec2i(0, 0);
    var r1 = vec2f(0.0);
    var d1 = 9.0;
    for (var oy = -1; oy <= 1; oy = oy + 1) {
        for (var ox = -1; ox <= 1; ox = ox + 1) {
            let h = holo_hash2(ci + ox, cj + oy, seed);
            let jitter = vec2f(f32(h & 1023u), f32((h >> 10u) & 1023u)) * (1.0 / 1023.0);
            let r = vec2f(f32(ox), f32(oy)) + jitter - f;
            let d2 = dot(r, r);
            if (d2 < d0) {
                d1 = d0;
                r1 = r0;
                d0 = d2;
                r0 = r;
                h0 = h;
                o0 = vec2i(ox, oy);
            } else if (d2 < d1) {
                d1 = d2;
                r1 = r;
            }
        }
    }
    let diff = r1 - r0;
    let dl = max(sqrt(dot(diff, diff)), 1.0e-5);
    let edge = max(dot(0.5 * (r0 + r1), diff / dl), 0.0);
    return vec3f(edge, cry_unit(h0 * 0x27d4eb2du), 0.0);
}

fn holo_eval_cracks_2d(
    hx: f32,
    hy: f32,
    hz: f32,
    n: vec3f,
    layer_id: u32,
    edge_sdf: f32,
    density: f32,
    scale_m: f32,
    fp: f32,
) -> f32 {
    if (density <= 0.01) {
        return 0.0;
    }
    let an = abs(n);
    var uv2 = vec2f(hx, hy);
    if (an.x >= an.y && an.x >= an.z) {
        uv2 = vec2f(hy, hz);
    } else if (an.y >= an.z) {
        uv2 = vec2f(hx, hz);
    }
    let freq = (2.4 + 2.2 * density) / max(scale_m, 1.0e-4);
    let seed = layer_id & 0x7fffffffu;
    let g_off = vec2f(
        cry_unit(seed * 0x9e3779b1u),
        cry_unit(seed * 0x85ebca6bu),
    ) * 17.3;
    let q_base = uv2 * freq + g_off;
    // Lightweight organic curve warp (no 3D noise!).
    let w1_sin = sin(q_base.y * 2.1 + q_base.x * 1.13 + g_off.x) * 0.14
        + sin(q_base.y * 4.7 - q_base.x * 2.9) * 0.05;
    let w2_sin = sin(q_base.x * 2.3 - q_base.y * 1.27 + g_off.y) * 0.14
        + sin(q_base.x * 4.3 + q_base.y * 3.1) * 0.05;
    let q = q_base + vec2f(w1_sin, w2_sin);

    let v1 = holo_voronoi2_edge(q, seed + 991u);
    let px_q = max(fp * freq, 0.008);
    let w1 = max(0.018 + 0.018 * density, px_q * 0.95);
    let aa1 = 1.0 - cry_ss(0.0, w1, v1.x);
    let gate1 = cry_ss(0.30, 0.66, v1.y + density * 0.42);
    let c1 = aa1 * gate1 * clamp((0.018 + 0.018 * density) / w1, 0.25, 1.0);

    var c2 = 0.0;
    if (px_q < 0.018) {
        let v2 = holo_voronoi2_edge(q * 2.18 + vec2f(3.7, -1.9), seed + 2311u);
        let w2 = max((0.015 + 0.015 * density) * 0.95, px_q * 2.18 * 0.95);
        let gate2 = cry_ss(0.42, 0.78, v2.y + density * 0.36);
        c2 = (1.0 - cry_ss(0.0, w2, v2.x)) * gate2 * 0.48 * clamp(0.025 / w2, 0.2, 1.0);
    }

    let edge_fade = cry_ss(0.0006, 0.0028, edge_sdf);
    return clamp((c1 + c2 * (1.0 - 0.5 * c1)) * edge_fade, 0.0, 1.0);
}

// Fast per-pixel analytical micro-sparkle glint (zero G-buffer dot artifacts!).
fn holo_micro_spark(hx: f32, hy: f32, hz: f32, scale_m: f32, seed: u32, fp: f32) -> f32 {
    let k_micro = cry_keep(scale_m * 0.06, fp);
    if (k_micro <= 0.0) {
        return 0.0;
    }
    let gp_scale = 1.0 / (scale_m * 0.055);
    let gp = vec3f(hx * gp_scale, hy * gp_scale, hz * gp_scale);
    let gc = floor(gp);
    let gf = gp - gc;
    let cell_h = cry_hash3(i32(gc.x), i32(gc.y), i32(gc.z) ^ i32(seed));
    let g_pos = cry_three(cell_h * 0x45d9f3bu);
    let gd = gf - (vec3f(0.2) + g_pos * 0.6);
    let spark_dot = 1.0 - cry_ss(0.0, 0.16, sqrt(dot(gd, gd)));
    return cry_ss(0.84, 0.99, cry_unit(cell_h)) * spark_dot * spark_dot * k_micro;
}

// C^1-continuous 3x3 quadratic B-spline slope estimator on exact mip-0 heights (zero extra Voronoi calls!).
// Eliminates anisotropic texel stair-stepping and mismatched (bilinear - analytical) forward-diff spikes.
fn holo_wall_slope(_spec: HoloPanelSpec, panel: i32, wx: f32, wy: f32, _hz: f32, _fp: f32, _is_cliff: bool) -> vec3f {
    let tw = i32(cfg.bake_info.x);
    let th = i32(cfg.bake_info.y);
    let max_c = vec2i(tw - 1, th - 1);
    let uv = (vec2f(wx, wy) - cfg.uv_bounds.xy) * cfg.uv_bounds.zw;
    let tc = uv * vec2f(f32(tw), f32(th)) - vec2f(0.5);
    let base = vec2i(floor(tc + vec2f(0.5)));
    let u = tc - vec2f(f32(base.x), f32(base.y));

    let wx_m = 0.5 * (0.5 - u.x) * (0.5 - u.x);
    let wx_0 = 0.75 - u.x * u.x;
    let wx_p = 0.5 * (0.5 + u.x) * (0.5 + u.x);
    let wy_m = 0.5 * (0.5 - u.y) * (0.5 - u.y);
    let wy_0 = 0.75 - u.y * u.y;
    let wy_p = 0.5 * (0.5 + u.y) * (0.5 + u.y);

    let dwx_m = u.x - 0.5;
    let dwx_0 = -2.0 * u.x;
    let dwx_p = u.x + 0.5;
    let dwy_m = u.y - 0.5;
    let dwy_0 = -2.0 * u.y;
    let dwy_p = u.y + 0.5;

    let x_m = clamp(base.x - 1, 0, max_c.x);
    let x_0 = clamp(base.x, 0, max_c.x);
    let x_p = clamp(base.x + 1, 0, max_c.x);
    let y_m = clamp(base.y - 1, 0, max_c.y);
    let y_0 = clamp(base.y, 0, max_c.y);
    let y_p = clamp(base.y + 1, 0, max_c.y);

    let hmm = textureLoad(hiz_tex, vec2i(x_m, y_m), panel, 0).x;
    let h0m = textureLoad(hiz_tex, vec2i(x_0, y_m), panel, 0).x;
    let hpm = textureLoad(hiz_tex, vec2i(x_p, y_m), panel, 0).x;
    let hm0 = textureLoad(hiz_tex, vec2i(x_m, y_0), panel, 0).x;
    let h00 = textureLoad(hiz_tex, vec2i(x_0, y_0), panel, 0).x;
    let hp0 = textureLoad(hiz_tex, vec2i(x_p, y_0), panel, 0).x;
    let hmp = textureLoad(hiz_tex, vec2i(x_m, y_p), panel, 0).x;
    let h0p = textureLoad(hiz_tex, vec2i(x_0, y_p), panel, 0).x;
    let hpp = textureLoad(hiz_tex, vec2i(x_p, y_p), panel, 0).x;

    let dh_du = wy_m * (dwx_m * hmm + dwx_0 * h0m + dwx_p * hpm)
        + wy_0 * (dwx_m * hm0 + dwx_0 * h00 + dwx_p * hp0)
        + wy_p * (dwx_m * hmp + dwx_0 * h0p + dwx_p * hpp);
    let dh_dv = dwy_m * (wx_m * hmm + wx_0 * h0m + wx_p * hpm)
        + dwy_0 * (wx_m * hm0 + wx_0 * h00 + wx_p * hp0)
        + dwy_p * (wx_m * hmp + wx_0 * h0p + wx_p * hpp);

    let dx = dh_du * (f32(tw) * cfg.uv_bounds.z);
    let dy = dh_dv * (f32(th) * cfg.uv_bounds.w);
    let slope = sqrt(dx * dx + dy * dy);
    if (slope > 1.0e-4) {
        return vec3f(dx / slope, dy / slope, slope);
    }
    return vec3f(0.0, 0.0, 0.0);
}

struct HoloHit {
    hi_t: f32,
    lo_t: f32,
    h: f32,
    hit: bool,
    is_cliff: bool,
    hash: u32,
    edge_u: f32,
}

// Hybrid conservative 2D quadtree Hi-Z ray-march:
// - Levels >= 1: pure max-height mip skip (zero Voronoi calls).
// - Level 0: bilinear check on smooth planar facets; exact analytical Voronoi gate
//   on steep cliff cells for 100% razor-smooth silhouettes with zero scallops or barcodes.
fn holo_hiz_march(
    spec: HoloPanelSpec,
    panel: i32,
    cam_pos: vec3f,
    rd: vec3f,
    inv_rz: f32,
    t_enter: f32,
    t_exit: f32,
) -> HoloHit {
    let tex_w = i32(cfg.bake_info.x);
    let tex_h = i32(cfg.bake_info.y);
    let max_mip = i32(cfg.bake_info.w);
    let uv0 = (cam_pos.xy - cfg.uv_bounds.xy) * cfg.uv_bounds.zw;
    let duv = rd.xy * cfg.uv_bounds.zw;
    let has_du = abs(duv.x) > 1.0e-8;
    let has_dv = abs(duv.y) > 1.0e-8;
    let inv_du = select(0.0, 1.0 / duv.x, has_du);
    let inv_dv = select(0.0, 1.0 / duv.y, has_dv);
    let step_u_add = select(0.0, 1.0, duv.x >= 0.0);
    let step_v_add = select(0.0, 1.0, duv.y >= 0.0);

    var level = clamp(max_mip - 6, 2, 4);
    var t = t_enter;
    var last_air_t = t_enter;
    let min_dt = 2.0e-6;

    for (var i = 0u; i < HOLO_HIZ_MAX_STEPS; i = i + 1u) {
        if (t >= t_exit) {
            break;
        }
        let uv = uv0 + duv * t;
        if (uv.x < 0.0 || uv.x >= 1.0 || uv.y < 0.0 || uv.y >= 1.0) {
            break;
        }
        let rz = cam_pos.z + rd.z * t;
        let res = vec2i(max(tex_w >> u32(level), 1), max(tex_h >> u32(level), 1));
        let res_f = vec2f(f32(res.x), f32(res.y));
        let cell = clamp(vec2i(floor(uv * res_f)), vec2i(0, 0), res - vec2i(1, 1));

        if (level == 0) {
            let bu = (f32(cell.x) + step_u_add) / res_f.x;
            let bv = (f32(cell.y) + step_v_add) / res_f.y;
            let tx = select(1.0e20, max((bu - uv.x) * inv_du, 0.0), has_du);
            let ty = select(1.0e20, max((bv - uv.y) * inv_dv, 0.0), has_dv);
            let t_next = min(t + min(tx, ty) + min_dt, t_exit);
            let uv_next = uv0 + duv * t_next;
            let rz_next = cam_pos.z + rd.z * t_next;

            let info = holo_sample_h0_info(panel, uv);
            let info_next = holo_sample_h0_info(panel, uv_next);
            let local_hi = max(info.z, info_next.z);

            if (min(rz, rz_next) <= local_hi + 0.00004) {
                let local_lo = min(info.y, info_next.y);
                let is_cliff = (local_hi - local_lo) >= HOLO_CLIFF_RANGE;
                if (is_cliff) {
                    let p_nxt = cam_pos + rd * t_next;
                    let pr = holo_eval_height_probe_z(spec, p_nxt.x, p_nxt.y, p_nxt.z);
                    if (p_nxt.z <= pr.h) {
                        return HoloHit(t_next, last_air_t, pr.h, true, true, pr.hash, pr.edge_u);
                    }
                } else {
                    if (rz <= info.x) {
                        return HoloHit(t, last_air_t, info.x, true, false, 0u, 0.0);
                    }
                    if (rz_next <= info_next.x) {
                        return HoloHit(t_next, t, info_next.x, true, false, 0u, 0.0);
                    }
                }
            }

            // Keep last_air_t strictly at the confirmed-air point BEFORE stepping.
            last_air_t = t;
            t = t_next;
            if (level < max_mip) {
                let n_cell = vec2i(floor(uv_next * res_f));
                if ((n_cell.x >> 1u) != (cell.x >> 1u) || (n_cell.y >> 1u) != (cell.y >> 1u)) {
                    level = level + 1;
                }
            }
        } else {
            let h_max = textureLoad(hiz_tex, cell, panel, level).x;
            if (rz <= h_max) {
                level = level - 1;
            } else {
                let bu = (f32(cell.x) + step_u_add) / res_f.x;
                let bv = (f32(cell.y) + step_v_add) / res_f.y;
                let tx = select(1.0e20, max((bu - uv.x) * inv_du, 0.0), has_du);
                let ty = select(1.0e20, max((bv - uv.y) * inv_dv, 0.0), has_dv);
                let t_next = min(t + min(tx, ty) + min_dt, t_exit);
                let rz_next = cam_pos.z + rd.z * t_next;
                if (rz_next > h_max) {
                    last_air_t = t;
                    t = t_next;
                    if (level < max_mip) {
                        let n_uv = uv0 + duv * t;
                        let n_cell = vec2i(floor(n_uv * res_f));
                        if ((n_cell.x >> 1u) != (cell.x >> 1u) || (n_cell.y >> 1u) != (cell.y >> 1u)) {
                            level = level + 1;
                        }
                    }
                } else {
                    // Ray enters h_max plane inside this tile: jump straight to entry and descend.
                    let t_plane = clamp((h_max - cam_pos.z) * inv_rz, t, t_next);
                    last_air_t = t;
                    t = t_plane;
                    level = level - 1;
                }
            }
        }
    }
    return HoloHit(t_exit, last_air_t, 0.0, false, false, 0u, 0.0);
}

// Depth-aware G-buffer fetch: bilinearly filters smooth crystal interiors
// and matches exact analytical grain ID on steep Voronoi boundaries (zero bleed/striping).
fn holo_sample_gbuf(
    spec: HoloPanelSpec,
    panel: i32,
    wx: f32,
    wy: f32,
    hz: f32,
    is_cliff: bool,
    exact_layer_id: u32,
    exact_edge_sdf: f32,
) -> CrystalSample {
    let tw = f32(cfg.bake_info.x);
    let th = f32(cfg.bake_info.y);
    let max_c = vec2i(i32(cfg.bake_info.x) - 1, i32(cfg.bake_info.y) - 1);
    let uv = (vec2f(wx, wy) - cfg.uv_bounds.xy) * cfg.uv_bounds.zw;
    let tc = uv * vec2f(tw, th) - vec2f(0.5);
    let i0 = vec2i(floor(tc));
    let f = clamp(tc - floor(tc), vec2f(0.0), vec2f(1.0));
    let c00 = clamp(i0, vec2i(0, 0), max_c);
    let c10 = clamp(i0 + vec2i(1, 0), vec2i(0, 0), max_c);
    let c01 = clamp(i0 + vec2i(0, 1), vec2i(0, 0), max_c);
    let c11 = clamp(i0 + vec2i(1, 1), vec2i(0, 0), max_c);

    let h00 = textureLoad(hiz_tex, c00, panel, 0).x;
    let h10 = textureLoad(hiz_tex, c10, panel, 0).x;
    let h01 = textureLoad(hiz_tex, c01, panel, 0).x;
    let h11 = textureLoad(hiz_tex, c11, panel, 0).x;
    let h_lo = min(min(h00, h10), min(h01, h11));
    let h_hi = max(max(h00, h10), max(h01, h11));

    let d00 = abs(h00 - hz);
    let d10 = abs(h10 - hz);
    let d01 = abs(h01 - hz);
    let d11 = abs(h11 - hz);

    if (is_cliff || (h_hi - h_lo) >= HOLO_CLIFF_RANGE) {
        let b00 = textureLoad(gbuf_b_tex, c00, panel, 0);
        let b10 = textureLoad(gbuf_b_tex, c10, panel, 0);
        let b01 = textureLoad(gbuf_b_tex, c01, panel, 0);
        let b11 = textureLoad(gbuf_b_tex, c11, panel, 0);
        let a00 = textureLoad(gbuf_a_tex, c00, panel, 0);
        let a10 = textureLoad(gbuf_a_tex, c10, panel, 0);
        let a01 = textureLoad(gbuf_a_tex, c01, panel, 0);
        let a11 = textureLoad(gbuf_a_tex, c11, panel, 0);

        // Bilateral grain-masked bilinear filter: smooth within the exact winning grain,
        // zero color/normal bleed from neighboring crystals across cliffs!
        let w00_b = (1.0 - f.x) * (1.0 - f.y);
        let w10_b = f.x * (1.0 - f.y);
        let w01_b = (1.0 - f.x) * f.y;
        let w11_b = f.x * f.y;

        var target_id = exact_layer_id;
        if (!(is_cliff && exact_layer_id != 0u)) {
            var best_b = b00;
            var best_d = d00;
            if (d10 < best_d) { best_d = d10; best_b = b10; }
            if (d01 < best_d) { best_d = d01; best_b = b01; }
            if (d11 < best_d) { best_b = b11; }
            target_id = best_b.z;
        }

        let m00 = select(0.0, w00_b + 1.0e-4, b00.z == target_id);
        let m10 = select(0.0, w10_b + 1.0e-4, b10.z == target_id);
        let m01 = select(0.0, w01_b + 1.0e-4, b01.z == target_id);
        let m11 = select(0.0, w11_b + 1.0e-4, b11.z == target_id);
        let m_sum = m00 + m10 + m01 + m11;

        var a_out = a00;
        var nxy = unpack2x16snorm(b00.x);
        var p4 = unpack4x8unorm(b00.y);
        var use_id = target_id;
        if (m_sum > 1.0e-6) {
            let inv_m = 1.0 / m_sum;
            a_out = (a00 * m00 + a10 * m10 + a01 * m01 + a11 * m11) * inv_m;
            nxy = (unpack2x16snorm(b00.x) * m00
                + unpack2x16snorm(b10.x) * m10
                + unpack2x16snorm(b01.x) * m01
                + unpack2x16snorm(b11.x) * m11) * inv_m;
            p4 = (unpack4x8unorm(b00.y) * m00
                + unpack4x8unorm(b10.y) * m10
                + unpack4x8unorm(b01.y) * m01
                + unpack4x8unorm(b11.y) * m11) * inv_m;
        } else {
            // Fallback to height-closest corner (zero harsh black stripes).
            var best_a = a00;
            var best_b = b00;
            var best_d = d00;
            if (d10 < best_d) { best_d = d10; best_a = a10; best_b = b10; }
            if (d01 < best_d) { best_d = d01; best_a = a01; best_b = b01; }
            if (d11 < best_d) { best_a = a11; best_b = b11; }
            a_out = best_a;
            nxy = unpack2x16snorm(best_b.x);
            p4 = unpack4x8unorm(best_b.y);
            use_id = best_b.z;
        }
        let nz = sqrt(max(1.0 - min(dot(nxy, nxy), 0.999), 0.001));
        let use_edge = select(a_out.w, exact_edge_sdf, is_cliff);
        return CrystalSample(a_out.xyz, cry_norm3(vec3f(nxy, nz)), p4.x, p4.w, hz, use_edge, p4.y, p4.z, use_id);
    }

    let a00 = textureLoad(gbuf_a_tex, c00, panel, 0);
    let a10 = textureLoad(gbuf_a_tex, c10, panel, 0);
    let a01 = textureLoad(gbuf_a_tex, c01, panel, 0);
    let a11 = textureLoad(gbuf_a_tex, c11, panel, 0);
    let a_bil = mix(mix(a00, a10, f.x), mix(a01, a11, f.x), f.y);

    let b00 = textureLoad(gbuf_b_tex, c00, panel, 0);
    let b10 = textureLoad(gbuf_b_tex, c10, panel, 0);
    let b01 = textureLoad(gbuf_b_tex, c01, panel, 0);
    let b11 = textureLoad(gbuf_b_tex, c11, panel, 0);
    var layer_id = b00.z;
    if (d10 < d00 && d10 <= d01 && d10 <= d11) { layer_id = b10.z; }
    else if (d01 < d00 && d01 <= d11) { layer_id = b01.z; }
    else if (d11 < d00) { layer_id = b11.z; }
    let nxy = mix(
        mix(unpack2x16snorm(b00.x), unpack2x16snorm(b10.x), f.x),
        mix(unpack2x16snorm(b01.x), unpack2x16snorm(b11.x), f.x),
        f.y,
    );
    let nz = sqrt(max(1.0 - min(dot(nxy, nxy), 0.999), 0.001));
    let p4 = mix(
        mix(unpack4x8unorm(b00.y), unpack4x8unorm(b10.y), f.x),
        mix(unpack4x8unorm(b01.y), unpack4x8unorm(b11.y), f.x),
        f.y,
    );
    return CrystalSample(a_bil.xyz, cry_norm3(vec3f(nxy, nz)), p4.x, p4.w, hz, a_bil.w, p4.y, p4.z, layer_id);
}

// Fast Hi-Z horizon self-shadow ray reusing the exact same max-height mip pyramid.
fn holo_hiz_shadow(
    panel: i32,
    origin: vec3f,
    sun_dir: vec3f,
    z_max: f32,
    bias: f32,
    max_dist: f32,
) -> f32 {
    let tex_w = i32(cfg.bake_info.x);
    let tex_h = i32(cfg.bake_info.y);
    let max_mip = i32(cfg.bake_info.w);
    let global_max = min(z_max, textureLoad(hiz_tex, vec2i(0, 0), panel, max_mip).x);
    let uv0 = (origin.xy - cfg.uv_bounds.xy) * cfg.uv_bounds.zw;
    let duv = sun_dir.xy * cfg.uv_bounds.zw;
    let has_du = abs(duv.x) > 1.0e-8;
    let has_dv = abs(duv.y) > 1.0e-8;
    let inv_du = select(0.0, 1.0 / duv.x, has_du);
    let inv_dv = select(0.0, 1.0 / duv.y, has_dv);
    let step_u_add = select(0.0, 1.0, duv.x >= 0.0);
    let step_v_add = select(0.0, 1.0, duv.y >= 0.0);

    var level = 2;
    var st = 0.0022;
    let min_dt = 2.0e-6;
    var occ = 0.0;

    for (var i = 0u; i < HOLO_SHADOW_HIZ_STEPS; i = i + 1u) {
        if (st >= max_dist) {
            break;
        }
        let rz = origin.z + bias + sun_dir.z * st;
        if (rz >= global_max) {
            break;
        }
        let uv = uv0 + duv * st;
        if (uv.x < 0.0 || uv.x >= 1.0 || uv.y < 0.0 || uv.y >= 1.0) {
            break;
        }
        let res = vec2i(max(tex_w >> u32(level), 1), max(tex_h >> u32(level), 1));
        let res_f = vec2f(f32(res.x), f32(res.y));
        let cell = clamp(vec2i(floor(uv * res_f)), vec2i(0, 0), res - vec2i(1, 1));
        let h_max = textureLoad(hiz_tex, cell, panel, level).x;

        if (rz > h_max) {
            let bu = (f32(cell.x) + step_u_add) / res_f.x;
            let bv = (f32(cell.y) + step_v_add) / res_f.y;
            let tx = select(1.0e20, max((bu - uv.x) * inv_du, 0.0), has_du);
            let ty = select(1.0e20, max((bv - uv.y) * inv_dv, 0.0), has_dv);
            st = st + min(tx, ty) + min_dt;
            if (level < max_mip) {
                let n_uv = uv0 + duv * st;
                let n_cell = vec2i(floor(n_uv * res_f));
                if ((n_cell.x >> 1u) != (cell.x >> 1u) || (n_cell.y >> 1u) != (cell.y >> 1u)) {
                    level = level + 1;
                }
            }
        } else if (level > 0) {
            level = level - 1;
        } else {
            let diff = h_max - rz;
            if (diff > 0.0) {
                let u = clamp(st / max_dist, 0.0, 1.0);
                let soft = 0.0014 + 0.0026 * u;
                let pen = clamp(diff / soft, 0.0, 1.0) * (1.0 - 0.10 * u);
                occ = max(occ, pen);
                if (occ > 0.92) {
                    break;
                }
            }
            let bu = (f32(cell.x) + step_u_add) / res_f.x;
            let bv = (f32(cell.y) + step_v_add) / res_f.y;
            let tx = select(1.0e20, max((bu - uv.x) * inv_du, 0.0), has_du);
            let ty = select(1.0e20, max((bv - uv.y) * inv_dv, 0.0), has_dv);
            st = st + min(tx, ty) + min_dt;
            if (level < max_mip) {
                let n_uv = uv0 + duv * st;
                let n_cell = vec2i(floor(n_uv * res_f));
                if ((n_cell.x >> 1u) != (cell.x >> 1u) || (n_cell.y >> 1u) != (cell.y >> 1u)) {
                    level = level + 1;
                }
            }
        }
    }
    return 1.0 - 0.92 * occ;
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let width = cfg.dims.x;
    let height = cfg.dims.y;
    if (gid.x >= width || gid.y >= height) {
        return;
    }

    let panel_w = width / 3u;
    let panel_idx = min(gid.x / max(panel_w, 1u), 2u);
    let panel_i = i32(panel_idx);
    let local_x = gid.x - panel_idx * panel_w;
    let actual_pw = select(panel_w, width - 2u * panel_w, panel_idx == 2u);

    // Crisp 4-pixel slate separator between panels when requested.
    if ((cfg.dims.z & 1u) != 0u) {
        let on_seam = (panel_idx > 0u && local_x < 2u) || (panel_idx < 2u && local_x + 2u >= actual_pw);
        if (on_seam) {
            textureStore(out_tex, vec2i(i32(gid.x), i32(gid.y)), vec4f(0.07, 0.09, 0.13, 1.0));
            return;
        }
    }

    let spec = holo_panel_spec(panel_idx, cfg.dims.w);
    let relief_eff = spec.params.relief_m * spec.height_boost;
    let z_max = 0.72 * relief_eff;
    let z_min = -0.36 * relief_eff;

    // 15-degree grazing camera matching `examples/crystal_holo3d.rs`.
    let elev_rad = 15.0 * (OPT_PI / 180.0);
    let dist = 0.245;
    let cam_target = vec3f(0.0, 0.014, 0.002);
    let cam_pos = vec3f(
        cam_target.x,
        cam_target.y - dist * cos(elev_rad),
        cam_target.z + dist * sin(elev_rad),
    );
    let fwd = cry_norm3(cam_target - cam_pos);
    let right = cry_norm3(cross(fwd, vec3f(0.0, 0.0, 1.0)));
    let up = cry_norm3(cross(right, fwd));
    let vfov_rad = 18.0 * (OPT_PI / 180.0);
    let tan_half_v = tan(vfov_rad * 0.5);
    let aspect = f32(actual_pw) / max(f32(height), 1.0);
    let pixel_angle = vfov_rad / max(f32(height), 1.0);

    let ndc_x = ((f32(local_x) + 0.5) / max(f32(actual_pw), 1.0)) * 2.0 - 1.0;
    let ndc_y = 1.0 - ((f32(gid.y) + 0.5) / max(f32(height), 1.0)) * 2.0;
    let rd = cry_norm3(fwd + right * (ndc_x * tan_half_v * aspect) + up * (ndc_y * tan_half_v));
    let view_dir = -rd;
    let inv_rz = 1.0 / min(rd.z, -0.02);

    let sun_dir = cry_norm3(vec3f(0.84, 0.49, 0.23));
    let sun_col = vec3f(4.05, 3.42, 2.68);
    let fill_dir = cry_norm3(vec3f(-0.72, -0.35, 0.59));
    let sky_fill = vec3f(0.36, 0.48, 0.68);

    // Hybrid conservative Hi-Z ray-march through baked max-height pyramid.
    let t_enter = max((z_max - cam_pos.z) * inv_rz, 0.02);
    let t_exit = max((z_min - cam_pos.z) * inv_rz, t_enter + 0.002);
    let m = holo_hiz_march(spec, panel_i, cam_pos, rd, inv_rz, t_enter, t_exit);

    // Exact analytical bisection on steep cliffs (guarantees 100% razor-smooth silhouettes);
    // fast bilinear refinement on smooth planar facets (zero Voronoi calls!).
    var final_t = max(t_exit, 0.02);
    var hz = holo_sample_h0_bilinear(panel_i, cam_pos.x + rd.x * final_t, cam_pos.y + rd.y * final_t);
    var exact_layer_id = 0u;
    var exact_edge_sdf = 0.0;
    if (m.hit) {
        var lo = m.lo_t;
        var hi = m.hi_t;
        var hi_h = m.h;
        if (m.is_cliff) {
            var best_hash = m.hash;
            var best_edge_u = m.edge_u;
            for (var j = 0u; j < HOLO_REFINE_STEPS; j = j + 1u) {
                let mid = 0.5 * (lo + hi);
                let rp = cam_pos + rd * mid;
                let pr = holo_eval_height_probe_z(spec, rp.x, rp.y, rp.z);
                if (rp.z <= pr.h) {
                    hi = mid;
                    hi_h = pr.h;
                    best_hash = pr.hash;
                    best_edge_u = pr.edge_u;
                } else {
                    lo = mid;
                }
            }
            exact_layer_id = (best_hash & 0x00ffffffu) | 0x01000000u;
            exact_edge_sdf = best_edge_u * 2.0 * spec.params.grain_scale_m;
        } else {
            for (var j = 0u; j < 4u; j = j + 1u) {
                let mid = 0.5 * (lo + hi);
                let rp = cam_pos + rd * mid;
                let h = holo_sample_h0_bilinear(panel_i, rp.x, rp.y);
                if (rp.z <= h) {
                    hi = mid;
                    hi_h = h;
                } else {
                    lo = mid;
                }
            }
        }
        final_t = max(hi, 0.02);
        hz = hi_h;
    }

    let hx = cam_pos.x + rd.x * final_t;
    let hy = cam_pos.y + rd.y * final_t;
    let fp = clamp(final_t * pixel_angle, 0.00004, 0.010);

    // Depth-aware G-buffer lookup matched against exact analytical winning grain on cliffs!
    var s = holo_sample_gbuf(
        spec,
        panel_i,
        hx,
        hy,
        hz,
        m.is_cliff,
        exact_layer_id,
        exact_edge_sdf,
    );

    // Skip 3x3 B-spline wall slope completely when safely inside a crystal facet!
    let bevel_w_m = (0.045 + 0.14 * spec.params.wear) * 2.0 * spec.params.grain_scale_m;
    let bevel_gate = 1.0 - cry_ss(bevel_w_m * 0.70, bevel_w_m * 1.40, s.edge_sdf);
    var grad_dir = vec2f(0.0);
    var hit_slope = 0.0;
    var wb = 0.0;
    if (bevel_gate > 0.01) {
        let wall = holo_wall_slope(spec, panel_i, hx, hy, hz, fp, m.is_cliff);
        grad_dir = wall.xy;
        hit_slope = wall.z;
        wb = cry_ss(0.90, 2.70, hit_slope) * bevel_gate;
    }

    // Apply razor-sharp resolution-invariant per-pixel crazing cracks (skipped on steep bevel walls)
    // and analytical micro-sparks!
    var crack = 0.0;
    if (wb < 0.78) {
        crack = holo_eval_cracks_2d(
            hx,
            hy,
            hz,
            s.normal,
            s.layer_id,
            s.edge_sdf,
            spec.params.crack_density,
            spec.params.grain_scale_m,
            fp,
        ) * (1.0 - 0.85 * wb);
    }
    let spark = holo_micro_spark(hx, hy, hz, spec.params.grain_scale_m, spec.params.seed, fp);
    var glint_strength = 0.28;
    if (spec.kind == CRY_KIND_OBSIDIAN) {
        glint_strength = 0.96;
    } else if (spec.kind == CRY_KIND_TEAL_MINERAL) {
        glint_strength = 0.94;
    }
    s.albedo = s.albedo * (1.0 - 0.54 * crack);
    s.open = clamp(s.open * (1.0 - 0.58 * crack), 0.04, 1.0);
    s.rough = clamp(s.rough + crack * 0.28, 0.04, 0.98);
    s.glint = clamp(
        (s.glint + spark * 0.95 * glint_strength) * (1.0 - 0.55 * crack),
        0.0,
        1.0,
    );

    var n = s.normal;
    if (wb > 0.02) {
        let clamped_s = hit_slope / (1.0 + 0.35 * hit_slope);
        let wall_out = cry_norm3(vec3f(-grad_dir.x * clamped_s * 0.72, -grad_dir.y * clamped_s * 0.72, 1.0));
        s.glint = s.glint * (1.0 - 0.90 * wb);
        n = cry_norm3(mix(s.normal, wall_out, wb));
    }

    // Fast Hi-Z horizon self-shadow ray reusing the exact same max-height mip pyramid.
    let bias = 0.00095 * (relief_eff / 0.012) * (1.0 + 1.15 * wb);
    let shadow = holo_hiz_shadow(panel_i, vec3f(hx, hy, hz), sun_dir, z_max, bias, 0.068);

    let face_mask = 1.0 - cry_ss(1.0, 2.9, hit_slope) * bevel_gate;
    let ndl = max(dot(n, sun_dir), 0.0);
    let ndf = max(dot(n, fill_dir), 0.0);
    let ndv = clamp(dot(n, view_dir), 0.001, 1.0);
    let rough = s.rough;

    let h_norm = clamp((hz - z_min) / max(z_max - z_min, 1.0e-5), 0.0, 1.0);
    let depth_ao = (0.20 + 0.80 * cry_ss(0.04, 0.84, h_norm)) * s.open;

    // Shared `optics.wgsl` Fresnel & height-correlated GGX specular.
    let f0_rgb = vec3f(spec.f0_base);
    let fresnel = opt_fresnel_schlick(ndv, f0_rgb).x;
    let spec_sun = opt_ggx_specular(n, view_dir, sun_dir, rough, f0_rgb);
    let spec_fill = opt_ggx_specular(n, view_dir, fill_dir, min(rough + 0.10, 1.0), f0_rgb);
    let refl_dir = reflect(-view_dir, n);

    let sky_env = holo_sample_sky_dome(refl_dir, sun_dir, sun_col);
    let h_vec = cry_norm3(view_dir + sun_dir);
    let glint_lobe = holo_pow_pos(max(dot(n, h_vec), 0.0), 36.0);
    let glint_pow = s.glint * (0.14 + 4.8 * glint_lobe) * shadow * max(ndl, 0.10);

    let g_hash = cry_unit(s.layer_id * 0x9e3779b1u);
    let g_hash2 = cry_unit(s.layer_id * 0x27d4eb2du ^ 0x51a731d3u);
    var film_add = vec3f(0.0);
    var film_spec_tint = vec3f(1.0);
    var base_alb = s.albedo;

    if (spec.kind == CRY_KIND_OBSIDIAN) {
        base_alb = base_alb * 0.14;
        let wave = sin(hx * 58.0 + hy * 44.0 + g_hash * 6.28) * 0.5 + 0.5;
        let wave2 = sin(hx * 118.0 - hy * 86.0 + hz * 140.0 + g_hash2 * 6.28) * 0.5 + 0.5;
        let d_nm = 210.0 + 390.0 * (0.68 * wave + 0.32 * wave2);
        let iri = holo_film_sheen_rgb(ndv, d_nm, 1.48, 2.55);
        let oil_patch = cry_ss(0.32, 0.86, wave * 0.55 + g_hash * 0.45);
        let grazing = 0.28 + 0.72 * holo_pow_pos(1.0 - ndv, 1.85);
        let oil_mask = oil_patch
            * grazing
            * face_mask
            * (1.0 - rough * 0.65)
            * (0.22 + 0.78 * shadow)
            * (0.22 + 0.78 * depth_ao);
        let gain = 2.05 * oil_mask;
        film_add = iri * gain * (vec3f(0.34) + 0.66 * (sky_env + vec3f(0.25)));
        film_spec_tint = vec3f(0.62) + iri * (1.65 * oil_mask);
    } else if (spec.kind == CRY_KIND_TEAL_MINERAL) {
        base_alb = base_alb * vec3f(0.16, 0.40, 0.46);
        let d_nm = 230.0 + 190.0 * g_hash + 45.0 * (hz / max(relief_eff, 1.0e-4));
        let iri = holo_film_sheen_rgb(ndv, d_nm, 1.50, 2.25);
        let sheen = (0.24 + 0.76 * holo_pow_pos(1.0 - ndv, 1.6))
            * face_mask
            * (1.0 - rough * 0.55)
            * (0.25 + 0.75 * depth_ao);
        film_add = iri * sheen * (vec3f(0.30) + 0.70 * sky_env) * 0.36;
        film_spec_tint = vec3f(0.80) + 0.75 * iri;
    } else if (spec.kind == CRY_KIND_BASALT && spec.labradorite) {
        base_alb = base_alb * 0.42;
        let lam_phase = hx * 46.0 + hy * 34.0 + g_hash * 7.1;
        let lam_band = holo_pow_pos(sin(lam_phase) * 0.5 + 0.5, 0.95);
        let plane_angle = g_hash2 * HOLO_TAU;
        let schiller_axis = cry_norm3(vec3f(cos(plane_angle) * 0.54, sin(plane_angle) * 0.54, 0.84));
        let align = max(dot(n, schiller_axis), 0.0);
        let vh = max(dot(h_vec, schiller_axis), 0.0);
        let view_flash = vh * vh;
        let grain_on = cry_ss(0.32, 0.62, g_hash);

        let is_blue = g_hash2 > 0.28;
        let d_nm = select(
            518.0 + 68.0 * lam_band + 36.0 * ndv,
            310.0 + 98.0 * lam_band + 48.0 * ndv,
            is_blue,
        );
        let band_tint = select(vec3f(1.22, 0.92, 0.36), vec3f(0.42, 0.96, 1.25), is_blue);
        let iri = holo_film_sheen_rgb(ndv, d_nm, 1.56, 2.65);
        let flash = grain_on
            * face_mask
            * (0.30 + 0.70 * view_flash)
            * (0.42 + 0.58 * align)
            * (0.50 + 0.50 * lam_band)
            * (0.24 + 0.76 * shadow)
            * (0.24 + 0.76 * depth_ao);
        film_add = iri * band_tint * flash * (vec3f(2.85) + 1.15 * sky_env);
        film_spec_tint = vec3f(0.60) + iri * band_tint * (2.40 * flash);
    }

    // Shared `optics.wgsl` subsurface edge scatter for TealMineral.
    var sss = vec3f(0.0);
    if (spec.kind == CRY_KIND_TEAL_MINERAL) {
        let thin_edge = 1.0 - cry_ss(0.0003, 0.0058, s.edge_sdf);
        let crest_lift = cry_ss(0.32, 0.90, h_norm);
        let mask = (0.12 + 0.88 * thin_edge) * (0.18 + 0.82 * crest_lift) * (1.0 - 0.72 * wb);
        let thick = clamp(1.0 - mask, 0.0, 1.0);
        sss = opt_subsurface_wrap(
            n,
            view_dir,
            sun_dir,
            vec3f(0.05, 0.98, 0.86),
            thick,
            2.25 * (0.24 + 0.76 * shadow),
        );
    }

    let gloss = clamp(1.0 - rough, 0.0, 1.0);
    var env_k = 0.58;
    if (spec.kind == CRY_KIND_OBSIDIAN) {
        env_k = 0.82;
    } else if (spec.kind == CRY_KIND_TEAL_MINERAL) {
        env_k = 0.78;
    } else if (spec.kind == CRY_KIND_BASALT && spec.labradorite) {
        env_k = 0.76;
    }
    let env_weight = env_k * fresnel * (0.26 + 0.74 * gloss * gloss) * depth_ao;

    var glint_tint = vec3f(1.00, 0.98, 0.94);
    if (spec.kind == CRY_KIND_TEAL_MINERAL) {
        glint_tint = vec3f(0.55, 1.00, 0.96);
    } else if (spec.kind == CRY_KIND_OBSIDIAN) {
        glint_tint = vec3f(0.92, 0.95, 1.00);
    } else if (spec.kind == CRY_KIND_BASALT) {
        glint_tint = vec3f(0.76, 0.92, 1.00);
    }

    let diff_k = 1.0 - s.metal;
    let sun_d = base_alb * (diff_k * ndl * shadow) * sun_col;
    let sky_d = base_alb * sky_fill * ((0.16 + 0.48 * ndf) * depth_ao);
    let sp = (spec_sun * sun_col * (shadow * ndl * 1.25)
        + spec_fill * sky_fill * (0.45 * depth_ao))
        * film_spec_tint;
    let env_r = sky_env * env_weight;
    let gl = glint_tint * (glint_pow * 0.58);
    let lin = sun_d + sky_d + sp + env_r + film_add + sss + gl;

    let dist_t = clamp((final_t - 0.17) / 0.28, 0.0, 1.0);
    let haze = dist_t * dist_t * 0.14;
    let haze_col = vec3f(0.045, 0.062, 0.092);
    let mapped = vec3f(
        holo_aces((lin.x * (1.0 - haze) + haze_col.x * haze) * spec.exposure),
        holo_aces((lin.y * (1.0 - haze) + haze_col.y * haze) * spec.exposure),
        holo_aces((lin.z * (1.0 - haze) + haze_col.z * haze) * spec.exposure),
    );
    let srgb = holo_linear_to_srgb(mapped);
    textureStore(out_tex, vec2i(i32(gid.x), i32(gid.y)), vec4f(srgb, 1.0));
}
