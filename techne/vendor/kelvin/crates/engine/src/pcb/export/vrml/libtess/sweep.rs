// Port of SGI libtess (Mesa GLU 9.0.3 src/libtess/sweep.c), the GLU tessellator that KiCad 10.0.8
// utils/idftools/vrml_layer.cpp calls.
// SGI FREE SOFTWARE LICENSE B (Version 2.0, Sept. 18, 2008). Copyright (C) 1991-2000 Silicon Graphics, Inc. All Rights
// Reserved. See the notice in mod.rs and http://oss.sgi.com/projects/FreeB/.

use super::dict::{Dict, NodeId};
use super::geom::{St, edge_eval, edge_intersect, edge_sign, vert_eq, vert_l1_dist, vert_leq};
use super::mesh::{E_HEAD, EId, F_HEAD, Mesh, NONE, RId, V_HEAD, VId, sym};
use super::priorityq::PriorityQ;
use super::{Combine, Data, MAX_COORD, WindingRule};

const SENTINEL_COORD: f64 = 4.0 * MAX_COORD;

#[derive(Debug, Clone)]
struct ActiveRegion {
    e_up: EId,
    node_up: NodeId,
    winding_number: i32,
    inside: bool,
    sentinel: bool,
    dirty: bool,
    fix_upper_edge: bool,
}

struct Sweep<'a> {
    mesh: &'a mut Mesh,
    winding_rule: WindingRule,
    dict: Dict,
    pq: PriorityQ,
    regions: Vec<ActiveRegion>,
    event: VId,
    combined: &'a mut Vec<Combine>,
}

fn is_winding_inside(rule: WindingRule, n: i32) -> bool {
    match rule {
        WindingRule::Odd => n & 1 != 0,
        WindingRule::NonZero => n != 0,
        WindingRule::Positive => n > 0,
        WindingRule::Negative => n < 0,
        WindingRule::AbsGeqTwo => n >= 2 || n <= -2,
    }
}

pub fn compute_interior(mesh: &mut Mesh, winding_rule: WindingRule, combined: &mut Vec<Combine>) {
    let mut sweep = Sweep { mesh, winding_rule, dict: Dict::new(), pq: PriorityQ::new(), regions: Vec::new(), event: NONE, combined };
    sweep.remove_degenerate_edges();
    sweep.init_priority_q();
    sweep.init_edge_dict();
    loop {
        let v = sweep.pq.extract_min(&sweep.mesh.v);
        if v == NONE {
            break;
        }
        loop {
            let v_next = sweep.pq.minimum(&sweep.mesh.v);
            if v_next == NONE || !vert_eq(sweep.st(v_next), sweep.st(v)) {
                break;
            }
            let v_next = sweep.pq.extract_min(&sweep.mesh.v);
            let (a, b) = (sweep.mesh.vx(v).an_edge, sweep.mesh.vx(v_next).an_edge);
            sweep.splice_merge_vertices(a, b);
        }
        sweep.sweep_event(v);
    }
    sweep.done_edge_dict();
    sweep.remove_degenerate_faces();
}

