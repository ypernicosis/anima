// Port of KiCad 10.0.8 thirdparty/clipper2/Clipper2Lib/src/clipper.engine.cpp (active edge list and output points).
// Clipper2 is copyright Angus Johnson 2010-2026 and is under the Boost Software License 1.0 (https://www.boost.org/LICENSE_1_0.txt).

use super::core::{FillRule, Path64, Point64, Rect64, cross_product_sign, is_collinear};
use super::engine::*;

impl Clipper64<'_> {
    pub(super) fn is_valid_ael_order(&self, resident: u32, newcomer: u32) -> bool {
        let r = &self.ae[resident as usize];
        let n = &self.ae[newcomer as usize];
        if n.curr_x != r.curr_x {
            return n.curr_x > r.curr_x;
        }

        let i = cross_product_sign(r.top, n.bot, n.top);
        if i != 0 {
            return i < 0;
        }

        if !self.is_maxima(resident) && r.top.y > n.top.y {
            return cross_product_sign(n.bot, r.top, self.verts[self.next_vertex(resident) as usize].pt) <= 0;
        } else if !self.is_maxima(newcomer) && n.top.y > r.top.y {
            return cross_product_sign(n.bot, n.top, self.verts[self.next_vertex(newcomer) as usize].pt) >= 0;
        }

        let y = n.bot.y;
        let newcomer_is_left = n.is_left_bound;

        if r.bot.y != y || self.verts[self.locmins[r.local_min as usize].vertex as usize].pt.y != y {
            n.is_left_bound
        } else if r.is_left_bound != newcomer_is_left {
            newcomer_is_left
        } else if is_collinear(self.verts[self.prev_prev_vertex(resident) as usize].pt, r.bot, r.top) {
            true
        } else {
            (cross_product_sign(
                self.verts[self.prev_prev_vertex(resident) as usize].pt,
                n.bot,
                self.verts[self.prev_prev_vertex(newcomer) as usize].pt,
            ) > 0)
                == newcomer_is_left
        }
    }

    pub(super) fn insert_left_edge(&mut self, e: u32) {
        match self.actives {
            None => {
                self.ae[e as usize].prev_in_ael = None;
                self.ae[e as usize].next_in_ael = None;
                self.actives = Some(e);
            }
            Some(a) if !self.is_valid_ael_order(a, e) => {
                self.ae[e as usize].prev_in_ael = None;
                self.ae[e as usize].next_in_ael = Some(a);
                self.ae[a as usize].prev_in_ael = Some(e);
                self.actives = Some(e);
            }
            Some(a) => {
                let mut e2 = a;
                while let Some(n) = self.ae[e2 as usize].next_in_ael {
                    if self.is_valid_ael_order(n, e) {
                        e2 = n;
                    } else {
                        break;
                    }
                }
                if self.ae[e2 as usize].join_with == JoinWith::Right {
                    match self.ae[e2 as usize].next_in_ael {
                        Some(n) => e2 = n,
                        None => return,
                    }
                }
                let n = self.ae[e2 as usize].next_in_ael;
                self.ae[e as usize].next_in_ael = n;
                if let Some(n) = n {
                    self.ae[n as usize].prev_in_ael = Some(e);
                }
                self.ae[e as usize].prev_in_ael = Some(e2);
                self.ae[e2 as usize].next_in_ael = Some(e);
            }
        }
    }

    pub(super) fn insert_right_edge(&mut self, e: u32, e2: u32) {
        let n = self.ae[e as usize].next_in_ael;
        self.ae[e2 as usize].next_in_ael = n;
        if let Some(n) = n {
            self.ae[n as usize].prev_in_ael = Some(e2);
        }
        self.ae[e2 as usize].prev_in_ael = Some(e);
        self.ae[e as usize].next_in_ael = Some(e2);
    }

    pub(super) fn new_active(&mut self, local_minima: u32, vertex_top: u32, wind_dx: i32) -> u32 {
        let bot = self.verts[self.locmins[local_minima as usize].vertex as usize].pt;
        let top = self.verts[vertex_top as usize].pt;
        let active = Active {
            bot,
            top,
            curr_x: bot.x,
            dx: get_dx(bot, top),
            wind_dx,
            wind_cnt: 0,
            wind_cnt2: 0,
            outrec: None,
            prev_in_ael: None,
            next_in_ael: None,
            next_in_sel: None,
            vertex_top,
            local_min: local_minima,
            is_left_bound: false,
            join_with: JoinWith::NoJoin,
        };
        match self.ae_free.pop() {
            Some(idx) => {
                self.ae[idx as usize] = active;
                idx
            }
            None => {
                self.ae.push(active);
                (self.ae.len() - 1) as u32
            }
        }
    }

    pub(super) fn pop_local_minima(&mut self, y: i64) -> Option<u32> {
        let &lm = self.minima_list.get(self.current_locmin_iter)?;
        if self.verts[self.locmins[lm as usize].vertex as usize].pt.y != y {
            return None;
        }
        self.current_locmin_iter += 1;
        Some(lm)
    }

    pub(super) fn insert_local_minima_into_ael(&mut self, bot_y: i64) {
        while let Some(local_minima) = self.pop_local_minima(bot_y) {
            let vertex = self.locmins[local_minima as usize].vertex;
            let flags = self.verts[vertex as usize].flags;
            let mut left_bound = if flags & OPEN_START != 0 {
                None
            } else {
                Some(self.new_active(local_minima, self.verts[vertex as usize].prev, -1))
            };
            let mut right_bound = if flags & OPEN_END != 0 {
                None
            } else {
                Some(self.new_active(local_minima, self.verts[vertex as usize].next, 1))
            };

            match (left_bound, right_bound) {
                (Some(l), Some(r)) => {
                    let (la, ra) = (&self.ae[l as usize], &self.ae[r as usize]);
                    if is_horizontal(la) {
                        if is_heading_right_horz(la) {
                            std::mem::swap(&mut left_bound, &mut right_bound);
                        }
                    } else if is_horizontal(ra) {
                        if is_heading_left_horz(ra) {
                            std::mem::swap(&mut left_bound, &mut right_bound);
                        }
                    } else if la.dx < ra.dx {
                        std::mem::swap(&mut left_bound, &mut right_bound);
                    }
                }
                (None, _) => {
                    left_bound = right_bound;
                    right_bound = None;
                }
                _ => {}
            }

            let lb = left_bound.unwrap();
            self.ae[lb as usize].is_left_bound = true;
            self.insert_left_edge(lb);

            let contributing = if self.is_open(lb) {
                self.set_wind_count_for_open_path_edge(lb);
                self.is_contributing_open(lb)
            } else {
                self.set_wind_count_for_closed_path_edge(lb);
                self.is_contributing_closed(lb)
            };

            if let Some(rb) = right_bound {
                self.ae[rb as usize].is_left_bound = false;
                self.ae[rb as usize].wind_cnt = self.ae[lb as usize].wind_cnt;
                self.ae[rb as usize].wind_cnt2 = self.ae[lb as usize].wind_cnt2;
                self.insert_right_edge(lb, rb);
                if contributing {
                    let bot = self.ae[lb as usize].bot;
                    self.add_local_min_poly(lb, rb, bot, true);
                    if !is_horizontal(&self.ae[lb as usize]) {
                        self.check_join_left(lb, bot, false);
                    }
                }

                while let Some(n) = self.ae[rb as usize].next_in_ael {
                    if !self.is_valid_ael_order(n, rb) {
                        break;
                    }
                    let bot = self.ae[rb as usize].bot;
                    self.intersect_edges(rb, n, bot);
                    self.swap_positions_in_ael(rb, n);
                }

                if is_horizontal(&self.ae[rb as usize]) {
                    self.push_horz(rb);
                } else {
                    let bot = self.ae[rb as usize].bot;
                    self.check_join_right(rb, bot, false);
                    self.scanline_list.push(self.ae[rb as usize].top.y);
                }
            } else if contributing {
                let bot = self.ae[lb as usize].bot;
                self.start_open_path(lb, bot);
            }

            if is_horizontal(&self.ae[lb as usize]) {
                self.push_horz(lb);
            } else {
                self.scanline_list.push(self.ae[lb as usize].top.y);
            }
        }
    }

    #[inline]
    pub(super) fn push_horz(&mut self, e: u32) {
        self.ae[e as usize].next_in_sel = self.sel;
        self.sel = Some(e);
    }

    #[inline]
    pub(super) fn pop_horz(&mut self) -> Option<u32> {
        let e = self.sel?;
        self.sel = self.ae[e as usize].next_in_sel;
        Some(e)
    }

    pub(super) fn new_outrec(&mut self) -> u32 {
        let idx = self.outrec_list.len() as u32;
        self.outrec_list.push(OutRec {
            idx,
            owner: None,
            front_edge: None,
            back_edge: None,
            pts: None,
            polypath: None,
            splits: None,
            recursive_split: None,
            bounds: Rect64::default(),
            path: Path64::new(),
            is_open: false,
            pip_index: None,
        });
        idx
    }

    pub(super) fn add_local_min_poly(&mut self, e1: u32, e2: u32, pt: Point64, is_new: bool) -> u32 {
        let outrec = self.new_outrec();
        self.ae[e1 as usize].outrec = Some(outrec);
        self.ae[e2 as usize].outrec = Some(outrec);

        if self.is_open(e1) {
            self.outrec_list[outrec as usize].owner = None;
            self.outrec_list[outrec as usize].is_open = true;
            if self.ae[e1 as usize].wind_dx > 0 {
                self.set_sides(outrec, e1, e2);
            } else {
                self.set_sides(outrec, e2, e1);
            }
        } else {
            let prev_hot_edge = self.get_prev_hot_edge(e1);
            if let Some(phe) = prev_hot_edge {
                if self.using_polytree {
                    self.set_owner(outrec, self.ae[phe as usize].outrec.unwrap());
                }
                if self.outrec_is_ascending(phe) == is_new {
                    self.set_sides(outrec, e2, e1);
                } else {
                    self.set_sides(outrec, e1, e2);
                }
            } else {
                self.outrec_list[outrec as usize].owner = None;
                if is_new {
                    self.set_sides(outrec, e1, e2);
                } else {
                    self.set_sides(outrec, e2, e1);
                }
            }
        }

        let op = self.new_out_pt(pt, outrec);
        self.outrec_list[outrec as usize].pts = Some(op);
        op
    }

    #[inline]
    pub(super) fn outrec_is_ascending(&self, hot_edge: u32) -> bool {
        Some(hot_edge) == self.outrec_list[self.ae[hot_edge as usize].outrec.unwrap() as usize].front_edge
    }

    pub(super) fn swap_front_back_sides(&mut self, outrec: u32) {
        let pts = self.outrec_list[outrec as usize].pts.unwrap();
        let next = self.op[pts as usize].next;
        let o = &mut self.outrec_list[outrec as usize];
        std::mem::swap(&mut o.front_edge, &mut o.back_edge);
        o.pts = Some(next);
    }

    pub(super) fn add_local_max_poly(&mut self, e1: u32, e2: u32, pt: Point64) -> Option<u32> {
        if is_joined(&self.ae[e1 as usize]) {
            self.split(e1, pt);
        }
        if is_joined(&self.ae[e2 as usize]) {
            self.split(e2, pt);
        }

        if self.is_front(e1) == self.is_front(e2) {
            if self.is_open_end(e1) {
                self.swap_front_back_sides(self.ae[e1 as usize].outrec.unwrap());
            } else if self.is_open_end(e2) {
                self.swap_front_back_sides(self.ae[e2 as usize].outrec.unwrap());
            } else {
                self.succeeded = false;
                return None;
            }
        }

        let mut result = self.add_out_pt(e1, pt);
        let or1 = self.ae[e1 as usize].outrec.unwrap();
        let or2 = self.ae[e2 as usize].outrec.unwrap();
        if or1 == or2 {
            self.outrec_list[or1 as usize].pts = Some(result);

            if self.using_polytree {
                match self.get_prev_hot_edge(e1) {
                    None => self.outrec_list[or1 as usize].owner = None,
                    Some(e) => self.set_owner(or1, self.ae[e as usize].outrec.unwrap()),
                }
            }

            self.uncouple_outrec(e1);
            result = self.outrec_list[or1 as usize].pts.unwrap();
            if let Some(owner) = self.outrec_list[or1 as usize].owner {
                if self.outrec_list[owner as usize].front_edge.is_none() {
                    self.outrec_list[or1 as usize].owner = self.get_real_outrec(Some(owner));
                }
            }
        } else if self.is_open(e1) {
            if self.ae[e1 as usize].wind_dx < 0 {
                self.join_outrec_paths(e1, e2);
            } else {
                self.join_outrec_paths(e2, e1);
            }
        } else if self.outrec_list[or1 as usize].idx < self.outrec_list[or2 as usize].idx {
            self.join_outrec_paths(e1, e2);
        } else {
            self.join_outrec_paths(e2, e1);
        }
        Some(result)
    }

    pub(super) fn join_outrec_paths(&mut self, e1: u32, e2: u32) {
        let or1 = self.ae[e1 as usize].outrec.unwrap();
        let or2 = self.ae[e2 as usize].outrec.unwrap();
        let p1_st = self.outrec_list[or1 as usize].pts.unwrap();
        let p2_st = self.outrec_list[or2 as usize].pts.unwrap();
        let p1_end = self.op[p1_st as usize].next;
        let p2_end = self.op[p2_st as usize].next;
        if self.is_front(e1) {
            self.op[p2_end as usize].prev = p1_st;
            self.op[p1_st as usize].next = p2_end;
            self.op[p2_st as usize].next = p1_end;
            self.op[p1_end as usize].prev = p2_st;
            self.outrec_list[or1 as usize].pts = Some(p2_st);
            let fe = self.outrec_list[or2 as usize].front_edge;
            self.outrec_list[or1 as usize].front_edge = fe;
            if let Some(fe) = fe {
                self.ae[fe as usize].outrec = Some(or1);
            }
        } else {
            self.op[p1_end as usize].prev = p2_st;
            self.op[p2_st as usize].next = p1_end;
            self.op[p1_st as usize].next = p2_end;
            self.op[p2_end as usize].prev = p1_st;
            let be = self.outrec_list[or2 as usize].back_edge;
            self.outrec_list[or1 as usize].back_edge = be;
            if let Some(be) = be {
                self.ae[be as usize].outrec = Some(or1);
            }
        }

        {
            let o2 = &mut self.outrec_list[or2 as usize];
            o2.front_edge = None;
            o2.back_edge = None;
            o2.pts = None;
        }

        if self.is_open_end(e1) {
            self.outrec_list[or2 as usize].pts = self.outrec_list[or1 as usize].pts;
            self.outrec_list[or1 as usize].pts = None;
        } else {
            self.set_owner(or2, or1);
        }

        self.ae[e1 as usize].outrec = None;
        self.ae[e2 as usize].outrec = None;
    }

    pub(super) fn add_out_pt(&mut self, e: u32, pt: Point64) -> u32 {
        let outrec = self.ae[e as usize].outrec.unwrap();
        let to_front = self.is_front(e);
        let op_front = self.outrec_list[outrec as usize].pts.unwrap();
        let op_back = self.op[op_front as usize].next;

        if to_front {
            if pt == self.op[op_front as usize].pt {
                return op_front;
            }
        } else if pt == self.op[op_back as usize].pt {
            return op_back;
        }

        let new_op = self.new_out_pt(pt, outrec);
        self.op[op_back as usize].prev = new_op;
        self.op[new_op as usize].prev = op_front;
        self.op[new_op as usize].next = op_back;
        self.op[op_front as usize].next = new_op;
        if to_front {
            self.outrec_list[outrec as usize].pts = Some(new_op);
        }
        new_op
    }

    pub(super) fn start_open_path(&mut self, e: u32, pt: Point64) -> u32 {
        let outrec = self.new_outrec();
        self.outrec_list[outrec as usize].is_open = true;

        if self.ae[e as usize].wind_dx > 0 {
            self.outrec_list[outrec as usize].front_edge = Some(e);
            self.outrec_list[outrec as usize].back_edge = None;
        } else {
            self.outrec_list[outrec as usize].front_edge = None;
            self.outrec_list[outrec as usize].back_edge = Some(e);
        }

        self.ae[e as usize].outrec = Some(outrec);

        let op = self.new_out_pt(pt, outrec);
        self.outrec_list[outrec as usize].pts = Some(op);
        op
    }

    pub(super) fn trim_horz(&mut self, horz_edge: u32, preserve_collinear: bool) {
        let mut was_trimmed = false;
        let mut pt = self.verts[self.next_vertex(horz_edge) as usize].pt;
        while pt.y == self.ae[horz_edge as usize].top.y {
            let h = &self.ae[horz_edge as usize];
            if preserve_collinear && ((pt.x < h.top.x) != (h.bot.x < h.top.x)) {
                break;
            }

            let nv = self.next_vertex(horz_edge);
            self.ae[horz_edge as usize].vertex_top = nv;
            self.ae[horz_edge as usize].top = pt;
            was_trimmed = true;
            if self.is_maxima(horz_edge) {
                break;
            }
            pt = self.verts[self.next_vertex(horz_edge) as usize].pt;
        }

        if was_trimmed {
            let h = &mut self.ae[horz_edge as usize];
            h.dx = get_dx(h.bot, h.top);
        }
    }

    pub(super) fn update_edge_into_ael(&mut self, e: u32) {
        let nv = self.next_vertex(e);
        {
            let a = &mut self.ae[e as usize];
            a.bot = a.top;
            a.vertex_top = nv;
        }
        let top = self.verts[nv as usize].pt;
        {
            let a = &mut self.ae[e as usize];
            a.top = top;
            a.curr_x = a.bot.x;
            a.dx = get_dx(a.bot, a.top);
        }

        if is_joined(&self.ae[e as usize]) {
            let bot = self.ae[e as usize].bot;
            self.split(e, bot);
        }

        if is_horizontal(&self.ae[e as usize]) {
            if !self.is_open(e) {
                self.trim_horz(e, self.preserve_collinear);
            }
            return;
        }

        self.scanline_list.push(self.ae[e as usize].top.y);
        let bot = self.ae[e as usize].bot;
        self.check_join_left(e, bot, false);
        self.check_join_right(e, bot, true);
    }

    pub(super) fn find_edge_with_matching_loc_min(&self, e: u32) -> Option<u32> {
        let a = &self.ae[e as usize];
        let mut result = a.next_in_ael;
        while let Some(r) = result {
            let ra = &self.ae[r as usize];
            if ra.local_min == a.local_min {
                return Some(r);
            } else if !is_horizontal(ra) && a.bot != ra.bot {
                result = None;
            } else {
                result = ra.next_in_ael;
            }
        }
        result = a.prev_in_ael;
        while let Some(r) = result {
            let ra = &self.ae[r as usize];
            if ra.local_min == a.local_min {
                return Some(r);
            } else if !is_horizontal(ra) && a.bot != ra.bot {
                return None;
            } else {
                result = ra.prev_in_ael;
            }
        }
        result
    }

    pub(super) fn intersect_edges(&mut self, e1: u32, e2: u32, pt: Point64) {
        if self.has_open_paths && (self.is_open(e1) || self.is_open(e2)) {
            if self.is_open(e1) && self.is_open(e2) {
                return;
            }
            let (edge_o, edge_c) = if self.is_open(e1) { (e1, e2) } else { (e2, e1) };
            if is_joined(&self.ae[edge_c as usize]) {
                self.split(edge_c, pt);
            }

            if self.ae[edge_c as usize].wind_cnt.abs() != 1 {
                return;
            }
            match self.cliptype {
                ClipType::Union => {
                    if !self.is_hot_edge(edge_c) {
                        return;
                    }
                }
                _ => {
                    if self.polytype(edge_c) == PathType::Subject {
                        return;
                    }
                }
            }

            let wc = self.ae[edge_c as usize].wind_cnt;
            match self.fillrule {
                FillRule::Positive => {
                    if wc != 1 {
                        return;
                    }
                }
                FillRule::Negative => {
                    if wc != -1 {
                        return;
                    }
                }
                _ => {
                    if wc.abs() != 1 {
                        return;
                    }
                }
            }

            let result_op;
            if self.is_hot_edge(edge_o) {
                result_op = self.add_out_pt(edge_o, pt);
                let orec = self.ae[edge_o as usize].outrec.unwrap();
                if self.is_front(edge_o) {
                    self.outrec_list[orec as usize].front_edge = None;
                } else {
                    self.outrec_list[orec as usize].back_edge = None;
                }
                self.ae[edge_o as usize].outrec = None;
            } else {
                let lm_vertex = self.locmins[self.ae[edge_o as usize].local_min as usize].vertex;
                if pt == self.verts[lm_vertex as usize].pt && !self.is_open_end_vertex(lm_vertex) {
                    let e3 = self.find_edge_with_matching_loc_min(edge_o);
                    if let Some(e3) = e3.filter(|&e3| self.is_hot_edge(e3)) {
                        let e3or = self.ae[e3 as usize].outrec.unwrap();
                        self.ae[edge_o as usize].outrec = Some(e3or);
                        if self.ae[edge_o as usize].wind_dx > 0 {
                            self.set_sides(e3or, edge_o, e3);
                        } else {
                            self.set_sides(e3or, e3, edge_o);
                        }
                        return;
                    } else {
                        result_op = self.start_open_path(edge_o, pt);
                    }
                } else {
                    result_op = self.start_open_path(edge_o, pt);
                }
            }

            if self.has_z_callback() {
                self.set_z(edge_o, edge_c, result_op);
            }
            return;
        }

        if is_joined(&self.ae[e1 as usize]) {
            self.split(e1, pt);
        }
        if is_joined(&self.ae[e2 as usize]) {
            self.split(e2, pt);
        }

        let mut old_e1_windcnt;
        let old_e2_windcnt;
        if self.polytype(e1) == self.polytype(e2) {
            if self.fillrule == FillRule::EvenOdd {
                old_e1_windcnt = self.ae[e1 as usize].wind_cnt;
                self.ae[e1 as usize].wind_cnt = self.ae[e2 as usize].wind_cnt;
                self.ae[e2 as usize].wind_cnt = old_e1_windcnt;
            } else {
                let e2_wdx = self.ae[e2 as usize].wind_dx;
                let e1_wdx = self.ae[e1 as usize].wind_dx;
                let a1 = &mut self.ae[e1 as usize];
                if a1.wind_cnt + e2_wdx == 0 {
                    a1.wind_cnt = -a1.wind_cnt;
                } else {
                    a1.wind_cnt += e2_wdx;
                }
                let a2 = &mut self.ae[e2 as usize];
                if a2.wind_cnt - e1_wdx == 0 {
                    a2.wind_cnt = -a2.wind_cnt;
                } else {
                    a2.wind_cnt -= e1_wdx;
                }
            }
        } else if self.fillrule != FillRule::EvenOdd {
            let e2_wdx = self.ae[e2 as usize].wind_dx;
            let e1_wdx = self.ae[e1 as usize].wind_dx;
            self.ae[e1 as usize].wind_cnt2 += e2_wdx;
            self.ae[e2 as usize].wind_cnt2 -= e1_wdx;
        } else {
            let a1 = &mut self.ae[e1 as usize];
            a1.wind_cnt2 = if a1.wind_cnt2 == 0 { 1 } else { 0 };
            let a2 = &mut self.ae[e2 as usize];
            a2.wind_cnt2 = if a2.wind_cnt2 == 0 { 1 } else { 0 };
        }

        let (wc1, wc2) = (self.ae[e1 as usize].wind_cnt, self.ae[e2 as usize].wind_cnt);
        match self.fillrule {
            FillRule::EvenOdd | FillRule::NonZero => {
                old_e1_windcnt = wc1.abs();
                old_e2_windcnt = wc2.abs();
            }
            _ => {
                if self.fillrule == self.fillpos {
                    old_e1_windcnt = wc1;
                    old_e2_windcnt = wc2;
                } else {
                    old_e1_windcnt = -wc1;
                    old_e2_windcnt = -wc2;
                }
            }
        }

        let e1_windcnt_in_01 = old_e1_windcnt == 0 || old_e1_windcnt == 1;
        let e2_windcnt_in_01 = old_e2_windcnt == 0 || old_e2_windcnt == 1;

        let (hot1, hot2) = (self.is_hot_edge(e1), self.is_hot_edge(e2));
        if (!hot1 && !e1_windcnt_in_01) || (!hot2 && !e2_windcnt_in_01) {
            return;
        }

        let has_z = self.has_z_callback();
        if hot1 && hot2 {
            if (old_e1_windcnt != 0 && old_e1_windcnt != 1)
                || (old_e2_windcnt != 0 && old_e2_windcnt != 1)
                || (self.polytype(e1) != self.polytype(e2) && self.cliptype != ClipType::Xor)
            {
                let result_op = self.add_local_max_poly(e1, e2, pt);
                if has_z {
                    if let Some(r) = result_op {
                        self.set_z(e1, e2, r);
                    }
                }
            } else if self.is_front(e1) || self.ae[e1 as usize].outrec == self.ae[e2 as usize].outrec {
                let result_op = self.add_local_max_poly(e1, e2, pt);
                let op2 = self.add_local_min_poly(e1, e2, pt, false);
                if has_z {
                    if let Some(r) = result_op {
                        self.set_z(e1, e2, r);
                    }
                    self.set_z(e1, e2, op2);
                }
            } else {
                let result_op = self.add_out_pt(e1, pt);
                let op2 = self.add_out_pt(e2, pt);
                if has_z {
                    self.set_z(e1, e2, result_op);
                    self.set_z(e1, e2, op2);
                }
                self.swap_outrecs(e1, e2);
            }
        } else if hot1 {
            let result_op = self.add_out_pt(e1, pt);
            if has_z {
                self.set_z(e1, e2, result_op);
            }
            self.swap_outrecs(e1, e2);
        } else if hot2 {
            let result_op = self.add_out_pt(e2, pt);
            if has_z {
                self.set_z(e1, e2, result_op);
            }
            self.swap_outrecs(e1, e2);
        } else {
            let (w1, w2) = (self.ae[e1 as usize].wind_cnt2 as i64, self.ae[e2 as usize].wind_cnt2 as i64);
            let (e1_wc2, e2_wc2) = match self.fillrule {
                FillRule::EvenOdd | FillRule::NonZero => (w1.abs(), w2.abs()),
                _ => {
                    if self.fillrule == self.fillpos {
                        (w1, w2)
                    } else {
                        (-w1, -w2)
                    }
                }
            };

            if !self.is_same_poly_type(e1, e2) {
                let result_op = self.add_local_min_poly(e1, e2, pt, false);
                if has_z {
                    self.set_z(e1, e2, result_op);
                }
            } else if old_e1_windcnt == 1 && old_e2_windcnt == 1 {
                let mut result_op = None;
                match self.cliptype {
                    ClipType::Union => {
                        if e1_wc2 <= 0 && e2_wc2 <= 0 {
                            result_op = Some(self.add_local_min_poly(e1, e2, pt, false));
                        }
                    }
                    ClipType::Difference => {
                        if (self.polytype(e1) == PathType::Clip && e1_wc2 > 0 && e2_wc2 > 0)
                            || (self.polytype(e1) == PathType::Subject && e1_wc2 <= 0 && e2_wc2 <= 0)
                        {
                            result_op = Some(self.add_local_min_poly(e1, e2, pt, false));
                        }
                    }
                    ClipType::Xor => {
                        result_op = Some(self.add_local_min_poly(e1, e2, pt, false));
                    }
                    _ => {
                        if e1_wc2 > 0 && e2_wc2 > 0 {
                            result_op = Some(self.add_local_min_poly(e1, e2, pt, false));
                        }
                    }
                }
                if let Some(r) = result_op {
                    if has_z {
                        self.set_z(e1, e2, r);
                    }
                }
            }
        }
    }

    pub(super) fn delete_from_ael(&mut self, e: u32) {
        let prev = self.ae[e as usize].prev_in_ael;
        let next = self.ae[e as usize].next_in_ael;
        if prev.is_none() && next.is_none() && Some(e) != self.actives {
            return;
        }
        match prev {
            Some(p) => self.ae[p as usize].next_in_ael = next,
            None => self.actives = next,
        }
        if let Some(n) = next {
            self.ae[n as usize].prev_in_ael = prev;
        }
        self.ae[e as usize].prev_in_ael = None;
        self.ae[e as usize].next_in_ael = None;
        self.ae_free.push(e);
    }

    pub(super) fn adjust_curr_x_and_copy_to_sel(&mut self, top_y: i64) -> bool {
        self.sel_order.clear();
        self.sel_order_y = Some(top_y);
        let mut e = self.actives;
        let mut sorted = true;
        let mut last_x = i64::MIN;
        while let Some(x) = e {
            let a = &mut self.ae[x as usize];
            a.curr_x = top_x(a, top_y);
            sorted &= a.curr_x >= last_x;
            last_x = a.curr_x;
            self.sel_order.push(SelEntry { x: a.curr_x, edge: x, at_top: a.top.y == top_y });
            e = a.next_in_ael;
        }
        sorted
    }
}
