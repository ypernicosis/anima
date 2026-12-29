// SPDX-License-Identifier: MPL-2.0
//! The writing and the machines of builders nobody remembers. All of it is invented, and it is a
//! real script: it can be read, so a game can hide words in it.
//!
//! Every letter is an open ring round a core. The ring is broken in one of six directions, and the
//! core is one of five: with six gaps to each core that makes thirty places, twenty-six of them
//! used, in the order of the alphabet. A number is a hexagon with that many of its corners lit,
//! and a second ring inside for every six. Words hang on a wire; the wire is broken where a word
//! ends.
use crate::bas::{Bas, Place, earth};
use crate::sketch::P;
use crate::tomb::{Arm, Crown, Dress, Hand, Head, Person};
use std::f32::consts::TAU;

pub(crate) fn arc(c: P, r: f32, from: f32, to: f32) -> Vec<P> {
    let n = ((to - from).abs() * 12.0).ceil().max(2.0) as usize;
    (0..=n).map(|i| from + (to - from) * i as f32 / n as f32).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]).collect()
}
pub(crate) fn out(c: P, r: f32, a: f32) -> P {
    [c[0] + r * a.cos(), c[1] + r * a.sin()]
}

/// Gap and core of a letter: 0 to 5 clockwise from the right, and 0 to 4.
pub fn letter(c: char) -> Option<(usize, usize)> {
    let c = c.to_ascii_lowercase();
    c.is_ascii_lowercase().then(|| ((c as usize - 'a' as usize) % 6, (c as usize - 'a' as usize) / 6))
}

/// The letter that has this gap and core.
pub fn read(gap: usize, core: usize) -> Option<char> {
    (gap < 6 && core < 5 && core * 6 + gap < 26).then(|| (b'a' + (core * 6 + gap) as u8) as char)
}

/// One letter or digit about `c`, `r` its radius, in the units of the place.
pub fn mark(b: &mut Bas, what: char, c: P, r: f32) {
    let old = (b.rise, b.round);
    let k = b.place().scale;
    (b.rise, b.round) = (0.0022, 0.10 * r * k);
    let wide = 0.17 * r;
    if let Some(n) = what.to_digit(10) {
        let ring = |b: &mut Bas, r: f32| b.band(&(0..=6).map(|i| out(c, r, i as f32 * TAU / 6.0 - TAU / 4.0)).collect::<Vec<_>>(), wide * 0.7, earth::GOLD);
        ring(b, r * 0.92);
        if n >= 6 {
            ring(b, r * 0.45);
        }
        for i in 0..n % 6 {
            b.shape(&arc(out(c, r * 0.92, i as f32 * TAU / 6.0 - TAU / 4.0), r * 0.23, 0.0, TAU), earth::GLOW);
        }
    } else if let Some((gap, core)) = letter(what) {
        let a = gap as f32 * TAU / 6.0;
        b.band(&arc(c, r * 0.90, a + 0.50, a + TAU - 0.50), wide, earth::GOLD);
        // the gap is marked by a point outside it
        b.shape(&arc(out(c, r * 0.98, a), r * 0.115, 0.0, TAU), earth::GLOW);
        match core {
            0 => b.shape(&arc(c, r * 0.26, 0.0, TAU), earth::GLOW),
            1 => b.band(&arc(c, r * 0.42, 0.0, TAU), wide, earth::GOLD),
            2 => {
                b.band(&[out(c, r * 0.52, a + TAU * 0.5), out(c, r * 0.52, a)], wide, earth::GOLD);
                b.band(&[out(c, r * 0.34, a + TAU * 0.25), out(c, r * 0.34, a - TAU * 0.25)], wide, earth::GOLD);
            }
            3 => b.band(&(0..=3).map(|i| out(c, r * 0.50, a + i as f32 * TAU / 3.0)).collect::<Vec<_>>(), wide, earth::GOLD),
            _ => {
                for s in [-1.0, 1.0] {
                    b.shape(&arc(out(c, r * 0.36, a + s * TAU * 0.25), r * 0.17, 0.0, TAU), earth::GLOW);
                }
            }
        }
    }
    (b.rise, b.round) = old;
}

/// How long a text is when `r` is the radius of a letter.
pub fn long(text: &str, r: f32) -> f32 {
    let pitch = r * 2.75;
    text.chars().map(|c| if c.is_ascii_alphanumeric() { pitch } else { pitch * 0.6 }).sum::<f32>() - pitch + 2.0 * r
}

