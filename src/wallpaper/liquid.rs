//! A bridge to `liquid-rust`'s real `Renderer`/`Scene`.
//!
//! egui paints with OpenGL while liquid-rust renders with wgpu 30, so the two
//! cannot share a texture directly. The bridge captures the framebuffer region
//! behind a pane, hands it to liquid-rust as the content, renders one glass
//! shape, and reads the result back for the OpenGL compositor. It is the
//! actual library renderer (Snell/Fresnel bevel, frost pyramid, kit tone
//! mapping, rim and shadow), not a reimplementation of its shader.

use std::collections::HashMap;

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
    renderers: HashMap<(u32, u32), liquid_rust::Renderer>,
    surfaces: HashMap<(u32, u32), Surface>,
}

struct Surface {
    content: wgpu::Texture,
    content_view: wgpu::TextureView,
    target: wgpu::Texture,
    target_view: wgpu::TextureView,
    read: wgpu::Buffer,
    stride: u32,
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
        Some(Self { device, queue, renderers: HashMap::new(), surfaces: HashMap::new() })
    }

    fn make_surface(device: &wgpu::Device, w: u32, h: u32) -> Surface {
        {
            let tex = |label: &str| {
                device.create_texture(&wgpu::TextureDescriptor {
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
            let content_view = content.create_view(&Default::default());
            let target_view = target.create_view(&Default::default());
            let stride = (w * 4).div_ceil(256) * 256;
            let read = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("liquid-read"),
                size: (stride * h) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            Surface { content, content_view, target, target_view, read, stride }
        }
    }

    /// Renders one pane of glass over `content` (RGBA, top-down) and returns
    /// the composited RGBA image, top-down.
    pub fn render(&mut self, content: &[u8], w: u32, h: u32, pane: Pane, scale: f32, dark: bool, frost: f32, tint: [f32; 4]) -> Option<Vec<u8>> {
        self.render_many(content, w, h, &[pane], scale, dark, frost, tint)
    }

    /// Renders several panes in one native liquid-rust `Scene`, merged by a
    /// container, and returns the composite. This is the path a wgpu egui
    /// callback will use: no OpenGL bridge, one blur pyramid and one pass.
    pub fn render_many(&mut self, content: &[u8], w: u32, h: u32, panes: &[Pane], scale: f32, dark: bool, frost: f32, tint: [f32; 4]) -> Option<Vec<u8>> {
        let specs: Vec<(Pane, [f32; 4])> = panes.iter().map(|&pane| (pane, tint)).collect();
        self.render_many_tinted(content, w, h, &specs, scale, dark, frost)
    }

    /// As [`Self::render_many`], with a tint per pane (the paper of each
    /// panel), in one liquid-rust scene and one pass.
    pub fn render_many_tinted(&mut self, content: &[u8], w: u32, h: u32, panes: &[(Pane, [f32; 4])], scale: f32, dark: bool, frost: f32) -> Option<Vec<u8>> {
        if w == 0 || h == 0 || content.len() < (w * h * 4) as usize {
            return None;
        }
        let Liquid { device, queue, renderers, surfaces } = self;
        let surface = surfaces.entry((w, h)).or_insert_with(|| Self::make_surface(device, w, h));
        let renderer = renderers.entry((w, h)).or_insert_with(|| liquid_rust::Renderer::new(device, FORMAT));
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &surface.content, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            content,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let mut scene = liquid_rust::Scene::new();
        scene.appearance.dark = dark;
        scene.appearance.transparency = 0.5;
        scene.appearance.reduce_motion = true;
        scene.physics = false;
        // Each panel is its own piece of glass. A shared container would
        // fuse neighboring panels (their 7 px gap is below the 16 px
        // spacing) and distort the shapes away from the panel rectangles.
        for (pane, tint) in panes {
            let material = liquid_rust::Material {
                frost: frost * 0.7,
                tint: Some(liquid_rust::Color { r: tint[0], g: tint[1], b: tint[2], a: tint[3] }),
                dim: 0.16,
                refraction: 0.9,
                depth: 36.0,
                dispersion: 0.28,
                specular: 0.55,
                rim: 0.22,
                edge: 0.28,
                shadow: liquid_rust::Shadow { offset_y: 10.0, blur: 20.0, opacity: 0.10 },
                ..liquid_rust::Material::clear()
            };
            let glass = liquid_rust::Glass::new(liquid_rust::Rect::new(pane.x, pane.y, pane.w, pane.h))
                .shape(liquid_rust::Shape::Rounded(pane.radius))
                .material(material);
            scene.add(glass);
        }
        scene.update(1.0 / 60.0);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("liquid-encoder") });
        let frame = liquid_rust::Frame { content: &surface.content_view, target: &surface.target_view, size: (w, h), scale, content_changed: true };
        renderer.render(device, queue, &mut encoder, &frame, &scene);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &surface.target, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &surface.read, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(surface.stride), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        queue.submit([encoder.finish()]);
        let slice = surface.read.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let polled = device.poll(wgpu::PollType::wait_indefinitely());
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
            let start = y * surface.stride as usize;
            out.extend_from_slice(&data[start..start + (w * 4) as usize]);
        }
        drop(data);
        surface.read.unmap();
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
        let panes = [
            Pane { x: 10.0, y: 12.0, w: 44.0, h: 28.0, radius: 12.0 },
            Pane { x: 62.0, y: 12.0, w: 44.0, h: 28.0, radius: 12.0 },
            Pane { x: 114.0, y: 12.0, w: 34.0, h: 28.0, radius: 10.0 },
        ];
        let many = liquid.render_many(&content, w, h, &panes, 1.0, false, 6.0, [0.96, 0.94, 0.88, 0.25]).expect("liquid-rust scene");
        assert_eq!(many.len(), content.len());
        assert_ne!(many, out, "the three-pane scene must differ from one pane");
    }
}
