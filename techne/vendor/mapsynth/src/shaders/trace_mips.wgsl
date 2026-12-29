// SPDX-License-Identifier: MPL-2.0
// Halves the three textures of trace_bake.wgsl, which comes before this. Works for scans as well.
@group(0) @binding(0) var from_color: texture_2d<f32>;
@group(0) @binding(1) var from_normal: texture_2d<f32>;
@group(0) @binding(2) var from_rest: texture_2d<f32>;

@fragment fn halve(v: Corner) -> Maps {
    let at = vec2i(v.at.xy) * 2;
    var c = vec4f(0.0); var slope = vec2f(0.0); var al = 0.0; var rest = vec4f(0.0);
    for (var k = 0; k < 4; k++) {
        let q = at + vec2i(k & 1, k >> 1u);
        c += textureLoad(from_color, q, 0) * 0.25;
        let r = textureLoad(from_rest, q, 0);
        rest += r * 0.25;
        let n = textureLoad(from_normal, q, 0).xy * 2.0 - 1.0;
        let s = -n / sqrt(max(1.0 - dot(n, n), 0.02));
        slope += s * 0.25;
        let a = r.x * r.x;
        al += (a * a + dot(s, s)) * 0.25;
    }
    al -= dot(slope, slope);
    let n = normalize(vec3f(-slope, 1.0));
    return Maps(c, n.xy * 0.5 + 0.5, vec4f(sqrt(sqrt(clamp(al, 0.0001, 1.0))), rest.yzw));
}
