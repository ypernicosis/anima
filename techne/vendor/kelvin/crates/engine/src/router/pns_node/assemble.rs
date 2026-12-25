// Port of KiCad 10.0.8 pcbnew/router/pns_node.cpp (followLine, AssembleLine and line lookups).

use crate::geom::V2;

use super::super::pns_item::{ItemId, ItemRef, ARC_T, SEGMENT_T};
use super::super::pns_joint::Joint;
use super::super::pns_line::Line;
use super::super::pns_link_holder::LinkHolder;
use super::{NodeId, World};

const MAX_VERTS: usize = 1024 * 16;

thread_local! {
    static SCAN: std::cell::Cell<Option<LineScan>> = const { std::cell::Cell::new(None) };
}

impl LineScan {
    fn take() -> LineScan {
        SCAN.with(|slot| slot.take()).unwrap_or_else(|| LineScan {
            corners: vec![V2::ZERO; MAX_VERTS + 1],
            segments: vec![None; MAX_VERTS + 1],
            arc_reversed: vec![false; MAX_VERTS + 1],
        })
    }

    fn give_back(self) {
        SCAN.with(|slot| slot.set(Some(self)));
    }
}

struct LineScan {
    corners: Vec<V2>,
    segments: Vec<Option<ItemId>>,
    arc_reversed: Vec<bool>,
}

struct FollowOptions {
    stop_at_locked_joints: bool,
    follow_locked_segments: bool,
    allow_segment_size_mismatch: bool,
}

impl World<'_> {
    fn follow_line(
        &self,
        node: NodeId,
        start: ItemId,
        scan_direction: bool,
        pos: &mut i32,
        limit: i32,
        scan: &mut LineScan,
        guard_hit: &mut bool,
        opts: &FollowOptions,
    ) {
        let mut current = start;
        let mut prev_reversed = false;
        let guard = self.item(current).anchor(scan_direction as i32);
        let start_width = self.item(current).width();

        let mut count = 0;
        loop {
            let cur = self.item(current);
            let p = cur.anchor((scan_direction ^ prev_reversed) as i32);
            let Some(jt) = self.find_joint_for(node, p, &cur) else { break };

            let idx = *pos as usize;
            scan.corners[idx] = jt.pos();
            scan.segments[idx] = Some(current);
            scan.arc_reversed[idx] = false;

            if cur.kind() == ARC_T
                && ((scan_direction && jt.pos() == cur.anchor(0)) || (!scan_direction && jt.pos() == cur.anchor(1)))
            {
                scan.arc_reversed[idx] = true;
            }

            *pos += if scan_direction { 1 } else { -1 };

            if count != 0 && guard == p {
                if *pos >= 0 && *pos < limit {
                    scan.segments[*pos as usize] = None;
                }
                *guard_hit = true;
                break;
            }

            let locked = opts.stop_at_locked_joints && jt.is_locked();
            if locked || *pos < 0 || *pos == limit {
                break;
            }

            let Some(next) = jt.next_segment(self, cur, opts.follow_locked_segments) else { break };
            if !opts.allow_segment_size_mismatch && self.item(next).width() != start_width {
                break;
            }
            current = next;
            prev_reversed = jt.pos() == self.item(current).anchor(scan_direction as i32);
            count += 1;
        }
    }

    pub fn assemble_line(&self, node: NodeId, seg: ItemId) -> Line {
        self.assemble_line_ex(node, seg, None, false, false, true)
    }

    pub fn assemble_line_ex(
        &self,
        node: NodeId,
        seg: ItemId,
        origin_segment_index: Option<&mut i32>,
        stop_at_locked_joints: bool,
        follow_locked_segments: bool,
        allow_segment_size_mismatch: bool,
    ) -> Line {
        let mut scan = LineScan::take();
        let opts = FollowOptions { stop_at_locked_joints, follow_locked_segments, allow_segment_size_mismatch };
        let mut pl = Line::default();
        let mut guard_hit = false;
        let mut i_start = (MAX_VERTS / 2) as i32;
        let mut i_end = i_start + 1;

        let s = self.item(seg);
        pl.set_width(s.width());
        pl.base.layers = s.layers();
        pl.base.net = s.net();
        pl.base.set_parent(None);
        pl.base.source_item = s.base().source_item;

        self.follow_line(node, seg, false, &mut i_start, MAX_VERTS as i32, &mut scan, &mut guard_hit, &opts);
        if !guard_hit {
            self.follow_line(node, seg, true, &mut i_end, MAX_VERTS as i32, &mut scan, &mut guard_hit, &opts);
        }

        let mut prev_seg: Option<ItemId> = None;
        let mut origin_set = false;
        let mut origin = origin_segment_index;

        for i in (i_start + 1) as usize..i_end as usize {
            let p = scan.corners[i];
            let li = scan.segments[i];

            if !li.is_some_and(|li| self.item(li).kind() == ARC_T) {
                pl.line.append(p, false);
            }

            if let Some(li) = li.filter(|li| prev_seg != Some(*li)) {
                let item = self.item(li);
                if let Some(arc) = item.as_arc() {
                    let sa = &arc.arc;
                    pl.line.append_arc(&if scan.arc_reversed[i] { sa.reversed() } else { sa.clone() });
                }
                pl.link(li);
                if li == seg && !origin_set {
                    if let Some(o) = origin.as_deref_mut() {
                        *o = pl.line.point_count() - 1;
                        origin_set = true;
                    }
                }
            }
            prev_seg = li;
        }

        scan.give_back();
        pl.line.remove_duplicate_points();

        if let Some(o) = origin {
            if *o >= pl.segment_count() {
                *o = pl.segment_count() - 1;
            }
        }
        pl
    }

    pub fn find_line_ends(&self, node: NodeId, line: &Line) -> (Joint, Joint) {
        let line_ref = ItemRef::from(line);
        let a = self.find_joint_for(node, line.cpoint(0), &line_ref).expect("line start has no joint").clone();
        let b = self.find_joint_for(node, line.clast_point(), &line_ref).expect("line end has no joint").clone();
        (a, b)
    }

    pub fn find_lines_between_joints(&self, node: NodeId, a: &Joint, b: &Joint, lines: &mut Vec<Line>) -> i32 {
        for id in a.link_list() {
            let kind = self.item(*id).kind();
            if kind == SEGMENT_T || kind == ARC_T {
                let mut line = self.assemble_line(node, *id);
                if !line.base.layers.overlaps(&b.layers) {
                    continue;
                }
                let (_j_start, _j_end) = self.find_line_ends(node, &line);
                let mut id_start = line.line.find(a.pos(), 0);
                let mut id_end = line.line.find(b.pos(), 0);
                if id_end < id_start {
                    std::mem::swap(&mut id_end, &mut id_start);
                }
                if id_start >= 0 && id_end >= 0 {
                    line.clip_vertex_range(id_start, id_end);
                    lines.push(line);
                }
            }
        }
        0
    }
}
