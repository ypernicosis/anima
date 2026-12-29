// SPDX-License-Identifier: MPL-2.0
//! The painted room of a rock tomb: its walls at the size of the room, each drawn once for its place.
//!
//! The room and who lies in it are invented; the way it is drawn is that of the pyramid builders:
//! offerings are carried to a false door, boats go down the river and come up again.
use crate::bas::{Bas, Place, earth};
use crate::signs::{Look, Run, Text, draw, sign};
use crate::sketch::P;
use crate::tomb::{Arm, Crown, Dress, Hand, Head, Person, columns, crest, dado, ladder, pose, table, words};
use std::f32::consts::TAU;

const SIDES: [f32; 2] = [-1.0, 1.0];

/// The lady or lord of the tomb: "Nefer, who lives."
const NAME: &str = "F35-I9:D21-S34-N35:X1";

fn quad(b: &mut Bas, [l, t]: P, [r, f]: P, paint: [f32; 3]) {
    b.shape(&[[l, t], [r, t], [r, f], [l, f]], paint);
}

/// One line of text in the middle of a box, as large as it fits.
fn across(b: &mut Bas, text: &str, [l, t]: P, [r, f]: P, look: Look) {
    let text = Text::new(text);
    let scale = ((f - t) / 100.0).min((r - l) / text.long(Run::Across));
    let side = (r - l - text.long(Run::Across) * scale) * 0.5;
    text.cut(b, [if look == Look::Right { r - side } else { l + side }, (t + f) * 0.5 - 50.0 * scale], scale, Run::Across, look);
}

/// The sun with two wings that keeps watch over a door. `half` is the length of a wing.
pub fn winged_sun(b: &mut Bas, c: P, half: f32) {
    let old = (b.rise, b.round);
    b.figure();
    let k = half / 100.0;
    for s in SIDES {
        // three rows of feathers, the longest first
        for (row, (long, hues)) in [(34.0, [earth::BLUE, earth::SKY]), (22.0, [earth::GREEN, earth::LEAF]), (11.0, [earth::RED, earth::YELLOW])].into_iter().enumerate() {
            let n = 26 - 2 * row;
            (b.rise, b.round) = (0.0022, 0.006);
            for i in 0..n {
                let t = (i as f32 + 0.5) / n as f32;
                let from = [9.0 + 87.0 * t, -10.0 + 7.0 * t * t];
                let a = (82.0 - 66.0 * t.powf(1.5)).to_radians();
                let l = long * (0.92 + 0.16 * (t * 3.1).sin()) * (1.0 - 0.35 * t);
                let (u, w) = ([a.cos(), a.sin()], 4.2 - 0.25 * row as f32);
                let to = |x: f32, y: f32| [c[0] + s * k * (from[0] + u[0] * x - u[1] * y), c[1] + k * (from[1] + u[1] * x + u[0] * y)];
                let edge: Vec<P> = std::iter::once(to(0.0, -w * 0.5)).chain((0..=8).map(|j| (j as f32 / 8.0 - 0.5) * TAU * 0.5).map(|a| to(l - w * 0.5 + w * 0.5 * a.cos(), w * 0.5 * a.sin()))).chain([to(0.0, w * 0.5)]).collect();
                b.shape(&edge, hues[i % 2]);
                b.score(&[to(1.0, 0.0), to(l - w * 0.7, 0.0)], 0.0022, 0.0008);
            }
        }
        // the arm of the wing
        (b.rise, b.round) = (0.0030, 0.010);
        let arm: Vec<P> = (0..=20).map(|i| i as f32 / 20.0).map(|t| [c[0] + s * k * (6.0 + 91.0 * t), c[1] + k * (-11.0 + 7.0 * t * t)]).collect();
        b.band(&arm, 4.6 * k, earth::YELLOW);
        for i in 1..12 {
            let p = arm[i * 20 / 12];
            b.band(&[[p[0], p[1] - 1.9 * k], [p[0], p[1] + 1.9 * k]], 1.3 * k, earth::RED);
        }
        // a cobra hangs from the sun
        b.at(Place { at: [c[0] - 50.0 * k * 0.5, c[1] - 16.0 * k], scale: k * 0.5, flip: if s > 0.0 { 100.0 } else { 0.0 } }, |b| {
            draw(
                b,
                "!2,5; Y=5 M34 22 C22 30 22 44 30 52 C38 58 36 66 28 66; !2.6,6; Y M22 44 C12 44 9 54 14 62 C17 68 26 68 29 62 C33 54 31 44 22 44 Z; !1.2,2; B M20 49 H25 V61 H20 Z; Y M22 60 C14 60 8 64 8 68 L12 71 C18 70 26 71 29 66 Z; K@14,66,1.4",
            );
        });
    }
    (b.rise, b.round) = (0.0050, 0.030);
    b.shape(&(0..48).map(|i| (i as f32 / 48.0 * TAU).sin_cos()).map(|(s, o)| [c[0] + 11.5 * k * o, c[1] + 11.5 * k * s]).collect::<Vec<_>>(), earth::RED);
    (b.rise, b.round) = old;
}

