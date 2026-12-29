// SPDX-License-Identifier: MPL-2.0
//! The great gallery and the king's room as the adventure finds them: painted from the floor to the
//! roof. The real rooms of the Great Pyramid are bare; all of this is invented, in the manner of the
//! tombs of later kings.
//!
//! Six gates stand along the gallery, as the sun passes gates on its way through the night. Each
//! has a colour, a number and a [sign](GATES). The same six signs are [seals](room_end) on the end wall
//! of the king's room, in another order: who has walked the gallery knows which comes first.
use crate::bas::{Bas, Place, earth};
use crate::chamber::{Gift, bearer, boat, river, sky, winged_sun};
use crate::signs::{Look, Run, Text, draw, sign, size};
use crate::sketch::P;
use crate::tomb::{Arm, Crown, Dress, Hand, Head, Person, columns, crest, dado, emblem, ladder, pose, table, throne, words};
use std::f32::consts::TAU;

/// One stretch of the gallery wall, from the bench to the roof, square to the slope.
pub const STRETCH: P = [7.68, 7.18];
/// How far one lap of the wall reaches along that height, and the height of the lowest course.
pub const LAP: f32 = 0.8105;
/// The end wall and the long wall of the king's room.
pub const END: P = [5.24, 5.84];
/// See [`END`].
pub const LONG: P = [10.48, 5.84];

/// Sign, ground of the gate, and the second colour.
pub const GATES: [(&str, [f32; 3], [f32; 3]); 6] =
    [("P1", earth::BLUE, earth::YELLOW), ("L1", earth::YELLOW, earth::RED), ("E15", earth::RED, earth::YELLOW), ("D10", earth::WHITE, earth::GREEN), ("G5", earth::GREEN, earth::YELLOW), ("N14", earth::BLACK, earth::GOLD)];

/// The order of the seals in the king's room, two rows of three, as numbers of gates.
pub const SEALS: [usize; 6] = [3, 0, 5, 2, 4, 1];

const LINES: [&str; 11] = [
    words::OFFERING,
    words::KHUFU,
    words::GIFTS,
    "N5-I10:X1:N16-X8-S34-R11-S40",
    words::SAYS,
    "V30-X1:N16-R8-F35-N14-N14-N14",
    "Q1:D4-V30:R11-R11-O49",
    "P1-M17-N35:N35-O49-N5-Z1-D54",
    "E15-D2:Z1-N26-I9-V30",
    "S34-U28-S29-M17-M18-N1:X1",
    "G5-N5-Z1-D21-N1:X1-D54",
];

fn quad(b: &mut Bas, [l, t]: P, [r, f]: P, paint: [f32; 3]) {
    b.shape(&[[l, t], [r, t], [r, f], [l, f]], paint);
}

fn round(c: P, r: f32) -> Vec<P> {
    (0..64).map(|i| (i as f32 / 64.0 * TAU).sin_cos()).map(|(s, o)| [c[0] + r * o, c[1] + r * s]).collect()
}

fn flat(b: &mut Bas, a: P, z: P, paint: [f32; 3]) {
    let old = (b.rise, b.round);
    b.figure();
    (b.rise, b.round) = (0.0016, 0.004);
    quad(b, a, z, paint);
    (b.rise, b.round) = old;
}

fn somebody(head: Head, skin: [f32; 3], crown: Crown, dress: Dress, arms: [Arm; 2]) -> Person {
    Person { skin, head, crown, dress, arms, sits: false }
}

/// Gods and kings to stand in a row; the number picks one.
fn cast(i: usize) -> Person {
    let staff = [pose::STAFF, pose::DOWN];
    match i % 9 {
        0 => somebody(Head::King, earth::BODY, Crown::Bare, Dress::Kilt, pose::GREET),
        1 => somebody(Head::Falcon, earth::BODY, Crown::Sun, Dress::Kilt, staff),
        2 => somebody(Head::Woman, earth::PALE, Crown::Throne, Dress::Net, staff),
        3 => somebody(Head::Jackal, earth::BLACK, Crown::Bare, Dress::Kilt, staff),
        4 => somebody(Head::Woman, earth::PALE, Crown::Horns, Dress::Net, staff),
        5 => somebody(Head::Ibis, earth::BODY, Crown::Bare, Dress::Kilt, staff),
        6 => somebody(Head::Falcon, earth::BODY, Crown::Double, Dress::Kilt, staff),
        7 => somebody(Head::Woman, earth::PALE, Crown::Feather, Dress::Linen, staff),
        _ => somebody(Head::King, earth::BODY, Crown::Double, Dress::Kilt, pose::OFFER),
    }
}

