// SPDX-License-Identifier: MPL-2.0
//! People for windows and painted walls: heads, hands and feet, drawn once with care and then
//! aged, bearded, veiled, turned and mirrored.
//!
//! Every head is drawn three-quarters to the right in a frame of its own: 0, 0 between nose and
//! cheek, ten units from crown to chin.
use crate::sketch::{Sketch, hue, path};

type V = [f32; 3];

/// Hair or what covers it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hair {
    /// To the shoulders.
    Long(V),
    /// To the ears.
    Short(V),
    /// Curls of a child or an angel.
    Curls(V),
    /// A bald crown with a ring of hair.
    Ring(V),
    /// A cloth over the head, falling on the shoulders.
    Veil(V),
}

/// Beard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Beard {
    /// None.
    None,
    /// Close to the jaw.
    Short(V),
    /// Long, in locks.
    Full(V),
}

/// Where the eyes look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gaze {
    /// Lids lowered.
    Down,
    /// Straight on.
    Ahead,
    /// To heaven.
    Up,
    /// Asleep.
    Shut,
}

/// One head.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Head {
    /// Colour of the skin.
    pub skin: V,
    /// Hair or veil.
    pub hair: Hair,
    /// Beard.
    pub beard: Beard,
    /// Eyes.
    pub gaze: Gaze,
    /// The halo behind the head.
    pub halo: Option<V>,
    /// Lines of age.
    pub old: bool,
    /// A crown.
    pub crown: Option<V>,
}

impl Default for Head {
    fn default() -> Self {
        Self { skin: hue::FLESH, hair: Hair::Short(hue::BROWN), beard: Beard::None, gaze: Gaze::Ahead, halo: None, old: false, crown: None }
    }
}

/// A round of `n` corners.
pub fn ring(c: [f32; 2], r: f32, n: usize) -> Vec<[f32; 2]> {
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
        .collect()
}

/// The disc behind a holy head, with its rim and rays.
pub fn halo(s: &mut Sketch, c: [f32; 2], r: f32, glass: V) {
    s.group();
    s.pane(&ring(c, r * 1.10, 48), hue::RUBY);
    s.pane(&ring(c, r * 0.94, 48), glass);
    let mut rim = ring(c, r * 0.80, 48);
    rim.push(rim[0]);
    s.brush(&rim, 0.16, |_| 1.0, 1.0);
    for i in 0..28 {
        let a = i as f32 / 28.0 * std::f32::consts::TAU;
        let (y, x) = a.sin_cos();
        s.brush(&[[c[0] + x * r * 0.50, c[1] + y * r * 0.50], [c[0] + x * r * 0.77, c[1] + y * r * 0.77]], 0.13, |t| 0.2 + 0.8 * t, 0.8);
    }
}

impl Head {
    /// Draws the head. Shoulders and robe come after it, or before it for hair that falls on them.
    pub fn draw(&self, s: &mut Sketch) {
        if let Some(g) = self.halo {
            halo(s, [-0.5, -0.9], 7.3, g);
        }
        let lead = s.lead;
        s.lead = lead * 0.62;
        s.group();
        match self.hair {
            Hair::Long(c) => {
                s.glass("M 2.6 -4.2 C 1.6 -5.9 -1.6 -6.2 -3.4 -4.8 C -5.2 -3.4 -5.2 -0.6 -5.0 1.2 C -4.9 3.4 -6.2 5.0 -5.6 6.9 C -4.6 8.2 -2.8 8.0 -1.8 7.2 C -1.6 5.5 -2.2 3.6 -2.6 2.0 L 2.9 2.0 C 3.6 0.0 3.6 -2.6 2.6 -4.2 Z", c);
                s.locks("M 1.6 -4.9 C -1.5 -5.6 -3.6 -3.6 -3.4 0.4 C -3.3 2.8 -2.4 4.6 -2.2 7.0", "M -0.6 -5.7 C -3.8 -5.6 -5.2 -3.0 -4.9 0.6 C -4.8 3.4 -6.0 4.8 -5.3 7.0", 13, 0.17);
            }
            Hair::Short(c) => {
                s.glass("M 3.0 -3.0 C 2.9 -5.2 0.6 -6.1 -1.4 -5.8 C -4.2 -5.4 -5.2 -3.0 -4.9 -0.6 C -4.8 0.9 -4.4 2.2 -3.4 2.9 L -2.0 1.6 L 2.9 -1.4 Z", c);
                s.locks("M 2.4 -4.4 C 0.0 -5.4 -2.8 -4.0 -3.3 -1.4 C -3.5 0.0 -3.4 1.4 -3.0 2.4", "M 0.6 -5.7 C -2.6 -5.9 -4.8 -4.0 -4.7 -1.0 C -4.7 0.6 -4.4 1.8 -3.6 2.6", 11, 0.17);
            }
            Hair::Curls(c) => {
                let edge =
                    path("M 3.2 -2.6 C 4.0 -4.4 2.6 -5.4 1.6 -5.2 C 1.0 -6.4 -0.8 -6.4 -1.4 -5.6 C -2.6 -6.2 -4.2 -5.2 -4.1 -4.0 C -5.4 -3.6 -5.8 -1.9 -4.9 -1.1 C -5.7 0.0 -5.3 1.6 -4.3 1.8 C -4.5 3.2 -3.2 4.0 -2.2 3.2 L -1.6 1.0 L 3.0 -1.2 Z");
                s.pane(&edge, c);
                for (x, y, r) in [(1.9, -4.2, 0.75), (0.2, -5.1, 0.85), (-1.7, -4.7, 0.85), (-3.1, -3.7, 0.85), (-4.1, -2.4, 0.85), (-4.1, -0.5, 0.85), (-3.7, 1.0, 0.75), (-3.1, 2.4, 0.7), (-0.6, -3.9, 0.7), (-2.6, -2.3, 0.7)] {
                    curl(s, [x, y], r);
                }
            }
            Hair::Ring(c) => {
                s.glass("M -2.2 -3.4 C -4.0 -3.6 -5.2 -2.2 -5.0 -0.4 C -4.9 1.4 -4.4 2.6 -3.4 3.2 L -2.0 1.6 L -1.6 -1.4 Z", c);
                s.locks("M -2.6 -2.6 C -3.4 -1.4 -3.4 0.6 -3.0 2.4", "M -3.6 -3.2 C -5.0 -1.6 -4.8 1.0 -3.8 2.8", 7, 0.16);
            }
            Hair::Veil(_) => {}
        }
        s.group();
        self.face(s);
        s.lead = lead * 0.30;
        self.beard(s);
        self.brow(s);
        s.lead = lead * 0.62;
        if let Some(c) = self.crown {
            s.group();
            s.glass(
                "M -4.3 -2.8 C -4.6 -4.8 -5.2 -6.6 -5.6 -8.2 C -4.4 -7.6 -3.6 -6.8 -2.9 -5.9 C -2.4 -7.4 -1.7 -8.8 -0.8 -10.0 C 0.0 -8.8 0.6 -7.6 1.0 -6.3 C 1.9 -7.3 2.9 -8.2 4.2 -8.8 C 4.0 -6.8 3.7 -4.8 3.4 -2.9 C 1.0 -4.3 -2.0 -4.2 -4.3 -2.8 Z",
                c,
            );
            s.line("M -4.4 -4.0 C -2.0 -5.4 1.2 -5.5 3.5 -4.1", 0.16);
            for (x, y, k) in [(-3.2f32, -4.0f32, hue::RUBY), (-0.6, -4.5, hue::AZURE), (2.1, -4.2, hue::RUBY), (-0.8, -7.6, hue::GREEN)] {
                s.stain(&ring([x, y], 0.42, 14), k);
                let mut o = ring([x, y], 0.46, 14);
                o.push(o[0]);
                s.brush(&o, 0.13, |_| 1.0, 1.0);
            }
        }
        s.lead = lead;
    }

