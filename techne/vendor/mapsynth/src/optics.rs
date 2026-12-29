// SPDX-License-Identifier: MPL-2.0
//! Shared thin-film interference, Fresnel, micro-facet GGX, subsurface wrap,
//! and band-limited micro-glint optics (Wave M1).
//!
//! Pure-Rust, zero external dependencies, NaN/Inf-safe throughout.
//! Mirrors `src/shaders/optics.wgsl` function for function (`opt_`-prefixed).

use core::f32::consts::PI;

/// Standalone WGSL twin of this module (`opt_`-prefixed helpers, zero bindings).
pub const OPTICS_WGSL: &str = include_str!("shaders/optics.wgsl");

/// Representative linear-RGB wavelengths (nm) for thin-film Airy evaluation.
const LAMBDA_R_NM: f32 = 650.0;
const LAMBDA_G_NM: f32 = 550.0;
const LAMBDA_B_NM: f32 = 460.0;

/// White-light coherence length scale (nm) for gentle damping of thick-film ringing.
/// Keeps thin films (100–600 nm) vivid while smoothly converging multi-micron films
/// to their incoherent average reflectance.
const COHERENCE_NM: f32 = 3000.0;

/// Minimum perceptual roughness squared (alpha) floor to keep GGX finite at `rough = 0`.
const GGX_MIN_ALPHA: f32 = 0.0025;

/// IEEE 754 binary32 finite magnitude bound (`0x7f7fffff`, equal to `f32::MAX`),
/// written in decimal form matching `src/shaders/optics.wgsl::OPT_MAX_FINITE` so
/// WGSL/`naga` parses the literal cleanly without float overflow.
pub const OPT_MAX_FINITE: f32 = 3.4028234e38;

#[inline]
fn finite_or(x: f32, fallback: f32) -> f32 {
    if x.is_finite() && x.abs() <= OPT_MAX_FINITE { x } else { fallback }
}

#[inline]
fn clamp_finite(x: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    finite_or(x, fallback).clamp(lo, hi)
}

#[inline]
fn clamp01(x: f32) -> f32 {
    clamp_finite(x, 0.0, 1.0, 0.0)
}

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn is_finite3(v: [f32; 3]) -> bool {
    v[0].is_finite()
        && v[1].is_finite()
        && v[2].is_finite()
        && v[0].abs() <= OPT_MAX_FINITE
        && v[1].abs() <= OPT_MAX_FINITE
        && v[2].abs() <= OPT_MAX_FINITE
}

/// Safe normalization returning `None` for non-finite or near-zero vectors.
#[inline]
fn try_norm3(v: [f32; 3]) -> Option<[f32; 3]> {
    if !is_finite3(v) {
        return None;
    }
    let len2 = dot3(v, v);
    if !len2.is_finite() || len2 < 1e-12 {
        return None;
    }
    let inv = 1.0 / len2.sqrt();
    let out = [v[0] * inv, v[1] * inv, v[2] * inv];
    if is_finite3(out) { Some(out) } else { None }
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    if denom.abs() < 1e-12 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = clamp01((x - edge0) / denom);
    t * t * (3.0 - 2.0 * t)
}

/// Complex number `(re, im)` helper for exact Fresnel & Airy equations.
#[derive(Clone, Copy)]
struct Cpx {
    re: f32,
    im: f32,
}

impl Cpx {
    #[inline]
    fn real(re: f32) -> Self {
        Self { re, im: 0.0 }
    }

    #[inline]
    fn add(self, o: Self) -> Self {
        Self { re: self.re + o.re, im: self.im + o.im }
    }

    #[inline]
    fn sub(self, o: Self) -> Self {
        Self { re: self.re - o.re, im: self.im - o.im }
    }

    #[inline]
    fn mul(self, o: Self) -> Self {
        Self {
            re: self.re * o.re - self.im * o.im,
            im: self.re * o.im + self.im * o.re,
        }
    }

    #[inline]
    fn scale(self, s: f32) -> Self {
        Self { re: self.re * s, im: self.im * s }
    }

    #[inline]
    fn norm2(self) -> f32 {
        self.re * self.re + self.im * self.im
    }

    #[inline]
    fn div(self, o: Self) -> Self {
        let d = o.norm2().max(1e-12);
        Self {
            re: (self.re * o.re + self.im * o.im) / d,
            im: (self.im * o.re - self.re * o.im) / d,
        }
    }

