//! Built-in cinematic-city kit for the dev studio: the starter street corner (`quarteirao`, port of
//! the kit's `templates/assets/example_block.py`), the parametric city generator (`cidade`) that
//! lets the owner create a city by hand from the studio (streets, sidewalks, blocks, buildings with
//! floors, window grids, parapets, roofs and roof-kit props, picked deterministically from `seed`)
//! and the roof-kit props (`kit_prop`, ported from `assets/kit_roof.py`).
//!
//! OWNER: artista GEOMETRIA. Stay Z-up (+Z up, the kit's axes), 1 unit = 1 metre.

use crate::math::*;
use crate::mesh::{Builder, Mesh, Part};
use serde_json::Value;
use std::f32::consts::PI;

// =====================================================================================
// Small local geometry helpers shared by the props and the city
// =====================================================================================

/// Face frame (kit `_face`): origin `o`, +X along `u`, +Y along `v`, +Z = X × Y (outward).
fn face_mat(o: V3, u: V3, v: V3) -> (Mat4, f32, f32) {
    let lu = len(u).max(1e-9);
    let lv = len(v).max(1e-9);
    let x = mul(u, 1.0 / lu);
    let y = mul(v, 1.0 / lv);
    let z = cross(x, y);
    (Mat4([x[0], y[0], z[0], o[0], x[1], y[1], z[1], o[1], x[2], y[2], z[2], o[2], 0.0, 0.0, 0.0, 1.0]), lu, lv)
}

/// Face of an axis box (kit `_bf`): `'x' 'X' 'y' 'Y' 'Z'` (lower case = min side), seen from
/// outside: +X to the right, +Y up, +Z outward.
fn bf_face(lo: V3, hi: V3, s: char) -> (Mat4, f32, f32) {
    let (a, b, c) = (lo[0], lo[1], lo[2]);
    let (d, e, f) = (hi[0], hi[1], hi[2]);
    let (o, u, v) = match s {
        'y' => ([a, b, c], [d - a, 0.0, 0.0], [0.0, 0.0, f - c]),
        'Y' => ([d, e, c], [a - d, 0.0, 0.0], [0.0, 0.0, f - c]),
        'X' => ([d, b, c], [0.0, e - b, 0.0], [0.0, 0.0, f - c]),
        'x' => ([a, e, c], [0.0, b - e, 0.0], [0.0, 0.0, f - c]),
        _ => ([a, b, f], [d - a, 0.0, 0.0], [0.0, e - b, 0.0]),
    };
    face_mat(o, u, v)
}

/// Revolve a (r, z) profile about Z (kit `kit_roof._lathe`): outside = profile running upward;
/// corners stay crisp; a profile point on the axis becomes a triangle fan.
fn lathe(b: &mut Builder, prof: &[(f32, f32)], mat: &str, seg: usize, m: Option<Mat4>, rnd: Option<f32>, smooth: bool) {
    if prof.len() < 2 {
        return;
    }
    let r = rnd.unwrap_or_else(|| b.rnd());
    let n = seg.max(3);
    let cs: Vec<[f32; 2]> = (0..n).map(|i| { let a = i as f32 * 2.0 * PI / n as f32; [a.cos(), a.sin()] }).collect();
    for w in prof.windows(2) {
        let (ra, za) = w[0];
        let (rb, zb) = w[1];
        if ((rb - ra) * (rb - ra) + (zb - za) * (zb - za)).sqrt() < 1e-6 {
            continue;
        }
        let mut v: Vec<V3> = Vec::with_capacity(2 * n);
        for c in &cs {
            v.push([c[0] * ra, c[1] * ra, za]);
        }
        for c in &cs {
            v.push([c[0] * rb, c[1] * rb, zb]);
        }
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity(n);
        for i in 0..n {
            let j = (i + 1) % n;
            let f = if ra < 1e-6 {
                vec![i as u32, (j + n) as u32, (i + n) as u32]
            } else if rb < 1e-6 {
                vec![i as u32, j as u32, (i + n) as u32]
            } else {
                vec![i as u32, j as u32, (j + n) as u32, (i + n) as u32]
            };
            faces.push(f);
        }
        if let Some(mm) = m {
            for p in &mut v {
                *p = mm.point(*p);
            }
        }
        b.add(v, faces, mat, None, Some(r), smooth);
    }
}

/// Real slats over an (optional) dark recess on a face frame (kit `kit_roof._louvre`).
fn louvre(b: &mut Builder, f: Mat4, w: f32, h: f32, n: usize, mat: &str, depth: f32, th: f32, ang: f32, back_mat: Option<&str>, back_d: f32) {
    if w <= 0.05 || h <= 0.05 {
        return;
    }
    if let Some(bm) = back_mat {
        let p = |x: f32, y: f32| f.point([x, y, -back_d]);
        b.quad(p(0.0, 0.0), p(w, 0.0), p(w, h), p(0.0, h), bm, None, None);
    }
    let n = n.max(1);
    let a = ang.to_radians();
    let (c, s) = (a.cos(), a.sin());
    // columns: X=(1,0,0), Y=(0,-s,c), Z=(0,-c,-s)
    let basis = Mat4([1.0, 0.0, 0.0, 0.0, 0.0, -s, -c, 0.0, 0.0, c, -s, 0.0, 0.0, 0.0, 0.0, 1.0]);
    for k in 0..n {
        let t = (k as f32 + 0.5) / n as f32 * h;
        let m = f.mul(Mat4::t(0.0, t, -depth * 0.42)).mul(basis);
        let r = Some(b.rnd());
        b.boxm([0.0, -th * 0.5, -depth * 0.5], [w, th * 0.5, depth * 0.5], mat, 0.0, Some(m), r, "");
        b.boxm([0.0, depth * 0.5 - 0.012, th * 0.5], [w, depth * 0.5, th * 0.5 + 0.018], mat, 0.0, Some(m), r, "");
    }
}

/// Picture frame round a face rectangle (kit `_frame_rect`).
fn frame_rect(b: &mut Builder, f: Mat4, w: f32, h: f32, bar: f32, mat: &str, th: f32, bevel: f32, back: f32) {
    let r = Some(b.rnd());
    for (x0, y0, x1, y1) in [(0.0, 0.0, w, bar), (0.0, h - bar, w, h), (0.0, bar, bar, h - bar), (w - bar, bar, w, h - bar)] {
        b.boxm([x0, y0, -back], [x1, y1, th], mat, bevel, Some(f), r, "");
    }
}

/// Pull handle (kit `_handle`) on a face frame.
fn handle(b: &mut Builder, f: Mat4, u: f32, v: f32, l: f32, mat: &str, vert: bool) {
    let (a, c) = if vert { ([u, v - l * 0.5], [u, v + l * 0.5]) } else { ([u - l * 0.5, v], [u + l * 0.5, v]) };
    let pts = [f.point([a[0], a[1], 0.0]), f.point([a[0], a[1], 0.05]), f.point([c[0], c[1], 0.05]), f.point([c[0], c[1], 0.0])];
    b.tube(&pts, 0.009, mat, 6, Some(0.02), true, None);
}

/// Two-sided flat plate from 4 points (order free; the winding is fixed against `n`).
fn plate2(b: &mut Builder, p: [V3; 4], n: V3, th: f32, mat: &str) {
    let o = mul(n, th * 0.5);
    let a: Vec<V3> = p.iter().map(|&q| sub(q, o)).collect();
    let c: Vec<V3> = p.iter().map(|&q| add(q, o)).collect();
    let nn = cross(sub(p[1], p[0]), sub(p[2], p[0]));
    let r = Some(b.rnd());
    if dot(nn, n) >= 0.0 {
        b.add(a, vec![vec![0, 1, 2, 3]], mat, None, r, false);
        b.add(c, vec![vec![3, 2, 1, 0]], mat, None, r, false);
    } else {
        b.add(a, vec![vec![3, 2, 1, 0]], mat, None, r, false);
        b.add(c, vec![vec![0, 1, 2, 3]], mat, None, r, false);
    }
}

/// Fixed ladder from `p0` (foot) to `p1` (top), `out` = climber's side (kit `_ladder`, simplified
/// to square rails, rungs and an optional safety cage).
#[allow(clippy::too_many_arguments)]
fn ladder(b: &mut Builder, p0: V3, p1: V3, out: V3, mat: &str, w: f32, cage: bool, ext: f32) {
    let o = norm(out);
    let d = sub(p1, p0);
    let l = len(d);
    if l < 0.2 {
        return;
    }
    let dn = mul(d, 1.0 / l);
    let s = norm(cross(dn, o));
    let rl = Some(b.rnd());
    for k in [-1.0f32, 1.0] {
        let a = add(p0, mul(s, k * w * 0.5));
        b.beam(a, add(a, mul(dn, l + ext)), 0.012, 0.055, mat, o, 0.0, rl);
    }
    let n = ((l / 0.3) as usize).max(2);
    for k in 0..=n {
        let c = add(p0, mul(dn, 0.15 + (l - 0.2) * k as f32 / n as f32));
        b.cyl(sub(c, mul(s, w * 0.5)), add(c, mul(s, w * 0.5)), 0.012, mat, 6, None, false, rl, true);
    }
    let mut t = 0.4f32;
    while t < l {
        for k in [-1.0f32, 1.0] {
            let a = add(add(p0, mul(dn, t)), mul(s, k * w * 0.5));
            b.beam(a, sub(a, mul(o, 0.2)), 0.04, 0.012, mat, dn, 0.0, rl);
        }
        t += 1.8;
    }
    if cage && l > 2.6 {
        let r0 = 0.37f32;
        let stand = 0.36f32;
        let mut z = 2.2f32;
        let angs: Vec<f32> = (0..=10).map(|i| (-118.0 + 236.0 * i as f32 / 10.0).to_radians()).collect();
        while z < l + 0.05 {
            let base = add(p0, mul(dn, z));
            let mut pts = vec![sub(base, mul(s, w * 0.5))];
            for a in &angs {
                pts.push(add(base, add(mul(o, stand + r0 * a.cos()), mul(s, r0 * a.sin()))));
            }
            pts.push(add(base, mul(s, w * 0.5)));
            for q in pts.windows(2) {
                b.beam(q[0], q[1], 0.04, 0.007, mat, o, 0.0, rl);
            }
            z += 0.95;
        }
        for i in (0..=10).step_by(2) {
            let a = angs[i];
            let off = add(mul(o, stand + r0 * a.cos()), mul(s, r0 * a.sin()));
            b.beam(add(add(p0, mul(dn, 2.15)), off), add(add(p0, mul(dn, l + ext - 0.05)), off), 0.035, 0.007, mat, norm(add(mul(o, a.cos()), mul(s, a.sin()))), 0.0, rl);
        }
    }
}

/// Roof-opening curb (kit `_curb`): tar pad, welded curb box, cap flange.
fn curb(b: &mut Builder, w: f32, d: f32, h: f32, mat: &str) {
    b.boxm([-w * 0.5 - 0.22, -d * 0.5 - 0.22, 0.0], [w * 0.5 + 0.22, d * 0.5 + 0.22, 0.04], "roof_tar", 0.012, None, None, "");
    b.boxm([-w * 0.5, -d * 0.5, 0.0], [w * 0.5, d * 0.5, h], mat, 0.012, None, None, "");
    b.boxm([-w * 0.5 - 0.035, -d * 0.5 - 0.035, h - 0.06], [w * 0.5 + 0.035, d * 0.5 + 0.035, h], mat, 0.01, None, None, "");
}

/// Glazed plane with glazing bars; `quad` = 4 corners CCW from outside (kit `_glazed`).
fn glazed(b: &mut Builder, quad: [V3; 4], nu: usize, nv: usize, mat_bar: &str, bar: f32, rr: &mut Rng) {
    let [a, bb, c, d] = quad;
    let n = norm(cross(sub(bb, a), sub(d, a)));
    let p = |u: f32, v: f32| -> V3 { lerp3(lerp3(a, bb, u), lerp3(d, c, u), v) };
    for i in 0..nu {
        for j in 0..nv {
            let (u0, u1, v0, v1) = (i as f32 / nu as f32, (i + 1) as f32 / nu as f32, j as f32 / nv as f32, (j + 1) as f32 / nv as f32);
            let o = mul(n, rr.range(0.0, 0.004));
            b.quad(add(p(u0, v0), o), add(p(u1, v0), o), add(p(u1, v1), o), add(p(u0, v1), o), "glass_skylight", None, None);
        }
    }
    for i in 0..=nu {
        let a2 = add(p(i as f32 / nu as f32, 0.0), mul(n, 0.012));
        let b2 = add(p(i as f32 / nu as f32, 1.0), mul(n, 0.012));
        if len(sub(b2, a2)) > 0.05 {
            b.beam(a2, b2, bar, 0.035, mat_bar, n, 0.005, None);
        }
    }
    for j in 0..=nv {
        let a2 = add(p(0.0, j as f32 / nv as f32), mul(n, 0.008));
        let b2 = add(p(1.0, j as f32 / nv as f32), mul(n, 0.008));
        if len(sub(b2, a2)) > 0.05 {
            b.beam(a2, b2, bar * 0.8, 0.03, mat_bar, n, 0.0, None);
        }
    }
}

/// Axial fan stack: shroud ring with rolled lip, dark well, struts, hub, static pitched blades and
/// an optional guard (simplified port of `_shroud` + `_add_fan`; the rotor does not spin here).
#[allow(clippy::too_many_arguments)]
fn add_fan(b: &mut Builder, rr: &mut Rng, c: V3, r: f32, sh: f32, blades: usize, chord: f32, mat_shroud: &str, mat_blade: &str, guard: bool) {
    let t = if r > 0.6 { 0.035 } else { 0.018 };
    let ro = r + t + 0.02;
    let m = Some(Mat4::tv(c));
    let prof = [
        (ro + 0.07 + t, 0.0),
        (ro + 0.07 + t, 0.02),
        (ro + t, 0.035),
        (ro + t * 0.4, sh * 0.45),
        (ro + t * 0.4, sh - 0.07),
        (ro + t * 1.6, sh - 0.03),
        (ro + t * 1.6, sh),
        (r + 0.012, sh),
        (r + 0.006, sh * 0.5),
        (r + 0.05, 0.0),
        (r + 0.05, -0.02),
    ];
    lathe(b, &prof, mat_shroud, if r > 0.6 { 18 } else { 14 }, m, None, true);
    lathe(b, &[(r + 0.05, 0.012), (0.0, 0.012)], "interior_dark", if r > 0.6 { 16 } else { 12 }, m, None, false);
    let zm = sh * 0.22;
    let nstr = if r > 0.6 { 4 } else { 2 };
    for k in 0..nstr {
        let a = (k as f32 * if r > 0.6 { 90.0 } else { 180.0 } + 20.0).to_radians();
        b.cyl(add(c, [a.cos() * r * 0.12, a.sin() * r * 0.12, zm]), add(c, [a.cos() * (r + 0.01), a.sin() * (r + 0.01), zm]), r * 0.028 + 0.008, "metal_dark", 6, None, true, None, true);
    }
    b.cyl(add(c, [0.0, 0.0, 0.02]), add(c, [0.0, 0.0, zm + r * 0.1]), r * 0.13, "metal_dark", 8, None, true, None, true);
    let zrot = c[2] + sh * 0.58;
    let hub = r * 0.15;
    lathe(b, &[(0.0, -hub * 0.5), (hub, -hub * 0.5), (hub, hub * 0.35), (hub * 0.82, hub * 0.62), (hub * 0.4, hub * 0.82), (0.0, hub * 0.88)], "metal_grey", 10, Some(Mat4::t(c[0], c[1], zrot)), None, true);
    let half = chord * r * 0.45;
    let hz = (r * 0.014).max(0.006);
    let pitch = rr.range(26.0, 38.0);
    for k in 0..blades {
        let a = k as f32 * 360.0 / blades as f32 + rr.range(-4.0, 4.0);
        let bl = Mat4::tv([c[0], c[1], zrot]).mul(Mat4::r(a, 2)).mul(Mat4::r(pitch, 0));
        let rh = r * (0.9 + rr.range(-0.03, 0.03));
        b.boxm([r * 0.15, -half, -hz], [rh, half, hz], mat_blade, 0.0, Some(bl), None, "");
    }
    if guard {
        let zg = zrot + sh * 0.36;
        for k in 1..=2 {
            let q = r * k as f32 / 2.0;
            b.ring([c[0], c[1], zg], q + 0.008, q - 0.008, 0.012, mat_shroud, 12, None, None);
        }
    }
}

/// Steel dunnage under a tank (kit `_stand`, simplified): 4 I-beam columns on concrete plinths and
/// base plates, perimeter I-beams, X bracing in angle steel and a bottom tie. Returns the top of
/// the perimeter beams (`leg - top_gap`).
#[allow(clippy::too_many_arguments)]
fn tank_stand(b: &mut Builder, half: f32, leg: f32, mat: &str, beam: f32, col: f32, top_gap: f32, _rr: &mut Rng) -> f32 {
    let zs_top = leg - top_gap;
    let z_col_top = zs_top - beam;
    let pad = 0.16f32;
    let corners = [(-half, -half), (half, -half), (half, half), (-half, half)];
    let rl: Option<f32> = Some(b.rnd());
    for &(x, y) in &corners {
        b.boxm([x - 0.3, y - 0.3, 0.0], [x + 0.3, y + 0.3, pad], "concrete_dirty", 0.03, None, None, "");
        b.boxm([x - col * 0.75, y - col * 0.75, pad], [x + col * 0.75, y + col * 0.75, pad + 0.025], mat, 0.0, None, rl, "");
        b.ibeam([x, y, pad + 0.025], [x, y, z_col_top], col, col, mat, 0.02, [0.0, 1.0, 0.0], rl);
        let s = col * 0.75;
        b.boxm([x - s, y - s, z_col_top - 0.03], [x + s, y + s, z_col_top], mat, 0.0, None, rl, "");
    }
    let e = half + beam * 0.7;
    let zc = zs_top - beam * 0.5;
    for s in [-1.0f32, 1.0] {
        b.ibeam([-e, s * half, zc], [e, s * half, zc], beam * 0.7, beam, mat, 0.02, [0.0, 0.0, 1.0], rl);
        b.ibeam([s * half, -half + 0.08, zc], [s * half, half - 0.08, zc], beam * 0.7, beam, mat, 0.02, [0.0, 0.0, 1.0], rl);
    }
    let (zl, zh) = (0.44f32, z_col_top - 0.06);
    if zh - zl > 0.5 {
        for i in 0..4 {
            let (xa, ya) = corners[i];
            let (xb, yb) = corners[(i + 1) % 4];
            let n = norm([(xa + xb) * 0.5, (ya + yb) * 0.5, 0.0]);
            let off = mul(n, col * 0.55);
            let a = add([xa, ya, zl], off);
            let bb = add([xb, yb, zl], off);
            b.angle(a, [a[0], a[1], zh], 0.07, mat, 0.01, n, rl);
            b.angle(bb, [bb[0], bb[1], zh], 0.07, mat, 0.01, n, rl);
            let off_b = mul(n, col * 0.6);
            b.angle(add([xa, ya, 0.42], off_b), add([xb, yb, 0.42], off_b), 0.07, mat, 0.01, n, rl);
        }
    }
    zs_top
}

