// Port of KiCad 10.0.8 libs/kimath/include/geometry/shape_segment.h and src/geometry/shape_segment.cpp.

use super::box2::Box2I;
use super::convert_basic_shapes_to_polygon::transform_oval_to_polygon;
use super::eda_angle::EdaAngle;
use super::seg::Seg;
use super::shape::{ErrorLoc, ShapeType};
use super::shape_poly_set::ShapePolySet;
use super::trigo::{rotate_point, rotate_point_around};
use super::vector2d::{V2, V2L};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeSegment {
    seg: Seg,
    width: i32,
}

impl Default for ShapeSegment {
    fn default() -> ShapeSegment {
        ShapeSegment { seg: Seg::from_coords(0, 0, 0, 0), width: 0 }
    }
}

impl ShapeSegment {
    pub fn new(a: V2, b: V2, width: i32) -> ShapeSegment {
        ShapeSegment { seg: Seg::new(a, b), width }
    }

    pub fn from_seg(seg: Seg, width: i32) -> ShapeSegment {
        ShapeSegment { seg, width }
    }

    pub fn by_size_and_center(overall_size: V2, center: V2, rotation: EdaAngle) -> ShapeSegment {
        let mut seg_vec = V2::ZERO;
        let width;
        if overall_size.x > overall_size.y {
            width = overall_size.y;
            seg_vec.x = overall_size.x - width;
        } else {
            width = overall_size.x;
            seg_vec.y = overall_size.y - width;
        }
        rotate_point(&mut seg_vec, rotation);
        ShapeSegment::new(center - seg_vec / 2.0, center + seg_vec / 2.0, width)
    }

    pub fn bbox(&self, clearance: i32) -> Box2I {
        let mut b = Box2I::new(self.seg.a, V2L::from(self.seg.b - self.seg.a));
        b.inflate_by(clearance + (self.width + 1) / 2);
        b
    }

    pub fn collide_seg(&self, seg: &Seg, clearance: i32, actual: Option<&mut i32>, location: Option<&mut V2>) -> bool {
        if seg.a == seg.b {
            return self.collide_point(seg.a, clearance, actual, location);
        }
        let min_dist = ((self.width + 1) / 2).wrapping_add(clearance);
        let dist_sq = self.seg.squared_distance_seg(seg);
        if dist_sq == 0 || dist_sq < Seg::square(min_dist) {
            if let Some(l) = location {
                *l = self.seg.nearest_point_seg(seg);
            }
            if let Some(a) = actual {
                *a = 0.max((dist_sq as f64).sqrt() as i32 - (self.width + 1) / 2);
            }
            return true;
        }
        false
    }

    pub fn collide_point(&self, p: V2, clearance: i32, actual: Option<&mut i32>, location: Option<&mut V2>) -> bool {
        let min_dist = ((self.width + 1) / 2).wrapping_add(clearance);
        let dist_sq = self.seg.squared_distance(p);
        if dist_sq == 0 || dist_sq < Seg::square(min_dist) {
            if let Some(l) = location {
                *l = self.seg.nearest_point(p);
            }
            if let Some(a) = actual {
                *a = 0.max((dist_sq as f64).sqrt() as i32 - (self.width + 1) / 2);
            }
            return true;
        }
        false
    }

    pub fn set_seg(&mut self, seg: Seg) {
        self.seg = seg;
    }

    pub fn get_seg(&self) -> &Seg {
        &self.seg
    }

    pub fn get_start(&self) -> V2 {
        self.seg.a
    }

    pub fn get_end(&self) -> V2 {
        self.seg.b
    }

    pub fn set_width(&mut self, width: i32) {
        self.width = width;
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn get_total_length(&self) -> i32 {
        self.seg.length() + self.width
    }

    pub fn get_center(&self) -> V2 {
        self.seg.center()
    }

    pub fn get_angle(&self) -> EdaAngle {
        EdaAngle::from_vector(self.seg.b - self.seg.a)
    }

    pub fn rotate(&mut self, angle: EdaAngle, center: V2) {
        rotate_point_around(&mut self.seg.a, center, angle);
        rotate_point_around(&mut self.seg.b, center, angle);
    }

    pub fn move_by(&mut self, v: V2) {
        self.seg.a += v;
        self.seg.b += v;
    }

    pub fn is_45_degree(&self, tolerance: EdaAngle) -> bool {
        let mag = EdaAngle::from_vector(self.seg.a - self.seg.b).normalized180();
        let f = mag.as_degrees() % 45.0;
        let d = tolerance.as_degrees();
        f >= 45.0 - d || f <= d
    }

    pub fn format(&self, cplusplus: bool) -> String {
        let (a, b) = (self.seg.a, self.seg.b);
        if cplusplus {
            format!("SHAPE_SEGMENT( VECTOR2I( {}, {}), VECTOR2I( {}, {}), {}); ", a.x, a.y, b.x, b.y, self.width)
        } else {
            format!("shape {} {} {} {} {} {}", ShapeType::Segment as i32, a.x, a.y, b.x, b.y, self.width)
        }
    }

    pub fn transform_to_polygon(&self, buffer: &mut ShapePolySet, error: i32, error_loc: ErrorLoc) {
        transform_oval_to_polygon(buffer, self.seg.a, self.seg.b, self.width, error, error_loc, 0);
    }
}
