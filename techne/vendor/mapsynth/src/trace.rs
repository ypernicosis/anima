// SPDX-License-Identifier: MPL-2.0
//! Traces a scanned PBR material into a drawing, as one traces a photo into vector art.
//!
//! A scan of laid stones is millions of texels, but what the eye reads is few things: where each
//! stone ends, how it lies, its colour, and what kind of grain it has. [`trace`] finds those and
//! keeps nothing else:
//!
//! - every stone's outline as [`RAYS`] distances from its middle, its height, lean and roundness;
//! - two soft colour meshes, one for the stones and one for what lies between them, so colour never
//!   bleeds over an edge;
//! - for each stone, how strong its grain is and which way its colour turns.
//!
//! A [`Tracing`] weighs a few dozen kilobytes. `shaders/trace.wgsl` draws it, either once into
//! ordinary textures of any size (`trace_gpu`) or anew for every pixel.
use crate::field::{Field, par_rows};
use crate::material::{from_srgb, to_srgb};
use std::path::Path;

/// Distances kept for each outline.
pub const RAYS: usize = 64;
/// Size at which outlines are looked for, texels to the side.
const N: usize = 1024;
/// Size at which the grain is measured.
const FINE: usize = 4096;

type V = [f32; 3];

/// The layers of a scan that tracing needs, square and tileable.
#[derive(Debug, Clone)]
pub struct Scan {
    /// Width in metres.
    pub size: f32,
    /// Colour as the picture stores it, sRGB 0 to 1, [`FINE`] texels wide.
    pub color: Vec<V>,
    /// Height 0 to 1, 1024 texels wide.
    pub height: Field,
    /// Slope of the height to the right and down, metres to the metre, 1024 texels wide.
    pub slope: [Field; 2],
    /// Slope inside a texel of `slope`, squared and averaged.
    pub rugged: Field,
    /// Roughness, 1024 texels wide.
    pub rough: Field,
}

impl Scan {
    /// Reads `STEM_{diff,nor_gl,rough,disp}_4k.jpg` from a directory.
    pub fn load(dir: &Path, stem: &str, size: f32) -> Result<Self, image::ImageError> {
        let open = |what: &str| image::open(dir.join(format!("{stem}_{what}_4k.jpg")));
        let rgb = |what: &str| -> Result<Vec<V>, image::ImageError> {
            let i = open(what)?.into_rgb8();
            assert_eq!(i.dimensions(), (FINE as u32, FINE as u32), "a 4k scan");
            Ok(i.pixels().map(|p| p.0.map(|c| c as f32 / 255.0)).collect())
        };
        let gray = |v: &[V], f: &(dyn Fn(V) -> f32 + Sync)| shrink(v, f);
        let normal = rgb("nor_gl")?;
        let lean = |c: V, k: usize| {
            let n = c.map(|v| v * 2.0 - 1.0);
            let z = n[2].max(0.15);
            if k == 0 { -n[0] / z } else { n[1] / z }
        };
        let slope = [gray(&normal, &|c| lean(c, 0)), gray(&normal, &|c| lean(c, 1))];
        let all = gray(&normal, &|c| lean(c, 0).powi(2) + lean(c, 1).powi(2));
        let mean = slope[0].zip(&slope[1], |a, b| a * a + b * b);
        Ok(Self { size, color: rgb("diff")?, height: gray(&rgb("disp")?, &|c| c[0]), slope, rugged: all.zip(&mean, |a, m| (a - m).max(0.0)), rough: gray(&rgb("rough")?, &|c| c[0]) })
    }
}

/// Averages a [`FINE`] picture down to [`N`].
fn shrink(v: &[V], f: &(dyn Fn(V) -> f32 + Sync)) -> Field {
    let k = FINE / N;
    Field::from_fn(N, |x, y| {
        let mut s = 0.0;
        for j in 0..k {
            for i in 0..k {
                s += f(v[(y * k + j) * FINE + x * k + i]);
            }
        }
        s / (k * k) as f32
    })
}

/// One stone.
#[derive(Debug, Clone, PartialEq)]
pub struct Stone {
    /// Its middle, metres from the upper left corner.
    pub at: [f32; 2],
    /// Distance from the middle to the edge, metres, along the directions of [`direction`].
    pub rays: [f32; RAYS],
    /// Height of the middle over the bed, metres.
    pub high: f32,
    /// How it lies: rise to the right and down, metres to the metre.
    pub lean: [f32; 2],
    /// How far the middle stands over the edge, metres.
    pub dome: f32,
    /// The way its colour turns from dark to light grain, linear, one standard deviation long.
    pub turn: V,
    /// Share of the grain that is coarse (over 2 mm) rather than fine, 0 to 1.
    pub coarse: f32,
    /// Roughness of the face.
    pub rough: f32,
}

/// The drawing of one square metre or so of laid stones. Everything wraps around.
#[derive(Debug, Clone, PartialEq)]
pub struct Tracing {
    /// Width in metres.
    pub size: f32,
    /// The stones.
    pub stones: Vec<Stone>,
    /// Points to the side of the colour meshes.
    pub mesh: usize,
    /// Colour of the stones, sRGB bytes; the fourth is free.
    pub face: Vec<[u8; 4]>,
    /// Colour of the bed, sRGB bytes, and its height in the fourth, 0 to [`Self::bed_high`].
    pub bed: Vec<[u8; 4]>,
    /// Height range of the bed, metres.
    pub bed_high: f32,
    /// The way the colour of the bed turns, as [`Stone::turn`].
    pub bed_turn: V,
    /// Roughness of the bed.
    pub bed_rough: f32,
    /// Slope of the fine relief, squared and averaged: on the stones and in the bed.
    pub rugged: [f32; 2],
}