/// The sky: a blue band full of stars.
pub fn sky(b: &mut Bas, [x, y]: P, wide: f32, high: f32) {
    let old = (b.rise, b.round);
    b.figure();
    (b.rise, b.round) = (0.0016, 0.004);
    quad(b, [x, y], [x + wide, y + high], earth::BLUE);
    let n = (wide / (high * 1.35)).round() as usize;
    for i in 0..n {
        let k = high * 0.0082;
        b.at(Place { at: [x + wide * (i as f32 + 0.5) / n as f32 - 43.0 * k, y + high * 0.15], scale: k, flip: 0.0 }, |b| draw(b, "!0.9,5; Y M43 0 L49 32 L86 30 L54 45 L70 84 L43 54 L16 84 L32 45 L0 30 L37 32 Z"));
    }
    (b.rise, b.round) = old;
}

/// A chair with the legs of a lion, for somebody who [`Person::sits`].
fn chair(b: &mut Bas) {
    draw(
        b,
        "!2.4,4; Y M40 104 H88 V110 H40 Z; Y M84 84 L90 82 L92 106 H85 Z; Y M44 110 H52 C52 118 48 124 49 132 L45 136 H52 C55 130 54 118 57 110 Z; Y M78 110 H88 C88 118 84 124 85 132 L81 136 H89 C92 128 90 118 90 110 Z; !1.4,2; W M43 100 H86 V104 H43 Z; B M42 136 H55 V142 H42 Z; B M78 136 H92 V142 H78 Z",
    );
}

fn lord(arms: [Arm; 2], sits: bool) -> Person {
    Person { skin: earth::BODY, head: Head::Man, crown: Crown::Bare, dress: Dress::Kilt, arms, sits }
}

