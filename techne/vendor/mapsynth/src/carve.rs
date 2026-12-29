// SPDX-License-Identifier: MPL-2.0
//! Carved stone in the manner of late Gothic Spain, as real relief.
//!
//! A [`Field`] is any flat outline in metres, from a hand's breadth of wall to a whole spandrel,
//! and [`Field::cut`] fills it with an [`Ornament`]: the net that Mudejar masons laid, with
//! pomegranates and shells in its openings, or vines grown for that outline and no other by
//! [`crate::mural`]. Its relief falls to nothing along the outline, so it sits in any frame.
//! A [`Band`] is a moulding that closes on itself: rope, balls, roses, running vine.
//!
//! The relief is several centimetres deep: use it as geometry, not as a normal map.
use crate::field::par_rows;
use crate::mural::{Style, Web, grow};
use crate::solid::{fbm3, hash, lerp, mix, mul, noise, ss, unit};

type V = [f32; 3];
type P = [f32; 2];

/// What a field is filled with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ornament {
    /// Bands that wave past each other, over and under, with fruit, shells and flowers between.
    Net,
    /// Scrolls of vine with birds and flowers.
    Vine,
    /// Rows of scallop shells, each set between two below.
    Shells,
}

/// A piece of wall to be carved.
#[derive(Debug, Clone)]
pub struct Field {
    /// Its outline in metres, counterclockwise.
    pub edge: Vec<P>,
    /// No two seeds are carved alike.
    pub seed: u32,
}

/// A moulding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    /// A twisted rope.
    Rope,
    /// The balls of the time of Isabella, each on its leaf.
    Balls,
    /// Roses side by side.
    Roses,
    /// A stem that swings from edge to edge, with a leaf in every bend.
    Vine,
}

/// One texel of carved wall.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cut {
    /// Metres out of the wall; negative is cut into it.
    pub height: f32,
    /// Linear base colour of the stone.
    pub albedo: V,
    /// How much of the open sky reaches this far down into the carving, 0..1.
    pub open: f32,
}

/// Carving at one resolution, row 0 at the foot.
#[derive(Debug, Clone)]
pub struct Relief {
    /// Texels across and up.
    pub size: [usize; 2],
    /// Wall coordinates of the lower left corner.
    pub from: P,
    /// Metres to the texel.
    pub step: f32,
    /// What is there.
    pub cuts: Vec<Cut>,
}

impl Relief {
    /// Height at a point of the wall.
    pub fn height(&self, p: P) -> f32 {
        let (x, y) = ((p[0] - self.from[0]) / self.step - 0.5, (p[1] - self.from[1]) / self.step - 0.5);
        let (x, y) = (x.clamp(0.0, (self.size[0] - 2) as f32), y.clamp(0.0, (self.size[1] - 2) as f32));
        let (i, j) = (x as usize, y as usize);
        let g = |a: usize, b: usize| self.cuts[(j + b) * self.size[0] + i + a].height;
        let (u, v) = (x - i as f32, y - j as f32);
        lerp(lerp(g(0, 0), g(1, 0), u), lerp(g(0, 1), g(1, 1), u), v)
    }
    /// The nearest texel.
    pub fn at(&self, p: P) -> &Cut {
        let i = (((p[0] - self.from[0]) / self.step).max(0.0) as usize).min(self.size[0] - 1);
        let j = (((p[1] - self.from[1]) / self.step).max(0.0) as usize).min(self.size[1] - 1);
        &self.cuts[j * self.size[0] + i]
    }
}

