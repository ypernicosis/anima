// Port of KiCad 10.0.8 thirdparty/clipper2/Clipper2Lib/src/clipper.rectclip.cpp.
// Clipper2 is copyright Angus Johnson 2010-2025 and is under the Boost Software License 1.0 (https://www.boost.org/LICENSE_1_0.txt).

use super::core::{
    Path64, Paths64, Point64, PointInPolygonResult, Rect64, cross_product_sign, get_bounds, get_line_intersect_pt,
    is_collinear, point_in_polygon,
};
mod lines;

pub use lines::RectClipLines64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Location {
    Left,
    Top,
    Right,
    Bottom,
    Inside,
}

impl Location {
    fn from_index(i: i32) -> Location {
        match i {
            0 => Location::Left,
            1 => Location::Top,
            2 => Location::Right,
            3 => Location::Bottom,
            _ => Location::Inside,
        }
    }
}

#[derive(Clone, Copy)]
struct OutPt2 {
    pt: Point64,
    owner_idx: usize,
    edge: Option<usize>,
    next: usize,
    prev: usize,
}

fn path1_contains_path2(path1: &[Point64], path2: &[Point64]) -> bool {
    let mut io_count = 0i32;
    for &pt in path2 {
        match point_in_polygon(pt, path1) {
            PointInPolygonResult::IsOutside => io_count += 1,
            PointInPolygonResult::IsInside => io_count -= 1,
            PointInPolygonResult::IsOn => continue,
        }
        if io_count.abs() > 1 {
            break;
        }
    }
    io_count <= 0
}

fn get_location(rec: &Rect64, pt: Point64, loc: &mut Location) -> bool {
    if pt.x == rec.left && pt.y >= rec.top && pt.y <= rec.bottom {
        *loc = Location::Left;
        return false;
    } else if pt.x == rec.right && pt.y >= rec.top && pt.y <= rec.bottom {
        *loc = Location::Right;
        return false;
    } else if pt.y == rec.top && pt.x >= rec.left && pt.x <= rec.right {
        *loc = Location::Top;
        return false;
    } else if pt.y == rec.bottom && pt.x >= rec.left && pt.x <= rec.right {
        *loc = Location::Bottom;
        return false;
    } else if pt.x < rec.left {
        *loc = Location::Left;
    } else if pt.x > rec.right {
        *loc = Location::Right;
    } else if pt.y < rec.top {
        *loc = Location::Top;
    } else if pt.y > rec.bottom {
        *loc = Location::Bottom;
    } else {
        *loc = Location::Inside;
    }
    true
}

#[inline]
fn is_horizontal(pt1: Point64, pt2: Point64) -> bool {
    pt1.y == pt2.y
}

fn get_segment_intersection(p1: Point64, p2: Point64, p3: Point64, p4: Point64, ip: &mut Point64) -> bool {
    let res1 = cross_product_sign(p1, p3, p4);
    let res2 = cross_product_sign(p2, p3, p4);
    if res1 == 0 {
        *ip = p1;
        if res2 == 0 {
            return false;
        } else if p1 == p3 || p1 == p4 {
            return true;
        } else if is_horizontal(p3, p4) {
            return (p1.x > p3.x) == (p1.x < p4.x);
        } else {
            return (p1.y > p3.y) == (p1.y < p4.y);
        }
    } else if res2 == 0 {
        *ip = p2;
        if p2 == p3 || p2 == p4 {
            return true;
        } else if is_horizontal(p3, p4) {
            return (p2.x > p3.x) == (p2.x < p4.x);
        } else {
            return (p2.y > p3.y) == (p2.y < p4.y);
        }
    }
    if (res1 > 0) == (res2 > 0) {
        return false;
    }

    let res3 = cross_product_sign(p3, p1, p2);
    let res4 = cross_product_sign(p4, p1, p2);
    if res3 == 0 {
        *ip = p3;
        if p3 == p1 || p3 == p2 {
            return true;
        } else if is_horizontal(p1, p2) {
            return (p3.x > p1.x) == (p3.x < p2.x);
        } else {
            return (p3.y > p1.y) == (p3.y < p2.y);
        }
    } else if res4 == 0 {
        *ip = p4;
        if p4 == p1 || p4 == p2 {
            return true;
        } else if is_horizontal(p1, p2) {
            return (p4.x > p1.x) == (p4.x < p2.x);
        } else {
            return (p4.y > p1.y) == (p4.y < p2.y);
        }
    }
    if (res3 > 0) == (res4 > 0) {
        return false;
    }

    get_line_intersect_pt(p1, p2, p3, p4, ip)
}

