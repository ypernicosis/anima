//! A bridge to `liquid-rust`'s real `Renderer`/`Scene`.
//!
//! egui paints with OpenGL while liquid-rust renders with wgpu 30, so the two
//! cannot share a texture directly. The bridge captures the framebuffer region
//! behind a pane, hands it to liquid-rust as the content, renders one glass
//! shape, and reads the result back for the OpenGL compositor. It is the
//! actual library renderer (Snell/Fresnel bevel, frost pyramid, kit tone
//! mapping, rim and shadow), not a reimplementation of its shader.

use std::sync::Mutex;

/// One glass pane inside a captured backdrop.
#[derive(Clone, Copy, Debug)]
pub struct Pane {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
}

pub struct Liquid {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: liquid_rust::Renderer,
    content: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    target: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    read: Option<(u32, u32, wgpu::Buffer, u32)>,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

impl Liquid {
    pub fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .ok()?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
        let renderer = liquid_rust::Renderer::new(&device, FORMAT);
        Some(Self { device, queue, renderer, content: None, target: None, read: None })
    }

    fn ensure(&mut self, w: u32, h: u32) {
        if self.content.as_ref().is_some_and(|c| c.0 == w && c.1 == h) {
            return;
        }
        let tex = |label: &str| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let content = tex("liquid-content");
        let target = tex("liquid-target");
        let cv = content.create_view(&Default::default());
        let tv = target.create_view(&Default::default());
        self.content = Some((w, h, content, cv));
        self.target = Some((w, h, target, tv));
        let stride = (w * 4).div_ceil(256) * 256;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("liquid-read"),
            size: (stride * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        self.read = Some((w, h, buffer, stride));
    }

    /// Renders one pane of glass over `content` (RGBA, top-down) and returns
    /// the composited RGBA image, top-down.
    pub fn render(&mut self, content: &[u8], w: u32, h: u32, pane: Pane, scale: f32, dark: bool, frost: f32, tint: [f32; 4]) -> Option<Vec<u8>> {
        if w == 0 || h == 0 || content.len() < (w * h * 4) as usize {
            return None;
        }
        self.ensure(w, h);
        let (_, _, content_tex, cv) = self.content.as_ref()?;
        let (_, _, _, tv) = self.target.as_ref()?;
        let (_, _, read, stride) = self.read.as_ref()?;
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: content_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            content,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let mut scene = liquid_rust::Scene::new();
        scene.appearance.dark = dark;
        scene.appearance.transparency = 0.5;
        scene.appearance.reduce_motion = true;
        scene.physics = false;
        let material = liquid_rust::Material {
            frost,
            tint: Some(liquid_rust::Color { r: tint[0], g: tint[1], b: tint[2], a: tint[3] }),
            dim: 0.08,
            ..liquid_rust::Material::clear()
        };
        let glass = liquid_rust::Glass::new(liquid_rust::Rect::new(pane.x, pane.y, pane.w, pane.h)).shape(liquid_rust::Shape::Rounded(pane.radius)).material(material);
        scene.add(glass);
        scene.update(1.0 / 60.0);
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("liquid-encoder") });
        let frame = liquid_rust::Frame { content: cv, target: tv, size: (w, h), scale, content_changed: true };
        self.renderer.render(&self.device, &self.queue, &mut encoder, &frame, &scene);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &self.target.as_ref()?.2, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: read, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(*stride), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);
        let slice = read.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let polled = self.device.poll(wgpu::PollType::wait_indefinitely());
        let mapped = rx.recv().map_err(|_| "callback").ok()?;
        if mapped.is_err() || polled.is_err() {
            eprintln!("[ateliet] liquid map failed: poll={polled:?} map={mapped:?}");
            return None;
        }
        let data = match slice.get_mapped_range() {
            Ok(d) => d,
            Err(e) => {
                eprintln!("[ateliet] liquid mapped range: {e:?}");
                return None;
            }
        };
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            let start = y * *stride as usize;
            out.extend_from_slice(&data[start..start + (w * 4) as usize]);
        }
        drop(data);
        read.unmap();
        Some(out)
    }
}

/// The renderer is only used from the window thread, but the egui callback
/// needs `Send + Sync`; the mutex makes that safe.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_a_glass_pane_with_the_library() {
        let Some(mut liquid) = Liquid::new() else {
            eprintln!("sem adaptador wgpu; pulando o teste visual do liquid-rust");
            return;
        };
        let (w, h) = (160u32, 96u32);
        let mut content = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                content[i] = (x * 255 / w) as u8;
                content[i + 1] = (y * 255 / h) as u8;
                content[i + 2] = 128;
                content[i + 3] = 255;
            }
        }
        let pane = Pane { x: 30.0, y: 20.0, w: 100.0, h: 56.0, radius: 18.0 };
        let out = liquid.render(&content, w, h, pane, 1.0, false, 6.0, [0.96, 0.94, 0.88, 0.25]).expect("liquid-rust render");
        assert_eq!(out.len(), content.len());
        assert!(out.iter().any(|v| *v != 0));
        assert_ne!(out, content, "the glass must change the content");
    }
}
