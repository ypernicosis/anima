// SPDX-License-Identifier: MPL-2.0
//! Cloth made the way cloth is made: fibres twisted into plies, plies into yarn, yarn crossed on a
//! loom; or fibres matted into felt.
//!
//! [`look`] is the cloth itself at any distance: height, colour, the lie of its fibres, and the
//! holes light comes through. The pattern lives in the crossings, so a stripe ends on a thread and
//! never inside one. Detail fades to its own average before it gets finer than the pixels. Hairs
//! that leave the surface are real strands and live in [`crate::strand`].
use crate::solid::{add, fbm3, hash, keep, lerp, mix, mul, noise, ss, three, unit};
use std::f32::consts::{PI, TAU};

type V = [f32; 3];
type P = [f32; 2];

/// Which warps pass over which wefts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bind {
    /// Over one, under one.
    Plain = 0,
    /// Over two, under two, stepping sideways: diagonal ribs.
    Twill = 1,
    /// Over four, under one: smooth.
    Satin = 2,
    /// Over three, under one, stepping sideways: denim.
    Jean = 3,
}

/// The coloured drawing, thread by thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Draft {
    /// One colour each way.
    Solid = 0,
    /// Black tent strip: undyed dark hair, a few pale warp stripes, stitched selvedges.
    Tent = 1,
    /// Bedouin band weave: warp stripes in five dyes, with bars and teeth picked out in pairs of warps.
    Sadu = 2,
    /// Broad stripes across the piece, as in a flat-woven rug.
    Bands = 3,
    /// Every thread spun from cut-up saris: a new colour every hand's breadth.
    Shreds = 4,
}

/// Loops drawn through loops instead of threads crossed: see [`crate::knit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Knit {
    /// Not knitted.
    No = 0,
    /// The smooth side: columns of Vs.
    Plain = 1,
    /// The same from behind: rows of bumps.
    Purl = 2,
    /// Two up, two down, drawn together: cuffs, necks and hems.
    Rib = 3,
    /// Ropes of six stitches that cross every eight rows, with moss stitch between them.
    Cable = 4,
    /// Smooth, with bands of stars, zigzags and seeds in three colours, stitch by stitch.
    Isle = 5,
}

/// A cloth: how it is made and what it is made of. Lengths in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cloth {
    /// How the threads cross.
    pub bind: Bind,
    /// The drawing.
    pub draft: Draft,
    /// Matted fibre and no threads at all: felt.
    pub felt: bool,
    /// Loops, not threads. Then `pitch` is a stitch, wide and high, and `yarn[0]` the yarn.
    pub knit: Knit,
    /// Between neighbouring warps, and neighbouring wefts.
    pub pitch: P,
    /// Hexagons of thread and air this wide, and no weave: 0 for none.
    pub net: f32,
    /// Hammered silver knotted into the net, after the drawing in [`assuit`]: 0 none, 1 a shawl, 2 hardly any net left.
    pub silver: f32,
    /// Pile standing on the cloth, and the width of the ribs it is cut into (0 = even).
    pub pile: f32,
    pub wale: f32,
    /// Thick places in the weft, 0 to 1.
    pub slub: f32,
    /// Holes worn through, 0 none to 1 many: the warps go first, the pale wefts hang on. See [`rip`].
    pub torn: f32,
    /// Thickness of the warp yarn and the weft yarn.
    pub yarn: P,
    /// Share of the bending the warp does: 1 = straight weft hidden under the warps (warp-faced),
    /// 0 = the other way about.
    pub crimp: f32,
    /// Plies to a yarn (1 = single), and turns to the metre.
    pub plies: f32,
    /// Turns of the plies round each other to the metre.
    pub twist: f32,
    /// Unevenness of the spinning, 0 mill yarn to 1 hand spindle.
    pub hand: f32,
    /// Thickness of a fibre.
    pub fibre: f32,
    /// Hairs lying loose over the surface, 0 to 1.
    pub nap: f32,
    /// Share of the crossings with a pinhole.
    pub gaps: f32,
    /// Linear colours of the warp, the weft and the odd fibre among them.
    pub dye: [V; 3],
    /// How many fibres have that odd colour.
    pub odd: f32,
    /// Strength of the pale edge that short hairs give, seen along the cloth.
    pub sheen: f32,
    /// How brightly a smooth fibre shines across its length: 0 wool, 1 silk satin.
    pub gloss: f32,
    /// Share of the light that falls on it and comes out behind.
    pub through: f32,
}

const BASE: Cloth = Cloth { bind: Bind::Plain, draft: Draft::Solid, felt: false, knit: Knit::No, pitch: [0.0005, 0.0005], net: 0.0, silver: 0.0, pile: 0.0, wale: 0.0, slub: 0.0, torn: 0.0, yarn: [0.00042, 0.00042], crimp: 0.5, plies: 1.0, twist: 700.0, hand: 0.3, fibre: 0.00002, nap: 0.1, gaps: 0.0, dye: [[0.55, 0.50, 0.40]; 3], odd: 0.0, sheen: 0.10, gloss: 0.0, through: 0.15 };