/// A half round moulding of radius `r`, `d` from its middle.
pub fn roll(d: f32, r: f32) -> f32 {
    (r * r - d * d).max(0.0).sqrt()
}
/// A rope: strands `pitch` apart wind round the roll.
pub fn rope(d: f32, along: f32, r: f32, pitch: f32) -> f32 {
    let t = (d / r).clamp(-1.0, 1.0);
    let strand = ((along / pitch + 0.55 * t.asin()).rem_euclid(1.0) - 0.5).abs() * 2.0;
    roll(d, r) * (0.70 + 0.30 * (1.0 - (1.0 - strand).powi(3)))
}
/// A ball on its little leaf, one every `gap`.
pub fn balls(d: f32, along: f32, r: f32, gap: f32) -> f32 {
    let a = ((along / gap).rem_euclid(1.0) - 0.5) * gap;
    let rho = a.hypot(d);
    let cup = 0.22 * r * ss(1.55 * r, 1.25 * r, rho * (1.0 + 0.16 * (4.0 * d.atan2(a)).cos()));
    (roll(rho, r) * 1.05).max(cup)
}
/// A leaf that curls outward from an edge, one every `gap`; `d` is the distance out.
pub fn crocket(d: f32, along: f32, size: f32, gap: f32) -> f32 {
    let a = ((along / gap).rem_euclid(1.0) - 0.5) * gap;
    if !(0.0..1.3 * size).contains(&d) {
        return 0.0;
    }
    // the stem bends over, and the leaf rolls up at its end
    let bend = 0.30 * size * (d / size).powi(2);
    let stem = 1.2 * roll(a + 0.16 * size - bend, 0.13 * size) * ss(0.95, 0.6, d / size);
    let q = [a - 0.06 * size, d - 0.70 * size];
    let (rho, t) = (q[0].hypot(q[1]), q[1].atan2(q[0]));
    let lobe = (2.5 * t + 0.6).cos().abs();
    let rim = size * (0.27 + 0.21 * lobe.sqrt());
    let k = rho / rim;
    let leaf = if k < 1.0 { size * (0.12 + 0.20 * (1.0 - k.powi(4)).sqrt() - 0.07 * ss(0.16, 0.0, (5.0 * t + 1.2 - std::f32::consts::PI).cos().abs() * k) * k + 0.16 * (1.0 - (k / 0.42).powi(2)).max(0.0).sqrt()) } else { 0.0 };
    stem.max(leaf)
}
/// A scallop shell, hinge down, `r` high.
pub fn shell(p: P, r: f32) -> f32 {
    let q = [p[0], p[1] + 0.50 * r];
    let (rho, a) = (q[0].hypot(q[1]) / r, q[0].atan2(q[1]));
    if a.abs() > 1.45 {
        return 0.30 * roll(q[0].hypot(q[1]), 0.20 * r);
    }
    let ribs = (a * 9.5).cos().abs().powf(0.6);
    let rim = (0.96 - 0.10 * (1.0 - ribs)) * (1.0 - 0.10 * a * a);
    if rho > rim {
        return 0.0;
    }
    let k = rho / rim;
    r * (0.30 * (1.0 - k.powi(3)).max(0.0).sqrt() + 0.10) * (0.72 + 0.28 * ribs) - 0.02 * r * ss(0.74, 0.78, k) * ss(0.84, 0.80, k)
}
/// A flower of `n` petals.
pub fn flower(p: P, r: f32, n: f32) -> f32 {
    let (rho, a) = (p[0].hypot(p[1]) / r, p[1].atan2(p[0]));
    let lobe = (0.5 * n * a).cos().abs();
    let rim = 0.50 + 0.50 * lobe.powf(0.7);
    let petal = if rho < rim { r * 0.42 * (1.0 - (rho / rim).powi(4)).sqrt() * (0.55 + 0.45 * lobe) } else { 0.0 };
    petal.max(1.3 * roll(rho * r, 0.24 * r))
}

/// A pomegranate, `r` half as wide, split open over its seeds.
pub fn pomegranate(p: P, r: f32) -> f32 {
    let q = [p[0], p[1] + 0.12 * r];
    let rho = q[0].hypot(q[1] * 0.88);
    let mut h = 0.80 * roll(rho, r);
    // the split
    let gash = q[0].abs() - 0.30 * r * (1.0 - (q[1] / (0.72 * r)).powi(2)).max(0.0);
    if gash < 0.0 {
        let g = 0.17 * r;
        let row = (q[1] / g).round();
        let x = q[0] / g + 0.5 * row.rem_euclid(2.0);
        let seed = ((x - x.round()) * g).hypot(q[1] - row * g);
        h = 0.42 * r + roll(seed, 0.09 * r) * 1.3;
    } else if gash < 0.10 * r && h > 0.0 {
        h += 0.05 * r;
    }
    // the crown
    let c = q[1] - 1.05 * r;
    if (0.0..0.62 * r).contains(&c) {
        let k = c / (0.62 * r);
        let tooth = (q[0] / (0.26 * r)).abs();
        let spike = (tooth - tooth.round()).abs() * 2.0;
        if tooth < 1.4 + 0.8 * k && spike < 1.25 - k {
            h = h.max(0.30 * r * (1.0 - 0.6 * spike * spike));
        }
    }
    h
}