    fn face(&self, s: &mut Sketch) {
        // neck
        s.glass("M -2.9 1.8 C -2.8 4.0 -3.0 5.6 -4.6 7.2 C -3.0 9.4 0.4 9.6 2.2 7.2 C 1.3 5.8 1.2 4.6 1.3 3.4 Z", self.skin);
        s.shade("M -2.6 3.6 C -1.6 4.9 0.0 5.5 1.4 4.9", 1.7, 0.75);
        s.group();
        if matches!(self.hair, Hair::Ring(_)) {
            s.glass(
                "M -3.4 -2.2 C -3.6 -5.4 -0.6 -6.0 0.9 -5.6 C 2.8 -5.1 3.5 -3.4 3.2 -1.3 C 3.05 -0.8 3.3 -0.4 3.35 0.3 C 3.4 1.6 2.9 3.0 2.2 3.9 C 1.6 4.7 0.4 4.9 -0.4 4.5 C -1.9 3.9 -3.0 2.8 -3.4 1.3 C -3.7 0.2 -3.6 -1.0 -3.4 -2.2 Z",
                self.skin,
            );
        } else {
            s.glass("M -3.2 -3.0 C -2.6 -4.8 2.2 -5.2 3.0 -3.4 C 3.3 -2.6 3.3 -1.9 3.15 -1.3 C 3.0 -0.8 3.3 -0.4 3.35 0.3 C 3.4 1.6 2.9 3.0 2.2 3.9 C 1.6 4.7 0.4 4.9 -0.4 4.5 C -1.9 3.9 -3.0 2.8 -3.4 1.3 C -3.7 0.2 -3.6 -1.8 -3.2 -3.0 Z", self.skin);
        }
        // the turn of the cheek and jaw, the sockets, under the nose and lip
        s.shade("M -3.3 -2.4 C -3.6 0.0 -3.1 2.4 -1.6 3.9 C -0.8 4.6 0.4 4.8 1.2 4.6", 2.3, 0.80);
        s.shade("M -1.7 -0.9 C -0.9 -1.3 0.3 -1.2 0.9 -0.5", 0.95, 0.72);
        s.shade("M -3.0 -2.6 C -2.6 -1.8 -2.5 -0.6 -2.6 0.4", 1.3, 0.55);
        s.shade("M -1.9 1.0 C -1.3 1.9 -0.9 2.8 -0.9 3.8", if self.beard == Beard::None && !self.old { 0.8 } else { 1.5 }, 0.42);
        s.shade("M 1.6 -0.8 C 2.2 -1.1 2.7 -1.0 3.0 -0.6", 0.6, 0.66);
        s.shade("M 0.95 -0.4 C 1.05 0.4 1.1 1.0 0.9 1.6", 0.75, 0.62);
        s.shade("M 0.9 2.1 C 1.3 2.25 1.8 2.2 2.1 2.05", 0.45, 0.45);
        s.shade("M 0.7 3.35 C 1.2 3.55 1.7 3.5 2.0 3.25", 0.5, 0.50);
        s.shade("M 2.75 1.3 C 2.9 2.0 2.6 3.0 2.0 3.8", 0.7, 0.55);
        // nose
        s.line("M 1.30 -1.05 C 1.50 -0.4 1.75 0.6 2.08 1.25 C 2.34 1.72 2.0 2.02 1.55 1.92", 0.17);
        s.line("M 0.98 1.28 C 0.66 1.55 0.76 2.02 1.16 1.96", 0.14);
        s.line("M 1.22 1.90 C 1.36 1.76 1.52 1.80 1.60 1.92", 0.15);
        // mouth
        s.dab("M 0.42 2.72 C 0.8 2.46 1.12 2.42 1.38 2.54 C 1.62 2.42 1.92 2.46 2.18 2.66 C 1.9 3.08 1.6 3.16 1.36 3.14 C 1.0 3.14 0.7 3.0 0.42 2.72 Z", mixed(self.skin, hue::ROSE, 0.55));
        s.line("M 0.32 2.70 C 0.8 2.66 1.1 2.70 1.38 2.76 C 1.65 2.70 1.95 2.64 2.24 2.62", 0.15);
        s.line("M 0.85 3.24 C 1.2 3.38 1.55 3.36 1.85 3.18", 0.10);
        self.eye(s, [-0.52, -0.22], 1.0);
        self.eye(s, [2.22, -0.26], 0.66);
        // ear, where no hair covers it
        if matches!(self.hair, Hair::Ring(_) | Hair::Short(_)) {
            s.glass("M -3.1 -0.7 C -4.2 -1.5 -4.6 0.2 -4.0 1.2 C -3.7 1.9 -3.2 2.0 -3.0 1.4 Z", self.skin);
            s.line("M -3.3 -0.4 C -4.0 -0.7 -4.0 0.4 -3.6 1.0", 0.13);
        }
        if self.old {
            s.line("M 0.55 1.75 C 0.1 2.1 -0.2 2.6 -0.2 3.0", 0.13);
            s.line("M -1.5 0.55 C -0.9 0.95 -0.2 0.9 0.3 0.6", 0.09);
            s.line("M -1.9 -2.5 C -0.6 -3.0 1.0 -3.0 2.4 -2.6", 0.10);
            s.line("M -1.6 -3.2 C -0.4 -3.6 1.0 -3.6 2.2 -3.2", 0.08);
            s.line("M -2.0 0.2 L -2.7 0.6 M -2.0 0.0 L -2.8 0.1", 0.07);
            s.shade("M -0.9 1.9 C -1.4 2.4 -1.6 3.0 -1.4 3.4", 0.7, 0.45);
        }
    }

