use crate::geom::seg::Seg;
use crate::geom::shape::ShapeRef;
use crate::geom::shape_arc::ShapeArc;
use crate::geom::shape_simple::ShapeSimple;
use crate::geom::util::rescale;
use crate::geom::V2;

use super::{CAP, TILE};

const SLACK_OF_ROUNDING: i32 = 10_000;

fn span(shape: &ShapeRef<'_>, reach: i32, y: i32, low: i32, high: i32) -> (i32, i32) {
    let ShapeRef::Segment(segment) = shape else { return (low, high) };
    let (a, b) = (segment.get_start(), segment.get_end());
    let radius = f64::from(reach + CAP + (segment.width() + 1) / 2);
    let (dx, dy) = (f64::from(b.x) - f64::from(a.x), f64::from(b.y) - f64::from(a.y));
    if dy.abs() < 1.0 {
        return (low, high);
    }
    let t = ((f64::from(y) - f64::from(a.y)) / dy).clamp(0.0, 1.0);
    let centre = f64::from(a.x) + t * dx;
    let half = radius * dx.hypot(dy) / dy.abs();
    (low.max((centre - half).floor() as i32), high.min((centre + half).ceil() as i32))
}

struct Ring {
    centre: V2,
    inner: i64,
    outer: i64,
}

impl Ring {
    fn of(arc: &ShapeArc, limit: i32) -> Option<Ring> {
        let centre = arc.center();
        let radius = (centre - arc.p0()).to_v2d().euclidean_norm();
        let closes_on_itself = arc.central_angle().as_degrees() > 180.0 && (arc.p0() - arc.p1()).squared_euclidean_norm() < Seg::square(limit);
        if radius >= f64::from(i32::MAX) / 2.0 || closes_on_itself {
            return None;
        }
        let band = i64::from(limit) + i64::from(arc.width() / 2) + i64::from(SLACK_OF_ROUNDING);
        let inner = (radius as i64 - band).max(0);
        let outer = radius as i64 + band;
        Some(Ring { centre, inner: inner * inner, outer: outer.saturating_mul(outer) })
    }

    fn holds(&self, at: V2) -> bool {
        let distance = (at - self.centre).squared_euclidean_norm();
        distance >= self.inner && distance <= self.outer
    }
}

fn simple_tile(cells: &mut [i32], corner: V2, pitch: i32, shape: &ShapeSimple, reach: i32, bounds: (i32, i32, i32, i32)) -> Option<usize> {
    const MAX_OFFSET: i32 = 8_000_000;
    let (x0, x1, y0, y1) = bounds;
    let chain = shape.vertices();
    let points = chain.cpoints();
    let limit = reach + CAP;
    if points.len() < 3 || !chain.is_closed() || !chain.carcs().is_empty()
        || !(1..=super::PITCH).contains(&pitch) || !(1..=MAX_OFFSET).contains(&limit)
        || corner.x.checked_add((TILE - 1) * pitch).is_none() || corner.y.checked_add((TILE - 1) * pitch).is_none()
        || points.iter().enumerate().any(|(i, p)| p.x.abs_diff(corner.x) > MAX_OFFSET as u32 || p.y.abs_diff(corner.y) > MAX_OFFSET as u32 || chain.is_arc_segment(i))
    {
        return None;
    }
    let edges = || points.iter().copied().zip(points.iter().copied().cycle().skip(1));
    let mut touched = 0;
    for iy in y0..=y1 {
        let y = corner.y + iy * pitch;
        let mut inside = 0u64;
        for (a, b) in edges() {
            if (a.y >= y) != (b.y >= y) {
                let crossing = a.x - corner.x + rescale(b.x - a.x, y - a.y, b.y - a.y);
                let count = (crossing + pitch - 1).div_euclid(pitch).clamp(0, TILE);
                inside ^= (1u64 << count) - 1;
            }
        }
        let mut nearest = [i64::MAX; TILE as usize];
        for (a, b) in edges() {
            if y - a.y.max(b.y) > limit || a.y.min(b.y) - y > limit {
                continue;
            }
            let left = (a.x.min(b.x) - corner.x - limit).div_euclid(pitch).max(x0);
            let right = (a.x.max(b.x) - corner.x + limit).div_euclid(pitch).min(x1);
            let edge = Seg::new(a, b);
            for ix in left..=right {
                if inside & (1u64 << ix) == 0 {
                    let at = V2::new(corner.x + ix * pitch, y);
                    let best = &mut nearest[ix as usize];
                    *best = (*best).min(edge.squared_distance(at));
                }
            }
        }
        for ix in x0..=x1 {
            let sq = if inside & (1u64 << ix) != 0 { 0 } else { nearest[ix as usize] };
            if sq < Seg::square(limit) {
                let cell = &mut cells[(iy * TILE + ix) as usize];
                *cell = (*cell).min((sq as f64).sqrt() as i32 - reach);
                touched += 1;
            }
        }
    }
    Some(touched)
}

pub(in crate::core) fn stamp(cells: &mut [i32], corner: V2, pitch: i32, shape: &ShapeRef<'_>, reach: i32) -> usize {
    let limit = reach + CAP;
    let bbox = shape.bbox(limit);
    let first = |low: i32, origin: i32| (low - origin).div_euclid(pitch).max(0);
    let last = |high: i32, origin: i32| (high - origin).div_euclid(pitch).min(TILE - 1);
    let (x0, x1) = (first(bbox.left(), corner.x), last(bbox.right(), corner.x));
    let (y0, y1) = (first(bbox.top(), corner.y), last(bbox.bottom(), corner.y));
    if let ShapeRef::Simple(simple) = shape
        && let Some(touched) = simple_tile(cells, corner, pitch, simple, reach, (x0, x1, y0, y1))
    {
        return touched;
    }
    let ring = match shape {
        ShapeRef::Arc(arc) => Ring::of(arc, limit).map(|ring| (*arc, ring)),
        _ => None,
    };
    let mut touched = 0;
    for iy in y0..=y1 {
        let y = corner.y + iy * pitch;
        let (low, high) = span(shape, reach, y, bbox.left(), bbox.right());
        for ix in first(low, corner.x).max(x0)..=last(high, corner.x).min(x1) {
            let mut actual = 0;
            let at = V2::new(corner.x + ix * pitch, y);
            // Forced by SHAPE_ARC::Collide(SEG): every candidate point of a segment without length is that point.
            let collides = match &ring {
                Some((arc, ring)) => ring.holds(at) && arc.collide_point(at, limit, Some(&mut actual), None),
                None => shape.collide_seg(&Seg::new(at, at), limit, Some(&mut actual), None),
            };
            if collides {
                let cell = &mut cells[(iy * TILE + ix) as usize];
                *cell = (*cell).min(actual - reach);
                touched += 1;
            }
        }
    }
    touched
}
