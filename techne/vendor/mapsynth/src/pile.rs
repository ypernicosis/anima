// SPDX-License-Identifier: MPL-2.0
//! Cloth with a pile: velvet, plush, velour, and the light on any carpet or rug.
//!
//! Such cloth has no surface to speak of. Light goes in among standing fibres, and how much comes
//! back depends on whether one looks at their sides or down between their tips. That is why velvet
//! is dark face on, pale along every edge, and why a hand drawn over it leaves a stripe.
//! [`stand`] says which way the fibres point at a place and [`glance`] what light they send back.
use crate::solid::{add, dot, keep, lerp, mul, noise, ss};
use std::f32::consts::PI;

type V = [f32; 3];

/// How a pile is made. Lengths in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pile {
    /// Length of the standing fibres.
    pub high: f32,
    /// Between neighbouring tufts.
    pub pitch: f32,
    /// How far the whole pile leans the way it was brushed: 0 upright, 1 at 45 degrees.
    pub lean: f32,
    /// How far hands and sitting have pushed it about.
    pub crush: f32,
    /// How much the fibres stray from their common direction, 0.1 combed to 1 a tangle.
    pub stray: f32,
    /// How many fibres stand in the way: light left at the foot is `exp(-thick)` side on.
    pub thick: f32,
    /// White light thrown back by the skin of the fibres, all bounces together: wool 0.04, silk and mohair 0.12 and up.
    pub gloss: f32,
}

/// Piles ready to use. The order is the number the shader knows them by: add at the end only.
pub const PILES: [(&str, Pile); 5] = [
    ("silk velvet", Pile { high: 0.0015, pitch: 0.00055, lean: 0.30, crush: 0.45, stray: 0.22, thick: 5.0, gloss: 0.150 }),
    ("mohair plush", Pile { high: 0.0032, pitch: 0.0009, lean: 0.38, crush: 0.55, stray: 0.30, thick: 6.0, gloss: 0.120 }),
    ("velour", Pile { high: 0.0012, pitch: 0.0007, lean: 0.25, crush: 0.30, stray: 0.45, thick: 4.0, gloss: 0.050 }),
    ("carpet", Pile { high: 0.0070, pitch: 0.0026, lean: 0.32, crush: 0.25, stray: 0.60, thick: 7.0, gloss: 0.040 }),
    // Not standing at all: bright silk lying side by side in a satin. Give [`glance`] the way the
    // threads run. Damask is this twice, figure along the warp and ground along the weft, and so the
    // figure turns from light to dark as one walks past.
    ("silk thread", Pile { high: 0.0002, pitch: 0.00025, lean: 0.0, crush: 0.0, stray: 0.20, thick: 9.0, gloss: 0.260 }),
];

/// A pile by name.
pub fn pile(name: &str) -> Option<Pile> {
    PILES.iter().find(|c| c.0 == name).map(|c| c.1)
}

/// The pile at a place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stand {
    /// The way the fibres point, a unit vector.
    pub way: V,
    /// Multiply the dye by this.
    pub tone: f32,
    /// Height over the middle of the pile.
    pub height: f32,
}

fn norm(a: V) -> V {
    mul(a, 1.0 / dot(a, a).max(1e-20).sqrt())
}

/// Which way the pile stands at `p` (metres, in the space of the piece) on a surface facing `n`.
/// `brush` is the way it was brushed, `px` the width of a pixel, `seed` the piece.
pub fn stand(c: &Pile, p: V, n: V, brush: V, seed: u32, px: f32) -> Stand {
    let s = (seed & 1023) as f32 * 0.713;
    // the piece's own number shifts the noise by whole cells, so small patterns keep their digits
    let own = [s, 0.37 * s, 1.7 * s];
    let field = |k: f32, o: f32| {
        let q = add(mul(p, k), own);
        [noise(add(q, [o, 0.0, 0.0])), noise(add(q, [0.0, o + 7.0, 0.0])), noise(add(q, [0.0, 0.0, o + 13.0]))]
    };
    // where a hand or a coat has passed: broad patches with an edge to them, and smaller marks inside
    let hand = field(8.0, 1.0);
    let edge = ss(-0.22, 0.26, noise(add(add(mul(p, 13.0), mul(hand, 0.45)), own)));
    let push = add(mul(hand, 1.5 * lerp(0.35, 1.0, edge)), mul(field(41.0, 3.0), 0.45));
    let mut way = add(add(n, mul(brush, c.lean)), mul(push, c.crush));
    let mut tone = 0.93 + 0.14 * noise(add(mul(p, 19.0), own));
    let mut height = 0.0;
    // tufts, each a little its own way, dark where they part
    let k = keep(c.pitch * 2.2, px);
    if k > 0.0 {
        let f = 1.0 / c.pitch;
        let t = noise(add(mul(p, 0.62 * f), own));
        way = add(way, mul(field(0.55 * f, 5.0), 0.40 * k));
        tone *= 1.0 + k * (0.42 * t - 0.02);
        height = 0.16 * k * c.high.min(2.0 * c.pitch) * t;
    }
    // no fibre points into the cloth
    let up = dot(way, n);
    if up < 0.35 {
        way = add(way, mul(n, 0.35 - up));
    }
    Stand { way: norm(way), tone, height }
}

