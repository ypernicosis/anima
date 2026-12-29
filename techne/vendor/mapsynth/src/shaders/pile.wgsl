// SPDX-License-Identifier: MPL-2.0
// Velvet, plush and the light on a rug. The twin of src/pile.rs, line for line; `pile_wgsl()` puts the list of piles in front.

struct PileStand { way: vec3f, tone: f32, height: f32 };

fn pile_field(q: vec3f, o: f32) -> vec3f {
    return vec3f(solid_noise(q + vec3f(o, 0.0, 0.0)), solid_noise(q + vec3f(0.0, o + 7.0, 0.0)), solid_noise(q + vec3f(0.0, 0.0, o + 13.0)));
}

fn pile_stand(c: Pile, p: vec3f, n: vec3f, brush: vec3f, seed: u32, px: f32) -> PileStand {
    let own = f32(seed & 1023u) * 0.713 * vec3f(1.0, 0.37, 1.7);
    let hand = pile_field(p * 8.0 + own, 1.0);
    let edge = solid_ss(-0.22, 0.26, solid_noise(p * 13.0 + hand * 0.45 + own));
    let push = hand * (1.5 * mix(0.35, 1.0, edge)) + pile_field(p * 41.0 + own, 3.0) * 0.45;
    var way = n + brush * c.lean + push * c.crush;
    var tone = 0.93 + 0.14 * solid_noise(p * 19.0 + own);
    var height = 0.0;
    let k = solid_keep(c.pitch * 2.2, px);
    if (k > 0.0) {
        let f = 1.0 / c.pitch;
        let t = solid_noise(p * (0.62 * f) + own);
        way += pile_field(p * (0.55 * f) + own, 5.0) * (0.40 * k);
        tone *= 1.0 + k * (0.42 * t - 0.02);
        height = 0.16 * k * min(c.high, 2.0 * c.pitch) * t;
    }
    let up = dot(way, n);
    if (up < 0.35) { way += n * (0.35 - up); }
    return PileStand(normalize(way), tone, height);
}

fn pile_width(c: Pile, way: vec3f, d: vec3f) -> f32 {
    let t = dot(way, d);
    return sqrt(max(1.0 - t * t * (1.0 - c.stray * c.stray), 1e-4));
}

// Share of the light from `l` sent to `v`, times the cosine of `l`: multiply by the light alone.
fn pile_glance(c: Pile, dye: vec3f, way: vec3f, n: vec3f, v: vec3f, l: vec3f) -> vec3f {
    let nv = max(dot(n, v), 0.02);
    let nl = dot(n, l);
    if (nl <= 0.0) { return vec3f(0.0); }
    let sv = pile_width(c, way, v);
    let sl = pile_width(c, way, l);
    let hv = v + l;
    let h = hv / sqrt(max(dot(hv, hv), 1e-20));
    let t = dot(way, h);
    let e2 = c.stray * c.stray;
    let q = 1.0 - t * t + t * t / e2;
    let d = 1.0 / (3.14159265 * c.stray * q * q);
    let f = c.gloss + (1.0 - c.gloss) * pow(1.0 - clamp(dot(v, h), 0.0, 1.0), 5.0);
    let share = nl / (nv * sl + nl * sv);
    let left = exp(-c.thick * (sl / nl + sv / nv) * 0.5);
    let mv = min(nv / sv, 1.0);
    let ml = min(nl / sl, 1.0);
    let r = clamp(dye, vec3f(0.0), vec3f(0.98));
    let g = (1.0 - r) / (1.0 + r);
    let a = 1.0 - g * g;
    let many = (1.0 + 2.0 * mv) / (1.0 + 2.0 * mv * g) * (1.0 + 2.0 * ml) / (1.0 + 2.0 * ml * g);
    let body = (1.0 - f) * a * many * (sl * sv / 11.6);
    return (f * d * 0.25 + body) * (share * (1.0 - left)) + r * (0.35 / 3.14159265 * nl * left);
}
