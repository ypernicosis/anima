// SPDX-License-Identifier: MPL-2.0
// Standalone WGSL twin of src/optics.rs — shared thin-film interference,
// Fresnel, micro-facet GGX, subsurface wrap, and band-limited micro-glint
// optics. Zero bindings; all helpers use the `opt_` prefix so this file
// compiles cleanly standalone or composed.

const OPT_PI: f32 = 3.14159265359;
const OPT_LAMBDA_R_NM: f32 = 650.0;
const OPT_LAMBDA_G_NM: f32 = 550.0;
const OPT_LAMBDA_B_NM: f32 = 460.0;
const OPT_COHERENCE_NM: f32 = 3000.0;
const OPT_GGX_MIN_ALPHA: f32 = 0.0025;
// IEEE 754 binary32 finite bound (0x7f7fffff, matching src/optics.rs::OPT_MAX_FINITE).
// Uses decimal form 3.4028234e38 so naga parses the literal without overflow.
const OPT_MAX_FINITE: f32 = 3.4028234e38;

struct OptCpx {
    re: f32,
    im: f32,
};

fn opt_is_finite(x: f32) -> bool {
    return (x == x) && (abs(x) <= OPT_MAX_FINITE);
}

fn opt_finite_or(x: f32, fallback: f32) -> f32 {
    return select(fallback, x, opt_is_finite(x));
}

fn opt_clamp_finite(x: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    return clamp(opt_finite_or(x, fallback), lo, hi);
}

fn opt_clamp01(x: f32) -> f32 {
    return opt_clamp_finite(x, 0.0, 1.0, 0.0);
}

fn opt_is_finite3(v: vec3f) -> bool {
    return opt_is_finite(v.x) && opt_is_finite(v.y) && opt_is_finite(v.z);
}

fn opt_safe_norm3(v: vec3f) -> vec4f {
    // Returns (nx, ny, nz, valid) where valid is 1.0 when finite and non-zero.
    if (!opt_is_finite3(v)) {
        return vec4f(0.0, 0.0, 1.0, 0.0);
    }
    let len2 = dot(v, v);
    if (!opt_is_finite(len2) || len2 < 1.0e-12) {
        return vec4f(0.0, 0.0, 1.0, 0.0);
    }
    let out = v * inverseSqrt(len2);
    if (!opt_is_finite3(out)) {
        return vec4f(0.0, 0.0, 1.0, 0.0);
    }
    return vec4f(out, 1.0);
}

fn opt_smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    if (abs(denom) < 1.0e-12) {
        return select(0.0, 1.0, x >= edge1);
    }
    let t = opt_clamp01((x - edge0) / denom);
    return t * t * (3.0 - 2.0 * t);
}

fn opt_cpx_real(re: f32) -> OptCpx {
    return OptCpx(re, 0.0);
}

fn opt_cpx_add(a: OptCpx, b: OptCpx) -> OptCpx {
    return OptCpx(a.re + b.re, a.im + b.im);
}

fn opt_cpx_sub(a: OptCpx, b: OptCpx) -> OptCpx {
    return OptCpx(a.re - b.re, a.im - b.im);
}

fn opt_cpx_mul(a: OptCpx, b: OptCpx) -> OptCpx {
    return OptCpx(a.re * b.re - a.im * b.im, a.re * b.im + a.im * b.re);
}

fn opt_cpx_scale(a: OptCpx, s: f32) -> OptCpx {
    return OptCpx(a.re * s, a.im * s);
}

fn opt_cpx_norm2(a: OptCpx) -> f32 {
    return a.re * a.re + a.im * a.im;
}

fn opt_cpx_div(a: OptCpx, b: OptCpx) -> OptCpx {
    let d = max(opt_cpx_norm2(b), 1.0e-12);
    return OptCpx((a.re * b.re + a.im * b.im) / d, (a.im * b.re - a.re * b.im) / d);
}

