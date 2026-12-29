//! Light memory on the graphics card: the bake of [`crate::horizon`] as a compute shader, for
//! whole tiles and for just the rectangle that changed, plus the WGSL that reads it.
use crate::field::Field;
use wgpu::util::DeviceExt;

/// `fn horizon_sun(texel, dirs, azim, sin_elev, soft) -> f32` for any shader that declares
/// `horizon: array<u32>`.
pub const HORIZON_SUN_WGSL: &str = include_str!("shaders/horizon_sun.wgsl");
const BAKE_WGSL: &str = include_str!("shaders/horizon_bake.wgsl");

/// Rows baked per dispatch, so one tile never holds the card for long.
const BAND: u32 = 128;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    n: u32,
    dirs: u32,
    texel: f32,
    top: f32,
    x0: i32,
    y0: i32,
    w: u32,
    h: u32,
}

/// One tile's height and light memory on the card.
#[derive(Debug)]
pub struct HorizonGpu {
    pipeline: wgpu::ComputePipeline,
    height: wgpu::Buffer,
    horizon: wgpu::Buffer,
    n: u32,
    dirs: u32,
    texel: f32,
    top: f32,
}

impl HorizonGpu {
    /// Upload a wrapping height tile (metres, `size_m` wide). `dirs` must be a multiple of 4.
    /// Nothing is baked until [`Self::bake`].
    pub fn new(device: &wgpu::Device, h: &Field, size_m: f32, dirs: u32) -> HorizonGpu {
        assert!(dirs > 0 && dirs.is_multiple_of(4), "azimuths come four to a word");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("horizon bake"),
            source: wgpu::ShaderSource::Wgsl(BAKE_WGSL.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("horizon bake"),
            layout: None,
            module: &module,
            entry_point: Some("bake"),
            compilation_options: Default::default(),
            cache: None,
        });
        let height = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("horizon height"),
            contents: bytemuck::cast_slice(&h.d),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let horizon = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("horizon"),
            size: (h.n * h.n) as u64 * dirs as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        HorizonGpu { pipeline, height, horizon, n: h.n as u32, dirs, texel: size_m / h.n as f32, top: h.range().1 }
    }

    /// The baked bytes, `dirs` per texel, to bind as `array<u32>`.
    pub fn buffer(&self) -> &wgpu::Buffer {
        &self.horizon
    }

    /// The height buffer, for shaders that change the surface in place.
    pub fn height(&self) -> &wgpu::Buffer {
        &self.height
    }

    /// Tell the bake the highest point after the surface changed; lower is faster, too low is
    /// wrong.
    pub fn set_top(&mut self, top: f32) {
        self.top = top;
    }

    /// Record the bake of the whole tile.
    pub fn bake(&self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder) {
        self.record(device, enc, (0, 0), (self.n, self.n));
    }

    /// Record the bake around a change inside `lo..=hi` (texels, may run past the edge),
    /// widened by `reach` texels as in [`crate::horizon::rebake`].
    pub fn rebake(&self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder, lo: (i32, i32), hi: (i32, i32), reach: i32) {
        let side = |a: i32, b: i32| ((b - a + 1).max(0) + 2 * reach).min(self.n as i32) as u32;
        self.record(device, enc, (lo.0 - reach, lo.1 - reach), (side(lo.0, hi.0), side(lo.1, hi.1)));
    }

    fn record(&self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder, at: (i32, i32), size: (u32, u32)) {
        let mut row = 0;
        while row < size.1 {
            let h = BAND.min(size.1 - row);
            let p = Params { n: self.n, dirs: self.dirs, texel: self.texel, top: self.top, x0: at.0, y0: at.1 + row as i32, w: size.0, h };
            let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("horizon params"),
                contents: bytemuck::bytes_of(&p),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("horizon bake"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: self.height.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: self.horizon.as_entire_binding() },
                ],
            });
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("horizon bake"), timestamp_writes: None });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(size.0.div_ceil(8), h.div_ceil(8), 1);
            row += h;
        }
    }
}
