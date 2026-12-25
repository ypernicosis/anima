//! Solo, ruas, marcações, calçadas, praça, quiosque e barracas — port fiel de
//! `source/assets/street.py` linhas 188–510.

use super::geom::*;
use super::props::ad;
use super::*;
use crate::math::{rng, Mat4, Rng};
use crate::mesh::Builder;
use std::f32::consts::PI;

fn normal_ms(r: &mut Rng, mean: f32, sd: f32) -> f32 {
    mean + r.normal(sd)
}

fn weighted_choice(r: &mut Rng, probs: &[f32]) -> usize {
    let u = r.random();
    let mut acc = 0.0f32;
    for (i, p) in probs.iter().enumerate() {
        acc += *p;
        if u < acc {
            return i;
        }
    }
    probs.len() - 1
}

fn choice_list<'a>(r: &mut Rng, items: &[&'a str]) -> &'a str {
    items[r.choice(items.len())]
}

fn as_arrays(p: &[P2]) -> Vec<[f32; 2]> {
    p.iter().map(|&(x, y)| [x, y]).collect()
}

// ================================================================= kerb ramps & helpers
pub fn ramp_rect(k: (f32, f32, f32, f32)) -> Vec<P2> {
    let (x, y, h, w) = k;
    let d = 1.7f32;
    let m = Mat4::t(x, y, 0.0).mul(Mat4::r(h, 2));
    let local = [
        (-d, -w / 2.0),
        (0.02, -w / 2.0),
        (0.02, w / 2.0),
        (-d, w / 2.0),
    ];
    let p: Vec<P2> = local
        .iter()
        .map(|&(a, b)| {
            (
                m.0[0] * a + m.0[1] * b + m.0[3],
                m.0[4] * a + m.0[5] * b + m.0[7],
            )
        })
        .collect();
    ccw(&p)
}

pub fn ramp_world(x: f32, y: f32, h: f32, a: f32, c: f32) -> P2 {
    let m = Mat4::t(x, y, 0.0).mul(Mat4::r(h, 2));
    (
        m.0[0] * a + m.0[1] * c + m.0[3],
        m.0[4] * a + m.0[5] * c + m.0[7],
    )
}