fn opt_cpx_sqrt_principal(a: OptCpx) -> OptCpx {
    let r = sqrt(max(opt_cpx_norm2(a), 0.0));
    let re = sqrt(max(0.5 * (r + a.re), 0.0));
    let im_mag = sqrt(max(0.5 * (r - a.re), 0.0));
    let im = select(im_mag, -im_mag, a.im < 0.0);
    return OptCpx(re, im);
}

fn opt_airy_wavelength(
    cos_t0: f32,
    opd_nm: f32,
    lambda_nm: f32,
    r01_s: f32,
    r01_p: f32,
    r12_s: OptCpx,
    r12_p: OptCpx,
    coh: f32,
) -> f32 {
    if (cos_t0 <= 0.0) {
        return 1.0;
    }
    let delta = 2.0 * OPT_PI * opd_nm / lambda_nm;
    let phase = OptCpx(coh * cos(delta), coh * sin(delta));
    let z_s = opt_cpx_mul(r12_s, phase);
    let z_p = opt_cpx_mul(r12_p, phase);

    let r_s_num = opt_cpx_add(opt_cpx_real(r01_s), z_s);
    let r_s_den = opt_cpx_add(opt_cpx_real(1.0), opt_cpx_scale(z_s, r01_s));
    let r_p_num = opt_cpx_add(opt_cpx_real(r01_p), z_p);
    let r_p_den = opt_cpx_add(opt_cpx_real(1.0), opt_cpx_scale(z_p, r01_p));

    let rs2 = opt_cpx_norm2(r_s_num) / max(opt_cpx_norm2(r_s_den), 1.0e-12);
    let rp2 = opt_cpx_norm2(r_p_num) / max(opt_cpx_norm2(r_p_den), 1.0e-12);

    return opt_clamp01(0.5 * (rs2 + rp2));
}

fn opt_thin_film_complex_rgb(
    cos_theta: f32,
    thickness_nm: f32,
    film_ior: f32,
    base_eta: f32,
    base_k: f32,
) -> vec3f {
    let c0 = opt_clamp_finite(cos_theta, 0.0, 1.0, 0.0);
    let d_nm = opt_clamp_finite(thickness_nm, 0.0, 1.0e5, 0.0);
    let n0 = 1.0;
    let n1 = opt_clamp_finite(film_ior, 1.0, 10.0, 1.5);
    let n2_re = opt_clamp_finite(base_eta, 0.05, 20.0, 1.5);
    let n2_im = opt_clamp_finite(base_k, 0.0, 20.0, 0.0);
    let n2 = OptCpx(n2_re, n2_im);

    if (c0 <= 1.0e-6) {
        return vec3f(1.0, 1.0, 1.0);
    }

    if (d_nm <= 0.0) {
        let sin2_t0 = max(1.0 - c0 * c0, 0.0);
        let c2 = opt_cpx_sqrt_principal(
            opt_cpx_sub(opt_cpx_real(1.0), opt_cpx_div(opt_cpx_real(sin2_t0), opt_cpx_mul(n2, n2)))
        );
        let nc0 = opt_cpx_real(n0 * c0);
        let n2c2 = opt_cpx_mul(n2, c2);
        let rs = opt_cpx_div(opt_cpx_sub(nc0, n2c2), opt_cpx_add(nc0, n2c2));
        let n2c0 = opt_cpx_scale(n2, c0);
        let nc2 = opt_cpx_scale(c2, n0);
        let rp = opt_cpx_div(opt_cpx_sub(n2c0, nc2), opt_cpx_add(n2c0, nc2));
        let r = opt_clamp01(0.5 * (opt_cpx_norm2(rs) + opt_cpx_norm2(rp)));
        return vec3f(r, r, r);
    }

    let sin2_t0 = max(1.0 - c0 * c0, 0.0);
    let ratio = n0 / n1;
    let sin2_t1 = ratio * ratio * sin2_t0;
    let c1 = sqrt(max(1.0 - sin2_t1, 0.0));

    let r01_s = (n0 * c0 - n1 * c1) / max(n0 * c0 + n1 * c1, 1.0e-8);
    let r01_p = (n1 * c0 - n0 * c1) / max(n1 * c0 + n0 * c1, 1.0e-8);

    let sin2_t2 = opt_cpx_div(opt_cpx_real(n1 * n1 * sin2_t1), opt_cpx_mul(n2, n2));
    let c2 = opt_cpx_sqrt_principal(opt_cpx_sub(opt_cpx_real(1.0), sin2_t2));

    let n1c1 = opt_cpx_real(n1 * c1);
    let n2c2 = opt_cpx_mul(n2, c2);
    let r12_s = opt_cpx_div(opt_cpx_sub(n1c1, n2c2), opt_cpx_add(n1c1, n2c2));

    let n2c1 = opt_cpx_scale(n2, c1);
    let n1c2 = opt_cpx_scale(c2, n1);
    let r12_p = opt_cpx_div(opt_cpx_sub(n2c1, n1c2), opt_cpx_add(n2c1, n1c2));

    let opd_nm = 2.0 * n1 * d_nm * c1;
    let coh_arg = opd_nm / OPT_COHERENCE_NM;
    let coh = exp(-0.5 * coh_arg * coh_arg);

    return vec3f(
        opt_airy_wavelength(c0, opd_nm, OPT_LAMBDA_R_NM, r01_s, r01_p, r12_s, r12_p, coh),
        opt_airy_wavelength(c0, opd_nm, OPT_LAMBDA_G_NM, r01_s, r01_p, r12_s, r12_p, coh),
        opt_airy_wavelength(c0, opd_nm, OPT_LAMBDA_B_NM, r01_s, r01_p, r12_s, r12_p, coh),
    );
}

