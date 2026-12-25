use std::collections::HashMap;

use kelvin_engine::settings::eda_3d_viewer_settings::Eda3dViewerSettings;

use super::circle_texture::{circle_texture, SIZE_OF_CIRCLE_TEXTURE};
use super::grid::LineSegment;
use super::layer_triangles::Vertex;
use super::model_3d::ModelVertex;
use super::render_3d_opengl::{Command, DrawUniform, Frame, FrameUniform, PipelineKey, SceneLists, Step};
use super::spheres_gizmo::sphere_vertices;

pub const DEPTH_STENCIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
pub const SAMPLE_COUNT: u32 = 4;

pub const SAMPLE_COUNTS: [u32; 4] = [1, 2, SAMPLE_COUNT, 8];

pub fn sample_count(cfg: &Eda3dViewerSettings, is_moving: bool) -> u32 {
    if is_moving && cfg.render_opengl_aa_disable_on_move {
        return 1;
    }
    SAMPLE_COUNTS[usize::try_from(cfg.render_opengl_aa_mode).unwrap_or(0).min(SAMPLE_COUNTS.len() - 1)]
}

pub struct Renderer3d {
    color_format: wgpu::TextureFormat,
    sample_count: u32,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    background: wgpu::RenderPipeline,
    clear_stencil: wgpu::RenderPipeline,
    frame_buffer: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    draw_layout: wgpu::BindGroupLayout,
    draw_buffer: wgpu::Buffer,
    draw_bind_group: wgpu::BindGroup,
    draw_stride: u64,
    vertex_buffers: Vec<wgpu::Buffer>,
    chunk_vertices: u32,
    model_pipelines: [wgpu::RenderPipeline; 2],
    model_buffers: Option<(wgpu::Buffer, wgpu::Buffer)>,
    line_pipelines: [wgpu::RenderPipeline; 2],
    line_buffer: Option<wgpu::Buffer>,
    navigator: Navigator,
}

struct Navigator {
    frame_buffer: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    clear_depth: wgpu::RenderPipeline,
    triangles: wgpu::RenderPipeline,
    labels: wgpu::RenderPipeline,
    sphere: wgpu::Buffer,
    sphere_vertices: u32,
    rings: Option<wgpu::Buffer>,
    lines: Option<wgpu::Buffer>,
}

fn write_buffer(device: &wgpu::Device, queue: &wgpu::Queue, slot: &mut Option<wgpu::Buffer>, label: &str, bytes: &[u8], usage: wgpu::BufferUsages) {
    if slot.as_ref().is_none_or(|buffer| buffer.size() != bytes.len() as u64) {
        *slot = Some(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes.len() as u64,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
    }
    queue.write_buffer(slot.as_ref().expect("made above"), 0, bytes);
}

fn chunk_vertices(device: &wgpu::Device) -> u32 {
    let vertices = device.limits().max_buffer_size / std::mem::size_of::<Vertex>() as u64;
    (vertices.min(u64::from(u32::MAX)) as u32) / 3 * 3
}

fn stencil(compare: wgpu::CompareFunction, pass_op: wgpu::StencilOperation, read_mask: u32, write_mask: u32) -> wgpu::StencilState {
    let face = wgpu::StencilFaceState { compare, fail_op: wgpu::StencilOperation::Keep, depth_fail_op: wgpu::StencilOperation::Keep, pass_op };
    wgpu::StencilState { front: face, back: face, read_mask, write_mask }
}

fn draw_buffer(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, stride: u64, count: u64) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("model3d draws"),
        size: stride * count.max(1),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("model3d draws"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size: wgpu::BufferSize::new(std::mem::size_of::<DrawUniform>() as u64),
            }),
        }],
    });
    (buffer, bind_group)
}