/// Small lumpy ellipsoid for tree canopies (low-poly lathe sphere).
fn blob(b: &mut Builder, c: V3, rad: V3, mat: &str, rnd: Option<f32>) {
    let prof = [(0.0f32, -1.0f32), (0.66, -0.72), (1.0, 0.05), (0.62, 0.78), (0.0, 1.0)];
    let m = Mat4::tv(c).mul(Mat4::s(rad[0], rad[1], rad[2]));
    lathe(b, &prof, mat, 6, Some(m), rnd, true);
}

// =====================================================================================
// Roof kit props (`assets/kit_roof.py`, simplified with real parts and kit materials)
// =====================================================================================

fn prop_tank_wood(b: &mut Builder, rr: &mut Rng) {
    let r = rr.range(1.8, 2.25);
    let h = rr.range(3.5, 4.3);
    let leg = rr.range(2.0, 3.0);
    let tp = 0.965f32;
    let body_mat = "kit_cedar";
    let roof_mat = "kit_cedar_roof";
    let steel_mat = "metal_rust_dark";
    let ladder_side = 215.0f32;
    let half = r * 0.94;
    let zs_top = tank_stand(b, half, leg, steel_mat, 0.22, 0.18, 0.17, rr);
    // chime joists (timber), from top of steel to leg
    let nj = ((r * 3.6) as usize).max(6);
    let rj: Option<f32> = None;
    for k in 0..nj {
        let x = -r * 0.93 + 1.86 * r * k as f32 / (nj - 1) as f32;
        let l = ((r * 1.02) * (r * 1.02) - x * x).max(0.1).sqrt() + 0.05;
        b.boxm([x - 0.055, -l, zs_top + 0.002], [x + 0.055, l, leg + 0.004], "kit_board", 0.01, None, rj, "");
    }
    let zb = leg + 0.004;
    lathe(b, &[(0.0, zb), (r - 0.05, zb), (r - 0.05, zb + 0.1)], body_mat, 36, None, None, true);
    // staves: individual boards, V joints, uneven ends, slight barrel bulge, tapering upward
    let n = ((2.0 * PI * r / 0.14).round() as usize).max(12);
    let lv = 3usize;
    let ts: Vec<f32> = (0..=lv).map(|i| i as f32 / lv as f32).collect();
    let ch = 0.022f32;
    for k in 0..n {
        let a = k as f32 * 2.0 * PI / n as f32;
        let wd = PI / n as f32;
        let rn_k = rr.f32();
        let off = rr.normal(0.0025) - if rr.f32() < 0.05 { 0.008 } else { 0.0 };
        let z0 = zb - 0.01 - rr.f32() * 0.015;
        let z1 = zb + h + rr.f32() * 0.03;
        let mut v: Vec<V3> = Vec::with_capacity((lv + 1) * 4);
        for &t in &ts {
            let r1 = r * (1.0 + (tp - 1.0) * t) + 0.012 * (PI * t).sin();
            for (da, dr) in [(-wd, -0.022f32), (-wd + ch / r, 0.0), (wd - ch / r, 0.0), (wd, -0.022f32)] {
                let q = r1 + dr + if dr == 0.0 { off } else { 0.0 };
                let ang = a + da;
                v.push([q * ang.cos(), q * ang.sin(), z0 + (z1 - z0) * t]);
            }
        }
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity(lv * 3);
        for lvl in 0..lv {
            for j in 0..3 {
                let q = (lvl * 4 + j) as u32;
                faces.push(vec![q, q + 1, q + 5, q + 4]);
            }
        }
        b.add(v, faces, body_mat, None, Some(rn_k), false);
    }
    // rim
    lathe(b, &[(r * tp - 0.08, zb + h - 0.06), (r * tp - 0.08, zb + h + 0.005), (r * tp, zb + h + 0.005)], body_mat, 36, None, None, true);
    // hoops: spacing grows with height; lugs staggered
    let nh = ((h * 2.3).round() as usize).max(7);
    for k in 0..nh {
        let t = (k as f32 / (nh - 1) as f32).powf(1.38);
        let z = zb + 0.14 + t * (h - 0.4);
        let u = (z - zb) / h;
        let r1 = r * (1.0 + (tp - 1.0) * u) + 0.012 * (PI * u).sin() + 0.010;
        b.ring([0.0, 0.0, z - 0.017], r1 + 0.016, r1 - 0.004, 0.034, steel_mat, 24, None, None);
        for s in 0..1 {
            let deg = ((k * 37) % 90) as f32 + 25.0 + s as f32 * 180.0 + rr.range(-4.0, 4.0);
            let ang = deg.to_radians();
            let m = Mat4::tv([ang.cos() * (r1 + 0.03), ang.sin() * (r1 + 0.03), z]).mul(Mat4::r(deg, 2));
            b.boxm([-0.07, -0.035, -0.03], [0.07, 0.035, 0.03], steel_mat, 0.0, Some(m), None, "");
        }
    }
    // cone roof: soffit/fascia + cone + battens + finial
    let zr = zb + h + 0.02;
    let rr0 = r * tp + 0.14;
    let rz = r * 0.68;
    lathe(b, &[(r - 0.02, zr - 0.05), (rr0 - 0.02, zr - 0.05), (rr0, zr - 0.05), (rr0, zr + 0.012)], roof_mat, 36, None, None, true);
    lathe(b, &[(rr0 + 0.015, zr + 0.005), (rr0 * 0.5, zr + rz * 0.5 + 0.012), (0.0, zr + rz + 0.012)], roof_mat, 28, None, None, true);
    let ll = (rz * rz + rr0 * rr0).sqrt();
    let nrm = [rz / ll, rr0 / ll];
    let on = |a_deg: f32, t: f32, off: f32| -> V3 {
        let rad = rr0 * (1.0 - t) + nrm[0] * off;
        let aa = a_deg.to_radians();
        [aa.cos() * rad, aa.sin() * rad, zr + rz * t + nrm[1] * off]
    };
    for k in 0..12 {
        let a = k as f32 * 360.0 / 12.0;
        b.beam(on(a, 0.0, 0.022), on(a, 0.95, 0.022), 0.06, 0.022, roof_mat, [0.0, 0.0, 1.0], 0.0, None);
    }
    let zt = zr + rz;
    let cap = 0.13f32;
    lathe(b, &[(cap * 1.5, zt - rz * 0.17), (cap * 1.5, zt - rz * 0.04), (cap * 1.1, zt)], "metal_galv", 14, None, None, true);
    for k in 0..4 {
        let a = (k as f32 * 90.0 + 45.0).to_radians();
        b.cyl([a.cos() * cap * 0.9, a.sin() * cap * 0.9, zt - 0.02], [a.cos() * cap * 0.9, a.sin() * cap * 0.9, zt + 0.16], 0.014, "metal_galv", 5, None, false, None, true);
    }
    lathe(b, &[(cap * 0.1, zt + 0.13), (cap * 1.75, zt + 0.13), (cap * 1.8, zt + 0.15), (cap * 0.3, zt + 0.15 + cap * 0.8), (0.0, zt + 0.15 + cap * 0.85)], "metal_galv", 14, None, None, true);
    b.cyl([0.0, 0.0, zt + 0.12 + cap * 0.8], [0.0, 0.0, zt + 0.42 + cap * 0.8], 0.016, "metal_galv", 5, None, false, None, true);
    // ladder (with cage) + pipes
    let a = ladder_side.to_radians();
    let rad = r + 0.2;
    let lp = |z: f32| -> V3 { [a.cos() * rad, a.sin() * rad, z] };
    let lm = if rr.f32() < 0.5 { steel_mat } else { "metal_galv" };
    ladder(b, lp(0.05), lp(zb + h + 0.1), [a.cos(), a.sin(), 0.0], lm, 0.44, true, 0.55);
    // central insulated riser + flange and overflow / feed pipes
    b.cyl([0.0, 0.0, 0.0], [0.0, 0.0, zb + 0.05], 0.17, "kit_insul", 10, None, true, None, true);
    b.ring([0.0, 0.0, 0.26], 0.3, 0.12, 0.045, "metal_dark", 12, None, None);
    let pv = |ang: f32, rad: f32, z: f32| -> V3 { [ang.cos() * rad, ang.sin() * rad, z] };
    let aov = (ladder_side + 38.0).to_radians();
    let rp = r + 0.12;
    b.tube(&[pv(aov, r - 0.05, zb + h * 0.9), pv(aov, rp, zb + h * 0.9), pv(aov, rp, 0.32), pv(aov, rp + 0.35, 0.16)], 0.055, "metal_galv", 6, Some(0.16), true, None);
    let a2 = (ladder_side + 16.0).to_radians();
    b.tube(&[pv(a2, r - 0.02, zb + h * 0.96), pv(a2, rp, zb + h * 0.96), pv(a2, rp, zb - 0.2), pv(a2, r * 0.5, zb - 0.45), pv(a2, r * 0.5, 0.0)], 0.035, "metal_dark", 5, Some(0.12), true, None);
    b.tube(&[[0.0, 0.0, 0.55], [0.7, 0.0, 0.55], [0.7, 0.75, 0.55], [0.7, 0.75, 0.0]], 0.05, "metal_dark", 6, Some(0.12), true, None);
    b.cyl([0.7, 0.38, 0.55], [0.7, 0.62, 0.55], 0.09, "metal_dark", 8, None, true, None, true);
}

fn prop_tank_steel(b: &mut Builder, rr: &mut Rng) {
    let r = rr.range(2.6, 3.2);
    let h = rr.range(5.8, 7.2);
    let leg = rr.range(2.2, 2.8);
    let body_mat = "metal_galv";
    let roof_mat = "metal_galv";
    let steel_mat = "metal_galv_dirty";
    let courses = 5usize;
    let half = r * 1.12;
    let zs = leg;
    let zbt = tank_stand(b, half, leg, steel_mat, 0.32, 0.26, 0.0, rr);
    let _ = zbt;
    // floor joists under the tank bottom
    let nj = ((r * 2.0) as usize).max(4);
    for k in 0..nj {
        let y = -r * 0.92 + 1.84 * r * k as f32 / (nj - 1) as f32;
        b.ibeam([-half, y, zs - 0.1], [half, y, zs - 0.1], 0.14, 0.2, steel_mat, 0.016, [0.0, 0.0, 1.0], None);
    }
    let zb = zs + 0.02;
    lathe(b, &[(0.0, zb), (r + 0.07, zb), (r + 0.07, zb + 0.03), (r, zb + 0.03)], steel_mat, 36, None, None, true);
    let z0 = zb + 0.03;
    let ztop = z0 + h;
    // shell + course bands, aluminium rings and plate seams
    lathe(b, &[(r, z0), (r, ztop)], body_mat, 36, None, None, true);
    let ch = h / courses as f32;
    for k in 0..courses {
        let z = z0 + k as f32 * ch;
        if k > 0 {
            lathe(b, &[(r, z - 0.075), (r + 0.022, z - 0.075), (r + 0.022, z + 0.075), (r, z + 0.075)], body_mat, 28, None, None, false);
            b.ring([0.0, 0.0, z - 0.028], r + 0.05, r + 0.016, 0.056, "metal_alu", 28, None, None);
        }
        let off = rr.range(0.0, 90.0);
        let rr_: Option<f32> = Some(b.rnd());
        for q in 0..4 {
            let deg = off + q as f32 * 90.0;
            let a = deg.to_radians();
            let m = Mat4::tv([a.cos() * (r + 0.012), a.sin() * (r + 0.012), z + ch * 0.5]).mul(Mat4::r(deg, 2));
            b.boxm([-0.03, -0.012, -ch * 0.42], [0.03, 0.02, ch * 0.42], body_mat, 0.0, Some(m), rr_, "");
        }
    }
    lathe(b, &[(r, ztop - 0.12), (r + 0.03, ztop - 0.12), (r + 0.03, ztop), (r + 0.09, ztop), (r + 0.09, ztop + 0.02)], body_mat, 36, None, None, true);
    // cone roof (metal panels with ribs)
    let zr = ztop + 0.03;
    let rr0 = r + 0.1;
    let rz = r * 0.56;
    lathe(b, &[(r - 0.02, zr - 0.05), (rr0 - 0.02, zr - 0.05), (rr0, zr - 0.05), (rr0, zr + 0.012)], roof_mat, 36, None, None, true);
    lathe(b, &[(rr0 + 0.015, zr + 0.005), (rr0 * 0.5, zr + rz * 0.5 + 0.012), (0.0, zr + rz + 0.012)], roof_mat, 32, None, None, true);
    let ll = (rz * rz + rr0 * rr0).sqrt();
    let nrm = [rz / ll, rr0 / ll];
    let on = |a_deg: f32, t: f32, off: f32| -> V3 {
        let rad = rr0 * (1.0 - t) + nrm[0] * off;
        let aa = a_deg.to_radians();
        [aa.cos() * rad, aa.sin() * rad, zr + rz * t + nrm[1] * off]
    };
    for k in 0..18 {
        let a = k as f32 * 20.0;
        b.beam(on(a, 0.0, 0.02), on(a, 0.97, 0.02), 0.018, 0.045, roof_mat, [0.0, 0.0, 1.0], 0.0, None);
    }
    let zt = zr + rz;
    let cap = 0.24f32;
    lathe(b, &[(cap * 1.5, zt - rz * 0.17), (cap * 1.5, zt - rz * 0.04), (cap * 1.1, zt)], "metal_galv", 14, None, None, true);
    lathe(b, &[(cap * 0.1, zt + 0.13), (cap * 1.75, zt + 0.13), (cap * 1.8, zt + 0.15), (cap * 0.3, zt + 0.15 + cap * 0.8), (0.0, zt + 0.15 + cap * 0.85)], "metal_galv", 14, None, None, true);
    // ladder with cage, shell manhole with davit pipe
    let ls_deg = 200.0 + rr.range(-20.0, 20.0);
    let a = ls_deg.to_radians();
    let rad = r + 0.24;
    let lp = |z: f32| -> V3 { [a.cos() * rad, a.sin() * rad, z] };
    ladder(b, lp(0.05), lp(ztop + 0.1), [a.cos(), a.sin(), 0.0], "metal_galv", 0.44, true, 0.7);
    let am = (ls_deg + 60.0).to_radians();
    let mc = [am.cos() * r, am.sin() * r, zb + 1.05];
    let (mf, _) = frame(mc, add(mc, [am.cos(), am.sin(), 0.0]), [0.0, 0.0, 1.0]);
    lathe(b, &[(0.36, 0.0), (0.36, 0.16), (0.46, 0.16), (0.46, 0.2), (0.0, 0.2)], body_mat, 18, Some(mf), None, true);
    // pipes: insulated riser + overflow + feed
    b.cyl([0.0, 0.0, 0.0], [0.0, 0.0, zb + 0.05], 0.2, "kit_insul", 12, None, true, None, true);
    b.ring([0.0, 0.0, 0.26], 0.34, 0.14, 0.05, "metal_dark", 14, None, None);
    let pv = |ang: f32, rad: f32, z: f32| -> V3 { [ang.cos() * rad, ang.sin() * rad, z] };
    let aov = (ls_deg + 95.0).to_radians();
    let rp = r + 0.14;
    b.tube(&[pv(aov, r - 0.05, zb + h * 0.9), pv(aov, rp, zb + h * 0.9), pv(aov, rp, 0.32), pv(aov, rp + 0.35, 0.16)], 0.06, "metal_galv", 8, Some(0.16), true, None);
}

