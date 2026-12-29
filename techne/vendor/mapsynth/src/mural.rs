// SPDX-License-Identifier: MPL-2.0
//! Painted ceilings and walls, grown to fit.
//!
//! A [`Web`] is one panel laid out flat, in metres: the curved field between two ribs of a vault,
//! or a stretch of wall. [`grow`] composes a painting *for that panel*: a vine climbs from its
//! foot and packs its scrolls into the space there is, so nothing is tiled, stretched or cut off.
//! The result is a list of brush strokes, not an image. [`Mural::paint`] puts them down at any
//! resolution, with pigment, gold leaf and plaster that have aged.
//!
//! The rules are those of scrollwork painters: every scroll touches the one it grows from, turns
//! the other way, winds in on a flower, and leaves fill what is left.
use crate::field::par_rows;
use crate::solid::{fbm3, grains, hash, lerp, mix, mul, noise, ss, unit};

type V = [f32; 3];
type P = [f32; 2];

/// A panel to paint, flat, in metres; y goes up from the foot.
#[derive(Debug, Clone)]
pub struct Web {
    /// Its outline, in order round.
    pub edge: Vec<P>,
    /// Where things grow from: the springing of a vault, the foot of a wall.
    pub root: P,
    /// The point patterns are centred on: the boss of a vault.
    pub heart: P,
    /// No two seeds give the same painting.
    pub seed: u32,
    /// The tone a [`Style::Night`] panel sounds with. Panels round one boss that share it carry one
    /// pattern across all of them.
    pub note: u32,
}

/// What is painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Green and red vines on pale lime plaster.
    Vine,
    /// Gilded scrolls on blue.
    Gilded,
    /// Night: gold dust lying along the still lines of a sounding plate, a star in every field.
    Night,
    /// Not painted but cut: the same vines standing out of plain stone by up to 5 cm. Only the
    /// relief of the page means anything; [`crate::carve`] sets it into walls.
    Carved,
}

impl Style {
    /// All of them.
    pub const ALL: [Self; 3] = [Self::Vine, Self::Gilded, Self::Night];
    /// Short name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Vine => "vine",
            Self::Gilded => "gilded",
            Self::Night => "night",
            Self::Carved => "carved",
        }
    }
    /// Width of the border.
    fn border(self) -> f32 {
        if self == Self::Carved { 0.02 } else { 0.27 }
    }
}

/// How wide a stroke is along its length `t`, 0..1.
#[derive(Debug, Clone, Copy)]
enum Brush {
    /// From one half width to the other.
    Stem(f32, f32),
    /// A leaf with so many lobes a side.
    Leaf(f32, f32),
    /// A drop: thin, then full, then round.
    Drop(f32),
    /// A star of so many points about its first point.
    Star(f32, f32, f32),
}

#[derive(Debug, Clone)]
struct Mark {
    pts: Vec<P>,
    brush: Brush,
    /// Shade, middle, light.
    ink: [V; 3],
    gold: bool,
    /// Width of the dark line round it.
    line: f32,
    /// How long it is.
    long: f32,
    seed: u32,
    lo: P,
    hi: P,
}

/// A painting: strokes in the order they go down.
#[derive(Debug, Clone)]
pub struct Mural {
    web: Web,
    style: Style,
    marks: Vec<Mark>,
}

/// A painting put down at one resolution, row 0 at the bottom of the panel.
#[derive(Debug, Clone)]
pub struct Page {
    /// Texels across and up.
    pub size: [usize; 2],
    /// Panel coordinates of the lower left corner, and metres to the texel.
    pub from: P,
    /// Metres to the texel.
    pub step: f32,
    /// What is there.
    pub dots: Vec<Dot>,
}

/// One texel.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Dot {
    /// Linear base colour; of gold, its reflectance.
    pub albedo: V,
    /// Roughness.
    pub rough: f32,
    /// 1 where there is gold leaf.
    pub metal: f32,
    /// Relief, metres.
    pub height: f32,
    /// 0 outside the panel.
    pub cover: f32,
}

const LINE: V = [0.030, 0.018, 0.014];
const GOLD: V = [0.95, 0.66, 0.28];
const LIME: V = [0.66, 0.59, 0.46];
const BLUE: V = [0.020, 0.052, 0.200];
const GREEN: [V; 3] = [[0.020, 0.055, 0.030], [0.060, 0.145, 0.070], [0.25, 0.33, 0.15]];
const SEA: [V; 3] = [[0.018, 0.050, 0.060], [0.050, 0.140, 0.140], [0.22, 0.34, 0.28]];
const RED: [V; 3] = [[0.140, 0.016, 0.010], [0.40, 0.055, 0.025], [0.66, 0.22, 0.10]];
const ROSE: [V; 3] = [[0.24, 0.060, 0.050], [0.56, 0.22, 0.17], [0.78, 0.55, 0.44]];
const OCHRE: [V; 3] = [[0.20, 0.085, 0.020], [0.50, 0.27, 0.070], [0.78, 0.58, 0.26]];
const SKY: [V; 3] = [[0.018, 0.040, 0.130], [0.050, 0.110, 0.300], [0.26, 0.36, 0.52]];
const BONE: [V; 3] = [[0.22, 0.17, 0.12], [0.58, 0.51, 0.40], [0.80, 0.75, 0.64]];
const LEAF: [V; 3] = [[0.42, 0.20, 0.055], [0.95, 0.66, 0.28], [1.0, 0.80, 0.42]];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn on(a: P, d: P, l: f32) -> P {
    [a[0] + d[0] * l, a[1] + d[1] * l]
}
fn len(a: P) -> f32 {
    a[0].hypot(a[1])
}
fn way(a: f32) -> P {
    [a.cos(), a.sin()]
}

