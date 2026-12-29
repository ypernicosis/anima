// Bakes light memory (see horizon.rs) for a rectangle of texels: the same march as the CPU
// `max_tan`, one invocation per texel, four azimuths packed in each u32.
struct Params {
    n: u32,        // side of the tile in texels
    dirs: u32,     // azimuths per texel, a multiple of 4
    texel: f32,    // metres per texel
    top: f32,      // highest height in the tile, metres
    x0: i32, y0: i32,   // first texel (may be negative: the tile wraps)
    w: u32, h: u32,     // rectangle size
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> height: array<f32>;
@group(0) @binding(2) var<storage, read_write> horizon: array<u32>;

fn wrap(v: i32) -> u32 {
    let n = i32(p.n);
    return u32(((v % n) + n) % n);
}

fn at(x: i32, y: i32) -> f32 { return height[wrap(y) * p.n + wrap(x)]; }

fn sample(x: f32, y: f32) -> f32 {
    let fx = floor(x);
    let fy = floor(y);
    let ix = i32(fx);
    let iy = i32(fy);
    let a = mix(at(ix, iy), at(ix + 1, iy), x - fx);
    let b = mix(at(ix, iy + 1), at(ix + 1, iy + 1), x - fx);
    return mix(a, b, y - fy);
}

fn horizon_sin(x: f32, y: f32, h0: f32, azim: f32) -> u32 {
    let d = vec2f(cos(azim), sin(azim));
    let head = p.top - h0;
    var best = 0.0;
    var t = 1.0;
    while (t < f32(p.n) && best * t * p.texel < head) {
        best = max(best, (sample(x + d.x * t, y + d.y * t) - h0) / (t * p.texel));
        t += select(t / 16.0, 1.0, t < 16.0);
    }
    return u32(best / sqrt(1.0 + best * best) * 255.0 + 0.5);
}

@compute @workgroup_size(8, 8)
fn bake(@builtin(global_invocation_id) id: vec3u) {
    if (id.x >= p.w || id.y >= p.h) { return; }
    let x = wrap(p.x0 + i32(id.x));
    let y = wrap(p.y0 + i32(id.y));
    let h0 = height[y * p.n + x];
    let words = p.dirs / 4u;
    for (var w = 0u; w < words; w++) {
        var word = 0u;
        for (var b = 0u; b < 4u; b++) {
            let azim = f32(w * 4u + b) / f32(p.dirs) * 6.283185307179586;
            word |= horizon_sin(f32(x), f32(y), h0, azim) << (8u * b);
        }
        horizon[(y * p.n + x) * words + w] = word;
    }
}
