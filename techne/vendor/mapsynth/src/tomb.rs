// SPDX-License-Identifier: MPL-2.0
//! Figures of an Egyptian tomb and the walls they stand on.
//!
//! People are drawn after the old canon: eighteen squares from the soles to the hairline, the face,
//! legs and feet from the side, the eye and the shoulders from the front. Ten units are a square,
//! the hairline is at y 0 and the soles at y 180, and everybody looks to the left.
use crate::bas::{Bas, Place, earth};
use crate::signs::{Look, Run, Text, draw, sign};
use crate::sketch::{P, path};

type V = [f32; 3];

/// Whose head it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    /// A man with a short wig.
    Man,
    /// A woman or goddess with long hair and a band round it.
    Woman,
    /// The striped cloth of a king, with the cobra.
    King,
    /// The black dog of the necropolis.
    Jackal,
    /// The falcon of the sky.
    Falcon,
    /// The scribe of the gods.
    Ibis,
    /// The lord of the west, in his tall white crown between two feathers.
    Osiris,
    /// Nobody known: a long smooth skull and one great slanting eye.
    Stranger,
}

/// What is worn on the head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crown {
    /// Nothing.
    Bare,
    /// The sun with a cobra round it.
    Sun,
    /// The red and white crowns, one in the other.
    Double,
    /// Two horns with the sun between them.
    Horns,
    /// The throne: Isis.
    Throne,
    /// The tall feather: Maat.
    Feather,
}

/// Clothes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dress {
    /// A pleated kilt with a belt and a hanging front.
    Kilt,
    /// A tight dress to the ankles with straps, plain.
    Linen,
    /// The same covered with a net of beads.
    Net,
    /// The wrappings of a mummy.
    Wrapped,
}

/// What a hand does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    /// Closed round a staff or a handle.
    Fist,
    /// Flat, palm to whatever is before it.
    Open,
}

/// One arm: where its elbow and wrist are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arm {
    /// The elbow.
    pub elbow: P,
    /// The wrist.
    pub wrist: P,
    /// What the hand does.
    pub hand: Hand,
}

/// Somebody.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Person {
    /// Colour of the skin.
    pub skin: V,
    /// Whose head.
    pub head: Head,
    /// What is on it.
    pub crown: Crown,
    /// Clothes.
    pub dress: Dress,
    /// The arm on the side they look to, and the other one.
    pub arms: [Arm; 2],
    /// Sits on a throne; the soles are then at y 142.
    pub sits: bool,
}

/// A staff held out in front, a flail on the shoulder and the like come from [`draw`]; these are
/// the arms that go with them.
pub mod pose {
    use super::{Arm, Hand};
    /// Holds a tall staff in front.
    pub const STAFF: Arm = Arm { elbow: [16.0, 52.0], wrist: [-2.0, 44.0], hand: Hand::Fist };
    /// Hangs down and holds something by a loop.
    pub const DOWN: Arm = Arm { elbow: [96.0, 56.0], wrist: [93.0, 84.0], hand: Hand::Fist };
    /// Hangs down in front.
    pub const LOW: Arm = Arm { elbow: [28.0, 55.0], wrist: [22.0, 82.0], hand: Hand::Fist };
    /// Raised to greet a god.
    pub const GREET: [Arm; 2] = [Arm { elbow: [16.0, 42.0], wrist: [2.0, 16.0], hand: Hand::Open }, Arm { elbow: [64.0, 52.0], wrist: [18.0, 22.0], hand: Hand::Open }];
    /// Holds something out on both hands.
    pub const OFFER: [Arm; 2] = [Arm { elbow: [22.0, 50.0], wrist: [-4.0, 40.0], hand: Hand::Open }, Arm { elbow: [66.0, 60.0], wrist: [14.0, 50.0], hand: Hand::Open }];
    /// Laid on the shoulder of whoever stands in front.
    pub const GUIDE: Arm = Arm { elbow: [15.0, 49.0], wrist: [-7.0, 42.0], hand: Hand::Open };
}

const SHOULDERS: [P; 2] = [[34.0, 27.0], [87.0, 27.0]];

fn mix(a: P, b: P, t: f32) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
fn toward(a: P, b: P) -> P {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]).max(1e-6);
    [d[0] / l, d[1] / l]
}
/// A path drawn along x, put at `at` and turned towards `u`; `side` -1 turns it over.
fn turned(d: &str, at: P, u: P, side: f32) -> Vec<P> {
    path(d).into_iter().map(|p| [at[0] + u[0] * p[0] - u[1] * p[1] * side, at[1] + u[1] * p[0] + u[0] * p[1] * side]).collect()
}
fn swell(b: &mut Bas, high: f32, round: f32) {
    // small people are cut lower
    b.rise = high * 0.001 * (b.place().scale / 0.005).min(1.0);
    b.round = round * b.place().scale;
}
/// An outline round a line of points, each with its own half width.
fn limb(pts: &[(P, f32)]) -> Vec<P> {
    let n = pts.len();
    let mut left = Vec::new();
    let mut right = Vec::new();
    for i in 0..n {
        let u = toward(pts[i.saturating_sub(1)].0, pts[(i + 1).min(n - 1)].0);
        let (p, r) = pts[i];
        left.push([p[0] - u[1] * r, p[1] + u[0] * r]);
        right.push([p[0] + u[1] * r, p[1] - u[0] * r]);
    }
    right.reverse();
    left.extend(right);
    left
}

impl Arm {
    /// The hand alone, to lay it over what it holds.
    pub(crate) fn draw_hand(&self, b: &mut Bas, skin: V) {
        let (w, v) = (self.wrist, toward(self.elbow, self.wrist));
        swell(b, 3.8, 6.0);
        // the hand
        let side = if v[0] < 0.0 { 1.0 } else { -1.0 };
        let part = |b: &mut Bas, d: &str| b.shape(&turned(d, w, v, side), skin);
        let cut = |b: &mut Bas, d: &str| b.score(&turned(d, w, v, side), 0.5, 0.0009);
        match self.hand {
            Hand::Open => {
                part(b, "M-1 -2.8 C3 -4 7 -4.2 10 -3.8 L20.5 -3.4 C22 -3 22 -1.8 20.5 -1.6 L21.6 -1.4 C23 -1 23 0.4 21.6 0.6 L20.6 0.8 C22 1.2 22 2.4 20.4 2.6 L17.5 2.9 C18.6 3.4 18.4 4.6 17 4.7 L9 4.8 C5 4.6 2 3.6 -1 2.9 Z");
                part(b, "M2 1.6 C4 5 8 8.6 12.6 9.6 C14.4 9.8 14.6 8.2 13.2 7.6 C10 6.2 8 3.6 6.6 1 Z");
                for y in [-1.5, 0.7, 2.7] {
                    cut(b, &format!("M10 {y} L20 {y}"));
                }
            }
            Hand::Fist => {
                part(b, "M-1 -2.9 C2 -4.6 7 -5 9.4 -3.6 C11 -2 11.2 2 10 4 C8 5.8 3 5.4 -1 2.9 Z");
                for y in [-2.0, 0.2, 2.3] {
                    cut(b, &format!("M4.4 {y} L10.4 {}", y * 1.05));
                }
                part(b, "M1 2.2 C3.4 4.6 7 5.6 9.6 4.8 C10.8 4.2 10.4 2.8 9 2.8 C6.4 2.8 4 1.8 2.6 0.4 Z");
            }
        }
    }

