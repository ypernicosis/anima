// SPDX-License-Identifier: MPL-2.0
// Resolution-invariant anisotropic wind-rippled matte sand, macro-fissured basalt,
// multi-generation cracked playa mud, and bimodal alluvial gravel with wet capillary rims.
// Self-contained WGSL exact twin of src/terrain_micro.rs (zero bindings, `tm_` prefix).

const TM_TAU: f32 = 6.28318531;
const TM_COORD_WRAP_LIM: f32 = 1.0e5;
const TM_COORD_HARD_LIM: f32 = 1.0e10;
const TM_COORD_WRAP_PERIOD: f32 = 4096.0;
const TM_COORD_WRAP_HALF: f32 = 2048.0;
const TM_ROT_C: f32 = 0.80;
const TM_ROT_S: f32 = 0.60;

struct TmHoloSample {
    albedo: vec3f,
    normal: vec3f,
    rough: f32,
    metal: f32,
    height: f32,
    edge_sdf: f32,
    open: f32,
    glint: f32,
    layer_id: u32,
};

struct TmParams {
    scale_m: f32,
    relief_m: f32,
    wind_angle_rad: f32,
    crack_density: f32,
    wet: f32,
    wear: f32,
    seed: u32,
};

struct TmVorHit {
    edge_dist: f32,
    edge_dist_soft: f32,
    cell_x: i32,
    cell_y: i32,
};

struct TmFieldEval {
    h: f32,
    edge_sdf: f32,
    open: f32,
    albedo: vec3f,
    rough: f32,
    glint: f32,
    layer_id: u32,
};

struct TmPebbleHit {
    h: f32,
    mask: f32,
    near_rim: f32,
    edge_sdf: f32,
    albedo: vec3f,
    rough: f32,
    glint: f32,
    id: u32,
};

fn tm_is_finite(v: f32) -> bool {
    return v == v && abs(v) <= 3.402823e38;
}

fn tm_clamp_finite(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if (!tm_is_finite(v)) {
        return fallback;
    }
    return clamp(v, lo, hi);
}

fn tm_wrap_angle(a: f32) -> f32 {
    if (!tm_is_finite(a) || abs(a) > TM_COORD_HARD_LIM) {
        return 0.0;
    }
    let r = a - floor(a / TM_TAU) * TM_TAU;
    return tm_clamp_finite(r, 0.0, TM_TAU, 0.0);
}

fn tm_wrap_coord(v: f32) -> f32 {
    if (abs(v) > TM_COORD_WRAP_LIM) {
        if (abs(v) > TM_COORD_HARD_LIM) {
            return 0.0;
        }
        let q = floor(v / TM_COORD_WRAP_PERIOD);
        let r = (v - q * TM_COORD_WRAP_PERIOD) - TM_COORD_WRAP_HALF;
        return tm_clamp_finite(r, -TM_COORD_WRAP_HALF, TM_COORD_WRAP_HALF, 0.0);
    }
    return v;
}

