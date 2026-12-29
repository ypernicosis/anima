// SPDX-License-Identifier: MPL-2.0
//! The hidden hall behind the painted room of the invented tomb at Giza: ten metres by ten, five
//! high, black stone with gold sunk into it. Its walls tell what the lost builders wanted to be
//! remembered. All of it is made up for a game; none of it is history.
use crate::bas::{Bas, Place, earth};
use crate::lost::{arc, builder, long, machine, mark, out, tenders, write};
use crate::sketch::P;
use crate::tomb::{Arm, Hand};
use std::f32::consts::TAU;

/// Width and height of a wall of the hall, metres.
pub const SIZE: P = [10.0, 5.0];

pub(crate) fn dot(b: &mut Bas, c: P, r: f32) {
    b.shape(&arc(c, r, 0.0, TAU), earth::GLOW);
}
pub(crate) fn ring(b: &mut Bas, c: P, r: f32, wide: f32) {
    b.band(&arc(c, r, 0.0, TAU), wide, earth::GOLD);
}
pub(crate) fn star(b: &mut Bas, c: P, r: f32) {
    dot(b, c, r);
    for k in 0..8 {
        let a = k as f32 * TAU / 8.0;
        b.band(&[out(c, r * 1.5, a), out(c, r * if k % 2 == 0 { 3.0 } else { 2.1 }, a)], r * 0.22, earth::GOLD);
    }
}

/// The double wire with cut corners round a wall.
pub(crate) fn frame(b: &mut Bas) {
    b.figure();
    for (m, w) in [(0.09, 0.016), (0.135, 0.007)] {
        let (l, t, r, f, c) = (m, m, SIZE[0] - m, SIZE[1] - m, 0.26);
        b.band(&[[l + c, t], [r - c, t], [r, t + c], [r, f - c], [r - c, f], [l + c, f], [l, f - c], [l, t + c], [l + c, t]], w, earth::GOLD);
    }
}

/// The river of stars over a wall, down to `low` at its foot.
pub(crate) fn heaven(b: &mut Bas, seed: u64, low: f32) {
    let mut dice = crate::rng::Rng::new(seed);
    b.figure();
    for _ in 0..5200 {
        let p = [dice.range(0.24, SIZE[0] - 0.24), dice.range(0.22, low)];
        let band = p[1] - 0.62 - 0.34 * (p[0] * 0.62 + 0.4).sin() - 0.06 * (p[0] * 2.7).sin();
        if dice.f() < 0.85 * (-(band / 0.26).powi(2)).exp() + 0.09 {
            let r = 0.0026 + 0.0065 * dice.f().powi(5);
            b.shape(&arc(p, r, 0.0, TAU), if dice.chance(0.12) { earth::GLOW } else { earth::GOLD });
        }
    }
}

/// The hunter in the sky, whose belt the pyramids copy, `r` from his middle to his head.
pub(crate) fn hunter(b: &mut Bas, c: P, r: f32) {
    let on = |x: f32, y: f32| [c[0] + x * r, c[1] + y * r];
    let stars = [(-0.42, -0.72, 1.3), (0.40, -0.62, 0.9), (-0.17, 0.05, 1.0), (0.0, 0.0, 1.0), (0.17, -0.07, 0.8), (-0.30, 0.78, 0.8), (0.46, 0.70, 1.4), (0.02, -1.0, 0.6)];
    b.figure();
    for (i, j) in [(0, 1), (0, 2), (1, 4), (2, 3), (3, 4), (2, 5), (4, 6), (5, 6), (0, 7), (1, 7)] {
        let (p, q): (P, P) = (on(stars[i].0, stars[i].1), on(stars[j].0, stars[j].1));
        let d = [q[0] - p[0], q[1] - p[1]];
        let far = d[0].hypot(d[1]);
        let gap = 0.052 / far;
        if gap < 0.45 {
            b.band(&[[p[0] + d[0] * gap, p[1] + d[1] * gap], [q[0] - d[0] * gap, q[1] - d[1] * gap]], 0.0045, earth::GOLD);
        }
    }
    for (x, y, k) in stars {
        star(b, on(x, y), 0.0125 * k);
    }
}