/// Puts somebody on the ground at `foot`, `high` metres tall; `right` is the way they look.
fn stand(b: &mut Bas, who: &Person, x: f32, foot: f32, high: f32, right: bool) {
    let k = high / 180.0;
    b.figure();
    b.at(Place { at: [x, foot - high], scale: k, flip: if right { 126.0 } else { 0.0 } }, |b| {
        who.draw(b);
        let [upper, lower] = who.arms;
        if upper == pose::STAFF {
            draw(b, "!2,2; Y=2.8 M-2 -2 V178; Y=3.4 M-9 2 L-2 -4 L6 -1; Y=2.4 M-6 180 L-2 172 L2 180");
        }
        if lower == pose::DOWN {
            let k = b.place().scale * 0.257;
            let flip = if right { 50.0 } else { 0.0 };
            b.at(Place { at: b.place().on([if right { 102.0 } else { 87.0 }, 80.0]), scale: k, flip }, |b| {
                draw(b, "!2,5; B=8 M25 48 C12 34 6 22 9 12 C12 2 38 2 41 12 C44 22 38 34 25 48; B M21 52 H29 L33 100 H17 Z; B M21 46 L0 43 V57 L21 54 Z; B M29 46 L50 43 V57 L29 54 Z");
            });
        }
    });
}

/// The lord of the west on his throne, looking to the right.
fn osiris(b: &mut Bas, x: f32, foot: f32, high: f32) {
    let k = high / 142.0;
    let god = Person {
        skin: earth::GREEN,
        head: Head::Osiris,
        crown: Crown::Bare,
        dress: Dress::Wrapped,
        arms: [Arm { elbow: [37.0, 60.0], wrist: [50.0, 63.0], hand: Hand::Fist }, Arm { elbow: [85.0, 53.0], wrist: [73.0, 48.0], hand: Hand::Fist }],
        sits: true,
    };
    b.figure();
    b.at(Place { at: [x, foot - high], scale: k, flip: 126.0 }, |b| {
        throne(b);
        draw(b, "!2,2; Y=2.6 M43 28 L36 7 C33 -2 22 0 24 8; Y=2.4 M86 22 L96 4; !1.4,1.6; B=1.8 M96 4 L108 13 L110 32; R=1.8 M96 4 L104 15 L105 34; B=1.8 M96 4 L100 17 L100 34");
        god.draw(b);
        draw(b, "!2,2; Y=2.6 M60 76 L43 28; Y=2.4 M58 58 L83 27");
    });
}

/// Texts one after the other until `most` units are full; a king's ring is never cut in two.
fn fill(from: usize, most: f32, run: Run) -> String {
    let mut all = String::new();
    for i in 0..200 {
        let mut ring = String::new();
        for word in LINES[(from + i * 4) % LINES.len()].split('-') {
            ring = if ring.is_empty() { word.to_owned() } else { format!("{ring}-{word}") };
            if ring.starts_with('<') && word != ">" {
                continue;
            }
            let next = if all.is_empty() { std::mem::take(&mut ring) } else { format!("{all}-{}", std::mem::take(&mut ring)) };
            if Text::new(&next).long(run) > most {
                return all;
            }
            all = next;
        }
    }
    all
}

/// A line of text from edge to edge.
fn line(b: &mut Bas, [l, t]: P, [r, f]: P, from: usize) {
    let scale = (f - t) / 100.0;
    let text = Text::new(&fill(from, (r - l) / scale, Run::Across));
    text.cut(b, [(l + r - text.long(Run::Across) * scale) * 0.5, t], scale, Run::Across, Look::Left);
}