fn tm_smin(a: f32, b: f32, k: f32) -> f32 {
    if (k <= 0.0) {
        return min(a, b);
    }
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

fn tm_ss(a: f32, b: f32, x: f32) -> f32 {
    let denom = b - a;
    if (abs(denom) < 1e-12) {
        return select(0.0, 1.0, x >= b);
    }
    let t = clamp((x - a) / denom, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn tm_keep(w: f32, px: f32) -> f32 {
    return tm_ss(1.0, 3.0, w / max(px, 1e-7));
}

fn tm_lerp3(a: vec3f, b: vec3f, t: f32) -> vec3f {
    return a + (b - a) * t;
}

fn tm_norm3(v: vec3f) -> vec3f {
    let l = length(v);
    if (l < 1e-8) {
        return vec3f(0.0, 0.0, 1.0);
    }
    return v / l;
}

fn tm_hash3(x: i32, y: i32, z: i32) -> u32 {
    var h = u32(x) * 0x8da6b343u + u32(y) * 0xd8163841u + u32(z) * 0xcb1ab31fu;
    h ^= h >> 15u;
    h *= 0x2c1b3c6du;
    h ^= h >> 12u;
    h *= 0x297a2d39u;
    return h ^ (h >> 15u);
}

fn tm_unit(h: u32) -> f32 {
    return f32(h >> 8u) / 16777216.0;
}

fn tm_three(h: u32) -> vec3f {
    return vec3f(f32(h & 1023u), f32((h >> 10u) & 1023u), f32((h >> 20u) & 1023u)) / 1023.0;
}

fn tm_rot2(x: f32, y: f32, c: f32, s: f32) -> vec2f {
    return vec2f(c * x - s * y, s * x + c * y);
}

fn tm_vnoise2(x: f32, y: f32, salt: i32) -> f32 {
    let ix = floor(x);
    let iy = floor(y);
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let i0 = i32(ix);
    let j0 = i32(iy);
    let i1 = i0 + 1;
    let j1 = j0 + 1;
    let a = mix(tm_unit(tm_hash3(i0, j0, salt)), tm_unit(tm_hash3(i1, j0, salt)), ux);
    let b = mix(tm_unit(tm_hash3(i0, j1, salt)), tm_unit(tm_hash3(i1, j1, salt)), ux);
    return mix(a, b, uy);
}

fn tm_fbm2_2(x: f32, y: f32, salt: i32) -> f32 {
    let n0 = tm_vnoise2(x, y, salt);
    let n1 = tm_vnoise2(x * 2.07 + 7.1, y * 2.03 - 4.3, salt + 23);
    return 0.66 * n0 + 0.34 * n1;
}

fn tm_fbm2_3(x: f32, y: f32, salt: i32) -> f32 {
    let n0 = tm_vnoise2(x, y, salt);
    let n1 = tm_vnoise2(x * 2.03 + 11.3, y * 2.01 + 5.7, salt + 17);
    let n2 = tm_vnoise2(x * 4.11 - 3.9, y * 4.07 + 19.1, salt + 37);
    return 0.57 * n0 + 0.29 * n1 + 0.14 * n2;
}

fn tm_gdot(ci: i32, cj: i32, salt: i32, dx: f32, dy: f32) -> f32 {
    let ang = tm_unit(tm_hash3(ci, cj, salt)) * TM_TAU;
    return cos(ang) * dx + sin(ang) * dy;
}

fn tm_gnoise2(x: f32, y: f32, salt: i32) -> f32 {
    if (!tm_is_finite(x) || !tm_is_finite(y)) {
        return 0.5;
    }
    let ix = floor(x);
    let iy = floor(y);
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * fx * (fx * (fx * 6.0 - 15.0) + 10.0);
    let uy = fy * fy * fy * (fy * (fy * 6.0 - 15.0) + 10.0);
    let i0 = i32(ix);
    let j0 = i32(iy);
    let i1 = i0 + 1;
    let j1 = j0 + 1;
    let a = mix(tm_gdot(i0, j0, salt, fx, fy), tm_gdot(i1, j0, salt, fx - 1.0, fy), ux);
    let b = mix(tm_gdot(i0, j1, salt, fx, fy - 1.0), tm_gdot(i1, j1, salt, fx - 1.0, fy - 1.0), ux);
    return clamp(mix(a, b, uy) * 0.72 + 0.5, 0.0, 1.0);
}

fn tm_rfbm2_2(x: f32, y: f32, salt: i32) -> f32 {
    let n0 = tm_gnoise2(x, y, salt);
    let nx = (TM_ROT_C * x - TM_ROT_S * y) * 2.07 + 7.1;
    let ny = (TM_ROT_S * x + TM_ROT_C * y) * 2.07 - 4.3;
    let n1 = tm_gnoise2(nx, ny, salt + 23);
    return 0.66 * n0 + 0.34 * n1;
}

fn tm_rfbm2_3(x: f32, y: f32, salt: i32) -> f32 {
    let n0 = tm_gnoise2(x, y, salt);
    let x1 = (TM_ROT_C * x - TM_ROT_S * y) * 2.03 + 11.3;
    let y1 = (TM_ROT_S * x + TM_ROT_C * y) * 2.03 + 5.7;
    let n1 = tm_gnoise2(x1, y1, salt + 17);
    let x2 = (TM_ROT_C * x1 - TM_ROT_S * y1) * 2.07 - 3.9;
    let y2 = (TM_ROT_S * x1 + TM_ROT_C * y1) * 2.07 + 19.1;
    let n2 = tm_gnoise2(x2, y2, salt + 37);
    return 0.55 * n0 + 0.30 * n1 + 0.15 * n2;
}

fn tm_round_sparkle(x: f32, y: f32, cell_m: f32, density_thresh: f32, salt: i32) -> f32 {
    let gx = x / cell_m;
    let gy = y / cell_m;
    let ix = i32(floor(gx));
    let iy = i32(floor(gy));
    let fx = gx - floor(gx);
    let fy = gy - floor(gy);
    let prob = tm_unit(tm_hash3(ix, iy, salt));
    if (prob < density_thresh) {
        return 0.0;
    }
    let r3 = tm_three(tm_hash3(ix, iy, salt + 13));
    let ox = 0.25 + 0.50 * r3.x - fx;
    let oy = 0.25 + 0.50 * r3.y - fy;
    let d = sqrt(ox * ox + oy * oy);
    let rad = 0.10 + 0.12 * r3.z;
    let core = 1.0 - tm_ss(0.0, rad, d);
    return core * core * tm_ss(density_thresh, 1.0, prob);
}

fn tm_voronoi_edge(x: f32, y: f32, salt: i32, jitter: f32, smooth_k: f32, soft_k: f32) -> TmVorHit {
    let ix = floor(x);
    let iy = floor(y);
    let fx = x - ix;
    let fy = y - iy;
    let bx = i32(ix);
    let by = i32(iy);

    var mr = vec2f(0.0, 0.0);
    var mg = vec2i(0, 0);
    var md = 8.0;

    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let h = tm_hash3(bx + i, by + j, salt);
            let r3 = tm_three(h);
            let o = vec2f(0.5, 0.5) + (r3.xy - vec2f(0.5, 0.5)) * jitter;
            let r = vec2f(f32(i), f32(j)) + o - vec2f(fx, fy);
            let d2 = dot(r, r);
            if (d2 < md) {
                md = d2;
                mr = r;
                mg = vec2i(i, j);
            }
        }
    }

    var d1 = 8.0;
    var d2 = 8.0;
    var d3 = 8.0;
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            if (i == mg.x && j == mg.y) {
                continue;
            }
            let h = tm_hash3(bx + i, by + j, salt);
            let r3 = tm_three(h);
            let o = vec2f(0.5, 0.5) + (r3.xy - vec2f(0.5, 0.5)) * jitter;
            let r = vec2f(f32(i), f32(j)) + o - vec2f(fx, fy);
            let d = r - mr;
            let dl = length(d);
            if (dl > 1e-5) {
                let m = 0.5 * (mr + r);
                let proj = dot(m, d) / dl;
                if (proj < d1) {
                    d3 = d2;
                    d2 = d1;
                    d1 = proj;
                } else if (proj < d2) {
                    d3 = d2;
                    d2 = proj;
                } else if (proj < d3) {
                    d3 = proj;
                }
            }
        }
    }

    let edge_d = max(tm_smin(tm_smin(d1, d2, smooth_k), d3, smooth_k), 0.0);
    let edge_soft = max(tm_smin(tm_smin(d1, d2, soft_k), d3, soft_k), 0.0);
    return TmVorHit(edge_d, edge_soft, bx + mg.x, by + mg.y);
}

