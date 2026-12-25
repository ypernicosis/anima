// Port of KiCad 10.0.8 pcbnew/router/pns_joint.h.

use std::cmp::Ordering;

use crate::geom::V2;

use super::pns_item::{ItemId, ItemRef, NetHandle, ANY_T, ARC_T, MK_LOCKED, SEGMENT_T, SOLID_T, VIA_T};
use super::pns_layerset::PnsLayerRange;
use super::pns_node::World;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HashTag {
    pub pos: V2,
    pub net: NetHandle,
}

impl Ord for HashTag {
    fn cmp(&self, other: &HashTag) -> Ordering {
        (self.pos.x, self.pos.y, self.net).cmp(&(other.pos.x, other.pos.y, other.net))
    }
}

impl PartialOrd for HashTag {
    fn partial_cmp(&self, other: &HashTag) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug)]
pub struct Joint {
    pub tag: HashTag,
    pub layers: PnsLayerRange,
    pub links: Vec<ItemId>,
    pub locked: bool,
}

fn is_locked(item: &ItemRef<'_>) -> bool {
    item.base().marker & MK_LOCKED != 0
}

impl Joint {
    pub fn new(pos: V2, layers: PnsLayerRange, net: NetHandle) -> Joint {
        Joint { tag: HashTag { pos, net }, layers, links: Vec::new(), locked: false }
    }

    pub fn is_line_corner(&self, world: &World<'_>, allow_locked_segs: bool) -> bool {
        let count = self.link_count(world, SEGMENT_T | ARC_T);
        if self.links.len() == 2 && count == 2 {
            let seg1 = world.item(self.links[0]);
            let seg2 = world.item(self.links[1]);
            if !allow_locked_segs && (is_locked(&seg1) || is_locked(&seg2)) {
                return false;
            }
            return seg1.width() == seg2.width();
        } else if self.links.len() > 2 && count == 2 {
            if !allow_locked_segs {
                return false;
            }
            let mut seg1: Option<ItemRef<'_>> = None;
            let mut seg2: Option<ItemRef<'_>> = None;
            for id in &self.links {
                let item = world.item(*id);
                if item.is_virtual() {
                    continue;
                }
                if item.kind() == SEGMENT_T || item.kind() == ARC_T {
                    if seg1.is_none() {
                        seg1 = Some(item);
                    } else {
                        seg2 = Some(item);
                    }
                } else {
                    return false;
                }
            }
            if let (Some(seg1), Some(seg2)) = (seg1, seg2) {
                return seg1.width() == seg2.width();
            }
        }
        false
    }

    pub fn is_non_fanout_via(&self, world: &World<'_>) -> bool {
        let mut vias = 0;
        let mut segs = 0;
        let mut real_items = 0;
        for id in &self.links {
            let item = world.item(*id);
            if item.is_virtual() {
                continue;
            }
            if item.kind() == VIA_T {
                vias += 1;
            } else if item.kind() == SEGMENT_T || item.kind() == ARC_T {
                segs += 1;
            }
            real_items += 1;
        }
        real_items == 3 && vias == 1 && segs == 2
    }

    pub fn is_trivial_endpoint(&self, world: &World<'_>) -> bool {
        self.links.len() == 1 && self.link_count(world, SEGMENT_T) == 1
    }

    pub fn link(&mut self, item: ItemId) {
        if self.links.contains(&item) {
            return;
        }
        self.links.push(item);
    }

    pub fn unlink(&mut self, item: ItemId) -> bool {
        if let Some(i) = self.links.iter().position(|l| *l == item) {
            self.links.remove(i);
        }
        if self.links.is_empty() {
            self.layers = PnsLayerRange::new(-1, -1);
        }
        self.links.is_empty()
    }

    pub fn next_segment(&self, world: &World<'_>, current: ItemRef<'_>, allow_locked_segs: bool) -> Option<ItemId> {
        let mut other_item = None;
        for id in &self.links {
            if current.id == Some(*id) {
                continue;
            }
            let item = world.item(*id);
            if item.of_kind(SEGMENT_T | ARC_T) {
                if item.net() == current.net() && item.layers().overlaps(&current.layers()) {
                    if other_item.is_some() {
                        return None;
                    }
                    if !is_locked(&item) || allow_locked_segs {
                        other_item = Some(*id);
                    }
                }
            } else if item.of_kind(SOLID_T | VIA_T) {
                if item.kind() == VIA_T && item.is_virtual() && allow_locked_segs {
                    continue;
                }
                return None;
            }
        }
        other_item
    }

    pub fn via(&self, world: &World<'_>) -> Option<ItemId> {
        self.links.iter().copied().find(|id| world.item(*id).of_kind(VIA_T))
    }

    pub fn pos(&self) -> V2 {
        self.tag.pos
    }

    pub fn net(&self) -> NetHandle {
        self.tag.net
    }

    pub fn link_list(&self) -> &[ItemId] {
        &self.links
    }

    pub fn link_count(&self, world: &World<'_>, mask: i32) -> i32 {
        if mask == -1 || mask == ANY_T {
            return self.links.len() as i32;
        }
        self.links.iter().filter(|id| world.item(**id).kind() & mask != 0).count() as i32
    }

    pub fn merge(&mut self, joint: &Joint) {
        if !self.overlaps(joint) {
            return;
        }
        self.layers.merge(&joint.layers);
        if joint.locked {
            self.locked = true;
        }
        self.links.extend_from_slice(&joint.links);
    }

    pub fn overlaps(&self, rhs: &Joint) -> bool {
        self.tag == rhs.tag && self.layers.overlaps(&rhs.layers)
    }

    pub fn lock(&mut self, lock: bool) {
        self.locked = lock;
    }

    pub fn is_locked(&self) -> bool {
        self.locked
    }
}
