//! The GPU engine (Metal through wgpu): fluid, volume, character, composite.
//!
//! The CPU path stays for the film exporter; this is the real-time one.

#![allow(clippy::too_many_arguments)]

use wgpu::util::DeviceExt;

use crate::fluid::Fluid;
use crate::gltf::{Anim, Glb};
use crate::math::{v3, M4, V3};
use crate::render::Look;
use crate::shaders;
use bytemuck;

pub const FLUID_N: usize = 160;
pub const VOL_X: usize = 256;
pub const VOL_Y: usize = 80;
pub const VOL_Z: usize = 256;

fn m4_to_wgsl(m: &M4) -> [[f32; 4]; 4] {
    [
        [m.m[0], m.m[4], m.m[8], m.m[12]],
        [m.m[1], m.m[5], m.m[9], m.m[13]],
        [m.m[2], m.m[6], m.m[10], m.m[14]],
        [m.m[3], m.m[7], m.m[11], m.m[15]],
    ]
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FluidParams {
    dt: f32,
    w: u32,
    h: u32,
    visc: f32,
    stir: f32,
    time: f32,
    pad0: f32,
    pad1: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct VolParams {
    nx: u32,
    ny: u32,
    nz: u32,
    frame: u32,
    minx: f32,
    miny: f32,
    minz: f32,
    time: f32,
    sizex: f32,
    sizey: f32,
    sizez: f32,
    fog_h: f32,
    span: f32,
    windx: f32,
    windz: f32,
    stir: f32,
    sunx: f32,
    suny: f32,
    sunz: f32,
    pad: f32,
    bias: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CamUniform {
    eye: [f32; 4],
    target: [f32; 4],
    sun: [f32; 4],
    sun_color: [f32; 4],
    sky: [f32; 4],
    ground: [f32; 4],
    misc: [f32; 4],
    misc2: [f32; 4],
    vol: [f32; 4],
    vol2: [f32; 4],
    misc3: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CharUniform {
    vp: [[f32; 4]; 4],
    model: [[f32; 4]; 4],
    eye: [f32; 4],
    sun: [f32; 4],
    joints: [[[f32; 4]; 4]; 32],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ShadowUniform {
    vp: [[f32; 4]; 4],
    model: [[f32; 4]; 4],
    joints: [[[f32; 4]; 4]; 32],
}

#[allow(dead_code)]
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub width: usize,
    pub height: usize,

    fluid_pipes: std::collections::HashMap<&'static str, wgpu::ComputePipeline>,
    fluid_layout: wgpu::BindGroupLayout,
    fluid_uniform: wgpu::Buffer,
    fluid_src: wgpu::Buffer,
    bufs: [wgpu::Buffer; 7], // u, v, d, u2, v2, d2, aux
    fluid_bg: [wgpu::BindGroup; 2],
    pres: [wgpu::Buffer; 2],

    vol_pipe_build: wgpu::ComputePipeline,
    vol_pipe_light: wgpu::ComputePipeline,
    vol_bg_build: wgpu::BindGroup,
    vol_bg_light: wgpu::BindGroup,
    vol_bg_light2: wgpu::BindGroup,
    vol_bg_light3: wgpu::BindGroup,
    vol_uniform: wgpu::Buffer,
    vol_light_uniform: wgpu::Buffer,
    vol_light_uniform2: wgpu::Buffer,
    vol_light_uniform3: wgpu::Buffer,
    dens_tex: wgpu::Texture,
    vis_tex: wgpu::Texture,
    vis2_tex: wgpu::Texture,
    vis3_tex: wgpu::Texture,
    dens_view: wgpu::TextureView,
    vis_view: wgpu::TextureView,
    vis2_view: wgpu::TextureView,
    vis3_view: wgpu::TextureView,

    comp_pipe: wgpu::RenderPipeline,
    comp_bg: wgpu::BindGroup,
    comp_layout: wgpu::BindGroupLayout,
    cam_uniform: wgpu::Buffer,
    light_vp_uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    char_col: wgpu::Texture,
    char_dep: wgpu::Texture,
    char_col_view: wgpu::TextureView,
    char_dep_view: wgpu::TextureView,
    shadow_tex: wgpu::Texture,
    shadow_view: wgpu::TextureView,
    z_tex: wgpu::Texture,
    z_view: wgpu::TextureView,
    char_layout: wgpu::BindGroupLayout,
    char_uniform: wgpu::Buffer,
    shadow_uniform: wgpu::Buffer,
    char_pipe: wgpu::RenderPipeline,
    shadow_pipe: wgpu::RenderPipeline,
    mesh: Option<GpuMesh>,
    paddle: Option<usize>,
    vol_min: V3,
    pub light_vp: M4,
    out_tex: wgpu::Texture,
    out_view: wgpu::TextureView,
    read_buf: wgpu::Buffer,
    read_px: usize,
}

impl Gpu {
    pub fn new(width: usize, height: usize) -> Option<Gpu> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL | wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))?;
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("motor"),
                required_features: wgpu::Features::empty(),
                required_limits: {
                    let mut l =
                        wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits());
                    l.max_storage_buffers_per_shader_stage = 16;
                    l
                },
            },
            None,
        ))
        .ok()?;

        let fsz = FLUID_N * FLUID_N;
        let mk = |label: &str, size: usize, read: bool| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (size * 4) as u64,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST
                    | if read {
                        wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::MAP_READ
                    } else {
                        wgpu::BufferUsages::empty()
                    },
                mapped_at_creation: false,
            })
        };
        let u = mk("u", fsz, false);
        let v = mk("v", fsz, false);
        let d = mk("d", fsz, false);
        let u2 = mk("u2", fsz, false);
        let v2 = mk("v2", fsz, false);
        let d2 = mk("d2", fsz, false);
        let aux = mk("aux", fsz, false);
        let bufs = [u, v, d, u2, v2, d2, aux];

        let fluid_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fluid"),
            source: wgpu::ShaderSource::Wgsl(shaders::FLUID.into()),
        });
        let fluid_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fluid"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let fluid_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fluid"),
            bind_group_layouts: &[&fluid_layout],
            push_constant_ranges: &[],
        });
        let mk_pipe = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&fluid_pl),
                module: &fluid_shader,
                entry_point: entry,
                compilation_options: Default::default(),
            })
        };
        // all the entry points share one pipeline layout; the shader names differ
        let mut fluid_pipes: std::collections::HashMap<&'static str, wgpu::ComputePipeline> =
            std::collections::HashMap::new();
        for e in [
            "advect_vel",
            "diverge",
            "jacobi",
            "subtract",
            "advect_dens",
            "copy_dens",
            "source",
        ] {
            fluid_pipes.insert(e, mk_pipe(e));
        }

        let fluid_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fluid-u"),
            size: std::mem::size_of::<FluidParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fluid_src = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fluid-src"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let pres_a = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pa"),
            size: (fsz * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pres_b = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pb"),
            size: (fsz * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fluid_bg0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fluid-bg"),
            layout: &fluid_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: fluid_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: bufs[0].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: bufs[1].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: bufs[2].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: bufs[3].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: bufs[4].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: bufs[5].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: bufs[6].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: pres_a.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: pres_b.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: fluid_src.as_entire_binding(),
                },
            ],
        });
        let fluid_bg = [
            fluid_bg0,
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fluid-bg-b"),
                layout: &fluid_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: fluid_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: bufs[0].as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: bufs[1].as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: bufs[2].as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: bufs[3].as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: bufs[4].as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: bufs[5].as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: bufs[6].as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: pres_b.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 9,
                        resource: pres_a.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 10,
                        resource: fluid_src.as_entire_binding(),
                    },
                ],
            }),
        ];
        let pres = [pres_a, pres_b];

        // ---- volume ---------------------------------------------------------
        let vol_size = wgpu::Extent3d {
            width: VOL_X as u32,
            height: VOL_Y as u32,
            depth_or_array_layers: VOL_Z as u32,
        };
        let mk3d = |label: &str| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: vol_size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let dens_tex = mk3d("dens");
        let vis_tex = mk3d("vis");
        let vis2_tex = mk3d("vis2");
        let vis3_tex = mk3d("vis3");
        let dens_view = dens_tex.create_view(&Default::default());
        let vis_view = vis_tex.create_view(&Default::default());
        let vis2_view = vis2_tex.create_view(&Default::default());
        let vis3_view = vis3_tex.create_view(&Default::default());

        let vol_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vol"),
            size: std::mem::size_of::<VolParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let vol_light_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vol-light"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let vol_light_uniform2 = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vol-light2"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let vol_light_uniform3 = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vol-light3"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let vol_dens_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vol-dens"),
            source: wgpu::ShaderSource::Wgsl(shaders::VOLUME_DENS.into()),
        });
        let vol_light_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vol-light"),
            source: wgpu::ShaderSource::Wgsl(shaders::VOLUME_LIGHT.into()),
        });
        let dens_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vol-dens"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        view_dimension: wgpu::TextureViewDimension::D3,
                    },
                    count: None,
                },
            ],
        });
        let dens_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vol-dens"),
            bind_group_layouts: &[&dens_bgl],
            push_constant_ranges: &[],
        });
        let light_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vol-light"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        view_dimension: wgpu::TextureViewDimension::D3,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let light_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vol-light"),
            bind_group_layouts: &[&light_bgl],
            push_constant_ranges: &[],
        });
        let vol_pipe_build = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("vol-dens"),
            layout: Some(&dens_pl),
            module: &vol_dens_mod,
            entry_point: "build",
            compilation_options: Default::default(),
        });
        let vol_pipe_light = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("vol-light"),
            layout: Some(&light_pl),
            module: &vol_light_mod,
            entry_point: "light_pass",
            compilation_options: Default::default(),
        });
        let vol_bg_build = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vol-b"),
            layout: &dens_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: vol_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: bufs[2].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&dens_view),
                },
            ],
        });
        let vol_bg_light = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vol-l"),
            layout: &light_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: vol_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&dens_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&vis_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: vol_light_uniform.as_entire_binding(),
                },
            ],
        });

        let vol_bg_light2 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vol-l2"),
            layout: &light_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: vol_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&dens_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&vis2_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: vol_light_uniform2.as_entire_binding(),
                },
            ],
        });

        let vol_bg_light3 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vol-l3"),
            layout: &light_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: vol_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&dens_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&vis3_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: vol_light_uniform3.as_entire_binding(),
                },
            ],
        });

        // ---- composite ------------------------------------------------------
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("lin"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let char_size = wgpu::Extent3d {
            width: width as u32,
            height: height as u32,
            depth_or_array_layers: 1,
        };
        let char_col = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("char-col"),
            size: char_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let char_dep = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("char-dep"),
            size: char_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let char_col_view = char_col.create_view(&Default::default());
        let char_dep_view = char_dep.create_view(&Default::default());
        let shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow"),
            size: wgpu::Extent3d {
                width: 256,
                height: 256,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_tex.create_view(&Default::default());
        let out_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("out"),
            size: char_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let out_view = out_tex.create_view(&Default::default());
        let read_px = width * height;
        let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read"),
            size: (read_px * 4) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let cam_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cam"),
            size: std::mem::size_of::<CamUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let light_vp_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("light-vp"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let comp_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("comp"),
            source: wgpu::ShaderSource::Wgsl(shaders::COMPOSITE.into()),
        });
        let comp_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("comp"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let comp_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("comp"),
            bind_group_layouts: &[&comp_layout],
            push_constant_ranges: &[],
        });
        let comp_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("comp"),
            layout: Some(&comp_pl),
            vertex: wgpu::VertexState {
                module: &comp_mod,
                entry_point: "vs",
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &comp_mod,
                entry_point: "fs",
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let comp_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("comp"),
            layout: &comp_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: cam_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&dens_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&vis_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&char_col_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&char_dep_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: light_vp_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(&vis2_view),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: wgpu::BindingResource::TextureView(&vis3_view),
                },
            ],
        });

        // ---- personagem -----------------------------------------------------
        let z_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("z"),
            size: char_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let z_view = z_tex.create_view(&Default::default());
        let char_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("char"),
            source: wgpu::ShaderSource::Wgsl(shaders::CHAR.into()),
        });
        let char_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("char"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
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
        let char_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("char"),
            bind_group_layouts: &[&char_layout],
            push_constant_ranges: &[],
        });
        let vbuf_layout = wgpu::VertexBufferLayout {
            array_stride: 64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 12,
                    shader_location: 1,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: 24,
                    shader_location: 2,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Uint32x4,
                    offset: 32,
                    shader_location: 3,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 48,
                    shader_location: 4,
                },
            ],
        };
        let depth_state = wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: Default::default(),
            bias: Default::default(),
        };
        let char_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("char"),
            layout: Some(&char_pl),
            vertex: wgpu::VertexState {
                module: &char_mod,
                entry_point: "vs",
                compilation_options: Default::default(),
                buffers: std::slice::from_ref(&vbuf_layout),
            },
            fragment: Some(wgpu::FragmentState {
                module: &char_mod,
                entry_point: "fs",
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::R32Float,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(depth_state.clone()),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let shadow_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow"),
            source: wgpu::ShaderSource::Wgsl(shaders::SHADOW.into()),
        });
        let shadow_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow"),
            layout: Some(&char_pl),
            vertex: wgpu::VertexState {
                module: &shadow_mod,
                entry_point: "vs",
                compilation_options: Default::default(),
                buffers: &[vbuf_layout],
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(depth_state),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let char_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("char-u"),
            size: std::mem::size_of::<CharUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow-u"),
            size: std::mem::size_of::<ShadowUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let g = Gpu {
            device,
            queue,
            width,
            height,
            fluid_pipes,
            fluid_layout,
            fluid_uniform,
            fluid_src,
            bufs,
            fluid_bg,
            pres,
            vol_pipe_build,
            vol_pipe_light,
            vol_bg_build,
            vol_bg_light,
            vol_bg_light2,
            vol_bg_light3,
            vol_uniform,
            vol_light_uniform,
            vol_light_uniform2,
            vol_light_uniform3,
            dens_tex,
            vis_tex,
            vis2_tex,
            vis3_tex,
            dens_view,
            vis_view,
            vis2_view,
            vis3_view,
            comp_pipe,
            comp_bg,
            comp_layout,
            cam_uniform,
            light_vp_uniform,
            sampler,
            char_col,
            char_dep,
            char_col_view,
            char_dep_view,
            shadow_tex,
            shadow_view,
            out_tex,
            out_view,
            read_buf,
            read_px,
            z_tex,
            z_view,
            char_layout,
            char_uniform,
            shadow_uniform,
            char_pipe,
            shadow_pipe,
            mesh: None,
            paddle: None,
            vol_min: v3(-15.0, -1.0, -15.0),
            light_vp: M4::identity(),
        };
        let _ = g.fluid_layout;
        Some(g)
    }
}

