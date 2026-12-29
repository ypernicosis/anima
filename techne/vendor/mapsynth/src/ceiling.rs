// SPDX-License-Identifier: MPL-2.0
//! Painted ceilings with figures: angels making music in frames of interlaced squares and foils, on
//! a ground of stars and crosses, composed for the panel they fill.
//!
//! The frames are packed into the panel from the largest down. Straps pass over and under each
//! other as in a woven thing. Who sits in a frame depends on its size.
use crate::mural::{Page, Web};
use crate::people::{Beard, Dress, Gaze, Hair, Hands, Head, feathers, halo, ring, standing};
use crate::rng::Rng;
use crate::sketch::{P, Sketch, hue};
use std::f32::consts::{FRAC_PI_4, PI, TAU};

/// The shapes that frames are made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// Two squares laid through each other.
    Star,
    /// Four foils with a square through them.
    Foil,
    /// Three triangles through each other.
    Rays,
}

/// A frame: middle and reach, in the units of the drawing.
#[derive(Debug, Clone, Copy)]
struct Frame {
    c: P,
    r: f32,
    form: Form,
}

fn polar(c: P, r: f32, a: f32) -> P {
    [c[0] + r * a.sin(), c[1] - r * a.cos()]
}

/// A band along a closed line, from `t0` to `t1` of its corners.
fn strap(s: &mut Sketch, line: &[P], wide: f32, glass: [f32; 3]) {
    let n = line.len();
    let side = |k: f32| -> Vec<P> {
        (0..n)
            .map(|i| {
                let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(n - 1)]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let l = d[0].hypot(d[1]).max(1e-6);
                [line[i][0] - d[1] / l * k, line[i][1] + d[0] / l * k]
            })
            .collect()
    };
    let (a, b) = (side(wide * 0.5), side(-wide * 0.5));
    s.pane(&a.iter().copied().chain(b.iter().rev().copied()).collect::<Vec<_>>(), glass);
}

/// A polygon as straps, each side running on past its corners' middle.
fn loops(s: &mut Sketch, corners: &[P], wide: f32, glass: [f32; 3]) {
    let n = corners.len();
    let shrink = |a: P, b: P, l: f32| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let k = d[0].hypot(d[1]).max(1e-6);
        [a[0] - d[0] / k * l, a[1] - d[1] / k * l]
    };
    for i in 0..n {
        let (a, b) = (corners[i], corners[(i + 1) % n]);
        strap(s, &[shrink(a, b, wide * 0.5), shrink(b, a, wide * 0.5)], wide, glass);
    }
}

impl Frame {
    /// The polygons that are woven into the frame.
    fn rounds(&self) -> Vec<Vec<P>> {
        let poly = |n: usize, turn: f32, r: f32| (0..n).map(|i| polar(self.c, r, turn + i as f32 / n as f32 * TAU)).collect::<Vec<_>>();
        match self.form {
            Form::Star => vec![poly(4, 0.0, self.r), poly(4, FRAC_PI_4, self.r)],
            Form::Rays => vec![poly(3, 0.0, self.r), poly(3, PI / 3.0, self.r)],
            Form::Foil => vec![self.foils(), poly(4, FRAC_PI_4, self.r * 0.92)],
        }
    }
    fn foils(&self) -> Vec<P> {
        // four half circles on the sides of a square
        let k = self.r * 0.5;
        (0..4)
            .flat_map(|i| {
                let m = polar(self.c, k, i as f32 * TAU / 4.0);
                (0..=14).map(move |j| (m, i as f32 * TAU / 4.0 - TAU / 4.0 + j as f32 / 14.0 * PI))
            })
            .map(|(m, a)| polar(m, k, a))
            .collect()
    }
    /// The outline of all of them together: what the picture may cover.
    fn field(&self) -> Vec<P> {
        let n = match self.form {
            Form::Star => 8,
            Form::Rays => 6,
            Form::Foil => {
                let mut p = Vec::new();
                let k = self.r * 0.5;
                for i in 0..4 {
                    let a = i as f32 * TAU / 4.0;
                    let m = polar(self.c, k, a);
                    p.extend((0..=14).map(|j| polar(m, k, a - TAU / 4.0 + j as f32 / 14.0 * PI)));
                    p.push(polar(self.c, self.r * 0.92, a + FRAC_PI_4));
                }
                return p;
            }
        };
        let inner = self.r * (PI * 2.0 / n as f32).cos() / (PI / n as f32).cos();
        (0..2 * n).map(|i| polar(self.c, if i % 2 == 0 { self.r } else { inner }, i as f32 * PI / n as f32)).collect()
    }