fn opt_thin_film_rgb(
    cos_theta: f32,
    thickness_nm: f32,
    film_ior: f32,
    base_ior: f32,
) -> vec3f {
    let base = opt_clamp_finite(base_ior, 1.0, 10.0, 1.5);
    return opt_thin_film_complex_rgb(cos_theta, thickness_nm, film_ior, base, 0.0);
}

fn opt_thin_film_conductor_rgb(
    cos_theta: f32,
    thickness_nm: f32,
    film_ior: f32,
    base_eta: f32,
    base_k: f32,
) -> vec3f {
    return opt_thin_film_complex_rgb(cos_theta, thickness_nm, film_ior, base_eta, base_k);
}

fn opt_fresnel_schlick(cos_theta: f32, f0: vec3f) -> vec3f {
    let c = opt_clamp01(cos_theta);
    let m = 1.0 - c;
    let m2 = m * m;
    let m5 = m2 * m2 * m;
    let k0 = opt_clamp01(f0.x);
    let k1 = opt_clamp01(f0.y);
    let k2 = opt_clamp01(f0.z);
    return vec3f(
        k0 + (1.0 - k0) * m5,
        k1 + (1.0 - k1) * m5,
        k2 + (1.0 - k2) * m5,
    );
}

fn opt_fresnel_dielectric(cos_theta: f32, ior: f32) -> f32 {
    let c0 = opt_clamp01(cos_theta);
    let eta = opt_clamp_finite(ior, 0.05, 10.0, 1.5);
    let sin2_t0 = max(1.0 - c0 * c0, 0.0);
    let inv_eta = 1.0 / eta;
    let sin2_t1 = inv_eta * inv_eta * sin2_t0;
    if (sin2_t1 >= 1.0) {
        return 1.0;
    }
    let c1 = sqrt(max(1.0 - sin2_t1, 0.0));
    let rs = (c0 - eta * c1) / max(c0 + eta * c1, 1.0e-8);
    let rp = (eta * c0 - c1) / max(eta * c0 + c1, 1.0e-8);
    return opt_clamp01(0.5 * (rs * rs + rp * rp));
}