/// A row of waves that curl over to the right between `l` and `r`; `high` is a wave's height.
pub(crate) fn surf(b: &mut Bas, l: f32, r: f32, y: f32, high: f32) {
    let n = ((r - l) / (high * 1.55)).round() as i32;
    let pitch = (r - l) / n as f32;
    b.figure();
    for i in 0..n {
        let x = l + pitch * i as f32;
        // up the back of the wave, over its head and into the curl
        let mut pts: Vec<P> = (0..=14).map(|j| j as f32 / 14.0).map(|t| [x + pitch * 0.62 * t, y - high * 0.94 * (t * t * (3.0 - 2.0 * t))]).collect();
        let c = [x + pitch * 0.62, y - high * 0.60];
        pts.extend((0..=34).map(|j| j as f32 / 34.0).map(|t| out(c, high * (0.34 - 0.27 * t), -TAU * 0.25 + t * TAU * 1.45)));
        b.band(&pts, 0.011, earth::GOLD);
        b.band(&(0..=10).map(|j| j as f32 / 10.0).map(|t| [x + pitch * (0.80 + 0.20 * t), y - high * 0.20 * (1.0 - t) * (1.0 - t)]).collect::<Vec<_>>(), 0.009, earth::GOLD);
        b.band(&(0..=12).map(|j| j as f32 / 12.0).map(|t| [x + pitch * (0.16 + 0.44 * t), y - high * 0.62 * (t * t * (3.0 - 2.0 * t))]).collect::<Vec<_>>(), 0.006, earth::GLOW);
    }
}

/// The city of rings from above: land and water by turns, a straight way in from the sea, and a
/// pyramid in the middle.
pub(crate) fn city(b: &mut Bas, c: P, r: f32) {
    let old = (b.rise, b.round);
    let mut dice = crate::rng::Rng::new(77);
    let lands = [(0.72f32, 0.98f32, 46), (0.40, 0.60, 28)];
    for (from, to, houses) in lands {
        b.figure();
        (b.rise, b.round) = (0.0030, 0.012);
        b.band(&arc(c, r * (from + to) * 0.5, 0.0, TAU), r * (to - from), earth::GREY);
        (b.rise, b.round) = (0.0024, 0.005);
        ring(b, c, r * from, 0.012);
        ring(b, c, r * to, 0.014);
        // blocks of houses in two rows, each a little different, with streets between
        for row in 0..2 {
            for i in 0..houses {
                let mid = from + (to - from) * (0.29 + 0.42 * row as f32);
                let deep = (to - from) * dice.range(0.13, 0.175);
                let a = (i as f32 + 0.5 * row as f32 + dice.range(-0.08, 0.08)) * TAU / houses as f32;
                let wide = TAU / houses as f32 * dice.range(0.30, 0.40);
                // the bridges and the way in stay free
                let free = |g: f32| ((a - g + TAU * 1.5) % TAU - TAU * 0.5).abs() > 0.075 / mid + wide * 0.8;
                if [TAU * 0.25, TAU * 7.0 / 12.0, TAU * 11.0 / 12.0].into_iter().all(free) {
                    let p = |q: f32, w: f32| out(c, r * (mid + q * deep), a + w * wide);
                    b.band(&[p(-1.0, -1.0), p(-1.0, 1.0), p(1.0, 1.0), p(1.0, -1.0), p(-1.0, -1.0)], 0.0052, earth::GOLD);
                    if dice.chance(0.30) {
                        dot(b, p(0.0, 0.0), 0.0065);
                    }
                }
            }
        }
    }
    // the water between them runs round
    (b.rise, b.round) = (0.0018, 0.003);
    b.figure();
    for (q, n, glow) in [(0.635, 40.0, false), (0.685, 44.0, true), (0.315, 22.0, false), (0.360, 26.0, true)] {
        let pts: Vec<P> = (0..=720).map(|i| i as f32 / 720.0 * TAU).map(|a| out(c, r * (q + 0.010 * (a * n).sin()), a)).collect();
        b.band(&pts, 0.0058, if glow { earth::GLOW } else { earth::GOLD });
    }
    // two bridges and the canal
    for a in [TAU * 7.0 / 12.0, TAU * 11.0 / 12.0] {
        b.figure();
        (b.rise, b.round) = (0.0034, 0.006);
        b.band(&[out(c, r * 0.24, a), out(c, r * 1.05, a)], r * 0.075, earth::GREY);
        for s in [-1.0f32, 1.0] {
            let side = |q: f32| {
                let p = out(c, r * q, a);
                [p[0] - s * a.sin() * r * 0.038, p[1] + s * a.cos() * r * 0.038]
            };
            b.band(&[side(0.26), side(1.06)], 0.0075, earth::GOLD);
        }
    }
    b.figure();
    (b.rise, b.round) = (0.0024, 0.006);
    b.shape(&[[c[0] - r * 0.060, c[1] + r * 0.24], [c[0] + r * 0.060, c[1] + r * 0.24], [c[0] + r * 0.060, c[1] + r * 1.22], [c[0] - r * 0.060, c[1] + r * 1.22]], earth::BLACK);
    for s in [-1.0f32, 1.0] {
        b.band(&[[c[0] + s * r * 0.060, c[1] + r * 0.24], [c[0] + s * r * 0.060, c[1] + r * 1.22]], 0.010, earth::GOLD);
        let pts: Vec<P> = (0..=90).map(|i| i as f32 / 90.0).map(|t| [c[0] + s * r * 0.024 + 0.006 * (t * 70.0).sin(), c[1] + r * (0.27 + 0.93 * t)]).collect();
        b.band(&pts, 0.0055, if s > 0.0 { earth::GLOW } else { earth::GOLD });
    }
    // the island and its pyramid
    b.figure();
    (b.rise, b.round) = (0.0036, 0.010);
    b.shape(&arc(c, r * 0.265, 0.0, TAU), earth::GREY);
    ring(b, c, r * 0.265, 0.013);
    for i in 0..4 {
        let h = r * (0.165 - 0.036 * i as f32);
        b.band(&[[c[0] - h, c[1] - h], [c[0] + h, c[1] - h], [c[0] + h, c[1] + h], [c[0] - h, c[1] + h], [c[0] - h, c[1] - h], [c[0] + h, c[1] - h]], 0.0075, earth::GOLD);
    }
    for i in 0..4 {
        let a = TAU * (i as f32 + 0.5) / 4.0;
        b.band(&[out(c, r * 0.07, a), out(c, r * 0.226, a)], 0.0065, earth::GOLD);
    }
    dot(b, c, r * 0.036);
    (b.rise, b.round) = old;
}

