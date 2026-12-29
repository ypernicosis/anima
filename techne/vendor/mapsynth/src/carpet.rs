// SPDX-License-Identifier: MPL-2.0
//! Knotted carpets in the Persian and Turkish manner, designed for their size and tied knot by knot.
//!
//! [`weave`] draws a design for one carpet, so its borders turn their corners and its vines fill
//! the field that is there, and ties it: one dye to the knot, as on a loom. [`Carpet::look`] is
//! the wool itself at any distance: tufts with their lean, dye lots that drift from row to row,
//! worn paths, bound edges and a fringe of warp ends. All designs are our own.
use crate::field::par_rows;
use crate::mural::{Dot, Page, Scroll, Web, scrolls};
use crate::solid::{fbm3, hash, mix, mul, noise, ss, unit};
use std::f32::consts::{PI, TAU};

type V = [f32; 3];
type P = [f32; 2];

/// The drawing of a carpet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Design {
    /// Persian: a lobed medallion with pendants and corner pieces, spiral vines between.
    Medallion,
    /// Persian: great blossoms in a lattice of vines and curled leaves, all over the field.
    Blossom,
    /// Turkish: eight-pointed stars and lozenges, drawn with straight steps.
    Star,
    /// Turkish: a niche on two columns with a lamp in it. It has a head and a foot.
    Prayer,
}
impl Design {
    /// All of them.
    pub const ALL: [Self; 4] = [Self::Medallion, Self::Blossom, Self::Star, Self::Prayer];
    /// Its name on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Self::Medallion => "medallion",
            Self::Blossom => "blossom",
            Self::Star => "star",
            Self::Prayer => "prayer",
        }
    }
    /// Knots to the metre, across and along, that suit the drawing.
    pub fn knots(self) -> P {
        match self {
            Self::Medallion | Self::Blossom => [520.0, 520.0],
            Self::Star => [300.0, 340.0],
            Self::Prayer => [380.0, 420.0],
        }
    }
}

const INK: u8 = 0; // walnut husk and iron
const RED: u8 = 1; // madder
const NAVY: u8 = 2; // indigo, many dips
const IVORY: u8 = 3; // undyed
const GOLD: u8 = 4; // weld
const SKY: u8 = 5; // indigo, one dip
const ROSE: u8 = 6; // madder, second bath
const GREEN: u8 = 7; // weld over indigo
const CAMEL: u8 = 8; // undyed camel
/// Linear colours of the dyed wool.
const DYES: [V; 9] = [[0.022, 0.014, 0.011], [0.235, 0.022, 0.017], [0.011, 0.022, 0.070], [0.600, 0.500, 0.345], [0.430, 0.235, 0.050], [0.075, 0.170, 0.260], [0.440, 0.140, 0.095], [0.050, 0.095, 0.045], [0.300, 0.180, 0.090]];

/// A carpet, tied.
#[derive(Debug, Clone)]
pub struct Carpet {
    /// Width and length in metres, without the fringe.
    pub size: P,
    /// How many knots across and along.
    pub knots: [usize; 2],
    /// The dye of every knot, row by row from the foot.
    pub dyes: Vec<u8>,
    /// Which carpet it is.
    pub seed: u32,
}

/// Length of the fringe at each end, in metres.
pub const FRINGE: f32 = 0.07;
/// Height of the pile in metres.
pub const PILE: f32 = 0.007;

// ---- what the flowers are made of; each gives a dye, or nothing where it is not ----

type Ink = Option<u8>;

/// A flower from above: outline, petals, ring, heart. `k` is a knot.
fn rosette(q: P, r: f32, n: f32, k: f32, c: [u8; 4]) -> Ink {
    let rho = q[0].hypot(q[1]);
    if rho > r {
        return None;
    }
    let lobe = (0.5 * n * q[1].atan2(q[0])).cos().abs();
    let rim = r * (0.74 + 0.26 * lobe.powf(0.6));
    let line = (0.10 * r).max(0.8 * k);
    Some(if rho > rim {
        return None;
    } else if rho > rim - line {
        c[0]
    } else if rho > 0.52 * r {
        if lobe < 0.22 && r > 9.0 * k { c[0] } else { c[1] }
    } else if rho > 0.52 * r - line {
        c[0]
    } else if rho > 0.24 * r {
        c[2]
    } else {
        c[3]
    })
}

/// A blossom from the side, opening towards +y, `r` about half its height.
fn palmette(q: P, r: f32, k: f32, c: [u8; 4]) -> Ink {
    let line = (0.07 * r).max(0.8 * k);
    // two sepals curl away at the foot
    let s = [q[0].abs() - 0.52 * r, q[1] + 0.62 * r];
    let sepal = s[0].hypot(s[1] * 1.5) - 0.30 * r;
    let b = [q[0], q[1] + 0.72 * r];
    let (rho, a) = (b[0].hypot(b[1]) / (1.62 * r), b[0].atan2(b[1]));
    if a.abs() < 1.35 {
        // more petals where there are knots enough to draw them
        let lobe = (if r > 17.0 * k { 6.8 } else { 4.5 } * a).cos().abs();
        let rim = (1.0 - 0.21 * a * a) * (0.84 + 0.16 * lobe.powf(0.8)) * if a.abs() < 0.17 { 1.0 + 0.5 * (0.17 - a.abs()) } else { 1.0 };
        let w = line / (1.62 * r);
        if rho < rim {
            return Some(if rho > rim - w {
                c[0]
            } else if rho > 0.66 * rim {
                if lobe < 0.25 && r > 10.0 * k { c[0] } else { c[1] }
            } else if rho > 0.66 * rim - w {
                c[0]
            } else if rho > 0.38 * rim {
                if (9.0 * a).cos() > 0.70 && r > 14.0 * k { c[3] } else { c[2] }
            } else if rho > 0.38 * rim - w {
                c[0]
            } else {
                c[3]
            });
        }
    }
    if sepal < 0.0 { Some(if sepal > -line { c[0] } else { c[2] }) } else { None }
}

