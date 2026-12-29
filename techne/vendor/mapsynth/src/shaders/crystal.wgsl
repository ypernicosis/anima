// SPDX-License-Identifier: MPL-2.0
// Standalone WGSL twin of src/crystal.rs — resolution-invariant 3D cleavage
// crystal and angular gravel holographic engine. Zero bindings; all helpers
// use the `cry_` prefix so this file compiles cleanly standalone or composed.

const CRY_KIND_OBSIDIAN: u32 = 0u;
const CRY_KIND_BASALT: u32 = 1u;
const CRY_KIND_TEAL_MINERAL: u32 = 2u;
const CRY_KIND_QUARTZ: u32 = 3u;

struct CrystalParams {
    grain_scale_m: f32,
    relief_m: f32,
    crack_density: f32,
    wet: f32,
    wear: f32,
    seed: u32,
};

struct CrystalSample {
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

struct CryBasis {
    u: vec3f,
    v: vec3f,
    w: vec3f,
};

struct CryVoronoi {
    edge: f32,
    local_r: vec3f,
    hash: u32,
};

struct CryCleavage {
    best_d: f32,
    ridge: f32,
    normal_l: vec3f,
    stepped: f32,
    facet_id: u32,
};

struct CryCrack {
    depth: f32,
    grad_l: vec3f,
};

struct CryPlaneState {
    best_d: f32,
    second_d: f32,
    best_n: vec3f,
    second_n: vec3f,
};

struct CryClastBase {
    h_frac: f32,
    edge_m: f32,
    ridge: f32,
    normal_w: vec3f,
    basis: CryBasis,
    v_local: vec3f,
    rand3: vec3f,
    h_grain: u32,
    facet_id: u32,
    tone: f32,
};

struct CryClastDetail {
    ripple: f32,
    ripple_n: vec3f,
    crack: f32,
    crack_n: vec3f,
};

fn cry_ss(a: f32, b: f32, x: f32) -> f32 {
    let denom = b - a;
    if (abs(denom) < 1e-12) {
        return select(0.0, 1.0, x >= b);
    }
    let t = clamp((x - a) / denom, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn cry_keep(w: f32, px: f32) -> f32 {
    return cry_ss(1.0, 3.0, w / max(px, 1e-7));
}

fn cry_clamp01_finite(x: f32) -> f32 {
    if (x >= 0.0 && x <= 1.0) {
        return x;
    }
    return select(0.0, 1.0, x > 1.0 && x < 1e30);
}

fn cry_safe_coord(x: f32) -> f32 {
    if (x >= -1e15 && x <= 1e15) {
        return x;
    }
    return select(0.0, select(-1e15, 1e15, x > 0.0), x < 1e30 && x > -1e30);
}

fn cry_safe_cell(ix: f32) -> i32 {
    return i32(clamp(cry_safe_coord(ix), -2e9, 2e9));
}

fn cry_norm3(v: vec3f) -> vec3f {
    let m = max(max(abs(v.x), abs(v.y)), abs(v.z));
    if (!(m >= 1e-8 && m < 1e30)) {
        return vec3f(0.0, 0.0, 1.0);
    }
    let s = v / m;
    let l = sqrt(dot(s, s));
    if (!(l >= 1e-8)) {
        return vec3f(0.0, 0.0, 1.0);
    }
    return s / l;
}

fn cry_hash_mix(h_in: u32) -> u32 {
    var h = h_in;
    h ^= h >> 15u;
    h *= 0x2c1b3c6du;
    h ^= h >> 12u;
    h *= 0x297a2d39u;
    return h ^ (h >> 15u);
}

fn cry_hash3(x: i32, y: i32, z: i32) -> u32 {
    return cry_hash_mix(u32(x) * 0x8da6b343u + u32(y) * 0xd8163841u + u32(z) * 0xcb1ab31fu);
}

fn cry_unit(h: u32) -> f32 {
    return f32(h >> 8u) / 16777216.0;
}

fn cry_fast_norm3(v: vec3f) -> vec3f {
    let d = dot(v, v);
    if (d < 1e-12) {
        return vec3f(0.0, 0.0, 1.0);
    }
    return v * inverseSqrt(d);
}

fn cry_three(h: u32) -> vec3f {
    return vec3f(
        f32(h & 1023u),
        f32((h >> 10u) & 1023u),
        f32((h >> 20u) & 1023u)
    ) * (1.0 / 1023.0);
}

fn cry_basis_from_hash(h: u32) -> CryBasis {
    let r0 = cry_three(h);
    let r1 = cry_three(h * 0x9e3779b1u ^ (h >> 11u));
    var a = r0 * 2.0 - vec3f(1.0);
    if (dot(a, a) < 1e-4) {
        a = vec3f(1.0, 0.0, 0.0);
    }
    let u = cry_fast_norm3(a);
    var rv = r1 * 2.0 - vec3f(1.0);
    let cr = cross(u, rv);
    if (dot(cr, cr) < 1e-4) {
        rv = select(vec3f(0.0, 1.0, 0.0), vec3f(0.0, 0.0, 1.0), abs(u.z) < 0.8);
    }
    let w = cry_fast_norm3(cross(u, rv));
    let v = cross(w, u);
    return CryBasis(u, v, w);
}

fn cry_to_local(b: CryBasis, v: vec3f) -> vec3f {
    return vec3f(dot(b.u, v), dot(b.v, v), dot(b.w, v));
}

fn cry_to_world(b: CryBasis, v: vec3f) -> vec3f {
    return b.u * v.x + b.v * v.y + b.w * v.z;
}

fn cry_corner_h(h: u32, fx: f32, fy: f32, fz: f32) -> f32 {
    return 2.6 * dot(cry_three(cry_hash_mix(h)) - vec3f(0.5), vec3f(fx, fy, fz));
}

fn cry_noise3(p_in: vec3f) -> f32 {
    let p = vec3f(cry_safe_coord(p_in.x), cry_safe_coord(p_in.y), cry_safe_coord(p_in.z));
    let i = floor(p);
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let c = vec3i(cry_safe_cell(i.x), cry_safe_cell(i.y), cry_safe_cell(i.z));
    let hx0 = u32(c.x) * 0x8da6b343u;
    let hx1 = hx0 + 0x8da6b343u;
    let hy0 = u32(c.y) * 0xd8163841u;
    let hy1 = hy0 + 0xd8163841u;
    let hz0 = u32(c.z) * 0xcb1ab31fu;
    let hz1 = hz0 + 0xcb1ab31fu;
    let f1 = f - vec3f(1.0);
    let a = mix(
        mix(cry_corner_h(hx0 + hy0 + hz0, f.x, f.y, f.z), cry_corner_h(hx1 + hy0 + hz0, f1.x, f.y, f.z), u.x),
        mix(cry_corner_h(hx0 + hy1 + hz0, f.x, f1.y, f.z), cry_corner_h(hx1 + hy1 + hz0, f1.x, f1.y, f.z), u.x),
        u.y
    );
    let b = mix(
        mix(cry_corner_h(hx0 + hy0 + hz1, f.x, f.y, f1.z), cry_corner_h(hx1 + hy0 + hz1, f1.x, f.y, f1.z), u.x),
        mix(cry_corner_h(hx0 + hy1 + hz1, f.x, f1.y, f1.z), cry_corner_h(hx1 + hy1 + hz1, f1.x, f1.y, f1.z), u.x),
        u.y
    );
    return mix(a, b, u.z);
}

fn cry_fbm3(p: vec3f) -> f32 {
    return cry_noise3(p)
        + 0.5 * cry_noise3(p * 2.03 + vec3f(17.3, 5.1, 9.7))
        + 0.25 * cry_noise3(p * 4.11 + vec3f(3.7, 41.3, 23.9));
}

struct CryHeightProbe {
    h: f32,
    edge_u: f32,
    hash: u32,
};

fn cry_axis_min_d(o: f32, f: f32, j_lo: f32, j_hi: f32) -> f32 {
    let lo = o + j_lo - f;
    let hi = o + j_hi - f;
    return max(max(lo, -hi), 0.0);
}

// Register-free exact 3D Voronoi (zero private/stack arrays, zero sqrt in loops).
// Pre-folds linear integer hash strides outside the loop and uses hierarchical
// per-axis AABB slab pruning (no double-pass octant/outer-shell warp divergence).
fn cry_voronoi3(q_in: vec3f, seed: i32, jitter: f32) -> CryVoronoi {
    let q = vec3f(cry_safe_coord(q_in.x), cry_safe_coord(q_in.y), cry_safe_coord(q_in.z));
    let i = floor(q);
    let f = q - i;
    let c = vec3i(cry_safe_cell(i.x), cry_safe_cell(i.y), cry_safe_cell(i.z));
    let j_lo = 0.5 * (1.0 - jitter);
    let j_hi = 0.5 * (1.0 + jitter);
    let f_j = f - vec3f(j_lo);
    let hx0 = u32(c.x) * 0x8da6b343u;
    let hy0 = u32(c.y) * 0xd8163841u;
    let hz0 = u32(c.z + seed) * 0xcb1ab31fu;

    // Seed directly with the center cell (0, 0, 0) for tight immediate pruning.
    let h_c = cry_hash_mix(hx0 + hy0 + hz0);
    var r0 = cry_three(h_c) * jitter - f_j;
    var d0 = dot(r0, r0);
    var h0 = h_c;
    var o0 = vec3i(0, 0, 0);
    var r1 = vec3f(0.0);
    var d1 = 9.0;

    for (var oz = -1; oz <= 1; oz = oz + 1) {
        let oz_f = f32(oz);
        let dz = cry_axis_min_d(oz_f, f.z, j_lo, j_hi);
        let dz2 = dz * dz;
        if (dz2 > d1 + 1e-5) { continue; }
        let hz = hz0 + u32(oz) * 0xcb1ab31fu;
        let rz_b = oz_f - f_j.z;
        for (var oy = -1; oy <= 1; oy = oy + 1) {
            let oy_f = f32(oy);
            let dy = cry_axis_min_d(oy_f, f.y, j_lo, j_hi);
            let dzy2 = dz2 + dy * dy;
            if (dzy2 > d1 + 1e-5) { continue; }
            let hzy = hz + hy0 + u32(oy) * 0xd8163841u;
            let ry_b = oy_f - f_j.y;
            for (var ox = -1; ox <= 1; ox = ox + 1) {
                if (ox == 0 && oy == 0 && oz == 0) { continue; }
                let ox_f = f32(ox);
                let dx = cry_axis_min_d(ox_f, f.x, j_lo, j_hi);
                if (dzy2 + dx * dx > d1 + 1e-5) { continue; }
                let h = cry_hash_mix(hzy + hx0 + u32(ox) * 0x8da6b343u);
                let r = vec3f(ox_f - f_j.x, ry_b, rz_b) + cry_three(h) * jitter;
                let d2 = dot(r, r);
                if (d2 < d0) {
                    d1 = d0;
                    r1 = r0;
                    d0 = d2;
                    r0 = r;
                    h0 = h;
                    o0 = vec3i(ox, oy, oz);
                } else if (d2 < d1) {
                    d1 = d2;
                    r1 = r;
                }
            }
        }
    }

    var edge_sq = 81.0;
    if (d1 < 8.9) {
        let diff1 = r1 - r0;
        let dl2_1 = dot(diff1, diff1);
        if (dl2_1 > 1e-6) {
            let num1 = 0.5 * max(d1 - d0, 0.0);
            edge_sq = (num1 * num1) / dl2_1;
        }
    }
    let sqrt_d0 = sqrt(max(d0, 0.0));
    var max_r = sqrt_d0 + 2.0 * sqrt(max(edge_sq, 0.0)) + 1e-4;
    var max_d2 = max_r * max_r;

    for (var oz = -1; oz <= 1; oz = oz + 1) {
        let oz_f = f32(oz);
        let dz = cry_axis_min_d(oz_f, f.z, j_lo, j_hi);
        let dz2 = dz * dz;
        if (dz2 > max_d2) { continue; }
        let hz = hz0 + u32(oz) * 0xcb1ab31fu;
        let rz_b = oz_f - f_j.z;
        for (var oy = -1; oy <= 1; oy = oy + 1) {
            let oy_f = f32(oy);
            let dy = cry_axis_min_d(oy_f, f.y, j_lo, j_hi);
            let dzy2 = dz2 + dy * dy;
            if (dzy2 > max_d2) { continue; }
            let hzy = hz + hy0 + u32(oy) * 0xd8163841u;
            let ry_b = oy_f - f_j.y;
            for (var ox = -1; ox <= 1; ox = ox + 1) {
                if (ox == o0.x && oy == o0.y && oz == o0.z) { continue; }
                let ox_f = f32(ox);
                let dx = cry_axis_min_d(ox_f, f.x, j_lo, j_hi);
                if (dzy2 + dx * dx > max_d2) { continue; }
                let h = cry_hash_mix(hzy + hx0 + u32(ox) * 0x8da6b343u);
                let r = vec3f(ox_f - f_j.x, ry_b, rz_b) + cry_three(h) * jitter;
                let d2 = dot(r, r);
                if (d2 >= max_d2) { continue; }
                let diff = r - r0;
                let dl2 = dot(diff, diff);
                if (dl2 > 1e-6) {
                    let num = 0.5 * max(d2 - d0, 0.0);
                    let num2 = num * num;
                    if (num2 < edge_sq * dl2) {
                        edge_sq = num2 / dl2;
                        max_r = sqrt_d0 + 2.0 * sqrt(max(edge_sq, 0.0)) + 1e-4;
                        max_d2 = max_r * max_r;
                    }
                }
            }
        }
    }
    return CryVoronoi(min(sqrt(max(edge_sq, 0.0)), 9.0), -r0, h0);
}

fn cry_voronoi3_fast_j(q_in: vec3f, seed: i32, jitter: f32) -> CryVoronoi {
    let q = vec3f(cry_safe_coord(q_in.x), cry_safe_coord(q_in.y), cry_safe_coord(q_in.z));
    let i = floor(q);
    let f = q - i;
    let c = vec3i(cry_safe_cell(i.x), cry_safe_cell(i.y), cry_safe_cell(i.z));
    let j_lo = 0.5 * (1.0 - jitter);
    let j_hi = 0.5 * (1.0 + jitter);
    let f_j = f - vec3f(j_lo);
    let hx0 = u32(c.x) * 0x8da6b343u;
    let hy0 = u32(c.y) * 0xd8163841u;
    let hz0 = u32(c.z + seed) * 0xcb1ab31fu;

    let h_c = cry_hash_mix(hx0 + hy0 + hz0);
    var r0 = cry_three(h_c) * jitter - f_j;
    var d0 = dot(r0, r0);
    var d1 = 9.0;
    var h0 = h_c;

    for (var oz = -1; oz <= 1; oz = oz + 1) {
        let oz_f = f32(oz);
        let dz = cry_axis_min_d(oz_f, f.z, j_lo, j_hi);
        let dz2 = dz * dz;
        if (dz2 > d1 + 1e-5) { continue; }
        let hz = hz0 + u32(oz) * 0xcb1ab31fu;
        let rz_b = oz_f - f_j.z;
        for (var oy = -1; oy <= 1; oy = oy + 1) {
            let oy_f = f32(oy);
            let dy = cry_axis_min_d(oy_f, f.y, j_lo, j_hi);
            let dzy2 = dz2 + dy * dy;
            if (dzy2 > d1 + 1e-5) { continue; }
            let hzy = hz + hy0 + u32(oy) * 0xd8163841u;
            let ry_b = oy_f - f_j.y;
            for (var ox = -1; ox <= 1; ox = ox + 1) {
                if (ox == 0 && oy == 0 && oz == 0) { continue; }
                let ox_f = f32(ox);
                let dx = cry_axis_min_d(ox_f, f.x, j_lo, j_hi);
                if (dzy2 + dx * dx > d1 + 1e-5) { continue; }
                let h = cry_hash_mix(hzy + hx0 + u32(ox) * 0x8da6b343u);
                let r = vec3f(ox_f - f_j.x, ry_b, rz_b) + cry_three(h) * jitter;
                let d2 = dot(r, r);
                if (d2 < d0) {
                    d1 = d0;
                    d0 = d2;
                    r0 = r;
                    h0 = h;
                } else if (d2 < d1) {
                    d1 = d2;
                }
            }
        }
    }
    return CryVoronoi(max(sqrt(d1) - sqrt(d0), 0.0), -r0, h0);
}

fn cry_voronoi3_fast(q_in: vec3f, seed: i32) -> CryVoronoi {
    return cry_voronoi3_fast_j(q_in, seed, 1.0);
}

fn cry_update_plane(st_in: CryPlaneState, n: vec3f, p: vec3f, offset: f32) -> CryPlaneState {
    var st = st_in;
    let d = dot(p, n) - offset;
    if (d > st.best_d) {
        st.second_d = st.best_d;
        st.second_n = st.best_n;
        st.best_d = d;
        st.best_n = n;
    } else if (d > st.second_d) {
        st.second_d = d;
        st.second_n = n;
    }
    return st;
}

fn cry_jitter_for_kind(kind: u32) -> f32 {
    if (kind == CRY_KIND_TEAL_MINERAL) {
        return 0.72;
    } else if (kind == CRY_KIND_QUARTZ) {
        return 0.78;
    }
    return 0.88;
}

fn cry_cleavage_sdf(kind: u32, v: vec3f, h_grain: u32, wear: f32) -> CryCleavage {
    let r = cry_three(h_grain * 0x85ebca6bu ^ (h_grain >> 13u));
    var st = CryPlaneState(-9.0, -9.0, vec3f(0.0, 0.0, 1.0), vec3f(0.0, 0.0, 1.0));

    if (kind == CRY_KIND_TEAL_MINERAL) {
        let sx = 0.24 + 0.09 * r.x;
        let sy = 0.24 + 0.09 * r.y;
        let sz = 0.22 + 0.08 * r.z;
        let s111 = 0.34 + 0.07 * r.z;
        let s3 = 0.57735026;
        st = cry_update_plane(st, vec3f(1.0, 0.0, 0.0), v, sx);
        st = cry_update_plane(st, vec3f(-1.0, 0.0, 0.0), v, sx);
        st = cry_update_plane(st, vec3f(0.0, 1.0, 0.0), v, sy);
        st = cry_update_plane(st, vec3f(0.0, -1.0, 0.0), v, sy);
        st = cry_update_plane(st, vec3f(0.0, 0.0, 1.0), v, sz);
        st = cry_update_plane(st, vec3f(0.0, 0.0, -1.0), v, sz);
        st = cry_update_plane(st, vec3f(s3, s3, s3), v, s111);
        st = cry_update_plane(st, vec3f(-s3, s3, s3), v, s111);
        st = cry_update_plane(st, vec3f(s3, -s3, s3), v, s111);
        st = cry_update_plane(st, vec3f(-s3, -s3, s3), v, s111);
    } else if (kind == CRY_KIND_QUARTZ) {
        let pr = 0.21 + 0.07 * r.x;
        let cap = 0.28 + 0.08 * r.y;
        let cr = 0.625;
        let sr = 0.7806247;
        st = cry_update_plane(st, vec3f(1.0, 0.0, 0.0), v, pr);
        st = cry_update_plane(st, vec3f(-1.0, 0.0, 0.0), v, pr);
        st = cry_update_plane(st, vec3f(0.5, 0.8660254, 0.0), v, pr);
        st = cry_update_plane(st, vec3f(-0.5, 0.8660254, 0.0), v, pr);
        st = cry_update_plane(st, vec3f(0.5, -0.8660254, 0.0), v, pr);
        st = cry_update_plane(st, vec3f(-0.5, -0.8660254, 0.0), v, pr);
        st = cry_update_plane(st, vec3f(sr, 0.0, cr), v, cap);
        st = cry_update_plane(st, vec3f(-sr * 0.5, sr * 0.8660254, cr), v, cap);
        st = cry_update_plane(st, vec3f(-sr * 0.5, -sr * 0.8660254, cr), v, cap);
        st = cry_update_plane(st, vec3f(0.0, 0.0, -1.0), v, 0.30);
    } else if (kind == CRY_KIND_OBSIDIAN) {
        st = cry_update_plane(st, cry_fast_norm3(vec3f(0.12 + 0.25 * (r.x - 0.5), 0.10 + 0.25 * (r.y - 0.5), 0.94)), v, 0.22 + 0.06 * r.x);
        st = cry_update_plane(st, cry_fast_norm3(vec3f(0.82, 0.36 * (r.y - 0.5), 0.48 + 0.20 * r.z)), v, 0.20 + 0.07 * r.y);
        st = cry_update_plane(st, vec3f(-0.74387828, 0.48251564, 0.46241082), v, 0.21 + 0.06 * r.z);
        st = cry_update_plane(st, vec3f(-0.23960498, -0.83861742, 0.48919350), v, 0.20 + 0.05 * r.x);
        st = cry_update_plane(st, vec3f(0.51916999, -0.67891460, 0.51916999), v, 0.22 + 0.05 * r.y);
    } else {
        st = cry_update_plane(st, cry_fast_norm3(vec3f(0.08 * (r.x - 0.5), 0.08 * (r.y - 0.5), 0.99)), v, 0.24 + 0.06 * r.z);
        st = cry_update_plane(st, vec3f(0.62324937, 0.24125782, 0.74387828), v, 0.23 + 0.06 * r.x);
        st = cry_update_plane(st, vec3f(-0.58023214, 0.38015209, 0.72028817), v, 0.23 + 0.06 * r.y);
        st = cry_update_plane(st, vec3f(-0.20028059, -0.64089789, 0.74103818), v, 0.24 + 0.05 * r.z);
        st = cry_update_plane(st, vec3f(0.42118096, -0.52146214, 0.74208074), v, 0.24 + 0.05 * r.x);
    }

    let best_d = st.best_d;
    let best_n = st.best_n;
    let ridge = max(best_d - st.second_d, 0.0);
    var fid = 0u;
    if (best_n.x > 0.25) { fid = fid | 1u; } else if (best_n.x < -0.25) { fid = fid | 2u; }
    if (best_n.y > 0.25) { fid = fid | 4u; } else if (best_n.y < -0.25) { fid = fid | 8u; }
    if (best_n.z > 0.25) { fid = fid | 16u; } else if (best_n.z < -0.25) { fid = fid | 32u; }

    var chamfer_w = 0.032 + 0.055 * wear;
    if (kind == CRY_KIND_OBSIDIAN) {
        chamfer_w = 0.010 + 0.025 * wear;
    } else if (kind == CRY_KIND_QUARTZ) {
        chamfer_w = 0.012 + 0.024 * wear;
    } else if (kind == CRY_KIND_TEAL_MINERAL) {
        chamfer_w = 0.008 + 0.020 * wear;
    }
    let ridge_mix = 0.5 * cry_ss(0.0, chamfer_w, ridge) + 0.5;
    let out_n = cry_norm3(mix(st.second_n, best_n, ridge_mix));

    var stepped = best_d;
    if (kind == CRY_KIND_TEAL_MINERAL) {
        let phase = (best_d + 0.4) * 14.0;
        let base = floor(phase);
        let frac = clamp(phase - base, 0.0, 1.0);
        let f2 = frac * frac;
        stepped = (base + f2 * f2) * (1.0 / 14.0);
    } else if (kind == CRY_KIND_OBSIDIAN) {
        let cup = 0.22 * max(dot(v, v) - best_d * best_d, 0.0);
        stepped = best_d - cup;
    }
    return CryCleavage(best_d, ridge, out_n, stepped, fid);
}

// Height-only cleavage half-space SDF (exact algebraic folds for TealMineral/Quartz,
// unrolled max for Obsidian/Basalt; zero arrays, skips normals/ridges/chamfers).
fn cry_cleavage_sdf_height(kind: u32, v: vec3f, h_grain: u32) -> vec2f {
    let r = cry_three(h_grain * 0x85ebca6bu ^ (h_grain >> 13u));
    var best_d = -9.0;

    if (kind == CRY_KIND_TEAL_MINERAL) {
        let sx = 0.24 + 0.09 * r.x;
        let sy = 0.24 + 0.09 * r.y;
        let sz = 0.22 + 0.08 * r.z;
        let ax = abs(v.x);
        let ay = abs(v.y);
        let d_cube = max(max(ax - sx, ay - sy), abs(v.z) - sz);
        let s111 = 0.34 + 0.07 * r.z;
        let d_oct = (ax + ay + v.z) * 0.57735026 - s111;
        best_d = max(d_cube, d_oct);
    } else if (kind == CRY_KIND_QUARTZ) {
        let pr = 0.21 + 0.07 * r.x;
        let ax = abs(v.x);
        let ay = abs(v.y);
        let d_hex = max(ax, ax * 0.5 + ay * 0.8660254) - pr;
        best_d = max(d_hex, -v.z - 0.30);
        let cap = 0.28 + 0.08 * r.y;
        let cr = 0.625;
        let sr = 0.7806247;
        let cz = v.z * cr - cap;
        let d_cap = max(
            max(v.x * sr + cz, (-0.5 * v.x + 0.8660254 * v.y) * sr + cz),
            (-0.5 * v.x - 0.8660254 * v.y) * sr + cz
        );
        best_d = max(best_d, d_cap);
    } else if (kind == CRY_KIND_OBSIDIAN) {
        best_d = max(best_d, dot(v, cry_fast_norm3(vec3f(0.12 + 0.25 * (r.x - 0.5), 0.10 + 0.25 * (r.y - 0.5), 0.94))) - (0.22 + 0.06 * r.x));
        best_d = max(best_d, dot(v, cry_fast_norm3(vec3f(0.82, 0.36 * (r.y - 0.5), 0.48 + 0.20 * r.z))) - (0.20 + 0.07 * r.y));
        best_d = max(best_d, dot(v, vec3f(-0.74387828, 0.48251564, 0.46241082)) - (0.21 + 0.06 * r.z));
        best_d = max(best_d, dot(v, vec3f(-0.23960498, -0.83861742, 0.48919350)) - (0.20 + 0.05 * r.x));
        best_d = max(best_d, dot(v, vec3f(0.51916999, -0.67891460, 0.51916999)) - (0.22 + 0.05 * r.y));
    } else {
        best_d = max(best_d, dot(v, cry_fast_norm3(vec3f(0.08 * (r.x - 0.5), 0.08 * (r.y - 0.5), 0.99))) - (0.24 + 0.06 * r.z));
        best_d = max(best_d, dot(v, vec3f(0.62324937, 0.24125782, 0.74387828)) - (0.23 + 0.06 * r.x));
        best_d = max(best_d, dot(v, vec3f(-0.58023214, 0.38015209, 0.72028817)) - (0.23 + 0.06 * r.y));
        best_d = max(best_d, dot(v, vec3f(-0.20028059, -0.64089789, 0.74103818)) - (0.24 + 0.05 * r.z));
        best_d = max(best_d, dot(v, vec3f(0.42118096, -0.52146214, 0.74208074)) - (0.24 + 0.05 * r.x));
    }

    var stepped = best_d;
    if (kind == CRY_KIND_TEAL_MINERAL) {
        let phase = (best_d + 0.4) * 14.0;
        let base = floor(phase);
        let frac = clamp(phase - base, 0.0, 1.0);
        let f2 = frac * frac;
        stepped = (base + f2 * f2) * (1.0 / 14.0);
    } else if (kind == CRY_KIND_OBSIDIAN) {
        let cup = 0.22 * max(dot(v, v) - best_d * best_d, 0.0);
        stepped = best_d - cup;
    }
    return vec2f(best_d, stepped);
}

fn cry_clast_h_frac(
    kind: u32,
    best_d: f32,
    stepped: f32,
    edge_u: f32,
    local_r: vec3f,
    rand3_x: f32,
    wear: f32
) -> vec2f {
    let crown_var = 0.72 + 0.34 * rand3_x;
    let bevel_w = 0.045 + 0.14 * wear;
    let wall_mask = cry_ss(0.0, bevel_w, edge_u);
    let dome = max(1.0 - min(dot(local_r, local_r) * 1.45, 1.0), 0.0);
    var facet_lift = 0.54 - best_d * 0.72 + 0.16 * dome;
    if (kind == CRY_KIND_TEAL_MINERAL) {
        facet_lift = 0.56 - stepped * 0.85;
    } else if (kind == CRY_KIND_QUARTZ) {
        facet_lift = 0.52 - best_d * 0.90 + 0.12 * dome;
    } else if (kind == CRY_KIND_OBSIDIAN) {
        facet_lift = 0.50 - stepped * 1.05 + 0.14 * dome;
    }
    return vec2f(clamp(clamp(facet_lift, 0.08, 1.05) * wall_mask * crown_var, 0.0, 1.05), wall_mask);
}

fn cry_craze_cracks(v_local: vec3f, grain_seed: i32, density: f32, scale_m: f32, px: f32) -> CryCrack {
    if (density <= 0.01) {
        return CryCrack(0.0, vec3f(0.0));
    }
    let k1 = cry_keep(scale_m * 0.09, px);
    if (k1 <= 0.0) {
        return CryCrack(0.0, vec3f(0.0));
    }
    let freq = 2.4 + 2.2 * density;
    let warp_p = v_local * 5.8;
    let warp = vec3f(
        cry_noise3(warp_p + vec3f(1.7, 9.2, 3.1)),
        cry_noise3(warp_p + vec3f(8.3, 2.8, 5.7)),
        cry_noise3(warp_p + vec3f(4.1, 6.4, 1.9))
    );
    let warped = v_local + warp * 0.11;
    let v1 = cry_voronoi3_fast(warped * freq, grain_seed + 991);
    let w1 = 0.020 + 0.020 * density;
    let crack_gate = cry_ss(0.32, 0.68, cry_unit(v1.hash * 0x27d4eb2du) + density * 0.42);
    let c1 = (1.0 - cry_ss(0.0, w1, v1.edge)) * crack_gate * k1;

    let k2 = cry_keep(scale_m * 0.028, px);
    var c2 = 0.0;
    if (k2 > 0.0) {
        let p2 = (warped + vec3f(3.1, -1.7, 0.9)) * (freq * 2.25);
        let v2 = cry_voronoi3_fast(p2, grain_seed + 2311);
        let active2 = cry_ss(0.45, 0.80, cry_unit(v2.hash * 0x165667b1u) + density * 0.35);
        c2 = (1.0 - cry_ss(0.0, w1 * 0.78, v2.edge)) * active2 * k2 * 0.50;
    }

    let depth = clamp(c1 + c2 * (1.0 - 0.5 * c1), 0.0, 1.0);
    let grad = cry_norm3(v1.local_r) * (c1 * 0.38 + c2 * 0.18);
    return CryCrack(depth, grad);
}

fn cry_eval_clast_height(kind: u32, p: vec3f, scale_m: f32, seed_off: i32, wear: f32) -> f32 {
    let inv_s = 1.0 / max(scale_m, 1e-5);
    let jitter = cry_jitter_for_kind(kind);
    let vor = cry_voronoi3_fast_j(p * inv_s, seed_off, jitter);
    let edge_u = vor.edge * 0.5;
    let rand3_x = f32((vor.hash * 0x9e3779b1u ^ (vor.hash >> 17u)) & 1023u) / 1023.0;
    let basis = cry_basis_from_hash(vor.hash);
    let v_local = cry_to_local(basis, vor.local_r);
    let ds = cry_cleavage_sdf_height(kind, v_local, vor.hash);
    return cry_clast_h_frac(kind, ds.x, ds.y, edge_u, vor.local_r, rand3_x, wear).x;
}

fn cry_eval_clast_base(
    kind: u32,
    p: vec3f,
    scale_m: f32,
    seed_off: i32,
    wear: f32
) -> CryClastBase {
    let inv_s = 1.0 / max(scale_m, 1e-5);
    let q = p * inv_s;
    let jitter = cry_jitter_for_kind(kind);
    let vor = cry_voronoi3(q, seed_off, jitter);
    let edge_m = vor.edge * scale_m;
    let rand3 = cry_three(vor.hash * 0x9e3779b1u ^ (vor.hash >> 17u));
    let basis = cry_basis_from_hash(vor.hash);
    let v_local = cry_to_local(basis, vor.local_r);

    let cl = cry_cleavage_sdf(kind, v_local, vor.hash, wear);
    let facet_n_w = cry_norm3(cry_to_world(basis, cl.normal_l));
    let hw = cry_clast_h_frac(kind, cl.best_d, cl.stepped, vor.edge, vor.local_r, rand3.x, wear);
    let h_frac = hw.x;
    let wall_mask = hw.y;

    let wall_dir_w = cry_norm3(vor.local_r);
    let wall_tilt = (1.0 - wall_mask) * (0.52 + 0.22 * (1.0 - wear));
    let base_n = cry_norm3(facet_n_w * (1.0 - wall_tilt * 0.45) + wall_dir_w * (wall_tilt * 0.72));

    return CryClastBase(
        h_frac,
        edge_m,
        cl.ridge,
        base_n,
        basis,
        v_local,
        rand3,
        vor.hash,
        cl.facet_id,
        rand3.z
    );
}

// Evaluate ripple bands and grain-local crazing micro-cracks ONLY for the winning clast.
fn cry_eval_clast_detail(
    kind: u32,
    base: CryClastBase,
    scale_m: f32,
    crack_density: f32,
    px: f32
) -> CryClastDetail {
    var ripple_amp = 0.10;
    var r_freq = 22.0;
    if (kind == CRY_KIND_OBSIDIAN) {
        ripple_amp = 0.34;
        r_freq = 34.0;
    } else if (kind == CRY_KIND_QUARTZ) {
        ripple_amp = 0.22;
        r_freq = 48.0;
    } else if (kind == CRY_KIND_TEAL_MINERAL) {
        ripple_amp = 0.22;
        r_freq = 28.0;
    }
    let k_rip = cry_keep(scale_m * 0.075, px);
    var ripple = 0.0;
    var ripple_n = vec3f(0.0);
    if (k_rip > 0.0) {
        let origin = (base.rand3 - vec3f(0.5)) * 0.9;
        let dv = base.v_local - origin;
        let dist = max(sqrt(dot(dv, dv)), 1e-4);
        var coord = dist * r_freq + 0.9 * cry_noise3(base.v_local * 7.0);
        var dir_l = dv / dist;
        if (kind == CRY_KIND_QUARTZ) {
            coord = base.v_local.z * r_freq + base.rand3.x * 6.2831853;
            dir_l = vec3f(0.0, 0.0, 1.0);
        }
        var rip_n_gain = 0.20;
        if (kind == CRY_KIND_OBSIDIAN) {
            rip_n_gain = 0.22;
        }
        ripple = sin(coord) * ripple_amp * k_rip;
        ripple_n = cry_to_world(base.basis, dir_l) * (-cos(coord) * ripple_amp * k_rip * rip_n_gain);
    }

    let cr = cry_craze_cracks(base.v_local, i32(base.h_grain & 0x7fffffffu), crack_density, scale_m, px);
    let crack_n = cry_to_world(base.basis, cr.grad_l);
    return CryClastDetail(ripple, ripple_n, cr.depth, crack_n);
}

// Primary-clast macro height probe with exact upper-bound early-out against `ray_z_m`.
// Skips basis rotation + cleavage SDF whenever the ray is guaranteed above this cell.
fn cry_height_macro_probe_z(kind: u32, p: vec3f, params: CrystalParams, ray_z_m: f32) -> CryHeightProbe {
    let scale0 = select(0.025, clamp(params.grain_scale_m, 1e-4, 1e3), params.grain_scale_m > 0.0 && params.grain_scale_m < 1e30);
    let relief = select(0.012, clamp(params.relief_m, 1e-5, 1e2), params.relief_m > 0.0 && params.relief_m < 1e30);
    let wear = cry_clamp01_finite(params.wear);
    let inv_s = 1.0 / max(scale0, 1e-5);
    let jitter = cry_jitter_for_kind(kind);
    let vor = cry_voronoi3_fast_j(p * inv_s, i32(params.seed), jitter);
    let edge_u = vor.edge * 0.5;
    let rand3_x = f32((vor.hash * 0x9e3779b1u ^ (vor.hash >> 17u)) & 1023u) / 1023.0;
    let crown_var = 0.72 + 0.34 * rand3_x;
    let bevel_w = 0.045 + 0.14 * wear;
    let wall_mask = cry_ss(0.0, bevel_w, edge_u);
    let h_ub = (1.05 * wall_mask * crown_var) * relief - 0.35 * relief;
    if (h_ub < ray_z_m) {
        return CryHeightProbe(h_ub, edge_u, vor.hash);
    }
    let basis = cry_basis_from_hash(vor.hash);
    let v_local = cry_to_local(basis, vor.local_r);
    let ds = cry_cleavage_sdf_height(kind, v_local, vor.hash);
    let h_frac = cry_clast_h_frac(kind, ds.x, ds.y, edge_u, vor.local_r, rand3_x, wear).x;
    return CryHeightProbe(h_frac * relief - 0.35 * relief, edge_u, vor.hash);
}

fn cry_height_macro_probe(kind: u32, p: vec3f, params: CrystalParams) -> CryHeightProbe {
    return cry_height_macro_probe_z(kind, p, params, -1e9);
}

// Fast register-free height-only evaluation shared by ray-marchers (`crystal_holo3d.wgsl`).
// Uses exact per-kind jitter, algebraic cleavage folds, and skips cracks/ripples/normals.
fn cry_height_only(kind: u32, p: vec3f, px_in: f32, params: CrystalParams) -> f32 {
    let p_ok = (p.x >= -1e30 && p.x <= 1e30)
        && (p.y >= -1e30 && p.y <= 1e30)
        && (p.z >= -1e30 && p.z <= 1e30);
    if (!p_ok) {
        return 0.0;
    }
    let px = select(1e-3, clamp(px_in, 1e-7, 1e3), px_in > 0.0 && px_in < 1e30);
    let scale0 = select(0.025, clamp(params.grain_scale_m, 1e-4, 1e3), params.grain_scale_m > 0.0 && params.grain_scale_m < 1e30);
    let scale1 = scale0 * 0.27;
    let relief = select(0.012, clamp(params.relief_m, 1e-5, 1e2), params.relief_m > 0.0 && params.relief_m < 1e30);
    let wear = cry_clamp01_finite(params.wear);
    let seed_i = i32(params.seed);

    let h0_frac = cry_eval_clast_height(kind, p, scale0, seed_i, wear);
    let h0_m = h0_frac * relief;
    let k_s1 = cry_keep(scale1 * 0.65, px);
    var macro_h = h0_m;
    if (k_s1 > 1e-4 && h0_frac < 0.50 * k_s1) {
        let h1_frac = cry_eval_clast_height(
            kind,
            p + vec3f(scale0 * 0.37, scale0 * 0.61, scale0 * 0.19),
            scale1,
            seed_i + 7919,
            wear * 0.8
        );
        macro_h = max(h0_m, h1_frac * relief * 0.56 * 0.85 * k_s1);
    }
    return macro_h - 0.35 * relief;
}

fn crystal_look(kind: u32, p: vec3f, n: vec3f, px_in: f32, params: CrystalParams) -> CrystalSample {
    let nn = cry_norm3(n);
    let p_ok = (p.x >= -1e30 && p.x <= 1e30)
        && (p.y >= -1e30 && p.y <= 1e30)
        && (p.z >= -1e30 && p.z <= 1e30);
    if (!p_ok) {
        return CrystalSample(vec3f(0.5), nn, 0.5, 0.0, 0.0, 0.0, 1.0, 0.0, 0u);
    }
    let px = select(1e-3, clamp(px_in, 1e-7, 1e3), px_in > 0.0 && px_in < 1e30);
    let scale0 = select(0.025, clamp(params.grain_scale_m, 1e-4, 1e3), params.grain_scale_m > 0.0 && params.grain_scale_m < 1e30);
    let scale1 = scale0 * 0.27;
    let relief = select(0.012, clamp(params.relief_m, 1e-5, 1e2), params.relief_m > 0.0 && params.relief_m < 1e30);
    let wear = cry_clamp01_finite(params.wear);
    let wet = cry_clamp01_finite(params.wet);
    let crack_d = cry_clamp01_finite(params.crack_density);
    let seed_i = i32(params.seed);

    let up_ref = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), abs(nn.z) < 0.9);
    let t_vec = cry_norm3(cross(up_ref, nn));
    let b_vec = cross(nn, t_vec);

    let c0 = cry_eval_clast_base(kind, p, scale0, seed_i, wear);

    let k_s0 = cry_keep(scale0 * 0.72, px);
    let k_s1 = cry_keep(scale1 * 0.65, px);
    let k_micro = cry_keep(scale0 * 0.06, px);

    let h0_m = c0.h_frac * relief;
    let use_chip = cry_ss(0.0022 * (scale0 / 0.025), 0.0005 * (scale0 / 0.025), c0.edge_m)
        * (1.0 - cry_ss(0.55, 0.85, c0.h_frac))
        * k_s1;
    let c1_pos = p + vec3f(scale0 * 0.37, scale0 * 0.61, scale0 * 0.19);
    let c1_seed = seed_i + 7919;

    // Gate secondary c1 strictly so we never run Voronoi, cleavage, cracks, or ripples
    // on discarded interstitial fine chips (mirrors src/crystal.rs Gold-2 Kintsugi fix).
    var h1_m = 0.0;
    var is_chip = false;
    var c1 = c0;
    if (k_s1 > 1e-4 && use_chip > 0.18) {
        c1 = cry_eval_clast_base(kind, c1_pos, scale1, c1_seed, wear * 0.8);
        h1_m = c1.h_frac * relief * 0.56;
        is_chip = h1_m > h0_m * 0.78 && use_chip > 0.45;
    } else if (k_s1 > 1e-4 && c0.h_frac < 0.50 * k_s1) {
        h1_m = cry_eval_clast_height(kind, c1_pos, scale1, c1_seed, wear * 0.8) * relief * 0.56;
    }

    var win_base = c0;
    var win_scale = scale0;
    var win_crack_d = crack_d;
    if (is_chip) {
        win_base = c1;
        win_scale = scale1;
        win_crack_d = crack_d * 0.7;
    }
    let det = cry_eval_clast_detail(kind, win_base, win_scale, win_crack_d, px);

    let win_edge_m = win_base.edge_m;
    let win_ridge = win_base.ridge;
    let win_grain_h = win_base.h_grain;
    let win_facet_id = win_base.facet_id;
    let win_ripple = det.ripple;
    let win_crack = det.crack;
    let win_tone = win_base.tone;
    let raw_n_w = win_base.normal_w + det.ripple_n + det.crack_n;

    let detail_h = (win_ripple * 0.00045 - win_crack * 0.00085) * (relief / 0.012);
    let macro_h = max(h0_m, h1_m * 0.85 * k_s1);
    let height = macro_h - 0.35 * relief + detail_h;

    var grit_n = 0.0;
    if (k_micro > 0.0) {
        grit_n = cry_fbm3(p * (1.0 / (scale0 * 0.055))) * k_micro;
    }

    let edge_norm = win_edge_m / win_scale;
    let k_edge = cry_keep(scale0 * 0.035, px);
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
    } else if (kind == CRY_KIND_QUARTZ) {
        border_w = 0.036 + 0.030 * wear;
        ridge_w = 0.020 + 0.016 * wear;
        arris_mix = 0.34;
    }
    let arris_border = (1.0 - cry_ss(0.0, border_w, edge_norm)) * k_edge;
    let arris_ridge = (1.0 - cry_ss(0.0, ridge_w, win_ridge)) * k_edge;
    let arris = cry_clamp01_finite(arris_border * 0.80 + arris_ridge);

