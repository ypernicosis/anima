// SPDX-License-Identifier: MPL-2.0
//! Knitting: one yarn to a row, drawn through the loops of the row below.
//!
//! A row is a curve in space that wanders up, down and through (after Peirce's old formula for a
//! plain loop), and what one sees is whichever yarn lies on top. Turned round, the same loops are a
//! purl; ribs, moss stitch and cables only choose which way a loop is turned and where its column
//! goes. So a V, a bump and a rope crossing all come from the one curve. [`crate::cloth::look`]
//! comes here for any cloth with a [`crate::cloth::Knit`].
use crate::cloth::{Cloth, Knit, Raw, Spot, spun};
use crate::solid::{hash, keep, lerp, mix, mul, noise, ss, unit};
use std::f32::consts::{PI, TAU};

type V = [f32; 3];
type P = [f32; 2];

/// Pieces a loop is made of.
const N: usize = 16;
/// How far the legs lean, in stitch widths; how tall a loop is, in rows; how far it goes through, in yarns.
const LEAN: f32 = 0.27;
const TALL: f32 = 2.05;
const DEEP: f32 = 0.52;
/// Rows from one crossing of a rope to the next, and stitches to a repeat of the cable panel.
const CROSS: f32 = 8.0;
const PANEL: f32 = 20.0;

/// The loop: x in stitch widths, y in rows, z in yarn thicknesses.
fn bend(k: usize) -> V {
    let t = k as f32 / N as f32 * TAU;
    // pulled flat, a leg lies along the face and dives only at its ends
    let z = (2.0 * t).cos();
    [t / TAU + LEAN * (2.0 * t).sin(), 0.5 - 0.5 * TALL * t.cos(), -DEEP * z * (1.5 - 0.5 * z * z) + 0.48 * t.cos()]
}

/// Which way a stitch is turned: 1 a V, -1 a bump.
fn turned(k: Knit, i: i32, j: i32) -> f32 {
    let knit = match k {
        Knit::Purl => false,
        Knit::Rib => i.rem_euclid(4) < 2,
        Knit::Cable => match i.rem_euclid(PANEL as i32) {
            0..=9 => false,
            14 | 15 => true,
            _ => (i + j).rem_euclid(2) == 0,
        },
        _ => true,
    };
    if knit { 1.0 } else { -1.0 }
}

/// Which of the three colours a stitch has: a star, two seeds and a zigzag, over 28 rows.
pub fn isle(i: i32, j: i32) -> usize {
    let r = j.rem_euclid(28);
    let x = (i.rem_euclid(12) - 6).abs();
    match r {
        0..=10 => {
            let y = (r - 5).abs();
            let (m, n) = (x.max(y), x.min(y));
            if m <= 5 && n >= 1 && m - n <= 2 && m + n > 2 { 1 } else if x == 6 && y < 2 { 2 } else { 0 }
        }
        12 | 26 => 2,
        14 | 24 => (i.rem_euclid(4) == r / 14 * 2 % 4) as usize,
        16..=22 => {
            let z = (i.rem_euclid(6) - 3).abs();
            let y = r - 17;
            if y == z || y == z + 1 { 1 } else if y == z + 2 { 2 } else { 0 }
        }
        _ => 0,
    }
}
fn shares() -> V {
    let mut n = [0.0f32; 3];
    (0..12 * 28).for_each(|k| n[isle(k % 12, k / 12)] += 1.0 / (12.0 * 28.0));
    n
}
fn mean_dye(c: &Cloth) -> V {
    if c.knit != Knit::Isle {
        return c.dye[0];
    }
    static S: std::sync::OnceLock<V> = std::sync::OnceLock::new();
    let s = S.get_or_init(shares);
    std::array::from_fn(|k| c.dye[0][k] * s[0] + c.dye[1][k] * s[1] + c.dye[2][k] * s[2])
}