/// The door between the living and the dead: a front of stone 1.3 m wide and 2.4 m high with the
/// cavetto on top, jambs with texts, the lord at his table, and a deep niche that has no way
/// through. Its upper left corner is `at`. In the niche somebody has written a word that is not
/// Egyptian ([`crate::lost`]).
pub fn false_door(b: &mut Bas, [x, y]: P) {
    let old = (b.rise, b.round);
    let p = |u: f32, v: f32| [x + u, y + v];
    let slab = |b: &mut Bas, ledge: f32, a: P, z: P, hue: [f32; 3]| {
        b.ledge = ledge;
        b.figure();
        (b.rise, b.round) = (0.0010, 0.004);
        quad(b, a, z, hue);
    };
    // the front, its red border, and the hollows between its parts
    slab(b, 0.030, p(0.045, 0.19), p(1.255, 2.40), earth::RED);
    slab(b, 0.031, p(0.065, 0.225), p(1.235, 2.40), earth::WHITE);
    slab(b, 0.010, p(0.245, 0.385), p(1.055, 2.40), earth::RED);
    slab(b, 0.026, p(0.345, 0.385), p(0.955, 0.945), earth::WHITE);
    slab(b, 0.022, p(0.255, 0.975), p(1.045, 1.115), earth::YELLOW);
    slab(b, 0.018, p(0.265, 1.135), p(0.460, 2.40), earth::WHITE);
    slab(b, 0.018, p(0.840, 1.135), p(1.035, 2.40), earth::WHITE);
    slab(b, -0.045, p(0.480, 1.135), p(0.820, 2.40), earth::BODY);
    // granite, as the painter imagined it
    let mut dice = crate::rng::Rng::new(77);
    for _ in 0..420 {
        let c = p(dice.range(0.487, 0.813), dice.range(1.24, 2.39));
        let r = dice.range(0.0016, 0.0042);
        let hue = if dice.chance(0.5) { earth::BLACK } else { earth::ROSE };
        b.stripe(&[c, [c[0] + dice.range(-0.004, 0.004), c[1] + r]], r * 1.6, hue);
    }
    // the rolled-up mat over the niche
    b.ledge = -0.010;
    b.figure();
    (b.rise, b.round) = (0.026, 0.045);
    quad(b, p(0.480, 1.15), p(0.820, 1.24), earth::GREEN);
    for i in 0..9 {
        let u = 0.492 + 0.0385 * i as f32;
        b.stripe(&[p(u, 1.15), p(u, 1.24)], 0.007, if i % 2 == 0 { earth::YELLOW } else { earth::BLUE });
    }
    // two eyes look out, and the bolts are shut
    b.ledge = -0.044;
    for (u, look) in [(0.515, Look::Right), (0.665, Look::Left)] {
        let s = crate::signs::size("D4");
        sign(b, "D4", p(u, 1.36), 0.120 / s[0], look);
    }
    b.figure();
    (b.rise, b.round) = (0.006, 0.010);
    for v in [1.52, 2.12] {
        quad(b, p(0.555, v), p(0.745, v + 0.034), earth::BLACK);
        for u in [0.585, 0.695] {
            quad(b, p(u, v - 0.016), p(u + 0.022, v + 0.050), earth::YELLOW);
        }
    }
    let r = 0.034;
    crate::lost::write(b, "open", p(0.65, 1.86 - 0.5 * crate::lost::long("open", r)), [0.0, 1.0], r);
    // the lord at his table
    b.ledge = 0.027;
    let k = 0.00270;
    let foot = 0.915;
    b.figure();
    b.at(Place { at: p(0.36, foot - 142.0 * k), scale: k, flip: 92.0 }, |b| {
        chair(b);
        lord([Arm { elbow: [16.0, 50.0], wrist: [-4.0, 60.0], hand: Hand::Open }, Arm { elbow: [70.0, 58.0], wrist: [48.0, 42.0], hand: Hand::Fist }], true).draw(b);
    });
    b.figure();
    b.at(Place { at: p(0.785, foot), scale: k * 1.12, flip: 0.0 }, table);
    across(b, NAME, p(0.58, 0.400), p(0.94, 0.470), Look::Right);
    across(b, "X8-I9-O1:X1-W24-X1:Z2", p(0.66, 0.485), p(0.94, 0.535), Look::Right);
    // the lintels
    b.ledge = 0.032;
    across(b, "M23-X1:R4-X8-E15-D2:Z1-N26-I9-V30-X1:N16-R8-X8-I9-O1:X1-W24-X1:Z2", p(0.08, 0.245), p(1.22, 0.355), Look::Right);
    b.ledge = 0.023;
    across(b, "Q1:D4-V30:R11-R11-O49-X8-S34-R11-S40-F35-I9:D21", p(0.265, 0.990), p(1.035, 1.100), Look::Right);
    // jambs: a column of text over the lord himself, on both sides looking in
    for (outer, ledge, wide, top, k) in [(true, 0.032f32, 0.150f32, 0.40f32, 0.0018f32), (false, 0.019, 0.165, 1.150, 0.0019)] {
        for (side, look) in [(0, Look::Right), (1, Look::Left)] {
            let l = match (outer, side) {
                (true, 0) => 0.082,
                (true, _) => 1.068,
                (false, 0) => 0.280,
                _ => 0.855,
            };
            b.ledge = ledge;
            let text = match (outer, side) {
                (true, 0) => words::OFFERING,
                (true, _) => "M23-X1:R4-X8-E15-D2:Z1-N26-I9-V30-X1:N16-R8-F35-V30-N16:N16-S34-U28-S29",
                (false, 0) => "X8-I9-O1:X1-W24-X1:Z2-S34-R11-S40",
                _ => "I10-S42-I10:X1-M17-F35-I9:D21-S34",
            };
            let end = 2.40 - 210.0 * k - 0.035;
            let text = Text::new(text);
            let scale = (wide * 0.86 / 100.0).min((end - top) / text.long(Run::Down));
            let at = l + (wide - 100.0 * scale) * 0.5;
            text.cut(b, p(if look == Look::Right { at + 100.0 * scale } else { at }, top), scale, Run::Down, look);
            b.figure();
            let from = l + wide * 0.5 - if look == Look::Right { 66.0 } else { 58.0 } * k;
            b.at(Place { at: p(from, 2.372 - 180.0 * k), scale: k, flip: if look == Look::Right { 126.0 } else { 0.0 } }, |b| lord([pose::LOW, pose::DOWN], false).draw(b));
        }
    }
    // the roll round it and the hollow cornice, which leans out
    b.ledge = 0.030;
    b.figure();
    (b.rise, b.round) = (0.018, 0.016);
    b.band(&[p(0.030, 2.40), p(0.030, 0.185), p(1.270, 0.185), p(1.270, 2.40)], 0.036, earth::YELLOW);
    let mut wrap = |from: P, to: P| {
        let n = (((to[0] - from[0]).hypot(to[1] - from[1])) / 0.045) as usize;
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            let c = [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t];
            let d = 0.017;
            b.stripe(&[[c[0] - d, c[1] - d * 0.7], [c[0] + d, c[1] + d * 0.7]], 0.007, if i % 2 == 0 { earth::BLACK } else { earth::RED });
        }
    };
    wrap(p(0.030, 0.21), p(0.030, 2.40));
    wrap(p(1.270, 0.21), p(1.270, 2.40));
    wrap(p(0.05, 0.185), p(1.25, 0.185));
    let n = 29;
    for (j, (t, f, ledge)) in [(0.128, 0.166, 0.034), (0.092, 0.132, 0.040), (0.058, 0.096, 0.049), (0.026, 0.062, 0.060)].into_iter().enumerate() {
        b.ledge = ledge;
        b.figure();
        (b.rise, b.round) = (0.0016, 0.006);
        for i in 0..n {
            let edge = |v: f32, i: f32| {
                let half = 0.605 + 0.045 * ((0.166 - v) / 0.166).powi(2);
                p(0.65 + half * (2.0 * i / n as f32 - 1.0), v)
            };
            let i = i as f32;
            let hue = [earth::BLUE, earth::WHITE, earth::RED, earth::WHITE, earth::GREEN, earth::WHITE][i as usize % 6];
            b.shape(&[edge(t, i), edge(t, i + 1.0), edge(f, i + 1.0), edge(f, i)], if j == 3 && hue == earth::WHITE { earth::YELLOW } else { hue });
        }
    }
    b.figure();
    (b.rise, b.round) = (0.004, 0.006);
    quad(b, p(0.0, 0.0), p(1.30, 0.027), earth::YELLOW);
    b.ledge = 0.0;
    (b.rise, b.round) = old;
}

