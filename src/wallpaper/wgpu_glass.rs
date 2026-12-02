//! Native glass for the eframe 0.38/wgpu backend.
//!
//! Each pane gets an `egui_wgpu::CallbackTrait`: in `prepare`, the shared
//! wallpaper content goes through `Liquid::render_many`, producing one
//! `liquid-rust` composite; `paint` draws that texture into egui's render
//! pass. There is no OpenGL framebuffer bridge here.

use super::liquid::{Liquid, Pane};
use eframe::egui;
use eframe::egui_wgpu::{self, wgpu};
use std::sync::{Arc, Mutex};

pub struct Shared {
    liquid: Mutex<Liquid>,
    content: Mutex<Content>,
}

struct Content {
    w: u32,
    h: u32,
    pixels: Vec<u8>,
    version: u64,
}

#[derive(Clone)]
pub struct Args {
    pub pane: Pane,
    pub dark: bool,
    pub frost: f32,
    pub tint: [f32; 4],
    pub scale: f32,
}

pub struct Callback {
    shared: Arc<Shared>,
    args: Args,
    target_format: wgpu::TextureFormat,
    state: Mutex<Option<Target>>,
}

struct Target {
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    texture: wgpu::Texture,
    w: u32,
    h: u32,
    version: u64,
    _sampler: wgpu::Sampler,
}

impl Shared {
    pub fn new() -> Option<Self> {
        let liquid = Liquid::new()?;
        Some(Self { liquid: Mutex::new(liquid), content: Mutex::new(Content { w: 0, h: 0, pixels: Vec::new(), version: 0 }) })
    }

    /// The wallpaper as RGBA, top-down, at the content resolution.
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
}

pub fn callback(shared: Arc<Shared>, rect: egui::Rect, args: Args, target_format: wgpu::TextureFormat) -> egui::PaintCallback {
    egui_wgpu::Callback::new_paint_callback(rect, Callback { shared, args, target_format, state: Mutex::new(None) })
}

impl egui_wgpu::CallbackTrait for Callback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        _resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let (w, h, pixels, version) = {
            let Ok(c) = self.shared.content.lock() else { return Vec::new() };
            (c.w, c.h, c.pixels.clone(), c.version)
        };
        if w == 0 || h == 0 || pixels.is_empty() {
            return Vec::new();
        }
        let out = {
            let Ok(mut liquid) = self.shared.liquid.lock() else { return Vec::new() };
            liquid.render_many(&pixels, w, h, &[self.args.pane], self.args.scale, self.args.dark, self.args.frost, self.args.tint)
        };
        let Some(out) = out else { return Vec::new() };
        let mut state = match self.state.lock() { Ok(s) => s, Err(_) => return Vec::new() };
        let needs = state.as_ref().is_none_or(|t| t.w != w || t.h != h || t.version != version);
        if needs {
            // Recreate the texture and bind group when the source changed.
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
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &out,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
            let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("ateliet-wgpu-glass-bind-layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                    wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                ],
            });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ateliet-wgpu-glass-bind"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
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
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: self.target_format, blend: None, write_mask: wgpu::ColorWrites::COLOR })] }),
                multiview_mask: None,
                cache: None,
            });
            *state = Some(Target { pipeline, bind, texture, w, h, version, _sampler: sampler });
        } else if let Some(t) = state.as_ref() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &t.texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &out,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        }
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, render_pass: &mut wgpu::RenderPass<'static>, _resources: &egui_wgpu::CallbackResources) {
        let Ok(state) = self.state.lock() else { return };
        let Some(t) = state.as_ref() else { return };
        render_pass.set_pipeline(&t.pipeline);
        render_pass.set_bind_group(0, &t.bind, &[]);
        render_pass.draw(0..6, 0..1);
    }
}

const BLIT: &str = r#"
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@fragment
fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let dim = vec2f(textureDimensions(tex));
    return textureSample(tex, samp, p.xy / dim);
}
"#;