#[allow(clippy::too_many_arguments)]
fn wall_hexa(
    b: &mut Builder,
    p: P2,
    d: P2,
    n: P2,
    a: f32,
    c: f32,
    o0: f32,
    o1: f32,
    o0b: f32,
    o1b: f32,
    za: f32,
    zc: f32,
    zb0: f32,
    side: f32,
    mt: &str,
    rn: Option<f32>,
) {
    let pt = |t: f32, o: f32, z: f32| -> [f32; 3] {
        [p.0 + d.0 * t + n.0 * o, p.1 + d.1 * t + n.1 * o, z]
    };
    let v = vec![
        pt(a, o0, zb0),
        pt(c, o0b, zb0),
        pt(c, o1b, zb0),
        pt(a, o1, zb0),
        pt(a, o0, za),
        pt(c, o0b, zc),
        pt(c, o1b, zc),
        pt(a, o1, za),
    ];
    let fc = [
        [0u32, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
        [4, 5, 6, 7],
    ];
    let faces: Vec<Vec<u32>> = fc
        .iter()
        .map(|f| {
            let mut q = f.to_vec();
            if side < 0.0 {
                q.reverse();
            }
            q
        })
        .collect();
    b.add(v, faces, mt, None, rn, false);
}

#[allow(clippy::too_many_arguments)]
fn wall_seg(
    f: &mut Flat,
    b: &mut Builder,
    p0: P2,
    p1: P2,
    w0: f32,
    z0: f32,
    z1: f32,
    side: f32,
    cope: f32,
    over: f32,
    z1b: Option<f32>,
    w1: Option<f32>,
    seg: f32,
    body: &str,
    cap: &str,
) {
    let z1b = z1b.unwrap_or(z1);
    let w1 = w1.unwrap_or(w0);
    let dx = p1.0 - p0.0;
    let dy = p1.1 - p0.1;
    let l = (dx * dx + dy * dy).sqrt();
    let d = (dx / l, dy / l);
    let n = (-d.1 * side, d.0 * side);
    wall_hexa(
        b,
        p0,
        d,
        n,
        0.0,
        l,
        0.0,
        w0,
        0.0,
        w1,
        z1 - cope,
        z1b - cope,
        z0,
        side,
        body,
        None,
    );
    let m = ((l / seg).round_ties_even() as i32).max(1) as usize;
    let wf = |t: f32| w0 + (w1 - w0) * t / l;
    let zf = |t: f32| z1 + (z1b - z1) * t / l;
    for i in 0..m {
        let a = l * i as f32 / m as f32;
        let c = l * (i + 1) as f32 / m as f32;
        let u0 = a;
        let u1 = c;
        let corners = [
            (a + 0.004, -over),
            (c - 0.004, -over),
            (c - 0.004, wf(c) + over),
            (a + 0.004, wf(a) + over),
        ];
        let mut v = Vec::with_capacity(8);
        for h in [-cope, 0.0] {
            for &(t, o) in &corners {
                v.push([
                    p0.0 + d.0 * t + n.0 * o,
                    p0.1 + d.1 * t + n.1 * o,
                    zf(t) + h,
                ]);
            }
        }
        let fc = [
            [0u32, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
            [4, 5, 6, 7],
        ];
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity(5);
        let mut uv: Vec<Vec<[f32; 2]>> = Vec::with_capacity(5);
        let ucol = [u0, u1, u1, u0];
        for (fi, face) in fc.iter().enumerate() {
            let mut q = face.to_vec();
            let mut uv_row: Vec<P2> = (0..4)
                .map(|ci| (ucol[ci], if fi < 4 && ci >= 2 { cope } else { 0.0 }))
                .collect();
            if fi == 4 {
                uv_row = vec![(0.0, u0), (0.0, u1), (wf(c), u1), (wf(a), u0)];
            }
            if side < 0.0 {
                q.reverse();
                uv_row.reverse();
            }
            faces.push(q);
            uv.push(uv_row.iter().map(|&(a, b)| [a, b]).collect());
        }
        let rn = f.r.random();
        b.add(v, faces, cap, Some(uv), Some(rn), false);
    }
}

// ================================================================= ground: _kerb, _roads, _markings
fn kerb(f: &mut Flat, b: &mut Builder, path: &[P2], ramps: &[(f32, f32, f32, f32)]) {
    let n = path.len();
    let mut s = vec![0.0f32; n];
    for i in 1..n {
        let dx = path[i].0 - path[i - 1].0;
        let dy = path[i].1 - path[i - 1].1;
        s[i] = s[i - 1] + (dx * dx + dy * dy).sqrt();
    }
    let xs: Vec<f32> = path.iter().map(|p| p.0).collect();
    let ys: Vec<f32> = path.iter().map(|p| p.1).collect();
    let at = |u: f32| -> P2 {
        (
            crate::math::interp(u, &s, &xs),
            crate::math::interp(u, &s, &ys),
        )
    };
    let rr: Vec<Vec<P2>> = ramps.iter().map(|&k| ramp_rect(k)).collect();
    let mut t = 0.0f32;
    let s_end = s[n - 1];
    while t < s_end - 0.05 {
        let p = at(t);
        let q = at((t + 0.4).min(s_end));
        let tang = (q.0 - p.0, q.1 - p.1);
        let tl = (tang.0 * tang.0 + tang.1 * tang.1).sqrt().max(1e-12);
        let t2p = at((t + 1.9).min(s_end));
        let t2 = (t2p.0 - p.0, t2p.1 - p.1);
        let t2l = (t2.0 * t2.0 + t2.1 * t2.1).sqrt().max(1e-12);
        let bend = ((tang.0 / tl) * (t2.1 / t2l) - (tang.1 / tl) * (t2.0 / t2l)).abs() > 0.01;
        let ln = if bend { 0.62 } else { f.r.uniform(1.5, 2.3) }.min(s_end - t);
        let e = at(t + ln - 0.012);
        let ff = at(t + 0.0);
        let ddx = e.0 - ff.0;
        let ddy = e.1 - ff.1;
        let dl = (ddx * ddx + ddy * ddy).sqrt().max(1e-12);
        let dv = (ddx / dl, ddy / dl);
        let nv = (-dv.1, dv.0);
        let mid = (
            (e.0 + ff.0) / 2.0 + nv.0 * 0.1,
            (e.1 + ff.1) / 2.0 + nv.1 * 0.1,
        );
        let low = rr.iter().any(|k| in_poly(k, mid.0, mid.1));
        let h = if low {
            0.028
        } else {
            WALK + 0.012 + f.r.normal(0.004)
        };
        let vis = mid.0 > -62.0 && mid.0 < 20.0 && mid.1 > -95.0 && mid.1 < 215.0;
        let sec = [
            (-0.02f32, -0.02f32),
            (0.0, h - 0.025),
            (0.028, h),
            (0.17, h),
            (0.17, -0.02),
        ];
        let k = sec.len();
        let mut v = Vec::with_capacity(2 * k);
        for x in [ff, e] {
            for &(u, vv) in &sec {
                v.push([x.0 + nv.0 * u, x.1 + nv.1 * u, vv]);
            }
        }
        let faces: Vec<Vec<u32>> = (0..k - 1)
            .map(|i| {
                vec![
                    i as u32,
                    i as u32 + 1,
                    i as u32 + 1 + k as u32,
                    i as u32 + k as u32,
                ]
            })
            .collect();
        b.add(v.clone(), faces, "st_granite", None, None, false);
        let caps = vec![
            (0..k as u32).rev().collect::<Vec<u32>>(),
            (0..k as u32).map(|i| i + k as u32).collect(),
        ];
        b.add(v, caps, "st_granite", None, Some(0.3), false);
        let cond = vis && !low && f.r.random() < 0.5;
        if cond {
            let a = (ff.0 - nv.0 * 0.06, ff.1 - nv.1 * 0.06);
            let c = (e.0 - nv.0 * 0.06, e.1 - nv.1 * 0.06);
            let w = f.r.uniform(0.12, 0.34);
            let rnd = f.r.random();
            f.ribbon(&[a, c], w, 0.0035, "st_seal", Some(rnd));
        }
        t += ln;
    }
}

fn roads(f: &mut Flat, _b: &mut Builder) {
    for (x0, x1, sw) in [
        (-16.0f32, 14.0f32, false),
        (-120.0, -16.0, true),
        (14.0, 140.0, true),
    ] {
        f.rect(
            x0,
            -140.0,
            x1,
            230.0,
            0.0,
            "st_asphalt",
            Some(0.5),
            sw,
            None,
        );
    }
    // -------- hand-placed repairs read off the plan (x0, x1, y0, y1, age)
    let mut patches: Vec<(f32, f32, f32, f32, f32)> = vec![
        (-8.4, -5.6, -66.4, -61.9, 0.74),
        (0.3, 3.4, -78.4, -65.8, 0.36),
        (0.45, 1.9, -90.0, -66.2, 0.03),
        (-8.5, -4.6, -90.0, -68.5, 0.42),
        (-3.4, -0.7, -56.5, -50.3, 0.45),
        (-14.2, -8.6, -60.0, -57.2, 0.80),
        (-8.4, -4.6, -58.8, -54.6, 0.72),
        (-14.1, -10.0, -74.4, -69.7, 0.25),
        (3.8, 10.0, -61.9, -56.5, 0.66),
        (0.6, 3.4, -65.5, -61.9, 0.78),
        (-13.3, -10.0, -40.0, -24.4, 0.18),
        (2.3, 6.7, -29.0, -25.3, 0.06),
        (3.7, 7.4, -37.5, -30.2, 0.12),
        (-3.4, -0.7, -42.0, -27.8, 0.84),
        (-8.3, -4.7, -47.0, -24.0, 0.60),
        (-0.2, 2.6, -56.0, -42.0, 0.58),
        (-3.6, -1.1, -27.0, -24.2, 0.28),
        (-11.5, -0.5, -9.9, -4.2, 0.20),
        (-6.9, 0.0, -6.8, -4.2, 0.34),
        (4.0, 10.0, -8.8, -6.6, 0.80),
        (1.2, 8.6, -3.4, -0.2, 0.62),
        (-8.0, -3.0, 1.4, 3.4, 0.3),
        (-5.2, 3.0, 11.2, 27.0, 0.30),
        (-8.7, -0.2, 27.6, 32.4, 0.10),
        (1.2, 6.6, 30.0, 36.0, 0.34),
        (-9.0, -5.6, 47.6, 58.0, 0.26),
        (-1.5, 3.6, 49.0, 61.0, 0.33),
        (-11.0, 6.0, 74.5, 88.0, 0.30),
        (-8.4, 1.0, 80.0, 86.5, 0.42),
        (-32.0, -22.0, -9.4, -6.0, 0.62),
        (-52.0, -39.0, -5.6, -3.5, 0.3),
        (-58.0, -50.0, -9.8, -6.0, 0.7),
        (-20.0, -13.0, -4.4, -2.2, 0.15),
        (-9.0, -3.0, 104.0, 116.0, 0.26),
        (-2.0, 3.0, 122.0, 131.0, 0.4),
        (-11.0, -8.0, 133.0, 150.0, 0.2),
        (-60.0, -34.0, 74.0, 77.0, 0.25),
        (-45.0, -24.0, 86.0, 90.0, 0.5),
    ];
    let ages = [0.05f32, 0.2, 0.35, 0.5, 0.7, 0.9];
    for _ in 0..130 {
        let w = f.r.uniform(0.5, 2.6);
        let h = f.r.uniform(0.7, 6.5);
        let mut x = f.r.uniform(-11.5, 6.4);
        let y = f.r.uniform(-90.0, 205.0);
        if y < -11.0 {
            x = f.r.uniform(-14.0, 8.0);
        }
        let a = ages[f.r.choice(ages.len())] + f.r.uniform(0.0, 0.08);
        patches.push((x, x + w, y, y + h, a));
    }
    for _ in 0..46 {
        let w = f.r.uniform(0.8, 7.0);
        let h = f.r.uniform(0.6, 2.2);
        let s = f.r.random() < 0.5;
        let x = f.r.uniform(-60.0, -16.0);
        let y = if s {
            f.r.uniform(-10.2, -2.0)
        } else {
            f.r.uniform(72.5, 95.0)
        };
        let a = f.r.random();
        patches.push((x, x + w, y, y + h, a));
    }
    for (x0, x1, y0, y1, a) in patches {
        let nx = (((x1 - x0) / 1.6) as i32 + 1).max(2) as usize;
        let ny = (((y1 - y0) / 1.6) as i32 + 1).max(2) as usize;
        let xs = linspace(x0, x1, nx);
        let ys = linspace(y0, y1, ny);
        let mut q: Vec<P2> = Vec::new();
        // j() = r.normal(0, .025); args evaluated left-to-right in each comprehension
        for &x in &xs[..xs.len() - 1] {
            let jx = f.r.normal(0.025);
            let jy = f.r.normal(0.025);
            q.push((x + jx * 0.4, y0 + jy));
        }
        for &y in &ys[..ys.len() - 1] {
            let jx = f.r.normal(0.025);
            let jy = f.r.normal(0.025);
            q.push((x1 + jx, y + jy * 0.4));
        }
        for &x in xs.iter().rev().take(xs.len() - 1) {
            let jx = f.r.normal(0.025);
            let jy = f.r.normal(0.025);
            q.push((x + jx * 0.4, y1 + jy));
        }
        for &y in ys.iter().rev().take(ys.len() - 1) {
            let jx = f.r.normal(0.025);
            let jy = f.r.normal(0.025);
            q.push((x0 + jx, y + jy * 0.4));
        }
        let z = f.lift(0.004, 0.00035);
        let uv = if x0.abs() < 14.6 && y1 - y0 > 0.1 && !(x1 < -15.0) {
            None
        } else {
            Some(q.iter().map(|c| (c.1, c.0)).collect())
        };
        f.poly(&q, z, "st_patch", Some(a), uv);
        if f.r.random() < 0.75 {
            let mut qp = q.clone();
            qp.push(q[0]);
            qp.push(q[1]);
            let widths: Vec<f32> = (0..qp.len())
                .map(|_| normal_ms(&mut f.r, 0.05, 0.02).clamp(0.02, 0.11))
                .collect();
            f.ribbon_widths(&qp, &widths, 0.0092, "st_seal", None);
        }
    }
    // -------- utility trenches
    for (x, y0, y1, w, a) in [
        (-10.9f32, -90.0f32, -27.0f32, 0.75f32, 0.1f32),
        (-2.2, -90.0, -24.0, 0.6, 0.3),
        (6.0, -88.0, -38.0, 0.55, 0.72),
        (-7.6, 8.0, 205.0, 0.7, 0.12),
        (2.0, 10.0, 205.0, 0.6, 0.33),
        (5.2, 14.0, 74.0, 0.55, 0.08),
        (-10.9, 100.0, 205.0, 0.6, 0.4),
    ] {
        let mut y = y0;
        while y < y1 {
            let l = f.r.uniform(4.0, 13.0).min(y1 - y);
            let ax = x - w / 2.0 + f.r.normal(0.03);
            let bx = x + w / 2.0 + f.r.normal(0.03);
            let z = f.lift(0.004, 0.00035);
            let rn = (a + f.r.normal(0.1)).clamp(0.0, 1.0);
            f.rect(ax, y, bx, y + l, z, "st_patch", Some(rn), false, None);
            for s in [-1.0f32, 1.0] {
                let np = (l / 1.2) as i32 + 2;
                let pts: Vec<P2> = linspace(y, y + l, np as usize)
                    .into_iter()
                    .map(|k| (x + s * w / 2.0 + f.r.normal(0.012), k))
                    .collect();
                let ww = f.r.uniform(0.03, 0.07);
                f.ribbon(&pts, ww, 0.0094, "st_seal", None);
            }
            let cond = f.r.random() < 0.3;
            let extra = if cond { f.r.uniform(0.0, 5.0) } else { 0.0 };
            y += l + extra;
        }
    }
    for (y, x0, x1, w) in [
        (-13.2f32, -11.0f32, 10.0f32, 0.7f32),
        (-39.5, -14.0, 10.0, 0.6),
        (-62.5, -14.0, 3.5, 0.8),
        (12.6, -12.0, 7.0, 0.6),
        (38.6, -12.0, 7.0, 0.7),
        (63.0, -12.0, 10.0, 0.6),
        (89.4, -12.0, 8.0, 0.8),
        (120.0, -12.0, 8.0, 0.6),
        (-8.9, -60.0, -22.0, 0.6),
        (-2.6, -60.0, -22.0, 0.5),
        (80.5, -60.0, -20.0, 0.7),
    ] {
        let z = f.lift(0.0045, 0.00035);
        let choices = [0.04f32, 0.2, 0.55, 0.8];
        let rn = choices[f.r.choice(choices.len())];
        f.rect(x0, y, x1, y + w, z, "st_patch", Some(rn), true, None);
        for s in [0.0f32, w] {
            let np = ((x1 - x0) / 1.3) as i32 + 2;
            let pts: Vec<P2> = linspace(x0, x1, np as usize)
                .into_iter()
                .map(|k| (k, y + s + f.r.normal(0.015)))
                .collect();
            let ww = f.r.uniform(0.03, 0.07);
            f.ribbon(&pts, ww, 0.0094, "st_seal", None);
        }
    }
    // -------- tar-sealed cracks: branching random walks
    let mut spots: Vec<P2> = Vec::new();
    for _ in 0..110 {
        let x = f.r.uniform(-13.5, 9.5);
        let y = f.r.uniform(-90.0, -12.0);
        spots.push((x, y));
    }
    for _ in 0..150 {
        let x = f.r.uniform(-11.5, 7.0);
        let y = f.r.uniform(0.0, 205.0);
        spots.push((x, y));
    }
    for _ in 0..45 {
        let x = f.r.uniform(-60.0, -15.0);
        let y = f.r.uniform(-10.0, -1.0);
        spots.push((x, y));
    }
    for _ in 0..50 {
        let x = f.r.uniform(-60.0, 10.0);
        let y = f.r.uniform(73.0, 97.0);
        spots.push((x, y));
    }
    for p in spots {
        let n = f.r.integers(6, 26) as i32;
        let wpath = walk(p, &mut f.r, n as usize, 0.28, 0.42);
        let mid = f.r.uniform(0.035, 0.075);
        let scales: Vec<f32> = (0..=n).map(|_| f.r.uniform(0.8, 1.25)).collect();
        let widths: Vec<f32> = (0..=n)
            .map(|i| {
                let x = i as f32;
                let base =
                    crate::math::interp(x, &[0.0, n as f32 * 0.3, n as f32], &[0.02, mid, 0.012]);
                base * scales[i as usize]
            })
            .collect();
        let z = f.lift(0.0062, 0.0002);
        f.ribbon_widths(&wpath, &widths, z, "st_seal", None);
        if f.r.random() < 0.5 {
            let k = (n as f32 * f.r.uniform(0.2, 0.7)) as usize;
            let steps = (n as f32 * 0.6) as i32 + 2;
            let w2 = walk(wpath[k], &mut f.r, steps as usize, 0.24, 0.45);
            let widths2: Vec<f32> = linspace(0.04, 0.012, w2.len());
            let z2 = f.lift(0.0064, 0.0002);
            f.ribbon_widths(&w2, &widths2, z2, "st_seal", None);
        }
    }
    // -------- oil, spills, tyre grime (soft alpha blobs)
    let lanes = [-11.8f32, -6.6, -2.4, 1.5, 5.6];
    for _ in 0..620 {
        let y = f.r.uniform(-90.0, 205.0);
        let x = lanes[f.r.choice(lanes.len())] + f.r.normal(0.35);
        let s = f.r.normal(0.35).abs() + 0.12;
        let l = s * f.r.uniform(1.0, 4.5);
        let z = f.lift(0.0118, 0.0003);
        let rn = f.r.random();
        let p = [
            (x - s / 2.0, y),
            (x + s / 2.0, y),
            (x + s / 2.0, y + l),
            (x - s / 2.0, y + l),
        ];
        let uv = vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        f.poly(&p, z, "st_blob", Some(rn), Some(uv));
    }
    for _ in 0..170 {
        let s = f.r.random() < 0.5;
        let x = f.r.uniform(-60.0, -15.0);
        let y = if s {
            let yy = [-9.2f32, -6.9, -4.4, -2.0];
            yy[f.r.choice(yy.len())]
        } else {
            f.r.uniform(74.0, 96.0)
        };
        let a = f.r.normal(0.4).abs() + 0.15;
        let x2 = x + a * f.r.uniform(1.0, 4.0);
        let p = rect(x, y - a / 2.0, x2, y + a / 2.0);
        let z = f.lift(0.0118, 0.0003);
        let rn = f.r.random();
        let uv = vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        f.poly(&p, z, "st_blob", Some(rn), Some(uv));
    }
}

fn walk(p: P2, r: &mut Rng, n: usize, step: f32, sigma: f32) -> Vec<P2> {
    let mut a = r.uniform(0.0, 6.28);
    let mut cur = p;
    let mut out = vec![cur];
    for _ in 0..n {
        a += r.normal(sigma);
        cur = (cur.0 + step * a.cos(), cur.1 + step * a.sin());
        out.push(cur);
    }
    out
}

const W: &str = "st_paint_white";
const Y: &str = "st_paint_yellow";
const ZMARK: f32 = 0.0105;

fn vline(
    f: &mut Flat,
    x: f32,
    y0: f32,
    y1: f32,
    w: f32,
    mat: &str,
    dash: Option<(f32, f32)>,
    wear: f32,
) {
    let mut y = y0;
    while y < y1 {
        let (on, off) = match dash {
            Some(d) => d,
            None => (f.r.uniform(2.0, 4.0), 0.0),
        };
        let e = (y + on).min(y1);
        let x0 = x - w / 2.0 + f.r.normal(0.004);
        let x1 = x + w / 2.0 + f.r.normal(0.004);
        let rn = (wear + f.r.normal(0.22)).clamp(0.0, 1.0);
        f.rect(x0, y, x1, e, ZMARK, mat, Some(rn), false, None);
        y = e + off;
    }
}

fn hline(
    f: &mut Flat,
    y: f32,
    x0: f32,
    x1: f32,
    w: f32,
    mat: &str,
    dash: Option<(f32, f32)>,
    wear: f32,
) {
    let mut x = x0;
    while x < x1 {
        let (on, off) = match dash {
            Some(d) => d,
            None => (f.r.uniform(2.0, 4.0), 0.0),
        };
        let e = (x + on).min(x1);
        let y0 = y - w / 2.0 + f.r.normal(0.004);
        let y1 = y + w / 2.0 + f.r.normal(0.004);
        let rn = (wear + f.r.normal(0.22)).clamp(0.0, 1.0);
        f.rect(x, y0, e, y1, ZMARK, mat, Some(rn), false, None);
        x = e + off;
    }
}

#[allow(clippy::too_many_arguments)]
fn ladder(
    f: &mut Flat,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    pitch: f32,
    w: f32,
    wear: f32,
    horiz: bool,
) {
    let n = (((if horiz { y1 - y0 } else { x1 - x0 }) / pitch).round_ties_even()) as i32;
    for i in 0..n {
        let s = (if horiz { y0 } else { x0 }) + (i as f32 + 0.5) * pitch;
        let q = (wear + f.r.normal(0.2)).clamp(0.0, 1.0);
        let (l0, l1) = if horiz { (x0, x1) } else { (y0, y1) };
        let mut k = l0 + f.r.normal(0.04);
        while k < l1 - 0.1 {
            let e = (k + f.r.uniform(1.0, 3.2)).min(l1 + f.r.normal(0.04));
            let d = f.r.normal(0.012);
            let rn = (q + f.r.normal(0.12)).clamp(0.0, 1.0);
            if horiz {
                f.rect(
                    k,
                    s - w / 2.0 + d,
                    e,
                    s + w / 2.0 + d,
                    ZMARK,
                    W,
                    Some(rn),
                    false,
                    None,
                );
            } else {
                f.rect(
                    s - w / 2.0 + d,
                    k,
                    s + w / 2.0 + d,
                    e,
                    ZMARK,
                    W,
                    Some(rn),
                    false,
                    None,
                );
            }
            let cond = f.r.random() < 0.7;
            let gap = if cond { f.r.uniform(0.03, 0.16) } else { 0.0 };
            k = e + gap;
        }
    }
}

fn markings(f: &mut Flat) {
    let z = ZMARK;
    // south avenue
    vline(f, -8.75, -90.0, -23.4, 0.13, W, Some((0.75, 0.28)), 0.45);
    for s in [-0.15f32, 0.15] {
        vline(f, -4.4 + s, -90.0, -23.4, 0.11, Y, None, 0.5);
    }
    vline(f, -0.5, -90.0, -23.4, 0.16, W, None, 0.6);
    vline(f, 3.6, -90.0, -23.4, 0.12, W, None, 0.6);
    vline(f, 7.6, -90.0, -23.4, 0.11, W, None, 0.4);
    vline(f, -12.2, -90.0, -42.0, 0.10, W, Some((0.6, 0.6)), 0.2);
    for y in arange(-86.0, -33.0, 5.4) {
        let pts = [(3.7, y + 3.4), (7.5, y + 0.5), (10.1, y - 1.5)];
        let rn = f.r.uniform(0.1, 0.5);
        f.ribbon(&pts, 0.11, z + 0.0004, W, Some(rn));
    }
    hline(f, -15.75, -11.6, 10.1, 0.38, W, None, 0.55);
    hline(f, -23.35, -4.1, 7.4, 0.34, W, None, 0.5);
    ladder(f, -11.75, 10.1, -22.5, -16.4, 0.84, 0.38, 0.45, false);
    // cross street A
    for (y, d) in [(-3.35f32, None), (-5.85, Some((3.0, 0.5))), (-8.35, None)] {
        hline(f, y, -75.0, -22.6, 0.12, W, d, 0.45);
    }
    for (y, d) in [(-3.35f32, Some((3.0, 3.0))), (-7.0, Some((3.0, 3.0)))] {
        hline(f, y, 15.0, 75.0, 0.12, W, d, 0.35);
    }
    ladder(f, -21.3, -14.0, -9.9, -1.1, 0.84, 0.38, 0.5, true);
    ladder(f, 10.9, 14.2, -9.9, -1.1, 0.84, 0.38, 0.3, true);
    f.rect(-23.2, -9.9, -22.8, -1.0, z, W, Some(0.5), false, None);
    for x in arange(-11.0, 10.0, 2.1) {
        f.rect(x, -11.15, x + 1.0, -11.0, z, W, Some(0.1), false, None);
    }
    // north avenue
    ladder(f, -11.8, 7.3, 5.0, 10.2, 0.84, 0.38, 0.55, false);
    hline(f, 3.3, -11.8, 7.2, 0.35, W, None, 0.45);
    for (x, d, w) in [
        (-9.2f32, Some((2.0f32, 0.35f32)), 0.12f32),
        (-1.75, None, 0.14),
        (2.45, Some((3.0, 2.2)), 0.13),
        (6.15, Some((2.0, 0.4)), 0.12),
    ] {
        vline(f, x, 10.8, 66.4, w, W, d, 0.5);
    }
    for s in [-0.15f32, 0.15] {
        vline(f, -5.45 + s, 11.8, 65.4, 0.11, Y, None, 0.5);
        vline(f, -5.75 + s, 98.5, 205.0, 0.11, Y, None, 0.5);
    }
    hline(f, 11.3, -11.8, -5.8, 0.34, W, None, 0.5);
    hline(f, 66.0, -5.1, 7.2, 0.34, W, None, 0.5);
    ladder(f, -11.8, 7.2, 41.2, 47.0, 0.84, 0.38, 0.4, false);
    ladder(f, -11.8, 9.6, 67.2, 73.0, 0.84, 0.38, 0.45, false);
    hline(f, 74.2, -11.8, 9.6, 0.35, W, None, 0.35);
    ladder(f, -12.2, 7.8, 90.6, 96.8, 0.84, 0.38, 0.5, false);
    hline(f, 97.75, -12.3, -6.0, 0.34, W, None, 0.45);
    ladder(f, -19.4, -13.2, 74.0, 96.0, 0.84, 0.38, 0.4, true);
    ladder(f, 8.6, 12.4, 74.0, 96.0, 0.84, 0.38, 0.3, true);
    for (x, d) in [
        (-9.4f32, (3.0f32, 3.0f32)),
        (-1.5, (3.0, 3.0)),
        (2.5, (3.0, 3.0)),
        (6.1, (2.0, 0.4)),
    ] {
        vline(f, x, 98.5, 205.0, 0.13, W, Some(d), 0.5);
    }
    // two-way cross street B: double yellow
    for s in [-0.16f32, 0.16] {
        hline(f, 84.8 + s, -75.0, -20.6, 0.12, Y, None, 0.55);
        hline(f, 84.8 + s, 13.0, 60.0, 0.12, Y, None, 0.5);
    }
    for y in [79.0f32, 90.6] {
        hline(f, y, -75.0, -20.6, 0.12, W, Some((3.0, 3.0)), 0.35);
    }
    f.rect(-20.6, 85.2, -20.2, 97.2, z, W, Some(0.5), false, None);
    // pedestrian extension on the right of the north avenue, hatched tapers
    for (y0, y1) in [(13.6f32, 40.4f32), (47.8, 66.0)] {
        f.rect(
            7.35,
            y0,
            9.98,
            y1,
            0.0075,
            "st_paint_tan",
            Some(0.5),
            false,
            None,
        );
        vline(f, 7.3, y0, y1, 0.22, W, None, 0.65);
        hline(f, y0, 7.2, 10.0, 0.2, W, None, 0.35);
        hline(f, y1, 7.2, 10.0, 0.2, W, None, 0.35);
    }
    for k in arange(10.6, 13.2, 0.62) {
        let zz = f.lift(z, 0.0003);
        f.ribbon(&[(7.3, k + 0.9), (9.95, k)], 0.18, zz, W, Some(0.4));
    }
    for k in arange(-29.4, -23.6, 0.75) {
        let zz = f.lift(z, 0.0003);
        f.ribbon(&[(7.7, k + 1.2), (10.1, k)], 0.17, zz, W, Some(0.45));
    }
    vline(f, 7.6, -29.5, -23.5, 0.2, W, None, 0.5);
    // words and arrows
    for y in [-33.0f32, 27.0, 118.0, 160.0] {
        let x = if y > 0.0 { -10.9 } else { -11.6 };
        word(f, "BUS", x, y, 0.62, 2.4, 0.17, z, W, 180.0);
        word(f, "ONLY", x, y - 4.0, 0.48, 2.4, 0.15, z, W, 180.0);
    }
    word(f, "TAXI", -10.9, 57.0, 0.46, 2.4, 0.15, z, W, 180.0);
    arrow(f, -6.6, -29.5, 180.0, "S", z, W);
    for (x, k) in [(-2.45f32, "SL"), (1.55, "SR")] {
        arrow(f, x, -27.6, 0.0, k, z, W);
        arrow(f, x, -60.0, 0.0, "S", z, W);
    }
    arrow(f, -7.35, 16.0, 180.0, "SL", z, W);
    arrow(f, -10.8, 15.4, 180.0, "SR", z, W);
    for (x, k) in [(-3.6f32, "SL"), (0.25, "S"), (4.4, "SR")] {
        arrow(f, x, 61.5, 0.0, k, z, W);
        arrow(f, x, 20.0, 0.0, "S", z, W);
    }
    for (x, k) in [(-7.6f32, "SL"), (-11.0, "SR")] {
        arrow(f, x, 102.5, 180.0, k, z, W);
    }
    for (y, h) in [(-4.6f32, -90.0f32), (-7.1, -90.0)] {
        arrow(f, -27.5, y, h, "S", z, W);
    }
    // square utility vaults with a pale collar
    for (x, y) in [
        (-5.9f32, -77.0f32),
        (1.6, -64.0),
        (0.6, -7.7),
        (-6.4, 36.0),
        (2.6, 55.0),
        (-8.1, -44.5),
        (-3.2, 81.0),
        (-3.0, 134.0),
    ] {
        for (a, b, c, d) in [
            (-0.75f32, -0.75f32, 0.75f32, -0.52f32),
            (-0.75, 0.52, 0.75, 0.75),
            (-0.75, -0.52, -0.52, 0.52),
            (0.52, -0.52, 0.75, 0.52),
        ] {
            f.rect(
                x + a,
                y + b,
                x + c,
                y + d,
                0.0122,
                "st_patch",
                Some(0.97),
                false,
                None,
            );
        }
        f.rect(
            x - 0.5,
            y - 0.5,
            x + 0.5,
            y + 0.5,
            0.0126,
            "manhole",
            Some(0.5),
            false,
            None,
        );
    }
}

// ================================================================= walks / plaza / kiosk / stand
fn walk_holes(include_plaza: bool) -> Vec<Vec<P2>> {
    let pl = plan();
    let mut holes: Vec<Vec<P2>> = Vec::new();
    if include_plaza {
        holes.extend(pl.plaza.iter().cloned());
    }
    for &k in RAMPS.iter() {
        holes.push(ramp_rect(k));
    }
    for &(x, y) in TREEPITS.iter() {
        holes.push(rect(x - 0.75, y - 0.75, x + 0.75, y + 0.75));
    }
    for &(x, y, _w, n) in GRATES.iter() {
        holes.push(rect(
            x - 0.75,
            y - n as f32 * 0.46,
            x + 0.75,
            y + n as f32 * 0.46,
        ));
    }
    for &(x, y) in CELLAR.iter() {
        holes.push(rect(x - 0.8, y - 0.9, x + 0.8, y + 0.9));
    }
    for &(x, y) in COVERS.iter() {
        holes.push(rect(x - 0.42, y - 0.42, x + 0.42, y + 0.42));
    }
    holes
}

fn walks(f: &mut Flat, b: &mut Builder) {
    let pl = plan();
    let holes = walk_holes(true);
    let fine = &pl.fine_walk;
    for w in &pl.walks {
        for fi in fine {
            let q = inter(&ccw(fi), w);
            if !q.is_empty() {
                let opts = TilesOpts {
                    org: (-11.9 - 0.17, -10.6 - 0.17),
                    holes: &holes,
                    gap: 0.016,
                    jit: 0.004,
                    ..Default::default()
                };
                tiles(f, &q, 1.52, 1.52, Z::C(WALK), "st_slab", opts);
            }
        }
        let mut h2 = holes.clone();
        h2.extend(fine.iter().cloned());
        h2.push(pl.ped.clone());
        h2.extend(pl.fine2.iter().cloned());
        let opts = TilesOpts {
            holes: &h2,
            gap: 0.0,
            ..Default::default()
        };
        tiles(f, w, 9.5, 9.5, Z::C(WALK - 0.003), "st_slab", opts);
    }
    // dust / dirt bed seen through the joints
    for w in &pl.walks {
        let mut ps = vec![w.clone()];
        for h in holes.iter().map(|h| ccw(h)) {
            let mut next = Vec::new();
            for p in &ps {
                next.extend(minus(p, &h));
            }
            ps = next;
        }
        for p in ps {
            f.poly(&p, WALK - 0.022, "st_seal", Some(0.5), None);
        }
    }
    // replaced bright flags on the plaza-side sidewalk
    for (x, y, a, c) in [
        (-18.1f32, -27.9f32, 3.0f32, 4.4f32),
        (-18.0, -33.9, 3.0, 5.8),
        (-17.6, -50.4, 2.6, 5.9),
        (-20.2, -58.5, 2.8, 4.2),
    ] {
        f.rect(
            x - a / 2.0,
            y - c / 2.0,
            x + a / 2.0,
            y + c / 2.0,
            WALK + 0.006,
            "st_slab",
            Some(0.02),
            false,
            None,
        );
    }
    let zones: [(f32, f32, f32, f32, usize); 10] = [
        (-23.0, -15.0, -88.0, -12.0, 1500),
        (-22.0, -12.6, -24.0, -12.0, 350),
        (10.8, 13.3, -88.0, -12.0, 500),
        (-17.8, -12.5, 8.0, 70.0, 900),
        (10.3, 14.3, 2.0, 70.0, 500),
        (-55.0, -19.0, 0.0, 3.4, 500),
        (-19.0, -13.0, 104.0, 205.0, 500),
        (8.4, 13.0, 104.0, 205.0, 350),
        (-50.0, -34.0, -50.0, -28.0, 350),
        (-50.0, -34.0, -74.0, -53.0, 350),
    ];
    for &(x0, x1, y0, y1, n) in &zones {
        for _ in 0..n / 2 {
            let x = f.r.uniform(x0, x1);
            let y = f.r.uniform(y0, y1);
            let s = f.r.uniform(0.016, 0.04);
            let gz = ground_z(x, y);
            let mut pts = Vec::with_capacity(6);
            for k in 0..6 {
                let ang = k as f32 * PI / 3.0;
                let sx = f.r.uniform(0.8, 1.2);
                let px = x + s * ang.cos() * sx;
                let sy = f.r.uniform(0.8, 1.2);
                let py = y + s * ang.sin() * sy;
                pts.push((px, py));
            }
            f.poly(&pts, gz + 0.0075, "st_seal", Some(0.3), None);
        }
        for _ in 0..n / 9 {
            let x = f.r.uniform(x0, x1);
            let y = f.r.uniform(y0, y1);
            let s = f.r.uniform(0.25, 1.1);
            let gz = ground_z(x, y);
            let z = gz + f.lift(0.009, 0.0003);
            let rn = f.r.uniform(0.0, 0.55);
            let p = rect(x - s / 2.0, y - s / 2.0, x + s / 2.0, y + s / 2.0);
            let uv = vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
            f.poly(&p, z, "st_blob", Some(rn), Some(uv));
        }
    }
    // litter, receipts, fallen leaves under the trees, gutter puddles
    let colors = [
        "st_c_white",
        "st_c_cream",
        "st_c_brown",
        "st_text",
        "st_c_red",
        "st_c_yellow",
    ];
    let probs = [0.3f32, 0.25, 0.2, 0.15, 0.05, 0.05];
    for &(x0, x1, y0, y1, n) in &zones {
        for _ in 0..n / 6 {
            let x = f.r.uniform(x0, x1);
            let y = f.r.uniform(y0, y1);
            let s = f.r.uniform(0.04, 0.13);
            let yaw = f.r.uniform(0.0, 360.0);
            let m = Mat4::t(x, y, 0.0).mul(Mat4::r(yaw, 2));
            let gz = ground_z(x, y);
            let z = gz + f.lift(0.013, 0.0004);
            let col = colors[weighted_choice(&mut f.r, &probs)];
            f.rect(-s, -s * 0.6, s, s * 0.6, z, col, None, false, Some(m));
        }
    }
    for &(x, y) in TREEPITS
        .iter()
        .chain(std::iter::once(&(-44.6f32, -29.0f32)))
    {
        for _ in 0..70 {
            let a = f.r.uniform(0.0, 6.28);
            let d = f.r.normal(2.2).abs() + 0.2;
            let s = f.r.uniform(0.05, 0.085);
            let u = x + d * a.cos();
            let v = y + d * a.sin();
            let yaw = f.r.uniform(0.0, 360.0);
            let m = Mat4::t(u, v, 0.0).mul(Mat4::r(yaw, 2));
            let pts = [(-1.0, 0.0), (0.0, -0.45), (1.0, 0.0), (0.0, 0.45)].map(|(i, j)| {
                let p = m.point([i * s, j * s, 0.0]);
                (p[0], p[1])
            });
            let gz = ground_z(u, v);
            let z = gz + f.lift(0.014, 0.0004);
            f.poly(&pts, z, "st_leaf", None, None);
        }
    }
    for (x, y, w, l) in [
        (-13.9f32, -44.6f32, 0.8f32, 2.8f32),
        (-13.9, -76.4, 0.9, 3.4),
        (9.8, -41.0, 0.8, 3.2),
        (9.7, -64.0, 0.9, 4.0),
        (-11.5, 16.0, 0.8, 4.5),
        (-11.4, 50.0, 0.9, 3.6),
        (7.0, 70.0, 0.8, 1.6),
        (-34.0, -10.1, 4.2, 0.8),
        (-33.0, -1.1, 5.0, 0.8),
        (-12.0, 114.0, 0.9, 4.0),
        (7.4, 114.0, 0.9, 3.5),
        (-3.0, -34.5, 1.1, 1.8),
        (1.8, 88.0, 1.6, 1.3),
    ] {
        let mut p = Vec::with_capacity(14);
        for k in 0..14 {
            let ang = k as f32 * 2.0 * PI / 14.0;
            let qx = f.r.uniform(0.8, 1.15);
            let qy = f.r.uniform(0.8, 1.15);
            p.push((ang.cos() * qx, ang.sin() * qy));
        }
        let uv: Vec<P2> = p.clone();
        for (grow, z, m) in [(1.5f32, 0.0133f32, "st_damp"), (1.1, 0.0137, "st_puddle")] {
            let pts: Vec<P2> = p
                .iter()
                .map(|&(i, j)| (x + w * grow * i, y + l * grow * j))
                .collect();
            f.poly(&pts, z, m, Some(0.5), Some(uv.clone()));
        }
    }
    // kerbs
    let mut path: Vec<P2> = vec![(-14.4, -140.0), (-14.4, -28.6), (-11.9, -26.0)];
    let rr = rounded(
        &[(-11.9, -26.0), (-11.9, -10.6), (-120.0, -10.6)],
        &[0.0, 4.6, 0.0],
        10,
    );
    path.extend_from_slice(&rr[1..]);
    kerb(f, b, &path, &RAMPS);
    for (wi, _lim) in [(0usize, 0), (1, 1), (2, 2), (3, 3), (4, 4)] {
        let p: Vec<P2> = match wi {
            0 => {
                let mut v = vec![(-120.0, -0.6)];
                let rr = rounded(
                    &[(-120.0, -0.6), (-12.0, -0.6), (-12.0, 72.0), (-120.0, 72.0)],
                    &[0.0, 6.5, 5.5, 0.0],
                    10,
                );
                v.extend_from_slice(&rr[1..rr.len() - 1]);
                v.push((-120.0, 72.0));
                v
            }
            1 => {
                let mut v = vec![(-120.0, 98.0)];
                let rr = rounded(
                    &[(-120.0, 98.0), (-12.6, 98.0), (-12.6, 230.0)],
                    &[0.0, 6.0, 0.0],
                    10,
                );
                v.extend_from_slice(&rr[1..]);
                v
            }
            2 => rounded(
                &[(60.0, -10.6), (10.3, -10.6), (10.3, -140.0)],
                &[0.0, 4.2, 0.0],
                10,
            ),
            3 => rounded(
                &[(60.0, 72.0), (10.0, 72.0), (10.0, -0.6), (60.0, -0.6)],
                &[0.0, 4.5, 4.5, 0.0],
                10,
            ),
            _ => rounded(
                &[(8.0, 230.0), (8.0, 98.0), (60.0, 98.0)],
                &[0.0, 4.5, 0.0],
                10,
            ),
        };
        kerb(f, b, &p, &RAMPS);
    }
    // ramps with flares and tactile plates
    for (x, y, h, w) in RAMPS {
        let lo = 0.03f32;
        let hi = WALK;
        let i = w / 2.0 - 0.45;
        let q = |a: f32, c: f32| ramp_world(x, y, h, a, c);
        for (poly_pts, zs, rn) in [
            (
                vec![q(-1.7, -i), q(-0.16, -i), q(-0.16, i), q(-1.7, i)],
                vec![hi, lo, lo, hi],
                0.95f32,
            ),
            (
                vec![
                    q(-1.7, -w / 2.0),
                    q(-0.16, -w / 2.0),
                    q(-0.16, -i),
                    q(-1.7, -i),
                ],
                vec![hi, hi, lo, hi],
                0.7,
            ),
            (
                vec![q(-1.7, i), q(-0.16, i), q(-0.16, w / 2.0), q(-1.7, w / 2.0)],
                vec![hi, lo, hi, hi],
                0.6,
            ),
        ] {
            f.poly_list(&poly_pts, zs, "st_slab", Some(rn), None);
        }
        let zf = |a: f32| lo + (hi - lo) * (-0.16 - a) / 1.54 + 0.008;
        for k in arange((-i + 0.02) as f64, (i - 0.3) as f64, 0.61) {
            let pts = [
                q(-0.86, k),
                q(-0.24, k),
                q(-0.24, k + 0.59),
                q(-0.86, k + 0.59),
            ];
            let zs = vec![zf(-0.86), zf(-0.24), zf(-0.24), zf(-0.86)];
            let uv = vec![(0.0, 0.0), (0.62, 0.0), (0.62, 0.59), (0.0, 0.59)];
            f.poly_list(&pts, zs, "st_tactile", None, Some(uv));
        }
    }
    // tree pits: soil, cobble edge, low guard
    for &(x, y) in TREEPITS.iter() {
        f.rect(
            x - 0.6,
            y - 0.6,
            x + 0.6,
            y + 0.6,
            WALK - 0.03,
            "soil",
            None,
            false,
            None,
        );
        for k in 0..4 {
            let m = Mat4::t(x, y, 0.0).mul(Mat4::r(90.0 * k as f32, 2));
            for i in 0..7 {
                let lo = [0.60, -0.74 + i as f32 * 0.205, 0.0];
                let hi_z = WALK + 0.004 + f.r.normal(0.004);
                let hi = [0.74, -0.555 + i as f32 * 0.205, hi_z];
                b.boxm(lo, hi, "st_granite", 0.006, Some(m), None, "");
            }
        }
    }
    for &(x, y) in COVERS.iter() {
        b.boxm(
            [x - 0.40, y - 0.40, 0.0],
            [x + 0.40, y + 0.40, WALK + 0.004],
            "manhole",
            0.01,
            None,
            None,
            "",
        );
        f.rect(
            x - 0.42,
            y - 0.42,
            x + 0.42,
            y + 0.42,
            WALK - 0.02,
            "st_seal",
            None,
            false,
            None,
        );
    }
    for &(x, y) in CELLAR.iter() {
        f.rect(
            x - 0.8,
            y - 0.9,
            x + 0.8,
            y + 0.9,
            WALK - 0.02,
            "st_seal",
            None,
            false,
            None,
        );
        for s in [-1.0f32, 1.0] {
            let y0 = y + if s > 0.0 { 0.012 } else { -0.88 };
            let y1 = y + if s > 0.0 { 0.88 } else { -0.012 };
            b.boxm(
                [x - 0.78, y0, WALK - 0.01],
                [x + 0.78, y1, WALK + 0.016],
                "st_iron",
                0.006,
                None,
                None,
                "",
            );
            b.beam(
                [x - 0.3, y + s * 0.16, WALK + 0.022],
                [x - 0.16, y + s * 0.16, WALK + 0.022],
                0.02,
                0.012,
                "metal_alu",
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        b.tube(
            &[
                [x - 0.72, y - 0.86, WALK],
                [x - 0.72, y - 0.86, WALK + 0.05],
            ],
            0.015,
            "metal_dark",
            5,
            None,
            true,
            None,
        );
    }
}

fn walks_extra(f: &mut Flat, b: &mut Builder) {
    let keep = f.r.clone();
    f.r = rng("walks2");
    let pl = plan();
    let holes = walk_holes(false);
    for w in [&pl.walks[2], &pl.walks[3], &pl.walks[5]] {
        for fi in &pl.fine2 {
            let q = inter(&ccw(fi), w);
            if !q.is_empty() {
                let opts = TilesOpts {
                    org: (-12.07, -10.77),
                    holes: &holes,
                    gap: 0.016,
                    jit: 0.004,
                    ..Default::default()
                };
                tiles(f, &q, 1.52, 1.52, Z::C(WALK), "st_slab", opts);
            }
        }
    }
    let fine = rect(-58.0, 66.0, -25.0, 72.0);
    let q = inter(&ccw(&pl.ped), &pl.walks[2]);
    let parts = minus(&q, &ccw(&fine));
    for p in parts {
        let opts = TilesOpts {
            org: (-65.6, 3.8),
            holes: &holes,
            gap: 0.30,
            jit: 0.003,
            swap: Swap::Rand,
            ..Default::default()
        };
        tiles(f, &p, 2.866, 2.72, Z::C(WALK), "st_paver_grey", opts);
        let mut ps = vec![p];
        for h in holes.iter().map(|h| ccw(h)) {
            let mut next = Vec::new();
            for pp in &ps {
                next.extend(minus(pp, &h));
            }
            ps = next;
        }
        for k in ps {
            f.poly(&k, WALK - 0.004, "st_paver_dark", None, None);
        }
    }
    let dx = -61.3f32;
    b.boxm(
        [dx - 0.17, 4.2, WALK - 0.02],
        [dx + 0.17, 71.6, WALK + 0.006],
        "st_granite",
        0.0,
        None,
        None,
        "",
    );
    for y in arange(4.3, 71.5, 0.17) {
        f.rect(
            dx - 0.10,
            y,
            dx + 0.10,
            y + 0.06,
            WALK + 0.0075,
            "interior_dark",
            None,
            false,
            None,
        );
    }
    let colors = [
        "st_c_white",
        "st_c_cream",
        "st_c_brown",
        "st_text",
        "st_c_red",
        "st_c_yellow",
    ];
    let probs = [0.3f32, 0.25, 0.2, 0.15, 0.05, 0.05];
    for (x0, x1, y0, y1, n) in [
        (-65.2f32, -57.4f32, 4.0f32, 71.5f32, 1300usize),
        (14.4, 24.0, -0.2, 6.6, 380),
        (-92.0, -60.0, 98.6, 105.0, 900),
    ] {
        for _ in 0..n / 2 {
            let x = f.r.uniform(x0, x1);
            let y = f.r.uniform(y0, y1);
            let s = f.r.uniform(0.016, 0.04);
            let mut pts = Vec::with_capacity(6);
            for k in 0..6 {
                let ang = k as f32 * PI / 3.0;
                let sx = f.r.uniform(0.8, 1.2);
                let px = x + s * ang.cos() * sx;
                let sy = f.r.uniform(0.8, 1.2);
                let py = y + s * ang.sin() * sy;
                pts.push((px, py));
            }
            f.poly(&pts, WALK + 0.0078, "st_seal", Some(0.3), None);
        }
        for _ in 0..n / 8 {
            let x = f.r.uniform(x0, x1);
            let y = f.r.uniform(y0, y1);
            let s = f.r.uniform(0.3, 1.5);
            let z = WALK + f.lift(0.009, 0.0003);
            let rn = f.r.uniform(0.0, 0.6);
            let p = rect(x - s / 2.0, y - s / 2.0, x + s / 2.0, y + s / 2.0);
            let uv = vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
            f.poly(&p, z, "st_blob", Some(rn), Some(uv));
        }
        for _ in 0..n / 6 {
            let x = f.r.uniform(x0, x1);
            let y = f.r.uniform(y0, y1);
            let s = f.r.uniform(0.04, 0.13);
            let z = WALK + f.lift(0.013, 0.0004);
            let col = colors[weighted_choice(&mut f.r, &probs)];
            let yaw = f.r.uniform(0.0, 360.0);
            let m = Mat4::t(x, y, 0.0).mul(Mat4::r(yaw, 2));
            f.rect(-s, -s * 0.6, s, s * 0.6, z, col, None, false, Some(m));
        }
    }
    f.r = keep;
}

fn field_pick(i: i32, j: i32, rn: f32) -> (&'static str, f32, bool) {
    ("st_paver_red", rn, (i + j).rem_euclid(2) == 0)
}

fn poly_z(f: &mut Flat, p: &[P2], z: Z, mat: &str, rnd: Option<f32>, uv: Option<Vec<P2>>) {
    let zs: Vec<f32> = p.iter().map(|q| z.at(q.0, q.1)).collect();
    f.poly_list(p, zs, mat, rnd, uv);
}

#[allow(clippy::too_many_arguments)]
fn panels(f: &mut Flat, reg: &[P2], z: Z, org: (f32, f32), s: f32, band: f32, holes: &[Vec<P2>]) {
    let opts = TilesOpts {
        org,
        holes,
        gap: band,
        jit: 0.0,
        stagger: 0.0,
        swap: Swap::Fixed(false),
        pick: Some(field_pick),
    };
    tiles(f, reg, s, s, z, "st_paver_red", opts);
    let g = band / 2.0;
    let (x0, y0, x1, y1) = bb(reg);
    let zz = z.sub(0.003);
    let k0 = ((x0 - org.0) / s).floor() as i64;
    let k1 = ((x1 - org.0) / s).ceil() as i64 + 1;
    for k in k0..k1 {
        let q = inter(
            &rect(org.0 + k as f32 * s - g, y0, org.0 + k as f32 * s + g, y1),
            reg,
        );
        if q.is_empty() {
            continue;
        }
        // o laço de holes no Python original é no-op (`p = p if not _minus... else p`)
        let uv: Vec<P2> = q.iter().map(|a| (a.1, a.0)).collect();
        let zs: Vec<f32> = q.iter().map(|a| zz.at(a.0, a.1)).collect();
        f.poly_list(&q, zs, "st_paver_dark", None, Some(uv));
    }
    let k0 = ((y0 - org.1) / s).floor() as i64;
    let k1 = ((y1 - org.1) / s).ceil() as i64 + 1;
    for k in k0..k1 {
        let p = inter(
            &rect(x0, org.1 + k as f32 * s - g, x1, org.1 + k as f32 * s + g),
            reg,
        );
        if !p.is_empty() {
            let zs: Vec<f32> = p.iter().map(|a| zz.sub(0.002).at(a.0, a.1)).collect();
            f.poly_list(&p, zs, "st_paver_dark", None, None);
        }
    }
}

fn plaza(f: &mut Flat, b: &mut Builder) {
    let pl = plan();
    panels(f, &pl.z_up, Z::C(UPPER), (-35.6, -51.6), 4.8, 0.41, &[]);
    panels(f, &pl.z_upn, Z::C(UPPER), (-35.6, -51.6), 4.8, 0.41, &[]);
    let opts = TilesOpts {
        org: (-38.0, -14.6),
        gap: 0.012,
        ..Default::default()
    };
    tiles(
        f,
        &pl.z_ramp,
        1.24,
        1.24,
        Z::Fn(ramp_z),
        "st_paver_hex",
        opts,
    );
    panels(f, &pl.z_low, Z::C(WALK), (-39.8, -52.3), 4.8, 0.41, &[]);
    panels(f, &pl.z_low2, Z::C(WALK), (-39.8, -52.3), 4.8, 0.41, &[]);
    let opts = TilesOpts {
        org: (-31.0, -52.0),
        gap: 0.01,
        ..Default::default()
    };
    tiles(
        f,
        &pl.z_stair,
        1.24,
        1.24,
        Z::C(WALK),
        "st_paver_grey",
        opts,
    );
    let opts = TilesOpts {
        org: (-34.0, -61.0),
        gap: 0.012,
        swap: Swap::Rand,
        ..Default::default()
    };
    tiles(f, &pl.z_g1, 2.48, 2.48, Z::C(WALK), "st_paver_grey", opts);
    let opts = TilesOpts {
        org: (-33.0, -69.0),
        gap: 0.012,
        ..Default::default()
    };
    tiles(f, &pl.z_g2, 2.5, 2.5, Z::C(WALK), "st_paver_hex", opts);
    // grey service apron around the stands and the oval kiosk
    f.poly(
        &ccw(&[
            (-48.4, -31.2),
            (-42.8, -31.2),
            (-38.0, -39.9),
            (-48.4, -39.9),
        ]),
        UPPER + 0.006,
        "st_paver_grey",
        Some(0.4),
        None,
    );
    f.ribbon(
        &[(-48.4, -39.9), (-38.0, -39.9)],
        0.12,
        UPPER + 0.009,
        "st_bench_stone",
        Some(0.6),
    );
    // step line y = -51.4 (two risers) and its dark nosing
    for (y, z) in [(-51.6f32, UPPER), (-51.95, UPPER - 0.15)] {
        let mut x = -58.0f32;
        while x < -31.4 {
            let l = f.r.uniform(1.8, 2.4).min(-31.4 - x);
            b.boxm(
                [x + 0.006, y - 0.36, 0.0],
                [x + l - 0.006, y + 0.02, z + 0.004],
                "st_paver_dark",
                0.012,
                None,
                None,
                "",
            );
            b.boxm(
                [x + 0.006, y - 0.372, z - 0.03],
                [x + l - 0.006, y - 0.34, z + 0.007],
                "metal_dark",
                0.0,
                None,
                None,
                "",
            );
            x += l;
        }
    }
    // patio platform
    let p = pl.z_patio.clone();
    b.prism(
        &as_arrays(&p),
        0.2,
        PATIO,
        "st_wall_brick",
        false,
        false,
        true,
        None,
        None,
    );
    panels(f, &p, Z::C(PATIO + 0.002), (-35.6, -50.4), 3.6, 0.3, &[]);
    for (ai, ci) in [(0usize, 1usize), (1, 2), (2, 3), (3, 0)] {
        let a = p[ai];
        let c = p[ci];
        if a.0 > -32.1 && c.0 > -32.1 {
            continue;
        }
        b.beam(
            [a.0, a.1, PATIO - 0.05],
            [c.0, c.1, PATIO - 0.05],
            0.30,
            0.12,
            "st_granite",
            [0.0, 0.0, 1.0],
            0.012,
            None,
        );
    }
    // ---- planter walls
    let c_pt = (-24.5f32, -16.0f32);
    let d_pt = (-24.5f32, -48.2f32);
    let e_pt = (-31.1f32, -52.6f32);
    let a_pt = (-37.7f32, -25.2f32);
    let b_pt = (-30.35f32, -16.0f32);
    let top = 1.72f32;
    wall_seg(
        f,
        b,
        c_pt,
        d_pt,
        1.28,
        0.1,
        top,
        -1.0,
        0.10,
        0.04,
        None,
        None,
        0.92,
        "st_wall_brick",
        "st_coping",
    );
    wall_seg(
        f,
        b,
        d_pt,
        e_pt,
        1.28,
        0.1,
        top,
        -1.0,
        0.10,
        0.04,
        None,
        None,
        0.92,
        "st_wall_brick",
        "st_coping",
    );
    wall_seg(
        f,
        b,
        (-31.35, -16.0),
        (c_pt.0, c_pt.1),
        0.62,
        0.1,
        top,
        -1.0,
        0.10,
        0.04,
        None,
        None,
        0.92,
        "st_wall_brick",
        "st_coping",
    );
    let dpoly = ccw(&[
        d_pt,
        (d_pt.0 - 1.32, d_pt.1),
        (d_pt.0 - 1.32, d_pt.1 + 0.72),
        (d_pt.0, d_pt.1 + 0.6),
    ]);
    b.prism(
        &as_arrays(&dpoly),
        0.1,
        top - 0.004,
        "st_wall_brick",
        true,
        false,
        true,
        Some("st_coping"),
        None,
    );
    wall_seg(
        f,
        b,
        a_pt,
        b_pt,
        0.42,
        0.1,
        1.95,
        1.0,
        0.10,
        0.04,
        None,
        None,
        1.1,
        "st_wall_brick",
        "st_coping",
    );
    wall_seg(
        f,
        b,
        (a_pt.0 + 0.62, a_pt.1),
        (b_pt.0 - 0.35, b_pt.1 - 1.25),
        0.62,
        0.2,
        0.98,
        1.0,
        0.10,
        0.04,
        None,
        None,
        1.3,
        "st_wall_brick",
        "st_paver_grey",
    );
    for t in linspace(0.04, 0.96, 9) {
        let px = a_pt.0 * (1.0 - t) + b_pt.0 * t;
        let py = a_pt.1 * (1.0 - t) + b_pt.1 * t;
        b.boxm(
            [px - 0.12, py - 0.02, 1.955],
            [px + 0.12, py + 0.30, 1.99],
            "metal_dark",
            0.01,
            None,
            None,
            "",
        );
    }
    b.prism(
        &[
            [-30.28, -50.2],
            [-25.7, -47.6],
            [-25.7, -16.5],
            [-30.28, -16.5],
        ],
        0.5,
        1.46,
        "soil",
        true,
        false,
        true,
        None,
        None,
    );
    b.boxm(
        [-30.42, -50.6, 0.5],
        [-30.22, -16.6, 1.60],
        "st_granite",
        0.02,
        None,
        None,
        "",
    );
    // pale stone bench strip between patio and hedge
    let mut y = -21.3f32;
    while y > -50.2 {
        let l = 2.35f32;
        let y1 = y - l;
        b.boxm(
            [-32.02, y1.max(-50.9) + 0.007, 0.92],
            [-30.44, y - 0.007, 1.06],
            "st_bench_stone",
            0.018,
            None,
            None,
            "",
        );
        b.boxm(
            [-31.9, y1.max(-50.9), 0.5],
            [-30.5, y, 0.92],
            "st_wall_brick",
            0.0,
            None,
            Some(0.4),
            "Zz",
        );
        y = y1;
    }
    b.boxm(
        [-32.05, -37.75, 1.06],
        [-30.4, -37.6, 1.30],
        "metal_dark",
        0.01,
        None,
        None,
        "",
    );
    for y in arange(-24.0, -50.0, -4.7) {
        b.boxm(
            [-32.0, y - 0.025, 1.06],
            [-31.4, y + 0.025, 1.11],
            "metal_alu",
            0.005,
            None,
            None,
            "",
        );
    }
    for y in arange(-18.0, -47.0, -3.1) {
        b.cyl(
            [-25.95, y, 1.46],
            [-25.95, y, 1.62],
            0.07,
            "metal_dark",
            8,
            None,
            true,
            None,
            true,
        );
    }
    // ---- north-west beds
    wall_seg(
        f,
        b,
        (-53.0, -15.2),
        (-39.0, -15.2),
        0.42,
        0.1,
        1.38,
        -1.0,
        0.10,
        0.04,
        None,
        None,
        1.2,
        "st_wall_brick",
        "st_coping",
    );
    wall_seg(
        f,
        b,
        (-38.25, -15.2),
        (-43.9, -22.9),
        1.0,
        0.1,
        2.35,
        -1.0,
        0.10,
        0.04,
        Some(1.0),
        Some(0.5),
        0.9,
        "st_wall_brick",
        "st_coping",
    );
    wall_seg(
        f,
        b,
        (-38.25, -15.2),
        (-39.05, -15.2),
        0.42,
        0.1,
        1.6,
        1.0,
        0.10,
        0.04,
        None,
        None,
        0.92,
        "st_wall_brick",
        "st_coping",
    );
    for (lo, hi) in [
        ([-52.7f32, -24.7f32, 0.3f32], [-49.3f32, -24.35f32, 1.12f32]),
        ([-49.6, -24.35, 0.3], [-49.3, -15.6, 1.12]),
    ] {
        b.boxm(lo, hi, "st_granite", 0.02, None, None, "");
    }
    b.boxm(
        [-52.7, -24.4, 0.3],
        [-49.5, -15.6, 1.04],
        "soil",
        0.0,
        None,
        None,
        "",
    );
    // ---- terrace, steps and railings south-east of the planter
    let mut dv = (e_pt.0 - d_pt.0, e_pt.1 - d_pt.1);
    let dl = (dv.0 * dv.0 + dv.1 * dv.1).sqrt();
    dv = (dv.0 / dl, dv.1 / dl);
    let mut nv = (dv.1, -dv.0);
    if nv.1 >= 0.0 {
        nv = (-nv.0, -nv.1);
    }
    let o = (-26.0f32, -50.9f32);
    let mut mm = Mat4::IDENTITY.0;
    mm[0] = -dv.0;
    mm[4] = -dv.1;
    mm[1] = -nv.0;
    mm[5] = -nv.1;
    mm[3] = o.0;
    mm[7] = o.1;
    let mm = Mat4(mm);
    for k in 0..3 {
        let ymax = -0.9 + if k == 0 { 1.2 } else { 0.0 };
        b.boxm(
            [-4.4, -1.55 - k as f32 * 0.36, 0.0],
            [1.5, ymax, WALK + 0.15 * (3 - k) as f32 - 0.01],
            "st_paver_grey",
            0.012,
            Some(mm),
            None,
            "",
        );
    }
    b.boxm(
        [-3.1, -5.2, 0.0],
        [0.9, -2.35, WALK + 0.16],
        "st_wall_brick",
        0.0,
        Some(mm),
        None,
        "",
    );
    let f2: Vec<P2> = rect(-3.1, -5.2, 0.9, -2.35)
        .iter()
        .map(|&(x, y)| {
            (
                mm.0[0] * x + mm.0[1] * y + mm.0[3],
                mm.0[4] * x + mm.0[5] * y + mm.0[7],
            )
        })
        .collect();
    f.poly(&f2, WALK + 0.165, "st_coping", Some(0.9), None);
    for (x0, y0, y1) in [
        (-3.1f32, -5.1f32, -1.0f32),
        (0.9, -5.1, -1.0),
        (-1.1, -5.1, -1.0),
    ] {
        for hgt in [0.55f32, 1.0] {
            let pts: Vec<[f32; 3]> = [(y0, 0.18), (y0, hgt + 0.16), (y1, hgt + 0.45), (y1, 0.42)]
                .iter()
                .map(|&(yy, hz)| mm.point([x0, yy, WALK + hz]))
                .collect();
            b.tube(&pts, 0.028, "metal_alu", 7, None, true, None);
        }
    }
    for (p0, q0, h) in [
        ((-34.1f32, -61.6f32), (-24.15f32, -55.75f32), 1.12f32),
        ((-32.9, -69.3), (-24.1, -64.2), 0.98),
    ] {
        wall_seg(
            f,
            b,
            p0,
            q0,
            0.42,
            0.0,
            h,
            -1.0,
            0.10,
            0.04,
            None,
            None,
            1.05,
            "st_wall_brick",
            "st_coping",
        );
        for t in linspace(0.06, 0.94, 8) {
            let cx = p0.0 + (q0.0 - p0.0) * t;
            let cy = p0.1 + (q0.1 - p0.1) * t;
            b.cyl(
                [cx + 0.1, cy - 0.2, h],
                [cx + 0.1, cy - 0.2, h + 0.03],
                0.05,
                "metal_dark",
                8,
                None,
                true,
                None,
                true,
            );
        }
    }
    for k in 0..7 {
        f.rect(
            -23.95,
            -73.0 + k as f32 * 1.2,
            -23.75,
            -72.2 + k as f32 * 1.2,
            WALK + 0.006,
            "st_bench_stone",
            None,
            false,
            None,
        );
    }
}

fn kiosk(b: &mut Builder) {
    let (cx, cy, hw, hl, z) = (-40.35f32, -35.3f32, 1.78f32, 3.42f32, UPPER);
    let n = 20usize;
    let oval = |k: f32, dx: f32, dy: f32| -> Vec<P2> {
        let r = hw + k;
        let s = hl - hw;
        let a = linspace(0.0, PI, n);
        let mut out = Vec::with_capacity(2 * n);
        for &t in &a {
            out.push((cx + dx + r * t.cos(), cy + dy + s + r * t.sin()));
        }
        for &t in &a {
            out.push((cx + dx - r * t.cos(), cy + dy - s - r * t.sin()));
        }
        out
    };
    let band =
        |b: &mut Builder, o: f32, i: f32, z0: f32, z1: f32, mt: &str, dx: f32, dy: f32, rn: f32| {
            let oo = oval(o, dx, dy);
            let ii = oval(i, dx, dy);
            let m = oo.len();
            let mut v = Vec::with_capacity(4 * m);
            for &(x, y) in &oo {
                v.push([x, y, z0]);
            }
            for &(x, y) in &oo {
                v.push([x, y, z1]);
            }
            for &(x, y) in &ii {
                v.push([x, y, z1]);
            }
            for &(x, y) in &ii {
                v.push([x, y, z0]);
            }
            let k: Vec<u32> = (0..m as u32).collect();
            let j: Vec<u32> = (0..m as u32).map(|x| (x + 1) % m as u32).collect();
            for q in 0..4usize {
                let qm = q * m;
                let q2 = (q + 1) % 4 * m;
                let faces: Vec<Vec<u32>> = (0..m)
                    .map(|ii| {
                        vec![
                            k[ii] + qm as u32,
                            j[ii] + qm as u32,
                            j[ii] + q2 as u32,
                            k[ii] + q2 as u32,
                        ]
                    })
                    .collect();
                b.add(v.clone(), faces, mt, None, Some(rn), q == 0 || q == 2);
            }
        };
    b.prism(
        &as_arrays(&oval(0.25, 0.0, 0.0)),
        z - 0.1,
        z + 0.10,
        "st_granite",
        true,
        false,
        true,
        None,
        None,
    );
    b.prism(
        &as_arrays(&oval(-0.28, 0.0, 0.0)),
        z + 0.1,
        z + 3.1,
        "st_glass_dark",
        false,
        false,
        true,
        None,
        None,
    );
    band(
        b,
        -0.2,
        -0.3,
        z + 0.1,
        z + 0.55,
        "metal_dark",
        0.0,
        0.0,
        0.5,
    );
    band(
        b,
        -0.2,
        -0.3,
        z + 2.55,
        z + 3.1,
        "metal_dark",
        0.0,
        0.0,
        0.5,
    );
    for p in oval(-0.22, 0.0, 0.0).iter().step_by(2) {
        b.beam(
            [p.0, p.1, z + 0.1],
            [p.0, p.1, z + 3.1],
            0.06,
            0.06,
            "metal_alu",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    band(
        b,
        0.06,
        -0.20,
        z + 3.05,
        z + 3.62,
        "st_c_white",
        0.0,
        0.0,
        0.5,
    );
    band(
        b,
        0.10,
        -0.16,
        z + 3.50,
        z + 3.58,
        "st_c_white",
        0.0,
        0.0,
        0.5,
    );
    b.prism(
        &as_arrays(&oval(-0.18, 0.0, 0.0)),
        z + 3.2,
        z + 3.46,
        "roof_membrane_grey",
        true,
        false,
        true,
        Some("st_c_black"),
        None,
    );
    for k in 0..5 {
        let y = cy - 2.2 + k as f32 * 1.1;
        let w = if (y - cy).abs() < hl - hw {
            0.88 * hw
        } else {
            0.66 * hw
        };
        b.boxm(
            [cx - w, y - 0.012, z + 3.46],
            [cx + w, y + 0.012, z + 3.485],
            "metal_dark",
            0.0,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [cx - 0.3, cy - 0.25, z + 3.46],
        [cx + 0.25, cy + 0.35, z + 3.72],
        "metal_grey",
        0.03,
        None,
        None,
        "",
    );
    b.cyl(
        [cx + 0.1, cy - 1.6, z + 3.46],
        [cx + 0.1, cy - 1.6, z + 3.75],
        0.16,
        "metal_galv",
        12,
        None,
        true,
        None,
        true,
    );
    band(
        b,
        0.62,
        0.40,
        z + 1.0,
        z + 1.34,
        "st_c_white",
        0.42,
        -0.10,
        0.5,
    );
    band(
        b,
        0.55,
        0.36,
        z + 0.82,
        z + 1.0,
        "metal_dark",
        0.42,
        -0.10,
        0.5,
    );
    for p in oval(0.5, 0.42, -0.1).iter().skip(1).step_by(4) {
        b.cyl(
            [p.0, p.1, z],
            [p.0, p.1, z + 1.0],
            0.045,
            "metal_alu",
            8,
            None,
            true,
            None,
            true,
        );
    }
    for y in [-36.6f32, -35.2, -33.8] {
        ad(b, cx + hw - 0.235, y, z + 0.95, z + 2.4, 1.1, 90.0);
    }
}

fn stand(b: &mut Builder, cx: f32, cy: f32, seed: &str) {
    let mut r = rng(seed);
    let z = UPPER;
    let w = 1.38f32;
    let l = 3.15f32;
    for x in [-w + 0.08, w - 0.08] {
        for y in [-l + 0.1, 0.0, l - 0.1] {
            b.cyl(
                [cx + x, cy + y, z],
                [cx + x, cy + y, z + 2.75],
                0.04,
                "metal_grey",
                8,
                None,
                true,
                None,
                true,
            );
            b.cyl(
                [cx + x, cy + y, z],
                [cx + x, cy + y, z + 0.03],
                0.11,
                "metal_dark",
                10,
                None,
                true,
                None,
                true,
            );
        }
        b.beam(
            [cx + x, cy - l, z + 2.72],
            [cx + x, cy + l, z + 2.72],
            0.06,
            0.10,
            "metal_white",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let n = 23;
    for i in 0..n {
        let y = cy - l + (i as f32 + 0.5) * 2.0 * l / n as f32;
        let h = l / n as f32 - 0.015;
        let mt = if i % 2 != 0 {
            "st_cloth_white"
        } else {
            "st_cloth_blue"
        };
        for s in [-1.0f32, 1.0] {
            let v = vec![
                [cx, y - h, z + 3.05],
                [cx, y + h, z + 3.05],
                [cx + s * (w + 0.12), y + h, z + 2.78],
                [cx + s * (w + 0.12), y - h, z + 2.78],
            ];
            let face = if s < 0.0 {
                vec![0u32, 1, 2, 3]
            } else {
                vec![3, 2, 1, 0]
            };
            let rn = r.random();
            b.add(v.clone(), vec![face], mt, None, Some(rn), false);
            let v2: Vec<[f32; 3]> = v.iter().map(|p| [p[0], p[1], p[2] - 0.02]).collect();
            let face2 = if s < 0.0 {
                vec![3u32, 2, 1, 0]
            } else {
                vec![0, 1, 2, 3]
            };
            b.add(v2, vec![face2], mt, None, Some(0.3), false);
        }
    }
    for s in [-1.0f32, 1.0] {
        b.beam(
            [cx, cy + s * l, z + 2.98],
            [cx, cy + s * (l + 0.001) + s * 0.04, z + 2.98],
            0.2,
            0.1,
            "metal_white",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    b.beam(
        [cx, cy - l, z + 3.06],
        [cx, cy + l, z + 3.06],
        0.07,
        0.05,
        "metal_white",
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
    for s in [-1.0f32, 1.0] {
        b.boxm(
            [cx + s * (w + 0.12) - 0.015, cy - l, z + 2.55],
            [cx + s * (w + 0.12) + 0.015, cy + l, z + 2.79],
            "st_cloth_white",
            0.0,
            None,
            Some(0.3),
            "",
        );
    }
    b.boxm(
        [cx - w + 0.05, cy - l - 0.02, z + 2.42],
        [cx + w - 0.05, cy - l + 0.02, z + 2.78],
        "st_c_maroon",
        0.005,
        None,
        None,
        "",
    );
    b.boxm(
        [cx - 0.95, cy - l + 0.35, z],
        [cx + 0.95, cy + l - 0.35, z + 0.92],
        "st_c_maroon",
        0.03,
        None,
        None,
        "",
    );
    b.boxm(
        [cx - 1.05, cy - l + 0.25, z + 0.92],
        [cx + 1.05, cy + l - 0.25, z + 0.97],
        "wood_plank",
        0.01,
        None,
        None,
        "",
    );
    let cols = [
        "st_c_red",
        "st_c_white",
        "st_c_yellow",
        "st_c_green",
        "st_c_brown",
        "st_c_blue",
    ];
    for _ in 0..46 {
        let s = r.uniform(0.10, 0.24);
        let x = cx + r.uniform(-0.85, 0.85);
        let y = cy + r.uniform(-l + 0.5, l - 0.5);
        let mt = cols[r.choice(cols.len())];
        let rot = r.uniform(0.0, 90.0);
        b.cbox(
            [x, y, z + 0.97 + s / 2.0],
            [s * 1.4, s, s],
            mt,
            0.008,
            rot,
            None,
            "",
        );
    }
}

// ================================================================= build helpers (ground facades)
pub(crate) fn build_roads_and_walks(f: &mut Flat, b: &mut Builder) {
    roads(f, b);
    markings(f);
    walks(f, b);
    walks_extra(f, b);
}

pub(crate) fn build_plaza_part(f: &mut Flat, p: &mut Builder) {
    plaza(f, p);
}

pub(crate) fn build_kiosk_and_stands(p: &mut Builder) {
    kiosk(p);
    stand(p, -45.25, -34.3, "s1");
    stand(p, -45.25, -44.3, "s2");
}