fn tm_aeolian_profile(phase: f32) -> f32 {
    let f = phase - floor(phase);
    let c = 0.72;
    var raw = 0.0;
    if (f < c) {
        let t = f / c;
        let convex = t * t * (2.2 - 1.2 * t);
        raw = 0.38 * t + 0.62 * convex;
    } else {
        let t = (f - c) / (1.0 - c);
        let smooth_v = 1.0 - t * t * (3.0 - 2.0 * t);
        raw = 0.58 * (1.0 - t) + 0.42 * smooth_v;
    }
    let dist_c = abs(f - c);
    let rnd = (1.0 - tm_ss(0.0, 0.045, dist_c)) * 0.06;
    return clamp(raw - rnd, 0.0, 1.0);
}

fn tm_eval_sand(
    x: f32,
    y: f32,
    pr: TmParams,
    k_ripple: f32,
    k_pebble: f32,
    k_grain: f32,
    with_look: bool,
) -> TmFieldEval {
    let s_l = pr.scale_m;
    let rel = pr.relief_m;
    let seed = i32(pr.seed & 0x7fffffffu);
    let uv = tm_rot2(x, y, cos(pr.wind_angle_rad), sin(pr.wind_angle_rad));
    let u = uv.x;
    let v = uv.y;

    let warp_low = (tm_fbm2_2(u * 0.45 / s_l, v * 0.20 / s_l, seed + 11) - 0.5) * 0.92;
    let bif_env = tm_ss(0.54, 0.84, tm_vnoise2(u * 0.21 / s_l, v * 0.13 / s_l, seed + 29));
    let phase_a = u / s_l + warp_low;
    let phase_b = phase_a + 0.50 * tm_ss(-0.32, 0.32, sin(v / (s_l * 3.4)));

    let ra = tm_aeolian_profile(phase_a);
    let rb = tm_aeolian_profile(phase_b);
    let ripple = ra + (rb - ra) * (bif_env * 0.45);
    let sub_rip = tm_aeolian_profile(phase_a * 2.04 + 0.19) - 0.5;
    var h = (ripple - 0.45) * rel * k_ripple + sub_rip * rel * 0.055 * k_pebble;

    let grain_s = max(s_l * 0.015, 0.0012);
    let grain_n = tm_fbm2_2(x / grain_s, y / grain_s, seed + 101);
    let fine_n = tm_vnoise2(x / (grain_s * 0.42), y / (grain_s * 0.42), seed + 131);
    h = h + ((grain_n - 0.5) * 0.00065 + (fine_n - 0.5) * 0.00032) * k_grain;

    let p_cell = s_l * 0.36;
    let px_c = x / p_cell;
    let py_c = y / p_cell;
    let ix = i32(floor(px_c));
    let iy = i32(floor(py_c));
    var peb_mask = 0.0;
    var peb_col = vec3f(0.46, 0.38, 0.28);
    var peb_r = 0.78;
    var peb_h = 0.0;
    var peb_ao = 0.0;
    var peb_sdf = p_cell;

    if (k_pebble > 0.02) {
        for (var j = -1; j <= 1; j = j + 1) {
            for (var i = -1; i <= 1; i = i + 1) {
                let cx = ix + i;
                let cy = iy + j;
                let occ = tm_unit(tm_hash3(cx, cy, seed + 211));
                if (occ > 0.18) {
                    continue;
                }
                let r3 = tm_three(tm_hash3(cx, cy, seed + 223));
                let ox = (f32(i) + 0.22 + 0.56 * r3.x - (px_c - floor(px_c))) * p_cell;
                let oy = (f32(j) + 0.22 + 0.56 * r3.y - (py_c - floor(py_c))) * p_cell;
                let pa = r3.z * TM_TAU;
                let lp = tm_rot2(ox, oy, cos(pa), sin(pa));
                let rad = p_cell * (0.085 + 0.090 * (occ / 0.18));
                let asp = 1.0 + 0.44 * tm_unit(tm_hash3(cx, cy, seed + 241));
                let d = sqrt((lp.x * lp.x) / (rad * rad * asp * asp) + (lp.y * lp.y) / (rad * rad));
                let sdf = (1.0 - d) * rad;
                if (sdf < peb_sdf) {
                    peb_sdf = sdf;
                }
                let ao_ring = (1.0 - tm_ss(0.95, 1.75, d)) * k_pebble;
                if (ao_ring > peb_ao) {
                    peb_ao = ao_ring;
                }
                if (d < 1.0) {
                    let dome = sqrt(max(1.0 - d * d, 0.0));
                    let sink = 0.55 + 0.45 * (1.0 - tm_ss(0.26, 0.78, ripple));
                    let ph = dome * rad * 0.48 * sink * k_pebble;
                    if (ph > peb_h) {
                        peb_h = ph;
                        peb_mask = tm_ss(0.0, 0.22, 1.0 - d) * k_pebble;
                        let sel = tm_unit(tm_hash3(cx, cy, seed + 257));
                        if (sel < 0.42) {
                            peb_col = vec3f(0.52, 0.44, 0.34);
                        } else if (sel < 0.76) {
                            peb_col = vec3f(0.34, 0.22, 0.14);
                        } else {
                            peb_col = vec3f(0.16, 0.14, 0.13);
                        }
                        peb_r = 0.74 + 0.18 * r3.z;
                    }
                }
            }
        }
    }
    h = h + peb_h;

    if (!with_look) {
        return TmFieldEval(h, peb_sdf, 1.0, vec3f(0.0), 0.95, 0.0, 0u);
    }

    let low_var = tm_fbm2_2(u * 0.38 / s_l + 3.1, v * 0.30 / s_l - 1.7, seed + 61);
    let c_trough = vec3f(0.24, 0.155, 0.088);
    let c_mid = vec3f(0.39, 0.265, 0.145);
    let c_crest = vec3f(0.51, 0.365, 0.215);
    var albedo = vec3f(0.0);
    if (ripple < 0.55) {
        albedo = tm_lerp3(c_trough, c_mid, ripple / 0.55);
    } else {
        albedo = tm_lerp3(c_mid, c_crest, (ripple - 0.55) / 0.45);
    }
    albedo = albedo * (0.88 + 0.24 * low_var);
    let speck = tm_ss(0.68, 0.90, grain_n) * 0.14 * k_grain;
    let dark_speck = tm_ss(0.78, 0.95, fine_n) * 0.18 * k_grain;
    albedo = tm_lerp3(albedo, vec3f(0.58, 0.47, 0.32), speck);
    albedo = tm_lerp3(albedo, vec3f(0.14, 0.10, 0.07), dark_speck);
    albedo = tm_lerp3(albedo, peb_col, peb_mask);

    let dry_r = clamp(0.92 + 0.068 * grain_n + 0.012 * (1.0 - ripple), 0.88, 0.99);
    var rough = dry_r + (peb_r - dry_r) * peb_mask;
    albedo = albedo * (1.0 - 0.54 * pr.wet);
    rough = clamp(rough + (0.48 - rough) * (pr.wet * 0.72), 0.28, 0.99);

    let sp0 = tm_round_sparkle(x, y, grain_s * 1.4, 0.90, seed + 313);
    let sp1 = tm_round_sparkle(x + 0.011, y - 0.007, grain_s * 0.9, 0.93, seed + 337);
    let glint = clamp((sp0 * 0.75 + sp1 * 0.55) * k_grain * (1.0 - 0.35 * pr.wet) + peb_mask * 0.08 * k_pebble, 0.0, 1.0);
    let open = clamp(0.72 + 0.28 * ripple - 0.18 * peb_ao * (1.0 - peb_mask), 0.16, 1.0);
    let edge_sdf = min(abs(ripple - 0.5) * s_l * 0.25, peb_sdf);
    let lid = select(0u, 1u, peb_mask > 0.5);
    return TmFieldEval(h, edge_sdf, open, albedo, rough, glint, lid);
}

