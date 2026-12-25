// Port of KiCad 10.0.8 pcbnew/router/pns_hole.h and pns_hole.cpp.

use std::f64::consts::FRAC_1_SQRT_2;

use crate::geom::shape::Shape;
use crate::geom::shape_circle::ShapeCircle;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::V2;

use super::pns_item::ItemBase;
use super::pns_layerset::PnsLayerRange;
use super::pns_utils::{build_hull, octagonal_hull};

#[derive(Clone, Debug)]
pub struct Hole {
    pub base: ItemBase,
    pub shape: Shape,
}

impl Hole {
    pub fn new(shape: Shape) -> Hole {
        Hole { base: ItemBase::default(), shape }
    }

    pub fn make_circular_hole(pos: V2, radius: i32, layers: PnsLayerRange) -> Hole {
        let mut hole = Hole::new(Shape::Circle(ShapeCircle::new(pos, radius)));
        hole.base.layers = layers;
        hole
    }

    pub fn clone_item(&self) -> Hole {
        let mut h = Hole::new(self.shape.clone());
        h.base.layers = self.base.layers;
        h.base.rank = self.base.rank;
        h.base.marker = self.base.marker;
        h.base.parent = self.base.parent;
        h.base.is_virtual = self.base.is_virtual;
        h
    }

    pub fn hull(&self, clearance: i32, walkaround_thickness: i32) -> ShapeLineChain {
        if let Shape::Circle(cir) = &self.shape {
            let cl = clearance + walkaround_thickness / 2;
            let width = cir.radius() * 2;
            return octagonal_hull(
                cir.center() - V2::new(width / 2, width / 2),
                V2::new(width, width),
                cl,
                ((2 * cl + width) as f64 * (1.0 - FRAC_1_SQRT_2)) as i32,
            );
        }
        build_hull(&self.shape.as_ref(), clearance, walkaround_thickness)
    }

    pub fn radius(&self) -> i32 {
        let Shape::Circle(c) = &self.shape else { panic!("HOLE::Radius on a non-circular hole") };
        c.radius()
    }

    pub fn set_center(&mut self, center: V2) {
        let Shape::Circle(c) = &mut self.shape else { panic!("HOLE::SetCenter on a non-circular hole") };
        c.set_center(center);
    }

    pub fn set_radius(&mut self, radius: i32) {
        let Shape::Circle(c) = &mut self.shape else { panic!("HOLE::SetRadius on a non-circular hole") };
        c.set_radius(radius);
    }

    pub fn move_by(&mut self, delta: V2) {
        self.shape.move_by(delta);
    }
}
