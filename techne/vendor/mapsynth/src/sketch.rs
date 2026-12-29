// SPDX-License-Identifier: MPL-2.0
//! Pictures drawn with curves, for stained glass and for painted walls.
//!
//! A [`Sketch`] is a drawing in its own units, y down, made as a glazier makes a window: closed
//! shapes of coloured glass, one over the other, then brown paint on them, in lines that swell and
//! taper and in soft shade. Shapes and lines are given as SVG paths. Nothing here is an image:
//! [`Sketch::glaze`] makes it into glass at any size, with a lead round every piece, wherever two
//! different pieces meet.
use crate::field::par_rows;
use crate::mural::{Dot, Page};
use crate::rng::Rng;
use crate::solid::{fbm3, hash, lerp, noise, ss, unit};

type V = [f32; 3];
/// A point, x to the right and y down.
pub type P = [f32; 2];

/// Colours of glass: the light each lets through, linear.
#[allow(missing_docs)]
pub mod hue {
    use super::V;
    pub const RUBY: V = [0.60, 0.012, 0.018];
    pub const ROSE: V = [0.72, 0.20, 0.22];
    pub const BLUE: V = [0.016, 0.050, 0.52];
    pub const DEEP: V = [0.012, 0.022, 0.26];
    pub const AZURE: V = [0.055, 0.25, 0.74];
    pub const SKY: V = [0.24, 0.52, 0.84];
    pub const GREEN: V = [0.020, 0.27, 0.060];
    pub const OLIVE: V = [0.22, 0.30, 0.045];
    pub const TEAL: V = [0.020, 0.31, 0.28];
    pub const GOLD: V = [0.88, 0.46, 0.040];
    pub const LEMON: V = [0.92, 0.70, 0.17];
    pub const AMBER: V = [0.62, 0.22, 0.022];
    pub const WHITE: V = [0.80, 0.84, 0.74];
    pub const PEARL: V = [0.62, 0.71, 0.73];
    pub const VIOLET: V = [0.24, 0.055, 0.36];
    pub const PLUM: V = [0.30, 0.050, 0.13];
    pub const FLESH: V = [0.80, 0.53, 0.38];
    pub const TAN: V = [0.58, 0.34, 0.17];
    pub const BROWN: V = [0.25, 0.105, 0.040];
    pub const GREY: V = [0.36, 0.37, 0.38];
}

#[derive(Debug, Clone)]
enum Op {
    /// What follows is painted only on glass set after this.
    Group,
    Fill {
        edge: Vec<P>,
        hue: V,
        lead: f32,
        wash: f32,
    },
    Dab {
        edge: Vec<P>,
        hue: V,
    },
    /// `soft` 0 is a brush line, more is shade that wide; `side` keeps it to one side of the line.
    Line {
        pts: Vec<P>,
        wide: Vec<f32>,
        dark: f32,
        soft: bool,
        side: f32,
    },
    Cut {
        pts: Vec<P>,
        wide: f32,
    },
    /// A line of gold.
    Gild {
        pts: Vec<P>,
        wide: Vec<f32>,
    },
    /// What follows stays inside this outline.
    Mask(Option<Vec<P>>),
    /// Many pieces in one outline, broken like crazy paving with cells of `cell`.
    Crazy {
        edge: Vec<P>,
        cell: P,
        hues: Vec<V>,
        lead: f32,
    },
}

/// A place to draw: turned, scaled and mirrored.
#[derive(Debug, Clone, Copy)]
struct Frame([f32; 6]);

impl Frame {
    fn at(&self, p: P) -> P {
        let m = self.0;
        [m[0] * p[0] + m[2] * p[1] + m[4], m[1] * p[0] + m[3] * p[1] + m[5]]
    }
    fn scale(&self) -> f32 {
        let m = self.0;
        (m[0] * m[3] - m[1] * m[2]).abs().sqrt()
    }
    fn then(&self, o: &Frame) -> Frame {
        let (a, b) = (self.0, o.0);
        let e = self.at([b[4], b[5]]);
        Frame([a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1], a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3], e[0], e[1]])
    }
}

/// A drawing.
#[derive(Debug, Clone)]
pub struct Sketch {
    /// Width and height in its own units.
    pub size: P,
    ops: Vec<Op>,
    frames: Vec<Frame>,
    dice: Rng,
    /// Width of the leads that follow, in units of the whole drawing.
    pub lead: f32,
    /// Thin brown paint laid over every piece that follows; lights are wiped out of it.
    pub wash: f32,
}