    /// Weaves the frame: gold and white bands, each over the one and under the next.
    fn weave(&self, s: &mut Sketch) {
        let wide = (self.r * 0.085).max(2.2);
        let rounds = self.rounds();
        s.group();
        for (i, r) in rounds.iter().enumerate() {
            let c = if i == 0 { hue::GOLD } else { hue::WHITE };
            if self.form == Form::Foil && i == 0 {
                for l in r.chunks(15) {
                    strap(s, l, wide, c);
                }
            } else {
                loops(s, r, wide, c);
            }
        }
        // put every other crossing back on top
        let (a, b) = (&rounds[0], &rounds[1]);
        let mut n = 0;
        // the square lies over the foils all round
        for i in 0..if self.form == Form::Foil { 0 } else { a.len() } {
            let (p, q) = (a[i], a[(i + 1) % a.len()]);
            for j in 0..b.len() {
                let (u, v) = (b[j], b[(j + 1) % b.len()]);
                let (d, e) = ([q[0] - p[0], q[1] - p[1]], [v[0] - u[0], v[1] - u[1]]);
                let k = d[0] * e[1] - d[1] * e[0];
                if k.abs() < 1e-6 {
                    continue;
                }
                let w = [u[0] - p[0], u[1] - p[1]];
                let (t, z) = ((w[0] * e[1] - w[1] * e[0]) / k, (w[0] * d[1] - w[1] * d[0]) / k);
                if (0.0..1.0).contains(&t) && (0.0..1.0).contains(&z) {
                    n += 1;
                    if n % 2 == 0 {
                        let l = d[0].hypot(d[1]).max(1e-6);
                        let x = [p[0] + d[0] * t, p[1] + d[1] * t];
                        let g = wide * 1.25;
                        let run = [[x[0] - d[0] / l * g, x[1] - d[1] / l * g], [x[0] + d[0] / l * g, x[1] + d[1] / l * g]];
                        let hold = std::mem::replace(&mut s.lead, 0.0);
                        strap(s, &run, wide, hue::GOLD);
                        s.lead = hold;
                        for e in [-0.5f32, 0.5] {
                            let o = [-d[1] / l * wide * e, d[0] / l * wide * e];
                            s.brush(&run.map(|r| [r[0] + o[0], r[1] + o[1]]), hold * 0.55, |_| 1.0, 1.0);
                        }
                    }
                }
            }
        }
        for c in self.field().iter().step_by(2).filter(|_| self.form != Form::Foil) {
            s.pane(&ring(*c, wide * 0.80, 16), hue::RUBY);
            s.stain(&ring(*c, wide * 0.36, 12), hue::LEMON);
        }
    }
}

/// What an angel plays or carries, drawn in the frame of the hand.
fn thing(s: &mut Sketch, kind: usize) {
    s.group();
    match kind {
        0 => {
            // harp
            s.glass("M 0 8 C 6 9 11 6 13 -1 C 14 -8 11 -14 7 -17 L 5 -15 C 8 -12 10 -7 9 -1 C 8 3 4 5 -0.6 5 Z", hue::AMBER);
            s.glass("M -1.6 8 L 1.4 8 L 1.4 -13 C 3 -16 5 -16 7 -14.6 L 8 -17 C 4 -20 -1 -18 -1.6 -13 Z", hue::GOLD);
            for i in 0..8 {
                let t = i as f32 / 7.0;
                s.gild(&[[1.8 + 5.6 * t, -13.6 + 1.2 * t], [1.8 + 6.0 * t, 5.0 - 4.4 * t * t]], 0.26);
            }
        }
        1 => {
            // long trumpet with its cloth
            s.glass("M -3 1.0 L 20 -8.4 C 23 -10 25 -13 26 -16 L 30 -7 C 27 -8 24 -7.6 21 -6.4 L -2.4 2.6 Z", hue::GOLD);
            s.glass("M 4 -0.4 L 17 -5.6 L 19 5 C 15 4 12 9 7 8 Z", hue::RUBY);
            s.folds("M 6 -1 C 7 3 7.6 5 8.4 8", "M 16 -5 C 17 -1 17.6 2 18.2 5", 3, 0.4, 1.0);
            s.stain(&ring([11.4, 1.0], 2.0, 16), hue::LEMON);
        }
        2 => {
            // lute
            s.glass("M 3 -3 L 20 -18 L 23 -15 L 7 1 Z", hue::BROWN);
            s.glass("M -11 8 C -14 1 -8 -7 1 -6 C 7 -5 9 1 6 6 C 1 13 -8 14 -11 8 Z", hue::TAN);
            s.stain(&ring([-2.0, 2.4], 2.3, 16), hue::BROWN);
            let mut o = ring([-2.0, 2.4], 2.7, 16);
            o.push(o[0]);
            s.brush(&o, 0.3, |_| 1.0, 1.0);
            for e in [-0.9f32, 0.0, 0.9] {
                s.gild(&[[-8.0 + e, 7.4 + e], [21.0 + e * 0.7, -16.0 + e * 0.7]], 0.22);
            }
        }
        3 => {
            // open book
            s.glass("M -9 -4 C -5 -7 -1 -6 1 -3 C 4 -7 8 -7 12 -5 L 13 7 C 9 5 5 5 2 8 C -1 5 -5 5 -8 7 Z", hue::WHITE);
            s.line("M 1 -3 C 1.6 0 1.8 4 2 8", 0.5);
            for i in 0..6 {
                let y = -3.0 + 1.6 * i as f32;
                s.brush(&[[-7.4, y], [-3.4, y - 0.9], [0.0, y + 0.8]], 0.32, |_| 1.0, 0.8);
                s.brush(&[[3.2, y + 0.6], [7.0, y - 1.2], [11.2, y - 0.4]], 0.32, |_| 1.0, 0.8);
            }
        }
        _ => {
            // candle on a stand
            s.glass("M -1.3 26 L 1.7 26 L 1.4 -5 L -1.0 -5 Z", hue::GOLD);
            s.glass("M -4 -5 L 4.4 -5 L 3 -8 L -2.6 -8 Z", hue::GOLD);
            s.glass("M -1.3 -8 L 1.7 -8 L 1.5 -20 L -1.1 -20 Z", hue::WHITE);
            s.glass("M 0.2 -20.6 C -2.6 -23 -1.6 -26 0.4 -30 C 2.4 -26 3 -23 0.2 -20.6 Z", hue::LEMON);
        }
    }
}

