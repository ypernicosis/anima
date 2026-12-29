//! Painted picture windows after the great German workshops of the nineteenth century.
//!
//! Their glaziers worked from a *cartoon*, a full-size drawing of the scene in light and shadow.
//! Here a cartoon says for every dot how much light falls on it, which pane it belongs to, which
//! way it faces and how far off it is. [`Cartoon::leaded`] then does what the workshop did: cuts
//! the panes, with extra leads hidden in the dark of the folds; lays brown-black paint over the
//! glass, stippled, with contours drawn by brush and lights scraped out; fires silver stain into
//! it; and joins all of it with lead and iron bars.

use crate::field::par_rows;
use crate::mural::{Dot, Page};
use crate::sketch::distance;

type V = [f32; 3];

/// One dot of the drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    /// Light on it, 0 to about 1.
    pub light: f32,
    /// How open it lies, 0 in the deepest fold, 1 on top.
    pub open: f32,
    /// Its own colour over that of the glass: lips, hair, grain of wood. White leaves the glass.
    pub tint: V,
    /// The way it faces: right, up, towards us.
    pub face: V,
    /// Distance from us, metres of the scene.
    pub depth: f32,
    /// Which pane, 0 for none: stone round the window.
    pub pane: u16,
    /// Where on the cloth it lies, metres: across and along. For woven patterns.
    pub on: [f32; 2],
}

/// A kind of glass and how it is worked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glass {
    /// Colour of the light that comes through.
    pub hue: V,
    /// Colour it runs into, streaks and pane by pane.
    pub other: V,
    /// How large panes are cut, metres; 0 leaves them whole.
    pub cut: f32,
    /// Width up to which gaps are closed, metres: nobody leads between fingers.
    pub close: f32,
    /// How much paint: 0 bare glass, 1 heavy shadows.
    pub paint: f32,
    /// A woven pattern in silver stain, and the size of its repeat, metres.
    pub weave: Option<(V, f32)>,
}

impl Default for Glass {
    fn default() -> Self {
        Self { hue: [0.9; 3], other: [0.9; 3], cut: 0.2, close: 0.0, paint: 1.0, weave: None }
    }
}

/// The drawing for a window.
#[derive(Debug, Clone)]
pub struct Cartoon {
    /// Dots across and down, two for every texel of the window.
    pub size: [usize; 2],
    /// Row by row from the top.
    pub marks: Vec<Mark>,
    /// The glass for each number of pane.
    pub glass: Vec<Glass>,
    /// Metres to the dot.
    pub step: f32,
    /// Heights of the iron bars over the sill, metres.
    pub bars: Vec<f32>,
    /// Width of the leads, metres.
    pub lead: f32,
}

fn hash(x: i32, y: i32, s: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ s.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) & 0xff_ffff) as f32 / 16_777_215.0
}