/// Reads an SVG path: M L H V C S Q Z, and small letters. Curves become short lines.
pub fn path(d: &str) -> Vec<P> {
    let mut nums: Vec<(char, Vec<f32>)> = Vec::new();
    let mut word = String::new();
    let end = |word: &mut String, nums: &mut Vec<(char, Vec<f32>)>| {
        if !word.is_empty() {
            let v = word.parse().unwrap_or_else(|_| panic!("not a number in a path: {word}"));
            nums.last_mut().expect("a path starts with a letter").1.push(v);
            word.clear();
        }
    };
    for c in d.chars() {
        match c {
            'a'..='z' | 'A'..='Z' => {
                end(&mut word, &mut nums);
                nums.push((c, Vec::new()));
            }
            '-' => {
                end(&mut word, &mut nums);
                word.push(c);
            }
            '.' if word.contains('.') => {
                end(&mut word, &mut nums);
                word.push(c);
            }
            '0'..='9' | '.' => word.push(c),
            _ => end(&mut word, &mut nums),
        }
    }
    end(&mut word, &mut nums);
    let (mut pts, mut at, mut last): (Vec<P>, P, P) = (Vec::new(), [0.0; 2], [0.0; 2]);
    for (c, v) in nums {
        let rel = c.is_ascii_lowercase();
        let mut i = 0;
        let few = match c.to_ascii_uppercase() {
            'M' | 'L' => 2,
            'H' | 'V' => 1,
            'C' => 6,
            'S' | 'Q' => 4,
            'Z' => continue,
            _ => panic!("no such letter in a path: {c}"),
        };
        assert!(v.len() % few == 0 && !v.is_empty(), "numbers missing after {c} in {d}");
        while i < v.len() {
            let o = if rel { at } else { [0.0; 2] };
            let q = |k: usize| [v[i + k] + o[0], v[i + k + 1] + o[1]];
            let curve = |a: P, b: P, c: P, d: P, pts: &mut Vec<P>| {
                for n in 1..=14 {
                    let t = n as f32 / 14.0;
                    let s = 1.0 - t;
                    pts.push([0, 1].map(|k| s * s * s * a[k] + 3.0 * s * s * t * b[k] + 3.0 * s * t * t * c[k] + t * t * t * d[k]));
                }
            };
            match c.to_ascii_uppercase() {
                'M' | 'L' => {
                    at = q(0);
                    last = at;
                    pts.push(at);
                }
                'H' => {
                    at[0] = v[i] + o[0];
                    last = at;
                    pts.push(at);
                }
                'V' => {
                    at[1] = v[i] + o[1];
                    last = at;
                    pts.push(at);
                }
                'C' => {
                    let e = [q(0), q(2), q(4)];
                    curve(at, e[0], e[1], e[2], &mut pts);
                    (last, at) = (e[1], e[2]);
                }
                'S' => {
                    let e = [[2.0 * at[0] - last[0], 2.0 * at[1] - last[1]], q(0), q(2)];
                    curve(at, e[0], e[1], e[2], &mut pts);
                    (last, at) = (e[1], e[2]);
                }
                _ => {
                    let (b, e) = (q(0), q(2));
                    let t = |a: P| [0, 1].map(|k| a[k] + (b[k] - a[k]) * 2.0 / 3.0);
                    curve(at, t(at), t(e), e, &mut pts);
                    (last, at) = (b, e);
                }
            }
            i += few;
        }
    }
    pts
}

/// `n` points at even steps along a line.
pub fn even(pts: &[P], n: usize) -> Vec<P> {
    let mut run = vec![0.0f32];
    for w in pts.windows(2) {
        run.push(run[run.len() - 1] + (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]));
    }
    let all = run[run.len() - 1];
    let mut k = 0;
    (0..n)
        .map(|i| {
            let s = all * i as f32 / (n - 1) as f32;
            while k + 2 < run.len() && run[k + 1] < s {
                k += 1;
            }
            let t = ((s - run[k]) / (run[k + 1] - run[k]).max(1e-9)).clamp(0.0, 1.0);
            [0, 1].map(|c| lerp(pts[k][c], pts[k + 1][c], t))
        })
        .collect()
}