/// A ship of the builders, 100 units from stem to stern, that leaves for the stars.
pub(crate) fn ship(b: &mut Bas, crew: usize) {
    let k = b.place().scale;
    let old = (b.rise, b.round);
    b.figure();
    (b.rise, b.round) = (0.0042, 0.028);
    b.body("M0 4 C14 24 32 31 52 31 C74 31 92 20 102 -4 C94 38 72 46 50 46 C26 46 6 34 0 4 Z", earth::GREY);
    (b.rise, b.round) = (0.0024, 0.005);
    b.rod("M0 4 C14 24 32 31 52 31 C74 31 92 20 102 -4 C94 38 72 46 50 46 C26 46 6 34 0 4 Z", 0.011 / k, earth::GOLD);
    for i in 0..9 {
        let t = i as f32 / 8.0 - 0.5;
        dot(b, [51.0 + 66.0 * t, 38.6 - 15.0 * t * t - 3.0 * t], 0.0085 / k);
    }
    // what drives it: open rings behind and under it
    for i in 0..3 {
        let r = 7.0 + 5.5 * i as f32;
        b.band(&arc([26.0, 52.0], r, TAU * 0.10, TAU * 0.42), 0.0072 / k, if i % 2 == 0 { earth::GLOW } else { earth::GOLD });
        b.band(&arc([72.0, 51.0], r, TAU * 0.08, TAU * 0.40), 0.0072 / k, if i % 2 == 0 { earth::GLOW } else { earth::GOLD });
    }
    (b.rise, b.round) = old;
    let place = b.place();
    for i in 0..crew {
        let x = 27.0 + 22.0 * i as f32 / (crew as f32 - 1.0).max(1.0) * 2.0;
        let size = place.scale * 0.20;
        let arms = if i == 0 { [Arm { elbow: [12.0, 44.0], wrist: [-10.0, 30.0], hand: Hand::Open }, crate::tomb::pose::LOW] } else { [crate::tomb::pose::LOW, crate::tomb::pose::DOWN] };
        let foot = place.on([x, 31.5]);
        b.at(Place { at: [foot[0] - 63.0 * size, foot[1] - 180.0 * size], scale: size, flip: 0.0 }, |b| builder(arms).draw(b));
    }
}