    let valley_ao = cry_ss(0.0, 0.16, c0.edge_m / scale0);
    let crack_ao = 1.0 - 0.62 * win_crack;
    let height_ao = cry_ss(0.0, 0.72, macro_h / relief);
    let open = clamp(0.14 + 0.86 * (0.45 * valley_ao + 0.55 * height_ao) * crack_ao, 0.04, 1.0);

    let n_sign = select(1.0, -1.0, dot(raw_n_w, nn) < 0.0);
    let oriented = cry_norm3(raw_n_w * n_sign);
    let tilt_t = dot(oriented, t_vec);
    let tilt_b = dot(oriented, b_vec);
    let tilt_n = max(dot(oriented, nn), 0.28);
    let fine_tilt = grit_n * select(0.05, 0.11, kind == CRY_KIND_BASALT);
    let detail_gain = k_s0 * 0.86 + 0.14;
    let normal = cry_norm3(
        nn * tilt_n
        + t_vec * ((tilt_t + fine_tilt) * detail_gain)
        + b_vec * ((tilt_b - fine_tilt * 0.7) * detail_gain)
    );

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
    var grit_albedo = 0.14;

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
        grit_albedo = 0.09;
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
        grit_albedo = 0.09;
    } else if (kind == CRY_KIND_QUARTZ) {
        base_a = vec3f(0.435, 0.418, 0.392);
        base_b = vec3f(0.785, 0.798, 0.818);
        arris_col = vec3f(0.920, 0.935, 0.950);
        dust_col = vec3f(0.21, 0.18, 0.15);
        base_rough = 0.16;
        metal_base = 0.02;
        glint_strength = 0.96;
        wet_factor = 0.22;
        facet_weight = 0.16;
        rip_albedo_gain = 0.06;
        facet_rough_amp = 0.07;
        grit_albedo = 0.09;
    }

    let facet_hash = cry_unit(win_grain_h * 0x27d4eb2du + win_facet_id * 0x165667b1u);
    let facet_blend = cry_ss(0.0, 0.04, win_ridge);
    let facet_var = cry_clamp01_finite(
        win_tone * (1.0 - facet_weight) + (0.5 + (facet_hash - 0.5) * facet_blend) * facet_weight
    );
    var albedo = mix(base_a, base_b, facet_var);
    albedo = albedo * max(1.0 + win_ripple * rip_albedo_gain, 0.75);

    if (kind == CRY_KIND_TEAL_MINERAL) {
        let edge_glow = cry_ss(0.0, 0.06, win_ridge) * (1.0 - cry_ss(0.06, 0.18, win_ridge));
        albedo = mix(albedo, vec3f(0.16, 0.66, 0.62), edge_glow * 0.18 * k_s0);
    }

    albedo = mix(albedo, arris_col, arris * arris_mix);
    let dust_mask = (1.0 - valley_ao) * (1.0 - 0.55 * wet) * 0.68;
    albedo = mix(albedo, dust_col, dust_mask);
    albedo = albedo * (1.0 - 0.52 * win_crack);
    albedo = albedo * clamp(0.48 + 0.52 * open, 0.18, 1.0);
    albedo = albedo * (1.0 + grit_albedo * grit_n);

    let puddle = wet * (0.45 + 0.55 * (1.0 - height_ao));
    albedo = vec3f(
        cry_clamp01_finite(albedo.x * (1.0 - wet_factor * puddle)),
        cry_clamp01_finite(albedo.y * (1.0 - wet_factor * puddle)),
        cry_clamp01_finite(albedo.z * (1.0 - wet_factor * puddle))
    );

    let lost_macro = (1.0 - k_s0) * 0.38;
    let lost_chip = (1.0 - k_s1) * 0.16;
    let lost_crack = (1.0 - cry_keep(scale0 * 0.09, px)) * crack_d * 0.14;
    let lost_rip = (1.0 - cry_keep(scale0 * 0.075, px)) * 0.09;
    let var_rough = sqrt(
        base_rough * base_rough
        + lost_macro * lost_macro
        + lost_chip * lost_chip
        + lost_crack * lost_crack
        + lost_rip * lost_rip
    );
    let facet_rough = (facet_hash - 0.5) * facet_rough_amp * facet_blend * k_s0;
    var rough = var_rough + facet_rough + arris * 0.16 + win_crack * 0.28 + dust_mask * 0.22 + 0.10 * wear;
    if (kind == CRY_KIND_BASALT) {
        rough = rough + grit_n * 0.06;
    }
    rough = rough * (1.0 - 0.62 * puddle) + 0.05 * puddle;
    rough = select(0.5, clamp(rough, 0.04, 0.98), rough >= -1e30 && rough <= 1e30);

    let gp_scale = 1.0 / (scale0 * 0.055);
    let gp = vec3f(
        cry_safe_coord(p.x * gp_scale),
        cry_safe_coord(p.y * gp_scale),
        cry_safe_coord(p.z * gp_scale)
    );
    let g_cell = floor(gp);
    let g_frac = gp - g_cell;
    let glint_cell = cry_hash3(
        cry_safe_cell(g_cell.x),
        cry_safe_cell(g_cell.y),
        cry_safe_cell(g_cell.z) ^ seed_i
    );
    let g_pos = cry_three(glint_cell * 0x45d9f3bu);
    let g_d = g_frac - (vec3f(0.2) + g_pos * 0.6);
    let spark_dot = 1.0 - cry_ss(0.0, 0.16, sqrt(dot(g_d, g_d)));
    let spark = cry_ss(0.84, 0.99, cry_unit(glint_cell)) * spark_dot * spark_dot;
    let plane_catch = cry_ss(0.42, 0.92, abs(dot(c0.basis.w, vec3f(0.55, 0.42, 0.72))));
    let glint_fade = cry_keep(scale0 * 0.28, px);
    let glint = clamp(
        (plane_catch * 0.52 + spark * 0.95 * k_micro)
            * glint_strength
            * glint_fade
            * (1.0 - 0.55 * win_crack)
            * (0.35 + 0.65 * open),
        0.0,
        1.0
    );

    let layer_id = (win_grain_h & 0x00ffffffu) | select(0x01000000u, 0x02000000u, is_chip);
    return CrystalSample(albedo, normal, rough, metal_base, height, win_edge_m, open, glint, layer_id);
}
