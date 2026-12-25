// Port of KiCad 10.0.8 pcbnew/router/pns_line.h and pns_line.cpp.

mod drag;
mod walkaround;

pub(in crate::router) use drag::{MAX_TANGENT_ANGLE_DEVIATION, MAX_TRACK_LENGTH_TO_KEEP, PCB_IU_PER_MM};

use crate::geom::box2::Box2I;
use crate::geom::direction45::Direction45;
use crate::geom::seg::Seg;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::V2;

use super::pns_item::{ItemBase, ItemId, ItemKey, ItemRef, ItemView, MK_LOCKED};
use super::pns_link_holder::LinkHolder;
use super::pns_node::World;
use super::pns_segment::Segment;
use super::pns_via::{StackMode, Via, ALL_LAYERS};

#[derive(Debug)]
pub struct Line {
    pub base: ItemBase,
    pub links: Vec<ItemId>,
    pub line: ShapeLineChain,
    pub width: i32,
    pub snap_threshhold: i32,
    pub via: Option<Box<Via>>,
    pub via_id: Option<ItemId>,
    pub blocking_obstacle: Option<ItemKey>,
}

impl Default for Line {
    fn default() -> Line {
        Line {
            base: ItemBase::default(),
            links: Vec::new(),
            line: ShapeLineChain::new(),
            width: 1,
            snap_threshhold: 0,
            via: None,
            via_id: None,
            blocking_obstacle: None,
        }
    }
}

impl Clone for Line {
    fn clone(&self) -> Line {
        Line {
            base: self.base.clone(),
            links: self.links.clone(),
            line: self.line.clone(),
            width: self.width,
            snap_threshhold: self.snap_threshhold,
            via: self.via.as_ref().map(|via| self.copy_via(via)),
            via_id: self.via_id,
            blocking_obstacle: self.blocking_obstacle,
        }
    }
}

impl LinkHolder for Line {
    fn links(&self) -> &Vec<ItemId> {
        &self.links
    }

    fn links_mut(&mut self) -> &mut Vec<ItemId> {
        &mut self.links
    }
}

impl Line {
    fn copy_via(&self, via: &Via) -> Box<Via> {
        if self.via_id.is_some() {
            return Box::new(via.clone());
        }
        let mut copy = via.clone_item();
        copy.base.net = self.base.net;
        Box::new(copy)
    }

    pub fn from_base(base: &Line, line: ShapeLineChain) -> Line {
        Line {
            base: base.base.clone(),
            links: base.links.clone(),
            line,
            width: base.width,
            snap_threshhold: base.snap_threshhold,
            via: None,
            via_id: None,
            blocking_obstacle: None,
        }
    }

    pub fn from_via(via: &Via, via_id: Option<ItemId>) -> Line {
        let base = ItemBase { net: via.base.net, layers: via.base.layers, rank: via.base.rank, ..ItemBase::default() };
        Line {
            base,
            width: via.diameter(via.base.layers.start()),
            via: Some(Box::new(via.clone())),
            via_id,
            ..Line::default()
        }
    }

    pub fn set_shape(&mut self, line: ShapeLineChain) {
        self.line = line;
        self.line.set_width(self.width);
    }

    pub fn segment_count(&self) -> i32 {
        self.line.segment_count()
    }

    pub fn point_count(&self) -> i32 {
        self.line.point_count()
    }

    pub fn arc_count(&self) -> i32 {
        self.line.arc_count() as i32
    }

    pub fn shape_count(&self) -> i32 {
        self.line.shape_count()
    }

    pub fn cpoint(&self, idx: i32) -> V2 {
        self.line.cpoint(idx)
    }

    pub fn clast_point(&self) -> V2 {
        self.line.clast_point()
    }

    pub fn csegment(&self, idx: i32) -> Seg {
        self.line.csegment(idx)
    }

