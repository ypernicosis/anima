// Port of KiCad 10.0.8 pcbnew/footprint.cpp (GetBoundingHull, HitTestAccurate, TransformPadsToPolySet and
// TransformFPShapesToPolySet for UNDEFINED_LAYER, polygonArea) for the board editor, and pcbnew/pad.cpp
// (TransformHoleToPolygon).

use crate::geom::V2;
use crate::geom::convert_basic_shapes_to_polygon::transform_oval_to_polygon;
use crate::geom::convex_hull::build_convex_hull_of_poly_set;
use crate::geom::eda_angle::ANGLE_0;
use crate::geom::shape::{ARC_LOW_DEF, ErrorLoc};
use crate::geom::shape_poly_set::ShapePolySet;

use super::board::Board;
use super::dimension_geom::dimension_to_polygon;
use super::footprint::Footprint;
use super::item::Drawing;
use super::pad::Pad;
use super::text_polygons::{text_to_poly_set, text_to_polygon};
use super::units::mm_to_iu;

pub fn transform_hole_to_polygon(pad: &Pad, buffer: &mut ShapePolySet, clearance: i32, error: i32, error_loc: ErrorLoc) {
    if pad.padstack.drill.size.x <= 0 || pad.padstack.drill.size.y <= 0 {
        return;
    }
    let slot = pad.effective_hole_shape();
    let seg = slot.get_seg();
    transform_oval_to_polygon(buffer, seg.a, seg.b, slot.width() + clearance * 2, error, error_loc, 0);
}

pub fn bounding_hull(board: &Board, footprint: &Footprint) -> Option<ShapePolySet> {
    let mut raw = ShapePolySet::new();
    for drawing in &footprint.drawings {
        if footprint.private_layers.contains(drawing.layer()) {
            continue;
        }
        match drawing {
            Drawing::Shape(shape) => shape.base.transform_shape_to_polygon(&mut raw, 0, ARC_LOW_DEF, ErrorLoc::Outside, false),
            Drawing::Text(text) => text_to_polygon(board, Some(footprint), text, &mut raw, 0, ARC_LOW_DEF, ErrorLoc::Outside),
            Drawing::ReferenceImage(_) => {}
            Drawing::Dimension(dim) => dimension_to_polygon(board, Some(footprint), dim, &mut raw, 0, ARC_LOW_DEF, ErrorLoc::Outside),
            Drawing::TextBox(_) | Drawing::Table(_) | Drawing::Barcode(_) | Drawing::Target(_) => return None,
        }
    }
    for pad in &footprint.pads {
        for layer in pad.padstack.unique_layers() {
            pad.transform_shape_to_polygon(&mut raw, layer, 0, ARC_LOW_DEF, ErrorLoc::Outside, board.design.max_error);
        }
        transform_hole_to_polygon(pad, &mut raw, 0, ARC_LOW_DEF, ErrorLoc::Outside);
    }
    for zone in &footprint.zones {
        for layer in zone.layers.seq() {
            let fill = zone.fill_poly_set(layer);
            for index in 0..fill.outline_count() {
                raw.add_outline(fill.coutline(index));
            }
        }
    }
    if raw.outline_count() == 0 || raw.full_point_count() < 3 {
        let half = mm_to_iu(1.0);
        let at = footprint.pos;
        let outline = raw.new_outline();
        for corner in [V2::new(-half, -half), V2::new(half, -half), V2::new(half, half), V2::new(-half, half)] {
            raw.append(at + corner, outline, -1);
        }
    }
    let mut convex_hull = Vec::new();
    build_convex_hull_of_poly_set(&mut convex_hull, &raw, V2::ZERO, ANGLE_0);
    let mut hull = ShapePolySet::new();
    let outline = hull.new_outline();
    for point in convex_hull {
        hull.append(point, outline, -1);
    }
    Some(hull)
}

pub fn hit_test_accurate(board: &Board, footprint: &Footprint, position: V2, accuracy: i32) -> Option<bool> {
    Some(bounding_hull(board, footprint)?.collide_point(position, accuracy, None, None))
}

pub fn polygon_area(poly: &mut ShapePolySet) -> f64 {
    for outline in 0..poly.outline_count() {
        poly.outline_mut(outline).set_closed(true);
        for hole in 0..poly.hole_count(outline) {
            poly.hole_mut(outline, hole).set_closed(true);
        }
    }
    poly.area()
}

pub fn transform_pads_to_poly_set(board: &Board, footprint: &Footprint, buffer: &mut ShapePolySet, max_error: i32, error_loc: ErrorLoc) {
    for pad in &footprint.pads {
        for layer in pad.padstack.unique_layers() {
            pad.transform_shape_to_polygon(buffer, layer, 0, max_error, error_loc, board.design.max_error);
        }
    }
}

pub fn transform_fp_texts_to_poly_set(board: &Board, footprint: &Footprint, buffer: &mut ShapePolySet, clearance: i32, error: i32, error_loc: ErrorLoc) -> Option<()> {
    for drawing in &footprint.drawings {
        if footprint.private_layers.contains(drawing.layer()) {
            continue;
        }
        match drawing {
            Drawing::Text(text) => text_to_poly_set(board, Some(footprint), text, text.knockout, buffer, clearance, error, error_loc),
            Drawing::TextBox(_) => return None,
            _ => {}
        }
    }
    for field in footprint.fields.iter().filter(|field| field.text.base.visible) {
        text_to_poly_set(board, Some(footprint), &field.text, field.text.knockout, buffer, clearance, error, error_loc);
    }
    Some(())
}