/// What somebody brings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gift {
    /// A tray with loaves held up, a goose hanging from the other hand.
    Bread,
    /// A tall basket on the head, lotus in the hand.
    Basket,
    /// The foreleg of an ox on both arms.
    Leg,
    /// A jar on the head and a bunch of papyrus.
    Jar,
}

/// Somebody who walks to the door; 126 units wide, like every [`Person`].
pub(crate) fn bearer(b: &mut Bas, gift: Gift) {
    let woman = Person {
        skin: earth::PALE,
        head: Head::Woman,
        crown: Crown::Bare,
        dress: Dress::Linen,
        arms: [Arm { elbow: [24.0, 54.0], wrist: [10.0, 68.0], hand: Hand::Fist }, Arm { elbow: [106.0, 8.0], wrist: [86.0, -20.0], hand: Hand::Open }],
        sits: false,
    };
    let lotus = "!1.6,2; G=1.6 M9 90 C8 70 6 50 -4 30; G=1.6 M10 90 C10 68 6 46 8 26; G=1.6 M11 90 C12 70 14 52 20 38; !2,3; B M-4 32 C-14 26 -14 16 -12 10 L-7 17 L-5 7 L-1 17 L4 11 C5 18 4 27 -4 32 Z; B M8 27 C-1 21 0 11 1 5 L6 12 L9 2 L12 12 L17 6 C18 13 16 22 8 27 Z; G M20 40 C15 35 16 27 21 22 C26 27 27 35 20 40 Z";
    match gift {
        Gift::Bread => {
            draw(
                b,
                "!2.2,4; E M91 96 C88 104 80 110 80 124 C80 138 88 146 95 146 C102 146 108 136 107 122 C106 110 98 104 96 96 L96 88 H91 Z; ~0.7 M84 116 C90 124 98 126 105 120; ~0.7 M82 126 C90 134 98 136 106 130; !1.6,2; E=3 M90 144 C86 152 86 158 89 162; O M87 160 C89 159 92 161 91 164 L86 171 L86 163 Z; R=1.4 M97 145 L99 154; R=1.4 M101 143 L105 151",
            );
            lord([Arm { elbow: [12.0, 40.0], wrist: [2.0, 10.0], hand: Hand::Open }, pose::DOWN], false).draw(b);
            draw(
                b,
                "!2.4,3; Y M-24 -16 H24 L18 -8 H-18 Z; ~0.6 M-20 -12 H20; !2.2,4; T M-20 -16 C-20 -26 -8 -26 -8 -16 Z; W M-8 -16 L-3 -36 L2 -16 Z; T M3 -16 C3 -26 15 -26 15 -16 Z; R@19,-20,3.6; !1.8,3; O M-14 -25 C-12 -33 -4 -34 -5 -27 Z; L=2 M-20 -28 C-10 -40 10 -42 22 -28",
            );
        }
        Gift::Basket => {
            draw(b, lotus);
            woman.draw(b);
            draw(
                b,
                "!2.6,5; Y M38 -44 H90 L78 -12 H50 Z; !1,1; ~0.7 M41 -37 H87; ~0.7 M44 -29 H84; ~0.7 M47 -21 H81; /R1.6 M40 -40.6 H88; /B1.6 M46 -24.8 H82; !2.2,3; T M42 -44 C42 -55 56 -55 56 -44 Z; G M56 -44 C54 -58 62 -64 66 -58 C70 -52 68 -46 66 -44 Z; T M68 -44 C68 -55 86 -55 86 -44 Z; R@61,-61,3.4; !1.4,2; ~0.6 M60 -46 V-57",
            );
            // the hand comes over the rim
            woman.arms[1].draw_hand(b, woman.skin);
        }
        Gift::Leg => {
            lord(pose::OFFER, false).draw(b);
            draw(
                b,
                "!3,6; O M-26 42 C-20 30 0 26 18 30 C28 32 34 38 32 44 C26 50 8 48 -6 48 L-26 48 Z; !2.6,4; R M-26 42 L-26 48 L-40 46 L-52 38 L-49 34 L-38 40 Z; K M-52 38 L-49 34 L-56 27 L-60 32 Z; W@30,40,3.6; ~0.7 M-12 40 C0 34 14 34 26 38; ~0.6 M-22 45 H4",
            );
            for a in &pose::OFFER {
                a.draw_hand(b, earth::BODY);
            }
        }
        Gift::Jar => {
            draw(
                b,
                "!1.6,2; G=2 M9 112 C8 80 0 50 -12 18; G=2 M10 112 C10 76 8 46 6 12; G=2 M11 112 C14 80 20 54 28 26; !2,3; L M-12 20 C-24 14 -26 4 -24 -2 C-14 -6 -4 -2 -2 4 C-2 12 -6 18 -12 20 Z; L M6 14 C-6 6 -6 -4 -4 -10 C4 -14 14 -12 18 -6 C18 2 14 10 6 14 Z; L M28 28 C20 20 22 10 26 6 C34 6 40 12 40 18 C38 24 34 28 28 28 Z; ~0.5 M-13 18 L-20 0; ~0.5 M-12 18 L-10 0; ~0.5 M6 12 L0 -8; ~0.5 M6 12 L12 -8; ~0.5 M28 26 L30 9; ~0.5 M29 26 L37 14",
            );
            woman.draw(b);
            draw(b, "!3,6; R M52 -12 C44 -22 46 -34 56 -38 L55 -46 H75 L74 -38 C84 -34 86 -22 78 -12 Z; !1.2,2; B=3 M56 -41 H74; Y=1.4 M49 -26 H81; Y=1.4 M50 -21 H80; W M54 -52 H76 V-46 H54 Z");
            woman.arms[1].draw_hand(b, woman.skin);
        }
    }
}

