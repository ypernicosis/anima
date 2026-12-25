// Port of KiCad 10.0.8 pcbnew/router/pns_component_dragger.h and pns_component_dragger.cpp.

use std::collections::BTreeSet;

use crate::geom::direction45::Direction45;
use crate::geom::V2;
use crate::settings::layer_ids::UNDEFINED_LAYER;

use super::pns_algo_base::AlgoCtx;
use super::pns_item::{ItemId, NetHandle, ANY_T, ARC_T, SEGMENT_T, SOLID_T};
use super::pns_itemset::ItemSet;
use super::pns_joint::Joint;
use super::pns_line::Line;
use super::pns_link_holder::LinkHolder;
use super::pns_node::{NodeId, World};
use super::pns_router::{commit_routing, DM_COMPONENT};

struct DraggedConnection {
    orig_line: Line,
    attached_pad: ItemId,
    p_orig: V2,
    p_next: V2,
    offset: V2,
}

pub struct ComponentDragger {
    world: NodeId,
    solids: BTreeSet<ItemId>,
    fixed_items: BTreeSet<ItemId>,
    conns: Vec<DraggedConnection>,
    dragged_items: ItemSet,
    initial_dragged_items: ItemSet,
    current_node: Option<NodeId>,
    p0: V2,
}

impl ComponentDragger {
    pub fn new(world: NodeId) -> ComponentDragger {
        ComponentDragger {
            world,
            solids: BTreeSet::new(),
            fixed_items: BTreeSet::new(),
            conns: Vec::new(),
            dragged_items: ItemSet::new(),
            initial_dragged_items: ItemSet::new(),
            current_node: None,
            p0: V2::ZERO,
        }
    }

    pub fn set_world(&mut self, world: NodeId) {
        self.world = world;
    }

    fn add_linked(
        &mut self,
        world: &World<'_>,
        primitives: &ItemSet,
        seen_items: &mut BTreeSet<ItemId>,
        solid: ItemId,
        joint: &Joint,
        item_id: ItemId,
        offset: V2,
    ) {
        if !seen_items.insert(item_id) {
            return;
        }

        let item = world.item(item_id);
        let other_end = if joint.pos() == item.anchor(0) { item.anchor(1) } else { item.anchor(0) };
        let pad_in_primitives =
            |jt: &Joint| jt.link_count(world, SOLID_T) != 0 && jt.link_list().iter().any(|id| primitives.contains(*id));

        if world.find_joint(self.world, other_end, item.layer(), item.net()).is_some_and(pad_in_primitives) {
            self.fixed_items.insert(item_id);
            return;
        }

        let mut seg_index = 0;
        let orig_line = world.assemble_line_ex(self.world, item_id, Some(&mut seg_index), false, false, true);

        let j_a = world.find_joint(self.world, orig_line.line.cpoint(0), item.layer(), item.net());
        let j_b = world.find_joint(self.world, orig_line.line.clast_point(), item.layer(), item.net());

        let j_search = if j_a.is_some_and(|j| std::ptr::eq(j, joint)) { j_b } else { j_a };

        if j_search.is_some_and(pad_in_primitives) {
            self.fixed_items.extend(orig_line.links().iter().copied());
            return;
        }

        self.conns.push(DraggedConnection { orig_line, attached_pad: solid, p_orig: V2::ZERO, p_next: V2::ZERO, offset });
    }