struct Top {
    /// Height over the middle of the sheet.
    z: f32,
    /// Across the yarn, -1 to 1; along it, metres; its half thickness.
    d: f32,
    s: f32,
    r: f32,
    /// Its way.
    way: P,
    col: i32,
    row: i32,
}

/// The topmost yarn at `p` (stitch widths, rows), of the columns `from..to`.
fn loops(c: &Cloth, p: P, turn: Knit, from: i32, to: i32, seed: u32) -> Top {
    let [w, h] = c.pitch;
    let yarn = 0.5 * c.yarn[0];
    let mut best = Top { z: -1.0, d: 0.0, s: 0.0, r: yarn, way: [0.0, 1.0], col: 0, row: 0 };
    let (i0, j0) = (p[0].floor() as i32, p[1].floor() as i32);
    for dj in -1..=1 {
        let j = j0 + dj;
        for di in -1..=1 {
            let i = i0 + di;
            if i < from || i >= to {
                continue;
            }
            // no two stitches are pulled quite as tight
            let own = hash(i, j, 911 + seed as i32);
            let slack = c.hand * (unit(own) - 0.5);
            let twisted = c.hand * (unit(own.rotate_left(21)) - 0.5);
            let q = [(p[0] - i as f32) * w, (p[1] - j as f32 - 0.10 * c.hand * (unit(own.rotate_left(11)) - 0.5)) * h];
            let reach = 1.25 * yarn;
            if q[0] < -reach || q[0] > w + reach {
                continue;
            }
            let own_way = turned(turn, i, j);
            let side = [0.5 * (own_way + turned(turn, i - 1, j)), 0.5 * (own_way + turned(turn, i + 1, j))];
            let mut run = 0.0;
            let mut a = [0.0f32; 3];
            // foot, leg, head, leg, foot: of each, the place nearest by; of these, the topmost
            let mut near = Top { z: 0.0, d: 9.0, s: 0.0, r: yarn, way: [0.0, 1.0], col: i, row: j };
            for k in 0..=N {
                let b = bend(k);
                let t = k as f32 / N as f32;
                let e = ss(0.0, 0.14, t) * ss(0.0, 0.14, 1.0 - t);
                let way = lerp(side[(t > 0.5) as usize], own_way, e);
                // a loose stitch is a wide one
                let b = [(b[0] + 0.10 * slack * (2.0 * t * TAU).sin()) * w, b[1] * h, (b[2] * way + 0.16 * twisted * (t * TAU).sin()) * 2.0 * yarn];
                if k > 0 {
                    let g = [b[0] - a[0], b[1] - a[1]];
                    let l2 = g[0] * g[0] + g[1] * g[1];
                    let o = [q[0] - a[0], q[1] - a[1]];
                    let f = ((o[0] * g[0] + o[1] * g[1]) / l2).clamp(0.0, 1.0);
                    let l = l2.sqrt();
                    let long = (l2 + (b[2] - a[2]).powi(2)).sqrt();
                    let far = (o[0] - g[0] * f).hypot(o[1] - g[1] * f);
                    // free yarn swells, held yarn is squeezed
                    let r = yarn * (1.0 + 0.20 * slack) * (0.90 + 0.22 * (TAU * (t - (1.0 - f) / N as f32)).sin().powi(2)) * (1.0 - 0.13 * ((t - (1.0 - f) / N as f32) * TAU).cos());
                    if far / r < near.d.abs() {
                        let left = if g[0] * o[1] - g[1] * o[0] > 0.0 { -1.0 } else { 1.0 };
                        near = Top { z: lerp(a[2], b[2], f), d: left * far / r, s: run + f * long, r, way: [g[0] / l, g[1] / l], ..near };
                    }
                    run += long;
                    if (k + 2) % 4 == 0 || k == N {
                        if near.d.abs() < 1.0 {
                            near.z += 0.80 * near.r * (1.0 - near.d * near.d).sqrt();
                            if near.z > best.z {
                                best = Top { ..near };
                            }
                        }
                        near.d = 9.0;
                    }
                }
                a = b;
            }
            if best.col == i && best.row == j {
                // the yarn goes on from stitch to stitch
                best.s += (i.rem_euclid(64)) as f32 * run * (best.z > -1.0) as u32 as f32;
            }
        }
    }
    best
}