fn tm_eval_basalt(
    x: f32,
    y: f32,
    pr: TmParams,
    k_macro: f32,
    k_sec: f32,
    k_fine: f32,
    k_micro: f32,
    with_look: bool,
) -> TmFieldEval {
    let s_l = pr.scale_m;
    let rel = pr.relief_m;
    let seed = i32(pr.seed & 0x7fffffffu);
    let rp = tm_rot2(x, y, cos(pr.wind_angle_rad), sin(pr.wind_angle_rad));
    let rx = rp.x;
    let ry = rp.y;

    let wx = (tm_rfbm2_3(rx * 1.45 / s_l, ry * 1.45 / s_l, seed + 13) - 0.5) * 0.34;
    let wy = (tm_rfbm2_3(rx * 1.45 / s_l + 4.3, ry * 1.45 / s_l - 2.1, seed + 29) - 0.5) * 0.34;
    let v1 = tm_voronoi_edge(rx / s_l + wx, (ry / s_l) * 0.78 + wy, seed + 47, 0.80, 0.012, 0.035);

    let qp = tm_rot2(rx, ry, 0.54, 0.84);
    let wx2 = (tm_rfbm2_2(qp.x * 2.2 / s_l, qp.y * 2.2 / s_l, seed + 67) - 0.5) * 0.24;
    let wy2 = (tm_rfbm2_2(qp.x * 2.2 / s_l + 7.9, qp.y * 2.2 / s_l + 1.3, seed + 83) - 0.5) * 0.24;
    let v2 = tm_voronoi_edge(qp.x / (s_l * 0.64) + wx2, qp.y / (s_l * 0.64) + wy2, seed + 97, 0.78, 0.010, 0.025);

    let lip_n = tm_rfbm2_2(rx * 5.2 / s_l, ry * 5.2 / s_l, seed + 113);
    let hw1 = (0.015 + 0.006 * pr.crack_density) * (0.72 + 0.56 * lip_n);
    let f1 = 1.0 - tm_ss(hw1 * 0.14, hw1, v1.edge_dist);
    let c1 = f1 * (0.55 + 0.45 * f1) * k_macro;

    let sec_field = tm_rfbm2_2(qp.x * 1.9 / s_l + 3.1, qp.y * 1.9 / s_l - 4.7, seed + 127);
    let sec_gate = tm_ss(0.46, 0.68, sec_field) * pr.crack_density * tm_ss(hw1 * 1.4, hw1 * 4.5, v1.edge_dist);
    let hw2 = 0.010 + 0.003 * lip_n;
    let f2 = 1.0 - tm_ss(hw2 * 0.16, hw2, v2.edge_dist);
    let c2 = f2 * f2 * 0.52 * sec_gate * k_sec;
    let crack = clamp(c1 + c2 - c1 * c2, 0.0, 1.0);

    let slab_step = (tm_unit(tm_hash3(v1.cell_x, v1.cell_y, seed + 149)) - 0.5) * 0.032 * rel * k_macro;
    let g1 = tm_rfbm2_3(x * 7.5 / s_l, y * 7.5 / s_l, seed + 173);
    let g2 = tm_rfbm2_3(x * 26.0 / s_l + 5.1, y * 26.0 / s_l - 3.7, seed + 181);
    let g3 = tm_rfbm2_3(x * 96.0 / s_l - 1.9, y * 96.0 / s_l + 4.3, seed + 189);
    let mp = tm_rot2(x, y, TM_ROT_C, TM_ROT_S);
    let g4 = tm_gnoise2(mp.x * 260.0 / s_l + 2.7, mp.y * 260.0 / s_l - 1.3, seed + 193);
    let micro_h = ((g1 - 0.5) * 0.0012 + (g2 - 0.5) * 0.00050) * k_fine
        + ((g3 - 0.5) * 0.00028 + (g4 - 0.5) * 0.00018) * k_micro;
    let h = slab_step - crack * rel + micro_h * rel * (1.0 - crack);
    let edge_sdf = (v1.edge_dist - hw1) * s_l;

    if (!with_look) {
        return TmFieldEval(h, edge_sdf, 1.0, vec3f(0.0), 0.72, 0.0, 0u);
    }

    let slab_tint = tm_unit(tm_hash3(v1.cell_x, v1.cell_y, seed + 191));
    var albedo = tm_lerp3(vec3f(0.030, 0.032, 0.036), vec3f(0.072, 0.070, 0.068), 0.20 + 0.65 * slab_tint);
    albedo = tm_lerp3(albedo, vec3f(0.105, 0.102, 0.098), tm_ss(0.46, 0.80, g1) * 0.42);
    albedo = tm_lerp3(albedo, vec3f(0.020, 0.022, 0.026), tm_ss(0.50, 0.84, g2) * 0.48 * k_fine);
    albedo = tm_lerp3(albedo, vec3f(0.112, 0.108, 0.104), tm_ss(0.50, 0.80, g3) * 0.44 * k_micro);
    albedo = tm_lerp3(albedo, vec3f(0.012, 0.013, 0.016), tm_ss(0.58, 0.86, g4) * 0.52 * k_micro);

    let rust = tm_ss(0.60, 0.86, tm_rfbm2_2(x * 3.8 / s_l - 2.3, y * 3.8 / s_l + 6.1, seed + 211));
    albedo = tm_lerp3(albedo, vec3f(0.14, 0.095, 0.062), rust * 0.35);

    let shoulder = (1.0 - tm_ss(hw1 * 0.6, hw1 * 3.4, v1.edge_dist)) * k_macro;
    let dust_m = shoulder * tm_ss(0.32, 0.78, tm_rfbm2_2(x * 11.0 / s_l, y * 11.0 / s_l, seed + 233));
    let lichen_m = shoulder * tm_ss(0.60, 0.84, tm_rfbm2_2(x * 7.5 / s_l, y * 7.5 / s_l, seed + 263));
    albedo = tm_lerp3(albedo, vec3f(0.15, 0.115, 0.078), dust_m * 0.55);
    albedo = tm_lerp3(albedo, vec3f(0.19, 0.21, 0.15), lichen_m * 0.52);
    albedo = tm_lerp3(albedo, vec3f(0.008, 0.008, 0.010), tm_ss(0.15, 0.80, crack));

    let dry_r = clamp(0.62 + 0.18 * g1 + 0.10 * g2 + 0.08 * (g3 - 0.5) * k_micro + 0.22 * crack + 0.12 * dust_m, 0.45, 0.98);
    albedo = albedo * (1.0 - 0.50 * pr.wet * (0.55 + 0.45 * crack));
    let rough = clamp(dry_r + (0.28 - dry_r) * (pr.wet * 0.65), 0.18, 0.99);

    let sp = tm_round_sparkle(x, y, 0.0022, 0.90, seed + 281);
    let rim_lip = (1.0 - tm_ss(hw1 * 0.7, hw1 * 1.6, v1.edge_dist)) * (1.0 - crack) * k_macro;
    let glint = clamp(rim_lip * 0.08 + sp * 0.38 * k_micro * (1.0 - crack), 0.0, 1.0);
    let open = clamp(1.0 - 0.94 * crack - 0.14 * dust_m, 0.04, 1.0);
    let lid = select(select(0u, 2u, lichen_m > 0.35), 1u, crack > 0.35);
    return TmFieldEval(h, edge_sdf, open, albedo, rough, glint, lid);
}