/// Columns of text over a whole field.
fn field(b: &mut Bas, [l, t]: P, wide: f32, high: f32, pitch: f32, from: usize) {
    let n = (wide / pitch).round() as usize;
    // a tall column holds more than one text
    let most = 0.96 * high / (wide / n as f32 * 0.0076);
    let texts: Vec<String> = (0..n).map(|i| fill(from + i * 3, most, Run::Down)).collect();
    columns(b, [l, t], wide / n as f32, high, &texts.iter().map(String::as_str).collect::<Vec<_>>(), Look::Left);
}

/// A row of large signs that wish life, one like the other.
fn wishes(b: &mut Bas, [l, t]: P, wide: f32, high: f32, codes: &[&str]) {
    let n = (wide / (high * 0.62)).round() as usize;
    for i in 0..n {
        let code = codes[i % codes.len()];
        let tall = high * if code == "N5" { 0.55 } else { 0.80 };
        emblem(b, code, [l + wide * (i as f32 + 0.5) / n as f32, t + high * 0.5], tall, Look::Left);
    }
}

/// A seal: the sign of a gate on a disc of the gate's colours.
fn seal(b: &mut Bas, gate: usize, c: P, r: f32) {
    let (code, ground, second) = GATES[gate];
    let old = (b.rise, b.round, b.ledge);
    b.ledge = 0.012;
    for (q, hue) in [(1.0, earth::GOLD), (0.90, second), (0.80, ground)] {
        b.figure();
        (b.rise, b.round) = (0.003, 0.012);
        b.shape(&round(c, r * q), hue);
    }
    let s = size(code);
    let k = r * 1.02 / s[0].hypot(s[1]) * 1.22;
    sign(b, code, [c[0] - s[0] * k * 0.5, c[1] - s[1] * k * 0.5], k, Look::Left);
    (b.rise, b.round, b.ledge) = old;
}