/// A long leaf from the origin along +x, bent by `curl`, its edge toothed: outline, light, dark.
fn leaf(q: P, long: f32, wide: f32, curl: f32, k: f32, c: [u8; 3]) -> Ink {
    let t = q[0] / long;
    if !(0.0..1.0).contains(&t) {
        return None;
    }
    let v = q[1] - curl * long * t * t;
    let tooth = 0.82 + 0.18 * (t * long / (3.2 * wide.max(4.0 * k)) * 4.0).fract();
    let half = wide * (PI * t.powf(0.75)).sin().max(0.0).powf(0.8) * tooth;
    let d = v.abs() / (1.0 + (2.0 * curl * t).powi(2)).sqrt();
    if d > half {
        return None;
    }
    Some(if d > half - 0.8 * k && wide > 2.2 * k {
        c[0]
    } else if v > 0.0 {
        c[1]
    } else {
        c[2]
    })
}

/// A leaf bent round the origin at radius `r`, `reach` radians to either side of +x.
fn sickle(q: P, r: f32, wide: f32, reach: f32, k: f32, c: [u8; 3]) -> Ink {
    let t = q[1].atan2(q[0]) / reach;
    if t.abs() > 1.0 {
        return None;
    }
    let v = q[0].hypot(q[1]) - r * (1.0 + 0.10 * t);
    let half = wide * (1.0 - t * t).powf(0.7) * (0.84 + 0.16 * (t * reach * r / (1.6 * wide)).rem_euclid(1.0));
    if v.abs() > half {
        return None;
    }
    Some(if v.abs() > half - 0.9 * k {
        c[0]
    } else if v > 0.0 {
        c[1]
    } else {
        c[2]
    })
}

fn turn(q: P, a: f32) -> P {
    let (s, c) = a.sin_cos();
    [q[0] * c + q[1] * s, q[1] * c - q[0] * s]
}

/// Colours for flowers on a ground, the `n`th of them.
fn flower_dyes(ground: u8, n: u32) -> [u8; 4] {
    let sets: [[u8; 4]; 5] = match ground {
        NAVY | INK => [[INK, RED, IVORY, GOLD], [INK, IVORY, ROSE, RED], [INK, ROSE, RED, IVORY], [INK, GOLD, RED, SKY], [INK, SKY, IVORY, RED]],
        IVORY | CAMEL | GOLD => [[INK, RED, ROSE, GOLD], [INK, NAVY, SKY, IVORY], [INK, ROSE, RED, IVORY], [INK, SKY, NAVY, GOLD], [INK, GREEN, GOLD, RED]],
        _ => [[INK, NAVY, SKY, IVORY], [INK, IVORY, ROSE, NAVY], [INK, SKY, IVORY, RED], [INK, GOLD, NAVY, IVORY], [INK, GREEN, IVORY, GOLD]],
    };
    sets[n as usize % 5]
}
fn vine_dye(ground: u8) -> u8 {
    match ground {
        IVORY | CAMEL | GOLD => GREEN,
        NAVY | INK => CAMEL,
        _ => GOLD,
    }
}

/// Part of the drawing that is filled with spiral vines.
struct Bed {
    all: Vec<Scroll>,
    ground: u8,
}

/// Vines are laid out this much larger than they are tied.
const GROWN: f32 = 3.6;

impl Bed {
    fn new(edge: &[P], ground: u8, seed: u32) -> Self {
        let edge: Vec<P> = edge.iter().map(|p| [p[0] * GROWN, p[1] * GROWN]).collect();
        let mut all = scrolls(&Web { root: edge[0], heart: edge[0], edge, seed, note: 0 }, 0.075);
        for s in &mut all {
            s.c = [s.c[0] / GROWN, s.c[1] / GROWN];
            s.r /= GROWN;
        }
        Self { all, ground }
    }
    fn at(&self, p: P, k: f32) -> u8 {
        let mut out = self.ground;
        for (n, s) in self.all.iter().enumerate() {
            let q = [p[0] - s.c[0], p[1] - s.c[1]];
            let rho = q[0].hypot(q[1]);
            if rho > 1.45 * s.r {
                continue;
            }
            let luck = hash(n as i32, 7, 3);
            if let Some(c) = if s.r > 0.075 { palmette(turn(q, s.start), 0.40 * s.r, k, flower_dyes(self.ground, luck)) } else { rosette(q, 0.40 * s.r, 8.0, k, flower_dyes(self.ground, luck)) } {
                return c;
            }
            let g0 = (s.turn * (q[1].atan2(q[0]) - s.start)).rem_euclid(TAU);
            for g in [g0, g0 + TAU] {
                if g > 9.2 {
                    continue;
                }
                let wind = |g: f32| s.r * (1.0 - 0.60 * ((g - 4.7) / 5.7).max(0.0).powf(0.85));
                let off = rho - wind(g);
                // small flowers and pairs of leaves by turns along the stem
                let gap = (0.062 / s.r).clamp(0.52, 1.1);
                let m = ((g - 0.55) / gap).round().max(0.0);
                let gm = 0.55 + m * gap;
                if gm < 9.0 {
                    let q = [(g - gm) * wind(gm), off];
                    if m as i32 % 2 == 0 {
                        if let Some(c) = rosette(q, (0.15 * s.r).clamp(3.2 * k, 0.017), 5.0, k, flower_dyes(self.ground, luck / 7 + m as u32)) {
                            return c;
                        }
                    } else {
                        let long = (0.36 * s.r).clamp(5.0 * k, 0.034);
                        for side in [1.0f32, -1.0] {
                            let l = turn([q[0] + 0.3 * long, q[1] * side], 0.75);
                            if let Some(c) = leaf(l, long, 0.24 * long, -0.35, k, [INK, if self.ground == IVORY { SKY } else { GREEN }, if self.ground == IVORY { GREEN } else { SKY }]) {
                                out = c;
                            }
                        }
                    }
                }
                if off.abs() < (0.6 * k).max(0.0011) && out == self.ground {
                    out = vine_dye(self.ground);
                }
            }
        }
        out
    }
}