/// Half an angel in a frame `r` wide round 0, 0.
fn player(s: &mut Sketch, r: f32, dice: &mut Rng) {
    let robes = [(hue::RUBY, hue::GREEN), (hue::GREEN, hue::ROSE), (hue::WHITE, hue::RUBY), (hue::ROSE, hue::BLUE), (hue::TEAL, hue::AMBER), (hue::VIOLET, hue::OLIVE), (hue::AZURE, hue::PLUM)];
    let wings = [[hue::RUBY, hue::ROSE, hue::GOLD], [hue::GREEN, hue::TEAL, hue::GOLD], [hue::AZURE, hue::SKY, hue::GOLD], [hue::WHITE, hue::PEARL, hue::AMBER]];
    let (tunic, mantle) = robes[dice.below(robes.len())];
    let wing = wings[dice.below(wings.len())];
    let hair = [Hair::Curls(hue::AMBER), Hair::Curls(hue::TAN), Hair::Long(hue::TAN), Hair::Curls(hue::BROWN), Hair::Long(hue::AMBER)][dice.below(5)];
    let gaze = [Gaze::Ahead, Gaze::Up, Gaze::Down][dice.below(3)];
    let kind = dice.below(5);
    let k = r / 34.0;
    let flip = if dice.chance(0.5) { 1.0 } else { -1.0 };
    s.at([-1.5 * k * flip, -13.0 * k], [k * flip, k], 0.0, |s| {
        s.at([-6.0, 15.0], [1.02, 1.02], 0.05, |s| feathers(s, wing));
        s.at([5.0, 15.0], [-1.02, 1.02], -0.05, |s| feathers(s, wing));
        let head = Head { hair, gaze, halo: Some(hue::GOLD), beard: Beard::None, ..Head::default() };
        let dress = Dress { tunic, mantle, lining: hue::WHITE, hem: hue::GOLD };
        standing(s, &head, &dress, if kind == 4 { Hands::Staff } else { Hands::Offer }, |s| thing(s, kind));
    });
}

/// A cherub: a face among six wings.
fn cherub(s: &mut Sketch, r: f32, dice: &mut Rng) {
    let c = [[hue::RUBY, hue::ROSE], [hue::GREEN, hue::TEAL], [hue::AZURE, hue::SKY]][dice.below(3)];
    let k = r / 15.0;
    s.at([0.0, 0.0], [k, k], 0.0, |s| {
        for i in 0..6 {
            let a = (i as f32 + 0.5) / 6.0 * TAU;
            s.at([0.0, 0.0], [1.0, 1.0], a, |s| {
                s.group();
                s.glass("M -2 -4 C -6 -8 -5 -13 0 -16.5 C 5 -13 6 -8 2 -4 Z", c[i % 2]);
                s.folds("M -1 -5 C -4 -8 -3.6 -12 -0.6 -15.5", "M 1 -5 C 4 -8 3.6 -12 0.6 -15.5", 5, 0.45, 1.0);
            });
        }
        halo(s, [-0.4, -0.4], 6.2, hue::GOLD);
        s.at([0.0, 0.6], [0.78, 0.78], 0.0, |s| {
            Head { hair: Hair::Curls([hue::AMBER, hue::BROWN, hue::TAN][dice.below(3)]), ..Head::default() }.draw(s);
        });
    });
}