/// Unit vector of ray `i`: the rays go round clockwise from the right in equal steps of
/// `y / (|x| + |y|)`, which a shader gets without trigonometry.
pub fn direction(i: usize) -> [f32; 2] {
    let t = i as f32 * 4.0 / RAYS as f32;
    let (x, y) = match t {
        t if t < 2.0 => (1.0 - t, 1.0 - (t - 1.0).abs()),
        t => (t - 3.0, (t - 3.0).abs() - 1.0),
    };
    let l = x.hypot(y);
    [x / l, y / l]
}

/// Middle value.
fn median(v: &mut [f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let m = v.len() / 2;
    *v.select_nth_unstable_by(m, f32::total_cmp).1
}

/// Distance to the nearest texel where `inside` is false, wrapping.
fn depth(inside: &[bool]) -> Vec<f32> {
    // exact in columns, then the lower hull of parabolas along rows, over three copies
    let n = N as i32;
    let mut col = vec![1e6f32; N * N];
    for x in 0..N {
        for pass in 0..2 {
            let mut d = 1e3f32;
            for i in 0..2 * N {
                let y = if pass == 0 { i % N } else { (2 * N - 1 - i) % N };
                d = if inside[y * N + x] { d + 1.0 } else { 0.0 };
                col[y * N + x] = col[y * N + x].min(d);
            }
        }
    }
    let mut out = vec![0.0f32; N * N];
    par_rows(&mut out, N, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            let mut best = col[y * N + x].powi(2);
            let mut k = 1i32;
            while (k * k) as f32 <= best && k < n / 2 {
                for s in [-k, k] {
                    let c = col[y * N + (x as i32 + s).rem_euclid(n) as usize];
                    best = best.min(c * c + (k * k) as f32);
                }
                k += 1;
            }
            *o = best.sqrt();
        }
    });
    out
}

/// Which texels are stone, going by height alone; and the height over what is round about.
fn standing(h: &Field) -> Field {
    let h = h.blur(1, 2);
    // halfway between what is low and what is high round about
    let cell = 8;
    let g = N / cell;
    let level = |share: f32| {
        let coarse = Field::from_fn(g, |cx, cy| {
            let r = 52i32;
            let c = [(cx * cell + cell / 2) as i32, (cy * cell + cell / 2) as i32];
            let mut v: Vec<f32> = (-r..=r).step_by(4).flat_map(|j| (-r..=r).step_by(4).map(move |i| (i, j))).map(|(i, j)| h.at(c[0] + i, c[1] + j)).collect();
            v.sort_by(f32::total_cmp);
            v[((v.len() - 1) as f32 * share) as usize]
        });
        Field::from_fn(N, |x, y| coarse.sample((x as f32 + 0.5) / cell as f32 - 0.5, (y as f32 + 0.5) / cell as f32 - 0.5))
    };
    let (low, high) = (level(0.10), level(0.62));
    Field { n: N, d: (0..N * N).map(|i| (h.d[i] - low.d[i]) / (high.d[i] - low.d[i]).max(1e-4) - 0.42).collect() }
}

/// Which texels are stone, going by everything there is. Scanned heights have holes and patches, so
/// what most stones have in common (they stand up, are smooth, are not sandy) corrects them.
fn stony(scan: &Scan) -> Field {
    let first = standing(&scan.height);
    let mean = [scan.slope[0].blur(3, 2), scan.slope[1].blur(3, 2)];
    let bumps = Field { n: N, d: (0..N * N).map(|i| scan.rugged.d[i] + (0..2).map(|k| (scan.slope[k].d[i] - mean[k].d[i]).powi(2)).sum::<f32>()).collect() }.blur(2, 2);
    let c: Vec<Field> = (0..3).map(|k| shrink(&scan.color, &move |c| c[k]).blur(2, 2)).collect();
    let sum = Field { n: N, d: (0..N * N).map(|i| c[0].d[i] + c[1].d[i] + c[2].d[i]).collect() };
    let round = sum.blur(24, 2);
    let feature = |i: usize| -> [f64; 5] {
        let yellow = (c[0].d[i] - c[2].d[i]) / sum.d[i].max(0.05);
        [1.0, first.d[i].clamp(-0.8, 0.8) as f64, (bumps.d[i].max(1e-6).ln()) as f64, yellow as f64, (sum.d[i] / round.d[i].max(0.05)) as f64]
    };
    let mut guess: Vec<bool> = first.d.iter().map(|v| *v > 0.0).collect();
    let mut score = first.clone();
    for _ in 0..4 {
        // least squares towards 1 on stone and -1 off it, both weighing the same
        let share = guess.iter().filter(|g| **g).count() as f64 / (N * N) as f64;
        let mut m = [[0.0f64; 6]; 5];
        for i in (0..N * N).step_by(3) {
            let (f, t, w) = (feature(i), if guess[i] { 1.0 } else { -1.0 }, if guess[i] { 0.5 / share } else { 0.5 / (1.0 - share) });
            for a in 0..5 {
                (0..5).for_each(|b| m[a][b] += w * f[a] * f[b]);
                m[a][5] += w * f[a] * t;
            }
        }
        for a in 0..5 {
            let row = m[a];
            for (b, other) in m.iter_mut().enumerate() {
                if a != b {
                    let k = other[a] / row[a];
                    other.iter_mut().zip(row).for_each(|(o, r)| *o -= k * r);
                }
            }
        }
        let fit: [f64; 5] = std::array::from_fn(|a| m[a][5] / m[a][a]);
        score.d = (0..N * N).map(|i| feature(i).iter().zip(fit).map(|(f, w)| f * w).sum::<f64>() as f32).collect();
        guess = score.d.iter().map(|v| *v > 0.0).collect();
    }
    score.blur(1, 1)
}