/// Cloths ready to use. The order is the number the shader knows them by: add at the end only.
pub const CLOTHS: [(&str, Cloth); 28] = [
    // Roof and walls of a Bedouin tent: two-ply goat hair off the spindle, so close in the warp that
    // the weft cannot be seen.
    ("goat hair", Cloth { draft: Draft::Tent, pitch: [0.00165, 0.0036], yarn: [0.0021, 0.0019], crimp: 1.0, plies: 2.0, twist: 150.0, hand: 0.9, fibre: 0.00008, nap: 0.55, gaps: 0.012, dye: [[0.030, 0.022, 0.017], [0.026, 0.019, 0.015], [0.30, 0.24, 0.17]], odd: 0.07, sheen: 0.10, through: 0.035, ..BASE }),
    ("sadu", Cloth { draft: Draft::Sadu, pitch: [0.0013, 0.0032], yarn: [0.00165, 0.0015], crimp: 1.0, plies: 2.0, twist: 230.0, hand: 0.6, fibre: 0.000032, nap: 0.35, dye: [[0.27, 0.022, 0.018], [0.05, 0.035, 0.028], [0.55, 0.40, 0.30]], odd: 0.03, sheen: 0.22, through: 0.04, ..BASE }),
    // The other way about: the wefts are beaten down until the warp is gone.
    ("kilim", Cloth { draft: Draft::Bands, pitch: [0.0034, 0.0012], yarn: [0.0015, 0.0016], crimp: 0.0, plies: 2.0, twist: 260.0, hand: 0.6, fibre: 0.00003, nap: 0.3, dye: [[0.45, 0.38, 0.27], [0.27, 0.030, 0.022], [0.5, 0.36, 0.27]], odd: 0.03, sheen: 0.22, through: 0.04, ..BASE }),
    ("linen", Cloth { pitch: [0.00062, 0.00066], yarn: [0.00052, 0.00054], hand: 0.7, nap: 0.12, gaps: 0.0, dye: [[0.52, 0.45, 0.33], [0.55, 0.48, 0.36], [0.40, 0.33, 0.22]], odd: 0.05, sheen: 0.05, through: 0.22, ..BASE }),
    ("canvas", Cloth { pitch: [0.00095, 0.0011], yarn: [0.00098, 0.00098], plies: 2.0, twist: 420.0, hand: 0.25, nap: 0.1, dye: [[0.62, 0.56, 0.45], [0.60, 0.54, 0.43], [0.45, 0.38, 0.28]], odd: 0.02, sheen: 0.06, through: 0.16, ..BASE }),
    ("wool twill", Cloth { bind: Bind::Twill, pitch: [0.0009, 0.00095], yarn: [0.00095, 0.00095], twist: 480.0, hand: 0.35, fibre: 0.000025, nap: 0.8, dye: [[0.055, 0.060, 0.075], [0.20, 0.20, 0.21], [0.38, 0.36, 0.33]], odd: 0.06, sheen: 0.30, through: 0.05, ..BASE }),
    ("felt", Cloth { felt: true, pitch: [0.004, 0.004], fibre: 0.00003, nap: 1.0, dye: [[0.36, 0.30, 0.22], [0.22, 0.17, 0.12], [0.62, 0.55, 0.44]], odd: 0.18, sheen: 0.35, through: 0.03, ..BASE }),
    ("sateen", Cloth { bind: Bind::Satin, pitch: [0.00028, 0.0004], yarn: [0.00031, 0.00031], twist: 900.0, hand: 0.05, nap: 0.0, dye: [[0.42, 0.035, 0.055], [0.38, 0.03, 0.05], [0.5, 0.06, 0.08]], sheen: 0.04, gloss: 1.0, through: 0.08, ..BASE }),
    // Coarse hopsack of a car seat of the seventies and eighties: thick pale yarns over dark ones.
    ("seat cloth", Cloth { pitch: [0.0024, 0.0021], yarn: [0.0024, 0.0022], crimp: 0.45, plies: 2.0, twist: 190.0, hand: 0.35, fibre: 0.00003, nap: 0.30, dye: [[0.055, 0.075, 0.115], [0.16, 0.20, 0.27], [0.30, 0.34, 0.40]], odd: 0.05, sheen: 0.12, through: 0.02, ..BASE }),
    // T-shirts: combed cotton, sixteen stitches to the centimetre.
    ("jersey", Cloth { knit: Knit::Plain, pitch: [0.00064, 0.00050], yarn: [0.00031, 0.00031], twist: 800.0, hand: 0.25, fibre: 0.000016, nap: 0.10, dye: [[0.60, 0.59, 0.56]; 3], sheen: 0.06, through: 0.20, ..BASE }),
    ("wool knit", Cloth { knit: Knit::Plain, dye: [[0.115, 0.175, 0.20], [0.115, 0.175, 0.20], [0.42, 0.42, 0.38]], ..SWEATER }),
    ("rib knit", Cloth { knit: Knit::Rib, ..SWEATER }),
    ("cable knit", Cloth { knit: Knit::Cable, ..SWEATER }),
    ("fair isle", Cloth { knit: Knit::Isle, dye: [[0.050, 0.070, 0.105], [0.62, 0.55, 0.42], [0.30, 0.055, 0.040]], odd: 0.0, ..SWEATER }),
    // Mohair on thick needles: one sees through it.
    ("loose knit", Cloth { knit: Knit::Plain, pitch: [0.0092, 0.0078], yarn: [0.0024, 0.0024], plies: 2.0, twist: 70.0, hand: 0.9, fibre: 0.00003, nap: 2.2, dye: [[0.50, 0.25, 0.22], [0.50, 0.25, 0.22], [0.75, 0.55, 0.50]], odd: 0.12, sheen: 0.55, through: 0.15, ..BASE }),
    ("hemp", Cloth { pitch: [0.00118, 0.00124], yarn: [0.00092, 0.00098], hand: 1.0, slub: 0.45, fibre: 0.00004, nap: 0.35, gaps: 0.35, dye: [[0.42, 0.335, 0.20], [0.45, 0.365, 0.23], [0.24, 0.175, 0.09]], odd: 0.10, sheen: 0.04, through: 0.12, ..BASE }),
    // Dupion: filament warps, knobbly wefts of another colour, so that folds change colour.
    ("silk", Cloth { pitch: [0.00022, 0.00036], yarn: [0.00020, 0.00034], crimp: 0.55, twist: 90.0, hand: 0.30, slub: 1.0, fibre: 0.000012, nap: 0.0, dye: [[0.52, 0.10, 0.13], [0.62, 0.24, 0.20], [0.7, 0.3, 0.3]], sheen: 0.03, gloss: 0.85, through: 0.12, ..BASE }),
    ("silk satin", Cloth { bind: Bind::Satin, pitch: [0.00016, 0.00024], yarn: [0.00018, 0.00018], twist: 60.0, hand: 0.03, fibre: 0.000012, nap: 0.0, dye: [[0.025, 0.22, 0.42], [0.02, 0.19, 0.37], [0.1, 0.3, 0.5]], sheen: 0.03, gloss: 1.0, through: 0.10, ..BASE }),
    ("recycled silk", Cloth { draft: Draft::Shreds, pitch: [0.0019, 0.0021], yarn: [0.0019, 0.0021], crimp: 0.50, plies: 2.0, twist: 150.0, hand: 1.0, slub: 0.45, fibre: 0.000022, nap: 0.7, dye: [[0.24, 0.03, 0.09], [0.24, 0.03, 0.09], [0.75, 0.52, 0.30]], odd: 0.05, sheen: 0.15, gloss: 0.55, through: 0.05, ..BASE }),
    ("rayon", Cloth { pitch: [0.00030, 0.00033], yarn: [0.00029, 0.00031], twist: 500.0, hand: 0.10, fibre: 0.000014, nap: 0.04, dye: [[0.05, 0.13, 0.12]; 3], sheen: 0.04, gloss: 0.35, through: 0.14, ..BASE }),
    ("denim", DENIM),
    ("ripped denim", Cloth { torn: 1.0, dye: [[0.115, 0.175, 0.29], [0.60, 0.60, 0.57], [0.52, 0.56, 0.60]], ..DENIM }),
    ("corduroy", Cloth { pile: 0.0011, wale: 0.0026, pitch: [0.0005, 0.0005], fibre: 0.000022, nap: 0.0, dye: [[0.22, 0.095, 0.030], [0.10, 0.045, 0.016], [0.36, 0.19, 0.08]], odd: 0.04, sheen: 0.55, through: 0.01, ..BASE }),
    // Woven, dense and short: near black where one looks into it, bright along the edges of folds.
    ("velvet", Cloth { pile: 0.0015, fibre: 0.000014, nap: 0.0, dye: [[0.115, 0.010, 0.035], [0.05, 0.004, 0.015], [0.30, 0.05, 0.10]], sheen: 0.95, through: 0.0, ..BASE }),
    // Knitted, longer and looser: it lies this way and that.
    ("velour", Cloth { pile: 0.0021, hand: 0.9, fibre: 0.000018, nap: 0.0, dye: [[0.035, 0.115, 0.125], [0.015, 0.055, 0.060], [0.12, 0.30, 0.32]], odd: 0.02, sheen: 0.75, through: 0.0, ..BASE }),
    ("fishnet", Cloth { net: 0.0085, yarn: [0.00055, 0.00055], plies: 2.0, twist: 900.0, hand: 0.15, nap: 0.0, dye: [[0.014, 0.013, 0.015]; 3], sheen: 0.10, gloss: 0.10, through: 0.0, ..BASE }),
    // Asyut in Egypt: cotton net with strips of silver folded through it and hammered flat.
    ("assuit", Cloth { net: 0.0021, silver: 1.0, yarn: [0.00036, 0.00036], hand: 0.4, nap: 0.0, dye: [[0.018, 0.016, 0.017]; 3], sheen: 0.10, through: 0.0, ..BASE }),
    ("assuit club", Cloth { net: 0.0021, silver: 2.0, yarn: [0.00036, 0.00036], hand: 0.4, nap: 0.0, dye: [[0.018, 0.016, 0.017]; 3], sheen: 0.10, through: 0.0, ..BASE }),
];

