// SPDX-License-Identifier: MPL-2.0
//! Bas-relief: drawings that are carved into a wall and painted, as in an Egyptian tomb.
//!
//! A [`Bas`] is a wall in metres, y down, on which closed shapes are laid one over the other. Each
//! shape swells from its edge like a body under a chisel, grooves are cut into it and thin lines
//! painted on it. [`Bas::carve`] works the whole wall at any size: the relief, raised or sunk, the
//! chisel marks, the pigments with their brushwork, and what the centuries took off again.
use crate::field::par_rows;
use crate::mural::{Dot, Page};
use crate::sketch::{P, distance, path};
use crate::solid::{At, Matter, lerp, look, ss};

type V = [f32; 3];

/// Pigments, linear: soot, gypsum, ochres, copper frit and malachite.
#[allow(missing_docs)]
pub mod earth {
    use super::V;
    pub const BLACK: V = [0.022, 0.020, 0.019];
    pub const WHITE: V = [0.74, 0.70, 0.60];
    pub const RED: V = [0.33, 0.070, 0.030];
    /// The skin of men.
    pub const BODY: V = [0.36, 0.115, 0.050];
    /// The skin of women.
    pub const PALE: V = [0.62, 0.38, 0.150];
    pub const YELLOW: V = [0.63, 0.36, 0.080];
    pub const BLUE: V = [0.030, 0.130, 0.290];
    pub const SKY: V = [0.150, 0.330, 0.420];
    pub const GREEN: V = [0.055, 0.200, 0.115];
    pub const LEAF: V = [0.145, 0.290, 0.130];
    pub const GREY: V = [0.27, 0.30, 0.32];
    pub const TAN: V = [0.48, 0.31, 0.150];
    pub const BROWN: V = [0.130, 0.055, 0.026];
    pub const ROSE: V = [0.56, 0.25, 0.170];
    /// Gold leaf or, in granite, an inlay of electrum.
    pub const GOLD: V = [0.94, 0.65, 0.27];
    /// Not a pigment: a line that gives light ([`super::Bas::carve_lit`](crate::bas::Bas::carve_lit)).
    pub const GLOW: V = [0.21, 0.86, 0.80];
}

/// How the figures stand to the wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    /// The ground is cut away round them.
    Raised,
    /// They lie in pits with sharp edges and the wall stays: made for the sun.
    Sunk,
}

/// What the wall is cut from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rock {
    /// Limestone under a wash of plaster: takes paint.
    Limestone,
    /// Black granite, polished like a mirror: no paint holds, yellow becomes an inlay of gold.
    Granite,
}

/// The wall itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wall {
    /// Limestone or granite.
    pub rock: Rock,
    /// Raised or sunk.
    pub work: Work,
    /// How far the ground or the pits lie back, metres.
    pub deep: f32,
    /// Colour of the bare stone.
    pub stone: V,
    /// Wash on the ground between the figures.
    pub ground: V,
    /// How much paint there is: 1 is a painted wall, 0 bare stone.
    pub paint: f32,
    /// 0 is the day the painter left; 1 is forty-five centuries later.
    pub age: f32,
    /// Another wall of the same kind.
    pub seed: u32,
}

impl Wall {
    /// Black granite with figures sunk into it.
    pub fn granite() -> Self {
        Self { rock: Rock::Granite, work: Work::Sunk, deep: 0.008, paint: 0.0, age: 0.12, ..Self::default() }
    }
}

impl Default for Wall {
    fn default() -> Self {
        Self { rock: Rock::Limestone, work: Work::Raised, deep: 0.007, stone: [0.60, 0.50, 0.36], ground: [0.56, 0.49, 0.36], paint: 1.0, age: 0.45, seed: 1 }
    }
}

#[derive(Debug, Clone)]
enum Op {
    /// What follows belongs to one figure: it starts again from the bottom of its pit, or from a
    /// ledge that stands so many metres out from the wall.
    Figure(f32),
    Shape {
        rings: Vec<Vec<P>>,
        stroke: f32,
        paint: V,
        rise: f32,
        round: f32,
        lift: f32,
    },
    Groove {
        pts: Vec<P>,
        wide: f32,
        deep: f32,
    },
    Line {
        pts: Vec<P>,
        wide: f32,
        paint: V,
    },
}

