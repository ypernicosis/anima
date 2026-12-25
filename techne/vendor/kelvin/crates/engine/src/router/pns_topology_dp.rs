// Port of KiCad 10.0.8 pcbnew/router/pns_topology.cpp (AssembleDiffPair, AssembleTuningPath, walkTuningPath, findLinesFromVia).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::geom::seg::{Ecoord, Seg};
use crate::geom::V2;
use crate::kiid::Kiid;
use crate::pcb::layer::PcbLayerId;
use crate::pcb::length_delay::length_delay_calculation::{is_point_inside_via_pad, optimise_trace_in_pad, optimise_trace_in_via};
use crate::pcb::length_delay::length_delay_calculation_item::{LengthPad, LengthVia};

use super::pns_diff_pair::{common_parallel_projection, DiffPair};
use super::pns_item::{BoardItemRef, Item, ItemId, ItemKey, ARC_T, SEGMENT_T, SOLID_T, VIA_T};
use super::pns_itemset::{ItemSet, SetEntry};
use super::pns_line::Line;
use super::pns_node::{CollisionSearchOptions, World};
use super::pns_router::RouterIface;
use super::pns_topology::Topology;

const FOLLOW_BRANCH_TIMEOUT_MS: u64 = 500;
const DP_PARALLELITY_THRESHOLD: i32 = 5;

#[derive(Clone, Debug, Default)]
pub struct TuningBoardItems {
    pub pads: BTreeMap<Kiid, LengthPad>,
    pub vias: BTreeMap<Kiid, LengthVia>,
}

impl TuningBoardItems {
    pub fn pad(&self, parent: Option<BoardItemRef>) -> Option<&LengthPad> {
        self.pads.get(&parent?.uuid)
    }

    pub fn pcb_via(&self, parent: Option<BoardItemRef>) -> Option<&LengthVia> {
        self.vias.get(&parent?.uuid)
    }
}

#[derive(Clone, Debug)]
struct WalkResult {
    items: ItemSet,
    end_pad: Option<ItemId>,
    length: i64,
}

struct CoupledSearch {
    ref_item: Option<ItemId>,
    coupled_item: Option<ItemId>,
    min_dist_sq: Ecoord,
    min_dist_target_sq: Ecoord,
}

struct WalkState {
    endpoint: V2,
    path_items: ItemSet,
    path_length: i64,
    visited: BTreeSet<ItemId>,
}

fn entry_line_mut(entry: &mut SetEntry) -> Option<&mut Line> {
    match entry {
        SetEntry::Owned(item) => match &mut **item {
            Item::Line(line) => Some(line),
            _ => None,
        },
        SetEntry::Stored(_) => None,
    }
}

