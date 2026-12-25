// Port of KiCad 10.0.8 pcbnew/exporters/step/step_pcb_model.cpp (MakeShapes, formatBBox).
// Forced by OpenCASCADE: BRepAlgoAPI_Check on a wire reports a self-interference where a contour touches or crosses itself; the chain's own self-intersection test decides it here.

use crate::geom::seg::Seg;
use crate::geom::shape_arc::ShapeArc;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::geom::V2;
use crate::libeval::units::{format_g, EdaDataType, EdaUnits, PCB_IU_SCALE};
use crate::properties::units::string_from_value;

use super::arc_approx::approximate_line_chain_with_arcs;
use super::model::Solid;

fn format_bbox(chain: &ShapeLineChain) -> String {
    let bbox = chain.bbox(0);
    let mm = |value: i32| string_from_value(&PCB_IU_SCALE, EdaUnits::Mm, f64::from(value), false, EdaDataType::Distance);
    format!("x0: {}; y0: {}; x1: {}; y1: {}", mm(bbox.left()), mm(bbox.top()), mm(bbox.right()), mm(bbox.bottom()))
}


const TOUCH_EPSILON: f64 = 0.1;

struct ArcSpan {
    center: (f64, f64),
    radius: f64,
    start: f64,
    sweep: f64,
    ends: [V2; 2],
}

impl ArcSpan {
    fn new(arc: &ShapeArc) -> ArcSpan {
        let center = arc.center();
        let (cx, cy) = (f64::from(center.x), f64::from(center.y));
        let start = (f64::from(arc.p0().y) - cy).atan2(f64::from(arc.p0().x) - cx);
        ArcSpan { center: (cx, cy), radius: arc.radius(), start, sweep: arc.central_angle().as_radians(), ends: [arc.p0(), arc.p1()] }
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        let tolerance = TOUCH_EPSILON / self.radius.max(1.0);
        let mut delta = (y - self.center.1).atan2(x - self.center.0) - self.start;
        let turn = std::f64::consts::TAU;
        if self.sweep >= 0.0 {
            delta = delta.rem_euclid(turn);
            delta <= self.sweep + tolerance || delta >= turn - tolerance
        } else {
            delta = -((-delta).rem_euclid(turn));
            delta >= self.sweep - tolerance || delta <= -turn + tolerance
        }
    }

    fn shares_end(&self, other: &[V2; 2]) -> impl Fn(f64, f64) -> bool + '_ {
        let shared: Vec<V2> = self.ends.iter().copied().filter(|end| other.contains(end)).collect();
        move |x, y| shared.iter().any(|end| (f64::from(end.x) - x).hypot(f64::from(end.y) - y) <= TOUCH_EPSILON * 20.0)
    }
}

fn arc_hits_segment(arc: &ArcSpan, segment: &Seg) -> bool {
    let (ax, ay) = (f64::from(segment.a.x), f64::from(segment.a.y));
    let (dx, dy) = (f64::from(segment.b.x) - ax, f64::from(segment.b.y) - ay);
    let length_squared = dx * dx + dy * dy;
    if length_squared == 0.0 {
        return false;
    }
    let (fx, fy) = (ax - arc.center.0, ay - arc.center.1);
    let b = fx * dx + fy * dy;
    let c = fx * fx + fy * fy - arc.radius * arc.radius;
    let discriminant = b * b - length_squared * c;
    if discriminant < -TOUCH_EPSILON * length_squared.sqrt() * arc.radius {
        return false;
    }
    let root = discriminant.max(0.0).sqrt();
    let near_end = arc.shares_end(&[segment.a, segment.b]);
    let tolerance = TOUCH_EPSILON / length_squared.sqrt();
    [(-b - root) / length_squared, (-b + root) / length_squared].into_iter().any(|t| {
        if t < -tolerance || t > 1.0 + tolerance {
            return false;
        }
        let (x, y) = (ax + t * dx, ay + t * dy);
        !near_end(x, y) && arc.contains(x, y)
    })
}

fn arcs_hit(first: &ArcSpan, second: &ArcSpan) -> bool {
    let (dx, dy) = (second.center.0 - first.center.0, second.center.1 - first.center.1);
    let distance = dx.hypot(dy);
    if distance == 0.0 || distance > first.radius + second.radius + TOUCH_EPSILON || distance < (first.radius - second.radius).abs() - TOUCH_EPSILON {
        return false;
    }
    let along = (first.radius * first.radius - second.radius * second.radius + distance * distance) / (2.0 * distance);
    let height = (first.radius * first.radius - along * along).max(0.0).sqrt();
    let (mx, my) = (first.center.0 + along * dx / distance, first.center.1 + along * dy / distance);
    let near_end = first.shares_end(&second.ends);
    [(mx + height * dy / distance, my - height * dx / distance), (mx - height * dy / distance, my + height * dx / distance)]
        .into_iter()
        .any(|(x, y)| !near_end(x, y) && first.contains(x, y) && second.contains(x, y))
}

fn arcs_interfere(contour: &ShapeLineChain) -> bool {
    if contour.carcs().is_empty() {
        return false;
    }
    let spans: Vec<ArcSpan> = contour.carcs().iter().map(ArcSpan::new).collect();
    let segments: Vec<Seg> = (0..contour.segment_count()).filter(|&index| contour.arc_index(index as usize) == -1).map(|index| contour.csegment(index)).collect();
    spans.iter().enumerate().any(|(index, arc)| segments.iter().any(|segment| arc_hits_segment(arc, segment)) || spans[index + 1..].iter().any(|other| arcs_hit(arc, other)))
}

pub(super) fn arcs_valid(contour: &ShapeLineChain) -> bool {
    contour.self_intersecting_with_arcs().is_none() && !arcs_interfere(contour)
}

fn wire_is_valid(contour: &ShapeLineChain, z: f64, warnings: &mut Vec<String>) -> bool {
    if arcs_valid(contour) {
        return true;
    }
    warnings.push(format!("Wire self-interference check failed\nz: {}; bounding box: {}", format_g(z, 6), format_bbox(contour)));
    false
}

pub fn make_shapes_checked(shapes: &mut Vec<Solid>, warnings: &mut Vec<String>, polygons: &ShapePolySet, convert_to_arcs: bool, thickness: f64, z: f64) {
    let mut working = polygons.clone();
    working.simplify();
    for polygon in working.cpolygons() {
        if polygon.is_empty() {
            continue;
        }
        let mut contours: Vec<ShapeLineChain> = Vec::new();
        for (index, contour) in polygon.iter().enumerate() {
            let mut valid = false;
            if convert_to_arcs {
                let approximated = approximate_line_chain_with_arcs(contour);
                valid = wire_is_valid(&approximated, z, warnings);
            }
            if !valid {
                valid = wire_is_valid(contour, z, warnings);
            }
            if valid {
                contours.push(contour.clone());
            } else if index == 0 {
                contours.clear();
                break;
            }
        }
        if contours.is_empty() {
            continue;
        }
        shapes.push(Solid { polygons: ShapePolySet::from_polygon(&contours), z, thickness, cuts: Vec::new(), covered_above: None, covered_below: None });
    }
}