/// Where a drawing in its own units goes on the wall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Its upper left corner, metres.
    pub at: P,
    /// Metres to the unit.
    pub scale: f32,
    /// Its width in units when it looks the other way, else 0.
    pub flip: f32,
}

impl Place {
    /// A point of the drawing on the wall.
    pub fn on(&self, p: P) -> P {
        let x = if self.flip > 0.0 { self.flip - p[0] } else { p[0] };
        [self.at[0] + x * self.scale, self.at[1] + p[1] * self.scale]
    }
}

/// A wall being worked.
#[derive(Debug, Clone)]
pub struct Bas {
    /// Width and height, metres.
    pub size: P,
    ops: Vec<Op>,
    place: Place,
    /// Height of a body over its edge, metres, for shapes that follow.
    pub rise: f32,
    /// How far in from its edge a body reaches that height, metres.
    pub round: f32,
    /// How far the ledge stands out on which the next figures are, metres; below 0 is a recess.
    pub ledge: f32,
}

impl Bas {
    /// A smooth wall.
    pub fn new(size: P) -> Self {
        Self { size, ops: Vec::new(), place: Place { at: [0.0; 2], scale: 1.0, flip: 0.0 }, rise: 0.003, round: 0.012, ledge: 0.0 }
    }

    /// Draws something in its own units at a place on the wall.
    pub fn at<T>(&mut self, place: Place, what: impl FnOnce(&mut Self) -> T) -> T {
        let old = std::mem::replace(&mut self.place, place);
        let out = what(self);
        self.place = old;
        out
    }

    /// Where drawings go now.
    pub fn place(&self) -> Place {
        self.place
    }

    /// The next shapes are one figure.
    pub fn figure(&mut self) {
        self.ops.push(Op::Figure(self.ledge));
    }

    /// A body: an SVG path in the units of the place. More than one `M` makes holes.
    pub fn body(&mut self, d: &str, paint: V) {
        let rings = rings(d);
        self.rings(rings, 0.0, paint);
    }

    /// A body given as points.
    pub fn shape(&mut self, edge: &[P], paint: V) {
        self.rings(vec![edge.to_vec()], 0.0, paint);
    }

    /// A rod or a band along a line, `wide` units wide.
    pub fn rod(&mut self, d: &str, wide: f32, paint: V) {
        self.rings(rings(d), wide, paint);
    }

    /// A rod along points.
    pub fn band(&mut self, pts: &[P], wide: f32, paint: V) {
        self.rings(vec![pts.to_vec()], wide, paint);
    }

    fn rings(&mut self, rings: Vec<Vec<P>>, wide: f32, paint: V) {
        let at = self.place;
        let rings = rings.into_iter().map(|r| r.into_iter().map(|p| at.on(p)).collect()).collect();
        self.ops.push(Op::Shape { rings, stroke: wide * at.scale, paint, rise: self.rise, round: self.round, lift: 0.0 });
    }

    /// Lays the last shape this much higher than what is under it, metres.
    pub fn lift(&mut self, by: f32) {
        if let Some(Op::Shape { lift, .. }) = self.ops.last_mut() {
            *lift = by;
        }
    }

    /// A groove cut with the point of a chisel.
    pub fn groove(&mut self, d: &str, wide: f32, deep: f32) {
        for r in rings(d) {
            self.score(&r, wide, deep);
        }
    }

    /// A groove along points; `deep` in metres.
    pub fn score(&mut self, pts: &[P], wide: f32, deep: f32) {
        let at = self.place;
        self.ops.push(Op::Groove { pts: pts.iter().map(|p| at.on(*p)).collect(), wide: wide * at.scale, deep });
    }

    /// A painted line.
    pub fn line(&mut self, d: &str, wide: f32, paint: V) {
        for r in rings(d) {
            self.stripe(&r, wide, paint);
        }
    }