/// Net pattern, one opening `w` wide and `tall` high: two families of double bands wave past each
/// other, over and under, and hold fruit, shells and flowers.
pub fn net(p: P, w: f32, tall: f32, seed: u32) -> f32 {
    let y = p[1] / tall;
    // the bands bend like ogees
    let y = y + 0.105 * (std::f32::consts::TAU * y).sin();
    let family = |f: f32| (f - f.floor() - 0.5, f.floor() as i32);
    let (f, g) = (p[0] / w + y, p[0] / w - y);
    let ((a, i), (b, j)) = (family(f), family(g));
    let r = 0.105 * w;
    let band = |d: f32, over: bool| {
        let d = (d * w * 0.84).abs();
        if d < r { 0.055 * w + 0.75 * roll(d - 0.50 * r, 0.52 * r) + if over { 0.035 * w } else { 0.0 } } else { 0.0 }
    };
    let over = (i + j).rem_euclid(2) == 0;
    let bands = band(a, over).max(band(b, !over));
    // where in the opening
    let (n, m) = (f.round(), g.round());
    let q = [0.5 * (f - n + g - m) * w, 0.5 * (f - n - g + m) * tall];
    let held = if ((n - m) as i32).rem_euclid(2) == 0 {
        flower(q, 0.115 * w, 4.0)
    } else {
        match hash(n as i32, m as i32, seed as i32) % 5 {
            0 => shell(q, 0.27 * w),
            1 => flower(q, 0.24 * w, 6.0),
            _ => pomegranate([q[0], q[1] + 0.03 * w], 0.19 * w),
        }
    };
    bands.max(held)
}

fn shells(p: P, w: f32) -> f32 {
    let mut h = 0.0f32;
    // the row in front last
    for k in [1.0f32, 0.0] {
        let row = (p[1] / (0.62 * w)).floor() + k;
        let x = p[0] / w + 0.5 * row.rem_euclid(2.0);
        let q = [(x - x.floor() - 0.5) * w, p[1] - (row + 0.45) * 0.62 * w];
        let s = shell(q, 0.60 * w);
        // the hinge is hidden by the row below
        h = if s > 0.0 && q[1] > -0.30 * w { s + 0.03 * w } else { h };
    }
    h
}

impl Field {
    /// Carves it, `step` metres to the texel. The highest parts stand 3 to 10 cm out, more in a
    /// larger field.
    pub fn cut(&self, what: Ornament, step: f32) -> Relief {
        let (lo, hi) = self.edge.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(l, h), p| ([l[0].min(p[0]), l[1].min(p[1])], [h[0].max(p[0]), h[1].max(p[1])]));
        let (wide, high) = (hi[0] - lo[0], hi[1] - lo[1]);
        // as many repeats as fit, whole, and none smaller than a hand
        let whole = |l: f32, want: f32| l / (l / want).round().max(1.0);
        let scale = (wide.min(high) / 0.95).clamp(0.38, 1.7);
        let at = |p: P| [(p[0] - 0.5 * (lo[0] + hi[0])) / scale, (p[1] - lo[1]) / scale];
        let vine = (what == Ornament::Vine).then(|| {
            // composed at a size that suits the chisel, then brought to scale
            let web = Web { edge: self.edge.iter().map(|p| at(*p)).collect(), root: [0.0; 2], heart: [0.0, high / scale], seed: self.seed, note: 0 };
            grow(&web, Style::Carved).paint(step / scale)
        });
        let w = whole(wide, (0.24 * scale).max(0.17));
        let tall = whole(high, 1.55 * w);
        let web = Web { edge: self.edge.clone(), root: [0.0; 2], heart: [0.0; 2], seed: 0, note: 0 };
        let size = [(wide / step).ceil() as usize, (high / step).ceil() as usize];
        relief(size, lo, step, self.seed, |i, j, p| {
            let inside = web.inside(p).0;
            if inside <= 0.0 {
                return 0.0;
            }
            let h = match (&vine, what) {
                (Some(v), _) => v.dots[j.min(v.size[1] - 1) * v.size[0] + i.min(v.size[0] - 1)].height * scale,
                (_, Ornament::Net) => net([p[0] - lo[0] + 0.5 * w, p[1] - lo[1]], w, tall, self.seed),
                _ => shells([p[0] - lo[0], p[1] - lo[1]], w),
            };
            h * ss(0.0, 0.05 * scale, inside)
        })
    }
}

