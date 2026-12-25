// Port of KiCad 10.0.8 pcbnew/router/pns_solid.h and pns_solid.cpp.

use crate::geom::eda_angle::EdaAngle;
use crate::geom::shape::Shape;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::V2;

use super::pns_hole::Hole;
use super::pns_item::ItemBase;
use super::pns_utils::build_hull;

#[derive(Debug)]
pub struct Solid {
    pub base: ItemBase,
    pub pos: V2,
    pub shape: Option<Shape>,
    pub offset: V2,
    pub pad_to_die: i32,
    pub pad_to_die_delay: i32,
    pub orientation: EdaAngle,
    pub hole: Option<Box<Hole>>,
    pub anchor_points: Vec<V2>,
}

impl Default for Solid {
    fn default() -> Solid {
        Solid {
            base: ItemBase { movable: false, ..ItemBase::default() },
            pos: V2::ZERO,
            shape: None,
            offset: V2::ZERO,
            pad_to_die: 0,
            pad_to_die_delay: 0,
            orientation: EdaAngle::default(),
            hole: None,
            anchor_points: Vec::new(),
        }
    }
}

impl Clone for Solid {
    fn clone(&self) -> Solid {
        let mut s = Solid {
            base: self.base.clone(),
            pos: self.pos,
            shape: self.shape.clone(),
            offset: V2::ZERO,
            pad_to_die: self.pad_to_die,
            pad_to_die_delay: self.pad_to_die_delay,
            orientation: self.orientation,
            hole: None,
            anchor_points: self.anchor_points.clone(),
        };
        if let Some(h) = &self.hole {
            s.set_hole(h.clone_item());
        }
        s
    }
}

impl Solid {
    pub fn hull(&self, clearance: i32, walkaround_thickness: i32) -> ShapeLineChain {
        match &self.shape {
            Some(shape) => build_hull(&shape.as_ref(), clearance, walkaround_thickness),
            None => ShapeLineChain::new(),
        }
    }

    pub fn set_shape(&mut self, shape: Shape) {
        self.shape = Some(shape);
    }

    pub fn set_pos(&mut self, center: V2) {
        let delta = center - self.pos;
        if let Some(shape) = &mut self.shape {
            shape.move_by(delta);
        }
        if let Some(hole) = &mut self.hole {
            hole.move_by(delta);
        }
        self.pos = center;
    }

    pub fn anchor(&self, n: i32) -> V2 {
        if self.anchor_points.is_empty() { self.pos } else { self.anchor_points[n as usize] }
    }

    pub fn anchor_count(&self) -> i32 {
        if self.anchor_points.is_empty() { 1 } else { self.anchor_points.len() as i32 }
    }

    pub fn set_hole(&mut self, mut hole: Hole) {
        hole.base.layers = self.base.layers;
        self.hole = Some(Box::new(hole));
    }
}
