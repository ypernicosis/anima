// Port of KiCad 10.0.8 pcbnew/python/scripting/pcbnew_utils_3d.cpp (UTILS_STEP_MODEL::GetBoundingBox, BRepBndLib::Add), which takes the box of
// each edge curve from its extreme points: here they are found by sampling and refining, in place of the exact curve boxes of OpenCASCADE.

use truck_meshalgo::prelude::*;
use truck_stepio::r#in::alias::Curve3D;

const SAMPLES: usize = 64;
const REFINEMENTS: usize = 60;

fn coordinate(point: Point3, axis: usize) -> f64 {
    [point.x, point.y, point.z][axis]
}

fn refine(curve: &Curve3D, low: f64, high: f64, axis: usize, sign: f64) -> f64 {
    let (mut low, mut high) = (low, high);
    for _ in 0..REFINEMENTS {
        let (first, second) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
        if sign * coordinate(curve.subs(first), axis) < sign * coordinate(curve.subs(second), axis) {
            low = first;
        } else {
            high = second;
        }
    }
    (low + high) / 2.0
}

pub(super) fn of_curve(curve: &Curve3D) -> Vec<[f64; 3]> {
    let (start, end) = curve.range_tuple();
    let at = |index: usize| start + (end - start) * index as f64 / SAMPLES as f64;
    let mut points = vec![curve.subs(start), curve.subs(end)];
    if !matches!(curve, Curve3D::Line(_)) {
        for axis in 0..3 {
            for sign in [1.0, -1.0] {
                let best = (0..=SAMPLES).max_by(|a, b| (sign * coordinate(curve.subs(at(*a)), axis)).total_cmp(&(sign * coordinate(curve.subs(at(*b)), axis)))).unwrap_or(0);
                let refined = refine(curve, at(best.saturating_sub(1)), at((best + 1).min(SAMPLES)), axis, sign);
                points.push(curve.subs(refined));
                points.push(curve.subs(at(best)));
            }
        }
    }
    points.into_iter().map(|point| [point.x, point.y, point.z]).collect()
}