impl Gpu {
    fn dispatch(&self, enc: &mut wgpu::CommandEncoder, entry: &str, bg: usize, x: u32, y: u32) {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(entry),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.fluid_pipes[entry]);
        pass.set_bind_group(0, &self.fluid_bg[bg], &[]);
        pass.dispatch_workgroups(x, y, 1);
    }

    /// Fills the density buffer with the same seeded pattern the CPU engine uses.
    pub fn seed_fluid(&mut self) {
        let mut f = Fluid::new(FLUID_N, FLUID_N);
        let mut rng = 12345u32;
        let mut rand = || {
            rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
            (rng >> 8) as f32 / 16777216.0
        };
        for _ in 0..45 {
            let x = rand();
            let y = rand();
            let r = 0.02 + rand() * 0.07;
            let a = 0.15 + rand() * 0.55;
            f.add_density(x, y, r, a);
        }
        self.queue
            .write_buffer(&self.bufs[2], 0, bytemuck::cast_slice(&f.d));
        self.queue
            .write_buffer(&self.bufs[0], 0, bytemuck::cast_slice(&f.u));
        self.queue
            .write_buffer(&self.bufs[1], 0, bytemuck::cast_slice(&f.v));
    }

    /// One fluid substep, all on the GPU.
    pub fn step_fluid(&mut self, dt: f32, src: [f32; 4]) {
        let n = (FLUID_N as u32).div_ceil(8);
        let params = FluidParams {
            dt,
            w: FLUID_N as u32,
            h: FLUID_N as u32,
            visc: 0.0,
            stir: 1.0,
            time: 0.0,
            pad0: 0.0,
            pad1: 0.0,
        };
        self.queue
            .write_buffer(&self.fluid_uniform, 0, bytemuck::bytes_of(&params));
        self.queue
            .write_buffer(&self.fluid_src, 0, bytemuck::cast_slice(&src));

        let mut enc = self.device.create_command_encoder(&Default::default());
        self.dispatch(&mut enc, "advect_vel", 0, n, n);
        self.dispatch(&mut enc, "diverge", 0, n, n);
        for i in 0..20 {
            self.dispatch(&mut enc, "jacobi", i % 2, n, n);
        }
        self.dispatch(&mut enc, "subtract", 0, n, n);
        self.dispatch(&mut enc, "advect_dens", 0, n, n);
        self.dispatch(&mut enc, "copy_dens", 0, n, n);
        self.dispatch(&mut enc, "source", 0, n, n);
        self.queue.submit([enc.finish()]);
    }

    /// Adds density at one point (a separate dispatch, so a frame can have
    /// several emitters without paying for the whole step each time).
    pub fn add_source(&mut self, src: [f32; 4]) {
        self.queue
            .write_buffer(&self.fluid_src, 0, bytemuck::cast_slice(&src));
        let mut enc = self.device.create_command_encoder(&Default::default());
        let n = (FLUID_N as u32).div_ceil(8);
        self.dispatch(&mut enc, "source", 0, n, n);
        self.queue.submit([enc.finish()]);
    }

    /// Density + sun visibility into the two 3D textures.
    pub fn build_volume(&mut self, look: &Look, time: f32, frame: u32, centre: V3) {
        let p = VolParams {
            nx: VOL_X as u32,
            ny: VOL_Y as u32,
            nz: VOL_Z as u32,
            frame,
            minx: centre.x - 19.5,
            miny: -2.0,
            minz: centre.z - 19.5,
            time,
            sizex: 39.0,
            sizey: 12.0,
            sizez: 39.0,
            fog_h: look.fog_height,
            span: look.span,
            windx: look.wind.x,
            windz: look.wind.z,
            stir: look.stir,
            sunx: look.sun.x,
            suny: look.sun.y,
            sunz: look.sun.z,
            pad: look.density,
            bias: look.bias,
        };
        self.vol_min = v3(p.minx, p.miny, p.minz);
        self.queue
            .write_buffer(&self.vol_uniform, 0, bytemuck::bytes_of(&p));
        self.queue.write_buffer(
            &self.vol_light_uniform,
            0,
            bytemuck::cast_slice(&[look.sun.x, look.sun.y, look.sun.z, 0.0]),
        );
        self.queue.write_buffer(
            &self.vol_light_uniform2,
            0,
            bytemuck::cast_slice(&[-look.sun.x, look.sun.y, look.sun.z, 0.0]),
        );
        let s3 = v3(0.90, 0.28, 0.34).norm();
        self.queue.write_buffer(
            &self.vol_light_uniform3,
            0,
            bytemuck::cast_slice(&[s3.x, s3.y, s3.z, 0.0]),
        );
        let (x, y, z) = (
            (VOL_X as u32).div_ceil(4),
            (VOL_Y as u32).div_ceil(4),
            (VOL_Z as u32).div_ceil(4),
        );
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("vol"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.vol_pipe_build);
            pass.set_bind_group(0, &self.vol_bg_build, &[]);
            pass.dispatch_workgroups(x, y, z);
            pass.set_pipeline(&self.vol_pipe_light);
            pass.set_bind_group(0, &self.vol_bg_light, &[]);
            pass.dispatch_workgroups(x, y, z);
            // segundo bake: preenchimento espelhado, com sombra propria
            pass.set_bind_group(0, &self.vol_bg_light2, &[]);
            pass.dispatch_workgroups(x, y, z);
            // terceiro bake: direcao lateral, para sombrear so o termo ambiente
            pass.set_bind_group(0, &self.vol_bg_light3, &[]);
            pass.dispatch_workgroups(x, y, z);
        }
        self.queue.submit([enc.finish()]);
    }

    /// One panel at half the swapchain width, for the two-up film.
    pub fn frame_wide(
        &mut self,
        eye: V3,
        target: V3,
        look: &Look,
        char_pos: V3,
        exposure: f32,
    ) -> Vec<u32> {
        self.frame_w(eye, target, look, char_pos, exposure, self.width / 2)
    }

    /// Composites the frame on the GPU and returns the pixels as `0RGB` u32.
    pub fn frame(
        &mut self,
        eye: V3,
        target: V3,
        look: &Look,
        char_pos: V3,
        exposure: f32,
    ) -> Vec<u32> {
        self.frame_w(eye, target, look, char_pos, exposure, self.width)
    }

    fn frame_w(
        &mut self,
        eye: V3,
        target: V3,
        look: &Look,
        char_pos: V3,
        exposure: f32,
        width: usize,
    ) -> Vec<u32> {
        let w = width as u32;
        let h = self.height as u32;
        let cam = CamUniform {
            eye: [eye.x, eye.y, eye.z, 42.0],
            target: [target.x, target.y, target.z, w as f32 / h as f32],
            sun: [look.sun.x, look.sun.y, look.sun.z, 0.0],
            sun_color: [look.sun_color[0], look.sun_color[1], look.sun_color[2], 1.0],
            sky: [look.sky[0], look.sky[1], look.sky[2], 1.0],
            ground: [look.ground[0], look.ground[1], look.ground[2], 1.0],
            misc: [look.fog_height, look.fill, exposure, 26.0],
            misc2: [char_pos.x, char_pos.z, 0.9, look.stir],
            vol: [self.vol_min.x, self.vol_min.y, self.vol_min.z, 39.0],
            vol2: [12.0, 39.0, look.near_clear, look.march],
            misc3: [
                look.amb_shade,
                look.fog_planes,
                look.fog_density,
                look.fog_gain,
            ],
        };
        self.queue
            .write_buffer(&self.cam_uniform, 0, bytemuck::bytes_of(&cam));
        let lvp = self.light_vp;
        self.queue.write_buffer(
            &self.light_vp_uniform,
            0,
            bytemuck::cast_slice(&m4_to_wgsl(&lvp)),
        );

        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("comp"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.out_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.comp_pipe);
            pass.set_bind_group(0, &self.comp_bg, &[]);
            pass.draw(0..3, 0..1);
        }
        enc.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &self.out_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &self.read_buf,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([enc.finish()]);

        let slice = self.read_buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::Maintain::Wait);
        let _ = rx.recv();
        let data = slice.get_mapped_range();
        let mut out = Vec::with_capacity(self.read_px);
        for c in data.as_chunks::<4>().0 {
            out.push(((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32));
        }
        drop(data);
        self.read_buf.unmap();
        out
    }
}

