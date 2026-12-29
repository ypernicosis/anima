// SPDX-License-Identifier: MPL-2.0
// Draws a `Tracing` (src/trace.rs). Needs five bindings, declared by whoever uses it:
//   trace_info: uniform TraceInfo
//   trace_stones: texture_2d<f32>   rgba32float, a row for each stone: 3 texels of facts, 16 of rays
//   trace_cells: texture_2d<u32>    rgba8uint, the up to four stones near each cell, 255 is none
//   trace_soft: texture_2d_array<f32>  rgba8unorm-srgb, layer 0 the stones, layer 1 the bed
//   trace_smooth: sampler           linear, repeating
// `p` is metres to the right and down from the corner, `px` the width of what is asked for.

struct TraceInfo {
    size: f32, cells: f32, bed_high: f32, bed_rough: f32,
    bed_turn: vec3f, stone_rugged: f32,
    bed_rugged: f32, mesh: f32, spare: vec2f,
};

struct Traced {
    albedo: vec3f, // linear
    edge: f32,     // metres to the edge of the stone, above 0 inside
    slope: vec2f,  // rise to the right and down
    rough: f32,    // perceptual, with every slope finer than px in it
    open: f32,     // share of the sky that reaches down
    height: f32,   // metres
};

fn tr_ss(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
// How much of something `w` wide is still seen when a pixel is `px` wide.
fn tr_keep(w: f32, px: f32) -> f32 { return tr_ss(1.0, 3.0, w / max(px, 1e-7)); }
fn tr_hash(c: vec2i, k: u32) -> u32 {
    var h = u32(c.x) * 0x8da6b343u + u32(c.y) * 0xd8163841u + k * 0xcb1ab31fu;
    h ^= h >> 15u; h *= 0x2c1b3c6du; h ^= h >> 12u; h *= 0x297a2d39u;
    return h ^ (h >> 15u);
}
fn tr_two(h: u32) -> vec2f { return vec2f(f32(h & 0xffffu), f32(h >> 16u)) / 65535.0; }

// Gradient noise of unit spread and its slope: x value, yz slope.
fn tr_round(c: vec2i, n: i32) -> vec2i { return c + n * (vec2i(c < vec2i(0)) - vec2i(c >= vec2i(n))); }

// A grid of cells about `wide` metres wide that meets itself where the surface repeats: place in
// cells, cells in all.
fn tr_grid(p: vec2f, wide: f32) -> vec3f {
    let n = round(trace_info.size / wide);
    return vec3f(fract(p / trace_info.size) * n, n);
}

fn tr_push(g: vec3f, by: vec2f) -> vec3f { return vec3f(g.xy + by, g.z); }

fn tr_noise(at: vec3f, k: u32) -> vec3f {
    let i = floor(at.xy);
    let f = at.xy - i;
    let c = vec2i(i); let n1 = i32(at.z);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let v = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    let ga = tr_two(tr_hash(tr_round(c, n1), k)) * 2.0 - 1.0;
    let gb = tr_two(tr_hash(tr_round(c + vec2i(1, 0), n1), k)) * 2.0 - 1.0;
    let gc = tr_two(tr_hash(tr_round(c + vec2i(0, 1), n1), k)) * 2.0 - 1.0;
    let gd = tr_two(tr_hash(tr_round(c + vec2i(1, 1), n1), k)) * 2.0 - 1.0;
    let a = dot(ga, f);
    let b = dot(gb, f - vec2f(1.0, 0.0));
    let d = dot(gc, f - vec2f(0.0, 1.0));
    let e = dot(gd, f - vec2f(1.0, 1.0));
    let n = a + u.x * (b - a) + u.y * (d - a) + u.x * u.y * (a - b - d + e);
    let g = ga + u.x * (gb - ga) + u.y * (gc - ga) + u.x * u.y * (ga - gb - gc + gd)
        + v * (u.yx * (a - b - d + e) + vec2f(b, d) - a);
    return 3.6 * vec3f(n, g);
}

// Crystals grown into each other: x tone of unit spread, y how far inside a crystal (0 to 1),
// zw towards its middle.
fn tr_crystals(g: vec3f, k: u32) -> vec4f {
    let i = floor(g.xy);
    let f = g.xy - i;
    var a = 9.0; var b = 9.0; var tone = 0.0; var to = vec2f(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let h = tr_hash(tr_round(vec2i(i) + vec2i(x, y), i32(g.z)), k);
            let q = vec2f(f32(x), f32(y)) + tr_two(h) * 0.9 + 0.05 - f;
            let d = dot(q, q);
            if (d < a) { b = a; a = d; to = q; tone = f32((h >> 7u) & 255u) / 255.0; } else if (d < b) { b = d; }
        }
    }
    let inside = clamp((sqrt(b) - sqrt(a)) * 2.2, 0.0, 1.0);
    return vec4f((tone - 0.5) * 3.46, inside, to);
}

