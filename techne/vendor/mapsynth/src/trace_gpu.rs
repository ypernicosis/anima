// SPDX-License-Identifier: MPL-2.0
//! Draws a [`Tracing`] on the graphics card: once into ordinary compressed textures ([`Maps`]), or
//! through [`TRACE_WGSL`] in any shader of your own.
//!
//! ```no_run
//! # fn load(device: &wgpu::Device, queue: &wgpu::Queue, file: &[u8]) -> Option<()> {
//! let drawing = mapsynth::trace::Tracing::unpack(file)?;
//! let press = mapsynth::trace_gpu::Press::new(device);
//! let recipe = press.load(device, queue, &drawing);
//! let maps = press.bake(device, queue, &recipe, 1024); // sample them like any PBR texture
//! # Some(()) }
//! ```
use crate::trace::{CELLS, Tracing};
use wgpu::util::DeviceExt;
use wgpu::{TextureFormat as F, TextureUsages as U};

/// `trace_look`, `trace_height` and `trace_extra`. Goes after [`TRACE_BINDINGS_WGSL`].
pub const TRACE_WGSL: &str = include_str!("shaders/trace.wgsl");
/// The bindings of [`Recipe::bind`], as group 1.
pub const TRACE_BINDINGS_WGSL: &str = "
@group(1) @binding(0) var<uniform> trace_info: TraceInfo;
@group(1) @binding(1) var trace_stones: texture_2d<f32>;
@group(1) @binding(2) var trace_cells: texture_2d<u32>;
@group(1) @binding(3) var trace_soft: texture_2d_array<f32>;
@group(1) @binding(4) var trace_smooth: sampler;
";
const BAKE: &str = include_str!("shaders/trace_bake.wgsl");
const MIPS: &str = include_str!("shaders/trace_mips.wgsl");
const SQUEEZE: &str = include_str!("shaders/trace_squeeze.wgsl");
/// What the three textures are drawn as, and what they are packed to.
const PLAIN: [F; 3] = [F::Rgba8UnormSrgb, F::Rg8Unorm, F::Rgba8Unorm];
const PACKED: [F; 3] = [F::Bc3RgbaUnormSrgb, F::Bc5RgUnorm, F::Bc1RgbaUnorm];

/// Metres after which the grain textures of [`Press::grain`] repeat, `TRACE_GRAIN` in the shader.
pub const GRAIN: f32 = 0.1;

/// Colour with the edge in alpha; normal; roughness, openness and height (in units of 2 cm).
#[derive(Debug)]
pub struct Maps {
    /// The textures, in that order, with all their levels.
    pub textures: [wgpu::Texture; 3],
    /// What they take on the card, bytes.
    pub bytes: u64,
}

impl Maps {
    /// A view of each.
    pub fn views(&self) -> [wgpu::TextureView; 3] {
        self.textures.each_ref().map(|t| t.create_view(&Default::default()))
    }
}

/// A tracing on the card.
#[derive(Debug)]
pub struct Recipe {
    /// Bind this as group 1.
    pub bind: wgpu::BindGroup,
    /// What it takes, bytes.
    pub bytes: u64,
    // the same, with the grain textures' size in place of its own
    grain: wgpu::BindGroup,
    grain_info: wgpu::Buffer,
}

/// The pipelines that load and bake.
#[derive(Debug)]
pub struct Press {
    /// Layout of [`Recipe::bind`].
    pub layout: wgpu::BindGroupLayout,
    three: wgpu::BindGroupLayout,
    draw: wgpu::RenderPipeline,
    grain: wgpu::RenderPipeline,
    halve: wgpu::RenderPipeline,
    squeeze: Option<wgpu::ComputePipeline>,
}

fn texture(device: &wgpu::Device, size: [u32; 3], levels: u32, format: F, usage: U) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("trace"),
        size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: size[2] },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

/// One level of a texture.
fn level(t: &wgpu::Texture, l: u32) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor { base_mip_level: l, mip_level_count: Some(1), ..Default::default() })
}