    fn draw(&self, b: &mut Bas, from: P, skin: V, sleeve: Option<V>) {
        let (e, w) = (self.elbow, self.wrist);
        let u = toward(from, e);
        // round the elbow in a short bend
        let mut pts: Vec<(P, f32)> = vec![([from[0] - u[0] * 4.0, from[1] - u[1] * 4.0], 4.4), (from, 6.2)];
        for (t, r) in [(0.18, 6.1), (0.36, 5.7), (0.55, 5.2), (0.75, 4.6), (0.90, 4.4)] {
            pts.push((mix(from, e, t), r));
        }
        let (a, c) = (mix(from, e, 0.93), mix(e, w, 0.07));
        pts.push(([(a[0] + c[0] + e[0]) / 3.0, (a[1] + c[1] + e[1]) / 3.0], 4.5));
        for (t, r) in [(0.10, 4.6), (0.25, 4.9), (0.45, 4.5), (0.65, 3.8), (0.85, 3.1), (1.0, 2.9)] {
            pts.push((mix(e, w, t), r));
        }
        let v = toward(e, w);
        swell(b, 3.8, 6.0);
        b.shape(&limb(&pts), sleeve.unwrap_or(skin));
        self.draw_hand(b, skin);
        if sleeve.is_some() {
            return;
        }
        // bracelets
        swell(b, 1.2, 1.4);
        for (p, u, r, hue) in [(mix(e, w, 0.86), v, 3.7, earth::BLUE), (mix(e, w, 0.79), v, 3.9, earth::YELLOW), (mix(e, w, 0.93), v, 3.6, earth::YELLOW), (mix(from, e, 0.52), u, 5.9, earth::YELLOW), (mix(from, e, 0.58), u, 5.7, earth::GREEN)] {
            b.band(&[[p[0] - u[1] * r, p[1] + u[0] * r], [p[0] + u[1] * r, p[1] - u[0] * r]], 1.9, hue);
        }
    }
}

impl Person {
    /// Draws them; put them on the wall with [`Bas::at`].
    pub fn draw(&self, b: &mut Bas) {
        let old = (b.rise, b.round);
        let sleeve = (self.dress == Dress::Wrapped).then_some(earth::WHITE);
        if sleeve.is_none() {
            self.arms[1].draw(b, SHOULDERS[1], self.skin, sleeve);
        }
        self.legs(b);
        self.trunk(b);
        if sleeve.is_some() {
            self.arms[1].draw(b, SHOULDERS[1], self.skin, sleeve);
            self.arms[0].draw(b, SHOULDERS[0], self.skin, sleeve);
            self.collar(b);
        } else {
            self.collar(b);
            self.arms[0].draw(b, SHOULDERS[0], self.skin, sleeve);
        }
        self.head(b);
        self.crown(b);
        (b.rise, b.round) = old;
    }

    fn legs(&self, b: &mut Bas) {
        let skin = self.skin;
        swell(b, 5.0, 10.0);
        if self.dress == Dress::Wrapped {
            return;
        }
        if self.sits {
            b.body("M30 124 C30 130 29 133 28 135 C22 137 13 138 9 140 L8 142 H38 C40 139 40 136 39 130 L40 110 H30 Z", skin);
            b.body("M22 124 C22 130 21 133 20 135 C14 137 5 138 1 140 L0 142 H30 C32 139 32 136 31 130 L34 104 H20 Z", skin);
            if self.dress == Dress::Kilt {
                b.body("M22 84 C16 84 13 90 14 98 C15 106 19 114 21 126 L32 128 C35 118 38 108 40 100 Z", skin);
                draw(b, "~0.7 M18 92 C22 89 26 91 26 96; ~0.6 M28 100 C28 110 27 118 26 126");
            }
            self.toes(b, &[[8.0, 142.0], [0.0, 142.0]]);
            return;
        }
        if self.dress == Dress::Kilt {
            // the far leg steps forward
            b.body(
                "M46 90 C42 104 38 113 37 121 C35.6 126 35 132 34.6 138 C34 150 36 160 37 168 L35 171.6 C30 173.6 22 175.4 17.6 177.6 L16.4 180 H45.6 C48 177 47 172 45.4 168 C48 156 50 146 49.6 136 C49 130 50 126 51.6 122 C56 112 62 100 66 90 Z",
                skin,
            );
            b.body(
                "M58 90 C59 104 60 113 60.4 121 C59.6 126 60 132 61 138 C62 150 66 160 68 168 L65 171.6 C60 173.6 52 175.4 47.6 177.6 L46.4 180 H76.6 C79.6 177 79 172 76.6 168 C80 156 82 146 81 136 C80 130 78.6 126 78.4 122 C81 112 81 100 79 90 Z",
                skin,
            );
            draw(
                b,
                "~0.8 M39 122 C42 118 47 119 48 123; ~0.6 M40 127 C43 130 46 129 48 126; ~0.8 M63 122 C66 118 72 119 74 123; ~0.6 M64 127 C67 130 71 129 74 126; ~0.6 M42 134 C43 146 42 156 41 166; ~0.6 M70 134 C72 146 73 156 72.6 166; ~0.6 M42.4 170 C44 171 44 173 42.6 174; ~0.6 M73.4 170 C75.4 171 75.4 173 74 174",
            );
        } else {
            b.body("M50 164 L49.6 171.6 C44 173.6 37 175.4 32.6 177.6 L31.4 180 H60 L60 164 Z", skin);
            b.body("M60 164 L61 171.6 C55 173.6 48 175.4 43.6 177.6 L42.4 180 H71.6 C73.6 177 73 172 71 164 Z", skin);
        }
        let feet: [P; 2] = if self.dress == Dress::Kilt { [[16.4, 180.0], [46.4, 180.0]] } else { [[31.4, 180.0], [42.4, 180.0]] };
        self.toes(b, &feet);
        if self.dress == Dress::Kilt {
            swell(b, 1.0, 1.2);
            for x in [[36.4, 46.0], [67.4, 77.0]] {
                draw(b, &format!("Y=2 M{} 165 L{} 165; B=1.6 M{} 162.4 L{} 162.4", x[0], x[1], x[0] - 0.4, x[1] + 0.6));
            }
        }
    }

    /// The great toe with its nail, seen from the inside on both feet as in the oldest tombs.
    fn toes(&self, b: &mut Bas, feet: &[P]) {
        for f in feet {
            let (x, y) = (f[0], f[1]);
            draw(b, &format!("~0.6 M{} {} C{} {} {} {} {} {}; /W0.8 M{} {} L{} {}", x + 7.0, y - 4.4, x + 6.0, y - 3.0, x + 6.0, y - 1.6, x + 7.4, y - 0.4, x + 1.4, y - 2.1, x + 3.2, y - 2.8));
        }
    }