// What the grain adds between two pixel widths: everything finer than `coarse` that a pixel of
// `fine` still sees. `tone` in spreads of the grain's colour.
struct Grain { tone: f32, tint: vec2f, slope: vec2f };

fn tr_granite(p: vec2f, share: f32, coarse: f32, fine: f32) -> Grain {
    var g = Grain(0.0, vec2f(0.0), vec2f(0.0));
    let rest = sqrt(max(1.0 - share * share, 0.0));
    // clouds of one mineral or the other
    var k = tr_keep(0.0045, fine) - tr_keep(0.0045, coarse);
    if (k > 0.002) {
        let n = tr_noise(tr_grid(p, 0.0048), 11u);
        let m = tr_noise(tr_grid(p, 0.0027), 12u);
        g.tone += k * share * (0.95 * n.x + 1.35 * m.x);
        g.tint += k * 0.5 * vec2f(n.x, m.x);
    }
    // crystals, ragged and of all sizes: noise bent by noise, light ones rare and strong
    k = tr_keep(0.0018, fine) - tr_keep(0.0018, coarse);
    if (k > 0.002) {
        let w = tr_noise(tr_grid(p, 0.0021), 13u);
        let n = tr_noise(tr_push(tr_grid(p, 0.00135), 0.16 * w.yz), 14u);
        let m = tr_noise(tr_push(tr_grid(p, 0.0008), 0.10 * n.yz), 18u);
        let t = n.x + 0.60 * m.x;
        g.tone += k * rest * (1.05 * t + 0.10 * (t * t - 1.0) + 0.20 * w.x);
        g.tint += k * vec2f(0.8 * w.x + 0.4 * m.x, 0.8 * n.x - 0.4 * m.x);
        g.slope += k * 0.009 * (n.yz + 0.8 * m.yz);
    }
    // up close they part along clean borders, and each reflects at its own angle
    k = tr_keep(0.0007, fine) - tr_keep(0.0007, coarse);
    if (k > 0.002) {
        let w = tr_noise(tr_grid(p, 0.0009), 19u);
        let v = tr_noise(tr_grid(p, 0.00028), 20u);
        let c = tr_crystals(tr_push(tr_grid(p, 0.00062), 0.20 * w.yz + 0.075 * v.yz), 15u);
        let soft = 0.15 + 0.85 * tr_ss(0.0, 0.5, c.y);
        let turn = vec2f(fract(c.x * 3.17) * 2.0 - 1.0, fract(c.x * 7.31) * 2.0 - 1.0);
        // mica: small, dark and shiny
        let speck = select(0.0, -1.2, c.x > 1.50);
        g.tone += k * rest * (0.62 * c.x * soft + speck * soft + 0.22 * v.x);
        g.tint += k * 0.75 * turn * soft;
        g.slope += k * 0.018 * turn + k * 0.012 * v.yz;
    }
    k = tr_keep(0.00016, fine) - tr_keep(0.00016, coarse);
    if (k > 0.002) {
        let w = tr_noise(tr_grid(p, 0.00021), 26u);
        let n = tr_noise(tr_push(tr_grid(p, 0.00013), 0.2 * w.yz), 16u);
        g.tone += k * rest * (0.28 * n.x + 0.16 * w.x);
        g.tint += k * 0.3 * vec2f(w.x, n.x);
        g.slope += k * 0.018 * n.yz;
    }
    k = tr_keep(0.00004, fine) - tr_keep(0.00004, coarse);
    if (k > 0.002) {
        let n = tr_noise(tr_grid(p, 0.00004), 17u);
        g.tone += k * rest * 0.14 * n.x;
        g.slope += k * 0.014 * n.yz;
    }
    return g;
}