fn noise(x: f32, y: f32, s: u32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let f = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (f(x - i), f(y - j));
    let (i, j) = (i as i32, j as i32);
    let m = |a: f32, b: f32, t: f32| a + (b - a) * t;
    m(m(hash(i, j, s), hash(i + 1, j, s), u), m(hash(i, j + 1, s), hash(i + 1, j + 1, s), u), v)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Rounds off the borders between numbers: every dot takes the number most common round it.
fn round_off(ids: &mut [u32], w: usize, h: usize, r: i32, times: usize) {
    for _ in 0..times {
        let old = ids.to_vec();
        par_rows(ids, w, |y, row| {
            for (x, id) in row.iter_mut().enumerate() {
                let own = old[y * w + x];
                // inside a pane there is nothing to do
                let mut seen: [(u32, u32); 6] = [(own, 1), (0, 0), (0, 0), (0, 0), (0, 0), (0, 0)];
                let mut kinds = 1;
                for dy in -r..=r {
                    for dx in -r..=r {
                        if dx * dx + dy * dy > r * r + 1 {
                            continue;
                        }
                        let (i, j) = ((x as i32 + dx).clamp(0, w as i32 - 1), (y as i32 + dy).clamp(0, h as i32 - 1));
                        let o = old[j as usize * w + i as usize];
                        if let Some(s) = seen[..kinds].iter_mut().find(|s| s.0 == o) {
                            s.1 += 1;
                        } else if kinds < 6 {
                            seen[kinds] = (o, 1);
                            kinds += 1;
                        }
                    }
                }
                if kinds > 1 {
                    *id = seen[..kinds].iter().max_by_key(|s| s.1).map_or(own, |s| s.0);
                }
            }
        });
    }
}

/// Numbers connected areas of equal value; gives each its number and size.
fn areas(ids: &[u32], w: usize, h: usize) -> (Vec<u32>, Vec<usize>) {
    let mut out = vec![u32::MAX; ids.len()];
    let mut size = Vec::new();
    let mut todo = Vec::new();
    for q in 0..ids.len() {
        if out[q] != u32::MAX {
            continue;
        }
        let n = size.len() as u32;
        size.push(0);
        out[q] = n;
        todo.push(q);
        while let Some(q) = todo.pop() {
            size[n as usize] += 1;
            let (x, y) = (q % w, q / w);
            let mut go = |o: usize| {
                if out[o] == u32::MAX && ids[o] == ids[q] {
                    out[o] = n;
                    todo.push(o);
                }
            };
            if x > 0 {
                go(q - 1)
            }
            if x + 1 < w {
                go(q + 1)
            }
            if y > 0 {
                go(q - w)
            }
            if y + 1 < h {
                go(q + w)
            }
        }
    }
    (out, size)
}

/// Gives areas smaller than `least` dots to the neighbour they share the longest border with.
fn tidy(ids: &mut [u32], w: usize, h: usize, least: usize) {
    for _ in 0..3 {
        let (area, size) = areas(ids, w, h);
        let mut next: Vec<std::collections::HashMap<u32, u32>> = vec![Default::default(); size.len()];
        for y in 0..h {
            for x in 0..w {
                let q = y * w + x;
                for o in [if x + 1 < w { q + 1 } else { q }, if y + 1 < h { q + w } else { q }] {
                    if ids[q] != ids[o] {
                        let (a, b) = (area[q] as usize, area[o] as usize);
                        if size[a] < least {
                            *next[a].entry(ids[o]).or_default() += 1;
                        }
                        if size[b] < least {
                            *next[b].entry(ids[q]).or_default() += 1;
                        }
                    }
                }
            }
        }
        let new: Vec<Option<u32>> = next.iter().map(|n| n.iter().max_by_key(|e| (e.1, e.0)).map(|e| *e.0)).collect();
        for (id, a) in ids.iter_mut().zip(&area) {
            if let Some(n) = new[*a as usize] {
                *id = n;
            }
        }
    }
}

/// A round ornament of the brocade looms: 0 ground, 1 pattern.
fn brocade(u: f32, v: f32) -> f32 {
    let row = v.floor();
    let u = u + 0.5 * (row as i32).rem_euclid(2) as f32;
    let (x, y) = ((u - u.floor() - 0.5) * 2.0, (v - row - 0.5) * 2.0);
    let (r, a) = ((x * x + y * y).sqrt(), y.atan2(x));
    let line = |d: f32, w: f32| 1.0 - smooth(w * 0.6, w, d.abs());
    let ring = line(r - 0.86, 0.06).max(line(r - 0.72, 0.03));
    let petal = 0.40 + 0.20 * (a * 4.0).cos().abs();
    let flower = line(r - petal, 0.05).max(if r < 0.16 { 1.0 } else { 0.0 }).max(line(r - petal * 0.62, 0.04));
    let bead = if (r - 0.79).abs() < 0.03 && (a * 14.0).cos() > 0.2 { 1.0 } else { 0.0 };
    let (p, q) = (1.0 - x.abs(), 1.0 - y.abs());
    let corner = line((p * p + q * q).sqrt() - 0.26, 0.05).max(if p + q < 0.18 { 1.0 } else { 0.0 });
    ring.max(flower).max(bead).max(corner)
}

impl Cartoon {
    /// Makes the window. Row 0 of the page is the sill. `albedo` is the light that comes through,
    /// `metal` is 1 on lead and iron, `height` their relief.
    #[must_use]
    pub fn leaded(&self) -> Page {
        let [w2, h2] = self.size;
        let (w, h) = (w2 / 2, h2 / 2);
        let step = self.step * 2.0;
        let glass = |id: u16| self.glass.get(id as usize).copied().unwrap_or_default();
        // which glass lies where
        let mut kind = vec![0u32; w * h];
        par_rows(&mut kind, w, |y, row| {
            for (x, k) in row.iter_mut().enumerate() {
                *k = u32::from(self.marks[2 * y * w2 + 2 * x].pane);
            }
        });
        // close the gaps between fingers
        let drawn = kind.clone();
        for (n, g) in self.glass.iter().enumerate().filter(|g| g.1.close > 0.0) {
            let n = n as u32;
            let r = g.close * 0.5 / step;
            let near = distance(&drawn.iter().map(|k| f32::from(u8::from(*k == n))).collect::<Vec<_>>(), w, h);
            let far = distance(&near.iter().map(|d| f32::from(u8::from(*d > r))).collect::<Vec<_>>(), w, h);
            for ((k, d), f) in kind.iter_mut().zip(&near).zip(&far) {
                if *d <= r && *f > r {
                    *k = n;
                }
            }
        }
        let dots = |m: f32| (m / step).max(1.0);
        round_off(&mut kind, w, h, dots(0.0035) as i32, 3);
        tidy(&mut kind, w, h, (dots(0.016) * dots(0.016)) as usize);
        let pane = self.score(&kind, w, h, step, &glass);
        // lead: along every border, a little uneven, thinner between small panes
        let mut edge = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let q = y * w + x;
                if (x + 1 < w && pane[q] != pane[q + 1]) || (y + 1 < h && pane[q] != pane[q + w]) {
                    edge[q] = 1.0;
                }
            }
        }
        let near = distance(&edge, w, h);
        let bar = |y: f32| self.bars.iter().map(|b| (y - b).abs()).fold(f32::MAX, f32::min);
        let tone = self.tone();
        let mut fine = vec![Dot::default(); w * h];
        par_rows(&mut fine, w, |j, row| {
            // the page grows upwards
            let y = h - 1 - j;
            for (x, dot) in row.iter_mut().enumerate() {
                let q = y * w + x;
                let (px, py) = (x as f32 * step, y as f32 * step);
                let half = self.lead * 0.5 * (0.82 + 0.4 * noise(px * 9.0, py * 9.0, 5));
                let d = near[q] * step;
                let up = bar((h - y) as f32 * step);
                let iron = up < self.lead * 1.25;
                let lead = smooth(half + step * 0.6, half - step * 0.6, d);
                let mut sum = [0.0f32; 3];
                if lead < 1.0 && !iron {
                    for n in 0..4 {
                        let c = self.paint(2 * x + n % 2, 2 * y + n / 2, kind[q], pane[q], &tone);
                        for k in 0..3 {
                            sum[k] += c[k] * 0.25;
                        }
                    }
                    // dirt gathers along the lead
                    let dirt = 0.45 + 0.55 * smooth(half, half + 0.004, d);
                    sum = sum.map(|c| c * dirt * (1.0 - lead));
                }
                let solid = if iron { 1.0 } else { lead };
                let grey = if kind[q] == 0 { 0.0 } else { 0.010 * solid };
                let r = (1.0 - (d / half).min(1.0)).max(0.0);
                *dot = Dot { albedo: sum.map(|c| c + grey), rough: 0.1 + 0.55 * solid, metal: if solid > 0.5 { 1.0 } else { 0.0 }, height: if iron { 0.006 } else { 0.003 * r.sqrt() }, cover: 1.0 };
            }
        });
        glow(&mut fine, w, h, 0.006 / step);
        Page { size: [w, h], from: [0.0; 2], step, dots: fine }
    }

    /// Cuts large panes, with the cuts in the dark of the folds.
    fn score(&self, kind: &[u32], w: usize, h: usize, step: f32, glass: &impl Fn(u16) -> Glass) -> Vec<u32> {
        // worked out on every third dot
        const S: usize = 3;
        let (sw, sh) = (w / S, h / S);
        let small: Vec<u32> = (0..sw * sh).map(|q| kind[(q / sw * S + 1) * w + q % sw * S + 1]).collect();
        let (area, size) = areas(&small, sw, sh);
        let dark: Vec<f32> = (0..sw * sh)
            .map(|q| {
                let m = &self.marks[(q / sw * S + 1) * 2 * self.size[0] + (q % sw * S + 1) * 2];
                let l = m.light * m.tint.iter().sum::<f32>() / 3.0;
                1.0 - smooth(0.08, 0.5, l * (0.4 + 0.6 * m.open))
            })
            .collect();
        let mut seeds: Vec<Vec<usize>> = vec![Vec::new(); size.len()];
        let mut first = vec![usize::MAX; size.len()];
        let s = step * S as f32;
        for i in 0..sw * sh * 2 {
            // dots in a scattered order
            let q = (i.wrapping_mul(7_368_787) + 3331) % (sw * sh);
            let a = area[q] as usize;
            if first[a] == usize::MAX {
                first[a] = q;
            }
            let g = glass(small[q] as u16);
            if g.cut <= 0.0 || dark[q] > 0.35 {
                continue;
            }
            let (x, y) = ((q % sw) as f32, (q / sw) as f32);
            let gap = g.cut * (0.8 + 0.5 * noise(x * s * 7.0, y * s * 7.0, 77)) / s;
            if seeds[a].iter().all(|o| ((*o % sw) as f32 - x).powi(2) + ((*o / sw) as f32 - y).powi(2) > gap * gap) {
                seeds[a].push(q);
            }
        }
        // grow from the seeds; slow through the dark, so that two fronts meet there
        let mut id = vec![0u32; sw * sh];
        let mut cost = vec![f32::MAX; sw * sh];
        let mut heap = std::collections::BinaryHeap::new();
        let mut n = 0u32;
        for (a, s) in seeds.iter().enumerate() {
            for q in if s.is_empty() { &first[a..=a] } else { &s[..] } {
                n += 1;
                (id[*q], cost[*q]) = (n, 0.0);
                heap.push((std::cmp::Reverse(0u64), *q));
            }
        }
        while let Some((std::cmp::Reverse(c), q)) = heap.pop() {
            let c = c as f32 / 1000.0;
            if c > cost[q] + 0.002 {
                continue;
            }
            let (x, y) = (q % sw, q / sw);
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                let (i, j) = (x as i32 + dx, y as i32 + dy);
                if i < 0 || j < 0 || i >= sw as i32 || j >= sh as i32 {
                    continue;
                }
                let o = j as usize * sw + i as usize;
                if area[o] != area[q] {
                    continue;
                }
                let t = c + ((dx * dx + dy * dy) as f32).sqrt() * (1.0 + 14.0 * dark[o]);
                if t < cost[o] {
                    (cost[o], id[o]) = (t, id[q]);
                    heap.push((std::cmp::Reverse((t * 1000.0) as u64), o));
                }
            }
        }
        // back to full size, inside the borders already drawn
        round_off(&mut id, sw, sh, 3, 4);
        let mut out = vec![0u32; w * h];
        par_rows(&mut out, w, |y, row| {
            for (x, o) in row.iter_mut().enumerate() {
                let k = kind[y * w + x];
                let (i, j) = ((x / S).min(sw - 1) as i32, (y / S).min(sh - 1) as i32);
                let mut best = (i32::MAX, 0);
                for dy in -2..=2i32 {
                    for dx in -2..=2i32 {
                        let (a, b) = ((i + dx).clamp(0, sw as i32 - 1), (j + dy).clamp(0, sh as i32 - 1));
                        let p = b as usize * sw + a as usize;
                        let d = dx * dx + dy * dy;
                        if small[p] == k && d < best.0 {
                            best = (d, id[p]);
                        }
                    }
                }
                *o = if best.1 == 0 { 0x4000_0000 | k } else { best.1 };
            }
        });
        round_off(&mut out, w, h, 3, 3);
        tidy(&mut out, w, h, (0.012 / step * 0.012 / step) as usize);
        out
    }

    /// Light and shade as a painter exaggerates them: every fold a little darker below and lighter
    /// on top than it is, judged within its own pane.
    fn tone(&self) -> Vec<f32> {
        const S: usize = 4;
        let [w, h] = self.size;
        let (sw, sh) = (w / S, h / S);
        let raw = |m: &Mark| m.light * (0.35 + 0.65 * smooth(0.05, 0.85, m.open));
        let at = |x: usize, y: usize| &self.marks[(y * S + S / 2) * w + x * S + S / 2];
        let mut soft = vec![0.0f32; sw * sh];
        let mut wide = soft.clone();
        for (out, size) in [(&mut soft, 0.010f32), (&mut wide, 0.034)] {
            let r = (size / (self.step * S as f32)).ceil() as i32;
            let mut a: Vec<f32> = (0..sw * sh).map(|q| raw(at(q % sw, q / sw))).collect();
            for across in [true, false, true, false] {
                let old = a.clone();
                par_rows(&mut a, sw, |y, row| {
                    for (x, v) in row.iter_mut().enumerate() {
                        let own = at(x, y).pane;
                        let (mut s, mut k) = (0.0, 0.0);
                        for i in -r..=r {
                            let (p, q) = if across { (x as i32 + i, y as i32) } else { (x as i32, y as i32 + i) };
                            if p < 0 || q < 0 || p >= sw as i32 || q >= sh as i32 || at(p as usize, q as usize).pane != own {
                                continue;
                            }
                            s += old[q as usize * sw + p as usize];
                            k += 1.0;
                        }
                        *v = s / k;
                    }
                });
            }
            *out = a;
        }
        let mut out = vec![0.0f32; w * h];
        par_rows(&mut out, w, |y, row| {
            for (x, o) in row.iter_mut().enumerate() {
                let l = raw(&self.marks[y * w + x]);
                let (fx, fy) = (((x as f32 + 0.5) / S as f32 - 0.5).max(0.0), ((y as f32 + 0.5) / S as f32 - 0.5).max(0.0));
                let (i, j) = ((fx as usize).min(sw - 1), (fy as usize).min(sh - 1));
                let (i1, j1) = ((i + 1).min(sw - 1), (j + 1).min(sh - 1));
                let (u, v) = (fx - i as f32, fy - j as f32);
                let own = self.marks[y * w + x].pane;
                let get = |a: &[f32]| {
                    let (mut s, mut k) = (0.0, 1e-6);
                    for (p, q, f) in [(i, j, (1.0 - u) * (1.0 - v)), (i1, j, u * (1.0 - v)), (i, j1, (1.0 - u) * v), (i1, j1, u * v)] {
                        if at(p, q).pane == own {
                            s += a[q * sw + p] * f;
                            k += f;
                        }
                    }
                    if k > 0.01 { s / k } else { l }
                };
                *o = l + 0.7 * (l - get(&soft)) + 1.0 * (l - get(&wide));
            }
        });
        out
    }

    fn mark(&self, x: i32, y: i32) -> &Mark {
        let [w, h] = self.size;
        &self.marks[y.clamp(0, h as i32 - 1) as usize * w + x.clamp(0, w as i32 - 1) as usize]
    }

    /// The colour of one dot of painted glass.
    fn paint(&self, x: usize, y: usize, kind: u32, pane: u32, tone: &[f32]) -> V {
        if kind == 0 {
            return [0.0; 3];
        }
        let m = self.mark(x as i32, y as i32);
        let g = self.glass.get(kind as usize).copied().unwrap_or_default();
        let (px, py) = (x as f32 * self.step, y as f32 * self.step);
        // the glass: every pane from another sheet, with streaks
        let (r1, r2, r3) = (hash(pane as i32, 1, 9), hash(pane as i32, 2, 9), hash(pane as i32, 3, 9));
        let a = r2 * 6.3;
        let (u, v) = (px * a.cos() + py * a.sin(), py * a.cos() - px * a.sin());
        let streak = noise(u * 7.0 + r1 * 50.0, v * 38.0, 11) * 0.6 + noise(u * 22.0, v * 110.0 + r3 * 9.0, 12) * 0.4;
        let t = (0.75 * r1 + 0.7 * (streak - 0.5)).clamp(0.0, 1.0);
        let mut c: V = std::array::from_fn(|k| (g.hue[k] + (g.other[k] - g.hue[k]) * t) * (0.86 + 0.28 * r3));
        // contours: where something nearer ends, and in sharp folds
        let own = u32::from(m.pane) == kind;
        let (mut line, mut fold) = (0.0f32, 0.0f32);
        let heavy = 0.6 + 0.8 * noise(px * 25.0, py * 25.0, 21);
        for (n, r) in [0.0008f32, 0.0016].into_iter().enumerate() {
            let r = (r / self.step).max(1.0);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let o = self.mark(x as i32 + (a.cos() * r).round() as i32, y as i32 + (a.sin() * r).round() as i32);
                let gap = m.depth - o.depth;
                let k = if n == 0 { 1.0 } else { heavy };
                line = line.max(smooth(0.010, 0.030, gap) * k);
                let bend = 1.0 - (m.face[0] * o.face[0] + m.face[1] * o.face[1] + m.face[2] * o.face[2]);
                if n == 0 && gap.abs() < 0.01 {
                    fold = fold.max(smooth(0.18, 0.7, bend));
                }
            }
        }
        // light and shade
        let l = tone[y * self.size[0] + x];
        let grain = hash(x as i32 / 2, y as i32 / 2, 31) * 0.55 + noise(px * 700.0, py * 700.0, 32) * 0.45 - 0.5;
        // brush strokes run along what they model
        let (fx, fy) = (-m.face[1], m.face[0]);
        let n = (fx * fx + fy * fy).sqrt().max(0.05);
        let brush = noise((px * fy - py * fx) / n * 60.0 + px * 200.0, (px * fx + py * fy) / n * 420.0, 33) - 0.5;
        let s = l + (grain * 0.16 + brush * 0.12) * smooth(0.02, 0.3, l) * smooth(1.25, 0.7, l);
        let clear = ((s - 0.06) / 1.0).clamp(0.0, 1.0);
        let clear = clear * (0.55 + 0.45 * clear) * (1.0 + 0.25 * smooth(0.7, 1.0, clear)) / 1.25;
        let through = 1.0 - g.paint * (1.0 - (0.018 + 0.982 * clear));
        if let Some((stain, size)) = g.weave
            && own
        {
            let p = brocade(m.on[0] / size, m.on[1] / size) * (0.75 + 0.5 * streak);
            c = std::array::from_fn(|k| c[k] + (stain[k] - c[k]) * p.min(1.0));
        }
        let drawn = (1.0 - 0.93 * line.min(1.0)) * (1.0 - 0.55 * fold * g.paint);
        let t = if own { through * drawn } else { 0.05 };
        // thin paint is brown, not grey
        let brown = [1.0, 0.86, 0.66];
        std::array::from_fn(|k| {
            let own = if own { m.tint[k].max(0.0) } else { 1.0 };
            c[k].max(0.0).powf(1.0 + 0.45 * (1.0 - t)) * own * t * (1.0 + (brown[k] - 1.0) * smooth(1.0, 0.25, t))
        })
    }
}