impl Sweep<'_> {
    fn st(&self, v: VId) -> St {
        let vertex = self.mesh.vx(v);
        St { s: vertex.s, t: vertex.t }
    }

    fn reg(&self, r: RId) -> &ActiveRegion {
        &self.regions[r as usize]
    }

    fn reg_mut(&mut self, r: RId) -> &mut ActiveRegion {
        &mut self.regions[r as usize]
    }

    fn e_up(&self, r: RId) -> EId {
        self.reg(r).e_up
    }

    fn region_below(&self, r: RId) -> RId {
        self.dict.key(self.dict.pred(self.reg(r).node_up))
    }

    fn region_above(&self, r: RId) -> RId {
        self.dict.key(self.dict.succ(self.reg(r).node_up))
    }

    fn add_winding(&mut self, e_dst: EId, e_src: EId) {
        let (w, w_sym) = (self.mesh.ed(e_src).winding, self.mesh.ed(sym(e_src)).winding);
        self.mesh.ed_mut(e_dst).winding += w;
        self.mesh.ed_mut(sym(e_dst)).winding += w_sym;
    }

    fn edge_leq(&self, e1: EId, e2: EId) -> bool {
        let event = self.event;
        let m = &*self.mesh;
        let ev = self.st(event);
        if m.dst(e1) == event {
            if m.dst(e2) == event {
                if vert_leq(self.st(m.org(e1)), self.st(m.org(e2))) {
                    return edge_sign(self.st(m.dst(e2)), self.st(m.org(e1)), self.st(m.org(e2))) <= 0.0;
                }
                return edge_sign(self.st(m.dst(e1)), self.st(m.org(e2)), self.st(m.org(e1))) >= 0.0;
            }
            return edge_sign(self.st(m.dst(e2)), ev, self.st(m.org(e2))) <= 0.0;
        }
        if m.dst(e2) == event {
            return edge_sign(self.st(m.dst(e1)), ev, self.st(m.org(e1))) >= 0.0;
        }
        let t1 = edge_eval(self.st(m.dst(e1)), ev, self.st(m.org(e1)));
        let t2 = edge_eval(self.st(m.dst(e2)), ev, self.st(m.org(e2)));
        t1 >= t2
    }

    fn region_leq(&self, r1: RId, r2: RId) -> bool {
        self.edge_leq(self.e_up(r1), self.e_up(r2))
    }

    fn delete_region(&mut self, reg: RId) {
        let e_up = self.e_up(reg);
        self.mesh.ed_mut(e_up).active_region = NONE;
        let node = self.reg(reg).node_up;
        self.dict.delete(node);
    }

    fn fix_upper_edge(&mut self, reg: RId, new_edge: EId) {
        let e_up = self.e_up(reg);
        self.mesh.mesh_delete(e_up);
        let region = self.reg_mut(reg);
        region.fix_upper_edge = false;
        region.e_up = new_edge;
        self.mesh.ed_mut(new_edge).active_region = reg;
    }

    fn top_left_region(&mut self, mut reg: RId) -> RId {
        let org = self.mesh.org(self.e_up(reg));
        loop {
            reg = self.region_above(reg);
            if self.mesh.org(self.e_up(reg)) != org {
                break;
            }
        }
        if self.reg(reg).fix_upper_edge {
            let below_up = self.e_up(self.region_below(reg));
            let e = self.mesh.connect(sym(below_up), self.mesh.lnext(self.e_up(reg)));
            self.fix_upper_edge(reg, e);
            reg = self.region_above(reg);
        }
        reg
    }

    fn top_right_region(&self, mut reg: RId) -> RId {
        let dst = self.mesh.dst(self.e_up(reg));
        loop {
            reg = self.region_above(reg);
            if self.mesh.dst(self.e_up(reg)) != dst {
                return reg;
            }
        }
    }

    fn add_region_below(&mut self, reg_above: RId, e_new_up: EId) -> RId {
        let reg_new = self.regions.len() as RId;
        self.regions.push(ActiveRegion {
            e_up: e_new_up,
            node_up: NONE,
            winding_number: 0,
            inside: false,
            sentinel: false,
            dirty: false,
            fix_upper_edge: false,
        });
        let node_above = self.reg(reg_above).node_up;
        let mut dict = std::mem::replace(&mut self.dict, Dict::new());
        let node = dict.insert_before(node_above, reg_new, |a, b| self.region_leq(a, b));
        self.dict = dict;
        self.reg_mut(reg_new).node_up = node;
        self.mesh.ed_mut(e_new_up).active_region = reg_new;
        reg_new
    }

    fn compute_winding(&mut self, reg: RId) {
        let above = self.region_above(reg);
        let number = self.reg(above).winding_number + self.mesh.ed(self.e_up(reg)).winding;
        let inside = is_winding_inside(self.winding_rule, number);
        let region = self.reg_mut(reg);
        region.winding_number = number;
        region.inside = inside;
    }

    fn finish_region(&mut self, reg: RId) {
        let e = self.e_up(reg);
        let f = self.mesh.lface(e);
        let inside = self.reg(reg).inside;
        let face = self.mesh.fc_mut(f);
        face.inside = inside;
        face.an_edge = e;
        self.delete_region(reg);
    }

    fn finish_left_regions(&mut self, reg_first: RId, reg_last: RId) -> EId {
        let mut reg_prev = reg_first;
        let mut e_prev = self.e_up(reg_first);
        while reg_prev != reg_last {
            self.reg_mut(reg_prev).fix_upper_edge = false;
            let reg = self.region_below(reg_prev);
            let mut e = self.e_up(reg);
            if self.mesh.org(e) != self.mesh.org(e_prev) {
                if !self.reg(reg).fix_upper_edge {
                    self.finish_region(reg_prev);
                    break;
                }
                e = self.mesh.connect(self.mesh.lprev(e_prev), sym(e));
                self.fix_upper_edge(reg, e);
            }
            if self.mesh.onext(e_prev) != e {
                self.mesh.mesh_splice(self.mesh.oprev(e), e);
                self.mesh.mesh_splice(e_prev, e);
            }
            self.finish_region(reg_prev);
            e_prev = self.e_up(reg);
            reg_prev = reg;
        }
        e_prev
    }

    fn add_right_edges(&mut self, reg_up: RId, e_first: EId, e_last: EId, mut e_top_left: EId, clean_up: bool) {
        let mut first_time = true;
        let mut e = e_first;
        loop {
            self.add_region_below(reg_up, sym(e));
            e = self.mesh.onext(e);
            if e == e_last {
                break;
            }
        }
        if e_top_left == NONE {
            e_top_left = self.mesh.rprev(self.e_up(self.region_below(reg_up)));
        }
        let mut reg_prev = reg_up;
        let mut e_prev = e_top_left;
        let mut reg;
        loop {
            reg = self.region_below(reg_prev);
            e = sym(self.e_up(reg));
            if self.mesh.org(e) != self.mesh.org(e_prev) {
                break;
            }
            if self.mesh.onext(e) != e_prev {
                self.mesh.mesh_splice(self.mesh.oprev(e), e);
                self.mesh.mesh_splice(self.mesh.oprev(e_prev), e);
            }
            let number = self.reg(reg_prev).winding_number - self.mesh.ed(e).winding;
            let inside = is_winding_inside(self.winding_rule, number);
            let region = self.reg_mut(reg);
            region.winding_number = number;
            region.inside = inside;
            self.reg_mut(reg_prev).dirty = true;
            if !first_time && self.check_for_right_splice(reg_prev) {
                self.add_winding(e, e_prev);
                self.delete_region(reg_prev);
                self.mesh.mesh_delete(e_prev);
            }
            first_time = false;
            reg_prev = reg;
            e_prev = e;
        }
        self.reg_mut(reg_prev).dirty = true;
        if clean_up {
            self.walk_dirty_regions(reg_prev);
        }
    }

    fn call_combine(&mut self, isect: VId, data: [Option<Data>; 4], weights: [f32; 4]) {
        let coords = self.mesh.vx(isect).coords;
        self.combined.push(Combine { coords, data, weights });
        self.mesh.vx_mut(isect).data = Some(Data::Combined(self.combined.len() - 1));
    }

    fn splice_merge_vertices(&mut self, e1: EId, e2: EId) {
        let data = [self.mesh.vx(self.mesh.org(e1)).data, self.mesh.vx(self.mesh.org(e2)).data, None, None];
        self.call_combine(self.mesh.org(e1), data, [0.5, 0.5, 0.0, 0.0]);
        self.mesh.mesh_splice(e1, e2);
    }

    fn vertex_weights(&mut self, isect: VId, org: VId, dst: VId) -> [f32; 2] {
        let t1 = vert_l1_dist(self.st(org), self.st(isect));
        let t2 = vert_l1_dist(self.st(dst), self.st(isect));
        let w0 = (0.5 * t2 / (t1 + t2)) as f32;
        let w1 = (0.5 * t1 / (t1 + t2)) as f32;
        let (o, d) = (self.mesh.vx(org).coords, self.mesh.vx(dst).coords);
        let coords = &mut self.mesh.vx_mut(isect).coords;
        for i in 0..3 {
            coords[i] += f64::from(w0) * o[i] + f64::from(w1) * d[i];
        }
        [w0, w1]
    }

    fn get_intersect_data(&mut self, isect: VId, org_up: VId, dst_up: VId, org_lo: VId, dst_lo: VId) {
        let data = [org_up, dst_up, org_lo, dst_lo].map(|v| self.mesh.vx(v).data);
        self.mesh.vx_mut(isect).coords = [0.0; 3];
        let [w0, w1] = self.vertex_weights(isect, org_up, dst_up);
        let [w2, w3] = self.vertex_weights(isect, org_lo, dst_lo);
        self.call_combine(isect, data, [w0, w1, w2, w3]);
    }

    fn check_for_right_splice(&mut self, reg_up: RId) -> bool {
        let reg_lo = self.region_below(reg_up);
        let e_up = self.e_up(reg_up);
        let e_lo = self.e_up(reg_lo);
        let m = &*self.mesh;
        if vert_leq(self.st(m.org(e_up)), self.st(m.org(e_lo))) {
            if edge_sign(self.st(m.dst(e_lo)), self.st(m.org(e_up)), self.st(m.org(e_lo))) > 0.0 {
                return false;
            }
            if !vert_eq(self.st(m.org(e_up)), self.st(m.org(e_lo))) {
                self.mesh.split_edge(sym(e_lo));
                self.mesh.mesh_splice(e_up, self.mesh.oprev(e_lo));
                self.reg_mut(reg_up).dirty = true;
                self.reg_mut(reg_lo).dirty = true;
            } else if m.org(e_up) != m.org(e_lo) {
                let handle = m.vx(m.org(e_up)).pq_handle;
                self.pq.delete(&self.mesh.v, handle);
                self.splice_merge_vertices(self.mesh.oprev(e_lo), e_up);
            }
        } else {
            if edge_sign(self.st(m.dst(e_up)), self.st(m.org(e_lo)), self.st(m.org(e_up))) < 0.0 {
                return false;
            }
            let above = self.region_above(reg_up);
            self.reg_mut(above).dirty = true;
            self.reg_mut(reg_up).dirty = true;
            self.mesh.split_edge(sym(e_up));
            self.mesh.mesh_splice(self.mesh.oprev(e_lo), e_up);
        }
        true
    }

    fn check_for_left_splice(&mut self, reg_up: RId) -> bool {
        let reg_lo = self.region_below(reg_up);
        let e_up = self.e_up(reg_up);
        let e_lo = self.e_up(reg_lo);
        let m = &*self.mesh;
        if vert_leq(self.st(m.dst(e_up)), self.st(m.dst(e_lo))) {
            if edge_sign(self.st(m.dst(e_up)), self.st(m.dst(e_lo)), self.st(m.org(e_up))) < 0.0 {
                return false;
            }
            let above = self.region_above(reg_up);
            self.reg_mut(above).dirty = true;
            self.reg_mut(reg_up).dirty = true;
            let e = self.mesh.split_edge(e_up);
            self.mesh.mesh_splice(sym(e_lo), e);
            let lface = self.mesh.lface(e);
            self.mesh.fc_mut(lface).inside = self.reg(reg_up).inside;
        } else {
            if edge_sign(self.st(m.dst(e_lo)), self.st(m.dst(e_up)), self.st(m.org(e_lo))) > 0.0 {
                return false;
            }
            self.reg_mut(reg_up).dirty = true;
            self.reg_mut(reg_lo).dirty = true;
            let e = self.mesh.split_edge(e_lo);
            self.mesh.mesh_splice(self.mesh.lnext(e_up), sym(e_lo));
            let rface = self.mesh.rface(e);
            self.mesh.fc_mut(rface).inside = self.reg(reg_up).inside;
        }
        true
    }

    fn check_for_intersect(&mut self, mut reg_up: RId) -> bool {
        let mut reg_lo = self.region_below(reg_up);
        let e_up = self.e_up(reg_up);
        let mut e_lo = self.e_up(reg_lo);
        let org_up = self.mesh.org(e_up);
        let org_lo = self.mesh.org(e_lo);
        let dst_up = self.mesh.dst(e_up);
        let dst_lo = self.mesh.dst(e_lo);
        let (s_org_up, s_org_lo, s_dst_up, s_dst_lo) = (self.st(org_up), self.st(org_lo), self.st(dst_up), self.st(dst_lo));
        let event = self.event;
        let s_event = self.st(event);

        if org_up == org_lo {
            return false;
        }
        let t_min_up = if s_org_up.t <= s_dst_up.t { s_org_up.t } else { s_dst_up.t };
        let t_max_lo = if s_org_lo.t >= s_dst_lo.t { s_org_lo.t } else { s_dst_lo.t };
        if t_min_up > t_max_lo {
            return false;
        }
        if vert_leq(s_org_up, s_org_lo) {
            if edge_sign(s_dst_lo, s_org_up, s_org_lo) > 0.0 {
                return false;
            }
        } else if edge_sign(s_dst_up, s_org_lo, s_org_up) < 0.0 {
            return false;
        }

        let mut isect = edge_intersect(s_dst_up, s_org_up, s_dst_lo, s_org_lo);
        if vert_leq(isect, s_event) {
            isect = s_event;
        }
        let org_min = if vert_leq(s_org_up, s_org_lo) { s_org_up } else { s_org_lo };
        if vert_leq(org_min, isect) {
            isect = org_min;
        }

        if vert_eq(isect, s_org_up) || vert_eq(isect, s_org_lo) {
            self.check_for_right_splice(reg_up);
            return false;
        }

        if (!vert_eq(s_dst_up, s_event) && edge_sign(s_dst_up, s_event, isect) >= 0.0)
            || (!vert_eq(s_dst_lo, s_event) && edge_sign(s_dst_lo, s_event, isect) <= 0.0)
        {
            if dst_lo == event {
                self.mesh.split_edge(sym(e_up));
                self.mesh.mesh_splice(sym(e_lo), e_up);
                reg_up = self.top_left_region(reg_up);
                let e_up = self.e_up(self.region_below(reg_up));
                let below = self.region_below(reg_up);
                self.finish_left_regions(below, reg_lo);
                self.add_right_edges(reg_up, self.mesh.oprev(e_up), e_up, e_up, true);
                return true;
            }
            if dst_up == event {
                self.mesh.split_edge(sym(e_lo));
                self.mesh.mesh_splice(self.mesh.lnext(e_up), self.mesh.oprev(e_lo));
                reg_lo = reg_up;
                reg_up = self.top_right_region(reg_up);
                let e = self.mesh.rprev(self.e_up(self.region_below(reg_up)));
                self.reg_mut(reg_lo).e_up = self.mesh.oprev(e_lo);
                e_lo = self.finish_left_regions(reg_lo, NONE);
                self.add_right_edges(reg_up, self.mesh.onext(e_lo), self.mesh.rprev(e_up), e, true);
                return true;
            }
            if edge_sign(s_dst_up, s_event, isect) >= 0.0 {
                let above = self.region_above(reg_up);
                self.reg_mut(above).dirty = true;
                self.reg_mut(reg_up).dirty = true;
                self.mesh.split_edge(sym(e_up));
                let org = self.mesh.org(e_up);
                self.mesh.vx_mut(org).s = s_event.s;
                self.mesh.vx_mut(org).t = s_event.t;
            }
            if edge_sign(s_dst_lo, s_event, isect) <= 0.0 {
                self.reg_mut(reg_up).dirty = true;
                self.reg_mut(reg_lo).dirty = true;
                self.mesh.split_edge(sym(e_lo));
                let org = self.mesh.org(e_lo);
                self.mesh.vx_mut(org).s = s_event.s;
                self.mesh.vx_mut(org).t = s_event.t;
            }
            return false;
        }

        self.mesh.split_edge(sym(e_up));
        self.mesh.split_edge(sym(e_lo));
        self.mesh.mesh_splice(self.mesh.oprev(e_lo), e_up);
        let new_org = self.mesh.org(e_up);
        self.mesh.vx_mut(new_org).s = isect.s;
        self.mesh.vx_mut(new_org).t = isect.t;
        let handle = self.pq.insert(&self.mesh.v, new_org);
        self.mesh.vx_mut(new_org).pq_handle = handle;
        self.get_intersect_data(new_org, org_up, dst_up, org_lo, dst_lo);
        let above = self.region_above(reg_up);
        self.reg_mut(above).dirty = true;
        self.reg_mut(reg_up).dirty = true;
        self.reg_mut(reg_lo).dirty = true;
        false
    }

    fn walk_dirty_regions(&mut self, mut reg_up: RId) {
        let mut reg_lo = self.region_below(reg_up);
        loop {
            while self.reg(reg_lo).dirty {
                reg_up = reg_lo;
                reg_lo = self.region_below(reg_lo);
            }
            if !self.reg(reg_up).dirty {
                reg_lo = reg_up;
                reg_up = self.region_above(reg_up);
                if reg_up == NONE || !self.reg(reg_up).dirty {
                    return;
                }
            }
            self.reg_mut(reg_up).dirty = false;
            let mut e_up = self.e_up(reg_up);
            let mut e_lo = self.e_up(reg_lo);

            if self.mesh.dst(e_up) != self.mesh.dst(e_lo) && self.check_for_left_splice(reg_up) {
                if self.reg(reg_lo).fix_upper_edge {
                    self.delete_region(reg_lo);
                    self.mesh.mesh_delete(e_lo);
                    reg_lo = self.region_below(reg_up);
                    e_lo = self.e_up(reg_lo);
                } else if self.reg(reg_up).fix_upper_edge {
                    self.delete_region(reg_up);
                    self.mesh.mesh_delete(e_up);
                    reg_up = self.region_above(reg_lo);
                    e_up = self.e_up(reg_up);
                }
            }
            if self.mesh.org(e_up) != self.mesh.org(e_lo) {
                if self.mesh.dst(e_up) != self.mesh.dst(e_lo)
                    && !self.reg(reg_up).fix_upper_edge
                    && !self.reg(reg_lo).fix_upper_edge
                    && (self.mesh.dst(e_up) == self.event || self.mesh.dst(e_lo) == self.event)
                {
                    if self.check_for_intersect(reg_up) {
                        return;
                    }
                } else {
                    self.check_for_right_splice(reg_up);
                }
            }
            if self.mesh.org(e_up) == self.mesh.org(e_lo) && self.mesh.dst(e_up) == self.mesh.dst(e_lo) {
                self.add_winding(e_lo, e_up);
                self.delete_region(reg_up);
                self.mesh.mesh_delete(e_up);
                reg_up = self.region_above(reg_lo);
            }
        }
    }

    fn connect_right_vertex(&mut self, mut reg_up: RId, mut e_bottom_left: EId) {
        let mut e_top_left = self.mesh.onext(e_bottom_left);
        let reg_lo = self.region_below(reg_up);
        let e_up = self.e_up(reg_up);
        let e_lo = self.e_up(reg_lo);
        let mut degenerate = false;

        if self.mesh.dst(e_up) != self.mesh.dst(e_lo) {
            self.check_for_intersect(reg_up);
        }
        let event = self.event;
        if vert_eq(self.st(self.mesh.org(e_up)), self.st(event)) {
            self.mesh.mesh_splice(self.mesh.oprev(e_top_left), e_up);
            reg_up = self.top_left_region(reg_up);
            e_top_left = self.e_up(self.region_below(reg_up));
            let below = self.region_below(reg_up);
            self.finish_left_regions(below, reg_lo);
            degenerate = true;
        }
        if vert_eq(self.st(self.mesh.org(e_lo)), self.st(event)) {
            self.mesh.mesh_splice(e_bottom_left, self.mesh.oprev(e_lo));
            e_bottom_left = self.finish_left_regions(reg_lo, NONE);
            degenerate = true;
        }
        if degenerate {
            self.add_right_edges(reg_up, self.mesh.onext(e_bottom_left), e_top_left, e_top_left, true);
            return;
        }

        let e_new = if vert_leq(self.st(self.mesh.org(e_lo)), self.st(self.mesh.org(e_up))) { self.mesh.oprev(e_lo) } else { e_up };
        let e_new = self.mesh.connect(self.mesh.lprev(e_bottom_left), e_new);
        let e_new_onext = self.mesh.onext(e_new);
        self.add_right_edges(reg_up, e_new, e_new_onext, e_new_onext, false);
        let region = self.mesh.ed(sym(e_new)).active_region;
        self.reg_mut(region).fix_upper_edge = true;
        self.walk_dirty_regions(reg_up);
    }

    fn connect_left_degenerate(&mut self, mut reg_up: RId, v_event: VId) {
        let e = self.e_up(reg_up);
        if vert_eq(self.st(self.mesh.org(e)), self.st(v_event)) {
            self.splice_merge_vertices(e, self.mesh.vx(v_event).an_edge);
            return;
        }
        if !vert_eq(self.st(self.mesh.dst(e)), self.st(v_event)) {
            self.mesh.split_edge(sym(e));
            if self.reg(reg_up).fix_upper_edge {
                self.mesh.mesh_delete(self.mesh.onext(e));
                self.reg_mut(reg_up).fix_upper_edge = false;
            }
            self.mesh.mesh_splice(self.mesh.vx(v_event).an_edge, e);
            self.sweep_event(v_event);
            return;
        }
        reg_up = self.top_right_region(reg_up);
        let reg = self.region_below(reg_up);
        let mut e_top_right = sym(self.e_up(reg));
        let mut e_top_left = self.mesh.onext(e_top_right);
        let e_last = e_top_left;
        if self.reg(reg).fix_upper_edge {
            self.delete_region(reg);
            self.mesh.mesh_delete(e_top_right);
            e_top_right = self.mesh.oprev(e_top_left);
        }
        self.mesh.mesh_splice(self.mesh.vx(v_event).an_edge, e_top_right);
        if !vert_leq(self.st(self.mesh.dst(e_top_left)), self.st(self.mesh.org(e_top_left))) {
            e_top_left = NONE;
        }
        self.add_right_edges(reg_up, self.mesh.onext(e_top_right), e_last, e_top_left, true);
    }

    fn connect_left_vertex(&mut self, v_event: VId) {
        let key = sym(self.mesh.vx(v_event).an_edge);
        let node = self.dict.search(|k| self.edge_leq(key, self.e_up(k)));
        let reg_up = self.dict.key(node);
        let reg_lo = self.region_below(reg_up);
        let e_up = self.e_up(reg_up);
        let e_lo = self.e_up(reg_lo);

        if edge_sign(self.st(self.mesh.dst(e_up)), self.st(v_event), self.st(self.mesh.org(e_up))) == 0.0 {
            self.connect_left_degenerate(reg_up, v_event);
            return;
        }

        let reg = if vert_leq(self.st(self.mesh.dst(e_lo)), self.st(self.mesh.dst(e_up))) { reg_up } else { reg_lo };
        if self.reg(reg_up).inside || self.reg(reg).fix_upper_edge {
            let e_new = if reg == reg_up {
                self.mesh.connect(sym(self.mesh.vx(v_event).an_edge), self.mesh.lnext(e_up))
            } else {
                let temp = self.mesh.connect(self.mesh.dnext(e_lo), self.mesh.vx(v_event).an_edge);
                sym(temp)
            };
            if self.reg(reg).fix_upper_edge {
                self.fix_upper_edge(reg, e_new);
            } else {
                let new_region = self.add_region_below(reg_up, e_new);
                self.compute_winding(new_region);
            }
            self.sweep_event(v_event);
        } else {
            let an_edge = self.mesh.vx(v_event).an_edge;
            self.add_right_edges(reg_up, an_edge, an_edge, NONE, true);
        }
    }

    fn sweep_event(&mut self, v_event: VId) {
        self.event = v_event;
        let first = self.mesh.vx(v_event).an_edge;
        let mut e = first;
        while self.mesh.ed(e).active_region == NONE {
            e = self.mesh.onext(e);
            if e == first {
                self.connect_left_vertex(v_event);
                return;
            }
        }
        let reg_up = self.top_left_region(self.mesh.ed(e).active_region);
        let reg = self.region_below(reg_up);
        let e_top_left = self.e_up(reg);
        let e_bottom_left = self.finish_left_regions(reg, NONE);
        if self.mesh.onext(e_bottom_left) == e_top_left {
            self.connect_right_vertex(reg_up, e_bottom_left);
        } else {
            self.add_right_edges(reg_up, self.mesh.onext(e_bottom_left), e_top_left, e_top_left, true);
        }
    }

    fn add_sentinel(&mut self, t: f64) {
        let e = self.mesh.make_edge_loop();
        let org = self.mesh.org(e);
        self.mesh.vx_mut(org).s = SENTINEL_COORD;
        self.mesh.vx_mut(org).t = t;
        let dst = self.mesh.dst(e);
        self.mesh.vx_mut(dst).s = -SENTINEL_COORD;
        self.mesh.vx_mut(dst).t = t;
        self.event = dst;
        let reg = self.regions.len() as RId;
        self.regions.push(ActiveRegion {
            e_up: e,
            node_up: NONE,
            winding_number: 0,
            inside: false,
            sentinel: true,
            dirty: false,
            fix_upper_edge: false,
        });
        let mut dict = std::mem::replace(&mut self.dict, Dict::new());
        let node = dict.insert_before(super::dict::DICT_HEAD, reg, |a, b| self.region_leq(a, b));
        self.dict = dict;
        self.reg_mut(reg).node_up = node;
    }

    fn init_edge_dict(&mut self) {
        self.add_sentinel(-SENTINEL_COORD);
        self.add_sentinel(SENTINEL_COORD);
    }

    fn done_edge_dict(&mut self) {
        loop {
            let reg = self.dict.key(self.dict.min());
            if reg == NONE {
                break;
            }
            debug_assert!(self.reg(reg).sentinel || self.reg(reg).fix_upper_edge);
            self.delete_region(reg);
        }
    }

    fn remove_degenerate_edges(&mut self) {
        let mut e = self.mesh.ed(E_HEAD).next;
        while e != E_HEAD {
            let mut e_next = self.mesh.ed(e).next;
            let mut e_lnext = self.mesh.lnext(e);
            if vert_eq(self.st(self.mesh.org(e)), self.st(self.mesh.dst(e))) && self.mesh.lnext(self.mesh.lnext(e)) != e {
                self.splice_merge_vertices(e_lnext, e);
                self.mesh.mesh_delete(e);
                e = e_lnext;
                e_lnext = self.mesh.lnext(e);
            }
            if self.mesh.lnext(e_lnext) == e {
                if e_lnext != e {
                    if e_lnext == e_next || e_lnext == sym(e_next) {
                        e_next = self.mesh.ed(e_next).next;
                    }
                    self.mesh.mesh_delete(e_lnext);
                }
                if e == e_next || e == sym(e_next) {
                    e_next = self.mesh.ed(e_next).next;
                }
                self.mesh.mesh_delete(e);
            }
            e = e_next;
        }
    }

    fn init_priority_q(&mut self) {
        let mut v = self.mesh.vx(V_HEAD).next;
        while v != V_HEAD {
            let handle = self.pq.insert(&self.mesh.v, v);
            self.mesh.vx_mut(v).pq_handle = handle;
            v = self.mesh.vx(v).next;
        }
        self.pq.init(&self.mesh.v);
    }

    fn remove_degenerate_faces(&mut self) {
        let mut f = self.mesh.fc(F_HEAD).next;
        while f != F_HEAD {
            let f_next = self.mesh.fc(f).next;
            let e = self.mesh.fc(f).an_edge;
            if self.mesh.lnext(self.mesh.lnext(e)) == e {
                self.add_winding(self.mesh.onext(e), e);
                self.mesh.mesh_delete(e);
            }
            f = f_next;
        }
    }
}
