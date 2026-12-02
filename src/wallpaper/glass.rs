//! The Liquid Glass material, in a GLSL fragment shader.
//!
//! The optics follow `rust-glass`'s `glass.wgsl` (MasterKPG, Apache-2.0 OR
//! MIT): a flat face that curves down to the outline, a quarter-circle bevel
//! profile that bends the backdrop inwards in pixels, chromatic dispersion
//! that flips on the side facing away from the light, a dark line and a
//! Gaussian specular rim, and a brightness range that keeps the scene legible.
//!
//! Adapted to Ateliet: one rounded/squircle pane per egui paint callback, the
//! pre-blurred wallpaper as the face texture and the sharp wallpaper as the
//! lens texture. The light follows the pointer, so the rim responds as the
//! glass is crossed.

use eframe::egui::{self, Color32, Rect, Vec2};
use eframe::glow::HasContext;
use eframe::{egui_glow, glow};
use super::liquid;
use std::sync::{Arc, Mutex};
/// Optical parameters of one pane, in points. Values follow the CLEAR/REGULAR
/// presets of rust-glass, tuned for a full-window wallpaper.
#[derive(Clone, Copy, Debug)]
pub struct Material {
    pub refract: f32,
    pub depth: f32,
    pub outer: f32,
    pub outer_depth: f32,
    pub dispersion: f32,
    pub saturation: f32,
    pub light_range: (f32, f32),
    pub dark_range: (f32, f32),
    pub rim: f32,
    pub rim_width: f32,
    pub rim_base: f32,
    pub dark_edge: f32,
    pub light_spill: f32,
    pub inner_glow: f32,
    pub inner_shadow: f32,
    /// Outward bend in a wide zone further in, like the raised shoulder of a
    /// drop of liquid, and its width.
    pub pinch: f32,
    pub pinch_width: f32,
    /// 0 bends equally in all directions; 1 only sideways.
    pub sideways: f32,
    /// Extra separation of colours in the corners.
    pub corner_dispersion: f32,
    /// Magnification of the backdrop (1 shows it at its real size).
    pub magnify: f32,
}

impl Material {
    /// The large page over a scene: clear enough to keep the wallpaper, with a
    /// deep lens and a bright, thin rim.
    pub const PANEL: Material = Material {
        refract: 30.0,
        depth: 22.0,
        outer: 4.0,
        outer_depth: 4.0,
        dispersion: 0.18,
        saturation: 1.35,
        light_range: (0.45, 1.0),
        dark_range: (0.04, 0.86),
        rim: 1.05,
        rim_width: 1.0,
        rim_base: 0.42,
        dark_edge: 0.34,
        light_spill: 0.20,
        inner_glow: 0.18,
        inner_shadow: 0.07,
        pinch: 0.0,
        pinch_width: 24.0,
        sideways: 0.0,
        corner_dispersion: 0.0,
        magnify: 1.0,
    };

    /// Bars and the ribbon: thinner glass, closer to rust-glass's REGULAR.
    pub const BAR: Material = Material {
        refract: 17.0,
        depth: 13.0,
        outer: 3.0,
        outer_depth: 4.0,
        dispersion: 0.12,
        saturation: 1.22,
        light_range: (0.40, 1.0),
        dark_range: (0.05, 0.78),
        rim: 0.75,
        rim_width: 0.8,
        rim_base: 0.34,
        dark_edge: 0.22,
        light_spill: 0.16,
        inner_glow: 0.16,
        inner_shadow: 0.05,
        pinch: 0.0,
        pinch_width: 18.0,
        sideways: 0.0,
        corner_dispersion: 0.0,
        magnify: 1.0,
    };