/// The colours of one carpet.
#[derive(Clone, Copy)]
struct Way {
    field: u8,
    border: u8,
    heart: u8,
    corner: u8,
    guard: u8,
}

struct Plan {
    design: Design,
    size: P,
    k: f32,
    way: Way,
    /// Half the field inside the borders.
    field: P,
    beds: Vec<Bed>,
    seed: u32,
}

/// Where a point is in a band that runs round the carpet: place within the repeat, across, which
/// repeat, and whether it is a corner.
struct Run {
    u: f32,
    v: f32,
    n: i32,
    corner: bool,
    pitch: f32,
}

impl Plan {
    fn new(design: Design, size: P, seed: u32) -> Self {
        let ways = match design {
            Design::Medallion | Design::Blossom => [[RED, NAVY, NAVY, IVORY, IVORY], [NAVY, RED, RED, CAMEL, IVORY], [IVORY, RED, NAVY, RED, NAVY]],
            Design::Star => [[RED, NAVY, NAVY, SKY, IVORY], [NAVY, RED, RED, GREEN, GOLD], [RED, GREEN, NAVY, GOLD, IVORY]],
            Design::Prayer => [[RED, IVORY, NAVY, SKY, NAVY], [GREEN, RED, RED, GOLD, IVORY], [NAVY, GOLD, RED, ROSE, IVORY]],
        };
        let [field, border, heart, corner, guard] = ways[(seed % 3) as usize];
        let way = Way { field, border, heart, corner, guard };
        let wide = Self::border_of(design, size);
        let half = [0.5 * size[0] - wide, 0.5 * size[1] - wide];
        let k = 1.0 / design.knots()[0];
        let mut plan = Self { design, size, k, way, field: half, beds: Vec::new(), seed };
        if design == Design::Medallion {
            let quarter = |from: f32, f: &dyn Fn(f32) -> P| (0..=40).map(|i| f(from + (0.5 * PI) * i as f32 / 40.0)).collect::<Vec<P>>();
            let [fx, fy] = half;
            let grow = |p: P, by: f32| [p[0] * by, p[1] * by];
            // the field: quarter of it, less medallion and corner
            let mut edge = vec![[plan.rim(0.0)[0] * 1.03, 0.0], [fx, 0.0]];
            edge.extend(quarter(0.0, &|a| {
                let r = grow(plan.rim(0.5 * PI - a), 0.89);
                [fx - r[0], fy - r[1]]
            }));
            edge.push([0.0, fy]);
            edge.extend(quarter(0.0, &|a| grow(plan.rim(0.5 * PI - a), 1.03)));
            plan.beds.push(Bed::new(&edge, field, seed * 3 + 1));
            // the medallion between its rim and its heart
            let mut edge = quarter(0.0, &|a| grow(plan.rim(a), 0.90));
            edge.extend(quarter(0.0, &|a| grow(plan.rim(0.5 * PI - a), 0.43)));
            plan.beds.push(Bed::new(&edge, heart, seed * 3 + 2));
            // a corner piece, seen from its corner
            let mut edge = vec![[0.0, 0.0]];
            edge.extend(quarter(0.0, &|a| grow(plan.rim(a), 0.78)));
            plan.beds.push(Bed::new(&edge, corner, seed * 3 + 3));
        }
        if design == Design::Prayer {
            let [fx, fy] = half;
            // the spandrel over the niche
            let mut edge = vec![[fx, 0.42 * fy], [fx, fy], [0.0, fy]];
            edge.extend((0..=30).map(|i| {
                let x = fx * i as f32 / 30.0;
                [x, plan.niche(x) + 0.012]
            }));
            plan.beds.push(Bed::new(&edge, heart, seed * 3 + 1));
        }
        plan
    }
    fn border_of(design: Design, size: P) -> f32 {
        size[0].min(size[1]) * if design == Design::Prayer { 0.20 } else { 0.165 }
    }
    /// How much longer than wide the medallion is.
    fn stretch(&self) -> f32 {
        (self.field[1] / self.field[0]).clamp(1.0, 1.35)
    }
    /// The medallion's outline at an angle.
    fn rim(&self, a: f32) -> P {
        let lobe = (4.0 * a).cos().abs();
        let r = 0.60 * self.field[0] * (0.80 + 0.20 * lobe.powf(0.75));
        [r * a.cos(), r * a.sin() * self.stretch()]
    }
    /// How far out a point is, 1 on the medallion's outline.
    fn out(&self, p: P) -> f32 {
        let q = [p[0], p[1] / self.stretch()];
        let lobe = (4.0 * q[1].atan2(q[0])).cos().abs();
        q[0].hypot(q[1]) / (0.60 * self.field[0] * (0.80 + 0.20 * lobe.powf(0.75)))
    }
    /// Height of the prayer niche's edge at `x` from the middle.
    fn niche(&self, x: f32) -> f32 {
        let [fx, fy] = self.field;
        let t = (x.abs() / (0.84 * fx)).min(1.0);
        // it climbs in steps to a point, hollow then round
        let y = 0.44 + 0.44 * (1.0 - t).powf(1.25) + 0.022 * (1.0 - t) * (t * 4.0 * TAU).cos();
        y * fy
    }

    fn run(&self, p: P, e0: f32, e1: f32, want: f32) -> Run {
        let (dx, dy) = (0.5 * self.size[0] - p[0].abs(), 0.5 * self.size[1] - p[1].abs());
        let mid = 0.5 * (e0 + e1);
        if dx < e1 && dy < e1 {
            return Run { u: (mid - dx) * p[0].signum(), v: (mid - dy) * p[1].signum(), n: 0, corner: true, pitch: e1 - e0 };
        }
        let long = dx < dy;
        let (half, s, v) = if long { (0.5 * self.size[1] - e1, p[1] * p[0].signum(), dx - mid) } else { (0.5 * self.size[0] - e1, -p[0] * p[1].signum(), dy - mid) };
        // an odd number of whole repeats, so that one sits in the middle
        let n = (((2.0 * half / want - 1.0) * 0.5).round().max(0.0) * 2.0 + 1.0).max(1.0);
        let pitch = 2.0 * half / n;
        let f = (s + half) / pitch;
        Run { u: (f - f.floor() - 0.5) * pitch, v, n: f.floor() as i32, corner: false, pitch }
    }