fn prop_cooling_tower(b: &mut Builder, rr: &mut Rng) {
    let (w, d) = (4.6f32, 7.0f32);
    let h = rr.range(3.4, 3.9);
    let mat_case = "metal_white";
    let mat_trim = "metal_galv";
    let dark = "interior_dark";
    let zs = 0.32f32;
    let zb = 0.32 + 0.55f32.min(h * 0.16);
    let (x, y) = (w * 0.5, d * 0.5);
    // skid: I-beam dunnage on rubber pads
    let rk: Option<f32> = Some(b.rnd());
    for k in 0..3 {
        let px = -x + 0.12 + (w - 0.24) * k as f32 / 2.0;
        b.ibeam([px, -y - 0.12, zs * 0.5 + 0.03], [px, y + 0.12, zs * 0.5 + 0.03], 0.14, zs - 0.06, "metal_dark", 0.014, [0.0, 0.0, 1.0], rk);
        for yy in [-y + 0.2, -y * 0.3, y * 0.3, y - 0.2] {
            b.boxm([px - 0.16, yy - 0.13, 0.0], [px + 0.16, yy + 0.13, 0.06], "rubber_black", 0.01, None, None, "");
        }
    }
    // collection basin with rolled flanges
    b.boxm([-x - 0.06, -y - 0.06, zs], [x + 0.06, y + 0.06, zb], mat_case, 0.02, None, None, "");
    for z in [zs + 0.02, zb - 0.085] {
        b.boxm([-x - 0.1, -y - 0.1, z], [x + 0.1, y + 0.1, z + 0.05], mat_trim, 0.012, None, None, "");
    }
    // dark core (seen through the louvres) + corner posts
    b.boxx([-x + 0.14, -y + 0.14, zb], [x - 0.14, y - 0.14, h - 0.06], dark);
    let cp = 0.13f32;
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            let px = sx * (x - cp * 0.5);
            let py = sy * (y - cp * 0.5);
            b.boxm([px - cp * 0.5, py - cp * 0.5, zb], [px + cp * 0.5, py + cp * 0.5, h], mat_trim, 0.0, None, None, "");
        }
    }
    let lo = [-x, -y, zb];
    let hi = [x, y, h - 0.02];
    // louvred air intakes on the ±Y faces: slats, mullions, header panels, sills
    for s in ['y', 'Y'] {
        let (f, lu, lv) = bf_face(lo, hi, s);
        let n = (((lu - 2.0 * cp) / 1.15).round() as usize).max(2);
        let tp = 0.34f32.min(lv * 0.14);
        b.boxm([cp, lv - tp, -0.14], [lu - cp, lv, -0.005], mat_case, 0.0, Some(f), None, "");
        let us: Vec<f32> = (0..=n).map(|i| cp + (lu - 2.0 * cp) * i as f32 / n as f32).collect();
        for i in 0..n {
            let (a, bb) = (us[i], us[i + 1]);
            let nv = if lv > 2.6 { 2 } else { 1 };
            let hh = (lv - tp - 0.05) / nv as f32;
            for j in 0..nv {
                let c0 = 0.05 + j as f32 * hh;
                let c1 = c0 + hh;
                let nslat = (((c1 - c0 - 0.05) / 0.19) as usize).max(4);
                let fm = f.mul(Mat4::t(a + 0.03, c0 + 0.02, -0.03));
                louvre(b, fm, bb - a - 0.06, c1 - c0 - 0.05, nslat, "metal_louvre_dark", 0.15, 0.012, 42.0, Some(dark), 0.2);
                b.boxm([a, c1 - 0.035, -0.09], [bb, c1 + 0.025, 0.012], mat_trim, 0.0, Some(f), None, "");
            }
        }
        for &u in &us {
            b.boxm([u - 0.035, 0.0, -0.12], [u + 0.035, lv - 0.02, 0.025], mat_trim, 0.0, Some(f), None, "");
        }
    }
    // ribbed casing on the ±X faces: panel sheets, pressed ribs, trims, service door, placard
    for s in ['x', 'X'] {
        let (f, lu, lv) = bf_face(lo, hi, s);
        let n = (((lu - 2.0 * cp) / 1.15).round() as usize).max(2);
        let us: Vec<f32> = (0..=n).map(|i| cp + (lu - 2.0 * cp) * i as f32 / n as f32).collect();
        for i in 0..n {
            let (a, bb) = (us[i] + 0.016, us[i + 1] - 0.016);
            for j in 0..2 {
                let (v0, v1) = if j == 0 { (0.02, lv * 0.5 - 0.016) } else { (lv * 0.5 + 0.016, lv - 0.02) };
                b.boxm([a, v0, -0.07], [bb, v1, -0.012], mat_case, 0.008, Some(f), None, "");
            }
        }
        for i in 0..n {
            let (a, bb) = (us[i], us[i + 1]);
            let m = (((bb - a) / 0.36) as usize).max(2);
            for k in 0..m {
                let u = a + (bb - a) * (k as f32 + 0.5) / m as f32;
                b.boxm([u - 0.028, 0.1, -0.02], [u + 0.028, lv - 0.12, 0.016], mat_case, 0.0, Some(f), None, "");
            }
        }
        for &u in &us[1..us.len() - 1] {
            b.boxm([u - 0.04, 0.0, -0.03], [u + 0.04, lv, 0.03], mat_trim, 0.0, Some(f), None, "");
        }
        if s == 'X' {
            let u = us[1] + 0.2;
            let dw = 0.72f32.min(us[2] - us[1] - 0.4);
            frame_rect(b, f.mul(Mat4::t(u - 0.05, 0.07, 0.0)), dw + 0.1, 1.65, 0.05, mat_trim, 0.03, 0.006, 0.03);
            b.boxm([u, 0.12, -0.02], [u + dw, 1.6, 0.026], mat_case, 0.008, Some(f), None, "");
            louvre(b, f.mul(Mat4::t(u + dw * 0.2, 1.0, 0.03)), dw * 0.6, 0.42, 5, "metal_louvre_dark", 0.05, 0.006, 40.0, Some(dark), 0.004);
            b.boxm([u + dw - 0.05, 0.8, 0.026], [u + dw - 0.02, 1.15, 0.065], "metal_dark", 0.0, Some(f), None, "");
            b.boxm([us[2] + 0.25, lv * 0.62, 0.018], [us[2] + 0.59, lv * 0.62 + 0.2, 0.026], "plastic_white", 0.0, Some(f), None, "");
        }
    }
    // deck slab with seam strips + edge trim
    let zd = h + 0.03;
    b.boxm([-x - 0.03, -y - 0.03, h - 0.07], [x + 0.03, y + 0.03, zd], mat_case, 0.016, None, None, "");
    for s in ['x', 'X', 'y', 'Y'] {
        let (f, lu, lv) = bf_face([-x - 0.05, -y - 0.05, h - 0.14], [x + 0.05, y + 0.05, h + 0.05], s);
        b.boxm([0.0, 0.0, -0.006], [lu, lv, 0.012], mat_trim, 0.0, Some(f), None, "");
    }
    for k in 1..4 {
        let yy = -y + d * k as f32 / 4.0;
        b.boxm([-x, yy - 0.02, zd], [x, yy + 0.02, zd + 0.035], mat_case, 0.0, None, None, "");
    }
    // fan (single by default; fan_r = min(w*.31, d*.31, 2.0); placed on the free deck strip when d >= 1.3 w)
    let fr = (w * 0.31).min(d * 0.31).min(2.0);
    let cy = if d < w * 1.3 { 0.0 } else { y - fr * 1.25 };
    add_fan(b, rr, [0.0, cy, zd], fr, 0.24 * fr + 0.24, 8, 0.29, mat_trim, "metal_alu", false);
    // distribution basins on the free deck strip + hot-water header pipe
    let free0 = -y;
    let free1 = cy - fr - 0.2;
    if free1 - free0 > 0.9 {
        let len = free1 - free0 - 0.3;
        for sx in [-1.0f32, 1.0] {
            let (a, bb) = if sx < 0.0 { (-(x - 0.55), -0.15) } else { (0.15, x - 0.55) };
            b.boxm([a, free0 + 0.2, zd], [bb, free0 + 0.2 + len, zd + 0.22], mat_case, 0.02, None, None, "");
            let k = ((len / 0.8) as usize).max(2);
            for i in 0..k {
                let y0 = free0 + 0.2 + len * i as f32 / k as f32;
                b.boxm([a - 0.03, y0 + 0.012, zd + 0.22], [bb + 0.03, y0 + len / k as f32 - 0.012, zd + 0.25], mat_case, 0.008, None, None, "");
            }
        }
        let hy = free0 + 0.2 + len * 0.5;
        let pr = 0.11f32;
        let zh = h + 0.62;
        b.tube(&[[x + 0.42, hy, 0.3], [x + 0.42, hy, zh], [-x * 0.45, hy, zh], [-x * 0.45, hy, h + 0.2]], pr, mat_trim, 10, Some(0.28), true, None);
        b.cyl([x * 0.45, hy, zh], [x * 0.45, hy, h + 0.2], pr, mat_trim, 10, None, true, None, true);
        b.ring([x + 0.42, hy, h * 0.45], pr + 0.07, pr + 0.015, 0.04, mat_trim, 10, None, None);
    }
    // control box + conduit on +X face
    {
        let (f, _lu, lv) = bf_face(lo, hi, 'X');
        b.boxm([lv * 0.5 - 0.25, lv * 0.4, 0.03], [lv * 0.5 + 0.25, lv * 0.4 + 0.7, 0.22], "metal_grey", 0.012, Some(f), None, "");
        let p0 = f.point([lv * 0.5, lv * 0.4, 0.12]);
        let p1 = f.point([lv * 0.5, 0.06, 0.12]);
        b.tube(&[p0, p1, [p1[0], p1[1], 0.1]], 0.02, "metal_dark", 6, Some(0.08), true, None);
    }
    // guard rail round the deck (top + mid tube rails with rounded corners, posts, feet)
    let (rx, ry, rz) = (x - 0.02, y - 0.02, h + 0.04);
    for (dz, rr_, bend, caps) in [(0.0f32, 0.025f32, 0.09f32, false), (0.55f32, 0.02f32, 0.04f32, false)] {
        let pts = [[-rx, -ry, rz + dz], [rx, -ry, rz + dz], [rx, ry, rz + dz], [-rx, ry, rz + dz], [-rx, -ry, rz + dz]];
        b.tube(&pts, rr_, mat_trim, 6, Some(bend), caps, None);
    }
    let per = 4.0 * (rx + ry);
    let nposts = ((per / 2.2).round() as usize).max(8);
    for k in 0..nposts {
        let t = per * k as f32 / nposts as f32;
        let p = if t < 2.0 * rx {
            [-rx + t, -ry]
        } else if t < 2.0 * rx + 2.0 * ry {
            [rx, -ry + (t - 2.0 * rx)]
        } else if t < 4.0 * rx + 2.0 * ry {
            [rx - (t - 2.0 * rx - 2.0 * ry), ry]
        } else {
            [-rx, ry - (t - 4.0 * rx - 2.0 * ry)]
        };
        b.cyl([p[0], p[1], rz], [p[0], p[1], rz + 1.1], 0.023, mat_trim, 6, None, false, None, true);
        b.boxm([p[0] - 0.07, p[1] - 0.07, rz + 0.005], [p[0] + 0.07, p[1] + 0.07, rz + 0.02], mat_trim, 0.0, None, None, "");
    }
    // ladder with cage on -X side
    ladder(b, [-x - 0.3, y * 0.45, 0.0], [-x - 0.3, y * 0.45, h + 0.08], [-1.0, 0.0, 0.0], mat_trim, 0.44, true, 0.0);
    // basin fittings: overflow / drain pipes on +X
    for (yy, q, mat) in [(y * 0.3, 0.035f32, "metal_dark"), (y * 0.15, 0.05f32, mat_trim)] {
        b.tube(&[[x + 0.02, yy, zs + 0.2], [x + 0.34, yy, zs + 0.2], [x + 0.34, yy, 0.0]], q, mat, 6, Some(0.08), true, None);
    }
}

fn prop_rtu(b: &mut Builder, rr: &mut Rng) {
    let (w, d, h) = (2.2f32, 4.6f32, 1.6f32);
    let fans = 2usize;
    let mat_case = "metal_white";
    let mat_trim = "metal_galv";
    let dark = "interior_dark";
    let (x, y, zc) = (w * 0.5, d * 0.5, 0.3f32);
    // roof pad, curb, base rail with fork slots
    b.boxm([-x - 0.25, -y - 0.25, 0.0], [x + 0.25, y + 0.25, 0.05], "roof_membrane_grey", 0.015, None, None, "");
    b.boxm([-x + 0.05, -y + 0.05, 0.02], [x - 0.05, y - 0.05, zc], "metal_galv_dirty", 0.01, None, None, "");
    b.boxm([-x - 0.03, -y - 0.03, zc], [x + 0.03, y + 0.03, zc + 0.13], mat_trim, 0.012, None, None, "");
    for yy in [-0.5f32, 0.5] {
        for s in [-1.0f32, 1.0] {
            b.boxx([s * (x + 0.034) - 0.004, yy - 0.13, zc + 0.03], [s * (x + 0.034) + 0.004, yy + 0.13, zc + 0.1], dark);
        }
    }
    let z0 = zc + 0.13;
    let yc = y - d * 42.0 / 100.0;
    b.boxx([-x + 0.05, -y + 0.05, z0], [x - 0.05, y - 0.05, h - 0.06], dark);
    let lo = [-x, -y, z0];
    let hi = [x, y, h];
    // long sides: louvred condenser zone + panelled zone
    for s in ['x', 'X'] {
        let (f, lu, lv) = bf_face(lo, hi, s);
        let (a, bb) = if s == 'x' { (0.0, d * 0.42) } else { (d * 0.58, d) };
        let nslat = (((lv - 0.22) / 0.1) as usize).max(6);
        louvre(b, f.mul(Mat4::t(a + 0.07, 0.0, -0.015)), bb - a - 0.14, lv - 0.05, nslat, "metal_louvre_dark", 0.05, 0.006, 32.0, Some(dark), 0.04);
        frame_rect(b, f.mul(Mat4::t(a, 0.0, 0.0)), bb - a, lv, 0.07, mat_case, 0.05, 0.012, 0.05);
        let (c0, c1) = if s == 'x' { (bb, lu) } else { (0.0, a) };
        b.boxm([c0, 0.0, -0.06], [c1, lv, -0.01], mat_case, 0.0, Some(f), None, "");
        let m = (((c1 - c0) / 0.85).round() as usize).max(2);
        let pw = (c1 - c0) / m as f32;
        for k in 0..m {
            let p0 = c0 + k as f32 * pw + 0.016;
            let p1 = c0 + (k as f32 + 1.0) * pw - 0.016;
            b.boxm([p0, 0.02, -0.03], [p1, lv - 0.02, 0.035], mat_case, 0.008, Some(f), None, "");
            let uh = c0 + (k as f32 + 0.88) * pw;
            b.boxm([uh - 0.012, lv * 0.5 - 0.09, 0.035], [uh + 0.012, lv * 0.5 + 0.09, 0.075], "metal_dark", 0.0, Some(f), None, "");
        }
        b.boxm([c0 + 0.12, lv * 0.65, 0.04], [c0 + 0.32, lv * 0.65 + 0.14, 0.047], "paint_yellow", 0.0, Some(f), None, "");
    }
    // short sides: two panels each
    for s in ['y', 'Y'] {
        let (f, lu, lv) = bf_face(lo, hi, s);
        b.boxm([0.0, 0.0, -0.06], [lu, lv, -0.01], mat_case, 0.0, Some(f), None, "");
        for k in 0..2 {
            let p0 = k as f32 * lu * 0.5 + 0.016;
            let p1 = (k as f32 + 1.0) * lu * 0.5 - 0.016;
            b.boxm([p0, 0.02, -0.03], [p1, lv - 0.02, 0.035], mat_case, 0.008, Some(f), None, "");
        }
        // top and bottom flashing trims
        b.boxm([0.0, lv - 0.06, -0.02], [lu, lv + 0.02, 0.04], mat_trim, 0.008, Some(f), None, "");
        b.boxm([0.0, -0.02, -0.02], [lu, 0.06, 0.04], mat_trim, 0.008, Some(f), None, "");
    }
    // roof panels + standing seams + fans
    b.boxm([-x - 0.02, -y - 0.02, h - 0.03], [x + 0.02, y + 0.02, h], mat_case, 0.012, None, None, "");
    for k in 0..=4 {
        let yy = -y + d * k as f32 / 4.0;
        b.boxm([-x - 0.025, yy - 0.02, h], [x + 0.025, yy + 0.02, h + 0.045], mat_case, 0.008, None, None, "");
    }
    let fr = (w * 0.38).min((y - yc) / fans as f32 * 0.42);
    for k in 0..fans {
        let fy = yc + (y - yc) * (k as f32 + 0.5) / fans as f32;
        add_fan(b, rr, [0.0, fy, h + 0.006], fr, 0.16, 5, 0.55, mat_trim, "metal_alu", true);
    }
    // fresh-air hood on the -Y end: side plates, sloped louvred face, fresh-air intake
    let hd = 0.62f32;
    let zt = h - 0.08;
    let zb = h * 0.45;
    for s in [-1.0f32, 1.0] {
        let px = s * (x - 0.12);
        let p = [[px, -y, zb], [px, -y, zt], [px, -y - hd, zt - 0.28], [px, -y - hd, zb + 0.1]];
        plate2(b, p, [s, 0.0, 0.0], 0.03, mat_case);
    }
    let (hf, hlu, hlv) = face_mat([-x + 0.12, -y - hd, zt - 0.28], [2.0 * (x - 0.12), 0.0, 0.0], [0.0, hd, 0.28]);
    let hn = m_col(hf, 2);
    let hp = [hf.point([0.0, 0.0, 0.0]), hf.point([hlu, 0.0, 0.0]), hf.point([hlu, hlv, 0.0]), hf.point([0.0, hlv, 0.0])];
    plate2(b, hp, hn, 0.02, mat_case);
    b.boxm([-x + 0.12, -y - hd - 0.01, zt - 0.44], [x - 0.12, -y - hd + 0.01, zt - 0.28], mat_case, 0.0, None, None, "");
    louvre(b, hf.mul(Mat4::t(0.05, 0.05, 0.014)), hlu - 0.1, hlv - 0.09, 6, "metal_galv_dirty", 0.06, 0.008, 40.0, Some(dark), 0.02);
    // open intake below the hood (front face between the plates): slats over a dark opening
    let (ff, flu, flv) = face_mat([-x + 0.14, -y - hd + 0.04, zb + 0.16], [2.0 * (x - 0.14), 0.0, 0.0], [0.0, 0.0, zt - 0.66 - zb - 0.16]);
    louvre(b, ff, flu, flv, 7, "metal_galv_dirty", 0.07, 0.008, 40.0, Some(dark), 0.05);
    // gas line (yellow) + valve, condensate line (white), disconnect box
    b.tube(&[[x + 0.02, -y * 0.2, z0 + 0.3], [x + 0.22, -y * 0.2, z0 + 0.3], [x + 0.22, -y * 0.2, 0.08], [x + 0.22, y + 0.5, 0.08]], 0.03, "paint_yellow", 8, Some(0.12), true, None);
    b.cyl([x + 0.22, -y * 0.2, z0 + 0.05], [x + 0.22, -y * 0.2, z0 + 0.17], 0.028, "paint_red", 8, None, true, None, true);
    b.tube(&[[x + 0.02, y * 0.1, z0 + 0.1], [x + 0.12, y * 0.1, z0 + 0.1], [x + 0.12, y * 0.1, zc * 0.5], [x + 0.6, y * 0.1, 0.06]], 0.022, "plastic_white", 8, Some(0.08), true, None);
    let (fx, lux, lvx) = bf_face(lo, hi, 'x');
    b.boxm([lux * 0.46, lvx * 0.35, 0.0], [lux * 0.46 + 0.3, lvx * 0.35 + 0.42, 0.16], "metal_grey", 0.012, Some(fx), None, "");
    for sx in [-1.0f32, 1.0] {
        for yy in [-y * 0.85, y * 0.85] {
            b.cyl([sx * (x + 0.03), yy, zc + 0.07], [sx * (x + 0.09), yy, zc + 0.07], 0.035, "metal_dark", 6, None, true, None, true);
        }
    }
}

fn prop_vent_mushroom(b: &mut Builder, rr: &mut Rng) {
    let r = rr.range(0.30, 0.42);
    let h = rr.range(0.62, 0.82);
    let mat = "metal_galv";
    b.boxm([-r, -r, 0.0], [r, r, 0.24], "metal_galv_dirty", 0.015, None, None, "");
    b.boxm([-r * 1.5, -r * 1.5, 0.0], [r * 1.5, r * 1.5, 0.04], "roof_tar", 0.01, None, None, "");
    lathe(b, &[(r * 0.75, 0.22), (r * 0.62, 0.32), (r * 0.62, h * 0.7)], mat, 18, None, None, true);
    for k in 0..6 {
        let a = (k as f32 * 60.0).to_radians();
        b.cyl([a.cos() * r * 0.66, a.sin() * r * 0.66, h * 0.5], [a.cos() * r * 0.9, a.sin() * r * 0.9, h * 0.74], 0.01, mat, 5, None, false, None, true);
    }
    lathe(b, &[(0.0, h * 0.62), (r * 1.22, h * 0.60), (r * 1.28, h * 0.60), (r * 1.3, h * 0.68), (r * 1.1, h * 0.83), (r * 0.65, h * 0.95), (0.0, h)], mat, 22, None, None, true);
    b.ring([0.0, 0.0, h * 0.62 - 0.02], r * 1.305, r * 1.27, 0.045, mat, 22, None, None);
    for k in 0..6 {
        let a = (k as f32 * 60.0).to_radians();
        b.cbox([a.cos() * r * 0.8, a.sin() * r * 0.8, h * 0.9], [0.03, 0.03, 0.03], "metal_dark", 0.0, 0.0, None, "");
    }
}