// Round grains lying in the bed, the taller one on top: x tone, y height 0 to 1, zw its slope.
fn tr_pebbles(at: vec3f, k: u32, crowd: f32) -> vec4f {
    let i = floor(at.xy);
    let f = at.xy - i;
    var best = vec4f(0.0, 0.0, 0.0, 0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = tr_round(vec2i(i) + vec2i(x, y), i32(at.z));
            let h = tr_hash(c, k);
            let g = tr_hash(c, k + 40u);
            if (f32(g & 1023u) > crowd * 1023.0) { continue; }
            let q = vec2f(f32(x), f32(y)) + tr_two(h) - f;
            // longer than wide, each turned its own way
            let a = f32((g >> 10u) & 255u) * 0.0246;
            let d = vec2f(cos(a), sin(a));
            let l = vec2f(dot(q, d), 1.45 * dot(q, vec2f(-d.y, d.x)));
            let r = 0.40 + 0.42 * f32((g >> 18u) & 255u) / 255.0;
            let e = 1.0 - dot(l, l) / (r * r);
            if (e <= 0.0) { continue; }
            let z = sqrt(e) * r;
            if (z > best.y) {
                let s = (l.x * d + 1.45 * l.y * vec2f(-d.y, d.x)) / (r * max(sqrt(e), 0.35));
                best = vec4f((f32((h >> 9u) & 255u) / 255.0 - 0.5) * 3.46, z, s);
            }
        }
    }
    return best;
}

// Every size is even on average, so the bed keeps its brightness from any distance.
fn tr_sand(p: vec2f, coarse: f32, fine: f32) -> Grain {
    var g = Grain(0.0, vec2f(0.0), vec2f(0.0));
    var k = tr_keep(0.0050, fine) - tr_keep(0.0050, coarse);
    if (k > 0.002) {
        let n = tr_noise(tr_grid(p, 0.0060), 21u);
        let m = tr_noise(tr_grid(p, 0.0024), 27u);
        g.tone += k * (0.30 * n.x + 0.45 * m.x);
        g.tint += k * 0.5 * vec2f(n.x, m.x);
        g.slope += k * (0.045 * n.yz + 0.045 * m.yz);
    }
    // here and there a small stone
    k = tr_keep(0.0036, fine) - tr_keep(0.0036, coarse);
    if (k > 0.002) {
        let c = tr_pebbles(tr_grid(p, 0.0043), 28u, 0.09);
        if (c.y > 0.0) {
            g.tone += k * (1.0 + 0.9 * c.x);
            g.tint += k * vec2f(1.2 * c.x, -0.7);
            g.slope += k * 0.24 * c.zw;
        }
    }
    k = tr_keep(0.0012, fine) - tr_keep(0.0012, coarse);
    if (k > 0.002) {
        let c = tr_pebbles(tr_grid(p, 0.0013), 22u, 0.55);
        let m = tr_noise(tr_grid(p, 0.0010), 29u);
        g.tone += k * (select(-0.30, 0.85 * c.x + 0.45, c.y > 0.0) + 0.40 * m.x);
        g.tint += k * vec2f(0.7 * m.x, 0.5 * c.x);
        g.slope += k * (0.045 * c.zw + 0.010 * m.yz);
    }
    k = tr_keep(0.0005, fine) - tr_keep(0.0005, coarse);
    if (k > 0.002) {
        let c = tr_pebbles(tr_grid(p, 0.00052), 23u, 0.85);
        g.tone += k * select(-0.55, 0.90 * c.x + 0.40, c.y > 0.0);
        g.tint += k * 0.5 * vec2f(c.x, fract(c.x * 5.3) * 2.0 - 1.0);
        g.slope += k * 0.045 * c.zw;
    }
    k = tr_keep(0.00018, fine) - tr_keep(0.00018, coarse);
    if (k > 0.002) {
        let c = tr_pebbles(tr_grid(p, 0.00018), 24u, 0.9);
        g.tone += k * select(-0.36, 0.65 * c.x + 0.24, c.y > 0.0);
        g.tint += k * 0.3 * vec2f(c.x, fract(c.x * 5.3) * 2.0 - 1.0);
        g.slope += k * 0.045 * c.zw;
    }
    k = tr_keep(0.00005, fine) - tr_keep(0.00005, coarse);
    if (k > 0.002) {
        let n = tr_noise(tr_grid(p, 0.00005), 25u);
        g.tone += k * 0.22 * n.x;
        g.slope += k * 0.035 * n.yz;
    }
    return g;
}

// Minerals differ in more than light and dark: x towards pink or green, y towards cream or blue.
fn tr_tint(t: vec2f) -> vec3f {
    return 1.0 + t.x * vec3f(0.052, -0.030, 0.018) + t.y * vec3f(0.030, 0.016, -0.075);
}