    fn eye(&self, s: &mut Sketch, c: [f32; 2], wide: f32) {
        s.at(c, [wide, 1.0], 0.0, |s| match self.gaze {
            Gaze::Down | Gaze::Shut => {
                s.line("M -1.05 -0.02 C -0.7 0.42 0.3 0.52 0.9 0.08", 0.24);
                s.line("M -0.95 -0.45 C -0.4 -0.85 0.4 -0.8 0.85 -0.35", 0.10);
                for x in [-0.6f32, -0.2, 0.2, 0.55] {
                    s.brush(&[[x, 0.30], [x - 0.05, 0.55]], 0.07, |t| 1.0 - t, 0.9);
                }
            }
            _ => {
                let up = if self.gaze == Gaze::Up { -0.17 } else { 0.0 };
                s.dab("M -1.0 0.08 C -0.6 -0.62 0.4 -0.66 0.92 0.02 C 0.5 0.42 -0.5 0.46 -1.0 0.08 Z", hue::WHITE);
                let iris = ring([0.08, -0.10 + up], 0.36, 20);
                s.stain(&iris.iter().map(|p| [0.08 + (p[0] - 0.08) / wide.max(0.8), p[1]]).collect::<Vec<_>>(), [0.05, 0.04, 0.035]);
                s.stain(&ring([-0.04, -0.21 + up], 0.10, 10), hue::WHITE);
                s.line("M -1.12 0.12 C -0.65 -0.68 0.4 -0.74 1.0 0.06", 0.22);
                s.line("M -0.9 0.18 C -0.4 0.50 0.4 0.46 0.86 0.10", 0.09);
                s.line("M -1.0 -0.36 C -0.5 -0.98 0.4 -0.98 0.92 -0.42", 0.09);
            }
        });
    }

    fn brow(&self, s: &mut Sketch) {
        let sad = if self.gaze == Gaze::Up { -0.18 } else { 0.0 };
        s.at([0.0, sad], [1.0, 1.0], 0.0, |s| {
            s.brush(&path("M 0.42 -1.18 C -0.2 -1.62 -1.2 -1.70 -2.0 -1.10"), 0.32, |t| (1.0 - t).powf(0.7) + 0.12, 0.92);
            s.brush(&path("M 1.62 -1.22 C 2.0 -1.58 2.6 -1.60 3.02 -1.18"), 0.26, |t| (1.0 - t).powf(0.7) + 0.12, 0.92);
        });
        // hair that lies on the forehead
        match self.hair {
            Hair::Long(c) => {
                s.group();
                s.glass("M 2.9 -2.3 C 2.6 -4.0 1.6 -4.5 0.6 -4.4 C -0.8 -4.2 -2.2 -3.2 -2.8 -1.2 C -3.1 0.2 -3.2 1.8 -2.6 3.4 C -3.6 3.0 -4.2 1.2 -4.2 -1.0 C -4.2 -3.8 -2.6 -5.7 0.2 -5.7 C 2.6 -5.6 3.6 -4.2 2.9 -2.3 Z", c);
                s.locks("M 0.6 -4.6 C -1.6 -4.2 -2.8 -2.6 -3.1 -0.8 C -3.4 0.6 -3.3 1.8 -2.8 3.0", "M 0.4 -5.5 C -2.4 -5.4 -4.0 -3.6 -4.0 -1.0 C -4.0 0.8 -3.6 2.2 -3.0 3.2", 7, 0.15);
                s.locks("M 0.8 -4.6 C 1.8 -4.5 2.5 -3.8 2.8 -2.7", "M 0.8 -5.5 C 2.6 -5.3 3.3 -4.2 3.0 -2.8", 4, 0.13);
            }
            Hair::Short(c) => {
                s.group();
                s.glass("M 3.1 -2.4 C 2.6 -3.4 1.9 -3.5 1.2 -3.3 C 0.4 -3.7 -0.6 -3.5 -1.2 -3.0 C -2.0 -3.0 -2.6 -2.2 -2.7 -1.4 C -3.0 -0.9 -3.1 -0.4 -3.2 0.0 C -4.0 -1.6 -3.9 -4.0 -2.2 -5.0 C 0.0 -6.2 3.6 -5.6 3.1 -2.4 Z", c);
                s.locks("M 0.0 -5.4 C -1.6 -4.8 -2.8 -3.2 -3.1 -0.9", "M 0.4 -5.5 C 0.6 -4.8 0.2 -4.0 -0.8 -3.3", 7, 0.14);
                s.locks("M 0.6 -5.5 C 1.0 -4.8 1.2 -4.0 1.4 -3.5", "M 1.2 -5.4 C 2.4 -4.9 2.9 -3.8 3.0 -2.8", 5, 0.14);
            }
            Hair::Curls(c) => {
                s.group();
                s.glass(
                    "M 3.1 -2.2 C 3.2 -3.0 2.4 -3.2 2.0 -2.9 C 1.6 -3.6 0.6 -3.6 0.2 -3.0 C -0.4 -3.6 -1.4 -3.3 -1.6 -2.6 C -2.4 -2.8 -3.0 -2.0 -2.7 -1.4 C -3.3 -1.0 -3.3 0.0 -2.8 0.4 C -4.0 -0.2 -4.0 -3.4 -2.4 -4.6 C 0.0 -5.8 3.8 -5.0 3.1 -2.2 Z",
                    c,
                );
                for (x, y, r) in [(2.3, -3.6, 0.55), (1.0, -4.1, 0.6), (-0.5, -4.2, 0.65), (-1.9, -3.6, 0.65), (-3.0, -2.4, 0.6), (-3.3, -0.9, 0.5)] {
                    curl(s, [x, y], r);
                }
            }
            Hair::Ring(_) => {}
            Hair::Veil(c) => {
                s.group();
                s.glass("M 3.3 -2.0 C 3.4 -3.6 2.2 -4.5 0.8 -4.5 C -1.0 -4.4 -2.4 -3.2 -2.7 -1.2 C -3.0 1.0 -2.6 3.2 -1.6 4.9 C -0.8 6.2 0.4 6.6 1.6 6.6 L 2.4 8.4 C -1.6 9.6 -6.6 9.4 -8.4 8.0 C -6.4 6.0 -5.6 3.4 -5.6 0.2 C -5.6 -3.8 -3.2 -6.6 0.4 -6.6 C 3.4 -6.5 4.6 -4.2 3.3 -2.0 Z", c);
                // its lining turned back round the face
                s.line("M 3.3 -2.4 C 3.2 -3.9 2.0 -4.9 0.7 -4.9 C -1.4 -4.8 -2.9 -3.4 -3.2 -1.2 C -3.5 1.2 -3.0 3.6 -1.9 5.3", 0.16);
                s.folds("M 0.6 -5.2 C -2.2 -5.0 -3.8 -3.0 -3.9 0.0 C -3.9 3.2 -2.8 5.4 -0.6 7.6", "M 0.2 -6.2 C -3.6 -6.0 -5.2 -3.2 -5.1 0.4 C -5.0 3.8 -5.8 6.2 -7.4 7.8", 6, 0.26, -1.0);
                s.fold("M 1.4 6.8 C -0.6 6.9 -2.0 6.0 -3.0 4.2", 0.26, 1.0);
            }
        }
    }