impl Web {
    /// Distance to the outline (positive inside), and how far round it the nearest point lies.
    pub fn inside(&self, p: P) -> (f32, f32) {
        let (mut best, mut at, mut run, mut odd) = (f32::MAX, 0.0, 0.0, false);
        for (k, &a) in self.edge.iter().enumerate() {
            let b = self.edge[(k + 1) % self.edge.len()];
            let (e, q) = (sub(b, a), sub(p, a));
            let l = len(e).max(1e-6);
            let t = ((q[0] * e[0] + q[1] * e[1]) / (l * l)).clamp(0.0, 1.0);
            let d = len(sub(q, [e[0] * t, e[1] * t]));
            if d < best {
                (best, at) = (d, run + t * l);
            }
            if (a[1] > p[1]) != (b[1] > p[1]) && q[0] < e[0] * q[1] / e[1] {
                odd = !odd;
            }
            run += l;
        }
        (if odd { best } else { -best }, at)
    }
    fn bounds(&self) -> (P, P) {
        self.edge.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(l, h), p| ([l[0].min(p[0]), l[1].min(p[1])], [h[0].max(p[0]), h[1].max(p[1])]))
    }
}

/// The free space of a panel, looked up instead of measured.
struct Room {
    from: P,
    n: [usize; 2],
    d: Vec<f32>,
}
const CELL: f32 = 0.03;
impl Room {
    fn new(w: &Web) -> Self {
        let (lo, hi) = w.bounds();
        let n = [((hi[0] - lo[0]) / CELL) as usize + 2, ((hi[1] - lo[1]) / CELL) as usize + 2];
        let mut d = vec![0.0; n[0] * n[1]];
        par_rows(&mut d, n[0], |j, row| {
            for (i, v) in row.iter_mut().enumerate() {
                *v = w.inside([lo[0] + i as f32 * CELL, lo[1] + j as f32 * CELL]).0;
            }
        });
        Self { from: lo, n, d }
    }
    fn at(&self, p: P) -> f32 {
        let (x, y) = ((p[0] - self.from[0]) / CELL, (p[1] - self.from[1]) / CELL);
        if x < 0.0 || y < 0.0 || x >= (self.n[0] - 1) as f32 || y >= (self.n[1] - 1) as f32 {
            return -1.0;
        }
        let (i, j) = (x as usize, y as usize);
        let (u, v) = (x - i as f32, y - j as f32);
        let g = |a: usize, b: usize| self.d[(j + b) * self.n[0] + i + a];
        lerp(lerp(g(0, 0), g(1, 0), u), lerp(g(0, 1), g(1, 1), u), v)
    }
}

pub(crate) struct Scroll {
    pub c: P,
    pub r: f32,
    /// Where the stem comes in, and which way round it goes.
    pub start: f32,
    pub turn: f32,
    pub from: usize,
}

struct Dice(u32, u32);
impl Dice {
    fn roll(&mut self) -> f32 {
        self.1 += 1;
        unit(hash(self.0 as i32, self.1 as i32, 4711))
    }
    fn within(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.roll()
    }
}

/// Composes a painting for this panel.
pub fn grow(web: &Web, style: Style) -> Mural {
    let mut m = Mural { web: web.clone(), style, marks: Vec::new() };
    let mut dice = Dice(web.seed, 0);
    match style {
        Style::Night => m.night(&mut dice),
        _ => m.vines(&mut dice),
    }
    m
}

/// Only the scrolls that would fill an outline, none smaller than `least`, for other crafts.
pub(crate) fn scrolls(web: &Web, least: f32) -> Vec<Scroll> {
    let m = Mural { web: web.clone(), style: Style::Carved, marks: Vec::new() };
    m.scrolls(&Room::new(web), least, &mut Dice(web.seed, 0))
}

impl Mural {
    /// How many strokes it took.
    pub fn strokes(&self) -> usize {
        self.marks.len()
    }

