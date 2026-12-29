// SPDX-License-Identifier: MPL-2.0
// Snow and ice: the twin of src/snow.rs, line for line. Goes after tools.wgsl. No bindings.

struct SnowAt {
    p: vec3f, rho: f32,
    n: vec3f, px: f32,
    under: vec3f, grain: f32,
    broken: f32, groomed: f32, wind: f32, turn: f32,
    wet: f32, thick: f32, pad0: f32, pad1: f32,
};
struct SnowLook { albedo: vec3f, rough: f32, normal: vec3f, height: f32, reach: vec3f, glint: f32 };

const SNOW_SWALLOWS = vec3f(0.158, 0.0472, 0.0043);

struct SnowOptics { deep: vec3f, turns: f32, reach: vec3f };
fn snow_optics(rho: f32, grain: f32) -> SnowOptics {
    let full = clamp(rho / 917.0, 0.01, 1.0);
    let icy = solid_ss(780.0, 880.0, rho);
    let r = max(grain, 2e-5);
    let grainy = 1.5 * full / r;
    let bubbly = 1.5 * max(1.0 - full, 2e-4) / r;
    let turns = 0.14 * exp(log(grainy) * (1.0 - icy) + log(bubbly) * icy);
    let eats = SNOW_SWALLOWS * full * mix(1.6, 1.0, icy);
    return SnowOptics(exp(-4.0 * sqrt(eats / (3.0 * turns))), turns, 1.0 / sqrt(3.0 * eats * (eats + turns)));
}

fn snow_lumps(p: vec3f, px: f32) -> vec2f {
    var h = 0.0; var shade = 1.0;
    var sizes = array<f32, 3>(0.045, 0.017, 0.006);
    for (var k = 0; k < 3; k++) {
        let size = sizes[k];
        let w = solid_keep(size, px);
        if (w <= 0.0) { break; }
        let o = f32(k);
        let bend = 0.22 * solid_noise(p * (2.3 / size) + vec3f(o * 7.0, 3.0, 1.0));
        let g = solid_grains(p * (1.0 / size) + vec3f(o * 5.3 + bend, o * 2.9 - bend, o * 7.1 + bend));
        let dome = solid_ss(0.0, 0.62, g.x);
        h += w * size * 0.55 * (dome * (0.30 + 0.70 * g.y) - 0.32);
        shade *= mix(1.0, mix(0.95, 1.055, solid_ss(0.0, 0.35, g.x)), w);
    }
    return vec2f(h, shade);
}

fn snow_n(p: vec3f, w: f32, px: f32) -> f32 { return solid_noise(p * (1.0 / w)) * solid_keep(w, px); }
fn snow_sheet(q: vec3f, w: f32, px: f32) -> f32 { return solid_ss(w, 0.3 * w, abs(solid_noise(q))) * solid_keep(0.012, px); }