fn prop_skylight_pyramid(b: &mut Builder, rr: &mut Rng) {
    let (w, d) = (2.0f32, 2.0f32);
    let h = rr.range(0.82, 1.0);
    let mat_bar = "metal_alu";
    curb(b, w, d, 0.32, "metal_galv_dirty");
    let (x, y, z) = (w * 0.5, d * 0.5, 0.34f32);
    let c = [[-x, -y, z], [x, -y, z], [x, y, z], [-x, y, z]];
    let e = 0.04f32;
    let t = [[-e, -e, h], [e, -e, h], [e, e, h], [-e, e, h]];
    for k in 0..4 {
        glazed(b, [c[k], c[(k + 1) % 4], t[(k + 1) % 4], t[k]], 2, 2, mat_bar, 0.045, rr);
    }
    lathe(b, &[(0.09, 0.0), (0.09, 0.03), (0.0, 0.06)], mat_bar, 10, Some(Mat4::t(0.0, 0.0, h)), None, true);
}

fn prop_skylight_ridge(b: &mut Builder, rr: &mut Rng) {
    let (w, d, h) = (2.2f32, 4.5f32, 0.95f32);
    let mb = "metal_galv_dirty";
    curb(b, w, d, 0.35, mb);
    let (x, y, z) = (w * 0.5, d * 0.5, 0.37f32);
    let nv = ((d / 0.6) as usize).max(3);
    glazed(b, [[x, -y, z], [x, y, z], [0.0, y, h], [0.0, -y, h]], nv, 2, mb, 0.05, rr);
    glazed(b, [[-x, y, z], [-x, -y, z], [0.0, -y, h], [0.0, y, h]], nv, 2, mb, 0.05, rr);
    for s in [-1.0f32, 1.0] {
        let v = [[-x, s * y, z], [x, s * y, z], [0.0, s * y, h]];
        let f: Vec<u32> = if s < 0.0 { vec![0, 1, 2] } else { vec![2, 1, 0] };
        b.add(v.to_vec(), vec![f], "glass_skylight", None, None, false);
        let off = [0.0, s * 0.015, 0.0];
        for (p, q) in [(v[0], v[2]), (v[1], v[2]), (v[0], v[1]), ([0.0, s * y, z], v[2])] {
            b.beam(add(p, off), add(q, off), 0.06, 0.05, mb, [0.0, s, 0.0], 0.0, None);
        }
    }
    b.cyl([0.0, -y - 0.04, h + 0.02], [0.0, y + 0.04, h + 0.02], 0.05, mb, 8, None, true, None, true);
    for yy in [-y * 0.6, y * 0.6] {
        lathe(b, &[(0.07, 0.0), (0.07, 0.14), (0.14, 0.14), (0.14, 0.17), (0.0, 0.24)], mb, 10, Some(Mat4::t(0.0, yy, h + 0.03)), None, true);
    }
}

fn prop_hatch(b: &mut Builder, _rr: &mut Rng) {
    let (w, d) = (1.0f32, 1.2f32);
    let mat = "metal_galv_dirty";
    curb(b, w, d, 0.32, mat);
    let m = Mat4::t(0.0, 0.0, 0.33);
    let rl: Option<f32> = Some(b.rnd());
    b.boxm([-w * 0.5 - 0.05, -d * 0.5 - 0.05, 0.0], [w * 0.5 + 0.05, d * 0.5 + 0.05, 0.07], mat, 0.02, Some(m), rl, "");
    for x in [-w * 0.2, w * 0.2] {
        b.boxm([x - 0.02, -d * 0.5, 0.07], [x + 0.02, d * 0.5, 0.09], mat, 0.006, Some(m), rl, "");
        b.cyl([x - 0.08, d * 0.5 + 0.05, 0.35], [x + 0.08, d * 0.5 + 0.05, 0.35], 0.02, "metal_dark", 6, None, true, None, true);
    }
    handle(b, m.mul(Mat4::t(0.0, 0.0, 0.07)), 0.0, -d * 0.38, 0.2, "metal_dark", false);
    for s in [-1.0f32, 1.0] {
        b.cyl([s * w * 0.3, -d * 0.5 - 0.2, 0.0], [s * w * 0.3, -d * 0.5 - 0.2, 0.95], 0.02, "paint_yellow", 6, None, true, None, true);
    }
}

fn prop_vent_goose(b: &mut Builder, rr: &mut Rng) {
    let r = rr.range(0.14, 0.18);
    let h = rr.range(0.85, 1.1);
    let mat = "metal_galv";
    lathe(b, &[(r * 2.6, 0.0), (r * 2.6, 0.02), (r * 1.15, 0.1), (r * 1.15, 0.16), (r, 0.16)], "metal_galv_dirty", 10, None, None, true);
    let bb = r * 2.0;
    let mut pts = vec![[0.0, 0.0, 0.0], [0.0, 0.0, h]];
    for i in 0..5 {
        let a = 0.3 + (PI - 0.3) * i as f32 / 4.0;
        pts.push([0.0, -bb + bb * a.cos(), h + bb * a.sin()]);
    }
    pts.push([0.0, -2.0 * bb, h - r * 1.2]);
    b.tube(&pts, r, mat, 10, Some(0.01), true, None);
    let e = pts[pts.len() - 1];
    let (fm, _) = frame(e, [e[0], e[1] - 1.0, e[2]], [0.0, 0.0, 1.0]);
    lathe(b, &[(r, -0.02), (r * 1.12, -0.02), (r * 1.12, 0.03), (r, 0.03)], mat, 12, Some(fm), None, true);
}

fn prop_condenser(b: &mut Builder, rr: &mut Rng) {
    let w = 0.95f32;
    let h = 1.0f32;
    let mat_case = "metal_white";
    let x = w * 0.5;
    b.boxm([-x - 0.12, -x - 0.12, 0.0], [x + 0.12, x + 0.12, 0.09], "concrete_dirty", 0.02, None, None, "");
    b.boxm([-x, -x, 0.09], [x, x, 0.18], mat_case, 0.015, None, None, "");
    b.boxx([-x + 0.07, -x + 0.07, 0.18], [x - 0.07, x - 0.07, h - 0.1], "interior_dark");
    let lo = [-x, -x, 0.18];
    let hi = [x, x, h - 0.12];
    for s in ['x', 'X', 'y', 'Y'] {
        let (f, _, _) = bf_face(lo, hi, s);
        louvre(b, f.mul(Mat4::t(0.06, 0.0, -0.01)), w - 0.12, h - 0.3, (((h - 0.3) / 0.1) as usize).max(5), mat_case, 0.035, 0.006, 38.0, None, 0.0);
    }
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            b.cbox([sx * (x - 0.04), sy * (x - 0.04), h * 0.5 + 0.03], [0.09, 0.09, h - 0.24], mat_case, 0.02, 0.0, None, "");
        }
    }
    b.boxm([-x - 0.01, -x - 0.01, h - 0.13], [x + 0.01, x + 0.01, h], mat_case, 0.025, None, None, "");
    add_fan(b, rr, [0.0, 0.0, h - 0.012], x * 0.8, 0.07, 4, 0.62, "metal_dark", "metal_grey", true);
    b.tube(&[[x, 0.1, 0.3], [x + 0.16, 0.1, 0.3], [x + 0.16, 0.1, 0.05], [x + 0.16, 1.1, 0.05]], 0.03, "rubber_black", 8, Some(0.1), true, None);
    b.tube(&[[x, 0.22, 0.26], [x + 0.1, 0.22, 0.26], [x + 0.1, 0.22, 0.04], [x + 0.1, 1.1, 0.04]], 0.012, "metal_rust", 6, Some(0.08), true, None);
    b.boxm([x, -0.2, 0.4], [x + 0.07, 0.04, 0.72], "metal_grey", 0.01, None, None, "");
}

fn prop_stack(b: &mut Builder, rr: &mut Rng) {
    let r = rr.range(0.38, 0.46);
    let h = rr.range(2.3, 2.9);
    let n = 3usize;
    let mat = "metal_galv";
    let gap = r * 2.75;
    let l = gap * (n - 1) as f32 + r * 3.2;
    b.boxm([-l * 0.5, -r * 1.5, 0.0], [l * 0.5, r * 1.5, 0.28], "concrete_dirty", 0.025, None, None, "");
    b.boxm([-l * 0.5 - 0.05, -r * 1.5 - 0.05, 0.24], [l * 0.5 + 0.05, r * 1.5 + 0.05, 0.3], "metal_galv_dirty", 0.01, None, None, "");
    for k in 0..n {
        let x = (k as f32 - (n - 1) as f32 * 0.5) * gap;
        let hh = h * rr.range(0.96, 1.04);
        let m = Some(Mat4::t(x, 0.0, 0.3));
        let rn: Option<f32> = Some(b.rnd());
        lathe(b, &[(r * 1.35, 0.0), (r * 1.35, 0.03), (r * 1.08, 0.12), (r, 0.12)], mat, 18, m, rn, true);
        let nc = ((hh / 0.9) as usize).max(2);
        let zb = 0.12f32;
        for q in 0..nc {
            let z0 = zb + (hh - zb) * q as f32 / nc as f32;
            let z1 = zb + (hh - zb) * (q + 1) as f32 / nc as f32;
            lathe(b, &[(r, z0), (r, z1)], mat, 18, m, rn, true);
            lathe(b, &[(r, z1 - 0.03), (r + 0.03, z1 - 0.03), (r + 0.03, z1 + 0.03), (r, z1 + 0.03)], mat, 18, m, rn, false);
        }
        let zt = hh;
        lathe(b, &[(r + 0.03, zt - 0.02), (r + 0.07, zt - 0.02), (r + 0.07, zt + 0.02), (r - 0.03, zt + 0.02), (r - 0.05, zt - 0.5)], mat, 18, m, rn, true);
        lathe(b, &[(r - 0.04, zt - 0.45), (0.0, zt - 0.45)], "interior_dark", 14, m, rn, false);
        lathe(b, &[(0.0, zt + r * 0.62), (r * 1.32, zt + r * 0.62), (r * 1.35, zt + r * 0.64), (r * 1.3, zt + r * 0.72), (r * 0.5, zt + r * 1.0), (0.0, zt + r * 1.08)], mat, 18, m, rn, true);
        for a in 0..4 {
            let aa = (a as f32 * 90.0 + 45.0).to_radians();
            b.cyl([x + aa.cos() * r * 0.98, aa.sin() * r * 0.98, 0.3 + zt + r * 0.6], [x + aa.cos() * r * 0.98, aa.sin() * r * 0.98, 0.3 + zt + r * 0.86], 0.012, mat, 5, None, false, None, true);
        }
    }
    for z in [h * 0.45, h * 0.82] {
        for s in [-1.0f32, 1.0] {
            b.beam([-l * 0.5 + r * 0.6, s * (r + 0.06), z], [l * 0.5 - r * 0.6, s * (r + 0.06), z], 0.06, 0.06, "metal_rust", [0.0, 0.0, 1.0], 0.0, None);
        }
    }
    for s in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            b.beam([s * (l * 0.5 - r * 0.7), sy * (r + 0.06), 0.28], [s * (l * 0.5 - r * 0.7), sy * (r + 0.06), h * 0.85], 0.06, 0.06, "metal_rust", [0.0, 0.0, 1.0], 0.0, None);
        }
        b.cyl([s * (l * 0.5 - r * 0.7), r + 0.06, h * 0.8], [s * (l * 0.5 - r * 0.5), r + 1.2, 0.04], 0.022, "metal_rust", 6, None, true, None, true);
    }
}

fn prop_bulkhead(b: &mut Builder, rr: &mut Rng) {
    let (w, d, h) = (3.2f32, 4.2f32, 2.9f32);
    let mat_wall = if rr.f32() < 0.65 { "brick_tan" } else { "brick_red" };
    let mat_cap = "limestone";
    let mat_roof = "roof_silver";
    let door_mat = "metal_grey";
    let (x, y) = (w * 0.5, d * 0.5);
    let (dw, dh) = (1.0f32, 2.1f32);
    let rw: Option<f32> = Some(b.rnd());
    // walls with the door opening on -Y
    b.boxm([-x, -y, 0.0], [-dw * 0.5 - 0.08, y, h], mat_wall, 0.0, None, rw, "");
    b.boxm([dw * 0.5 + 0.08, -y, 0.0], [x, y, h], mat_wall, 0.0, None, rw, "");
    b.boxm([-dw * 0.5 - 0.08, -y, dh + 0.1], [dw * 0.5 + 0.08, y, h], mat_wall, 0.0, None, rw, "");
    b.boxm([-dw * 0.5 - 0.08, -y + 0.5, 0.0], [dw * 0.5 + 0.08, y, dh + 0.1], mat_wall, 0.0, None, rw, "");
    b.boxm([-dw * 0.5 - 0.2, -y - 0.03, dh + 0.1], [dw * 0.5 + 0.2, -y + 0.1, dh + 0.3], mat_cap, 0.015, None, None, "");
    b.boxm([-dw * 0.5 - 0.15, -y - 0.18, 0.0], [dw * 0.5 + 0.15, -y + 0.2, 0.13], "concrete_dirty", 0.02, None, None, "");
    // door frame, leaf ajar, panels, handle, closer
    let (f, lu, lv) = face_mat([-dw * 0.5 - 0.08, -y + 0.1, 0.13], [dw + 0.16, 0.0, 0.0], [0.0, 0.0, dh - 0.03]);
    frame_rect(b, f, lu, lv, 0.07, "metal_dark", 0.03, 0.006, 0.06);
    let aj = rr.range(0.0, 14.0);
    let g = f.mul(Mat4::t(0.08, 0.0, 0.0)).mul(Mat4::r(-aj, 1));
    b.boxm([0.0, 0.0, -0.04], [dw, dh - 0.1, 0.012], door_mat, 0.006, Some(g), None, "");
    for vv in [0.35f32, 1.25] {
        frame_rect(b, g.mul(Mat4::t(0.14, vv, 0.012)), dw - 0.28, 0.65, 0.02, door_mat, 0.008, 0.002, 0.0);
    }
    handle(b, g.mul(Mat4::t(0.0, 0.0, 0.012)), dw - 0.12, 1.0, 0.16, "metal_dark", true);
    b.boxm([dw * 0.2, dh - 0.25, 0.012], [dw * 0.8, dh - 0.18, 0.07], "metal_dark", 0.005, Some(g), None, "");
    // roof slab
    b.boxm([-x + 0.2, -y + 0.2, h], [x - 0.2, y - 0.2, h + 0.05], mat_roof, 0.01, None, None, "");
    // parapet + jointed coping
    for (a, bb) in [([-x, -y], [x, -y]), ([x, -y], [x, y]), ([x, y], [-x, y]), ([-x, y], [-x, -y])] {
        let p0 = [a[0], a[1], h];
        let p1 = [bb[0], bb[1], h];
        let l = len(sub(p1, p0));
        let ang = (p1[1] - p0[1]).atan2(p1[0] - p0[0]).to_degrees();
        let m = Mat4::tv(p0).mul(Mat4::r(ang, 2));
        b.boxm([0.0, 0.0, 0.0], [l, 0.2, 0.22], mat_wall, 0.0, Some(m), rw, "");
        let mm = ((l / 0.9) as usize).max(2);
        for k in 0..mm {
            let x0 = l * k as f32 / mm as f32 + if k == 0 { -0.05 } else { 0.004 };
            let x1 = l * (k + 1) as f32 / mm as f32 + if k + 1 == mm { 0.05 } else { 0.0 } - 0.004;
            b.boxm([x0, -0.05, 0.22], [x1, 0.25, 0.31 + rr.range(-0.004, 0.006)], mat_cap, 0.012, Some(m), None, "");
        }
    }
    // membrane turn-up flashing with clamping bar on x, X, Y faces
    for s in ['x', 'X', 'Y'] {
        let (f, lu, _) = bf_face([-x, -y, 0.0], [x, y, 0.3], s);
        let hh = 0.28 + rr.range(0.0, 0.05);
        b.boxm([0.0, 0.0, 0.0], [lu, hh, 0.015], "roof_tar", 0.0, Some(f), None, "");
        b.boxm([0.0, 0.27, 0.0], [lu, 0.30, 0.022], "metal_galv", 0.0, Some(f), None, "");
    }
    // louvre on the -X face
    let (fx, lux, _) = bf_face([-x, -y, 0.0], [x, y, h], 'x');
    frame_rect(b, fx.mul(Mat4::t(lux * 0.3, 1.3, 0.0)), 0.9, 0.8, 0.07, "metal_dark", 0.03, 0.006, 0.0);
    louvre(b, fx.mul(Mat4::t(lux * 0.3 + 0.07, 1.37, 0.03)), 0.76, 0.66, 6, "metal_louvre_dark", 0.06, 0.008, 42.0, Some("interior_dark"), 0.025);
    // lamp in a wire cage on a conduit beside the door
    let lx = dw * 0.5 + 0.42;
    b.cyl([lx, -y - 0.02, 0.3], [lx, -y - 0.02, 2.3], 0.014, "metal_galv", 6, None, true, None, true);
    b.cbox([lx, -y - 0.04, 2.36], [0.14, 0.08, 0.14], "metal_dark", 0.01, 0.0, None, "");
    b.tube(&[[lx, -y - 0.04, 2.4], [lx, -y - 0.3, 2.5], [lx, -y - 0.32, 2.4]], 0.016, "metal_dark", 6, Some(0.08), true, None);
    lathe(b, &[(0.17, 0.0), (0.165, 0.02), (0.06, 0.1), (0.0, 0.12)], "metal_dark", 12, Some(Mat4::t(lx, -y - 0.32, 2.36)), None, true);
    lathe(b, &[(0.0, -0.1), (0.04, -0.09), (0.055, -0.04), (0.05, 0.02)], "plastic_white", 8, Some(Mat4::t(lx, -y - 0.32, 2.36)), None, true);
    // downspout
    b.tube(&[[x + 0.07, y - 0.3, h - 0.05], [x + 0.07, y - 0.3, 0.12], [x + 0.35, y - 0.3, 0.08]], 0.05, "metal_galv", 8, Some(0.12), true, None);
}