    fn put(&mut self, pts: Vec<P>, brush: Brush, ink: [V; 3], gold: bool, line: f32) {
        // stone wants stouter stems than a brush does
        let brush = match brush {
            Brush::Stem(a, b) if self.style == Style::Carved && a > b => Brush::Stem(1.55 * a, 1.9 * b),
            b => b,
        };
        let wide = match brush {
            Brush::Stem(a, b) => a.max(b),
            Brush::Leaf(w, _) | Brush::Drop(w) => w * 1.3,
            Brush::Star(r, ..) => r,
        } + 0.03;
        let (lo, hi) = pts.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(l, h), p| ([l[0].min(p[0] - wide), l[1].min(p[1] - wide)], [h[0].max(p[0] + wide), h[1].max(p[1] + wide)]));
        let seed = self.marks.len() as u32;
        let long = pts.windows(2).map(|s| len(sub(s[1], s[0]))).sum();
        self.marks.push(Mark { pts, brush, ink, gold, line, long, seed, lo, hi });
    }

    /// Scrolls packed into the panel, each touching the one it grew from.
    fn scrolls(&self, room: &Room, least: f32, dice: &mut Dice) -> Vec<Scroll> {
        let free = |c: P, r: f32| room.at(c) - self.style.border() - 0.03 >= r;
        let most = 0.50f32;
        // the first sits as low as it fits
        let (lo, hi) = self.web.bounds();
        let mut first = None;
        'up: for j in 0..400 {
            let y = lo[1] + (hi[1] - lo[1]) * j as f32 / 400.0;
            for i in 0..120 {
                let c = [lo[0] + (hi[0] - lo[0]) * i as f32 / 120.0, y];
                if free(c, 0.20) {
                    first = Some(c);
                    break 'up;
                }
            }
        }
        let Some(c) = first else { return Vec::new() };
        let to = sub(self.web.root, c);
        let mut all = vec![Scroll { c, r: 0.20, start: to[1].atan2(to[0]) + 0.9, turn: 1.0, from: usize::MAX }];
        while all.len() < 400 {
            let (mut best, mut score) = (None, 0.0f32);
            for (k, s) in all.iter().enumerate() {
                for a in 0..48 {
                    // how far the stem has gone round before it branches here
                    let gone = a as f32 / 48.0 * std::f32::consts::TAU;
                    if !(0.45..4.6).contains(&gone) {
                        continue;
                    }
                    let dir = way(s.start + s.turn * gone);
                    let fits = |r: f32| {
                        let c = on(s.c, dir, s.r + r);
                        free(c, r) && all.iter().enumerate().all(|(j, o)| j == k || len(sub(o.c, c)) >= o.r + r + 0.035)
                    };
                    if !fits(least) {
                        continue;
                    }
                    let mut r = least;
                    while r < most && fits(r * 1.08) {
                        r *= 1.08;
                    }
                    // big ones first, and rather upwards
                    let v = r * (1.0 + 0.25 * dir[1]) * dice.within(0.70, 1.0);
                    if v > score {
                        score = v;
                        best = Some(Scroll { c: on(s.c, dir, s.r + r), r, start: dir[1].atan2(dir[0]) + std::f32::consts::PI, turn: -s.turn, from: k });
                    }
                }
            }
            let Some(s) = best else { break };
            all.push(s);
        }
        all
    }

    fn vines(&mut self, dice: &mut Dice) {
        let room = Room::new(&self.web);
        let all = self.scrolls(&room, if self.style == Style::Carved { 0.055 } else { 0.085 }, dice);
        let gilt = self.style == Style::Gilded;
        let stem = if gilt { LEAF } else { GREEN };
        let line = if gilt { 0.0035 } else { 0.0050 };
        // room for a leaf: how far one can go from here before something is in the way
        let reach = |p: P, d: P, own: usize, most: f32| {
            let mut l = 0.03;
            while l < most {
                let q = on(p, d, l);
                if room.at(q) < self.style.border() + 0.02 || all.iter().enumerate().any(|(j, o)| j != own && len(sub(o.c, q)) < o.r + 0.02) {
                    break;
                }
                l += 0.015;
            }
            l - 0.03
        };
        let tau = std::f32::consts::TAU;
        let ring = |s: &Scroll, g: f32| {
            // true to its circle while others may branch, then winding in
            let k = ((g - 4.7) / (10.4 - 4.7)).max(0.0);
            on(s.c, way(s.start + s.turn * g), s.r * (1.0 - 0.60 * k.powf(0.85)))
        };
        let mut leaves = Vec::new();
        for (k, s) in all.iter().enumerate() {
            let n = (s.r * 60.0).clamp(9.0, 22.0) as usize;
            for i in 0..n * 2 {
                let g = 0.35 + (i as f32 + dice.roll() * 0.4) / (n * 2) as f32 * 8.6;
                let side = if i % 2 == 0 { 1.0f32 } else { -1.0 };
                if side > 0.0 && g > 5.6 {
                    continue;
                }
                let p = ring(s, g);
                let fwd = way(s.start + s.turn * (g + tau / 4.0));
                let out = way(s.start + s.turn * g);
                let lean = dice.within(0.8, 1.5);
                let d = [out[0] * side * lean + fwd[0], out[1] * side * lean + fwd[1]];
                let d = on([0.0; 2], d, 1.0 / len(d));
                let mut far = if side > 0.0 { reach(p, d, k, 0.62 * s.r + 0.05) } else { s.r * dice.within(0.26, 0.40) * (1.0 - 0.07 * (g - 3.0).max(0.0)) };
                // the tip curls away from the stem, or follows it round
                let curl = side * s.turn * dice.within(-0.6, 1.3);
                let mut pts = Vec::new();
                for _ in 0..5 {
                    let (mut q, mut a) = (p, d[1].atan2(d[0]));
                    pts = vec![q];
                    for i in 0..10 {
                        a += curl * (i as f32 / 10.0) * 0.2;
                        q = on(q, way(a), far / 10.0);
                        pts.push(q);
                    }
                    if pts.iter().all(|q| room.at(*q) > self.style.border() + 0.02 + 0.05 * far && (side < 0.0 || all.iter().enumerate().all(|(j, o)| j == k || len(sub(o.c, *q)) > o.r + 0.01))) {
                        break;
                    }
                    far *= 0.72;
                }
                if far > 0.035 {
                    leaves.push((pts, far, dice.roll()));
                }
            }
        }
        for (pts, far, luck) in leaves {
            let ink = match (gilt, luck) {
                (true, l) if l < 0.55 => LEAF,
                (true, l) if l < 0.80 => BONE,
                (true, _) => SKY,
                (_, l) if l < 0.55 => GREEN,
                (_, l) if l < 0.82 => SEA,
                (_, l) if l < 0.92 => OCHRE,
                _ => RED,
            };
            let gold = gilt && luck < 0.55;
            self.put(pts, Brush::Leaf(0.29 * far.min(0.24) + 0.004, (far * 26.0).clamp(2.0, 5.0).floor()), ink, gold, line * 0.8);
        }
        // the trunk, from the foot to the first scroll
        if let Some(s) = all.first() {
            // it starts where the two borders part
            let (lo, hi) = self.web.bounds();
            let mut a = self.web.root;
            'up: for j in 0..200 {
                for i in 0..80 {
                    let p = [lo[0] + (hi[0] - lo[0]) * i as f32 / 80.0, lo[1] + (s.c[1] - lo[1]) * j as f32 / 200.0];
                    if room.at(p) > self.style.border() + 0.035 {
                        a = p;
                        break 'up;
                    }
                }
            }
            let b = ring(s, 0.0);
            let t = way(s.start + s.turn * tau / 4.0);
            let l = len(sub(b, a));
            let pts = (0..=24).map(|i| {
                let k = i as f32 / 24.0;
                let (u, v) = (on(a, [0.0, 1.0], l * 0.5 * k), on(b, t, -l * 0.35 * (1.0 - k)));
                let k = k * k * (3.0 - 2.0 * k);
                [lerp(u[0], v[0], k), lerp(u[1], v[1], k)]
            });
            self.put(pts.collect(), Brush::Stem(0.030, 0.022), stem, gilt, line);
        }
        // the youngest first, so that each lies under the one it grew from
        for s in all.iter().rev() {
            let pts = (0..=110).map(|i| ring(s, i as f32 / 110.0 * 10.4)).collect();
            self.put(pts, Brush::Stem(0.029 * s.r.powf(0.55), 0.010 * s.r.powf(0.5)), stem, gilt, line);
            // a sheath hides the join
            if s.from != usize::MAX {
                let pts = (0..8).map(|i| ring(s, -0.12 + 0.09 * i as f32)).collect();
                self.put(pts, Brush::Drop(0.052 * s.r.powf(0.5)), if gilt { BONE } else { OCHRE }, false, line * 0.8);
            }
        }
        for (k, s) in all.iter().enumerate() {
            let r = 0.47 * s.r;
            if s.r > 0.33 && dice.roll() < 0.45 {
                self.bird(s.c, r * 1.25, if k % 2 == 0 { 1.0 } else { -1.0 }, dice);
            } else {
                self.flower(s.c, r, dice);
            }
        }
    }

    fn flower(&mut self, c: P, r: f32, dice: &mut Dice) {
        let gilt = self.style == Style::Gilded;
        let n = 5 + (dice.roll() * 4.0) as usize;
        let a0 = dice.within(0.0, 6.3);
        let kinds = if gilt { [RED, BONE, ROSE, RED] } else { [RED, ROSE, SKY, OCHRE] };
        let pick = (dice.roll() * 4.0) as usize % 4;
        let line = 0.0042;
        let layers = if r > 0.09 { 3 } else { 2 };
        for l in 0..layers {
            let (ink, long) = (kinds[(pick + l) % 4], r * [1.0, 0.72, 0.45][l]);
            for k in 0..n {
                let a = a0 + (k as f32 + 0.5 * l as f32) / n as f32 * std::f32::consts::TAU;
                let pts = (0..6).map(|i| on(c, way(a + 0.05 * i as f32), long * (0.12 + 0.13 * i as f32))).collect();
                self.put(pts, Brush::Drop(long * 2.05 / n as f32), ink, false, line);
            }
        }
        self.put(vec![c, on(c, [1.0, 0.0], 0.001)], Brush::Stem(r * 0.20, r * 0.20), LEAF, true, line);
        for k in 0..n {
            let p = on(c, way(a0 + k as f32 / n as f32 * std::f32::consts::TAU), r * 0.29);
            self.put(vec![p, on(p, [1.0, 0.0], 0.001)], Brush::Stem(r * 0.045, r * 0.045), LEAF, true, line * 0.5);
        }
    }

    /// A small bird on a twig, facing left or right.
    fn bird(&mut self, c: P, r: f32, side: f32, dice: &mut Dice) {
        let at = |x: f32, y: f32| [c[0] + side * x * r, c[1] + y * r];
        let curve = |p: [P; 3], n: usize| -> Vec<P> {
            (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32;
                    let (a, b, d) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
                    [a * p[0][0] + b * p[1][0] + d * p[2][0], a * p[0][1] + b * p[1][1] + d * p[2][1]]
                })
                .collect()
        };
        let coats = [(SKY, RED), (OCHRE, SEA), (ROSE, SKY), (BONE, RED)];
        let (coat, wing) = coats[(dice.roll() * 4.0) as usize % 4];
        let line = 0.0040;
        let gilt = self.style == Style::Gilded;
        self.put(curve([at(-0.80, -0.62), at(0.0, -0.46), at(0.85, -0.66)], 10), Brush::Stem(0.035 * r, 0.025 * r), if gilt { LEAF } else { GREEN }, gilt, line);
        for (x, l) in [(0.62, 0.10), (-0.55, 0.13)] {
            self.put(curve([at(x, -0.58), at(x + 0.12, -0.58 + l), at(x + 0.30, -0.52 + l)], 8), Brush::Leaf(0.07 * r, 2.0), if gilt { LEAF } else { SEA }, gilt, line * 0.7);
        }
        // tail feathers, long and falling
        for (k, y) in [(0, -0.42), (1, -0.30), (2, -0.17)] {
            self.put(curve([at(-0.28, -0.02), at(-0.62, -0.02 + 0.05 * k as f32), at(-1.02, y)], 10), Brush::Drop(0.075 * r), if k == 1 { coat } else { wing }, false, line);
        }
        for x in [0.02, 0.14] {
            self.put(vec![at(x, -0.22), at(x + 0.03, -0.38), at(x + 0.01, -0.52)], Brush::Stem(0.018 * r, 0.014 * r), RED, false, line * 0.5);
        }
        // the beak, then breast and head in one stroke
        self.put(curve([at(0.66, 0.42), at(0.78, 0.42), at(0.90, 0.35)], 6), Brush::Stem(0.060 * r, 0.004), OCHRE, false, line);
        self.put(curve([at(-0.42, -0.06), at(0.16, -0.36), at(0.36, 0.22)], 14), Brush::Drop(0.27 * r), coat, false, line);
        self.put(curve([at(0.34, 0.10), at(0.42, 0.34), at(0.56, 0.43)], 8), Brush::Stem(0.17 * r, 0.155 * r), coat, false, line);
        // that stroke's outline crosses the breast: paint it out
        self.put(curve([at(0.10, -0.10), at(0.34, 0.06), at(0.44, 0.30)], 8), Brush::Stem(0.13 * r, 0.11 * r), coat, false, 0.0);
        for k in 0..4 {
            let t = k as f32 * 0.085;
            self.put(curve([at(0.20 - t * 0.6, 0.10 - t), at(-0.10 - t * 0.5, 0.16 - t), at(-0.62 + t * 0.5, 0.06 - 1.1 * t)], 10), Brush::Drop(0.085 * r), if k % 2 == 0 { wing } else { coat }, false, line * 0.9);
        }
        self.put(vec![at(0.545, 0.455), at(0.546, 0.455)], Brush::Stem(0.045 * r, 0.045 * r), BONE, false, 0.002);
        self.put(vec![at(0.553, 0.455), at(0.554, 0.455)], Brush::Stem(0.022 * r, 0.022 * r), [LINE; 3], false, 0.0);
    }

    fn night(&mut self, dice: &mut Dice) {
        let room = Room::new(&self.web);
        let (lo, hi) = self.web.bounds();
        // a sounding plate, driven at the middle of the vault: where it is still, the dust lies
        let mut tune = Dice(self.web.note, 90);
        let k = tune.within(8.5, 11.5);
        // waves crossing from so many sides make a pattern with that symmetry about the boss; an
        // even number is the same seen from the panel round the corner
        let ways = 4 + 2 * (tune.roll() * 3.0) as usize;
        let heart = self.web.heart;
        let f = |p: P| {
            let d = sub(p, heart);
            let sum: f32 = (0..ways)
                .map(|i| {
                    let w = way(i as f32 / ways as f32 * std::f32::consts::PI);
                    (k * (w[0] * d[0] + w[1] * d[1])).cos()
                })
                .sum();
            1.4 * sum / (ways as f32).sqrt()
        };
        let slope = |p: P| {
            let e = 0.004;
            [(f([p[0] + e, p[1]]) - f([p[0] - e, p[1]])) / (2.0 * e), (f([p[0], p[1] + e]) - f([p[0], p[1] - e])) / (2.0 * e)]
        };
        let border = self.style.border();
        let inside = |p: P| room.at(p) - border;
        // a star in the middle of every field that shakes
        let mut stars: Vec<(P, f32)> = Vec::new();
        let around: [P; 12] = std::array::from_fn(|a| way(a as f32 * std::f32::consts::FRAC_PI_6));
        let tries = ((hi[0] - lo[0]) * (hi[1] - lo[1]) * 60.0) as usize;
        for _ in 0..tries {
            let mut p = [dice.within(lo[0], hi[0]), dice.within(lo[1], hi[1])];
            let s = f(p).signum();
            for _ in 0..60 {
                let g = slope(p);
                p = on(p, g, s * 0.012 / (1.0 + 0.2 * len(g)));
            }
            // as big as the field allows
            let mut r = 0.0;
            while r < 0.30 && around.iter().all(|a| f(on(p, *a, r + 0.02)) * s > 0.22) {
                r += 0.01;
            }
            let r = (r * 0.66).min(0.125);
            if r > 0.030 && inside(p) > r + 0.03 && stars.iter().all(|(o, q)| len(sub(*o, p)) > (r + q) * 1.25 + 0.05) {
                stars.push((p, r));
            }
        }
        for (p, r) in stars {
            let points = if r > 0.09 { 8.0 } else { 6.0 };
            self.put(vec![p, p], Brush::Star(r, points, dice.within(0.0, 0.8)), LEAF, true, 0.0);
        }
        // the dust: thrown anywhere, it walks to the nearest still line
        let grains = ((hi[0] - lo[0]) * (hi[1] - lo[1]) * 2600.0) as usize;
        for _ in 0..grains {
            let mut p = [dice.within(lo[0], hi[0]), dice.within(lo[1], hi[1])];
            for _ in 0..12 {
                let (v, g) = (f(p), slope(p));
                let s = g[0] * g[0] + g[1] * g[1];
                p = on(p, g, -0.8 * v / s.max(1.0));
            }
            let off = 0.022 * (dice.roll() + dice.roll() + dice.roll() - 1.5);
            let g = slope(p);
            p = on(p, g, off / len(g).max(0.1));
            if f(p).abs() > 0.16 || inside(p) < 0.02 {
                continue;
            }
            let r = 0.0020 + 0.0062 * dice.roll().powi(5);
            self.put(vec![p, on(p, [1.0, 0.0], 0.0005)], Brush::Stem(r, r), LEAF, true, 0.0);
        }
    }

    /// The bare field and its border at a point: colour, gold, and whether it is on the panel.
    fn ground(&self, p: P, px: f32) -> (V, f32, bool) {
        let (e, run) = self.web.inside(p);
        let within = e >= 0.0;
        let q = [p[0], p[1], self.web.seed as f32 * 3.7];
        let wash = fbm3(mul(q, 1.3)) + 0.4 * fbm3(mul(q, 7.0));
        let field = match self.style {
            Style::Vine => mul(LIME, 1.0 + 0.10 * wash),
            // blue goes on in washes and never dries even
            _ => mul(mix(BLUE, [0.035, 0.105, 0.300], (0.45 + 0.55 * wash).clamp(0.0, 1.0)), 1.0),
        };
        let hand = 0.0022 * noise(mul(q, 9.0)) + 0.0008 * noise(mul(q, 40.0));
        let e = e + hand;
        let band = |a: f32, b: f32| ss(a - px, a + px, e) * (1.0 - ss(b - px, b + px, e));
        if self.style == Style::Carved {
            return (LIME, 0.0, within);
        }
        let night = self.style == Style::Night;
        let (deep, gem) = match self.style {
            Style::Vine => (RED[1], GREEN[1]),
            Style::Gilded => (RED[1], SEA[1]),
            Style::Night | Style::Carved => (RED[0], SKY[2]),
        };
        let mut c = field;
        let mut gold = 0.0;
        c = mix(c, deep, 1.0 - ss(0.250 - px, 0.250 + px, e));
        c = mix(c, BONE[1], band(0.225, 0.238));
        // a running pattern: lozenges with a bead between them
        let step = 0.19;
        let u = (run / step).fract() - 0.5;
        let v = (e - 0.145) / 0.06;
        c = mix(c, mul(deep, 0.45), band(0.075, 0.215));
        let loz = 1.0 - (u.abs() * 2.45 + v.abs());
        let w = px / 0.05;
        let cover = |d: f32| ss(-w, w, d) * band(0.077, 0.213);
        c = mix(c, BONE[1], cover(loz + 0.10));
        c = mix(c, gem, cover(loz));
        c = mix(c, BONE[2], cover(loz - 0.42) * (1.0 - cover(loz - 0.52)));
        let dot = |x: f32, r: f32| cover(r - (x * step / 0.06).hypot(v));
        let bead = dot(u, 0.26).max(dot(u.abs() - 0.5, 0.30));
        gold = f32::max(gold, bead);
        for s in [-1.0, 1.0] {
            let d = cover(0.13 - ((u.abs() - 0.5) * step / 0.06).hypot(v - 0.72 * s));
            c = mix(c, BONE[2], d);
        }
        c = mix(c, BONE[1], band(0.062, 0.074));
        gold = gold.max(band(0.022, 0.055));
        if night {
            gold = gold.max(band(0.240, 0.252));
        }
        for at in [0.022, 0.055, 0.0745, 0.2155, 0.2515] {
            c = mix(c, LINE, 0.75 * band(at - 0.0016, at + 0.0016));
        }
        (c, gold, within)
    }

    /// Puts the painting down, `step` metres to the texel.
    pub fn paint(&self, step: f32) -> Page {
        let (lo, hi) = self.web.bounds();
        let size = [((hi[0] - lo[0]) / step).ceil() as usize, ((hi[1] - lo[1]) / step).ceil() as usize];
        let mut dots = vec![Dot::default(); size[0] * size[1]];
        // which strokes cross each band of rows
        const BAND: usize = 16;
        let mut bands = vec![Vec::new(); size[1] / BAND + 1];
        for (k, m) in self.marks.iter().enumerate() {
            let a = ((m.lo[1] - lo[1]) / step).max(0.0) as usize / BAND;
            let b = ((m.hi[1] - lo[1]) / step).max(0.0) as usize / BAND;
            for band in bands.iter_mut().take(b + 1).skip(a) {
                band.push(k);
            }
        }
        par_rows(&mut dots, size[0], |j, row| {
            let y = lo[1] + (j as f32 + 0.5) * step;
            let mut wet: Vec<Wet> = (0..size[0])
                .map(|i| {
                    let (c, gold, inside) = self.ground([lo[0] + (i as f32 + 0.5) * step, y], 0.5 * step);
                    Wet { c, gold, h: 0.0, inside }
                })
                .collect();
            for &k in &bands[j / BAND] {
                let m = &self.marks[k];
                if y < m.lo[1] || y > m.hi[1] {
                    continue;
                }
                let a = ((m.lo[0] - lo[0]) / step).max(0.0) as usize;
                let b = (((m.hi[0] - lo[0]) / step).max(0.0) as usize).min(size[0]);
                for (i, w) in wet.iter_mut().enumerate().take(b).skip(a) {
                    m.stroke([lo[0] + (i as f32 + 0.5) * step, y], 0.5 * step, self.style == Style::Carved, w);
                }
            }
            for (i, (o, w)) in row.iter_mut().zip(&wet).enumerate() {
                let p = [lo[0] + (i as f32 + 0.5) * step, y];
                *o = self.age(p, step, w);
                o.cover = f32::from(w.inside);
            }
        });
        Page { size, from: lo, step, dots }
    }

    /// Six hundred years of candles, damp and settling walls.
    fn age(&self, p: P, px: f32, w: &Wet) -> Dot {
        if self.style == Style::Carved {
            return Dot { albedo: LIME, rough: 0.9, metal: 0.0, height: w.h, cover: 1.0 };
        }
        let q = [p[0], p[1], 7.7 + self.web.seed as f32 * 1.9];
        let grit = noise(mul(q, 260.0)) * ss(0.012, 0.004, px);
        // leaf is laid in small squares over red clay, and rubs through to it
        let rub = ss(0.30, 0.62, noise(mul(q, 3.1)) + 0.55 * noise(mul(q, 31.0)) + 0.35 * noise(mul(q, 120.0)));
        let gold = w.gold * (1.0 - 0.85 * rub);
        let bole = [0.235, 0.060, 0.026];
        let mut paint = mix(w.c, bole, w.gold);
        // the pigment lies thin here and thick there
        let thin = 0.5 + 0.5 * noise(mul(q, 14.0)) + 0.25 * noise(mul(q, 55.0));
        let paint2 = mix(paint, LIME, 0.015 + 0.075 * thin.clamp(0.0, 1.0));
        paint = mix(paint2, paint, w.gold);
        paint = mul(paint, 1.0 + 0.10 * grit);
        // flakes gone: bare plaster with a sharp edge
        let lost = fbm3(mul(q, 1.1)) + 0.45 * fbm3(mul(q, 6.0)) + 0.22 * noise(mul(q, 47.0));
        let bare = ss(0.78, 0.82, lost);
        let plaster = mul(LIME, 0.92 + 0.12 * grit + 0.10 * noise(mul(q, 21.0)));
        // hair cracks where the wall has moved
        let g = grains([p[0] * 1.35 + 0.10 * noise(mul(q, 5.0)), p[1] * 1.35 + 0.10 * noise(mul(q, 5.7)), q[2]]);
        let crack = ss(0.010, 0.002, g[0]) * ss(-0.1, 0.35, noise(mul(q, 1.7))) * ss(0.008, 0.003, px);
        let soot = 1.0 - 0.16 * ss(-0.2, 0.6, fbm3(mul(q, 0.55)));
        let c = mul(mix(paint, plaster, bare), soot * (1.0 - 0.55 * crack));
        let gold = gold * (1.0 - bare) * (1.0 - crack);
        let rough = lerp(0.86, 0.30 + 0.12 * thin.clamp(0.0, 1.0), gold);
        Dot { albedo: mix(c, mul(GOLD, 0.92 + 0.10 * grit), gold), rough, metal: gold, cover: 1.0, height: w.h * (1.0 - bare) - 0.0005 * bare - 0.0012 * crack + 0.000_10 * grit + 0.000_5 * noise(mul(q, 11.0)) }
    }
}