    /// Principal square root with `re >= 0` (and `im >= 0` when `re == 0`) so
    /// transmitted/evanescent waves decay into the substrate (`N = eta + i*k`).
    #[inline]
    fn sqrt_principal(self) -> Self {
        let r = self.norm2().sqrt();
        let re = (0.5 * (r + self.re)).max(0.0).sqrt();
        let im_mag = (0.5 * (r - self.re)).max(0.0).sqrt();
        let im = if self.im < 0.0 { -im_mag } else { im_mag };
        Self { re, im }
    }
}

/// Exact Airy single-layer reflectance at one wavelength for ambient air (`n0 = 1`),
/// lossless dielectric film `n1`, and complex substrate `N2 = eta2 + i*k2`.
///
/// Uses the `e^{+i(kz - omega*t)}` wave convention so absorbing substrates have
/// `k2 >= 0` and total internal reflection yields unit-magnitude `r12`.
#[inline]
fn airy_wavelength(
    cos_t0: f32,
    opd_nm: f32,
    lambda_nm: f32,
    r01_s: f32,
    r01_p: f32,
    r12_s: Cpx,
    r12_p: Cpx,
    coh: f32,
) -> f32 {
    let delta = 2.0 * PI * opd_nm / lambda_nm;
    let phase = Cpx {
        re: coh * delta.cos(),
        im: coh * delta.sin(),
    };
    let z_s = r12_s.mul(phase);
    let z_p = r12_p.mul(phase);

    let r_s_num = Cpx::real(r01_s).add(z_s);
    let r_s_den = Cpx::real(1.0).add(z_s.scale(r01_s));
    let r_p_num = Cpx::real(r01_p).add(z_p);
    let r_p_den = Cpx::real(1.0).add(z_p.scale(r01_p));

    let rs2 = r_s_num.norm2() / r_s_den.norm2().max(1e-12);
    let rp2 = r_p_num.norm2() / r_p_den.norm2().max(1e-12);

    let r = 0.5 * (rs2 + rp2);
    if cos_t0 <= 0.0 { 1.0 } else { clamp01(r) }
}

/// Core thin-film solver shared by dielectric-on-dielectric and dielectric-on-conductor.
fn thin_film_complex_rgb(
    cos_theta: f32,
    thickness_nm: f32,
    film_ior: f32,
    base_eta: f32,
    base_k: f32,
) -> [f32; 3] {
    let c0 = clamp_finite(cos_theta, 0.0, 1.0, 0.0);
    let d_nm = clamp_finite(thickness_nm, 0.0, 1.0e5, 0.0);
    let n0 = 1.0_f32;
    let n1 = clamp_finite(film_ior, 1.0, 10.0, 1.5);
    let n2_re = clamp_finite(base_eta, 0.05, 20.0, 1.5);
    let n2_im = clamp_finite(base_k, 0.0, 20.0, 0.0);
    let n2 = Cpx { re: n2_re, im: n2_im };

    // Grazing limit: reflectance -> 1.
    if c0 <= 1e-6 {
        return [1.0, 1.0, 1.0];
    }

    // Zero or negative thickness collapses smoothly to bare substrate Fresnel.
    if d_nm <= 0.0 {
        let sin2_t0 = (1.0 - c0 * c0).max(0.0);
        let c2 = Cpx::real(1.0)
            .sub(Cpx::real(sin2_t0).div(n2.mul(n2)))
            .sqrt_principal();
        let nc0 = Cpx::real(n0 * c0);
        let n2c2 = n2.mul(c2);
        let rs = nc0.sub(n2c2).div(nc0.add(n2c2));
        let n2c0 = n2.scale(c0);
        let nc2 = c2.scale(n0);
        let rp = n2c0.sub(nc2).div(n2c0.add(nc2));
        let r = clamp01(0.5 * (rs.norm2() + rp.norm2()));
        return [r, r, r];
    }

    // Snell's law: air (n0 = 1) -> dielectric film (n1 >= 1).
    let sin2_t0 = (1.0 - c0 * c0).max(0.0);
    let sin2_t1 = (n0 / n1) * (n0 / n1) * sin2_t0;
    let c1 = (1.0 - sin2_t1).max(0.0).sqrt();

    // Real signed Fresnel amplitudes at air -> film interface (0 -> 1).
    let r01_s = (n0 * c0 - n1 * c1) / (n0 * c0 + n1 * c1).max(1e-8);
    let r01_p = (n1 * c0 - n0 * c1) / (n1 * c0 + n0 * c1).max(1e-8);

    // Complex Snell's law: film (n1) -> base (N2 = eta2 + i*k2).
    // Handles both dielectric TIR (k2 = 0, sin2_t2 > 1) and absorbing conductors (k2 > 0).
    let sin2_t2 = Cpx::real(n1 * n1 * sin2_t1).div(n2.mul(n2));
    let c2 = Cpx::real(1.0).sub(sin2_t2).sqrt_principal();

    // Complex Fresnel amplitudes at film -> base interface (1 -> 2).
    let n1c1 = Cpx::real(n1 * c1);
    let n2c2 = n2.mul(c2);
    let r12_s = n1c1.sub(n2c2).div(n1c1.add(n2c2));

    let n2c1 = n2.scale(c1);
    let n1c2 = c2.scale(n1);
    let r12_p = n2c1.sub(n1c2).div(n2c1.add(n1c2));

    let opd_nm = 2.0 * n1 * d_nm * c1;
    let coh_arg = opd_nm / COHERENCE_NM;
    let coh = (-0.5 * coh_arg * coh_arg).exp();

    [
        airy_wavelength(c0, opd_nm, LAMBDA_R_NM, r01_s, r01_p, r12_s, r12_p, coh),
        airy_wavelength(c0, opd_nm, LAMBDA_G_NM, r01_s, r01_p, r12_s, r12_p, coh),
        airy_wavelength(c0, opd_nm, LAMBDA_B_NM, r01_s, r01_p, r12_s, r12_p, coh),
    ]
}