/// Indigo warps over white wefts; the dye stays at the skin of the yarn, so what is rubbed goes white.
const DENIM: Cloth = Cloth { bind: Bind::Jean, pitch: [0.00072, 0.00105], yarn: [0.00078, 0.00086], crimp: 0.72, twist: 520.0, hand: 0.75, slub: 0.25, fibre: 0.00002, nap: 0.12, dye: [[0.030, 0.055, 0.125], [0.58, 0.57, 0.53], [0.30, 0.38, 0.48]], odd: 0.05, sheen: 0.06, through: 0.02, ..BASE };

/// Undyed wool of a fisherman's sweater: four plies, five stitches to the inch.
const SWEATER: Cloth = Cloth { pitch: [0.0046, 0.0036], yarn: [0.0021, 0.0021], plies: 4.0, twist: 85.0, hand: 0.45, fibre: 0.000026, nap: 0.55, dye: [[0.60, 0.52, 0.38], [0.60, 0.52, 0.38], [0.36, 0.28, 0.18]], odd: 0.03, sheen: 0.25, through: 0.05, ..BASE };

/// A cloth by name.
pub fn cloth(name: &str) -> Option<Cloth> {
    CLOTHS.iter().find(|c| c.0 == name).map(|c| c.1)
}

impl Cloth {
    /// Can one see through it between the threads?
    pub fn cover_open(&self) -> bool {
        self.net > 0.0 || self.torn > 0.0 || (self.knit != Knit::No && self.yarn[0] < 0.34 * self.pitch[0])
    }
}

/// Where one looks. `uv` in metres: x across the piece (along the weft), y along the warp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// Place on the cloth.
    pub uv: P,
    /// Width of a pixel there.
    pub px: f32,
    /// Number of the piece.
    pub seed: u32,
    /// Width of the piece from selvedge to selvedge, for drafts that know it; 0 = endless.
    pub width: f32,
    /// Trodden and rubbed: 0 new, 1 threadbare.
    pub wear: f32,
    /// Worn through, wherever the wearer wants it: 0 whole, 1 open. Edges fray by themselves.
    pub rip: f32,
}
impl Default for Spot {
    fn default() -> Self {
        Self { uv: [0.0; 2], px: 0.0001, seed: 1, width: 0.0, wear: 0.0, rip: 0.0 }
    }
}

/// What is there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weft {
    /// Linear colour, without any shadow in it.
    pub albedo: V,
    /// Height over the middle of the cloth.
    pub height: f32,
    /// How open to the sky, 0 to 1: the gaps between threads are dark.
    pub open: f32,
    /// 1 cloth, 0 a hole.
    pub cover: f32,
    /// Roughness, grown by the relief too fine to see.
    pub rough: f32,
    /// The way the fibres lie, a unit vector over `uv`.
    pub along: P,
    /// Hammered metal here, 0 to 1.
    pub metal: f32,
    /// Which thread, for picking: warps count up from 0, wefts down from -1; 0 for felt.
    pub thread: i32,
}

fn lift(b: Bind, i: i32, j: i32) -> f32 {
    let up = match b {
        Bind::Plain => (i + j).rem_euclid(2) == 0,
        Bind::Twill => (i + j).rem_euclid(4) < 2,
        Bind::Satin => (i * 2 + j).rem_euclid(5) != 0,
        Bind::Jean => (i - j).rem_euclid(4) != 0,
    };
    if up { 1.0 } else { -1.0 }
}
/// How often the warp is on top.
fn face(b: Bind) -> f32 {
    match b {
        Bind::Satin => 0.8,
        Bind::Jean => 0.86,
        _ => 0.5,
    }
}

const SAND: V = [0.27, 0.185, 0.105];
const BONE: V = [0.58, 0.50, 0.37];
const SAFFRON: V = [0.46, 0.225, 0.028];
const INDIGO: V = [0.022, 0.050, 0.125];
const PINE: V = [0.022, 0.085, 0.040];
const SOOT: V = [0.020, 0.015, 0.013];

/// Colours of the even warps, the odd warps and the wefts at a place, before the spinning.
pub(crate) fn dyes(c: &Cloth, uv: P, width: f32, seed: u32) -> [V; 3] {
    let [a, b, _] = c.dye;
    match c.draft {
        // the colours of the saris come with the thread, in `woven`
        Draft::Solid | Draft::Shreds => [a, a, b],
        Draft::Tent => {
            // most strips are plain; some carry a pair of pale stripes with checked edges
            let h = hash(seed as i32, 5, 91);
            if h % 5 < 2 {
                return [a, a, b];
            }
            let w = if width > 0.0 { width } else { 0.65 };
            let x = (uv[0].rem_euclid(w) / w - lerp(0.30, 0.70, unit(h.rotate_left(9)))).abs() * w;
            let n = lerp(0.018, 0.060, unit(h.rotate_left(17)));
            let pale = mix(SAND, BONE, unit(h.rotate_left(23)) * 0.6);
            if x < n { [pale, pale, b] } else if x < n + 0.010 { [pale, a, b] } else { [a, a, b] }
        }
        Draft::Sadu => {
            // bands across the width, mirrored about the middle, a repeat every 32 cm
            let x = ((uv[0] / 0.32).rem_euclid(1.0) - 0.5).abs() * 0.32;
            let row = (uv[1] / c.pitch[1] - 0.5).floor() as i32;
            let col = (uv[0] / c.pitch[0]).floor() as i32;
            // in the middle, lozenges drawn by swapping pairs of warps
            if x < 0.040 {
                let y = ((uv[1] / 0.080).rem_euclid(1.0) - 0.5).abs() * 0.080;
                let d = x + y;
                let on = (0.014..0.024).contains(&d) || d < 0.006 || (d > 0.040 && d < 0.050);
                return if on { [BONE, BONE, b] } else { [SOOT, SOOT, b] };
            }
            if x < 0.046 {
                return [SAFFRON, SAFFRON, b];
            }
            if x < 0.074 {
                return [a, a, b];
            }
            if x < 0.086 {
                // bars: one shed one colour, the other shed the other
                return [BONE, SOOT, b];
            }
            if x < 0.110 {
                return [SOOT, SOOT, b];
            }
            if x < 0.116 {
                return [PINE, PINE, b];
            }
            if x < 0.134 {
                // teeth, eight picks deep
                let t = (row.div_euclid(2)).rem_euclid(8);
                let t = (t - 4).abs();
                return if (col - ((if uv[0].rem_euclid(0.32) < 0.16 { 0.016 } else { 0.304 }) / c.pitch[0]) as i32).rem_euclid(14) < 3 * t { [INDIGO, INDIGO, b] } else { [a, a, b] };
            }
            [a, a, b]
        }
        Draft::Bands => {
            let y = (uv[1] / 0.42).rem_euclid(1.0) * 0.42;
            let w = if y < 0.12 {
                b
            } else if y < 0.13 || (0.19..0.20).contains(&y) {
                BONE
            } else if y < 0.19 {
                INDIGO
            } else if y < 0.30 {
                b
            } else if y < 0.31 || (0.35..0.36).contains(&y) {
                SOOT
            } else if y < 0.35 {
                SAFFRON
            } else {
                b
            };
            [a, a, w]
        }
    }
}

