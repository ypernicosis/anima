//! Native glass for the eframe 0.38/wgpu backend.
//!
//! The wallpaper paints one `egui_wgpu` callback per panel. The first
//! callback of a frame sends **all** panels collected by [`Shared::add_pane`]
//! through `Liquid::render_many_tinted`: one liquid-rust scene, one blur
//! pyramid and one composite at the wallpaper's resolution. `paint` then
//! samples that composite at the panel's place on screen. There is no OpenGL
//! framebuffer bridge and no per-panel readback.

use super::liquid::{Liquid, Pane};
use eframe::egui;
use eframe::egui_wgpu::{self, wgpu};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The wallpaper as RGBA, top-down, at the content resolution.
struct Content {
    w: u32,
    h: u32,
    pixels: Vec<u8>,
    version: u64,
}

struct Pending {
    panes: Vec<(Pane, [f32; 4])>,
    dark: bool,
    frost: f32,
    scale: f32,
}

impl Default for Pending {
    fn default() -> Self {
        Self { panes: Vec::new(), dark: false, frost: 0.0, scale: 1.0 }
    }
}

/// What a frame's scene depends on, apart from the wallpaper itself.
fn fingerprint(p: &Pending) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = ahash::AHasher::default();
    p.panes.len().hash(&mut h);
    for (pane, tint) in &p.panes {
        for v in [pane.x, pane.y, pane.w, pane.h, pane.radius] {
            v.to_bits().hash(&mut h);
        }
        for v in tint {
            v.to_bits().hash(&mut h);
        }
    }
    p.dark.hash(&mut h);
    p.frost.to_bits().hash(&mut h);
    p.scale.to_bits().hash(&mut h);
    h.finish()
}

struct Gpu {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    /// One uniform (the panel's UV rect) and bind group per panel: the
    /// texture is shared, the UV rect is not.
    panes: HashMap<u64, PaneGpu>,
    w: u32,
    h: u32,
    rendered: u64,
    scene: u64,
}

struct PaneGpu {
    buffer: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

pub struct Shared {
    content: Mutex<Content>,
    pending: Mutex<Pending>,
    gpu: Mutex<Option<Gpu>>,
    liquid: Mutex<Option<Liquid>>,
    target: wgpu::TextureFormat,
}

impl Shared {
    pub fn new(target: wgpu::TextureFormat) -> Self {
        Self {
            content: Mutex::new(Content { w: 0, h: 0, pixels: Vec::new(), version: 0 }),
            pending: Mutex::new(Pending::default()),
            gpu: Mutex::new(None),
            liquid: Mutex::new(None),
            target,
        }
    }