fn get_intersection(rect_path: &[Point64], p: Point64, p2: Point64, loc: &mut Location, ip: &mut Point64) -> bool {
    let r = rect_path;
    match *loc {
        Location::Left => {
            if get_segment_intersection(p, p2, r[0], r[3], ip) {
                true
            } else if p.y < r[0].y && get_segment_intersection(p, p2, r[0], r[1], ip) {
                *loc = Location::Top;
                true
            } else if get_segment_intersection(p, p2, r[2], r[3], ip) {
                *loc = Location::Bottom;
                true
            } else {
                false
            }
        }
        Location::Top => {
            if get_segment_intersection(p, p2, r[0], r[1], ip) {
                true
            } else if p.x < r[0].x && get_segment_intersection(p, p2, r[0], r[3], ip) {
                *loc = Location::Left;
                true
            } else if get_segment_intersection(p, p2, r[1], r[2], ip) {
                *loc = Location::Right;
                true
            } else {
                false
            }
        }
        Location::Right => {
            if get_segment_intersection(p, p2, r[1], r[2], ip) {
                true
            } else if p.y < r[1].y && get_segment_intersection(p, p2, r[0], r[1], ip) {
                *loc = Location::Top;
                true
            } else if get_segment_intersection(p, p2, r[2], r[3], ip) {
                *loc = Location::Bottom;
                true
            } else {
                false
            }
        }
        Location::Bottom => {
            if get_segment_intersection(p, p2, r[2], r[3], ip) {
                true
            } else if p.x < r[3].x && get_segment_intersection(p, p2, r[0], r[3], ip) {
                *loc = Location::Left;
                true
            } else if get_segment_intersection(p, p2, r[1], r[2], ip) {
                *loc = Location::Right;
                true
            } else {
                false
            }
        }
        Location::Inside => {
            if get_segment_intersection(p, p2, r[0], r[3], ip) {
                *loc = Location::Left;
                true
            } else if get_segment_intersection(p, p2, r[0], r[1], ip) {
                *loc = Location::Top;
                true
            } else if get_segment_intersection(p, p2, r[1], r[2], ip) {
                *loc = Location::Right;
                true
            } else if get_segment_intersection(p, p2, r[2], r[3], ip) {
                *loc = Location::Bottom;
                true
            } else {
                false
            }
        }
    }
}

#[inline]
fn get_adjacent_location(loc: Location, is_clockwise: bool) -> Location {
    let delta = if is_clockwise { 1 } else { 3 };
    Location::from_index((loc as i32 + delta) % 4)
}

#[inline]
fn heading_clockwise(prev: Location, curr: Location) -> bool {
    (prev as i32 + 1) % 4 == curr as i32
}

#[inline]
fn are_opposites(prev: Location, curr: Location) -> bool {
    (prev as i32 - curr as i32).abs() == 2
}

fn is_clockwise(prev: Location, curr: Location, prev_pt: Point64, curr_pt: Point64, rect_mp: Point64) -> bool {
    if are_opposites(prev, curr) {
        cross_product_sign(prev_pt, rect_mp, curr_pt) < 0
    } else {
        heading_clockwise(prev, curr)
    }
}

fn get_edges_for_pt(pt: Point64, rec: &Rect64) -> u32 {
    let mut result = 0;
    if pt.x == rec.left {
        result = 1;
    } else if pt.x == rec.right {
        result = 4;
    }
    if pt.y == rec.top {
        result += 2;
    } else if pt.y == rec.bottom {
        result += 8;
    }
    result
}