    pub fn set_width(&mut self, width: i32) {
        self.width = width;
        self.line.set_width(width);
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn compare_geometry(&self, other: &Line) -> bool {
        self.line.compare_geometry(&other.line, false, 0)
    }

    pub fn reverse(&mut self) {
        self.line = self.line.reverse();
        self.links.reverse();
    }

    pub fn clip_vertex_range(&mut self, start: i32, end: i32) {
        let mut first_link = 0;
        let mut last_link = 0.max(self.links.len() as i32 - 1);
        let mut link_idx = 0;
        let mut i = 0;
        while i >= 0 && i < self.line.point_count() {
            if i <= start {
                first_link = link_idx;
            }
            if i < 0 || i >= end - 1 || link_idx >= last_link {
                last_link = link_idx;
                break;
            }
            link_idx += 1;
            i = self.line.next_shape(i);
        }
        self.line = self.line.slice(start, end);
        if self.is_linked() {
            self.links[..last_link as usize].rotate_left(first_link as usize);
            self.links.resize((last_link - first_link + 1) as usize, ItemId(0));
        }
    }

    pub fn count_corners(&self, angles: i32) -> i32 {
        let mut count = 0;
        for i in 0..self.line.segment_count() - 1 {
            let dir1 = Direction45::from_seg(&self.line.csegment(i), false);
            let dir2 = Direction45::from_seg(&self.line.csegment(i + 1), false);
            if dir1.angle(&dir2) as i32 & angles != 0 {
                count += 1;
            }
        }
        count
    }

    pub fn ends_with_via(&self) -> bool {
        self.via.is_some()
    }

    pub fn find_segment(&self, seg: &Segment) -> i32 {
        for i in 0..self.line.segment_count() {
            if self.line.csegment(i) == *seg.seg() {
                return i;
            }
        }
        -1
    }

    pub fn append_via(&mut self, via: &Via) {
        if self.line.point_count() > 1 && via.pos == self.line.cpoint(0) {
            self.reverse();
        }
        let mut copy = via.clone_item();
        copy.base.net = self.base.net;
        self.via = Some(Box::new(copy));
        self.via_id = None;
    }

    pub fn link_via(&mut self, world: &World<'_>, via_id: ItemId) {
        let via = world.item(via_id).as_via().expect("link_via on a non-via item");
        if self.line.point_count() > 1 && via.pos == self.line.cpoint(0) {
            self.reverse();
        }
        self.via = Some(Box::new(via.clone()));
        self.via_id = Some(via_id);
        self.link(via_id);
    }

    pub fn remove_via(&mut self) {
        if self.via.is_some() {
            if let Some(id) = self.via_id.filter(|id| self.contains_link(*id)) {
                self.unlink(id);
            }
        }
        self.via = None;
        self.via_id = None;
    }

    pub fn via(&self) -> &Via {
        self.via.as_deref().expect("line has no via")
    }

    pub fn via_item(&self) -> ItemRef<'_> {
        ItemRef { id: self.via_id, view: ItemView::Via(self.via()) }
    }

    pub fn via_mut(&mut self) -> &mut Via {
        self.via.as_deref_mut().expect("line has no via")
    }

    pub fn set_via_diameter(&mut self, diameter: i32) {
        let Some(via) = self.via.as_deref_mut() else { return };
        if via.stack_mode != StackMode::Normal {
            via.set_stack_mode(StackMode::Normal);
        }
        via.set_diameter(ALL_LAYERS, diameter);
    }

    pub fn set_via_drill(&mut self, drill: i32) {
        self.via_mut().set_drill(drill);
    }

    pub fn mark(&mut self, world: &mut World<'_>, marker: i32) {
        self.base.marker = marker;
        for id in &self.links {
            world.item_mut(*id).base_mut().mark(marker);
        }
    }

    pub fn unmark(&mut self, world: &mut World<'_>, marker: i32) {
        for id in &self.links {
            world.item_mut(*id).base_mut().unmark(marker);
        }
        self.base.marker = 0;
    }