/// Bent hairs strewn over a cell: height of the topmost, 0 to 1 (-1 none), its random number,
/// the way it lies, and how far from its middle line. `r` is half a hair in cells.
fn strewn(q: P, n: i32, r: f32, seed: i32) -> (f32, f32, P) {
    let c = q.map(|v| v.floor());
    let mut best = (-1.0f32, 0.0f32, [1.0f32, 0.0]);
    for k in 0..9 {
        let cell = [c[0] + (k % 3 - 1) as f32, c[1] + (k / 3 - 1) as f32];
        for m in 0..n {
            let h = hash(cell[0] as i32, cell[1] as i32, seed + m);
            let [a, b, t] = three(h);
            let [turn, bend, up] = three(h.wrapping_mul(0x9e37_79b1) ^ (h >> 13));
            let (s, co) = (turn * TAU).sin_cos();
            let d = [q[0] - cell[0] - a, q[1] - cell[1] - b];
            let x = d[0] * co + d[1] * s;
            let y = d[1] * co - d[0] * s;
            // a curl, with a finer crimp on it
            let k1 = (bend - 0.5) * 2.4;
            let line = k1 * (x * x - 0.2) + 0.05 * (x * 9.0 + t * TAU).sin();
            let slope = 2.0 * k1 * x + 0.45 * (x * 9.0 + t * TAU).cos();
            let off = (y - line).abs() / (1.0 + slope * slope).sqrt();
            if x.abs() < 0.95 && off < r {
                let z = up + 0.10 * (1.0 - (off / r).powi(2)).sqrt() - 0.35 * x.abs();
                if z > best.0 {
                    let l = (1.0 + slope * slope).sqrt();
                    best = (z.max(0.0), t, [(co - s * slope) / l, (s + co * slope) / l]);
                }
            }
        }
    }
    best
}

pub(crate) struct Raw {
    pub c: V,
    pub h: f32,
    pub open: f32,
    pub cover: f32,
    pub along: P,
    pub thread: i32,
}

/// One yarn lying along `s` metres, `d` from -1 to 1 across it, `r` its half thickness here and `r0` as spun. Gives the
/// colour, the relief of the plies and hairs (m), and the slope of the hairs against the yarn.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spun(c: &Cloth, dye: V, d: f32, s: f32, r: f32, r0: f32, id: i32, seed: u32, px: f32) -> (V, f32, f32) {
    let phi = d.clamp(-1.0, 1.0).asin();
    let lot = unit(hash(id, seed as i32, 311));
    let slow = noise([s * 23.0, id as f32 * 3.7, 0.5]);
    let mut col = mul(dye, 1.0 + 0.34 * c.hand * (lot - 0.5) + 0.20 * c.hand * slow);
    let mut h = 0.0;
    let mut lean = c.twist * r0 * 1.2;
    if c.plies > 1.5 {
        let turns = (phi / TAU + c.twist * s + lot) * c.plies;
        let q = turns - turns.floor();
        let round = (1.0 - (2.0 * q - 1.0).powi(2)).max(0.0).sqrt();
        let k = keep(2.0 * r, px);
        h += k * 0.30 * r * (round - 1.0);
        let ply = unit(hash(turns.floor() as i32 & 1, id, 17));
        col = mul(col, 1.0 + k * (0.24 * (ply - 0.5) - 0.38 * (1.0 - round).powi(2)));
        lean = c.twist * TAU * r0 * 0.55;
    }
    // hairs, almost along the yarn; coarse bundles first
    let across = phi * r0 - lean * s;
    let own = id as f32 * 1.37 + seed as f32 * 0.31;
    let kb = keep(c.fibre * 10.0, px);
    let kf = keep(c.fibre * 2.6, px);
    if kb > 0.0 {
        let n = noise([across / (c.fibre * 5.0), s / (c.fibre * 90.0), own]);
        h += kb * 1.5 * c.fibre * n;
        col = mul(col, 1.0 + 0.42 * kb * n);
    }
    let w = c.fibre * 1.3;
    let odd = if kf > 0.0 {
        let n = noise([across / w, s / (c.fibre * 70.0), own + 9.0]);
        h += kf * 0.9 * c.fibre * n;
        col = mul(col, 1.0 + 0.45 * kf * n);
        let pick = noise([across / (w * 1.5), s / (c.fibre * 220.0), own + 31.0]);
        let t = 0.08 - 0.118 * c.odd.max(1e-4).ln(); // so much of the noise lies above
        lerp(c.odd, ss(t - 0.06, t + 0.06, pick), kf)
    } else {
        c.odd
    };
    (mix(col, c.dye[2], odd), h, lean)
}

/// How much thicker weft `j` is at `u` than it was meant to be.
fn knob(c: &Cloth, u: f32, j: i32, s: f32) -> f32 {
    if c.slub <= 0.0 {
        return 0.0;
    }
    c.slub * (1.6 * ss(0.30, 0.75, noise([u * 34.0, j as f32 * 7.31, s + 21.0])) - 0.08)
}

/// Dyes of old saris, strongest first.
const SARIS: [V; 10] = [[0.30, 0.012, 0.085], [0.13, 0.012, 0.16], [0.42, 0.020, 0.020], [0.012, 0.20, 0.20], [0.55, 0.13, 0.010], [0.030, 0.045, 0.26], [0.40, 0.035, 0.20], [0.60, 0.33, 0.030], [0.035, 0.17, 0.040], [0.50, 0.40, 0.30]];
fn shred(s: f32, id: i32, seed: u32) -> V {
    // pieces a hand's breadth long, teased into each other at the ends
    let at = s / 0.085 + unit(hash(id, seed as i32, 71)) * 9.0 + 0.4 * noise([s * 50.0, id as f32 * 1.9, 3.0]);
    let pick = |k: i32| {
        let h = hash(k, id, 1300 + seed as i32);
        let t = unit(h);
        mul(SARIS[((t * t * 10.0) as usize).min(9)], 0.75 + 0.6 * unit(h.rotate_left(13)))
    };
    let k = at.floor();
    mix(pick(k as i32), pick(k as i32 + 1), ss(0.78, 1.0, at - k))
}
/// What all of them come to.
const SARI_MEAN: V = [0.29, 0.092, 0.105];

