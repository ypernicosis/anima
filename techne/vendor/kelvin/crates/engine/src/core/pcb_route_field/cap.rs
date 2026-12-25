use std::collections::HashMap;

use super::{octile, DX, DY, START, STEP};

pub(super) struct LengthCap {
    limit: u32,
    heights: Vec<u32>,
    rise: Vec<u32>,
    goal: (i32, i32),
    lengths: HashMap<(u8, i32, i32), u32>,
}

impl LengthCap {
    pub(super) fn new(max: i64, pitch: i32, heights: Vec<u32>, is_target: &[bool], goal: (i32, i32)) -> LengthCap {
        let budget = max.saturating_sub(i64::from(pitch)).max(0);
        let limit = u32::try_from(budget.saturating_mul(i64::from(STEP)) / i64::from(pitch)).unwrap_or(u32::MAX);
        let rise = heights.iter().map(|&z| heights.iter().zip(is_target).filter(|&(_, &target)| target).map(|(&to, _)| z.abs_diff(to)).min().unwrap_or(0)).collect();
        LengthCap { limit, heights, rise, goal, lengths: HashMap::new() }
    }

    pub(super) fn settle(&mut self, at: (u8, i32, i32), from: u8) -> u32 {
        let (layer, x, y) = at;
        let before = match from {
            START => None,
            0..=7 => Some((layer, x - DX[usize::from(from)], y - DY[usize::from(from)])),
            _ => Some((from - 8, x, y)).filter(|before| usize::from(before.0) < self.heights.len()),
        };
        let length = before.map_or(0, |before| self.lengths.get(&before).copied().unwrap_or(0).saturating_add(self.run(before, at)));
        self.lengths.insert(at, length);
        length
    }

    pub(super) fn fits(&self, length: u32, from: (u8, i32, i32), to: (u8, i32, i32)) -> bool {
        let left = octile(self.goal.0 - to.1, self.goal.1 - to.2);
        length.saturating_add(self.run(from, to)).saturating_add(left).saturating_add(self.rise[usize::from(to.0)]) <= self.limit
    }

    fn run(&self, from: (u8, i32, i32), to: (u8, i32, i32)) -> u32 {
        if from.0 == to.0 { octile(to.1 - from.1, to.2 - from.2) } else { self.heights[usize::from(from.0)].abs_diff(self.heights[usize::from(to.0)]) }
    }
}