    /// The great border.
    fn border(&self, r: &Run, wide: f32) -> u8 {
        let (k, ground) = (self.k, self.way.border);
        let h = 0.5 * wide;
        let dyes = |n: i32| flower_dyes(ground, n.rem_euclid(5) as u32);
        if r.corner {
            return rosette([r.u, r.v], 0.80 * h, 16.0, k, dyes(1)).or_else(|| rosette([r.u.abs() - 0.86 * h, r.v.abs() - 0.86 * h], 0.24 * h, 5.0, k, dyes(3))).unwrap_or(ground);
        }
        let side = if r.n % 2 == 0 { 1.0f32 } else { -1.0 };
        match self.design {
            Design::Medallion | Design::Blossom => {
                // blossoms face in and out by turns; a vine swings between them
                if let Some(c) = palmette([r.u, r.v * side + 0.04 * h], 0.60 * h, k, dyes(r.n)) {
                    return c;
                }
                let a = r.u.abs() - 0.5 * r.pitch;
                if let Some(c) = rosette([a, r.v], 0.32 * h, 8.0, k, dyes(r.n.max(0) / 2 + 3)) {
                    return c;
                }
                let green = if ground == IVORY { [INK, SKY, GREEN] } else { [INK, GREEN, SKY] };
                for s in [1.0f32, -1.0] {
                    // leaves sweep round each blossom
                    let q = turn([r.u.abs() - 0.52 * h, r.v * side * s + 0.10 * h], -0.5);
                    if let Some(c) = leaf([-turn(q, 0.0)[0] + 0.62 * h, q[1]], 0.95 * h, 0.13 * h, 0.55, k, green) {
                        return c;
                    }
                }
                let vine = 0.62 * h * (PI * (r.u / r.pitch + 0.5)).sin() * side;
                if (r.v - vine).abs() < 1.3 * k { vine_dye(ground) } else { ground }
            }
            Design::Star => {
                // cartouches and stars by turns, stepped
                let (x, y) = (r.u.abs() / r.pitch * 2.0, r.v.abs() / h);
                let d = if r.n % 2 == 0 { (x * 0.95).max(y * 1.18).max((x + y) * 0.72) } else { (x * 1.25 + y * 0.95).min((x * 1.9).max(y * 1.35)) };
                let c = dyes(r.n);
                let inner = [r.u, r.v];
                if d < 0.94 {
                    if d > 0.84 {
                        IVORY
                    } else if d > 0.76 {
                        INK
                    } else {
                        rosette(inner, 0.48 * h, 8.0, k, [c[0], c[2], c[1], c[3]]).unwrap_or(c[1])
                    }
                } else {
                    // hooks in the gaps
                    let (hx, hy) = ((1.0 - x) * r.pitch * 0.5, h - r.v.abs());
                    if hx < 0.10 * h || (hy - 0.24 * h).abs() < 0.06 * h && hx < 0.36 * h { GOLD } else { ground }
                }
            }
            Design::Prayer => {
                // carnations and tulips on their stems
                let q = [r.u, r.v * side];
                if r.n % 2 == 0 {
                    // a carnation: a fan with a jagged edge
                    let b = [q[0], q[1] + 0.25 * h];
                    let (rho, a) = (b[0].hypot(b[1]) / h, b[0].atan2(b[1]));
                    let rim = 0.88 * (1.0 - 0.10 * (9.0 * a).cos().abs());
                    if a.abs() < 1.0 && rho < rim {
                        return if rho > rim - 0.09 {
                            INK
                        } else if rho > 0.60 {
                            RED
                        } else if rho > 0.52 {
                            INK
                        } else if (7.0 * a).cos() > 0.2 {
                            IVORY
                        } else {
                            NAVY
                        };
                    }
                    if b[0].hypot(b[1] + 0.02 * h) < 0.17 * h {
                        return GREEN;
                    }
                } else {
                    // a tulip: three points
                    let y = (q[1] + 0.30 * h) / h;
                    let half = 0.34 * (y * 2.1).max(0.0).sqrt().min(1.0) * (1.0 + 0.25 * y);
                    let x = q[0].abs() / h;
                    let top = 0.95 - 0.42 * (1.0 - (x / 0.16 - 1.0).abs().min(1.0)) - 0.25 * x;
                    if y > 0.0 && y < top && x < half {
                        return if x > half - 0.07 || y > top - 0.09 {
                            INK
                        } else if x < 0.10 {
                            GOLD
                        } else {
                            NAVY
                        };
                    }
                }
                for s in [1.0f32, -1.0] {
                    if let Some(c) = leaf(turn([q[0] * s, q[1] + 0.86 * h], 0.35), 0.86 * h, 0.12 * h, 0.45, k, [INK, GREEN, SKY]) {
                        return c;
                    }
                }
                if q[0].abs() < 1.1 * k && q[1] < 0.0 { GREEN } else { ground }
            }
        }
    }

    /// The narrow borders on either side of it.
    fn guard(&self, r: &Run, wide: f32, ground: u8) -> u8 {
        let (k, h) = (self.k, 0.5 * wide);
        let dyes = flower_dyes(ground, r.n.rem_euclid(3) as u32);
        if r.corner {
            return rosette([r.u, r.v], 0.8 * h, 8.0, k, dyes).unwrap_or(ground);
        }
        if self.design == Design::Star {
            // running dog
            let x = (r.u / r.pitch + 0.5).fract();
            let y = (r.v / h + 1.0) * 0.5;
            return if (x - y).rem_euclid(1.0) < 0.5 { ground } else { RED };
        }
        if let Some(c) = rosette([r.u, r.v], 0.74 * h, 6.0, k, dyes) {
            return c;
        }
        let vine = 0.55 * h * (TAU * (r.u / r.pitch + 0.5)).sin();
        if (r.v - vine).abs() < 0.9 * k { vine_dye(ground) } else { ground }
    }