/// A text on its wire from `at` in direction `u` (a unit vector), `r` the radius of a letter. Gives
/// back its length.
pub fn write(b: &mut Bas, text: &str, at: P, u: P, r: f32) -> f32 {
    let old = (b.rise, b.round);
    let pitch = r * 2.75;
    let mut s = r;
    let on = |s: f32| [at[0] + u[0] * s, at[1] + u[1] * s];
    let mut before = false;
    for c in text.chars() {
        let there = c.is_ascii_alphanumeric();
        if there {
            b.figure();
            if before {
                (b.rise, b.round) = (0.0016, 0.05 * r * b.place().scale);
                b.band(&[on(s - pitch + r * 1.12), on(s - r * 1.12)], r * 0.12, earth::GOLD);
            }
            mark(b, c, on(s), r);
        }
        before = there;
        s += if there { pitch } else { pitch * 0.6 };
    }
    (b.rise, b.round) = old;
    s - pitch + r
}

/// The lines along which sand comes to rest on a round plate that sings: `n` lines through the
/// middle, `m` rings.
pub(crate) fn still(b: &mut Bas, c: P, r: f32, n: usize, m: usize, wide: f32) {
    // cos(n a) J_n(k x): rings where the wave turns over, straight lines where cos is 0
    let wave = |x: f32| {
        // Bessel's integral, by the trapezoid rule
        let steps = 48;
        (0..steps).map(|i| (i as f32 + 0.5) / steps as f32 * TAU * 0.5).map(|t| (n as f32 * t - x * t.sin()).cos()).sum::<f32>() / steps as f32
    };
    let mut roots = Vec::new();
    let mut x = 0.4 + n as f32 * 0.6;
    let mut last = wave(x);
    while roots.len() < m + 1 && x < 60.0 {
        let next = wave(x + 0.05);
        if last * next < 0.0 {
            roots.push(x + 0.05 * last.abs() / (last.abs() + next.abs()));
        }
        (last, x) = (next, x + 0.05);
    }
    let edge = roots[roots.len() - 1];
    for k in &roots {
        b.band(&arc(c, r * k / edge, 0.0, TAU), wide, earth::GOLD);
    }
    for i in 0..2 * n {
        let a = (i as f32 + 0.5) * TAU / (2 * n) as f32;
        b.band(&[out(c, r * 0.16, a), out(c, r, a)], wide, earth::GOLD);
        // between the lines the plate moves: leaves of light where it moves most
        let a = i as f32 * TAU / (2 * n) as f32;
        for w in roots.windows(2) {
            let mid = r * (w[0] + w[1]) * 0.5 / edge;
            let (long, half) = (r * (w[1] - w[0]) / edge * 0.30, mid * TAU / (4 * n) as f32 * 0.42);
            let leaf: Vec<P> = (0..24)
                .map(|j| (j as f32 / 24.0 * TAU).sin_cos())
                .map(|(s, co)| {
                    let (x, y) = (mid + long * co, half * s * (1.0 - 0.35 * co));
                    [c[0] + x * a.cos() - y * a.sin(), c[1] + x * a.sin() + y * a.cos()]
                })
                .collect();
            b.shape(&leaf, earth::GLOW);
        }
    }
}

/// One of the builders, after the canon of the tombs: a long smooth head, no wig, no crown.
pub fn builder(arms: [Arm; 2]) -> Person {
    Person { skin: earth::GREY, head: Head::Stranger, crown: Crown::Bare, dress: Dress::Linen, arms, sits: false }
}

/// Where the pyramid stands in [`machine`], and its middle.
const FOOT: f32 = 2.18;
const MID: f32 = 1.8;