/// Physically grounded Airy / Belcour & Barla (2017) single-layer thin-film
/// interference reflectance evaluated at 650/550/460 nm (linear RGB in `[0, 1]`).
///
/// Exact phase shift for dielectric-on-dielectric interfaces (including total
/// internal reflection when `film_ior > base_ior` at grazing angles).
/// Suitable for Labradorite, oil slick on obsidian, soap/water films, and
/// dielectric interference coatings.
pub fn thin_film_rgb(
    cos_theta: f32,
    thickness_nm: f32,
    film_ior: f32,
    base_ior: f32,
) -> [f32; 3] {
    let base = clamp_finite(base_ior, 1.0, 10.0, 1.5);
    thin_film_complex_rgb(cos_theta, thickness_nm, film_ior, base, 0.0)
}

/// Exact Airy thin-film interference for a dielectric film over a complex
/// conducting or semiconducting substrate `N2 = base_eta + i * base_k`.
///
/// Ideal for bismuth oxide (`eta ~ 2.0`), silicon-dioxide diffraction on
/// silicon wafer (`base_eta = 3.9, base_k = 0.05`), and heat-tinted metals.
pub fn thin_film_conductor_rgb(
    cos_theta: f32,
    thickness_nm: f32,
    film_ior: f32,
    base_eta: f32,
    base_k: f32,
) -> [f32; 3] {
    thin_film_complex_rgb(cos_theta, thickness_nm, film_ior, base_eta, base_k)
}

/// Schlick Fresnel approximation (linear RGB in `[0, 1]`, no `pow(0.0, ...)`).
#[inline]
pub fn fresnel_schlick(cos_theta: f32, f0: [f32; 3]) -> [f32; 3] {
    let c = clamp01(cos_theta);
    let m = 1.0 - c;
    let m2 = m * m;
    let m5 = m2 * m2 * m;
    [
        {
            let k = clamp01(f0[0]);
            k + (1.0 - k) * m5
        },
        {
            let k = clamp01(f0[1]);
            k + (1.0 - k) * m5
        },
        {
            let k = clamp01(f0[2]);
            k + (1.0 - k) * m5
        },
    ]
}

/// Exact unpolarized dielectric Fresnel reflectance for air (`n0 = 1`) into `ior`.
/// Handles total internal reflection when `ior < 1.0` at grazing angles.
#[inline]
pub fn fresnel_dielectric(cos_theta: f32, ior: f32) -> f32 {
    let c0 = clamp01(cos_theta);
    let eta = clamp_finite(ior, 0.05, 10.0, 1.5);
    let sin2_t0 = (1.0 - c0 * c0).max(0.0);
    let inv_eta = 1.0 / eta;
    let sin2_t1 = inv_eta * inv_eta * sin2_t0;
    if sin2_t1 >= 1.0 {
        return 1.0;
    }
    let c1 = (1.0 - sin2_t1).max(0.0).sqrt();
    let rs = (c0 - eta * c1) / (c0 + eta * c1).max(1e-8);
    let rp = (eta * c0 - c1) / (eta * c0 + c1).max(1e-8);
    clamp01(0.5 * (rs * rs + rp * rp))
}