fn prop_lattice_mast(b: &mut Builder, rr: &mut Rng) {
    let h = 22.0f32;
    let w = 1.15f32;
    let panels = 7usize;
    let drums = 4usize;
    let steel = "metal_galv";
    let ns = 4usize;
    let r0 = w * 0.5 / (PI / ns as f32).sin();
    let ang_of = |k: usize| 45.0 + k as f32 * 360.0 / ns as f32;
    let pdir = |deg: f32, rad: f32, z: f32| -> V3 { let a = deg.to_radians(); [a.cos() * rad, a.sin() * rad, z] };
    let rad = |z: f32| -> f32 { r0 * (1.0 - 0.25 * z / h) };
    let leg = |k: usize, z: f32| -> V3 { pdir(ang_of(k % ns), rad(z), z) };
    // concrete footing + base plates + bolt heads
    b.boxm([-w * 0.95, -w * 0.95, 0.0], [w * 0.95, w * 0.95, 0.32], "concrete_dirty", 0.04, None, None, "");
    for k in 0..ns {
        let p = pdir(ang_of(k), rad(0.0), 0.0);
        b.cbox([p[0], p[1], 0.335], [0.34, 0.34, 0.04], steel, 0.005, ang_of(k), None, "");
        for a in [-1.0f32, 1.0] {
            for bb in [-1.0f32, 1.0] {
                b.boxm([p[0] + a * 0.12 - 0.025, p[1] + bb * 0.12 - 0.025, 0.355], [p[0] + a * 0.12 + 0.025, p[1] + bb * 0.12 + 0.025, 0.41], steel, 0.0, None, None, "");
            }
        }
    }
    // legs in 5 angle-steel sections, flanges with bolts between sections
    let leg_z: Vec<f32> = (0..=4).map(|i| 0.34 + (h - 0.34) * i as f32 / 4.0).collect();
    for k in 0..ns {
        let up = pdir(ang_of(k) - 45.0, -1.0, 0.0);
        for i in 0..4 {
            b.angle(leg(k, leg_z[i]), leg(k, leg_z[i + 1]), 0.11, steel, 0.016, up, None);
            let p = leg(k, leg_z[i + 1]);
            if leg_z[i + 1] < h - 0.1 {
                b.cbox(p, [0.2, 0.2, 0.05], steel, 0.004, ang_of(k), None, "");
            }
        }
    }
    // bays: horizontal angles, one diagonal angle per face, node plates, plan bracing every 3 bays
    let nb = ((h / (w * 1.02)).round() as usize).max(6);
    let zs: Vec<f32> = (0..=nb).map(|i| 0.34 + (h - 0.34) * i as f32 / nb as f32).collect();
    let rl: Option<f32> = Some(b.rnd());
    for i in 0..nb {
        let (z0, z1) = (zs[i], zs[i + 1]);
        for k in 0..ns {
            let (pa, pb, pc, pd) = (leg(k, z0), leg(k + 1, z0), leg(k + 1, z1), leg(k, z1));
            let n = pdir(ang_of(k) + 45.0, 1.0, 0.0);
            let sw = 0.055f32;
            b.angle(pa, pb, sw, steel, 0.008, n, rl);
            b.angle(add(pa, mul(n, 0.012)), add(pc, mul(n, 0.012)), sw, steel, 0.008, n, rl);
            b.angle(sub(pb, mul(n, 0.012)), sub(pd, mul(n, 0.012)), sw, steel, 0.008, n, rl);
        }
        if i % 3 == 0 {
            for k in 0..ns / 2 {
                b.angle(leg(k, z0), leg(k + 2, z0), 0.05, steel, 0.008, [0.0, 0.0, 1.0], rl);
            }
        }
    }
    // top cap, lightning rod, beacon
    let cap: Vec<[f32; 2]> = (0..ns).map(|k| { let p = leg(k, h); [p[0] * 1.06, p[1] * 1.06] }).collect();
    b.prism(&cap, h - 0.02, h + 0.03, steel, true, true, true, None, None);
    b.cyl([0.0, 0.0, h], [0.0, 0.0, h + 2.2], 0.02, steel, 5, Some(0.004), true, None, true);
    lathe(b, &[(0.07, 0.0), (0.07, 0.1), (0.1, 0.12), (0.1, 0.26), (0.04, 0.34), (0.0, 0.35)], "paint_red", 10, Some(Mat4::tv([0.16, 0.1, h + 0.03])), None, true);
    // ladder
    let ly = rad(0.0) * (PI / ns as f32).cos();
    let ly1 = rad(h) * (PI / ns as f32).cos();
    ladder(b, [0.0, -ly + 0.16, 0.4], [0.0, -ly1 + 0.13, h], [0.0, 1.0, 0.0], steel, 0.38, false, 0.0);
    // sector panels (prisms) or tubular radomes on pipe stand-offs
    for i in 0..panels {
        let row = i / 4;
        let lp = (h * 0.2) * rr.range(0.55, 1.12);
        let zc = h * (0.955 - 0.20 * row as f32) - lp * 0.5 + rr.range(-0.5, 0.9);
        let a_deg = (i % 4) as f32 * 90.0 + rr.range(-20.0, 20.0) + row as f32 * 38.0 + 20.0;
        let so = r0 + rr.range(0.45, 0.95);
        let c = pdir(a_deg, so, zc);
        let n = pdir(a_deg, 1.0, 0.0);
        let x = pdir(a_deg + 90.0, 1.0, 0.0);
        let base = sub(c, mul(n, 0.2));
        b.cyl(add(base, [0.0, 0.0, -lp * 0.56]), add(base, [0.0, 0.0, lp * 0.56]), 0.042, steel, 6, None, true, None, true);
        for s in [-1.0f32, 1.0] {
            let z = (zc + s * lp * 0.36).clamp(0.0, h);
            let pa = pdir(a_deg, rad(z) * 0.82, z);
            let pc = [base[0], base[1], z];
            for e in [-1.0f32, 1.0] {
                b.beam(add(pa, mul(x, e * 0.2)), add(pc, mul(x, e * 0.03)), 0.05, 0.05, steel, [0.0, 0.0, 1.0], 0.0, None);
            }
        }
        if rr.f32() < 0.42 {
            let q = rr.range(0.14, 0.22);
            let m = Some(Mat4::tv(add(c, mul(n, 0.16))));
            lathe(b, &[(0.0, -lp * 0.5), (q * 0.9, -lp * 0.5), (q, -lp * 0.5 + 0.05), (q, lp * 0.5 - 0.06), (q * 0.86, lp * 0.5), (0.0, lp * 0.5 + 0.03)], "kit_radome", 12, m, None, true);
        } else {
            let pw = [0.3f32, 0.38, 0.46][rr.usize(3)];
            let pd = 0.16f32;
            let bev = 0.045f32;
            let poly = [[-0.02, -pw * 0.5], [pd - bev, -pw * 0.5], [pd - bev * 0.3, -pw * 0.5 + bev * 0.35], [pd, -pw * 0.5 + bev], [pd, pw * 0.5 - bev], [pd - bev * 0.3, pw * 0.5 - bev * 0.35], [pd - bev, pw * 0.5], [-0.02, pw * 0.5]];
            let m = Mat4([n[0], x[0], 0.0, c[0], n[1], x[1], 0.0, c[1], 0.0, 0.0, 1.0, zc, 0.0, 0.0, 0.0, 1.0]);
            let mut pb = Builder::new("painel");
            pb.prism(&poly, -lp * 0.5, lp * 0.5, "kit_radome", true, true, true, None, Some(0.5));
            let pm = pb.build();
            b.stamp(&pm, &[m]);
        }
        if rr.f32() < 0.6 {
            let rc = sub(sub(c, mul(n, 0.34)), [0.0, 0.0, lp * rr.range(0.05, 0.3)]);
            let m = Mat4::tv(rc).mul(Mat4::r(a_deg, 2));
            b.boxm([-0.1, -0.16, -0.25], [0.05, 0.16, 0.25], "metal_white", 0.015, Some(m), None, "");
        }
    }
    // microwave drums facing outward
    for i in 0..drums {
        let z = h * (0.28 + 0.42 * (i as f32 + 0.5) / drums as f32) + rr.range(-0.5, 0.5);
        let a_deg = rr.range(0.0, 360.0);
        let q = [0.3f32, 0.42, 0.55][rr.usize(3)];
        let so = rad(z) + 0.35 + q * 0.4;
        let cpos = pdir(a_deg, so, z);
        let ndir = pdir(a_deg, 1.0, 0.0);
        let (fm, _) = frame(cpos, add(cpos, ndir), [0.0, 0.0, 1.0]);
        let dp = q * 0.95;
        lathe(b, &[(0.0, -dp * 0.45), (q * 0.45, -dp * 0.45), (q, -dp * 0.12), (q, dp * 0.5), (q * 1.03, dp * 0.5), (q * 1.03, dp * 0.56), (q * 0.6, dp * 0.64), (0.0, dp * 0.67)], "kit_radome", 16, Some(fm), None, true);
        b.cyl(pdir(a_deg, rad(z) * 0.7, z), pdir(a_deg, so - dp * 0.4, z), 0.05, steel, 6, None, true, None, true);
    }
    // whips at the top
    for k in 0..3 {
        let p = leg(k, h);
        let l = rr.range(1.2, 3.0);
        b.cyl(p, add(p, [0.0, 0.0, 0.5]), 0.03, steel, 5, None, false, None, true);
        b.cyl(add(p, [0.0, 0.0, 0.5]), add(p, [0.0, 0.0, 0.5 + l]), 0.016, "kit_radome", 5, Some(0.008), true, None, true);
    }
    // equipment cabinet at the foot
    b.boxm([w * 0.5, -0.35, 0.32], [w * 0.5 + 0.4, 0.35, 1.32], "metal_grey", 0.02, None, None, "");
    let (fx, lux, lvx) = bf_face([w * 0.5, -0.35, 0.32], [w * 0.5 + 0.4, 0.35, 1.32], 'X');
    b.boxm([0.06, 0.08, 0.0], [lux - 0.06, lvx - 0.08, 0.02], "metal_grey", 0.006, Some(fx), None, "");
}

/// Roof prop of the kit (`assets/kit_roof.py` kinds). Builds the prop into `b` at the local origin
/// (+Z up, front toward -Y). Ported (simplified, with real parts: shells, legs, slats, pipes,
/// fans, masts): `tank_wood`, `tank_steel`, `cooling_tower`, `rtu`, `vent_mushroom`,
/// `skylight_pyramid`, `skylight_ridge`, `bulkhead`, `lattice_mast`, `stack`, `condenser`, `hatch`,
/// `vent_goose`. Returns `false` (and adds nothing) for unknown kinds.
pub fn kit_prop(kind: &str, seed: u32, b: &mut Builder) -> bool {
    let mut rr = Rng::from_str(&format!("{kind}{seed}"));
    match kind {
        "tank_wood" => prop_tank_wood(b, &mut rr),
        "tank_steel" => prop_tank_steel(b, &mut rr),
        "cooling_tower" => prop_cooling_tower(b, &mut rr),
        "rtu" => prop_rtu(b, &mut rr),
        "vent_mushroom" => prop_vent_mushroom(b, &mut rr),
        "skylight_pyramid" => prop_skylight_pyramid(b, &mut rr),
        "skylight_ridge" => prop_skylight_ridge(b, &mut rr),
        "bulkhead" => prop_bulkhead(b, &mut rr),
        "lattice_mast" => prop_lattice_mast(b, &mut rr),
        "stack" => prop_stack(b, &mut rr),
        "condenser" => prop_condenser(b, &mut rr),
        "hatch" => prop_hatch(b, &mut rr),
        "vent_goose" => prop_vent_goose(b, &mut rr),
        _ => return false,
    }
    true
}

/// Build a prop into a fresh builder and stamp it at `m` into `b` (each copy gets its own rnd shift).
fn put_prop(b: &mut Builder, kind: &str, seed: u32, m: Mat4) -> bool {
    let mut pb = Builder::new("prop");
    if !kit_prop(kind, seed, &mut pb) {
        return false;
    }
    let mesh = pb.build();
    if mesh.faces.is_empty() {
        return false;
    }
    b.stamp(&mesh, &[m]);
    true
}

// =====================================================================================
// Starter street corner — faithful port of `templates/assets/example_block.py`
// =====================================================================================

/// Window of the starter block: metal frame, glass pane, transom, beveled sill and lintel, plus a
/// wall air-conditioner every fifth variant (port of `example_block.window`).
fn block_window_mesh(seed: usize) -> Mesh {
    let mut b = Builder::new(&format!("win{seed}"));
    let r = Some(0.5);
    b.boxm([-0.7, -0.12, 0.0], [0.7, 0.02, 1.9], "metal_dark", 0.0, None, r, "");
    b.quad([-0.6, -0.13, 0.1], [0.6, -0.13, 0.1], [0.6, -0.13, 1.8], [-0.6, -0.13, 1.8], "glass_window", None, r);
    b.boxm([-0.62, -0.16, 0.92], [0.62, -0.12, 0.98], "metal_dark", 0.0, None, r, "");
    b.boxm([-0.85, -0.26, -0.14], [0.85, 0.02, 0.0], "limestone", 0.02, None, r, "");
    b.boxm([-0.82, -0.16, 1.9], [0.82, 0.02, 2.15], "limestone", 0.02, None, r, "");
    if seed % 5 == 0 {
        b.boxm([-0.35, -0.5, 0.1], [0.35, -0.12, 0.55], "metal_white", 0.02, None, r, "");
    }
    b.build()
}