/// A rose of `n` petals.
fn rose(s: &mut Sketch, r: f32, dice: &mut Rng) {
    let n = 6 + 2 * dice.below(2);
    let c = [hue::RUBY, hue::GREEN, hue::AZURE][dice.below(3)];
    s.group();
    for (k, c, turn) in [(0.94f32, c, 0.0f32), (0.60, hue::GOLD, 0.5)] {
        for i in 0..n {
            let a = (i as f32 + turn) / n as f32 * TAU;
            let w = PI / n as f32 * 0.92;
            let p = [polar([0.0; 2], r * 0.10, a), polar([0.0; 2], r * k * 0.70, a - w), polar([0.0; 2], r * k * 0.95, a - w * 0.45), polar([0.0; 2], r * k, a), polar([0.0; 2], r * k * 0.95, a + w * 0.45), polar([0.0; 2], r * k * 0.70, a + w)];
            s.pane(&p, c);
        }
    }
    s.pane(&ring([0.0; 2], r * 0.18, 16), hue::WHITE);
}

/// Width of the border of a small panel, centimetres.
const BORDER: f32 = 19.0;
const LIME: [f32; 3] = [0.74, 0.67, 0.52];

/// The painting for one panel: units are centimetres, x as in the panel, y down from its top.
#[derive(Debug, Clone)]
pub struct Ceiling {
    sketch: Sketch,
    from: P,
}

/// The ground a ceiling is painted on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    /// Blue and ruby, gold between them.
    Night,
    /// Pale lime plaster with rose and green, for low and narrow rooms.
    Day,
}