    fn beard(&self, s: &mut Sketch) {
        let (c, long) = match self.beard {
            Beard::None => return,
            Beard::Short(c) => (c, false),
            Beard::Full(c) => (c, true),
        };
        let lip = "C -0.4 1.95 0.1 2.45 0.5 2.40 C 0.9 2.10 1.2 2.15 1.42 2.30 C 1.7 2.10 2.0 2.10 2.3 2.36 C 2.7 2.30 3.0 1.70 3.32 1.0";
        if long {
            s.glass(&format!("M -3.4 0.2 C -3.0 1.6 -2.2 2.1 -1.2 2.1 {lip} C 3.9 2.6 3.7 4.8 3.0 6.2 C 2.7 7.4 2.1 8.6 1.2 9.6 C 0.7 8.9 0.2 8.9 -0.3 9.0 C -0.7 8.2 -1.4 8.0 -1.6 7.2 C -2.9 5.8 -3.6 3.0 -3.4 0.2 Z"), c);
            s.locks("M -3.1 1.4 C -2.8 4.0 -1.8 6.2 -0.6 8.2", "M 0.5 3.5 C 0.5 5.4 0.7 7.2 1.1 9.2", 11, 0.16);
            s.locks("M 0.8 3.6 C 0.9 5.4 1.1 7.2 1.2 9.0", "M 3.2 1.8 C 3.5 3.8 3.0 6.0 1.6 8.6", 8, 0.16);
        } else {
            s.glass(&format!("M -3.4 0.2 C -3.0 1.6 -2.2 2.1 -1.2 2.1 {lip} C 3.7 2.4 3.2 4.2 2.4 5.2 C 1.7 6.2 0.6 6.3 -0.3 5.9 C -2.2 5.1 -3.6 2.8 -3.4 0.2 Z"), c);
            s.locks("M -3.1 1.2 C -2.8 3.2 -1.6 4.8 -0.2 5.6", "M 0.5 3.5 C 0.5 4.4 0.7 5.2 1.0 5.9", 10, 0.15);
            s.locks("M 0.8 3.6 C 0.9 4.4 1.0 5.2 1.1 5.8", "M 3.2 1.6 C 3.3 3.0 2.7 4.4 1.7 5.6", 7, 0.15);
        }
        // the mouth in it
        s.dab("M 0.45 2.72 C 0.9 2.56 1.9 2.54 2.2 2.66 C 1.9 3.10 1.6 3.18 1.36 3.16 C 1.0 3.16 0.7 3.0 0.45 2.72 Z", mixed(self.skin, hue::ROSE, 0.5));
        s.line("M 0.35 2.70 C 0.9 2.72 1.9 2.72 2.25 2.62", 0.17);
        s.line("M 1.4 2.35 C 0.8 2.2 0.2 2.6 -0.1 3.2", 0.14);
        s.line("M 1.5 2.35 C 2.0 2.2 2.5 2.5 2.7 3.0", 0.13);
    }
}

/// A lock wound up on itself.
pub(crate) fn curl(s: &mut Sketch, c: [f32; 2], r: f32) {
    let a0 = s.roll(0.0, 6.28);
    let pts: Vec<[f32; 2]> = (0..22)
        .map(|i| {
            let t = i as f32 / 21.0;
            let a = a0 + t * 9.0;
            [c[0] + r * (1.0 - 0.85 * t) * a.cos(), c[1] + r * (1.0 - 0.85 * t) * a.sin()]
        })
        .collect();
    s.brush(&pts, r * 0.22, |t| 1.0 - 0.6 * t, 0.9);
}

/// Between two colours.
pub fn mixed(a: V, b: V, t: f32) -> V {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

/// Paint on cloth before its lights are wiped out.
const CLOTH: f32 = 0.34;

/// The colours of a dress.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dress {
    /// Tunic.
    pub tunic: V,
    /// Mantle.
    pub mantle: V,
    /// Inside of the mantle, where it turns over.
    pub lining: V,
    /// Its hem.
    pub hem: V,
}

