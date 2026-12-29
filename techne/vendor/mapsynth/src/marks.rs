//! Mark statistics: the shape of single cracks and ridges, not just the spectrum.
//!
//! A spectrum says how much detail sits at each scale; it cannot tell a short lens-shaped
//! fissure from a long straight furrow of the same width. Here every crack (and every ridge)
//! of a height field is found and measured on its own: length, width, how it tapers toward
//! its ends, how far it lies from straight, its direction, and how densely they sit. The
//! distributions of those numbers are what an engine must reproduce.
use crate::field::Field;

/// One measured mark.
#[derive(Debug, Clone, Copy)]
pub struct Mark {
    /// Length along its main axis (texels).
    pub len: f32,
    /// Mean width (texels).
    pub wid: f32,
    /// Width near the ends over width in the middle (lens ~0.4, slot ~1).
    pub taper: f32,
    /// Direction of the main axis (radians, 0 = along x, in 0..pi).
    pub angle: f32,
    /// Mean distance of the mark's texels from its main axis, over its length (bendiness).
    pub bend: f32,
}

/// Summary of a population of marks.
#[derive(Debug, Clone)]
pub struct MarkStats {
    /// Marks per million texels.
    pub density: f32,
    /// Share of the surface they cover.
    pub cover: f32,
    /// Quartiles (25, 50, 75 %) of length.
    pub len: [f32; 3],
    /// Quartiles of width.
    pub wid: [f32; 3],
    /// Median taper.
    pub taper: f32,
    /// Median bend.
    pub bend: f32,
    /// Spread of directions (circular, 0 = all parallel, 1 = uniform).
    pub spread: f32,
    /// Mean direction (radians).
    pub angle: f32,
}

/// Which marks to find.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// Valleys (cracks, fissures, joints).
    Crack,
    /// Crests (ridges, plate edges).
    Ridge,
}

/// Find and measure marks in a height field. `radius` is the neighbourhood a mark stands out
/// from (texels); marks smaller than `min_area` texels are ignored.
pub fn find(h: &Field, kind: Kind, radius: usize, min_area: usize) -> Vec<Mark> {
    let n = h.n;
    let hs = h.blur(1, 1);
    let around = hs.blur(radius, 2);
    let hp = hs.zip(&around, |a, b| a - b);
    let sd = (hp.d.iter().map(|v| v * v).sum::<f32>() / hp.d.len() as f32).sqrt();
    let sign = if kind == Kind::Crack { -1.0 } else { 1.0 };
    let mask: Vec<bool> = hp.d.iter().map(|v| sign * v > 1.0 * sd).collect();
    // Connected components (8-neighbour, wrapping).
    let mut label = vec![u32::MAX; n * n];
    let mut marks = Vec::new();
    let mut stack = Vec::new();
    let mut pix: Vec<(f32, f32)> = Vec::new();
    for start in 0..n * n {
        if !mask[start] || label[start] != u32::MAX {
            continue;
        }
        let id = marks.len() as u32;
        label[start] = id;
        stack.push(start);
        pix.clear();
        let (sx, sy) = ((start % n) as i64, (start / n) as i64);
        // Unwrap coordinates relative to the seed so marks across the seam stay whole.
        let mut at = std::collections::HashMap::new();
        at.insert(start, (sx, sy));
        while let Some(i) = stack.pop() {
            let (ux, uy) = at[&i];
            pix.push((ux as f32, uy as f32));
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let (vx, vy) = (ux + dx, uy + dy);
                    let j = (vy.rem_euclid(n as i64) as usize) * n + vx.rem_euclid(n as i64) as usize;
                    if mask[j] && label[j] == u32::MAX {
                        label[j] = id;
                        at.insert(j, (vx, vy));
                        stack.push(j);
                    }
                }
            }
        }
        marks.push(None);
        if pix.len() < min_area {
            continue;
        }
        let m = measure(&pix);
        *marks.last_mut().expect("pushed") = Some(m);
    }
    marks.into_iter().flatten().collect()
}

