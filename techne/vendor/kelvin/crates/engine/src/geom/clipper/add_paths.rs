// Port of KiCad 10.0.8 thirdparty/clipper2/Clipper2Lib/src/clipper.engine.cpp (ClipperBase::AddLocMin and AddPaths_).
// Clipper2 is copyright Angus Johnson 2010-2026 and is under the Boost Software License 1.0 (https://www.boost.org/LICENSE_1_0.txt).

use super::core::{Path64, Point64};
use super::engine::*;

const KINETIC_LIMIT: u64 = 1 << 31;

impl Clipper64<'_> {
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
        self.wide |= paths.iter().flatten().any(|p| p.x.unsigned_abs() > KINETIC_LIMIT || p.y.unsigned_abs() > KINETIC_LIMIT);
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
}