/// What stands in the drowned city.
#[derive(Clone, Copy)]
pub(crate) enum Ruin {
    Steps,
    Gate,
    Needle,
    Columns,
}

/// A building of the drowned city that has sunk at `at` and leans, `k` metres to the unit.
pub(crate) fn ruin(b: &mut Bas, what: Ruin, at: P, k: f32, lean: f32) {
    let (s, c) = lean.sin_cos();
    let on = |[x, y]: P| [at[0] + k * (x * c - y * s), at[1] + k * (x * s + y * c)];
    let old = (b.rise, b.round);
    b.figure();
    (b.rise, b.round) = (0.0032, 0.010);
    let slab = |b: &mut Bas, pts: &[P]| {
        let mut pts: Vec<P> = pts.iter().map(|p| on(*p)).collect();
        b.shape(&pts, earth::GREY);
        pts.push(pts[0]);
        b.band(&pts, 0.0070, earth::GOLD);
    };
    match what {
        Ruin::Steps => {
            for i in 0..5 {
                let (w, y) = (58.0 - 10.5 * i as f32, -15.0 * i as f32);
                slab(b, &[[-w, y], [-w + 3.0, y - 15.0], [w - 3.0, y - 15.0], [w, y]]);
            }
            slab(b, &[[-8.0, 0.0], [-5.0, -75.0], [5.0, -75.0], [8.0, 0.0]]);
            for i in 1..12 {
                let y = -6.2 * i as f32;
                b.band(&[on([-7.2, y]), on([7.2, y])], 0.0045, earth::GOLD);
            }
            slab(b, &[[-9.0, -75.0], [-8.0, -90.0], [8.0, -90.0], [9.0, -75.0]]);
            dot(b, on([0.0, -82.0]), k * 3.6);
        }
        Ruin::Gate => {
            for s in [-1.0f32, 1.0] {
                slab(b, &[[s * 14.0, 0.0], [s * 16.0, -78.0], [s * 44.0, -78.0], [s * 52.0, 0.0]]);
                slab(b, &[[s * 13.0, -78.0], [s * 11.0, -86.0], [s * 49.0, -86.0], [s * 46.0, -78.0]]);
                b.band(&[on([s * 32.0, -8.0]), on([s * 31.0, -70.0])], 0.010, earth::BLACK);
                b.band(&[on([s * 32.0, -8.0]), on([s * 31.0, -70.0])], 0.0050, earth::GLOW);
            }
            slab(b, &[[-15.0, -58.0], [-15.0, -47.0], [15.0, -47.0], [15.0, -58.0]]);
            dot(b, on([0.0, -52.5]), k * 3.0);
        }
        Ruin::Needle => {
            slab(b, &[[-13.0, 0.0], [-13.0, -9.0], [13.0, -9.0], [13.0, 0.0]]);
            slab(b, &[[-8.0, -9.0], [-5.0, -104.0], [0.0, -116.0], [5.0, -104.0], [8.0, -9.0]]);
            b.band(&[on([-5.0, -104.0]), on([5.0, -104.0])], 0.0050, earth::GOLD);
            dot(b, on([0.0, -108.5]), k * 1.9);
            for i in 0..5 {
                let q = on([0.0, -92.0 + 17.0 * i as f32]);
                b.band(&arc(q, k * 3.4, 0.4 + i as f32, 5.6 + i as f32), 0.0050, earth::GOLD);
            }
        }
        Ruin::Columns => {
            slab(b, &[[-52.0, 0.0], [-52.0, -8.0], [52.0, -8.0], [52.0, 0.0]]);
            for (i, high) in [66.0f32, 66.0, 41.0, 22.0].into_iter().enumerate() {
                let x = -40.0 + 26.0 * i as f32;
                let ragged = if high < 60.0 { 6.0 } else { 0.0 };
                slab(b, &[[x - 5.5, -8.0], [x - 5.0, -high], [x + 0.5, -high - ragged], [x + 5.0, -high + ragged * 0.7], [x + 5.5, -8.0]]);
                b.band(&[on([x, -11.0]), on([x, -high + 4.0])], 0.0045, earth::GOLD);
            }
            slab(b, &[[-50.0, -66.0], [-50.0, -77.0], [-9.0, -77.0], [-4.0, -70.0], [-7.0, -66.0]]);
        }
    }
    (b.rise, b.round) = old;
}