/// Which stone each texel belongs to (0 is the bed).
fn regions(score: &Field) -> (Vec<u32>, usize) {
    let inside: Vec<bool> = score.d.iter().map(|v| *v > 0.0).collect();
    // specks of stone in the bed
    let inside: Vec<bool> = fill(&inside.iter().map(|b| !b).collect::<Vec<_>>(), 250).iter().map(|b| !b).collect();
    // small holes in a stone are flaws of the scan
    let inside = fill(&inside, 900);
    let deep = Field { n: N, d: depth(&inside) }.blur(1, 2);
    // flood from the deepest points down; two basins are one stone when the pass between them is wide
    let mut order: Vec<u32> = (0..(N * N) as u32).filter(|i| inside[*i as usize]).collect();
    order.sort_by(|a, b| deep.d[*b as usize].total_cmp(&deep.d[*a as usize]));
    let mut label = vec![0u32; N * N];
    let mut up = vec![0u32];
    let mut top = vec![0.0f32];
    fn root(up: &mut [u32], mut a: u32) -> u32 {
        while up[a as usize] != a {
            up[a as usize] = up[up[a as usize] as usize];
            a = up[a as usize];
        }
        a
    }
    for i in order {
        let (x, y) = (i as i32 % N as i32, i as i32 / N as i32);
        let at = |dx: i32, dy: i32| ((y + dy).rem_euclid(N as i32) * N as i32 + (x + dx).rem_euclid(N as i32)) as usize;
        let mut near: Vec<u32> = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|(a, b)| label[at(*a, *b)]).filter(|l| *l > 0).map(|l| root(&mut up, l)).collect();
        near.sort_by(|a, b| top[*b as usize].total_cmp(&top[*a as usize]));
        near.dedup();
        let d = deep.d[i as usize];
        match near.first() {
            None => {
                up.push(up.len() as u32);
                top.push(d);
                label[i as usize] = up.len() as u32 - 1;
            }
            Some(&first) => {
                label[i as usize] = first;
                for &other in &near[1..] {
                    if d > 0.66 * top[other as usize] {
                        up[other as usize] = first;
                    }
                }
            }
        }
    }
    let mut count = vec![0usize; up.len()];
    for l in &mut label {
        *l = root(&mut up, *l);
        count[*l as usize] += 1;
    }
    let mut number = vec![0u32; up.len()];
    let mut n = 0;
    for l in 1..up.len() {
        if count[l] > N * N / 1500 {
            n += 1;
            number[l] = n;
        }
    }
    label.iter_mut().for_each(|l| *l = number[*l as usize]);
    (label, n as usize)
}

/// Closes holes smaller than `most` texels.
fn fill(inside: &[bool], most: usize) -> Vec<bool> {
    let mut out = inside.to_vec();
    let mut seen = inside.to_vec();
    for s in 0..N * N {
        if seen[s] {
            continue;
        }
        let mut hole = vec![s];
        seen[s] = true;
        let mut k = 0;
        while k < hole.len() {
            let (x, y) = (hole[k] % N, hole[k] / N);
            for q in [y * N + (x + 1) % N, y * N + (x + N - 1) % N, (y + 1) % N * N + x, (y + N - 1) % N * N + x] {
                if !seen[q] {
                    seen[q] = true;
                    hole.push(q);
                }
            }
            k += 1;
        }
        if hole.len() < most {
            hole.iter().for_each(|i| out[*i] = true);
        }
    }
    out
}

/// Fits a plane `a + b x + c y`, three times over, each time without what lies far off it.
fn plane(points: &[[f32; 3]]) -> [f32; 3] {
    let mut keep = f32::MAX;
    let mut fit = [0.0; 3];
    for _ in 0..4 {
        let mut m = [[0.0f64; 4]; 3];
        for p in points {
            let off = p[2] - fit[0] - fit[1] * p[0] - fit[2] * p[1];
            if off.abs() <= keep {
                let r = [1.0, p[0] as f64, p[1] as f64, p[2] as f64];
                for i in 0..3 {
                    for j in 0..4 {
                        m[i][j] += r[i] * r[j];
                    }
                }
            }
        }
        for i in 0..3 {
            for j in 0..3 {
                if i != j && m[i][i].abs() > 1e-12 {
                    let f = m[j][i] / m[i][i];
                    let row = m[i];
                    for (a, b) in m[j].iter_mut().zip(row) {
                        *a -= f * b;
                    }
                }
            }
        }
        fit = std::array::from_fn(|i| (m[i][3] / m[i][i].max(1e-12)) as f32);
        let mut off: Vec<f32> = points.iter().map(|p| (p[2] - fit[0] - fit[1] * p[0] - fit[2] * p[1]).abs()).collect();
        keep = 2.0 * median(&mut off) + 1e-6;
    }
    fit
}