    /// A painted line along points.
    pub fn stripe(&mut self, pts: &[P], wide: f32, paint: V) {
        let at = self.place;
        self.ops.push(Op::Line { pts: pts.iter().map(|p| at.on(*p)).collect(), wide: wide * at.scale, paint });
    }

    /// How many bodies, grooves and lines there are.
    pub fn strokes(&self) -> usize {
        self.ops.iter().filter(|o| !matches!(o, Op::Figure(_))).count()
    }

    /// Works the wall. `step` is metres to the texel; row 0 of the page is the foot of the wall and
    /// `height` is 0 at the old surface.
    pub fn carve(&self, wall: &Wall, step: f32) -> Page {
        self.carve_lit(wall, step).0
    }

    /// The same, and how strongly each texel shines by itself, 0 to 1, where something was drawn
    /// with [`earth::GLOW`].
    pub fn carve_lit(&self, wall: &Wall, step: f32) -> (Page, Vec<f32>) {
        let (w, h) = ((self.size[0] / step).round() as usize, (self.size[1] / step).round() as usize);
        let mut bench = Bench::new(w, h, step, wall.rock);
        // a raised figure stands on the ground, a sunk one on the floor of its pit
        for op in &self.ops {
            bench.lay(op);
        }
        let rim = if wall.work == Work::Sunk { distance(&bench.over.iter().map(|c| if *c > 0.5 { 0.0 } else { 1.0 }).collect::<Vec<_>>(), w, h) } else { Vec::new() };
        let mut dots = vec![Dot::default(); w * h];
        par_rows(&mut dots, w, |j, row| {
            let y = h - 1 - j;
            for (x, dot) in row.iter_mut().enumerate() {
                let q = y * w + x;
                let rim = if rim.is_empty() { 0.0 } else { rim[q] * step };
                *dot = finish(wall, [x as f32 * step, y as f32 * step], step, &Spot { over: bench.over[q], high: bench.high[q], hue: bench.hue[q], gild: bench.gild[q], rim, base: bench.base[q] });
            }
        });
        let glow = (0..w * h).map(|n| bench.gild[(h - 1 - n / w) * w + n % w][1]).collect();
        (Page { size: [w, h], from: [0.0; 2], step, dots }, glow)
    }
}

/// Noise from 0 to 1.
fn noise(p: V) -> f32 {
    (0.5 + 0.62 * crate::solid::noise(p)).clamp(0.0, 1.0)
}
/// Three octaves of it.
fn fbm3(p: V) -> f32 {
    (0.5 + 0.40 * crate::solid::fbm3(p)).clamp(0.0, 1.0)
}

/// Every piece of a path that starts with its own `M`.
pub(crate) fn rings(d: &str) -> Vec<Vec<P>> {
    d.split('M').filter(|s| !s.trim().is_empty()).map(|s| path(&format!("M{s}"))).collect()
}

/// What lies on one texel.
struct Spot {
    over: f32,
    high: f32,
    hue: V,
    gild: [f32; 2],
    /// Metres to the edge of the figure.
    rim: f32,
    /// How far the ledge under the figure stands out.
    base: f32,
}

