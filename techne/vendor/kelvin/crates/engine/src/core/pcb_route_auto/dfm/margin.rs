use crate::geom::{V2, rtree::RTree, seg::Seg, shape::ErrorLoc, shape_poly_set::ShapePolySet};
use crate::pcb::{
    board::Board,
    layer::PcbLayerId,
    pad::PadAttrib,
    track::{BoardTrack, Track},
};
use std::collections::BTreeMap;

use super::acute::{octilinear, step};

struct Layer {
    tree: RTree<usize, i64>,
    edges: Vec<(i32, Seg, i32)>,
}

fn bounds(seg: Seg, grow: i32) -> ([i64; 2], [i64; 2]) {
    let grow = i64::from(grow);
    (
        [i64::from(seg.a.x.min(seg.b.x)) - grow, i64::from(seg.a.y.min(seg.b.y)) - grow],
        [i64::from(seg.a.x.max(seg.b.x)) + grow, i64::from(seg.a.y.max(seg.b.y)) + grow],
    )
}

impl Layer {
    fn add(&mut self, net: i32, seg: Seg, radius: i32) {
        let (min, max) = bounds(seg, radius);
        self.tree.insert(min, max, self.edges.len());
        self.edges.push((net, seg, radius));
    }
}

pub(super) struct Gaps(BTreeMap<PcbLayerId, Layer>);

impl Gaps {
    pub(super) fn new(board: &Board) -> Self {
        let mut layers = BTreeMap::new();
        for layer in board.enabled_layers.cu_stack() {
            let mut index = Layer {
                tree: RTree::new(),
                edges: Vec::new(),
            };
            for item in &board.tracks {
                match item {
                    BoardTrack::Track(t) if t.layer == layer => index.add(t.net, Seg::new(t.start, t.end), t.width / 2),
                    BoardTrack::Via(v) if v.layer_set(board.copper_layer_count, false, false).contains(layer) => {
                        index.add(v.net, Seg::new(v.pos, v.pos), v.width(layer) / 2)
                    }
                    _ => {}
                }
            }
            for pad in board
                .footprints
                .iter()
                .flat_map(|f| &f.pads)
                .filter(|p| p.attribute != PadAttrib::Npth && p.is_on_layer(layer))
            {
                let mut poly = ShapePolySet::new();
                pad.transform_shape_to_polygon(&mut poly, layer, 0, board.design.max_error, ErrorLoc::Inside, board.design.max_error);
                for i in 0..poly.outline_count() {
                    let points = poly.coutline(i).cpoints();
                    for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
                        index.add(pad.net, Seg::new(a, b), 0);
                    }
                }
            }
            layers.insert(layer, index);
        }
        Self(layers)
    }

    fn sides(&self, track: &Track, reach: i32) -> Option<([i32; 2], V2)> {
        let layer = self.0.get(&track.layer)?;
        let seg = Seg::new(track.start, track.end);
        let (min, max) = bounds(seg, reach + track.width / 2);
        let mut gaps = [reach; 2];
        let normal = V2::new(seg.a.y - seg.b.y, seg.b.x - seg.a.x);
        layer.tree.search(min, max, |i| {
            let (net, edge, radius) = layer.edges[i];
            if net != track.net {
                let (at, near, distance) = seg.nearest_points(&edge);
                let side = usize::from(normal.dot(near - at) > 0);
                let gap = (distance as f64).sqrt().round() as i32 - radius - track.width / 2;
                gaps[side] = gaps[side].min(gap);
            }
            true
        });
        Some((gaps, normal))
    }

    pub(super) fn median(&self, board: &Board, nets: &std::collections::BTreeSet<i32>, clearance: i32) -> Option<f64> {
        if clearance <= 0 {
            return None;
        }
        let mut gaps = Vec::new();
        for item in &board.tracks {
            if let BoardTrack::Track(track) = item
                && nets.contains(&track.net)
                && let Some(([a, b], _)) = self.sides(track, clearance.saturating_mul(3))
            {
                gaps.push(a.min(b).max(0));
            }
        }
        let at = gaps.len() / 2;
        if gaps.is_empty() {
            return None;
        }
        let (_, gap, _) = gaps.select_nth_unstable(at);
        Some(f64::from(*gap) / f64::from(clearance))
    }

    pub(super) fn shift(&self, track: &Track, minimum: i32) -> Option<(i32, V2)> {
        let preferred = (minimum + minimum / 2).min(minimum + 150_000);
        let (gaps, normal) = self.sides(track, preferred + 150_000)?;
        let gap = gaps[0].min(gaps[1]);
        let step = (preferred - gap).min((gaps[0] - gaps[1]).abs() / 2).min(150_000);
        (step > 0 && gap >= minimum).then(|| (gap, normal.resize(if gaps[0] < gaps[1] { step } else { -step })))
    }
}

fn slide(path: [V2; 4], delta: V2) -> Option<Vec<V2>> {
    let [p0, p1, p2, p3] = path;
    let (u, d, w) = (step(p1 - p0), step(p2 - p1), step(p3 - p2));
    let (cu, cw) = (u.cross(d), w.cross(d));
    let toward = u.dot(delta).signum();
    if cu == 0 || cw == 0 || toward == 0 {
        return None;
    }
    let diagonal = if d.x != 0 && d.y != 0 { std::f64::consts::SQRT_2 } else { 1.0 };
    let mut a = toward * (f64::from(delta.x).hypot(f64::from(delta.y)) * diagonal / cu.abs() as f64).floor() as i64;
    if a * cu % cw != 0 {
        a -= toward;
    }
    let c = a * cu / cw;
    let moved = [p0, p1 + u * i32::try_from(a).ok()?, p2 + w * i32::try_from(c).ok()?, p3];
    (a != 0 && step(moved[1] - moved[0]) == u && step(moved[2] - moved[1]) == d && step(moved[3] - moved[2]) == w).then(|| moved.to_vec())
}

pub(super) fn moved(path: &[V2], delta: V2) -> Option<Vec<V2>> {
    let path: [V2; 4] = path.try_into().ok()?;
    if path.windows(2).all(|p| octilinear(p[1] - p[0])) {
        return slide(path, delta);
    }
    let mut pivoted = path;
    pivoted[1] = pivoted[1] + delta;
    pivoted[2] = pivoted[2] + delta;
    let slanted = |p: &[V2]| p.windows(2).filter(|p| !octilinear(p[1] - p[0])).count();
    (pivoted.windows(2).all(|p| p[0] != p[1]) && slanted(&pivoted) <= slanted(&path)).then(|| pivoted.to_vec())
}

impl crate::core::Engine {
    pub fn route_margin_gaps_nm(&self, reach: i32) -> Vec<Option<i32>> {
        let board = self.design().pcb();
        let gaps = Gaps::new(board);
        board.tracks.iter().map(|item| {
            let BoardTrack::Track(track) = item else { return None };
            let ([a, b], _) = gaps.sides(track, reach.clamp(0, i32::MAX - track.width / 2))?;
            Some(a.min(b).max(0))
        }).collect()
    }
}
