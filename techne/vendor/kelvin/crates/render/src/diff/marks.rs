use kelvin_engine::geom::V2;
use kelvin_engine::vcs::diff::{Category, Motion, Status};

use super::Marker;
use crate::scene::Shape;

const STROKE: f64 = 1.6;
const PADDING: f64 = 5.0;
const SMALL: f64 = 22.0;
const BEACON: f64 = 15.0;
const HEAD: f64 = 11.0;

struct Pen {
    unit: f64,
}

impl Pen {
    fn units(&self, pixels: f64) -> i32 {
        (pixels * self.unit).round().clamp(1.0, f64::from(i32::MAX / 4)) as i32
    }

    fn line(&self, a: V2, b: V2, pixels: f64) -> Shape {
        Shape::Segment { a, b, width: self.units(pixels) }
    }

    fn frame(&self, lo: V2, hi: V2, pixels: f64) -> [Shape; 4] {
        let (c, d) = (V2::new(hi.x, lo.y), V2::new(lo.x, hi.y));
        [self.line(lo, c, pixels), self.line(c, hi, pixels), self.line(hi, d, pixels), self.line(d, lo, pixels)]
    }

    fn dashed(&self, a: V2, b: V2, pixels: f64, out: &mut Vec<Shape>) {
        let length = f64::from(b.x - a.x).hypot(f64::from(b.y - a.y));
        let step = 9.0 * self.unit;
        let count = ((length / step).floor() as usize).clamp(1, 200);
        let at = |t: f64| V2::new(a.x + (f64::from(b.x - a.x) * t) as i32, a.y + (f64::from(b.y - a.y) * t) as i32);
        for k in 0..count {
            let from = k as f64 / count as f64;
            out.push(self.line(at(from), at(from + 0.6 / count as f64), pixels));
        }
    }

    fn head(&self, tip: V2, direction: (f64, f64)) -> Shape {
        let (length, half) = (HEAD * self.unit, HEAD * 0.45 * self.unit);
        let back = (f64::from(tip.x) - direction.0 * length, f64::from(tip.y) - direction.1 * length);
        let side = |sign: f64| V2::new((back.0 - direction.1 * half * sign) as i32, (back.1 + direction.0 * half * sign) as i32);
        Shape::Polygon { outline: vec![tip, side(1.0), side(-1.0)], holes: Vec::new() }
    }

    fn arrow(&self, from: V2, to: V2, out: &mut Vec<Shape>) {
        let (dx, dy) = (f64::from(to.x - from.x), f64::from(to.y - from.y));
        let length = dx.hypot(dy);
        if length < 6.0 * self.unit {
            return;
        }
        let direction = (dx / length, dy / length);
        let cut = (HEAD * 0.8 * self.unit).min(length);
        let end = V2::new(to.x - (direction.0 * cut) as i32, to.y - (direction.1 * cut) as i32);
        out.push(self.line(from, end, STROKE * 1.25));
        out.push(Shape::Circle { center: from, radius: self.units(3.0) });
        out.push(self.head(to, direction));
    }

    fn turn(&self, centre: V2, radius: f64, degrees: f64, out: &mut Vec<Shape>) {
        let sweep = degrees.clamp(-330.0, 330.0);
        let point = |angle: f64| {
            let angle = angle.to_radians();
            V2::new(centre.x + (radius * angle.cos()) as i32, centre.y - (radius * angle.sin()) as i32)
        };
        let steps = ((sweep.abs() / 6.0).ceil() as usize).max(2);
        let points: Vec<V2> = (0..=steps).map(|k| point(90.0 + sweep * k as f64 / steps as f64)).collect();
        let end = 90.0 + sweep;
        let tangent = (-end.to_radians().sin() * sweep.signum(), -end.to_radians().cos() * sweep.signum());
        out.push(Shape::Polyline { points, width: self.units(STROKE) });
        out.push(self.head(point(end), tangent));
    }
}

fn boxed(marker: &Marker, pen: &Pen, pixels: f64) -> (V2, V2) {
    let by = pen.units(pixels);
    (V2::new(marker.lo.x - by, marker.lo.y - by), V2::new(marker.hi.x + by, marker.hi.y + by))
}

fn centre(marker: &Marker) -> V2 {
    V2::new(((i64::from(marker.lo.x) + i64::from(marker.hi.x)) / 2) as i32, ((i64::from(marker.lo.y) + i64::from(marker.hi.y)) / 2) as i32)
}

fn diagonal(marker: &Marker) -> f64 {
    f64::from(marker.hi.x - marker.lo.x).hypot(f64::from(marker.hi.y - marker.lo.y))
}

pub(super) fn shapes(marker: &Marker, unit: f64, flipped: bool) -> Vec<Shape> {
    let pen = Pen { unit };
    let mut out = Vec::new();
    let side = |point: V2| if flipped { V2::new(-point.x, point.y) } else { point };
    if diagonal(marker) < SMALL * unit {
        out.push(Shape::Ring { center: centre(marker), radius: pen.units(BEACON), width: pen.units(STROKE) });
    }
    if marker.status == Status::Moved {
        let motions: &[Motion] = if marker.category == Category::Part { &marker.motions } else { &marker.motions[..marker.motions.len().min(1)] };
        for motion in motions {
            let (from, to) = (side(motion.from), side(motion.to));
            pen.arrow(from, to, &mut out);
            if motion.turn != 0.0 && marker.category == Category::Part {
                let radius = (diagonal(marker) / 4.0).max(14.0 * unit).min(60.0 * unit);
                let turn = if flipped { -motion.turn } else { motion.turn };
                pen.turn(to, radius, turn, &mut out);
            }
        }
    }
    if marker.category == Category::Part {
        let (lo, hi) = boxed(marker, &pen, PADDING);
        match marker.status {
            Status::Added => out.extend(pen.frame(lo, hi, STROKE)),
            Status::Removed => {
                out.extend(pen.frame(lo, hi, STROKE));
                out.push(pen.line(lo, hi, STROKE));
                out.push(pen.line(V2::new(lo.x, hi.y), V2::new(hi.x, lo.y), STROKE));
            }
            Status::Changed => {
                let (c, d) = (V2::new(hi.x, lo.y), V2::new(lo.x, hi.y));
                for (a, b) in [(lo, c), (c, hi), (hi, d), (d, lo)] {
                    pen.dashed(a, b, STROKE, &mut out);
                }
            }
            Status::Moved => {}
        }
    }
    out
}

pub(super) fn focus(marker: &Marker, unit: f64) -> Vec<Shape> {
    let pen = Pen { unit };
    let (lo, hi) = boxed(marker, &pen, PADDING * 2.4);
    let arm = |from: V2, to: i32| {
        let length = pen.units(14.0).min((to).abs() / 2);
        V2::new(from.x, from.y + length * to.signum())
    };
    let across = |from: V2, to: i32| {
        let length = pen.units(14.0).min((to).abs() / 2);
        V2::new(from.x + length * to.signum(), from.y)
    };
    let (width, height) = (hi.x.saturating_sub(lo.x), hi.y.saturating_sub(lo.y));
    [(lo, 1, 1), (V2::new(hi.x, lo.y), -1, 1), (hi, -1, -1), (V2::new(lo.x, hi.y), 1, -1)]
        .into_iter()
        .flat_map(|(corner, sx, sy)| [pen.line(corner, across(corner, width * sx), 2.2), pen.line(corner, arm(corner, height * sy), 2.2)])
        .collect()
}