struct Layer {
    dome: f32,
    p: P,
    /// Turned by this much, as sine and cosine.
    turn: P,
    way: Knit,
    cols: [i32; 2],
    /// Counted into the number of the yarn.
    id: i32,
}

/// The sheets that lie over each other at a spot: the ground, and in a cable its two strands.
fn layers(c: &Cloth, uv: P) -> ([Layer; 3], usize) {
    let [w, h] = c.pitch;
    let y = c.yarn[0];
    let (x, v) = (uv[0] / w, uv[1] / h);
    let ground = |dome: f32, x: f32| Layer { dome, p: [x, v], turn: [0.0, 1.0], way: c.knit, cols: [i32::MIN, i32::MAX], id: 0 };
    let none = || Layer { dome: -1.0, p: [0.0; 2], turn: [0.0, 1.0], way: Knit::Plain, cols: [0, 3], id: 0 };
    match c.knit {
        Knit::Rib => {
            // drawn together: the bumps go to the back and fold half away
            let a = 0.5 * PI * (x - 1.0);
            ([ground(0.62 * y * a.cos(), x - 0.21 * a.sin()), none(), none()], 1)
        }
        Knit::Cable => {
            let col = x.rem_euclid(PANEL);
            let moss = ss(9.5, 10.5, col) * ss(0.0, 0.8, PANEL - col);
            let spine = (1.0 - ((col - 15.0) / 1.35).powi(2)).max(0.0).sqrt();
            let base = ground(y * (0.35 * moss + 0.35 * spine), x);
            if !(0.4..9.6).contains(&col) {
                return ([base, none(), none()], 1);
            }
            let f = PI * v / CROSS;
            let (sn, co) = f.sin_cos();
            let strand = |k: f32| {
                let at = 5.0 + 1.5 * k * co;
                let slope = -1.5 * k * sn * PI / CROSS * w / h;
                let l = (1.0 + slope * slope).sqrt();
                let across = (col - at) / l;
                let e = across / 1.62;
                // the strand that goes to the right goes over
                let over = -k * sn;
                let dome = if e.abs() < 1.0 { y * (1.15 * (1.0 - e * e).sqrt() - 0.25 + over * sn.abs()) } else { -1.0 };
                let whole = (x / PANEL).floor() as i32;
                Layer { dome, p: [across + 1.5, v + (col - at) * w * slope / l / h], turn: [slope / l, 1.0 / l], way: Knit::Plain, cols: [0, 3], id: 40 + 8 * whole + if k > 0.0 { 0 } else { 4 } }
            };
            ([base, strand(1.0), strand(-1.0)], 3)
        }
        _ => ([ground(0.0, x), none(), none()], 1),
    }
}