    fn at(&self, p: P) -> u8 {
        let e = (0.5 * self.size[0] - p[0].abs()).min(0.5 * self.size[1] - p[1].abs());
        let all = Self::border_of(self.design, self.size);
        if e < all {
            let line = (0.018 * all).max(1.5 * self.k);
            // from the outside in: edge, guard, great border, guard
            let (a, b, c, d) = (0.055 * all, 0.215 * all, 0.785 * all, 0.955 * all);
            let near = |x: f32| (e - x).abs() < line;
            if e < a - line {
                return if self.way.border == RED { NAVY } else { RED };
            }
            if near(a) || near(b) || near(c) || near(d) {
                return if (e - a).abs().min((e - b).abs()).min((e - c).abs()).min((e - d).abs()) < 0.4 * line { IVORY } else { INK };
            }
            if e < b {
                return self.guard(&self.run(p, a, b, 1.45 * (b - a)), b - a, self.way.guard);
            }
            if e < c {
                let w = c - b;
                return self.border(&self.run(p, b, c, if self.design == Design::Star { 1.05 } else { 0.98 } * w), w);
            }
            if e < d {
                return self.guard(&self.run(p, c, d, 1.45 * (d - c)), d - c, self.way.guard);
            }
            return self.way.border;
        }
        match self.design {
            Design::Medallion => self.medallion(p),
            Design::Blossom => self.blossom(p),
            Design::Star => self.star(p),
            Design::Prayer => self.prayer(p),
        }
    }

    fn medallion(&self, p: P) -> u8 {
        let (k, way) = (self.k, self.way);
        let q = [p[0].abs(), p[1].abs()];
        let size = 0.60 * self.field[0];
        let line = 1.6 * k / size;
        let rings = |o: f32, inner: u8| -> Ink {
            // ivory between two dark lines
            if o > 1.0 {
                None
            } else if o > 1.0 - line {
                Some(INK)
            } else if o > 1.0 - 2.6 * line {
                Some(if inner == IVORY { RED } else { IVORY })
            } else if o > 1.0 - 3.6 * line {
                Some(INK)
            } else {
                Some(inner)
            }
        };
        let o = self.out(p);
        if o < 1.0 {
            // the heart
            if let Some(c) = rings(o / 0.42, way.corner) {
                if c != way.corner {
                    return c;
                }
                let r = 0.30 * size;
                let s = [p[0], p[1] / self.stretch()];
                return rosette(s, r, 16.0, k, flower_dyes(way.corner, 0)).unwrap_or(c);
            }
            if let Some(c) = rings(o, way.heart) {
                return if c == way.heart { self.beds[1].at(q, k) } else { c };
            }
        }
        // pendants above and below
        let top = self.rim(0.5 * PI)[1];
        let y = q[1] - top;
        if y > -0.01 && y < 0.62 * size {
            let c = [q[0], y - 0.30 * size];
            let a = c[0].atan2(c[1].abs());
            let rho = c[0].hypot(c[1] * 0.72) / (0.20 * size * (0.80 + 0.20 * (3.0 * a).cos().abs()));
            if let Some(d) = rings(rho, way.heart) {
                return if d == way.heart { palmette([q[0], y - 0.30 * size], 0.115 * size, k, flower_dyes(way.heart, 1)).unwrap_or(d) } else { d };
            }
            if q[0] < 1.6 * k && y < 0.50 * size {
                return IVORY;
            }
        }
        // corners: a quarter of the same drawing
        let c = [self.field[0] - q[0], self.field[1] - q[1]];
        let o = self.out(c) / 0.86;
        if let Some(d) = rings(o, way.corner) {
            return if d == way.corner { self.beds[2].at(c, k) } else { d };
        }
        self.beds[0].at(q, k)
    }

    fn blossom(&self, p: P) -> u8 {
        let (k, ground) = (self.k, self.way.field);
        // whole lozenges, one in the middle
        let whole = |half: f32, want: f32| 2.0 * half / ((2.0 * half / want).round().max(1.0));
        let (w, h) = (whole(self.field[0], 0.265), whole(self.field[1], 0.345));
        let (x, y) = (p[0].abs() / w, p[1].abs() / h);
        let mut out = ground;
        // two sets of centres, half a step apart
        for (off, kind) in [(0.0f32, 0), (0.5, 1)] {
            let (i, j) = ((x - off).round(), (y - off).round());
            let q = [(x - off - i) * w, (y - off - j) * h];
            let n = hash((i.abs() * 2.0) as i32 + kind, j.abs() as i32, 5);
            let up = if (i as i32 + j as i32 + kind).rem_euclid(2) == 0 { 1.0 } else { -1.0 };
            let c = flower_dyes(ground, n);
            if let Some(c) = if kind == 0 { palmette([q[0], q[1] * up], 0.235 * w, k, c) } else { rosette(q, 0.165 * w, 16.0, k, c) } {
                return c;
            }
            if kind == 0 {
                // two long leaves curl round each blossom
                if let Some(c) = sickle([q[0].abs(), q[1] * up], 0.375 * w, 0.052 * w, 1.05, k, if ground == IVORY { [INK, SKY, GREEN] } else { [INK, GREEN, SKY] }) {
                    return c;
                }
            }
        }
        // the lozenge of vine that joins them, with small flowers on it
        let (u, v) = ((x - x.round()).abs(), (y - y.round()).abs());
        let s = u + v + 0.045 * (3.0 * TAU * (u - v)).sin();
        let along = u - v;
        let m = (along / 0.166).round();
        let q = [(along - m * 0.166) * w * 0.8, (s - 0.5 - 0.0) * w * 0.8];
        if m.abs() < 2.5
            && let Some(c) = rosette(q, 0.050 * w, 6.0, k, flower_dyes(ground, (m.abs() as u32) + 1))
        {
            return c;
        }
        if q[1].abs() < 1.0 * k {
            out = vine_dye(ground);
        }
        // buds on short stalks fill what is left
        let (a, b) = ((x * 4.0).fract() - 0.5, (y * 4.0).fract() - 0.5);
        if out == ground && ((x * 4.0).floor() + (y * 4.0).floor()) as i32 % 2 == 0
            && let Some(c) = rosette([a * w / 4.0, b * h / 4.0], 0.036 * w, 5.0, k, flower_dyes(ground, ((x * 4.0) as u32) * 3 + (y * 4.0) as u32))
        {
            return c;
        }
        out
    }

