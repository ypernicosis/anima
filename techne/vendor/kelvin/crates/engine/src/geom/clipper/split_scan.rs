use std::collections::HashMap;

use super::core::Rect64;
use super::engine::OutRec;

const MIN_SPLITS: usize = 32;
const MAX_CELLS_PER_ENTRY: i64 = 64;

#[derive(Default)]
pub(super) struct SettledUnions {
    known: HashMap<u32, Rect64>,
    visiting: Vec<u32>,
}

impl SettledUnions {
    pub(super) fn clear(&mut self) {
        self.known.clear();
        self.visiting.clear();
    }

    fn union_of(&mut self, outrecs: &[OutRec], node: u32) -> Option<Rect64> {
        if let Some(&union) = self.known.get(&node) {
            return Some(union);
        }
        let outrec = &outrecs[node as usize];
        if outrec.pts.is_none() || outrec.bounds.is_empty() || self.visiting.contains(&node) {
            return None;
        }
        let mut union = outrec.bounds;
        self.visiting.push(node);
        for &child in outrec.splits.iter().flatten() {
            let Some(child) = self.union_of(outrecs, child) else {
                self.visiting.pop();
                return None;
            };
            union.left = union.left.min(child.left);
            union.top = union.top.min(child.top);
            union.right = union.right.max(child.right);
            union.bottom = union.bottom.max(child.bottom);
        }
        self.visiting.pop();
        self.known.insert(node, union);
        Some(union)
    }
}

pub(super) struct SplitScan {
    pub(super) len: usize,
    slow: Vec<u32>,
    unions: Vec<Rect64>,
    origin: (i64, i64),
    cell: (i64, i64),
    cells_x: i64,
    cells_y: i64,
    cells: Vec<Vec<u32>>,
    big: Vec<u32>,
    pub(super) calls: u32,
    pub(super) rebuild_after: u32,
}

impl SplitScan {
    pub(super) fn worth_building(len: usize) -> bool {
        len >= MIN_SPLITS
    }

    pub(super) fn build(splits: &[u32], outrecs: &[OutRec], settled: &mut SettledUnions, rebuild_after: u32) -> SplitScan {
        let mut slow = Vec::new();
        let mut unions = vec![Rect64::default(); splits.len()];
        let (mut left, mut top, mut right, mut bottom) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
        for (index, &split) in splits.iter().enumerate() {
            match settled.union_of(outrecs, split) {
                Some(u) => {
                    unions[index] = u;
                    left = left.min(u.left);
                    top = top.min(u.top);
                    right = right.max(u.right);
                    bottom = bottom.max(u.bottom);
                }
                None => slow.push(index as u32),
            }
        }
        let fast = splits.len() - slow.len();
        if fast == 0 {
            (left, top, right, bottom) = (0, 0, 0, 0);
        }
        let side = ((fast as f64 / 2.0).sqrt().ceil() as i64).max(1);
        let mut scan = SplitScan {
            len: splits.len(),
            slow,
            unions,
            origin: (left, top),
            cell: ((right - left) / side + 1, (bottom - top) / side + 1),
            cells_x: side,
            cells_y: side,
            cells: vec![Vec::new(); (side * side) as usize],
            big: Vec::new(),
            calls: 0,
            rebuild_after,
        };
        let mut slow_at = 0;
        for index in 0..splits.len() {
            if scan.slow.get(slow_at) == Some(&(index as u32)) {
                slow_at += 1;
                continue;
            }
            let u = scan.unions[index];
            let (x0, y0) = scan.cell_of(u.left, u.top);
            let (x1, y1) = scan.cell_of(u.right, u.bottom);
            if (x1 - x0 + 1) * (y1 - y0 + 1) > MAX_CELLS_PER_ENTRY {
                scan.big.push(index as u32);
                continue;
            }
            for y in y0..=y1 {
                for x in x0..=x1 {
                    scan.cells[(y * scan.cells_x + x) as usize].push(index as u32);
                }
            }
        }
        scan
    }

    pub(super) fn is_complete(&self, len: usize) -> bool {
        self.slow.is_empty() && self.len == len
    }

    fn cell_of(&self, x: i64, y: i64) -> (i64, i64) {
        (((x - self.origin.0) / self.cell.0).clamp(0, self.cells_x - 1), ((y - self.origin.1) / self.cell.1).clamp(0, self.cells_y - 1))
    }

    fn first_holder(&self, list: &[u32], from: usize, bounds: &Rect64, splits: &[u32], outrec: u32) -> usize {
        let start = list.partition_point(|&index| (index as usize) < from);
        list[start..]
            .iter()
            .map(|&index| index as usize)
            .find(|&index| splits[index] != outrec && self.unions[index].contains(bounds))
            .unwrap_or(self.len)
    }

    pub(super) fn next_candidate(&self, from: usize, bounds: &Rect64, splits: &[u32], outrec: u32) -> usize {
        if from >= self.len {
            return from;
        }
        let slow = self.slow[self.slow.partition_point(|&index| (index as usize) < from)..].first().map_or(self.len, |&index| index as usize);
        let big = self.first_holder(&self.big, from, bounds, splits, outrec);
        let inside = bounds.left >= self.origin.0
            && bounds.top >= self.origin.1
            && bounds.left < self.origin.0 + self.cell.0 * self.cells_x
            && bounds.top < self.origin.1 + self.cell.1 * self.cells_y;
        let held = match inside {
            true => {
                let (x, y) = self.cell_of(bounds.left, bounds.top);
                self.first_holder(&self.cells[(y * self.cells_x + x) as usize], from, bounds, splits, outrec)
            }
            false => self.len,
        };
        slow.min(big).min(held)
    }
}