fn tm_eval_playa(
    x: f32,
    y: f32,
    pr: TmParams,
    k_macro: f32,
    k_sec: f32,
    k_fine: f32,
    with_look: bool,
) -> TmFieldEval {
    let s_l = pr.scale_m;
    let rel = pr.relief_m;
    let seed = i32(pr.seed & 0x7fffffffu);

    let wx = (tm_rfbm2_3(x * 1.65 / s_l, y * 1.65 / s_l, seed + 19) - 0.5) * 0.34;
    let wy = (tm_rfbm2_3(x * 1.65 / s_l - 3.7, y * 1.65 / s_l + 6.1, seed + 37) - 0.5) * 0.34;
    let v1 = tm_voronoi_edge(x / s_l + wx, y / s_l + wy, seed + 53, 0.80, 0.045, 0.22);
    let v2 = tm_voronoi_edge(x / (s_l * 0.44) + wx * 1.25, y / (s_l * 0.44) + wy * 1.25, seed + 79, 0.78, 0.038, 0.14);

    let chip_n = tm_rfbm2_2(x * 9.0 / s_l, y * 9.0 / s_l, seed + 103);
    let hw1 = max(0.042 + 0.020 * chip_n, 0.036);
    let c1_raw = 1.0 - tm_ss(hw1 * 0.24, hw1, v1.edge_dist);
    let c1 = c1_raw * (0.48 + 0.52 * c1_raw) * k_macro;

    let sec_field = tm_rfbm2_2(x * 2.2 / s_l + 4.3, y * 2.2 / s_l - 2.7, seed + 137);
    let sec_on = tm_ss(0.72 - pr.crack_density * 0.46, 0.90 - pr.crack_density * 0.38, sec_field)
        * tm_ss(hw1 * 1.25, hw1 * 3.1, v1.edge_dist);
    let hw2 = max(0.016 + 0.008 * chip_n, 0.014);
    let c2_raw = 1.0 - tm_ss(hw2 * 0.25, hw2, v2.edge_dist);
    let c2 = c2_raw * c2_raw * 0.32 * sec_on * k_sec;
    let crack = clamp(c1 + c2 - c1 * c2, 0.0, 1.0);

    let edge_u = 1.0 - clamp(v1.edge_dist_soft / 0.32, 0.0, 1.0);
    let curl = edge_u * edge_u * edge_u * 0.19 * rel * (1.0 - pr.wear * 0.40) * k_macro;
    let plate_tilt = (tm_unit(tm_hash3(v1.cell_x, v1.cell_y, seed + 163)) - 0.5) * 0.06 * rel * k_macro;
    let chip = tm_ss(hw1 * 0.80, hw1 * 1.65, v1.edge_dist);
    let grain = tm_rfbm2_3(x * 16.0 / s_l, y * 16.0 / s_l, seed + 197);
    let micro_clay = tm_rfbm2_2(x * 48.0 / s_l + 3.2, y * 48.0 / s_l - 1.9, seed + 209);
    let h = (curl + plate_tilt) * chip - crack * rel + ((grain - 0.5) * 0.065 + (micro_clay - 0.5) * 0.032) * rel * k_fine;
    let edge_sdf = (v1.edge_dist - hw1) * s_l;

    if (!with_look) {
        return TmFieldEval(h, edge_sdf, 1.0, vec3f(0.0), 0.94, 0.0, 0u);
    }

    let plate_var = tm_unit(tm_hash3(v1.cell_x, v1.cell_y, seed + 227));
    var albedo = tm_lerp3(vec3f(0.28, 0.205, 0.140), vec3f(0.43, 0.335, 0.235), edge_u * edge_u * 0.88);
    albedo = albedo * (0.86 + 0.28 * plate_var);
    albedo = tm_lerp3(albedo, vec3f(0.36, 0.28, 0.195), tm_ss(0.48, 0.86, grain) * 0.32 * k_fine);
    albedo = tm_lerp3(albedo, vec3f(0.19, 0.14, 0.095), tm_ss(0.56, 0.88, micro_clay) * 0.26 * k_fine);
    albedo = tm_lerp3(albedo, vec3f(0.13, 0.092, 0.060), tm_ss(0.025, 0.22, c2));
    albedo = tm_lerp3(albedo, vec3f(0.052, 0.035, 0.022), tm_ss(0.08, 0.80, c1));

    let dry_r = clamp(0.91 + 0.075 * grain - 0.02 * edge_u, 0.84, 0.99);
    let wet_pool = clamp(pr.wet * (0.28 + 0.72 * tm_ss(0.06, 0.68, c1)), 0.0, 1.0);
    albedo = albedo * (1.0 - 0.56 * wet_pool);
    let rough = clamp(dry_r + (0.34 - dry_r) * (wet_pool * 0.72), 0.28, 0.99);
    let sp = tm_round_sparkle(x, y, 0.008, 0.94, seed + 241);
    let glint = clamp(sp * 0.20 * k_fine * (1.0 - c1) + wet_pool * 0.08, 0.0, 1.0);
    let open = clamp(1.0 - 0.92 * c1 - 0.62 * tm_ss(0.025, 0.28, c2) - 0.06 * (1.0 - edge_u), 0.05, 1.0);
    let lid = select(select(0u, 2u, c2 > 0.2), 1u, c1 > 0.35);
    return TmFieldEval(h, edge_sdf, open, albedo, rough, glint, lid);
}

