// Port of KiCad 10.0.8 libs/kimath/include/geometry/shape_simple.h.

use super::box2::Box2I;
use super::eda_angle::EdaAngle;
use super::seg::Seg;
use super::shape::ErrorLoc;
use super::shape_line_chain::ShapeLineChain;
use super::shape_line_chain_base::LineChainBase;
use super::shape_poly_set::ShapePolySet;
use super::vector2d::{V2, V2D};

#[derive(Clone, Debug)]
pub struct ShapeSimple {
    points: ShapeLineChain,
}

impl Default for ShapeSimple {
    fn default() -> ShapeSimple {
        ShapeSimple::new()
    }
}

impl ShapeSimple {
    pub fn new() -> ShapeSimple {
        let mut points = ShapeLineChain::new();
        points.set_closed(true);
        ShapeSimple { points }
    }

    pub fn from_line_chain(poly: &ShapeLineChain) -> ShapeSimple {
        let mut points = poly.clone();
        points.set_closed(true);
        ShapeSimple { points }
    }

    pub fn clear(&mut self) {
        self.points.clear();
    }

    pub fn bbox(&self, clearance: i32) -> Box2I {
        self.points.bbox(clearance)
    }

    pub fn point_count(&self) -> i32 {
        self.points.point_count()
    }

    pub fn cpoint(&self, index: i32) -> V2 {
        self.points.cpoint(index)
    }

    pub fn cdpoint(&self, index: i32) -> V2D {
        V2D::from(self.cpoint(index))
    }

    pub fn vertices(&self) -> &ShapeLineChain {
        &self.points
    }

    pub fn append_xy(&mut self, x: i32, y: i32) {
        self.append(V2::new(x, y));
    }

    pub fn append(&mut self, p: V2) {
        self.points.append(p, false);
    }

    pub fn rotate(&mut self, angle: EdaAngle, center: V2) {
        self.points.rotate(angle, center);
    }

    pub fn move_by(&mut self, v: V2) {
        self.points.move_by(v);
    }

    pub fn transform_to_polygon(&self, buffer: &mut ShapePolySet, _error: i32, _error_loc: ErrorLoc) {
        buffer.add_outline(&self.points);
    }
}

impl LineChainBase for ShapeSimple {
    fn get_point(&self, index: i32) -> V2 {
        self.points.cpoint(index)
    }

    fn get_segment(&self, index: i32) -> Seg {
        self.points.csegment(index)
    }

    fn get_point_count(&self) -> usize {
        self.points.point_count() as usize
    }

    fn get_segment_count(&self) -> usize {
        self.points.segment_count() as usize
    }

    fn is_closed_base(&self) -> bool {
        true
    }

    fn collide_seg(&self, seg: &Seg, clearance: i32, actual: Option<&mut i32>, location: Option<&mut V2>) -> bool {
        self.points.collide_seg(seg, clearance, actual, location)
    }
}