impl Sketch {
    /// An empty drawing.
    pub fn new(size: P, seed: u64) -> Self {
        Self { size, ops: Vec::new(), frames: vec![Frame([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])], dice: Rng::new(seed), lead: 0.8, wash: 0.0 }
    }
    fn frame(&self) -> Frame {
        self.frames[self.frames.len() - 1]
    }
    /// Draws something in a frame of its own, at `p`, `scale` times as large (a negative first
    /// scale mirrors it) and turned clockwise by `turn` radians.
    pub fn at<T>(&mut self, p: P, scale: P, turn: f32, what: impl FnOnce(&mut Self) -> T) -> T {
        let (s, c) = turn.sin_cos();
        let f = Frame([c * scale[0], s * scale[0], -s * scale[1], c * scale[1], p[0], p[1]]);
        self.frames.push(self.frame().then(&f));
        let out = what(self);
        self.frames.pop();
        out
    }
    /// A random number between two others.
    pub fn roll(&mut self, a: f32, b: f32) -> f32 {
        self.dice.range(a, b)
    }
    /// Paint that follows stays on the glass that follows.
    pub fn group(&mut self) {
        self.ops.push(Op::Group);
    }
    fn put(&self, pts: &[P]) -> Vec<P> {
        let f = self.frame();
        pts.iter().map(|p| f.at(*p)).collect()
    }
    /// A piece of glass.
    pub fn glass(&mut self, d: &str, hue: V) {
        self.pane(&path(d), hue);
    }
    /// A piece of glass from its corners.
    pub fn pane(&mut self, edge: &[P], hue: V) {
        self.ops.push(Op::Fill { edge: self.put(edge), hue, lead: self.lead, wash: self.wash });
    }
    /// A field of many small pieces, from the first colour at its top to the last at its foot.
    pub fn mosaic(&mut self, edge: &[P], cell: P, hues: &[V]) {
        let k = self.frame().scale();
        self.ops.push(Op::Crazy { edge: self.put(edge), cell: cell.map(|c| c * k), hues: hues.to_vec(), lead: self.lead });
    }
    /// A change of colour with no lead round it, as enamel or silver stain makes.
    pub fn dab(&mut self, d: &str, hue: V) {
        self.stain(&path(d), hue);
    }
    /// As [`Self::dab`], from corners.
    pub fn stain(&mut self, edge: &[P], hue: V) {
        self.ops.push(Op::Dab { edge: self.put(edge), hue });
    }
    /// A brush line that swells in the middle.
    pub fn line(&mut self, d: &str, wide: f32) {
        self.brush(&path(d), wide, |t| 0.30 + 0.70 * (std::f32::consts::PI * t).sin().max(0.0).powf(0.6), 1.0);
    }
    /// A line of one width.
    pub fn pen(&mut self, d: &str, wide: f32) {
        self.brush(&path(d), wide, |_| 1.0, 1.0);
    }
    /// A brush line; `press` gives its width at each part of the way.
    pub fn brush(&mut self, pts: &[P], wide: f32, press: impl Fn(f32) -> f32, dark: f32) {
        let pts = self.put(&even(pts, pts.len().clamp(8, 48)));
        let (n, k) = (pts.len(), self.frame().scale() * wide);
        let wide = (0..n).map(|i| k * press(i as f32 / (n - 1) as f32)).collect();
        self.ops.push(Op::Line { pts, wide, dark, soft: false, side: 0.0 });
    }
    /// Soft shade along a line, `wide` to where it ends.
    pub fn shade(&mut self, d: &str, wide: f32, dark: f32) {
        self.mist(&path(d), wide, dark, 0.0);
    }
    /// Soft shade on one side of a line: 1 to the right of its course, -1 to the left, 0 both.
    pub fn mist(&mut self, pts: &[P], wide: f32, dark: f32, side: f32) {
        let f = self.frame();
        let flip = (f.0[0] * f.0[3] - f.0[1] * f.0[2]).signum();
        let pts = self.put(&even(pts, pts.len().clamp(6, 24)));
        let (n, k) = (pts.len(), f.scale() * wide);
        let wide = (0..n).map(|i| k * (0.35 + 0.65 * (std::f32::consts::PI * (i as f32 + 0.5) / n as f32).sin())).collect();
        self.ops.push(Op::Line { pts, wide, dark, soft: true, side: side * flip });
    }
    /// A fold of cloth: a line that starts full and runs out, with shade on its right (1) or left (-1).
    pub fn fold(&mut self, d: &str, wide: f32, side: f32) {
        self.crease(&path(d), wide, side);
    }
    fn crease(&mut self, pts: &[P], wide: f32, side: f32) {
        self.mist(pts, wide * 8.0, 0.80, side);
        self.mist(pts, wide * 3.0, 0.45, 0.0);
        self.mist(pts, wide * 6.0, -0.85, -side);
        self.brush(pts, wide, |t| (1.0 - t).powf(0.55) * (0.45 + 0.55 * ss(0.0, 0.18, t)) + 0.05, 1.0);
    }
    /// Many folds between two, from the line `a` to the line `b`, no two alike.
    pub fn folds(&mut self, a: &str, b: &str, n: usize, wide: f32, side: f32) {
        let (a, b) = (even(&path(a), 24), even(&path(b), 24));
        for i in 0..n {
            let t = ((i as f32 + 0.5 + self.roll(-0.28, 0.28)) / n as f32).clamp(0.0, 1.0);
            let (from, to) = (self.roll(0.0, 0.16), self.roll(0.62, 1.0));
            let line: Vec<P> = a.iter().zip(&b).map(|(p, q)| [0, 1].map(|k| lerp(p[k], q[k], t))).collect();
            let last = (line.len() - 1) as f32;
            let part = &line[(from * last) as usize..=(to * last) as usize];
            let w = wide * self.roll(0.55, 1.15);
            self.crease(part, w, side);
        }
    }
    /// Locks of hair or beard between two lines.
    pub fn locks(&mut self, a: &str, b: &str, n: usize, wide: f32) {
        let (a, b) = (even(&path(a), 24), even(&path(b), 24));
        for i in 0..n {
            let t = ((i as f32 + 0.5 + self.roll(-0.4, 0.4)) / n as f32).clamp(0.0, 1.0);
            let (from, to, wave) = (self.roll(0.0, 0.25), self.roll(0.7, 1.0), self.roll(-0.04, 0.04));
            let line: Vec<P> = a
                .iter()
                .zip(&b)
                .enumerate()
                .map(|(j, (p, q))| {
                    let t = (t + wave * (j as f32 * 0.8).sin()).clamp(0.0, 1.0);
                    [0, 1].map(|k| lerp(p[k], q[k], t))
                })
                .collect();
            let last = (line.len() - 1) as f32;
            let w = wide * self.roll(0.5, 1.2);
            let press = |t: f32| 0.25 + 0.75 * (std::f32::consts::PI * t).sin().max(0.0);
            self.brush(&line[(from * last) as usize..=(to * last) as usize], w, press, 0.9);
        }
    }
    /// A lead across glass of one colour, where a piece would be too large to cut or to hold.
    pub fn cut(&mut self, d: &str) {
        let pts = self.put(&path(d));
        self.ops.push(Op::Cut { pts, wide: self.lead });
    }
    /// A line of gold leaf, or of silver stain on glass.
    pub fn gild(&mut self, pts: &[P], wide: f32) {
        let wide = vec![wide * self.frame().scale(); pts.len()];
        let pts = self.put(pts);
        self.ops.push(Op::Gild { pts, wide });
    }
    /// Draws something that ends at an outline, as a picture ends at its frame.
    pub fn within<T>(&mut self, edge: &[P], what: impl FnOnce(&mut Self) -> T) -> T {
        let edge = self.put(edge);
        self.ops.push(Op::Mask(Some(edge)));
        let out = what(self);
        self.ops.push(Op::Mask(None));
        out
    }
    /// How many shapes and lines there are.
    pub fn strokes(&self) -> usize {
        self.ops.len()
    }

