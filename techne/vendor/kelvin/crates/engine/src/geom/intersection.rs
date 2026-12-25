// Port of KiCad 10.0.8 libs/kimath/src/geometry/intersection.cpp and include/geometry/intersection.h.

use super::box2::Box2I;
use super::circle::Circle;
use super::half_line::HalfLine;
use super::line::Line;
use super::seg::Seg;
use super::shape_arc::ShapeArc;
use super::shape_utils::box_to_segs;
use super::vector2d::V2;

#[derive(Debug, Clone)]
pub enum IntersectableGeom {
    Line(Line),
    HalfLine(HalfLine),
    Seg(Seg),
    Circle(Circle),
    Arc(ShapeArc),
    Box(Box2I),
}

fn seg_seg(seg_a: &Seg, seg_b: &Seg, intersections: &mut Vec<V2>) {
    intersections.extend(seg_a.intersect(seg_b, false, false));
}

fn seg_line(seg: &Seg, line: &Line, intersections: &mut Vec<V2>) {
    intersections.extend(line.intersect_seg(seg));
}

fn seg_half_line(seg: &Seg, half_line: &HalfLine, intersections: &mut Vec<V2>) {
    intersections.extend(half_line.intersect_seg(seg));
}

fn seg_circle(seg: &Seg, circle: &Circle, intersections: &mut Vec<V2>) {
    intersections.extend(circle.intersect_seg(seg));
}

fn seg_arc(seg: &Seg, arc: &ShapeArc, intersections: &mut Vec<V2>) {
    let mut arc_intersections = Vec::new();
    arc.intersect_line(seg, &mut arc_intersections);
    intersections.extend(arc_intersections.into_iter().filter(|&p| seg.contains(p)));
}

fn line_line(line_a: &Line, line_b: &Line, intersections: &mut Vec<V2>) {
    intersections.extend(line_a.intersect_line(line_b));
}

fn line_half_line(line: &Line, half_line: &HalfLine, intersections: &mut Vec<V2>) {
    let intersection = half_line.get_contained_seg().intersect(line.get_contained_seg(), false, true);
    intersections.extend(intersection.filter(|&p| half_line.contains(p)));
}

fn half_line_half_line(half_line_a: &HalfLine, half_line_b: &HalfLine, intersections: &mut Vec<V2>) {
    intersections.extend(half_line_a.intersect_half_line(half_line_b));
}

fn circle_line(circle: &Circle, line: &Line, intersections: &mut Vec<V2>) {
    intersections.extend(circle.intersect_line(line.get_contained_seg()));
}

fn circle_half_line(circle: &Circle, half_line: &HalfLine, intersections: &mut Vec<V2>) {
    let line_intersections = circle.intersect_line(half_line.get_contained_seg());
    intersections.extend(line_intersections.into_iter().filter(|&p| half_line.contains(p)));
}

fn circle_circle(circle_a: &Circle, circle_b: &Circle, intersections: &mut Vec<V2>) {
    intersections.extend(circle_a.intersect(circle_b));
}

fn circle_arc(circle: &Circle, arc: &ShapeArc, intersections: &mut Vec<V2>) {
    arc.intersect_circle(circle, intersections);
}

fn arc_arc(arc_a: &ShapeArc, arc_b: &ShapeArc, intersections: &mut Vec<V2>) {
    arc_a.intersect_arc(arc_b, intersections);
}

fn arc_line(arc: &ShapeArc, line: &Line, intersections: &mut Vec<V2>) {
    arc.intersect_line(line.get_contained_seg(), intersections);
}

fn arc_half_line(arc: &ShapeArc, half_line: &HalfLine, intersections: &mut Vec<V2>) {
    let mut line_intersections = Vec::new();
    arc.intersect_line(half_line.get_contained_seg(), &mut line_intersections);
    intersections.extend(line_intersections.into_iter().filter(|&p| half_line.contains(p)));
}

pub fn find_intersections(geom: &IntersectableGeom, other_geometry: &IntersectableGeom, intersections: &mut Vec<V2>) {
    use IntersectableGeom as G;
    match (geom, other_geometry) {
        (G::Box(rect), _) => {
            for seg in box_to_segs(rect) {
                find_intersections(&G::Seg(seg), other_geometry, intersections);
            }
        }
        (_, G::Box(rect)) => {
            for rect_seg in box_to_segs(rect) {
                find_intersections(geom, &G::Seg(rect_seg), intersections);
            }
        }
        (G::Seg(seg), G::Seg(other)) => seg_seg(seg, other, intersections),
        (G::Seg(seg), G::Line(other)) => seg_line(seg, other, intersections),
        (G::Seg(seg), G::HalfLine(other)) => seg_half_line(seg, other, intersections),
        (G::Seg(seg), G::Circle(other)) => seg_circle(seg, other, intersections),
        (G::Seg(seg), G::Arc(other)) => seg_arc(seg, other, intersections),
        (G::Line(line), G::Seg(other)) => seg_line(other, line, intersections),
        (G::Line(line), G::Line(other)) => line_line(other, line, intersections),
        (G::Line(line), G::HalfLine(other)) => line_half_line(line, other, intersections),
        (G::Line(line), G::Circle(other)) => circle_line(other, line, intersections),
        (G::Line(line), G::Arc(other)) => arc_line(other, line, intersections),
        (G::HalfLine(half_line), G::Seg(other)) => seg_half_line(other, half_line, intersections),
        (G::HalfLine(half_line), G::Line(other)) => line_half_line(other, half_line, intersections),
        (G::HalfLine(half_line), G::HalfLine(other)) => half_line_half_line(other, half_line, intersections),
        (G::HalfLine(half_line), G::Circle(other)) => circle_half_line(other, half_line, intersections),
        (G::HalfLine(half_line), G::Arc(other)) => arc_half_line(other, half_line, intersections),
        (G::Circle(circle), G::Seg(other)) => seg_circle(other, circle, intersections),
        (G::Circle(circle), G::Line(other)) => circle_line(circle, other, intersections),
        (G::Circle(circle), G::HalfLine(other)) => circle_half_line(circle, other, intersections),
        (G::Circle(circle), G::Circle(other)) => circle_circle(other, circle, intersections),
        (G::Circle(circle), G::Arc(other)) => circle_arc(circle, other, intersections),
        (G::Arc(arc), G::Seg(other)) => seg_arc(other, arc, intersections),
        (G::Arc(arc), G::Line(other)) => arc_line(arc, other, intersections),
        (G::Arc(arc), G::HalfLine(other)) => arc_half_line(arc, other, intersections),
        (G::Arc(arc), G::Circle(other)) => circle_arc(other, arc, intersections),
        (G::Arc(arc), G::Arc(other)) => arc_arc(other, arc, intersections),
    }
}
