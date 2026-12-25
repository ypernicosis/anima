struct Occlude {
    matrix: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> occlude: Occlude;

@vertex
fn vs_surface(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>) -> @builtin(position) vec4<f32> {
    return occlude.matrix * vec4<f32>(position, 1.0);
}

@vertex
fn vs_model(
    @location(0) position: vec3<f32>,
    @location(3) w0: vec4<f32>,
    @location(4) w1: vec4<f32>,
    @location(5) w2: vec4<f32>,
    @location(6) w3: vec4<f32>,
) -> @builtin(position) vec4<f32> {
    return occlude.matrix * (mat4x4<f32>(w0, w1, w2, w3) * vec4<f32>(position, 1.0));
}

@fragment
fn fs_cover() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 1.0, 0.0, 1.0);
}