    /// Puts the drawing down as leaded glass, `wide` metres across, with `step` metres to the
    /// texel; row 0 is the foot. `albedo` is the light it lets through, `metal` is 1 on lead,
    /// `height` the relief of lead and glass in metres.
    pub fn glaze(&self, wide: f32, step: f32) -> Page {
        self.make(wide, step, |bed, q, p, edge, lead| {
            if lead > 0.0 {
                let r = (lead.min(1.0) * std::f32::consts::FRAC_PI_2).sin();
                let grey = 0.055 + 0.035 * noise([p[0] * 0.9, p[1] * 0.9, 3.0]);
                Dot { albedo: [grey, grey, grey * 1.08], rough: 0.62, metal: 1.0, height: 0.0035 * r, cover: 1.0 }
            } else {
                bed.pane(q, p, edge)
            }
        })
    }

    /// Puts the drawing down on plaster: pigment, dark outlines where the leads would be, and gold
    /// leaf for [`hue::GOLD`] and [`hue::LEMON`]. A page as [`Self::glaze`] makes it.
    pub fn fresco(&self, wide: f32, step: f32) -> Page {
        self.make(wide, step, |bed, q, p, edge, lead| bed.wall(q, p, edge, lead))
    }

    fn make(&self, wide: f32, step: f32, look: impl Fn(&Bed, usize, P, f32, f32) -> Dot + Sync) -> Page {
        const FINE: usize = 2;
        let size = [(wide / step).round() as usize, (wide / step * self.size[1] / self.size[0]).round() as usize];
        let (w, h) = (size[0] * FINE, size[1] * FINE);
        // samples to the unit
        let k = w as f32 / self.size[0];
        let mut bed = Bed::new(w, h, k);
        bed.lay(&self.ops);
        let lead = bed.leads();
        let edge = distance(&lead, w, h);
        let mut dots = vec![Dot::default(); size[0] * size[1]];
        par_rows(&mut dots, size[0], |j, row| {
            for (i, dot) in row.iter_mut().enumerate() {
                let mut sum = Dot::default();
                for n in 0..FINE * FINE {
                    let (x, y) = (i * FINE + n % FINE, (size[1] - 1 - j) * FINE + n / FINE);
                    let q = y * w + x;
                    let p = [x as f32 / k, y as f32 / k];
                    let d = look(&bed, q, p, edge[q] / k, lead[q]);
                    for c in 0..3 {
                        sum.albedo[c] += d.albedo[c];
                    }
                    sum.rough += d.rough;
                    sum.metal += d.metal;
                    sum.height += d.height;
                    sum.cover += d.cover;
                }
                let f = 1.0 / (FINE * FINE) as f32;
                *dot = Dot { albedo: sum.albedo.map(|c| c * f), rough: sum.rough * f, metal: sum.metal * f, height: sum.height * f, cover: sum.cover * f };
            }
        });
        Page { size, from: [0.0; 2], step, dots }
    }
}