impl Topology<'_> {
    fn pcb_layer(iface: &dyn RouterIface, pns_layer: i32) -> PcbLayerId {
        PcbLayerId(iface.get_board_layer_from_pns_layer(pns_layer))
    }

    fn find_lines_from_via(
        &self,
        world: &World<'_>,
        iface: &dyn RouterIface,
        tuning_items: &TuningBoardItems,
        via_id: ItemId,
        visited: &BTreeSet<ItemId>,
    ) -> Vec<Line> {
        let mut result = Vec::new();
        let mut obstacles = BTreeSet::new();
        let opts = CollisionSearchOptions {
            different_nets_only: false,
            override_clearance: 0,
            kind_mask: SEGMENT_T | ARC_T,
            ..CollisionSearchOptions::default()
        };

        let via_ref = world.item(via_id);
        world.query_colliding(self.node, via_ref, &mut obstacles, &opts);

        let via = via_ref.as_via().expect("find_lines_from_via on a non-via item");
        let net = via.base.net;
        let mut assembled = BTreeSet::new();
        let pcb_via = tuning_items.pcb_via(via.base.parent);

        let mut ordered: Vec<&_> = obstacles.iter().collect();
        ordered.sort_by_key(|obstacle| match obstacle.item {
            ItemKey::Stored(id) => (world.item(id).kind() != ARC_T, id),
            _ => (true, ItemId(0)),
        });
        for obs in ordered {
            let ItemKey::Stored(linked) = obs.item else { continue };
            let linked_ref = world.item(linked);
            if linked_ref.net() != net {
                continue;
            }
            if visited.contains(&linked) || assembled.contains(&linked) {
                continue;
            }

            let anchor0 = linked_ref.anchor(0);
            let anchor1 = linked_ref.anchor(1);

            let (anchor0_inside, anchor1_inside) = match pcb_via {
                Some(pcb_via) => {
                    let pcb_layer = Topology::pcb_layer(iface, linked_ref.layer());
                    (is_point_inside_via_pad(pcb_via, anchor0, pcb_layer), is_point_inside_via_pad(pcb_via, anchor1, pcb_layer))
                }
                None => match via.shape(via.base.layers.start()) {
                    Some(shape) => (shape.collide_point(anchor0, 0, None, None), shape.collide_point(anchor1, 0, None, None)),
                    None => (false, false),
                },
            };

            if !anchor0_inside && !anchor1_inside {
                continue;
            }

            let l = world.assemble_line_ex(self.node, linked, None, false, true, true);
            assembled.extend(l.links.iter().copied());
            result.push(l);
        }
        result
    }

    fn walk_tuning_path(
        &self,
        world: &World<'_>,
        iface: &dyn RouterIface,
        tuning_items: &TuningBoardItems,
        start_line: &Line,
        start_from_back: bool,
        visited: &BTreeSet<ItemId>,
    ) -> WalkResult {
        let mut best = WalkResult { items: ItemSet::new(), end_pad: None, length: -1 };
        let net = start_line.base.net;
        let start_time = super::time_limit::Started::now();

        let mut state_stack = vec![WalkState {
            endpoint: if start_from_back { start_line.clast_point() } else { start_line.cpoint(0) },
            path_items: ItemSet::new(),
            path_length: 0,
            visited: visited.clone(),
        }];

        while let Some(mut current) = state_stack.pop() {
            if super::time_limit::elapsed_over(start_time, Duration::from_millis(FOLLOW_BRANCH_TIMEOUT_MS)) {
                break;
            }

            let hits = world.hit_test(self.node, current.endpoint);
            let hit_ids: Vec<ItemId> = hits.items.iter().filter_map(SetEntry::stored).collect();

            let pad = hit_ids.iter().copied().find(|id| {
                let item = world.item(*id);
                item.of_kind(SOLID_T) && item.net() == net && !current.visited.contains(id)
            });

            if let Some(pad) = pad {
                if current.path_length > best.length {
                    best.length = current.path_length;
                    best.items = current.path_items.clone();
                    best.end_pad = Some(pad);
                }

                current.visited.insert(pad);

                for id in &hit_ids {
                    let item = world.item(*id);
                    if !item.of_kind(SEGMENT_T | ARC_T) {
                        continue;
                    }
                    if item.net() != net || current.visited.contains(id) {
                        continue;
                    }

                    let cont_line = world.assemble_line_ex(self.node, *id, None, false, true, true);
                    let ep = current.endpoint;
                    let start_near = (cont_line.cpoint(0) - ep).squared_euclidean_norm()
                        <= (cont_line.clast_point() - ep).squared_euclidean_norm();

                    let mut next = WalkState {
                        endpoint: if start_near { cont_line.clast_point() } else { cont_line.cpoint(0) },
                        path_items: current.path_items.clone(),
                        path_length: current.path_length + cont_line.line.length(),
                        visited: current.visited.clone(),
                    };
                    next.path_items.add_line(&cont_line);
                    next.visited.extend(cont_line.links.iter().copied());
                    state_stack.push(next);
                }
                continue;
            }

            let via = hit_ids.iter().copied().find(|id| {
                let item = world.item(*id);
                item.of_kind(VIA_T) && item.net() == net && !item.is_virtual() && !current.visited.contains(id)
            });

            if let Some(via) = via {
                current.visited.insert(via);

                let continuations = self.find_lines_from_via(world, iface, tuning_items, via, &current.visited);
                let via_parent = world.item(via).base().parent;

                for cont_line in &continuations {
                    let ep = current.endpoint;
                    let start_near_via = (cont_line.cpoint(0) - ep).squared_euclidean_norm()
                        <= (cont_line.clast_point() - ep).squared_euclidean_norm();
                    let forward_endpoint = if start_near_via { cont_line.clast_point() } else { cont_line.cpoint(0) };

                    let mut cont_length = cont_line.line.length();

                    if let Some(pcb_via) = tuning_items.pcb_via(via_parent) {
                        let mut clipped = cont_line.line.clone();
                        let pcb_layer = Topology::pcb_layer(iface, cont_line.base.layers.start());
                        optimise_trace_in_via(&mut clipped, pcb_via, pcb_layer);
                        cont_length = clipped.length();
                    }

                    let mut next = WalkState {
                        endpoint: forward_endpoint,
                        path_items: current.path_items.clone(),
                        path_length: current.path_length + cont_length,
                        visited: current.visited.clone(),
                    };
                    next.path_items.add(via);
                    next.path_items.add_line(cont_line);
                    next.visited.extend(cont_line.links.iter().copied());
                    state_stack.push(next);
                }

                if continuations.is_empty() && current.path_length > best.length {
                    best.length = current.path_length;
                    best.items = current.path_items.clone();
                    best.items.add(via);
                    best.end_pad = None;
                }
            } else if current.path_length > best.length {
                best.length = current.path_length;
                best.items = current.path_items.clone();
                best.end_pad = None;
            }
        }

        best
    }

    pub fn assemble_tuning_path(
        &self,
        world: &World<'_>,
        iface: &dyn RouterIface,
        tuning_items: &TuningBoardItems,
        start: ItemId,
        start_pad: Option<&mut Option<ItemId>>,
        end_pad: Option<&mut Option<ItemId>>,
    ) -> ItemSet {
        let start_ref = world.item(start);
        let mut seg = None;

        if let Some(via) = start_ref.as_via() {
            if let Some(jt) = world.find_joint_for(self.node, via.pos, &start_ref) {
                if jt.is_non_fanout_via(world) {
                    seg = jt.link_list().iter().copied().find(|id| world.item(*id).of_kind(SEGMENT_T | ARC_T));
                }
            }

            if seg.is_none() {
                let continuations = self.find_lines_from_via(world, iface, tuning_items, start, &BTreeSet::new());
                let Some(first) = continuations.first() else {
                    return ItemSet::new();
                };
                seg = first.links.iter().copied().find(|id| world.item(*id).of_kind(SEGMENT_T | ARC_T));
            }
        } else if start_ref.of_kind(SEGMENT_T | ARC_T) {
            seg = Some(start);
        }

        let Some(seg) = seg else {
            return ItemSet::new();
        };

        let l = world.assemble_line_ex(self.node, seg, None, false, true, true);
        let visited: BTreeSet<ItemId> = l.links.iter().copied().collect();

        let left = self.walk_tuning_path(world, iface, tuning_items, &l, false, &visited);
        let right = self.walk_tuning_path(world, iface, tuning_items, &l, true, &visited);

        let mut path = ItemSet::new();
        for entry in &left.items.items {
            path.items.insert(0, entry.clone());
        }
        path.add_line(&l);
        path.items.extend(right.items.items.iter().cloned());

        let mut pad_a = None;
        let mut pad_b = None;

        if let Some(end) = left.end_pad {
            let parent = world.item(end).base().parent;
            if let Some(pad) = tuning_items.pad(parent) {
                pad_a = Some((parent.expect("pad parent").uuid, pad));
                if let Some(out) = start_pad {
                    *out = Some(end);
                }
            }
        }

        if let Some(end) = right.end_pad {
            let parent = world.item(end).base().parent;
            if let Some(pad) = tuning_items.pad(parent) {
                pad_b = Some((parent.expect("pad parent").uuid, pad));
                if let Some(out) = end_pad {
                    *out = Some(end);
                }
            }
        }

        if pad_a.is_none() && pad_b.is_none() {
            return path;
        }

        let process_pad = |path: &mut ItemSet, pad: &LengthPad| {
            for entry in path.items.iter_mut() {
                if let Some(line) = entry_line_mut(entry) {
                    let pcb_layer = Topology::pcb_layer(iface, line.base.layers.start());
                    optimise_trace_in_pad(&mut line.line, pad, pcb_layer);
                }
            }
        };

        if let Some((_, pad)) = pad_a {
            process_pad(&mut path, pad);
        }
        if let Some((_, pad)) = pad_b {
            process_pad(&mut path, pad);
        }

        let mut processed_pads = BTreeSet::new();
        if let Some((uuid, _)) = pad_a {
            processed_pads.insert(uuid);
        }
        if let Some((uuid, _)) = pad_b {
            processed_pads.insert(uuid);
        }

        for idx in 0..path.items.len() {
            let Some(line) = path.items[idx].get(world).as_line() else { continue };
            let ends = [line.cpoint(0), line.clast_point()];
            let line_net = line.base.net;

            for pt in ends {
                let hits = world.hit_test(self.node, pt);
                for entry in &hits.items {
                    let item = entry.get(world);
                    if item.of_kind(SOLID_T) && item.net() == line_net {
                        let parent = item.base().parent;
                        if let Some(intermediate_pad) = tuning_items.pad(parent) {
                            let uuid = parent.expect("pad parent").uuid;
                            if !processed_pads.contains(&uuid) {
                                process_pad(&mut path, intermediate_pad);
                                processed_pads.insert(uuid);
                            }
                        }
                        break;
                    }
                }
            }
        }

        for idx in 0..path.items.len() {
            let item = path.items[idx].get(world);
            if item.kind() != VIA_T {
                continue;
            }
            let Some(pcb_via) = tuning_items.pcb_via(item.base().parent) else { continue };

            for delta in [-1i32, 1] {
                let j = idx as i32 + delta;
                if j < 0 || j >= path.items.len() as i32 {
                    continue;
                }
                if let Some(line) = entry_line_mut(&mut path.items[j as usize]) {
                    let pcb_layer = Topology::pcb_layer(iface, line.base.layers.start());
                    optimise_trace_in_via(&mut line.line, pcb_via, pcb_layer);
                }
            }
        }

        path
    }

    pub fn assemble_diff_pair(&self, world: &World<'_>, start: ItemId, pair: &mut DiffPair) -> bool {
        let start_ref = world.item(start);
        let ref_net = start_ref.net();
        let resolver = world.get_rule_resolver().expect("assemble_diff_pair needs a rule resolver");
        let coupled_net = resolver.dp_coupled_net(ref_net);

        if coupled_net.is_null() || !start_ref.of_kind(SEGMENT_T | ARC_T | VIA_T) {
            return false;
        }

        let mut lp = world.assemble_line_ex(self.node, start, None, false, false, false);

        let start_layers = start_ref.layers();
        let n_items: Vec<ItemId> = world
            .all_items_in_net(self.node, coupled_net, -1)
            .into_iter()
            .filter(|id| {
                let item = world.item(*id);
                item.of_kind(SEGMENT_T | ARC_T) && item.layers() == start_layers
            })
            .collect();

        let mut best = CoupledSearch { ref_item: None, coupled_item: None, min_dist_sq: Ecoord::MAX, min_dist_target_sq: Ecoord::MAX };
        let target_point = start_ref.shape(-1).expect("start item has a shape").centre();

        let find_n_item = |best: &mut CoupledSearch, p_id: ItemId| {
            let p_item = world.item(p_id);
            for &n_id in &n_items {
                let n_item = world.item(n_id);
                let mut dist_sq = Ecoord::MAX;

                if n_item.kind() != p_item.kind() {
                    continue;
                }

                if let (Some(p_seg), Some(n_seg)) = (p_item.as_segment(), n_item.as_segment()) {
                    if n_seg.width() != p_seg.width() {
                        continue;
                    }
                    if !p_seg.seg().approx_parallel(n_seg.seg(), DP_PARALLELITY_THRESHOLD) {
                        continue;
                    }
                    if common_parallel_projection(*p_seg.seg(), *n_seg.seg()).is_none() {
                        continue;
                    }
                    dist_sq = n_seg.seg().squared_distance_seg(p_seg.seg());
                } else if let (Some(p_arc), Some(n_arc)) = (p_item.as_arc(), n_item.as_arc()) {
                    if n_arc.width() != p_arc.width() {
                        continue;
                    }
                    let center_diff = n_arc.arc.center() - p_arc.arc.center();
                    let center_dist_sq = center_diff.squared_euclidean_norm();
                    if center_dist_sq > Seg::square(DP_PARALLELITY_THRESHOLD) {
                        continue;
                    }
                    dist_sq = Seg::square((p_arc.arc.radius() - n_arc.arc.radius()) as i32);
                }

                if dist_sq <= best.min_dist_sq {
                    let dist_target_sq = n_item.shape(-1).expect("coupled item has a shape").squared_distance(target_point, false);
                    if dist_target_sq < best.min_dist_target_sq {
                        best.min_dist_target_sq = dist_target_sq;
                        best.min_dist_sq = dist_sq;
                        best.ref_item = Some(p_id);
                        best.coupled_item = Some(n_id);
                    }
                }
            }
        };

        find_n_item(&mut best, start);

        if best.coupled_item.is_none() {
            let mut links_to_test = BTreeSet::new();
            for i in 0..start_ref.anchor_count() {
                let Some(jt) = world.find_joint_for(self.node, start_ref.anchor(i), &start_ref) else { continue };
                links_to_test.extend(jt.link_list().iter().copied().filter(|link| *link != start));
            }
            for link in links_to_test {
                find_n_item(&mut best, link);
            }
        }

        let (Some(ref_item), Some(coupled_item)) = (best.ref_item, best.coupled_item) else {
            return false;
        };

        let mut ln = world.assemble_line_ex(self.node, coupled_item, None, false, false, false);

        if resolver.dp_net_polarity(ref_net) < 0 {
            std::mem::swap(&mut lp, &mut ln);
        }

        let ref_ref = world.item(ref_item);
        let coupled_ref = world.item(coupled_item);
        let mut gap = -1;

        if ref_ref.kind() == SEGMENT_T {
            let ref_dir = ref_ref.anchor(1) - ref_ref.anchor(0);
            let displacement = ref_ref.anchor(1) - coupled_ref.anchor(1);
            gap = (ref_dir.cross(displacement) / ref_dir.euclidean_norm() as i64).abs() as i32 - lp.width();
        } else if let (Some(ref_arc), Some(coupled_arc)) = (ref_ref.as_arc(), coupled_ref.as_arc()) {
            gap = (ref_arc.arc.radius() - coupled_arc.arc.radius()).abs() as i32 - lp.width();
        }

        pair.assign(&DiffPair::from_lines(&lp, &ln, 0));
        pair.set_width(lp.width());
        pair.base.layers = lp.base.layers;
        pair.set_gap(gap);

        true
    }
}
