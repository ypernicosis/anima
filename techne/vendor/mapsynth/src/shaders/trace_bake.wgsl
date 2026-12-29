// SPDX-License-Identifier: MPL-2.0
// Draws a tracing into three ordinary textures, and makes their smaller levels so that slopes which
// no longer fit become roughness.
//   0  colour, and in alpha the distance to the edge of a stone: 0.5 is the edge, 0 and 1 are 5 mm off
//   1  normal, right and down
//   2  roughness, openness, height in units of 2 cm

struct Maps { @location(0) color: vec4f, @location(1) normal: vec2f, @location(2) rest: vec4f };
struct Corner { @builtin(position) at: vec4f, @location(0) uv: vec2f };

@vertex fn whole(@builtin(vertex_index) i: u32) -> Corner {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Corner(vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

fn pack(c: vec3f, edge: f32, slope: vec2f, rough: f32, open: f32, height: f32) -> Maps {
    let n = normalize(vec3f(-slope, 1.0));
    return Maps(vec4f(c, clamp(0.5 + edge * 100.0, 0.0, 1.0)), n.xy * 0.5 + 0.5, vec4f(rough, open, height * 50.0, 1.0));
}

@fragment fn draw(v: Corner) -> Maps {
    let px = length(dpdx(v.uv)) * trace_info.size;
    // four looks to the texel
    var c = vec3f(0.0); var edge = 0.0; var slope = vec2f(0.0); var al = 0.0; var open = 0.0; var h = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2f(f32(k & 1), f32(k >> 1u)) * 0.5 - 0.25;
        let t = trace_look(v.uv * trace_info.size + o * px, px * 0.6);
        c += t.albedo * 0.25; edge += t.edge * 0.25; slope += t.slope * 0.25; open += t.open * 0.25; h += t.height * 0.25;
        let a = t.rough * t.rough;
        al += (a * a + dot(t.slope, t.slope)) * 0.25;
    }
    al -= dot(slope, slope);
    return pack(c, edge, slope, sqrt(sqrt(clamp(al, 0.0001, 1.0))), open, h);
}

// The grain a texture of the whole has no room for, as three small ones that repeat every TRACE_GRAIN
// metres (bound as the size): 0 the stones' colour, halved, and in alpha the bed's; 1 the stones'
// normal; 2 slope lost in the smaller levels, slope of the bed.
@fragment fn grain(v: Corner) -> Maps {
    let px = length(dpdx(v.uv)) * trace_info.size;
    let p = v.uv * trace_info.size;
    let s = trace_stone_grain(p, trace_info.spare.x, px);
    let b = trace_bed_grain(p, trace_info.spare.x, px);
    let n = normalize(vec3f(-s.slope, 1.0));
    // these crystals don't sit on those of the large texture, so they need more strength to be seen
    let stone = 0.5 + 0.65 * (s.color - 1.0);
    let bed = 0.5 + 0.60 * (dot(b.color, vec3f(0.2, 0.7, 0.1)) - 1.0);
    return Maps(vec4f(stone, bed), n.xy * 0.5 + 0.5, vec4f(0.0, b.slope * 0.5 + 0.5, 1.0));
}