fn opt_ggx_specular(
    n: vec3f,
    v: vec3f,
    l: vec3f,
    rough: f32,
    f0: vec3f,
) -> vec3f {
    let ns = opt_safe_norm3(n);
    let vs = opt_safe_norm3(v);
    let ls = opt_safe_norm3(l);
    if (ns.w < 0.5 || vs.w < 0.5 || ls.w < 0.5) {
        return vec3f(0.0, 0.0, 0.0);
    }
    let nu = ns.xyz;
    let vu = vs.xyz;
    let lu = ls.xyz;
    let n_dot_v = dot(nu, vu);
    let n_dot_l = dot(nu, lu);
    if (n_dot_v <= 0.0 || n_dot_l <= 0.0) {
        return vec3f(0.0, 0.0, 0.0);
    }

    let hs = opt_safe_norm3(vu + lu);
    if (hs.w < 0.5) {
        return vec3f(0.0, 0.0, 0.0);
    }
    let hu = hs.xyz;
    let n_dot_h = opt_clamp01(dot(nu, hu));
    let v_dot_h = opt_clamp01(dot(vu, hu));

    let r = opt_clamp01(rough);
    let alpha = max(r * r, OPT_GGX_MIN_ALPHA);
    let a2 = alpha * alpha;

    let nh2 = n_dot_h * n_dot_h;
    let one_minus_nh2 = max(1.0 - nh2, 0.0);
    let d_denom = nh2 * a2 + one_minus_nh2;
    let d = a2 / (OPT_PI * max(d_denom * d_denom, 1.0e-16));

    let lambda_v = n_dot_l * sqrt(max(n_dot_v * n_dot_v * (1.0 - a2) + a2, 0.0));
    let lambda_l = n_dot_v * sqrt(max(n_dot_l * n_dot_l * (1.0 - a2) + a2, 0.0));
    let vis = 0.5 / max(lambda_v + lambda_l, 1.0e-8);

    let f = opt_fresnel_schlick(v_dot_h, f0);
    let dv = max(opt_finite_or(d * vis, 0.0), 0.0);
    return vec3f(
        max(opt_finite_or(dv * f.x, 0.0), 0.0),
        max(opt_finite_or(dv * f.y, 0.0), 0.0),
        max(opt_finite_or(dv * f.z, 0.0), 0.0),
    );
}

fn opt_subsurface_wrap(
    n: vec3f,
    v: vec3f,
    l: vec3f,
    scatter_color: vec3f,
    thickness: f32,
    strength: f32,
) -> vec3f {
    let ns = opt_safe_norm3(n);
    let vs = opt_safe_norm3(v);
    let ls = opt_safe_norm3(l);
    if (ns.w < 0.5 || vs.w < 0.5 || ls.w < 0.5) {
        return vec3f(0.0, 0.0, 0.0);
    }
    let nu = ns.xyz;
    let vu = vs.xyz;
    let lu = ls.xyz;
    let thick = opt_clamp01(thickness);
    let str = opt_clamp_finite(strength, 0.0, 4.0, 0.0);
    if (str <= 0.0) {
        return vec3f(0.0, 0.0, 0.0);
    }

    let sc = vec3f(
        opt_clamp01(scatter_color.x),
        opt_clamp01(scatter_color.y),
        opt_clamp01(scatter_color.z),
    );

    let lt_s = opt_safe_norm3(-(lu + nu * 0.35));
    let v_dot_lt = select(0.0, opt_clamp01(dot(vu, lt_s.xyz)), lt_s.w > 0.5);
    let v2 = v_dot_lt * v_dot_lt;
    let back_lobe = v2 * v2;

    let n_dot_l = dot(nu, lu);
    let back_diff = opt_clamp01(-n_dot_l);
    let wrap_diff = opt_clamp01((n_dot_l + 0.45) / 1.45);

    let att = exp(-thick * 2.5);
    let energy = max(opt_finite_or(str * att * (back_lobe + 0.30 * back_diff + 0.20 * wrap_diff), 0.0), 0.0);
    return sc * energy;
}