/// What a pair of hands does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hands {
    /// Laid together in prayer.
    Pray,
    /// Closed round a staff.
    Staff,
    /// Carrying something before the breast.
    Offer,
    /// Crossed on the breast.
    Cross,
}

fn pray(s: &mut Sketch, skin: V) {
    s.group();
    s.glass("M -2.6 3.2 C -2.2 0.6 -1.4 -1.8 -0.2 -4.4 C 0.3 -5.8 1.2 -5.9 1.2 -4.7 C 1.7 -5.6 2.5 -5.1 2.3 -3.9 C 2.7 -1.6 2.4 1.2 1.7 4.0 Z", skin);
    s.line("M -1.0 2.6 C -0.4 0.2 0.4 -2.2 1.15 -4.6", 0.18);
    s.line("M 0.9 2.8 C 1.6 0.8 1.8 -1.2 1.7 -3.6", 0.13);
    s.line("M -1.9 1.6 C -1.0 0.6 -0.4 -0.4 0.0 -1.4", 0.14);
    s.shade("M -2.2 2.8 C -1.6 0.2 -0.8 -2.0 0.2 -4.4", 0.9, 0.55);
}

fn fist(s: &mut Sketch, skin: V) {
    s.group();
    s.glass("M -3.2 -1.4 C -1.6 -2.5 1.2 -2.7 2.2 -1.8 C 2.9 -1.2 2.9 1.4 2.2 2.2 C 1.2 3.0 -1.4 2.8 -3.0 2.0 Z", skin);
    for y in [-0.9f32, 0.15, 1.15] {
        s.at([0.0, y], [1.0, 1.0], 0.0, |s| s.line("M 0.1 -0.1 C 0.9 -0.35 1.9 -0.3 2.6 0.0", 0.14));
    }
    s.line("M -1.6 -1.7 C -0.6 -2.3 0.6 -1.6 0.3 -0.9 C 0.0 -0.5 -0.8 -0.6 -1.3 -0.5", 0.13);
    s.shade("M -2.8 1.8 C -1.0 2.6 1.0 2.6 2.2 1.8", 0.8, 0.5);
}

/// A flat hand seen from its back, fingers to the right.
fn palm(s: &mut Sketch, skin: V) {
    s.group();
    s.glass("M -3.4 -1.2 C -2.0 -1.9 -0.4 -2.0 0.6 -1.7 C 1.9 -1.8 3.6 -1.7 4.4 -1.3 C 5.0 -1.0 4.8 -0.6 4.2 -0.6 C 4.9 -0.3 4.8 0.3 4.0 0.3 C 4.3 0.7 4.0 1.1 3.2 1.0 C 3.2 1.6 2.6 1.8 1.8 1.6 C 0.4 1.9 -1.6 1.9 -3.4 1.4 Z", skin);
    for (y, x) in [(-0.62f32, 4.0f32), (0.28, 3.8), (0.98, 3.0)] {
        s.brush(&[[0.9, y - 0.05], [x * 0.6, y - 0.08], [x, y]], 0.13, |t| 0.5 + 0.5 * t, 1.0);
    }
    s.line("M -0.6 -1.8 C 0.4 -2.9 1.6 -3.0 2.2 -2.5 C 2.2 -2.0 1.4 -1.9 0.8 -1.6", 0.13);
    s.shade("M -3.2 1.2 C -1.0 1.7 1.2 1.7 3.0 1.3", 0.7, 0.5);
}

/// A band along a hem: two lines and beads between them.
pub fn hem(s: &mut Sketch, d: &str, wide: f32, glass: V) {
    let p = crate::sketch::even(&path(d), 40);
    let side = |k: f32| -> Vec<[f32; 2]> {
        (0..p.len())
            .map(|i| {
                let (a, b) = (p[i.saturating_sub(1)], p[(i + 1).min(p.len() - 1)]);
                let (x, y) = (b[0] - a[0], b[1] - a[1]);
                let l = x.hypot(y).max(1e-6);
                [p[i][0] - y / l * k, p[i][1] + x / l * k]
            })
            .collect()
    };
    let (a, b) = (side(wide * 0.5), side(-wide * 0.5));
    s.stain(&a.iter().copied().chain(b.iter().rev().copied()).collect::<Vec<_>>(), glass);
    s.brush(&a, wide * 0.13, |_| 1.0, 1.0);
    s.brush(&b, wide * 0.13, |_| 1.0, 1.0);
    let long: f32 = p.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
    let n = (long / (wide * 1.1)) as usize + 2;
    for (i, c) in crate::sketch::even(&p, n).into_iter().enumerate() {
        let mut o = ring(c, wide * if i % 2 == 0 { 0.24 } else { 0.10 }, 12);
        o.push(o[0]);
        s.brush(&o, wide * 0.10, |_| 1.0, 1.0);
    }
}