    fn trunk(&self, b: &mut Bas) {
        let skin = self.skin;
        match self.dress {
            Dress::Wrapped => {
                swell(b, 6.4, 18.0);
                if self.sits {
                    b.body("M50 19 C40 21 34 24 32 31 C32 42 40 56 44 70 C40 76 30 80 20 83 C14 86 13 92 15 100 C18 112 20 124 19 134 C13 136 4 138 1 140 L0 142 H36 C38 130 40 118 42 108 L78 104 C84 96 84 84 81 72 C86 56 90 42 89 31 C86 23 78 20 70 19 Z", earth::WHITE);
                    draw(
                        b,
                        "~0.7 M40 48 C54 54 70 54 85 47; ~0.7 M43 62 C56 68 70 68 83 60; ~0.7 M45 76 C58 82 72 82 82 74; ~0.7 M30 82 C34 90 38 98 41 106; ~0.7 M17 108 C24 111 32 111 40 109; ~0.7 M20 120 C26 123 32 123 38 121; ~0.7 M20 131 C26 134 32 134 37 132",
                    );
                } else {
                    b.body(
                        "M50 19 C40 21 34 24 32 31 C32 46 42 62 45 78 C44 100 48 124 49 146 C49 158 49 166 48 171 C42 173 34 175 30 177.6 L29 180 H70 C73 176 73 170 72 164 C78 140 84 110 82 84 C84 64 90 46 89 31 C86 23 78 20 70 19 Z",
                        earth::WHITE,
                    );
                    draw(b, "~0.7 M41 60 C54 66 70 66 85 58; ~0.7 M45 80 C56 86 70 86 82 78; ~0.7 M46 100 C56 106 70 106 82 98; ~0.7 M48 120 C58 126 68 126 79 118; ~0.7 M49 140 C58 146 66 146 75 138; ~0.7 M49 158 C58 163 66 163 72 157");
                }
                swell(b, 1.0, 1.2);
                draw(b, if self.sits { "R=2.2 M44 72 C56 77 70 77 82 71; R=1.6 M66 74 L64 104" } else { "R=2.2 M44.6 84 C56 90 70 90 82.4 83; R=1.8 M60 88 L58 140; R=1.8 M66 88 L65 136" });
            }
            Dress::Kilt => {
                swell(b, 6.0, 17.0);
                b.body("M55 18 C48 21 40 20.6 34 22 C29 24 29 30 32 34 C37 39 41 43 42.4 48 C45 56 47.4 64 47.6 74 L46 92 H79 L75.6 74 C76 62 79 50 88 35 C92 30 92 24 87 22 C81 20.6 75 21 71 18 Z", skin);
                draw(b, "~0.7 M40 37 C46 42 54 42 60 38; ~0.6 M55 66 C56 67.4 56 69 55 70; ~0.6 M58 44 C57 52 56 58 56 64; R@43.6,41.6,1.4");
                swell(b, 3.0, 9.0);
                if self.sits {
                    b.body("M47 70 H77 C82 78 83 90 82 104 H44 C40 98 34 96 28 100 L16 97 C14 90 17 84 23 83 C34 82 44 80 47 70 Z", earth::WHITE);
                    for i in 0..14 {
                        let t = i as f32 / 13.0;
                        b.score(&path(&format!("M{} 73 C{} 82 {} 88 {} {}", 50.0 + 25.0 * t, 46.0 + 32.0 * t, 34.0 + 46.0 * t, 20.0 + 60.0 * t, 98.0 + 5.0 * t)), 0.6, 0.0008);
                    }
                } else {
                    b.body("M47 70 H76 C80 82 83 98 83.6 114 L60 117 L34 111 C38 98 44 84 47 70 Z", earth::WHITE);
                    for i in 0..19 {
                        let t = i as f32 / 18.0;
                        b.score(&path(&format!("M{} 73 C{} 88 {} 100 {} {}", 48.5 + 26.0 * t, 45.0 + 34.0 * t, 40.0 + 42.0 * t, 36.5 + 45.0 * t, 110.0 + 5.4 * t - 3.0 * t * t)), 0.55, 0.0008);
                    }
                    // the stiff front and the hanging tail of a bull
                    swell(b, 1.8, 3.0);
                    b.body("M53 74 H63 L68 117 L50 118 Z", earth::YELLOW);
                    draw(b, "!0.8,0.8; B=1.5 M53.4 80 H63.6; R=1.5 M53 85 H64.2; G=1.5 M52.6 90 H64.8; B=1.5 M52.2 95 H65.4; R=1.5 M51.8 100 H66; G=1.5 M51.4 105 H66.6; B=1.5 M51 110 H67.2; R=1.5 M50.6 115 H67.8");
                }
                swell(b, 1.6, 2.0);
                draw(b, "Y=5 M46.6 72 H76.8; B=1 M47 72 H76.4; !0.8,1; R@52,72,1.3; R@60,72,1.3; R@68,72,1.3");
            }
            Dress::Linen | Dress::Net => {
                let cloth = if self.dress == Dress::Linen { earth::WHITE } else { earth::RED };
                swell(b, 6.0, 17.0);
                b.body("M55 18 C48 21 41 20.8 36 22.4 C32 24 32 29 35 33 C39 37 41 40 42 45 C44 52 48 60 49 68 L76 68 C76 58 78 46 86 34 C89 30 89 24 85 22 C80 20.8 75 21 71 18 Z", skin);
                b.body("M41 38 C36.6 41 36.2 45 40.6 47.6 L48 50 L52 40 Z", skin);
                // where the dress ends in front and behind, by height
                let (front, back): (Vec<P>, Vec<P>) = if self.sits {
                    (path("M41.6 46 C44 54 47 62 47 70 C46 78 38 81 26 82.6 C16 84 13 90 14 98 C16 108 20 118 20.4 131"), path("M80 46 C77 54 75.6 62 77 70 C81 80 83 92 82 104 C70 106 54 104 44 105 C40 112 38 122 37 131"))
                } else {
                    (path("M41.6 46 C44 54 47.6 62 47.6 70 C46 84 44 96 45 108 C46 126 49 146 48.6 167"), path("M80 46 C77 54 75.6 62 77 70 C82 84 83.6 96 82 110 C79 130 74 148 73 167"))
                };
                let mut all = front.clone();
                all.extend(back.iter().rev());
                b.shape(&all, cloth);
                let n = 60;
                let (f, k) = (crate::sketch::even(&front, n), crate::sketch::even(&back, n));
                let on = |u: f32, v: f32| {
                    let v = v.clamp(0.0, 0.999) * (n - 1) as f32;
                    let i = v as usize;
                    mix(mix(f[i], f[i + 1], v - i as f32), mix(k[i], k[i + 1], v - i as f32), u)
                };
                if self.dress == Dress::Net {
                    // beads on threads
                    swell(b, 0.7, 0.8);
                    let (across, down) = (6, 26);
                    for j in 1..down {
                        for i in 0..across {
                            let shift = if j % 2 == 0 { 0.0 } else { 0.5 };
                            for s in [-0.5, 0.5] {
                                let a = [(i as f32 + shift) / across as f32, j as f32 / down as f32];
                                let z = [a[0] + s / across as f32, a[1] + 1.0 / down as f32];
                                if a[0] > 0.02 && z[0] > 0.02 && z[0] < 0.98 && z[1] < 0.97 {
                                    let hue = [earth::BLUE, earth::GREEN, earth::BLUE, earth::YELLOW][(j % 4) as usize];
                                    b.band(&[on(a[0], a[1]), on(z[0], z[1])], 1.1, hue);
                                }
                            }
                        }
                    }
                } else {
                    for u in [0.22, 0.42, 0.62, 0.80] {
                        let pts: Vec<P> = (8..58).map(|i| on(u + 0.05 * (1.0 - i as f32 / 58.0), i as f32 / 59.0)).collect();
                        b.score(&pts, 0.6, 0.0007);
                    }
                }
                swell(b, 1.0, 1.4);
                for (v, hue) in [(0.012, earth::YELLOW), (0.040, earth::BLUE), (0.955, earth::BLUE), (0.982, earth::YELLOW)] {
                    b.band(&[on(0.01, v), on(0.99, v)], 2.4, hue);
                }
                // one strap over the breast
                draw(b, "W=4.2 M44 47 L52 22; W=4.2 M75 47 L72 22");
                if !self.sits {
                    draw(b, "!1.2,1.6; R=3 M47.6 71 H77; R=2.4 M56 72 L52 116; R=2.4 M60 72 L58 112");
                }
            }
        }
    }