    fn star(&self, p: P) -> u8 {
        let (k, way) = (self.k, self.way);
        let whole = |half: f32, want: f32| 2.0 * half / ((2.0 * half / want - 1.0).max(0.0) / 2.0).round().mul_add(2.0, 1.0);
        let (w, h) = (whole(self.field[0], 0.78), whole(self.field[1], 0.84));
        let (x, y) = (p[0] / w, p[1] / h);
        let s = w.min(h);
        // two squares, one on its corner
        let star = |q: P, r: f32| (q[0].abs().max(q[1].abs())).min((q[0].abs() + q[1].abs()) * std::f32::consts::FRAC_1_SQRT_2) / r;
        let q = [(x - x.round()) * w, (y - y.round()) * h];
        let o = star(q, 0.325 * s);
        let l = 1.7 * k / (0.325 * s);
        if o < 1.0 {
            if o > 1.0 - l {
                return INK;
            }
            if o > 1.0 - 2.4 * l {
                return IVORY;
            }
            if o < 0.44 {
                return if o > 0.40 { IVORY } else { rosette(q, 0.11 * s, 8.0, k, flower_dyes(way.corner, 1)).unwrap_or(way.corner) };
            }
            // eight blossoms round the heart, angular stems between
            let a = q[1].atan2(q[0]);
            let step = PI / 4.0;
            let b = a - (a / step).round() * step;
            let rho = q[0].hypot(q[1]);
            let c = [rho * b.sin(), rho * b.cos() - 0.228 * s];
            let (cx, cy) = (c[0].abs(), c[1].abs());
            let d = (cx + cy).min(cx.max(cy) * 1.25);
            if d < 0.042 * s {
                return if d > 0.034 * s {
                    INK
                } else if d > 0.017 * s {
                    [GOLD, IVORY][((a / step).round() as i32).rem_euclid(2) as usize]
                } else {
                    RED
                };
            }
            if (rho - 0.228 * s).abs() < 0.8 * k || (cx < 0.7 * k && rho < 0.228 * s) {
                return GOLD;
            }
            return way.heart;
        }
        // lozenges in the gaps between four stars
        let q = [(x - x.floor() - 0.5) * w, (y - y.floor() - 0.5) * h];
        let d = (q[0].abs() + q[1].abs()) / (0.235 * s);
        let d = d.min(star(q, 0.150 * s));
        if d < 1.0 {
            return if d > 0.92 {
                INK
            } else if d > 0.82 {
                GOLD
            } else if d > 0.76 {
                INK
            } else {
                rosette(q, 0.10 * s, 8.0, k, flower_dyes(way.corner, 2)).unwrap_or(way.corner)
            };
        }
        // the ground: stepped stems with leaves, mirrored about every axis
        let (u, v) = ((x - x.round()).abs() * w, (y - y.round()).abs() * h);
        let g = 0.150 * s;
        let (a, b) = ((u + v) / g, (u - v) / g);
        let (fa, fb) = (a - a.round(), b - b.round());
        let cell = (a.round() as i32, b.round() as i32);
        if fa.abs().max(fb.abs()) < 0.17 {
            let d = fa.abs().max(fb.abs());
            return if d > 0.12 { INK } else { [SKY, IVORY, GOLD, ROSE][(hash(cell.0, cell.1.abs(), 9) % 4) as usize] };
        }
        let on = if (cell.0 + cell.1).rem_euclid(2) == 0 { fa } else { fb };
        if on.abs() * g < 0.75 * k {
            return if way.field == RED { GOLD } else { CAMEL };
        }
        way.field
    }