/// Scatter small roof litter (kit `debris`, simplified): paper sheets, card and leaves on the roof
/// slab, kept clear of the prop footprints. Density is pieces per square metre (the kit uses .10).
fn debris(b: &mut Builder, x0: f32, y0: f32, x1: f32, y1: f32, z: f32, density: f32, rr: &mut Rng, avoid: &[(f32, f32, f32)]) {
    let n = (((x1 - x0) * (y1 - y0) * density).round() as usize).min(600);
    for _ in 0..n {
        let mut x = rr.range(x0 + 0.6, x1 - 0.6);
        let mut y = rr.range(y0 + 0.6, y1 - 0.6);
        let mut ok = true;
        for _ in 0..3 {
            if avoid.iter().any(|&(ax, ay, ar)| (x - ax) * (x - ax) + (y - ay) * (y - ay) < ar * ar) {
                x = rr.range(x0 + 0.6, x1 - 0.6);
                y = rr.range(y0 + 0.6, y1 - 0.6);
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            continue;
        }
        let k = rr.usize(10);
        let (mat, s) = match k {
            0..=3 => ("kit_paper", rr.range(0.14, 0.34)),
            4..=6 => ("kit_leaf", rr.range(0.08, 0.16)),
            _ => ("kit_cardboard", rr.range(0.15, 0.32)),
        };
        let a = rr.range(0.0, 2.0 * PI);
        let w = s * rr.range(0.5, 1.0);
        let (ca, sa) = (a.cos(), a.sin());
        let (ux, uy) = (ca * s, sa * s);
        let (vx, vy) = (-sa * w, ca * w);
        let p0 = [x - ux * 0.5 - vx * 0.5, y - uy * 0.5 - vy * 0.5, z];
        let p1 = [x + ux * 0.5 - vx * 0.5, y + uy * 0.5 - vy * 0.5, z];
        let p2 = [x + ux * 0.5 + vx * 0.5, y + uy * 0.5 + vy * 0.5, z + 0.002];
        let p3 = [x - ux * 0.5 + vx * 0.5, y - uy * 0.5 + vy * 0.5, z + 0.002];
        b.quad(p0, p1, p2, p3, mat, None, None);
    }
}

/// One starter block: brick/stucco box, limestone bands every 3 floors, window grid on the three
/// street faces, brick parapet with limestone coping, roof slab, roof props and roof litter.
#[allow(clippy::too_many_arguments)]
fn example_block_body(b: &mut Builder, wins: &[Mesh], x0: f32, y0: f32, x1: f32, y1: f32, z: f32, brick: &str, seed: i64) {
    let mut rr = Rng::from_str(&format!("blk{seed}"));
    b.boxx([x0, y0, 0.0], [x1, y1, z], brick);
    let n_bands = (((z - 5.0) / 3.6).floor() as i32 + 1).max(0);
    for k in 0..n_bands {
        if k % 3 == 0 {
            let zb = 4.0 + k as f32 * 3.6;
            b.boxm([x0 - 0.12, y0 - 0.12, zb], [x1 + 0.12, y1 + 0.12, zb + 0.22], "limestone", 0.02, None, None, "");
        }
    }
    let floors = (((z - 6.0) / 3.6).floor() as i32).max(0) as usize;
    let faces: [(f32, V3, V3, f32); 3] = [(x1 - x0, [x0, y0, 0.0], [1.0, 0.0, 0.0], 0.0), (y1 - y0, [x0, y1, 0.0], [0.0, -1.0, 0.0], 270.0), (y1 - y0, [x1, y0, 0.0], [0.0, 1.0, 0.0], 90.0)];
    for (a, p, q, rot) in faces {
        let n = (a / 3.1).floor() as usize;
        if n == 0 || floors == 0 {
            continue;
        }
        let r_rot = Mat4::r(rot, 2);
        for i in 0..n {
            let t = (i as f32 + 0.5) * a / n as f32;
            for k in 0..floors {
                let m = Mat4::tv([p[0] + q[0] * t, p[1] + q[1] * t, 5.0 + k as f32 * 3.6]).mul(r_rot);
                let vi = rr.usize(wins.len());
                b.stamp(&wins[vi], &[m]);
            }
        }
    }
    // parapet walls + coping
    let walls = [([x0 - 0.2, y0 - 0.2], [x1 + 0.2, y0 + 0.25]), ([x0 - 0.2, y1 - 0.25], [x1 + 0.2, y1 + 0.2]), ([x0 - 0.2, y0], [x0 + 0.25, y1]), ([x1 - 0.25, y0], [x1 + 0.2, y1])];
    for (lo, hi) in walls {
        b.boxm([lo[0], lo[1], z], [hi[0], hi[1], z + 1.1], brick, 0.0, None, None, "");
        b.boxm([lo[0] - 0.06, lo[1] - 0.06, z + 1.1], [hi[0] + 0.06, hi[1] + 0.06, z + 1.22], "limestone", 0.02, None, None, "");
    }
    // roof slab
    b.quad([x0, y0, z + 0.02], [x1, y0, z + 0.02], [x1, y1, z + 0.02], [x0, y1, z + 0.02], "roof_silver", None, None);
    // roof props exactly where the kit puts them: T(x0+w*.28, y0+d*.65, z), cooling tower rotated
    // 90°*(seed%2), rtu at (cx, y0+d*.82), vent at (x0+w*.5, y0+d*.2), skylight at (x0+w*.82, y0+d*.75)
    let cx = (x0 + x1) * 0.5;
    let (w, d) = (x1 - x0, y1 - y0);
    let ps = (seed as u32).max(1);
    put_prop(b, if seed % 2 != 0 { "tank_wood" } else { "tank_steel" }, ps, Mat4::t(x0 + w * 0.28, y0 + d * 0.65, z));
    put_prop(b, "cooling_tower", ps, Mat4::t(x0 + w * 0.7, y0 + d * 0.35, z).mul(Mat4::r(90.0 * (seed % 2) as f32, 2)));
    put_prop(b, "rtu", ps, Mat4::t(cx, y0 + d * 0.82, z));
    put_prop(b, "vent_mushroom", ps, Mat4::t(x0 + w * 0.5, y0 + d * 0.2, z));
    put_prop(b, "skylight_pyramid", ps, Mat4::t(x0 + w * 0.82, y0 + d * 0.75, z));
    // roof litter, kept clear of the props (the kit calls K.debris(poly, z+.03, .10, seed))
    let avoid = [(x0 + w * 0.28, y0 + d * 0.65, 3.4), (x0 + w * 0.7, y0 + d * 0.35, 4.6), (cx, y0 + d * 0.82, 3.2), (x0 + w * 0.5, y0 + d * 0.2, 1.2), (x0 + w * 0.82, y0 + d * 0.75, 2.3)];
    debris(b, x0, y0, x1, y1, z + 0.03, 0.10, &mut rr, &avoid);
}

/// Starter street corner of the kit: ground plane with sidewalk and lane marks (asphalt, two
/// sidewalks, dashed centre line and a zebra crossing) and the seven blocks of
/// `templates/assets/example_block.py` with their windows, bands, parapets and roof props.
/// Returns the parts: `chao` + one `bloco_<seed>` per block.
pub fn example_block(seed: i64) -> Vec<Part> {
    let mut g = Builder::new(&format!("chao_{seed}"));
    g.boxx([-120.0, 60.0, -0.4], [120.0, 420.0, 0.0], "asphalt");
    for (x0, x1) in [(-48.0, -11.0), (11.0, 80.0)] {
        g.boxx([x0, 60.0, 0.0], [x1, 420.0, 0.15], "concrete_sidewalk");
    }
    let mut y = 64.0f32;
    while y < 418.0 {
        g.boxx([-0.07, y, 0.005], [0.07, y + 3.0, 0.012], "paint_white_worn");
        y += 6.0;
    }
    let mut x = -9.0f32;
    while x <= 9.1 {
        g.boxx([x - 0.3, 178.0, 0.005], [x + 0.3, 182.0, 0.012], "paint_white_worn");
        x += 1.2;
    }
    let mut parts = vec![Part { name: "chao".into(), mesh: g.build(), rnd: frac(Rng::from_str(&format!("chao{seed}")).f32()) }];
    let wins: Vec<Mesh> = (0..6).map(block_window_mesh).collect();
    let blocks: [(f32, f32, f32, f32, f32, &str, i64); 7] = [
        (20.0, 70.0, 46.0, 98.0, 95.0, "brick_tan", 1),
        (18.0, 112.0, 52.0, 150.0, 70.0, "brick_brown", 2),
        (-80.0, 70.0, -46.0, 170.0, 112.0, "concrete_clean", 3),
        (-50.0, 196.0, -16.0, 250.0, 22.0, "brick_red", 4),
        (15.0, 196.0, 46.0, 232.0, 52.0, "brick_tan", 5),
        (-60.0, 268.0, -14.0, 330.0, 38.0, "brick_grey", 6),
        (15.0, 246.0, 60.0, 330.0, 60.0, "brick_brown", 7),
    ];
    for (i, &(x0, y0, x1, y1, z, brick, bseed)) in blocks.iter().enumerate() {
        let mut b = Builder::new(&format!("blk_{seed}_{bseed}"));
        example_block_body(&mut b, &wins, x0, y0, x1, y1, z, brick, bseed);
        parts.push(Part { name: format!("bloco_{}", bseed), mesh: b.build(), rnd: frac(Rng::from_str(&format!("bloco_{seed}_{bseed}_{i}")).f32()) });
    }
    parts
}

// =====================================================================================
// Parametric city (`cidade`)
// =====================================================================================

const CALADA: f32 = 3.0;

struct CidadeParams {
    colunas: usize,
    filas: usize,
    quarteirao: f32,
    rua: f32,
    andares_min: usize,
    andares_max: usize,
    andar: f32,
    recuo: f32,
    predios_por_lado: usize,
    avenida: f32,
    praca: bool,
}

fn pget(v: &Value, key: &str) -> Option<f32> {
    let x = v.get(key)?;
    if let Some(n) = x.as_f64() {
        return Some(n as f32);
    }
    if let Some(s) = x.as_str() {
        return s.trim().replace(',', ".").parse::<f32>().ok();
    }
    if let Some(b) = x.as_bool() {
        return Some(if b { 1.0 } else { 0.0 });
    }
    None
}

fn parse_params(v: &Value) -> CidadeParams {
    let colunas = pget(v, "colunas").unwrap_or(4.0).round().clamp(1.0, 10.0) as usize;
    let filas = pget(v, "filas").unwrap_or(4.0).round().clamp(1.0, 10.0) as usize;
    let quarteirao = pget(v, "quarteirao").unwrap_or(70.0).clamp(28.0, 140.0);
    let rua = pget(v, "rua").unwrap_or(16.0).clamp(6.0, 40.0);
    let andares_min = pget(v, "andares_min").unwrap_or(4.0).round().clamp(1.0, 40.0) as usize;
    let andares_max = (pget(v, "andares_max").unwrap_or(18.0).round().clamp(1.0, 60.0) as usize).max(andares_min);
    let andar = pget(v, "andar").unwrap_or(3.6).clamp(3.4, 4.8);
    let recuo = pget(v, "recuo").unwrap_or(0.4).clamp(0.0, 4.0).min(quarteirao * 0.06);
    let predios_por_lado = pget(v, "predios_por_lado").unwrap_or(2.0).round().clamp(1.0, 4.0) as usize;
    let avenida = pget(v, "avenida").unwrap_or(0.0).clamp(0.0, 60.0);
    let praca = pget(v, "praca").unwrap_or(0.0) >= 0.5;
    CidadeParams { colunas, filas, quarteirao, rua, andares_min, andares_max, andar, recuo, predios_por_lado, avenida, praca }
}

/// Block spans along one axis (centred on 0) with streets of width `rua` between them; an optional
/// avenue widens the gap at index `gap_idx`. Returns the spans and the total extent.
fn spans(n: usize, q: f32, rua: f32, avenue: Option<(usize, f32)>) -> (Vec<(f32, f32)>, f32) {
    let mut s = Vec::with_capacity(n);
    let mut x = 0.0f32;
    for i in 0..n {
        s.push((x, x + q));
        x += q;
        if i + 1 < n {
            let mut gap = rua;
            if let Some((gi, aw)) = avenue {
                if i == gi {
                    gap = aw.max(rua);
                }
            }
            x += gap;
        }
    }
    let total = x;
    let off = -total * 0.5;
    (s.into_iter().map(|(a, b)| (a + off, b + off)).collect(), total)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    N,
    S,
    W,
    E,
}

struct Wins {
    /// masonry window variants: [plain, with wall air-conditioner]
    masonry: [Mesh; 2],
    /// wide ground-floor shop window for glass towers
    shop: Mesh,
}

fn city_window_mesh(ac: bool) -> Mesh {
    let mut b = Builder::new("win_city");
    let r = Some(0.5);
    // frame box (its front face shows as a border around the glass), glass pane in front of it
    b.boxm([-0.72, -0.07, 0.0], [0.72, 0.02, 1.9], "metal_dark", 0.0, None, r, "");
    b.quad([-0.6, -0.075, 0.1], [0.6, -0.075, 0.1], [0.6, -0.075, 1.8], [-0.6, -0.075, 1.8], "glass_window", None, r);
    // projecting sill: top, front and two ends (8 tris, no hidden faces)
    let hw = 0.86f32;
    let yf = -0.2f32;
    let zb = -0.12f32;
    b.add(vec![[-hw, yf, 0.0], [hw, yf, 0.0], [hw, 0.0, 0.0], [-hw, 0.0, 0.0]], vec![vec![0, 1, 2, 3]], "limestone", None, r, false);
    b.add(vec![[-hw, yf, zb], [hw, yf, zb], [hw, yf, 0.0], [-hw, yf, 0.0]], vec![vec![0, 1, 2, 3]], "limestone", None, r, false);
    b.quad([-hw, yf, 0.0], [-hw, 0.0, 0.0], [-hw, 0.0, zb], [-hw, yf, zb], "limestone", None, r);
    b.quad([hw, 0.0, 0.0], [hw, yf, 0.0], [hw, yf, zb], [hw, 0.0, zb], "limestone", None, r);
    if ac {
        b.boxm([-0.36, -0.5, 0.08], [0.36, -0.07, 0.5], "metal_white", 0.0, None, r, "");
    }
    b.build()
}

fn city_shop_mesh() -> Mesh {
    let mut b = Builder::new("shop_city");
    let r = Some(0.5);
    b.boxm([-1.3, -0.08, 0.0], [1.3, 0.02, 2.6], "metal_dark", 0.0, None, r, "");
    b.quad([-1.16, -0.086, 0.1], [1.16, -0.086, 0.1], [1.16, -0.086, 2.5], [-1.16, -0.086, 2.5], "glass_window", None, r);
    b.build()
}

/// Stamp the window grid of one street face of a building.
#[allow(clippy::too_many_arguments)]
fn stamp_windows(b: &mut Builder, rr: &mut Rng, wins: &Wins, side: Side, x0: f32, y0: f32, x1: f32, y1: f32, floors: usize, andar: f32, spacing: f32, shop_fronts: bool) {
    let (l, rot, origin, dir): (f32, f32, V3, V3) = match side {
        Side::N => (x1 - x0, 180.0, [x1, y1, 0.0], [-1.0, 0.0, 0.0]),
        Side::S => (x1 - x0, 0.0, [x0, y0, 0.0], [1.0, 0.0, 0.0]),
        Side::W => (y1 - y0, 270.0, [x0, y1, 0.0], [0.0, -1.0, 0.0]),
        Side::E => (y1 - y0, 90.0, [x1, y0, 0.0], [0.0, 1.0, 0.0]),
    };
    if l < 2.2 {
        return;
    }
    let n = ((l / spacing).floor() as usize).max(1);
    let r_rot = Mat4::r(rot, 2);
    let floor_bottom = |k: usize| -> f32 { if k == 0 { 0.0 } else { andar + 1.0 + (k as f32 - 1.0) * andar } };
    for k in 0..floors {
        let z = floor_bottom(k) + 0.85;
        for i in 0..n {
            let t = (i as f32 + 0.5) * l / n as f32;
            let m = Mat4::tv([origin[0] + dir[0] * t, origin[1] + dir[1] * t, z]).mul(r_rot);
            if shop_fronts && k == 0 {
                b.stamp(&wins.shop, &[m]);
            } else {
                let vi = if rr.f32() < 0.08 { 1 } else { 0 };
                b.stamp(&wins.masonry[vi], &[m]);
            }
        }
    }
}

/// One building on its footprint, with its roof and roof props. `floors` is already decided;
/// `prop_scale` scales the roof-prop probabilities (courtyard mews use a low value).
#[allow(clippy::too_many_arguments)]
fn building(b: &mut Builder, rr: &mut Rng, x0: f32, y0: f32, x1: f32, y1: f32, faces: &[Side], floors: usize, allow_tower: bool, p: &CidadeParams, wins: &Wins, spacing: f32, _big_city: bool, seed: i64, prop_scale: f32) {
    let w = x1 - x0;
    let d = y1 - y0;
    if w < 3.0 || d < 3.0 {
        return;
    }
    let tower_min = ((p.andares_min + p.andares_max) as f32 * 0.58).round() as usize;
    let glass = allow_tower && floors >= tower_min.max(7) && rr.f32() < 0.72;
    let h = floors as f32 * p.andar + 1.0;
    // ---------- material
    let wall: &str;
    let trim: &str;
    let roof_mat: &str;
    if glass {
        wall = if rr.f32() < 0.55 { "glass_tower" } else { "glass_curtain" };
        trim = if rr.f32() < 0.5 { "limestone" } else { "concrete_clean" };
        roof_mat = if rr.f32() < 0.6 { "roof_membrane_grey" } else { "roof_silver" };
    } else {
        const PALETTE: [(&str, f32); 8] = [("brick_tan", 2.0), ("brick_brown", 2.0), ("brick_red", 1.8), ("brick_grey", 1.3), ("stucco_cream", 1.8), ("stucco_grey", 1.2), ("stucco_white_dirty", 1.4), ("concrete_clean", 1.3)];
        let mut tot = 0.0f32;
        for &(_, wgt) in &PALETTE {
            tot += wgt;
        }
        let mut pick = rr.range(0.0, tot);
        let mut m = PALETTE[0].0;
        for &(name, wgt) in &PALETTE {
            if pick < wgt {
                m = name;
                break;
            }
            pick -= wgt;
        }
        wall = m;
        trim = "limestone";
        let k = rr.usize(10);
        roof_mat = if k < 6 { "roof_silver" } else if k < 8 { "roof_tar" } else { "roof_membrane_grey" };
    }
    // ---------- body
    let rw: Option<f32> = Some(b.rnd());
    if glass {
        // curtain wall: beveled glass volume, masonry plinth, crown band, thin metal parapet
        b.boxm([x0, y0, 0.0], [x1, y1, h], wall, 0.35, None, rw, "");
        b.boxm([x0 - 0.08, y0 - 0.08, 0.0], [x1 + 0.08, y1 + 0.08, p.andar + 1.0], trim, 0.04, None, None, "");
        b.boxm([x0 - 0.14, y0 - 0.14, h - 0.42], [x1 + 0.14, y1 + 0.14, h + 0.3], trim, 0.04, None, None, "");
        // shop fronts on the plinth
        for &side in faces {
            let (l, rot, origin, dir): (f32, f32, V3, V3) = match side {
                Side::N => (w + 0.16, 180.0, [x1 + 0.08, y1 + 0.08, 0.0], [-1.0, 0.0, 0.0]),
                Side::S => (w + 0.16, 0.0, [x0 - 0.08, y0 - 0.08, 0.0], [1.0, 0.0, 0.0]),
                Side::W => (d + 0.16, 270.0, [x0 - 0.08, y1 + 0.08, 0.0], [0.0, -1.0, 0.0]),
                Side::E => (d + 0.16, 90.0, [x1 + 0.08, y0 - 0.08, 0.0], [0.0, 1.0, 0.0]),
            };
            let n = ((l / 4.2).floor() as usize).max(1);
            let r_rot = Mat4::r(rot, 2);
            for i in 0..n {
                let t = (i as f32 + 0.5) * l / n as f32;
                let m = Mat4::tv([origin[0] + dir[0] * t, origin[1] + dir[1] * t, 0.85]).mul(r_rot);
                b.stamp(&wins.shop, &[m]);
            }
        }
        // thin parapet + roof slab
        let ph = 0.55f32;
        let pb = h + 0.3;
        let t = 0.22f32;
        b.boxm([x0, y0, pb], [x1, y0 + t, pb + ph], "metal_galv", 0.0, None, None, "");
        b.boxm([x0, y1 - t, pb], [x1, y1, pb + ph], "metal_galv", 0.0, None, None, "");
        b.boxm([x0, y0 + t, pb], [x0 + t, y1 - t, pb + ph], "metal_galv", 0.0, None, None, "");
        b.boxm([x1 - t, y0 + t, pb], [x1, y1 - t, pb + ph], "metal_galv", 0.0, None, None, "");
        b.quad([x0 + 0.05, y0 + 0.05, h + 0.02], [x1 - 0.05, y0 + 0.05, h + 0.02], [x1 - 0.05, y1 - 0.05, h + 0.02], [x0 + 0.05, y1 - 0.05, h + 0.02], roof_mat, None, None);
    } else {
        b.boxm([x0, y0, 0.0], [x1, y1, h], wall, 0.0, None, rw, "");
        // plinth, band every 3 floors, top crown band
        b.boxm([x0 - 0.04, y0 - 0.04, 0.0], [x1 + 0.04, y1 + 0.04, 0.55], "concrete_clean", 0.0, None, None, "");
        let floor_bottom = |k: usize| -> f32 { if k == 0 { 0.0 } else { p.andar + 1.0 + (k as f32 - 1.0) * p.andar } };
        let mut k = 3usize;
        while k < floors {
            let zb = floor_bottom(k) - 0.12;
            if zb > h - 1.3 {
                break;
            }
            b.boxm([x0 - 0.1, y0 - 0.1, zb], [x1 + 0.1, y1 + 0.1, zb + 0.24], trim, 0.0, None, None, "");
            k += 3;
        }
        b.boxm([x0 - 0.16, y0 - 0.16, h - 0.42], [x1 + 0.16, y1 + 0.16, h - 0.06], trim, 0.02, None, None, "");
        // parapet walls + coping
        let ph = 0.85f32;
        let walls = [([x0 - 0.18, y0 - 0.18], [x1 + 0.18, y0 + 0.26]), ([x0 - 0.18, y1 - 0.26], [x1 + 0.18, y1 + 0.18]), ([x0 - 0.18, y0], [x0 + 0.26, y1]), ([x1 - 0.26, y0], [x1 + 0.18, y1])];
        for (lo, hi) in walls {
            b.boxm([lo[0], lo[1], h], [hi[0], hi[1], h + ph], wall, 0.0, None, rw, "");
            b.boxm([lo[0] - 0.05, lo[1] - 0.05, h + ph], [hi[0] + 0.05, hi[1] + 0.05, h + ph + 0.12], trim, 0.02, None, None, "");
        }
        b.quad([x0, y0, h + 0.02], [x1, y0, h + 0.02], [x1, y1, h + 0.02], [x0, y1, h + 0.02], roof_mat, None, None);
        // window grid on the street faces only
        for &side in faces {
            stamp_windows(b, rr, wins, side, x0, y0, x1, y1, floors, p.andar, spacing, false);
        }
    }
    // ---------- roof props
    let m = 1.15f32;
    let (rx0, rx1, ry0, ry1) = (x0 + m, x1 - m, y0 + m, y1 - m);
    let (rwi, rdi) = (rx1 - rx0, ry1 - ry0);
    if rwi < 2.6 || rdi < 2.6 {
        return;
    }
    let mut occ: Vec<(f32, f32, f32, f32)> = Vec::new();
    let place = |rr: &mut Rng, pw: f32, pd: f32, occ: &mut Vec<(f32, f32, f32, f32)>| -> Option<(f32, f32)> {
        if rwi < pw || rdi < pd {
            return None;
        }
        for _ in 0..10 {
            let cx = rr.range(rx0 + pw * 0.5, rx1 - pw * 0.5);
            let cy = rr.range(ry0 + pd * 0.5, ry1 - pd * 0.5);
            let r = (cx - pw * 0.5 - 0.3, cy - pd * 0.5 - 0.3, cx + pw * 0.5 + 0.3, cy + pd * 0.5 + 0.3);
            if !occ.iter().any(|o| r.0 < o.2 && r.2 > o.0 && r.1 < o.3 && r.3 > o.1) {
                occ.push(r);
                return Some((cx, cy));
            }
        }
        None
    };
    let area = rwi * rdi;
    let pseed = (seed as u32).wrapping_mul(2_654_435_761) ^ x0.to_bits().rotate_left(7) ^ y0.to_bits().rotate_left(13) ^ h.to_bits().wrapping_mul(31);
    // stair penthouse (bulkhead) + roof access ladder are the same prop
    if rwi > 7.2 && rdi > 7.6 && rr.f32() < if glass { 0.35 } else { 0.2 * prop_scale } {
        if let Some((cx, cy)) = place(rr, 3.8, 4.8, &mut occ) {
            put_prop(b, "bulkhead", pseed + 1, Mat4::t(cx, cy, h));
        }
    }
    let mut mast_placed = false;
    if glass && floors >= tower_min.max(9) && rwi > 8.0 && rdi > 8.0 && rr.f32() < 0.2 {
        if let Some((cx, cy)) = place(rr, 4.6, 4.6, &mut occ) {
            // taller towers get a taller mast by scaling Z only? keep the kit's 22 m lattice mast
            put_prop(b, "lattice_mast", pseed + 2, Mat4::tv([cx, cy, h + 0.02]));
            mast_placed = true;
        }
    }
    let _ = mast_placed;
    if !glass {
        let r = rr.f32() / prop_scale.max(0.25);
        let big = area > 150.0;
        if big && r < 0.075 && rdi > 14.0 && rwi > 15.0 {
            if let Some((cx, cy)) = place(rr, 8.8, 8.8, &mut occ) {
                put_prop(b, "tank_steel", pseed + 3, Mat4::t(cx, cy, h));
            }
        } else if r < 0.175 && rwi > 8.0 && rdi > 8.0 {
            if let Some((cx, cy)) = place(rr, 7.6, 7.6, &mut occ) {
                put_prop(b, "tank_wood", pseed + 4, Mat4::t(cx, cy, h));
            }
        } else if r < 0.285 && rwi > 11.0 && rdi > 9.0 {
            if let Some((cx, cy)) = place(rr, 5.8, 8.6, &mut occ) {
                let rot = if rr.f32() < 0.5 { 0.0 } else { 180.0 };
                put_prop(b, "cooling_tower", pseed + 5, Mat4::t(cx, cy, h).mul(Mat4::r(rot, 2)));
            }
        } else if r < 0.40 && rwi > 6.5 && rdi > 7.0 {
            if let Some((cx, cy)) = place(rr, 4.4, 6.6, &mut occ) {
                put_prop(b, "rtu", pseed + 6, Mat4::t(cx, cy, h));
            }
        }
    }
    // stacks / condensers
    if rr.f32() < 0.12 * prop_scale && rwi > 6.0 && rdi > 4.2 {
        if let Some((cx, cy)) = place(rr, 5.2, 3.0, &mut occ) {
            put_prop(b, "stack", pseed + 7, Mat4::t(cx, cy, h));
        }
    } else if rr.f32() < 0.14 * prop_scale && rwi > 3.2 && rdi > 3.2 {
        if let Some((cx, cy)) = place(rr, 2.8, 3.4, &mut occ) {
            let rot = if rr.f32() < 0.5 { 0.0 } else { 90.0 };
            put_prop(b, "condenser", pseed + 8, Mat4::t(cx, cy, h).mul(Mat4::r(rot, 2)));
        }
    }
    // skylights
    if rr.f32() < 0.17 * prop_scale && rwi > 6.2 && rdi > 6.0 {
        if let Some((cx, cy)) = place(rr, 3.4, 5.6, &mut occ) {
            put_prop(b, "skylight_ridge", pseed + 9, Mat4::t(cx, cy, h));
        }
    } else if rr.f32() < 0.36 * prop_scale && rwi > 4.2 && rdi > 4.2 {
        if let Some((cx, cy)) = place(rr, 3.2, 3.2, &mut occ) {
            put_prop(b, "skylight_pyramid", pseed + 10, Mat4::t(cx, cy, h));
        }
    }
    // small vents, hatches, goose necks
    let n_small = if prop_scale < 0.6 { 1 } else if rr.f32() < 0.35 { 2 } else { 1 };
    for i in 0..n_small {
        let k = rr.usize(4);
        let pw = match k {
            0 => 2.0,
            1 => 2.4,
            _ => 2.4,
        };
        if let Some((cx, cy)) = place(rr, pw, pw, &mut occ) {
            let m = Mat4::t(cx, cy, h);
            let ps = pseed + 11 + i as u32;
            match k {
                0 => {
                    put_prop(b, "vent_mushroom", ps, m);
                }
                1 => {
                    put_prop(b, "hatch", ps, m);
                }
                2 => {
                    put_prop(b, "vent_goose", ps, m.mul(Mat4::r(if rr.f32() < 0.5 { 0.0 } else { 180.0 }, 2)));
                }
                _ => {
                    put_prop(b, "skylight_pyramid", ps, m);
                }
            }
        }
    }
}

/// Build the four sidewalk strips, curb stones and the interior lot slab of one block.
fn block_base(b: &mut Builder, x0: f32, y0: f32, q: f32, interior_mat: &str) {
    let (x1, y1) = (x0 + q, y0 + q);
    let c = CALADA;
    // sidewalk ring
    b.boxm([x0, y0, 0.0], [x1, y0 + c, 0.15], "concrete_sidewalk", 0.0, None, None, "");
    b.boxm([x0, y1 - c, 0.0], [x1, y1, 0.15], "concrete_sidewalk", 0.0, None, None, "");
    b.boxm([x0, y0 + c, 0.0], [x0 + c, y1 - c, 0.15], "concrete_sidewalk", 0.0, None, None, "");
    b.boxm([x1 - c, y0 + c, 0.0], [x1, y1 - c, 0.15], "concrete_sidewalk", 0.0, None, None, "");
    // curb stones along the street edge, slightly proud of the sidewalk
    let cw = 0.2f32;
    b.boxm([x0, y0, 0.0], [x1, y0 + cw, 0.17], "curb_stone", 0.0, None, None, "");
    b.boxm([x0, y1 - cw, 0.0], [x1, y1, 0.17], "curb_stone", 0.0, None, None, "");
    b.boxm([x1 - cw, y0 + cw, 0.0], [x1, y1 - cw, 0.17], "curb_stone", 0.0, None, None, "");
    b.boxm([x0, y0 + cw, 0.0], [x0 + cw, y1 - cw, 0.17], "curb_stone", 0.0, None, None, "");
    // interior lot slab (from the back of the sidewalk inward)
    b.boxm([x0 + c, y0 + c, 0.0], [x1 - c, y1 - c, 0.15], interior_mat, 0.0, None, None, "");
}

/// A block: perimeter lots on the four sides (N/S strips full width, W/E strips between them),
/// buildings with street-facing window grids and roof props, plus a small courtyard mews block.
fn build_quarteirao(b: &mut Builder, bx0: f32, by0: f32, p: &CidadeParams, rr: &mut Rng, seed: i64, wins: &Wins, spacing: f32, big_city: bool) {
    let c = CALADA;
    let q = p.quarteirao;
    let (ix0, iy0, ix1, iy1) = (bx0 + c, by0 + c, bx0 + q - c, by0 + q - c);
    let s = q - 2.0 * c;
    if s < 12.0 {
        return;
    }
    let depth = s * 0.34;
    let n = p.predios_por_lado.max(1);
    // N strip (+Y): lots along X
    let lw = s / n as f32;
    for k in 0..n {
        let mut faces = vec![Side::N];
        if k == 0 {
            faces.push(Side::W);
        }
        if k + 1 == n {
            faces.push(Side::E);
        }
        let (lx0, ly0, lx1, ly1) = (ix0 + k as f32 * lw, iy1 - depth, ix0 + (k + 1) as f32 * lw, iy1);
        let wi = lx1 - lx0;
        let di = ly1 - ly0;
        let inset = p.recuo.min((wi - 4.0).max(0.0) * 0.5).min((di - 4.0).max(0.0) * 0.5);
        let floors = p.andares_min + rr.usize(p.andares_max - p.andares_min + 1);
        building(b, rr, lx0 + inset, ly0 + inset, lx1 - inset, ly1 - inset, &faces, floors, true, p, wins, spacing, big_city, seed, 1.0);
    }
    // S strip (-Y)
    for k in 0..n {
        let mut faces = vec![Side::S];
        if k == 0 {
            faces.push(Side::W);
        }
        if k + 1 == n {
            faces.push(Side::E);
        }
        let (lx0, ly0, lx1, ly1) = (ix0 + k as f32 * lw, iy0, ix0 + (k + 1) as f32 * lw, iy0 + depth);
        let (wi, di) = (lx1 - lx0, ly1 - ly0);
        let inset = p.recuo.min((wi - 4.0).max(0.0) * 0.5).min((di - 4.0).max(0.0) * 0.5);
        let floors = p.andares_min + rr.usize(p.andares_max - p.andares_min + 1);
        building(b, rr, lx0 + inset, ly0 + inset, lx1 - inset, ly1 - inset, &faces, floors, true, p, wins, spacing, big_city, seed, 1.0);
    }
    // W and E strips between the N and S strips
    let mid_len = s - 2.0 * depth;
    if mid_len > 9.0 {
        let m = if mid_len > 26.0 && n > 1 { (mid_len / 14.0).round().max(1.0) as usize } else { 1 };
        let lh = mid_len / m as f32;
        for side in [Side::W, Side::E] {
            for k in 0..m {
                let (lx0, lx1) = if side == Side::W { (ix0, ix0 + depth) } else { (ix1 - depth, ix1) };
                let (ly0, ly1) = (iy0 + depth + k as f32 * lh, iy0 + depth + (k + 1) as f32 * lh);
                let (wi, di) = (lx1 - lx0, ly1 - ly0);
                let inset = p.recuo.min((wi - 4.0).max(0.0) * 0.5).min((di - 4.0).max(0.0) * 0.5);
                let floors = p.andares_min + rr.usize(p.andares_max - p.andares_min + 1);
                building(b, rr, lx0 + inset, ly0 + inset, lx1 - inset, ly1 - inset, &[side], floors, true, p, wins, spacing, big_city, seed, 1.0);
            }
        }
    }
    // courtyard: paved quad + a low mews building with windows on all four faces
    let (cx0, cy0, cx1, cy1) = (ix0 + depth, iy0 + depth, ix1 - depth, iy1 - depth);
    if cx1 - cx0 > 8.0 && cy1 - cy0 > 8.0 {
        b.quad([cx0, cy0, 0.17], [cx1, cy0, 0.17], [cx1, cy1, 0.17], [cx0, cy1, 0.17], "pavers_brick", None, None);
        let pad = 3.4f32.min((cx1 - cx0) * 0.22).min((cy1 - cy0) * 0.22);
        let mx0 = cx0 + pad;
        let mx1 = cx1 - pad;
        let my0 = cy0 + pad;
        let my1 = cy1 - pad;
        if mx1 - mx0 > 6.0 && my1 - my0 > 6.0 {
            let floors = (p.andares_min.min(3)).max(2);
            building(b, rr, mx0, my0, mx1, my1, &[Side::N, Side::S, Side::W, Side::E], floors, false, p, wins, spacing * 1.1, big_city, seed, 0.5);
        }
    }
}

/// Ground-level plaza instead of the center block (praca): paved square, crossing paths, a round
/// planter with soil and trees, benches and lamps.
fn build_praca(b: &mut Builder, bx0: f32, by0: f32, q: f32, rr: &mut Rng) {
    let c = CALADA;
    let (x0, y0, x1, y1) = (bx0 + c, by0 + c, bx0 + q - c, by0 + q - c);
    let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    let s = (x1 - x0).min(y1 - y0);
    // paved square + two crossing paths
    b.quad([x0 + 0.2, y0 + 0.2, 0.165], [x1 - 0.2, y0 + 0.2, 0.165], [x1 - 0.2, y1 - 0.2, 0.165], [x0 + 0.2, y1 - 0.2, 0.165], "pavers_brick", None, None);
    b.boxm([x0, cy - 1.6, 0.15], [x1, cy + 1.6, 0.172], "concrete_sidewalk", 0.0, None, None, "");
    b.boxm([cx - 1.6, y0, 0.15], [cx + 1.6, y1, 0.172], "concrete_sidewalk", 0.0, None, None, "");
    // central round planter: stone ring, soil, hedge blobs and a tree
    let rp = (s * 0.16).clamp(2.6, 5.5);
    b.ring([cx, cy, 0.15], rp + 0.35, rp, 0.55, "limestone", 28, None, None);
    lathe(b, &[(rp, 0.2), (rp, 0.62), (0.0, 0.62)], "soil", 24, Some(Mat4::tv([cx, cy, 0.0])), None, false);
    for k in 0..8 {
        let a = k as f32 * 45.0f32.to_radians() + rr.range(-0.2, 0.2);
        let d = rp * rr.range(0.25, 0.62);
        let r = rp * rr.range(0.26, 0.4);
        blob(b, [cx + d * a.cos(), cy + d * a.sin(), 0.62 + r * 0.55], [r, r, r * 0.75], "kit_leaf", Some(rr.f32()));
    }
    // ring of trees, benches and lamps around the square
    let nr = 12usize;
    for k in 0..nr {
        let a = (k as f32 + 0.5) * 2.0 * PI / nr as f32;
        let rad = rp + (s * 0.5 - rp) * 0.62;
        let px = cx + a.cos() * rad;
        let py = cy + a.sin() * rad;
        if k % 3 == 0 {
            // bench facing the planter
            let ang = (a + PI).to_degrees();
            let m = Mat4::tv([px, py, 0.172]).mul(Mat4::r(ang, 2));
            b.boxm([-0.9, -0.24, 0.4], [0.9, 0.24, 0.47], "wood_plank", 0.01, Some(m), None, "");
            b.boxm([-0.9, 0.18, 0.47], [0.9, 0.25, 0.86], "wood_plank", 0.01, Some(m), None, "");
            for sx in [-0.72f32, 0.72] {
                b.boxm([sx - 0.04, -0.2, 0.0], [sx + 0.04, 0.2, 0.4], "metal_dark", 0.0, Some(m), None, "");
            }
        } else if k % 3 == 1 {
            street_lamp(b, [px, py, 0.172], [-a.cos(), -a.sin(), 0.0]);
        } else {
            let th = rr.range(7.0, 10.0);
            let tr = rr.range(2.8, 3.8);
            street_tree(b, rr, [px, py, 0.172], th, tr);
        }
    }
    // four beds in the corners left free
    for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let px = cx + sx * (s * 0.34);
        let py = cy + sy * (s * 0.34);
        b.boxm([px - 1.6, py - 1.6, 0.15], [px + 1.6, py + 1.6, 0.4], "limestone", 0.03, None, None, "");
        b.quad([px - 1.35, py - 1.35, 0.42], [px + 1.35, py - 1.35, 0.42], [px + 1.35, py + 1.35, 0.42], [px - 1.35, py + 1.35, 0.42], "soil", None, None);
        for _ in 0..3 {
            let a = rr.range(0.0, 2.0 * PI);
            let d = rr.range(0.0, 0.9);
            let r = rr.range(0.45, 0.75);
            blob(b, [px + d * a.cos(), py + d * a.sin(), 0.42 + r * 0.5], [r, r, r * 0.8], "kit_leaf", Some(rr.f32()));
        }
    }
}