/// Someone standing, turned three-quarters to the right. The head is at 0, 0 and the soles at 69;
/// the hand is at 9, 25. Returns nothing, holds nothing: what the hand carries is drawn by `held`,
/// in a frame at the hand, before the fingers close on it.
pub fn standing(s: &mut Sketch, head: &Head, d: &Dress, hands: Hands, held: impl FnOnce(&mut Sketch)) {
    let wash = std::mem::replace(&mut s.wash, CLOTH);
    // feet
    for (x, y) in [(-8.0f32, -1.6f32), (3.0, 0.0)] {
        s.at([x, 65.0 + y], [1.0, 1.0], 0.0, |s| {
            s.group();
            s.glass("M -2.6 -3.0 L 3.4 -3.0 C 4.4 0.4 8.0 1.4 11.0 2.6 C 12.4 3.6 11.6 4.6 9.6 4.6 L -2.4 4.4 C -3.4 2.4 -3.0 0.0 -2.6 -3.0 Z", hue::AMBER);
            s.line("M -2.8 3.2 C 2.0 3.6 7.0 3.9 11.6 3.8", 0.2);
            s.line("M 2.0 -1.0 C 3.6 0.0 4.6 0.6 5.6 2.4 M 0.4 0.4 C 1.6 0.8 2.6 1.6 3.0 2.6", 0.16);
            s.shade("M -2.4 -2.4 C -2.8 0.6 -2.6 3.0 -1.6 4.0", 1.4, 0.7);
        });
    }
    // back of the mantle, seen past the tunic
    s.group();
    s.glass("M 3.0 8.5 C 8.0 10.0 10.6 14.0 11.2 20.0 C 13.6 30 13.4 42 16.4 54.0 C 14.0 57.0 11.0 56.0 9.0 57.4 L 4.0 30 Z", d.lining);
    s.folds("M 9.6 14 C 11.0 26 10.6 40 11.0 55", "M 10.8 16 C 13.0 28 12.6 42 15.4 53", 4, 0.42, 1.0);
    // tunic
    s.group();
    s.glass("M -5.0 6.6 C -9.0 8.2 -12.0 11.0 -12.5 16.0 C -13.0 26.0 -11.0 36.0 -12.6 46.0 C -13.4 54.0 -14.4 60.0 -15.0 63.6 C -11 65.6 -9 63.6 -6 65.2 C -3 66.8 -1 64.6 2 66.0 C 5 67.0 8 65.4 11.4 65.0 C 11.6 54.0 10.4 44.0 9.8 34.0 C 10.2 26.0 10.4 18.0 8.4 12.4 C 7.0 9.6 4.0 8.0 2.0 6.8 C 0.0 9.6 -3.0 9.4 -5.0 6.6 Z", d.tunic);
    s.shade("M 9.0 14.0 C 10.6 26.0 9.6 34.0 11.0 64.0", 6.0, 0.60);
    s.shade("M -4.0 32.0 C 0.0 33.0 5.0 30.0 9.0 27.0", 6.0, 0.70);
    s.folds("M -6.0 32 C -7.6 42 -9.6 52 -12.4 63", "M 8.0 30 C 8.4 42 9.4 52 9.8 64", 11, 0.55, -1.0);
    s.fold("M -2.0 10.6 C -1.0 16 -0.6 22 -1.4 28", 0.45, 1.0);
    s.fold("M 3.4 9.8 C 4.6 14 5.4 19 5.2 25", 0.45, -1.0);
    s.fold("M 1.0 11.0 C 1.4 16 2.0 20 1.8 26", 0.35, 1.0);
    hem(s, "M -4.8 7.8 C -3.0 10.4 0.4 10.6 2.2 8.0", 1.5, d.hem);
    hem(s, "M -14.4 62.0 C -11 64.0 -9 62.0 -6 63.6 C -3 65.2 -1 63.0 2 64.4 C 5 65.4 8 63.8 11.2 63.4", 1.8, d.hem);
    // mantle: off the shoulder, down the back and up over the arm
    s.group();
    s.glass("M -4.4 6.8 C -10.0 7.8 -14.2 11.6 -15.0 18.0 C -16.8 30.0 -16.2 44.0 -19.4 57.4 C -17.0 60.4 -14.6 58.2 -12.4 59.6 C -10.4 60.6 -9.4 58.6 -7.6 59.0 C -6.4 52.0 -4.6 47.4 -2.0 43.6 C 3.0 41.6 8.0 37.4 11.2 31.4 C 12.2 29.0 11.4 26.4 9.4 25.8 C 5.0 29.4 0.4 31.0 -3.4 30.4 C -6.8 24.0 -7.0 15.0 -2.6 8.6 Z", d.mantle);
    s.shade("M -15.0 16.0 C -17.0 30.0 -16.4 44.0 -19.4 57.0", 5.0, 0.72);
    s.shade("M -9.0 34.0 C -6.0 40.0 -7.0 50.0 -9.0 59.0", 4.0, 0.55);
    s.folds("M 10.0 27.0 C 5.0 31.0 0.0 33.0 -5.0 31.6 C -9.0 30.0 -10.6 24.0 -10.4 17.0", "M 10.6 32.0 C 6.0 38.0 -1.0 42.6 -6.6 42.0 C -11.6 41.0 -13.6 32.0 -13.4 21.0", 6, 0.62, -1.0);
    s.folds("M -8.0 38.0 C -8.6 45.0 -9.4 52.0 -9.4 58.6", "M -14.4 26.0 C -15.0 38.0 -16.0 48.0 -18.0 57.0", 6, 0.58, 1.0);
    s.fold("M -4.6 8.6 C -8.4 13.0 -9.0 20.0 -7.0 27.0", 0.5, -1.0);
    s.fold("M 9.0 34.0 C 4.0 39.0 -1.0 41.4 -5.0 46.0", 0.6, -1.0);
    hem(s, "M -18.6 56.0 C -16.6 58.8 -14.6 56.8 -12.4 58.0 C -10.4 59.0 -9.2 57.2 -7.6 57.4 C -6.2 51.0 -4.2 46.0 -1.4 42.4 C 3.6 40.4 7.6 36.4 10.4 31.0", 1.6, d.hem);
    if head.halo.is_none() || !matches!(head.hair, Hair::Veil(_)) {
        s.group();
    }
    held_hand(s, head.skin, d, hands, held);
    s.wash = wash;
    head.draw(s);
}