/// A soft mesh of `mesh` points to the side through the colours that have a weight, and through
/// nothing where there are none. `value` and `weight` are [`N`] wide.
fn soft(mesh: usize, value: &(dyn Fn(usize) -> [f32; 4] + Sync), weight: &[f32]) -> Vec<[f32; 4]> {
    let cell = N as f32 / mesh as f32;
    let reach = (cell * 1.1).ceil() as i32;
    let mut out = vec![[0.0f32; 5]; mesh * mesh];
    par_rows(&mut out, mesh, |my, row| {
        for (mx, o) in row.iter_mut().enumerate() {
            let c = [(mx as f32 + 0.5) * cell - 0.5, (my as f32 + 0.5) * cell - 0.5];
            for j in -reach..=reach {
                for i in -reach..=reach {
                    let (x, y) = (c[0].round() as i32 + i, c[1].round() as i32 + j);
                    let d = [(x as f32 - c[0]) / cell, (y as f32 - c[1]) / cell];
                    let w = (1.0 - d[0].abs()).max(0.0) * (1.0 - d[1].abs()).max(0.0);
                    let at = y.rem_euclid(N as i32) as usize * N + x.rem_euclid(N as i32) as usize;
                    let w = w * weight[at];
                    if w > 0.0 {
                        let v = value(at);
                        (0..4).for_each(|k| o[k] += v[k] * w);
                        o[4] += w;
                    }
                }
            }
        }
    });
    // where nothing was seen, take it from ever wider round about
    let full = cell * cell * 0.12;
    let mut levels = vec![out];
    while levels[levels.len() - 1].len() > 4 {
        let last = &levels[levels.len() - 1];
        let n = last.len().isqrt();
        let next = (0..n * n / 4)
            .map(|i| {
                let (x, y) = (i % (n / 2) * 2, i / (n / 2) * 2);
                let mut s = [0.0; 5];
                for p in [y * n + x, y * n + x + 1, (y + 1) * n + x, (y + 1) * n + x + 1] {
                    (0..5).for_each(|k| s[k] += last[p][k]);
                }
                s
            })
            .collect();
        levels.push(next);
    }
    let mut wide: Vec<[f32; 4]> = levels.pop().expect("a level").iter().map(|s| std::array::from_fn(|k| s[k] / s[4].max(1e-9))).collect();
    while let Some(l) = levels.pop() {
        let n = l.len().isqrt();
        let h = n / 2;
        let from = |x: f32, y: f32| {
            let (x0, y0) = (x.floor(), y.floor());
            let g = |i: i32, j: i32| wide[(y0 as i32 + j).rem_euclid(h as i32) as usize * h + (x0 as i32 + i).rem_euclid(h as i32) as usize];
            let (a, b, c, d) = (g(0, 0), g(1, 0), g(0, 1), g(1, 1));
            std::array::from_fn::<f32, 4, _>(|k| (a[k] * (1.0 - x + x0) + b[k] * (x - x0)) * (1.0 - y + y0) + (c[k] * (1.0 - x + x0) + d[k] * (x - x0)) * (y - y0))
        };
        wide = (0..n * n)
            .map(|i| {
                let far = from(((i % n) as f32 + 0.5) * 0.5 - 0.5, ((i / n) as f32 + 0.5) * 0.5 - 0.5);
                let own = l[i];
                let t = (own[4] / full).min(1.0);
                std::array::from_fn(|k| far[k] * (1.0 - t) + own[k] / own[4].max(1e-9) * t)
            })
            .collect();
    }
    wide
}

/// Longest axis of a cloud of colour differences, one standard deviation long, pointing to the light.
fn axis(c: &[[f64; 3]; 3], n: f64) -> V {
    let mut v = [1.0f64; 3];
    let mut len = 0.0;
    for _ in 0..30 {
        let w: [f64; 3] = std::array::from_fn(|i| (0..3).map(|j| c[i][j] / n.max(1.0) * v[j]).sum());
        len = w.iter().map(|x| x * x).sum::<f64>().sqrt();
        v = w.map(|x| x / len.max(1e-30));
    }
    let s = if v.iter().sum::<f64>() < 0.0 { -1.0 } else { 1.0 };
    v.map(|x| (x * s * len.sqrt()) as f32)
}

/// Closes notches of an outline that are narrower than a corner, and lets it out by half a texel,
/// for what tells stone from bed is unsure of the very edge.
fn mend(rays: [f32; RAYS]) -> [f32; RAYS] {
    let over = |v: &[f32; RAYS], pick: fn(f32, f32) -> f32| -> [f32; RAYS] { std::array::from_fn(|i| (0..9).map(|k| v[(i + RAYS + k - 4) % RAYS]).reduce(pick).expect("rays")) };
    let shut = over(&over(&rays, f32::max), f32::min);
    std::array::from_fn(|i| shut[i].max(rays[i]) + 0.6)
}

/// Moves every point of the outlines to where, along its ray, what looks like this very stone gives
/// way to what looks like the bed. Telling stone from bed at first takes a look round about, which
/// cuts corners.
fn sharpen(shapes: Vec<([f32; 2], [f32; RAYS])>, scan: &Scan) -> Vec<([f32; 2], [f32; RAYS])> {
    let slope = [scan.slope[0].blur(1, 1), scan.slope[1].blur(1, 1)];
    let mean = [scan.slope[0].blur(3, 1), scan.slope[1].blur(3, 1)];
    let mut look: Vec<Field> = (0..3).map(|k| shrink(&scan.color, &move |c| c[k]).blur(1, 1)).collect();
    look.push(Field { n: N, d: (0..N * N).map(|i| (scan.rugged.d[i] + (0..2).map(|k| (scan.slope[k].d[i] - mean[k].d[i]).powi(2)).sum::<f32>()).max(1e-6).ln()).collect() }.blur(1, 1));
    let label = fill_in(&shapes);
    let away = depth(&label.iter().map(|l| *l == 0).collect::<Vec<_>>());
    let deep = depth(&label.iter().map(|l| *l != 0).collect::<Vec<_>>());
    // middle and spread of each number, for every stone and (first) for the bed
    let mut sums = vec![[[0.0f64; 3]; 4]; shapes.len() + 1];
    for i in 0..N * N {
        if if label[i] == 0 { away[i] > 2.5 } else { deep[i] > 5.0 } {
            for (s, l) in sums[label[i] as usize].iter_mut().zip(&look) {
                let v = l.d[i] as f64;
                *s = [s[0] + 1.0, s[1] + v, s[2] + v * v];
            }
        }
    }
    let kinds: Vec<[[f32; 2]; 4]> = sums.iter().map(|s| s.map(|[n, a, b]| [(a / n.max(1.0)) as f32, ((b / n.max(1.0) - (a / n.max(1.0)).powi(2)).max(1e-5) as f32).sqrt()])).collect();
    let less = |k: &[[f32; 2]; 4], v: &[f32; 4]| (0..4).map(|m| 0.5 * ((v[m] - k[m][0]) / k[m][1]).powi(2) + k[m][1].ln()).sum::<f32>();
    shapes
        .into_iter()
        .enumerate()
        .map(|(id, (c, rays))| {
            let moved: [f32; RAYS] = std::array::from_fn(|i| {
                let d = direction(i);
                let (mut best, mut at, mut sum) = (f32::MIN, rays[i], 0.0);
                // the rim is dark and steep and looks like neither: what lies within it decides
                let mut rim = [0.0; 6];
                for k in -10..=30 {
                    let r = rays[i] + k as f32 * 0.5;
                    let q = [c[0] + d[0] * r - 0.5, c[1] + d[1] * r - 0.5];
                    let v: [f32; 4] = std::array::from_fn(|m| look[m].sample(q[0], q[1]));
                    sum += rim[0];
                    rim.rotate_left(1);
                    rim[5] = (less(&kinds[0], &v) - less(&kinds[id + 1], &v)).clamp(-1.0, 1.0);
                    let fall = -(slope[0].sample(q[0], q[1]) * d[0] + slope[1].sample(q[0], q[1]) * d[1]);
                    let score = sum + 14.0 * fall.clamp(0.0, 1.2) - 0.012 * (k * k) as f32;
                    // another stone begins here
                    let on = label[(q[1].round() as i32).rem_euclid(N as i32) as usize * N + (q[0].round() as i32).rem_euclid(N as i32) as usize];
                    if on != 0 && on != id as u32 + 1 {
                        break;
                    }
                    if score > best {
                        (best, at) = (score, r);
                    }
                }
                at
            });
            // a ray that sprang away from its neighbours is taken back
            let calm: [f32; RAYS] = std::array::from_fn(|i| {
                let mut v: [f32; 5] = std::array::from_fn(|k| moved[(i + RAYS + k - 2) % RAYS]);
                v.sort_by(f32::total_cmp);
                v[2]
            });
            let kept: [f32; RAYS] = std::array::from_fn(|i| if (moved[i] - calm[i]).abs() > 2.5 { calm[i] } else { moved[i] });
            // the last texel of jitter is the scan's, not the stone's
            (c, std::array::from_fn(|i| 0.5 * kept[i] + 0.25 * (kept[(i + 1) % RAYS] + kept[(i + RAYS - 1) % RAYS])))
        })
        .collect()
}