    fn prayer(&self, p: P) -> u8 {
        let (k, way) = (self.k, self.way);
        let [fx, fy] = self.field;
        let q = [p[0].abs(), p[1]];
        let edge = self.niche(q[0]);
        let line = 1.7 * k;
        // over the arch
        let slope = (self.niche(q[0] + 0.004) - self.niche(q[0] - 0.004)) / 0.008;
        let d = (p[1] - edge) / (1.0 + slope * slope).sqrt();
        if d > 0.0 || (q[0] > 0.84 * fx && p[1] > 0.44 * fy) {
            return if d < line {
                INK
            } else if d < 2.8 * line {
                IVORY
            } else if d < 3.8 * line {
                INK
            } else {
                self.beds[0].at(q, k)
            };
        }
        // columns carry it
        let c = q[0] - 0.90 * fx;
        let foot = p[1] + fy;
        if c > -0.085 * fx {
            let wide = if p[1] > 0.36 * fy || foot < 0.11 * fy { 0.084 } else { 0.050 } * fx;
            if c.abs() < wide {
                if c.abs() > wide - line {
                    return INK;
                }
                if p[1] > 0.36 * fy || foot < 0.11 * fy {
                    let y = if p[1] > 0.0 { p[1] - 0.40 * fy } else { foot - 0.055 * fy };
                    return rosette([c, y], 0.060 * fx, 6.0, k, flower_dyes(IVORY, 0)).unwrap_or(IVORY);
                }
                // banded like a barber's pole
                return if ((p[1] + c.abs() * 0.8) / (0.055 * fy)).rem_euclid(1.0) < 0.5 { IVORY } else { way.heart };
            }
            return way.field;
        }
        // the lamp on its chain
        let y = (p[1] - 0.30 * fy) / (0.21 * fy);
        if q[0] < 0.7 * k && y > 0.75 && d < -0.01 {
            return GOLD;
        }
        if y.abs() < 1.0 {
            let x = q[0] / (0.23 * fx);
            let half = if y > 0.45 {
                0.42 + 0.55 * (y - 0.45)
            } else if y > -0.62 {
                0.42 + 0.58 * (1.0 - ((y + 0.10) / 0.55).powi(2)).max(0.0).sqrt()
            } else {
                0.30 + 0.5 * (-0.62 - y)
            };
            if x < half {
                let l = line / (0.23 * fx);
                return if x > half - l || y.abs() > 0.96 || (y - 0.45).abs() < 0.03 || (y + 0.62).abs() < 0.03 {
                    INK
                } else if !(-0.62..=0.45).contains(&y) {
                    GOLD
                } else {
                    rosette([p[0], p[1] - 0.28 * fy], 0.115 * fx, 8.0, k, [INK, RED, GOLD, IVORY]).unwrap_or(IVORY)
                };
            }
        }
        // a spray of flowers grows from the foot
        for (n, (x, top, lean)) in [(0.0f32, 0.62f32, 0.0f32), (0.0, 0.48, 0.30), (0.0, 0.34, 0.62)].into_iter().enumerate() {
            let s = foot / (top * fy);
            if !(0.02..1.25).contains(&s) {
                continue;
            }
            let at = x + lean * fx * s.min(1.0).powf(1.5);
            let b = [q[0] - at, foot - top * fy];
            let b = if n == 0 { [p[0], b[1]] } else { turn(b, -0.35 * n as f32) };
            if let Some(c) = palmette(b, 0.115 * fx, k, flower_dyes(way.field, n as u32)) {
                return c;
            }
            if s < 1.0 {
                if (q[0] - at).abs() < 0.8 * k {
                    return if way.field == GREEN { GOLD } else { GREEN };
                }
                // leaves by turns
                let m = (s * 5.0).floor();
                let l = turn([q[0] - at, foot - (m + 0.2) / 5.0 * top * fy], 0.75);
                if let Some(c) = leaf(l, 0.13 * fx, 0.022 * fx, -0.3, k, [INK, if way.field == GREEN { IVORY } else { GREEN }, SKY]) {
                    return c;
                }
            }
        }
        way.field
    }
}

/// Designs a carpet of this size in metres and ties it.
pub fn weave(design: Design, size: P, seed: u32) -> Carpet {
    let plan = Plan::new(design, size, seed);
    let dense = design.knots();
    let knots = [(size[0] * dense[0]).round() as usize, (size[1] * dense[1]).round() as usize];
    let mut dyes = vec![0u8; knots[0] * knots[1]];
    par_rows(&mut dyes, knots[0], |j, row| {
        for (i, o) in row.iter_mut().enumerate() {
            *o = plan.at([((i as f32 + 0.5) / knots[0] as f32 - 0.5) * size[0], ((j as f32 + 0.5) / knots[1] as f32 - 0.5) * size[1]]);
        }
    });
    Carpet { size, knots, dyes, seed: plan.seed }
}

impl Carpet {
    /// Wool at a point from the middle of the carpet, `px` metres to the pixel. Nothing covers what
    /// lies beyond the edge and between the threads of the fringe.
    pub fn look(&self, p: P, px: f32) -> Dot {
        let [w, l] = self.size;
        let (ex, ey) = (0.5 * w - p[0].abs(), 0.5 * l - p[1].abs());
        let s = self.seed as f32 * 1.37;
        if ex < 0.0 && ex > -0.006 && ey > 0.0 {
            // the sides are bound with wool
            let t = -ex / 0.006;
            let wrap = (p[1] * 520.0 + t).sin();
            let c = mul(DYES[NAVY as usize], 1.5 + 0.35 * wrap * ss(0.004, 0.001, px));
            return Dot { albedo: c, rough: 0.95, metal: 0.0, height: 0.005 * (1.0 - (2.0 * t - 1.0).powi(2)).max(0.0).sqrt() + 0.0004 * wrap, cover: 1.0 };
        }
        if ex < 0.0 || ey < -FRINGE {
            return Dot::default();
        }
        if ey < 0.0 {
            return self.fringe(p, -ey, px);
        }
        let pitch = [w / self.knots[0] as f32, l / self.knots[1] as f32];
        let f = [(p[0] / w + 0.5) * self.knots[0] as f32, (p[1] / l + 0.5) * self.knots[1] as f32];
        // worn where people walked
        let worn = ss(0.05, 0.55, fbm3([p[0] * 1.7 + s, p[1] * 1.7, s]) + 0.10);
        let near = ss(1.6, 0.5, px / pitch[0]);
        let mut c = [0.0f32; 3];
        let mut height = 0.0f32;
        if near < 1.0 {
            // several knots to the pixel
            let n = (px / pitch[0]).ceil().clamp(1.0, 6.0) as i32;
            for a in 0..n * n {
                let q = [f[0] + ((a % n) as f32 + 0.5) / n as f32 * px / pitch[0] - 0.5 * px / pitch[0], f[1] + ((a / n) as f32 + 0.5) / n as f32 * px / pitch[1] - 0.5 * px / pitch[1]];
                let k = self.wool(q[0].floor() as i32, q[1].floor() as i32, p);
                c = [0, 1, 2].map(|i| c[i] + k[i] / (n * n) as f32);
            }
        }
        if near > 0.0 {
            // the nearest tufts, each a little out of line and leaning to the foot
            let (mut best, mut own) = (-1.0f32, [0, 0]);
            for a in 0..9 {
                let (i, j) = (f[0].floor() as i32 + a % 3 - 1, f[1].floor() as i32 + a / 3 - 1);
                let h = hash(i, j, 77);
                let (u, v) = (unit(h), unit(h.rotate_left(11)));
                let d = [f[0] - i as f32 - 0.5 - 0.30 * (u - 0.5), f[1] - j as f32 - 0.5 - 0.30 * (v - 0.5)];
                let t = 1.0 - (d[0] * d[0] + d[1] * d[1]) * 1.25 + 0.16 * unit(h.rotate_left(21));
                if t > best {
                    best = t;
                    own = [i, j];
                }
            }
            let k = self.wool(own[0], own[1], p);
            // single fibres in the cut end
            let q = [p[0] / pitch[0], p[1] / pitch[1], s];
            let hair = noise(mul(q, 5.5)) * 0.6 + 0.4 * noise(mul(q, 13.0));
            let deep = best.clamp(0.0, 1.0);
            let shade = 0.47 + 0.62 * deep.powf(0.8) + 0.20 * hair;
            c = mix(c, mul(k, shade), near);
            height = near * (deep - 0.75) * 0.0016 + 0.00012 * hair * near;
        }
        let pile = PILE * (1.0 - 0.45 * worn);
        // the edges were clipped round, and the whole lies as cloth lies
        let round = ss(0.0, 0.010, ex.min(ey));
        let grey = c.iter().sum::<f32>() / 3.0;
        let c = mix(c, [grey * 1.08, grey, grey * 0.90], 0.10 + 0.16 * worn);
        Dot { albedo: c, rough: 0.92, metal: 0.0, height: pile * (0.45 + 0.55 * round) + height, cover: 1.0 }
    }

