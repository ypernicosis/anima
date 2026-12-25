struct Frame {
    view: mat4x4<f32>,
    projection: mat4x4<f32>,
    light0: vec4<f32>,
    light1: vec4<f32>,
    light2: vec4<f32>,
    background_top: vec4<f32>,
    background_bottom: vec4<f32>,
    viewport: vec4<f32>,
};

struct Draw {
    model: mat4x4<f32>,
    normal: mat3x3<f32>,
    ambient: vec4<f32>,
    diffuse: vec4<f32>,
    specular: vec4<f32>,
    emissive: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var circle: texture_2d<f32>;
@group(0) @binding(2) var circle_sampler: sampler;
@group(1) @binding(0) var<uniform> draw: Draw;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) front: vec4<f32>,
    @location(1) back: vec4<f32>,
    @location(2) uv: vec2<f32>,
};

fn light(n: vec3<f32>, l: vec3<f32>, material_ambient: vec3<f32>, material_diffuse: vec3<f32>, ambient: f32, diffuse: f32, specular: f32) -> vec3<f32> {
    let n_dot_l = dot(n, l);
    var color = material_ambient * ambient + max(n_dot_l, 0.0) * material_diffuse * diffuse;
    if (n_dot_l > 0.0) {
        let h = normalize(l + vec3<f32>(0.0, 0.0, 1.0));
        color += pow(max(dot(n, h), 0.0), draw.params.x) * draw.specular.rgb * specular;
    }
    return color;
}

fn lit_with(n: vec3<f32>, eye: vec3<f32>, ambient: vec3<f32>, diffuse: vec3<f32>, alpha: f32) -> vec4<f32> {
    var color = draw.emissive.rgb;
    color += light(n, normalize(frame.light0.xyz - eye), ambient, diffuse, 0.084, 0.3, 0.5);
    color += light(n, normalize(frame.light1.xyz), ambient, diffuse, 0.084, 0.7, 0.7);
    color += light(n, normalize(frame.light2.xyz), ambient, diffuse, 0.084, 0.7, 0.7);
    return vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), clamp(alpha, 0.0, 1.0));
}

fn lit(n: vec3<f32>, eye: vec3<f32>) -> vec4<f32> {
    return lit_with(n, eye, draw.ambient.rgb, draw.diffuse.rgb, draw.diffuse.a);
}

fn eye_normal(normal: vec3<f32>) -> vec3<f32> {
    return normalize((frame.view * vec4<f32>(draw.normal * normal, 0.0)).xyz);
}

@vertex
fn vs_main(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>) -> VsOut {
    let eye = frame.view * (draw.model * vec4<f32>(position, 1.0));
    let n = eye_normal(normal);
    var out: VsOut;
    out.clip = frame.projection * eye;
    out.front = lit(n, eye.xyz);
    out.back = lit(-n, eye.xyz);
    out.uv = uv;
    return out;
}

struct ModelOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_model(@location(0) position: vec3<f32>, @location(1) normal: vec4<f32>, @location(2) color: vec4<f32>) -> ModelOut {
    let eye = frame.view * (draw.model * vec4<f32>(position, 1.0));
    var out: ModelOut;
    out.clip = frame.projection * eye;
    if (draw.params.y > 1.5) {
        out.color = lit_with(eye_normal(normal.xyz), eye.xyz, draw.ambient.rgb, draw.diffuse.rgb, draw.diffuse.a);
    } else {
        out.color = lit_with(eye_normal(normal.xyz), eye.xyz, color.rgb, color.rgb, color.a * draw.params.w);
    }
    return out;
}

@fragment
fn fs_model(in: ModelOut) -> @location(0) vec4<f32> {
    return in.color;
}

fn clip_at_near(p: vec4<f32>, other: vec4<f32>) -> vec4<f32> {
    if (p.z >= 0.0) {
        return p;
    }
    return mix(p, other, p.z / (p.z - other.z));
}

@vertex
fn vs_line(@builtin(vertex_index) vi: u32, @location(0) start: vec3<f32>, @location(1) end: vec3<f32>, @location(2) color: vec4<f32>) -> ModelOut {
    let a_eye = frame.view * (draw.model * vec4<f32>(start, 1.0));
    let b_eye = frame.view * (draw.model * vec4<f32>(end, 1.0));
    let a0 = frame.projection * a_eye;
    let b0 = frame.projection * b_eye;
    var out: ModelOut;
    out.color = color;
    if (a0.z < 0.0 && b0.z < 0.0) {
        out.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
        return out;
    }
    let a = clip_at_near(a0, b0);
    let b = clip_at_near(b0, a0);
    let half_viewport = frame.viewport.xy * 0.5;
    var direction = b.xy / b.w * half_viewport - a.xy / a.w * half_viewport;
    if (length(direction) < 1e-6) {
        direction = vec2<f32>(1.0, 0.0);
    }
    let normal = normalize(vec2<f32>(-direction.y, direction.x)) * draw.params.z * 0.5;
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let corner = corners[vi];
    let at_end = corner.x > 0.5;
    let p = select(a, b, at_end);
    out.clip = vec4<f32>(p.xy + normal * corner.y / half_viewport * p.w, p.z, p.w);
    if (draw.params.y > 0.5) {
        out.color = lit_with(eye_normal(vec3<f32>(0.0, 0.0, 1.0)), select(a_eye, b_eye, at_end).xyz, color.rgb, color.rgb, color.a);
    }
    return out;
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    var color = in.front;
    if (draw.params.z > 0.5 && !front_facing) {
        color = in.back;
    }
    if (draw.params.y > 0.5) {
        let a = color.a * textureSample(circle, circle_sampler, in.uv).r;
        if (a <= 0.2) {
            discard;
        }
        color.a = a;
    }
    return color;
}

struct QuadOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_clear_depth(@builtin(vertex_index) vi: u32) -> QuadOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, 1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    );
    var out: QuadOut;
    out.clip = vec4<f32>(corners[vi], 1.0, 1.0);
    out.color = vec4<f32>(0.0);
    return out;
}

@vertex
fn vs_quad(@builtin(vertex_index) vi: u32) -> QuadOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, 1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    );
    let corner = corners[vi];
    var out: QuadOut;
    out.clip = vec4<f32>(corner, 0.0, 1.0);
    out.color = select(frame.background_bottom, frame.background_top, corner.y > 0.0);
    return out;
}

@fragment
fn fs_quad(in: QuadOut) -> @location(0) vec4<f32> {
    return in.color;
}