    pub fn scaled(self, k: f32) -> Self {
        let k = k.clamp(0.0, 1.8);
        Self {
            refract: self.refract * k,
            depth: self.depth * k,
            outer: self.outer * k,
            outer_depth: self.outer_depth * k,
            rim_width: self.rim_width * k.max(1.0).sqrt(),
            pinch: self.pinch * k,
            pinch_width: self.pinch_width * k,
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Args {
    /// Pane size in points.
    pub size: Vec2,
    /// Squircle corner radius (already expanded by 1.35) and exponent.
    pub radius: f32,
    pub power: f32,
    pub material: Material,
    pub tint: Color32,
    pub veil: f32,
    pub detail: f32,
    pub dim: f32,
    pub dark: bool,
    pub pointer: Vec2,
    pub time: f32,
    /// How far the left and right edges dissolve into the backdrop, in points.
    pub feather: f32,
    /// The frost radius of the material, in points.
    pub frost: f32,
    /// The pane inside the captured callback rectangle, in points from its
    /// top-left (used by the liquid-rust path).
    pub pane: [f32; 4],
    /// Whether to render through liquid-rust.
    pub capture: bool,
}

pub struct Glass {
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    u: Uniforms,
    /// The pane's backdrop, copied from the framebuffer and blurred by its
    /// mip chain. Reused between panes (callbacks paint one at a time).
    capture: Mutex<Option<CaptureTex>>,
    /// The real liquid-rust renderer, when wgpu is available.
    liquid: Option<Mutex<liquid::Liquid>>,
    /// Uploads the liquid-rust output back to OpenGL.
    blit: Option<Blit>,
    out: Mutex<Option<(glow::Texture, i32, i32)>>,
    /// Content hash of the last liquid-rust composite.
    liquid_hash: Mutex<Option<u64>>,
    /// When the last liquid-rust composite was made.
    liquid_at: Mutex<Option<std::time::Instant>>,
}

struct CaptureTex {
    tex: glow::Texture,
    w: i32,
    h: i32,
}

struct Uniforms {
    size: Option<glow::UniformLocation>,
    radius: Option<glow::UniformLocation>,
    power: Option<glow::UniformLocation>,
    refract: Option<glow::UniformLocation>,
    depth: Option<glow::UniformLocation>,
    outer: Option<glow::UniformLocation>,
    outer_depth: Option<glow::UniformLocation>,
    dispersion: Option<glow::UniformLocation>,
    saturation: Option<glow::UniformLocation>,
    range: Option<glow::UniformLocation>,
    rim: Option<glow::UniformLocation>,
    rim_width: Option<glow::UniformLocation>,
    rim_base: Option<glow::UniformLocation>,
    dark_edge: Option<glow::UniformLocation>,
    light_spill: Option<glow::UniformLocation>,
    inner_glow: Option<glow::UniformLocation>,
    inner_shadow: Option<glow::UniformLocation>,
    pinch: Option<glow::UniformLocation>,
    pinch_width: Option<glow::UniformLocation>,
    sideways: Option<glow::UniformLocation>,
    corner_dispersion: Option<glow::UniformLocation>,
    magnify: Option<glow::UniformLocation>,
    feather: Option<glow::UniformLocation>,
    capture: Option<glow::UniformLocation>,
    cap_min: Option<glow::UniformLocation>,
    cap_size: Option<glow::UniformLocation>,
    ppp: Option<glow::UniformLocation>,
    blur_px: Option<glow::UniformLocation>,
    tint: Option<glow::UniformLocation>,
    veil: Option<glow::UniformLocation>,
    detail: Option<glow::UniformLocation>,
    dim: Option<glow::UniformLocation>,
    dark: Option<glow::UniformLocation>,
    pointer: Option<glow::UniformLocation>,
    time: Option<glow::UniformLocation>,
}

const VERTEX: &str = r#"#version 150
in vec2 a_pos;
out vec2 v_uv;
void main() {
    v_uv = vec2(a_pos.x * 0.5 + 0.5, 0.5 - a_pos.y * 0.5);
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
"#;

const FRAGMENT: &str = r#"#version 150
in vec2 v_uv;
out vec4 out_color;

uniform sampler2D u_blur;
uniform sampler2D u_lens;
uniform sampler2D u_sharp;
uniform vec4 u_uv;
uniform vec2 u_display;
uniform vec2 u_size;
uniform float u_radius;
uniform float u_power;
uniform float u_refract;
uniform float u_depth;
uniform float u_outer;
uniform float u_outer_depth;
uniform float u_dispersion;
uniform float u_saturation;
uniform vec2 u_range;
uniform float u_rim;
uniform float u_rim_width;
uniform float u_rim_base;
uniform float u_dark_edge;
uniform float u_light_spill;
uniform float u_inner_glow;
uniform float u_inner_shadow;
uniform vec3 u_tint;
uniform float u_veil;
uniform float u_detail;
uniform float u_dim;
uniform float u_dark;
uniform vec2 u_pointer;
uniform float u_time;
uniform float u_feather;
uniform float u_pinch;
uniform float u_pinch_width;
uniform float u_sideways;
uniform float u_corner_disp;
uniform float u_magnify;
uniform sampler2D u_capture;
uniform vec2 u_cap_min;
uniform vec2 u_cap_size;
uniform float u_ppp;
uniform float u_blur_px;

// Signed distance and outward normal of a squircle (a superellipse corner;
// Apple's continuous corners are 2.83, a plain circle is 2.0). From
// rust-glass's common.wgsl.
vec3 sdSquircle(vec2 p, vec2 halfSize, float r_in, float n) {
    float r = max(min(r_in, min(halfSize.x, halfSize.y)), 0.001);
    vec2 s = sign(p);
    vec2 q = abs(p) - (halfSize - vec2(r));
    if (q.x > 0.0 && q.y > 0.0) {
        vec2 u = q / r;
        float l = pow(pow(u.x, n) + pow(u.y, n), 1.0 / n);
        float k = pow(l, 1.0 - n);
        vec2 g = vec2(pow(u.x, n - 1.0), pow(u.y, n - 1.0)) * k / r;
        float gl = max(length(g), 1e-5);
        return vec3((l - 1.0) / gl, s * g / gl);
    }
    vec2 e = q - vec2(r);
    if (e.x > e.y) return vec3(e.x, s.x, 0.0);
    return vec3(e.y, 0.0, s.y);
}

// Quarter-circle bevel: 1 at the rim, falling steeply to 0 at the end.
float bevel(float t) {
    float u = 1.0 - clamp(t, 0.0, 1.0);
    return 1.0 - sqrt(max(1.0 - u * u, 0.0));
}

// Displacement in backdrop points at `depth` inside the outline. The outer
// ring pulls in light near the rim; the inner bend compresses the backdrop
// towards the middle. This is rust-glass's `lens`, with its `pinch` zone.
float lensShift(float depth, float side) {
    float d = u_outer * bevel(depth / max(u_outer_depth, 0.5))
         - u_refract * mix(1.0, side, u_sideways) * bevel(depth / max(u_depth, 0.5));
    if (u_pinch > 0.0) {
        float h = sin(3.14159265 * clamp(depth / max(u_pinch_width, 1.0), 0.0, 1.0));
        d += u_pinch * mix(1.0, 1.0 - side, u_sideways) * h * h;
    }
    return d;
}

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453);
}

// The backdrop just drawn behind this pane, captured from the framebuffer
// and blurred by its mip chain. This is what makes the glass refract the app
// itself (text, panels, other glass), not only the wallpaper.
vec2 capUV(vec2 lp) {
    vec2 q = (lp - u_cap_min) / max(u_cap_size, vec2(1.0));
    q.y = 1.0 - q.y;
    return clamp(q, vec2(0.0), vec2(1.0));
}
vec3 capAt(vec2 lp, float lod) {
    return textureLod(u_capture, capUV(lp), clamp(lod, 0.0, 6.0)).rgb;
}
float faceLod() {
    return clamp(log2(1.0 + u_blur_px * 0.6), 0.0, 6.0);
}
vec3 sampleLens(vec2 lp, vec2 n, float shift, float disp) {
    float lod = faceLod();
    vec3 r = capAt(lp + n * (shift * (1.0 + disp)), lod);
    vec3 g = capAt(lp + n * shift, lod);
    vec3 b = capAt(lp + n * (shift * (1.0 - disp)), lod);
    return vec3(r.r, g.g, b.b);
}

void main() {
    vec2 p = (v_uv - 0.5) * u_size;
    vec2 halfSize = u_size * 0.5;
    vec3 sd = sdSquircle(p, halfSize, u_radius, u_power);
    float d = sd.x;
    vec2 n = sd.yz;
    float nl = length(n);
    n = nl > 1e-4 ? n / nl : vec2(0.0);
    float aa = max(fwidth(d), 0.35);
    float mask = 1.0 - smoothstep(-aa, aa, d);
    float depth = max(-d, 0.0);

    // A reading veil dissolves into the scene at its left and right edges
    // instead of ending on a line.
    if (u_feather > 0.1) {
        mask *= smoothstep(0.0, u_feather, p.x + halfSize.x) * smoothstep(0.0, u_feather, halfSize.x - p.x);
    }

    // Pane-local point, after the material's slight magnification.
    vec2 lp = v_uv * u_size;
    vec2 lpz = mix(u_size * 0.5, lp, 1.0 / max(u_magnify, 1.0));

    // The light sits at the top-left and follows the pointer.
    vec2 light = normalize(vec2(-0.55 + u_pointer.x * 0.25, -0.84 + u_pointer.y * 0.15));
    float facing = dot(n, light);
    float near = max(facing, 0.0);
    float far = max(-facing, 0.0);

    // Inwards displacement, with the dispersion flipping on the far side.
    float side = n.x * n.x * n.x * n.x;
    float shift = lensShift(depth, side);
    float even = mix(1.0, -0.55, smoothstep(0.0, 0.5, far));
    float corner = u_corner_disp * 2.0 * n.x * n.y;
    float disp = u_dispersion * even + corner;

    // Supersample the rim when the lens stretches the backdrop quickly.
    float s0 = lensShift(max(depth - 0.6, 0.0), side);
    float s1 = lensShift(depth + 0.6, side);
    float foot = abs(1.0 - s1 + s0);
    vec3 lens = sampleLens(lpz, n, shift, disp);
    if (foot > 1.3) {
        lens = (lens + sampleLens(lpz, n, s0, disp) + sampleLens(lpz, n, s1, disp)) / 3.0;
    }

    // The face is the frosted backdrop; the rim keeps more of the sharp
    // app behind it, exactly where the lens turns it.
    float lod = faceLod();
    vec3 blur = capAt(lpz + n * shift * 0.35, lod);
    vec3 detail = capAt(lpz, 0.0);
    float rimMix = (1.0 - smoothstep(0.0, max(u_depth, 0.1), depth)) * 0.52;
    vec3 c = mix(blur, detail, u_detail);
    c = mix(c, lens, rimMix);

    // Face: vibrance, a dark wash, then the light/ dark range compression.
    c = mix(vec3(dot(c, vec3(0.299, 0.587, 0.114))), c, u_saturation);
    c *= 1.0 - u_dim * 0.65;
    c = vec3(u_range.x) + c * (u_range.y - u_range.x);

    // Tinted glass follows the brightness behind it.
    float lum = dot(c, vec3(0.299, 0.587, 0.114));
    vec3 toned = u_tint * (0.86 + 0.26 * lum) + vec3(0.05 * lum);
    c = mix(c, toned, clamp(u_veil, 0.0, 1.0));

    // A broad sheen from the top, so a large pane has light in it.
    float top = pow(clamp(1.0 - v_uv.y, 0.0, 1.0), 2.2);
    c = mix(c, vec3(1.0), top * 0.035 * (1.0 - u_dark) * mask);

    // Directional body: shade the near side, pass light through the far side.
    float body = max(min(min(halfSize.x, halfSize.y) * 0.95, 34.0), 1.0);
    float e = 1.0 - smoothstep(0.0, body, depth);
    c *= 1.0 - u_inner_shadow * e * e * near;
    c = mix(c, vec3(1.0), u_inner_glow * e * e * far);

    // Dark line just inside the outline, then the soft turn of the bevel.
    float darkLine = exp(-pow(max(depth - 0.18, 0.0) / 0.40, 2.0));
    c = mix(c, c * 0.5, u_dark_edge * darkLine);

    float bandW = max(min(depth * 0.55, min(halfSize.x, halfSize.y) * 0.5), 2.0);
    float band = 1.0 - smoothstep(0.0, bandW, depth);
    c = mix(c, vec3(u_dark), band * band * 0.05);

    // The specular rim: a fine Gaussian line plus a soft halo. The lit side
    // gets the line, the far side gets the light focused through the body.
    float rw = max(u_rim_width, 0.9);
    float line = exp(-pow((depth - rw * 0.55) / (rw * 0.68), 2.0));
    float soft = exp(-max(depth, 0.0) / (rw * 3.2));
    float profile = 0.55 * line + 0.45 * soft * (1.0 - 0.5 * u_dark);
    float halo = exp(-depth / 2.0) * min(u_inner_glow * 2.4, 0.6) * smoothstep(0.0, 0.5, far);
    float dir = (1.0 - 0.9 * u_dark_edge) * pow(near, 1.6) + pow(far, 1.2);
    float key = u_rim_base + (1.0 - u_rim_base) * min(dir, 1.0);
    vec3 rimRGB = mix(vec3(1.0), min(mix(vec3(lum), c, 1.4) * 1.5 + 0.15, vec3(1.0)), 0.25);
    float rimA = clamp(u_rim * (key * profile + dir * halo), 0.0, 1.0);
    rimA *= 0.92 + 0.08 * sin(u_time * 0.55);
    c = mix(c, rimRGB, rimA);

    // Light from the wider surroundings spills onto the edge.
    float spill = u_light_spill * exp(-depth / max(u_depth * 0.8, 1.0));
    if (spill > 0.008) {
        vec3 bg = capAt(lpz + n * (u_depth * 0.8 + 6.0), lod + 1.0);
        bg = mix(vec3(dot(bg, vec3(0.299, 0.587, 0.114))), bg, 1.5);
        c = mix(c, bg, spill);
    }

    // A soft reflection that follows the pointer, so the glass feels alive
    // as it is crossed (the specular source moves with the light).
    vec2 q = (v_uv - (u_pointer * 0.5 + 0.5)) * vec2(1.0, 1.5);
    c += vec3(1.0) * exp(-dot(q, q) * 7.0) * 0.022 * (0.6 + 0.4 * (1.0 - u_dark));

    c += (hash(gl_FragCoord.xy) - 0.5) * 0.006;
    out_color = vec4(c * mask, mask);
}
"#;

impl Glass {
    pub fn new(gl: &glow::Context) -> Option<Self> {
        unsafe {
            let program = match compile(gl) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("[ateliet] liquid glass shader: {e}");
                    return None;
                }
            };
            let vao = gl.create_vertex_array().ok()?;
            let vbo = gl.create_buffer().ok()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let verts: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
            let bytes = std::slice::from_raw_parts(verts.as_ptr() as *const u8, verts.len() * 4);
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
            gl.bind_vertex_array(None);
            let u = |name: &str| gl.get_uniform_location(program, name);
            let liquid = liquid::Liquid::new().map(Mutex::new);
            let blit = if liquid.is_some() { Blit::new(gl) } else { None };
            Some(Self {
                program,
                vao,
                vbo,
                capture: Mutex::new(None),
                liquid,
                blit,
                out: Mutex::new(None),
                liquid_hash: Mutex::new(None),
                liquid_at: Mutex::new(None),
                u: Uniforms {
                    size: u("u_size"),
                    radius: u("u_radius"),
                    power: u("u_power"),
                    refract: u("u_refract"),
                    depth: u("u_depth"),
                    outer: u("u_outer"),
                    outer_depth: u("u_outer_depth"),
                    dispersion: u("u_dispersion"),
                    saturation: u("u_saturation"),
                    range: u("u_range"),
                    rim: u("u_rim"),
                    rim_width: u("u_rim_width"),
                    rim_base: u("u_rim_base"),
                    dark_edge: u("u_dark_edge"),
                    light_spill: u("u_light_spill"),
                    inner_glow: u("u_inner_glow"),
                    inner_shadow: u("u_inner_shadow"),
                    pinch: u("u_pinch"),
                    pinch_width: u("u_pinch_width"),
                    sideways: u("u_sideways"),
                    corner_dispersion: u("u_corner_disp"),
                    magnify: u("u_magnify"),
                    feather: u("u_feather"),
                    capture: u("u_capture"),
                    cap_min: u("u_cap_min"),
                    cap_size: u("u_cap_size"),
                    ppp: u("u_ppp"),
                    blur_px: u("u_blur_px"),
                    tint: u("u_tint"),
                    veil: u("u_veil"),
                    detail: u("u_detail"),
                    dim: u("u_dim"),
                    dark: u("u_dark"),
                    pointer: u("u_pointer"),
                    time: u("u_time"),
                },
            })
        }
    }