/// One texel of the finished wall: `over` is 1 on a figure, `high` its relief over the ground.
fn finish(wall: &Wall, p: P, step: f32, spot: &Spot) -> Dot {
    if wall.rock == Rock::Granite {
        return granite(wall, p, step, spot);
    }
    let Spot { over, high, hue, gild, rim, base: ledge } = *spot;
    let s = wall.seed as f32 * 17.3;
    let n = |f: f32, z: f32| noise([p[0] * f, p[1] * f, z + s]);
    // the surface was dressed with a flat chisel and rubbed down
    let lay = p[0] * 0.8 + p[1] * 0.6 + 0.03 * n(9.0, 1.0);
    let tool = (noise([lay * 150.0, (p[1] - 0.75 * p[0]) * 24.0, 2.0 + s]) - 0.5) * 0.00022;
    let wave = (n(2.6, 3.0) - 0.5) * 0.0035 + (n(11.0, 4.0) - 0.5) * 0.0007;
    let sunk = wall.work == Work::Sunk;
    // edges are never as sharp as they were
    let mut height = wave + tool * if over > 0.5 { 0.45 } else { 1.0 };
    height += if sunk { -over * wall.deep + high * ss(0.0, 0.0012, rim).max(1.0 - over) } else { -wall.deep + high };
    // pigment: coarse frit for the blues and greens, fine earth for the rest, all put on by brush
    let cool = ss(0.0, 0.10, hue[2].max(hue[1]) - hue[0]) * over;
    let brush = noise([p[0] * 55.0, p[1] * 420.0, 5.0 + s]) - 0.5;
    let patch = fbm3([p[0] * 7.0, p[1] * 7.0, 6.0 + s]) - 0.5;
    let grit = noise([p[0] / step.max(0.0007), p[1] / step.max(0.0007), 7.0 + s]) - 0.5;
    let base = [0, 1, 2].map(|k| lerp(wall.ground[k], hue[k], over));
    let mut c = base.map(|c| (c * (1.0 + 0.24 * brush + 0.55 * patch + (0.10 + 0.40 * cool) * grit)).max(0.004));
    // stone under it
    let bed = fbm3([p[0] * 2.2, p[1] * 11.0, 8.0 + s]) - 0.5;
    let fossil = ss(0.72, 0.80, n(140.0, 9.0));
    let bare: V = [0, 1, 2].map(|k| wall.stone[k] * (1.0 + 0.40 * bed + 0.16 * grit - 0.13 * fossil) * [1.0, 0.985, 0.95][k]);
    // rubbed off where it stands out, flaked off in patches, thin everywhere
    let age = wall.age.clamp(0.0, 1.0);
    let flake = 0.55 * fbm3([p[0] * 9.0, p[1] * 9.0, 11.0 + s]) + 0.30 * n(70.0, 12.0) + 0.15 * n(300.0, 13.0);
    let proud = if sunk { 1.0 - over } else { over * ss(0.001, 0.005, high) };
    let low = ss(0.45, 1.0, n(1.3, 14.0));
    let limit = 0.86 - 0.36 * age - 0.05 * proud * age - 0.13 * low * age;
    let gone = ss(limit, limit + 0.022, flake);
    let thin = (0.05 + 0.24 * age) * ss(0.35, 0.75, n(420.0, 15.0) * 0.5 + 0.5 * n(30.0, 16.0));
    let paint = wall.paint * (1.0 - gone) * (1.0 - thin);
    // soot and dust
    let dust = age * (0.10 + 0.30 * fbm3([p[0] * 3.0, p[1] * 3.0, 17.0 + s]));
    let dirt = [0.30, 0.215, 0.130];
    c = [0, 1, 2].map(|k| lerp(lerp(bare[k], c[k], paint), dirt[k], dust * 0.8));
    height += 0.00022 * paint;
    // here and there the skin of the wall has come away
    let loss = 0.62 * fbm3([p[0] * 2.6, p[1] * 2.6, 19.0 + s]) + 0.26 * n(14.0, 20.0) + 0.12 * n(60.0, 21.0);
    let limit = 0.90 - 0.20 * age;
    let lost = ss(limit, limit + 0.010, loss);
    if lost > 0.0 {
        let rough = 0.007 * (fbm3([p[0] * 34.0, p[1] * 34.0, 22.0 + s]) - 0.5);
        height = lerp(height, height.min(-wall.deep) - 0.0035 + rough, lost);
        c = [0, 1, 2].map(|k| lerp(c[k], bare[k] * 0.94, lost));
    }
    // hair cracks
    let bend = [p[0] + 0.10 * (n(3.0, 23.0) - 0.5) + 0.016 * (n(24.0, 24.0) - 0.5), p[1] + 0.10 * (n(3.0, 25.0) - 0.5) + 0.016 * (n(24.0, 26.0) - 0.5)];
    let crack = (noise([bend[0] * 1.6, bend[1] * 0.45, 27.0 + s]) - 0.5).abs() / 1.6;
    let open = age * ss(0.52, 0.66, n(1.7, 28.0)) * (1.0 - ss(0.0003, 0.0011 + step * 0.5, crack * 0.6));
    height -= 0.003 * open;
    c = c.map(|c| c * (1.0 - 0.75 * open));
    let leaf = gild[0] * paint * (1.0 - lost);
    c = [0, 1, 2].map(|k| lerp(c[k], earth::GOLD[k] * (0.9 + 0.2 * patch), leaf));
    Dot { albedo: c, rough: lerp(lerp(0.90, 0.82, paint * (1.0 - cool)), 0.30, leaf), metal: leaf, height: height + ledge, cover: 1.0 }
}

