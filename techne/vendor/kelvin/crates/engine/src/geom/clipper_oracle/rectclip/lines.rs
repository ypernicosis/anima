// Port of KiCad 10.0.8 thirdparty/clipper2/Clipper2Lib/src/clipper.rectclip.cpp (RectClipLines64).
// Clipper2 is copyright Angus Johnson 2010-2025 and is under the Boost Software License 1.0 (https://www.boost.org/LICENSE_1_0.txt).

use super::*;

pub struct RectClipLines64 {
    inner: RectClip64,
}

impl RectClipLines64 {
    pub fn new(rect: Rect64) -> RectClipLines64 {
        RectClipLines64 { inner: RectClip64::new(rect) }
    }

    pub fn execute(&mut self, paths: &[Path64]) -> Paths64 {
        let mut result = Paths64::new();
        if self.inner.rect.is_empty() {
            return result;
        }

        for path in paths {
            let pathrec = get_bounds(path);
            if !self.inner.rect.intersects(&pathrec) {
                continue;
            }

            self.execute_internal(path);

            for k in 0..self.inner.results.len() {
                let mut op = self.inner.results[k];
                let tmp = self.get_path(&mut op);
                self.inner.results[k] = op;
                if !tmp.is_empty() {
                    result.push(tmp);
                }
            }
            self.inner.results.clear();
            self.inner.ops.clear();
            self.inner.start_locs.clear();
        }
        result
    }

    fn execute_internal(&mut self, path: &[Point64]) {
        let rc = &mut self.inner;
        if rc.rect.is_empty() || path.len() < 2 {
            return;
        }

        rc.results.clear();
        rc.ops.clear();
        rc.start_locs.clear();

        let mut i = 1;
        let high_i = path.len() - 1;

        let mut prev = Location::Inside;
        let mut loc = Location::Inside;
        if !get_location(&rc.rect, path[0], &mut loc) {
            while i <= high_i && !get_location(&rc.rect, path[i], &mut prev) {
                i += 1;
            }
            if i > high_i {
                for &pt in path {
                    rc.add(pt, false);
                }
                return;
            }
            if prev == Location::Inside {
                loc = Location::Inside;
            }
            i = 1;
        }
        if loc == Location::Inside {
            rc.add(path[0], false);
        }

        while i <= high_i {
            prev = loc;
            rc.get_next_location(path, &mut loc, &mut i, high_i);
            if i > high_i {
                break;
            }
            let mut ip = Point64::default();
            let mut ip2 = Point64::default();
            let prev_pt = path[i - 1];

            let mut crossing_loc = loc;
            if !get_intersection(&rc.rect_as_path, path[i], prev_pt, &mut crossing_loc, &mut ip) {
                i += 1;
                continue;
            }

            if loc == Location::Inside {
                rc.add(ip, true);
            } else if prev != Location::Inside {
                crossing_loc = prev;
                get_intersection(&rc.rect_as_path, prev_pt, path[i], &mut crossing_loc, &mut ip2);
                rc.add(ip2, true);
                rc.add(ip, false);
            } else {
                rc.add(ip, false);
            }
        }
    }

    fn get_path(&mut self, op: &mut Option<usize>) -> Path64 {
        let mut result = Path64::new();
        let Some(o) = *op else {
            return result;
        };
        let ops = &self.inner.ops;
        if o == ops[o].next {
            return result;
        }
        let o = ops[o].next;
        *op = Some(o);
        result.push(ops[o].pt);
        let mut op2 = ops[o].next;
        while op2 != o {
            result.push(ops[op2].pt);
            op2 = ops[op2].next;
        }
        result
    }
}