    /// The broad collar: rows of beads round the neck.
    fn collar(&self, b: &mut Bas) {
        let c = [63.0, 13.0];
        swell(b, 1.4, 2.4);
        let row = |r: f32, k: f32| -> Vec<P> {
            (0..=30)
                .map(|i| {
                    let a = (22.0 + 136.0 * i as f32 / 30.0).to_radians();
                    [c[0] + r * 1.32 * a.cos() * k, c[1] + r * a.sin()]
                })
                .collect()
        };
        let mut rim = row(23.0, 1.0);
        rim.extend(row(8.0, 0.8).into_iter().rev());
        b.shape(&rim, earth::YELLOW);
        for (n, (r, hue)) in [(10.0, earth::BLUE), (13.0, earth::RED), (16.0, earth::GREEN), (19.0, earth::BLUE)].into_iter().enumerate() {
            let pts = row(r, 0.9 + 0.025 * n as f32);
            swell(b, 0.8, 1.0);
            b.band(&pts, 2.2, hue);
            for p in crate::sketch::even(&pts, 14 + 5 * n) {
                let u = toward(c, p);
                b.score(&[[p[0] - u[0] * 1.2, p[1] - u[1] * 1.2], [p[0] + u[0] * 1.2, p[1] + u[1] * 1.2]], 0.4, 0.0007);
            }
        }
        swell(b, 0.9, 1.0);
        for p in crate::sketch::even(&row(21.8, 1.0), 26) {
            let u = toward(c, p);
            b.band(&[p, [p[0] + u[0] * 2.4, p[1] + u[1] * 2.4]], 1.7, earth::BLUE);
        }
    }