fn is_heading_clockwise(pt1: Point64, pt2: Point64, edge_idx: i32) -> bool {
    match edge_idx {
        0 => pt2.y < pt1.y,
        1 => pt2.x > pt1.x,
        2 => pt2.y > pt1.y,
        _ => pt2.x < pt1.x,
    }
}

#[inline]
fn has_horz_overlap(left1: Point64, right1: Point64, left2: Point64, right2: Point64) -> bool {
    left1.x < right2.x && right1.x > left2.x
}

#[inline]
fn has_vert_overlap(top1: Point64, bottom1: Point64, top2: Point64, bottom2: Point64) -> bool {
    top1.y < bottom2.y && bottom1.y > top2.y
}

fn start_locs_are_clockwise(startlocs: &[Location]) -> bool {
    let mut result = 0;
    for i in 1..startlocs.len() {
        let d = startlocs[i] as i32 - startlocs[i - 1] as i32;
        match d {
            -1 => result -= 1,
            1 => result += 1,
            -3 => result += 1,
            3 => result -= 1,
            _ => {}
        }
    }
    result > 0
}

pub struct RectClip64 {
    rect: Rect64,
    rect_as_path: Path64,
    rect_mp: Point64,
    path_bounds: Rect64,
    ops: Vec<OutPt2>,
    results: Vec<Option<usize>>,
    edges: [Vec<Option<usize>>; 8],
    start_locs: Vec<Location>,
}

impl RectClip64 {
    pub fn new(rect: Rect64) -> RectClip64 {
        RectClip64 {
            rect,
            rect_as_path: rect.as_path(),
            rect_mp: rect.mid_point(),
            path_bounds: Rect64::default(),
            ops: Vec::new(),
            results: Vec::new(),
            edges: Default::default(),
            start_locs: Vec::new(),
        }
    }

    fn add(&mut self, pt: Point64, start_new: bool) -> usize {
        let curr_idx = self.results.len();
        if curr_idx == 0 || start_new {
            let result = self.ops.len();
            self.ops.push(OutPt2 { pt, owner_idx: 0, edge: None, next: result, prev: result });
            self.results.push(Some(result));
            result
        } else {
            let curr_idx = curr_idx - 1;
            let prev_op = self.results[curr_idx].unwrap();
            if self.ops[prev_op].pt == pt {
                return prev_op;
            }
            let result = self.ops.len();
            let prev_next = self.ops[prev_op].next;
            self.ops.push(OutPt2 { pt, owner_idx: curr_idx, edge: None, next: prev_next, prev: prev_op });
            self.ops[prev_next].prev = result;
            self.ops[prev_op].next = result;
            self.results[curr_idx] = Some(result);
            result
        }
    }

    fn add_corner(&mut self, prev: Location, curr: Location) {
        if heading_clockwise(prev, curr) {
            self.add(self.rect_as_path[prev as usize], false);
        } else {
            self.add(self.rect_as_path[curr as usize], false);
        }
    }

    fn add_corner_mut(&mut self, loc: &mut Location, is_clockwise: bool) {
        if is_clockwise {
            self.add(self.rect_as_path[*loc as usize], false);
            *loc = get_adjacent_location(*loc, true);
        } else {
            *loc = get_adjacent_location(*loc, false);
            self.add(self.rect_as_path[*loc as usize], false);
        }
    }