/// The bench the pieces are laid out on, one entry a sample.
struct Bed {
    w: usize,
    h: usize,
    k: f32,
    piece: Vec<u32>,
    group: Vec<u32>,
    hue: Vec<V>,
    ink: Vec<f32>,
    matt: Vec<f32>,
    cut: Vec<f32>,
    /// Which frame each sample lies in, and the frame drawn in now (0 is none).
    mask: Vec<u32>,
    frame: u32,
    /// Half width of the lead of each piece, in samples.
    lead: Vec<f32>,
}

impl Bed {
    fn new(w: usize, h: usize, k: f32) -> Self {
        let n = w * h;
        Self { w, h, k, piece: vec![0; n], group: vec![0; n], hue: vec![[0.0; 3]; n], ink: vec![0.0; n], matt: vec![0.0; n], cut: vec![0.0; n], mask: vec![0; n], frame: 0, lead: vec![0.0] }
    }

    fn lay(&mut self, ops: &[Op]) {
        let (mut group, mut masks) = (0u32, 0u32);
        let mut frames: Vec<&Vec<P>> = Vec::new();
        for op in ops {
            match op {
                Op::Mask(edge) => {
                    match edge {
                        Some(edge) => frames.push(edge),
                        None => drop(frames.pop()),
                    }
                    // a frame in a frame shows only what lies in both
                    self.frame = 0;
                    let from = if edge.is_some() { frames.len() - 1 } else { 0 };
                    if edge.is_some() && from > 0 {
                        self.frame = masks;
                    }
                    for edge in &frames[from..] {
                        masks += 1;
                        self.scan(edge, |b, q| b.mask[q] = masks);
                        self.frame = masks;
                    }
                }
                Op::Gild { pts, wide } => self.along(pts, wide, |b, q, d, r, _| {
                    if d < r * 0.5 && b.piece[q] > 0 {
                        b.hue[q] = hue::GOLD;
                        (b.ink[q], b.matt[q]) = (0.0, 0.0);
                    }
                }),
                Op::Group => group += 1,
                Op::Fill { edge, hue, lead, wash } => {
                    let id = self.lead.len() as u32;
                    self.lead.push(lead * 0.5 * self.k);
                    self.scan(edge, |b, q| {
                        b.piece[q] = id;
                        b.group[q] = group;
                        b.hue[q] = *hue;
                        (b.ink[q], b.matt[q], b.cut[q]) = (0.0, *wash, 0.0);
                    });
                }
                Op::Crazy { edge, cell, hues, lead } => {
                    let first = self.lead.len() as u32;
                    let across = (self.w as f32 / self.k / cell[0]) as i32 + 6;
                    let down = (self.h as f32 / self.k / cell[1]) as i32 + 6;
                    self.lead.resize(first as usize + (across * down) as usize, lead * 0.5 * self.k);
                    let (top, foot) = edge.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
                    let own = |i: i32, j: i32, n: i32| unit(hash(i, j, n + 40 * first as i32));
                    self.scan(edge, |b, q| {
                        let p = [(q % b.w) as f32 / b.k / cell[0], (q / b.w) as f32 / b.k / cell[1]];
                        let (i, j) = (p[0].floor() as i32, p[1].floor() as i32);
                        let mut best = (f32::MAX, 0, 0, 0.0);
                        for (a, c) in (-1..=1).flat_map(|a| (-1..=1).map(move |c| (i + a, j + c))) {
                            // rows are shifted against each other, as in a wall
                            let x = a as f32 + 0.5 * (c & 1) as f32 + 0.15 + 0.7 * own(a, c, 1);
                            let y = c as f32 + 0.15 + 0.7 * own(a, c, 2);
                            let d = (p[0] - x).hypot(p[1] - y);
                            if d < best.0 {
                                best = (d, a, c, y);
                            }
                        }
                        let (_, a, c, y) = best;
                        let t = ((y * cell[1] - top) / (foot - top).max(1e-6) + 0.16 * (own(a, c, 3) - 0.5)).clamp(0.0, 1.0) * (hues.len() - 1) as f32;
                        let n = (t as usize).min(hues.len().saturating_sub(2));
                        let next = hues[(n + 1).min(hues.len() - 1)];
                        b.piece[q] = first + ((c + 2).clamp(0, down - 1) * across + (a + 2).clamp(0, across - 1)) as u32;
                        b.group[q] = group;
                        b.hue[q] = [0, 1, 2].map(|k| lerp(hues[n][k], next[k], t - n as f32));
                        (b.ink[q], b.matt[q], b.cut[q]) = (0.0, 0.0, 0.0);
                    });
                }
                Op::Dab { edge, hue } => self.scan(edge, |b, q| {
                    if b.group[q] == group {
                        b.hue[q] = *hue;
                        (b.ink[q], b.matt[q]) = (0.0, 0.0);
                    }
                }),
                Op::Line { pts, wide, dark, soft, side } => self.along(pts, wide, |b, q, d, r, s| {
                    if b.group[q] != group {
                        return;
                    }
                    if *soft {
                        if *side * s >= 0.0 {
                            let t = 1.0 - (d / r).min(1.0);
                            b.matt[q] = if *dark < 0.0 { b.matt[q] * (1.0 + dark * t) } else { 1.0 - (1.0 - b.matt[q]) * (1.0 - dark * t * t) };
                        }
                    } else {
                        let c = dark * (r * 0.5 - d + 0.5).clamp(0.0, 1.0);
                        b.ink[q] = b.ink[q].max(c);
                    }
                }),
                Op::Cut { pts, wide } => {
                    let r = vec![wide * 0.5; pts.len()];
                    self.along(pts, &r, |b, q, d, r, _| {
                        if b.group[q] == group {
                            b.cut[q] = b.cut[q].max(1.0 - d / r);
                        }
                    });
                }
            }
        }
    }