fn tm_pebble_layer(
    x: f32,
    y: f32,
    cell_m: f32,
    rel_m: f32,
    occ_thresh: f32,
    rad_min: f32,
    rad_max: f32,
    salt: i32,
    fade: f32,
    wear: f32,
) -> TmPebbleHit {
    var best = TmPebbleHit(0.0, 0.0, 0.0, cell_m, vec3f(0.0), 0.85, 0.0, 0u);
    if (fade <= 0.01) {
        return best;
    }
    let gx = x / cell_m;
    let gy = y / cell_m;
    let ix = i32(floor(gx));
    let iy = i32(floor(gy));
    let fx = gx - floor(gx);
    let fy = gy - floor(gy);

    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let cx = ix + i;
            let cy = iy + j;
            let occ = tm_unit(tm_hash3(cx, cy, salt));
            if (occ > occ_thresh) {
                continue;
            }
            let r3 = tm_three(tm_hash3(cx, cy, salt + 17));
            let ox = (f32(i) + 0.16 + 0.68 * r3.x - fx) * cell_m;
            let oy = (f32(j) + 0.16 + 0.68 * r3.y - fy) * cell_m;
            let ang = r3.z * TM_TAU;
            let lp = tm_rot2(ox, oy, cos(ang), sin(ang));

            let sz = tm_unit(tm_hash3(cx, cy, salt + 31));
            let rad = cell_m * (rad_min + (rad_max - rad_min) * sz);
            let asp = 1.0 + 0.50 * tm_unit(tm_hash3(cx, cy, salt + 47));
            let qx = lp.x / (rad * asp);
            let qy = lp.y / rad;
            let d = sqrt(qx * qx + qy * qy);
            let sdf = (1.0 - d) * rad;
            if (sdf < best.edge_sdf) {
                best.edge_sdf = sdf;
            }
            let rim = (1.0 - tm_ss(0.96, 1.44, d)) * fade;
            if (rim > best.near_rim) {
                best.near_rim = rim;
            }
            if (d < 1.0) {
                let dome = sqrt(max(1.0 - d * d, 0.0));
                let micro_bump = (tm_fbm2_2(lp.x / (rad * 0.45), lp.y / (rad * 0.45), salt + 89) - 0.5) * 0.05;
                let exp_h = max((dome * (0.76 + 0.24 * sz) + micro_bump * dome) * rel_m * (1.0 - 0.18 * wear) * fade, 0.0);
                if (exp_h > best.h) {
                    best.h = exp_h;
                    best.mask = tm_ss(0.0, 0.09, 1.0 - d) * fade;
                    let pal = tm_unit(tm_hash3(cx, cy, salt + 67));
                    var base = vec3f(0.20, 0.18, 0.13);
                    if (pal < 0.18) {
                        base = vec3f(0.26, 0.19, 0.15);
                    } else if (pal < 0.36) {
                        base = vec3f(0.10, 0.12, 0.145);
                    } else if (pal < 0.54) {
                        base = vec3f(0.34, 0.28, 0.21);
                    } else if (pal < 0.70) {
                        base = vec3f(0.23, 0.13, 0.08);
                    } else if (pal < 0.85) {
                        base = vec3f(0.058, 0.060, 0.066);
                    }
                    let band = 0.82 + 0.36 * tm_fbm2_2(lp.x / (rad * 0.42), lp.y / (rad * 0.85), salt + 97);
                    let speck = tm_vnoise2(lp.x / (rad * 0.14), lp.y / (rad * 0.14), salt + 113);
                    let c = tm_lerp3(base * band, base * vec3f(1.45, 1.42, 1.38), tm_ss(0.72, 0.94, speck) * 0.38);
                    best.albedo = clamp(c, vec3f(0.0), vec3f(1.0));
                    best.rough = clamp(0.40 + 0.32 * r3.z + 0.12 * wear, 0.26, 0.88);
                    best.glint = select(0.06 * fade, 0.22 * fade, pal >= 0.36 && pal < 0.54);
                    best.id = (tm_hash3(cx, cy, salt + 107) & 255u) + 1u;
                }
            }
        }
    }
    return best;
}