/// The near arm in its sleeve, and the hand with what it holds.
fn held_hand(s: &mut Sketch, skin: V, d: &Dress, hands: Hands, held: impl FnOnce(&mut Sketch)) {
    let at = match hands {
        Hands::Pray => [9.4f32, 19.0f32],
        Hands::Cross => [3.0, 17.0],
        _ => [10.6, 24.0],
    };
    // the far hand comes first
    if hands == Hands::Offer {
        s.at([at[0] + 2.4, at[1] - 1.6], [0.95, 0.95], -0.25, |s| palm(s, skin));
    }
    s.at(at, [1.0, 1.0], 0.0, held);
    match hands {
        Hands::Pray => s.at([at[0], at[1] - 1.5], [1.0, 1.0], 0.12, |s| pray(s, skin)),
        Hands::Staff => s.at(at, [0.95, 0.95], -0.15, |s| fist(s, skin)),
        Hands::Offer => s.at([at[0] - 0.8, at[1] + 0.8], [1.0, 1.0], -0.2, |s| palm(s, skin)),
        Hands::Cross => s.at(at, [0.95, 0.95], -0.75, |s| palm(s, skin)),
    }
    s.group();
    if hands == Hands::Pray {
        s.glass("M -8.0 12.0 C -11.4 15.0 -11.6 22.0 -8.6 26.6 C -5.4 30.0 1.0 28.6 6.0 26.2 C 9.6 25.6 11.6 24.0 11.4 21.4 L 7.0 18.8 C 3.6 21.6 0.0 22.4 -2.4 21.0 C -2.6 17.4 -3.4 14.0 -4.8 11.4 Z", d.tunic);
        s.shade("M -9.4 18.0 C -10.6 26.0 -5.0 29.4 2.0 28.0 C 6.0 27.0 9.0 26.0 11.4 23.0", 4.0, 0.66);
        s.folds("M -6.4 13.4 C -6.4 19.0 -4.0 23.4 1.0 23.4 C 4.4 23.0 7.4 21.6 9.0 20.4", "M -9.6 16.0 C -10.4 22.0 -7.0 27.4 -1.0 27.0 C 3.6 26.4 7.4 25.0 10.4 23.4", 5, 0.5, 1.0);
        s.line("M 6.8 19.2 C 7.8 21.6 9.4 23.2 11.0 23.8", 0.3);
    } else {
        let dy = at[1] - 24.0;
        s.at([0.0, 0.0], [1.0, 1.0], if hands == Hands::Cross { -0.32 } else { dy * 0.0 }, |s| {
            s.glass("M -8.0 12.0 C -11.6 15.4 -11.8 23.0 -8.6 27.6 C -5.4 31.6 2.0 31.6 7.6 28.4 C 9.4 30.6 10.6 32.6 10.4 35.4 C 12.4 32.0 12.0 26.6 9.4 21.6 C 5.6 23.6 0.4 24.4 -2.6 22.8 C -2.6 18.4 -3.4 14.6 -4.8 11.4 Z", d.tunic);
            s.shade("M -9.4 18.0 C -10.6 27.0 -5.0 31.0 2.0 30.4 C 5.0 30.0 7.0 29.0 8.0 28.0", 4.0, 0.66);
            s.folds("M -6.4 13.4 C -6.4 19.4 -4.0 24.8 1.0 25.2 C 4.4 25.0 7.4 24.0 9.4 22.8", "M -9.6 16.0 C -10.6 23.0 -7.0 28.8 -1.0 29.4 C 3.6 29.4 7.6 28.0 10.6 27.0", 5, 0.5, 1.0);
            s.line("M 9.2 22.4 C 9.8 25.6 10.4 29.0 10.3 33.6", 0.34);
        });
    }
}

/// Someone kneeling, turned to the right: head at 0, 0, knees at 14, 54, feet at -30, 54.
pub fn kneeling(s: &mut Sketch, head: &Head, d: &Dress, hands: Hands, held: impl FnOnce(&mut Sketch)) {
    let wash = std::mem::replace(&mut s.wash, CLOTH);
    s.group();
    // dress before the knees
    s.glass(
        "M -4.6 6.6 C -8.0 9.0 -8.6 16.0 -7.4 24.0 L -2.0 52.0 C 4.0 55.6 14.0 55.6 20.0 53.6 C 22.4 51.0 20.6 47.0 17.0 44.0 C 13.0 40.0 9.6 33.0 8.6 25.0 C 9.0 18.0 8.6 12.0 5.6 9.4 C 4.4 8.2 3.0 7.4 2.0 6.8 C 0.0 9.4 -3.0 9.2 -4.6 6.6 Z",
        d.tunic,
    );
    s.shade("M -2.0 32.0 C 3.0 33.0 7.0 30.0 9.6 26.0", 6.0, 0.72);
    s.shade("M 9.0 30.0 C 12.0 40.0 18.0 45.0 20.6 51.0", 3.6, 0.50);
    s.folds("M 0.0 26.0 C 1.0 35.0 1.0 44.0 -0.6 52.0", "M 8.0 28.0 C 10.4 38.0 15.0 45.0 19.4 51.0", 7, 0.55, -1.0);
    s.fold("M 0.6 10.2 C 1.6 15.0 1.8 20.0 1.0 26.0", 0.4, 1.0);
    s.fold("M 4.4 10.6 C 5.8 15.0 6.4 19.0 6.0 24.0", 0.4, -1.0);
    hem(s, "M -4.4 7.8 C -2.8 10.2 0.4 10.4 2.2 8.0", 1.5, d.hem);
    hem(s, "M -2.0 52.0 C 4.0 54.6 13.0 54.6 19.6 52.6", 1.7, d.hem);
    // mantle down the back and out along the ground
    s.group();
    s.glass("M -4.2 6.6 C -9.4 7.6 -13.0 11.6 -13.6 18.0 C -14.2 26.0 -16.0 32.0 -20.6 38.6 C -25.0 44.0 -30.4 47.6 -36.0 51.0 C -39.0 53.4 -36.4 55.6 -32.4 54.6 C -28.0 56.6 -24.0 54.4 -20.0 56.0 C -14.0 57.4 -9.0 55.0 -3.0 56.4 C 1.0 56.6 4.0 55.4 5.6 53.6 C 6.0 48.0 4.0 42.0 1.0 37.4 C 5.0 36.0 9.0 32.6 10.6 28.6 C 10.4 26.0 9.0 24.6 7.4 24.4 C 3.0 27.6 -1.4 28.4 -4.4 27.4 C -7.6 21.0 -7.4 13.4 -2.6 8.6 Z", d.mantle);
    s.shade("M -13.6 17.0 C -14.4 27.0 -17.0 33.0 -21.0 39.0 C -26.0 45.0 -31.0 48.0 -36.0 51.0", 6.0, 0.72);
    s.shade("M 1.0 37.4 C 5.0 42.0 6.0 48.0 5.6 53.0", 4.0, 0.60);
    s.folds("M -8.6 14.0 C -9.0 26.0 -6.0 38.0 2.6 52.0", "M -12.6 16.0 C -13.4 28.0 -20.0 42.0 -34.0 53.0", 12, 0.62, 1.0);
    s.folds("M 8.4 26.0 C 4.0 30.0 -1.4 31.4 -5.6 30.0", "M 9.8 29.4 C 6.0 34.4 0.0 36.6 -7.0 35.0", 3, 0.5, -1.0);
    s.fold("M -4.4 8.4 C -8.0 13.0 -8.6 20.0 -6.4 27.0", 0.5, -1.0);
    hem(s, "M -36.2 52.4 C -32.0 53.4 -28.0 54.8 -24.0 53.0 C -20.0 54.2 -14.0 55.6 -9.0 53.4 C -4.0 54.6 1.0 54.8 4.4 52.6 C 4.6 47.6 2.6 42.0 -0.6 37.6", 1.6, d.hem);
    held_hand(s, head.skin, d, hands, held);
    s.wash = wash;
    head.draw(s);
}

