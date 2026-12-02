//! The Liquid Glass surface, composited by `liquid-rust`.
//!
//! egui paints with OpenGL, while `liquid-rust` renders with wgpu 30. The
//! bridge copies the framebuffer behind a pane, feeds it to liquid-rust as
//! the content, renders one glass shape and blits the result back. There is
//! no hand-written glass shader: when wgpu is unavailable the wallpaper uses
//! its CPU frost.

use super::liquid;
use eframe::egui::{self, Color32};
use eframe::glow::HasContext;
use eframe::{egui_glow, glow};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug)]
pub struct Args {
    /// The pane inside the captured callback rectangle, in points from its
    /// top-left.
    pub pane: [f32; 4],
    /// Corner radius in points.
    pub radius: f32,
    pub tint: Color32,
    /// Opacity of the tint (0..1).
    pub veil: f32,
    pub dark: bool,
    /// Frost radius in points.
    pub frost: f32,
}

pub struct Glass {
    liquid: Mutex<liquid::Liquid>,
    blit: Blit,
    /// When each pane was last composited, by pane key.
    cache: Mutex<HashMap<u64, std::time::Instant>>,
}

impl Glass {
    pub fn new(gl: &glow::Context) -> Option<Self> {
        let liquid = liquid::Liquid::new()?;
        let blit = Blit::new(gl)?;
        Some(Self { liquid: Mutex::new(liquid), blit, cache: Mutex::new(HashMap::new()) })
    }

    /// Copies the callback viewport into a texture.
    fn capture(&self, gl: &glow::Context, info: &egui::PaintCallbackInfo) -> Option<(glow::Texture, [f32; 2], i32, i32)> {
        let vp = info.viewport_in_pixels();
        let w = vp.width_px.max(1);
        let h = vp.height_px.max(1);
        let x0 = vp.left_px.max(0);
        let y1 = (vp.top_px + vp.height_px).min(info.screen_size_px[1] as i32);
        let y_gl = info.screen_size_px[1] as i32 - y1;
        unsafe {
            let tex = gl.create_texture().ok()?;
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            gl.copy_tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, x0, y_gl, w, h);
            let size = (w as f32 / info.pixels_per_point.max(0.1), h as f32 / info.pixels_per_point.max(0.1));
            Some((tex, [size.0, size.1], w, h))
        }
    }

    pub fn paint(&self, info: egui::PaintCallbackInfo, painter: &egui_glow::Painter, a: Args) {
        let gl = painter.gl();
        let key = pane_key(&a);
        if let Ok(cache) = self.cache.lock() {
            if cache.get(&key).is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(110)) && self.blit.draw_cached(gl, key) {
                return;
            }
        }
        let Some((cap_tex, cap_size, w, h)) = self.capture(gl, &info) else { return };
        let mut bottom = vec![0u8; (w * h * 4) as usize];
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(cap_tex));
            gl.get_tex_image(glow::TEXTURE_2D, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut bottom)));
            gl.delete_texture(cap_tex);
        }
        // GL rows are bottom-up; wgpu wants top-down.
        let stride = (w * 4) as usize;
        let mut top = vec![0u8; bottom.len()];
        for y in 0..h as usize {
            let src = (h as usize - 1 - y) * stride;
            top[y * stride..y * stride + stride].copy_from_slice(&bottom[src..src + stride]);
        }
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
        let pane = liquid::Pane { x: a.pane[0], y: a.pane[1], w: a.pane[2], h: a.pane[3], radius: a.radius.max(0.1) };
        let tint = [a.tint.r() as f32 / 255.0, a.tint.g() as f32 / 255.0, a.tint.b() as f32 / 255.0, a.veil.clamp(0.15, 0.55)];
        let mut guard = match self.liquid.lock() { Ok(g) => g, Err(_) => return };
        let Some(out) = guard.render(&small, lw as u32, lh as u32, pane, info.pixels_per_point * 0.5, a.dark, a.frost, tint) else { return };
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(key, std::time::Instant::now());
        }
        self.blit.draw(gl, key, &out, lw, lh);
        let _ = cap_size;
    }
}

fn pane_key(a: &Args) -> u64 {
    let q = |v: f32| (v * 4.0).round() as i64 as u64;
    let mut h: u64 = 0xcbf29ce484222325;
    for v in [q(a.pane[0]), q(a.pane[1]), q(a.pane[2]), q(a.pane[3]), q(a.radius)] {
        h = (h ^ v).wrapping_mul(0x100000001b3);
    }
    h
}

/// A texture-quad blit for liquid-rust's composite.
struct Blit {
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    u_tex: Option<glow::UniformLocation>,
    tex: Mutex<HashMap<u64, (glow::Texture, i32, i32)>>,
}

impl Blit {
    fn new(gl: &glow::Context) -> Option<Self> {
        unsafe {
            const VS: &str = "#version 150\nin vec2 a_pos; out vec2 v_uv; void main(){ v_uv = vec2(a_pos.x*0.5+0.5, 0.5-a_pos.y*0.5); gl_Position = vec4(a_pos,0.0,1.0); }";
            const FS: &str = "#version 150\nin vec2 v_uv; out vec4 out_color; uniform sampler2D u_tex; void main(){ out_color = texture(u_tex, v_uv); }";
            let program = compile(gl, VS, FS).ok()?;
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
            Some(Self { program, vao, vbo, u_tex, tex: Mutex::new(HashMap::new()) })
        }
    }

    fn draw_cached(&self, gl: &glow::Context, key: u64) -> bool {
        unsafe {
            let Ok(guard) = self.tex.lock() else { return false };
            let Some((tex, _, _)) = guard.get(&key) else { return false };
            gl.bind_texture(glow::TEXTURE_2D, Some(*tex));
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.active_texture(glow::TEXTURE0);
            gl.uniform_1_i32(self.u_tex.as_ref(), 0);
            gl.disable(glow::BLEND);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            true
        }
    }

    fn draw(&self, gl: &glow::Context, key: u64, pixels: &[u8], w: i32, h: i32) {
        unsafe {
            let Ok(mut guard) = self.tex.lock() else { return };
            let needs = guard.get(&key).is_none_or(|t| t.1 != w || t.2 != h);
            if needs {
                if let Some((old, _, _)) = guard.remove(&key) {
                    gl.delete_texture(old);
                }
                if let Ok(tex) = gl.create_texture() {
                    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                    guard.insert(key, (tex, w, h));
                }
            }
            let Some((tex, _, _)) = guard.get(&key) else { return };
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

fn compile(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<glow::Program, String> {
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

pub fn callback(shader: Arc<Glass>, rect: egui::Rect, args: Args) -> egui::PaintCallback {
    egui::PaintCallback {
        rect,
        callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
            shader.paint(info, painter, args);
        })),
    }
}