/// The wall of the gallery from one gate to the next; `n` counts from 0 at the foot. The gate is
/// the first metre on the left, and everybody walks on, to the right.
pub fn stretch(n: usize) -> Bas {
    let [wide, high] = STRETCH;
    let mut b = Bas::new(STRETCH);
    let (code, ground, second) = GATES[n];
    let lap = |i: f32| high - 1.510 - LAP * i;
    let door = 1.02;
    // the laps, from the roof down: stars, the winged sun, wishes, texts, rings, texts, a large line
    sky(&mut b, [door, 0.04], wide - door, 0.36);
    sky(&mut b, [door, 0.42], wide - door, 0.36);
    flat(&mut b, [door, lap(6.0) + 0.02], [wide, lap(5.0) - 0.02], earth::YELLOW);
    winged_sun(&mut b, [door + (wide - door) * 0.5, lap(6.0) + 0.42], 2.1);
    for x in [door + 0.62, wide - 0.62] {
        let s = size(code);
        emblem(&mut b, code, [x, lap(6.0) + 0.41], 0.5 * (s[1] * 1.5 / s[0]).min(1.0), Look::Left);
    }
    crest(&mut b, [door, lap(5.0) + 0.05], wide - door, 0.72);
    field(&mut b, [door + 0.05, lap(4.0) + 0.04], wide - door - 0.1, LAP - 0.08, 0.20, n);
    flat(&mut b, [door, lap(3.0) + 0.02], [wide, lap(2.0) - 0.02], ground);
    wishes(&mut b, [door + 0.05, lap(3.0) + 0.02], wide - door - 0.1, LAP - 0.04, if ground == earth::BLUE || ground == earth::GREEN { &["R11", "S42", "N5"] } else { &["S34", "R11", "S40"] });
    field(&mut b, [door + 0.05, lap(2.0) + 0.04], wide - door - 0.1, LAP - 0.08, 0.20, n + 5);
    ladder(&mut b, [door, lap(1.0) + 0.03], [wide, lap(1.0) + 0.03], 0.07);
    line(&mut b, [door + 0.1, lap(1.0) + 0.19], [wide - 0.05, lap(1.0) + 0.69], n * 2 + 1);
    // at the height of the eyes: who walks here
    let foot = high - 0.24;
    let top = lap(0.0);
    ladder(&mut b, [door, top + 0.03], [wide, top + 0.03], 0.055);
    ladder(&mut b, [door, foot], [wide, foot], 0.055);
    dado(&mut b, [door, foot + 0.065], wide - door, 0.17);
    // a crown needs room over the head
    let tall = foot - top - 0.30;
    if n == 0 {
        // by water to the pyramid
        river(&mut b, [door + 0.02, foot - 0.36], wide - door - 0.02, 0.36, 3);
        let k = 0.0076;
        for i in 0..3 {
            b.figure();
            b.at(Place { at: [door + 0.12 + 2.2 * i as f32, foot - 0.30 - 122.0 * k + 0.06], scale: k, flip: 262.0 }, |b| boat(b, false));
        }
    } else {
        let mut x = door + 0.10;
        for i in 0..5 {
            if n == 1 && i % 2 == 0 {
                b.figure();
                b.at(Place { at: [x, foot - tall], scale: tall / 180.0, flip: 126.0 }, |b| bearer(b, [Gift::Bread, Gift::Leg, Gift::Basket][i / 2]));
            } else {
                stand(&mut b, &cast(n * 2 + i), x, foot, tall, true);
            }
            let texts: Vec<&str> = (0..2).map(|j| ["X8-S34", "V30-N26:O49", "S34-U28-S29", "R8-F35", "N5-Z1-D54", "I10:X1:N16"][(n + i * 2 + j) % 6]).collect();
            columns(&mut b, [x + 0.90, top + 0.13], 0.15, 0.55, &texts, Look::Right);
            x += 1.32;
        }
    }
    // the gate itself, through all the laps
    flat(&mut b, [0.0, 0.0], [door, high], second);
    flat(&mut b, [0.07, 0.0], [door - 0.07, high], ground);
    for i in 0..7 {
        let y = lap(i as f32 + 1.0) + LAP * 0.5;
        if i % 2 == 0 {
            // its number, in strokes as they counted
            for j in 0..=n {
                let u = door * 0.5 + (j as f32 - n as f32 * 0.5) * 0.115;
                b.figure();
                (b.rise, b.round) = (0.006, 0.014);
                quad(&mut b, [u - 0.032, y - 0.24], [u + 0.032, y + 0.24], second);
            }
        } else {
            seal(&mut b, n, [door * 0.5, y], 0.34);
        }
    }
    (b.rise, b.round) = (0.003, 0.012);
    let mid = (top + high) * 0.5;
    seal(&mut b, n, [door * 0.5, mid - 0.10], 0.42);
    for j in 0..=n {
        let u = door * 0.5 + (j as f32 - n as f32 * 0.5) * 0.10;
        b.figure();
        (b.rise, b.round) = (0.005, 0.012);
        quad(&mut b, [u - 0.028, mid + 0.40], [u + 0.028, mid + 0.66], second);
    }
    b
}

/// The end wall of the king's room: two goddesses guard the six seals, which are not in the order
/// of the gates.
pub fn room_end() -> Bas {
    let wide = END[0];
    let mut b = Bas::new(END);
    crest(&mut b, [0.0, 0.04], wide, 0.36);
    ladder(&mut b, [0.0, 0.43], [wide, 0.43], 0.07);
    sky(&mut b, [0.08, 0.52], wide - 0.16, 0.17);
    winged_sun(&mut b, [wide * 0.5, 1.10], 2.25);
    let foot = 4.62;
    ladder(&mut b, [0.0, foot], [wide, foot], 0.07);
    dado(&mut b, [0.0, foot + 0.10], wide, 1.10);
    for x in [0.07, wide] {
        ladder(&mut b, [x, 0.50], [x, foot], 0.07);
    }
    let reach = [Arm { elbow: [16.0, 40.0], wrist: [4.0, 18.0], hand: Hand::Open }, pose::DOWN];
    stand(&mut b, &somebody(Head::Woman, earth::PALE, Crown::Throne, Dress::Net, reach), 0.12, foot, 2.10, true);
    stand(&mut b, &somebody(Head::Woman, earth::PALE, Crown::Horns, Dress::Net, reach), wide - 0.12 - 126.0 * 2.10 / 180.0, foot, 2.10, false);
    // the panel of the seals
    let (l, t, r, f) = (1.62, 1.90, wide - 1.62, 4.50);
    flat(&mut b, [l, t], [r, f], earth::GOLD);
    flat(&mut b, [l + 0.05, t + 0.05], [r - 0.05, f - 0.05], earth::BLUE);
    Text::new(words::KHUFU).cut(&mut b, [wide * 0.5 - Text::new(words::KHUFU).long(Run::Across) * 0.0021, t + 0.13], 0.0042, Run::Across, Look::Left);
    for (i, gate) in SEALS.into_iter().enumerate() {
        seal(&mut b, gate, [wide * 0.5 + (i as f32 % 2.0 - 0.5) * 0.92, t + 0.96 + 0.63 * (i / 2) as f32], 0.285);
    }
    b
}

