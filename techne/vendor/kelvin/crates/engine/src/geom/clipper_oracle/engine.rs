// Port of KiCad 10.0.8 thirdparty/clipper2/Clipper2Lib/src/clipper.engine.cpp (the scanline sweep).
// Clipper2 is copyright Angus Johnson 2010-2026 and is under the Boost Software License 1.0 (https://www.boost.org/LICENSE_1_0.txt).

use std::collections::BinaryHeap;

use super::core::{FillRule, Path64, Point64, PointD, Rect64, nearbyint_i64};
use super::stripe::StripeIndex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipType {
    NoClip,
    Intersection,
    Union,
    Difference,
    Xor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathType {
    Subject,
    Clip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum JoinWith {
    NoJoin,
    Left,
    Right,
}

pub(super) const OPEN_START: u32 = 1;
pub(super) const OPEN_END: u32 = 2;
pub(super) const LOCAL_MAX: u32 = 4;
pub(super) const LOCAL_MIN: u32 = 8;

pub(super) const NIL: u32 = u32::MAX;

pub type ZCallback64<'a> = Box<dyn FnMut(&Point64, &Point64, &Point64, &Point64, &mut Point64) + 'a>;
pub type ZCallbackD<'a> = Box<dyn FnMut(&PointD, &PointD, &PointD, &PointD, &mut PointD) + 'a>;

pub(super) enum ZCallback<'a> {
    None,
    Int(ZCallback64<'a>),
    Scaled(ZCallbackD<'a>, f64),
}

#[derive(Clone, Copy)]
pub(super) struct Vertex {
    pub pt: Point64,
    pub next: u32,
    pub prev: u32,
    pub flags: u32,
}

pub(super) struct LocalMinima {
    pub vertex: u32,
    pub polytype: PathType,
    pub is_open: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct OutPt {
    pub pt: Point64,
    pub next: u32,
    pub prev: u32,
    pub outrec: u32,
    pub horz: bool,
}

pub(super) struct OutRec {
    pub idx: u32,
    pub owner: Option<u32>,
    pub front_edge: Option<u32>,
    pub back_edge: Option<u32>,
    pub pts: Option<u32>,
    pub polypath: Option<usize>,
    pub splits: Option<Vec<u32>>,
    pub recursive_split: Option<u32>,
    pub bounds: Rect64,
    pub path: Path64,
    pub is_open: bool,
    pub pip_index: Option<StripeIndex>,
}

pub(super) struct Active {
    pub bot: Point64,
    pub top: Point64,
    pub curr_x: i64,
    pub dx: f64,
    pub wind_dx: i32,
    pub wind_cnt: i32,
    pub wind_cnt2: i32,
    pub outrec: Option<u32>,
    pub prev_in_ael: Option<u32>,
    pub next_in_ael: Option<u32>,
    pub next_in_sel: Option<u32>,
    pub vertex_top: u32,
    pub local_min: u32,
    pub is_left_bound: bool,
    pub join_with: JoinWith,
}

#[derive(Clone, Copy)]
pub(super) struct IntersectNode {
    pub(super) pt: Point64,
    pub(super) edge1: u32,
    pub(super) edge2: u32,
}

#[derive(Clone, Copy)]
pub(super) struct SelEntry {
    pub x: i64,
    pub edge: u32,
    pub at_top: bool,
}

#[derive(Clone, Copy)]
pub(super) struct HorzSegment {
    pub left_op: Option<u32>,
    pub right_op: Option<u32>,
    pub left_to_right: bool,
}

#[derive(Clone, Copy)]
pub(super) struct HorzJoin {
    pub op1: u32,
    pub op2: u32,
}

pub struct Clipper64<'a> {
    pub(super) cliptype: ClipType,
    pub(super) fillrule: FillRule,
    pub(super) fillpos: FillRule,
    pub(super) bot_y: i64,
    pub(super) minima_list_sorted: bool,
    pub(super) using_polytree: bool,
    pub(super) actives: Option<u32>,
    pub(super) sel: Option<u32>,
    pub(super) verts: Vec<Vertex>,
    pub(super) locmins: Vec<LocalMinima>,
    pub(super) minima_list: Vec<u32>,
    pub(super) current_locmin_iter: usize,
    pub(super) scanline_list: BinaryHeap<i64>,
    pub(super) minima_ys: Vec<i64>,
    pub(super) intersect_nodes: Vec<IntersectNode>,
    pub(super) horz_seg_list: Vec<HorzSegment>,
    pub(super) horz_join_list: Vec<HorzJoin>,
    pub(super) ae: Vec<Active>,
    pub(super) ae_free: Vec<u32>,
    pub(super) sel_order: Vec<SelEntry>,
    pub(super) sel_merged: Vec<SelEntry>,
    pub(super) sel_order_y: Option<i64>,
    pub(super) top_edges: Vec<u32>,
    pub(super) op: Vec<OutPt>,
    pub(super) outrec_list: Vec<OutRec>,
    pub(super) preserve_collinear: bool,
    pub(super) reverse_solution: bool,
    pub(super) error_code: i32,
    pub(super) has_open_paths: bool,
    pub(super) succeeded: bool,
    pub(super) pip_index_threshold: usize,
    pub(super) split_scans: std::collections::HashMap<u32, super::split_scan::SplitScan>,
    pub(super) settled_unions: super::split_scan::SettledUnions,
    pub(super) z_callback: ZCallback<'a>,
    pub default_z: i64,
}

#[inline]
pub(super) fn is_odd(val: i32) -> bool {
    val & 1 != 0
}

#[inline]
pub(super) fn get_dx(pt1: Point64, pt2: Point64) -> f64 {
    let dy = (pt2.y - pt1.y) as f64;
    if dy != 0.0 {
        (pt2.x - pt1.x) as f64 / dy
    } else if pt2.x > pt1.x {
        -f64::MAX
    } else {
        f64::MAX
    }
}

#[inline]
pub(super) fn top_x(ae: &Active, current_y: i64) -> i64 {
    if current_y == ae.top.y || ae.top.x == ae.bot.x {
        ae.top.x
    } else if current_y == ae.bot.y {
        ae.bot.x
    } else {
        ae.bot.x + nearbyint_i64(ae.dx * (current_y - ae.bot.y) as f64)
    }
}

#[inline]
pub(super) fn is_horizontal(e: &Active) -> bool {
    e.top.y == e.bot.y
}

#[inline]
pub(super) fn is_heading_right_horz(e: &Active) -> bool {
    e.dx == -f64::MAX
}

#[inline]
pub(super) fn is_heading_left_horz(e: &Active) -> bool {
    e.dx == f64::MAX
}

#[inline]
pub(super) fn is_joined(e: &Active) -> bool {
    e.join_with != JoinWith::NoJoin
}

impl Default for Clipper64<'_> {
    fn default() -> Self {
        Clipper64::new()
    }
}

impl<'a> Clipper64<'a> {
    pub fn new() -> Clipper64<'a> {
        Clipper64 {
            cliptype: ClipType::NoClip,
            fillrule: FillRule::EvenOdd,
            fillpos: FillRule::Positive,
            bot_y: 0,
            minima_list_sorted: false,
            using_polytree: false,
            actives: None,
            sel: None,
            verts: Vec::new(),
            locmins: Vec::new(),
            minima_list: Vec::new(),
            current_locmin_iter: 0,
            scanline_list: BinaryHeap::new(),
            minima_ys: Vec::new(),
            intersect_nodes: Vec::new(),
            horz_seg_list: Vec::new(),
            horz_join_list: Vec::new(),
            ae: Vec::new(),
            ae_free: Vec::new(),
            sel_order: Vec::new(),
            sel_merged: Vec::new(),
            sel_order_y: None,
            top_edges: Vec::new(),
            op: Vec::new(),
            outrec_list: Vec::new(),
            preserve_collinear: true,
            reverse_solution: false,
            error_code: 0,
            has_open_paths: false,
            succeeded: true,
            pip_index_threshold: 64,
            split_scans: std::collections::HashMap::new(),
            settled_unions: Default::default(),
            z_callback: ZCallback::None,
            default_z: 0,
        }
    }

    pub fn error_code(&self) -> i32 {
        self.error_code
    }

    pub fn set_preserve_collinear(&mut self, val: bool) {
        self.preserve_collinear = val;
    }

    pub fn preserve_collinear(&self) -> bool {
        self.preserve_collinear
    }

    pub fn set_reverse_solution(&mut self, val: bool) {
        self.reverse_solution = val;
    }

    pub fn reverse_solution(&self) -> bool {
        self.reverse_solution
    }

    pub fn set_pip_index_threshold(&mut self, val: usize) {
        self.pip_index_threshold = val;
    }

    pub fn pip_index_threshold(&self) -> usize {
        self.pip_index_threshold
    }

    pub fn set_z_callback(&mut self, cb: Option<ZCallback64<'a>>) {
        self.z_callback = match cb {
            Some(cb) => ZCallback::Int(cb),
            None => ZCallback::None,
        };
    }

    pub fn add_subject(&mut self, subjects: &[Path64]) {
        self.add_paths(subjects, PathType::Subject, false);
    }

    pub fn add_open_subject(&mut self, open_subjects: &[Path64]) {
        self.add_paths(open_subjects, PathType::Subject, true);
    }

    pub fn add_clip(&mut self, clips: &[Path64]) {
        self.add_paths(clips, PathType::Clip, false);
    }

    pub fn add_path(&mut self, path: &Path64, polytype: PathType, is_open: bool) {
        self.add_paths(std::slice::from_ref(path), polytype, is_open);
    }

    pub fn add_paths(&mut self, paths: &[Path64], polytype: PathType, is_open: bool) {
        if is_open {
            self.has_open_paths = true;
        }
        self.minima_list_sorted = false;
        self.add_paths_internal(paths, polytype, is_open);
    }

    pub(super) fn clean_up(&mut self) {
        self.actives = None;
        self.ae.clear();
        self.ae_free.clear();
        self.scanline_list.clear();
        self.minima_ys.clear();
        self.intersect_nodes.clear();
        self.outrec_list.clear();
        self.op.clear();
        self.horz_seg_list.clear();
        self.horz_join_list.clear();
        self.split_scans.clear();
        self.settled_unions.clear();
    }

    pub fn clear(&mut self) {
        self.clean_up();
        self.minima_list.clear();
        self.locmins.clear();
        self.verts.clear();
        self.current_locmin_iter = 0;
        self.minima_list_sorted = false;
        self.has_open_paths = false;
    }

    pub(super) fn reset(&mut self) {
        if !self.minima_list_sorted {
            let locmins = &self.locmins;
            let verts = &self.verts;
            self.minima_list.sort_by(|&a, &b| {
                let pa = verts[locmins[a as usize].vertex as usize].pt;
                let pb = verts[locmins[b as usize].vertex as usize].pt;
                pb.y.cmp(&pa.y).then(pa.x.cmp(&pb.x))
            });
            self.minima_list_sorted = true;
        }
        self.minima_ys.clear();
        for i in (0..self.minima_list.len()).rev() {
            let y = self.verts[self.locmins[self.minima_list[i] as usize].vertex as usize].pt.y;
            self.minima_ys.push(y);
        }
        self.current_locmin_iter = 0;
        self.actives = None;
        self.sel = None;
        self.succeeded = true;
    }

    pub(super) fn call_z(&mut self, e1bot: Point64, e1top: Point64, e2bot: Point64, e2top: Point64, pt: &mut Point64) {
        match &mut self.z_callback {
            ZCallback::None => {}
            ZCallback::Int(cb) => cb(&e1bot, &e1top, &e2bot, &e2top, pt),
            ZCallback::Scaled(cb, inv_scale) => {
                let s = *inv_scale;
                let mut tmp = PointD::from_point64(*pt).scaled(s);
                let e1b = PointD::from_point64(e1bot).scaled(s);
                let e1t = PointD::from_point64(e1top).scaled(s);
                let e2b = PointD::from_point64(e2bot).scaled(s);
                let e2t = PointD::from_point64(e2top).scaled(s);
                cb(&e1b, &e1t, &e2b, &e2t, &mut tmp);
                pt.z = tmp.z;
            }
        }
    }

    #[inline]
    pub(super) fn has_z_callback(&self) -> bool {
        !matches!(self.z_callback, ZCallback::None)
    }

    pub(super) fn set_z(&mut self, e1: u32, e2: u32, op: u32) {
        if !self.has_z_callback() {
            return;
        }
        let (a, b) = (&self.ae[e1 as usize], &self.ae[e2 as usize]);
        let (e1bot, e1top, e2bot, e2top) = (a.bot, a.top, b.bot, b.top);
        let mut ip = self.op[op as usize].pt;
        if self.polytype(e1) == PathType::Subject {
            if ip == e1bot {
                ip.z = e1bot.z;
            } else if ip == e1top {
                ip.z = e1top.z;
            } else if ip == e2bot {
                ip.z = e2bot.z;
            } else if ip == e2top {
                ip.z = e2top.z;
            } else {
                ip.z = self.default_z;
            }
            self.call_z(e1bot, e1top, e2bot, e2top, &mut ip);
        } else {
            if ip == e2bot {
                ip.z = e2bot.z;
            } else if ip == e2top {
                ip.z = e2top.z;
            } else if ip == e1bot {
                ip.z = e1bot.z;
            } else if ip == e1top {
                ip.z = e1top.z;
            } else {
                ip.z = self.default_z;
            }
            self.call_z(e2bot, e2top, e1bot, e1top, &mut ip);
        }
        self.op[op as usize].pt = ip;
    }

    pub(super) fn add_loc_min(&mut self, vert: u32, polytype: PathType, is_open: bool) {
        if self.verts[vert as usize].flags & LOCAL_MIN != 0 {
            return;
        }
        self.verts[vert as usize].flags |= LOCAL_MIN;
        self.minima_list.push(self.locmins.len() as u32);
        self.locmins.push(LocalMinima { vertex: vert, polytype, is_open });
    }

    pub(super) fn add_paths_internal(&mut self, paths: &[Path64], polytype: PathType, is_open: bool) {
        let total_vertex_count: usize = paths.iter().map(|p| p.len()).sum();
        if total_vertex_count == 0 {
            return;
        }
        let base = self.verts.len() as u32;
        self.verts.resize(
            self.verts.len() + total_vertex_count,
            Vertex { pt: Point64::default(), next: NIL, prev: NIL, flags: 0 },
        );
        let mut v = base;
        for path in paths {
            let v0 = v;
            let mut curr_v = v;
            let mut prev_v = NIL;

            if path.is_empty() {
                continue;
            }

            self.verts[v as usize].prev = NIL;
            let mut cnt = 0;
            for &pt in path {
                if prev_v != NIL {
                    if self.verts[prev_v as usize].pt == pt {
                        continue;
                    }
                    self.verts[prev_v as usize].next = curr_v;
                }
                let cv = &mut self.verts[curr_v as usize];
                cv.prev = prev_v;
                cv.pt = pt;
                cv.flags = 0;
                prev_v = curr_v;
                curr_v += 1;
                cnt += 1;
            }
            if prev_v == NIL || self.verts[prev_v as usize].prev == NIL {
                continue;
            }
            if !is_open && self.verts[prev_v as usize].pt == self.verts[v0 as usize].pt {
                prev_v = self.verts[prev_v as usize].prev;
            }
            self.verts[prev_v as usize].next = v0;
            self.verts[v0 as usize].prev = prev_v;
            v = curr_v;
            if cnt < 2 || (cnt == 2 && !is_open) {
                continue;
            }

            let mut going_up;
            if is_open {
                curr_v = self.verts[v0 as usize].next;
                while curr_v != v0 && self.verts[curr_v as usize].pt.y == self.verts[v0 as usize].pt.y {
                    curr_v = self.verts[curr_v as usize].next;
                }
                going_up = self.verts[curr_v as usize].pt.y <= self.verts[v0 as usize].pt.y;
                if going_up {
                    self.verts[v0 as usize].flags = OPEN_START;
                    self.add_loc_min(v0, polytype, true);
                } else {
                    self.verts[v0 as usize].flags = OPEN_START | LOCAL_MAX;
                }
            } else {
                prev_v = self.verts[v0 as usize].prev;
                while prev_v != v0 && self.verts[prev_v as usize].pt.y == self.verts[v0 as usize].pt.y {
                    prev_v = self.verts[prev_v as usize].prev;
                }
                if prev_v == v0 {
                    continue;
                }
                going_up = self.verts[prev_v as usize].pt.y > self.verts[v0 as usize].pt.y;
            }

            let going_up0 = going_up;
            prev_v = v0;
            curr_v = self.verts[v0 as usize].next;
            while curr_v != v0 {
                let (cy, py) = (self.verts[curr_v as usize].pt.y, self.verts[prev_v as usize].pt.y);
                if cy > py && going_up {
                    self.verts[prev_v as usize].flags |= LOCAL_MAX;
                    going_up = false;
                } else if cy < py && !going_up {
                    going_up = true;
                    self.add_loc_min(prev_v, polytype, is_open);
                }
                prev_v = curr_v;
                curr_v = self.verts[curr_v as usize].next;
            }

            if is_open {
                self.verts[prev_v as usize].flags |= OPEN_END;
                if going_up {
                    self.verts[prev_v as usize].flags |= LOCAL_MAX;
                } else {
                    self.add_loc_min(prev_v, polytype, is_open);
                }
            } else if going_up != going_up0 {
                if going_up0 {
                    self.add_loc_min(prev_v, polytype, false);
                } else {
                    self.verts[prev_v as usize].flags |= LOCAL_MAX;
                }
            }
        }
    }

    #[inline]
    pub(super) fn is_open(&self, e: u32) -> bool {
        self.locmins[self.ae[e as usize].local_min as usize].is_open
    }

    #[inline]
    pub(super) fn polytype(&self, e: u32) -> PathType {
        self.locmins[self.ae[e as usize].local_min as usize].polytype
    }

    #[inline]
    pub(super) fn is_same_poly_type(&self, e1: u32, e2: u32) -> bool {
        self.polytype(e1) == self.polytype(e2)
    }

    #[inline]
    pub(super) fn is_hot_edge(&self, e: u32) -> bool {
        self.ae[e as usize].outrec.is_some()
    }

    #[inline]
    pub(super) fn is_open_end_vertex(&self, v: u32) -> bool {
        self.verts[v as usize].flags & (OPEN_START | OPEN_END) != 0
    }

    #[inline]
    pub(super) fn is_open_end(&self, e: u32) -> bool {
        self.is_open_end_vertex(self.ae[e as usize].vertex_top)
    }

    pub(super) fn get_prev_hot_edge(&self, e: u32) -> Option<u32> {
        let mut prev = self.ae[e as usize].prev_in_ael;
        while let Some(p) = prev {
            if self.is_open(p) || !self.is_hot_edge(p) {
                prev = self.ae[p as usize].prev_in_ael;
            } else {
                break;
            }
        }
        prev
    }

    #[inline]
    pub(super) fn is_front(&self, e: u32) -> bool {
        Some(e) == self.outrec_list[self.ae[e as usize].outrec.unwrap() as usize].front_edge
    }

    #[inline]
    pub(super) fn next_vertex(&self, e: u32) -> u32 {
        let a = &self.ae[e as usize];
        if a.wind_dx > 0 { self.verts[a.vertex_top as usize].next } else { self.verts[a.vertex_top as usize].prev }
    }

    #[inline]
    pub(super) fn prev_prev_vertex(&self, e: u32) -> u32 {
        let a = &self.ae[e as usize];
        let vt = &self.verts[a.vertex_top as usize];
        if a.wind_dx > 0 { self.verts[vt.prev as usize].prev } else { self.verts[vt.next as usize].next }
    }

    pub(super) fn is_maxima_vertex(&self, v: u32) -> bool {
        self.verts[v as usize].flags & LOCAL_MAX != 0
    }

    #[inline]
    pub(super) fn is_maxima(&self, e: u32) -> bool {
        self.is_maxima_vertex(self.ae[e as usize].vertex_top)
    }

    pub(super) fn get_curr_y_maxima_vertex_open(&self, e: u32) -> Option<u32> {
        let a = &self.ae[e as usize];
        let mut result = a.vertex_top;
        if a.wind_dx > 0 {
            loop {
                let r = &self.verts[result as usize];
                if self.verts[r.next as usize].pt.y == r.pt.y && r.flags & (OPEN_END | LOCAL_MAX) == 0 {
                    result = r.next;
                } else {
                    break;
                }
            }
        } else {
            loop {
                let r = &self.verts[result as usize];
                if self.verts[r.prev as usize].pt.y == r.pt.y && r.flags & (OPEN_END | LOCAL_MAX) == 0 {
                    result = r.prev;
                } else {
                    break;
                }
            }
        }
        if self.is_maxima_vertex(result) { Some(result) } else { None }
    }

    pub(super) fn get_curr_y_maxima_vertex(&self, e: u32) -> Option<u32> {
        let a = &self.ae[e as usize];
        let mut result = a.vertex_top;
        if a.wind_dx > 0 {
            while self.verts[self.verts[result as usize].next as usize].pt.y == self.verts[result as usize].pt.y {
                result = self.verts[result as usize].next;
            }
        } else {
            while self.verts[self.verts[result as usize].prev as usize].pt.y == self.verts[result as usize].pt.y {
                result = self.verts[result as usize].prev;
            }
        }
        if self.is_maxima_vertex(result) { Some(result) } else { None }
    }

    pub(super) fn get_maxima_pair(&self, e: u32) -> Option<u32> {
        let mut e2 = self.ae[e as usize].next_in_ael;
        while let Some(x) = e2 {
            if self.ae[x as usize].vertex_top == self.ae[e as usize].vertex_top {
                return Some(x);
            }
            e2 = self.ae[x as usize].next_in_ael;
        }
        None
    }

    pub(super) fn new_out_pt(&mut self, pt: Point64, outrec: u32) -> u32 {
        let idx = self.op.len() as u32;
        self.op.push(OutPt { pt, next: idx, prev: idx, outrec, horz: false });
        idx
    }

    pub(super) fn duplicate_op(&mut self, op: u32, insert_after: bool) -> u32 {
        let o = self.op[op as usize];
        let result = self.new_out_pt(o.pt, o.outrec);
        if insert_after {
            self.op[result as usize].next = o.next;
            self.op[o.next as usize].prev = result;
            self.op[result as usize].prev = op;
            self.op[op as usize].next = result;
        } else {
            self.op[result as usize].prev = o.prev;
            self.op[o.prev as usize].next = result;
            self.op[result as usize].next = op;
            self.op[op as usize].prev = result;
        }
        result
    }

    pub(super) fn set_sides(&mut self, outrec: u32, start_edge: u32, end_edge: u32) {
        let o = &mut self.outrec_list[outrec as usize];
        o.front_edge = Some(start_edge);
        o.back_edge = Some(end_edge);
    }

    pub(super) fn swap_outrecs(&mut self, e1: u32, e2: u32) {
        let or1 = self.ae[e1 as usize].outrec;
        let or2 = self.ae[e2 as usize].outrec;
        if or1 == or2 {
            let o = &mut self.outrec_list[or1.unwrap() as usize];
            std::mem::swap(&mut o.front_edge, &mut o.back_edge);
            return;
        }
        if let Some(or1) = or1 {
            let o = &mut self.outrec_list[or1 as usize];
            if Some(e1) == o.front_edge {
                o.front_edge = Some(e2);
            } else {
                o.back_edge = Some(e2);
            }
        }
        if let Some(or2) = or2 {
            let o = &mut self.outrec_list[or2 as usize];
            if Some(e2) == o.front_edge {
                o.front_edge = Some(e1);
            } else {
                o.back_edge = Some(e1);
            }
        }
        self.ae[e1 as usize].outrec = or2;
        self.ae[e2 as usize].outrec = or1;
    }

    pub(super) fn get_real_outrec(&self, mut outrec: Option<u32>) -> Option<u32> {
        while let Some(o) = outrec {
            if self.outrec_list[o as usize].pts.is_some() {
                break;
            }
            outrec = self.outrec_list[o as usize].owner;
        }
        outrec
    }

    pub(super) fn is_valid_owner(&self, outrec: u32, test_owner: Option<u32>) -> bool {
        let mut t = test_owner;
        while let Some(o) = t {
            if o == outrec {
                break;
            }
            t = self.outrec_list[o as usize].owner;
        }
        t.is_none()
    }

    pub(super) fn uncouple_outrec(&mut self, ae: u32) {
        let Some(outrec) = self.ae[ae as usize].outrec else {
            return;
        };
        let (fe, be) = {
            let o = &self.outrec_list[outrec as usize];
            (o.front_edge.unwrap(), o.back_edge.unwrap())
        };
        self.ae[fe as usize].outrec = None;
        self.ae[be as usize].outrec = None;
        let o = &mut self.outrec_list[outrec as usize];
        o.front_edge = None;
        o.back_edge = None;
    }

    pub(super) fn set_owner(&mut self, outrec: u32, new_owner: u32) {
        let real = self.get_real_outrec(self.outrec_list[new_owner as usize].owner);
        self.outrec_list[new_owner as usize].owner = real;
        let mut tmp = Some(new_owner);
        while let Some(t) = tmp {
            if t == outrec {
                break;
            }
            tmp = self.outrec_list[t as usize].owner;
        }
        if tmp.is_some() {
            self.outrec_list[new_owner as usize].owner = self.outrec_list[outrec as usize].owner;
        }
        self.outrec_list[outrec as usize].owner = Some(new_owner);
    }

    pub(super) fn is_contributing_closed(&self, e: u32) -> bool {
        let a = &self.ae[e as usize];
        match self.fillrule {
            FillRule::EvenOdd => {}
            FillRule::NonZero => {
                if a.wind_cnt.abs() != 1 {
                    return false;
                }
            }
            FillRule::Positive => {
                if a.wind_cnt != 1 {
                    return false;
                }
            }
            FillRule::Negative => {
                if a.wind_cnt != -1 {
                    return false;
                }
            }
        }

        match self.cliptype {
            ClipType::NoClip => false,
            ClipType::Intersection => match self.fillrule {
                FillRule::Positive => a.wind_cnt2 > 0,
                FillRule::Negative => a.wind_cnt2 < 0,
                _ => a.wind_cnt2 != 0,
            },
            ClipType::Union => match self.fillrule {
                FillRule::Positive => a.wind_cnt2 <= 0,
                FillRule::Negative => a.wind_cnt2 >= 0,
                _ => a.wind_cnt2 == 0,
            },
            ClipType::Difference => {
                let result = match self.fillrule {
                    FillRule::Positive => a.wind_cnt2 <= 0,
                    FillRule::Negative => a.wind_cnt2 >= 0,
                    _ => a.wind_cnt2 == 0,
                };
                if self.polytype(e) == PathType::Subject { result } else { !result }
            }
            ClipType::Xor => true,
        }
    }

    pub(super) fn is_contributing_open(&self, e: u32) -> bool {
        let a = &self.ae[e as usize];
        let (is_in_clip, is_in_subj) = match self.fillrule {
            FillRule::Positive => (a.wind_cnt2 > 0, a.wind_cnt > 0),
            FillRule::Negative => (a.wind_cnt2 < 0, a.wind_cnt < 0),
            _ => (a.wind_cnt2 != 0, a.wind_cnt != 0),
        };
        match self.cliptype {
            ClipType::Intersection => is_in_clip,
            ClipType::Union => !is_in_subj && !is_in_clip,
            _ => !is_in_clip,
        }
    }

    pub(super) fn set_wind_count_for_closed_path_edge(&mut self, e: u32) {
        let mut e2 = self.ae[e as usize].prev_in_ael;
        let pt = self.polytype(e);
        while let Some(x) = e2 {
            if self.polytype(x) != pt || self.is_open(x) {
                e2 = self.ae[x as usize].prev_in_ael;
            } else {
                break;
            }
        }

        match e2 {
            None => {
                self.ae[e as usize].wind_cnt = self.ae[e as usize].wind_dx;
                e2 = self.actives;
            }
            Some(x) if self.fillrule == FillRule::EvenOdd => {
                self.ae[e as usize].wind_cnt = self.ae[e as usize].wind_dx;
                self.ae[e as usize].wind_cnt2 = self.ae[x as usize].wind_cnt2;
                e2 = self.ae[x as usize].next_in_ael;
            }
            Some(x) => {
                let (x_wc, x_wdx, x_wc2) =
                    (self.ae[x as usize].wind_cnt, self.ae[x as usize].wind_dx, self.ae[x as usize].wind_cnt2);
                let e_wdx = self.ae[e as usize].wind_dx;
                let new_wc = if x_wc * x_wdx < 0 {
                    if x_wc.abs() > 1 {
                        if x_wdx * e_wdx < 0 { x_wc } else { x_wc + e_wdx }
                    } else if self.is_open(e) {
                        1
                    } else {
                        e_wdx
                    }
                } else if x_wdx * e_wdx < 0 {
                    x_wc
                } else {
                    x_wc + e_wdx
                };
                self.ae[e as usize].wind_cnt = new_wc;
                self.ae[e as usize].wind_cnt2 = x_wc2;
                e2 = self.ae[x as usize].next_in_ael;
            }
        }

        if self.fillrule == FillRule::EvenOdd {
            while e2 != Some(e) {
                let x = e2.unwrap();
                if self.polytype(x) != pt && !self.is_open(x) {
                    let w = &mut self.ae[e as usize].wind_cnt2;
                    *w = if *w == 0 { 1 } else { 0 };
                }
                e2 = self.ae[x as usize].next_in_ael;
            }
        } else {
            while e2 != Some(e) {
                let x = e2.unwrap();
                if self.polytype(x) != pt && !self.is_open(x) {
                    self.ae[e as usize].wind_cnt2 += self.ae[x as usize].wind_dx;
                }
                e2 = self.ae[x as usize].next_in_ael;
            }
        }
    }

    pub(super) fn set_wind_count_for_open_path_edge(&mut self, e: u32) {
        let mut e2 = self.actives;
        if self.fillrule == FillRule::EvenOdd {
            let (mut cnt1, mut cnt2) = (0, 0);
            while e2 != Some(e) {
                let x = e2.unwrap();
                if self.polytype(x) == PathType::Clip {
                    cnt2 += 1;
                } else if !self.is_open(x) {
                    cnt1 += 1;
                }
                e2 = self.ae[x as usize].next_in_ael;
            }
            self.ae[e as usize].wind_cnt = if is_odd(cnt1) { 1 } else { 0 };
            self.ae[e as usize].wind_cnt2 = if is_odd(cnt2) { 1 } else { 0 };
        } else {
            while e2 != Some(e) {
                let x = e2.unwrap();
                if self.polytype(x) == PathType::Clip {
                    self.ae[e as usize].wind_cnt2 += self.ae[x as usize].wind_dx;
                } else if !self.is_open(x) {
                    self.ae[e as usize].wind_cnt += self.ae[x as usize].wind_dx;
                }
                e2 = self.ae[x as usize].next_in_ael;
            }
        }
    }
}