/// Half width of a drop.
fn drop(w: f32, t: f32) -> f32 {
    w * t.powf(0.75) * (1.0 - t).powf(0.42) * 1.75
}

/// Paint as it stands while more goes on.
struct Wet {
    c: V,
    gold: f32,
    h: f32,
    inside: bool,
}

impl Mark {
    /// One pixel of one stroke.
    fn stroke(&self, p: P, px: f32, cut: bool, w: &mut Wet) {
        if let Brush::Star(r, n, a0) = self.brush {
            return self.star(p, px, w, r, n, a0);
        }
        // nearest point of the path: how far along, which side
        let n = (self.pts.len() - 1) as f32;
        let (mut best, mut t, mut side, mut out) = (f32::MAX, 0.0, 1.0, [0.0, 1.0]);
        for (k, s) in self.pts.windows(2).enumerate() {
            let (e, q) = (sub(s[1], s[0]), sub(p, s[0]));
            let l2 = (e[0] * e[0] + e[1] * e[1]).max(1e-12);
            let u = ((q[0] * e[0] + q[1] * e[1]) / l2).clamp(0.0, 1.0);
            let d = sub(q, [e[0] * u, e[1] * u]);
            let d2 = d[0] * d[0] + d[1] * d[1];
            if d2 < best {
                best = d2;
                t = (k as f32 + u) / n;
                side = if e[0] * q[1] - e[1] * q[0] >= 0.0 { 1.0 } else { -1.0 };
                out = d;
            }
        }
        let dist = best.sqrt();
        let (half, leaf) = match self.brush {
            Brush::Stem(a, b) => (lerp(a, b, t), 0.0),
            Brush::Drop(w) => (drop(w, t), 0.0),
            Brush::Leaf(w, lobes) => {
                // lobes point forward
                let u = (t - 0.55 * dist / (w * 7.0)).max(0.0);
                let cut = (u * lobes + 0.15).fract();
                let full = (t.powf(0.55) * (1.0 - t).powf(0.75) * 1.95).min(1.0);
                (w * full * (0.58 + 0.42 * (1.0 - cut) * (0.35 + cut).min(1.0) * 1.9), 1.0)
            }
            Brush::Star(..) => (0.0, 0.0),
        };
        let q = [p[0], p[1], self.seed as f32 * 0.37];
        // an unsteady hand
        let mut d = dist - half + 0.0009 * noise(mul(q, 70.0));
        if let Brush::Drop(w) = self.brush {
            // true distance where the outline runs across the stroke, at its round end
            let slope = (drop(w, (t + 0.01).min(1.0)) - drop(w, (t - 0.01).max(0.0))) / (0.02 * self.long);
            d /= (1.0 + slope * slope).sqrt().min(6.0);
        }
        if d > 0.03 {
            return;
        }
        // lit from the upper left, all of it
        let out = on([0.0; 2], out, 1.0 / dist.max(1e-6));
        let facing = out[0] * -0.62 + out[1] * 0.78;
        let deep = 0.42 * ss(0.022, 0.0, d) * ss(0.35, -0.7, facing) * ss(0.004, 0.012, half);
        w.c = mul(w.c, 1.0 - deep * (1.0 - w.gold));
        // finer than the texel, it covers only part of it
        let part = (half / px).min(1.0) * if self.long < half { (half / px).min(1.0) } else { 1.0 };
        let cover = ss(px, -px, d) * part;
        if cover <= 0.0 {
            return;
        }
        let u = (dist / half.max(1e-5)).min(1.0);
        let hair = noise([t * 9.0, side * u * 6.0, self.seed as f32 * 1.7]) * 0.5 + 0.35 * noise([t * 25.0, side * u * 17.0, self.seed as f32]);
        let mut tone = 0.52 + 0.55 * facing * u + 0.16 * hair;
        if leaf > 0.0 {
            // the far half in shade, veins and a pale rib
            tone -= 0.20 * u - 0.12;
            tone += 0.45 * ss(0.0030 + px, 0.0008, dist) * ss(1.0, 0.8, t);
        }
        if let Brush::Drop(_) = self.brush {
            tone += 0.55 * (t - 0.55);
        }
        let ink = if tone < 0.5 { mix(self.ink[0], self.ink[1], ss(0.10, 0.50, tone)) } else { mix(self.ink[1], self.ink[2], ss(0.55, 1.05, tone)) };
        if cut {
            // undercut a little, round on top, veins and barbs following the shading
            let body = 0.95 * half.min(0.045) * (1.0 - u.powi(4)).max(0.0).sqrt();
            let vein = if leaf > 0.0 { 0.007 * (ss(0.010, 0.0, dist) - 0.8 * u * (t * 34.0).sin().abs()) - 0.012 * ss(0.6, 1.0, t) } else { 0.0 };
            w.h = lerp(w.h, (0.45 * w.h).min(0.022) + 0.014 + body + vein, cover);
            return;
        }
        // the line swells on the shaded side
        let lw = self.line * (0.75 + 0.55 * ss(0.3, -0.8, facing) + 0.25 * noise(mul(q, 26.0)));
        let rim = if self.line > 0.0 { ss(-lw - px, -lw + px, d) } else { 0.0 };
        let c = mix(ink, LINE, 0.88 * rim);
        w.c = mix(w.c, c, 0.97 * cover);
        let g = if self.gold { 1.0 - rim } else { 0.0 };
        w.gold = lerp(w.gold, g * ss(0.08, 0.30, tone), cover);
        w.h = lerp(w.h, if self.gold { 0.0011 * (1.0 - u * u).max(0.0).sqrt() } else { 0.000_12 * (1.0 + hair) }, cover);
    }