/// Middle and rays, in texels, of every stone.
fn outlines(score: &Field) -> Vec<([f32; 2], [f32; RAYS])> {
    let (label, count) = regions(score);
    let mut out = Vec::new();
    for id in 1..=count as u32 {
        // the middle, on the torus
        let mut a = [[0.0f64; 2]; 2];
        let mut n = 0.0;
        for i in (0..N * N).filter(|i| label[*i] == id) {
            for (k, c) in [i % N, i / N].into_iter().enumerate() {
                let t = c as f64 / N as f64 * std::f64::consts::TAU;
                a[k][0] += t.cos();
                a[k][1] += t.sin();
            }
            n += 1.0;
        }
        let c: [f32; 2] = std::array::from_fn(|k| ((a[k][1].atan2(a[k][0]) / std::f64::consts::TAU).rem_euclid(1.0) * N as f64) as f32 + 0.5);
        let r = (n as f32).sqrt() as i32;
        let own = |x: i32, y: i32| label[y.rem_euclid(N as i32) as usize * N + x.rem_euclid(N as i32) as usize] == id;
        // share of a texel's round about that is stone, so an edge falls between texels
        let share = |x: f32, y: f32| {
            let mut s = 0.0;
            for j in -2..=2 {
                for i in -2..=2 {
                    s += if own((x + i as f32 * 0.7).floor() as i32, (y + j as f32 * 0.7).floor() as i32) { 1.0 } else { 0.0 };
                }
            }
            s / 25.0
        };
        let rays: [f32; RAYS] = std::array::from_fn(|i| {
            let d = direction(i);
            let mut l = 0.0;
            let mut t = 2.0;
            let mut last = 1.0;
            while t < 1.6 * r as f32 {
                let s = share(c[0] + d[0] * t, c[1] + d[1] * t);
                if s < 0.5 && last >= 0.5 {
                    l = t - 0.5 + 0.5 * (last - 0.5) / (last - s);
                }
                last = s;
                t += 0.5;
            }
            l
        });
        out.push((c, mend(rays)));
    }
    out
}

/// Length of an outline in a direction, as the shader finds it.
fn reach(rays: &[f32; RAYS], x: f32, y: f32) -> f32 {
    let q = y / (x.abs() + y.abs()).max(1e-9);
    let t = if x >= 0.0 { q.rem_euclid(4.0) } else { 2.0 - q };
    let t = t / 4.0 * RAYS as f32;
    let i = t.floor();
    let at = |k: usize| rays[(i as usize + k) % RAYS];
    at(0) + (at(1) - at(0)) * (t - i)
}

/// The number of the stone that each texel lies in, 0 for the bed.
fn fill_in(shapes: &[([f32; 2], [f32; RAYS])]) -> Vec<u32> {
    let mut label = vec![0u32; N * N];
    for (k, (c, rays)) in shapes.iter().enumerate() {
        let r = rays.iter().fold(0.0f32, |a, r| a.max(*r)) as i32 + 1;
        for y in c[1] as i32 - r..=c[1] as i32 + r {
            for x in c[0] as i32 - r..=c[0] as i32 + r {
                let d = [x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1]];
                if d[0].hypot(d[1]) < reach(rays, d[0], d[1]) {
                    label[y.rem_euclid(N as i32) as usize * N + x.rem_euclid(N as i32) as usize] = k as u32 + 1;
                }
            }
        }
    }
    label
}