fn tm_eval_gravel(
    x: f32,
    y: f32,
    pr: TmParams,
    k_macro: f32,
    k_sec: f32,
    k_fine: f32,
    with_look: bool,
) -> TmFieldEval {
    let s_l = pr.scale_m;
    let rel = pr.relief_m;
    let seed = i32(pr.seed & 0x7fffffffu);

    let big = tm_pebble_layer(x, y, s_l, rel, 0.68, 0.24, 0.41, seed + 17, k_macro, pr.wear);
    let mid_raw = tm_pebble_layer(x, y, s_l * 0.41, rel * 0.44, 0.64, 0.22, 0.38, seed + 149, k_sec, pr.wear);
    let gap_ok = 1.0 - tm_ss(0.02, 0.35, big.mask);
    let mid_h = mid_raw.h * gap_ok;
    let mid_mask = mid_raw.mask * gap_ok;

    let sand_n = tm_fbm2_3(x * 16.0 / s_l, y * 16.0 / s_l, seed + 271);
    let peb_h = max(big.h, mid_h);
    let h = (sand_n - 0.5) * 0.075 * rel * k_fine + peb_h;

    if (!with_look) {
        return TmFieldEval(h, min(big.edge_sdf, mid_raw.edge_sdf), 1.0, vec3f(0.0), 0.78, 0.0, 0u);
    }

    let use_big = big.mask >= 0.02 && big.h >= mid_h;
    let peb_mask = select(mid_mask, big.mask, use_big);
    let peb_col = select(mid_raw.albedo, big.albedo, use_big);
    let peb_r = select(mid_raw.rough, big.rough, use_big);
    let peb_g = select(mid_raw.glint, big.glint, use_big);
    let peb_id = select(mid_raw.id, big.id, use_big);

    let rim_contact = max(big.near_rim, mid_raw.near_rim * 0.80);
    let cap_wet = clamp(pr.wet * (0.42 + 0.58 * rim_contact), 0.0, 1.0);
    let sand_col = vec3f(0.30, 0.23, 0.155) * (0.82 + 0.36 * sand_n) * (1.0 - 0.78 * cap_wet);
    let sand_r = clamp(0.93 + (0.20 - 0.93) * (cap_wet * 0.88), 0.16, 0.99);

    let damp_collar = (1.0 - tm_ss(0.0, rel * 0.50, peb_h)) * pr.wet;
    let peb_col_w = peb_col * (1.0 - 0.58 * damp_collar);
    let peb_r_w = clamp(peb_r + (0.14 - peb_r) * (damp_collar * 0.82), 0.12, 0.95);

    let albedo = tm_lerp3(sand_col, peb_col_w, peb_mask);
    let rough = clamp(sand_r + (peb_r_w - sand_r) * peb_mask, 0.12, 0.99);
    let sand_sp = tm_round_sparkle(x, y, s_l * 0.032, 0.90, seed + 311);
    let glint = clamp(sand_sp * 0.35 * k_fine * (1.0 - peb_mask) + peb_g * peb_mask + cap_wet * 0.18 * rim_contact * (1.0 - peb_mask), 0.0, 1.0);
    let open = clamp(1.0 - 0.48 * rim_contact * (1.0 - peb_mask) - 0.22 * (1.0 - tm_ss(0.0, rel * 0.26, peb_h)) * peb_mask, 0.18, 1.0);
    let lid = select(0u, peb_id, peb_mask > 0.5);
    return TmFieldEval(h, min(big.edge_sdf, mid_raw.edge_sdf), open, albedo, rough, glint, lid);
}

