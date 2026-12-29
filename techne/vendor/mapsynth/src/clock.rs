// SPDX-License-Identifier: MPL-2.0
//! The side walls, pillars and ceiling of the hidden hall. The machine in its middle is a clock that
//! moves the land above from age to age. One wall is its manual: [six ages](ages), each with the
//! hand of the wheel where the rings must stand and what is then to be seen outside. The other
//! tells [how the builders came](coming).
//!
//! All of it is invented. Meant for [`crate::bas::Wall::granite`].
use crate::bas::{Bas, Place, earth};
use crate::hall::{Ruin, SIZE, cells, city, dot, frame, heaven, hunter, lion, ring, ruin, ship, star, surf, wheel};
use crate::lost::{builder, long, mark, write};
use crate::sketch::P;
use crate::tomb::{Arm, Hand, pose};
use std::f32::consts::TAU;

/// Width and height of a face of a pillar, metres.
pub const PILLAR: P = [0.84, 4.40];
/// The words that name the six ages, from the first to the last.
pub const AGES: [&str; 6] = ["water", "green", "white", "sand", "thirst", "return"];

fn out(c: P, r: f32, a: f32) -> P {
    [c[0] + r * a.cos(), c[1] + r * a.sin()]
}

/// A pyramid from the side, `w` half its width: whole, or `worn` to steps, buried up to `sand`.
fn pyramid(b: &mut Bas, [x, foot]: P, w: f32, worn: bool, sand: f32) {
    let high = w * 1.27;
    let cut = sand.min(high * 0.95);
    let at = |s: f32, y: f32| [x + s * w * (1.0 - y / high), foot - y];
    b.figure();
    let mut edge = Vec::new();
    if worn {
        let n = 9;
        for s in [-1.0f32, 1.0] {
            let mut side = Vec::new();
            for i in 0..n {
                let (a, z) = (high * i as f32 / n as f32, high * (i + 1) as f32 / n as f32);
                if z > cut {
                    side.push(at(s, a.max(cut)));
                    side.push([at(s, a)[0], foot - z]);
                }
            }
            if s > 0.0 {
                side.reverse();
            }
            edge.extend(side);
        }
    } else {
        edge = vec![at(-1.0, cut), at(0.0, high), at(1.0, cut)];
    }
    b.shape(&edge, earth::GREY);
    edge.push(edge[0]);
    b.band(&edge, 0.0065, earth::GOLD);
    if !worn {
        // the cap shines
        b.shape(&[at(-1.0, high * 0.84), at(0.0, high), at(1.0, high * 0.84)], earth::GLOW);
        for i in 1..6 {
            let y = high * 0.84 * i as f32 / 6.0;
            if y > cut {
                b.band(&[at(-1.0, y), at(1.0, y)], 0.0032, earth::GOLD);
            }
        }
    }
}

/// Dunes between `l` and `r`: `n` lines one over the other, the highest `high` over `y`.
fn dunes(b: &mut Bas, l: f32, r: f32, y: f32, high: f32, n: usize) {
    b.figure();
    for i in 0..n {
        let base = y - high * (n - i) as f32 / n as f32;
        let pts: Vec<P> = (0..=48).map(|k| k as f32 / 48.0).map(|t| [l + (r - l) * t, base + 0.055 * high.min(1.0) * ((t * 7.0 + i as f32 * 1.9).sin() + 0.6 * (t * 15.0 + i as f32).sin())]).collect();
        b.band(&pts, if i == 0 { 0.0080 } else { 0.0045 }, earth::GOLD);
    }
}

