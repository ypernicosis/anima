// SPDX-License-Identifier: MPL-2.0
// Leather and vinyl. The twin of src/hide.rs, line for line; `hide_wgsl()` puts the list of hides in front.

struct HideSkin { tone: f32, height: f32, rough: f32 };

fn hide_fbm3(p: vec3f) -> f32 {
    return solid_noise(p) + 0.5 * solid_noise(p * 2.03 + vec3f(17.3, 5.1, 9.7)) + 0.25 * solid_noise(p * 4.11 + vec3f(3.7, 41.3, 23.9));
}

fn hide_skin(c: Hide, p: vec3f, seed: u32, px: f32, wear: f32) -> HideSkin {
    let own = f32(seed & 1023u) * 0.713 * vec3f(1.0, 0.37, 1.7);
    let cloud = hide_fbm3(p * 11.0 + own);
    var tone = 1.0 + 0.16 * c.cloud * cloud;
    var height = 0.0;
    let kw = solid_keep(0.004, px) * c.wrinkle;
    if (kw > 0.0) {
        let bend = solid_noise(p * 38.0 + own);
        let v = abs(solid_noise(p * 95.0 + vec3f(1.0, -1.0, 0.6) * (1.3 * bend) + own));
        let here = solid_ss(-0.10, 0.45, solid_noise(p * 17.0 + own));
        let w = kw * here * solid_ss(0.10, 0.0, v);
        height -= 0.00016 * w;
        tone *= 1.0 - 0.20 * w;
    }
    let k = solid_keep(c.pad * 1.6, px);
    if (k > 0.0) {
        let q0 = p * (1.0 / c.pad) + own;
        let q = q0 + 0.55 * vec3f(solid_noise(q0 * 0.45), solid_noise(q0 * 0.45 + vec3f(9.0, 0.0, 0.0)), solid_noise(q0 * 0.45 + vec3f(0.0, 9.0, 0.0)));
        let a = solid_grains(q);
        let b = solid_grains(q * 2.3 + vec3f(5.0, 1.0, 3.0));
        let crease = 1.0 - solid_ss(0.0, 0.34, a.x);
        let fine = 1.0 - solid_ss(0.0, 0.40, b.x);
        let d = 0.75 * crease + 0.30 * fine * (1.0 - crease) - 0.10 * a.y;
        height -= k * c.deep * d;
        tone *= 1.0 - k * (0.30 * crease + 0.08 * fine - 0.205);
    }
    let rough = c.rough + 0.10 * (1.0 - k) - 0.05 * cloud;
    return HideSkin(tone, height, clamp(mix(rough, 0.26, 0.7 * wear), 0.15, 0.9));
}