    pub fn start(&mut self, world: &World<'_>, p: V2, primitives: &ItemSet) -> bool {
        self.current_node = None;
        self.initial_dragged_items = primitives.clone();
        self.p0 = p;

        let mut seen_items = BTreeSet::new();

        for id in primitives.items.iter().filter_map(|e| e.stored()) {
            let item = world.item(id);

            if item.kind() != SOLID_T {
                continue;
            }

            self.solids.insert(id);

            if !item.is_routable() {
                continue;
            }

            let solid = item.as_solid().expect("a solid item");
            let jt = world.find_joint_for(self.world, solid.pos, &item).expect("a routable solid has a joint");

            for &link in jt.link_list() {
                if world.item(link).of_kind(SEGMENT_T | ARC_T) {
                    self.add_linked(world, primitives, &mut seen_items, id, jt, link, V2::ZERO);
                }
            }

            let extra_joints =
                world.query_joints(self.world, &solid.hull(0, 0).bbox(0), solid.base.layers, SEGMENT_T | ARC_T);

            for extra_joint in extra_joints {
                if extra_joint.net() == jt.net() && extra_joint.link_count(world, -1) == 1 {
                    let li = extra_joint.link_list()[0];

                    if world.item(li).collide(item, world, self.world, item.layer()) {
                        self.add_linked(world, primitives, &mut seen_items, id, extra_joint, li, extra_joint.pos() - solid.pos);
                    }
                }
            }
        }

        true
    }

    pub fn drag(&mut self, world: &mut World<'_>, p: V2) -> bool {
        world.kill_children(self.world);
        let current = world.branch(self.world);
        self.current_node = Some(current);

        for id in self.initial_dragged_items.items.iter().filter_map(|e| e.stored()) {
            world.remove(current, id);
        }

        self.dragged_items.clear();

        for &s in &self.solids {
            let item = world.item(s);
            let routable = item.is_routable();
            let solid = item.as_solid().expect("a solid item");
            let s_pos = solid.pos;
            let p_next = p - self.p0 + s_pos;
            let mut snew = solid.clone();
            snew.set_pos(p_next);

            let new_id = world.add_solid(current, snew);
            self.dragged_items.add(new_id);

            if !routable {
                continue;
            }

            for l in self.conns.iter_mut().filter(|l| l.attached_pad == s) {
                l.p_orig = s_pos + l.offset;
                l.p_next = p_next + l.offset;
            }
        }

        let delta = p - self.p0;

        for &id in &self.fixed_items {
            world.remove(current, id);

            let item = world.item(id);
            let new_id = match item.kind() {
                SEGMENT_T => {
                    let s = item.as_segment().expect("a segment item");
                    let mut s_new = s.clone();
                    let orig = *s.seg();
                    s_new.set_ends(delta + orig.a, delta + orig.b);
                    world.add_segment(current, s_new, false)
                }
                ARC_T => {
                    let mut a_new = item.as_arc().expect("an arc item").clone_item();
                    a_new.arc.move_by(delta);
                    world.add_arc(current, a_new, false)
                }
                _ => panic!("Unexpected item type in COMPONENT_DRAGGER::m_fixedItems"),
            };

            if let Some(new_id) = new_id {
                self.dragged_items.add(new_id);
            }
        }

        for cn in &self.conns {
            let mut l_new = cn.orig_line.clone();
            l_new.unmark(world, -1);
            l_new.clear_links();
            l_new.drag_corner(cn.p_next, cn.orig_line.line.find(cn.p_orig, 0), false, Direction45::default());

            self.dragged_items.add_line(&l_new);

            let mut l_orig = cn.orig_line.clone();
            world.remove_line(current, &mut l_orig);
            world.add_line(current, &mut l_new, false);
        }

        true
    }

    pub fn fix_route(&mut self, ctx: &mut AlgoCtx<'_, '_>, force_commit: bool) -> bool {
        let node = self.current_node();

        if ctx.settings.allow_drc_violations()
            || force_commit
            || ctx.world.check_colliding_set(node, &self.dragged_items, ANY_T).is_none()
        {
            commit_routing(ctx.world, node);
            return true;
        }

        false
    }

    pub fn current_node(&self) -> NodeId {
        self.current_node.unwrap_or(self.world)
    }

    pub fn current_nets(&self) -> Vec<NetHandle> {
        Vec::new()
    }

    pub fn current_layer(&self) -> i32 {
        UNDEFINED_LAYER
    }

    pub fn traces(&self) -> ItemSet {
        self.dragged_items.clone()
    }

    pub fn mode(&self) -> i32 {
        DM_COMPONENT
    }

    pub fn get_force_mark_obstacles_mode(&self, _drag_status: &mut bool) -> bool {
        false
    }
}
