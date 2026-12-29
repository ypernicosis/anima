// SPDX-License-Identifier: MPL-2.0
// Block compression of the three textures of trace_bake.wgsl on the graphics card: BC3 for colour
// and edge, BC5 for the normal, BC1 for the rest. End points are the corners of the box round the
// 16 texels, pulled in a little, which is quick and good enough for grain.
@group(0) @binding(0) var color: texture_2d<f32>;
@group(0) @binding(1) var normal: texture_2d<f32>;
@group(0) @binding(2) var rest: texture_2d<f32>;
struct Rows { wide: u32, color_at: u32, normal_at: u32, rest_at: u32 };
@group(0) @binding(3) var<uniform> rows: Rows;
@group(0) @binding(4) var<storage, read_write> blocks: array<u32>;

fn to_srgb(c: vec3f) -> vec3f {
    return select(1.055 * pow(max(c, vec3f(1e-5)), vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}

// Eight steps between the least and the most of 16 values.
fn one(v: array<f32, 16>) -> vec2u {
    var v2 = v;
    var lo = 1.0; var hi = 0.0;
    for (var i = 0; i < 16; i++) { lo = min(lo, v2[i]); hi = max(hi, v2[i]); }
    let a = u32(hi * 255.0 + 0.5); let b = u32(lo * 255.0 + 0.5);
    if (a <= b) { return vec2u(a | (b << 8u), 0u); }
    var bits = array<u32, 2>(a | (b << 8u), 0u);
    for (var i = 0; i < 16; i++) {
        let s = u32(clamp((f32(a) - v2[i] * 255.0) / f32(a - b) * 7.0 + 0.5, 0.0, 7.0));
        // 0 is the most, 1 the least, 2 to 7 between them
        let k = select(select(s + 1u, 1u, s == 7u), 0u, s == 0u);
        let at = 16u + u32(i) * 3u;
        bits[at >> 5u] |= k << (at & 31u);
        if ((at & 31u) > 29u) { bits[1] |= k >> (32u - (at & 31u)); }
    }
    return vec2u(bits[0], bits[1]);
}

fn five(c: vec3f) -> u32 {
    let q = vec3u(clamp(c, vec3f(0.0), vec3f(1.0)) * vec3f(31.0, 63.0, 31.0) + 0.5);
    return (q.x << 11u) | (q.y << 5u) | q.z;
}
fn back(c: u32) -> vec3f { return vec3f(f32(c >> 11u) / 31.0, f32((c >> 5u) & 63u) / 63.0, f32(c & 31u) / 31.0); }

// Four steps along a line through 16 colours.
fn three(v: array<vec3f, 16>) -> vec2u {
    var v2 = v;
    var mean = vec3f(0.0);
    for (var i = 0; i < 16; i++) { mean += v2[i] / 16.0; }
    // the line: from any start, a few turns towards the longest axis
    var xx = vec3f(0.0); var xy = vec3f(0.0);
    for (var i = 0; i < 16; i++) { let d = v2[i] - mean; xx += d * d; xy += d * d.yzx; }
    var dir = vec3f(0.6, 0.65, 0.5);
    for (var i = 0; i < 5; i++) {
        let n = vec3f(xx.x * dir.x + xy.x * dir.y + xy.z * dir.z, xy.x * dir.x + xx.y * dir.y + xy.y * dir.z, xy.z * dir.x + xy.y * dir.y + xx.z * dir.z);
        dir = n / max(length(n), 1e-9) + vec3f(1e-6);
    }
    var lo = 9.0; var hi = -9.0;
    for (var i = 0; i < 16; i++) { let t = dot(v2[i] - mean, dir); lo = min(lo, t); hi = max(hi, t); }
    let pull = (hi - lo) / 16.0;
    var a = five(mean + dir * (hi - pull)); var b = five(mean + dir * (lo + pull));
    if (a == b) { return vec2u(a | (b << 16u), 0u); }
    if (a < b) { let t = a; a = b; b = t; }
    let ca = back(a); let cb = back(b);
    let line = (cb - ca) / dot(cb - ca, cb - ca);
    var bits = 0u;
    for (var i = 0; i < 16; i++) {
        let s = u32(clamp(dot(v2[i] - ca, line) * 3.0 + 0.5, 0.0, 3.0));
        let k = array<u32, 4>(0u, 2u, 3u, 1u)[s];
        bits |= k << (u32(i) * 2u);
    }
    return vec2u(a | (b << 16u), bits);
}

@compute @workgroup_size(8, 8) fn squeeze(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(color);
    let n = max((size + 3u) / 4u, vec2u(1u));
    if (id.x >= n.x || id.y >= n.y) { return; }
    var c: array<vec3f, 16>; var r: array<vec3f, 16>;
    var e: array<f32, 16>; var x: array<f32, 16>; var y: array<f32, 16>;
    for (var i = 0u; i < 16u; i++) {
        let q = vec2i(min(id.xy * 4u + vec2u(i & 3u, i >> 2u), size - 1u));
        let s = textureLoad(color, q, 0);
        c[i] = to_srgb(s.rgb); e[i] = s.a;
        let m = textureLoad(normal, q, 0); x[i] = m.x; y[i] = m.y;
        r[i] = textureLoad(rest, q, 0).rgb;
    }
    let at = id.y * rows.wide + id.x * 4u;
    let ea = one(e); let ca = three(c); let nx = one(x); let ny = one(y); let ra = three(r);
    blocks[rows.color_at + at] = ea.x; blocks[rows.color_at + at + 1u] = ea.y;
    blocks[rows.color_at + at + 2u] = ca.x; blocks[rows.color_at + at + 3u] = ca.y;
    blocks[rows.normal_at + at] = nx.x; blocks[rows.normal_at + at + 1u] = nx.y;
    blocks[rows.normal_at + at + 2u] = ny.x; blocks[rows.normal_at + at + 3u] = ny.y;
    let half = id.y * rows.wide + id.x * 2u;
    blocks[rows.rest_at + half] = ra.x; blocks[rows.rest_at + half + 1u] = ra.y;
}