    /// Every sample inside an outline.
    fn scan(&mut self, edge: &[P], mut what: impl FnMut(&mut Self, usize)) {
        let k = self.k;
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for p in edge {
            (lo, hi) = (lo.min(p[1] * k), hi.max(p[1] * k));
        }
        let mut cross: Vec<(f32, i32)> = Vec::new();
        for y in lo.max(0.0) as usize..(hi.max(0.0).ceil() as usize).min(self.h) {
            let v = y as f32 + 0.5;
            cross.clear();
            for i in 0..edge.len() {
                let (a, b) = (edge[i].map(|c| c * k), edge[(i + 1) % edge.len()].map(|c| c * k));
                if (a[1] <= v) != (b[1] <= v) {
                    cross.push((a[0] + (b[0] - a[0]) * (v - a[1]) / (b[1] - a[1]), if b[1] > a[1] { 1 } else { -1 }));
                }
            }
            cross.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut wind = 0;
            for c in 0..cross.len().saturating_sub(1) {
                wind += cross[c].1;
                if wind != 0 {
                    let (a, b) = ((cross[c].0 - 0.5).ceil().max(0.0) as usize, (cross[c + 1].0 - 0.5).ceil().clamp(0.0, self.w as f32) as usize);
                    for x in a..b {
                        if self.frame > 0 && self.mask[y * self.w + x] != self.frame {
                            continue;
                        }
                        what(self, y * self.w + x);
                    }
                }
            }
        }
    }