/// The same for polished granite.
fn granite(wall: &Wall, p: P, step: f32, spot: &Spot) -> Dot {
    let Spot { over, high, gild, rim, .. } = *spot;
    let s = wall.seed as f32 * 17.3;
    let at = At { p: [p[0], p[1], 0.0], half: [8.0, 8.0, 0.5], seed: wall.seed, px: step, tint: Some([0.30, 0.31, 0.34]), ..At::default() };
    let rock = look(Matter::Granite, &at);
    // the floor of what is cut was never polished
    let cut = if wall.work == Work::Sunk { over } else { 1.0 - over };
    let mut c = rock.albedo.map(|c| c * lerp(0.055, 0.15, cut) + 0.003);
    let mut rough = lerp(0.12, 0.46, cut) + 0.10 * noise([p[0] * 60.0, p[1] * 60.0, 2.0 + s]);
    let mut height = if wall.work == Work::Sunk { -over * wall.deep + high * ss(0.0, 0.0012, rim).max(1.0 - over) } else { -wall.deep + high };
    // dust lies in the cuts and in a veil over the rest
    let veil = wall.age * (0.30 * cut + 0.45 * fbm3([p[0] * 2.0, p[1] * 2.0, 5.0 + s]).powi(2));
    c = [0, 1, 2].map(|k| lerp(c[k], [0.20, 0.155, 0.100][k], veil));
    rough = lerp(rough, 0.9, veil);
    // chips along the edges of the slab's old wounds
    let chip = ss(0.80 - 0.10 * wall.age, 0.86, 0.7 * fbm3([p[0] * 5.0, p[1] * 5.0, 7.0 + s]) + 0.3 * noise([p[0] * 40.0, p[1] * 40.0, 8.0 + s]));
    height -= 0.004 * chip * noise([p[0] * 120.0, p[1] * 120.0, 9.0 + s]);
    c = c.map(|c| lerp(c, 0.10, chip * 0.8));
    rough = lerp(rough, 0.8, chip);
    let gold = gild[0] * (1.0 - chip);
    let hue = 0.88 + 0.24 * noise([p[0] * 25.0, p[1] * 25.0, 11.0 + s]);
    c = [0, 1, 2].map(|k| lerp(c[k], earth::GOLD[k] * hue, gold));
    c = [0, 1, 2].map(|k| lerp(c[k], earth::GLOW[k] * 0.6, gild[1]));
    Dot { albedo: c, rough: lerp(lerp(rough, 0.24, gold), 0.12, gild[1]), metal: gold, height, cover: 1.0 }
}

/// Whether a pigment is gold and whether it shines.
fn precious(paint: &V, rock: Rock) -> [f32; 2] {
    [f32::from(*paint == earth::GOLD || (rock == Rock::Granite && *paint == earth::YELLOW)), f32::from(*paint == earth::GLOW)]
}

/// The wall while the figures go up: one entry a texel, row 0 at the top.
struct Bench {
    w: usize,
    h: usize,
    step: f32,
    rock: Rock,
    over: Vec<f32>,
    high: Vec<f32>,
    hue: Vec<V>,
    /// Gold and light.
    gild: Vec<[f32; 2]>,
    owner: Vec<u32>,
    base: Vec<f32>,
    figure: u32,
    ledge: f32,
}