    pub fn marker(&self, world: &World<'_>) -> i32 {
        let mut marker = self.base.marker;
        for id in &self.links {
            marker |= world.item(*id).base().marker;
        }
        marker
    }

    pub fn anchor(&self, n: i32) -> V2 {
        if self.line.point_count() < 1 {
            return V2::ZERO;
        }
        if n == 0 { self.line.cpoint(0) } else { self.line.cpoint(-1) }
    }

    pub fn anchor_count(&self) -> i32 {
        if self.line.point_count() >= 2 { 2 } else { self.line.point_count() }
    }

    pub fn set_blocking_obstacle(&mut self, obstacle: Option<ItemKey>) {
        self.blocking_obstacle = obstacle;
    }

    pub fn get_blocking_obstacle(&self) -> Option<ItemKey> {
        self.blocking_obstacle
    }

    pub fn set_rank(&mut self, world: &mut World<'_>, rank: i32) {
        self.base.rank = rank;
        for id in &self.links {
            world.item_mut(*id).base_mut().rank = rank;
        }
    }

    pub fn rank(&self, world: &World<'_>) -> i32 {
        let min_rank = if self.is_linked() {
            self.links.iter().map(|id| world.item(*id).base().rank).fold(i32::MAX, i32::min)
        } else {
            self.base.rank
        };
        if min_rank == i32::MAX { -1 } else { min_rank }
    }

    pub fn has_loops(&self) -> bool {
        for i in 0..self.point_count() {
            for j in i + 2..self.point_count() {
                if self.cpoint(i) == self.cpoint(j) {
                    return true;
                }
            }
        }
        false
    }

    pub fn has_locked_segments(&self, world: &World<'_>) -> bool {
        self.links.iter().any(|id| world.item(*id).base().marker & MK_LOCKED != 0)
    }

    pub fn clear(&mut self) {
        self.clear_links();
        self.remove_via();
        self.line.clear();
    }

    pub fn changed_area(&self, other: &Line) -> Option<Box2I> {
        let mut area = Box2I::default();
        let mut area_defined = false;
        let mut i_start = -1;
        let mut i_end_self = -1;
        let mut i_end_other = -1;

        let mut self_line = self.line.clone();
        self_line.simplify(0);
        let mut other_line = other.line.clone();
        other_line.simplify(0);

        let np_self = self_line.point_count();
        let np_other = other_line.point_count();
        let n = np_self.min(np_other);

        for i in 0..n {
            let p1 = self_line.cpoint(i);
            let p2 = other_line.cpoint(i);
            if p1 != p2 {
                if i != n - 1 {
                    let s = self_line.csegment(i);
                    if !s.contains(p2) {
                        i_start = i;
                        break;
                    }
                } else {
                    i_start = i;
                    break;
                }
            }
        }

        for i in 0..n {
            let p1 = self_line.cpoint(np_self - 1 - i);
            let p2 = other_line.cpoint(np_other - 1 - i);
            if p1 != p2 {
                i_end_self = np_self - 1 - i;
                i_end_other = np_other - 1 - i;
                break;
            }
        }

        if i_start < 0 {
            i_start = n;
        }
        if i_end_self < 0 {
            i_end_self = np_self - 1;
        }
        if i_end_other < 0 {
            i_end_other = np_other - 1;
        }

        for i in i_start..=i_end_self {
            extend_box(&mut area, &mut area_defined, self_line.cpoint(i));
        }
        for i in i_start..=i_end_other {
            extend_box(&mut area, &mut area_defined, other_line.cpoint(i));
        }

        if area_defined {
            area.inflate_by(self.width.max(other.width));
            return Some(area);
        }
        None
    }

    pub fn set_snap_threshhold(&mut self, threshhold: i32) {
        self.snap_threshhold = threshhold;
    }

}

fn extend_box(b: &mut Box2I, defined: &mut bool, p: V2) {
    if *defined {
        b.merge_point(p);
    } else {
        *b = Box2I::from_size(p, V2::ZERO);
        *defined = true;
    }
}