    fn head(&self, b: &mut Bas) {
        swell(b, 5.2, 12.0);
        const FACE: &str = "M49.6 -3 C48.6 -1 47.7 0.8 47.7 2.4 C46.6 4.2 44 6.6 43 7.7 C42.7 8.7 45.4 8.8 46 9.2 C44.9 9.7 44.2 10.5 44.9 11.2 C44.3 11.8 44.6 12.6 45.6 12.9 C45.8 13.7 45.2 14.7 46.4 15.7 C49 17 53 16.6 57 15 L57 25 C62 28 67 28 71 25 L72 8 C72 -1 66 -7 58 -7 C53 -7 50.6 -5 49.6 -3 Z";
        const EYE: &str = "!0.9,1.2; W M48.4 3.4 C50 1.9 53 1.9 55.4 3.7 C53 5.2 50 5.1 48.4 3.4 Z; K@51.6,3.4,1.3; /K0.75 M48.2 3.4 C50 1.6 53 1.6 55.6 3.6 L61.5 3.9; /K0.6 M48.4 3.5 C50 5.4 53 5.4 55.4 3.8; /K1.1 M48.4 0.2 C51 -1.5 56 -1.2 61 0.6";
        const MOUTH: &str = "~0.45 M44.9 11.25 C47 11.6 49 11.2 50 10.6; /R0.7 M45.2 10.7 L48.6 10.9; /R0.7 M45.2 11.9 L48.4 11.7; ~0.5 M46.8 8.4 C48 8.9 48.8 8 48.4 7";
        const EAR: &str = "~0.6 M64.6 3.4 C66.6 3 67 5.6 65.4 7.6";
        match self.head {
            Head::Man | Head::Woman | Head::King | Head::Osiris => {
                b.body(FACE, self.skin);
                draw(b, EYE);
                draw(b, MOUTH);
            }
            _ => (),
        }
        match self.head {
            Head::Man => {
                swell(b, 2.6, 5.0);
                b.body("M49.6 -2.4 C51 -9 60 -11.4 67 -8.4 C75 -5 77 4 76.6 14 L75 19 L65 19 L64.6 9.4 C63 9.6 62 7 62.4 3 C60 -0.6 54 -2 49.6 -2.4 Z", earth::BLACK);
                b.shape(&path("M62.6 2.6 C65.4 0.6 68.4 2.4 68 5.6 C67.6 8.6 65.4 10.4 64.2 9.6 C62.8 7.6 62.2 4.6 62.6 2.6 Z"), self.skin);
                draw(b, EAR);
                // rows of small curls
                for r in 0..6 {
                    let k = 13.4 - 2.0 * r as f32;
                    let pts: Vec<P> = (0..=16).map(|i| (205.0 + 165.0 * i as f32 / 16.0f32).to_radians()).map(|a| [63.0 + k * a.cos(), 3.6 + k * 0.98 * a.sin()]).filter(|p| p[1] < 0.0 || p[0] > 69.0).collect();
                    if pts.len() > 1 {
                        b.score(&pts, 0.5, 0.0008);
                    }
                }
                draw(b, "~0.5 M66 13 H76; ~0.5 M66 16 H75.6");
            }
            Head::Woman => {
                swell(b, 2.8, 5.0);
                b.body("M49.6 -2.4 C51 -9.4 60 -12 67.4 -9 C76 -5 78 5 78 18 L79.4 40 C76 42 70 42 67.6 40 L65 19 C64 12 62.4 8 62.4 3 C60 -0.6 54 -2 49.6 -2.4 Z", earth::BLACK);
                b.body("M59.4 9 C62 7.6 65 9 65.4 13 L63.4 44 C60 46 55.6 46 53 44 C54 32 57 18 59.4 9 Z", earth::BLACK);
                b.shape(&path("M61.6 2.4 C64.4 0.4 67.4 2.2 67 5.4 C66.6 8.4 64.4 10.2 63.2 9.4 C61.8 7.4 61.2 4.4 61.6 2.4 Z"), self.skin);
                draw(b, "~0.6 M63.6 3.2 C65.6 2.8 66 5.4 64.4 7.4");
                for i in 0..6 {
                    let t = i as f32;
                    draw(b, &format!("~0.5 M{} {} C{} 2 {} 14 {} 39", 56.0 + 2.6 * t, -8.0 - 0.3 * t * (5.0 - t), 66.0 + 2.0 * t, 67.0 + 2.0 * t, 69.0 + 1.9 * t));
                }
                draw(
                    b,
                    "~0.5 M61.6 12 C59 24 57 34 56 44; ~0.5 M63.6 13 C62 26 60.6 36 59.6 45; ~0.4 M53.6 40 H63; ~0.4 M68 37 H79; !1.2,1.4; Y=2.2 M49.8 -3.6 C58 -3.4 66 -1.6 76.6 1.6; R=0.8 M49.8 -3.6 C58 -3.4 66 -1.6 76.6 1.6; Y=1.8 M66 12 V9.8; Y@64.4,11.8,2; B@64.4,11.8,1.1",
                );
            }
            Head::King => {
                b.shape(&path("M61.6 2.4 C64.4 0.4 67.4 2.2 67 5.4 C66.6 8.4 64.4 10.2 63.2 9.4 C61.8 7.4 61.2 4.4 61.6 2.4 Z"), self.skin);
                draw(b, "~0.6 M63.6 3.2 C65.6 2.8 66 5.4 64.4 7.4");
                swell(b, 3.0, 5.0);
                b.body("M49.4 -3.4 C52 -11 62 -13 69 -9.6 C78 -4 80 8 84 20 L78 27 L72.6 22 L71 40 L60 42 C61 32 62.4 24 64.4 18 C65.6 12 69 8 68 2 C62 -1 55 -2.4 49.4 -3.4 Z", earth::YELLOW);
                for i in 0..9 {
                    let t = i as f32 / 8.0;
                    draw(b, &format!("/B1.3 M{} {} L{} {}", 66.6 - 1.6 * t, 12.0 + 26.0 * t, (74.0 - 3.0 * t).min(76.0), 10.0 + 29.0 * t));
                }
                for i in 0..5 {
                    let t = i as f32;
                    draw(b, &format!("/B1.3 M{} {} C{} {} {} {} {} {}", 55.0 + 3.0 * t, -8.0 - 0.8 * t * (3.6 - t) * 0.5, 62.0 + 2.6 * t, -5.0 + 0.3 * t, 68.0 + 1.8 * t, 0.0 - t, 74.0 + 1.6 * t, 20.0 - 2.6 * t));
                }
                draw(
                    b,
                    "!1.4,1.6; Y=2.6 M49.4 -3 C56 -2 62 -0.6 68 2.6; !1.6,1.6; Y=2 M50 -4 C46 -5 44.6 -8 47 -10.6 C49 -13 46.6 -15 44.4 -13.4; B@47,-10.2,1.6,2.4; !2,1.6; B M47.6 16 L52.4 16.4 L52 27 C50 29 47 28.4 46 26.6 Z; ~0.4 M47.4 19 L52 19.4; ~0.4 M47.2 22 L52 22.4; ~0.4 M46.8 25 L52 25.4; /K0.6 M51.6 16 C56 12 60 8 63 5",
                );
            }
            Head::Osiris => {
                b.shape(&path("M61.6 2.4 C64.4 0.4 67.4 2.2 67 5.4 C66.6 8.4 64.4 10.2 63.2 9.4 C61.8 7.4 61.2 4.4 61.6 2.4 Z"), self.skin);
                draw(b, "~0.6 M63.6 3.2 C65.6 2.8 66 5.4 64.4 7.4; !3.4,6; W M49.4 -3.4 C54 -2.8 60 -1.4 62 1.6 C64 3 68 3 69.4 8 L73.4 4 C74 -12 69 -24 65.4 -36 C68 -41 63 -46 59.4 -43 C56.4 -40 58 -37 58.6 -35 C52 -22 48 -12 49.4 -3.4 Z");
                draw(
                    b,
                    "!2.2,3; G M50 -6 C42 -14 40 -28 47.6 -42 C52 -40 51.6 -36 49.6 -33 C46 -24 48 -14 51.6 -8 Z; G M72 -4 C80 -14 83 -28 77 -42 C72 -40 72 -36 74 -33 C78 -24 76 -12 73 -7 Z; ~0.5 M45 -34 C43 -24 46 -14 50 -9; ~0.5 M79 -34 C81 -24 78 -12 74 -7; !1.4,1.4; Y=2.6 M49.4 -3 C56 -2 62 -0.6 70 3; R@61,-6,3.2; Y@61,-6,1.7; !2,1.6; B M47.6 16 L52.4 16.4 L51 30 C49 34 45 34 44.6 31 Z; ~0.4 M47.2 20 L52 20.4; ~0.4 M46.8 24 L51.8 24.4; ~0.4 M46 28 L51.4 28.4; /K0.6 M51.6 16 C56 12 60 8 63 5",
                );
            }
            Head::Stranger => {
                swell(b, 5.6, 14.0);
                b.body("M48.6 -2 C48 1 47.6 4 47 7 C46.4 8.6 45.8 9.8 46.8 10.4 C46.4 11.4 46.6 12 47.4 12.4 C47.4 13.8 47.6 15 49 15.8 C51.6 16.8 55 16.4 58 14.6 L58 25 C62 28 67 28 71 25 L71 10 C80 4 90 -6 91 -17 C91 -28 80 -34 69 -30 C57 -26 50 -14 48.6 -2 Z", self.skin);
                draw(
                    b,
                    "!1.4,2; K M49 3.4 C51.4 -2.2 57.6 -4.4 62.6 -3 C61.6 1 57 6 51.4 5.8 C50 5.4 49.2 4.6 49 3.4 Z; !1,0.8; J=0.9 M49 3.4 C51.4 -2.2 57.6 -4.4 62.6 -3 C61.6 1 57 6 51.4 5.8 C50 5.4 49.2 4.6 49 3.4; J@55,1.2,1.5; ~0.7 M47.8 4.4 C49.4 -4.6 57 -8.4 65 -6; ~0.5 M47.2 12.2 C48.6 12.4 49.8 12.2 50.8 11.8; ~0.5 M48.2 8.2 L48.8 9.2; !1,1.2; Y=1.3 M58 -21 C68 -25 80 -22 87 -12; Y=1.3 M55 -16 C66 -20 77 -17 83 -6; Y=1.3 M65.6 2 C67.4 -1 71 -1 72 2 C73 6 69.6 9 67 8; J@68.8,3.6,1.5; J@89,-15,1; J@84.6,-4,1",
                );
            }
            Head::Jackal | Head::Falcon | Head::Ibis => {
                // a long wig under the animal's face
                swell(b, 3.4, 6.0);
                b.body("M55 6 C54 -4 62 -8 68 -5 C76 0 78 8 78 18 L79.4 40 C76 42 70 42 67.6 40 L66 24 L63.4 44 C60 46 55.6 46 53 44 C54 34 54 20 53 12 Z", earth::BLUE);
                for i in 0..5 {
                    let t = i as f32;
                    draw(b, &format!("/Y0.7 M{} {} C{} 6 {} 18 {} 39", 62.0 + 2.6 * t, -5.0 + 0.5 * t * t * 0.5, 66.0 + 2.2 * t, 67.0 + 2.2 * t, 69.0 + 1.9 * t));
                }
                draw(b, "/Y0.7 M58 14 C57.4 26 56.4 36 56 44; /Y0.7 M61.6 14 C61.4 26 60.4 36 59.6 45; !1,1.2; Y=2 M53.4 40 H63.4; Y=2 M68 36.6 H79");
                swell(b, 3.4, 6.0);
                draw(
                    b,
                    match self.head {
                        Head::Jackal => {
                            "K M62 -3 L61 -22 C62 -25 64 -25 65 -22 C68 -16 70 -9 69 -2 C71 4 70 12 65 17 C60 20 55 18 53 14 C50 12.4 46 12.4 41 12.6 C35 12.6 31 12 29 10.4 C28 8.4 29 7.4 31 7 L46 2 C49 -2 52 -5 55 -6 L56 -24 C57 -27 59 -27 60 -24 L62 -3 Z; ~0.7 M62.6 -20 C64.6 -14 66 -8 65.4 -3; ~0.7 M57.6 -22 L58 -7; ~0.5 M30 10.6 C38 10.8 44 10 49 7.6; !0.9,1.2; Y M48.6 1.4 C50.4 -0.4 53.4 -0.4 55.6 1.6 C53.4 3 50.6 3 48.6 1.4 Z; K@52,1.2,1.2; /Y0.6 M48.6 1.4 L45.6 3; /Y0.6 M55.6 1.6 L60 2.6; /Y0.6 M48.6 -1.6 C51 -3.2 55 -3 58 -1; ~0.5 M31 8.2 C32 8 32.6 8.6 32.4 9.4"
                        }
                        Head::Falcon => {
                            "W M49 -3 C52 -8 62 -9 67 -4 C71 1 71 10 66 15 C60 19 53 18 50 14 C48.4 12 47 10.4 45.6 10 C44.6 11.4 44.4 13 43 14.4 C40.8 11 40.6 6 43.6 3.4 C46 1.6 47.6 -0.4 49 -3 Z; B M49 -3 C52 -8 62 -9 67 -4 C70 0 70.6 4 69.6 8 C64 8 60 4 57 -1 Z; K M43.6 3.4 C40.6 6 40.8 11 43 14.4 C44.4 13 44.6 11.4 45.6 10 C46.4 9 46.6 7 46 5 Z; ~0.5 M46 8.4 C48 9 50 8.8 51 8; K M50 5.6 L57 5.4 L55.6 15.6 C53 14.4 50.6 10 50 5.6 Z; K M57.6 4.6 L66 8 L63.6 11.6 C60.6 10 58.6 7 57.6 4.6 Z; !0.9,1.2; Y@52.6,2.6,3; K@52.4,2.6,1.7; /K0.8 M48.8 2.6 C50 0 54 -0.8 57.4 1.6"
                        }
                        _ => {
                            "W M50 -3 C53 -8 62 -9 67 -4 C71 1 71 10 66 15 C60 19 55 18 53 13 C51 9.4 47 8.4 42 10.6 C35 14 31 21 30 32 C27.6 31 27.4 28 27.8 25 C29 14 35 5 43 1.4 C46 0 48.6 -0.6 50 -3 Z; K M43 1.4 C35 5 29 14 27.8 25 C27.4 28 27.6 31 30 32 C31 21 35 14 42 10.6 C44.6 9.4 46 7 45.6 4 Z; ~0.5 M44.6 6.4 C36 9.4 30.6 18 29 29; !0.9,1.2; Y@52,2.2,2.6; K@52,2.2,1.5; /K0.8 M48.6 2.4 L45.4 4; /K0.8 M55 2.4 L60 3.6"
                        }
                    },
                );
            }
        }
    }