impl Bench {
    fn new(w: usize, h: usize, step: f32, rock: Rock) -> Self {
        let n = w * h;
        Self { w, h, step, rock, over: vec![0.0; n], high: vec![0.0; n], hue: vec![[0.0; 3]; n], gild: vec![[0.0; 2]; n], owner: vec![0; n], base: vec![0.0; n], figure: 1, ledge: 0.0 }
    }

    fn lay(&mut self, op: &Op) {
        match op {
            Op::Figure(ledge) => {
                self.figure += 1;
                self.ledge = *ledge;
            }
            Op::Shape { rings, stroke, paint, rise, round, lift } => {
                let Some((from, size, mask)) = self.cover(rings, *stroke) else { return };
                let (w, h) = (size[0], size[1]);
                // a large body lies on what is under it and hides it; a small thing follows it
                let small = (w.min(h) - 4) as f32 * self.step < 0.045;
                let (mut sum, mut all) = (0.0, 0.0);
                if !small {
                    for y in 0..h {
                        for x in 0..w {
                            let (gx, gy) = (from[0] + x as i32, from[1] + y as i32);
                            if mask[y * w + x] > 0.5 && gx >= 0 && gy >= 0 && gx < self.w as i32 && gy < self.h as i32 {
                                let q = gy as usize * self.w + gx as usize;
                                sum += if self.owner[q] == self.figure { self.high[q] } else { 0.0 };
                                all += 1.0;
                            }
                        }
                    }
                }
                let mean = sum / f32::max(all, 1.0);
                // half a texel is given back, or a thin line would have no height
                let deep = distance(&mask.iter().map(|c| if *c < 0.5 { 1.0 } else { 0.0 }).collect::<Vec<_>>(), w, h);
                for y in 1..h - 1 {
                    for x in 1..w - 1 {
                        let a = mask[y * w + x];
                        if a <= 0.0 {
                            continue;
                        }
                        let (gx, gy) = (from[0] + x as i32, from[1] + y as i32);
                        if gx < 0 || gy < 0 || gx >= self.w as i32 || gy >= self.h as i32 {
                            continue;
                        }
                        let q = gy as usize * self.w + gx as usize;
                        let t = ((deep[y * w + x] - 0.5).max(0.0) * self.step / round.max(1e-6)).min(1.0);
                        let under = match (small, self.owner[q] == self.figure) {
                            (true, true) => self.high[q] * 0.90,
                            (true, false) => 0.0,
                            _ => mean * 0.72,
                        };
                        let top = under + lift + rise * (0.30 + 0.70 * (1.0 - (1.0 - t) * (1.0 - t)).sqrt());
                        self.high[q] = lerp(self.high[q], top, a);
                        let old = self.over[q];
                        let all = a + old * (1.0 - a);
                        for (k, c) in paint.iter().enumerate() {
                            self.hue[q][k] = lerp(self.hue[q][k], *c, a / all);
                        }
                        for (g, c) in self.gild[q].iter_mut().zip(precious(paint, self.rock)) {
                            *g = lerp(*g, c, a);
                        }
                        self.over[q] = all;
                        self.base[q] = lerp(self.base[q], self.ledge, a);
                        if a > 0.5 {
                            self.owner[q] = self.figure;
                        }
                    }
                }
            }
            Op::Groove { pts, wide, deep } => {
                self.along(pts, *wide, |b, q, a| b.high[q] -= deep * a * b.over[q]);
            }
            Op::Line { pts, wide, paint } => {
                self.along(pts, *wide, |b, q, a| {
                    for (k, c) in paint.iter().enumerate() {
                        b.hue[q][k] = lerp(b.hue[q][k], *c, a);
                    }
                    for (g, c) in b.gild[q].iter_mut().zip(precious(paint, b.rock)) {
                        *g = lerp(*g, c, a);
                    }
                    b.over[q] = b.over[q].max(a);
                });
            }
        }
    }