// ---------------------------------------------------------------- malha na GPU

pub struct GpuMesh {
    prims: Vec<GpuPrim>,
}

struct GpuPrim {
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    count: u32,
    bg: wgpu::BindGroup,
    shadow_bg: wgpu::BindGroup,
}

impl Gpu {
    /// Uploads the skinned mesh and its textures once.
    pub fn upload_mesh(&mut self, glb: &Glb) {
        let mut prims = Vec::new();
        for (pi, p) in glb.prims.iter().enumerate() {
            let mut verts: Vec<u8> = Vec::with_capacity(p.pos.len() * 64);
            for i in 0..p.pos.len() {
                let pos = p.pos[i];
                let n = p.nrm[i];
                verts.extend_from_slice(&pos.x.to_le_bytes());
                verts.extend_from_slice(&pos.y.to_le_bytes());
                verts.extend_from_slice(&pos.z.to_le_bytes());
                verts.extend_from_slice(&n.x.to_le_bytes());
                verts.extend_from_slice(&n.y.to_le_bytes());
                verts.extend_from_slice(&n.z.to_le_bytes());
                verts.extend_from_slice(&p.uv[i][0].to_le_bytes());
                verts.extend_from_slice(&p.uv[i][1].to_le_bytes());
                let j = p.joints[i];
                for v in j {
                    verts.extend_from_slice(&(v as u32).to_le_bytes());
                }
                let w = p.weights[i];
                for v in w {
                    verts.extend_from_slice(&v.to_le_bytes());
                }
            }
            let vbuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("verts"),
                    contents: &verts,
                    usage: wgpu::BufferUsages::VERTEX,
                });
            let ibuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("idx"),
                    contents: bytemuck::cast_slice(&p.idx),
                    usage: wgpu::BufferUsages::INDEX,
                });
            // textura do material (branco quando não há)
            let (tw, th, px): (u32, u32, Vec<u8>) = match &p.tex {
                Some(t) => {
                    let mut px = Vec::with_capacity(t.w * t.h * 4);
                    for c in &t.px {
                        px.push((c[0].clamp(0.0, 1.0) * 255.0) as u8);
                        px.push((c[1].clamp(0.0, 1.0) * 255.0) as u8);
                        px.push((c[2].clamp(0.0, 1.0) * 255.0) as u8);
                        px.push((c[3].clamp(0.0, 1.0) * 255.0) as u8);
                    }
                    (t.w as u32, t.h as u32, px)
                }
                None => (1, 1, vec![255, 255, 255, 255]),
            };
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("mat"),
                size: wgpu::Extent3d {
                    width: tw,
                    height: th,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &px,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(tw * 4),
                    rows_per_image: Some(th),
                },
                wgpu::Extent3d {
                    width: tw,
                    height: th,
                    depth_or_array_layers: 1,
                },
            );
            let view = tex.create_view(&Default::default());
            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("char"),
                layout: &self.char_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.char_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            let shadow_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("shadow"),
                layout: &self.char_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.shadow_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            let _ = pi;
            prims.push(GpuPrim {
                vbuf,
                ibuf,
                count: p.idx.len() as u32,
                bg,
                shadow_bg,
            });
        }
        // ---- remo do "+ Stir": uma caixa presa na mão direita ---------------
        let hand = glb
            .joints
            .iter()
            .position(|n| glb.nodes[*n].name == "mao.r")
            .or_else(|| {
                glb.joints
                    .iter()
                    .position(|n| glb.nodes[*n].name == "mao.l")
            });
        if let Some(h) = hand {
            let world = glb.pose(None, 0.0);
            let hw = world[glb.joints[h]];
            let mut verts: Vec<u8> = Vec::new();
            let half = 0.15f32;
            let len = 9.5f32;
            // caixa em torno do eixo +Y do osso da mão
            type Quad = ([f32; 3], [f32; 3], [f32; 3], [f32; 3]);
            let faces: [Quad; 5] = [
                (
                    [-half, 0.0, half],
                    [half, 0.0, half],
                    [half, len, half],
                    [-half, len, half],
                ),
                (
                    [half, 0.0, -half],
                    [-half, 0.0, -half],
                    [-half, len, -half],
                    [half, len, -half],
                ),
                (
                    [half, 0.0, half],
                    [half, 0.0, -half],
                    [half, len, -half],
                    [half, len, half],
                ),
                (
                    [-half, 0.0, -half],
                    [-half, 0.0, half],
                    [-half, len, half],
                    [-half, len, -half],
                ),
                (
                    [-half, len, half],
                    [half, len, half],
                    [half, len, -half],
                    [-half, len, -half],
                ),
            ];
            let mut idx: Vec<u32> = Vec::new();
            for (fi, (a, b, c, d)) in faces.iter().enumerate() {
                let base = (fi * 4) as u32;
                // normal da face (em espaço local) -> mundo
                let p0 = v3(a[0], -a[2], a[1]);
                let p1 = v3(b[0], -b[2], b[1]);
                let p2 = v3(c[0], -c[2], c[1]);
                let n_local = (p1 - p0).cross(p2 - p0).norm();
                let n_world = hw.dir(n_local).norm();
                for v in [a, b, c, d] {
                    let lp = v3(v[0], -v[2], v[1]);
                    let wp = hw.point(lp);
                    verts.extend_from_slice(&wp.x.to_le_bytes());
                    verts.extend_from_slice(&wp.y.to_le_bytes());
                    verts.extend_from_slice(&wp.z.to_le_bytes());
                    verts.extend_from_slice(&n_world.x.to_le_bytes());
                    verts.extend_from_slice(&n_world.y.to_le_bytes());
                    verts.extend_from_slice(&n_world.z.to_le_bytes());
                    verts.extend_from_slice(&0.0f32.to_le_bytes());
                    verts.extend_from_slice(&0.5f32.to_le_bytes());
                    for _ in 0..4 {
                        verts.extend_from_slice(&(h as u32).to_le_bytes());
                    }
                    for k in 0..4 {
                        verts.extend_from_slice(&(if k == 0 { 1.0f32 } else { 0.0 }).to_le_bytes());
                    }
                }
                idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
            let vbuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("paddle-v"),
                    contents: &verts,
                    usage: wgpu::BufferUsages::VERTEX,
                });
            let ibuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("paddle-i"),
                    contents: bytemuck::cast_slice(&idx),
                    usage: wgpu::BufferUsages::INDEX,
                });
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("paddle-tex"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &[168u8, 158, 138, 255],
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(4),
                    rows_per_image: Some(1),
                },
                wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
            let view = tex.create_view(&Default::default());
            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("paddle"),
                layout: &self.char_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.char_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            let shadow_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("paddle-s"),
                layout: &self.char_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.shadow_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.paddle = Some(prims.len());
            prims.push(GpuPrim {
                vbuf,
                ibuf,
                count: idx.len() as u32,
                bg,
                shadow_bg,
            });
        }
        self.mesh = Some(GpuMesh { prims });
    }

    /// Draws the character (colour + distance) and its shadow map.
    pub fn draw_char(
        &mut self,
        glb: &Glb,
        anim: Option<&Anim>,
        t: f32,
        model: &M4,
        eye: V3,
        cam: &crate::render::Camera,
        sun: V3,
        paddle: bool,
    ) {
        if self.mesh.is_none() {
            self.upload_mesh(glb);
        }
        let w = self.width as f32;
        let h = self.height as f32;
        // same matrices the CPU path used, so both agree
        let view = cam.view();
        let proj = M4::perspective(cam.fovy, w / h, 0.05, 400.0);
        let vp = proj.mul(&view);
        let skin = glb.skin(anim, t);
        let mut joints = [[[0.0f32; 4]; 4]; 32];
        for k in 0..skin.len().min(32) {
            joints[k] = m4_to_wgsl(&skin[k]);
        }
        let cu = CharUniform {
            vp: m4_to_wgsl(&vp),
            model: m4_to_wgsl(model),
            eye: [eye.x, eye.y, eye.z, 1.0],
            sun: [sun.x, sun.y, sun.z, 0.0],
            joints,
        };
        self.queue
            .write_buffer(&self.char_uniform, 0, bytemuck::bytes_of(&cu));

        // shadow map: ortho from the sun, centred on the character
        let centre = v3(model.m[3], 0.6, model.m[11]);
        let light_eye = centre + sun * 40.0;
        let lview = M4::look_at(light_eye, centre, v3(0.0, 1.0, 0.0));
        let lproj = M4::ortho(-6.0, 6.0, -6.0, 6.0, 1.0, 90.0);
        let lvp = lproj.mul(&lview);
        let su = ShadowUniform {
            vp: m4_to_wgsl(&lvp),
            model: m4_to_wgsl(model),
            joints,
        };
        self.queue
            .write_buffer(&self.shadow_uniform, 0, bytemuck::bytes_of(&su));
        self.light_vp = lvp;

        let mut enc = self.device.create_command_encoder(&Default::default());
        // shadow pass (depth only)
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.shadow_pipe);
            if let Some(m) = &self.mesh {
                for (i, p) in m.prims.iter().enumerate() {
                    if Some(i) == self.paddle && !paddle {
                        continue;
                    }
                    pass.set_bind_group(0, &p.shadow_bg, &[]);
                    pass.set_vertex_buffer(0, p.vbuf.slice(..));
                    pass.set_index_buffer(p.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..p.count, 0, 0..1);
                }
            }
        }
        // colour + distance
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("char"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &self.char_col_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.0,
                                g: 0.0,
                                b: 0.0,
                                a: 0.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &self.char_dep_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 1e9,
                                g: 0.0,
                                b: 0.0,
                                a: 0.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.z_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.char_pipe);
            if let Some(m) = &self.mesh {
                for (i, p) in m.prims.iter().enumerate() {
                    if Some(i) == self.paddle && !paddle {
                        continue;
                    }
                    pass.set_bind_group(0, &p.bg, &[]);
                    pass.set_vertex_buffer(0, p.vbuf.slice(..));
                    pass.set_index_buffer(p.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..p.count, 0, 0..1);
                }
            }
        }
        self.queue.submit([enc.finish()]);
    }
}

