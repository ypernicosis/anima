use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    pub coverage: [u32; 3],
    pub targets: u64,
    pub buffers: u64,
    pub cull_allocations: u32,
}

impl Memory {
    pub fn coverage_bytes(&self) -> u64 {
        self.coverage.iter().map(|&n| u64::from(n)).product::<u64>() * 4
    }
}

impl Renderer {
    pub fn release_targets(&mut self) {
        self.coverage = None;
        self.more_coverage = None;
        self.lit = None;
        self.lit_slots.clear();
        self.lit_whole = false;
        self.paint = None;
        self.composite_bind = None;
        self.culls = None;
        self.spare = None;
        self.overview = None;
        self.base = None;
        self.pending = None;
        self.slices_key = None;
        self.channels.clear();
        self.exact_due = false;
        self.changed = true;
    }

    pub fn memory(&self) -> Memory {
        let texels = |size: (u32, u32), layers: usize| u64::from(size.0) * u64::from(size.1) * layers as u64 * 4;
        let targets = [&self.lit, &self.paint].into_iter().flatten().map(|t| texels(t.size, t.slices.len())).sum::<u64>()
            + [&self.board, &self.spare, &self.overview].into_iter().flatten().map(|b| texels(b.size, 1)).sum::<u64>();
        let layers: u64 = self.layers.iter().map(|l| l.prims.bytes + l.tris.bytes + l.palette.bytes + l.lean.rest.bytes).sum();
        let shared = self.emphasis.bytes + self.looks.bytes + self.look_of.bytes + self.tones.bytes + self.view.size() + self.moved.size() + self.placements.size() + self.vis_preds.size();
        let culls = self.culls.as_ref().map_or(0, |c| {
            let lists: u64 = c.caps.iter().flatten().map(|&n| u64::from(n) * 4).sum();
            lists + c.start.size() + c.draws.size() + c.copied.as_ref().map_or(0, wgpu::Buffer::size) + c.near.size()
        });
        let coverage = self.coverage.as_ref().map_or([0; 3], |c| [c.size.0, c.size.1, self.coverage_slices()]);
        Memory { coverage, targets, buffers: layers + shared + culls, cull_allocations: self.cull_allocations }
    }
}
