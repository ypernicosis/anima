// Port of KiCad 10.0.8 pcbnew/router/pns_node.cpp (adding, removing, joints).

use crate::geom::shape::Shape;
use crate::geom::V2;

use super::super::pns_arc::Arc;
use super::super::pns_item::{Item, ItemId, ItemRef, NetHandle, ARC_T, MK_LOCKED, SEGMENT_T, SOLID_T, VIA_T};
use super::super::pns_joint::{HashTag, Joint};
use super::super::pns_layerset::PnsLayerRange;
use super::super::pns_line::Line;
use super::super::pns_link_holder::LinkHolder;
use super::super::pns_segment::Segment;
use super::super::pns_solid::Solid;
use super::super::pns_utils::HULL_MARGIN;
use super::super::pns_via::Via;
use super::{NodeId, World};

impl World<'_> {
    pub(super) fn add_existing(&mut self, node: NodeId, id: ItemId) {
        match self.item(id).kind() {
            ARC_T => self.add_arc_internal(node, id),
            SEGMENT_T => self.add_segment_internal(node, id),
            VIA_T => self.add_via_internal(node, id),
            SOLID_T => self.add_solid_internal(node, id),
            _ => {}
        }
    }

    fn add_hole(&mut self, node: NodeId, hole: ItemId) {
        self.index_add(node, hole);
    }

    fn add_solid_internal(&mut self, node: NodeId, id: ItemId) {
        if let Some(hole) = self.hole_of(id) {
            self.add_hole(node, hole);
        }
        let solid = self.item(id);
        if solid.is_routable() {
            let (pos, layers, net) = (solid.as_solid().expect("solid").pos, solid.layers(), solid.net());
            self.link_joint(node, pos, layers, net, id);
        }
        self.set_owner(id, Some(node));
        self.index_add(node, id);
    }

    fn add_via_internal(&mut self, node: NodeId, id: ItemId) {
        if let Some(hole) = self.hole_of(id) {
            self.add_hole(node, hole);
        }
        let via = self.item(id);
        let (pos, layers, net) = (via.as_via().expect("via").pos, via.layers(), via.net());
        self.link_joint(node, pos, layers, net, id);
        self.set_owner(id, Some(node));
        self.index_add(node, id);
    }

    fn add_segment_internal(&mut self, node: NodeId, id: ItemId) {
        self.set_owner(id, Some(node));
        let seg = self.item(id);
        let (s, layers, net) = (*seg.as_segment().expect("segment").seg(), seg.layers(), seg.net());
        self.link_joint(node, s.a, layers, net, id);
        self.link_joint(node, s.b, layers, net, id);
        self.index_add(node, id);
    }

    fn add_arc_internal(&mut self, node: NodeId, id: ItemId) {
        self.set_owner(id, Some(node));
        let arc = self.item(id);
        let (a0, a1, layers, net) = (arc.anchor(0), arc.anchor(1), arc.layers(), arc.net());
        self.link_joint(node, a0, layers, net, id);
        self.link_joint(node, a1, layers, net, id);
        self.index_add(node, id);
    }

    pub fn add_solid(&mut self, node: NodeId, solid: Solid) -> ItemId {
        let id = self.alloc(Item::Solid(solid));
        self.set_owner(id, Some(node));
        self.add_solid_internal(node, id);
        id
    }

    pub fn add_via(&mut self, node: NodeId, via: Via) -> ItemId {
        let id = self.alloc(Item::Via(via));
        self.add_via_internal(node, id);
        id
    }

    pub fn add_segment(&mut self, node: NodeId, segment: Segment, allow_redundant: bool) -> Option<ItemId> {
        let s = *segment.seg();
        if s.a == s.b {
            return None;
        }
        if !allow_redundant && self.find_redundant_segment(node, s.a, s.b, segment.base.layers, segment.base.net).is_some() {
            return None;
        }
        let id = self.alloc(Item::Segment(segment));
        self.add_segment_internal(node, id);
        Some(id)
    }

    pub fn add_arc(&mut self, node: NodeId, arc: Arc, allow_redundant: bool) -> Option<ItemId> {
        if !allow_redundant
            && self.find_redundant_arc(node, arc.arc.p0(), arc.arc.p1(), arc.base.layers, arc.base.net).is_some()
        {
            return None;
        }
        let id = self.alloc(Item::Arc(arc));
        self.add_arc_internal(node, id);
        Some(id)
    }

    pub fn add_raw(&mut self, node: NodeId, item: Item) -> ItemId {
        let id = self.alloc(item);
        self.add_existing(node, id);
        id
    }

    pub fn add_line(&mut self, node: NodeId, line: &mut Line, allow_redundant: bool) {
        debug_assert!(!line.is_linked());
        let arcs = line.line.carcs().to_vec();
        for s in &arcs {
            let redundant = if allow_redundant {
                None
            } else {
                self.find_redundant_arc(node, s.p0(), s.p1(), line.base.layers, line.base.net)
            };
            match redundant {
                Some(rarc) => line.link(rarc),
                None => {
                    let newarc = Arc::from_line(self, line, s);
                    let id = self.alloc(Item::Arc(newarc));
                    line.link(id);
                    self.add_arc_internal(node, id);
                }
            }
        }

        for i in 0..line.line.segment_count() {
            if line.line.is_arc_segment(i as usize) {
                continue;
            }
            let s = line.line.csegment(i);
            if s.a == s.b {
                continue;
            }
            let redundant = if allow_redundant {
                None
            } else {
                self.find_redundant_segment(node, s.a, s.b, line.base.layers, line.base.net)
            };
            match redundant {
                Some(rseg) => {
                    if !line.contains_link(rseg) {
                        line.link(rseg);
                    }
                }
                None => {
                    let newseg = Segment::from_line(self, line, s);
                    let id = self.alloc(Item::Segment(newseg));
                    line.link(id);
                    self.add_segment_internal(node, id);
                }
            }
        }
    }

    pub fn add_edge_exclusion(&mut self, node: NodeId, shape: Shape) {
        self.node_mut(node).edge_exclusions.push(shape);
    }

    pub fn query_edge_exclusions(&self, node: NodeId, pos: V2) -> bool {
        self.node(node).edge_exclusions.iter().any(|e| e.as_ref().collide_point(pos, 0, None, None))
    }

    fn do_remove(&mut self, node: NodeId, id: ItemId) {
        let root = self.root(node);
        let is_root = self.is_root(node);
        let hole = self.hole_of(id);
        let mut hole_removed = false;

        if self.belongs_to(id, root) && !is_root {
            let data = self.node_mut(node);
            data.overrides.insert(id);
            if let Some(hole) = hole {
                data.overrides.insert(hole);
            }
        } else {
            self.index_remove(node, id);
            if let Some(hole) = hole {
                self.index_remove(node, hole);
                hole_removed = true;
            }
        }

        if self.belongs_to(id, node) {
            self.set_owner(id, None);
            self.garbage.insert(id);
            if let Some(hole) = hole {
                if !hole_removed {
                    self.index_remove(node, hole);
                }
            }
        }
    }

    fn remove_segment_index(&mut self, node: NodeId, id: ItemId) {
        let seg = self.item(id);
        let (s, layers, net) = (*seg.as_segment().expect("segment").seg(), seg.layers(), seg.net());
        self.unlink_joint(node, s.a, layers, net, id);
        self.unlink_joint(node, s.b, layers, net, id);
    }

    fn remove_arc_index(&mut self, node: NodeId, id: ItemId) {
        let arc = self.item(id);
        let (a0, a1, layers, net) = (arc.anchor(0), arc.anchor(1), arc.layers(), arc.net());
        self.unlink_joint(node, a0, layers, net, id);
        self.unlink_joint(node, a1, layers, net, id);
    }

    fn rebuild_joint(&mut self, node: NodeId, joint: Option<Joint>, id: ItemId) {
        let Some(joint) = joint else { return };
        let links = joint.links.clone();
        let item = self.item(id);
        let (net, item_layers) = (item.net(), item.layers());
        let tag = HashTag { pos: joint.pos(), net };

        let is_root = self.is_root(node);
        let joints = &mut self.node_mut(node).joints;
        if let Some(list) = joints.get_mut(&tag) {
            list.retain(|j| !item_layers.overlaps(&j.layers));
            if list.is_empty() {
                joints.remove(&tag);
            }
        }

        let mut completely_erased = false;
        if !is_root && !joints.contains_key(&tag) {
            joints.insert(tag, vec![Joint::new(tag.pos, PnsLayerRange::new(-1, -1), tag.net)]);
            completely_erased = true;
        }

        for link in links {
            let layers = self.item(link).layers();
            if link != id {
                self.link_joint(node, tag.pos, layers, net, link);
            } else if !completely_erased {
                self.unlink_joint(node, tag.pos, layers, net, link);
            }
        }
    }

    fn remove_via_index(&mut self, node: NodeId, id: ItemId) {
        let via = self.item(id);
        let (pos, layer, net) = (via.as_via().expect("via").pos, via.layers().start(), via.net());
        let jt = self.find_joint(node, pos, layer, net).cloned();
        debug_assert!(jt.is_some());
        self.rebuild_joint(node, jt, id);
    }

    fn remove_solid_index(&mut self, node: NodeId, id: ItemId) {
        let solid = self.item(id);
        if !solid.is_routable() {
            return;
        }
        let (pos, layer, net) = (solid.as_solid().expect("solid").pos, solid.layers().start(), solid.net());
        let jt = self.find_joint(node, pos, layer, net).cloned();
        debug_assert!(jt.is_some());
        self.rebuild_joint(node, jt, id);
    }

    pub fn replace(&mut self, node: NodeId, old_item: ItemId, new_item: Item) -> ItemId {
        self.remove(node, old_item);
        let id = self.alloc(new_item);
        self.add_existing(node, id);
        id
    }

    pub fn replace_line(&mut self, node: NodeId, old_line: &mut Line, new_line: &mut Line, allow_redundant_segments: bool) {
        self.remove_line(node, old_line);
        self.add_line(node, new_line, allow_redundant_segments);
    }

    pub fn remove(&mut self, node: NodeId, id: ItemId) {
        match self.item(id).kind() {
            ARC_T => {
                self.remove_arc_index(node, id);
                self.do_remove(node, id);
            }
            SOLID_T => {
                self.remove_solid_index(node, id);
                self.do_remove(node, id);
            }
            SEGMENT_T => {
                self.remove_segment_index(node, id);
                self.do_remove(node, id);
            }
            VIA_T => {
                self.remove_via_index(node, id);
                self.do_remove(node, id);
            }
            _ => {}
        }
    }

    pub fn remove_line(&mut self, node: NodeId, line: &mut Line) {
        for li in line.links.clone() {
            let kind = self.item(li).kind();
            if kind & (SEGMENT_T | ARC_T | VIA_T) != 0 {
                self.remove(node, li);
            }
        }
        line.clear_links();
    }

    pub fn find_joint(&self, node: NodeId, pos: V2, layer: i32, net: NetHandle) -> Option<&Joint> {
        let tag = HashTag { pos, net };
        let data = self.node(node);
        let list = match data.joints.get(&tag) {
            Some(list) => list,
            None if data.parent.is_some() => self.node(data.root).joints.get(&tag)?,
            None => return None,
        };
        list.iter().find(|j| j.pos() == pos && j.net() == net && j.layers.overlaps_layer(layer))
    }

    pub fn find_joint_for(&self, node: NodeId, pos: V2, item: &ItemRef<'_>) -> Option<&Joint> {
        self.find_joint(node, pos, item.layers().start(), item.net())
    }

    pub fn lock_joint(&mut self, node: NodeId, pos: V2, item: &ItemRef<'_>, lock: bool) {
        let (layers, net) = (item.layers(), item.net());
        self.touch_joint(node, pos, layers, net).lock(lock);
    }

    fn touch_joint(&mut self, node: NodeId, pos: V2, layers: PnsLayerRange, net: NetHandle) -> &mut Joint {
        let tag = HashTag { pos, net };
        let root = self.root(node);
        if !self.is_root(node) && !self.node(node).joints.contains_key(&tag) {
            if let Some(root_joints) = self.node(root).joints.get(&tag).cloned() {
                self.node_mut(node).joints.insert(tag, root_joints);
            }
        }

        let list = self.node_mut(node).joints.entry(tag).or_default();
        let mut jt = Joint::new(pos, layers, net);
        while let Some(i) = list.iter().position(|f| layers.overlaps(&f.layers)) {
            let f = list.remove(i);
            jt.merge(&f);
        }
        list.push(jt);
        list.last_mut().expect("joint just inserted")
    }

    fn link_joint(&mut self, node: NodeId, pos: V2, layers: PnsLayerRange, net: NetHandle, item: ItemId) {
        self.touch_joint(node, pos, layers, net).link(item);
    }

    fn unlink_joint(&mut self, node: NodeId, pos: V2, layers: PnsLayerRange, net: NetHandle, item: ItemId) {
        self.touch_joint(node, pos, layers, net).unlink(item);
    }

    pub(super) fn find_redundant_segment(
        &self,
        node: NodeId,
        a: V2,
        b: V2,
        lr: PnsLayerRange,
        net: NetHandle,
    ) -> Option<ItemId> {
        let jt_start = self.find_joint(node, a, lr.start(), net)?;
        for id in jt_start.link_list() {
            let item = self.item(*id);
            if let Some(seg2) = item.as_segment() {
                let (a2, b2) = (seg2.seg().a, seg2.seg().b);
                if item.layers().start() == lr.start() && ((a == a2 && b == b2) || (a == b2 && b == a2)) {
                    return Some(*id);
                }
            }
        }
        None
    }

    pub(super) fn find_redundant_arc(&self, node: NodeId, a: V2, b: V2, lr: PnsLayerRange, net: NetHandle) -> Option<ItemId> {
        let jt_start = self.find_joint(node, a, lr.start(), net)?;
        for id in jt_start.link_list() {
            let item = self.item(*id);
            if item.of_kind(ARC_T) {
                let (a2, b2) = (item.anchor(0), item.anchor(1));
                if item.layers().start() == lr.start() && ((a == a2 && b == b2) || (a == b2 && b == a2)) {
                    return Some(*id);
                }
            }
        }
        None
    }

    pub fn fixup_virtual_vias(&mut self, node: NodeId) {
        let mut locked_seg: Option<(V2, V2)> = None;
        let mut vvias = Vec::new();

        for joint in self.node(node).joints.values().flatten() {
            if joint.layers.is_multilayer() {
                continue;
            }

            let n_seg = 0;
            let mut n_solid = 0;
            let mut n_vias = 0;
            let mut prev_w = -1;
            let mut prev_mask = false;
            let mut prev_mask_margin: Option<i32> = None;
            let mut max_w = -1;
            let mut is_width_change = false;
            let mut is_locked = false;

            for id in joint.link_list() {
                let item = self.item(*id);
                if item.of_kind(VIA_T) {
                    n_vias += 1;
                } else if item.of_kind(SOLID_T) {
                    n_solid += 1;
                } else if let Some(t) = item.as_segment() {
                    let w = t.width();
                    let (mask, mask_margin) = match item.parent() {
                        Some(track) => (track.has_solder_mask, track.local_solder_mask_margin),
                        None => (false, None),
                    };
                    if prev_w < 0 {
                        prev_mask = mask;
                        prev_mask_margin = mask_margin;
                    } else if w != prev_w || mask != prev_mask || mask_margin != prev_mask_margin {
                        is_width_change = true;
                    }
                    max_w = w.max(max_w);
                    prev_w = w;
                    is_locked = item.base().marker & MK_LOCKED != 0;
                    locked_seg = Some((t.seg().a, t.seg().b));
                }
            }

            if (is_width_change || n_seg >= 3 || is_locked) && n_solid == 0 && n_vias == 0 {
                vvias.push(Via::new_vvia(joint.pos(), joint.layers.start(), max_w + 2 * HULL_MARGIN, joint.net()));
            }

            if is_locked {
                let (a, b) = locked_seg.expect("locked joint without a segment");
                let second_pos = if a == joint.pos() { b } else { a };
                vvias.push(Via::new_vvia(second_pos, joint.layers.start(), max_w + 2 * HULL_MARGIN, joint.net()));
            }
        }

        for vvia in vvias {
            self.add_via(node, vvia);
        }
    }
}
