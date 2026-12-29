// SPDX-License-Identifier: MPL-2.0
// Micro-CT-inspired multi-ply twisted yarn & Bedouin weave holographic material.
// Self-contained WGSL exact twin of src/weave_micro.rs (zero bindings, `wm_` prefix).

const WM_PI: f32 = 3.14159265;
const WM_TAU: f32 = 6.28318531;

struct WmHoloSample {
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

struct WmParams {
    yarn_pitch_m: f32,
    ply_count: u32,
    twist_turns_per_m: f32,
    wear: f32,
    wet: f32,
    fuzz: f32,
    seed: u32,
};

struct WmYarnHit {
    found: bool,
    z: f32,
    nx: f32,
    ny: f32,
    nz: f32,
    edge_sdf: f32,
    open: f32,
    ply_open: f32,
    glint: f32,
    albedo: vec3f,
    rough: f32,
    is_warp: bool,
    thread_i: i32,
    thread_j: i32,
    ply_id: u32,
    u_norm: f32,
    fuzz_mask: f32,
};

fn wm_ss(a: f32, b: f32, x: f32) -> f32 {
    let denom = b - a;
    if (abs(denom) < 1e-12) {
        return select(0.0, 1.0, x >= b);
    }
    let t = clamp((x - a) / denom, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn wm_keep(w: f32, px: f32) -> f32 {
    return wm_ss(1.0, 3.0, w / max(px, 1e-7));
}

fn wm_lerp3(a: vec3f, b: vec3f, t: f32) -> vec3f {
    return a + (b - a) * t;
}

fn wm_norm3(v: vec3f) -> vec3f {
    let l = length(v);
    if (l < 1e-8) {
        return vec3f(0.0, 0.0, 1.0);
    }
    return v / l;
}

fn wm_hash3(x: i32, y: i32, z: i32) -> u32 {
    var h = u32(x) * 0x8da6b343u + u32(y) * 0xd8163841u + u32(z) * 0xcb1ab31fu;
    h ^= h >> 15u;
    h *= 0x2c1b3c6du;
    h ^= h >> 12u;
    h *= 0x297a2d39u;
    return h ^ (h >> 15u);
}

fn wm_unit(h: u32) -> f32 {
    return f32(h >> 8u) / 16777216.0;
}

fn wm_three(h: u32) -> vec3f {
    return vec3f(f32(h & 1023u), f32((h >> 10u) & 1023u), f32((h >> 20u) & 1023u)) / 1023.0;
}

fn wm_rem(a: i32, m: i32) -> i32 {
    let r = a % m;
    return select(r, r + m, r < 0);
}

fn wm_vnoise1(x: f32, row: i32, salt: i32) -> f32 {
    let xi = floor(x);
    let f = x - xi;
    let u = f * f * (3.0 - 2.0 * f);
    let i0 = i32(xi);
    let a = wm_unit(wm_hash3(i0, row, salt));
    let b = wm_unit(wm_hash3(i0 + 1, row, salt));
    return mix(a, b, u);
}

fn wm_vnoise2(x: f32, y: f32, salt: i32) -> f32 {
    let ix = floor(x);
    let iy = floor(y);
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let i0 = i32(ix);
    let j0 = i32(iy);
    let a = mix(wm_unit(wm_hash3(i0, j0, salt)), wm_unit(wm_hash3(i0 + 1, j0, salt)), ux);
    let b = mix(wm_unit(wm_hash3(i0, j0 + 1, salt)), wm_unit(wm_hash3(i0 + 1, j0 + 1, salt)), ux);
    return mix(a, b, uy);
}

// Warp-over-weft interlacing: +1.0 = warp over weft, -1.0 = weft over warp.
fn wm_over(pattern: u32, i: i32, j: i32) -> f32 {
    if (pattern == 0u) {
        // BedouinDiamond: crisp balanced plain weave (over-1, under-1)
        return select(-1.0, 1.0, wm_rem(i + j, 2) == 0);
    } else if (pattern == 1u) {
        // HerringboneWool: broken 2/2 chevron twill reversing every 8 warps
        let col = wm_rem(i, 16);
        let dir = select(15 - col, col, col < 8);
        return select(-1.0, 1.0, wm_rem(dir + j, 4) < 2);
    } else if (pattern == 2u) {
        // TwillDenim: classic 3/1 warp-faced indigo twill
        return select(-1.0, 1.0, wm_rem(i + j, 4) < 3);
    } else {
        // KilimStripe: plain weave (weft-dominant profile handles tight tapestry rib)
        return select(-1.0, 1.0, wm_rem(i + j, 2) == 0);
    }
}

// Authentic Bedouin navy/ivory/madder-red/charcoal stepped diamond dye zone.
// Returns zone id: 0 = navy indigo, 1 = undyed ivory, 2 = madder red, 3 = charcoal tick.
fn wm_bedouin_zone(i: i32, j: i32) -> u32 {
    let W = 48;
    let H = 56;
    let u = wm_rem(i, W);
    let v = wm_rem(j, H);
    let dx = abs(u - W / 2);
    let dy = abs(v - H / 2);

    // Outer framing border bands running along weft
    if (dy >= 27) {
        return select(0u, 1u, wm_rem(i, 4) < 2);
    }
    if (dy == 25 || dy == 26) {
        if (dy == 26 && wm_rem(i, 6) == 0) {
            return 3u;
        }
        return 2u;
    }
    if (dy == 24) {
        return select(3u, 1u, wm_rem(i, 8) != 0);
    }

    // Secondary interlocking half-diamond at corners (wraps across tile edge)
    let cdx = min(u, W - u);
    let cdy = abs(dy - 24);
    let cdm = cdx + cdy;
    if (cdm <= 2) {
        return 2u;
    }
    if (cdm == 3 || cdm == 4) {
        return 1u;
    }
    if (cdm == 5) {
        return 2u;
    }
    if (cdm == 6 && wm_rem(cdx + cdy, 2) == 0) {
        return 3u;
    }

    // Primary nested stepped diamond medallion
    let dm = dx + dy;
    if (dm == 0) {
        return 1u;
    }
    if (dm <= 2) {
        return 2u;
    }
    if (dm <= 4) {
        return 1u;
    }
    // Inner ivory cross arms inside the indigo diamond heart
    if ((dx == 0 && dy <= 7) || (dy == 0 && dx <= 7)) {
        return select(1u, 3u, dx == 5 || dy == 5);
    }
    // Inner charcoal/indigo diamond channel with corner ticks
    if (dm == 8) {
        return select(2u, 1u, dx == 4 && dy == 4);
    }
    if (dm == 9) {
        return 2u;
    }
    if (dm == 10 || dm == 11) {
        return select(0u, 3u, wm_rem(dx, 2) == 0 && dm == 11);
    }
    // Bold signature stepped ivory diamond band with subtle charcoal ticks
    if (dm >= 12 && dm <= 15) {
        if ((dm == 13 || dm == 14) && wm_rem(dx - dy, 6) == 0) {
            return 3u;
        }
        return 1u;
    }
    // Madder-red outer rim hugging the ivory diamond
    if (dm == 16 || dm == 17) {
        return 2u;
    }
    // Tiny outer ivory accent pips along diagonal steps
    if (dm == 18 && wm_rem(dx, 4) == 1) {
        return 1u;
    }
    // Occasional indigo ground diamond speckle ticks
    if (dm >= 21 && (dx == 16 || dy == 16) && wm_rem(dx + dy, 3) == 0) {
        return 1u;
    }
    return 0u;
}

fn wm_bedouin_rgb(zone: u32) -> vec3f {
    if (zone == 0u) {
        return vec3f(0.012, 0.023, 0.072); // Deep natural indigo navy
    } else if (zone == 1u) {
        return vec3f(0.64, 0.56, 0.43);    // Warm undyed sheep-wool ivory
    } else if (zone == 2u) {
        return vec3f(0.32, 0.021, 0.016);  // Rich madder-root brick crimson
    } else {
        return vec3f(0.018, 0.016, 0.020); // Deep charcoal wool accent ticks
    }
}

fn wm_kilim_rgb(i: i32, j: i32) -> vec3f {
    let row = wm_rem(j, 48);
    let saw = abs(wm_rem(i, 12) - 6);
    if (row < 4 || (row >= 44 && row < 48)) {
        return vec3f(0.028, 0.042, 0.082); // Deep indigo framing band
    } else if (row < 10) {
        // Terracotta sawtooth against ivory
        let cut = row - 4;
        return select(vec3f(0.64, 0.56, 0.44), vec3f(0.42, 0.11, 0.052), cut >= saw);
    } else if (row < 14) {
        return vec3f(0.56, 0.34, 0.075); // Saffron ochre
    } else if (row < 16 || row == 32 || row == 33) {
        return select(vec3f(0.032, 0.029, 0.030), vec3f(0.66, 0.59, 0.48), wm_rem(i, 4) < 2);
    } else if (row < 24) {
        // Desert madder stripe with sage olive chevron
        let cut = abs(row - 20);
        return select(vec3f(0.34, 0.048, 0.035), vec3f(0.16, 0.21, 0.11), cut == (saw / 2));
    } else if (row < 32) {
        let cut = row - 24;
        return select(vec3f(0.028, 0.042, 0.082), vec3f(0.66, 0.59, 0.48), cut + saw >= 7 && cut + saw <= 9);
    } else {
        // Warm terracotta & ochre band
        return select(vec3f(0.40, 0.10, 0.048), vec3f(0.56, 0.34, 0.075), wm_rem(i + row, 6) < 2);
    }
}

fn wm_thread_color(pattern: u32, is_warp: bool, i: i32, j: i32, seed: u32) -> vec3f {
    let s = i32(seed);
    var base = vec3f(0.5);
    if (pattern == 0u) {
        // In Bedouin rug, weft carries the crisp horizontal motif color while
        // warp shows through in alternating bands blended cleanly so navy/red/ivory
        // diamond blocks pop boldly with authentic woven speckle.
        let z_self = wm_bedouin_zone(i, j);
        base = wm_bedouin_rgb(z_self);
        if (is_warp) {
            // Keep warps pure (no pastel pink/sky bleed between adjacent dyes), slightly deeper
            if (z_self == 1u) {
                base *= 0.94;
            } else {
                base *= 0.86;
            }
        }
        // Natural abrash dye-lot drift along weft bands (vegetable dye variation)
        let lot = wm_vnoise1(f32(j) * 0.21, 13, s + 97) - 0.5;
        let streak = wm_vnoise1(f32(i) * 0.08 + f32(j) * 0.17, 29, s + 131) - 0.5;
        let abrash = 1.0 + lot * 0.22 + streak * 0.11;
        base = clamp(vec3f(
            base.x * (abrash + lot * 0.05),
            base.y * (abrash - lot * 0.02),
            base.z * (abrash - lot * 0.04)
        ), vec3f(0.005), vec3f(0.95));
    } else if (pattern == 1u) {
        // HerringboneWool: warm oatmeal ivory warp vs heather slate-charcoal weft
        let h_var = (wm_unit(wm_hash3(select(j, i, is_warp), select(1, 0, is_warp), s + 31)) - 0.5) * 0.10;
        if (is_warp) {
            base = vec3f(0.56, 0.50, 0.41) * (1.0 + h_var);
        } else {
            base = vec3f(0.11, 0.115, 0.125) * (1.0 + h_var * 1.4);
        }
    } else if (pattern == 2u) {
        // TwillDenim: deep rope-dyed indigo warp vs unbleached ecru weft
        let h_var = (wm_unit(wm_hash3(select(j, i, is_warp), select(3, 2, is_warp), s + 47)) - 0.5) * 0.14;
        if (is_warp) {
            base = vec3f(0.032, 0.068, 0.155) * (1.0 + h_var);
        } else {
            base = vec3f(0.68, 0.65, 0.57) * (1.0 + h_var * 0.4);
        }
    } else {
        // KilimStripe: weft-faced tapestry colours with subtle natural abrash
        base = wm_kilim_rgb(i, j);
        let lot = wm_vnoise1(f32(j) * 0.28, 7, s + 19) - 0.5;
        base = clamp(base * (1.0 + lot * 0.18), vec3f(0.01), vec3f(0.95));
        if (is_warp) {
            // Unbleached tough cotton warp peeks faintly in slits
            base = wm_lerp3(base, vec3f(0.45, 0.39, 0.31), 0.32);
        }
    }
    return base;
}

// Motif average colour used smoothly when px exceeds weave scale (prevents moire).
fn wm_motif_avg(pattern: u32, p: vec2f, pitch: f32, seed: u32) -> vec3f {
    let i = i32(floor(p.x / pitch + 0.5));
    let j = i32(floor(p.y / pitch + 0.5));
    let c0 = wm_thread_color(pattern, false, i, j, seed);
    let c1 = wm_thread_color(pattern, true, i, j, seed);
    let c2 = wm_thread_color(pattern, false, i + 1, j, seed);
    let c3 = wm_thread_color(pattern, false, i, j + 1, seed);
    var w_warp = 0.5;
    if (pattern == 2u) {
        w_warp = 0.72;
    } else if (pattern == 3u) {
        w_warp = 0.16;
    } else if (pattern == 0u) {
        w_warp = 0.42;
    }
    let avg_weft = (c0 + c2 + c3) / 3.0;
    return wm_lerp3(avg_weft, c1, w_warp);
}

// Smooth height centerline along a yarn spanning crossings at integer coords.
fn wm_crimp(pattern: u32, is_warp: bool, idx: i32, s_idx: f32) -> f32 {
    let k0 = i32(floor(s_idx));
    let f = s_idx - f32(k0);
    let o0 = select(wm_over(pattern, k0, idx), wm_over(pattern, idx, k0), is_warp);
    let o1 = select(wm_over(pattern, k0 + 1, idx), wm_over(pattern, idx, k0 + 1), is_warp);
    let sign_w = select(-1.0, 1.0, is_warp);
    let h0 = o0 * sign_w;
    let h1 = o1 * sign_w;
    let blend = 0.5 - 0.5 * cos(WM_PI * f);
    return mix(h0, h1, blend);
}

fn wm_eval_yarn(
    pattern: u32,
    is_warp: bool,
    idx: i32,
    p: vec2f,
    pitch_x: f32,
    pitch_y: f32,
    pitch: f32,
    params: WmParams,
    k_ply: f32,
    k_fiber: f32,
    k_fuzz: f32,
) -> WmYarnHit {
    var miss = WmYarnHit(
        false, -1e9, 0.0, 0.0, 1.0, -pitch, 0.0, 1.0, 0.0,
        vec3f(0.0), 0.85, is_warp, 0, 0, 0u, 0.0, 0.0
    );

    let s_seed = i32(params.seed);
    let cross_pitch = select(pitch_y, pitch_x, is_warp);
    let along_pitch = select(pitch_x, pitch_y, is_warp);
    let u_pos = select(p.y, p.x, is_warp);
    let s_pos = select(p.x, p.y, is_warp);
    let s_idx = s_pos / along_pitch;
    let cross_idx = i32(floor(s_idx + 0.5));

    // Hand-spun organic centerline wobble & slub thickness variation
    let wob_amp = select(0.048, 0.032, pattern == 2u) * cross_pitch;
    let wob = (wm_vnoise1(s_idx * 0.42, idx, s_seed + select(211, 173, is_warp)) - 0.5) * 2.0 * wob_amp;
    let slub = 1.0 + (wm_vnoise1(s_idx * 0.31, idx, s_seed + select(307, 251, is_warp)) - 0.5) * 0.24;

    // Slight flattening at crossings where yarn dives under
    let c_val = wm_crimp(pattern, is_warp, idx, s_idx);
    let compress = wm_ss(0.2, -1.0, c_val); // 1 when pressed underneath

    // Yarn cross-section half-width and half-thickness
    var rx_base = 0.455;
    var rz_base = 0.31;
    var crimp_amp = 0.30;
    if (pattern == 0u) {
        rx_base = select(0.475, 0.445, is_warp);
        rz_base = select(0.32, 0.29, is_warp);
        crimp_amp = select(0.31, 0.27, is_warp);
    } else if (pattern == 2u) {
        rx_base = select(0.42, 0.48, is_warp);
        crimp_amp = select(0.26, 0.30, is_warp);
    } else if (pattern == 3u) {
        rx_base = select(0.485, 0.36, is_warp);
        rz_base = select(0.34, 0.22, is_warp);
        crimp_amp = select(0.34, 0.14, is_warp);
    }

    let rx = cross_pitch * rx_base * slub * (1.0 + 0.07 * compress);
    let rz = pitch * rz_base * slub * (1.0 - 0.14 * compress);

    let center_u = f32(idx) * cross_pitch + wob;
    let du = u_pos - center_u;
    let fuzz_margin = rx * (1.0 + 0.28 * params.fuzz * k_fuzz);
    if (abs(du) >= fuzz_margin) {
        return miss;
    }

    let u_raw = du / rx;
    // Soft flyaway wool fuzz halo right outside the crisp yarn edge
    if (abs(u_raw) >= 1.0) {
        let f_dist = (abs(u_raw) - 1.0) / max(0.28 * params.fuzz * k_fuzz, 1e-4);
        let strand_n = wm_vnoise1(s_idx * 4.8 + abs(u_raw) * 2.4, idx, s_seed + select(419, 389, is_warp));
        let strand_n2 = wm_vnoise1(s_idx * 10.5 - u_raw * 3.8, idx, s_seed + select(503, 467, is_warp));
        let f_hit = pow(max(1.0 - f_dist, 0.0), 0.85) * wm_ss(0.42, 0.84, 0.6 * strand_n + 0.4 * strand_n2) * params.fuzz * k_fuzz;
        if (f_hit <= 0.04) {
            return miss;
        }
        let ti = select(cross_idx, idx, is_warp);
        let tj = select(idx, cross_idx, is_warp);
        let f_col = wm_thread_color(pattern, is_warp, ti, tj, params.seed);
        // Backlit fuzzy wool halo tinted by the yarn dye (no chalky gray fringe)
        let f_lift = min(vec3f(f_col.x * 1.32 + 0.014, f_col.y * 1.30 + 0.012, f_col.z * 1.28 + 0.012), vec3f(0.95));
        let side = select(-1.0, 1.0, u_raw >= 0.0);
        let n_fuzz = select(wm_norm3(vec3f(0.0, side * 0.42, 1.0)), wm_norm3(vec3f(side * 0.42, 0.0, 1.0)), is_warp);
        let z_base = c_val * pitch * crimp_amp + rz * 0.14;
        return WmYarnHit(
            true, z_base, n_fuzz.x, n_fuzz.y, n_fuzz.z, -(abs(du) - rx),
            0.44 + 0.18 * max(1.0 - f_dist, 0.0), 0.55, clamp(0.72 * f_hit * (1.0 - 0.5 * params.wet), 0.0, 1.0),
            wm_lerp3(f_col, f_lift, 0.55),
            0.88, is_warp, ti, tj, 0u, clamp(u_raw, -1.0, 1.0), f_hit
        );
    }

    let u = clamp(u_raw, -1.0, 1.0);
    let edge_sdf = rx - abs(du);

    // Base elliptical yarn envelope
    let cyl_z = sqrt(max(0.0, 1.0 - u * u));
    let cyl_du = -u / max(cyl_z, 0.12);

    // Exact multi-ply helical tube projection (Cornell ctcloth inspired)
    let n_plies = clamp(params.ply_count, 1u, 6u);
    let twist_sign = select(-1.0, 1.0, is_warp);
    let t_jitter = 0.88 + 0.24 * wm_unit(wm_hash3(idx, select(19, 17, is_warp), s_seed + 61));
    let phase0 = wm_unit(wm_hash3(idx, select(37, 23, is_warp), s_seed + 83)) * WM_TAU;
    let omega = twist_sign * params.twist_turns_per_m * t_jitter * WM_TAU;
    let theta = s_pos * omega + phase0;

    var w_ply = cyl_z;
    var dw_du = cyl_du;
    var dw_ds = 0.0;
    var win_ply = 0u;
    var ply_local_u = u;
    var ply_seam_dist = 1.0;

    if (n_plies >= 2u) {
        let sin_pi_n = sin(WM_PI / f32(n_plies));
        let r_ply = sin_pi_n / (1.0 + sin_pi_n);
        let r_orb = 1.0 - r_ply;
        var best_w = -2.0;
        var second_w = -2.0;
        var best_du = 0.0;
        var best_ds = 0.0;
        var best_lu = 0.0;
        var best_k = 0u;

        for (var k = 0u; k < n_plies; k++) {
            let ang = theta + f32(k) * WM_TAU / f32(n_plies);
            let sa = sin(ang);
            let ca = cos(ang);
            let uk = r_orb * sa;
            let wk = r_orb * ca;
            let diff = u - uk;
            if (abs(diff) < r_ply) {
                let rad_z = sqrt(max(0.0, r_ply * r_ply - diff * diff));
                let ws = wk + rad_z;
                if (ws > best_w) {
                    second_w = best_w;
                    best_w = ws;
                    best_k = k;
                    best_lu = diff / r_ply;
                    let safe_z = max(rad_z, 0.08 * r_ply);
                    // d(ws)/du
                    best_du = -diff / safe_z;
                    // d(ws)/d(ang) = -r_orb * sin(ang) + (diff * r_orb * cos(ang)) / rad_z
                    let d_ang = -r_orb * sa + (diff * r_orb * ca) / safe_z;
                    best_ds = d_ang * omega * rx; // normalized to du scale
                } else if (ws > second_w) {
                    second_w = ws;
                }
            }
        }

        if (best_w > -1.5) {
            // Normalize ply height smoothly into [0..~1.05] range
            let ply_norm_w = max(0.0, best_w + 0.15) / 1.15;
            w_ply = mix(cyl_z, ply_norm_w, k_ply);
            dw_du = mix(cyl_du, best_du, k_ply);
            dw_ds = mix(0.0, best_ds, k_ply);
            win_ply = best_k;
            ply_local_u = best_lu;
            // Seam openness: sharp crevice right between two plies
            let margin = 1.0 - abs(best_lu);
            let diff_h = select(1.0, clamp((best_w - second_w) / (0.35 * r_ply), 0.0, 1.0), second_w > -1.5);
            ply_seam_dist = min(margin, diff_h);
        } else {
            // Outside the scalloped multi-ply silhouette: fade smoothly to miss at macro zoom
            if (k_ply > 0.35) {
                return miss;
            }
            w_ply = cyl_z * (1.0 - k_ply);
            ply_seam_dist = 0.0;
        }
    }

    // Micro-CT tonal wool cuticle grooves (dark recessed crevices + rounded dye-rich filaments)
    let fiber_freq = select(24.0, 18.0, pattern == 2u);
    let helix_s = twist_sign * s_pos * params.twist_turns_per_m;
    let fiber_jit = wm_vnoise2(ply_local_u * 8.5 + f32(win_ply) * 3.1, s_idx * 4.2 + f32(win_ply) * 1.3, s_seed + 613);
    let fiber_drift = wm_vnoise2(ply_local_u * 15.0 - f32(win_ply) * 2.7, s_idx * 9.5 + ply_local_u * 2.0, s_seed + 739) - 0.5;
    let fiber_phase = (ply_local_u * fiber_freq + helix_s * 2.10) * WM_PI + (fiber_jit - 0.5) * 2.2;
    let fiber_phase2 = fiber_phase * 2.15 - f32(win_ply) * 1.7 + fiber_drift * 3.6;
    let fiber_w1 = sin(fiber_phase);
    let fiber_w2 = cos(fiber_phase2);
    let scale_wave = sin((s_idx * 34.0 + ply_local_u * 5.0 + fiber_jit * 6.0) * WM_PI);
    let fiber_raw = 0.68 * fiber_w1 + 0.24 * fiber_w2 + 0.08 * scale_wave;
    // Asymmetric rounded wool filament profile: broad dye-rich crown, soft recessed dark crevice
    let fiber_crown = wm_ss(-0.88, 0.52, fiber_raw);
    let fiber_h = (0.044 * fiber_w1 + 0.018 * fiber_w2 + 0.005 * scale_wave) * k_fiber;
    let fiber_df = ((0.044 * fiber_freq * WM_PI * cos(fiber_phase)) - (0.018 * fiber_freq * 2.15 * WM_PI * sin(fiber_phase2))) * k_fiber * 0.22;

    // Combine crossing crimp derivative along yarn axis
    let ds_eps = 0.025;
    let dcrimp = (wm_crimp(pattern, is_warp, idx, s_idx + ds_eps) - wm_crimp(pattern, is_warp, idx, s_idx - ds_eps))
        / (2.0 * ds_eps * along_pitch);

    let z_total = c_val * pitch * crimp_amp + rz * (w_ply + fiber_h);

    // Build exact local normal in (u, s, z) frame then rotate to world (x, y, z)
    let dz_du = (rz / rx) * (dw_du + fiber_df);
    let dz_ds = pitch * crimp_amp * dcrimp + (rz / rx) * dw_ds;
    let scale_n = 1.0 - 0.30 * params.wear;
    let n_u = -dz_du * scale_n;
    let n_s = -dz_ds * scale_n;
    let n_z = 1.0;

    let nx = select(n_s, n_u, is_warp);
    let ny = select(n_u, n_s, is_warp);
    let n_world = wm_norm3(vec3f(nx, ny, n_z));

    // Colour, tonal per-ply dye shift, and dark wool cuticle crevices (no chalky streaks)
    let ti = select(cross_idx, idx, is_warp);
    let tj = select(idx, cross_idx, is_warp);
    var col = wm_thread_color(pattern, is_warp, ti, tj, params.seed);

    let ply_hash = wm_unit(wm_hash3(idx, i32(win_ply) * 13 + select(5, 3, is_warp), s_seed + 907));
    let crevice_tone = 1.0 - (1.0 - fiber_crown) * 0.24 * k_fiber;
    let strand_tone = 1.0 + 0.14 * fiber_drift * k_fiber;
    col *= (0.90 + 0.20 * ply_hash) * crevice_tone * strand_tone;
    // Subtle tonal heathering along individual wool fibers (tinted strictly by the yarn dye)
    if (pattern == 0u) {
        let heather_n = wm_vnoise2(
            ply_local_u * 16.0 + f32(win_ply) * 5.3,
            s_idx * 3.6 + ply_local_u * 1.2,
            s_seed + i32(win_ply) * 31 + idx * 7
        );
        let h_str = wm_ss(0.76, 0.96, heather_n) * k_fiber;
        if (h_str > 0.001) {
            let lift = min(vec3f(col.x * 1.28 + 0.006, col.y * 1.26 + 0.005, col.z * 1.24 + 0.005), vec3f(0.95));
            col = wm_lerp3(col, lift, 0.35 * h_str);
        }
    }

    // Subtle abrasion wear fades exposed yarn crowns slightly
    let crown_exp = wm_ss(0.25, 0.95, c_val * 0.5 + 0.5) * wm_ss(0.45, 0.95, cyl_z);
    let wear_f = params.wear * crown_exp;
    col = wm_lerp3(col, vec3f(0.46, 0.42, 0.36), wear_f * 0.22);

    // Valley AO: deep shadows where yarn dives under + soft inter-ply + dark wool cuticle crevices
    let dive_ao = wm_ss(-1.15, 0.85, c_val);
    let edge_ao = wm_ss(0.0, 0.58, cyl_z);
    let ply_ao = mix(1.0, 0.34 + 0.66 * wm_ss(0.0, 0.54, ply_seam_dist), k_ply);
    let fib_ao = 1.0 - (1.0 - fiber_crown) * 0.28 * k_fiber;
    let open = clamp((0.26 + 0.74 * dive_ao) * (0.34 + 0.66 * edge_ao) * ply_ao * fib_ao, 0.06, 1.0);

    // Gentle dye-tinted wool cuticle sheen + soft grazing fuzzy halo (repurposed glint channel)
    let rim = pow(max(1.0 - cyl_z, 0.0), 0.85) * (0.50 + 0.50 * fiber_crown);
    let micro_sheen = (0.35 + 0.65 * fiber_crown) * k_fiber * 0.28;
    let sheen_base = select(0.54, 0.72, pattern == 0u);
    let glint = clamp((rim * 0.60 + micro_sheen + 0.28 * params.fuzz) * sheen_base * (1.0 - 0.5 * params.wet), 0.0, 1.0);

    // Perceptual roughness: wool sits ~0.78-0.90, denim ~0.72-0.84, slightly smoother on filament crowns
    var r_base = 0.84;
    if (pattern == 1u) {
        r_base = 0.86;
    } else if (pattern == 2u) {
        r_base = 0.77;
    } else if (pattern == 3u) {
        r_base = 0.81;
    }
    let rough = clamp(r_base - 0.11 * (fiber_crown - 0.5) * k_fiber - 0.04 * wear_f, 0.25, 0.98);

    let ply_id = ((u32(wm_rem(idx, 1024)) & 1023u) << 3u)
        | (select(0u, 1u, is_warp) << 2u)
        | (win_ply & 3u);

    return WmYarnHit(
        true, z_total, n_world.x, n_world.y, n_world.z, edge_sdf,
        open, ply_ao, glint, col, rough, is_warp, ti, tj, ply_id, u, 0.0
    );
}

fn weave_micro_look(pattern: u32, p_in: vec2f, px_in: f32, params_in: WmParams) -> WmHoloSample {
    let p = vec2f(
        select(0.0, p_in.x, p_in.x == p_in.x && abs(p_in.x) < 1e30),
        select(0.0, p_in.y, p_in.y == p_in.y && abs(p_in.y) < 1e30),
    );
    let px = select(1e-3, clamp(px_in, 1e-7, 1e3), px_in == px_in && abs(px_in) < 1e30);
    let pitch = select(0.004, clamp(params_in.yarn_pitch_m, 0.00025, 1.0), params_in.yarn_pitch_m == params_in.yarn_pitch_m && abs(params_in.yarn_pitch_m) < 1e30);
    let twist = select(180.0, clamp(params_in.twist_turns_per_m, -10000.0, 10000.0), params_in.twist_turns_per_m == params_in.twist_turns_per_m && abs(params_in.twist_turns_per_m) < 1e30);
    let params = WmParams(
        pitch,
        clamp(params_in.ply_count, 1u, 6u),
        twist,
        select(0.0, clamp(params_in.wear, 0.0, 1.0), params_in.wear == params_in.wear),
        select(0.0, clamp(params_in.wet, 0.0, 1.0), params_in.wet == params_in.wet),
        select(0.0, clamp(params_in.fuzz, 0.0, 1.0), params_in.fuzz == params_in.fuzz),
        params_in.seed,
    );
    let pitch_x = pitch;
    // Kilim tapestry packs weft rows tighter for crisp horizontal ribs
    let pitch_y = select(pitch, pitch * 0.70, pattern == 3u);

    // Strict physical band-limiting keep factors (zero moire aliasing across zooms)
    let k_weave = wm_keep(pitch * 0.75, px);
    let k_yarn = wm_keep(pitch * 0.32, px);
    let k_ply = wm_keep(pitch * 0.12, px);
    let k_fiber = wm_keep(pitch * 0.028, px);
    let k_fuzz = wm_keep(pitch * 0.045, px);

    let avg_col = wm_motif_avg(pattern, p, pitch, params.seed);

    // Far-field fast path when individual yarns are far below pixel size
    if (k_weave < 0.005) {
        let wet = clamp(params.wet, 0.0, 1.0);
        let far_col = avg_col * mix(1.0, 0.42, wet);
        let far_r = clamp(mix(0.88, 0.62, wet) + 0.04 * (1.0 - params.wear), 0.25, 0.99);
        return WmHoloSample(
            far_col, vec3f(0.0, 0.0, 1.0), far_r, 0.0, 0.0,
            0.0, 0.86, 0.18 * params.fuzz * (1.0 - 0.5 * wet), 0u
        );
    }

    let iw0 = i32(floor(p.x / pitch_x + 0.5));
    let if0 = i32(floor(p.y / pitch_y + 0.5));

    var best = WmYarnHit(
        false, -1e9, 0.0, 0.0, 1.0, -pitch, 0.0, 1.0, 0.0,
        vec3f(0.0), 0.85, false, 0, 0, 0u, 0.0, 0.0
    );

    // Test 3 neighboring warps and 3 neighboring wefts for seam-free hand-spun wobble
    for (var di = -1; di <= 1; di++) {
        let hw = wm_eval_yarn(pattern, true, iw0 + di, p, pitch_x, pitch_y, pitch, params, k_ply, k_fiber, k_fuzz);
        if (hw.found && hw.z > best.z) {
            best = hw;
        }
    }
    for (var dj = -1; dj <= 1; dj++) {
        let hf = wm_eval_yarn(pattern, false, if0 + dj, p, pitch_x, pitch_y, pitch, params, k_ply, k_fiber, k_fuzz);
        if (hf.found && hf.z > best.z) {
            best = hf;
        }
    }

    // Backing shadow in narrow gaps between adjacent hand-spun yarns
    var albedo = avg_col * 0.18;
    var n_raw = vec3f(0.0, 0.0, 1.0);
    var rough = 0.92;
    var height = -0.55 * pitch;
    var edge_sdf = -0.1 * pitch;
    var open = 0.16;
    var glint = 0.04;
    var layer_id = 0u;

    if (best.found) {
        albedo = best.albedo;
        n_raw = vec3f(best.nx, best.ny, best.nz);
        rough = best.rough;
        height = best.z;
        edge_sdf = best.edge_sdf;
        open = best.open;
        glint = best.glint;
        layer_id = best.ply_id;
    }

    // Band-limit geometry, colour, and convert unresolved slope variance into roughness
    let resolved_n = wm_norm3(wm_lerp3(vec3f(0.0, 0.0, 1.0), n_raw, k_yarn));
    let resolved_col = wm_lerp3(avg_col, albedo, k_weave);
    let resolved_h = height * k_weave;
    let resolved_open = mix(0.86, open, k_weave);

    // Toksvig-like sub-pixel roughness expansion from collapsed ply/fiber/yarn normals
    let lost_var = (1.0 - k_fiber) * 0.045 + (1.0 - k_ply) * 0.075 + (1.0 - k_yarn) * 0.09;
    let eff_rough = sqrt(clamp(rough * rough + lost_var, 0.04, 0.98));

    // Apply physical moisture saturation darkening
    let wet = clamp(params.wet, 0.0, 1.0);
    let final_col = clamp(resolved_col * mix(1.0, 0.42, wet), vec3f(0.0), vec3f(1.0));
    let final_rough = clamp(mix(eff_rough, eff_rough * 0.62, wet), 0.18, 0.99);
    let final_glint = clamp(glint * mix(1.0, 0.45, wet), 0.0, 1.0);

    return WmHoloSample(
        final_col, resolved_n, final_rough, 0.0, resolved_h,
        edge_sdf, resolved_open, final_glint, layer_id
    );
}
