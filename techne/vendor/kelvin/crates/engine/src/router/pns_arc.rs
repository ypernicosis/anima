// Port of KiCad 10.0.8 pcbnew/router/pns_arc.h and pns_arc.cpp.

use crate::geom::box2::Box2I;
use crate::geom::shape_arc::ShapeArc;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::V2;

use super::pns_item::{ItemBase, NetHandle};
use super::pns_line::Line;
use super::pns_node::World;
use super::pns_linked_item::UniqId;
use super::pns_utils::arc_hull;

#[derive(Clone, Debug)]
pub struct Arc {
    pub base: ItemBase,
    pub uid: UniqId,
    pub arc: ShapeArc,
}

impl Arc {
    pub fn clone_item(&self) -> Arc {
        let base = ItemBase {
            parent: self.base.parent,
            source_item: self.base.source_item,
            movable: self.base.movable,
            layers: self.base.layers,
            marker: self.base.marker,
            rank: self.base.rank,
            routable: self.base.routable,
            net: self.base.net,
            ..ItemBase::default()
        };
        Arc { base, uid: 0, arc: self.arc.clone() }
    }
}

impl Arc {
    pub fn new(arc: ShapeArc, net: NetHandle) -> Arc {
        Arc { base: ItemBase { net, ..ItemBase::default() }, uid: 0, arc }
    }

    pub fn from_line(world: &World<'_>, parent_line: &Line, arc: &ShapeArc) -> Arc {
        let base = ItemBase {
            net: parent_line.base.net,
            layers: parent_line.base.layers,
            marker: parent_line.marker(world),
            rank: parent_line.rank(world),
            ..ItemBase::default()
        };
        Arc { base, uid: 0, arc: ShapeArc::new(arc.p0(), arc.arc_mid(), arc.p1(), parent_line.width()) }
    }

    pub fn set_width(&mut self, width: i32) {
        self.arc.set_width(width);
    }

    pub fn width(&self) -> i32 {
        self.arc.width()
    }

    pub fn cline(&self) -> ShapeLineChain {
        ShapeLineChain::from_arc(&self.arc, false, None)
    }

    pub fn hull(&self, clearance: i32, walkaround_thickness: i32) -> ShapeLineChain {
        arc_hull(&self.arc, clearance, walkaround_thickness)
    }

    pub fn anchor(&self, n: i32) -> V2 {
        if n == 0 { self.arc.p0() } else { self.arc.p1() }
    }

    pub fn changed_area(&self, other: &Arc) -> Option<Box2I> {
        let mut tmp = self.arc.bbox(0);
        tmp.merge(&other.arc.bbox(0));
        Some(tmp)
    }
}