/// Traces a scan of laid stones, some six to fourteen of them side by side; `mesh` is the number of points to the side of the colour meshes.
/// Gives back the drawing and, for looking at, the stone each of 1024 x 1024 texels belongs to.
pub fn trace(scan: &Scan, mesh: usize) -> (Tracing, Vec<u32>) {
    let size = scan.size;
    let texel = size / N as f32;
    // how many metres the full range of the height is: what makes its slope agree with the normals
    let h = scan.height.blur(2, 2);
    let (sx, sy) = (scan.slope[0].blur(2, 2), scan.slope[1].blur(2, 2));
    let (mut up, mut down) = (0.0f64, 0.0f64);
    for y in 0..N as i32 {
        for x in 0..N as i32 {
            let d = [(h.at(x + 1, y) - h.at(x - 1, y)) / (2.0 * texel), (h.at(x, y + 1) - h.at(x, y - 1)) / (2.0 * texel)];
            // cliffs in the height map are flaws, the normals do not have them
            if d[0].hypot(d[1]) < 40.0 {
                up += (d[0] * sx.at(x, y) + d[1] * sy.at(x, y)) as f64;
                down += (d[0] * d[0] + d[1] * d[1]) as f64;
            }
        }
    }
    let tall = (up / down.max(1e-9)) as f32;
    let shapes = sharpen(sharpen(outlines(&stony(scan)), scan), scan);
    let label = fill_in(&shapes);
    let bed: Vec<bool> = label.iter().map(|l| *l == 0).collect();
    let deep = depth(&bed.iter().map(|b| !b).collect::<Vec<_>>());
    let away = depth(&bed);
    let floor = {
        let mut v: Vec<f32> = (0..N * N).step_by(7).filter(|i| away[*i] > 2.0).map(|i| h.d[i]).collect();
        v.sort_by(f32::total_cmp);
        v[v.len() / 20]
    };

    // colour, linear, small, and the grain that is lost by making it small
    let shrunk: Vec<Field> = (0..3).map(|k| shrink(&scan.color, &move |c| from_srgb(c[k]))).collect();
    let wide: Vec<Field> = shrunk.iter().map(|f| f.blur(3, 3)).collect();
    let mid: Vec<Field> = shrunk.iter().map(|f| f.blur(1, 1)).collect();

    let mut stones = Vec::new();
    for (k, (c, rays)) in shapes.iter().enumerate() {
        let id = k as u32 + 1;
        let r = rays.iter().fold(0.0f32, |a, r| a.max(*r)) as i32 + 2;
        let own = |x: i32, y: i32| label[y.rem_euclid(N as i32) as usize * N + x.rem_euclid(N as i32) as usize] == id;
        let mut face = Vec::new();
        let mut far = Vec::new();
        let mut rough = Vec::new();
        let mut cloud = [[0.0f64; 3]; 3];
        let (mut both, mut only, mut seen) = (0.0f64, 0.0f64, 0.0f64);
        for y in -r..=r {
            for x in -r..=r {
                let (px, py) = (c[0] as i32 + x, c[1] as i32 + y);
                if !own(px, py) {
                    continue;
                }
                let at = py.rem_euclid(N as i32) as usize * N + px.rem_euclid(N as i32) as usize;
                let p = [(px as f32 + 0.5 - c[0]) * texel, (py as f32 + 0.5 - c[1]) * texel, (h.d[at] - floor) * tall];
                if deep[at] > 9.0 {
                    face.push(p);
                }
                if deep[at] > 5.0 {
                    rough.push(scan.rough.d[at]);
                    let k = FINE / N;
                    for j in 0..k * k {
                        let q = (at / N * k + j / k) * FINE + at % N * k + j % k;
                        let d: [f64; 3] = std::array::from_fn(|m| (from_srgb(scan.color[q][m]) - wide[m].d[at]) as f64);
                        (0..9).for_each(|m| cloud[m / 3][m % 3] += d[m / 3] * d[m % 3]);
                        only += d[1] * d[1];
                        seen += 1.0;
                    }
                    both += (mid[1].d[at] - wide[1].d[at]).powi(2) as f64 * (k * k) as f64;
                } else if deep[at] > 1.5 && deep[at] < 4.0 {
                    far.push(p);
                }
            }
        }
        let f = plane(&face);
        let mut drop: Vec<f32> = far.iter().map(|p| f[0] + f[1] * p[0] + f[2] * p[1] - p[2]).collect();
        stones.push(Stone {
            at: c.map(|v| v * texel),
            rays: rays.map(|r| r * texel),
            high: f[0],
            lean: [f[1], f[2]],
            dome: median(&mut drop).clamp(0.0005, 0.006),
            turn: axis(&cloud, seen),
            coarse: (both / only.max(1e-12)).sqrt() as f32,
            rough: median(&mut rough),
        });
    }

    // soft colour, apart for stone and bed, not looking at the very edge
    let color = |i: usize| -> [f32; 4] { [shrunk[0].d[i], shrunk[1].d[i], shrunk[2].d[i], (h.d[i] - floor) * tall] };
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let on: Vec<f32> = deep.iter().map(|d| ((d - 1.5) / 2.0).clamp(0.0, 1.0)).collect();
    let off: Vec<f32> = away.iter().map(|d| ((d - 0.5) / 2.0).clamp(0.0, 1.0)).collect();
    let face = soft(mesh, &color, &on).iter().map(|c| [byte(to_srgb(c[0])), byte(to_srgb(c[1])), byte(to_srgb(c[2])), 255]).collect();
    let bed_mesh = soft(mesh, &color, &off);
    let bed_high = bed_mesh.iter().fold(0.0f32, |a, c| a.max(c[3]));
    let bed_colors = bed_mesh.iter().map(|c| [byte(to_srgb(c[0])), byte(to_srgb(c[1])), byte(to_srgb(c[2])), byte(c[3] / bed_high)]).collect();
    let mut cloud = [[0.0f64; 3]; 3];
    let (mut seen, mut rough) = (0.0, Vec::new());
    let mut rugged = [[0.0f64; 2]; 2];
    for i in (0..N * N).step_by(3) {
        if away[i] > 2.0 {
            rough.push(scan.rough.d[i]);
            let q = (i / N * (FINE / N)) * FINE + i % N * (FINE / N);
            let d: [f64; 3] = std::array::from_fn(|m| (from_srgb(scan.color[q][m]) - wide[m].d[i]) as f64);
            (0..9).for_each(|m| cloud[m / 3][m % 3] += d[m / 3] * d[m % 3]);
            seen += 1.0;
        }
        if away[i] > 2.0 || deep[i] > 6.0 {
            let k = (away[i] > 2.0) as usize;
            let rest = (scan.slope[0].d[i] - sx.d[i]).powi(2) + (scan.slope[1].d[i] - sy.d[i]).powi(2);
            rugged[k][0] += (scan.rugged.d[i] + rest) as f64;
            rugged[k][1] += 1.0;
        }
    }
    let t = Tracing { size, stones, mesh, face, bed: bed_colors, bed_high, bed_turn: axis(&cloud, seen), bed_rough: median(&mut rough), rugged: rugged.map(|r| (r[0] / r[1].max(1.0)) as f32) };
    (t, label)
}