    /// How much of each texel a shape covers, with a margin of one texel round it.
    fn cover(&self, rings: &[Vec<P>], stroke: f32) -> Option<([i32; 2], [usize; 2], Vec<f32>)> {
        let k = 1.0 / self.step;
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in rings.iter().flatten() {
            for c in 0..2 {
                (lo[c], hi[c]) = (lo[c].min((p[c] - stroke * 0.5) * k), hi[c].max((p[c] + stroke * 0.5) * k));
            }
        }
        if hi[0] < 0.0 || hi[1] < 0.0 || lo[0] > self.w as f32 || lo[1] > self.h as f32 || lo[0] > hi[0] {
            return None;
        }
        let from = lo.map(|c| c.floor() as i32 - 2);
        let size = [0, 1].map(|c| (hi[c].ceil() as i32 + 2 - from[c]) as usize);
        let mut mask = vec![0.0f32; size[0] * size[1]];
        let here = |p: P| [p[0] * k - from[0] as f32, p[1] * k - from[1] as f32];
        if stroke > 0.0 {
            let r = stroke * 0.5 * k;
            for ring in rings {
                for s in ring.windows(2) {
                    segment(here(s[0]), here(s[1]), r + 1.0, size, |q, d| mask[q] = mask[q].max((r - d + 0.5).clamp(0.0, 1.0)));
                }
            }
            return Some((from, size, mask));
        }
        const ROWS: usize = 4;
        let mut cross: Vec<f32> = Vec::new();
        for y in 0..size[1] * ROWS {
            let v = (y as f32 + 0.5) / ROWS as f32;
            cross.clear();
            for ring in rings {
                for i in 0..ring.len() {
                    let (a, b) = (here(ring[i]), here(ring[(i + 1) % ring.len()]));
                    if (a[1] <= v) != (b[1] <= v) {
                        cross.push(a[0] + (b[0] - a[0]) * (v - a[1]) / (b[1] - a[1]));
                    }
                }
            }
            cross.sort_by(f32::total_cmp);
            for pair in cross.chunks_exact(2) {
                for x in pair[0] as usize..(pair[1].ceil() as usize).min(size[0]) {
                    let part = (pair[1].min(x as f32 + 1.0) - pair[0].max(x as f32)).max(0.0);
                    mask[y / ROWS * size[0] + x] += part / ROWS as f32;
                }
            }
        }
        Some((from, size, mask))
    }

    /// Every texel a line touches and how much, 1 along its middle.
    fn along(&mut self, pts: &[P], wide: f32, mut what: impl FnMut(&mut Self, usize, f32)) {
        let k = 1.0 / self.step;
        let r = (wide * 0.5 * k).max(0.35);
        let size = [self.w, self.h];
        let mut hit: std::collections::BTreeMap<usize, f32> = std::collections::BTreeMap::new();
        for s in pts.windows(2) {
            segment([s[0][0] * k, s[0][1] * k], [s[1][0] * k, s[1][1] * k], r + 1.0, size, |q, d| {
                let a = (r - d + 0.5).clamp(0.0, 1.0);
                if a > 0.0 {
                    let c = hit.entry(q).or_insert(0.0);
                    *c = c.max(a);
                }
            });
        }
        for (q, a) in hit {
            what(self, q, a);
        }
    }
}

/// Distance to a segment for every texel within `r` of it.
fn segment(a: P, b: P, r: f32, size: [usize; 2], mut what: impl FnMut(usize, f32)) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
    let from = [0, 1].map(|c| (a[c].min(b[c]) - r).max(0.0) as usize);
    let to = [0, 1].map(|c| ((a[c].max(b[c]) + r + 1.0).max(0.0) as usize).min(size[c]));
    for y in from[1]..to[1] {
        for x in from[0]..to[0] {
            let e = [x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]];
            let t = ((e[0] * d[0] + e[1] * d[1]) / l).clamp(0.0, 1.0);
            let s = (e[0] - d[0] * t).hypot(e[1] - d[1] * t);
            if s <= r {
                what(y * size[0] + x, s);
            }
        }
    }
}