    fn crown(&self, b: &mut Bas) {
        swell(b, 3.0, 5.0);
        draw(
            b,
            match self.crown {
                Crown::Bare => "",
                Crown::Sun => "R@62,-22,14; /Y1.4 M62 -9.4 C46 -9.4 46 -34.6 62 -34.6 C78 -34.6 78 -9.4 62 -9.4; !1.6,1.6; Y=2.4 M50 -14 C46 -12 44 -16 46 -19 C48.4 -22 46 -25 43.4 -23.4; B@46.4,-18.6,1.7,2.8; Y=2 M70 -9.6 C76 -8 78 -5 80 -6",
                Crown::Double => {
                    "W M54 -8 C50 -20 54 -32 58 -42 C56 -47 60 -51 64 -49 C67.4 -47 66.4 -43 65 -41 C68 -30 73 -20 73 -6 Z; R M49.6 -4 C50 -10 51 -14 52 -18 L70 -17 L75.4 -46 L80 -45 C79 -28 78 -12 75 4 L68 6 C66 0 58 -3 49.6 -4 Z; !1.2,1.2; Y=1.8 M54 -18 C50 -26 46 -34 40 -36 C35 -37 33 -31 37 -29.6 C40 -29 40.6 -32 38.6 -32.6; ~0.5 M52 -14 C60 -13 68 -12 76 -10"
                }
                Crown::Horns => "Y=4 M57 -9 C42 -14 42 -34 50 -42; Y=4 M67 -9 C82 -14 82 -34 74 -42; R@62,-24,11.4; /Y1 M62 -14 C49 -14 49 -34 62 -34 C75 -34 75 -14 62 -14; K M54 -10 H70 V-6 H54 Z",
                Crown::Throne => "Y M62 -46 H74 V-10 H50 V-28 H62 Z; !1.2,2; B M53 -25 H71 V-13 H53 Z; Y M56.6 -22 H67.4 V-16 H56.6 Z; ~0.6 M62 -28 H74",
                Crown::Feather => "G M58 -8 V-40 C56 -48 70 -50 71 -43 C71 -40 69 -38 66 -39 C70 -30 72 -22 72 -14 L64 -8 Z; ~0.5 M61 -9 V-40; ~0.4 M61 -34 L67 -31; ~0.4 M61 -28 L69.6 -25; ~0.4 M61 -22 L71 -19; ~0.4 M61 -16 L69 -13",
            },
        );
    }
}

/// The colours a border takes in turn.
const TURN: [V; 4] = [earth::BLUE, earth::YELLOW, earth::GREEN, earth::RED];

/// A ladder of coloured blocks between two white lines, as it frames every scene. `wide` metres.
pub fn ladder(b: &mut Bas, from: P, to: P, wide: f32) {
    let u = toward(from, to);
    let long = (to[0] - from[0]).hypot(to[1] - from[1]);
    let n = (long / (wide * 1.5)).round().max(1.0) as usize;
    let v = [-u[1], u[0]];
    let at = |s: f32, t: f32| [from[0] + u[0] * s + v[0] * t, from[1] + u[1] * s + v[1] * t];
    let old = (b.rise, b.round);
    b.figure();
    (b.rise, b.round) = (0.0016, 0.004);
    b.shape(&[at(0.0, 0.0), at(long, 0.0), at(long, wide), at(0.0, wide)], earth::BLACK);
    for i in 0..n {
        let (s, e) = (long * i as f32 / n as f32, long * (i + 1) as f32 / n as f32);
        let bar = wide * 0.10;
        // two thin bars and a block
        for (a, z, hue) in [(s + bar, s + bar * 2.4, earth::WHITE), (s + bar * 3.4, e - bar * 2.4, TURN[i % 4]), (e - bar * 1.4, e, earth::WHITE)] {
            b.shape(&[at(a, wide * 0.12), at(z, wide * 0.12), at(z, wide * 0.88), at(a, wide * 0.88)], hue);
        }
    }
    (b.rise, b.round) = old;
}

/// Bundles of reeds tied at the top, side by side: the crest of a wall. `high` metres.
pub fn crest(b: &mut Bas, from: P, wide: f32, high: f32) {
    let n = (wide / (high * 0.36)).round() as usize;
    let k = wide / n as f32;
    let old = (b.rise, b.round);
    for i in 0..n {
        b.figure();
        let s = high / 100.0;
        b.at(Place { at: [from[0] + k * (i as f32 + 0.5) - 17.0 * s, from[1]], scale: s, flip: 0.0 }, |b| {
            draw(b, "!2.4,5; G M12 100 C9 80 4 70 5 58 C6 48 12 44 14 38 L20 38 C22 44 28 48 29 58 C30 70 25 80 22 100 Z; Y M14 32 C10 22 4 12 2 0 C10 4 14 2 17 8 C20 2 24 4 32 0 C30 12 24 22 20 32 Z; !1.6,2; B M12 32 H22 V38 H12 Z; R@17,58,5.4; Y@17,58,2.8; B M10.6 82 H23.4 V88 H10.6 Z; R M11.4 90 H22.6 V95 H11.4 Z; ~1 M17 40 V52; ~1 M17 65 V80; ~1 M12 6 L16 28; ~1 M22 6 L18 28");
        });
    }
    (b.rise, b.round) = old;
}