// Share of the fine relief that a pixel of `px` no longer sees.
fn tr_lost(px: f32) -> f32 {
    return 1.0 - 0.25 * (tr_keep(0.0042, px) + tr_keep(0.0019, px) + tr_keep(0.0006, px) + tr_keep(0.00016, px));
}

struct Edge { away: f32, out: vec2f, row: i32, mid: vec2f };

// Metres inside the outline of the nearest stone (below 0 outside), and the way out of it.
fn tr_edge(p: vec2f) -> Edge {
    let n = trace_info.cells;
    let c = vec2i(floor(fract(p / trace_info.size) * n));
    let near = textureLoad(trace_cells, c, 0);
    var best = Edge(-0.02, vec2f(0.0), -1, vec2f(0.0));
    for (var k = 0; k < 4; k++) {
        let row = i32(near[k]);
        if (row == 255) { break; }
        let a = textureLoad(trace_stones, vec2i(0, row), 0);
        var d = p - a.xy;
        d -= round(d / trace_info.size) * trace_info.size;
        let r = max(length(d), 1e-6);
        let u = d / r;
        let m = abs(d.x) + abs(d.y) + 1e-9;
        let q = d.y / m;
        let t = select(2.0 - q, select(q + 4.0, q, q >= 0.0), d.x >= 0.0) * 16.0;
        let i = i32(floor(t));
        let ray0 = textureLoad(trace_stones, vec2i(3 + ((i & 63) >> 2u), row), 0)[i & 3];
        let j = i + 1;
        let ray1 = textureLoad(trace_stones, vec2i(3 + ((j & 63) >> 2u), row), 0)[j & 3];
        let ray = mix(ray0, ray1, t - floor(t));
        // how the ray grows with the angle
        let w = abs(u.x) + abs(u.y);
        let turn = (ray1 - ray0) * 16.0 / (w * w);
        let e = turn / ray;
        let l = 1.0 / sqrt(1.0 + e * e);
        let s = (ray - r) * l;
        if (s > best.away) { best = Edge(s, (u - e * vec2f(-u.y, u.x)) * l, row, d); }
    }
    return best;
}

// A chipped edge instead of a drawn one.
fn tr_chip(e: Edge, p: vec2f, px: f32) -> f32 {
    if (abs(e.away) > 0.004) { return e.away; }
    return e.away + 0.00050 * tr_keep(0.006, px) * tr_noise(tr_grid(p, 0.0055), 31u).x
        + 0.00022 * tr_keep(0.0016, px) * tr_noise(tr_grid(p, 0.0015), 32u).x
        + 0.00006 * tr_keep(0.0004, px) * tr_noise(tr_grid(p, 0.0004), 33u).x;
}

fn tr_mesh(p: vec2f, layer: i32, px: f32) -> vec4f {
    let lod = log2(max(px * trace_info.mesh / trace_info.size, 1.0));
    return textureSampleLevel(trace_soft, trace_smooth, p / trace_info.size, layer, lod);
}

// Only the shape, for marching a ray through it.
fn trace_height(p: vec2f) -> f32 {
    let e = tr_edge(p);
    let bed = tr_mesh(p, 1, 0.0).w * trace_info.bed_high;
    if (e.row < 0) { return bed; }
    let a = textureLoad(trace_stones, vec2i(0, e.row), 0);
    let b = textureLoad(trace_stones, vec2i(1, e.row), 0);
    let q = 1.0 - clamp(e.away / 0.009, 0.0, 1.0);
    return mix(bed, max(a.z + dot(b.xy, e.mid) - a.w * q * q, bed), tr_ss(-0.0012, 0.0024, e.away));
}

