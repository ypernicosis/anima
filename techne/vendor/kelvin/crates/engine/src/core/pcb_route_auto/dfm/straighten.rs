use crate::core::pcb_route_limits::apart;
use crate::geom::{V2, seg::Seg, shape_poly_set::ShapePolySet};
use crate::pcb::board::Board;
use crate::pcb::footprint_courtyard::courtyard;
use crate::pcb::layer::{B_CRTYD, F_CRTYD};
use std::collections::BTreeSet;

fn length(points: &[V2]) -> f64 {
    points.windows(2).map(|p| apart(p[0], p[1])).sum()
}

fn bend_count(points: &[V2]) -> usize {
    points
        .windows(3)
        .filter(|p| {
            let a = p[0] - p[1];
            let b = p[2] - p[1];
            let angle = (a.cross(b) as f64).atan2(a.dot(b) as f64).abs().to_degrees();
            angle > 0.5 && angle < 179.5
        })
        .count()
}

pub(super) struct Courtyards(Vec<(ShapePolySet, f64, BTreeSet<i32>)>);

impl Courtyards {
    pub(super) fn new(board: &Board) -> Self {
        Self(
            board
                .footprints
                .iter()
                .flat_map(|f| {
                    let nets: BTreeSet<i32> = f.pads.iter().map(|p| p.net).collect();
                    [F_CRTYD, B_CRTYD].map(|layer| (courtyard(f, layer), f.orient.degrees(), nets.clone()))
                })
                .collect(),
        )
    }

    pub(super) fn across(&self, net: i32, segs: impl Iterator<Item = Seg>) -> f64 {
        segs.filter(|seg| {
            let delta = seg.b - seg.a;
            let angle = f64::from(delta.y).atan2(f64::from(delta.x)).to_degrees();
            self.0.iter().any(|(polygon, orient, nets)| {
                let off = (angle - orient).rem_euclid(45.0);
                (!nets.contains(&net) || (off > 0.5 && off < 44.5)) && polygon.collide_seg(seg, 0, None, None)
            })
        })
        .map(|seg| apart(seg.a, seg.b))
        .sum()
    }

    fn crossing(&self, net: i32, points: &[V2]) -> f64 {
        self.across(net, points.windows(2).map(|p| Seg::new(p[0], p[1])))
    }
}

fn miter(points: &[V2]) -> Vec<V2> {
    let mut result = vec![points[0]];
    for triple in points.windows(3) {
        let a = triple[0] - triple[1];
        let b = triple[2] - triple[1];
        let radius = 1_500_000.min(a.euclidean_norm().min(b.euclidean_norm()) / 2);
        let offset = |v: V2| V2::new(v.x.signum() * radius, v.y.signum() * radius);
        result.extend([triple[1] + offset(a), triple[1] + offset(b)]);
    }
    result.push(*points.last().unwrap());
    result.dedup();
    result
}

pub(super) fn candidates(courtyards: &Courtyards, net: i32, path: &[V2]) -> Vec<Vec<V2>> {
    let a = path[0];
    let b = *path.last().unwrap();
    if a == b || path.len() < 3 {
        return Vec::new();
    }
    let mut bends = Vec::new();
    if a.x == b.x || a.y == b.y {
        bends.push(vec![a, b]);
    } else {
        bends.push(miter(&[a, V2::new(b.x, a.y), b]));
        bends.push(miter(&[a, V2::new(a.x, b.y), b]));
        if path.windows(2).any(|p| p[0].x != p[1].x && p[0].y != p[1].y && apart(p[0], p[1]) > 5e6) {
            let mid = a.x + (b.x - a.x) / 2;
            bends.push(miter(&[a, V2::new(mid, a.y), V2::new(mid, b.y), b]));
        }
    }
    let max = length(path) * 1.05;
    let original = bend_count(path);
    let mut before = None;
    bends.retain(|p| {
        let count = bend_count(p);
        p != path
            && count <= original + 1
            && length(p) <= max
            && (count < original || *before.get_or_insert_with(|| courtyards.crossing(net, path)) > courtyards.crossing(net, p))
    });
    bends
}