impl Gpu {
    fn prim_from(&self, verts: &[u8], idx: &[u32], color: [u8; 4]) -> GpuPrim {
        let vbuf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("doll-v"),
                contents: verts,
                usage: wgpu::BufferUsages::VERTEX,
            });
        let ibuf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("doll-i"),
                contents: bytemuck::cast_slice(idx),
                usage: wgpu::BufferUsages::INDEX,
            });
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("doll-tex"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &color,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let view = tex.create_view(&Default::default());
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("doll"),
            layout: &self.char_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.char_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let shadow_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("doll-s"),
            layout: &self.char_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.shadow_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        GpuPrim {
            vbuf,
            ibuf,
            count: idx.len() as u32,
            bg,
            shadow_bg,
        }
    }

    /// Um membro: tubo de `sides` lados com anéis que engrossam no meio —
    /// lê como cápsula, então cotovelo e joelho aparecem.
    fn limb(
        &self,
        a: V3,
        b: V3,
        r0: f32,
        r1: f32,
        sides: usize,
        joint: usize,
        color: [u8; 4],
        mat: &M4,
    ) -> GpuPrim {
        let dir = (b - a).norm();
        let up = if dir.y.abs() > 0.9 {
            v3(1.0, 0.0, 0.0)
        } else {
            v3(0.0, 1.0, 0.0)
        };
        let x = dir.cross(up).norm();
        let z = x.cross(dir).norm();
        let len = (b - a).len();
        const RINGS: usize = 5;
        let mut verts: Vec<u8> = Vec::new();
        let mut idx: Vec<u32> = Vec::new();
        let put = |v: &mut Vec<u8>, p: V3, n: V3| {
            for c in [p.x, p.y, p.z, n.x, n.y, n.z, 0.0, 0.5] {
                v.extend_from_slice(&c.to_le_bytes());
            }
            for _ in 0..4 {
                v.extend_from_slice(&(joint as u32).to_le_bytes());
            }
            for k in 0..4 {
                v.extend_from_slice(&(if k == 0 { 1.0f32 } else { 0.0 }).to_le_bytes());
            }
        };
        let bulge = r0 * 1.10;
        for ri in 0..=RINGS {
            let t = ri as f32 / RINGS as f32;
            let r = if t < 0.5 {
                r0 + (bulge - r0) * (t * 2.0)
            } else {
                bulge + (r1 - bulge) * ((t - 0.5) * 2.0)
            };
            let c = a + dir * (t * len);
            for si in 0..sides {
                let ang = si as f32 / sides as f32 * std::f32::consts::TAU;
                let radial = x * ang.cos() + z * ang.sin();
                let n = mat.dir(radial).norm();
                put(&mut verts, c + radial * r, n);
            }
        }
        for ri in 0..RINGS {
            for si in 0..sides {
                let s2 = (si + 1) % sides;
                let i0 = (ri * sides + si) as u32;
                let i1 = (ri * sides + s2) as u32;
                let i2 = ((ri + 1) * sides + s2) as u32;
                let i3 = ((ri + 1) * sides + si) as u32;
                idx.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
            }
        }
        self.prim_from(&verts, &idx, color)
    }

    /// Boneco provisório: cápsulas por osso, presas ao esqueleto, mais o remo.
    /// Esfera em espaço de bind (normais radiais, sem transformação dupla).
    fn sphere(
        &self,
        c: V3,
        r: f32,
        joint: usize,
        color: [u8; 4],
        segs: usize,
        rings: usize,
    ) -> GpuPrim {
        let mut verts: Vec<u8> = Vec::new();
        let mut idx: Vec<u32> = Vec::new();
        let put = |v: &mut Vec<u8>, p: V3, n: V3| {
            for c in [p.x, p.y, p.z, n.x, n.y, n.z, 0.0, 0.5] {
                v.extend_from_slice(&c.to_le_bytes());
            }
            for _ in 0..4 {
                v.extend_from_slice(&(joint as u32).to_le_bytes());
            }
            for k in 0..4 {
                v.extend_from_slice(&(if k == 0 { 1.0f32 } else { 0.0 }).to_le_bytes());
            }
        };
        for ri in 0..=rings {
            let theta = std::f32::consts::PI * ri as f32 / rings as f32;
            for si in 0..segs {
                let phi = std::f32::consts::TAU * si as f32 / segs as f32;
                let n = v3(
                    theta.sin() * phi.cos(),
                    theta.cos(),
                    theta.sin() * phi.sin(),
                );
                put(&mut verts, c + n * r, n);
            }
        }
        for ri in 0..rings {
            for si in 0..segs {
                let s2 = (si + 1) % segs;
                let i0 = (ri * segs + si) as u32;
                let i1 = (ri * segs + s2) as u32;
                let i2 = ((ri + 1) * segs + s2) as u32;
                let i3 = ((ri + 1) * segs + si) as u32;
                idx.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
            }
        }
        self.prim_from(&verts, &idx, color)
    }

    /// Caixa orientada pelos eixos de um osso (para a mochila).
    fn slab(&self, c: V3, half: V3, joint: usize, color: [u8; 4], basis: &M4) -> GpuPrim {
        let ax = v3(basis.m[0], basis.m[1], basis.m[2]).norm();
        let ay = v3(basis.m[4], basis.m[5], basis.m[6]).norm();
        let az = v3(basis.m[8], basis.m[9], basis.m[10]).norm();
        let mut verts: Vec<u8> = Vec::new();
        let mut idx: Vec<u32> = Vec::new();
        let put = |v: &mut Vec<u8>, p: V3, n: V3| {
            for c in [p.x, p.y, p.z, n.x, n.y, n.z, 0.0, 0.5] {
                v.extend_from_slice(&c.to_le_bytes());
            }
            for _ in 0..4 {
                v.extend_from_slice(&(joint as u32).to_le_bytes());
            }
            for k in 0..4 {
                v.extend_from_slice(&(if k == 0 { 1.0f32 } else { 0.0 }).to_le_bytes());
            }
        };
        let pt =
            |x: f32, y: f32, z: f32| c + ax * (x * half.x) + ay * (y * half.y) + az * (z * half.z);
        let faces: [(V3, [V3; 4]); 6] = [
            (
                ax,
                [
                    pt(1.0, -1.0, -1.0),
                    pt(1.0, 1.0, -1.0),
                    pt(1.0, 1.0, 1.0),
                    pt(1.0, -1.0, 1.0),
                ],
            ),
            (
                -ax,
                [
                    pt(-1.0, -1.0, 1.0),
                    pt(-1.0, 1.0, 1.0),
                    pt(-1.0, 1.0, -1.0),
                    pt(-1.0, -1.0, -1.0),
                ],
            ),
            (
                ay,
                [
                    pt(-1.0, 1.0, 1.0),
                    pt(1.0, 1.0, 1.0),
                    pt(1.0, 1.0, -1.0),
                    pt(-1.0, 1.0, -1.0),
                ],
            ),
            (
                -ay,
                [
                    pt(-1.0, -1.0, -1.0),
                    pt(1.0, -1.0, -1.0),
                    pt(1.0, -1.0, 1.0),
                    pt(-1.0, -1.0, 1.0),
                ],
            ),
            (
                az,
                [
                    pt(-1.0, -1.0, 1.0),
                    pt(1.0, -1.0, 1.0),
                    pt(1.0, 1.0, 1.0),
                    pt(-1.0, 1.0, 1.0),
                ],
            ),
            (
                -az,
                [
                    pt(1.0, -1.0, -1.0),
                    pt(-1.0, -1.0, -1.0),
                    pt(-1.0, 1.0, -1.0),
                    pt(1.0, 1.0, -1.0),
                ],
            ),
        ];
        for (n, q) in faces {
            let base = verts.len() as u32 / 64;
            for v in q {
                put(&mut verts, v, n);
            }
            idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        self.prim_from(&verts, &idx, color)
    }

    /// Boneco provisório de astronauta: capacete, viseira, mochila, membros
    /// e o remo, tudo preso ao esqueleto da Andrômeda.
    pub fn upload_doll(&mut self, glb: &Glb) {
        let world = glb.pose(None, 0.0);
        let joints: Vec<usize> = glb.joints.clone();
        let mut prims: Vec<GpuPrim> = Vec::new();
        const SUIT: [u8; 4] = [242, 184, 44, 255];
        const LIMB: [u8; 4] = [214, 168, 54, 255];
        const PACK: [u8; 4] = [152, 148, 138, 255];
        const VISOR: [u8; 4] = [46, 58, 66, 255];
        const BOOT: [u8; 4] = [74, 66, 56, 255];

        let bone = |name: &str| -> Option<(usize, M4, V3)> {
            joints.iter().enumerate().find_map(|(k, jn)| {
                if glb.nodes[*jn].name == name {
                    let w = world[*jn];
                    Some((k, w, v3(w.m[3], w.m[7], w.m[11])))
                } else {
                    None
                }
            })
        };

        for (k, jn) in joints.iter().enumerate() {
            let name = glb.nodes[*jn].name.as_str();
            let w = world[*jn];
            let head = v3(w.m[3], w.m[7], w.m[11]);
            let y_world = v3(w.m[4], w.m[5], w.m[6]).norm();
            let child_len = glb.nodes[*jn]
                .children
                .iter()
                .filter_map(|c| joints.iter().position(|j| j == c))
                .map(|ci| {
                    let cw = world[joints[ci]];
                    (v3(cw.m[3], cw.m[7], cw.m[11]) - head).len()
                })
                .fold(0.0f32, f32::max);
            let len = if child_len < 0.2 { 0.85 } else { child_len };
            let (r, col) = match name {
                "cabeca" => continue, // o capacete substitui a cabeça
                "peito" | "barriga" => (0.50, SUIT),
                "quadril" => (0.38, SUIT),
                "antebraco.l" | "antebraco.r" => (0.285, LIMB),
                "braco.l" | "braco.r" => (0.265, LIMB),
                "mao.l" | "mao.r" => (0.265, BOOT),
                "coxa.l" | "coxa.r" => (0.325, LIMB),
                "canela.l" | "canela.r" => (0.275, LIMB),
                "pe.l" | "pe.r" => (0.275, BOOT),
                _ => continue,
            };
            let p = self.limb(head, head + y_world * len, r, r * 0.88, 8, k, col, &w);
            prims.push(p);
            // esfera na junta: ombro/cotovelo/quadril/joelho ficam visiveis
            let joint = matches!(
                name,
                "braco.l"
                    | "braco.r"
                    | "antebraco.l"
                    | "antebraco.r"
                    | "coxa.l"
                    | "coxa.r"
                    | "canela.l"
                    | "canela.r"
                    | "mao.l"
                    | "mao.r"
                    | "pe.l"
                    | "pe.r"
            );
            if joint {
                let jc = [
                    col[0].saturating_sub(10),
                    col[1].saturating_sub(8),
                    col[2].saturating_sub(6),
                    255,
                ];
                prims.push(self.sphere(head, r * 1.06, k, jc, 10, 7));
            }
        }

        // capacete redondo + viseira escura na frente
        if let Some((k, w, head)) = bone("cabeca") {
            let y = v3(w.m[4], w.m[5], w.m[6]).norm();
            let c = head + y * 0.10;
            prims.push(self.sphere(c, 0.62, k, SUIT, 14, 10));
            prims.push(self.sphere(c + v3(0.0, 0.02, 0.40), 0.28, k, VISOR, 12, 8));
        }

        // ombreiras arredondadas
        for side in ["braco.l", "braco.r"] {
            if let Some((k, _w, p)) = bone(side) {
                prims.push(self.sphere(p, 0.30, k, SUIT, 12, 8));
            }
        }
        // viseira em faixa (o capacete redondo sozinho nao le como astronauta)
        if let Some((k, w, head)) = bone("cabeca") {
            let fwd = v3(w.m[8], w.m[9], w.m[10]).norm();
            let c = head + v3(0.0, 0.12, 0.0) + fwd * 0.40;
            prims.push(self.slab(c, v3(0.31, 0.13, 0.07), k, VISOR, &M4::identity()));
        }
        // botas
        for side in ["pe.l", "pe.r"] {
            if let Some((k, _w, p)) = bone(side) {
                prims.push(self.slab(p, v3(0.17, 0.10, 0.25), k, BOOT, &M4::identity()));
            }
        }
        // mochila atrás do peito (eixo -Z local)
        if let Some((k, w, chest)) = bone("peito").or_else(|| bone("barriga")) {
            prims.push(self.slab(
                chest + v3(0.0, 0.18, -0.62),
                v3(0.42, 0.55, 0.26),
                k,
                PACK,
                &w,
            ));
        }

        // remo: cabo na mão direita + pá
        if let Some((k, w, hand)) = bone("mao.r") {
            let y = v3(w.m[4], w.m[5], w.m[6]).norm();
            let z = v3(w.m[8], w.m[9], w.m[10]).norm();
            let tip = hand - y * 1.55 + z * 0.25;
            prims.push(self.limb(hand, tip, 0.075, 0.065, 6, k, [206, 196, 176, 255], &w));
            self.paddle = Some(prims.len() - 1);
        }

        self.mesh = Some(GpuMesh { prims });
    }
}