/// A long wall of the king's room: the king before the gods, over the river of the night. The
/// second one shows others.
pub fn room_long(second: bool) -> Bas {
    let [wide, high] = LONG;
    let mut b = Bas::new(LONG);
    crest(&mut b, [0.0, 0.04], wide, 0.36);
    ladder(&mut b, [0.0, 0.43], [wide, 0.43], 0.07);
    sky(&mut b, [0.0, 0.52], wide, 0.17);
    field(&mut b, [0.05, 0.74], wide - 0.1, 0.86, 0.19, if second { 4 } else { 1 });
    ladder(&mut b, [0.0, 1.64], [wide, 1.64], 0.07);
    let foot = 3.72;
    let tall = 1.62;
    osiris(&mut b, 0.25, foot, 1.42);
    b.figure();
    b.at(Place { at: [1.95, foot], scale: 0.0090, flip: 0.0 }, table);
    for i in 0..5 {
        let x = 2.55 + 1.60 * i as f32;
        stand(&mut b, &cast(i + if second { 5 } else { 0 }), x, foot, tall, false);
        if i > 0 {
            columns(&mut b, [x - 0.24, 1.78], 0.17, 0.80, &["X8-S34-R11", "V30-N26:O49"][i % 2..=i % 2], Look::Left);
        }
    }
    ladder(&mut b, [0.0, foot + 0.02], [wide, foot + 0.02], 0.07);
    river(&mut b, [0.0, 4.72], wide, 0.42, 21);
    let k = 0.0080;
    for i in 0..4 {
        b.figure();
        b.at(Place { at: [0.15 + 2.60 * i as f32, 4.80 - 122.0 * k + 0.04], scale: k, flip: if second { 262.0 } else { 0.0 } }, |b| boat(b, false));
    }
    ladder(&mut b, [0.0, 5.16], [wide, 5.16], 0.07);
    dado(&mut b, [0.0, 5.25], wide, high - 5.27);
    b
}

/// The ceiling of the king's room: the night, full of stars in rows.
pub fn night() -> Bas {
    let [wide, high] = [LONG[0], END[0]];
    let mut b = Bas::new([wide, high]);
    flat(&mut b, [0.0; 2], [wide, high], earth::BLUE);
    let pitch = 0.262;
    (b.rise, b.round) = (0.003, 0.006);
    for j in 0..20 {
        for i in 0..40 {
            let k = pitch * 0.0080;
            let at = [pitch * (i as f32 + 0.5 + 0.5 * (j % 2) as f32) - 43.0 * k, pitch * (j as f32 + 0.5) - 43.0 * k];
            b.figure();
            b.at(Place { at, scale: k, flip: 0.0 }, |b| draw(b, "!2,5; D M43 0 L49 32 L86 30 L54 45 L70 84 L43 54 L16 84 L32 45 L0 30 L37 32 Z"));
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bas::Wall;

    #[test]
    fn every_gate_is_one_seal() {
        let mut s = SEALS;
        s.sort_unstable();
        assert_eq!(s, [0, 1, 2, 3, 4, 5]);
        assert_ne!(SEALS, s, "the seals must not give the answer away");
    }

    #[test]
    fn the_walls_fit_their_places() {
        for (b, size) in [(stretch(0), STRETCH), (stretch(5), STRETCH), (room_end(), END), (room_long(true), LONG), (night(), [LONG[0], END[0]])] {
            let page = b.carve(&Wall::default(), 0.04);
            assert_eq!(page.size, [(size[0] / 0.04f32).round() as usize, (size[1] / 0.04f32).round() as usize]);
            assert!(page.dots.iter().all(|d| d.height.is_finite()));
        }
    }
}