    /// Copies the framebuffer behind this pane into the capture texture and
    /// builds its mip chain. Returns the capture's place and size in the
    /// pane's own points.
    fn capture(&self, gl: &glow::Context, info: &egui::PaintCallbackInfo, margin_points: f32) -> Option<([f32; 2], [f32; 2], glow::Texture)> {
        let ppp = info.pixels_per_point.max(0.1);
        let vp = info.viewport_in_pixels();
        let screen = info.screen_size_px;
        let margin = (margin_points * ppp) as i32;
        let x0 = (vp.left_px - margin).max(0);
        let y0 = (vp.top_px - margin).max(0);
        let x1 = (vp.left_px + vp.width_px + margin).min(screen[0] as i32);
        let y1 = (vp.top_px + vp.height_px + margin).min(screen[1] as i32);
        let w = (x1 - x0).max(1);
        let h = (y1 - y0).max(1);
        let y_gl = screen[1] as i32 - y1;
        unsafe {
            let mut guard = self.capture.lock().ok()?;
            if guard.as_ref().is_none_or(|c| c.w != w || c.h != h) {
                if let Some(old) = guard.take() {
                    gl.delete_texture(old.tex);
                }
                let tex = gl.create_texture().ok()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                *guard = Some(CaptureTex { tex, w, h });
            }
            let c = guard.as_ref()?;
            gl.active_texture(glow::TEXTURE3);
            gl.bind_texture(glow::TEXTURE_2D, Some(c.tex));
            gl.copy_tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, x0, y_gl, w, h);
            gl.generate_mipmap(glow::TEXTURE_2D);
            // The texture is copied bottom-up; the shader flips it.
            let min = ((x0 - vp.left_px) as f32 / ppp, (y0 - vp.top_px) as f32 / ppp);
            let size = (w as f32 / ppp, h as f32 / ppp);
            Some(([min.0, min.1], [size.0, size.1], c.tex))
        }
    }

    pub fn has_liquid(&self) -> bool {
        self.liquid.is_some() && self.blit.is_some()
    }

    pub fn paint(&self, info: egui::PaintCallbackInfo, painter: &egui_glow::Painter, a: Args) {
        let gl = painter.gl();
        let use_liquid = a.capture && self.liquid.is_some() && self.blit.is_some();
        if use_liquid {
            // The wallpaper animates at 12 fps; cap the wgpu round trip so a
            // fast window redraw can reuse the last composite.
            if let (Ok(at), Some(blit)) = (self.liquid_at.lock(), &self.blit) {
                if at.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(80)) && blit.has_texture() {
                    blit.draw_cached(gl);
                    return;
                }
            }
        }
        let Some((cap_min, cap_size, cap_tex)) = self.capture(gl, &info, if use_liquid { 0.0 } else { 48.0 }) else { eprintln!("[ateliet] capture failed"); return };
        if use_liquid {
            self.paint_liquid(gl, &a, cap_tex, cap_size, info.pixels_per_point);
            return;
        }
        let (lo, hi) = if a.dark { a.material.dark_range } else { a.material.light_range };
        unsafe {
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.active_texture(glow::TEXTURE3);
            gl.bind_texture(glow::TEXTURE_2D, Some(cap_tex));
            gl.uniform_1_i32(self.u.capture.as_ref(), 3);
            gl.uniform_2_f32(self.u.cap_min.as_ref(), cap_min[0], cap_min[1]);
            gl.uniform_2_f32(self.u.cap_size.as_ref(), cap_size[0].max(1.0), cap_size[1].max(1.0));
            gl.uniform_1_f32(self.u.ppp.as_ref(), info.pixels_per_point.max(0.1));
            gl.uniform_1_f32(self.u.blur_px.as_ref(), (a.frost * info.pixels_per_point).max(0.0));
            gl.uniform_2_f32(self.u.size.as_ref(), a.size.x, a.size.y);
            gl.uniform_1_f32(self.u.radius.as_ref(), a.radius);
            gl.uniform_1_f32(self.u.power.as_ref(), a.power);
            gl.uniform_1_f32(self.u.refract.as_ref(), a.material.refract);
            gl.uniform_1_f32(self.u.depth.as_ref(), a.material.depth);
            gl.uniform_1_f32(self.u.outer.as_ref(), a.material.outer);
            gl.uniform_1_f32(self.u.outer_depth.as_ref(), a.material.outer_depth);
            gl.uniform_1_f32(self.u.dispersion.as_ref(), a.material.dispersion);
            gl.uniform_1_f32(self.u.saturation.as_ref(), a.material.saturation);
            gl.uniform_2_f32(self.u.range.as_ref(), lo, hi);
            gl.uniform_1_f32(self.u.rim.as_ref(), a.material.rim);
            gl.uniform_1_f32(self.u.rim_width.as_ref(), a.material.rim_width);
            gl.uniform_1_f32(self.u.rim_base.as_ref(), a.material.rim_base);
            gl.uniform_1_f32(self.u.dark_edge.as_ref(), a.material.dark_edge);
            gl.uniform_1_f32(self.u.light_spill.as_ref(), a.material.light_spill);
            gl.uniform_1_f32(self.u.inner_glow.as_ref(), a.material.inner_glow);
            gl.uniform_1_f32(self.u.inner_shadow.as_ref(), a.material.inner_shadow);
            gl.uniform_1_f32(self.u.pinch.as_ref(), a.material.pinch);
            gl.uniform_1_f32(self.u.pinch_width.as_ref(), a.material.pinch_width);
            gl.uniform_1_f32(self.u.sideways.as_ref(), a.material.sideways);
            gl.uniform_1_f32(self.u.corner_dispersion.as_ref(), a.material.corner_dispersion);
            gl.uniform_1_f32(self.u.magnify.as_ref(), a.material.magnify.max(1.0));
            gl.uniform_1_f32(self.u.feather.as_ref(), a.feather.max(0.0));
            gl.uniform_3_f32(self.u.tint.as_ref(), a.tint.r() as f32 / 255.0, a.tint.g() as f32 / 255.0, a.tint.b() as f32 / 255.0);
            gl.uniform_1_f32(self.u.veil.as_ref(), a.veil);
            gl.uniform_1_f32(self.u.detail.as_ref(), a.detail);
            gl.uniform_1_f32(self.u.dim.as_ref(), a.dim);
            gl.uniform_1_f32(self.u.dark.as_ref(), if a.dark { 1.0 } else { 0.0 });
            gl.uniform_2_f32(self.u.pointer.as_ref(), a.pointer.x, a.pointer.y);
            gl.uniform_1_f32(self.u.time.as_ref(), a.time);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        }
    }

    /// Hands the captured backdrop to the real liquid-rust renderer and
    /// uploads its composite back to OpenGL, over the captured rectangle.
    fn paint_liquid(&self, gl: &glow::Context, a: &Args, cap_tex: glow::Texture, cap_size: [f32; 2], ppp: f32) {
        let (Some(blit), Some(liquid)) = (&self.blit, &self.liquid) else { return };
        let w = (cap_size[0] * ppp).round().max(1.0) as i32;
        let h = (cap_size[1] * ppp).round().max(1.0) as i32;
        let mut bottom = vec![0u8; (w * h * 4) as usize];
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(cap_tex));
            gl.get_tex_image(glow::TEXTURE_2D, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut bottom)));
        }
        // GL rows are bottom-up; wgpu wants top-down.
        let stride = (w * 4) as usize;
        let mut top = vec![0u8; bottom.len()];
        for y in 0..h as usize {
            let src = (h as usize - 1 - y) * stride;
            top[y * stride..y * stride + stride].copy_from_slice(&bottom[src..src + stride]);
        }
        // The wallpaper animates at 12 fps and typing comes in bursts; skip
        // the wgpu round trip when the captured pane is pixel-identical.
        let mut hash: u64 = 0xcbf29ce484222325 ^ (w as u64) << 32 ^ h as u64;
        for i in (0..top.len()).step_by(97) {
            hash = (hash ^ top[i] as u64).wrapping_mul(0x100000001b3);
        }
        if let Ok(last) = self.liquid_hash.lock() {
            if *last == Some(hash) {
                blit.draw_cached(gl);
                return;
            }
        }
        let radius = if a.radius > 0.0 { a.radius / 1.35 } else { 18.0 };
        let pane = liquid::Pane { x: a.pane[0], y: a.pane[1], w: a.pane[2], h: a.pane[3], radius };
        // Half resolution is plenty under frosted glass and quarters the wgpu
        // work and the readback.
        let lw = (w / 2).max(1);
        let lh = (h / 2).max(1);
        let lstride = (lw * 4) as usize;
        let mut small = vec![0u8; (lw * lh * 4) as usize];
        for y in 0..lh as usize {
            for x in 0..lw as usize {
                let si = (y * 2) * stride + (x * 2) * 4;
                let di = y * lstride + x * 4;
                small[di..di + 4].copy_from_slice(&top[si..si + 4]);
            }
        }
        let mut guard = match liquid.lock() { Ok(g) => g, Err(_) => return };
        let tint = [a.tint.r() as f32 / 255.0, a.tint.g() as f32 / 255.0, a.tint.b() as f32 / 255.0, a.veil.clamp(0.15, 0.55)];
        let Some(out) = guard.render(&small, lw as u32, lh as u32, pane, ppp * 0.5, a.dark, a.frost, tint) else { return };
        if let Ok(mut last) = self.liquid_hash.lock() {
            *last = Some(hash);
        }
        if let Ok(mut at) = self.liquid_at.lock() {
            *at = Some(std::time::Instant::now());
        }
        blit.draw(gl, &out, lw, lh);
    }
}