/// Wings and flying robe of an angel that comes from the left; the head is at 0, 0.
pub fn angel(s: &mut Sketch, head: &Head, d: &Dress, wing: [V; 3], hands: Hands, held: impl FnOnce(&mut Sketch)) {
    for (at, turn, k) in [([-7.0f32, 13.0f32], 0.42f32, 0.92f32), ([-9.0, 14.0], -0.22, 1.0)] {
        s.at(at, [k, k], turn, |s| feathers(s, wing));
    }
    let wash = std::mem::replace(&mut s.wash, CLOTH);
    // robe streaming out behind
    s.group();
    s.glass("M -4.6 6.6 C -9.0 8.0 -12.0 11.6 -12.6 16.0 C -14.0 24.0 -20.0 31.0 -29.0 36.0 C -38.0 41.0 -47.0 43.0 -54.0 42.0 C -51.0 45.0 -52.0 47.4 -56.0 49.0 C -50.0 51.0 -46.0 50.0 -43.0 52.0 C -34.0 53.0 -24.0 50.6 -15.0 46.0 C -5.0 41.0 5.0 34.0 9.0 26.0 C 10.4 19.0 9.4 12.6 5.6 9.4 C 4.4 8.2 3.0 7.4 2.0 6.8 C 0.0 9.4 -3.0 9.2 -4.6 6.6 Z", d.tunic);
    s.shade("M 8.0 28.0 C 0.0 38.0 -16.0 50.0 -44.0 52.0", 5.0, 0.6);
    s.folds("M -8.0 18.0 C -12.0 28.0 -24.0 38.0 -50.0 43.6", "M 6.0 27.0 C 0.0 36.0 -14.0 46.0 -40.0 50.4", 10, 0.6, 1.0);
    s.fold("M 0.6 10.2 C 1.6 15.0 1.8 20.0 1.0 26.0", 0.4, 1.0);
    hem(s, "M -4.4 7.8 C -2.8 10.2 0.4 10.4 2.2 8.0", 1.5, d.hem);
    s.group();
    s.glass("M -10.0 27.0 C -4.0 30.0 4.0 29.0 9.2 25.0 C 10.6 27.4 10.0 30.4 8.0 32.4 C 0.0 38.0 -8.0 36.6 -14.0 33.0 C -22.0 36.0 -32.0 34.0 -41.0 29.0 C -34.0 30.6 -26.0 29.4 -20.0 26.0 C -16.0 24.0 -13.0 25.0 -10.0 27.0 Z", d.mantle);
    s.folds("M 8.8 26.6 C 3.0 31.0 -6.0 32.0 -13.0 28.6 C -20.0 28.0 -28.0 31.6 -37.0 30.2", "M 7.6 31.4 C 0.0 36.0 -8.0 35.0 -14.6 31.6 C -22.0 34.0 -30.0 33.4 -38.0 30.6", 4, 0.5, 1.0);
    held_hand(s, head.skin, d, hands, held);
    s.wash = wash;
    head.draw(s);
}

/// One wing, raised, with its shoulder at 0, 0.
pub(crate) fn feathers(s: &mut Sketch, c: [V; 3]) {
    s.group();
    let n = 9;
    // long feathers, one lying over the next
    for i in 0..n {
        let t = i as f32 / (n - 1) as f32;
        let long = 40.0 - 17.0 * t;
        s.at([-3.0 - 7.0 * (1.0 - t), -8.0 * (1.0 - t)], [long / 40.0, 1.0], -2.0 - 1.1 * t, |s| {
            s.glass("M 0 -2.2 C 12 -3.6 28 -3.4 38 -1.6 C 40.6 -0.6 40.4 1.2 38 2.0 C 28 3.2 12 3.0 0 2.2 Z", c[(i % 2) as usize]);
            s.line("M 2 0 C 14 -0.6 28 -0.5 38 0.1", 0.28);
            for k in 0..9 {
                let x = 9.0 + 3.1 * k as f32;
                s.brush(&[[x, -0.3], [x + 3.4, -2.6]], 0.16, |t| 1.0 - 0.7 * t, 0.8);
                s.brush(&[[x, 0.1], [x + 3.2, 2.3]], 0.16, |t| 1.0 - 0.7 * t, 0.8);
            }
            s.shade("M 4 2.0 C 14 2.6 28 2.8 37 1.8", 1.8, 0.6);
        });
    }
    // short ones over their roots
    s.glass("M 2.0 3.0 C -4.0 2.0 -9.0 -3.0 -11.0 -9.0 C -13.0 -16.0 -11.6 -22.0 -8.0 -27.0 C -5.0 -29.4 -2.6 -27.0 -3.4 -23.0 C -5.0 -16.0 -2.0 -7.0 4.0 -1.0 Z", c[2]);
    for (r, m) in [(0.16f32, 5), (0.38, 6), (0.60, 6), (0.80, 5)] {
        for i in 0..m {
            let t = (i as f32 + 0.5) / m as f32;
            let p = [2.0 - 11.0 * t - 5.0 * r + 5.0 * t * t, 2.0 - 27.0 * t + 6.0 * (r - 0.5) * t];
            s.at(p, [1.0, 1.0], -2.2 + 0.5 * t, |s| s.line("M -1.2 -1.6 C 1.6 -1.6 1.8 1.4 -1.0 1.6", 0.22));
        }
    }
    s.shade("M 2.0 2.0 C -5.0 0.0 -10.0 -7.0 -11.0 -14.0", 3.0, 0.6);
}