/// How worn through ripped jeans are at a place, 0 whole to 1 open: torn across, a hand wide, every
/// so often. Anything else may ask for its own holes with [`Spot::rip`].
pub fn rip(uv: P, seed: u32) -> f32 {
    let size = [0.21, 0.15];
    let c = [(uv[0] / size[0]).floor(), (uv[1] / size[1]).floor()];
    let mut most = 0.0f32;
    for k in 0..9 {
        let cell = [c[0] + (k % 3 - 1) as f32, c[1] + (k / 3 - 1) as f32];
        let h = hash(cell[0] as i32, cell[1] as i32, 5100 + seed as i32);
        let [x, y, t] = three(h);
        if t < 0.35 {
            continue;
        }
        let wide = 0.030 + 0.045 * (t - 0.35);
        let d = [(uv[0] - (cell[0] + 0.2 + 0.6 * x) * size[0]) / wide, (uv[1] - (cell[1] + 0.2 + 0.6 * y) * size[1]) / (wide * 0.48)];
        let e = d[0].hypot(d[1]) + 0.16 * noise([uv[0] * 90.0, uv[1] * 90.0, t]) + 0.09 * noise([uv[0] * 420.0, uv[1] * 420.0, t]);
        most = most.max(1.0 - 0.5 * e);
    }
    most.clamp(0.0, 1.0)
}

/// Cloth worn through where `r` is above a half: warps end there, wefts mostly hang on, and the
/// ends of the warps stand round the hole as a pale blue fringe.
fn ripped(c: &Cloth, a: &Spot, whole: Raw, r: f32) -> Raw {
    let [pw, pf] = c.pitch;
    let (u, v) = (a.uv[0], a.uv[1]);
    let near = keep(2.0 * pf, a.px);
    let mut o = whole;
    // rubbed pale round it
    let pale = ss(0.22, 0.50, r);
    o.c = mix(o.c, mix(c.dye[1], c.dye[2], 0.25), 0.34 * pale * pale);
    let i = (u / pw).floor() as i32;
    let end = 0.50 + 0.035 * (unit(hash(i, (v / 0.03) as i32, 5200)) - 0.5) * near;
    if r > end {
        // wefts, slack now and in bunches; some snapped
        let sag = 0.0011 * noise([u * 120.0, v * 260.0, 3.0]) + 0.0006 * noise([u * 420.0, v * 500.0, 8.0]);
        let j = ((v + sag) / pf).floor() as i32;
        let d = ((v + sag) / pf - j as f32 - 0.5) * 2.0 / 0.80;
        let snap = unit(hash(j, 0, 5300));
        let bunch = noise([v * 330.0, 0.02 * u, 5.0]);
        let kept = snap + 0.45 * bunch > 0.30 + 0.75 * (r - 0.5);
        let white = mul(c.dye[1], 1.12);
        if near > 0.0 && kept && d.abs() < 1.0 {
            let (col, fine, lean) = spun(c, white, d, u, 0.5 * c.yarn[1], 0.5 * c.yarn[1], -1 - j, a.seed, a.px);
            let l = (1.0 + lean * lean).sqrt();
            o = Raw { c: col, h: -0.0003 + 0.00025 * (1.0 - d * d).sqrt() + fine, open: 0.92 - 0.35 * d.abs().powi(3), cover: 1.0, along: [1.0 / l, lean / l], thread: -1 - j };
        } else {
            o = Raw { c: white, h: -0.0005, open: 0.85, cover: 0.55 * (1.0 - near), ..o };
        }
    }
    // the fringe: ends of warps, curled over the edge
    let k = keep(0.00012, a.px);
    let edge = ss(0.36, 0.47, r) * ss(0.70, 0.56, r);
    if edge > 0.0 {
        let cell = 0.0026;
        let (z, t, way) = strewn([u / cell, v / cell], (1.0 + 11.0 * edge) as i32, 0.00006 / cell, 5400);
        if z >= 0.0 && k > 0.0 {
            let tone = mix(mul(c.dye[0], 2.6), c.dye[1], ss(0.25, 0.75, t));
            o = Raw { c: mix(o.c, tone, k), h: lerp(o.h, 0.0004 + 0.0005 * z, k), open: lerp(o.open, 0.95, k), cover: o.cover.max(k), along: way, thread: o.thread };
        } else {
            o.cover = o.cover.max(0.7 * edge * (1.0 - k));
        }
    }
    o
}

/// Which knots of an Asyut shawl are silver, by mesh of the net: bands of pyramids, lozenges, trees
/// and zigzags between rulings, as they have been drawn since the twenties.
pub fn assuit(i: i32, j: i32) -> bool {
    let r = j.rem_euclid(64);
    let x = (i.rem_euclid(24) - 12).abs();
    match r {
        0 | 2 | 22 | 24 | 44 | 46 => true,
        // pyramids filled with every other knot, a lozenge on each tip
        4..=20 => {
            let y = r - 4;
            let side = 11 - y;
            x == side || (x < side && (y == 0 || (i + j).rem_euclid(2) == 0)) || (y >= 12 && x + (y - 14).abs() == 2) || (x == 12 && y > 6 && y % 2 == 0)
        }
        // trees: a stem, branches going up
        26..=42 => {
            let y = r - 26;
            let near = x.min(12 - x);
            if x < 7 { x == 0 || (y > 3 && y < 15 && (y - x).rem_euclid(4) == 0 && x < 8 - (y - 9).abs() / 2) } else { near + (y - 8).abs() == 3 || (near == 0 && y % 3 == 0) }
        }
        // zigzags, two and two
        48..=62 => {
            let z = (i.rem_euclid(12) - 6).abs();
            let y = r - 50;
            y == z || y == z + 1 || y == z + 4
        }
        _ => false,
    }
}