/// A throne with a cushion of cloth and a panel of feathers, seat at y 104 of who sits on it.
pub fn throne(b: &mut Bas) {
    draw(b, "!2.6,5; Y M42 104 H84 C86 100 85 92 86 84 L92 83 C93 100 93 120 92 136 H42 Z; !1.6,3; B M46 109 H88 V132 H46 Z; R M49 112 H85 V129 H49 Z");
    let old = (b.rise, b.round);
    swell(b, 0.9, 1.0);
    for j in 0..5 {
        for i in 0..11 {
            let hue = TURN[(i + j) % 3];
            let (x, y) = (50.0 + 3.2 * i as f32, 113.0 + 3.1 * j as f32);
            b.shape(&[[x, y], [x + 2.4, y], [x + 2.4, y + 2.4], [x, y + 2.4]], hue);
        }
    }
    draw(b, "!1.8,2; W M80 76 C84 74 90 76 92 82 L90 100 L85 100 Z; ~0.6 M84 78 L87 99; !2.4,3; W M-8 136 H98 V142 H-8 Z; Y=1.4 M-8 139 H98");
    (b.rise, b.round) = old;
}

/// A table heaped with bread, a goose, lotus and jars; its middle is x 0 and its foot y 0.
pub fn table(b: &mut Bas) {
    draw(b, "!2.6,4; R M-5 0 L-3 -44 H3 L5 0 Z; R M-30 -48 H30 V-43 C20 -40 -20 -40 -30 -43 Z");
    for i in 0..9 {
        let x = -28.0 + 6.4 * i as f32;
        draw(b, &format!("!2,2.4; Y M{} -48 L{} -76 C{} -80 {} -80 {} -76 L{} -48 Z; /R1 M{} -48 L{} -72", x, x + 0.8, x + 1.4, x + 4.4, x + 5.0, x + 5.6, x + 2.8, x + 2.8));
    }
    draw(
        b,
        "!2.6,4; O M-26 -80 C-22 -92 -2 -94 6 -86 L20 -92 C24 -93 25 -89 22 -88 L10 -80 C0 -76 -18 -76 -26 -80 Z; ~0.7 M-18 -82 C-10 -88 -2 -87 4 -82; T M10 -80 C14 -90 28 -90 30 -80 Z; ~0.6 M14 -82 H27; !2,3; G=2 M-28 -84 C-18 -97 6 -99 25 -93; !1.8,2; B M24 -93 C28 -103 38 -103 42 -98 L36 -95 L42 -91 L35 -90 L38 -85 C32 -84 27 -87 24 -93 Z; ~0.6 M26 -93 L38 -96",
    );
    for (x, hue) in [(-24.0, 'R'), (18.0, 'W')] {
        draw(
            b,
            &format!(
                "!2.4,4; {hue} M{} 0 C{} -10 {} -24 {} -30 L{} -36 H{} L{} -30 C{} -24 {} -10 {} 0 Z; B M{} -40 H{} V-36 H{} Z; T M{} 0 H{} V-4 H{} Z",
                x - 3.0,
                x - 9.0,
                x - 7.0,
                x - 3.0,
                x - 4.0,
                x + 4.0,
                x + 3.0,
                x + 7.0,
                x + 9.0,
                x + 3.0,
                x - 5.0,
                x + 5.0,
                x - 5.0,
                x - 7.0,
                x + 7.0,
                x - 7.0
            ),
        );
    }
}

/// Texts that are known from many walls.
pub mod words {
    /// "An offering that the king gives, and Osiris, lord of Djedu, great god, lord of Abydos."
    pub const OFFERING: &str = "M23-X1:R4-X8-Q1:D4-V30:R11-R11-O49-R8-O29:D36-V30:U23-N26:O49";
    /// "May he give an offering of bread, beer, oxen, fowl, alabaster, linen."
    pub const GIFTS: &str = "X8-I9-O1:X1-W24-X1:Z2-D28-Z1-G39-Z1-Z2-S34-W24:X1-Z2";
    /// "Given life, stability, power, like Re for ever."
    pub const LIFE: &str = "X8-S34-R11-S40-N5-I10:X1:N16";
    /// "Words to be spoken."
    pub const SAYS: &str = "I10-S42-I10:X1-M17";
    /// Life, prosperity, health.
    pub const HAIL: &str = "S34-U28-S29";
    /// Khufu.
    pub const KHUFU: &str = "<-Aa1-G43-I9-G43->";
    /// Khafre.
    pub const KHAFRE: &str = "<-N5-N28:I9->";
    /// Menkaure.
    pub const MENKAURE: &str = "<-N5-Y5:N35-D28*D28*D28->";
}

/// Lines of text in columns with rules between them; the first column is the right one when the
/// signs look right. `at` is the upper left corner, `wide` a column.
pub fn columns(b: &mut Bas, at: P, wide: f32, high: f32, texts: &[&str], look: Look) {
    let n = texts.len();
    let old = (b.rise, b.round);
    for i in 0..=n {
        b.figure();
        (b.rise, b.round) = (0.0012, 0.002);
        let x = at[0] + wide * i as f32;
        b.band(&[[x, at[1]], [x, at[1] + high]], 0.006, earth::BLUE);
    }
    (b.rise, b.round) = old;
    for (i, t) in texts.iter().enumerate() {
        let text = Text::new(t);
        let col = if look == Look::Right { n - 1 - i } else { i };
        let scale = (wide * 0.76 / 100.0).min(high * 0.97 / text.long(Run::Down));
        let side = (wide - 100.0 * scale) * 0.5;
        let x = at[0] + wide * col as f32 + if look == Look::Right { wide - side } else { side };
        text.cut(b, [x, at[1] + high * 0.015], scale, Run::Down, look);
    }
}

