// Port of KiCad 10.0.8 pcbnew/router/pns_diff_pair.h and pns_diff_pair.cpp (DIFF_PAIR, CommonParallelProjection).

use crate::geom::direction45::Direction45;
use crate::geom::seg::{Ecoord, Seg};
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::util::rescale_l;

use crate::router::pns_item::{ItemBase, ItemId, ItemRef, NetHandle};
use crate::router::pns_line::Line;
use crate::router::pns_link_holder::LinkHolder;
use crate::router::pns_node::World;
use crate::router::pns_segment::Segment;
use crate::router::pns_via::{Via, ALL_LAYERS};

use super::{build_initial_trace, check_gap, DpGateway, DpPrimitivePair, RangedNum, ANG_OBTUSE, ANG_STRAIGHT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoupledSegments {
    pub coupled_p: Seg,
    pub coupled_n: Seg,
    pub parent_p: Seg,
    pub parent_n: Seg,
    pub index_p: i32,
    pub index_n: i32,
}

pub type CoupledSegmentsVec = Vec<CoupledSegments>;

#[derive(Debug, Default)]
pub struct DiffPair {
    pub base: ItemBase,
    pub links: Vec<ItemId>,
    pub n: ShapeLineChain,
    pub p: ShapeLineChain,
    pub line_p: Line,
    pub line_n: Line,
    pub via_p: Via,
    pub via_n: Via,
    pub has_vias: bool,
    pub net_p: NetHandle,
    pub net_n: NetHandle,
    pub width: i32,
    pub gap: i32,
    pub via_gap: i32,
    pub max_uncoupled_length: i32,
    pub chamfer_limit: i32,
    pub gap_constraint: RangedNum,
}

impl Clone for DiffPair {
    fn clone(&self) -> DiffPair {
        let mut dp = DiffPair::default();
        dp.assign(self);
        dp
    }
}

impl LinkHolder for DiffPair {
    fn links(&self) -> &Vec<ItemId> {
        &self.links
    }

    fn links_mut(&mut self) -> &mut Vec<ItemId> {
        &mut self.links
    }

    fn clear_links(&mut self) {
        self.links.clear();
        self.line_p.clear_links();
        self.line_n.clear_links();
    }
}

impl DiffPair {
    pub fn with_gap(gap: i32) -> DiffPair {
        DiffPair { gap_constraint: RangedNum::new(gap, 0, 0), ..DiffPair::default() }
    }

    pub fn from_chains(p: ShapeLineChain, n: ShapeLineChain, gap: i32) -> DiffPair {
        DiffPair { n, p, gap_constraint: RangedNum::new(gap, 0, 0), ..DiffPair::default() }
    }

    pub fn from_lines(line_p: &Line, line_n: &Line, gap: i32) -> DiffPair {
        DiffPair {
            net_p: line_p.base.net,
            net_n: line_n.base.net,
            p: line_p.line.clone(),
            n: line_n.line.clone(),
            line_p: line_p.clone(),
            line_n: line_n.clone(),
            gap_constraint: RangedNum::new(gap, 0, 0),
            ..DiffPair::default()
        }
    }

    pub fn assign(&mut self, other: &DiffPair) {
        self.n = other.n.clone();
        self.p = other.p.clone();
        self.line_n = other.line_n.clone();
        self.line_p = other.line_p.clone();
        self.via_n = other.via_n.clone();
        self.via_p = other.via_p.clone();
        self.base.layers = other.base.layers;
        self.has_vias = other.has_vias;
        self.net_n = other.net_n;
        self.net_p = other.net_p;
        self.width = other.width;
        self.gap = other.gap;
        self.via_gap = other.via_gap;
        self.max_uncoupled_length = other.max_uncoupled_length;
        self.chamfer_limit = other.chamfer_limit;
        self.gap_constraint = other.gap_constraint;
    }

    pub fn set_shape(&mut self, p: ShapeLineChain, n: ShapeLineChain, swap_lanes: bool) {
        if swap_lanes {
            self.p = n;
            self.n = p;
        } else {
            self.p = p;
            self.n = n;
        }
    }

    pub fn set_shape_from(&mut self, pair: &DiffPair) {
        self.p = pair.p.clone();
        self.n = pair.n.clone();
    }

    pub fn set_nets(&mut self, p: NetHandle, n: NetHandle) {
        self.net_p = p;
        self.net_n = n;
    }

    pub fn set_width(&mut self, width: i32) {
        self.width = width;
        self.n.set_width(width);
        self.p.set_width(width);
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn set_gap(&mut self, gap: i32) {
        self.gap = gap;
        self.gap_constraint = RangedNum::new(gap, 10000, 10000);
    }

    pub fn gap(&self) -> i32 {
        self.gap
    }

    pub fn append_vias(&mut self, via_p: &Via, via_n: &Via) {
        self.has_vias = true;
        self.via_p = via_p.clone();
        self.via_p.set_hole(via_p.hole.clone_item());
        self.via_n = via_n.clone();
        self.via_n.set_hole(via_n.hole.clone_item());
    }

    pub fn remove_vias(&mut self) {
        self.has_vias = false;
        self.line_n.remove_via();
        self.line_p.remove_via();
    }

    pub fn ends_with_vias(&self) -> bool {
        self.has_vias
    }

    pub fn set_via_diameter(&mut self, diameter: i32) {
        self.via_p.set_diameter(ALL_LAYERS, diameter);
        self.via_n.set_diameter(ALL_LAYERS, diameter);
    }

    pub fn set_via_drill(&mut self, drill: i32) {
        self.via_p.set_drill(drill);
        self.via_n.set_drill(drill);
    }

    pub fn net_p(&self) -> NetHandle {
        self.net_p
    }

    pub fn net_n(&self) -> NetHandle {
        self.net_n
    }

    fn update_line(&self, line: &mut Line, shape: &ShapeLineChain, net: NetHandle, via: &Via) {
        line.set_shape(shape.clone());
        line.set_width(self.width);
        line.base.net = net;
        line.base.set_layer(self.base.layers.start());
        line.base.parent = self.base.parent;
        line.base.source_item = self.base.source_item;
        if self.has_vias {
            line.append_via(via);
        }
    }

    pub fn pline(&mut self) -> &mut Line {
        if !self.line_p.is_linked() {
            let mut line = std::mem::take(&mut self.line_p);
            self.update_line(&mut line, &self.p, self.net_p, &self.via_p);
            self.line_p = line;
        }
        &mut self.line_p
    }

    pub fn nline(&mut self) -> &mut Line {
        if !self.line_n.is_linked() {
            let mut line = std::mem::take(&mut self.line_n);
            self.update_line(&mut line, &self.n, self.net_n, &self.via_n);
            self.line_n = line;
        }
        &mut self.line_n
    }

    pub fn ending_primitives(&mut self, world: &World<'_>) -> DpPrimitivePair {
        if self.has_vias {
            return DpPrimitivePair::from_items(ItemRef::from(&self.via_p), ItemRef::from(&self.via_n));
        }
        let l_p = self.pline().clone();
        let l_n = self.nline().clone();

        let s_p = Segment::from_line(world, &l_p, l_p.csegment(-1));
        let s_n = Segment::from_line(world, &l_n, l_n.csegment(-1));

        let mut dpair = DpPrimitivePair::from_items(ItemRef::from(&s_p), ItemRef::from(&s_n));
        dpair.set_anchors(s_p.seg().b, s_n.seg().b);
        dpair
    }

    pub fn skew(&self) -> f64 {
        (self.p.length() - self.n.length()) as f64
    }

    pub fn coupled_segment_pairs(&self, pairs: &mut CoupledSegmentsVec) {
        let p = &self.p;
        let n = &self.n;

        for i in 0..p.segment_count() {
            if p.is_arc_segment(i as usize) {
                continue;
            }
            for j in 0..n.segment_count() {
                if n.is_arc_segment(j as usize) {
                    continue;
                }
                let sp = p.segment(i);
                let sn = n.segment(j);
                let dist = (sp.distance_seg(&sn) - self.width).abs();

                if sp.approx_parallel(&sn, 2) && self.gap_constraint.matches(dist) {
                    if let Some((p_clip, n_clip)) = common_parallel_projection(sp, sn) {
                        pairs.push(CoupledSegments {
                            coupled_p: p_clip,
                            coupled_n: n_clip,
                            parent_p: sp,
                            parent_n: sn,
                            index_p: i,
                            index_n: j,
                        });
                    }
                }
            }
        }
    }

    pub fn coupled_length_chains(&self, a_p: &ShapeLineChain, a_n: &ShapeLineChain) -> i64 {
        let mut total = 0i64;
        for i in 0..a_p.segment_count() {
            for j in 0..a_n.segment_count() {
                let sp = a_p.csegment(i);
                let sn = a_n.csegment(j);
                let dist = (sp.distance_seg(&sn) - self.width).abs();

                if sp.approx_parallel(&sn, 1) && self.gap_constraint.matches(dist) {
                    if let Some((p_clip, _)) = common_parallel_projection(sp, sn) {
                        total += p_clip.length() as i64;
                    }
                }
            }
        }
        total
    }

    pub fn coupled_length(&self) -> f64 {
        let mut pairs = Vec::new();
        self.coupled_segment_pairs(&mut pairs);
        let mut l = 0.0;
        for pair in &pairs {
            l += pair.coupled_p.length() as f64;
        }
        l
    }

    pub fn coupled_length_factor(&self) -> f64 {
        let t = self.total_length();
        if t == 0.0 {
            return 0.0;
        }
        self.coupled_length() / t
    }

    pub fn total_length(&self) -> f64 {
        let len_p = self.p.length() as f64;
        let len_n = self.n.length() as f64;
        (len_n + len_p) / 2.0
    }

    pub fn coupled_length_segs(&self, a_p: &Seg, a_n: &Seg) -> i32 {
        let dist = (a_p.distance_seg(a_n) - self.width).abs();
        if a_p.approx_parallel(a_n, 1) && self.gap_constraint.matches(dist) {
            if let Some((p_clip, _)) = common_parallel_projection(*a_p, *a_n) {
                return p_clip.length();
            }
        }
        0
    }

    pub fn clear(&mut self) {
        self.n.clear();
        self.p.clear();
    }

    pub fn append(&mut self, other: &DiffPair) {
        self.n.append_chain(&other.n);
        self.p.append_chain(&other.p);
    }

    pub fn empty(&self) -> bool {
        self.n.segment_count() == 0 || self.p.segment_count() == 0
    }

    pub fn cp(&self) -> &ShapeLineChain {
        &self.p
    }

    pub fn cn(&self) -> &ShapeLineChain {
        &self.n
    }

    pub fn gap_constraint(&self) -> RangedNum {
        self.gap_constraint
    }

    pub fn build_initial(&mut self, entry: &DpGateway, target: &DpGateway, pref_diagonal: bool) -> bool {
        let p = build_initial_trace(entry.anchor_p(), target.anchor_p(), pref_diagonal);
        let n = build_initial_trace(entry.anchor_n(), target.anchor_n(), pref_diagonal);

        let mut mask = entry.allowed_angles() | ANG_STRAIGHT | ANG_OBTUSE;

        self.p = p.clone();
        self.n = n.clone();

        if entry.has_entry_lines() {
            let entry_dp = entry.entry();
            if !entry_dp.check_connection_angle(self, mask) {
                return false;
            }
            self.p = entry_dp.p;
            self.n = entry_dp.n;
            self.p.append_chain(&p);
            self.n.append_chain(&n);
        } else {
            self.p = p.clone();
            self.n = n.clone();
        }

        mask = target.allowed_angles() | ANG_STRAIGHT | ANG_OBTUSE;

        if target.has_entry_lines() {
            let mut t = target.clone();
            t.reverse();
            let t_entry = t.entry();
            if !self.check_connection_angle(&t_entry, mask) {
                return false;
            }
            self.p.append_chain(&t_entry.p);
            self.n.append_chain(&t_entry.n);
        }

        let configured_gap = self.gap_constraint.value;
        let entry_gap = (entry.anchor_p() - entry.anchor_n()).euclidean_norm();
        let entry_mid = (entry.anchor_p() + entry.anchor_n()) / 2.0;
        let transition_radius = 4 * configured_gap;

        if !check_gap(&p, &n, configured_gap, entry_gap, entry_mid, transition_radius) {
            return false;
        }

        if p.self_intersecting().is_some() || n.self_intersecting().is_some() {
            return false;
        }

        if p.intersects_chain(&n) {
            return false;
        }

        true
    }

    pub fn check_connection_angle(&self, other: &DiffPair, allowed_angles: i32) -> bool {
        let check_p = if self.p.segment_count() == 0 || other.p.segment_count() == 0 {
            true
        } else {
            let p0 = Direction45::from_seg(&self.p.csegment(-1), false);
            let p1 = Direction45::from_seg(&other.p.csegment(0), false);
            p0.angle(&p1) as i32 & allowed_angles != 0
        };

        let check_n = if self.n.segment_count() == 0 || other.n.segment_count() == 0 {
            true
        } else {
            let n0 = Direction45::from_seg(&self.n.csegment(-1), false);
            let n1 = Direction45::from_seg(&other.n.csegment(0), false);
            n0.angle(&n1) as i32 & allowed_angles != 0
        };

        check_p && check_n
    }
}

pub fn common_parallel_projection(p: Seg, n: Seg) -> Option<(Seg, Seg)> {
    let n_proj_p = Seg::new(p.line_project(n.a), p.line_project(n.b));

    let mut t_a: Ecoord = 0;
    let mut t_b: Ecoord = p.tcoef(p.b);

    let mut tproj_a = p.tcoef(n_proj_p.a);
    let mut tproj_b = p.tcoef(n_proj_p.b);

    if t_b < t_a {
        std::mem::swap(&mut t_b, &mut t_a);
    }
    if tproj_b < tproj_a {
        std::mem::swap(&mut tproj_b, &mut tproj_a);
    }
    if t_b <= tproj_a {
        return None;
    }
    if t_a >= tproj_b {
        return None;
    }

    let mut tv = [0, p.tcoef(p.b), p.tcoef(n_proj_p.a), p.tcoef(n_proj_p.b)];
    tv.sort();

    let p_len_sq = p.squared_length();
    let dp = p.b - p.a;

    let mut p_clip = Seg::default();
    p_clip.a.x = (p.a.x as i64 + rescale_l(dp.x as i64, tv[1], p_len_sq)) as i32;
    p_clip.a.y = (p.a.y as i64 + rescale_l(dp.y as i64, tv[1], p_len_sq)) as i32;
    p_clip.b.x = (p.a.x as i64 + rescale_l(dp.x as i64, tv[2], p_len_sq)) as i32;
    p_clip.b.y = (p.a.y as i64 + rescale_l(dp.y as i64, tv[2], p_len_sq)) as i32;

    let mut n_clip = Seg::default();
    n_clip.a = n.line_project(p_clip.a);
    n_clip.b = n.line_project(p_clip.b);

    Some((p_clip, n_clip))
}