/// Halves sRGB texels in linear light, for the colour meshes.
fn half(v: &[[u8; 4]]) -> Vec<[u8; 4]> {
    use crate::material::{from_srgb, to_srgb};
    let n = v.len().isqrt();
    (0..n * n / 4)
        .map(|i| {
            let (x, y) = (i % (n / 2) * 2, i / (n / 2) * 2);
            let four = [y * n + x, y * n + x + 1, (y + 1) * n + x, (y + 1) * n + x + 1].map(|k| v[k]);
            std::array::from_fn(|k| {
                let s = four.iter().map(|c| if k < 3 { from_srgb(c[k] as f32 / 255.0) } else { c[k] as f32 / 255.0 }).sum::<f32>() / 4.0;
                ((if k < 3 { to_srgb(s) } else { s }) * 255.0 + 0.5) as u8
            })
        })
        .collect()
}

impl Press {
    /// Compiles what is needed. Textures are compressed when the device has
    /// `TEXTURE_COMPRESSION_BC`.
    pub fn new(device: &wgpu::Device) -> Self {
        let entry = |binding, stages, ty| wgpu::BindGroupLayoutEntry { binding, visibility: stages, ty, count: None };
        let image = |sample_type, view_dimension| wgpu::BindingType::Texture { sample_type, view_dimension, multisampled: false };
        let (flat, many) = (wgpu::TextureViewDimension::D2, wgpu::TextureViewDimension::D2Array);
        let exact = wgpu::TextureSampleType::Float { filterable: false };
        let both = wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("trace recipe"),
            entries: &[
                entry(0, both, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(1, both, image(exact, flat)),
                entry(2, both, image(wgpu::TextureSampleType::Uint, flat)),
                entry(3, both, image(wgpu::TextureSampleType::Float { filterable: true }, many)),
                entry(4, both, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let three = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("trace level"), entries: &[0, 1, 2].map(|b| entry(b, wgpu::ShaderStages::FRAGMENT, image(exact, flat))) });
        let none = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[] });
        let render = |source: String, entry_point, layouts: &[Option<&wgpu::BindGroupLayout>]| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(entry_point), source: wgpu::ShaderSource::Wgsl(source.into()) });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry_point),
                layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: layouts, immediate_size: 0 })),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("whole"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(entry_point), compilation_options: Default::default(), targets: &PLAIN.map(|f| Some(f.into())) }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let draw = render(format!("{TRACE_BINDINGS_WGSL}{TRACE_WGSL}{BAKE}"), "draw", &[Some(&none), Some(&layout)]);
        let grain = render(format!("{TRACE_BINDINGS_WGSL}{TRACE_WGSL}{BAKE}"), "grain", &[Some(&none), Some(&layout)]);
        // the vertex stage and the packing come with the bake shader; only its `draw` needs a recipe
        let halve = render(format!("{}{MIPS}", without_draw(BAKE)), "halve", &[Some(&three)]);
        let squeeze = device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC).then(|| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("squeeze"), source: wgpu::ShaderSource::Wgsl(SQUEEZE.into()) });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("squeeze"), layout: None, module: &module, entry_point: Some("squeeze"), compilation_options: Default::default(), cache: None })
        });
        Self { layout, three, draw, grain, halve, squeeze }
    }

    /// Puts a drawing on the card.
    pub fn load(&self, device: &wgpu::Device, queue: &wgpu::Queue, t: &Tracing) -> Recipe {
        let mut bytes = 0;
        let mut put = |tex: &wgpu::Texture, level: u32, layer: u32, data: &[u8]| {
            let (w, h) = ((tex.width() >> level).max(1), (tex.height() >> level).max(1));
            bytes += data.len() as u64;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: tex, mip_level: level, origin: wgpu::Origin3d { x: 0, y: 0, z: layer }, aspect: wgpu::TextureAspect::All },
                data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(data.len() as u32 / h), rows_per_image: Some(h) },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        };
        let usage = U::TEXTURE_BINDING | U::COPY_DST;
        let (wide, facts) = t.stone_texels();
        let stones = texture(device, [wide as u32, t.stones.len() as u32, 1], 1, F::Rgba32Float, usage);
        put(&stones, 0, 0, bytemuck::cast_slice(&facts));
        let cells = texture(device, [CELLS as u32, CELLS as u32, 1], 1, F::Rgba8Uint, usage);
        put(&cells, 0, 0, bytemuck::cast_slice(&t.cells()));
        let soft = texture(device, [t.mesh as u32, t.mesh as u32, 2], t.mesh.ilog2() + 1, F::Rgba8UnormSrgb, usage);
        for (layer, mesh) in [&t.face, &t.bed].into_iter().enumerate() {
            let mut m = mesh.clone();
            for l in 0..soft.mip_level_count() {
                put(&soft, l, layer as u32, bytemuck::cast_slice(&m));
                m = half(&m);
            }
        }
        let mut info = [t.size, CELLS as f32, t.bed_high, t.bed_rough, t.bed_turn[0], t.bed_turn[1], t.bed_turn[2], t.rugged[0], t.rugged[1], t.mesh as f32, 0.0, 0.0];
        let fixed = |info: &[f32; 12]| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("trace info"), contents: bytemuck::cast_slice(info), usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST });
        let whole = fixed(&info);
        info[0] = GRAIN;
        let grain_info = fixed(&info);
        let smooth = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let bind = |info: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("trace recipe"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: info.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view(&stones)) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&view(&cells)) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&view(&soft)) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&smooth) },
                ],
            })
        };
        Recipe { bind: bind(&whole), bytes: bytes + 96, grain: bind(&grain_info), grain_info }
    }

    /// Draws a recipe into textures `n` texels wide (a power of two), all levels and compression
    /// included.
    pub fn bake(&self, device: &wgpu::Device, queue: &wgpu::Queue, recipe: &Recipe, n: u32) -> Maps {
        let (enc, plain) = self.fresh(device, recipe, n);
        self.finish(device, queue, enc, plain)
    }

    /// Draws the grain that textures with texels `texel` metres wide have no room for into three more, `n`
    /// texels wide, that cover [`GRAIN`] metres. `trace_grain` puts them over the others.
    pub fn grain(&self, device: &wgpu::Device, queue: &wgpu::Queue, recipe: &Recipe, texel: f32, n: u32) -> Maps {
        queue.write_buffer(&recipe.grain_info, 40, bytemuck::bytes_of(&texel));
        let plain = self.blank(device, n);
        let mut enc = device.create_command_encoder(&Default::default());
        self.pass(&mut enc, &plain, 0, &self.grain, |p| p.set_bind_group(1, &recipe.grain, &[]));
        self.finish(device, queue, enc, plain)
    }

    /// The largest level alone and uncompressed, to copy out of: colour, normal and the rest, as
    /// `rgba8unorm-srgb`, `rg8unorm` and `rgba8unorm`.
    pub fn plain(&self, device: &wgpu::Device, queue: &wgpu::Queue, recipe: &Recipe, n: u32) -> [wgpu::Texture; 3] {
        let (enc, plain) = self.fresh(device, recipe, n);
        queue.submit([enc.finish()]);
        plain
    }

    fn fresh(&self, device: &wgpu::Device, recipe: &Recipe, n: u32) -> (wgpu::CommandEncoder, [wgpu::Texture; 3]) {
        let plain = self.blank(device, n);
        let mut enc = device.create_command_encoder(&Default::default());
        self.pass(&mut enc, &plain, 0, &self.draw, |p| p.set_bind_group(1, &recipe.bind, &[]));
        (enc, plain)
    }

    /// The same for finished pictures, such as a scan: colour and edge, normal, and roughness,
    /// openness and height, `n` texels wide.
    pub fn upload(&self, device: &wgpu::Device, queue: &wgpu::Queue, n: u32, color: &[[u8; 4]], normal: &[[u8; 2]], rest: &[[u8; 4]]) -> Maps {
        let plain = self.blank(device, n);
        for (t, data) in plain.iter().zip([bytemuck::cast_slice(color), bytemuck::cast_slice(normal), bytemuck::cast_slice(rest)]) {
            let data: &[u8] = data;
            queue.write_texture(t.as_image_copy(), data, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(data.len() as u32 / n), rows_per_image: Some(n) }, wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 });
        }
        self.finish(device, queue, device.create_command_encoder(&Default::default()), plain)
    }

    fn blank(&self, device: &wgpu::Device, n: u32) -> [wgpu::Texture; 3] {
        assert!(n.is_power_of_two() && n >= 4, "a power of two");
        PLAIN.map(|f| texture(device, [n, n, 1], n.ilog2() + 1, f, U::TEXTURE_BINDING | U::RENDER_ATTACHMENT | U::COPY_DST | U::COPY_SRC))
    }

    fn pass(&self, enc: &mut wgpu::CommandEncoder, to: &[wgpu::Texture; 3], l: u32, pipe: &wgpu::RenderPipeline, bind: impl FnOnce(&mut wgpu::RenderPass<'_>)) {
        let views = to.each_ref().map(|t| level(t, l));
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("trace bake"),
            color_attachments: &views
                .each_ref()
                .map(|view| Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })),
            ..Default::default()
        });
        pass.set_pipeline(pipe);
        bind(&mut pass);
        pass.draw(0..3, 0..1);
    }

    /// Smaller levels and, where the card has it, compression.
    fn finish(&self, device: &wgpu::Device, queue: &wgpu::Queue, mut enc: wgpu::CommandEncoder, plain: [wgpu::Texture; 3]) -> Maps {
        let n = plain[0].width();
        let levels = n.ilog2() + 1;
        for l in 1..levels {
            let from = plain.each_ref().map(|t| level(t, l - 1));
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.three, entries: &[0, 1, 2].map(|i| wgpu::BindGroupEntry { binding: i as u32, resource: wgpu::BindingResource::TextureView(&from[i]) }) });
            self.pass(&mut enc, &plain, l, &self.halve, |p| p.set_bind_group(0, &bind, &[]));
        }
        let texels: u64 = (0..levels).map(|l| (n as u64 >> l).pow(2)).sum();
        let Some(squeeze) = &self.squeeze else {
            queue.submit([enc.finish()]);
            return Maps { textures: plain, bytes: texels * 10 };
        };
        let packed = PACKED.map(|f| texture(device, [n, n, 1], levels, f, U::TEXTURE_BINDING | U::COPY_DST | U::COPY_SRC));
        let mut bytes = 0;
        for l in 0..levels {
            let side = (n >> l).div_ceil(4);
            // rows of a copy start every 256 bytes
            let wide = (side * 16).next_multiple_of(256);
            let one = (wide * side) as u64;
            bytes += (side * side) as u64 * 40;
            let rows = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&[wide / 4, 0, wide * side / 4, wide * side / 2]), usage: wgpu::BufferUsages::UNIFORM });
            let blocks = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: one * 3, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
            let from = plain.each_ref().map(|t| level(t, l));
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &squeeze.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&from[0]) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&from[1]) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&from[2]) },
                    wgpu::BindGroupEntry { binding: 3, resource: rows.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: blocks.as_entire_binding() },
                ],
            });
            {
                let mut pass = enc.begin_compute_pass(&Default::default());
                pass.set_pipeline(squeeze);
                pass.set_bind_group(0, &bind, &[]);
                pass.dispatch_workgroups(side.div_ceil(8), side.div_ceil(8), 1);
            }
            for (k, t) in packed.iter().enumerate() {
                enc.copy_buffer_to_texture(
                    wgpu::TexelCopyBufferInfo { buffer: &blocks, layout: wgpu::TexelCopyBufferLayout { offset: one * k as u64, bytes_per_row: Some(wide), rows_per_image: Some(side) } },
                    wgpu::TexelCopyTextureInfo { texture: t, mip_level: l, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                    wgpu::Extent3d { width: side * 4, height: side * 4, depth_or_array_layers: 1 },
                );
            }
        }
        queue.submit([enc.finish()]);
        Maps { textures: packed, bytes }
    }
}

/// The bake shader up to its `draw`.
fn without_draw(s: &str) -> &str {
    &s[..s.find("@fragment fn draw").expect("the shader has it")]
}
