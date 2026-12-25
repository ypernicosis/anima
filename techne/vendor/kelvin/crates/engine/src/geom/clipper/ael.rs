// Port of KiCad 10.0.8 thirdparty/clipper2/Clipper2Lib/src/clipper.engine.cpp (active edge list and output points).
// Clipper2 is copyright Angus Johnson 2010-2026 and is under the Boost Software License 1.0 (https://www.boost.org/LICENSE_1_0.txt).

use super::core::{Path64, Point64, Rect64, cross_product_sign, is_collinear};
use super::engine::*;

impl Clipper64<'_> {
    pub(super) fn is_valid_ael_order(&self, resident: u32, newcomer: u32) -> bool {
        let r = &self.ae[resident as usize];
        let n = &self.ae[newcomer as usize];
        let rx = if r.top.y == r.bot.y { r.curr_x } else { top_x(r, self.curr_y) };
        let nx = if n.top.y == n.bot.y { n.curr_x } else { top_x(n, self.curr_y) };
        if nx != rx {
            return nx > rx;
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

    pub(super) fn insert_left_and_right_edges(&mut self, lb: u32, rb: u32) {
        let nx = self.edge_x(lb, self.curr_y);
        let y = self.curr_y;
        let pred_lt = if self.non_monotone { None } else { self.ael_blocks.find_last_lt(nx, |r| {
            let ra = &self.ae[r as usize];
            if ra.top.y == ra.bot.y { ra.curr_x } else { top_x(ra, y) }
        }) };
        match pred_lt {
            None => match self.actives {
                None => {
                    self.ae[lb as usize].prev_in_ael = None;
                    self.ae[lb as usize].next_in_ael = Some(rb);
                    self.ae[rb as usize].prev_in_ael = Some(lb);
                    self.ae[rb as usize].next_in_ael = None;
                    self.actives = Some(lb);
                    self.ael_blocks.insert_pair_front(lb, rb);
                    self.schedule_pair(lb, rb, y);
                }
                Some(a) if !self.is_valid_ael_order(a, lb) => {
                    self.ae[lb as usize].prev_in_ael = None;
                    self.ae[lb as usize].next_in_ael = Some(rb);
                    self.ae[rb as usize].prev_in_ael = Some(lb);
                    self.ae[rb as usize].next_in_ael = Some(a);
                    self.ae[a as usize].prev_in_ael = Some(rb);
                    self.actives = Some(lb);
                    self.ael_blocks.insert_pair_front(lb, rb);
                    self.schedule_pair(lb, rb, y);
                    self.schedule_pair(rb, a, y);
                }
                Some(a) => {
                    let mut e2 = a;
                    while let Some(n) = self.ae[e2 as usize].next_in_ael {
                        if self.is_valid_ael_order(n, lb) {
                            e2 = n;
                        } else {
                            break;
                        }
                    }
                    if self.ae[e2 as usize].join_with == JoinWith::Right {
                        self.non_monotone = true;
                        match self.ae[e2 as usize].next_in_ael {
                            Some(n) => e2 = n,
                            None => return,
                        }
                    }
                    let n = self.ae[e2 as usize].next_in_ael;
                    self.ae[lb as usize].prev_in_ael = Some(e2);
                    self.ae[e2 as usize].next_in_ael = Some(lb);
                    self.ae[lb as usize].next_in_ael = Some(rb);
                    self.ae[rb as usize].prev_in_ael = Some(lb);
                    self.ae[rb as usize].next_in_ael = n;
                    if let Some(n) = n {
                        self.ae[n as usize].prev_in_ael = Some(rb);
                    }
                    self.ael_blocks.insert_pair_after(e2, lb, rb);
                    self.schedule_pair(e2, lb, y);
                    self.schedule_pair(lb, rb, y);
                    if let Some(n) = n {
                        self.schedule_pair(rb, n, y);
                    }
                }
            },
            Some(mut e2) => {
                while let Some(n) = self.ae[e2 as usize].next_in_ael {
                    if self.is_valid_ael_order(n, lb) {
                        e2 = n;
                    } else {
                        break;
                    }
                }
                if self.ae[e2 as usize].join_with == JoinWith::Right {
                    self.non_monotone = true;
                    match self.ae[e2 as usize].next_in_ael {
                        Some(n) => e2 = n,
                        None => return,
                    }
                }
                let n = self.ae[e2 as usize].next_in_ael;
                self.ae[lb as usize].prev_in_ael = Some(e2);
                self.ae[e2 as usize].next_in_ael = Some(lb);
                self.ae[lb as usize].next_in_ael = Some(rb);
                self.ae[rb as usize].prev_in_ael = Some(lb);
                self.ae[rb as usize].next_in_ael = n;
                if let Some(n) = n {
                    self.ae[n as usize].prev_in_ael = Some(rb);
                }
                self.ael_blocks.insert_pair_after(e2, lb, rb);
                self.schedule_pair(e2, lb, y);
                self.schedule_pair(lb, rb, y);
                if let Some(n) = n {
                    self.schedule_pair(rb, n, y);
                }
            }
        }
    }

    pub(super) fn insert_left_edge(&mut self, e: u32) {
        let nx = self.edge_x(e, self.curr_y);
        let y = self.curr_y;
        let pred_lt = if self.non_monotone { None } else { self.ael_blocks.find_last_lt(nx, |r| {
            let ra = &self.ae[r as usize];
            if ra.top.y == ra.bot.y { ra.curr_x } else { top_x(ra, y) }
        }) };
        match pred_lt {
            None => match self.actives {
                None => {
                    self.ae[e as usize].prev_in_ael = None;
                    self.ae[e as usize].next_in_ael = None;
                    self.actives = Some(e);
                    self.ael_blocks.insert_front(e);
                }
                Some(a) if !self.is_valid_ael_order(a, e) => {
                    self.ae[e as usize].prev_in_ael = None;
                    self.ae[e as usize].next_in_ael = Some(a);
                    self.ae[a as usize].prev_in_ael = Some(e);
                    self.actives = Some(e);
                    self.ael_blocks.insert_front(e);
                    self.schedule_pair(e, a, y);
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
                        self.non_monotone = true;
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
                    self.ael_blocks.insert_after(e2, e);
                    self.schedule_pair(e2, e, y);
                    if let Some(n) = n {
                        self.schedule_pair(e, n, y);
                    }
                }
            },
            Some(mut e2) => {
                while let Some(n) = self.ae[e2 as usize].next_in_ael {
                    if self.is_valid_ael_order(n, e) {
                        e2 = n;
                    } else {
                        break;
                    }
                }
                if self.ae[e2 as usize].join_with == JoinWith::Right {
                    self.non_monotone = true;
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
                self.ael_blocks.insert_after(e2, e);
                self.schedule_pair(e2, e, y);
                if let Some(n) = n {
                    self.schedule_pair(e, n, y);
                }
            }
        }
    }

    pub(super) fn new_active(&mut self, local_minima: u32, vertex_top: u32, wind_dx: i32) -> u32 {
        let bot = self.verts[self.locmins[local_minima as usize].vertex as usize].pt;
        let top = self.verts[vertex_top as usize].pt;
        let epoch = self.next_gen;
        self.next_gen = self.next_gen.wrapping_add(1);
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
            epoch,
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
        let has_minima = self.minima_list.get(self.current_locmin_iter).is_some_and(|&lm| self.verts[self.locmins[lm as usize].vertex as usize].pt.y == bot_y);
        if has_minima {
            let mut e = self.actives;
            let mut last = i64::MIN;
            let mut monotone = true;
            while let Some(x) = e {
                let v = self.edge_x(x, bot_y);
                if v < last { monotone = false; break; }
                last = v;
                e = self.ae[x as usize].next_in_ael;
            }
            self.non_monotone = !monotone;
        }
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
            if let Some(rb) = right_bound {
                self.ae[rb as usize].is_left_bound = false;
                self.insert_left_and_right_edges(lb, rb);
            } else {
                self.insert_left_edge(lb);
            }

            let contributing = if self.is_open(lb) {
                self.set_wind_count_for_open_path_edge(lb);
                self.is_contributing_open(lb)
            } else {
                self.set_wind_count_for_closed_path_edge(lb);
                self.is_contributing_closed(lb)
            };

            if let Some(rb) = right_bound {
                self.ae[rb as usize].wind_cnt = self.ae[lb as usize].wind_cnt;
                self.ae[rb as usize].wind_cnt2 = self.ae[lb as usize].wind_cnt2;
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
                    self.push_top_event(rb);
                }
            } else if contributing {
                let bot = self.ae[lb as usize].bot;
                self.start_open_path(lb, bot);
            }

            if is_horizontal(&self.ae[lb as usize]) {
                self.push_horz(lb);
            } else {
                self.push_top_event(lb);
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
        let epoch = self.next_gen;
        self.next_gen = self.next_gen.wrapping_add(1);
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
            a.epoch = epoch;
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

        self.push_top_event(e);
        let y = self.curr_y;
        if let Some(p) = self.ae[e as usize].prev_in_ael {
            self.schedule_pair(p, e, y);
        }
        if let Some(n) = self.ae[e as usize].next_in_ael {
            self.schedule_pair(e, n, y);
        }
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
        self.ae[e as usize].epoch = 0;
        self.ael_blocks.remove(e);
        if let (Some(p), Some(n)) = (prev, next) {
            let y = self.curr_y;
            self.schedule_pair(p, n, y);
        }
        self.ae_free.push(e);
    }

    pub(super) fn adjust_curr_x_and_copy_to_sel(&mut self, top_y: i64) -> bool {
        self.sel_order.clear();
        let mut e = self.actives;
        let mut sorted = true;
        let mut last_x = i64::MIN;
        while let Some(x) = e {
            let a = &mut self.ae[x as usize];
            a.curr_x = top_x(a, top_y);
            sorted &= a.curr_x >= last_x;
            last_x = a.curr_x;
            self.sel_order.push(SelEntry { x: a.curr_x, edge: x });
            e = a.next_in_ael;
        }
        sorted
    }
}