/// A boat of papyrus or cedar with its crew, 260 units long, the water line at y 120; it goes to the
/// left. With the wind of the north it goes up the river under sail, down again it is rowed.
pub(crate) fn boat(b: &mut Bas, sail: bool) {
    let man = |b: &mut Bas, x: f32, k: f32, foot: f32, p: Person| {
        let at = b.place();
        let scale = at.scale * k;
        let spot = at.on([if at.flip > 0.0 { x + 126.0 * k } else { x }, foot - if p.sits { 142.0 } else { 180.0 } * k]);
        b.at(Place { at: spot, scale, flip: if at.flip > 0.0 { 126.0 } else { 0.0 } }, |b| p.draw(b));
    };
    let fist = |e: P, w: P| Arm { elbow: e, wrist: w, hand: Hand::Fist };
    if sail {
        draw(b, "!2,3; T=4 M118 104 L112 -78; T=4 M128 104 L114 -78; !2.4,8; W M56 -72 H176 L164 46 H66 Z; !1.8,2; R=3.6 M50 -73 H182; R=3.2 M60 47 H170");
        for i in 1..9 {
            let t = i as f32 / 9.0;
            draw(b, &format!("~0.7 M{} -70 L{} 45", 56.0 + 120.0 * t, 66.0 + 98.0 * t));
        }
        for i in 1..6 {
            let t = i as f32 / 6.0;
            draw(b, &format!("~0.6 M{} {} H{}", 56.0 + 10.0 * t, -72.0 + 118.0 * t, 176.0 - 12.0 * t));
        }
        draw(b, "/N0.9 M112 -78 L24 92; /N0.9 M114 -78 L236 86; /N0.9 M182 -73 L222 60; /N0.9 M170 47 L214 66");
    } else {
        // a cabin of mats under a light roof
        draw(
            b,
            "!2,3; W M112 52 H164 V104 H112 Z; !1.2,1; R=2 M112 62 H164; B=2 M112 72 H164; G=2 M112 82 H164; R=2 M112 92 H164; Y=2 M125 52 V104; Y=2 M138 52 V104; Y=2 M151 52 V104; !2.2,3; Y M104 44 C120 38 156 38 172 44 V51 H104 Z; Y=3 M106 50 V104; Y=3 M170 50 V104",
        );
    }
    let row = [fist([12.0, 52.0], [-8.0, 62.0]), fist([54.0, 58.0], [10.0, 44.0])];
    if sail {
        man(b, 66.0, 0.40, 105.0, Person { arms: [pose::STAFF, pose::DOWN], ..lord(pose::GREET, false) });
        man(b, 176.0, 0.29, 103.0, lord(pose::GREET, false));
        draw(b, "!1.6,2; Y=2 M65.4 52 V106");
    } else {
        for i in 0..3 {
            man(b, 34.0 + 25.0 * i as f32, 0.29, 104.0, lord(row, false));
        }
        man(b, 172.0, 0.29, 104.0, lord(row, false));
    }
    man(b, 206.0, 0.31, 100.0, lord([fist([14.0, 44.0], [2.0, 30.0]), fist([60.0, 56.0], [16.0, 50.0])], false));
    // the hull, bound with ropes
    draw(
        b,
        "!3.4,8; L M2 66 C0 58 10 54 16 60 C16 82 30 98 66 104 C104 109 160 109 196 104 C230 98 244 80 242 54 C240 44 250 38 258 46 C254 56 258 66 256 80 C252 112 210 128 130 128 C56 128 12 112 2 66 Z; !1.4,2; Y=2.6 M4 70 C16 104 60 114 130 115 C204 114 244 104 254 72",
    );
    for i in 0..15 {
        let t = i as f32 / 14.0;
        let x = 24.0 + 212.0 * t;
        let d = ((t - 0.5) * 2.0).abs().powf(2.4);
        draw(b, &format!("Y=2 M{} {} L{} {}", x, 106.0 - 14.0 * d, x + 3.0 * (0.5 - t), 126.0 - 20.0 * d));
    }
    draw(b, "!2,3; B M0 66 C-2 56 4 46 12 46 L18 62 L14 70 Z; B M242 52 C238 42 246 32 260 40 L257 54 Z");
    // oars
    draw(b, "!1.6,2; T=2 M208 68 L250 132; T M246 124 L252 120 L262 138 L254 142 Z");
    if !sail {
        for x in [34.0, 59.0, 84.0, 172.0] {
            draw(b, &format!("T=1.8 M{} 80 L{} 126; T M{} 122 L{} 124 L{} 140 L{} 138 Z", x + 4.0, x - 9.0, x - 11.6, x - 6.6, x - 11.0, x - 17.0));
        }
    }
}