/// Street lamp: cast base, tapered pole, curved arm reaching over the street and a lantern head
/// (glass body + dark cap). `dir` points from the sidewalk toward the street.
fn street_lamp(b: &mut Builder, p: V3, dir: V3) {
    let rl: Option<f32> = Some(b.rnd());
    let z = p[2];
    b.cyl([p[0], p[1], z], [p[0], p[1], z + 0.6], 0.15, "metal_dark", 8, Some(0.095), true, rl, true);
    b.cyl([p[0], p[1], z + 0.6], [p[0], p[1], z + 6.1], 0.075, "metal_dark", 6, Some(0.05), false, rl, true);
    let top = [p[0], p[1], z + 6.1];
    let reach = add(top, mul(dir, 1.3));
    let pts = [top, add(top, [0.0, 0.0, 0.5]), add(add(top, mul(dir, 0.55)), [0.0, 0.0, 0.82]), add(reach, [0.0, 0.0, 0.6])];
    b.tube(&pts, 0.042, "metal_dark", 5, Some(0.2), true, rl);
    let hc = add(reach, [0.0, 0.0, 0.2]);
    lathe(b, &[(0.05, 0.0), (0.2, 0.08), (0.26, 0.24), (0.15, 0.38), (0.07, 0.44)], "plastic_white", 6, Some(Mat4::tv(hc)), rl, true);
    lathe(b, &[(0.3, 0.34), (0.3, 0.4), (0.14, 0.5), (0.035, 0.56)], "metal_dark", 6, Some(Mat4::tv(hc)), rl, true);
    lathe(b, &[(0.06, 0.43), (0.1, 0.5)], "metal_dark", 6, Some(Mat4::tv(hc)), rl, true);
}

/// Street tree: square soil pit, short trunk and 3–4 jittered canopy lobes (low-poly blobs).
fn street_tree(b: &mut Builder, rr: &mut Rng, p: V3, h: f32, r: f32) {
    let z = p[2];
    let rl: Option<f32> = Some(b.rnd());
    b.boxm([p[0] - 0.7, p[1] - 0.7, z], [p[0] + 0.7, p[1] + 0.7, z + 0.012], "soil", 0.0, None, None, "");
    let th = h * rr.range(0.48, 0.56);
    let tx = p[0] + rr.range(-0.12, 0.12);
    let ty = p[1] + rr.range(-0.12, 0.12);
    b.cyl([p[0], p[1], z], [tx, ty, z + th], 0.15 + r * 0.02, "wood_plank", 6, Some(0.1), false, rl, true);
    let lobes = 3 + rr.usize(2);
    for k in 0..lobes {
        let ang = rr.range(0.0, 2.0 * PI);
        let d = if k == 0 { 0.0 } else { r * rr.range(0.35, 0.62) };
        let q = r * if k == 0 { rr.range(0.62, 0.8) } else { rr.range(0.46, 0.66) };
        let zc = z + th + (h - th) * if k == 0 { rr.range(0.42, 0.58) } else { rr.range(0.15, 0.55) };
        blob(b, [tx + d * ang.cos(), ty + d * ang.sin(), zc], [q, q, q * 0.82], "kit_leaf", Some(rr.f32()));
    }
}

/// White dashed lane line along Y at x = `xc` between `ya` and `yb`.
fn dashes_y(b: &mut Builder, xc: f32, ya: f32, yb: f32, mat: &str) {
    let mut y = ya;
    while y + 3.0 <= yb {
        b.boxm([xc - 0.075, y, 0.004], [xc + 0.075, y + 3.0, 0.012], mat, 0.0, None, None, "");
        y += 6.5;
    }
}
/// White dashed lane line along X at y = `yc` between `xa` and `xb`.
fn dashes_x(b: &mut Builder, yc: f32, xa: f32, xb: f32, mat: &str) {
    let mut x = xa;
    while x + 3.0 <= xb {
        b.boxm([x, yc - 0.075, 0.004], [x + 3.0, yc + 0.075, 0.012], mat, 0.0, None, None, "");
        x += 6.5;
    }
}
/// Solid line (yellow centre line of the avenue) from (xa, ya) to (xb, yb).
fn solid_line(b: &mut Builder, xa: f32, ya: f32, xb: f32, yb: f32, w: f32, mat: &str) {
    b.boxm([xa.min(xb) - if xa == xb { w * 0.5 } else { 0.0 }, ya.min(yb) - if ya == yb { w * 0.5 } else { 0.0 }, 0.004], [xa.max(xb) + if xa == xb { w * 0.5 } else { 0.0 }, ya.max(yb) + if ya == yb { w * 0.5 } else { 0.0 }, 0.012], mat, 0.0, None, None, "");
}