/// Net: threads round hexagons, and silver on its crossings.
fn netted(c: &Cloth, a: &Spot) -> (Raw, f32) {
    let s = a.seed as f32 * 0.713;
    let w = c.net;
    let (u, v) = (a.uv[0], a.uv[1]);
    let pull = 0.07 * w * c.hand;
    let p = [u + pull * noise([u / w * 0.8, v / w * 0.8, s]), v + pull * noise([u / w * 0.8, v / w * 0.8, s + 4.0])];
    // the hexagon one is in: rows half a mesh apart
    let row = w * 0.75f32.sqrt();
    let mut best = [(9.0f32, [0.0f32; 2], [0i32; 2]); 2];
    let j0 = (p[1] / row).round() as i32;
    for j in j0 - 1..=j0 + 1 {
        let o = 0.5 * (j & 1) as f32;
        let i0 = (p[0] / w - o).floor() as i32;
        for i in i0..=i0 + 1 {
            let d = [p[0] - (i as f32 + o) * w, p[1] - j as f32 * row];
            let l = d[0].hypot(d[1]);
            if l < best[0].0 {
                best = [(l, d, [i, j]), best[0]];
            } else if l < best[1].0 {
                best[1] = (l, d, [i, j]);
            }
        }
    }
    let [(_, a0, cell), (_, a1, _)] = best;
    let g = [a0[0] - a1[0], a0[1] - a1[1]];
    let l = g[0].hypot(g[1]).max(1e-9);
    let e = [g[0] / l, g[1] / l];
    // metres to the border between two meshes, and along it
    let off = -0.5 * ((a0[0] + a1[0]) * e[0] + (a0[1] + a1[1]) * e[1]);
    let run = a0[1] * e[0] - a0[0] * e[1];
    let r = 0.5 * c.yarn[0];
    let near = keep(4.0 * r, a.px);
    let cover = (4.0 * r / w).min(0.9);
    let mut o = Raw { c: c.dye[0], h: 0.0, open: 0.8, cover, along: [1.0, 0.0], thread: 0 };
    // knots pull the corners together
    let knot = ss(0.42, 0.62, run.abs() / (0.577 * w));
    let t = off.abs() / (r * (1.0 + 0.9 * knot));
    if near > 0.0 {
        o.cover = lerp(cover, ss(1.0 + a.px / r, 1.0 - 0.5 * a.px / r, t), near);
        if t < 1.0 {
            let id = cell[0] * 31 + cell[1];
            let (col, fine, lean) = spun(c, c.dye[0], (off / r).clamp(-1.0, 1.0), run, r, r, id, a.seed, a.px);
            let m = (1.0 + lean * lean).sqrt();
            o.c = mix(o.c, col, near);
            o.h = near * (r * (1.0 - t * t).sqrt() * (1.0 + 0.6 * knot) + fine);
            o.open = 0.95 - 0.35 * t.powi(3);
            o.along = [(-e[1] - lean * e[0]) / m, (e[0] - lean * e[1]) / m];
            o.thread = id;
        }
    }
    let mut metal = 0.0;
    if c.silver > 0.0 {
        let [i, j] = cell;
        let h = hash(i, j, 6100 + a.seed as i32);
        let on = assuit(i, j) != (c.silver > 1.5 && (j.rem_euclid(64) > 3) && j.rem_euclid(22) > 2) && unit(h.rotate_left(5)) > 0.02;
        let share = if c.silver > 1.5 { 0.70 } else { 0.40 };
        const SILVER: V = [0.88, 0.85, 0.78];
        let k = keep(1.6 * w, a.px);
        if on && k > 0.0 {
            // a strip folded over itself and hammered: a lozenge with a crease, each a little askew
            let turn = 0.5 * (unit(h) - 0.5);
            let q = [a0[0] + turn * a0[1], a0[1] - turn * a0[0]];
            let m = (q[0].abs() * 1.02 + q[1].abs() * 0.92) / (0.62 * w);
            let on = ss(1.0 + 0.5 * a.px / w, 0.92 - 0.5 * a.px / w, m);
            let tilt = [unit(h.rotate_left(9)) - 0.5, unit(h.rotate_left(17)) - 0.5];
            let dent = noise([u / w * 3.1, v / w * 3.1, s + 9.0]);
            let height = c.yarn[0] + 0.26 * (tilt[0] * q[0] + tilt[1] * q[1]) + 0.035 * w * dent - 0.10 * (q[0] * 0.8 + q[1] * 0.6).abs() - 0.05 * w * m.powi(4);
            metal = on * k;
            let tarnish = 0.80 + 0.20 * unit(h.rotate_left(23)) - 0.25 * ss(0.75, 1.0, m);
            o = Raw { c: mix(o.c, mul(SILVER, tarnish), metal), h: lerp(o.h, height, metal), open: lerp(o.open, 0.97, metal), cover: o.cover.max(metal), along: o.along, thread: o.thread };
        }
        let far = (1.0 - k) * share;
        metal = metal.max(far);
        o.c = mix(o.c, mul(SILVER, 0.85), far);
        o.cover += (1.0 - o.cover) * far;
    }
    (o, metal)
}

/// Standing pile: tips lit, deep between them; cut into ribs for corduroy.
fn piled(c: &Cloth, a: &Spot) -> Raw {
    let s = a.seed as f32 * 0.713;
    let (u, v) = (a.uv[0], a.uv[1]);
    let mut tip = 1.0f32; // how much of the pile stands here
    let mut lean = 0.0;
    let near = keep(c.wale, a.px);
    let mut o = Raw { c: c.dye[0], h: 0.0, open: 0.86, cover: 1.0, along: [0.0, 1.0], thread: 0 };
    if c.wale > 0.0 {
        let x = u / c.wale + 0.035 * noise([u / c.wale, v * 90.0, s]);
        let d = (x - x.floor() - 0.5) * 2.0;
        let e = d.abs() + 0.05 * noise([u * 5000.0, v * 3200.0, s + 2.0]);
        tip = lerp(0.72, (1.0 - (e.max(0.0) / 0.90).powf(3.2)).max(0.0).sqrt(), near);
        lean = d * near;
        o.thread = x.floor() as i32;
    }
    // brushed one way here, another there
    let stroke = noise([u * 16.0, v * 11.0, s]) + 0.5 * noise([u * 47.0, v * 31.0, s + 3.0]);
    let tuft = c.fibre * 18.0;
    let k = keep(2.0 * tuft, a.px);
    let kf = keep(4.0 * c.fibre, a.px);
    let clump = noise([u / tuft, v / tuft * 0.75, s + 5.0]) + 0.5 * noise([u / tuft * 2.3, v / tuft * 2.0, s + 6.0]);
    let grain = noise([u / (c.fibre * 1.8), v / (c.fibre * 3.0), s + 7.0]);
    let up = (0.62 + 0.30 * k * clump + 0.26 * kf * grain).clamp(0.0, 1.0);
    let floor = ss(0.0, 0.35, tip);
    let body = mix(c.dye[1], c.dye[0], up * 1.35);
    let odd = if grain * kf > 0.42 { 0.5 } else { 0.0 };
    o.c = mix(mul(c.dye[1], 0.9), mix(body, c.dye[2], odd * 0.35 + 0.10 * c.hand * stroke.max(0.0)), floor);
    o.h = c.pile * (0.85 * tip * near + 0.10 * k * clump * tip + 0.05 * kf * grain) + 0.00008 * stroke;
    o.open = lerp(0.18, 0.58 + 0.40 * up, floor.powf(0.7)) * (1.0 + 0.10 * c.hand * stroke);
    let l = (1.0 + (0.6 * lean + 0.8 * stroke).powi(2)).sqrt();
    o.along = [(0.6 * lean + 0.8 * stroke) / l, 1.0 / l];
    o
}

