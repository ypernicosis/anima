// Port of KiCad 10.0.8 pcbnew/router/pns_line.cpp (LINE::Walkaround and restoreUntouchedArcs).

use crate::geom::seg::Seg;
use crate::geom::shape_line_chain::ShapeLineChain;

use super::super::pns_utils::hull_intersection;
use super::Line;
use crate::geom::V2;

#[derive(Clone, Copy, PartialEq, Eq)]
enum VertexType {
    Inside,
    Outside,
    OnEdge,
}

struct Vertex {
    vtype: VertexType,
    is_hull: bool,
    pos: V2,
    neighbours: Vec<usize>,
    indexp: i32,
    indexh: i32,
    visited: bool,
}

fn are_neighbours(x: i32, y: i32, max: i32) -> bool {
    if x > 0 && x - 1 == y {
        return true;
    }
    if x < max - 1 && x + 1 == y {
        return true;
    }
    false
}

impl Line {
    pub(super) fn restore_untouched_arcs(&self, path: &mut ShapeLineChain, original: &ShapeLineChain) {
        if original.arc_count() == 0 {
            return;
        }
        let orig_count = original.point_count();
        let path_count = path.point_count();

        let mut head = 0;
        while head < orig_count && head < path_count && original.cpoint(head) == path.cpoint(head) {
            head += 1;
        }

        let mut tail = 0;
        while tail < orig_count - head
            && tail < path_count - head
            && original.cpoint(orig_count - 1 - tail) == path.cpoint(path_count - 1 - tail)
        {
            tail += 1;
        }

        if head == 0 && tail == 0 {
            return;
        }

        let mut rebuilt = ShapeLineChain::new();
        if head > 0 {
            rebuilt = original.slice(0, head - 1);
        }
        if head + tail < path_count {
            rebuilt.append_chain(&path.slice((head - 1).max(0), path_count - tail - 1));
        }
        if tail > 0 {
            rebuilt.append_chain(&original.slice(orig_count - tail, orig_count - 1));
        }
        *path = rebuilt;
    }