    /// Gilded points over a raised ground, each with a bright and a shaded side.
    fn star(&self, p: P, px: f32, w: &mut Wet, r: f32, n: f32, a0: f32) {
        let q = sub(p, self.pts[0]);
        let (rho, a) = (len(q), q[1].atan2(q[0]) - a0);
        let wedge = std::f32::consts::TAU / n;
        let k = (a / wedge).round();
        let b = a - k * wedge;
        // every other point is shorter
        let tip = if (k.rem_euclid(2.0)) > 0.5 && n > 6.5 { 0.66 * r } else { r };
        let (x, y) = (rho * b.cos(), rho * b.sin().abs());
        // from the tip to the notch between two points
        let notch = [0.36 * r * (wedge / 2.0).cos(), 0.36 * r * (wedge / 2.0).sin()];
        let e = sub(notch, [tip, 0.0]);
        let d = ((x - tip) * -e[1] + y * e[0]) / len(e);
        let d = -d;
        if d > 0.02 {
            return;
        }
        w.c = mul(w.c, 1.0 - 0.45 * ss(0.014, 0.0, d) * (1.0 - w.gold));
        let cover = ss(px, -px, d);
        let face = way(a0 + k * wedge + b.signum() * 1.2);
        let lit = face[0] * -0.62 + face[1] * 0.78;
        w.c = mix(w.c, self.ink[0], cover);
        w.gold = lerp(w.gold, 0.80 + 0.20 * lit, cover);
        w.h = lerp(w.h, 0.0035 * (-d / (0.25 * r)).clamp(0.0, 1.0), cover);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(seed: u32) -> Web {
        let mut edge = vec![[0.0, 0.0]];
        edge.extend((0..=20).map(|k| k as f32 / 20.0).map(|t| [0.2 + 3.2 * t * t, 6.5 * t]));
        edge.push([0.0, 6.5]);
        Web { edge, root: [0.0, 0.0], heart: [3.4, 6.5], seed, note: 1 }
    }

    #[test]
    fn scrolls_touch_their_parent_and_nothing_else() {
        for seed in 0..12 {
            let web = panel(seed);
            let m = Mural { web: web.clone(), style: Style::Vine, marks: Vec::new() };
            let room = Room::new(&web);
            let web_border = m.style.border();
            let all = m.scrolls(&room, 0.085, &mut Dice(seed, 0));
            assert!(all.len() >= 8, "{} scrolls", all.len());
            for (k, s) in all.iter().enumerate() {
                assert!(room.at(s.c) >= web_border + s.r, "seed {seed}: scroll {k} runs into the border");
                for (j, o) in all.iter().enumerate().take(k) {
                    let gap = len(sub(s.c, o.c)) - s.r - o.r;
                    if s.from == j {
                        assert!(gap.abs() < 1e-3 && s.turn == -o.turn, "seed {seed}: {k} does not grow from {j}");
                    } else {
                        assert!(gap > 0.0, "seed {seed}: {k} overlaps {j}");
                    }
                }
            }
        }
    }

    #[test]
    fn no_stroke_starts_on_the_border() {
        for seed in 0..6 {
            for style in Style::ALL {
                let m = grow(&panel(seed), style);
                let room = Room::new(&m.web);
                let out = m.marks.iter().filter(|m| m.pts.iter().any(|p| room.at(*p) < style.border() - 0.01)).count();
                assert_eq!(out, 0, "{} {seed}: {out} of {} strokes", style.name(), m.marks.len());
            }
        }
    }
}