impl Renderer3d {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, color_format: wgpu::TextureFormat, sample_count: u32) -> Renderer3d {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("model3d"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/model3d.wgsl").into()),
        });
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("model3d frame"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("model3d draw"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: None },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("model3d"),
            bind_group_layouts: &[Some(&frame_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        let size = wgpu::Extent3d { width: SIZE_OF_CIRCLE_TEXTURE, height: SIZE_OF_CIRCLE_TEXTURE, depth_or_array_layers: 1 };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("model3d circle"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &circle_texture(),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE_OF_CIRCLE_TEXTURE), rows_per_image: None },
            size,
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("model3d circle"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("model3d frame"),
            size: std::mem::size_of::<FrameUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let circle_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let frame_bind_group = |label: &str, buffer: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &frame_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&circle_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                ],
            })
        };
        let navigator_frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("model3d navigator frame"),
            size: std::mem::size_of::<FrameUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let navigator_frame_bind_group = frame_bind_group("model3d navigator frame", &navigator_frame_buffer);
        let frame_bind_group = frame_bind_group("model3d frame", &frame_buffer);
        let alignment = u64::from(device.limits().min_uniform_buffer_offset_alignment);
        let draw_stride = (std::mem::size_of::<DrawUniform>() as u64).next_multiple_of(alignment);
        let (draw_buffer, draw_bind_group) = draw_buffer(device, &draw_layout, draw_stride, 1);
        let quad = |label: &str, depth_stencil: wgpu::StencilState, write_mask: wgpu::ColorWrites| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_quad"), compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_STENCIL_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: depth_stencil,
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState { count: sample_count, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_quad"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: color_format, blend: None, write_mask })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let model_pipeline = |transparent: bool| model_pipeline(device, &layout, &shader, color_format, sample_count, transparent);
        let model_pipelines = [model_pipeline(false), model_pipeline(true)];
        let line_pipeline = |compare: wgpu::CompareFunction, depth_write: bool| line_pipeline(device, &layout, &shader, color_format, sample_count, compare, depth_write);
        let line_pipelines = [line_pipeline(wgpu::CompareFunction::Less, false), line_pipeline(wgpu::CompareFunction::Less, true)];
        let sphere = sphere_vertices();
        let navigator = Navigator {
            frame_buffer: navigator_frame_buffer,
            frame_bind_group: navigator_frame_bind_group,
            clear_depth: clear_depth_pipeline(device, &layout, &shader, color_format, sample_count),
            triangles: navigator_pipeline(device, &layout, &shader, color_format, sample_count),
            labels: line_pipeline(wgpu::CompareFunction::Always, false),
            sphere: {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("model3d navigator sphere"),
                    size: std::mem::size_of_val(sphere.as_slice()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&sphere));
                buffer
            },
            sphere_vertices: sphere.len() as u32,
            rings: None,
            lines: None,
        };
        let background = quad("model3d background", stencil(wgpu::CompareFunction::Always, wgpu::StencilOperation::Keep, 0, 0), wgpu::ColorWrites::ALL);
        let clear_stencil = quad(
            "model3d clear stencil",
            stencil(wgpu::CompareFunction::Always, wgpu::StencilOperation::Replace, 0xff, 0xff),
            wgpu::ColorWrites::empty(),
        );
        Renderer3d {
            color_format,
            sample_count,
            shader,
            layout,
            pipelines: HashMap::new(),
            background,
            clear_stencil,
            frame_buffer,
            frame_bind_group,
            draw_layout,
            draw_buffer,
            draw_bind_group,
            draw_stride,
            vertex_buffers: Vec::new(),
            chunk_vertices: chunk_vertices(device),
            model_pipelines,
            model_buffers: None,
            line_pipelines,
            line_buffer: None,
            navigator,
        }
    }

    fn pipeline(&self, device: &wgpu::Device, key: PipelineKey) -> wgpu::RenderPipeline {
        use wgpu::{CompareFunction as C, StencilOperation as S};
        let (depth_compare, depth_write, stencil_state, cull, write_mask) = match key.step {
            Step::Plain => (C::Less, true, stencil(C::Always, S::Keep, 0, 0), wgpu::Face::Back, wgpu::ColorWrites::ALL),
            Step::Mark => (C::Always, false, stencil(C::Always, S::Replace, 0xff, 0xff), wgpu::Face::Back, wgpu::ColorWrites::empty()),
            Step::CulledBot => (C::Less, true, stencil(C::Equal, S::Keep, 1, 0xff), wgpu::Face::Back, wgpu::ColorWrites::ALL),
            Step::CulledTop => (C::Less, true, stencil(C::NotEqual, S::IncrementClamp, 3, 0xff), wgpu::Face::Back, wgpu::ColorWrites::ALL),
            Step::CulledSubtractMiddle => (C::Less, true, stencil(C::GreaterEqual, S::Keep, 3, 0xff), wgpu::Face::Front, wgpu::ColorWrites::ALL),
        };
        let (factor, units) = key.offset.factor_units();
        let blend = key.blend.then_some(wgpu::BlendState::ALPHA_BLENDING);
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("model3d"),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState { front_face: wgpu::FrontFace::Ccw, cull_mode: Some(cull), ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_STENCIL_FORMAT,
                depth_write_enabled: Some(depth_write),
                depth_compare: Some(depth_compare),
                stencil: stencil_state,
                bias: wgpu::DepthBiasState { constant: units, slope_scale: factor, clamp: 0.0 },
            }),
            multisample: wgpu::MultisampleState { count: self.sample_count, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: self.color_format, blend, write_mask })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    pub fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, lists: &SceneLists) {
        self.vertex_buffers = lists
            .vertices
            .chunks(self.chunk_vertices as usize)
            .map(|chunk| {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("model3d vertices"),
                    size: std::mem::size_of_val(chunk) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                queue.write_buffer(&buffer, 0, bytemuck::cast_slice(chunk));
                buffer
            })
            .collect();
        let buffer = |label: &str, bytes: &[u8], usage: wgpu::BufferUsages| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.len() as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        self.model_buffers = (!lists.model_indices.is_empty()).then(|| {
            (
                buffer("model3d model vertices", bytemuck::cast_slice(&lists.model_vertices), wgpu::BufferUsages::VERTEX),
                buffer("model3d model indices", bytemuck::cast_slice(&lists.model_indices), wgpu::BufferUsages::INDEX),
            )
        });
        self.line_buffer = (!lists.line_segments.is_empty())
            .then(|| buffer("model3d lines", bytemuck::cast_slice(&lists.line_segments), wgpu::BufferUsages::VERTEX));
    }

    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame) {
        queue.write_buffer(&self.frame_buffer, 0, bytemuck::bytes_of(&frame.uniform));
        let count = frame.draws.len().max(1) as u64;
        if self.draw_buffer.size() < self.draw_stride * count {
            (self.draw_buffer, self.draw_bind_group) = draw_buffer(device, &self.draw_layout, self.draw_stride, count.next_power_of_two());
        }
        let mut bytes = vec![0u8; (self.draw_stride * count) as usize];
        for (i, draw) in frame.draws.iter().enumerate() {
            let start = i * self.draw_stride as usize;
            bytes[start..start + std::mem::size_of::<DrawUniform>()].copy_from_slice(bytemuck::bytes_of(draw));
        }
        queue.write_buffer(&self.draw_buffer, 0, &bytes);
        if let Some(navigator) = &frame.navigator {
            let n = &mut self.navigator;
            queue.write_buffer(&n.frame_buffer, 0, bytemuck::bytes_of(&navigator.uniform));
            write_buffer(device, queue, &mut n.rings, "model3d navigator rings", bytemuck::cast_slice(&navigator.rings), wgpu::BufferUsages::VERTEX);
            write_buffer(device, queue, &mut n.lines, "model3d navigator lines", bytemuck::cast_slice(&navigator.lines), wgpu::BufferUsages::VERTEX);
        }
        for command in &frame.commands {
            if let Command::Draw { key, .. } = command
                && !self.pipelines.contains_key(key)
            {
                let pipeline = self.pipeline(device, *key);
                self.pipelines.insert(*key, pipeline);
            }
        }
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, frame: &Frame) {
        pass.set_bind_group(0, &self.frame_bind_group, &[]);
        pass.set_bind_group(1, &self.draw_bind_group, &[0]);
        let mut bound = None;
        for command in &frame.commands {
            match command {
                Command::Background => {
                    pass.set_pipeline(&self.background);
                    pass.draw(0..6, 0..1);
                }
                Command::ClearStencil => {
                    pass.set_pipeline(&self.clear_stencil);
                    pass.set_stencil_reference(0);
                    pass.draw(0..6, 0..1);
                }
                Command::Draw { key, uniform, vertices, stencil_reference } => {
                    pass.set_pipeline(&self.pipelines[key]);
                    pass.set_bind_group(1, &self.draw_bind_group, &[(u64::from(*uniform) * self.draw_stride) as u32]);
                    pass.set_stencil_reference(*stencil_reference);
                    let chunks = vertices.start / self.chunk_vertices..vertices.end.div_ceil(self.chunk_vertices);
                    for chunk in chunks {
                        let base = chunk * self.chunk_vertices;
                        let range = vertices.start.max(base) - base..vertices.end.min(base + self.chunk_vertices) - base;
                        if range.is_empty() {
                            continue;
                        }
                        if bound != Some(chunk) {
                            pass.set_vertex_buffer(0, self.vertex_buffers[chunk as usize].slice(..));
                            bound = Some(chunk);
                        }
                        pass.draw(range, 0..1);
                    }
                }
                Command::DrawModel { transparent, uniform, indices } => {
                    let Some((vertex_buffer, index_buffer)) = &self.model_buffers else { continue };
                    pass.set_pipeline(&self.model_pipelines[usize::from(*transparent)]);
                    pass.set_bind_group(1, &self.draw_bind_group, &[(u64::from(*uniform) * self.draw_stride) as u32]);
                    pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                    pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(indices.clone(), 0, 0..1);
                    bound = None;
                }
                Command::DrawLines { depth_write, uniform, lines } => {
                    let Some(line_buffer) = &self.line_buffer else { continue };
                    pass.set_pipeline(&self.line_pipelines[usize::from(*depth_write)]);
                    pass.set_bind_group(1, &self.draw_bind_group, &[(u64::from(*uniform) * self.draw_stride) as u32]);
                    pass.set_vertex_buffer(0, line_buffer.slice(..));
                    pass.draw(0..6, lines.clone());
                    bound = None;
                }
                Command::Navigator { viewport } => {
                    let [x, y, width, height] = viewport.map(|v| v as f32);
                    pass.set_viewport(x, y, width, height, 0.0, 1.0);
                    pass.set_bind_group(0, &self.navigator.frame_bind_group, &[]);
                    pass.set_pipeline(&self.navigator.clear_depth);
                    pass.draw(0..6, 0..1);
                }
                Command::NavigatorSphere { uniform } => {
                    pass.set_pipeline(&self.navigator.triangles);
                    pass.set_bind_group(1, &self.draw_bind_group, &[(u64::from(*uniform) * self.draw_stride) as u32]);
                    pass.set_vertex_buffer(0, self.navigator.sphere.slice(..));
                    pass.draw(0..self.navigator.sphere_vertices, 0..1);
                    bound = None;
                }
                Command::NavigatorRing { uniform, vertices } => {
                    let Some(rings) = &self.navigator.rings else { continue };
                    pass.set_pipeline(&self.navigator.triangles);
                    pass.set_bind_group(1, &self.draw_bind_group, &[(u64::from(*uniform) * self.draw_stride) as u32]);
                    pass.set_vertex_buffer(0, rings.slice(..));
                    pass.draw(vertices.clone(), 0..1);
                    bound = None;
                }
                Command::NavigatorLines { depth_test, uniform, lines } => {
                    let Some(buffer) = &self.navigator.lines else { continue };
                    pass.set_pipeline(if *depth_test { &self.line_pipelines[1] } else { &self.navigator.labels });
                    pass.set_bind_group(1, &self.draw_bind_group, &[(u64::from(*uniform) * self.draw_stride) as u32]);
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..6, lines.clone());
                    bound = None;
                }
            }
        }
    }
}