/// The river with fish and lotus, from `at`, `wide` by `high` metres.
pub(crate) fn river(b: &mut Bas, [x, y]: P, wide: f32, high: f32, seed: u64) {
    let old = (b.rise, b.round);
    b.figure();
    (b.rise, b.round) = (0.0010, 0.004);
    quad(b, [x, y], [x + wide, y + high], earth::SKY);
    let rows = (high / 0.021) as usize;
    for i in 0..rows {
        let v = y + high * (i as f32 + 0.5) / rows as f32;
        let n = (wide / 0.013) as usize;
        let pts: Vec<P> = (0..=n).map(|j| [x + wide * j as f32 / n as f32, v + if j % 2 == 0 { 0.0042 } else { -0.0042 }]).collect();
        b.stripe(&pts, 0.0024, earth::BLUE);
    }
    let mut dice = crate::rng::Rng::new(seed);
    let n = (wide / 0.21) as usize;
    for i in 0..n {
        let flip = if dice.chance(0.4) { 100.0 } else { 0.0 };
        let at = [x + wide * (i as f32 + 0.12) / n as f32, y + high * dice.range(0.30, 0.62)];
        b.figure();
        b.at(Place { at, scale: 0.00135, flip }, |b| {
            draw(
                b,
                ["!2,5; E M4 26 C16 4 52 2 74 20 L94 6 C90 20 90 32 96 46 L74 32 C52 50 18 48 4 26 Z; !1.6,2; R M26 8 C34 -6 54 -6 64 8 L60 11 C48 5 38 6 28 11 Z; R M40 44 L54 56 L56 42 Z; ~0.8 M24 14 C28 22 28 30 24 38; K@15,22,2.2; ~0.6 M34 18 L70 24; ~0.6 M34 28 L70 27", "!2,4; O M2 24 C20 14 60 12 82 22 L98 12 L93 25 L98 38 L82 28 C60 36 20 36 2 24 Z; !1.4,2; B M36 15 L48 4 L60 14 Z; K@13,22,1.8; ~0.6 M22 18 C24 22 24 27 22 31; ~0.6 M30 24 H78"][i % 2],
            );
        });
    }
    (b.rise, b.round) = old;
}

