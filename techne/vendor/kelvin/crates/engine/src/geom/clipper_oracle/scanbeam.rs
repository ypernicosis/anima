// Port of KiCad 10.0.8 thirdparty/clipper2/Clipper2Lib/src/clipper.engine.cpp (scanbeam loop, horizontals, and maxima).
// Clipper2 is copyright Angus Johnson 2010-2026 and is under the Boost Software License 1.0 (https://www.boost.org/LICENSE_1_0.txt).

use super::core::{
    FillRule, Point64, get_closest_point_on_segment, get_line_intersect_pt, is_collinear, perpendic_dist_from_line_sqrd,
};
use super::msvc_sort;
use super::engine::*;

impl Clipper64<'_> {
    pub(super) fn execute_internal(&mut self, ct: ClipType, fillrule: FillRule, use_polytrees: bool) -> bool {
        self.cliptype = ct;
        self.fillrule = fillrule;
        self.using_polytree = use_polytrees;
        self.reset();
        if ct == ClipType::NoClip {
            return true;
        }
        let Some(mut y) = self.pop_scanline() else {
            return true;
        };

        while self.succeeded {
            self.insert_local_minima_into_ael(y);
            while let Some(e) = self.pop_horz() {
                self.do_horizontal(e);
            }
            if !self.horz_seg_list.is_empty() {
                self.convert_horz_segs_to_joins();
                self.horz_seg_list.clear();
            }
            self.bot_y = y;
            match self.pop_scanline() {
                Some(ny) => y = ny,
                None => break,
            }
            self.do_intersections(y);
            self.do_top_of_scanbeam(y);
            while let Some(e) = self.pop_horz() {
                self.do_horizontal(e);
            }
        }
        if self.succeeded {
            self.process_horz_joins();
        }
        self.succeeded
    }

    pub(super) fn pop_scanline(&mut self) -> Option<i64> {
        let y = match (self.minima_ys.last(), self.scanline_list.peek()) {
            (Some(&a), Some(&b)) => a.max(b),
            (Some(&a), None) => a,
            (None, Some(&b)) => b,
            (None, None) => return None,
        };
        while self.minima_ys.last() == Some(&y) {
            self.minima_ys.pop();
        }
        while self.scanline_list.peek() == Some(&y) {
            self.scanline_list.pop();
        }
        Some(y)
    }

    pub(super) fn do_intersections(&mut self, top_y: i64) {
        if self.build_intersect_list(top_y) {
            self.process_intersect_list();
            for i in 0..self.intersect_nodes.len() {
                let node = self.intersect_nodes[i];
                for edge in [node.edge1, node.edge2] {
                    let a = &mut self.ae[edge as usize];
                    a.curr_x = top_x(a, top_y);
                }
            }
            self.intersect_nodes.clear();
        }
    }

    pub(super) fn add_new_intersect_node(&mut self, e1: u32, e2: u32, top_y: i64) {
        let (a1, a2) = (&self.ae[e1 as usize], &self.ae[e2 as usize]);
        let mut ip = Point64::default();
        if !get_line_intersect_pt(a1.bot, a1.top, a2.bot, a2.top, &mut ip) {
            ip = Point64::new(a1.curr_x, top_y);
        }

        if ip.y > self.bot_y || ip.y < top_y {
            let abs_dx1 = a1.dx.abs();
            let abs_dx2 = a2.dx.abs();
            if abs_dx1 > 100.0 && abs_dx2 > 100.0 {
                if abs_dx1 > abs_dx2 {
                    ip = get_closest_point_on_segment(ip, a1.bot, a1.top);
                } else {
                    ip = get_closest_point_on_segment(ip, a2.bot, a2.top);
                }
            } else if abs_dx1 > 100.0 {
                ip = get_closest_point_on_segment(ip, a1.bot, a1.top);
            } else if abs_dx2 > 100.0 {
                ip = get_closest_point_on_segment(ip, a2.bot, a2.top);
            } else {
                if ip.y < top_y {
                    ip.y = top_y;
                } else {
                    ip.y = self.bot_y;
                }
                if abs_dx1 < abs_dx2 {
                    ip.x = top_x(a1, ip.y);
                } else {
                    ip.x = top_x(a2, ip.y);
                }
            }
        }
        self.intersect_nodes.push(IntersectNode { pt: ip, edge1: e1, edge2: e2 });
    }

    pub(super) fn build_intersect_list(&mut self, top_y: i64) -> bool {
        self.sel_order_y = None;
        match self.actives {
            Some(a) if self.ae[a as usize].next_in_ael.is_some() => {}
            _ => return false,
        }

        if self.adjust_curr_x_and_copy_to_sel(top_y) {
            return false;
        }

        let count = self.sel_order.len();
        let mut width = 1;
        while width < count {
            let mut start = 0;
            while start + width < count {
                let mid = start + width;
                if self.sel_order[mid].x < self.sel_order[mid - 1].x {
                    self.merge_sel_runs(start, mid, (start + 2 * width).min(count), top_y);
                }
                start += 2 * width;
            }
            width *= 2;
        }
        !self.intersect_nodes.is_empty()
    }

    fn merge_sel_runs(&mut self, start: usize, mid: usize, end: usize, top_y: i64) {
        let mut merged = std::mem::take(&mut self.sel_merged);
        merged.clear();
        let (mut left, mut right) = (start, mid);
        while left < mid && right < end {
            let r = self.sel_order[right];
            if r.x < self.sel_order[left].x {
                for k in (left..mid).rev() {
                    self.add_new_intersect_node(self.sel_order[k].edge, r.edge, top_y);
                }
                merged.push(r);
                right += 1;
            } else {
                merged.push(self.sel_order[left]);
                left += 1;
            }
        }
        merged.extend_from_slice(&self.sel_order[left..mid]);
        self.sel_order[start..start + merged.len()].copy_from_slice(&merged);
        self.sel_merged = merged;
    }

    pub(super) fn edges_adjacent_in_ael(&self, inode: &IntersectNode) -> bool {
        let a1 = &self.ae[inode.edge1 as usize];
        a1.next_in_ael == Some(inode.edge2) || a1.prev_in_ael == Some(inode.edge2)
    }

    pub(super) fn process_intersect_list(&mut self) {
        msvc_sort::sort(&mut self.intersect_nodes, |a, b| {
            if a.pt.y == b.pt.y { a.pt.x < b.pt.x } else { a.pt.y > b.pt.y }
        });

        for i in 0..self.intersect_nodes.len() {
            if !self.edges_adjacent_in_ael(&self.intersect_nodes[i]) {
                let mut j = i + 1;
                while !self.edges_adjacent_in_ael(&self.intersect_nodes[j]) {
                    j += 1;
                }
                self.intersect_nodes.swap(i, j);
            }

            let node = self.intersect_nodes[i];
            self.intersect_edges(node.edge1, node.edge2, node.pt);
            self.swap_positions_in_ael(node.edge1, node.edge2);

            self.ae[node.edge1 as usize].curr_x = node.pt.x;
            self.ae[node.edge2 as usize].curr_x = node.pt.x;
            self.check_join_left(node.edge2, node.pt, true);
            self.check_join_right(node.edge1, node.pt, true);
        }
    }

    pub(super) fn swap_positions_in_ael(&mut self, e1: u32, e2: u32) {
        let next = self.ae[e2 as usize].next_in_ael;
        if let Some(n) = next {
            self.ae[n as usize].prev_in_ael = Some(e1);
        }
        let prev = self.ae[e1 as usize].prev_in_ael;
        if let Some(p) = prev {
            self.ae[p as usize].next_in_ael = Some(e2);
        }
        self.ae[e2 as usize].prev_in_ael = prev;
        self.ae[e2 as usize].next_in_ael = Some(e1);
        self.ae[e1 as usize].prev_in_ael = Some(e2);
        self.ae[e1 as usize].next_in_ael = next;
        if self.ae[e2 as usize].prev_in_ael.is_none() {
            self.actives = Some(e2);
        }
    }

    pub(super) fn get_last_op(&self, hot_edge: u32) -> u32 {
        let outrec = self.ae[hot_edge as usize].outrec.unwrap();
        let o = &self.outrec_list[outrec as usize];
        let result = o.pts.unwrap();
        if Some(hot_edge) != o.front_edge { self.op[result as usize].next } else { result }
    }

    pub(super) fn add_trial_horz_join(&mut self, op: u32) {
        if self.outrec_list[self.op[op as usize].outrec as usize].is_open {
            return;
        }
        self.horz_seg_list.push(HorzSegment { left_op: Some(op), right_op: None, left_to_right: true });
    }

    pub(super) fn reset_horz_direction(&self, horz: u32, max_vertex: Option<u32>, horz_left: &mut i64, horz_right: &mut i64) -> bool {
        let h = &self.ae[horz as usize];
        if h.bot.x == h.top.x {
            *horz_left = h.curr_x;
            *horz_right = h.curr_x;
            let mut e = h.next_in_ael;
            while let Some(x) = e {
                if Some(self.ae[x as usize].vertex_top) == max_vertex {
                    break;
                }
                e = self.ae[x as usize].next_in_ael;
            }
            e.is_some()
        } else if h.curr_x < h.top.x {
            *horz_left = h.curr_x;
            *horz_right = h.top.x;
            true
        } else {
            *horz_left = h.top.x;
            *horz_right = h.curr_x;
            false
        }
    }

    pub(super) fn do_horizontal(&mut self, horz: u32) {
        let horz_is_open = self.is_open(horz);
        let y = self.ae[horz as usize].bot.y;
        let vertex_max = if horz_is_open {
            self.get_curr_y_maxima_vertex_open(horz)
        } else {
            self.get_curr_y_maxima_vertex(horz)
        };

        let mut horz_left = 0;
        let mut horz_right = 0;
        let mut is_left_to_right = self.reset_horz_direction(horz, vertex_max, &mut horz_left, &mut horz_right);

        if self.is_hot_edge(horz) {
            let h = &self.ae[horz as usize];
            let pt = Point64::new_z(h.curr_x, y, h.bot.z);
            let op = self.add_out_pt(horz, pt);
            self.add_trial_horz_join(op);
        }

        loop {
            let mut e = if is_left_to_right {
                self.ae[horz as usize].next_in_ael
            } else {
                self.ae[horz as usize].prev_in_ael
            };

            while let Some(ex) = e {
                if Some(self.ae[ex as usize].vertex_top) == vertex_max {
                    if self.is_hot_edge(horz) && is_joined(&self.ae[ex as usize]) {
                        let top = self.ae[ex as usize].top;
                        self.split(ex, top);
                    }

                    if self.is_hot_edge(horz) {
                        while Some(self.ae[horz as usize].vertex_top) != vertex_max {
                            let top = self.ae[horz as usize].top;
                            self.add_out_pt(horz, top);
                            self.update_edge_into_ael(horz);
                        }
                        let top = self.ae[horz as usize].top;
                        if is_left_to_right {
                            self.add_local_max_poly(horz, ex, top);
                        } else {
                            self.add_local_max_poly(ex, horz, top);
                        }
                    }
                    self.delete_from_ael(ex);
                    self.delete_from_ael(horz);
                    return;
                }

                if vertex_max != Some(self.ae[horz as usize].vertex_top) || self.is_open_end(horz) {
                    let ecx = self.ae[ex as usize].curr_x;
                    if (is_left_to_right && ecx > horz_right) || (!is_left_to_right && ecx < horz_left) {
                        break;
                    }

                    if ecx == self.ae[horz as usize].top.x && !is_horizontal(&self.ae[ex as usize]) {
                        let pt = self.verts[self.next_vertex(horz) as usize].pt;
                        let special =
                            self.is_open(ex) && !self.is_same_poly_type(ex, horz) && !self.is_hot_edge(ex);
                        let tx = top_x(&self.ae[ex as usize], pt.y);
                        if is_left_to_right {
                            if special {
                                if tx > pt.x {
                                    break;
                                }
                            } else if tx >= pt.x {
                                break;
                            }
                        } else if special {
                            if tx < pt.x {
                                break;
                            }
                        } else if tx <= pt.x {
                            break;
                        }
                    }
                }

                let pt = Point64::new(self.ae[ex as usize].curr_x, self.ae[horz as usize].bot.y);
                if is_left_to_right {
                    self.intersect_edges(horz, ex, pt);
                    self.swap_positions_in_ael(horz, ex);
                    self.check_join_left(ex, pt, false);
                    self.ae[horz as usize].curr_x = self.ae[ex as usize].curr_x;
                    e = self.ae[horz as usize].next_in_ael;
                } else {
                    self.intersect_edges(ex, horz, pt);
                    self.swap_positions_in_ael(ex, horz);
                    self.check_join_right(ex, pt, false);
                    self.ae[horz as usize].curr_x = self.ae[ex as usize].curr_x;
                    e = self.ae[horz as usize].prev_in_ael;
                }

                if self.ae[horz as usize].outrec.is_some() {
                    let op = self.get_last_op(horz);
                    self.add_trial_horz_join(op);
                }
            }

            if horz_is_open && self.is_open_end(horz) {
                if self.is_hot_edge(horz) {
                    let top = self.ae[horz as usize].top;
                    self.add_out_pt(horz, top);
                    let orec = self.ae[horz as usize].outrec.unwrap();
                    if self.is_front(horz) {
                        self.outrec_list[orec as usize].front_edge = None;
                    } else {
                        self.outrec_list[orec as usize].back_edge = None;
                    }
                    self.ae[horz as usize].outrec = None;
                }
                self.delete_from_ael(horz);
                return;
            } else if self.verts[self.next_vertex(horz) as usize].pt.y != self.ae[horz as usize].top.y {
                break;
            }

            if self.is_hot_edge(horz) {
                let top = self.ae[horz as usize].top;
                self.add_out_pt(horz, top);
            }
            self.update_edge_into_ael(horz);

            is_left_to_right = self.reset_horz_direction(horz, vertex_max, &mut horz_left, &mut horz_right);
        }

        if self.is_hot_edge(horz) {
            let top = self.ae[horz as usize].top;
            let op = self.add_out_pt(horz, top);
            self.add_trial_horz_join(op);
        }

        self.update_edge_into_ael(horz);
    }

    pub(super) fn do_top_of_scanbeam(&mut self, y: i64) {
        self.sel = None;
        if self.sel_order_y == Some(y) {
            let mut top_edges = std::mem::take(&mut self.top_edges);
            top_edges.clear();
            top_edges.extend(self.sel_order.iter().filter(|s| s.at_top).map(|s| s.edge));
            for &x in &top_edges {
                if self.is_in_ael(x) {
                    self.do_top_edge(x);
                }
            }
            self.top_edges = top_edges;
            return;
        }
        let mut e = self.actives;
        while let Some(x) = e {
            if self.ae[x as usize].top.y == y {
                if let Some(next) = self.do_top_edge(x) {
                    e = next;
                    continue;
                }
            } else {
                self.ae[x as usize].curr_x = top_x(&self.ae[x as usize], y);
            }
            e = self.ae[x as usize].next_in_ael;
        }
    }

    fn is_in_ael(&self, e: u32) -> bool {
        let a = &self.ae[e as usize];
        a.prev_in_ael.is_some() || a.next_in_ael.is_some() || self.actives == Some(e)
    }

    fn do_top_edge(&mut self, x: u32) -> Option<Option<u32>> {
        self.ae[x as usize].curr_x = self.ae[x as usize].top.x;
        if self.is_maxima(x) {
            return Some(self.do_maxima(x));
        }
        if self.is_hot_edge(x) {
            let top = self.ae[x as usize].top;
            self.add_out_pt(x, top);
        }
        self.update_edge_into_ael(x);
        if is_horizontal(&self.ae[x as usize]) {
            self.push_horz(x);
        }
        None
    }

    pub(super) fn do_maxima(&mut self, e: u32) -> Option<u32> {
        let prev_e = self.ae[e as usize].prev_in_ael;
        let mut next_e = self.ae[e as usize].next_in_ael;
        if self.is_open_end(e) {
            if self.is_hot_edge(e) {
                let top = self.ae[e as usize].top;
                self.add_out_pt(e, top);
            }
            if !is_horizontal(&self.ae[e as usize]) {
                if self.is_hot_edge(e) {
                    let orec = self.ae[e as usize].outrec.unwrap();
                    if self.is_front(e) {
                        self.outrec_list[orec as usize].front_edge = None;
                    } else {
                        self.outrec_list[orec as usize].back_edge = None;
                    }
                    self.ae[e as usize].outrec = None;
                }
                self.delete_from_ael(e);
            }
            return next_e;
        }

        let Some(max_pair) = self.get_maxima_pair(e) else {
            return next_e;
        };

        if is_joined(&self.ae[e as usize]) {
            let top = self.ae[e as usize].top;
            self.split(e, top);
        }
        if is_joined(&self.ae[max_pair as usize]) {
            let top = self.ae[max_pair as usize].top;
            self.split(max_pair, top);
        }

        while next_e != Some(max_pair) {
            let n = next_e.unwrap();
            let top = self.ae[e as usize].top;
            self.intersect_edges(e, n, top);
            self.swap_positions_in_ael(e, n);
            next_e = self.ae[e as usize].next_in_ael;
        }

        if self.is_open(e) {
            if self.is_hot_edge(e) {
                let top = self.ae[e as usize].top;
                self.add_local_max_poly(e, max_pair, top);
            }
            self.delete_from_ael(max_pair);
            self.delete_from_ael(e);
            return match prev_e {
                Some(p) => self.ae[p as usize].next_in_ael,
                None => self.actives,
            };
        }

        if self.is_hot_edge(e) {
            let top = self.ae[e as usize].top;
            self.add_local_max_poly(e, max_pair, top);
        }

        self.delete_from_ael(e);
        self.delete_from_ael(max_pair);
        match prev_e {
            Some(p) => self.ae[p as usize].next_in_ael,
            None => self.actives,
        }
    }

    pub(super) fn split(&mut self, e: u32, pt: Point64) {
        if self.ae[e as usize].join_with == JoinWith::Right {
            self.ae[e as usize].join_with = JoinWith::NoJoin;
            let n = self.ae[e as usize].next_in_ael.unwrap();
            self.ae[n as usize].join_with = JoinWith::NoJoin;
            self.add_local_min_poly(e, n, pt, true);
        } else {
            self.ae[e as usize].join_with = JoinWith::NoJoin;
            let p = self.ae[e as usize].prev_in_ael.unwrap();
            self.ae[p as usize].join_with = JoinWith::NoJoin;
            self.add_local_min_poly(p, e, pt, true);
        }
    }

    pub(super) fn check_join_left(&mut self, e: u32, pt: Point64, check_curr_x: bool) {
        let Some(prev) = self.ae[e as usize].prev_in_ael else {
            return;
        };
        if !self.is_hot_edge(e)
            || !self.is_hot_edge(prev)
            || is_horizontal(&self.ae[e as usize])
            || is_horizontal(&self.ae[prev as usize])
            || self.is_open(e)
            || self.is_open(prev)
        {
            return;
        }
        let (a, p) = (&self.ae[e as usize], &self.ae[prev as usize]);
        if (pt.y < a.top.y + 2 || pt.y < p.top.y + 2) && (a.bot.y > pt.y || p.bot.y > pt.y) {
            return;
        }

        if check_curr_x {
            if perpendic_dist_from_line_sqrd(pt, p.bot, p.top) > 0.25 {
                return;
            }
        } else if a.curr_x != p.curr_x {
            return;
        }
        if !is_collinear(a.top, pt, p.top) {
            return;
        }

        let e_idx = self.outrec_list[a.outrec.unwrap() as usize].idx;
        let p_idx = self.outrec_list[p.outrec.unwrap() as usize].idx;
        if e_idx == p_idx {
            self.add_local_max_poly(prev, e, pt);
        } else if e_idx < p_idx {
            self.join_outrec_paths(e, prev);
        } else {
            self.join_outrec_paths(prev, e);
        }
        self.ae[prev as usize].join_with = JoinWith::Right;
        self.ae[e as usize].join_with = JoinWith::Left;
    }

    pub(super) fn check_join_right(&mut self, e: u32, pt: Point64, check_curr_x: bool) {
        let Some(next) = self.ae[e as usize].next_in_ael else {
            return;
        };
        if !self.is_hot_edge(e)
            || !self.is_hot_edge(next)
            || is_horizontal(&self.ae[e as usize])
            || is_horizontal(&self.ae[next as usize])
            || self.is_open(e)
            || self.is_open(next)
        {
            return;
        }
        let (a, n) = (&self.ae[e as usize], &self.ae[next as usize]);
        if (pt.y < a.top.y + 2 || pt.y < n.top.y + 2) && (a.bot.y > pt.y || n.bot.y > pt.y) {
            return;
        }

        if check_curr_x {
            if perpendic_dist_from_line_sqrd(pt, n.bot, n.top) > 0.35 {
                return;
            }
        } else if a.curr_x != n.curr_x {
            return;
        }
        if !is_collinear(a.top, pt, n.top) {
            return;
        }

        let e_idx = self.outrec_list[a.outrec.unwrap() as usize].idx;
        let n_idx = self.outrec_list[n.outrec.unwrap() as usize].idx;
        if e_idx == n_idx {
            self.add_local_max_poly(e, next, pt);
        } else if e_idx < n_idx {
            self.join_outrec_paths(e, next);
        } else {
            self.join_outrec_paths(next, e);
        }

        self.ae[e as usize].join_with = JoinWith::Right;
        self.ae[next as usize].join_with = JoinWith::Left;
    }
}