    /// The dyed wool of one knot.
    fn wool(&self, i: i32, j: i32, _p: P) -> V {
        let (a, b) = (i.clamp(0, self.knots[0] as i32 - 1), j.clamp(0, self.knots[1] as i32 - 1));
        let dye = self.dyes[b as usize * self.knots[0] + a as usize];
        // a new hank every hand or so, never quite the colour of the last
        let y = b as f32 / self.knots[1] as f32 * self.size[1];
        let s = self.seed as f32 * 2.1 + dye as f32 * 5.3;
        let hank = (y * 6.5 + 1.2 * noise([y * 2.0, s, 0.0])).floor() as i32;
        let lot = unit(hash(hank, i32::from(dye), self.seed as i32)) - 0.5;
        let slow = noise([y * 14.0, s, 3.0]);
        let one = unit(hash(a, b, 31)) - 0.5;
        let k = 1.0 + 0.17 * lot + 0.09 * slow + 0.20 * one;
        let c = DYES[dye as usize];
        // paler lots are also yellower
        [c[0] * k, c[1] * k * (1.0 + 0.10 * lot), c[2] * k * (1.0 - 0.10 * lot)]
    }

    fn fringe(&self, p: P, out: f32, px: f32) -> Dot {
        let bone = mul(DYES[IVORY as usize], 0.80);
        if out < 0.014 {
            // a hand's end of plain weave
            let (a, b) = ((p[0] * 1900.0).sin(), (out * 3000.0).sin());
            return Dot { albedo: mul(bone, 0.92 + 0.12 * a * b * ss(0.002, 0.0005, px)), rough: 0.95, metal: 0.0, height: 0.0022 + 0.0003 * a * b, cover: 1.0 };
        }
        // warps knotted in bunches, combed by nobody
        let gap = 0.0085;
        let t = (out - 0.014) / (FRINGE - 0.014);
        let (mut cover, mut height, mut c) = (0.0f32, 0.0f32, bone);
        for n in -2..=2 {
            let k = (p[0] / gap).floor() + n as f32;
            let h = hash(k as i32, i32::from(p[1] > 0.0), self.seed as i32 + 5);
            let (u, v) = (unit(h) - 0.5, unit(h.rotate_left(9)));
            let x = (k + 0.5) * gap + u * 0.022 * t * t + 0.0025 * (t * 9.0 + v * 6.0).sin() * t;
            let end = 0.74 + 0.26 * unit(h.rotate_left(17));
            // tied together near the top, below that every thread goes its own way
            let tie = (-((t - 0.12) / 0.045).powi(2)).exp();
            if (p[0] - x).abs() > 0.0075 {
                continue;
            }
            if tie > 0.3 {
                let d = (p[0] - x) / (0.0021 * tie.sqrt() + 0.0004);
                if d.abs() < 1.0 {
                    let z = 0.0030 * (1.0 - d * d).sqrt();
                    if z > height {
                        height = z;
                        c = mul(bone, 0.86 + 0.20 * v + 0.12 * (d * 5.0 + out * 900.0).sin() * ss(0.0012, 0.0004, px));
                        cover = 1.0;
                    }
                }
            }
            for m in 0..7 {
                let g = hash(k as i32, m, self.seed as i32 + 11);
                let (a, b) = (unit(g) - 0.5, unit(g.rotate_left(13)));
                let part = (t - 0.12).max(0.0);
                let x = x + (m as f32 - 3.0) * (0.00052 + 0.0011 * part) + 0.0045 * a * part + 0.0011 * (t * 14.0 + 6.0 * b).sin() * part;
                let half = 0.00046;
                let d = (p[0] - x) / half;
                if d.abs() < 1.0 && t < end * (0.86 + 0.22 * b) {
                    let z = 0.0004 + half * (1.0 - d * d).sqrt() + 0.0013 * b * (1.0 - 0.6 * t);
                    if z > height {
                        height = z;
                        let ply = (d * 1.6 + out * 2600.0).sin() * ss(0.0008, 0.0002, px);
                        c = mul(bone, 0.74 + 0.42 * b + 0.10 * ply - 0.16 * t);
                        cover = 1.0;
                    }
                }
            }
        }
        Dot { albedo: c, rough: 0.95, metal: 0.0, height, cover }
    }

    /// The whole of it, fringe and all, at `step` metres to the texel, the foot in row 0.
    pub fn page(&self, step: f32) -> Page {
        let from = [-0.5 * self.size[0] - 0.006, -0.5 * self.size[1] - FRINGE];
        let size = [(-2.0 * from[0] / step).ceil() as usize, (-2.0 * from[1] / step).ceil() as usize];
        let mut dots = vec![Dot::default(); size[0] * size[1]];
        par_rows(&mut dots, size[0], |j, row| {
            for (i, o) in row.iter_mut().enumerate() {
                *o = self.look([from[0] + (i as f32 + 0.5) * step, from[1] + (j as f32 + 0.5) * step], step);
            }
        });
        Page { size, from, step, dots }
    }
}