/// A king comes before the lord of the west, led by the dog-headed god; the goddess stands behind
/// the throne. A wall 3.6 m wide and 2.6 m high, for a hidden chamber.
pub fn judgement() -> Bas {
    let mut b = Bas::new([3.6, 2.6]);
    crest(&mut b, [0.0, 0.03], 3.6, 0.24);
    ladder(&mut b, [0.0, 0.31], [3.6, 0.31], 0.045);
    // the sky over the scene, with its stars
    b.figure();
    (b.rise, b.round) = (0.0016, 0.004);
    b.shape(&[[0.07, 0.375], [3.53, 0.375], [3.53, 0.44], [0.07, 0.44]], earth::BLUE);
    for i in 0..38 {
        let x = 0.09 + i as f32 * 0.0905;
        b.at(Place { at: [x, 0.384], scale: 0.00055, flip: 0.0 }, |b| draw(b, "!0.9,5; Y M43 0 L49 32 L86 30 L54 45 L70 84 L43 54 L16 84 L32 45 L0 30 L37 32 Z"));
    }
    for x in [[0.045, 0.31], [3.6, 0.31]] {
        ladder(&mut b, x, [x[0], 2.18], 0.045);
    }
    ladder(&mut b, [0.0, 2.18], [3.6, 2.18], 0.045);
    let foot = 2.15;
    let k = 0.0074;
    let ground = |x: f32, soles: f32, flip: bool| Place { at: [x, foot - soles * k], scale: k, flip: if flip { 126.0 } else { 0.0 } };
    // Osiris on his throne, on the left, looks right
    let god = Person {
        skin: earth::GREEN,
        head: Head::Osiris,
        crown: Crown::Bare,
        dress: Dress::Wrapped,
        arms: [Arm { elbow: [37.0, 60.0], wrist: [50.0, 63.0], hand: Hand::Fist }, Arm { elbow: [85.0, 53.0], wrist: [73.0, 48.0], hand: Hand::Fist }],
        sits: true,
    };
    let place = Place { at: [0.62, foot - 0.062 - 142.0 * k], scale: k, flip: 126.0 };
    b.figure();
    b.at(place, |b| {
        throne(b);
        draw(b, "!2,2; Y=2.6 M43 28 L36 7 C33 -2 22 0 24 8; B=2.7 M40 19 L38 13; Y=2.4 M86 22 L96 4; !1.4,1.6; B=1.8 M96 4 L108 13 L110 32; R=1.8 M96 4 L104 15 L105 34; B=1.8 M96 4 L100 17 L100 34");
        god.draw(b);
        // the handles of crook and flail in his fists
        draw(b, "!2,2; Y=2.6 M60 76 L43 28; B=2.7 M58.6 72 L57.2 68; B=2.7 M51.6 52 L49.4 46; Y=2.4 M58 58 L83 27");
        for (at, u) in [([50.0, 63.0], [0.97f32, 0.22f32]), ([73.0, 48.0], [-0.92, -0.38])] {
            swell(b, 1.6, 1.6);
            for y in [-2.4, 0.0, 2.4] {
                let on = |x: f32, y: f32| [at[0] + u[0] * x - u[1] * y, at[1] + u[1] * x + u[0] * y];
                b.band(&[on(4.6, y), on(9.4, y)], 2.0, earth::GREEN);
            }
        }
    });
    // the dais he sits on
    b.figure();
    b.at(Place { at: [0.62, foot - 0.062], scale: k, flip: 126.0 }, |b| draw(b, "!2.4,3; W M-12 0 H108 V8.4 H-12 Z; !1,1.2; G M-8 2 H104 V6.4 H-8 Z; ~0.6 M10 2 V6.4; ~0.6 M28 2 V6.4; ~0.6 M46 2 V6.4; ~0.6 M64 2 V6.4; ~0.6 M82 2 V6.4"));
    let isis = Person { skin: earth::PALE, head: Head::Woman, crown: Crown::Throne, dress: Dress::Net, arms: [Arm { elbow: [16.0, 40.0], wrist: [4.0, 18.0], hand: Hand::Open }, pose::DOWN], sits: false };
    b.figure();
    b.at(ground(0.06, 180.0, true), |b| {
        isis.draw(b);
        b.at(Place { at: b.place().on([102.0, 80.0]), scale: 0.0019, flip: 50.0 }, |b| {
            draw(b, "!2,5; B=8 M25 48 C12 34 6 22 9 12 C12 2 38 2 41 12 C44 22 38 34 25 48; B M21 52 H29 L33 100 H17 Z; B M21 46 L0 43 V57 L21 54 Z; B M29 46 L50 43 V57 L29 54 Z")
        });
    });
    // the table between them
    b.figure();
    b.at(Place { at: [1.86, foot], scale: k * 0.96, flip: 0.0 }, table);
    // the king and his guide look left
    let king = Person { skin: earth::BODY, head: Head::King, crown: Crown::Bare, dress: Dress::Kilt, arms: pose::GREET, sits: false };
    let guide = Person { skin: earth::BLACK, head: Head::Jackal, crown: Crown::Bare, dress: Dress::Kilt, arms: [pose::GUIDE, pose::DOWN], sits: false };
    b.figure();
    b.at(ground(2.14, 180.0, false), |b| king.draw(b));
    b.figure();
    b.at(ground(2.80, 180.0, false), |b| {
        guide.draw(b);
        b.at(Place { at: b.place().on([87.0, 80.0]), scale: 0.0019, flip: 0.0 }, |b| {
            draw(b, "!2,5; B=8 M25 48 C12 34 6 22 9 12 C12 2 38 2 41 12 C44 22 38 34 25 48; B M21 52 H29 L33 100 H17 Z; B M21 46 L0 43 V57 L21 54 Z; B M29 46 L50 43 V57 L29 54 Z")
        });
    });
    // what they say
    columns(&mut b, [1.34, 0.47], 0.112, 0.74, &["Q1:D4-V30:R11-R11-O49-R8-O29:D36", "V30:U23-N26:O49-N14-V30-I10:X1", words::GIFTS, "X8-S34-R11-S40-V30"], Look::Right);
    columns(&mut b, [1.90, 0.47], 0.112, 0.40, &["M23-X1:R4-X8", "I10-S42-I10:X1-M17", "R8-F35-V30-N16:N16", "<-N5-N28:I9->", "X8-S34-R11-S40"], Look::Left);
    columns(&mut b, [2.78, 0.47], 0.112, 0.33, &["E15-D2:Z1-N26-I9", "V30-X1:N16-R8", "S34-U28-S29"], Look::Left);
    columns(&mut b, [0.10, 0.47], 0.112, 0.32, &["Q1-X1:Z1", "R8-X1:D21"], Look::Right);
    dado(&mut b, [0.0, 2.24], 3.6, 0.36);
    b
}

/// The foot of the wall: a niched front of reed mats, blue, red and yellow.
pub fn dado(b: &mut Bas, at: P, wide: f32, high: f32) {
    let old = (b.rise, b.round);
    let n = (wide / 0.18).round() as usize;
    let k = wide / n as f32;
    for i in 0..n {
        b.figure();
        b.at(Place { at: [at[0] + k * i as f32, at[1]], scale: k / 40.0, flip: 0.0 }, |b| {
            let h = high / (k / 40.0);
            swell(b, 2.6, 2.0);
            b.body(&format!("M1.5 2 H38.5 V{} H1.5 Z", h - 2.0), if i % 2 == 0 { earth::RED } else { earth::BLUE });
            swell(b, 1.8, 1.4);
            for (x, hue) in [(4.0, earth::WHITE), (9.0, earth::YELLOW), (28.5, earth::YELLOW), (33.5, earth::WHITE)] {
                b.body(&format!("M{x} 5 H{} V{} H{x} Z", x + 2.5, h - 5.0), hue);
            }
            b.body(&format!("M14 12 H26 V{} H14 Z", h - 5.0), if i % 2 == 0 { earth::GREEN } else { earth::RED });
            swell(b, 1.6, 1.2);
            b.body(&format!("M17 18 H23 V{} H17 Z", h - 5.0), earth::BLACK);
            b.body("M12 6 H28 V10 H12 Z", earth::WHITE);
            let mut y = 16.0;
            while y < h - 8.0 {
                b.score(&[[4.0, y], [6.5, y]], 0.7, 0.0008);
                b.score(&[[33.5, y], [36.0, y]], 0.7, 0.0008);
                b.score(&[[9.0, y + 2.0], [11.5, y + 2.0]], 0.7, 0.0008);
                b.score(&[[28.5, y + 2.0], [31.0, y + 2.0]], 0.7, 0.0008);
                y += 4.0;
            }
        });
    }
    (b.rise, b.round) = old;
}

/// One sign carved large, for a door or a lintel.
pub fn emblem(b: &mut Bas, code: &str, middle: P, high: f32, look: Look) {
    let s = crate::signs::size(code);
    let k = high / s[1];
    sign(b, code, [middle[0] - s[0] * k * 0.5, middle[1] - high * 0.5], k, look);
}
