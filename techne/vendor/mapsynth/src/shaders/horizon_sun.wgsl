// Reads light memory: sunlight 0..1 at a texel, for any sun, with no rays. The including
// shader declares `horizon: array<u32>` (binding of its choice) laid out as horizon_bake
// writes it. `azim` runs from +u towards +v, `sin_elev` is the sine of the sun's height over
// the surface, `soft` the width of the penumbra in sines (the real sun is about 0.009).
fn horizon_byte(texel: u32, words: u32, k: u32) -> f32 {
    return f32((horizon[texel * words + k / 4u] >> (8u * (k % 4u))) & 255u) / 255.0;
}

fn horizon_sun(texel: u32, dirs: u32, azim: f32, sin_elev: f32, soft: f32) -> f32 {
    let f = fract(azim / 6.283185307179586) * f32(dirs);
    let k = u32(f) % dirs;
    let words = dirs / 4u;
    let hz = mix(horizon_byte(texel, words, k), horizon_byte(texel, words, (k + 1u) % dirs), fract(f));
    return clamp((sin_elev - hz) / soft + 0.5, 0.0, 1.0);
}