fn clear_depth_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    color_format: wgpu::TextureFormat,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("model3d navigator clear depth"),
        layout: Some(layout),
        vertex: wgpu::VertexState { module: shader, entry_point: Some("vs_clear_depth"), compilation_options: Default::default(), buffers: &[] },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_STENCIL_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: stencil(wgpu::CompareFunction::Always, wgpu::StencilOperation::Keep, 0, 0),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState { count: sample_count, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_quad"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: color_format, blend: None, write_mask: wgpu::ColorWrites::empty() })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn navigator_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    color_format: wgpu::TextureFormat,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("model3d navigator"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &attributes,
            })],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_STENCIL_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: stencil(wgpu::CompareFunction::Always, wgpu::StencilOperation::Keep, 0, 0),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState { count: sample_count, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: color_format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn line_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    color_format: wgpu::TextureFormat,
    sample_count: u32,
    depth_compare: wgpu::CompareFunction,
    depth_write: bool,
) -> wgpu::RenderPipeline {
    let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("model3d lines"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_line"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<LineSegment>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attributes,
            })],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_STENCIL_FORMAT,
            depth_write_enabled: Some(depth_write),
            depth_compare: Some(depth_compare),
            stencil: stencil(wgpu::CompareFunction::Always, wgpu::StencilOperation::Keep, 0, 0),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState { count: sample_count, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_model"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn model_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    color_format: wgpu::TextureFormat,
    sample_count: u32,
    transparent: bool,
) -> wgpu::RenderPipeline {
    let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Unorm8x4];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("model3d model"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_model"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<ModelVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &attributes,
            })],
        },
        primitive: wgpu::PrimitiveState { front_face: wgpu::FrontFace::Ccw, cull_mode: Some(wgpu::Face::Back), ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_STENCIL_FORMAT,
            depth_write_enabled: Some(!transparent),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: stencil(wgpu::CompareFunction::Always, wgpu::StencilOperation::Keep, 0, 0),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState { count: sample_count, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_model"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: transparent.then_some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

