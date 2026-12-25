use std::collections::BTreeMap;

use super::core::{Point64, PointInPolygonResult};
use super::engine::OutPt;
use super::stripe::{point_in_op_polygon, point_in_op_polygon_with};

const BLOCK: usize = 64;
const MIN_RING: usize = 4096;
const NONE: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Segment {
    ring: u32,
    index: u32,
}

#[derive(Default)]
struct Ring {
    segments: Vec<(u32, u32)>,
    offsets: Vec<u32>,
    len: u32,
}

impl Ring {
    fn new(segments: Vec<(u32, u32)>) -> Ring {
        let mut offsets = Vec::with_capacity(segments.len());
        let mut len = 0;
        for &(_, seg_len) in &segments {
            offsets.push(len);
            len += seg_len;
        }
        Ring { segments, offsets, len }
    }

    fn take(&self, from: u32, count: u32) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        let mut index = self.offsets.partition_point(|&o| o <= from) - 1;
        let mut skip = from - self.offsets[index];
        let mut left = count;
        while left > 0 {
            let (start, seg_len) = self.segments[index];
            let n = (seg_len - skip).min(left);
            out.push((start + skip, n));
            left -= n;
            skip = 0;
            index = (index + 1) % self.segments.len();
        }
        out
    }
}

struct Strip {
    nodes: Vec<u32>,
    ys: Vec<i64>,
    block_min: Vec<i64>,
    block_max: Vec<i64>,
    segments: BTreeMap<u32, Segment>,
    rings: Vec<Ring>,
}

impl Strip {
    fn find(&self, pos: u32) -> Option<(u32, u32, u32)> {
        let (&start, seg) = self.segments.range(..=pos).next_back()?;
        let ring = &self.rings[seg.ring as usize];
        let (_, seg_len) = ring.segments[seg.index as usize];
        (pos - start < seg_len).then(|| (seg.ring, seg.index, ring.offsets[seg.index as usize] + pos - start))
    }

    fn drop_ring(&mut self, ring: u32) {
        for (start, _) in std::mem::take(&mut self.rings[ring as usize]).segments {
            self.segments.remove(&start);
        }
    }

    fn add_ring(&mut self, segments: Vec<(u32, u32)>) {
        let ring = self.rings.len() as u32;
        for (index, &(start, _)) in segments.iter().enumerate() {
            self.segments.insert(start, Segment { ring, index: index as u32 });
        }
        self.rings.push(Ring::new(segments));
    }
}

#[derive(Default)]
pub(super) struct RingIndex {
    strips: Vec<Strip>,
    place: Vec<(u32, u32)>,
    indexed: usize,
}

impl RingIndex {
    fn locate(&self, node: u32) -> Option<(usize, u32, u32)> {
        let &(strip, pos) = self.place.get(node as usize)?;
        if strip == NONE {
            return None;
        }
        let (ring, _, offset) = self.strips[strip as usize].find(pos)?;
        Some((strip as usize, ring, offset))
    }

    fn build(&mut self, ops: &[OutPt], op_in: u32) -> Option<(usize, u32, u32)> {
        let mut nodes = Vec::new();
        let mut op = op_in;
        loop {
            nodes.push(op);
            op = ops[op as usize].next;
            if op == op_in {
                break;
            }
            if nodes.len() > ops.len() {
                return None;
            }
        }
        if nodes.len() < MIN_RING || self.indexed + nodes.len() > 4 * ops.len() {
            return None;
        }
        if self.place.is_empty() {
            self.place = vec![(NONE, 0); ops.len()];
        }
        let strip = self.strips.len();
        for (pos, &node) in nodes.iter().enumerate() {
            self.place[node as usize] = (strip as u32, pos as u32);
        }
        let ys: Vec<i64> = nodes.iter().map(|&node| ops[node as usize].pt.y).collect();
        let block_min = ys.chunks(BLOCK).map(|c| *c.iter().min().expect("a block is not empty")).collect();
        let block_max = ys.chunks(BLOCK).map(|c| *c.iter().max().expect("a block is not empty")).collect();
        let len = nodes.len() as u32;
        self.indexed += nodes.len();
        let mut new = Strip { nodes, ys, block_min, block_max, segments: BTreeMap::new(), rings: Vec::new() };
        new.add_ring(vec![(0, len)]);
        self.strips.push(new);
        Some((strip, 0, 0))
    }

    pub(super) fn relink(&mut self, op1: u32, op2: u32) {
        let (at1, at2) = (self.locate(op1), self.locate(op2));
        match (at1, at2) {
            (Some((s1, r1, ra)), Some((s2, r2, rb))) if s1 == s2 && r1 == r2 => {
                let strip = &mut self.strips[s1];
                let ring = &strip.rings[r1 as usize];
                let len = ring.len;
                if rb == (ra + 1) % len {
                    return;
                }
                let a = ring.take(rb, (ra + len - rb) % len + 1);
                let b = ring.take((ra + 1) % len, (rb + 2 * len - ra - 2) % len + 1);
                strip.drop_ring(r1);
                strip.add_ring(a);
                strip.add_ring(b);
            }
            _ => {
                for (strip, ring, _) in [at1, at2].into_iter().flatten() {
                    self.strips[strip].drop_ring(ring);
                }
            }
        }
    }

    pub(super) fn point_in_polygon(&mut self, ops: &[OutPt], pt: Point64, op_in: u32) -> PointInPolygonResult {
        let Some((strip, ring, _)) = self.locate(op_in).or_else(|| self.build(ops, op_in)) else {
            return point_in_op_polygon(ops, pt, op_in);
        };
        let strip = &self.strips[strip];
        let ring = &strip.rings[ring as usize];
        let place = &self.place;
        let len = ring.len;
        point_in_op_polygon_with(ops, pt, op_in, |mut op2, op, is_above| {
            let (Some((_, _, to_op)), Some((_, mut index, mut k))) = (strip.find(place[op as usize].1), strip.find(place[op2 as usize].1)) else {
                unreachable!("the nodes of an indexed ring are in its segments");
            };
            let mut pos = place[op2 as usize].1;
            while op2 != op {
                let (seg_start, seg_len) = ring.segments[index as usize];
                let block = pos as usize / BLOCK;
                let chunk = (((block + 1) * BLOCK) as u32).min(seg_start + seg_len) - pos;
                let skippable = if is_above { strip.block_max[block] < pt.y } else { strip.block_min[block] > pt.y };
                let step = if chunk > 1 && skippable && chunk <= (to_op + len - k) % len {
                    chunk
                } else {
                    let y = strip.ys[pos as usize];
                    if (is_above && y < pt.y) || (!is_above && y > pt.y) { 1 } else { break }
                };
                k = (k + step) % len;
                pos += step;
                if pos == seg_start + seg_len {
                    index = (index + 1) % ring.segments.len() as u32;
                    pos = ring.segments[index as usize].0;
                }
                op2 = strip.nodes[pos as usize];
            }
            op2
        })
    }
}