/// A thicket of papyrus, 100 units wide and 200 high, a duck over it.
fn thicket(b: &mut Bas) {
    for (i, (x, top)) in [(14.0, 58.0), (30.0, 34.0), (46.0, 64.0), (60.0, 26.0), (76.0, 52.0), (90.0, 76.0)].into_iter().enumerate() {
        let c = x + 3.0 * (i as f32 - 2.5);
        draw(b, &format!("!2,2; G=3 M{x} 200 L{c} {top}"));
        draw(
            b,
            &format!(
                "!2.2,4; L M{c} {} C{} {} {} {} {} {} C{} {} {} {} {} {} C{} {} {} {} {c} {} Z; ~0.6 M{c} {top} L{} {}; ~0.6 M{c} {top} L{c} {}; ~0.6 M{c} {top} L{} {}; !1.4,2; Y M{} {} H{} V{} H{} Z",
                top + 2.0,
                c - 12.0,
                top - 6.0,
                c - 15.0,
                top - 14.0,
                c - 15.0,
                top - 20.0,
                c - 8.0,
                top - 26.0,
                c + 8.0,
                top - 26.0,
                c + 15.0,
                top - 20.0,
                c + 15.0,
                top - 14.0,
                c + 12.0,
                top - 6.0,
                top + 2.0,
                c - 9.0,
                top - 20.0,
                top - 23.0,
                c + 9.0,
                top - 20.0,
                c - 3.0,
                top - 1.0,
                c + 3.0,
                top + 3.0,
                c - 3.0
            ),
        );
    }
}

/// A duck on the wing, 100 units long, to the left.
const DUCK: &str = "!2,4; W M8 30 C4 28 4 23 9 22 C14 20 18 23 20 27 C34 30 50 28 62 32 L88 28 L92 34 L84 38 C64 46 36 44 22 36 C16 34 12 33 8 30 Z; !2.2,4; B M34 32 C36 12 52 0 78 -8 C76 6 66 24 54 34 Z; E M38 38 C48 46 60 58 80 64 C78 52 70 42 58 36 Z; !1.2,1.4; Y M8 24 L-3 27 L7 29.6 Z; K@11.6,25,1.2; ~0.6 M44 28 C48 16 58 6 72 -2; ~0.6 M50 30 C56 20 62 12 73 4; ~0.6 M52 40 C60 46 68 52 77 58; R=1.4 M82 36 L92 40";

