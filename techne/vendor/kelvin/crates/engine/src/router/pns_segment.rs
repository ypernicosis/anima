// Port of KiCad 10.0.8 pcbnew/router/pns_segment.h, with SEGMENT::Clone and SEGMENT::Hull from pns_line.cpp.

use crate::geom::seg::Seg;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::shape_segment::ShapeSegment;
use crate::geom::V2;

use super::pns_item::{ItemBase, NetHandle};
use super::pns_line::Line;
use super::pns_node::World;
use super::pns_linked_item::UniqId;
use super::pns_utils::segment_hull;

#[derive(Clone, Debug)]
pub struct Segment {
    pub base: ItemBase,
    pub uid: UniqId,
    pub seg: ShapeSegment,
}

impl Default for Segment {
    fn default() -> Segment {
        Segment { base: ItemBase::default(), uid: 0, seg: ShapeSegment::from_seg(Seg::new(V2::ZERO, V2::ZERO), 0) }
    }
}

impl Segment {
    pub fn new(seg: Seg, net: NetHandle) -> Segment {
        Segment { base: ItemBase { net, ..ItemBase::default() }, uid: 0, seg: ShapeSegment::from_seg(seg, 0) }
    }

    pub fn from_line(world: &World<'_>, parent_line: &Line, seg: Seg) -> Segment {
        let base = ItemBase {
            parent: None,
            source_item: parent_line.base.source_item,
            net: parent_line.base.net,
            layers: parent_line.base.layers,
            marker: parent_line.marker(world),
            rank: parent_line.rank(world),
            ..ItemBase::default()
        };
        Segment { base, uid: 0, seg: ShapeSegment::from_seg(seg, parent_line.width()) }
    }

    pub fn set_width(&mut self, width: i32) {
        self.seg.set_width(width);
    }

    pub fn width(&self) -> i32 {
        self.seg.width()
    }

    pub fn seg(&self) -> &Seg {
        self.seg.get_seg()
    }

    pub fn cline(&self) -> ShapeLineChain {
        ShapeLineChain::from_points(&[self.seg().a, self.seg().b], false)
    }

    pub fn set_ends(&mut self, a: V2, b: V2) {
        self.seg.set_seg(Seg::new(a, b));
    }

    pub fn swap_ends(&mut self) {
        let tmp = *self.seg.get_seg();
        self.seg.set_seg(Seg::new(tmp.b, tmp.a));
    }

    pub fn hull(&self, clearance: i32, walkaround_thickness: i32) -> ShapeLineChain {
        segment_hull(&self.seg, clearance, walkaround_thickness)
    }

    pub fn anchor(&self, n: i32) -> V2 {
        if n == 0 { self.seg().a } else { self.seg().b }
    }

    pub fn set_shape(&mut self, shape: ShapeSegment) {
        self.seg = shape;
    }
}