fn woven(c: &Cloth, a: &Spot) -> Raw {
    let [pw, pf] = c.pitch;
    let (rw, rf) = (0.5 * c.yarn[0], 0.5 * c.yarn[1]);
    let bow = (rw + rf) * 0.40;
    let (aw, af) = (bow * c.crimp, bow * (1.0 - c.crimp));
    let s = a.seed as f32 * 0.713;
    let near = keep(2.0 * pw.min(pf), a.px);
    let [even, odd, weft] = dyes(c, a.uv, a.width, a.seed);
    // the average, for afar: what the face shows of each
    let top = if c.crimp > 0.8 { 0.985 } else if c.crimp < 0.2 { 0.015 } else { face(c.bind) };
    let drift = 1.0 + 0.10 * c.hand * noise([a.uv[0] * 90.0, a.uv[1] * 7.0, s]) + 0.10 * c.hand * noise([a.uv[0] * 6.0, a.uv[1] * 60.0, s + 5.0]);
    let (even, odd, weft) = if c.draft == Draft::Shreds { (SARI_MEAN, SARI_MEAN, SARI_MEAN) } else { (even, odd, weft) };
    let far = mix(mul(mix(mix(weft, mix(even, odd, 0.5), top), c.dye[2], c.odd), drift), c.dye[2], 0.05 * c.nap);
    let warpwise = top > 0.5;
    let mut out = Raw { c: far, h: 0.0, open: 0.80, cover: 1.0 - 0.012 * c.gaps, along: if warpwise { [0.0, 1.0] } else { [1.0, 0.0] }, thread: 0 };
    if near <= 0.0 {
        return out;
    }
    let (u, v) = (a.uv[0], a.uv[1]);
    let loose = 0.16 * c.hand;
    let mut z = -1.0f32;
    let mut hit = (false, 0i32, 0.0f32, 0.0f32); // warp?, number, across, half thickness
    let i0 = (u / pw).floor() as i32;
    for k in -1..=1 {
        let i = i0 + k;
        let x = (i as f32 + 0.5 + loose * noise([v * 60.0, i as f32 * 5.3, s])) * pw;
        let r = rw * (1.0 + 0.24 * c.hand * noise([v * 38.0, i as f32 * 2.9, s + 3.0]));
        let j = v / pf - 0.5;
        let j0 = j.floor();
        let t = 0.5 - 0.5 * (PI * (j - j0)).cos();
        let b = lerp(lift(c.bind, i, j0 as i32), lift(c.bind, i, j0 as i32 + 1), t);
        // beaten tight, a thread spreads over the one it crosses and is squeezed where it dives
        let r = r * (1.0 + 0.42 * b * c.crimp);
        let d = (u - x) / r;
        if d.abs() < 1.0 {
            let h = aw * b + rw * 0.75 * (1.0 - d * d).sqrt();
            if h > z {
                z = h;
                hit = (true, i, d, r);
            }
        }
    }
    let j0 = (v / pf).floor() as i32;
    for k in -1..=1 {
        let j = j0 + k;
        let y = (j as f32 + 0.5 + loose * noise([u * 60.0, j as f32 * 4.1, s + 7.0])) * pf;
        let r = rf * (1.0 + 0.24 * c.hand * noise([u * 38.0, j as f32 * 3.3, s + 11.0])) * (1.0 + knob(c, u, j, s));
        let i = u / pw - 0.5;
        let i0 = i.floor();
        let t = 0.5 - 0.5 * (PI * (i - i0)).cos();
        let b = lerp(lift(c.bind, i0 as i32, j), lift(c.bind, i0 as i32 + 1, j), t);
        let r = r * (1.0 - 0.42 * b * (1.0 - c.crimp));
        let d = (v - y) / r;
        if d.abs() < 1.0 {
            let h = -af * b + rf * 0.75 * (1.0 - d * d).sqrt();
            if h > z {
                z = h;
                hit = (false, j, d, r);
            }
        }
    }
    if z <= -1.0 {
        // between the threads
        return Raw { c: far, h: -(rw + rf), open: 0.3, cover: 1.0 - near, along: out.along, thread: 0 };
    }
    let (warp, n, d, r) = hit;
    let mut dye = if warp { if n.rem_euclid(2) == 0 { even } else { odd } } else { weft };
    let (sc, id) = if warp { (v, n) } else { (u, -1 - n) };
    if c.draft == Draft::Shreds {
        dye = shred(sc, id, a.seed);
    }
    let (col, fine, lean) = spun(c, dye, d, sc, r, if warp { rw } else { rf }, id, a.seed, a.px);
    // depth below the crests
    let crest = aw.max(af) + 0.75 * rw.max(rf);
    let deep = ((crest - z) / (1.9 * bow + 0.2 * rw)).clamp(0.0, 1.0);
    let open = (1.0 - 0.80 * deep.powf(1.4)) * (1.0 - 0.35 * d.abs().powi(4));
    let l = (1.0 + lean * lean).sqrt();
    let along = if warp { [lean / l, 1.0 / l] } else { [1.0 / l, lean / l] };
    // a pinhole where two warps part over the bend of the weft
    let g = hash((u / pw - 0.5).floor() as i32, (v / pf - 0.5).floor() as i32, 71 + a.seed as i32);
    let mut cover = 1.0;
    if unit(g) < c.gaps {
        let q = [(u / pw - 0.5).rem_euclid(1.0) - 0.5, ((v / pf - 0.5).rem_euclid(1.0) - 0.5) * pf / pw];
        let e = (q[0] * 1.9).hypot(q[1] * 0.8) + 0.06 * noise([u * 9000.0, v * 9000.0, 1.0]);
        cover = ss(0.10, 0.18 + 0.5 * a.px / pw, e / (0.6 + unit(g.rotate_left(13))));
    }
    out.c = mix(far, col, near);
    out.h = near * (z + fine);
    out.open = lerp(out.open, open, near);
    out.cover = lerp(out.cover, cover, near);
    out.along = along;
    out.thread = id;
    out
}

fn felted(c: &Cloth, a: &Spot) -> Raw {
    let (u, v) = (a.uv[0], a.uv[1]);
    let s = a.seed as f32 * 0.713;
    // clouds of the wool as it was carded, pulled and swirled by the wetting
    let w = [u * 55.0, v * 55.0, s];
    let q = [u * 28.0 + 0.9 * noise(w), v * 28.0 + 0.9 * noise(add(w, [5.0, 9.0, 0.0])), s + 2.0];
    let cloud = ss(-0.55, 0.65, fbm3(q));
    let lump = noise([u * 260.0, v * 260.0, s + 4.0]) * keep(0.004, a.px);
    let lay = 0.00040 * noise([u * 90.0, v * 90.0, s + 6.0]) + 0.00026 * lump;
    let base = mix(c.dye[1], c.dye[0], cloud);
    let far = mix(base, c.dye[2], c.odd * 0.6);
    let mut out = Raw { c: far, h: lay, open: 0.88, cover: 1.0, along: [std::f32::consts::FRAC_1_SQRT_2; 2], thread: 0 };
    let mut base = base;
    // The hairs mat in locks: wisps a finger's breadth long that swirl, cross and sink into each
    // other, small ones over large ones, with dark pits between.
    for l in 0..2 {
        let cell = [0.015, 0.0065][l];
        let r = [0.00065, 0.00024][l];
        let kl = keep(r * 3.0, a.px);
        if kl > 0.0 {
            let p = [(u + 0.0016 * noise([u * 210.0, v * 210.0, s + 12.0])) / cell + s, (v + 0.0016 * noise([u * 210.0, v * 210.0, s + 17.0])) / cell - s];
            let (z, t, _) = strewn(p, [8, 9][l], r / cell, 400 + 50 * l as i32);
            let up = if z >= 0.0 { z.min(1.0) } else { 0.0 };
            let tone = if z >= 0.0 { 0.86 + 0.24 * t } else { 0.82 };
            base = mul(base, 1.0 + kl * (tone - 0.96));
            out.c = mul(out.c, 1.0 + kl * (tone - 0.96));
            out.h += kl * r * [0.16, 0.34][l] * (up - 0.5);
            out.open += kl * (0.10 * up - 0.07);
        }
    }
    let pit = out.open;
    let k = keep(c.fibre * 5.0, a.px);
    let kb = keep(c.fibre * 22.0, a.px);
    if kb > 0.0 {
        let n = noise([q[0] * 60.0, q[1] * 60.0, s + 8.0]) + 0.6 * noise([u * 2900.0, v * 2900.0, s]);
        out.c = mul(out.c, 1.0 + 0.16 * kb * n);
        out.h += 0.00006 * kb * n;
    }
    if k > 0.0 {
        // three lays of single hairs, the deep ones darker
        let mut deep = mul(base, 0.72);
        let mut h = -2.0 * c.fibre;
        let mut open = 0.55;
        let mut dir = out.along;
        for l in 0..3 {
            let cell = c.pitch[0] * [0.42, 0.6, 0.95][l];
            let turn = [0.0f32, 0.9, 2.1][l];
            let (sn, co) = turn.sin_cos();
            let p = [(u * co - v * sn) / cell + s, (u * sn + v * co) / cell - s];
            let (z, t, way) = strewn(p, [9, 8, 7][l], 0.75 * c.fibre / cell, 1000 * l as i32 + 13);
            if z >= 0.0 {
                let tone = if t < c.odd { c.dye[2] } else { mul(base, 0.8 + 0.5 * t) };
                deep = tone;
                h = c.fibre * (l as f32 * 1.6 + 2.4 * z);
                open = 0.62 + 0.19 * l as f32;
                dir = [way[0] * co + way[1] * sn, way[1] * co - way[0] * sn];
            }
        }
        out.c = mix(out.c, deep, k);
        out.h += k * h;
        out.open = lerp(pit, open * pit / 0.88, k);
        out.along = dir;
    }
    out
}