    fn get_next_location(&mut self, path: &[Point64], loc: &mut Location, i: &mut usize, high_i: usize) {
        let rect = self.rect;
        match *loc {
            Location::Left => {
                while *i <= high_i && path[*i].x <= rect.left {
                    *i += 1;
                }
                if *i > high_i {
                } else if path[*i].x >= rect.right {
                    *loc = Location::Right;
                } else if path[*i].y <= rect.top {
                    *loc = Location::Top;
                } else if path[*i].y >= rect.bottom {
                    *loc = Location::Bottom;
                } else {
                    *loc = Location::Inside;
                }
            }
            Location::Top => {
                while *i <= high_i && path[*i].y <= rect.top {
                    *i += 1;
                }
                if *i > high_i {
                } else if path[*i].y >= rect.bottom {
                    *loc = Location::Bottom;
                } else if path[*i].x <= rect.left {
                    *loc = Location::Left;
                } else if path[*i].x >= rect.right {
                    *loc = Location::Right;
                } else {
                    *loc = Location::Inside;
                }
            }
            Location::Right => {
                while *i <= high_i && path[*i].x >= rect.right {
                    *i += 1;
                }
                if *i > high_i {
                } else if path[*i].x <= rect.left {
                    *loc = Location::Left;
                } else if path[*i].y <= rect.top {
                    *loc = Location::Top;
                } else if path[*i].y >= rect.bottom {
                    *loc = Location::Bottom;
                } else {
                    *loc = Location::Inside;
                }
            }
            Location::Bottom => {
                while *i <= high_i && path[*i].y >= rect.bottom {
                    *i += 1;
                }
                if *i > high_i {
                } else if path[*i].y <= rect.top {
                    *loc = Location::Top;
                } else if path[*i].x <= rect.left {
                    *loc = Location::Left;
                } else if path[*i].x >= rect.right {
                    *loc = Location::Right;
                } else {
                    *loc = Location::Inside;
                }
            }
            Location::Inside => {
                while *i <= high_i {
                    let p = path[*i];
                    if p.x < rect.left {
                        *loc = Location::Left;
                    } else if p.x > rect.right {
                        *loc = Location::Right;
                    } else if p.y > rect.bottom {
                        *loc = Location::Bottom;
                    } else if p.y < rect.top {
                        *loc = Location::Top;
                    } else {
                        self.add(p, false);
                        *i += 1;
                        continue;
                    }
                    break;
                }
            }
        }
    }

    fn execute_internal(&mut self, path: &[Point64]) {
        if path.is_empty() {
            return;
        }

        let high_i = path.len() - 1;
        let mut prev = Location::Inside;
        let mut loc = Location::Inside;
        let mut crossing_loc = Location::Inside;
        let mut first_cross = Location::Inside;
        if !get_location(&self.rect, path[high_i], &mut loc) {
            let mut i = high_i;
            while i > 0 && !get_location(&self.rect, path[i - 1], &mut prev) {
                i -= 1;
            }
            if i == 0 {
                for &pt in path {
                    self.add(pt, false);
                }
                return;
            }
            if prev == Location::Inside {
                loc = Location::Inside;
            }
        }
        let starting_loc = loc;

        let mut i = 0;
        while i <= high_i {
            prev = loc;
            let crossing_prev = crossing_loc;

            self.get_next_location(path, &mut loc, &mut i, high_i);

            if i > high_i {
                break;
            }
            let mut ip = Point64::default();
            let mut ip2 = Point64::default();
            let prev_pt = if i != 0 { path[i - 1] } else { path[high_i] };

            crossing_loc = loc;
            if !get_intersection(&self.rect_as_path, path[i], prev_pt, &mut crossing_loc, &mut ip) {
                if crossing_prev == Location::Inside {
                    let is_clockw = is_clockwise(prev, loc, prev_pt, path[i], self.rect_mp);
                    loop {
                        self.start_locs.push(prev);
                        prev = get_adjacent_location(prev, is_clockw);
                        if prev == loc {
                            break;
                        }
                    }
                    crossing_loc = crossing_prev;
                } else if prev != Location::Inside && prev != loc {
                    let is_clockw = is_clockwise(prev, loc, prev_pt, path[i], self.rect_mp);
                    loop {
                        self.add_corner_mut(&mut prev, is_clockw);
                        if prev == loc {
                            break;
                        }
                    }
                }
                i += 1;
                continue;
            }

            if loc == Location::Inside {
                if first_cross == Location::Inside {
                    first_cross = crossing_loc;
                    self.start_locs.push(prev);
                } else if prev != crossing_loc {
                    let is_clockw = is_clockwise(prev, crossing_loc, prev_pt, path[i], self.rect_mp);
                    loop {
                        self.add_corner_mut(&mut prev, is_clockw);
                        if prev == crossing_loc {
                            break;
                        }
                    }
                }
            } else if prev != Location::Inside {
                loc = prev;
                get_intersection(&self.rect_as_path, prev_pt, path[i], &mut loc, &mut ip2);
                if crossing_prev != Location::Inside && crossing_prev != loc {
                    self.add_corner(crossing_prev, loc);
                }

                if first_cross == Location::Inside {
                    first_cross = loc;
                    self.start_locs.push(prev);
                }

                loc = crossing_loc;
                self.add(ip2, false);
                if ip == ip2 {
                    get_location(&self.rect, path[i], &mut loc);
                    self.add_corner(crossing_loc, loc);
                    crossing_loc = loc;
                    continue;
                }
            } else {
                loc = crossing_loc;
                if first_cross == Location::Inside {
                    first_cross = crossing_loc;
                }
            }

            self.add(ip, false);
        }

        if first_cross == Location::Inside {
            if starting_loc != Location::Inside
                && self.path_bounds.contains(&self.rect)
                && path1_contains_path2(path, &self.rect_as_path)
            {
                let is_clockwise_path = start_locs_are_clockwise(&self.start_locs);
                for j in 0..4 {
                    let k = if is_clockwise_path { j } else { 3 - j };
                    self.add(self.rect_as_path[k], false);
                    let r0 = self.results[0].unwrap();
                    self.add_to_edge(k * 2, r0);
                }
            }
        } else if loc != Location::Inside && (loc != first_cross || self.start_locs.len() > 2) {
            if !self.start_locs.is_empty() {
                prev = loc;
                let start_locs = std::mem::take(&mut self.start_locs);
                for &loc2 in &start_locs {
                    if prev == loc2 {
                        continue;
                    }
                    let cw = heading_clockwise(prev, loc2);
                    self.add_corner_mut(&mut prev, cw);
                    prev = loc2;
                }
                self.start_locs = start_locs;
                loc = prev;
            }
            if loc != first_cross {
                let cw = heading_clockwise(loc, first_cross);
                self.add_corner_mut(&mut loc, cw);
            }
        }
    }