/// How wide the fibres look from `d`: 1 side on, `stray` down their length.
fn width(c: &Pile, way: V, d: V) -> f32 {
    let t = dot(way, d);
    (1.0 - t * t * (1.0 - c.stray * c.stray)).max(1e-4).sqrt()
}

/// Light sent from `l` to `v` (unit vectors away from the cloth) by a pile standing along `way` on a
/// surface facing `n`: the share reflected times the cosine of `l`, so multiply by the light alone.
/// `dye` is the linear colour of a thick heap of the fibre. The same with `v` and `l` swapped, but
/// for the cosine.
pub fn glance(c: &Pile, dye: V, way: V, n: V, v: V, l: V) -> V {
    let (nv, nl) = (dot(n, v).max(0.02), dot(n, l));
    if nl <= 0.0 {
        return [0.0; 3];
    }
    let (sv, sl) = (width(c, way, v), width(c, way, l));
    // fibres as tiny mirrors all round their length
    let h = norm(add(v, l));
    let t = dot(way, h);
    let e2 = c.stray * c.stray;
    let q = 1.0 - t * t + t * t / e2;
    let d = 1.0 / (PI * c.stray * q * q);
    let f = c.gloss + (1.0 - c.gloss) * (1.0 - dot(v, h).clamp(0.0, 1.0)).powi(5);
    // the way in and out again, and what reaches the ground weave
    let share = nl / (nv * sl + nl * sv);
    let left = (-c.thick * (sl / nl + sv / nv) * 0.5).exp();
    let (mv, ml) = ((nv / sv).min(1.0), (nl / sl).min(1.0));
    std::array::from_fn(|k| {
        // a heap that sends back `dye` is made of fibres that keep `a` of the light at each meeting
        let r = dye[k].clamp(0.0, 0.98);
        let g = (1.0 - r) / (1.0 + r);
        let a = 1.0 - g * g;
        let many = (1.0 + 2.0 * mv) / (1.0 + 2.0 * mv * g) * (1.0 + 2.0 * ml) / (1.0 + 2.0 * ml * g);
        let body = (1.0 - f) * a * many * sl * sv / 11.6;
        (f * d * 0.25 + body) * share * (1.0 - left) + 0.35 * r / PI * nl * left
    })
}

/// The shader's side of this file: [`crate::solid::TOOLS_WGSL`] must come before it.
/// `pile_kind(k)` gives the pile of that number in [`PILES`], `pile_stand` and `pile_glance` answer as
/// [`stand`] and [`glance`] do.
pub fn pile_wgsl() -> String {
    use std::fmt::Write;
    let mut o = String::from("struct Pile { high: f32, pitch: f32, lean: f32, crush: f32, stray: f32, thick: f32, gloss: f32 };\nfn pile_kind(k: u32) -> Pile {\n    switch k {\n");
    for (k, (name, c)) in PILES.iter().enumerate().rev() {
        let case = if k == 0 { "default".to_string() } else { format!("case {k}u") };
        let _ = writeln!(o, "        {case}: {{ return Pile({:?}, {:?}, {:?}, {:?}, {:?}, {:?}, {:?}); }} // {name}", c.high, c.pitch, c.lean, c.crush, c.stray, c.thick, c.gloss);
    }
    o.push_str("    }\n}\n");
    o.push_str(include_str!("shaders/pile.wgsl"));
    o
}