impl Band {
    /// Height `d` from the middle of a moulding `wide` across, `along` its run; `pitch` apart the
    /// repeats.
    pub fn height(self, d: f32, along: f32, wide: f32, pitch: f32) -> f32 {
        let r = 0.5 * wide;
        match self {
            Self::Rope => rope(d, along, r, pitch),
            Self::Balls => balls(d, along, 0.64 * r, pitch),
            Self::Roses => flower([((along / pitch).rem_euclid(1.0) - 0.5) * pitch, d], 0.92 * r, 5.0),
            Self::Vine => {
                let t = std::f32::consts::TAU / pitch;
                let swing = 0.52 * r;
                let slope = swing * t * (along * t).cos();
                let stem = 1.2 * roll((d - swing * (along * t).sin()) / (1.0 + slope * slope).sqrt(), 0.13 * r);
                // a leaf where the stem leaves room, now on one side, now on the other
                let k = (2.0 * along / pitch).floor();
                let side = if (k as i32).rem_euclid(2) == 0 { -1.0 } else { 1.0 };
                let q = [along - (k + 0.5) * 0.5 * pitch, d * side];
                let q = [q[0], q[1] - 0.36 * r];
                let (rho, a) = (q[0].hypot(q[1]), q[0].atan2(q[1]));
                let rim = 0.60 * r * (0.62 + 0.38 * (2.5 * a).cos().abs()) * (1.0 - 0.12 * (12.0 * a).cos().abs());
                let u = rho / rim;
                let leaf = if u < 1.0 { 0.20 * r + 0.30 * r * (1.0 - u.powi(3)).sqrt() - 0.10 * r * ss(0.10, 0.02, (2.5 * a).sin().abs() * u) } else { 0.0 };
                stem.max(leaf)
            }
        }
    }
    /// How far apart the repeats like to be.
    pub fn pitch(self, wide: f32) -> f32 {
        wide * match self {
            Self::Rope => 0.75,
            Self::Balls => 1.25,
            Self::Roses => 1.02,
            Self::Vine => 1.9,
        }
    }
    /// Carves a run of it, `long` along x and `wide` across. The end meets the beginning.
    pub fn cut(self, wide: f32, long: f32, seed: u32, step: f32) -> Relief {
        let n = (long / self.pitch(wide)).round().max(1.0);
        let step = long / (long / step).round().max(4.0);
        let size = [(long / step).round() as usize, (wide / step).ceil() as usize];
        relief(size, [0.0, -0.5 * wide], step, seed, |_, _, p| self.height(p[1], p[0], wide * 0.98, long / n))
    }
}

/// Cuts a height into stone.
pub fn relief(size: [usize; 2], from: P, step: f32, seed: u32, height: impl Fn(usize, usize, P) -> f32 + Sync) -> Relief {
    let mut cuts = vec![Cut::default(); size[0] * size[1]];
    par_rows(&mut cuts, size[0], |j, row| {
        for (i, o) in row.iter_mut().enumerate() {
            let p = [from[0] + (i as f32 + 0.5) * step, from[1] + (j as f32 + 0.5) * step];
            let h = height(i, j, p);
            let q = [p[0], p[1], seed as f32 * 3.1];
            // tool marks, and edges five centuries old
            let worn = 0.0012 * fbm3(mul(q, 9.0)) + 0.0007 * noise(mul(q, 90.0));
            o.height = h + worn * ss(0.0, 0.004, h.abs());
        }
    });
    let mut out = Relief { size, from, step, cuts };
    out.weather(seed);
    out
}

impl Relief {
    /// How far the light gets in, and what that and the years did to the stone.
    fn weather(&mut self, seed: u32) {
        let [w, n] = self.size;
        let heights: Vec<f32> = self.cuts.iter().map(|c| c.height).collect();
        let step = self.step;
        let from = self.from;
        par_rows(&mut self.cuts, w, |j, row| {
            for (i, o) in row.iter_mut().enumerate() {
                let here = heights[j * w + i];
                let mut blocked = 0.0;
                for k in 0..12 {
                    let a = (k as f32 + 0.5 * (i % 2) as f32) * std::f32::consts::TAU / 12.0;
                    let mut rise = 0.0f32;
                    for r in [0.008f32, 0.018, 0.036, 0.07, 0.14] {
                        let (x, y) = (i as f32 + a.cos() * r / step, j as f32 + a.sin() * r / step);
                        if x >= 0.0 && y >= 0.0 && x < w as f32 && y < n as f32 {
                            rise = rise.max((heights[y as usize * w + x as usize] - here) / r);
                        }
                    }
                    let s = rise / (1.0 + rise * rise).sqrt();
                    blocked += s * s / 12.0;
                }
                o.open = 1.0 - blocked;
                let p = [from[0] + i as f32 * step, from[1] + j as f32 * step];
                let q = [p[0], p[1], 5.0 + seed as f32 * 2.3];
                // honey-coloured sandstone in courses, no two blocks from the same bed
                let row = (p[1] / 0.46).floor();
                let block = ((p[0] / 0.88) + 0.5 * row.rem_euclid(2.0)).floor();
                let luck = unit(hash(row as i32, block as i32, seed as i32));
                let mut c = mix([0.50, 0.365, 0.225], [0.62, 0.485, 0.325], luck);
                c = mul(c, 1.0 + 0.10 * fbm3(mul(q, 3.0)) + 0.06 * noise(mul(q, 60.0)) + 0.05 * noise([q[0] * 2.0, q[1] * 26.0, q[2]]));
                // candle soot and dust stay in the depths, hands and brooms polish the high parts
                c = mix(c, [0.135, 0.095, 0.062], 0.62 * ss(0.92, 0.35, o.open));
                c = mul(c, 1.0 + 0.10 * ss(0.03, 0.10, here));
                o.albedo = c;
            }
        });
    }
}