fn measure(pix: &[(f32, f32)]) -> Mark {
    let k = pix.len() as f32;
    let (mx, my) = pix.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let (mx, my) = (mx / k, my / k);
    let (mut xx, mut yy, mut xy) = (0.0f32, 0.0f32, 0.0f32);
    for p in pix {
        let (dx, dy) = (p.0 - mx, p.1 - my);
        xx += dx * dx;
        yy += dy * dy;
        xy += dx * dy;
    }
    let angle = 0.5 * (2.0 * xy).atan2(xx - yy);
    let (c, s) = (angle.cos(), angle.sin());
    // Project on the main axis and across it.
    let along: Vec<f32> = pix.iter().map(|p| (p.0 - mx) * c + (p.1 - my) * s).collect();
    let (lo, hi) = along.iter().fold((f32::MAX, f32::MIN), |a, &v| (a.0.min(v), a.1.max(v)));
    let len = (hi - lo + 1.0).max(1.0);
    let wid = k / len;
    // Width profile in 5 bins along the axis, and bend: spread of each bin's centre line.
    let mut cnt = [0.0f32; 5];
    let mut cen = [0.0f32; 5];
    for (p, a) in pix.iter().zip(&along) {
        let b = (((a - lo) / len * 5.0) as usize).min(4);
        cnt[b] += 1.0;
        cen[b] += -(p.0 - mx) * s + (p.1 - my) * c;
    }
    let mid = cnt[2].max(1.0);
    let taper = 0.5 * (cnt[0] + cnt[4]) / mid;
    let cs: Vec<f32> = (0..5).filter(|&b| cnt[b] > 0.0).map(|b| cen[b] / cnt[b]).collect();
    let cm = cs.iter().sum::<f32>() / cs.len().max(1) as f32;
    let bend = cs.iter().map(|v| (v - cm).abs()).sum::<f32>() / cs.len().max(1) as f32 / len;
    Mark { len, wid, taper, angle: angle.rem_euclid(std::f32::consts::PI), bend }
}

fn quartiles(mut v: Vec<f32>) -> [f32; 3] {
    if v.is_empty() {
        return [0.0; 3];
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let q = |t: f32| v[((v.len() - 1) as f32 * t) as usize];
    [q(0.25), q(0.5), q(0.75)]
}

/// Summarise marks found in an `n x n` field.
pub fn stats(marks: &[Mark], n: usize) -> MarkStats {
    let area: f32 = marks.iter().map(|m| m.len * m.wid).sum();
    // Direction statistics on the doubled angle (axes, not arrows), weighted by length.
    let (mut c2, mut s2, mut w) = (0.0f32, 0.0f32, 0.0f32);
    for m in marks {
        c2 += m.len * (2.0 * m.angle).cos();
        s2 += m.len * (2.0 * m.angle).sin();
        w += m.len;
    }
    let r = (c2 * c2 + s2 * s2).sqrt() / w.max(1e-6);
    MarkStats {
        density: marks.len() as f32 / (n * n) as f32 * 1e6,
        cover: area / (n * n) as f32,
        len: quartiles(marks.iter().map(|m| m.len).collect()),
        wid: quartiles(marks.iter().map(|m| m.wid).collect()),
        taper: quartiles(marks.iter().map(|m| m.taper).collect())[1],
        bend: quartiles(marks.iter().map(|m| m.bend).collect())[1],
        spread: 1.0 - r,
        angle: 0.5 * s2.atan2(c2),
    }
}

/// Distance between two populations: mean absolute log ratio over the shape numbers
/// (0 = same, 0.69 = off by a factor of two on average).
pub fn distance(a: &MarkStats, b: &MarkStats) -> f32 {
    let lr = |x: f32, y: f32| ((x.max(1e-4)) / (y.max(1e-4))).ln().abs();
    let terms = [
        lr(a.density, b.density),
        lr(a.len[0], b.len[0]),
        lr(a.len[1], b.len[1]),
        lr(a.len[2], b.len[2]),
        lr(a.wid[1], b.wid[1]),
        lr(a.taper, b.taper),
        lr(a.bend + 0.01, b.bend + 0.01),
        lr(a.spread + 0.02, b.spread + 0.02),
    ];
    terms.iter().sum::<f32>() / terms.len() as f32
}

/// One-line report.
pub fn line(s: &MarkStats) -> String {
    format!(
        "density {:.0}/Mpx cover {:.1}% len {:.0}/{:.0}/{:.0} wid {:.1} taper {:.2} bend {:.3} spread {:.2} angle {:.0}",
        s.density,
        s.cover * 100.0,
        s.len[0],
        s.len[1],
        s.len[2],
        s.wid[1],
        s.taper,
        s.bend,
        s.spread,
        s.angle.to_degrees()
    )
}
