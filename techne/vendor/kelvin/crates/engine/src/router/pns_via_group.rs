use std::collections::BTreeSet;

use crate::geom::direction45::Direction45;
use crate::geom::V2;

use super::pns_item::{ItemId, ANY_T, ARC_T, MK_LOCKED, SEGMENT_T};
use super::pns_itemset::ItemSet;
use super::pns_line::Line;
use super::pns_link_holder::LinkHolder;
use super::pns_node::{NodeId, World};
use super::pns_via::ViaHandle;

pub(super) struct ViaGroup {
    pub(super) vias: Vec<(ItemId, ViaHandle)>,
    fanout: Vec<(Line, bool)>,
}

impl ViaGroup {
    pub(super) fn collect(world: &World<'_>, node: NodeId, primitives: &ItemSet) -> Option<Self> {
        let mut vias = Vec::new();
        for entry in &primitives.items {
            let id = entry.stored()?;
            let item = world.item(id);
            if item.marker() & MK_LOCKED != 0 || item.is_virtual() {
                return None;
            }
            vias.push((id, item.as_via()?.make_handle()));
        }
        vias.sort_by_key(|&(id, _)| id);
        let mut seen = BTreeSet::new();
        let mut fanout = Vec::new();
        for &(via, handle) in &vias {
            let joint = world.find_joint(node, handle.pos, handle.layers.start(), handle.net)?;
            for &id in joint.link_list() {
                if id == via || seen.contains(&id) {
                    continue;
                }
                let item = world.item(id);
                if !item.of_kind(SEGMENT_T | ARC_T) || item.marker() & MK_LOCKED != 0 {
                    return None;
                }
                let mut line = world.assemble_line_ex(node, id, None, true, false, false);
                if line.point_count() < 2 || line.links().iter().any(|&link| !seen.insert(link)) {
                    return None;
                }
                if line.cpoint(0) != handle.pos {
                    line.reverse();
                }
                if line.cpoint(0) != handle.pos {
                    return None;
                }
                let shared = vias.iter().any(|(_, other)| {
                    other.pos == line.clast_point() && other.net == handle.net && other.layers.overlaps(&line.base.layers)
                });
                if !shared && !line.line.carcs().is_empty() {
                    return None;
                }
                fanout.push((line, shared));
            }
        }
        Some(Self { vias, fanout })
    }

    pub(super) fn place(&self, world: &mut World<'_>, node: NodeId, delta: V2) -> Option<ItemSet> {
        let mut moved = ItemSet::new();
        for &(id, _) in &self.vias {
            world.remove(node, id);
        }
        for (line, _) in &self.fanout {
            for &id in line.links() {
                world.remove(node, id);
            }
        }
        for &(id, handle) in &self.vias {
            let mut via = world.item(id).as_via()?.clone_item();
            via.set_pos(handle.pos + delta);
            moved.add(world.add_via(node, via));
        }
        for (original, shared) in &self.fanout {
            let mut line = original.clone();
            line.clear_links();
            let target = original.cpoint(0) + delta;
            if *shared {
                line.line.move_by(delta);
            } else {
                line.drag_corner(target, 0, false, Direction45::default());
            }
            let far = if *shared { original.clast_point() + delta } else { original.clast_point() };
            if line.point_count() < 2 || line.cpoint(0) != target || line.clast_point() != far {
                return None;
            }
            world.add_line(node, &mut line, false);
            if !line.is_linked() {
                return None;
            }
            for &id in line.links() {
                if !world.belongs_to(id, node) || moved.contains(id) {
                    return None;
                }
                moved.add(id);
            }
        }
        world.check_colliding_set(node, &moved, ANY_T).is_none().then_some(moved)
    }
}
