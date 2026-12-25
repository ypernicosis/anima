use bytemuck::{Pod, Zeroable};

use super::presets::EnvUniform;
use super::util::{bind_group, bind_layout, color_pass, pipeline, shader, subview, texture, uniform_buffer, uniform_entry, PipelineSpec, TextureSpec};

pub const SPECULAR_SIZE: u32 = 256;
pub const SPECULAR_MIPS: u32 = 7;
const IRRADIANCE_SIZE: u32 = 32;
const LUT_SIZE: u32 = 128;
const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Face {
    face: u32,
    size: f32,
    roughness: f32,
    samples: u32,
}

#[derive(Clone)]
pub struct Environment {
    pub specular: wgpu::TextureView,
    pub irradiance: wgpu::TextureView,
}

struct EnvPasses {
    layout: wgpu::BindGroupLayout,
    shader: wgpu::ShaderModule,
}

impl EnvPasses {
    fn new(device: &wgpu::Device) -> EnvPasses {
        let layout = bind_layout(device, "studio env", &[uniform_entry(0, false), uniform_entry(1, false)]);
        EnvPasses { layout, shader: shader(device, "studio env", include_str!("../../shaders/studio_env.wgsl")) }
    }

    fn pipeline(&self, device: &wgpu::Device, fragment: &str, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        pipeline(device, PipelineSpec {
            label: fragment,
            layouts: &[&self.layout],
            shader: &self.shader,
            vertex: "vs_full",
            fragment: Some(fragment),
            buffers: &[],
            targets: &[Some(format.into())],
            depth: None,
            samples: 1,
        })
    }

    fn run(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, env: &wgpu::Buffer, face: Face, target: &wgpu::TextureView) {
        let face_buffer = uniform_buffer(device, queue, "studio env face", &face);
        let group = bind_group(device, "studio env", &self.layout, &[env.as_entire_binding(), face_buffer.as_entire_binding()]);
        let mut pass = color_pass(encoder, "studio env", target, Some(wgpu::Color::BLACK));
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn cube(device: &wgpu::Device, label: &str, size: u32, mips: u32) -> wgpu::Texture {
    texture(device, TextureSpec {
        label,
        size: (size, size),
        layers: 6,
        mips,
        samples: 1,
        format: HDR,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
    })
}

fn cube_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::Cube), ..Default::default() })
}

impl Environment {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, uniform: &EnvUniform) -> Environment {
        let passes = EnvPasses::new(device);
        let env = uniform_buffer(device, queue, "studio env", uniform);
        let specular = cube(device, "studio specular", SPECULAR_SIZE, SPECULAR_MIPS);
        let irradiance = cube(device, "studio irradiance", IRRADIANCE_SIZE, 1);
        let specular_pipeline = passes.pipeline(device, "fs_specular", HDR);
        let irradiance_pipeline = passes.pipeline(device, "fs_irradiance", HDR);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("studio env") });
        for face in 0..6 {
            for mip in 0..SPECULAR_MIPS {
                let size = (SPECULAR_SIZE >> mip).max(1);
                let roughness = mip as f32 / (SPECULAR_MIPS - 1) as f32;
                let samples = if mip == 0 { 1 } else { 96 + 64 * mip };
                let spec = Face { face, size: size as f32, roughness, samples };
                passes.run(device, queue, &mut encoder, &specular_pipeline, &env, spec, &subview(&specular, mip, face));
            }
            let spec = Face { face, size: IRRADIANCE_SIZE as f32, roughness: 1.0, samples: 1024 };
            passes.run(device, queue, &mut encoder, &irradiance_pipeline, &env, spec, &subview(&irradiance, 0, face));
        }
        queue.submit([encoder.finish()]);
        Environment { specular: cube_view(&specular), irradiance: cube_view(&irradiance) }
    }
}

pub fn brdf_lut(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let passes = EnvPasses::new(device);
    let format = wgpu::TextureFormat::Rg16Float;
    let lut = texture(device, TextureSpec {
        label: "studio brdf",
        size: (LUT_SIZE, LUT_SIZE),
        layers: 1,
        mips: 1,
        samples: 1,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
    });
    let view = lut.create_view(&Default::default());
    let env = uniform_buffer(device, queue, "studio env", &EnvUniform::default());
    let pipeline = passes.pipeline(device, "fs_brdf", format);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("studio brdf") });
    passes.run(device, queue, &mut encoder, &pipeline, &env, Face { face: 0, size: LUT_SIZE as f32, roughness: 0.0, samples: 512 }, &view);
    queue.submit([encoder.finish()]);
    view
}