/// Composes a ceiling for a panel.
pub fn compose(web: &Web, tone: Ground) -> Ceiling {
    let [bed, one, two] = match tone {
        Ground::Night => [[0.030, 0.085, 0.33], [0.075, 0.25, 0.68], [0.52, 0.055, 0.035]],
        Ground::Day => [LIME, [0.60, 0.40, 0.27], [0.34, 0.44, 0.30]],
    };
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in &web.edge {
        for k in 0..2 {
            (lo[k], hi[k]) = (lo[k].min(p[k]), hi[k].max(p[k]));
        }
    }
    let size = [0, 1].map(|k| (hi[k] - lo[k]) * 100.0);
    let to = |p: P| [(p[0] - lo[0]) * 100.0, (hi[1] - p[1]) * 100.0];
    let free = |c: P| web.inside([lo[0] + c[0] / 100.0, hi[1] - c[1] / 100.0]).0 * 100.0;
    // a wide panel hangs high, so its pattern is larger
    let q = (size[0] / 400.0).clamp(1.0, 2.0);
    let border = BORDER * q.powf(0.7);
    let mut dice = Rng::new(u64::from(web.seed) ^ 0xA17E);
    let mut s = Sketch::new(size, u64::from(web.seed));
    s.lead = 1.5;
    let edge: Vec<P> = web.edge.iter().map(|p| to(*p)).collect();
    s.within(&edge, |s| {
        s.pane(&edge, bed);
        // stars and crosses
        let g = 30.0 * q;
        for j in 0..=(size[1] / g) as i32 + 1 {
            for i in 0..=(size[0] / g) as i32 + 1 {
                let c = [g * i as f32, g * j as f32];
                if free(c) < -g {
                    continue;
                }
                let f = Frame { c, r: g * 0.5, form: Form::Star };
                let star = f.field();
                s.lead = 0.0;
                s.pane(&star, if if tone == Ground::Day { (i + j) % 2 == 1 } else { i % 2 == 1 && j % 2 == 1 } { two } else { one });
                let mut line = star.clone();
                line.push(line[0]);
                s.gild(&line, 1.3 * q);
                let spark: Vec<P> = (0..16).map(|k| polar(c, if k % 2 == 0 { g * 0.23 } else { g * 0.08 }, k as f32 * PI / 8.0)).collect();
                s.stain(&spark, hue::GOLD);
                let m = [c[0] + g * 0.5, c[1] + g * 0.5];
                s.stain(&ring(m, 3.4 * q, 4), hue::GOLD);
                s.lead = 1.5;
            }
        }
        // frames, the largest first
        let rim = border + 5.0;
        let mut frames: Vec<Frame> = Vec::new();
        let most = 0.5 * size[0].min(size[1]);
        loop {
            let mut best = (0.0f32, [0.0f32; 2]);
            let step = 7.0;
            for j in 0..(size[1] / step) as i32 {
                for i in 0..(size[0] / step) as i32 {
                    let c = [step * (i as f32 + 0.5), step * (j as f32 + 0.5)];
                    let mut r = (free(c) - rim).min(most);
                    for f in &frames {
                        r = r.min((c[0] - f.c[0]).hypot(c[1] - f.c[1]) - f.r - 2.0);
                    }
                    if r > best.0 + 0.5 {
                        best = (r, c);
                    }
                }
            }
            if best.0 < 17.0 * q || frames.len() > 24 {
                break;
            }
            let form = match frames.len() {
                0 => Form::Star,
                1 => Form::Foil,
                _ => [Form::Star, Form::Foil, Form::Rays][dice.below(3)],
            };
            frames.push(Frame { c: best.1, r: best.0, form });
        }
        for f in &frames {
            let field = f.field();
            let ground = [two, one, if tone == Ground::Day { hue::SKY } else { hue::GREEN }][dice.below(if f.r > 50.0 { 2 } else { 3 })];
            s.group();
            s.pane(&field, ground);
            s.within(&field, |s| {
                if f.r > 48.0 {
                    // a net of small gold stars behind the angel
                    let g = f.r * 0.16;
                    for k in 0..220 {
                        let (i, j) = ((k % 14) as f32 - 6.5, (k / 14) as f32 - 7.0);
                        let c = [f.c[0] + g * (i + 0.5 * (k / 14 % 2) as f32), f.c[1] + g * j];
                        let star: Vec<P> = (0..12).map(|n| polar(c, if n % 2 == 0 { g * 0.21 } else { g * 0.09 }, n as f32 * PI / 6.0)).collect();
                        s.stain(&star, hue::GOLD);
                    }
                }
                s.at(f.c, [1.0, 1.0], 0.0, |s| match f.r {
                    r if r > 48.0 => player(s, r, &mut dice),
                    r if r > 25.0 => cherub(s, r * 0.72, &mut dice),
                    r => rose(s, r * 0.66, &mut dice),
                });
            });
            f.weave(s);
        }
        // border: lozenges between two gold lines
        let mut round = edge.clone();
        round.push(round[0]);
        let long: f32 = round.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        let turn: f32 = round.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum::<f32>().signum();
        // the outline drawn `k` further in
        let inset = |k: f32, n: usize| -> Vec<P> {
            let p = crate::sketch::even(&round, n);
            (0..n)
                .map(|i| {
                    let (a, b) = (p[if i == 0 { n - 2 } else { i - 1 }], p[if i + 1 == n { 1 } else { i + 1 }]);
                    let d = [b[0] - a[0], b[1] - a[1]];
                    let l = d[0].hypot(d[1]).max(1e-6);
                    [p[i][0] - d[1] / l * k * turn, p[i][1] + d[0] / l * k * turn]
                })
                .collect()
        };
        s.group();
        s.lead = 0.0;
        for k in [0.0, border * 0.5] {
            strap(s, &inset(k, 300), border, bed);
        }
        s.lead = 1.2;
        let n = (long / (0.79 * border)) as usize;
        let at = inset(border * 0.5, 2 * n + 1);
        for i in 0..n {
            let (a, m, b) = (at[2 * i], at[2 * i + 1], at[2 * i + 2]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = d[0].hypot(d[1]).max(1e-6);
            let o = |k: f32| [m[0] - d[1] / l * k, m[1] + d[0] / l * k];
            let h = border * 0.42 - 1.5;
            s.pane(&[a, o(h), b, o(-h)], [hue::RUBY, hue::WHITE, hue::GREEN, hue::WHITE][i % 4]);
            s.stain(&ring(m, border * 0.105, 12), if i % 2 == 0 { hue::GOLD } else { hue::RUBY });
        }
        for k in [1.6, border] {
            s.gild(&inset(k, 300), 2.4 * q);
        }
    });
    Ceiling { sketch: s, from: lo }
}

impl Ceiling {
    /// Shapes and lines in it.
    pub fn strokes(&self) -> usize {
        self.sketch.strokes()
    }
    /// Puts it down with `step` metres to the texel.
    pub fn paint(&self, step: f32) -> Page {
        Page { from: self.from, ..self.sketch.fresco(self.sketch.size[0] / 100.0, step) }
    }
}