/// Whether a point lies in a shape.
fn within(edge: &[P], [x, y]: P) -> bool {
    let mut odd = false;
    for (i, p) in edge.iter().enumerate() {
        let q = edge[(i + 1) % edge.len()];
        if (p[1] > y) != (q[1] > y) && x < (q[0] - p[0]) * (y - p[1]) / (q[1] - p[1]) + p[0] {
            odd = !odd;
        }
    }
    odd
}

/// The lion on its plinth as it was first, before a king gave it his own face. Looks left, 210
/// units wide, its paws at y 100.
pub(crate) fn lion(b: &mut Bas) {
    let k = b.place().scale;
    let old = (b.rise, b.round);
    let line = 0.0085 / k;
    b.figure();
    (b.rise, b.round) = (0.0052, 0.045);
    b.rod("M183 90 C200 92 207 78 200 64 C196 56 199 47 206 46", 6.0, earth::GREY);
    let tuft = "M201 48 C199 38 207 31 215 32 C219 42 215 51 207 53 Z";
    b.body(tuft, earth::GREY);
    let trunk = "M60 99 L12 99 C3 99 2 88 11 87 L50 84 C54 74 53 64 54 54 L84 34 C104 44 132 46 150 42 C174 38 190 54 189 78 C189 91 185 99 176 99 Z";
    b.body(trunk, earth::GREY);
    (b.rise, b.round) = (0.0024, 0.004);
    b.rod(trunk, line, earth::GOLD);
    (b.rise, b.round) = (0.0052, 0.045);
    let thigh = "M134 89 C122 76 128 54 148 51 C170 48 184 64 181 82 C180 93 170 99 152 99 L116 99 C108 99 108 88 117 88 Z";
    b.body(thigh, earth::GREY);
    b.lift(0.0016);
    let mane = "M56 3 C76 -4 97 12 98 36 C99 58 86 78 68 83 C55 78 47 64 48 50 C57 42 60 28 55 18 C51 11 51 6 56 3 Z";
    b.body(mane, earth::GREY);
    b.lift(0.0016);
    let head = "M62 8 C52 4 43 10 40 19 L29 27 C24 31 25 37 30 38 L31 43 C33 49 42 50 49 47 C57 47 64 40 67 30 C70 20 69 12 62 8 Z";
    b.body(head, earth::GREY);
    b.lift(0.0030);
    let ear = "M62 13 C60 5 66 0 72 3 C76 8 73 15 67 17 Z";
    b.body(ear, earth::GREY);
    b.lift(0.0040);
    (b.rise, b.round) = (0.0024, 0.004);
    b.rod("M190 88 C200 86 203 76 197 65 C193 57 196 51 201 48 M186 94 C204 95 211 78 203 63 C200 57 203 54 207 53", line * 0.8, earth::GOLD);
    for d in [thigh, mane, head, ear, tuft] {
        b.rod(d, line, earth::GOLD);
    }
    // locks of the mane, in rows that fall back from the face
    let [fur, skull, lug] = [mane, head, ear].map(|d| crate::bas::rings(d).concat());
    for (row, n) in [(0, 11), (1, 13), (2, 15), (3, 17)] {
        for i in 0..n {
            let t = i as f32 / (n - 1) as f32;
            let a = -TAU * 0.20 + TAU * 0.44 * t;
            let c = [58.0, 36.0];
            let q = 15.5 + 7.6 * row as f32;
            let stretch = |p: P| [c[0] + (p[0] - c[0]) * 1.0, c[1] + (p[1] - c[1]) * 1.12];
            let pts: Vec<P> = (0..=8).map(|j| j as f32 / 8.0).map(|u| stretch(out(c, q + 7.0 * u, a + 0.16 * (u * TAU * 0.5).sin()))).collect();
            let bare = |p: &P| within(&fur, *p) && !within(&skull, *p) && !within(&lug, *p);
            if pts.iter().all(bare) {
                b.band(&pts, line * 0.62, earth::GOLD);
            }
        }
    }
    // eye, nose, mouth and whiskers
    b.band(&[[43.0, 21.0], [48.0, 18.0], [54.0, 21.0], [48.0, 23.6], [43.0, 21.0]], line * 0.6, earth::GOLD);
    dot(b, [48.4, 20.8], 1.9);
    b.rod("M28 30 C31 32 32 34 31 37 M31 40 C37 42 42 40 46 36", line * 0.6, earth::GOLD);
    for i in 0..3 {
        dot(b, [36.0 + 2.6 * i as f32, 34.5 - 1.0 * i as f32], 0.7);
    }
    // ribs, shoulder and toes
    b.rod("M84 80 C96 76 100 62 95 50 M106 84 C112 76 113 64 109 54 M117 82 C121 74 121 64 118 56 M8 91 L18 91 M8 95 L18 95 M112 92 L122 92 M112 96 L122 96 M50 84 C62 82 70 86 74 98", line * 0.7, earth::GOLD);
    (b.rise, b.round) = old;
}