    /// Every sample near a line: its distance, the width there and which side it is on.
    fn along(&mut self, pts: &[P], wide: &[f32], mut what: impl FnMut(&mut Self, usize, f32, f32, f32)) {
        let k = self.k;
        let most = wide.iter().fold(0.0f32, |a, b| a.max(*b)) * k + 1.5;
        let q: Vec<P> = pts.iter().map(|p| p.map(|c| c * k)).collect();
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in &q {
            for c in 0..2 {
                (lo[c], hi[c]) = (lo[c].min(p[c] - most), hi[c].max(p[c] + most));
            }
        }
        let x0 = [0, 1].map(|c| lo[c].max(0.0) as usize);
        let x1 = [hi[0].clamp(0.0, self.w as f32) as usize, hi[1].clamp(0.0, self.h as f32) as usize];
        if x1[0] <= x0[0] || x1[1] <= x0[1] {
            return;
        }
        let wide_box = x1[0] - x0[0];
        // the nearest point of the line for each sample of its box
        let mut near = vec![(f32::MAX, 0.0f32, 0.0f32); wide_box * (x1[1] - x0[1])];
        for (n, s) in q.windows(2).enumerate() {
            let d = [s[1][0] - s[0][0], s[1][1] - s[0][1]];
            let l = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
            let from = [0, 1].map(|c| (s[0][c].min(s[1][c]) - most).max(x0[c] as f32) as usize);
            let to = [0, 1].map(|c| ((s[0][c].max(s[1][c]) + most).max(0.0) as usize).min(x1[c]));
            for y in from[1]..to[1] {
                for x in from[0]..to[0] {
                    let e = [x as f32 + 0.5 - s[0][0], y as f32 + 0.5 - s[0][1]];
                    let t = ((e[0] * d[0] + e[1] * d[1]) / l).clamp(0.0, 1.0);
                    let r = (e[0] - d[0] * t).hypot(e[1] - d[1] * t);
                    let c = &mut near[(y - x0[1]) * wide_box + x - x0[0]];
                    if r < c.0 {
                        *c = (r, n as f32 + t, d[0] * e[1] - d[1] * e[0]);
                    }
                }
            }
        }
        for (i, (d, t, s)) in near.into_iter().enumerate() {
            let n = (t as usize).min(wide.len() - 2);
            let r = lerp(wide[n], wide[n + 1], t - n as f32) * k;
            let q = (x0[1] + i / wide_box) * self.w + x0[0] + i % wide_box;
            if d < r + 1.0 && (self.frame == 0 || self.mask[q] == self.frame) {
                what(self, q, d, r.max(1e-3), s);
            }
        }
    }