/// Parametric city — "criar uma cidade cinemática". `params` (all optional, PT names; numbers or
/// numeric strings): `colunas` (blocks in X, 4), `filas` (blocks in Y, 4), `quarteirao` (block side
/// in m, 70), `rua` (street width, 16), `andares_min` (4), `andares_max` (18), `andar` (floor
/// height, 3.6), `recuo` (setback from the lot line, 0.4), `predios_por_lado` (lots per block
/// side, 2), `avenida` (central avenue width, 0 = none), `praca` (0/1: plaza in the central
/// block). Returns the parts: `ruas` (asphalt, sidewalks, curbs, lane paint, zebra crossings,
/// street lamps and trees), one `quarteirao_r_c` per block (or `praca_r_c`) with its buildings,
/// windows, parapets, roofs and roof props.
pub fn cidade(params: &Value, seed: i64) -> Vec<Part> {
    let p = parse_params(params);
    let av_gap = if p.avenida > p.rua && p.colunas >= 2 { Some((p.colunas / 2 - 1, p.avenida)) } else { None };
    let (xs, total_w) = spans(p.colunas, p.quarteirao, p.rua, av_gap);
    let (ys, total_h) = spans(p.filas, p.quarteirao, p.rua, None);
    let big_city = p.colunas * p.filas > 20;
    let spacing = if big_city { 3.9 } else { 3.3 };
    let praca_rc = if p.praca { Some((p.filas / 2, p.colunas / 2)) } else { None };
    let mut parts: Vec<Part> = Vec::new();

    // ============================================================ streets part
    let mut rb = Builder::new(&format!("ruas_{seed}"));
    let ext = p.rua + 26.0;
    let (gx0, gx1, gy0, gy1) = (-total_w * 0.5 - ext, total_w * 0.5 + ext, -total_h * 0.5 - ext, total_h * 0.5 + ext);
    rb.boxm([gx0, gy0, -0.4], [gx1, gy1, 0.0], "asphalt", 0.0, None, None, "");
    // asphalt repair patches for a lived-in street (flat, 2 mm proud of the slab)
    let mut rp = Rng::from_str(&format!("asfalto_{seed}"));
    for _ in 0..(p.colunas * p.filas) {
        let gxi = rp.usize(p.colunas.saturating_sub(1).max(1));
        let gyi = rp.usize(p.filas.saturating_sub(1).max(1));
        if p.colunas >= 2 && p.filas >= 2 {
            let xc = span_gap_mid(&xs, gxi);
            let yc = span_gap_mid(&ys, gyi);
            let w = rp.range(1.2, 2.4);
            let h = rp.range(1.6, 3.4);
            rb.quad([xc - w, yc - h, 0.003], [xc + w, yc - h, 0.003], [xc + w, yc + h, 0.003], [xc - w, yc + h, 0.003], "asphalt_patch", None, None);
        }
    }
    // blocks: sidewalk ring + curbs + interior slab
    for r in 0..p.filas {
        for c in 0..p.colunas {
            let interior = if praca_rc == Some((r, c)) { "pavers_brick" } else { "concrete_clean" };
            block_base(&mut rb, xs[c].0, ys[r].0, p.quarteirao, interior);
        }
    }
    // lane paint: vertical streets (gaps between columns + outer ring), per block row
    let mut vgaps: Vec<(f32, f32, bool)> = Vec::new(); // (x0, x1, is_avenue)
    if p.colunas >= 2 {
        for c in 0..p.colunas - 1 {
            let x0 = xs[c].1;
            let x1 = xs[c + 1].0;
            vgaps.push((x0, x1, Some(c) == av_gap.map(|g| g.0)));
        }
    }
    vgaps.push((xs[0].0 - p.rua, xs[0].0, false));
    vgaps.push((xs[p.colunas - 1].1, xs[p.colunas - 1].1 + p.rua, false));
    for &(x0, x1, is_av) in &vgaps {
        let xc = (x0 + x1) * 0.5;
        let gw = x1 - x0;
        for r in 0..p.filas {
            let (ya, yb) = (ys[r].0 + 1.2, ys[r].1 - 1.2);
            if is_av {
                solid_line(&mut rb, xc - 0.26, ya, xc - 0.26, yb, 0.14, "paint_yellow_worn");
                solid_line(&mut rb, xc + 0.26, ya, xc + 0.26, yb, 0.14, "paint_yellow_worn");
                for s in [-1.0f32, 1.0] {
                    dashes_y(&mut rb, xc + s * gw * 0.24, ys[r].0 + 2.0, ys[r].1 - 2.0, "paint_white_worn");
                }
            } else {
                dashes_y(&mut rb, xc, ys[r].0 + 2.2, ys[r].1 - 2.2, "paint_white_worn");
            }
        }
    }
    // horizontal streets (gaps between rows + outer ring), per block column
    let mut hgaps: Vec<(f32, f32)> = Vec::new();
    if p.filas >= 2 {
        for r in 0..p.filas - 1 {
            hgaps.push((ys[r].1, ys[r + 1].0));
        }
    }
    hgaps.push((ys[0].0 - p.rua, ys[0].0));
    hgaps.push((ys[p.filas - 1].1, ys[p.filas - 1].1 + p.rua));
    for &(y0, y1) in &hgaps {
        let yc = (y0 + y1) * 0.5;
        for c in 0..p.colunas {
            dashes_x(&mut rb, yc, xs[c].0 + 2.2, xs[c].1 - 2.2, "paint_white_worn");
        }
    }
    // zebra crossings on the four approaches of every inner intersection
    if p.colunas >= 2 && p.filas >= 2 {
        for c in 0..p.colunas - 1 {
            for r in 0..p.filas - 1 {
                let (gx0i, gx1i) = (xs[c].1, xs[c + 1].0);
                let (gy0i, gy1i) = (ys[r].1, ys[r + 1].0);
                // crossing the vertical street on the south and north sides of the intersection
                for (yc0, yc1) in [(gy0i - 4.6, gy0i - 0.8), (gy1i + 0.8, gy1i + 4.6)] {
                    let mut x = gx0i + 0.8;
                    while x + 0.6 <= gx1i - 0.5 {
                        rb.boxm([x, yc0, 0.004], [x + 0.6, yc1, 0.012], "paint_white_worn", 0.0, None, None, "");
                        x += 1.25;
                    }
                }
                // crossing the horizontal street on the west and east sides of the intersection
                for (xc0, xc1) in [(gx0i - 4.6, gx0i - 0.8), (gx1i + 0.8, gx1i + 4.6)] {
                    let mut y = gy0i + 0.8;
                    while y + 0.6 <= gy1i - 0.5 {
                        rb.boxm([xc0, y, 0.004], [xc1, y + 0.6, 0.012], "paint_white_worn", 0.0, None, None, "");
                        y += 1.25;
                    }
                }
            }
        }
    }
    // street furniture on the sidewalks: lamps and trees on every block side
    let mut rf = Rng::from_str(&format!("ruas_{seed}"));
    let zsw = 0.15f32;
    for r in 0..p.filas {
        for c in 0..p.colunas {
            let (x0, y0, x1, y1) = (xs[c].0, ys[r].0, xs[c].1, ys[r].1);
            let q = p.quarteirao;
            let l = q - 2.0 * 1.2;
            let lamp_ts: &[f32] = if q > 36.0 { &[0.3, 0.7] } else { &[0.5] };
            let tree_ts = [0.16f32, 0.84];
            // 4 sides: (origin, tangent, outward toward street)
            let sides: [(V3, V3, V3); 4] = [([x0, y0, 0.0], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0]), ([x1, y0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]), ([x1, y1, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]), ([x0, y1, 0.0], [0.0, -1.0, 0.0], [-1.0, 0.0, 0.0])];
            for (o, t, n) in sides {
                // furniture sits 0.95 m inside the block edge (on the sidewalk ring)
                let bx = o[0] - n[0] * 0.95;
                let by = o[1] - n[1] * 0.95;
                for &lt in lamp_ts {
                    let d = 0.9 + (l - 1.8) * lt;
                    let px = bx + t[0] * d + rf.range(-0.3, 0.3);
                    let py = by + t[1] * d + rf.range(-0.3, 0.3);
                    street_lamp(&mut rb, [px, py, zsw], [n[0], n[1], 0.0]);
                }
                for &tt in &tree_ts {
                    // trees sit between the lamps (lamp fractions .3/.7, tree fractions .12/.5/.88)
                    let d = 0.9 + (l - 1.8) * tt;
                    let px = bx + t[0] * d + rf.range(-0.3, 0.3);
                    let py = by + t[1] * d + rf.range(-0.3, 0.3);
                    let th = rf.range(6.5, 9.5);
                    let tr = rf.range(2.6, 3.6);
                    street_tree(&mut rb, &mut rf, [px, py, zsw], th, tr);
                }
            }
        }
    }
    parts.push(Part { name: "ruas".into(), mesh: rb.build(), rnd: frac(Rng::from_str(&format!("ruas_{seed}")).f32()) });

    // ============================================================ block parts
    let wins = Wins { masonry: [city_window_mesh(false), city_window_mesh(true)], shop: city_shop_mesh() };
    for r in 0..p.filas {
        for c in 0..p.colunas {
            let mut bb = Builder::new(&format!("qrt_{seed}_{r}_{c}"));
            let mut rr = Rng::from_str(&format!("qrt_{seed}_{r}_{c}"));
            let is_praca = praca_rc == Some((r, c));
            if is_praca {
                build_praca(&mut bb, xs[c].0, ys[r].0, p.quarteirao, &mut rr);
            } else {
                build_quarteirao(&mut bb, xs[c].0, ys[r].0, &p, &mut rr, seed, &wins, spacing, big_city);
            }
            let mesh = bb.build();
            if mesh.faces.is_empty() {
                continue;
            }
            let name = if is_praca { format!("praca_{r}_{c}") } else { format!("quarteirao_{r}_{c}") };
            let rv = Rng::from_str(&format!("parte_{seed}_{r}_{c}")).f32();
            parts.push(Part { name, mesh, rnd: rv });
        }
    }
    parts
}

/// Midpoint of the street gap between block span `i` and `i + 1` in a span list.
fn span_gap_mid(spans: &[(f32, f32)], i: usize) -> f32 {
    if i + 1 < spans.len() {
        (spans[i].1 + spans[i + 1].0) * 0.5
    } else {
        spans[i].1 + 8.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;

    fn total_tris(parts: &[Part]) -> usize {
        parts.iter().map(|p| p.mesh.ntris()).sum()
    }

    #[test]
    fn kit_prop_conhece_os_tipos_e_recusa_desconhecidos() {
        let kinds = ["tank_wood", "tank_steel", "cooling_tower", "rtu", "vent_mushroom", "skylight_pyramid", "skylight_ridge", "bulkhead", "lattice_mast", "stack", "condenser", "hatch", "vent_goose"];
        for k in kinds {
            let mut b = Builder::new("t");
            assert!(kit_prop(k, 3, &mut b), "{k}");
            let m = b.build();
            assert!(m.ntris() > 30, "{k}: {} tris", m.ntris());
            assert!(m.slots.iter().all(|s| s.starts_with("kit_") || crate::material::has(s)), "{k}: materiais fora da biblioteca: {:?}", m.slots);
            // bounds are finite and start near the local origin
            let (lo, hi) = m.bounds();
            assert!(lo.iter().chain(hi.iter()).all(|v| v.is_finite()), "{k}");
        }
        let mut b = Builder::new("t");
        assert!(!kit_prop("nao_existe", 0, &mut b));
        assert!(b.build().faces.is_empty());
    }

    #[test]
    fn kit_prop_mesma_seed_mesma_malha() {
        let mut a = Builder::new("x");
        let mut b = Builder::new("y");
        kit_prop("tank_wood", 7, &mut a);
        kit_prop("tank_wood", 7, &mut b);
        let (ma, mb) = (a.build(), b.build());
        assert_eq!(ma.verts.len(), mb.verts.len());
        assert_eq!(ma.ntris(), mb.ntris());
        assert_eq!(ma.slots, mb.slots);
        for (x, y) in ma.verts.iter().zip(mb.verts.iter()) {
            assert!((x[0] - y[0]).abs() < 1e-6 && (x[1] - y[1]).abs() < 1e-6 && (x[2] - y[2]).abs() < 1e-6);
        }
    }

    #[test]
    fn example_block_contagens_e_partes() {
        let parts = example_block(1);
        assert_eq!(parts.len(), 8, "chao + 7 blocos");
        assert_eq!(parts[0].name, "chao");
        let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
        for i in 1..=7 {
            assert!(names.contains(&format!("bloco_{i}").as_str()));
        }
        let tris = total_tris(&parts);
        println!("example_block: {tris} triângulos");
        assert!(tris > 100_000 && tris < 950_000, "triângulos do quarteirão fora do orçamento: {tris}");
        // janelas de vidro presentes e materiais do kit usados
        let mut mats: HashSet<String> = HashSet::new();
        for p in &parts {
            for s in &p.mesh.slots {
                mats.insert(s.clone());
            }
        }
        for m in ["asphalt", "concrete_sidewalk", "paint_white_worn", "brick_tan", "brick_brown", "brick_red", "brick_grey", "concrete_clean", "limestone", "glass_window", "metal_dark", "roof_silver", "kit_cedar", "metal_galv", "metal_white"] {
            assert!(mats.contains(m), "material faltando no quarteirão: {m}");
        }
        // determinístico
        let again = example_block(1);
        assert_eq!(total_tris(&again), tris);
        assert_eq!(again[3].mesh.faces.len(), parts[3].mesh.faces.len());
    }

    #[test]
    fn cidade_padrao_deterministica_e_no_orcamento() {
        let t0 = std::time::Instant::now();
        let a = cidade(&json!({}), 42);
        let dt = t0.elapsed();
        println!("cidade padrão: {} partes, {} triângulos, build {:?}", a.len(), total_tris(&a), dt);
        assert_eq!(a[0].name, "ruas");
        assert!(a.len() >= 1 + 1, "deve ter ruas e quarteirões");
        let qs: Vec<&Part> = a.iter().filter(|p| p.name.starts_with("quarteirao_")).collect();
        assert_eq!(qs.len(), 16, "4×4 quarteirões");
        let tris = total_tris(&a);
        assert!(tris < 950_000, "cidade padrão com {tris} triângulos (orçamento ~900 mil)");
        assert!(tris > 100_000, "cidade suspeitamente vazia: {tris}");
        // ruas têm asfalto, calçada e pintura; quarteirões têm janelas de vidro e props de telhado
        let rmat: HashSet<&str> = a[0].mesh.slots.iter().map(String::as_str).collect();
        for m in ["asphalt", "concrete_sidewalk", "curb_stone", "paint_white_worn", "kit_leaf", "metal_dark"] {
            assert!(rmat.contains(m), "ruas sem {m}: {rmat:?}");
        }
        let mut bmats: HashSet<String> = HashSet::new();
        for p in &qs {
            for s in &p.mesh.slots {
                bmats.insert(s.clone());
            }
        }
        for m in ["glass_window", "limestone", "roof_silver", "metal_galv", "kit_cedar", "metal_white", "metal_rust_dark"] {
            assert!(bmats.contains(m), "quarteirões sem {m}");
        }
        assert!(bmats.iter().any(|m| m == "glass_tower" || m == "glass_curtain"), "faltaram torres de vidro: {bmats:?}");
        // determinismo: mesma seed → mesma contagem e mesmos vértices por parte
        let b = cidade(&json!({}), 42);
        assert_eq!(a.len(), b.len());
        for (pa, pb) in a.iter().zip(b.iter()) {
            assert_eq!(pa.name, pb.name);
            assert_eq!(pa.mesh.ntris(), pb.mesh.ntris());
            assert_eq!(pa.mesh.verts.len(), pb.mesh.verts.len());
            assert_eq!(pa.mesh.faces.len(), pb.mesh.faces.len());
            for (va, vb) in pa.mesh.verts.iter().zip(pb.mesh.verts.iter()) {
                assert_eq!(va, vb);
            }
        }
        // outra seed muda a cidade
        let c = cidade(&json!({}), 43);
        assert_ne!(total_tris(&a), total_tris(&c));
        for s in [1i64, 2, 3, 7, 43, 100] {
            let t = total_tris(&cidade(&json!({}), s));
            println!("cidade seed {s}: {t} triângulos");
            assert!(t < 950_000, "seed {s}: {t} triângulos");
        }
    }

    #[test]
    fn cidade_parametros_avenida_praca_e_limites() {
        // cidade pequena com avenida e praça: não quebra e cria os nomes esperados
        let parts = cidade(&json!({"colunas": 3, "filas": 2, "quarteirao": 56, "rua": 14, "andares_min": 2, "andares_max": 6, "avenida": 26, "praca": 1, "predios_por_lado": 1}), 5);
        assert_eq!(parts[0].name, "ruas");
        let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains(&"praca_1_1"), "{names:?}");
        assert!(names.contains(&"quarteirao_0_0"));
        assert_eq!(names.iter().filter(|n| n.starts_with("quarteirao_")).count(), 5);
        let rmat: HashSet<&str> = parts[0].mesh.slots.iter().map(String::as_str).collect();
        assert!(rmat.contains("paint_yellow_worn"), "avenida deveria ter faixa amarela");
        // a avenida alarga o vão central: o vão entre as colunas 0 e 1 (colunas=3 → gap 0) tem 26 m
        let xs = spans(3, 56.0, 14.0, Some((0, 26.0)));
        assert!((xs.0[1].0 - xs.0[0].1 - 26.0).abs() < 1e-4);
        assert!((xs.0[2].0 - xs.0[1].1 - 14.0).abs() < 1e-4);
        // parâmetros inválidos são limitados sem panic
        let clamped = cidade(&json!({"colunas": 0, "filas": -3, "quarteirao": 1, "andar": 0.2, "andares_min": 9, "andares_max": 2, "praca": 1}), 1);
        assert!(!clamped.is_empty());
        // parâmetros como texto também funcionam
        let text = cidade(&json!({"colunas": "2", "filas": "2", "andares_min": "2", "andares_max": "3"}), 7);
        assert_eq!(text.iter().filter(|p| p.name.starts_with("quarteirao_")).count(), 4);
    }

    #[test]
    fn formatos_auxiliares_de_faixa() {
        let mut b = Builder::new("t");
        dashes_y(&mut b, 0.0, 0.0, 20.0, "paint_white_worn");
        dashes_x(&mut b, 5.0, 0.0, 20.0, "paint_white_worn");
        solid_line(&mut b, 0.0, 0.0, 0.0, 10.0, 0.14, "paint_yellow_worn");
        let m = b.build();
        // 0, 6.5, 13 → 3 traços por eixo; linha sólida = 1 caixa
        assert_eq!(m.faces.len(), (3 + 3 + 1) * 6);
    }
}