impl Gpu {
    /// OBJ estatico (Z-up do Forma) preso ao osso `joint`, com cor solida.
    fn obj_prims(&self, obj: &str, color: [u8; 4], joint: usize) -> GpuPrim {
        let (mut pos, mut nrm) = (Vec::new(), Vec::new());
        let mut verts: Vec<u8> = Vec::new();
        let mut idx: Vec<u32> = Vec::new();
        for line in obj.lines() {
            if let Some(r) = line.strip_prefix("v ") {
                let n: Vec<f32> = r
                    .split_whitespace()
                    .filter_map(|t| t.parse().ok())
                    .collect();
                if n.len() >= 3 {
                    // Forma e Z-up; o motor e Y-up
                    pos.push(v3(n[0], n[2], -n[1]) * 3.2);
                }
            } else if let Some(r) = line.strip_prefix("vn ") {
                let n: Vec<f32> = r
                    .split_whitespace()
                    .filter_map(|t| t.parse().ok())
                    .collect();
                if n.len() >= 3 {
                    nrm.push(v3(n[0], n[2], -n[1]));
                }
            } else if let Some(r) = line.strip_prefix("f ") {
                let toks: Vec<&str> = r.split_whitespace().collect();
                let mut ring: Vec<u32> = Vec::new();
                for t in &toks {
                    let parts: Vec<&str> = t.split('/').collect();
                    let vi: i32 = parts.first().and_then(|s| s.parse().ok()).unwrap_or(0);
                    let ni: i32 = parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
                    if vi <= 0 || vi as usize > pos.len() {
                        continue;
                    }
                    let p = pos[(vi - 1) as usize];
                    let n = if ni > 0 && (ni as usize) <= nrm.len() {
                        nrm[(ni - 1) as usize]
                    } else {
                        v3(0.0, 1.0, 0.0)
                    };
                    for c in [p.x, p.y, p.z, n.x, n.y, n.z, 0.0, 0.5] {
                        verts.extend_from_slice(&c.to_le_bytes());
                    }
                    for k in 0..4 {
                        verts.extend_from_slice(
                            &(if k == 0 { joint as u32 } else { 0u32 }).to_le_bytes(),
                        );
                    }
                    for k in 0..4 {
                        verts.extend_from_slice(&(if k == 0 { 1.0f32 } else { 0.0 }).to_le_bytes());
                    }
                    ring.push(verts.len() as u32 / 64 - 1);
                }
                for i in 1..ring.len().saturating_sub(1) {
                    idx.extend_from_slice(&[ring[0], ring[i], ring[i + 1]]);
                }
            }
        }
        self.prim_from(&verts, &idx, color)
    }

    /// Astronauta modelado no Forma: dois OBJ (fato e pecas escuras).
    pub fn upload_astro(&mut self, glb: &Glb, suit: &str, dark: &str) {
        let _ = glb;
        let _ = dark;
        let s = std::fs::read_to_string(suit).unwrap_or_default();
        let mut prims = vec![self.obj_prims(&s, [236, 188, 52, 255], 0)];
        // remo na mao direita (o modelo e estatico; a mao esta em (0.40,-0.34,0.86)
        // no espaco do OBJ, convertido e escalado como o resto)
        let hand = v3(0.40, 0.86, 0.34) * 3.2;
        let tip = hand + v3(0.55, -0.35, 0.85);
        prims.push(self.limb(
            hand,
            tip,
            0.10,
            0.08,
            6,
            0,
            [206, 196, 176, 255],
            &M4::identity(),
        ));
        self.paddle = Some(prims.len() - 1);
        self.mesh = Some(GpuMesh { prims });
        self.paddle = None;
    }
}