    /// Leads: 0 on glass, rising to 1 along the middle of a lead.
    fn leads(&self) -> Vec<f32> {
        let mut out = self.cut.clone();
        for y in 0..self.h {
            for x in 0..self.w {
                let q = y * self.w + x;
                let mut r = 0.0f32;
                for n in [(x + 1 < self.w).then(|| q + 1), (y + 1 < self.h).then(|| q + self.w)].into_iter().flatten() {
                    if self.piece[n] != self.piece[q] {
                        // the piece on top brings its lead
                        r = r.max(self.lead[self.piece[q].max(self.piece[n]) as usize]);
                    }
                }
                if r > 0.0 {
                    let n = r.ceil() as i32;
                    for dy in -n..=n {
                        for dx in -n..=n {
                            let (a, b) = (x as i32 + dx, y as i32 + dy);
                            let d = 1.0 - ((dx * dx + dy * dy) as f32).sqrt() / r;
                            if d > 0.0 && a >= 0 && b >= 0 && a < self.w as i32 && b < self.h as i32 {
                                let c = &mut out[b as usize * self.w + a as usize];
                                *c = c.max(d);
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Glass with its paint. `edge` is the distance to the next lead in units.
    fn pane(&self, q: usize, p: P, edge: f32) -> Dot {
        let id = self.piece[q];
        if id == 0 {
            return Dot::default();
        }
        let luck = |n: i32| unit(hash(id as i32, n, 77));
        // blown glass: every sheet its own depth of colour, streaks and seeds
        let a = luck(0) * std::f32::consts::TAU;
        let along = [p[0] * a.cos() + p[1] * a.sin(), p[1] * a.cos() - p[0] * a.sin()];
        let streak = fbm3([along[0] * 0.04, along[1] * 0.16, luck(1) * 50.0]);
        let deep = 1.02 + 0.30 * luck(2) + 0.16 * (streak - 0.5) + 0.22 * (noise([p[0] * 0.35, p[1] * 0.35, 9.0]) - 0.5);
        let mut c = self.hue[q].map(|c| c.max(1e-4).powf(deep.max(0.4)));
        // matt paint, stippled, gathers along the leads
        let grain = 0.85 + 0.3 * noise([p[0] * 9.0, p[1] * 9.0, 1.0]);
        let rim = 0.62 * (1.0 - ss(0.0, 0.010 * self.w as f32 / self.k, edge)) * (0.6 + 0.8 * noise([p[0] * 0.6, p[1] * 0.6, 4.0]));
        let matt = (1.0 - (1.0 - self.matt[q]) * (1.0 - rim)) * grain;
        let ink = self.ink[q].min(1.0);
        for (k, warm) in [0.10, 0.055, 0.035].iter().enumerate() {
            c[k] *= lerp(1.0, *warm, matt.clamp(0.0, 0.93));
            c[k] *= lerp(1.0, 0.025, ink);
        }
        Dot { albedo: c, rough: 0.08 + 0.5 * matt.max(ink), metal: 0.0, height: 0.0006 * streak, cover: 1.0 }
    }

    /// Paint and gold on plaster.
    fn wall(&self, q: usize, p: P, edge: f32, lead: f32) -> Dot {
        if self.piece[q] == 0 {
            return Dot::default();
        }
        let hue = self.hue[q];
        let gold = hue == hue::GOLD || hue == hue::LEMON;
        let brush = 0.6 * noise([p[0] * 0.34, p[1] * 0.20, 2.0]) + 0.4 * noise([p[0] * 1.3, p[1] * 1.1, 12.0]) - 0.5;
        let cloud = fbm3([p[0] * 0.022, p[1] * 0.022, 5.0]);
        let rim = 0.30 * (1.0 - ss(0.0, 2.2, edge));
        let matt = 1.0 - (1.0 - self.matt[q]) * (1.0 - rim);
        let ink = self.ink[q].min(1.0).max(ss(0.30, 0.55, lead));
        let grey = (hue[0] + hue[1] + hue[2]) / 3.0;
        let mut c = [0, 1, 2].map(|k| {
            // earths and stone colours are never as clear as glass; shadows keep their colour
            let c = lerp(hue[k], grey, 0.07) * 0.86 + 0.010;
            c * (0.90 + 0.20 * brush + 0.40 * (cloud - 0.5)) * lerp(1.12, 0.22, matt.clamp(0.0, 1.0))
        });
        let mut metal = 0.0;
        if gold {
            let leaf = 0.86 + 0.30 * noise([(p[0] / 7.0).floor(), (p[1] / 7.0).floor(), 8.0]) - 0.16 * brush;
            c = [0.95, 0.66, 0.28].map(|c| c * leaf * lerp(1.0, 0.40, matt.clamp(0.0, 1.0)));
            metal = 1.0;
        }
        for (k, dark) in [0.028, 0.017, 0.013].iter().enumerate() {
            c[k] = lerp(c[k], *dark, ink * 0.94);
        }
        metal *= 1.0 - ink;
        // where the paint has gone, lime shows
        let worn = ss(0.735, 0.80, fbm3([p[0] * 0.055, p[1] * 0.055, 21.0]) + 0.10 * noise([p[0] * 0.7, p[1] * 0.7, 6.0]));
        let lime = [0.55, 0.48, 0.36];
        let c = [0, 1, 2].map(|k| lerp(c[k], lime[k], 0.75 * worn));
        metal *= 1.0 - worn;
        Dot { albedo: c, rough: lerp(0.86, 0.34, metal), metal, height: 0.0006 * metal + 0.0004 * (1.0 - worn), cover: 1.0 }
    }
}

/// Distance in samples to the nearest place where `on` is above 0.
pub(crate) fn distance(on: &[f32], w: usize, h: usize) -> Vec<f32> {
    // two sweeps over offsets to the nearest lead
    let far = 1e6f32;
    let mut o: Vec<P> = on.iter().map(|v| if *v > 0.0 { [0.0; 2] } else { [far; 2] }).collect();
    let d = |v: P| v[0] * v[0] + v[1] * v[1];
    let pull = |o: &mut Vec<P>, q: usize, n: usize, by: P| {
        let v = [o[n][0] + by[0], o[n][1] + by[1]];
        if d(v) < d(o[q]) {
            o[q] = v;
        }
    };
    for y in 0..h {
        for x in 0..w {
            let q = y * w + x;
            if y > 0 {
                pull(&mut o, q, q - w, [0.0, 1.0]);
            }
            if x > 0 {
                pull(&mut o, q, q - 1, [1.0, 0.0]);
            }
        }
        for x in (0..w - 1).rev() {
            pull(&mut o, y * w + x, y * w + x + 1, [1.0, 0.0]);
        }
    }
    for y in (0..h - 1).rev() {
        for x in 0..w {
            pull(&mut o, y * w + x, (y + 1) * w + x, [0.0, 1.0]);
            if x > 0 {
                pull(&mut o, y * w + x, y * w + x - 1, [1.0, 0.0]);
            }
        }
        for x in (0..w - 1).rev() {
            pull(&mut o, y * w + x, y * w + x + 1, [1.0, 0.0]);
        }
    }
    o.into_iter().map(|v| d(v).sqrt()).collect()
}
