// SPDX-License-Identifier: MPL-2.0
//! Leather and vinyl: a skin with a grain.
//!
//! The grain is a pavement of small pads with creases between them, large pads broken up by finer
//! ones. Where a hide is pulled over an edge or sat upon, the creases run together into wrinkles.
//! It is worked out in the space of the piece, so it needs no unwrapping.
use crate::solid::{add, fbm3, grains, keep, lerp, mul, noise, ss};

type V = [f32; 3];

/// A dressed hide. Lengths in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hide {
    /// Width of a pad of the grain.
    pub pad: f32,
    /// Depth of the creases between pads.
    pub deep: f32,
    /// Wrinkles from use, 0 none to 1 an old armchair.
    pub wrinkle: f32,
    /// How uneven the dye is: 0 painted, 1 aniline.
    pub cloud: f32,
    /// Roughness of the finish on the pads.
    pub rough: f32,
}

/// Hides ready to use. The order is the number the shader knows them by: add at the end only.
pub const HIDES: [(&str, Hide); 4] = [
    // painted and embossed, as in most cars
    ("seat leather", Hide { pad: 0.00125, deep: 0.00009, wrinkle: 0.45, cloud: 0.25, rough: 0.42 }),
    ("old leather", Hide { pad: 0.0019, deep: 0.00012, wrinkle: 1.0, cloud: 1.0, rough: 0.36 }),
    ("vinyl", Hide { pad: 0.00095, deep: 0.00007, wrinkle: 0.15, cloud: 0.0, rough: 0.34 }),
    ("smooth calf", Hide { pad: 0.00060, deep: 0.00003, wrinkle: 0.25, cloud: 0.5, rough: 0.30 }),
];

/// A hide by name.
pub fn hide(name: &str) -> Option<Hide> {
    HIDES.iter().find(|c| c.0 == name).map(|c| c.1)
}

/// The skin at a place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Skin {
    /// Multiply the dye by this.
    pub tone: f32,
    /// Height over the pads, metres; creases are below 0.
    pub height: f32,
    /// Roughness, grown by the grain too fine to see.
    pub rough: f32,
}

/// The skin at `p`, metres in the space of the piece. `px` is the width of a pixel, `wear` 0 new to 1 worn shiny.
pub fn skin(c: &Hide, p: V, seed: u32, px: f32, wear: f32) -> Skin {
    let s = (seed & 1023) as f32 * 0.713;
    let own = [s, 0.37 * s, 1.7 * s];
    let cloud = fbm3(add(mul(p, 11.0), own));
    let mut tone = 1.0 + 0.16 * c.cloud * cloud;
    let mut height = 0.0;
    // wrinkles: thin valleys that wander, and fade where the hide lies easy
    let kw = keep(0.004, px) * c.wrinkle;
    if kw > 0.0 {
        let bend = noise(add(mul(p, 38.0), own));
        let v = noise(add(add(mul(p, 95.0), mul([1.0, -1.0, 0.6], 1.3 * bend)), own)).abs();
        let here = ss(-0.10, 0.45, noise(add(mul(p, 17.0), own)));
        let w = kw * here * ss(0.10, 0.0, v);
        height -= 0.00016 * w;
        tone *= 1.0 - 0.20 * w;
    }
    // pads, bent a little so that no two lie alike
    let k = keep(c.pad * 1.6, px);
    if k > 0.0 {
        let q = add(mul(p, 1.0 / c.pad), own);
        let q = add(q, mul([noise(mul(q, 0.45)), noise(add(mul(q, 0.45), [9.0, 0.0, 0.0])), noise(add(mul(q, 0.45), [0.0, 9.0, 0.0]))], 0.55));
        let a = grains(q);
        let b = grains(add(mul(q, 2.3), [5.0, 1.0, 3.0]));
        let crease = 1.0 - ss(0.0, 0.34, a[0]);
        let fine = 1.0 - ss(0.0, 0.40, b[0]);
        let d = 0.75 * crease + 0.30 * fine * (1.0 - crease) - 0.10 * a[1];
        height -= k * c.deep * d;
        tone *= 1.0 - k * (0.30 * crease + 0.08 * fine - 0.205);
    }
    let rough = c.rough + 0.10 * (1.0 - k) - 0.05 * cloud;
    Skin { tone, height, rough: lerp(rough, 0.26, 0.7 * wear).clamp(0.15, 0.9) }
}

/// The shader's side of this file: [`crate::solid::TOOLS_WGSL`] must come before it.
/// `hide_kind(k)` gives the hide of that number in [`HIDES`], `hide_skin` answers as [`skin`] does.
pub fn hide_wgsl() -> String {
    use std::fmt::Write;
    let mut o = String::from("struct Hide { pad: f32, deep: f32, wrinkle: f32, cloud: f32, rough: f32 };\nfn hide_kind(k: u32) -> Hide {\n    switch k {\n");
    for (k, (name, c)) in HIDES.iter().enumerate().rev() {
        let case = if k == 0 { "default".to_string() } else { format!("case {k}u") };
        let _ = writeln!(o, "        {case}: {{ return Hide({:?}, {:?}, {:?}, {:?}, {:?}); }} // {name}", c.pad, c.deep, c.wrinkle, c.cloud, c.rough);
    }
    o.push_str("    }\n}\n");
    o.push_str(include_str!("shaders/hide.wgsl"));
    o
}