/// A texture-quad blit for liquid-rust's composite.
struct Blit {
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    u_tex: Option<glow::UniformLocation>,
    tex: Mutex<Option<(glow::Texture, i32, i32)>>,
}

impl Blit {
    fn new(gl: &glow::Context) -> Option<Self> {
        unsafe {
            const VS: &str = "#version 150\nin vec2 a_pos; out vec2 v_uv; void main(){ v_uv = vec2(a_pos.x*0.5+0.5, 0.5-a_pos.y*0.5); gl_Position = vec4(a_pos,0.0,1.0); }";
            const FS: &str = "#version 150\nin vec2 v_uv; out vec4 out_color; uniform sampler2D u_tex; void main(){ out_color = texture(u_tex, v_uv); }";
            let program = match compile_src(gl, VS, FS) { Ok(p) => p, Err(e) => { eprintln!("[ateliet] liquid blit: {e}"); return None; } };
            let vao = gl.create_vertex_array().ok()?;
            let vbo = gl.create_buffer().ok()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let verts: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
            let bytes = std::slice::from_raw_parts(verts.as_ptr() as *const u8, verts.len() * 4);
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
            gl.bind_vertex_array(None);
            let u_tex = gl.get_uniform_location(program, "u_tex");
            Some(Self { program, vao, vbo, u_tex, tex: Mutex::new(None) })
        }
    }

