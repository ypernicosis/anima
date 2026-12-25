struct Placement {
    rect: vec4<f32>,
    target_size: vec2<f32>,
    linear_out: u32,
    layer_count: u32,
    background: vec4<f32>,
    mirror: u32,
    used: vec2<u32>,
    warp: vec4<f32>,
    overview_warp: vec4<f32>,
    overview_used: vec2<u32>,
    overview: u32,
};

@group(0) @binding(0) var<uniform> place: Placement;
@group(0) @binding(1) var board: texture_2d<f32>;
@group(0) @binding(2) var under: texture_2d<f32>;

@vertex
fn board_vertex(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(vi & 1u), f32(vi >> 1u));
    let p = (place.rect.xy + corner * place.rect.zw) / place.target_size;
    return vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

fn background() -> vec4<f32> {
    var c = place.background.rgb;
    if place.linear_out != 0u {
        c = to_linear(c);
    }
    return vec4<f32>(c, 1.0);
}

fn texel(px: vec2<i32>) -> vec4<f32> {
    if any(px < vec2<i32>(0)) || any(px >= vec2<i32>(place.used)) {
        return background();
    }
    return textureLoad(board, px, 0);
}

fn under_texel(px: vec2<i32>) -> vec4<f32> {
    if any(px < vec2<i32>(0)) || any(px >= vec2<i32>(place.overview_used)) {
        return background();
    }
    return textureLoad(under, px, 0);
}

fn under_sample(p: vec2<f32>) -> vec4<f32> {
    let q = p - 0.5;
    let i = vec2<i32>(floor(q));
    let f = q - floor(q);
    let top = mix(under_texel(i), under_texel(i + vec2<i32>(1, 0)), f.x);
    let bottom = mix(under_texel(i + vec2<i32>(0, 1)), under_texel(i + vec2<i32>(1, 1)), f.x);
    return mix(top, bottom, f.y);
}

@fragment
fn board_fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let local = pos.xy - place.rect.xy;
    let p = local * place.warp.x + place.warp.yz;
    let inside = all(p >= vec2<f32>(0.5)) && all(p <= vec2<f32>(place.used) - 0.5);
    if place.overview != 0u && !inside {
        return under_sample(local * place.overview_warp.x + place.overview_warp.yz);
    }
    if place.warp.w != 0.0 {
        return texel(vec2<i32>(floor(p)));
    }
    let q = p - 0.5;
    let i = vec2<i32>(floor(q));
    let f = q - floor(q);
    let top = mix(texel(i), texel(i + vec2<i32>(1, 0)), f.x);
    let bottom = mix(texel(i + vec2<i32>(0, 1)), texel(i + vec2<i32>(1, 1)), f.x);
    return mix(top, bottom, f.y);
}