/// The cloth at a spot.
pub fn look(c: &Cloth, a: &Spot) -> Weft {
    // a big number would swallow the fractions of the noise
    let a = &Spot { seed: a.seed & 1023, ..*a };
    let mut metal = 0.0;
    let mut r = if c.felt {
        felted(c, a)
    } else if c.net > 0.0 {
        let (r, m) = netted(c, a);
        metal = m;
        r
    } else if c.pile > 0.0 {
        piled(c, a)
    } else if c.knit != Knit::No {
        crate::knit::looped(c, a)
    } else {
        woven(c, a)
    };
    let hole = if c.torn > 0.0 { a.rip.max(rip(a.uv, a.seed) * c.torn.min(1.0)) } else { a.rip };
    if hole > 0.2 && !c.felt && c.net <= 0.0 && c.pile <= 0.0 && c.knit == Knit::No {
        r = ripped(c, a, r, hole);
    }
    // hairs lying loose over the weave
    if !c.felt && c.nap > 0.0 && hole < 0.45 {
        let w = c.fibre.max(0.00003);
        let k = keep(w * 4.0, a.px);
        if k > 0.0 {
            let cell = 0.0042;
            let (z, t, way) = strewn([a.uv[0] / cell, a.uv[1] / cell], (1.0 + 6.0 * c.nap) as i32, 0.4 * w / cell, 77 + a.seed as i32);
            if z >= 0.0 {
                let tone = if t < c.odd { mix(r.c, c.dye[2], 0.7) } else { mul(r.c, 1.0 + 0.9 * t) };
                r.c = mix(r.c, tone, k);
                r.h = lerp(r.h, r.h.max(0.35 * (c.yarn[0] + c.yarn[1]) * 0.35) + w, k);
                r.open = lerp(r.open, 1.0, k);
                r.cover = r.cover.max(k);
                r.along = way;
            }
        }
    }
    if a.wear > 0.0 {
        // rubbed paler and flatter on the crests
        let t = a.wear * ss(0.4, 1.0, r.open);
        let grey = (r.c[0] + r.c[1] + r.c[2]) / 3.0;
        r.c = mix(r.c, mul(add(r.c, [grey + 0.05; 3]), 0.62), 0.6 * t);
        r.h *= 1.0 - 0.35 * a.wear;
    }
    Weft { albedo: r.c.map(|v| v.clamp(0.0, 1.0)), height: r.h, open: r.open, metal, cover: r.cover.clamp(0.0, 1.0), rough: 0.92 - 0.25 * (1.0 - c.nap) * (c.sheen < 0.05) as u32 as f32, along: r.along, thread: r.thread }
}

/// The normal of the cloth's own relief in `uv`-space (x across, y along the warp, z out), by differences a pixel wide.
pub fn normal(c: &Cloth, a: &Spot) -> V {
    let e = (0.5 * a.px).max(0.25 * c.fibre);
    let at = |du: f32, dv: f32| look(c, &Spot { uv: [a.uv[0] + du, a.uv[1] + dv], ..*a }).height;
    let g = [(at(e, 0.0) - at(-e, 0.0)) / (2.0 * e), (at(0.0, e) - at(0.0, -e)) / (2.0 * e)];
    let l = (1.0 + g[0] * g[0] + g[1] * g[1]).sqrt();
    [-g[0] / l, -g[1] / l, 1.0 / l]
}

/// The shader's side of this file: [`crate::solid::TOOLS_WGSL`] must come before it. `cloth_look(kind, spot)`
/// answers as [`look`] does for the cloth of that number in [`CLOTHS`], `cloth_shape` gives the normal too.
pub fn cloth_wgsl() -> String {
    use std::fmt::Write;
    let mut o = String::from("struct Cloth { bind: i32, draft: i32, felt: bool, knit: i32, pitch: vec2f, net: f32, silver: f32, pile: f32, wale: f32, slub: f32, torn: f32, yarn: vec2f, crimp: f32, plies: f32, twist: f32, hand: f32, fibre: f32, nap: f32, gaps: f32, warp: vec3f, weft: vec3f, fleck: vec3f, odd: f32, sheen: f32, gloss: f32, through: f32 };\n");
    let _ = writeln!(o, "fn cloth_kind(k: u32) -> Cloth {{\n    switch k {{");
    let v = |v: V| format!("vec3f({:?}, {:?}, {:?})", v[0], v[1], v[2]);
    for (k, (name, c)) in CLOTHS.iter().enumerate().rev() {
        let case = if k == 0 { "default".to_string() } else { format!("case {k}u") };
        let _ = writeln!(
            o,
            "        {case}: {{ return Cloth({}, {}, {}, {}, vec2f({:?}, {:?}), {:?}, {:?}, {:?}, {:?}, {:?}, {:?}, vec2f({:?}, {:?}), {:?}, {:?}, {:?}, {:?}, {:?}, {:?}, {:?}, {}, {}, {}, {:?}, {:?}, {:?}, {:?}); }} // {name}",
            c.bind as i32, c.draft as i32, c.felt, c.knit as i32, c.pitch[0], c.pitch[1], c.net, c.silver, c.pile, c.wale, c.slub, c.torn, c.yarn[0], c.yarn[1], c.crimp, c.plies, c.twist, c.hand, c.fibre, c.nap, c.gaps, v(c.dye[0]), v(c.dye[1]), v(c.dye[2]), c.odd, c.sheen, c.gloss, c.through
        );
    }
    o.push_str("    }\n}\n");
    o.push_str(&crate::knit::knit_wgsl());
    o.push_str(include_str!("shaders/cloth.wgsl"));
    o
}