fn opt_hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    var h = (u32(x) * 0x8da6b343u)
        + (u32(y) * 0xd8163841u)
        + (u32(z) * 0xcb1ab31fu)
        + (seed * 0x9e3779b9u);
    h = h ^ (h >> 15u);
    h = h * 0x2c1b3c6du;
    h = h ^ (h >> 12u);
    h = h * 0x297a2d39u;
    return h ^ (h >> 15u);
}

fn opt_unit_f32(h: u32) -> f32 {
    return f32(h >> 8u) / 16777216.0;
}

fn opt_three_f32(h: u32) -> vec3f {
    return vec3f(
        f32(h & 1023u) / 1023.0,
        f32((h >> 10u) & 1023u) / 1023.0,
        f32((h >> 20u) & 1023u) / 1023.0,
    );
}

fn opt_wrap_cell(coord: f32) -> i32 {
    let w = coord - 16384.0 * floor(coord / 16384.0);
    return i32(floor(w));
}

fn opt_micro_glint_spark(
    p: vec3f,
    n: vec3f,
    h: vec3f,
    px: f32,
    cell_m: f32,
    density: f32,
    seed: u32,
) -> f32 {
    if (!opt_is_finite3(p)) {
        return 0.0;
    }
    let ns = opt_safe_norm3(n);
    let hs = opt_safe_norm3(h);
    if (ns.w < 0.5 || hs.w < 0.5) {
        return 0.0;
    }
    let nu = ns.xyz;
    let hu = hs.xyz;

    let dens = opt_clamp01(density);
    if (dens <= 0.0 || !opt_is_finite(cell_m) || cell_m <= 0.0) {
        return 0.0;
    }
    let cell = clamp(cell_m, 1.0e-7, 1.0e6);
    let px_safe = opt_clamp_finite(px, 1.0e-7, 1.0e6, 1.0e6);
    let inv_cell = 1.0 / cell;

    let fp = opt_clamp_finite(px_safe * inv_cell, 0.0, 1.0e6, 1.0e6);

    let n_dot_h = opt_clamp01(dot(nu, hu));
    let avg_theta2 = max(1.0 - n_dot_h, 0.0);
    let avg_lobe = dens * 0.12 * exp(-avg_theta2 / 0.18);

    if (fp >= 8.0) {
        return opt_clamp01(avg_lobe);
    }

    let sc = p * inv_cell;
    if (!opt_is_finite3(sc)) {
        return opt_clamp01(avg_lobe);
    }
    let ix = opt_wrap_cell(sc.x);
    let iy = opt_wrap_cell(sc.y);
    let iz = opt_wrap_cell(sc.z);

    let u = opt_three_f32(opt_hash3(ix, iy, iz, seed));
    let is_active = select(0.0, 1.0, u.x < dens);

    let ref_axis = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), abs(nu.z) < 0.9);
    let ts = opt_safe_norm3(cross(ref_axis, nu));
    let t = select(vec3f(1.0, 0.0, 0.0), ts.xyz, ts.w > 0.5);
    let b = cross(nu, t);

    let phi = 2.0 * OPT_PI * u.y;
    let rad = 0.08 + 0.42 * opt_unit_f32(opt_hash3(ix, iy, iz, seed ^ 0x51a73b21u));
    let fn_s = opt_safe_norm3(nu + (t * cos(phi) + b * sin(phi)) * rad);
    let fnu = select(nu, fn_s.xyz, fn_s.w > 0.5);

    let align = opt_clamp01(dot(fnu, hu));
    let theta2 = max(1.0 - align, 0.0);
    let sigma2 = 0.0008 + 0.0020 * min(fp, 4.0);
    let discrete = is_active * exp(-theta2 / sigma2);

    let blend = opt_smoothstep(0.6, 8.0, fp);
    return opt_clamp01(discrete * (1.0 - blend) + avg_lobe * blend);
}
