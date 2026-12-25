// Port of KiCad 10.0.8 libs/kimath/include/geometry/shape_compound.h and src/geometry/shape_compound.cpp.

use super::box2::Box2I;
use super::eda_angle::EdaAngle;
use super::seg::Seg;
use super::shape::{ErrorLoc, Shape};
use super::shape_poly_set::ShapePolySet;
use super::vector2d::V2;

#[derive(Clone, Debug, Default)]
pub struct ShapeCompound {
    shapes: Vec<Shape>,
}

impl ShapeCompound {
    pub fn new() -> ShapeCompound {
        ShapeCompound::default()
    }

    pub fn from_shapes(shapes: Vec<Shape>) -> ShapeCompound {
        ShapeCompound { shapes }
    }

    pub fn format(&self) -> String {
        let mut ss = String::from("compound( ");
        for shape in &self.shapes {
            ss += &shape.as_ref().format(true);
            ss += " ";
        }
        ss
    }

    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    pub fn bbox(&self, _clearance: i32) -> Box2I {
        let mut bb = Box2I::default();
        let Some(first) = self.shapes.first() else {
            return bb;
        };
        bb = first.as_ref().bbox(0);
        for shape in &self.shapes[1..] {
            bb.merge(&shape.as_ref().bbox(0));
        }
        bb
    }

    pub fn move_by(&mut self, v: V2) {
        for item in &mut self.shapes {
            item.move_by(v);
        }
    }

    pub fn add_shape(&mut self, shape: Shape) {
        match shape {
            Shape::Compound(c) => self.shapes.extend(c.shapes),
            other => self.shapes.push(other),
        }
    }

    pub fn empty(&self) -> bool {
        self.shapes.is_empty()
    }

    pub fn size(&self) -> i32 {
        self.shapes.len() as i32
    }

    pub fn rotate(&mut self, angle: EdaAngle, center: V2) {
        for item in &mut self.shapes {
            item.rotate(angle, center);
        }
    }

    pub fn collide_seg(&self, seg: &Seg, clearance: i32, actual: Option<&mut i32>, location: Option<&mut V2>) -> bool {
        let mut closest_dist = i32::MAX;
        let mut nearest = V2::ZERO;
        let want_actual = actual.is_some() || location.is_some();
        let want_location = location.is_some();
        for item in &self.shapes {
            let mut item_actual = 0;
            let mut pn = V2::ZERO;
            if item.as_ref().collide_seg(
                seg,
                clearance,
                if want_actual { Some(&mut item_actual) } else { None },
                if want_location { Some(&mut pn) } else { None },
            ) {
                if item_actual < closest_dist {
                    nearest = pn;
                    closest_dist = item_actual;
                    if !want_location && actual.is_none() {
                        break;
                    }
                } else if want_location
                    && item_actual == closest_dist
                    && (pn - seg.a).squared_euclidean_norm() < (nearest - seg.a).squared_euclidean_norm()
                {
                    nearest = pn;
                }
            }
        }
        if closest_dist == 0 || closest_dist < clearance {
            if let Some(l) = location {
                *l = nearest;
            }
            if let Some(a) = actual {
                *a = closest_dist;
            }
            return true;
        }
        false
    }

    pub fn transform_to_polygon(&self, buffer: &mut ShapePolySet, error: i32, error_loc: ErrorLoc) {
        for item in &self.shapes {
            item.as_ref().transform_to_polygon(buffer, error, error_loc);
        }
    }
}