/// Energy-conserving Trowbridge-Reitz (GGX) specular BRDF (`D * Vis * F`),
/// using Heitz's height-correlated Smith G2 visibility term.
///
/// Zero NaN/Inf at grazing `n·v = 0`, `n·l = 0`, or `rough = 0`.
pub fn ggx_specular(
    n: [f32; 3],
    v: [f32; 3],
    l: [f32; 3],
    rough: f32,
    f0: [f32; 3],
) -> [f32; 3] {
    let (Some(nu), Some(vu), Some(lu)) = (try_norm3(n), try_norm3(v), try_norm3(l)) else {
        return [0.0, 0.0, 0.0];
    };
    let n_dot_v = dot3(nu, vu);
    let n_dot_l = dot3(nu, lu);
    if n_dot_v <= 0.0 || n_dot_l <= 0.0 {
        return [0.0, 0.0, 0.0];
    }

    let h_raw = [vu[0] + lu[0], vu[1] + lu[1], vu[2] + lu[2]];
    let Some(hu) = try_norm3(h_raw) else {
        return [0.0, 0.0, 0.0];
    };
    let n_dot_h = clamp01(dot3(nu, hu));
    let v_dot_h = clamp01(dot3(vu, hu));

    let r = clamp01(rough);
    let alpha = (r * r).max(GGX_MIN_ALPHA);
    let a2 = alpha * alpha;

    // Cancellation-free Trowbridge-Reitz NDF denominator: nh^2 * a2 + (1 - nh^2).
    let nh2 = n_dot_h * n_dot_h;
    let one_minus_nh2 = (1.0 - nh2).max(0.0);
    let d_denom = nh2 * a2 + one_minus_nh2;
    let d = a2 / (PI * (d_denom * d_denom).max(1e-16));

    // Height-correlated Smith GGX visibility: Vis = G2 / (4 * n·v * n·l).
    let lambda_v = n_dot_l * (n_dot_v * n_dot_v * (1.0 - a2) + a2).max(0.0).sqrt();
    let lambda_l = n_dot_v * (n_dot_l * n_dot_l * (1.0 - a2) + a2).max(0.0).sqrt();
    let vis = 0.5 / (lambda_v + lambda_l).max(1e-8);

    let f = fresnel_schlick(v_dot_h, f0);
    let dv = finite_or(d * vis, 0.0).max(0.0);
    [
        finite_or(dv * f[0], 0.0).max(0.0),
        finite_or(dv * f[1], 0.0).max(0.0),
        finite_or(dv * f[2], 0.0).max(0.0),
    ]
}

/// Physically plausible backlit/edge-transmission subsurface wrap term for
/// TealMineral crystals, quartz edges, wool fibers, and FR-4 fiberglass substrate.
///
/// `thickness` is normalized optical thickness in `[0, 1]` (`0` = thin edge).
pub fn subsurface_wrap(
    n: [f32; 3],
    v: [f32; 3],
    l: [f32; 3],
    scatter_color: [f32; 3],
    thickness: f32,
    strength: f32,
) -> [f32; 3] {
    let (Some(nu), Some(vu), Some(lu)) = (try_norm3(n), try_norm3(v), try_norm3(l)) else {
        return [0.0, 0.0, 0.0];
    };
    let thick = clamp01(thickness);
    let str = clamp_finite(strength, 0.0, 4.0, 0.0);
    if str <= 0.0 {
        return [0.0, 0.0, 0.0];
    }

    let sc = [
        clamp01(scatter_color[0]),
        clamp01(scatter_color[1]),
        clamp01(scatter_color[2]),
    ];

    // Forward-scattering backlit lobe (distorted along -n to bend around edges).
    let lt_raw = [
        -(lu[0] + nu[0] * 0.35),
        -(lu[1] + nu[1] * 0.35),
        -(lu[2] + nu[2] * 0.35),
    ];
    let v_dot_lt = try_norm3(lt_raw)
        .map(|lt| clamp01(dot3(vu, lt)))
        .unwrap_or(0.0);
    let v2 = v_dot_lt * v_dot_lt;
    let back_lobe = v2 * v2;

    // Back-face diffuse leakage + gentle front-edge wrap diffuse.
    let n_dot_l = dot3(nu, lu);
    let back_diff = clamp01(-n_dot_l);
    let wrap_diff = clamp01((n_dot_l + 0.45) / 1.45);

    // Beer-Lambert thickness attenuation.
    let att = (-thick * 2.5).exp();
    let energy = finite_or(str * att * (back_lobe + 0.30 * back_diff + 0.20 * wrap_diff), 0.0)
        .max(0.0);

    [sc[0] * energy, sc[1] * energy, sc[2] * energy]
}