/// The pyramid as a machine, cut open, with the plate that sings over it, the waves that leave it
/// and the water under it, in metres of the wall of [`engine`].
pub(crate) fn machine(b: &mut Bas) {
    let (mid, foot) = (MID, FOOT);
    // waves that leave the top of the pyramid
    let top = [mid, 1.16];
    b.figure();
    for i in 0..6 {
        let r = 0.60 + 0.082 * i as f32;
        let open = 0.92 - 0.055 * i as f32;
        b.band(&arc(top, r, -TAU / 4.0 - open, -TAU / 4.0 + open), 0.0055 - 0.0005 * i as f32, if i % 3 == 0 { earth::GLOW } else { earth::GOLD });
    }
    // the plate
    b.figure();
    let c = [mid, 0.80];
    b.shape(&arc(c, 0.40, 0.0, TAU), earth::GREY);
    b.figure();
    still(b, c, 0.38, 6, 3, 0.0052);
    b.band(&arc(c, 0.40, 0.0, TAU), 0.011, earth::GOLD);
    b.shape(&arc(c, 0.034, 0.0, TAU), earth::GLOW);
    // the pyramid cut open
    let half = 0.80;
    let rise = foot - top[1] - 0.10;
    let slope = |y: f32| half * (y - (foot - rise)) / rise;
    b.figure();
    (b.rise, b.round) = (0.0030, 0.02);
    b.shape(&[[mid, foot - rise], [mid + half, foot], [mid - half, foot]], earth::GREY);
    (b.rise, b.round) = (0.0020, 0.003);
    // its courses, lightly
    let rows = 26;
    for i in 1..rows {
        let y = foot - rise + rise * i as f32 / rows as f32;
        let w = slope(y);
        b.score(&[[mid - w + 0.012, y], [mid + w - 0.012, y]], 0.0022, 0.0009);
        let h = rise / rows as f32;
        let n = (2.0 * w / 0.10).round() as i32;
        for j in 0..n {
            let x = mid - w + 0.05 + 0.10 * (j as f32 + 0.5 * (i % 2) as f32);
            if x < mid + slope(y - h) - 0.02 && x > mid - slope(y - h) + 0.02 {
                b.score(&[[x, y - h], [x, y]], 0.0020, 0.0008);
            }
        }
    }
    b.band(&[[mid - half, foot], [mid, foot - rise], [mid + half, foot], [mid - half, foot]], 0.010, earth::GOLD);
    // shaft, chambers and the well under it
    for (y, r) in [(1.50, 0.050), (1.72, 0.075), (1.98, 0.105)] {
        b.shape(&(0..6).map(|i| out([mid, y], r, i as f32 * TAU / 6.0 + TAU / 12.0)).collect::<Vec<_>>(), earth::BLACK);
        b.band(&(0..=6).map(|i| out([mid, y], r, i as f32 * TAU / 6.0 + TAU / 12.0)).collect::<Vec<_>>(), 0.007, earth::GOLD);
        b.shape(&arc([mid, y], r * 0.42, 0.0, TAU), earth::GLOW);
        b.band(&arc([mid, y], r * 0.66, 0.0, TAU), 0.004, earth::GOLD);
    }
    for (a, z) in [(1.265, 1.45), (1.55, 1.645), (1.795, 1.875), (2.085, 2.30)] {
        for x in [-0.013, 0.013] {
            b.band(&[[mid + x, a], [mid + x, z]], 0.004, earth::GOLD);
        }
        b.band(&[[mid, a], [mid, z]], 0.007, earth::GLOW);
    }
    // wires from the chambers to the edge, with their nodes
    for s in [-1.0f32, 1.0] {
        for (y, r, drop, long) in [(1.72, 0.075, 0.09f32, 0.17), (1.98, 0.105, 0.075, 0.26), (1.98, 0.105, -0.075, 0.20)] {
            let from = [mid + s * r * 0.87, y];
            let bend = [from[0] + s * (0.05 + drop.abs() * 0.4), y + drop];
            let end = [bend[0] + s * long, bend[1]];
            b.band(&[from, [from[0] + s * 0.02, y], bend, end], 0.0048, earth::GOLD);
            b.band(&arc(end, 0.017, 0.0, TAU), 0.005, earth::GOLD);
            b.shape(&arc(end, 0.008, 0.0, TAU), earth::GLOW);
        }
    }
    // water under the floor
    for i in 0..4 {
        let y = 2.235 + 0.035 * i as f32;
        let w = 0.98 - 0.10 * i as f32;
        let pts: Vec<P> = (0..=160).map(|n| n as f32 / 160.0).map(|t| [mid + (2.0 * t - 1.0) * w, y + 0.0085 * (t * w * 90.0).sin()]).collect();
        b.band(&pts, 0.0055, if i == 1 { earth::GLOW } else { earth::GOLD });
    }
}