/// The west wall, 4.2 m wide and 3.2 m high: the false door in the middle, 1.3 m by 2.4 m, which can
/// sink into the floor by itself, for nothing on the wall crosses its outline. To its left and right
/// bread, meat and flowers are brought to it, and under them the lord goes down the river and comes
/// home.
pub fn west() -> Bas {
    let mut b = Bas::new([4.2, 3.2]);
    crest(&mut b, [0.0, 0.03], 4.2, 0.23);
    ladder(&mut b, [0.0, 0.29], [4.2, 0.29], 0.042);
    sky(&mut b, [1.46, 0.345], 1.28, 0.055);
    winged_sun(&mut b, [2.1, 0.575], 0.585);
    for (l, look) in [(0.0f32, Look::Right), (2.80, Look::Left)] {
        let r = l + 1.40;
        // look right: everything on the left goes to the right, to the door
        let right = look == Look::Right;
        let flip = if right { 126.0 } else { 0.0 };
        for x in [l + 0.042, r] {
            ladder(&mut b, [x, 0.332], [x, 2.74], 0.042);
        }
        for y in [1.61, 2.74] {
            ladder(&mut b, [l, y], [r, y], 0.042);
        }
        let k = 0.0046;
        let foot = 1.605;
        for (i, gift) in if right { [Gift::Bread, Gift::Basket] } else { [Gift::Leg, Gift::Jar] }.into_iter().enumerate() {
            // the first is the one next to the door
            let from = if right { r - 0.042 - 0.69 - 0.555 * i as f32 } else { l + 0.042 + if i == 0 { 0.285 } else { 0.82 } };
            b.figure();
            b.at(Place { at: [from, foot - 180.0 * k], scale: k, flip }, |b| bearer(b, gift));
        }
        let texts: &[&str] =
            if right { &["X8-I9-O1:X1-W24-X1", "V30-X1:N16-R8-F35", "S34-R11-S40-N5", "D28-Z1-G39-Z1-V6-S34"] } else { &["X8-I9-F12-F31-V30", "D28-Z1-W14-Z2-R4", "F35-V30-N16:N16-X8", "I10-S42-I10:X1-M17", "S34-U28-S29-N5", "I10:X1:N16-X8-S34"] };
        columns(&mut b, [if right { l + 0.555 } else { l + 0.10 }, 0.36], 0.100, 0.345, texts, look);
        // the river
        let (from, wide) = (l + 0.042, 1.316);
        river(&mut b, [from, 2.50], wide, 0.235, if right { 5 } else { 9 });
        let k = 0.00405;
        b.figure();
        b.at(Place { at: [if right { from + 0.20 } else { from + 0.05 }, 2.52 - 122.0 * k], scale: k, flip: if right { 262.0 } else { 0.0 } }, |b| boat(b, !right));
        if right {
            b.figure();
            b.at(Place { at: [from + 0.012, 1.98], scale: 0.0026, flip: 0.0 }, thicket);
            for (x, y, s) in [(0.30, 1.72, 0.0017), (0.52, 1.80, 0.0015), (0.70, 1.70, 0.0016)] {
                b.figure();
                b.at(Place { at: [from + x, y], scale: s, flip: 90.0 }, |b| draw(b, DUCK));
            }
            columns(&mut b, [r - 0.042 - 0.315, 1.675], 0.100, 0.36, &["N1:X1-N14-V30-N26:O49", "X8-S34-R11-S40", "F35-I9:D21-N5-I10:X1:N16"], look);
        } else {
            columns(&mut b, [l + 0.057, 1.675], 0.100, 0.36, &["P1-M17-N35:N35-O49", "M18-G17-O1:Z1-F35"], look);
            for (x, y, s) in [(0.96, 1.73, 0.0016), (1.12, 1.84, 0.0014)] {
                b.figure();
                b.at(Place { at: [from + x, y], scale: s, flip: 0.0 }, |b| draw(b, DUCK));
            }
        }
        dado(&mut b, [l, 2.795], 1.40, 0.395);
    }
    false_door(&mut b, [1.45, 0.80]);
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bas::Wall;

    #[test]
    fn the_false_door_is_a_deep_niche_in_a_flat_wall() {
        let wall = Wall { age: 0.0, ..Wall::default() };
        let page = west().carve(&wall, 0.01);
        assert_eq!(page.size, [420, 320]);
        assert!(page.dots.iter().all(|d| d.height.is_finite()));
        // row 0 is the foot of the wall
        let at = |x: f32, y: f32| page.dots[((3.2 - y) * 100.0) as usize * 420 + (x * 100.0) as usize].height;
        assert!(at(2.1, 2.35) < -0.02, "the niche is deep: {}", at(2.1, 2.35));
        assert!(at(2.1, 0.90) > 0.01, "the cornice stands out: {}", at(2.1, 0.90));
        // beside the door the wall is flat, so the door can sink past it
        let ground = at(1.425, 2.0);
        assert!((90..318).all(|y| (at(1.425, y as f32 / 100.0) - ground).abs() < 0.004));
    }
}