    fn add_to_edge(&mut self, edge: usize, op: usize) {
        if self.ops[op].edge.is_some() {
            return;
        }
        self.ops[op].edge = Some(edge);
        self.edges[edge].push(Some(op));
    }

    fn uncouple_edge(&mut self, op: usize) {
        let Some(edge) = self.ops[op].edge else {
            return;
        };
        if let Some(slot) = self.edges[edge].iter_mut().find(|slot| **slot == Some(op)) {
            *slot = None;
        }
        self.ops[op].edge = None;
    }

    fn set_new_owner(&mut self, op: usize, new_idx: usize) {
        self.ops[op].owner_idx = new_idx;
        let mut op2 = self.ops[op].next;
        while op2 != op {
            self.ops[op2].owner_idx = new_idx;
            op2 = self.ops[op2].next;
        }
    }

    fn unlink_op(&mut self, op: usize) -> Option<usize> {
        let o = self.ops[op];
        if o.next == op {
            return None;
        }
        self.ops[o.prev].next = o.next;
        self.ops[o.next].prev = o.prev;
        Some(o.next)
    }

    fn unlink_op_back(&mut self, op: usize) -> Option<usize> {
        let o = self.ops[op];
        if o.next == op {
            return None;
        }
        self.ops[o.prev].next = o.next;
        self.ops[o.next].prev = o.prev;
        Some(o.prev)
    }