/// The two builders who tend the machine, when it stands at `at` and is `big` times as large.
pub(crate) fn tenders(b: &mut Bas, at: P, big: f32) {
    let k = 0.0070 * big;
    let hands = [Arm { elbow: [16.0, 38.0], wrist: [0.0, 12.0], hand: Hand::Open }, Arm { elbow: [60.0, 50.0], wrist: [10.0, 36.0], hand: Hand::Open }];
    for (x, flip) in [(0.52, 126.0), (2.20, 0.0)] {
        let (x, foot) = (at[0] + x * big, at[1] + FOOT * big);
        b.figure();
        b.at(Place { at: [x, foot + 0.04 * big - 180.0 * k], scale: k, flip }, |b| builder(hands).draw(b));
        b.figure();
        (b.rise, b.round) = (0.0020, 0.003);
        b.band(&[[x - 0.02 * big, foot + 0.052 * big], [x + 0.72 * big, foot + 0.052 * big]], 0.008 * big, earth::GOLD);
        // a ring of light round the head
        let head = if flip > 0.0 { [x + (126.0 - 66.0) * k, foot + 0.04 * big - 186.0 * k] } else { [x + 66.0 * k, foot + 0.04 * big - 186.0 * k] };
        b.band(&arc(head, 0.215 * big, TAU * 0.44, TAU * 1.06), 0.006 * big, earth::GOLD);
        for i in 0..13 {
            let a = TAU * (0.45 + 0.60 * i as f32 / 12.0);
            b.shape(&arc(out(head, 0.236 * big, a), 0.0052 * big, 0.0, TAU), earth::GLOW);
        }
    }
}

/// The engine room: a pyramid as a machine, a singing plate over it, the three stars of the belt
/// over three pyramids, and two builders who tend it. 3.6 m by 2.6 m, meant for
/// [`crate::bas::Wall::granite`]. `left` and `right` are written down the sides.
pub fn engine(left: &str, right: &str) -> Bas {
    let mut b = Bas::new([3.6, 2.6]);
    (b.rise, b.round) = (0.0022, 0.004);
    let mid = MID;
    // frame: a double wire with cut corners
    b.figure();
    for (m, w) in [(0.07, 0.009), (0.095, 0.004)] {
        let (l, t, r, f, c) = (m, m, 3.6 - m, 2.6 - m, 0.16);
        b.band(&[[l + c, t], [r - c, t], [r, t + c], [r, f - c], [r - c, f], [l + c, f], [l, f - c], [l, t + c], [l + c, t]], w, earth::GOLD);
    }
    // a sky of small stars, thicker in a band that crosses it
    let mut dice = crate::rng::Rng::new(41);
    for _ in 0..1500 {
        let p = [dice.range(0.33, 3.27), dice.range(0.16, 2.12)];
        let band = (p[1] - 1.45 + 0.42 * p[0] - 0.09 * (p[0] * 3.1).sin()).abs();
        if dice.f() < (-(band / 0.20).powi(2)).exp() + 0.16 {
            let r = 0.0012 + 0.0034 * dice.f().powi(4);
            b.shape(&arc(p, r.max(0.0014), 0.0, TAU), if dice.chance(0.12) { earth::GLOW } else { earth::GOLD });
        }
    }
    machine(&mut b);
    // three stars of the belt over three small pyramids
    for s in [-1.0f32, 1.0] {
        b.figure();
        for (i, (dx, dy, r)) in [(0.0, 0.0, 0.021), (0.115, 0.075, 0.021), (0.215, 0.175, 0.015)].into_iter().enumerate() {
            let c = [mid + s * (0.72 + dx), 0.24 + dy];
            b.shape(&arc(c, r, 0.0, TAU), earth::GLOW);
            for k in 0..8 {
                let a = k as f32 * TAU / 8.0;
                b.band(&[out(c, r * 1.5, a), out(c, r * if k % 2 == 0 { 2.7 } else { 2.0 }, a)], 0.004, earth::GOLD);
            }
            if i < 2 {
                let n = [(0.115, 0.075), (0.100, 0.100)][i];
                b.band(&[[c[0] + s * n.0 * 0.36, c[1] + n.1 * 0.36], [c[0] + s * n.0 * 0.62, c[1] + n.1 * 0.62]], 0.003, earth::GOLD);
            }
        }
    }
    tenders(&mut b, [0.0, 0.0], 1.0);
    // what they left written
    for (text, x) in [(left, 0.215), (right, 3.385)] {
        let r = (1.94 / long(text, 1.0)).min(0.042);
        write(&mut b, text, [x, 1.3 - 0.5 * long(text, r)], [0.0, 1.0], r);
    }
    write(&mut b, "power", [mid - 0.255, 2.455], [1.0, 0.0], 0.040);
    b
}