    /// The wallpaper as RGBA, top-down. A new version asks for a new render.
    pub fn set_content(&self, w: u32, h: u32, pixels: Vec<u8>) {
        if let Ok(mut c) = self.content.lock() {
            c.w = w;
            c.h = h;
            c.pixels = pixels;
            c.version = c.version.wrapping_add(1);
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.content.lock().map(|c| (c.w, c.h)).unwrap_or((0, 0))
    }

    /// Called once before the panels, so each frame collects its own panes.
    pub fn begin_frame(&self) {
        if let Ok(mut p) = self.pending.lock() {
            p.panes.clear();
        }
    }

    /// A panel to composite this frame, in content pixels.
    pub fn add_pane(&self, pane: Pane, tint: [f32; 4], dark: bool, frost: f32, scale: f32) {
        if let Ok(mut p) = self.pending.lock() {
            if p.panes.is_empty() {
                p.dark = dark;
                p.frost = frost;
                p.scale = scale;
            }
            p.panes.push((pane, tint));
        }
    }
}

pub fn callback(shared: Arc<Shared>, rect: egui::Rect, radius: f32) -> egui::PaintCallback {
    egui_wgpu::Callback::new_paint_callback(rect, Callback { shared, rect, radius })
}

struct Callback {
    shared: Arc<Shared>,
    /// The panel's place on screen (points), for the texture UV of its glass.
    rect: egui::Rect,
    /// Corner radius in points, so the square callback is clipped to the
    /// rounded glass instead of showing sharp wallpaper in the corners.
    radius: f32,
}

fn pane_key(rect: egui::Rect) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = ahash::AHasher::default();
    for v in [rect.min.x, rect.min.y, rect.max.x, rect.max.y] {
        v.to_bits().hash(&mut h);
    }
    h.finish()
}

impl egui_wgpu::CallbackTrait for Callback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        _resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let (w, h, version, pixels) = {
            let Ok(c) = self.shared.content.lock() else { return Vec::new() };
            (c.w, c.h, c.version, c.pixels.clone())
        };
        let (panes, dark, frost, scale, scene) = {
            let Ok(p) = self.shared.pending.lock() else { return Vec::new() };
            if p.panes.is_empty() {
                return Vec::new();
            }
            (p.panes.clone(), p.dark, p.frost, p.scale, fingerprint(&p))
        };
        if w == 0 || h == 0 || pixels.is_empty() {
            return Vec::new();
        }
        let mut gpu = match self.shared.gpu.lock() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };
        if gpu.as_ref().is_none_or(|g| g.w != w || g.h != h) {
            *gpu = Some(create_gpu(device, self.shared.target, w, h));
        }
        let g = gpu.as_mut().unwrap();
        // The callback's viewport is the panel; sample that panel's place in
        // the full-screen glass texture (the fragment position is relative to
        // the viewport in wgpu, not to the framebuffer).
        let ppp = screen.pixels_per_point;
        let sw = screen.size_in_pixels[0] as f32;
        let sh = screen.size_in_pixels[1] as f32;
        let pane = [
            self.rect.min.x * ppp / sw,
            self.rect.min.y * ppp / sh,
            self.rect.width() * ppp / sw,
            self.rect.height() * ppp / sh,
        ];
        // Radius in content pixels (the texture is content-sized).
        let radius = self.radius.max(0.0) * ppp * (w as f32 / sw);
        let pane_bytes: Vec<u8> = pane.iter().chain([radius, 0.0, 0.0, 0.0].iter()).flat_map(|v| v.to_le_bytes()).collect();
        let key = pane_key(self.rect);
        if let std::collections::hash_map::Entry::Vacant(slot) = g.panes.entry(key) {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ateliet-wgpu-glass-pane"),
                size: 32,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ateliet-wgpu-glass-pane-bind"),
                layout: &g.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&g.view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&g.sampler) },
                ],
            });
            slot.insert(PaneGpu { buffer, bind });
        }
        if let Some(pane_gpu) = g.panes.get(&key) {
            queue.write_buffer(&pane_gpu.buffer, 0, &pane_bytes);
        }
        if g.rendered == version && g.scene == scene {
            return Vec::new();
        }
        let out = {
            let mut liquid = match self.shared.liquid.lock() {
                Ok(l) => l,
                Err(_) => return Vec::new(),
            };
            if liquid.is_none() {
                *liquid = Liquid::new();
            }
            liquid.as_mut().and_then(|l| l.render_many_tinted(&pixels, w, h, &panes, scale, dark, frost))
        };
        let Some(out) = out else { return Vec::new() };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &g.texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &out,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        g.rendered = version;
        g.scene = scene;
        // Keep the lifetime of `encoder` explicit: the writes above are
        // ordered before egui's render pass; liquid-rust rendered into its
        // own device and we only upload the finished composite.
        let _ = encoder;
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, render_pass: &mut wgpu::RenderPass<'static>, _resources: &egui_wgpu::CallbackResources) {
        let Ok(gpu) = self.shared.gpu.lock() else { return };
        let Some(g) = gpu.as_ref() else { return };
        let Some(pane) = g.panes.get(&pane_key(self.rect)) else { return };
        render_pass.set_pipeline(&g.pipeline);
        render_pass.set_bind_group(0, &pane.bind, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

fn create_gpu(device: &wgpu::Device, target: wgpu::TextureFormat, w: u32, h: u32) -> Gpu {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ateliet-wgpu-glass"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ateliet-wgpu-glass-bind-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
            wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
            wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
        ],
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ateliet-wgpu-glass-shader"),
        source: wgpu::ShaderSource::Wgsl(BLIT.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ateliet-wgpu-glass-pipeline"),
        layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], immediate_size: 0 })),
        vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: target, blend: None, write_mask: wgpu::ColorWrites::COLOR })] }),
        multiview_mask: None,
        cache: None,
    });
    Gpu { texture, view, sampler, layout, pipeline, panes: HashMap::new(), w, h, rendered: u64::MAX, scene: 0 }
}

const BLIT: &str = r#"
struct U { pane: vec4f, info: vec4f };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f };

@vertex
fn vs(@builtin(vertex_index) i: u32) -> V {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return V(vec4f(p * 2.0 - 1.0, 0.0, 1.0), p);
}

fn sd_round_box(p: vec2f, half: vec2f, r: f32) -> f32 {
    let q = abs(p - half) - (half - vec2f(r));
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs(v: V) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(tex)) * u.pane.zw;
    let r = min(u.info.x, min(size.x, size.y) * 0.5);
    if r > 0.0 && sd_round_box(v.uv * size, size * 0.5, r) > 0.0 {
        discard;
    }
    return textureSample(tex, samp, u.pane.xy + v.uv * u.pane.zw);
}
"#;
