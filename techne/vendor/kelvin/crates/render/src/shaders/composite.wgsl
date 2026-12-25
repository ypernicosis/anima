struct Placement {
    rect: vec4<f32>,
    target_size: vec2<f32>,
    linear_out: u32,
    layer_count: u32,
    background: vec4<f32>,
    mirror: u32,
    used: vec2<u32>,
    warp: vec4<f32>,
};

struct Tone {
    head: vec4<i32>,
    run: vec4<i32>,
    color: vec4<f32>,
    bright: vec4<f32>,
    paint: vec4<i32>,
};

override TWO_ARRAYS: bool = true;

const HIGHLIGHT_LIFT: f32 = 0.55;
const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
const HIGHLIGHT_SINK: f32 = 0.32;
const LIGHT_GROUND: f32 = 0.5;

@group(0) @binding(0) var<uniform> place: Placement;
@group(0) @binding(1) var<storage, read> tones: array<Tone>;
@group(0) @binding(2) var coverage: texture_2d_array<f32>;
@group(0) @binding(3) var paint: texture_2d_array<f32>;
@group(0) @binding(4) var lit: texture_2d_array<f32>;
@group(0) @binding(5) var more_coverage: texture_2d_array<f32>;

@vertex
fn composite_vertex(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(vi & 1u), f32(vi >> 1u));
    let p = (place.rect.xy + corner * place.rect.zw) / place.target_size;
    return vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

fn lane_of(texel: vec4<f32>, lane: i32) -> f32 {
    return select(select(texel.x, texel.y, lane == 1), select(texel.z, texel.w, lane == 3), lane >= 2);
}

fn coverage_of(px: vec2<i32>, slice: i32) -> vec4<f32> {
    if !TWO_ARRAYS || slice >= 0 {
        return textureLoad(coverage, px, slice, 0);
    }
    return textureLoad(more_coverage, px, -1 - slice, 0);
}

fn is_ground(rgb: vec3<f32>, alpha: f32) -> bool {
    return all(abs(rgb - place.background.rgb * alpha) < vec3<f32>(2.0 / 255.0));
}

fn over(under: vec3<f32>, tone: Tone, cover: vec2<f32>, px: vec2<i32>) -> vec3<f32> {
    if cover.x <= 0.0 {
        return under;
    }
    let paint_of = tone.paint;
    let color = tone.color;
    if paint_of.x >= 0 {
        let p = textureLoad(paint, px, paint_of.x, 0);
        let k = min(cover.x, 1.0) * color.a;
        var rgb = p.rgb;
        if paint_of.y != 0 {
            let lit = select(min(cover.y / cover.x, 1.0), 0.0, is_ground(rgb, p.a));
            let sinks = dot(place.background.rgb, LUMA) > LIGHT_GROUND;
            let bright = select(rgb + (vec3<f32>(p.a) - rgb) * HIGHLIGHT_LIFT, rgb * (1.0 - HIGHLIGHT_SINK), sinks);
            rgb = mix(rgb, bright, lit);
        }
        return under * (1.0 - p.a * k) + rgb * k;
    }
    let lit = select(min(cover.y / cover.x, 1.0), 0.0, is_ground(color.rgb, 1.0));
    let colour = mix(color.rgb, tone.bright.rgb, lit);
    let k = min(cover.x, 1.0) * color.a;
    if paint_of.w != 0 {
        return abs(colour * k - under);
    }
    return mix(under, colour, cover.x * color.a);
}

@fragment
fn composite_fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(place.used);
    var px = clamp(vec2<i32>(floor(pos.xy - place.rect.xy)), vec2<i32>(0), size - 1);
    if place.mirror != 0u {
        px.x = size.x - 1 - px.x;
    }
    var out = place.background.rgb;
    var group = vec2<f32>(0.0);
    var group_tone = 0u;
    var i = 0u;
    while i < place.layer_count {
        let run = tones[i].run;
        let texel = coverage_of(px, tones[i].head.x);
        let end = i + u32(run.x);
        if run.y != 0 && all(texel == vec4<f32>(0.0)) {
            i = end;
            continue;
        }
        for (; i < end; i += 1u) {
            let head = tones[i].head;
            var cover = vec2<f32>(lane_of(texel, head.y), 0.0);
            if head.w == 0 && cover.x <= 0.0 {
                continue;
            }
            if head.z >= 0 {
                cover.y = lane_of(textureLoad(lit, px, head.z / 4, 0), head.z % 4);
            }
            let tone = tones[i];
            if head.w == 0 {
                out = over(out, tone, cover, px);
                continue;
            }
            if head.w == 1 {
                group = vec2<f32>(group.x + cover.x * (1.0 - group.x), group.y + cover.y * (1.0 - group.y));
                group_tone = i;
            } else {
                group = group * (1.0 - cover.x);
            }
            if tone.paint.z != 0 {
                out = over(out, tones[group_tone], group, px);
                group = vec2<f32>(0.0);
            }
        }
    }
    if place.linear_out != 0u {
        out = to_linear(out);
    }
    return vec4<f32>(out, 1.0);
}