/// Deterministic integer hash matching `src/shaders/optics.wgsl::opt_hash3`.
#[inline]
fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32)
        .wrapping_mul(0x8da6_b343)
        .wrapping_add((y as u32).wrapping_mul(0xd816_3841))
        .wrapping_add((z as u32).wrapping_mul(0xcb1a_b31f))
        .wrapping_add(seed.wrapping_mul(0x9e37_79b9));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

#[inline]
fn unit_f32(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

#[inline]
fn three_f32(h: u32) -> [f32; 3] {
    [
        (h & 1023) as f32 / 1023.0,
        ((h >> 10) & 1023) as f32 / 1023.0,
        ((h >> 20) & 1023) as f32 / 1023.0,
    ]
}

#[inline]
fn wrap_cell(coord: f32) -> i32 {
    let w = coord - 16_384.0 * (coord / 16_384.0).floor();
    w.floor() as i32
}

/// Band-limited discrete micro-facet crystal spark in `[0, 1]`.
///
/// Decays smoothly to the macro average lobe as pixel footprint `px` grows
/// beyond `cell_m`, preventing sub-pixel sparkle aliasing.
pub fn micro_glint_spark(
    p: [f32; 3],
    n: [f32; 3],
    h: [f32; 3],
    px: f32,
    cell_m: f32,
    density: f32,
    seed: u32,
) -> f32 {
    if !is_finite3(p) {
        return 0.0;
    }
    let (Some(nu), Some(hu)) = (try_norm3(n), try_norm3(h)) else {
        return 0.0;
    };
    let dens = clamp01(density);
    if dens <= 0.0 || !cell_m.is_finite() || cell_m <= 0.0 {
        return 0.0;
    }
    let cell = cell_m.clamp(1e-7, 1e6);
    let px_safe = clamp_finite(px, 1e-7, 1e6, 1e6);
    let inv_cell = 1.0 / cell;

    // Footprint in micro-facet cells.
    let fp = clamp_finite(px_safe * inv_cell, 0.0, 1e6, 1e6);

    // Smooth average (far-field) lobe independent of cell phase.
    let n_dot_h = clamp01(dot3(nu, hu));
    let avg_theta2 = (1.0 - n_dot_h).max(0.0);
    let avg_lobe = dens * 0.12 * (-avg_theta2 / 0.18).exp();

    if fp >= 8.0 {
        return clamp01(avg_lobe);
    }

    // Wrap cell coordinates to [0, 16383] to avoid i32 overflow on huge positions.
    let sx = p[0] * inv_cell;
    let sy = p[1] * inv_cell;
    let sz = p[2] * inv_cell;
    if !(sx.is_finite() && sy.is_finite() && sz.is_finite()) {
        return clamp01(avg_lobe);
    }
    let ix = wrap_cell(sx);
    let iy = wrap_cell(sy);
    let iz = wrap_cell(sz);

    let u = three_f32(hash3(ix, iy, iz, seed));
    let active = if u[0] < dens { 1.0 } else { 0.0 };

    // Build orthonormal tangent frame around n.
    let ref_axis = if nu[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let t = try_norm3(cross3(ref_axis, nu)).unwrap_or([1.0, 0.0, 0.0]);
    let b = cross3(nu, t);

    let phi = 2.0 * PI * u[1];
    let rad = 0.08 + 0.42 * unit_f32(hash3(ix, iy, iz, seed ^ 0x51a7_3b21));
    let cp = phi.cos();
    let sp = phi.sin();
    let fn_raw = [
        nu[0] + (t[0] * cp + b[0] * sp) * rad,
        nu[1] + (t[1] * cp + b[1] * sp) * rad,
        nu[2] + (t[2] * cp + b[2] * sp) * rad,
    ];
    let fnu = try_norm3(fn_raw).unwrap_or(nu);

    let align = clamp01(dot3(fnu, hu));
    let theta2 = (1.0 - align).max(0.0);
    let sigma2 = 0.0008 + 0.0020 * fp.min(4.0);
    let discrete = active * (-theta2 / sigma2).exp();

    let blend = smoothstep(0.6, 8.0, fp);
    clamp01(discrete * (1.0 - blend) + avg_lobe * blend)
}