    fn check_edges(&mut self) {
        for i in 0..self.results.len() {
            let Some(mut op) = self.results[i] else {
                continue;
            };
            let mut op2 = Some(op);
            loop {
                let o2 = op2.unwrap();
                let o = self.ops[o2];
                if is_collinear(self.ops[o.prev].pt, o.pt, self.ops[o.next].pt) {
                    if o2 == op {
                        op2 = self.unlink_op_back(o2);
                        let Some(x) = op2 else {
                            break;
                        };
                        op = self.ops[x].prev;
                    } else {
                        op2 = self.unlink_op_back(o2);
                        if op2.is_none() {
                            break;
                        }
                    }
                } else {
                    op2 = Some(o.next);
                }
                if op2 == Some(op) {
                    break;
                }
            }

            if op2.is_none() {
                self.results[i] = None;
                continue;
            }
            self.results[i] = Some(op);

            let mut edge_set1 = get_edges_for_pt(self.ops[self.ops[op].prev].pt, &self.rect);
            let mut op2 = op;
            loop {
                let edge_set2 = get_edges_for_pt(self.ops[op2].pt, &self.rect);
                if edge_set2 != 0 && self.ops[op2].edge.is_none() {
                    let combined_set = edge_set1 & edge_set2;
                    for j in 0..4 {
                        if combined_set & (1 << j) != 0 {
                            if is_heading_clockwise(self.ops[self.ops[op2].prev].pt, self.ops[op2].pt, j) {
                                self.add_to_edge(j as usize * 2, op2);
                            } else {
                                self.add_to_edge(j as usize * 2 + 1, op2);
                            }
                        }
                    }
                }
                edge_set1 = edge_set2;
                op2 = self.ops[op2].next;
                if op2 == op {
                    break;
                }
            }
        }
    }

    fn tidy_edges(&mut self, idx: usize, cw_idx: usize, ccw_idx: usize) {
        if self.edges[ccw_idx].is_empty() {
            return;
        }
        let is_horz = idx == 1 || idx == 3;
        let cw_is_toward_larger = idx == 1 || idx == 2;
        let mut i = 0;
        let mut j = 0;

        while i < self.edges[cw_idx].len() {
            let p1 = self.edges[cw_idx][i];
            if p1.is_none_or(|p1| self.ops[p1].next == self.ops[p1].prev) {
                self.edges[cw_idx][i] = None;
                i += 1;
                j = 0;
                continue;
            }

            let j_lim = self.edges[ccw_idx].len();
            while j < j_lim && self.edges[ccw_idx][j].is_none_or(|c| self.ops[c].next == self.ops[c].prev) {
                j += 1;
            }

            if j == j_lim {
                i += 1;
                j = 0;
                continue;
            }

            let cwi = self.edges[cw_idx][i].unwrap();
            let ccwj = self.edges[ccw_idx][j].unwrap();
            let (p1, p1a, p2, p2a) = if cw_is_toward_larger {
                (self.ops[cwi].prev, cwi, ccwj, self.ops[ccwj].prev)
            } else {
                (cwi, self.ops[cwi].prev, self.ops[ccwj].prev, ccwj)
            };

            let (q1, q1a, q2, q2a) = (self.ops[p1].pt, self.ops[p1a].pt, self.ops[p2].pt, self.ops[p2a].pt);
            if (is_horz && !has_horz_overlap(q1, q1a, q2, q2a)) || (!is_horz && !has_vert_overlap(q1, q1a, q2, q2a)) {
                j += 1;
                continue;
            }

            let is_rejoining = self.ops[cwi].owner_idx != self.ops[ccwj].owner_idx;

            if is_rejoining {
                let owner = self.ops[p2].owner_idx;
                self.results[owner] = None;
                let new_owner = self.ops[p1].owner_idx;
                self.set_new_owner(p2, new_owner);
            }

            if cw_is_toward_larger {
                self.ops[p1].next = p2;
                self.ops[p2].prev = p1;
                self.ops[p1a].prev = p2a;
                self.ops[p2a].next = p1a;
            } else {
                self.ops[p1].prev = p2;
                self.ops[p2].next = p1;
                self.ops[p1a].next = p2a;
                self.ops[p2a].prev = p1a;
            }

            if !is_rejoining {
                let new_idx = self.results.len();
                self.results.push(Some(p1a));
                self.set_new_owner(p1a, new_idx);
            }

            let (op, op2) = if cw_is_toward_larger { (p2, p1a) } else { (p1, p2a) };
            let op_owner = self.ops[op].owner_idx;
            let op2_owner = self.ops[op2].owner_idx;
            self.results[op_owner] = Some(op);
            self.results[op2_owner] = Some(op2);

            let (op_is_larger, op2_is_larger) = if is_horz {
                (
                    self.ops[op].pt.x > self.ops[self.ops[op].prev].pt.x,
                    self.ops[op2].pt.x > self.ops[self.ops[op2].prev].pt.x,
                )
            } else {
                (
                    self.ops[op].pt.y > self.ops[self.ops[op].prev].pt.y,
                    self.ops[op2].pt.y > self.ops[self.ops[op2].prev].pt.y,
                )
            };

            let o = self.ops[op];
            let o2 = self.ops[op2];
            if o.next == o.prev || o.pt == self.ops[o.prev].pt {
                if op2_is_larger == cw_is_toward_larger {
                    self.edges[cw_idx][i] = Some(op2);
                    self.edges[ccw_idx][j] = None;
                    j += 1;
                } else {
                    self.edges[ccw_idx][j] = Some(op2);
                    self.edges[cw_idx][i] = None;
                    i += 1;
                }
            } else if o2.next == o2.prev || o2.pt == self.ops[o2.prev].pt {
                if op_is_larger == cw_is_toward_larger {
                    self.edges[cw_idx][i] = Some(op);
                    self.edges[ccw_idx][j] = None;
                    j += 1;
                } else {
                    self.edges[ccw_idx][j] = Some(op);
                    self.edges[cw_idx][i] = None;
                    i += 1;
                }
            } else if op_is_larger == op2_is_larger {
                if op_is_larger == cw_is_toward_larger {
                    self.edges[cw_idx][i] = Some(op);
                    self.uncouple_edge(op2);
                    self.add_to_edge(cw_idx, op2);
                    self.edges[ccw_idx][j] = None;
                    j += 1;
                } else {
                    self.edges[cw_idx][i] = None;
                    i += 1;
                    self.edges[ccw_idx][j] = Some(op2);
                    self.uncouple_edge(op);
                    self.add_to_edge(ccw_idx, op);
                    j = 0;
                }
            } else {
                if op_is_larger == cw_is_toward_larger {
                    self.edges[cw_idx][i] = Some(op);
                } else {
                    self.edges[ccw_idx][j] = Some(op);
                }
                if op2_is_larger == cw_is_toward_larger {
                    self.edges[cw_idx][i] = Some(op2);
                } else {
                    self.edges[ccw_idx][j] = Some(op2);
                }
            }
        }
    }