/// Bright glass shines over its leads.
fn glow(dots: &mut [Dot], w: usize, h: usize, r: f32) {
    const S: usize = 4;
    let (sw, sh) = (w.div_ceil(S), h.div_ceil(S));
    let mut a = vec![[0.0f32; 3]; sw * sh];
    for y in 0..h {
        for x in 0..w {
            let c = dots[y * w + x].albedo;
            let q = &mut a[y / S * sw + x / S];
            for k in 0..3 {
                q[k] += c[k] / (S * S) as f32;
            }
        }
    }
    let r = (r / S as f32).max(1.0);
    let n = (r * 2.5).ceil() as i32;
    let weight: Vec<f32> = (-n..=n).map(|i| (-0.5 * (i as f32 / r).powi(2)).exp()).collect();
    let all: f32 = weight.iter().sum();
    for across in [true, false] {
        let old = a.clone();
        par_rows(&mut a, sw, |y, row| {
            for (x, c) in row.iter_mut().enumerate() {
                let mut sum = [0.0; 3];
                for (i, k) in (-n..=n).zip(&weight) {
                    let q = if across { y * sw + (x as i32 + i).clamp(0, sw as i32 - 1) as usize } else { (y as i32 + i).clamp(0, sh as i32 - 1) as usize * sw + x };
                    for (s, o) in sum.iter_mut().zip(old[q]) {
                        *s += o * k / all;
                    }
                }
                *c = sum;
            }
        });
    }
    par_rows(dots, w, |y, row| {
        for (x, d) in row.iter_mut().enumerate() {
            let at = |v: usize, n: usize| {
                let f = ((v as f32 + 0.5) / S as f32 - 0.5).max(0.0);
                let i = (f as usize).min(n - 1);
                (i, (i + 1).min(n - 1), f - i as f32)
            };
            let ((x0, x1, u), (y0, y1, v)) = (at(x, sw), at(y, sh));
            for k in 0..3 {
                let m = |a: f32, b: f32, t: f32| a + (b - a) * t;
                let b = m(m(a[y0 * sw + x0][k], a[y0 * sw + x1][k], u), m(a[y1 * sw + x0][k], a[y1 * sw + x1][k], u), v);
                d.albedo[k] = d.albedo[k] * 0.95 + b * 0.085;
            }
        }
    });
}