/// The wheel of ages: the sky turns once in twenty-six thousand years, and its hand shows when.
pub(crate) fn wheel(b: &mut Bas, c: P, r: f32) {
    b.figure();
    b.shape(&arc(c, r, 0.0, TAU), earth::GREY);
    b.figure();
    for (q, w) in [(1.0, 0.015), (0.955, 0.006), (0.74, 0.010), (0.42, 0.010), (0.385, 0.005)] {
        ring(b, c, r * q, w);
    }
    // the whole alphabet round the rim
    for i in 0..26 {
        mark(b, (b'a' + i) as char, out(c, r * 0.848, i as f32 * TAU / 26.0 - TAU / 4.0), r * 0.078);
    }
    // twelve houses, each with its own figure of stars
    let mut dice = crate::rng::Rng::new(512);
    for i in 0..12 {
        let a = i as f32 * TAU / 12.0;
        b.band(&[out(c, r * 0.42, a), out(c, r * 0.74, a)], 0.007, earth::GOLD);
        let n = 3 + dice.below(3);
        let stars: Vec<P> = (0..n).map(|j| out(c, r * dice.range(0.48, 0.69), a + TAU / 12.0 * (0.16 + 0.68 * (j as f32 + dice.range(0.1, 0.9)) / n as f32))).collect();
        b.band(&stars, 0.0045, earth::GOLD);
        for p in stars {
            dot(b, p, 0.0095);
        }
    }
    // the hand points down to the lion, and at the hub burns the star that stands still
    for i in 0..24 {
        let a = i as f32 * TAU / 24.0;
        b.band(&[out(c, r * 0.17, a), out(c, r * if i % 2 == 0 { 0.34 } else { 0.27 }, a)], 0.0062, if i % 2 == 0 { earth::GOLD } else { earth::GLOW });
    }
    dot(b, c, r * 0.085);
    ring(b, c, r * 0.13, 0.009);
    b.figure();
    let tip = c[1] + r * 1.13;
    b.shape(&[[c[0] - 0.045, c[1] + r * 1.02], [c[0] + 0.045, c[1] + r * 1.02], [c[0], tip + 0.03]], earth::GLOW);
}

/// The room under the lion: hexagon cells on one wire.
pub(crate) fn cells(b: &mut Bas, c: P, r: f32, words: &str) {
    b.figure();
    let n = words.len() as i32;
    for (i, what) in words.chars().enumerate() {
        let x = c[0] + (i as f32 - (n - 1) as f32 * 0.5) * r * 2.35;
        let six = |q: f32| (0..=6).map(|k| out([x, c[1]], r * q, k as f32 * TAU / 6.0 + TAU / 12.0)).collect::<Vec<P>>();
        b.shape(&six(1.0), earth::BLACK);
        b.band(&six(1.0), 0.011, earth::GOLD);
        b.band(&six(0.84), 0.005, earth::GOLD);
        mark(b, what, [x, c[1]], r * 0.50);
        if (i as i32) < n - 1 {
            b.band(&[[x + r * 0.90, c[1]], [x + r * 1.45, c[1]]], 0.009, earth::GLOW);
        }
    }
}

