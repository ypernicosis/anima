struct Tile {
    world: vec4<f32>,
    full: vec4<f32>,
    tile: vec4<f32>,
};

@group(0) @binding(0) var<uniform> tile: Tile;

fn tile_clip(p: vec2<f32>) -> vec4<f32> {
    let px = vec2<f32>((p.x - tile.world.x) / tile.world.z * tile.full.x, (1.0 - (p.y - tile.world.y) / tile.world.w) * tile.full.y);
    let local = (px - tile.tile.xy) / tile.tile.zw;
    return vec4<f32>(local.x * 2.0 - 1.0, 1.0 - local.y * 2.0, 0.5, 1.0);
}

@vertex
fn vs_triangle(@location(0) p: vec2<f32>) -> @builtin(position) vec4<f32> {
    return tile_clip(p);
}

@fragment
fn fs_triangle_0() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 0.0, 0.0, 0.0);
}

@fragment
fn fs_triangle_1() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 1.0, 0.0, 0.0);
}

@fragment
fn fs_triangle_2() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 1.0, 0.0);
}

@fragment
fn fs_triangle_3() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}

struct ShapeOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec2<f32>,
    @location(1) a: vec2<f32>,
    @location(2) b: vec2<f32>,
    @location(3) radii: vec2<f32>,
};

@vertex
fn vs_shape(@builtin(vertex_index) vi: u32, @location(0) a: vec2<f32>, @location(1) b: vec2<f32>, @location(2) radii: vec2<f32>) -> ShapeOut {
    let texel = tile.world.z / tile.full.x;
    let reach = radii.x + 1.5 * texel;
    var axis = b - a;
    let length_ab = length(axis);
    if length_ab < 1e-9 {
        axis = vec2<f32>(1.0, 0.0);
    } else {
        axis = axis / length_ab;
    }
    let side = vec2<f32>(-axis.y, axis.x);
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    let c = corners[vi];
    let along = select(a - axis * reach, b + axis * reach, c.x > 0.0);
    let p = along + side * reach * c.y;
    var out: ShapeOut;
    out.clip = tile_clip(p);
    out.world = p;
    out.a = a;
    out.b = b;
    out.radii = radii;
    return out;
}

fn shape_coverage(in: ShapeOut) -> f32 {
    let texel = tile.world.z / tile.full.x;
    let pa = in.world - in.a;
    let ba = in.b - in.a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-12), 0.0, 1.0);
    let centre_distance = length(pa - ba * h);
    var d = centre_distance - in.radii.x;
    if in.radii.y > 0.0 {
        d = max(d, in.radii.y - centre_distance);
    }
    return clamp(0.5 - d / texel, 0.0, 1.0);
}

@fragment
fn fs_shape_0(in: ShapeOut) -> @location(0) vec4<f32> {
    return vec4<f32>(shape_coverage(in), 0.0, 0.0, 0.0);
}

@fragment
fn fs_shape_1(in: ShapeOut) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, shape_coverage(in), 0.0, 0.0);
}

@fragment
fn fs_shape_2(in: ShapeOut) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, shape_coverage(in), 0.0);
}

@fragment
fn fs_shape_3(in: ShapeOut) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, shape_coverage(in));
}