/// The knitted cloth at a spot.
pub(crate) fn looped(c: &Cloth, a: &Spot) -> Raw {
    let y = c.yarn[0];
    let near = keep(1.5 * c.pitch[1], a.px);
    let swell = keep(6.0 * c.pitch[0], a.px);
    let s = a.seed as f32 * 0.713;
    let drift = 1.0 + 0.09 * c.hand * noise([a.uv[0] * 7.0, a.uv[1] * 60.0, s]) + 0.06 * c.hand * noise([a.uv[0] * 30.0, a.uv[1] * 30.0, s + 5.0]);
    let odd = if c.knit == Knit::Isle { 0.0 } else { c.odd };
    let far = mul(mix(mean_dye(c), c.dye[2], odd), drift);
    let mut out = Raw { c: far, h: 0.0, open: 0.78, cover: 1.0 - 0.14 * ss(0.40, 0.33, c.yarn[0] / c.pitch[0]), along: [0.0, 1.0], thread: 0 };
    let (all, n) = layers(c, a.uv);
    let mut top: Option<(Top, &Layer)> = None;
    let mut high = -1.0f32;
    for l in all[..n].iter().filter(|l| l.dome > -0.9) {
        let t = if near > 0.0 { loops(c, l.p, l.way, l.cols[0], l.cols[1], a.seed) } else { Top { z: 0.0, d: 0.0, s: 0.0, r: 0.5 * y, way: [0.0, 1.0], col: 0, row: 0 } };
        // in the holes one sees the yarns behind
        let z = l.dome * swell + near * t.z.max(-0.55 * y);
        if z > high {
            high = z;
            top = Some((t, l));
        }
    }
    let Some((t, l)) = top else { return out };
    // a rope throws its flanks and its bed into shade
    let mut bed = 1.0f32;
    for o in &all[..n] {
        bed = bed.min(1.0 - 0.45 * ((o.dome - l.dome) / (1.6 * y)).clamp(0.0, 1.0));
    }
    if c.knit == Knit::Rib {
        bed = 1.0 - 0.45 * (0.5 - 0.5 * l.dome / (0.62 * y)).powi(2);
    }
    if c.knit == Knit::Cable && n == 3 && l.id == 0 {
        bed *= 0.80;
    }
    out.open = lerp(0.78, 0.78 * bed, swell);
    out.h = high;
    if near <= 0.0 {
        return out;
    }
    if t.z <= -1.0 {
        // a loose knit is see-through between the loops, and from afar partly so
        let loose = ss(0.40, 0.33, c.yarn[0] / c.pitch[0]);
        out.cover = 1.0 - loose * near;
        out.c = mix(far, mul(far, 0.8), near);
        out.open = lerp(out.open, 0.22 * bed, near);
        return out;
    }
    let dye = if c.knit == Knit::Isle { c.dye[isle(t.col, t.row)] } else { c.dye[0] };
    let own = Cloth { odd, ..*c };
    let id = t.row * 97 + l.id;
    let (col, fine, lean) = spun(&own, dye, t.d, t.s, t.r, 0.5 * y, id, a.seed, a.px);
    let crest = (DEEP + 0.42) * y;
    let deep = ((crest - t.z) / (1.75 * y)).clamp(0.0, 1.0);
    let open = (1.0 - 0.86 * deep.powf(1.25)) * (1.0 - 0.40 * t.d.abs().powi(3)) * bed;
    let m = (1.0 + lean * lean).sqrt();
    // the hairs wind round the yarn, the yarn follows the loop, the loop its strand
    let way = [(t.way[0] - lean * t.way[1]) / m, (t.way[1] + lean * t.way[0]) / m];
    out.along = [way[0] * l.turn[1] + way[1] * l.turn[0], way[1] * l.turn[1] - way[0] * l.turn[0]];
    out.c = mix(far, mul(col, drift), near);
    out.h = high + near * fine;
    out.cover = lerp(out.cover, 1.0, near);
    out.open = lerp(out.open, open, near);
    out.thread = id;
    out
}

/// The shader's side.
pub(crate) fn knit_wgsl() -> String {
    let s = shares();
    format!(
        "const KNIT_N: i32 = {N};\nconst KNIT_LEAN: f32 = {LEAN:?};\nconst KNIT_TALL: f32 = {TALL:?};\nconst KNIT_DEEP: f32 = {DEEP:?};\nconst KNIT_CROSS: f32 = {CROSS:?};\nconst KNIT_PANEL: f32 = {PANEL:?};\nconst KNIT_SHARES = vec3f({:?}, {:?}, {:?});\n{}",
        s[0], s[1], s[2], include_str!("shaders/knit.wgsl")
    )
}