/// The wall one sees behind the machine on coming in, 10 m by 5 m, for
/// [`crate::bas::Wall::granite`]. On the left the city of rings goes under and a ship leaves it; in
/// the middle the builders wake the pyramid; on the right the lion watches the wheel of ages.
pub fn west() -> Bas {
    let mut b = Bas::new(SIZE);
    (b.rise, b.round) = (0.0024, 0.005);
    heaven(&mut b, 26, 1.75);
    frame(&mut b);
    // the machine in the middle, its builders as tall as people
    let (at, big) = ([2.21, 0.60], 1.55);
    b.at(Place { at, scale: big, flip: 0.0 }, machine);
    tenders(&mut b, at, big);
    // their names down their robes
    for (name, x) in [("anahit", 3.70), ("orsen", 6.30)] {
        let r = 0.86 / long("anahit", 1.0);
        write(&mut b, name, [x, 2.80], [0.0, 1.0], r);
        for s in [-1.0f32, 1.0] {
            b.band(&[[x + s * 0.082, 2.68], [x + s * 0.082, 3.82]], 0.006, earth::GOLD);
        }
    }
    // left: the city of rings, the ship and the sea
    (b.rise, b.round) = (0.0024, 0.005);
    let c = [1.52, 2.52];
    hunter(&mut b, [0.74, 0.84], 0.44);
    b.at(Place { at: [1.28, 0.78], scale: 0.0108, flip: 0.0 }, |b| ship(b, 3));
    city(&mut b, c, 0.90);
    surf(&mut b, 0.34, 2.62, 3.72, 0.17);
    surf(&mut b, 0.42, 2.66, 3.86, 0.12);
    for (what, x, y, k, lean) in [(Ruin::Needle, 0.42, 4.37, 0.0035, -0.17), (Ruin::Columns, 1.02, 4.38, 0.0044, 0.05), (Ruin::Needle, 1.42, 4.38, 0.0032, 0.09), (Ruin::Steps, 1.83, 4.38, 0.0046, -0.06), (Ruin::Gate, 2.42, 4.38, 0.0040, 0.12)] {
        ruin(&mut b, what, [x, y], k, lean);
    }
    // right: the wheel, the lion and what lies under it
    (b.rise, b.round) = (0.0024, 0.005);
    let x = 8.52;
    wheel(&mut b, [x, 1.36], 0.86);
    b.at(Place { at: [x - 1.06, 2.47], scale: 0.0100, flip: 0.0 }, lion);
    (b.rise, b.round) = (0.0032, 0.008);
    b.figure();
    for (half, t, f) in [(1.05, 3.48, 3.58), (1.12, 3.58, 3.66)] {
        b.shape(&[[x - half, t], [x + half, t], [x + half, f], [x - half, f]], earth::GREY);
        b.band(&[[x - half, t], [x + half, t], [x + half, f], [x - half, f], [x - half, t]], 0.008, earth::GOLD);
    }
    (b.rise, b.round) = (0.0024, 0.005);
    cells(&mut b, [x, 4.02], 0.20, "awake");
    b.figure();
    b.band(&[[x, 3.68], [x, 3.80]], 0.010, earth::GLOW);
    // the words between them, and the long line at the foot
    for (text, x) in [("the sea took our city", 2.80), ("the lion keeps the count", 7.21)] {
        let r = 2.70 / long(text, 1.0);
        write(&mut b, text, [x, 1.55], [0.0, 1.0], r);
    }
    b.figure();
    for y in [4.46, 4.49] {
        b.band(&[[0.34, y], [SIZE[0] - 0.34, y]], if y < 4.47 { 0.010 } else { 0.005 }, earth::GOLD);
    }
    let text = "we came down the river of stars and taught the stone to sing so that you would hear us";
    let r = 9.10 / long(text, 1.0);
    write(&mut b, text, [0.45, 4.66], [1.0, 0.0], r);
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bas::Wall;

    #[test]
    fn the_wall_is_sunk_gilt_and_shines() {
        let (page, glow) = west().carve_lit(&Wall::granite(), 0.02);
        assert_eq!(page.size, [500, 250]);
        assert!(page.dots.iter().all(|d| d.height.is_finite() && d.albedo.iter().all(|c| c.is_finite())));
        assert!(page.dots.iter().any(|d| d.metal > 0.5) && glow.iter().any(|g| *g > 0.5));
        // the rim of the wall stays bare stone
        assert!((0..250).all(|y| page.dots[y * 500 + 1].metal < 0.1));
    }

    #[test]
    fn inside_and_outside() {
        let square = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        assert!(within(&square, [1.0, 0.5]) && !within(&square, [3.0, 0.5]));
    }
}