fn trace_look(p: vec2f, px: f32) -> Traced {
    var o: Traced;
    let e = tr_edge(p);
    let s = tr_chip(e, p, px);
    let bed = tr_mesh(p, 1, px);
    let bed_h = bed.w * trace_info.bed_high;
    let on = clamp(s / max(px, 1e-7) + 0.5, 0.0, 1.0);
    var h = bed_h; var c = vec3f(0.0); var slope = vec2f(0.0); var rough = 0.0; var rug = 0.0;
    let lost = tr_lost(px);
    if (on < 1.0) {
        let g = tr_sand(p, 1.0, px);
        // sand is rubbed off the stones into the joint: damp and dark right at the edge
        let deep = tr_ss(-0.0045, 0.0, s);
        c = max(bed.xyz * tr_tint(g.tint) + trace_info.bed_turn * g.tone * (0.35 + 3.5 * bed.y), bed.xyz * 0.12) * (1.0 - 0.28 * deep);
        slope = g.slope;
        rough = trace_info.bed_rough;
        rug = trace_info.bed_rugged * lost;
    }
    if (on > 0.0 && e.row >= 0) {
        let a = textureLoad(trace_stones, vec2i(0, e.row), 0);
        let b = textureLoad(trace_stones, vec2i(1, e.row), 0);
        let t = textureLoad(trace_stones, vec2i(2, e.row), 0);
        let g = tr_granite(p, b.z, 1.0, px);
        let face = tr_mesh(p, 0, px).xyz;
        let q = 1.0 - clamp(s / 0.009, 0.0, 1.0);
        // the rim keeps dirt
        let rim = 1.0 - 0.22 * tr_ss(0.0026, 0.0, s);
        c = mix(c, max(face * tr_tint(g.tint) + t.xyz * g.tone, face * 0.15) * rim, on);
        let side = tr_ss(-0.0012, 0.0024, s);
        h = mix(bed_h, max(a.z + dot(b.xy, e.mid) - a.w * q * q, bed_h), side);
        let wall = 6.0 * clamp((s + 0.0012) / 0.0036, 0.0, 1.0) * (1.0 - clamp((s + 0.0012) / 0.0036, 0.0, 1.0)) / 0.0036;
        let down = (2.0 * a.w * q / 0.009 + wall * max(a.z - bed_h, 0.0)) * tr_keep(0.008, px);
        slope = mix(slope, b.xy + g.slope - e.out * min(down, 3.0), on);
        rough = mix(rough, b.w - 0.03 * clamp(g.tone, -1.0, 1.0), on);
        rug = mix(rug, trace_info.stone_rugged * lost, on);
    }
    o.albedo = clamp(c, vec3f(0.004), vec3f(0.95));
    o.edge = s;
    o.slope = slope;
    let al = rough * rough;
    o.rough = sqrt(sqrt(clamp(al * al + rug, 0.0001, 1.0)));
    o.open = mix(0.52 + 0.48 * tr_ss(0.0, 0.010, -s), 0.80 + 0.20 * tr_ss(-0.001, 0.005, s), on);
    o.height = h;
    return o;
}

// What a finished texture whose texels are `coarse` wide has no room for, down to `fine`: a factor for
// the colour, and slope to add.
struct Extra { color: vec3f, slope: vec2f };

fn trace_stone_grain(p: vec2f, coarse: f32, fine: f32) -> Extra {
    let g = tr_granite(p, 0.39, coarse, fine);
    return Extra(max(tr_tint(g.tint) + 0.22 * g.tone, vec3f(0.15)), g.slope);
}
fn trace_bed_grain(p: vec2f, coarse: f32, fine: f32) -> Extra {
    let g = tr_sand(p, coarse, fine);
    return Extra(max(tr_tint(g.tint) + 0.30 * g.tone, vec3f(0.15)), g.slope);
}

// Both, worked out here and now. `edge` is what the finished texture says.
fn trace_extra(p: vec2f, px: f32, texel: f32, edge: f32) -> Extra {
    let on = clamp(edge / max(px, 1e-7) + 0.5, 0.0, 1.0);
    var o = Extra(vec3f(0.0), vec2f(0.0));
    if (on > 0.0) { let g = trace_stone_grain(p, texel, px); o.color = g.color * on; o.slope = g.slope * on; }
    if (on < 1.0) { let g = trace_bed_grain(p, texel, px); o.color += g.color * (1.0 - on); o.slope += g.slope * (1.0 - on); }
    return o;
}

// The same out of the three grain textures (`Press::grain`), sampled at p / TRACE_GRAIN. Much quicker.
const TRACE_GRAIN: f32 = 0.1;
fn trace_grain(color: vec4f, normal: vec2f, rest: vec4f, px: f32, edge: f32) -> Extra {
    let on = clamp(edge / max(px, 1e-7) + 0.5, 0.0, 1.0);
    let n = normal * 2.0 - 1.0;
    let stone = Extra(color.rgb * 2.0, -n / sqrt(max(1.0 - dot(n, n), 0.02)));
    // the bed goes by light and dark alone
    let bed = Extra(vec3f(color.a * 2.0), rest.yz * 2.0 - 1.0);
    return Extra(mix(bed.color, stone.color, on), mix(bed.slope, stone.slope, on));
}