    pub fn walkaround(&self, obstacle: &ShapeLineChain, path: &mut ShapeLineChain, cw: bool) -> bool {
        let line = &self.line;
        if line.segment_count() < 1 {
            return false;
        }

        let p_first = line.cpoint(0);
        let in_first = obstacle.point_inside(p_first, 0, false) && !obstacle.point_on_edge(p_first, 0);
        if in_first {
            return false;
        }

        let mut ips = Vec::new();
        hull_intersection(obstacle, line, &mut ips);

        let mut pnew = line.clone();
        let mut hnew = obstacle.clone();
        let mut vts: Vec<Vertex> = Vec::new();

        let find_vertex = |vts: &[Vertex], pos: V2| vts.iter().position(|v| v.pos == pos);

        if let Some(isect) = pnew.self_intersecting() {
            if isect.p != pnew.clast_point() {
                pnew.split_at(isect.p, false);
            }
        }

        for ip in &ips {
            if pnew.find(ip.p, 1) < 0 {
                pnew.split_at(ip.p, false);
            }
            if hnew.find(ip.p, 1) < 0 {
                hnew.split_at(ip.p, false);
            }
        }

        for i in 0..pnew.point_count() {
            let p = pnew.cpoint(i);
            if !hnew.point_on_edge(p, 0) {
                continue;
            }
            if hnew.find(p, 0) < 0 {
                hnew.split_at(p, false);
            }
        }

        if !cw {
            hnew = hnew.reverse();
        }

        for i in 0..pnew.point_count() {
            let p = pnew.cpoint(i);
            let on_edge = hnew.point_on_edge(p, 0);
            let inside = hnew.point_inside(p, 0, false);
            let vtype = if inside && !on_edge {
                VertexType::Inside
            } else if on_edge {
                VertexType::OnEdge
            } else {
                VertexType::Outside
            };
            vts.push(Vertex { vtype, is_hull: false, pos: p, neighbours: Vec::new(), indexp: i, indexh: -1, visited: false });
        }

        for i in 0..(pnew.point_count() - 1).max(0) as usize {
            vts[i].neighbours.push(i + 1);
        }
        for i in 1..pnew.point_count().max(1) as usize {
            vts[i].neighbours.push(i - 1);
        }

        for i in 0..hnew.point_count() {
            let hp = hnew.cpoint(i);
            match find_vertex(&vts, hp) {
                Some(vn) => {
                    vts[vn].is_hull = true;
                    vts[vn].indexh = i;
                }
                None => vts.push(Vertex {
                    vtype: VertexType::OnEdge,
                    is_hull: true,
                    pos: hp,
                    neighbours: Vec::new(),
                    indexp: -1,
                    indexh: i,
                    visited: false,
                }),
            }
        }

        for i in 0..hnew.point_count() {
            let vc = find_vertex(&vts, hnew.cpoint(i));
            let vnext = find_vertex(&vts, hnew.cpoint(i + 1));
            if let (Some(vc), Some(vnext)) = (vc, vnext) {
                vts[vc].neighbours.push(vnext);
            }
        }

        let last = self.clast_point();
        let in_last = obstacle.point_inside(last, 0, false) && !obstacle.point_on_edge(last, 0);
        let mut append_v = true;
        let mut last_dst = i64::MAX;

        let mut v = 0usize;
        let mut v_prev: Option<usize> = None;
        let mut out = ShapeLineChain::new();
        let mut iter_limit = 1000;
        let pcount = pnew.point_count();
        let hcount = hnew.point_count();

        while vts[v].indexp != pcount - 1 {
            iter_limit -= 1;
            if iter_limit == 0 {
                return false;
            }
            if vts[v].visited {
                break;
            }

            out.append(vts[v].pos, false);
            let mut v_next: Option<usize> = None;
            let neighbours = vts[v].neighbours.clone();

            if vts[v].vtype == VertexType::Outside {
                out.append(vts[v].pos, false);
                let mut v_next_fallback: Option<usize> = None;
                for &vn in &neighbours {
                    if are_neighbours(vts[vn].indexp, vts[v].indexp, pcount) && vts[vn].vtype != VertexType::Inside {
                        if !vts[vn].visited {
                            v_next = Some(vn);
                            break;
                        } else if Some(vn) != v_prev {
                            v_next_fallback = Some(vn);
                        }
                    }
                }
                if v_next.is_none() {
                    v_next = v_next_fallback;
                }
                if v_next.is_none() {
                    return false;
                }
            } else if vts[v].vtype == VertexType::OnEdge {
                for &vn in &neighbours {
                    if vts[vn].vtype == VertexType::Outside && !vts[vn].visited {
                        v_next = Some(vn);
                        break;
                    }
                }

                if v_next.is_none() {
                    for &vn in &neighbours {
                        if vts[vn].vtype == VertexType::OnEdge
                            && !vts[vn].is_hull
                            && are_neighbours(vts[vn].indexp, vts[v].indexp, pcount)
                            && vts[vn].indexh == (vts[v].indexh + 1) % hcount
                        {
                            v_next = Some(vn);
                            break;
                        }
                    }
                }

                if v_next.is_none() {
                    for &vn in &neighbours {
                        if vts[vn].vtype == VertexType::OnEdge && vts[vn].indexh == (vts[v].indexh + 1) % hcount {
                            v_next = Some(vn);
                            break;
                        }
                    }

                    if v_next.is_some() {
                        for vt in vts.iter_mut() {
                            if vt.is_hull {
                                vt.visited = false;
                            }
                        }
                    }

                    if let (true, Some(vn)) = (in_last, v_next) {
                        let d = (vts[vn].pos - last).squared_euclidean_norm();
                        if d < last_dst {
                            last_dst = d;
                        } else {
                            let proj = Seg::new(vts[v].pos, vts[vn].pos).nearest_point(last);
                            out.append(proj, false);
                            append_v = false;
                            break;
                        }
                    }
                }
            }

            vts[v].visited = true;
            v_prev = Some(v);
            match v_next {
                Some(n) => v = n,
                None => return false,
            }
        }

        if append_v {
            out.append(vts[v].pos, false);
        }

        out.simplify2(false);
        self.restore_untouched_arcs(&mut out, &pnew);
        *path = out;
        true
    }
}