    fn get_path(&mut self, op: &mut Option<usize>) -> Path64 {
        let Some(mut o) = *op else {
            return Path64::new();
        };
        if self.ops[o].next == self.ops[o].prev {
            return Path64::new();
        }

        let mut op2 = Some(self.ops[o].next);
        while let Some(x) = op2 {
            if x == o {
                break;
            }
            let ox = self.ops[x];
            if is_collinear(self.ops[ox.prev].pt, ox.pt, self.ops[ox.next].pt) {
                o = ox.prev;
                op2 = self.unlink_op(x);
            } else {
                op2 = Some(ox.next);
            }
        }
        *op = op2;
        let Some(o) = op2 else {
            return Path64::new();
        };

        let mut result = Path64::new();
        result.push(self.ops[o].pt);
        let mut op2 = self.ops[o].next;
        while op2 != o {
            result.push(self.ops[op2].pt);
            op2 = self.ops[op2].next;
        }
        result
    }

    fn reset(&mut self) {
        self.ops.clear();
        self.results.clear();
        for edge in &mut self.edges {
            edge.clear();
        }
        self.start_locs.clear();
    }

    pub fn execute(&mut self, paths: &[Path64]) -> Paths64 {
        let mut result = Paths64::new();
        if self.rect.is_empty() {
            return result;
        }

        for path in paths {
            if path.len() < 3 {
                continue;
            }
            self.path_bounds = get_bounds(path);
            if !self.rect.intersects(&self.path_bounds) {
                continue;
            } else if self.rect.contains(&self.path_bounds) {
                result.push(path.clone());
                continue;
            }

            self.execute_internal(path);
            self.check_edges();
            for i in 0..4 {
                self.tidy_edges(i, i * 2, i * 2 + 1);
            }

            for k in 0..self.results.len() {
                let mut op = self.results[k];
                let tmp = self.get_path(&mut op);
                self.results[k] = op;
                if !tmp.is_empty() {
                    result.push(tmp);
                }
            }

            self.reset();
        }
        result
    }
}
