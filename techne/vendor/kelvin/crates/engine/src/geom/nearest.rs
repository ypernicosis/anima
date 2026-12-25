// Port of KiCad 10.0.8 libs/kimath/src/geometry/nearest.cpp and include/geometry/nearest.h.

use super::box2::Box2I;
use super::circle::Circle;
use super::half_line::HalfLine;
use super::line::Line;
use super::seg::Seg;
use super::shape_arc::ShapeArc;
use super::shape_utils::box_to_segs;
use super::vector2d::V2;

#[derive(Debug, Clone)]
pub enum NearableGeom {
    Line(Line),
    HalfLine(HalfLine),
    Seg(Seg),
    Circle(Circle),
    Arc(ShapeArc),
    Box(Box2I),
    Point(V2),
}

fn nearest_point_on_box(b: &Box2I, pt: V2) -> V2 {
    let mut nearest = V2::default();
    let mut best_distance = i32::MAX;
    for seg in box_to_segs(b) {
        let nearest_seg_pt = seg.nearest_point(pt);
        let this_distance = nearest_seg_pt.distance(pt) as i32;
        if this_distance <= best_distance {
            nearest = nearest_seg_pt;
            best_distance = this_distance;
        }
    }
    nearest
}

pub fn get_nearest_point(geom: &NearableGeom, pt: V2) -> V2 {
    match geom {
        NearableGeom::Line(line) => line.nearest_point(pt),
        NearableGeom::HalfLine(half_line) => half_line.nearest_point(pt),
        NearableGeom::Seg(seg) => seg.nearest_point(pt),
        NearableGeom::Circle(circle) => circle.nearest_point(pt),
        NearableGeom::Arc(arc) => arc.nearest_point(pt),
        NearableGeom::Box(b) => nearest_point_on_box(b, pt),
        NearableGeom::Point(p) => *p,
    }
}

pub fn get_nearest_point_of_any(geoms: &[NearableGeom], pt: V2) -> Option<V2> {
    let mut nearest_point_on_any = None;
    let mut best_distance = i32::MAX;
    for geom in geoms {
        let this_nearest = get_nearest_point(geom, pt);
        let this_distance = this_nearest.distance(pt) as i32;
        if nearest_point_on_any.is_none() || this_distance < best_distance {
            nearest_point_on_any = Some(this_nearest);
            best_distance = this_distance;
        }
    }
    nearest_point_on_any
}