fn tm_eval_kind(
    kind: u32,
    x: f32,
    y: f32,
    pr: TmParams,
    k0: f32,
    k1: f32,
    k2: f32,
    k3: f32,
    with_look: bool,
) -> TmFieldEval {
    if (kind == 0u) {
        return tm_eval_sand(x, y, pr, k0, k1, k2, with_look);
    } else if (kind == 1u) {
        return tm_eval_basalt(x, y, pr, k0, k1, k2, k3, with_look);
    } else if (kind == 2u) {
        return tm_eval_playa(x, y, pr, k0, k1, k2, with_look);
    }
    return tm_eval_gravel(x, y, pr, k0, k1, k2, with_look);
}

fn terrain_micro_look(kind: u32, p: vec2f, px: f32, params: TmParams) -> TmHoloSample {
    let pr = TmParams(
        tm_clamp_finite(params.scale_m, 0.005, 50.0, 0.16),
        tm_clamp_finite(params.relief_m, 0.0005, 5.0, 0.02),
        tm_wrap_angle(params.wind_angle_rad),
        tm_clamp_finite(params.crack_density, 0.0, 1.0, 0.0),
        tm_clamp_finite(params.wet, 0.0, 1.0, 0.0),
        tm_clamp_finite(params.wear, 0.0, 1.0, 0.0),
        params.seed,
    );
    if (!tm_is_finite(p.x) || !tm_is_finite(p.y)) {
        return TmHoloSample(vec3f(0.28, 0.22, 0.16), vec3f(0.0, 0.0, 1.0), 0.92, 0.0, 0.0, 0.0, 0.9, 0.0, 0u);
    }
    let px_safe = tm_clamp_finite(px, 1.0e-7, 1.0e3, 1.0e-3);
    let k0 = tm_keep(pr.scale_m * 0.22, px_safe);
    let k1 = tm_keep(pr.scale_m * 0.065, px_safe);
    let k2 = tm_keep(pr.scale_m * 0.018, px_safe);
    let k3 = tm_keep(pr.scale_m * 0.005, px_safe);

    var far_col = vec3f(0.24, 0.19, 0.14) * (1.0 - 0.56 * pr.wet);
    var far_r = clamp(0.78 + (0.24 - 0.78) * (pr.wet * 0.78), 0.18, 0.99);
    if (kind == 0u) {
        far_col = vec3f(0.39, 0.27, 0.15) * (1.0 - 0.54 * pr.wet);
        far_r = clamp(0.95 + (0.50 - 0.95) * (pr.wet * 0.72), 0.30, 0.99);
    } else if (kind == 1u) {
        far_col = vec3f(0.055, 0.054, 0.056) * (1.0 - 0.48 * pr.wet);
        far_r = clamp(0.76 + (0.34 - 0.76) * (pr.wet * 0.65), 0.24, 0.99);
    } else if (kind == 2u) {
        far_col = vec3f(0.31, 0.23, 0.16) * (1.0 - 0.50 * pr.wet);
        far_r = clamp(0.92 + (0.38 - 0.92) * (pr.wet * 0.70), 0.28, 0.99);
    }

    if (k0 < 0.005) {
        return TmHoloSample(clamp(far_col, vec3f(0.0), vec3f(1.0)), vec3f(0.0, 0.0, 1.0), far_r, 0.0, 0.0, 0.0, 0.88, 0.0, 0u);
    }

    let x = tm_wrap_coord(p.x);
    let y = tm_wrap_coord(p.y);
    let c = tm_eval_kind(kind, x, y, pr, k0, k1, k2, k3, true);
    let eps = clamp(px_safe * 0.35, pr.scale_m * 0.0012, pr.scale_m * 0.025);
    let hx0 = tm_eval_kind(kind, x - eps, y, pr, k0, k1, k2, k3, false).h;
    let hx1 = tm_eval_kind(kind, x + eps, y, pr, k0, k1, k2, k3, false).h;
    let hy0 = tm_eval_kind(kind, x, y - eps, pr, k0, k1, k2, k3, false).h;
    let hy1 = tm_eval_kind(kind, x, y + eps, pr, k0, k1, k2, k3, false).h;
    let dx = (hx1 - hx0) / (2.0 * eps);
    let dy = (hy1 - hy0) / (2.0 * eps);
    let normal = tm_norm3(tm_lerp3(vec3f(0.0, 0.0, 1.0), tm_norm3(vec3f(-dx, -dy, 1.0)), k0));

    let lost_var = (1.0 - k2) * 0.018 + (1.0 - k1) * 0.032 + (1.0 - k0) * 0.045;
    let eff_rough = clamp(sqrt(clamp(c.rough * c.rough + lost_var, 0.04, 0.99 * 0.99)), 0.12, 0.99);
    let albedo = clamp(tm_lerp3(far_col, c.albedo, k0), vec3f(0.0), vec3f(1.0));
    let open = clamp(0.88 + (c.open - 0.88) * k0, 0.0, 1.0);
    let out_h = select(0.0, c.h, tm_is_finite(c.h));
    let out_sdf = select(0.0, c.edge_sdf, tm_is_finite(c.edge_sdf));
    let out_glint = select(0.0, clamp(c.glint, 0.0, 1.0), tm_is_finite(c.glint));
    return TmHoloSample(albedo, normal, eff_rough, 0.0, out_h, out_sdf, open, out_glint, c.layer_id);
}