/// The rings of the machine as they must stand for an age, about `c`.
fn setting(b: &mut Bas, c: P, r: f32, age: usize) {
    b.figure();
    b.shape(&(0..64).map(|i| out(c, r, i as f32 * TAU / 64.0)).collect::<Vec<_>>(), earth::GREY);
    b.figure();
    ring(b, c, r, 0.012);
    ring(b, c, r * 0.90, 0.005);
    for i in 0..36 {
        let a = i as f32 * TAU / 36.0;
        b.band(&[out(c, r * 0.90, a), out(c, r * if i % 6 == 0 { 0.80 } else { 0.86 }, a)], 0.0045, earth::GOLD);
    }
    // three tilted rings: each turns a sixth further with every age, the inner ones faster
    for (k, q) in [(1.0f32, 0.72), (2.0, 0.56), (3.0, 0.40)] {
        let lean = k * age as f32 * TAU / 12.0 + 0.5 * k;
        let (s, o) = lean.sin_cos();
        let pts: Vec<P> = (0..=72).map(|i| (i as f32 / 72.0 * TAU).sin_cos()).map(|(y, x)| (x * r * q, y * r * q * 0.34)).map(|(x, y)| [c[0] + x * o - y * s, c[1] + x * s + y * o]).collect();
        b.band(&pts, 0.0065, if k == 2.0 { earth::GLOW } else { earth::GOLD });
    }
    let hand = age as f32 * TAU / 6.0 - TAU / 4.0;
    b.band(&[out(c, r * 0.14, hand), out(c, r * 0.98, hand)], 0.014, earth::GLOW);
    dot(b, out(c, r * 1.0, hand), 0.026);
    dot(b, c, r * 0.11);
}

/// The manual of the clock: six ages of the land from left to right. 10 m by 5 m.
pub fn ages() -> Bas {
    let mut b = Bas::new(SIZE);
    (b.rise, b.round) = (0.0024, 0.005);
    heaven(&mut b, 91, 0.95);
    frame(&mut b);
    let wide = (SIZE[0] - 0.60) / 6.0;
    let foot = 3.62;
    for (i, name) in AGES.into_iter().enumerate() {
        let l = 0.30 + wide * i as f32;
        let (r, x) = (l + wide, l + wide * 0.5);
        if i > 0 {
            b.figure();
            b.band(&[[l, 0.95], [l, 4.42]], 0.007, earth::GOLD);
            for k in 0..9 {
                star(&mut b, [l, 1.15 + 0.385 * k as f32], 0.011);
            }
        }
        setting(&mut b, [x, 1.42], 0.56, i);
        // its number, as dots of light
        for k in 0..=i {
            dot(&mut b, [x + (k as f32 - i as f32 * 0.5) * 0.085, 2.12], 0.021);
        }
        (b.rise, b.round) = (0.0024, 0.005);
        let (a, z) = (l + 0.09, r - 0.09);
        match i {
            0 => {
                // the sea lies over everything; only the lion looks out
                for k in 0..4 {
                    surf(&mut b, a, z, foot - 0.12 - 0.17 * k as f32, 0.13);
                }
                b.at(Place { at: [x - 0.52, foot - 1.17], scale: 0.0050, flip: 0.0 }, lion);
            }
            1 => {
                // grass, water and beasts; the builders set the first stone
                pyramid(&mut b, [x + 0.22, foot], 0.34, false, 0.0);
                for k in 0..7 {
                    let q = a + 0.09 * k as f32 + 0.03;
                    let h = 0.30 + 0.16 * ((k * 5 % 7) as f32 / 7.0);
                    b.figure();
                    b.band(&[[q, foot], [q + 0.02, foot - h]], 0.0055, earth::GOLD);
                    dot(&mut b, [q + 0.02, foot - h - 0.02], 0.016);
                }
                let k = 0.0040;
                b.figure();
                b.at(Place { at: [x - 0.24, foot - 180.0 * k], scale: k, flip: 126.0 }, |b| builder(pose::OFFER).draw(b));
            }
            2 => {
                for (q, w) in [(-0.36f32, 0.27), (0.42, 0.24), (0.04, 0.50)] {
                    pyramid(&mut b, [x + q, foot], w, false, 0.0);
                }
                for k in 0..4 {
                    let w = 0.18 + 0.10 * k as f32;
                    b.band(&(0..=16).map(|j| -TAU * 0.40 + TAU * 0.30 * j as f32 / 16.0).map(|t| out([x + 0.04, foot - 0.60], w, t)).collect::<Vec<_>>(), 0.0055, if k % 2 == 0 { earth::GLOW } else { earth::GOLD });
                }
            }
            3 => {
                for (q, w) in [(-0.36f32, 0.27), (0.42, 0.24), (0.04, 0.50)] {
                    pyramid(&mut b, [x + q, foot], w, false, 0.24);
                }
                dunes(&mut b, a, z, foot, 0.26, 4);
            }
            4 => {
                pyramid(&mut b, [x + 0.10, foot], 0.56, true, 0.34);
                dunes(&mut b, a, z, foot, 0.42, 6);
                // the wind
                for k in 0..4 {
                    let y = foot - 0.92 - 0.10 * k as f32;
                    b.band(&(0..=24).map(|j| j as f32 / 24.0).map(|t| [a + (0.55 + 0.1 * k as f32) * t, y + 0.03 * (t * 9.0 + k as f32).sin()]).collect::<Vec<_>>(), 0.005, earth::GOLD);
                }
            }
            _ => {
                for (q, w) in [(-0.36f32, 0.27), (0.42, 0.24), (0.04, 0.50)] {
                    pyramid(&mut b, [x + q, foot], w, true, 0.0);
                }
                b.at(Place { at: [x - 0.40, foot - 1.26], scale: 0.0078, flip: 0.0 }, |b| ship(b, 2));
            }
        }
        b.figure();
        b.band(&[[a, foot + 0.02], [z, foot + 0.02]], 0.011, earth::GOLD);
        cells(&mut b, [x, 3.92], 0.60 / name.len() as f32 * 0.98, name);
    }
    b.figure();
    for y in [4.30, 4.33] {
        b.band(&[[0.34, y], [SIZE[0] - 0.34, y]], if y < 4.31 { 0.010 } else { 0.005 }, earth::GOLD);
    }
    let text = "turn the rings until the sky is right and the land will follow the sky back or forward";
    let r = 9.10 / long(text, 1.0);
    write(&mut b, text, [0.45, 4.60], [1.0, 0.0], r);
    b
}