fn snow_raw(a: SnowAt, p: vec3f) -> SolidRaw {
    let icy = solid_ss(780.0, 880.0, a.rho);
    let snow = 1.0 - icy;
    let fresh = solid_ss(260.0, 80.0, a.rho) * (1.0 - a.wet);
    let up = solid_ss(0.2, 0.6, a.n.y);
    let s = sin(a.turn); let c0 = cos(a.turn);
    let along = p.x * s + p.z * c0;
    let across = p.x * c0 - p.z * s;

    var h = fresh * (0.0016 * snow_n(p, 0.019, a.px) + 0.0010 * snow_n(p, 0.0062, a.px) + 0.0006 * snow_n(p, 0.0021, a.px));
    let bead = 7.0 * a.grain;
    let kb = solid_keep(bead, a.px) * snow;
    if (kb > 0.0) {
        let g = solid_grains(p * (1.0 / bead));
        h += kb * bead * 0.45 * (solid_ss(0.0, 0.5, g.x) * (0.4 + g.y) - 0.4);
    }
    h += snow * (1.0 - fresh) * (0.0010 * snow_n(p, 0.060, a.px) + 0.0004 * snow_n(p, 0.011, a.px));

    let wind = a.wind * snow * up * (1.0 - a.groomed);
    if (wind > 0.0) {
        let q = vec3f(across / 0.21, p.y / 0.30, along / 0.11);
        let w = solid_noise(q + vec3f(0.0, 0.0, 0.7 * solid_noise(vec3f(across / 0.35, 4.0, along / 0.5))));
        h += wind * solid_keep(0.10, a.px) * (0.0075 * solid_ss(-0.10, 0.12, w) + 0.0045 * w) + wind * 0.0012 * solid_noise(vec3f(across / 0.012, 9.0, along / 0.10)) * solid_keep(0.012, a.px);
    }
    let combed = a.groomed * snow * up;
    if (combed > 0.0) {
        let x = across + 0.0016 * solid_noise(vec3f(across / 0.05, 2.0, along / 0.22));
        let u = x / 0.0254;
        let rib = cos(6.28318530718 * fract(u));
        let whole = solid_ss(-0.75, -0.25, solid_noise(vec3f(across / 0.09, 6.0, along / 0.06)) + 0.5 * solid_noise(vec3f(across / 0.02, 8.0, along / 0.03)));
        h += combed * solid_keep(0.0254, a.px) * whole * 0.0048 * pow(max(0.5 + 0.5 * rib, 1e-6), 0.7);
    }
    var shade = 1.0;
    let broken = a.broken * snow;
    if (broken > 0.0) {
        let l = snow_lumps(p, a.px);
        let on = solid_ss(1.02, 0.72, 1.35 * (1.0 - broken) + 0.30 * solid_fbm(p * 7.0));
        h = mix(h, h * 0.3 + l.x + 0.010 * broken, on);
        shade = mix(shade, l.y, on);
    }

    var rho = a.rho;
    var veil = 0.0;
    if (icy > 0.0) {
        let cloud = solid_fbm(p * 3.1 + vec3f(0.0, 5.0, 0.0));
        rho = min(a.rho - 14.0 * icy * solid_ss(0.05, 0.9, cloud), 917.0);
        let bend = 0.25 * solid_noise(p * 6.0);
        veil = icy * max(snow_sheet(vec3f(p.x * 2.1 + bend, p.y * 0.9, p.z * 2.1), 0.020, a.px), 0.7 * snow_sheet(vec3f(p.x * 1.1, p.y * 3.7 + bend, p.z * 4.3 + 7.0), 0.014, a.px)) * solid_ss(-0.2, 0.4, solid_noise(p * 1.7));
        h += icy * (0.0040 * snow_n(p, 0.21, a.px) + 0.0009 * snow_n(p, 0.034, a.px)) - 0.0004 * veil;
    }
    let o = snow_optics(rho, a.grain * (1.0 + 3.0 * a.wet * snow));
    let tau = 0.75 * o.turns * max(a.thick + h, 0.0);
    let through = 1.0 / (1.0 + tau);
    let back = o.deep * (1.0 - through);
    var c = back + through * o.deep * through * a.under / (1.0 - back * a.under);
    c = mix(c, vec3f(0.80, 0.86, 0.90), 0.65 * veil);
    c *= shade;
    let dull = mix(0.95, 0.80, solid_ss(250.0, 550.0, a.rho));
    let frost = mix(0.10, 0.34, solid_ss(-0.2, 0.7, solid_noise(p * 9.0) + 0.5 * solid_noise(p * 31.0)));
    let r = mix(mix(dull, 0.38, a.wet), mix(frost, 0.035, a.wet), icy);
    return SolidRaw(c, mix(r, 0.5, 0.6 * veil), h);
}

fn snow_look(a: SnowAt) -> SnowLook {
    let w = snow_raw(a, a.p);
    let e = max(a.px, 0.00025);
    let t = select(vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0), abs(a.n.x) < 0.8);
    let u = normalize(t - a.n * dot(t, a.n));
    let v = cross(a.n, u);
    let hu = (snow_raw(a, a.p + u * e).h - w.h) / e;
    let hv = (snow_raw(a, a.p + v * e).h - w.h) / e;
    let glint = mix(0.12, 1.0, solid_ss(300.0, 70.0, a.rho)) * (1.0 - 0.8 * a.wet) * (1.0 - solid_ss(780.0, 880.0, a.rho));
    return SnowLook(clamp(w.c, vec3f(0.003), vec3f(0.985)), clamp(w.r, 0.03, 1.0), normalize(a.n - u * hu - v * hv), w.h, snow_optics(a.rho, a.grain).reach, glint);
}

fn snow_glint(p: vec3f, half_: vec3f, px: f32, share: f32) -> f32 {
    let cell = 0.0015 * exp2(ceil(log2(max(px / 0.0015, 1.0))));
    let q = p * (1.0 / cell);
    let i = vec3i(floor(q));
    let id = solid_hash(i.x, i.y, i.z);
    let r = solid_three(id);
    let t = solid_three((id * 0x9e3779b1u) ^ (id >> 13u));
    let z = 2.0 * r.x - 1.0;
    let a = 6.28318530718 * r.y;
    let flat_ = sqrt(max(1.0 - z * z, 0.0));
    let facing = abs(dot(vec3f(flat_ * cos(a), z, flat_ * sin(a)), half_));
    let many = (cell / 0.0015) * (cell / 0.0015);
    let wide = min(0.0025 * many, 0.10);
    let near = solid_ss(0.45, 0.15, length(fract(q) - 0.3 - 0.4 * t));
    return share * solid_ss(1.0 - wide, 1.0 - 0.3 * wide, facing) * near * 0.055 / wide;
}
