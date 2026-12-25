use super::engine::*;

impl Clipper64<'_> {
    #[inline]
    pub(super) fn edge_x(&self, e: u32, y: i64) -> i64 {
        let a = &self.ae[e as usize];
        if a.top.y == a.bot.y { a.curr_x } else { top_x(a, y) }
    }

    #[inline]
    pub(super) fn schedule_pair(&mut self, e1: u32, e2: u32, y_now: i64) {
        let a1 = &self.ae[e1 as usize];
        let a2 = &self.ae[e2 as usize];
        if self.wide || a1.top.y == a1.bot.y || a2.top.y == a2.bot.y {
            return;
        }
        if a1.bot.x.max(a1.top.x) <= a2.bot.x.min(a2.top.x) {
            return;
        }
        let y_lo = a1.top.y.max(a2.top.y);
        if y_lo >= y_now {
            return;
        }
        if a1.bot.x == a2.bot.x && a1.bot.y == a2.bot.y && a1.dx >= a2.dx {
            if top_x(a1, y_lo) <= top_x(a2, y_lo) {
                return;
            }
            self.cross_heap.push(CrossEvent { y_wake: y_lo, e1, e2, gen1: a1.epoch, gen2: a2.epoch }, |ev| ev.y_wake);
            return;
        }
        let f1_now = a1.bot.x as f64 + a1.dx * (y_now - a1.bot.y) as f64;
        let f2_now = a2.bot.x as f64 + a2.dx * (y_now - a2.bot.y) as f64;
        let f1_lo = a1.bot.x as f64 + a1.dx * (y_lo - a1.bot.y) as f64;
        let f2_lo = a2.bot.x as f64 + a2.dx * (y_lo - a2.bot.y) as f64;
        let g_now = f1_now - f2_now;
        let g_lo = f1_lo - f2_lo;
        let scale = (f1_now.abs() + f2_now.abs()).max(f1_lo.abs() + f2_lo.abs());
        let eps = 1e-6 + 1e-11 * scale;

        if g_now < -eps && g_lo < -eps {
            if g_lo < -1.5 || top_x(a1, y_lo) <= top_x(a2, y_lo) {
                return;
            }
            self.cross_heap.push(CrossEvent { y_wake: y_lo, e1, e2, gen1: a1.epoch, gen2: a2.epoch }, |ev| ev.y_wake);
            return;
        }

        let ddx = a1.dx - a2.dx;
        if g_now <= eps && ddx >= 0.0 {
            if ddx > 0.0 {
                let y_m1 = y_now - 1;
                if g_now - ddx < -eps && g_lo < -eps {
                    if (g_lo < -1.5 || top_x(a1, y_lo) <= top_x(a2, y_lo)) && top_x(a1, y_m1) <= top_x(a2, y_m1) {
                        return;
                    }
                }
            } else if g_now < -eps {
                if g_lo < -1.5 || top_x(a1, y_lo) <= top_x(a2, y_lo) {
                    return;
                }
                self.cross_heap.push(CrossEvent { y_wake: y_lo, e1, e2, gen1: a1.epoch, gen2: a2.epoch }, |ev| ev.y_wake);
                return;
            } else if a1.dx == a2.dx && a1.bot == a2.bot && a1.top == a2.top {
                return;
            }
        }

        let y_wake = if g_now >= -eps {
            y_now - 1
        } else if ddx < 0.0 {
            let dy = (-eps - g_now) / ddx;
            let y_est = (y_now as f64 + dy).ceil() as i64;
            y_est.clamp(y_lo, y_now - 1)
        } else {
            y_lo
        };
        self.cross_heap.push(CrossEvent { y_wake, e1, e2, gen1: a1.epoch, gen2: a2.epoch }, |ev| ev.y_wake);
    }

    #[inline]
    pub(super) fn push_top_event(&mut self, e: u32) {
        let a = &self.ae[e as usize];
        self.top_heap.push(TopEvent { top_y: a.top.y, edge: e }, |ev| ev.top_y);
    }
}