    fn has_texture(&self) -> bool {
        self.tex.lock().map(|t| t.is_some()).unwrap_or(false)
    }

    fn draw_cached(&self, gl: &glow::Context) {
        unsafe {
            let Ok(guard) = self.tex.lock() else { return };
            let Some((tex, _, _)) = guard.as_ref() else { return };
            gl.bind_texture(glow::TEXTURE_2D, Some(*tex));
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.active_texture(glow::TEXTURE0);
            gl.uniform_1_i32(self.u_tex.as_ref(), 0);
            gl.disable(glow::BLEND);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        }
    }

    fn draw(&self, gl: &glow::Context, pixels: &[u8], w: i32, h: i32) {
        unsafe {
            let mut guard = match self.tex.lock() { Ok(g) => g, Err(_) => return };
            if guard.as_ref().is_none_or(|t| t.1 != w || t.2 != h) {
                if let Some((old, _, _)) = guard.take() {
                    gl.delete_texture(old);
                }
                if let Ok(tex) = gl.create_texture() {
                    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                    *guard = Some((tex, w, h));
                }
            }
            let Some((tex, _, _)) = guard.as_ref() else { return };
            gl.bind_texture(glow::TEXTURE_2D, Some(*tex));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(pixels)));
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.active_texture(glow::TEXTURE0);
            gl.uniform_1_i32(self.u_tex.as_ref(), 0);
            gl.disable(glow::BLEND);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        }
    }
}

fn compile(gl: &glow::Context) -> Result<glow::Program, String> {
    compile_src(gl, VERTEX, FRAGMENT)
}

fn compile_src(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<glow::Program, String> {
    unsafe {
        let vs = gl.create_shader(glow::VERTEX_SHADER)?;
        gl.shader_source(vs, vertex);
        gl.compile_shader(vs);
        if !gl.get_shader_compile_status(vs) {
            return Err(gl.get_shader_info_log(vs));
        }
        let fs = gl.create_shader(glow::FRAGMENT_SHADER)?;
        gl.shader_source(fs, fragment);
        gl.compile_shader(fs);
        if !gl.get_shader_compile_status(fs) {
            return Err(gl.get_shader_info_log(fs));
        }
        let program = gl.create_program()?;
        gl.attach_shader(program, vs);
        gl.attach_shader(program, fs);
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        Ok(program)
    }
}

pub fn callback(shader: Arc<Glass>, rect: Rect, args: Args) -> egui::PaintCallback {
    egui::PaintCallback {
        rect,
        callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
            shader.paint(info, painter, args);
        })),
    }
}
