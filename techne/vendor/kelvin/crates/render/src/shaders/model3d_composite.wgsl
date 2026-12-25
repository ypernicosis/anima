struct Placement {
    rect: vec4<f32>,
    target_size: vec2<f32>,
    linear_out: u32,
    pad: u32,
};

@group(0) @binding(0) var<uniform> place: Placement;
@group(0) @binding(1) var picture: texture_2d<f32>;

@vertex
fn composite_vertex(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(vi & 1u), f32(vi >> 1u));
    let p = (place.rect.xy + corner * place.rect.zw) / place.target_size;
    return vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn composite_fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(picture));
    let px = clamp(vec2<i32>(floor(pos.xy - place.rect.xy)), vec2<i32>(0), size - 1);
    let c = textureLoad(picture, px, 0);
    if place.linear_out == 0u || c.a <= 0.0 {
        return c;
    }
    return vec4<f32>(to_linear(c.rgb / c.a) * c.a, c.a);
}