/// How the builders came down the river of stars, and whom they met. 10 m by 5 m.
pub fn coming() -> Bas {
    let mut b = Bas::new(SIZE);
    (b.rise, b.round) = (0.0024, 0.005);
    heaven(&mut b, 58, 1.95);
    frame(&mut b);
    hunter(&mut b, [1.05, 1.02], 0.62);
    wheel(&mut b, [8.75, 1.30], 0.80);
    // three ships come down, the nearest is the largest
    for (x, y, k) in [(2.05, 0.62, 0.0065), (2.95, 0.98, 0.0110), (4.35, 1.42, 0.0190)] {
        b.at(Place { at: [x, y], scale: k, flip: 0.0 }, |b| ship(b, 4));
    }
    // light falls from the last one on the land
    let foot = 4.16;
    b.figure();
    for i in 0..9 {
        let t = i as f32 / 8.0 - 0.5;
        b.band(&[[5.32 + 0.9 * t, 2.46], [5.32 + 1.9 * t, foot - 0.02]], if i % 2 == 0 { 0.0075 } else { 0.0040 }, if i % 2 == 0 { earth::GLOW } else { earth::GOLD });
    }
    let k = 0.0082;
    let who = |b: &mut Bas, x: f32, arms: [Arm; 2], right: bool| {
        b.figure();
        b.at(Place { at: [x, foot - 180.0 * k], scale: k, flip: if right { 126.0 } else { 0.0 } }, |b| builder(arms).draw(b));
    };
    let reach = [Arm { elbow: [16.0, 40.0], wrist: [4.0, 18.0], hand: Hand::Open }, pose::DOWN];
    who(&mut b, 4.80, pose::OFFER, false);
    for (i, x) in [3.55f32, 2.35, 1.15].into_iter().enumerate() {
        // the people of the river, who greet them
        let man = crate::tomb::Person { skin: earth::GREY, head: [crate::tomb::Head::Man, crate::tomb::Head::Woman, crate::tomb::Head::Man][i], crown: crate::tomb::Crown::Bare, dress: [crate::tomb::Dress::Kilt, crate::tomb::Dress::Linen, crate::tomb::Dress::Kilt][i], arms: pose::GREET, sits: false };
        let k = k * 0.86;
        b.figure();
        b.at(Place { at: [x, foot - 180.0 * k], scale: k, flip: 126.0 }, |b| man.draw(b));
    }
    who(&mut b, 6.35, reach, true);
    city(&mut b, [8.70, 3.28], 0.78);
    (b.rise, b.round) = (0.0024, 0.005);
    for (what, x, k) in [(Ruin::Needle, 7.55, 0.0082), (Ruin::Needle, 0.62, 0.0082)] {
        ruin(&mut b, what, [x, foot], k, 0.0);
    }
    b.figure();
    for (y, w) in [(foot + 0.02, 0.012), (4.30, 0.010), (4.33, 0.005)] {
        b.band(&[[0.34, y], [SIZE[0] - 0.34, y]], w, earth::GOLD);
    }
    let text = "they had no fire and we gave them the count of the stars and they gave us bread";
    let r = 9.10 / long(text, 1.0);
    write(&mut b, text, [0.45, 4.60], [1.0, 0.0], r);
    b
}