/// Cells to the side of the grid that tells which stones are near.
pub const CELLS: usize = 64;
/// Texels of facts before the rays in a row of [`Tracing::stone_texels`].
const FACTS: usize = 3;

impl Tracing {
    /// The stones as `trace.wgsl` reads them: a row of `rgba32float` texels for each. Gives back the
    /// width of a row.
    pub fn stone_texels(&self) -> (usize, Vec<[f32; 4]>) {
        let mut out = Vec::new();
        for s in &self.stones {
            out.push([s.at[0], s.at[1], s.high, s.dome]);
            out.push([s.lean[0], s.lean[1], s.coarse, s.rough]);
            out.push([s.turn[0], s.turn[1], s.turn[2], 0.0]);
            out.extend(s.rays.chunks_exact(4).map(|r| [r[0], r[1], r[2], r[3]]));
        }
        (FACTS + RAYS / 4, out)
    }

    /// For each of [`CELLS`] x [`CELLS`] cells the stones whose edge comes near it, 255 for none.
    pub fn cells(&self) -> Vec<[u8; 4]> {
        assert!(self.stones.len() < 255, "stones are numbered in a byte");
        let cell = self.size / CELLS as f32;
        (0..CELLS * CELLS)
            .map(|i| {
                let c = [(i % CELLS) as f32 + 0.5, (i / CELLS) as f32 + 0.5].map(|v| v * cell);
                let mut near: Vec<(f32, u8)> = self
                    .stones
                    .iter()
                    .enumerate()
                    .map(|(k, s)| {
                        let d: [f32; 2] = std::array::from_fn(|m| {
                            let d = c[m] - s.at[m];
                            d - (d / self.size).round() * self.size
                        });
                        (d[0].hypot(d[1]) - reach(&s.rays, d[0], d[1]), k as u8)
                    })
                    .filter(|(d, _)| *d < cell * 0.71 + 0.012)
                    .collect();
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
                std::array::from_fn(|k| near.get(k).map_or(255, |n| n.1))
            })
            .collect()
    }

    /// Packs the drawing for the disk: numbers as bytes, the colour meshes as PNG.
    pub fn pack(&self) -> Vec<u8> {
        let mut out = b"TRACE1".to_vec();
        out.extend((self.stones.len() as u16).to_le_bytes());
        out.extend((self.mesh as u16).to_le_bytes());
        for v in [self.size, self.bed_high, self.bed_rough, self.rugged[0], self.rugged[1]].iter().chain(&self.bed_turn) {
            out.extend(v.to_le_bytes());
        }
        let short = |v: f32, full: f32| ((v / full).clamp(0.0, 1.0) * 65535.0 + 0.5) as u16;
        for s in &self.stones {
            let far = s.rays.iter().fold(0.0f32, |a, r| a.max(*r));
            for v in [short(s.at[0], self.size), short(s.at[1], self.size), short(far, self.size), short(s.high, 0.1), short(s.lean[0] + 0.5, 1.0), short(s.lean[1] + 0.5, 1.0)] {
                out.extend(v.to_le_bytes());
            }
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            out.extend([byte(s.dome / 0.01), byte(s.coarse), byte(s.rough)]);
            out.extend(s.turn.map(|t| byte(t / 0.5 + 0.5)));
            out.extend(s.rays.map(|r| byte(r / far)));
        }
        for m in [&self.face, &self.bed] {
            let mut png = Vec::new();
            let n = self.mesh as u32;
            let img = image::RgbaImage::from_fn(n, n, |x, y| image::Rgba(m[(y * n + x) as usize]));
            img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).expect("a PNG in memory");
            out.extend((png.len() as u32).to_le_bytes());
            out.extend(png);
        }
        out
    }

    /// Reads what [`Self::pack`] wrote; `None` when it is something else.
    pub fn unpack(data: &[u8]) -> Option<Self> {
        let mut rest = data.strip_prefix(b"TRACE1")?;
        let mut take = |n: usize| -> Option<&[u8]> {
            let (a, b) = rest.split_at_checked(n)?;
            rest = b;
            Some(a)
        };
        let short = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
        let count = short(take(2)?) as usize;
        let mesh = short(take(2)?) as usize;
        let head: Vec<f32> = take(32)?.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let size = head[0];
        let mut stones = Vec::with_capacity(count);
        for _ in 0..count {
            let w: Vec<f32> = take(12)?.chunks_exact(2).map(|b| short(b) as f32 / 65535.0).collect();
            let b: Vec<f32> = take(6 + RAYS)?.iter().map(|v| *v as f32 / 255.0).collect();
            stones.push(Stone {
                at: [w[0] * size, w[1] * size],
                rays: std::array::from_fn(|i| b[6 + i] * w[2] * size),
                high: w[3] * 0.1,
                lean: [w[4] - 0.5, w[5] - 0.5],
                dome: b[0] * 0.01,
                turn: std::array::from_fn(|i| (b[3 + i] - 0.5) * 0.5),
                coarse: b[1],
                rough: b[2],
            });
        }
        let mut picture = || -> Option<Vec<[u8; 4]>> {
            let n = take(4)?;
            let n = u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize;
            let i = image::load_from_memory(take(n)?).ok()?.into_rgba8();
            (i.width() as usize == mesh && i.height() as usize == mesh).then(|| i.pixels().map(|p| p.0).collect())
        };
        let (face, bed) = (picture()?, picture()?);
        Some(Self { size, stones, mesh, face, bed, bed_high: head[1], bed_turn: [head[5], head[6], head[7]], bed_rough: head[2], rugged: [head[3], head[4]] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    /// 49 pale stones, each a square with cut corners that sits a little askew, in a dark bed.
    pub(super) fn laid() -> (Scan, Vec<[f32; 3]>) {
        let mut r = Rng::new(4);
        let truth: Vec<[f32; 3]> = (0..49).map(|i| [(i % 7) as f32 / 7.0 + 0.07 + r.range(-0.004, 0.004), (i / 7) as f32 / 7.0 + 0.07 + r.range(-0.004, 0.004), r.range(-0.06, 0.06)]).collect();
        let inside = |x: f32, y: f32| truth.iter().map(|t| square(t, x, y)).fold(f32::MIN, f32::max);
        let grain = |x: usize, y: usize| (x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663)).wrapping_mul(0x9E37_79B1) % 1000;
        let color = (0..FINE * FINE)
            .map(|i| {
                let (x, y) = (i % FINE, i / FINE);
                let g = (grain(x / 6, y / 6) as f32 / 1000.0 - 0.5) * 0.2;
                let stone = inside((x as f32 + 0.5) / FINE as f32, (y as f32 + 0.5) / FINE as f32) > 0.0;
                if stone { [0.62 + g, 0.60 + g, 0.57 + g] } else { [0.36 + g, 0.29 + g, 0.20 + g] }
            })
            .collect();
        let up = |x: f32, y: f32| ((inside(x, y) + 0.002) / 0.004).clamp(0.0, 1.0) * 0.012 + if inside(x, y) < 0.0 { 0.0006 * ((x * 900.0).sin() + (y * 760.0).cos()) } else { 0.0 };
        let d = 0.5 / N as f32;
        let at = |i: usize| (i as f32 + 0.5) / N as f32;
        let height = Field::from_fn(N, |x, y| 0.2 + up(at(x), at(y)) * 40.0);
        let slope = [Field::from_fn(N, |x, y| (up(at(x) + d, at(y)) - up(at(x) - d, at(y))) / (2.0 * d)), Field::from_fn(N, |x, y| (up(at(x), at(y) + d) - up(at(x), at(y) - d)) / (2.0 * d))];
        let rugged = Field::from_fn(N, |x, y| if inside(at(x), at(y)) > 0.0 { 0.002 } else { 0.08 });
        let rough = Field::from_fn(N, |x, y| if inside(at(x), at(y)) > 0.0 { 0.55 } else { 0.8 });
        (Scan { size: 1.0, color, height, slope, rugged, rough }, truth)
    }

    /// Distance into the stone, metres.
    fn square(t: &[f32; 3], x: f32, y: f32) -> f32 {
        let d = [x - t[0], y - t[1]].map(|d| d - d.round());
        let (s, c) = t[2].sin_cos();
        let (u, v) = ((d[0] * c + d[1] * s).abs(), (d[1] * c - d[0] * s).abs());
        (0.058 - u.max(v)).min((0.100 - u - v) * std::f32::consts::FRAC_1_SQRT_2)
    }

    #[test]
    fn finds_every_stone_and_packs_it_small() {
        let (scan, truth) = laid();
        let (t, label) = trace(&scan, 64);
        assert_eq!(t.stones.len(), 49);
        let on = label.iter().filter(|l| **l != 0).count() as f32 / label.len() as f32;
        // outlines go to the foot of the edge, 2 mm out here
        assert!((on - 49.0 * 0.01381).abs() < 0.015, "{on} of the ground is stone");
        for s in &t.stones {
            let near = |x: f32, y: f32| truth.iter().map(|t| square(t, x, y)).fold(f32::MIN, f32::max);
            let off: Vec<f32> = (0..RAYS).map(|i| near(s.at[0] + direction(i)[0] * s.rays[i], s.at[1] + direction(i)[1] * s.rays[i]) + 0.002).map(f32::abs).collect();
            assert!(off.iter().sum::<f32>() / (RAYS as f32) < 0.0015, "the outline follows the edge: {off:?}");
            assert!((s.rough - 0.55).abs() < 0.03 && s.high > 0.005);
        }
        // colour stays on its side of the edge
        let i = (t.stones[24].at[1] * 64.0) as usize * 64 + (t.stones[24].at[0] * 64.0) as usize;
        assert!(t.face[i][0] > 140 && t.bed[i][0] < 110, "{:?} {:?}", t.face[i], t.bed[i]);

        let data = t.pack();
        assert!(data.len() < 30_000, "{} bytes", data.len());
        let back = Tracing::unpack(&data).expect("reads back");
        assert_eq!((&back.face, &back.bed, back.mesh), (&t.face, &t.bed, t.mesh));
        for (a, b) in t.stones.iter().zip(&back.stones) {
            assert!(a.rays.iter().zip(&b.rays).all(|(a, b)| (a - b).abs() < 0.0006) && (a.high - b.high).abs() < 1e-4);
        }
        assert_eq!(back.pack(), data);
        assert!(Tracing::unpack(&data[..data.len() - 9]).is_none() && Tracing::unpack(b"PNG").is_none());
    }

    #[test]
    fn a_ray_reaches_as_far_as_it_says() {
        let rays: [f32; RAYS] = std::array::from_fn(|i| 1.0 + 0.3 * (i as f32 * 0.4).sin());
        for (i, r) in rays.iter().enumerate() {
            let d = direction(i);
            assert!((d[0].hypot(d[1]) - 1.0).abs() < 1e-5 && (reach(&rays, d[0], d[1]) - r).abs() < 1e-3);
        }
    }
}