/// A face of a pillar: three lines of the script from top to bottom, and a cell of light.
pub fn pillar() -> Bas {
    let mut b = Bas::new(PILLAR);
    (b.rise, b.round) = (0.0024, 0.005);
    let c = PILLAR[0] * 0.5;
    b.figure();
    for (m, w) in [(0.05, 0.012), (0.085, 0.005)] {
        b.band(&[[m, 0.30], [PILLAR[0] - m, 0.30], [PILLAR[0] - m, 3.95], [m, 3.95], [m, 0.30]], w, earth::GOLD);
    }
    for (x, text) in [(0.21, "one ring for the year one for the moon"), (PILLAR[0] - 0.21, "one ring for the age and none for you")] {
        let r = 2.30 / long(text, 1.0);
        write(&mut b, text, [x, 1.45], [0.0, 1.0], r);
    }
    setting(&mut b, [c, 0.84], 0.29, 4);
    b.figure();
    b.band(&[[c, 1.22], [c, 3.80]], 0.013, earth::GLOW);
    for (i, w) in "sleep".chars().enumerate() {
        let y = 1.62 + 0.46 * i as f32;
        b.figure();
        let six: Vec<P> = (0..=6).map(|k| out([c, y], 0.115, k as f32 * TAU / 6.0)).collect();
        b.shape(&six, earth::BLACK);
        b.band(&six, 0.010, earth::GOLD);
        mark(&mut b, w, [c, y], 0.062);
    }
    b
}

/// The ceiling, 10 m by 10 m: the sky over the hall with the wheel of ages in its middle.
pub fn sky() -> Bas {
    let mut b = Bas::new([10.0, 10.0]);
    (b.rise, b.round) = (0.0024, 0.005);
    let c = [5.0, 5.0];
    wheel(&mut b, c, 2.3);
    let mut dice = crate::rng::Rng::new(407);
    b.figure();
    for i in 0..7 {
        ring(&mut b, c, 2.75 + 0.33 * i as f32, if i % 3 == 0 { 0.014 } else { 0.006 });
    }
    for i in 0..72 {
        let a = i as f32 * TAU / 72.0;
        b.band(&[out(c, 2.75, a), out(c, if i % 6 == 0 { 4.73 } else { 2.86 }, a)], if i % 6 == 0 { 0.010 } else { 0.006 }, earth::GOLD);
    }
    for i in 0..420 {
        let p = out(c, dice.range(2.9, 4.7), dice.range(0.0, TAU));
        if i % 9 == 0 { star(&mut b, p, 0.022) } else { dot(&mut b, p, 0.005 + 0.012 * dice.f().powi(3)) }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bas::Wall;

    #[test]
    fn the_walls_shine_and_no_two_ages_are_set_alike() {
        for b in [ages(), coming(), pillar(), sky()] {
            let (page, glow) = b.carve_lit(&Wall::granite(), 0.02);
            assert!(page.dots.iter().all(|d| d.height.is_finite()));
            assert!(glow.iter().any(|g| *g > 0.5) && page.dots.iter().any(|d| d.metal > 0.5));
        }
        let mut names = AGES.to_vec();
        names.dedup();
        assert_eq!(names.len(), 6);
    }
}
