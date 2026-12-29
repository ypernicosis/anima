//! Built-in cinematic-city kit for the dev studio: the starter street corner (`quarteirao`, port of
//! the kit's `templates/assets/example_block.py`), the parametric city generator (`cidade`) that
//! lets the owner create a city by hand from the studio (streets, sidewalks, blocks, buildings with
//! floors, window grids, parapets, roofs and roof-kit props, picked deterministically from `seed`)
//! and the roof-kit props (`kit_prop`, ported from `assets/kit_roof.py`).
//!
//! OWNER: artista GEOMETRIA. Stay Z-up (+Z up, the kit's axes), 1 unit = 1 metre.

use crate::assets::trees;
use crate::math::*;
use crate::mesh::{collection, Builder, Collection, Mesh, Part, Placed};
use serde_json::Value;
use std::f32::consts::PI;
use std::sync::Arc;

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
    (
        Mat4([
            x[0], y[0], z[0], o[0], x[1], y[1], z[1], o[1], x[2], y[2], z[2], o[2], 0.0, 0.0, 0.0,
            1.0,
        ]),
        lu,
        lv,
    )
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
fn lathe(
    b: &mut Builder,
    prof: &[(f32, f32)],
    mat: &str,
    seg: usize,
    m: Option<Mat4>,
    rnd: Option<f32>,
    smooth: bool,
) {
    if prof.len() < 2 {
        return;
    }
    let r = rnd.unwrap_or_else(|| b.rnd());
    let n = seg.max(3);
    let cs: Vec<[f32; 2]> = (0..n)
        .map(|i| {
            let a = i as f32 * 2.0 * PI / n as f32;
            [a.cos(), a.sin()]
        })
        .collect();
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
fn louvre(
    b: &mut Builder,
    f: Mat4,
    w: f32,
    h: f32,
    n: usize,
    mat: &str,
    depth: f32,
    th: f32,
    ang: f32,
    back_mat: Option<&str>,
    back_d: f32,
) {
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
    let basis = Mat4([
        1.0, 0.0, 0.0, 0.0, 0.0, -s, -c, 0.0, 0.0, c, -s, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
    for k in 0..n {
        let t = (k as f32 + 0.5) / n as f32 * h;
        let m = f.mul(Mat4::t(0.0, t, -depth * 0.42)).mul(basis);
        let r = Some(b.rnd());
        b.boxm(
            [0.0, -th * 0.5, -depth * 0.5],
            [w, th * 0.5, depth * 0.5],
            mat,
            0.0,
            Some(m),
            r,
            "",
        );
        b.boxm(
            [0.0, depth * 0.5 - 0.012, th * 0.5],
            [w, depth * 0.5, th * 0.5 + 0.018],
            mat,
            0.0,
            Some(m),
            r,
            "",
        );
    }
}

/// Picture frame round a face rectangle (kit `_frame_rect`).
fn frame_rect(
    b: &mut Builder,
    f: Mat4,
    w: f32,
    h: f32,
    bar: f32,
    mat: &str,
    th: f32,
    bevel: f32,
    back: f32,
) {
    let r = Some(b.rnd());
    for (x0, y0, x1, y1) in [
        (0.0, 0.0, w, bar),
        (0.0, h - bar, w, h),
        (0.0, bar, bar, h - bar),
        (w - bar, bar, w, h - bar),
    ] {
        b.boxm([x0, y0, -back], [x1, y1, th], mat, bevel, Some(f), r, "");
    }
}

/// Pull handle (kit `_handle`) on a face frame.
fn handle(b: &mut Builder, f: Mat4, u: f32, v: f32, l: f32, mat: &str, vert: bool) {
    let (a, c) = if vert {
        ([u, v - l * 0.5], [u, v + l * 0.5])
    } else {
        ([u - l * 0.5, v], [u + l * 0.5, v])
    };
    let pts = [
        f.point([a[0], a[1], 0.0]),
        f.point([a[0], a[1], 0.05]),
        f.point([c[0], c[1], 0.05]),
        f.point([c[0], c[1], 0.0]),
    ];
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
        b.cyl(
            sub(c, mul(s, w * 0.5)),
            add(c, mul(s, w * 0.5)),
            0.012,
            mat,
            6,
            None,
            false,
            rl,
            true,
        );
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
        let angs: Vec<f32> = (0..=10)
            .map(|i| (-118.0 + 236.0 * i as f32 / 10.0).to_radians())
            .collect();
        while z < l + 0.05 {
            let base = add(p0, mul(dn, z));
            let mut pts = vec![sub(base, mul(s, w * 0.5))];
            for a in &angs {
                pts.push(add(
                    base,
                    add(mul(o, stand + r0 * a.cos()), mul(s, r0 * a.sin())),
                ));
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
            b.beam(
                add(add(p0, mul(dn, 2.15)), off),
                add(add(p0, mul(dn, l + ext - 0.05)), off),
                0.035,
                0.007,
                mat,
                norm(add(mul(o, a.cos()), mul(s, a.sin()))),
                0.0,
                rl,
            );
        }
    }
}

/// Roof-opening curb (kit `_curb`): tar pad, welded curb box, cap flange.
fn curb(b: &mut Builder, w: f32, d: f32, h: f32, mat: &str) {
    b.boxm(
        [-w * 0.5 - 0.22, -d * 0.5 - 0.22, 0.0],
        [w * 0.5 + 0.22, d * 0.5 + 0.22, 0.04],
        "roof_tar",
        0.012,
        None,
        None,
        "",
    );
    b.boxm(
        [-w * 0.5, -d * 0.5, 0.0],
        [w * 0.5, d * 0.5, h],
        mat,
        0.012,
        None,
        None,
        "",
    );
    b.boxm(
        [-w * 0.5 - 0.035, -d * 0.5 - 0.035, h - 0.06],
        [w * 0.5 + 0.035, d * 0.5 + 0.035, h],
        mat,
        0.01,
        None,
        None,
        "",
    );
}

/// Glazed plane with glazing bars; `quad` = 4 corners CCW from outside (kit `_glazed`).
fn glazed(
    b: &mut Builder,
    quad: [V3; 4],
    nu: usize,
    nv: usize,
    mat_bar: &str,
    bar: f32,
    rr: &mut Rng,
) {
    let [a, bb, c, d] = quad;
    let n = norm(cross(sub(bb, a), sub(d, a)));
    let p = |u: f32, v: f32| -> V3 { lerp3(lerp3(a, bb, u), lerp3(d, c, u), v) };
    for i in 0..nu {
        for j in 0..nv {
            let (u0, u1, v0, v1) = (
                i as f32 / nu as f32,
                (i + 1) as f32 / nu as f32,
                j as f32 / nv as f32,
                (j + 1) as f32 / nv as f32,
            );
            let o = mul(n, rr.range(0.0, 0.004));
            b.quad(
                add(p(u0, v0), o),
                add(p(u1, v0), o),
                add(p(u1, v1), o),
                add(p(u0, v1), o),
                "glass_skylight",
                None,
                None,
            );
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
fn add_fan(
    b: &mut Builder,
    rr: &mut Rng,
    c: V3,
    r: f32,
    sh: f32,
    blades: usize,
    chord: f32,
    mat_shroud: &str,
    mat_blade: &str,
    guard: bool,
) {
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
    lathe(
        b,
        &prof,
        mat_shroud,
        if r > 0.6 { 18 } else { 14 },
        m,
        None,
        true,
    );
    lathe(
        b,
        &[(r + 0.05, 0.012), (0.0, 0.012)],
        "interior_dark",
        if r > 0.6 { 16 } else { 12 },
        m,
        None,
        false,
    );
    let zm = sh * 0.22;
    let nstr = if r > 0.6 { 4 } else { 2 };
    for k in 0..nstr {
        let a = (k as f32 * if r > 0.6 { 90.0 } else { 180.0 } + 20.0).to_radians();
        b.cyl(
            add(c, [a.cos() * r * 0.12, a.sin() * r * 0.12, zm]),
            add(c, [a.cos() * (r + 0.01), a.sin() * (r + 0.01), zm]),
            r * 0.028 + 0.008,
            "metal_dark",
            6,
            None,
            true,
            None,
            true,
        );
    }
    b.cyl(
        add(c, [0.0, 0.0, 0.02]),
        add(c, [0.0, 0.0, zm + r * 0.1]),
        r * 0.13,
        "metal_dark",
        8,
        None,
        true,
        None,
        true,
    );
    let zrot = c[2] + sh * 0.58;
    let hub = r * 0.15;
    lathe(
        b,
        &[
            (0.0, -hub * 0.5),
            (hub, -hub * 0.5),
            (hub, hub * 0.35),
            (hub * 0.82, hub * 0.62),
            (hub * 0.4, hub * 0.82),
            (0.0, hub * 0.88),
        ],
        "metal_grey",
        10,
        Some(Mat4::t(c[0], c[1], zrot)),
        None,
        true,
    );
    let half = chord * r * 0.45;
    let hz = (r * 0.014).max(0.006);
    let pitch = rr.range(26.0, 38.0);
    for k in 0..blades {
        let a = k as f32 * 360.0 / blades as f32 + rr.range(-4.0, 4.0);
        let bl = Mat4::tv([c[0], c[1], zrot])
            .mul(Mat4::r(a, 2))
            .mul(Mat4::r(pitch, 0));
        let rh = r * (0.9 + rr.range(-0.03, 0.03));
        b.boxm(
            [r * 0.15, -half, -hz],
            [rh, half, hz],
            mat_blade,
            0.0,
            Some(bl),
            None,
            "",
        );
    }
    if guard {
        let zg = zrot + sh * 0.36;
        for k in 1..=2 {
            let q = r * k as f32 / 2.0;
            b.ring(
                [c[0], c[1], zg],
                q + 0.008,
                q - 0.008,
                0.012,
                mat_shroud,
                12,
                None,
                None,
            );
        }
    }
}

/// Steel dunnage under a tank (kit `_stand`, simplified): 4 I-beam columns on concrete plinths and
/// base plates, perimeter I-beams, X bracing in angle steel and a bottom tie. Returns the top of
/// the perimeter beams (`leg - top_gap`).
#[allow(clippy::too_many_arguments)]
fn tank_stand(
    b: &mut Builder,
    half: f32,
    leg: f32,
    mat: &str,
    beam: f32,
    col: f32,
    top_gap: f32,
    _rr: &mut Rng,
) -> f32 {
    let zs_top = leg - top_gap;
    let z_col_top = zs_top - beam;
    let pad = 0.16f32;
    let corners = [(-half, -half), (half, -half), (half, half), (-half, half)];
    let rl: Option<f32> = Some(b.rnd());
    for &(x, y) in &corners {
        b.boxm(
            [x - 0.3, y - 0.3, 0.0],
            [x + 0.3, y + 0.3, pad],
            "concrete_dirty",
            0.03,
            None,
            None,
            "",
        );
        b.boxm(
            [x - col * 0.75, y - col * 0.75, pad],
            [x + col * 0.75, y + col * 0.75, pad + 0.025],
            mat,
            0.0,
            None,
            rl,
            "",
        );
        b.ibeam(
            [x, y, pad + 0.025],
            [x, y, z_col_top],
            col,
            col,
            mat,
            0.02,
            [0.0, 1.0, 0.0],
            rl,
        );
        let s = col * 0.75;
        b.boxm(
            [x - s, y - s, z_col_top - 0.03],
            [x + s, y + s, z_col_top],
            mat,
            0.0,
            None,
            rl,
            "",
        );
    }
    let e = half + beam * 0.7;
    let zc = zs_top - beam * 0.5;
    for s in [-1.0f32, 1.0] {
        b.ibeam(
            [-e, s * half, zc],
            [e, s * half, zc],
            beam * 0.7,
            beam,
            mat,
            0.02,
            [0.0, 0.0, 1.0],
            rl,
        );
        b.ibeam(
            [s * half, -half + 0.08, zc],
            [s * half, half - 0.08, zc],
            beam * 0.7,
            beam,
            mat,
            0.02,
            [0.0, 0.0, 1.0],
            rl,
        );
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
            b.angle(
                add([xa, ya, 0.42], off_b),
                add([xb, yb, 0.42], off_b),
                0.07,
                mat,
                0.01,
                n,
                rl,
            );
        }
    }
    zs_top
}

/// Small lumpy ellipsoid for tree canopies (low-poly lathe sphere).
fn blob(b: &mut Builder, c: V3, rad: V3, mat: &str, rnd: Option<f32>) {
    let prof = [
        (0.0f32, -1.0f32),
        (0.66, -0.72),
        (1.0, 0.05),
        (0.62, 0.78),
        (0.0, 1.0),
    ];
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
        b.boxm(
            [x - 0.055, -l, zs_top + 0.002],
            [x + 0.055, l, leg + 0.004],
            "kit_board",
            0.01,
            None,
            rj,
            "",
        );
    }
    let zb = leg + 0.004;
    lathe(
        b,
        &[(0.0, zb), (r - 0.05, zb), (r - 0.05, zb + 0.1)],
        body_mat,
        36,
        None,
        None,
        true,
    );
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
            for (da, dr) in [
                (-wd, -0.022f32),
                (-wd + ch / r, 0.0),
                (wd - ch / r, 0.0),
                (wd, -0.022f32),
            ] {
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
    lathe(
        b,
        &[
            (r * tp - 0.08, zb + h - 0.06),
            (r * tp - 0.08, zb + h + 0.005),
            (r * tp, zb + h + 0.005),
        ],
        body_mat,
        36,
        None,
        None,
        true,
    );
    // hoops: spacing grows with height; lugs staggered
    let nh = ((h * 2.3).round() as usize).max(7);
    for k in 0..nh {
        let t = (k as f32 / (nh - 1) as f32).powf(1.38);
        let z = zb + 0.14 + t * (h - 0.4);
        let u = (z - zb) / h;
        let r1 = r * (1.0 + (tp - 1.0) * u) + 0.012 * (PI * u).sin() + 0.010;
        b.ring(
            [0.0, 0.0, z - 0.017],
            r1 + 0.016,
            r1 - 0.004,
            0.034,
            steel_mat,
            24,
            None,
            None,
        );
        for s in 0..1 {
            let deg = ((k * 37) % 90) as f32 + 25.0 + s as f32 * 180.0 + rr.range(-4.0, 4.0);
            let ang = deg.to_radians();
            let m = Mat4::tv([ang.cos() * (r1 + 0.03), ang.sin() * (r1 + 0.03), z])
                .mul(Mat4::r(deg, 2));
            b.boxm(
                [-0.07, -0.035, -0.03],
                [0.07, 0.035, 0.03],
                steel_mat,
                0.0,
                Some(m),
                None,
                "",
            );
        }
    }
    // cone roof: soffit/fascia + cone + battens + finial
    let zr = zb + h + 0.02;
    let rr0 = r * tp + 0.14;
    let rz = r * 0.68;
    lathe(
        b,
        &[
            (r - 0.02, zr - 0.05),
            (rr0 - 0.02, zr - 0.05),
            (rr0, zr - 0.05),
            (rr0, zr + 0.012),
        ],
        roof_mat,
        36,
        None,
        None,
        true,
    );
    lathe(
        b,
        &[
            (rr0 + 0.015, zr + 0.005),
            (rr0 * 0.5, zr + rz * 0.5 + 0.012),
            (0.0, zr + rz + 0.012),
        ],
        roof_mat,
        28,
        None,
        None,
        true,
    );
    let ll = (rz * rz + rr0 * rr0).sqrt();
    let nrm = [rz / ll, rr0 / ll];
    let on = |a_deg: f32, t: f32, off: f32| -> V3 {
        let rad = rr0 * (1.0 - t) + nrm[0] * off;
        let aa = a_deg.to_radians();
        [aa.cos() * rad, aa.sin() * rad, zr + rz * t + nrm[1] * off]
    };
    for k in 0..12 {
        let a = k as f32 * 360.0 / 12.0;
        b.beam(
            on(a, 0.0, 0.022),
            on(a, 0.95, 0.022),
            0.06,
            0.022,
            roof_mat,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let zt = zr + rz;
    let cap = 0.13f32;
    lathe(
        b,
        &[
            (cap * 1.5, zt - rz * 0.17),
            (cap * 1.5, zt - rz * 0.04),
            (cap * 1.1, zt),
        ],
        "metal_galv",
        14,
        None,
        None,
        true,
    );
    for k in 0..4 {
        let a = (k as f32 * 90.0 + 45.0).to_radians();
        b.cyl(
            [a.cos() * cap * 0.9, a.sin() * cap * 0.9, zt - 0.02],
            [a.cos() * cap * 0.9, a.sin() * cap * 0.9, zt + 0.16],
            0.014,
            "metal_galv",
            5,
            None,
            false,
            None,
            true,
        );
    }
    lathe(
        b,
        &[
            (cap * 0.1, zt + 0.13),
            (cap * 1.75, zt + 0.13),
            (cap * 1.8, zt + 0.15),
            (cap * 0.3, zt + 0.15 + cap * 0.8),
            (0.0, zt + 0.15 + cap * 0.85),
        ],
        "metal_galv",
        14,
        None,
        None,
        true,
    );
    b.cyl(
        [0.0, 0.0, zt + 0.12 + cap * 0.8],
        [0.0, 0.0, zt + 0.42 + cap * 0.8],
        0.016,
        "metal_galv",
        5,
        None,
        false,
        None,
        true,
    );
    // ladder (with cage) + pipes
    let a = ladder_side.to_radians();
    let rad = r + 0.2;
    let lp = |z: f32| -> V3 { [a.cos() * rad, a.sin() * rad, z] };
    let lm = if rr.f32() < 0.5 {
        steel_mat
    } else {
        "metal_galv"
    };
    ladder(
        b,
        lp(0.05),
        lp(zb + h + 0.1),
        [a.cos(), a.sin(), 0.0],
        lm,
        0.44,
        true,
        0.55,
    );
    // central insulated riser + flange and overflow / feed pipes
    b.cyl(
        [0.0, 0.0, 0.0],
        [0.0, 0.0, zb + 0.05],
        0.17,
        "kit_insul",
        10,
        None,
        true,
        None,
        true,
    );
    b.ring(
        [0.0, 0.0, 0.26],
        0.3,
        0.12,
        0.045,
        "metal_dark",
        12,
        None,
        None,
    );
    let pv = |ang: f32, rad: f32, z: f32| -> V3 { [ang.cos() * rad, ang.sin() * rad, z] };
    let aov = (ladder_side + 38.0).to_radians();
    let rp = r + 0.12;
    b.tube(
        &[
            pv(aov, r - 0.05, zb + h * 0.9),
            pv(aov, rp, zb + h * 0.9),
            pv(aov, rp, 0.32),
            pv(aov, rp + 0.35, 0.16),
        ],
        0.055,
        "metal_galv",
        6,
        Some(0.16),
        true,
        None,
    );
    let a2 = (ladder_side + 16.0).to_radians();
    b.tube(
        &[
            pv(a2, r - 0.02, zb + h * 0.96),
            pv(a2, rp, zb + h * 0.96),
            pv(a2, rp, zb - 0.2),
            pv(a2, r * 0.5, zb - 0.45),
            pv(a2, r * 0.5, 0.0),
        ],
        0.035,
        "metal_dark",
        5,
        Some(0.12),
        true,
        None,
    );
    b.tube(
        &[
            [0.0, 0.0, 0.55],
            [0.7, 0.0, 0.55],
            [0.7, 0.75, 0.55],
            [0.7, 0.75, 0.0],
        ],
        0.05,
        "metal_dark",
        6,
        Some(0.12),
        true,
        None,
    );
    b.cyl(
        [0.7, 0.38, 0.55],
        [0.7, 0.62, 0.55],
        0.09,
        "metal_dark",
        8,
        None,
        true,
        None,
        true,
    );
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
        b.ibeam(
            [-half, y, zs - 0.1],
            [half, y, zs - 0.1],
            0.14,
            0.2,
            steel_mat,
            0.016,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    let zb = zs + 0.02;
    lathe(
        b,
        &[
            (0.0, zb),
            (r + 0.07, zb),
            (r + 0.07, zb + 0.03),
            (r, zb + 0.03),
        ],
        steel_mat,
        36,
        None,
        None,
        true,
    );
    let z0 = zb + 0.03;
    let ztop = z0 + h;
    // shell + course bands, aluminium rings and plate seams
    lathe(b, &[(r, z0), (r, ztop)], body_mat, 36, None, None, true);
    let ch = h / courses as f32;
    for k in 0..courses {
        let z = z0 + k as f32 * ch;
        if k > 0 {
            lathe(
                b,
                &[
                    (r, z - 0.075),
                    (r + 0.022, z - 0.075),
                    (r + 0.022, z + 0.075),
                    (r, z + 0.075),
                ],
                body_mat,
                28,
                None,
                None,
                false,
            );
            b.ring(
                [0.0, 0.0, z - 0.028],
                r + 0.05,
                r + 0.016,
                0.056,
                "metal_alu",
                28,
                None,
                None,
            );
        }
        let off = rr.range(0.0, 90.0);
        let rr_: Option<f32> = Some(b.rnd());
        for q in 0..4 {
            let deg = off + q as f32 * 90.0;
            let a = deg.to_radians();
            let m = Mat4::tv([a.cos() * (r + 0.012), a.sin() * (r + 0.012), z + ch * 0.5])
                .mul(Mat4::r(deg, 2));
            b.boxm(
                [-0.03, -0.012, -ch * 0.42],
                [0.03, 0.02, ch * 0.42],
                body_mat,
                0.0,
                Some(m),
                rr_,
                "",
            );
        }
    }
    lathe(
        b,
        &[
            (r, ztop - 0.12),
            (r + 0.03, ztop - 0.12),
            (r + 0.03, ztop),
            (r + 0.09, ztop),
            (r + 0.09, ztop + 0.02),
        ],
        body_mat,
        36,
        None,
        None,
        true,
    );
    // cone roof (metal panels with ribs)
    let zr = ztop + 0.03;
    let rr0 = r + 0.1;
    let rz = r * 0.56;
    lathe(
        b,
        &[
            (r - 0.02, zr - 0.05),
            (rr0 - 0.02, zr - 0.05),
            (rr0, zr - 0.05),
            (rr0, zr + 0.012),
        ],
        roof_mat,
        36,
        None,
        None,
        true,
    );
    lathe(
        b,
        &[
            (rr0 + 0.015, zr + 0.005),
            (rr0 * 0.5, zr + rz * 0.5 + 0.012),
            (0.0, zr + rz + 0.012),
        ],
        roof_mat,
        32,
        None,
        None,
        true,
    );
    let ll = (rz * rz + rr0 * rr0).sqrt();
    let nrm = [rz / ll, rr0 / ll];
    let on = |a_deg: f32, t: f32, off: f32| -> V3 {
        let rad = rr0 * (1.0 - t) + nrm[0] * off;
        let aa = a_deg.to_radians();
        [aa.cos() * rad, aa.sin() * rad, zr + rz * t + nrm[1] * off]
    };
    for k in 0..18 {
        let a = k as f32 * 20.0;
        b.beam(
            on(a, 0.0, 0.02),
            on(a, 0.97, 0.02),
            0.018,
            0.045,
            roof_mat,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let zt = zr + rz;
    let cap = 0.24f32;
    lathe(
        b,
        &[
            (cap * 1.5, zt - rz * 0.17),
            (cap * 1.5, zt - rz * 0.04),
            (cap * 1.1, zt),
        ],
        "metal_galv",
        14,
        None,
        None,
        true,
    );
    lathe(
        b,
        &[
            (cap * 0.1, zt + 0.13),
            (cap * 1.75, zt + 0.13),
            (cap * 1.8, zt + 0.15),
            (cap * 0.3, zt + 0.15 + cap * 0.8),
            (0.0, zt + 0.15 + cap * 0.85),
        ],
        "metal_galv",
        14,
        None,
        None,
        true,
    );
    // ladder with cage, shell manhole with davit pipe
    let ls_deg = 200.0 + rr.range(-20.0, 20.0);
    let a = ls_deg.to_radians();
    let rad = r + 0.24;
    let lp = |z: f32| -> V3 { [a.cos() * rad, a.sin() * rad, z] };
    ladder(
        b,
        lp(0.05),
        lp(ztop + 0.1),
        [a.cos(), a.sin(), 0.0],
        "metal_galv",
        0.44,
        true,
        0.7,
    );
    let am = (ls_deg + 60.0).to_radians();
    let mc = [am.cos() * r, am.sin() * r, zb + 1.05];
    let (mf, _) = frame(mc, add(mc, [am.cos(), am.sin(), 0.0]), [0.0, 0.0, 1.0]);
    lathe(
        b,
        &[
            (0.36, 0.0),
            (0.36, 0.16),
            (0.46, 0.16),
            (0.46, 0.2),
            (0.0, 0.2),
        ],
        body_mat,
        18,
        Some(mf),
        None,
        true,
    );
    // pipes: insulated riser + overflow + feed
    b.cyl(
        [0.0, 0.0, 0.0],
        [0.0, 0.0, zb + 0.05],
        0.2,
        "kit_insul",
        12,
        None,
        true,
        None,
        true,
    );
    b.ring(
        [0.0, 0.0, 0.26],
        0.34,
        0.14,
        0.05,
        "metal_dark",
        14,
        None,
        None,
    );
    let pv = |ang: f32, rad: f32, z: f32| -> V3 { [ang.cos() * rad, ang.sin() * rad, z] };
    let aov = (ls_deg + 95.0).to_radians();
    let rp = r + 0.14;
    b.tube(
        &[
            pv(aov, r - 0.05, zb + h * 0.9),
            pv(aov, rp, zb + h * 0.9),
            pv(aov, rp, 0.32),
            pv(aov, rp + 0.35, 0.16),
        ],
        0.06,
        "metal_galv",
        8,
        Some(0.16),
        true,
        None,
    );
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
        b.ibeam(
            [px, -y - 0.12, zs * 0.5 + 0.03],
            [px, y + 0.12, zs * 0.5 + 0.03],
            0.14,
            zs - 0.06,
            "metal_dark",
            0.014,
            [0.0, 0.0, 1.0],
            rk,
        );
        for yy in [-y + 0.2, -y * 0.3, y * 0.3, y - 0.2] {
            b.boxm(
                [px - 0.16, yy - 0.13, 0.0],
                [px + 0.16, yy + 0.13, 0.06],
                "rubber_black",
                0.01,
                None,
                None,
                "",
            );
        }
    }
    // collection basin with rolled flanges
    b.boxm(
        [-x - 0.06, -y - 0.06, zs],
        [x + 0.06, y + 0.06, zb],
        mat_case,
        0.02,
        None,
        None,
        "",
    );
    for z in [zs + 0.02, zb - 0.085] {
        b.boxm(
            [-x - 0.1, -y - 0.1, z],
            [x + 0.1, y + 0.1, z + 0.05],
            mat_trim,
            0.012,
            None,
            None,
            "",
        );
    }
    // dark core (seen through the louvres) + corner posts
    b.boxx(
        [-x + 0.14, -y + 0.14, zb],
        [x - 0.14, y - 0.14, h - 0.06],
        dark,
    );
    let cp = 0.13f32;
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            let px = sx * (x - cp * 0.5);
            let py = sy * (y - cp * 0.5);
            b.boxm(
                [px - cp * 0.5, py - cp * 0.5, zb],
                [px + cp * 0.5, py + cp * 0.5, h],
                mat_trim,
                0.0,
                None,
                None,
                "",
            );
        }
    }
    let lo = [-x, -y, zb];
    let hi = [x, y, h - 0.02];
    // louvred air intakes on the ±Y faces: slats, mullions, header panels, sills
    for s in ['y', 'Y'] {
        let (f, lu, lv) = bf_face(lo, hi, s);
        let n = (((lu - 2.0 * cp) / 1.15).round() as usize).max(2);
        let tp = 0.34f32.min(lv * 0.14);
        b.boxm(
            [cp, lv - tp, -0.14],
            [lu - cp, lv, -0.005],
            mat_case,
            0.0,
            Some(f),
            None,
            "",
        );
        let us: Vec<f32> = (0..=n)
            .map(|i| cp + (lu - 2.0 * cp) * i as f32 / n as f32)
            .collect();
        for i in 0..n {
            let (a, bb) = (us[i], us[i + 1]);
            let nv = if lv > 2.6 { 2 } else { 1 };
            let hh = (lv - tp - 0.05) / nv as f32;
            for j in 0..nv {
                let c0 = 0.05 + j as f32 * hh;
                let c1 = c0 + hh;
                let nslat = (((c1 - c0 - 0.05) / 0.19) as usize).max(4);
                let fm = f.mul(Mat4::t(a + 0.03, c0 + 0.02, -0.03));
                louvre(
                    b,
                    fm,
                    bb - a - 0.06,
                    c1 - c0 - 0.05,
                    nslat,
                    "metal_louvre_dark",
                    0.15,
                    0.012,
                    42.0,
                    Some(dark),
                    0.2,
                );
                b.boxm(
                    [a, c1 - 0.035, -0.09],
                    [bb, c1 + 0.025, 0.012],
                    mat_trim,
                    0.0,
                    Some(f),
                    None,
                    "",
                );
            }
        }
        for &u in &us {
            b.boxm(
                [u - 0.035, 0.0, -0.12],
                [u + 0.035, lv - 0.02, 0.025],
                mat_trim,
                0.0,
                Some(f),
                None,
                "",
            );
        }
    }
    // ribbed casing on the ±X faces: panel sheets, pressed ribs, trims, service door, placard
    for s in ['x', 'X'] {
        let (f, lu, lv) = bf_face(lo, hi, s);
        let n = (((lu - 2.0 * cp) / 1.15).round() as usize).max(2);
        let us: Vec<f32> = (0..=n)
            .map(|i| cp + (lu - 2.0 * cp) * i as f32 / n as f32)
            .collect();
        for i in 0..n {
            let (a, bb) = (us[i] + 0.016, us[i + 1] - 0.016);
            for j in 0..2 {
                let (v0, v1) = if j == 0 {
                    (0.02, lv * 0.5 - 0.016)
                } else {
                    (lv * 0.5 + 0.016, lv - 0.02)
                };
                b.boxm(
                    [a, v0, -0.07],
                    [bb, v1, -0.012],
                    mat_case,
                    0.008,
                    Some(f),
                    None,
                    "",
                );
            }
        }
        for i in 0..n {
            let (a, bb) = (us[i], us[i + 1]);
            let m = (((bb - a) / 0.36) as usize).max(2);
            for k in 0..m {
                let u = a + (bb - a) * (k as f32 + 0.5) / m as f32;
                b.boxm(
                    [u - 0.028, 0.1, -0.02],
                    [u + 0.028, lv - 0.12, 0.016],
                    mat_case,
                    0.0,
                    Some(f),
                    None,
                    "",
                );
            }
        }
        for &u in &us[1..us.len() - 1] {
            b.boxm(
                [u - 0.04, 0.0, -0.03],
                [u + 0.04, lv, 0.03],
                mat_trim,
                0.0,
                Some(f),
                None,
                "",
            );
        }
        if s == 'X' {
            let u = us[1] + 0.2;
            let dw = 0.72f32.min(us[2] - us[1] - 0.4);
            frame_rect(
                b,
                f.mul(Mat4::t(u - 0.05, 0.07, 0.0)),
                dw + 0.1,
                1.65,
                0.05,
                mat_trim,
                0.03,
                0.006,
                0.03,
            );
            b.boxm(
                [u, 0.12, -0.02],
                [u + dw, 1.6, 0.026],
                mat_case,
                0.008,
                Some(f),
                None,
                "",
            );
            louvre(
                b,
                f.mul(Mat4::t(u + dw * 0.2, 1.0, 0.03)),
                dw * 0.6,
                0.42,
                5,
                "metal_louvre_dark",
                0.05,
                0.006,
                40.0,
                Some(dark),
                0.004,
            );
            b.boxm(
                [u + dw - 0.05, 0.8, 0.026],
                [u + dw - 0.02, 1.15, 0.065],
                "metal_dark",
                0.0,
                Some(f),
                None,
                "",
            );
            b.boxm(
                [us[2] + 0.25, lv * 0.62, 0.018],
                [us[2] + 0.59, lv * 0.62 + 0.2, 0.026],
                "plastic_white",
                0.0,
                Some(f),
                None,
                "",
            );
        }
    }
    // deck slab with seam strips + edge trim
    let zd = h + 0.03;
    b.boxm(
        [-x - 0.03, -y - 0.03, h - 0.07],
        [x + 0.03, y + 0.03, zd],
        mat_case,
        0.016,
        None,
        None,
        "",
    );
    for s in ['x', 'X', 'y', 'Y'] {
        let (f, lu, lv) = bf_face(
            [-x - 0.05, -y - 0.05, h - 0.14],
            [x + 0.05, y + 0.05, h + 0.05],
            s,
        );
        b.boxm(
            [0.0, 0.0, -0.006],
            [lu, lv, 0.012],
            mat_trim,
            0.0,
            Some(f),
            None,
            "",
        );
    }
    for k in 1..4 {
        let yy = -y + d * k as f32 / 4.0;
        b.boxm(
            [-x, yy - 0.02, zd],
            [x, yy + 0.02, zd + 0.035],
            mat_case,
            0.0,
            None,
            None,
            "",
        );
    }
    // fan (single by default; fan_r = min(w*.31, d*.31, 2.0); placed on the free deck strip when d >= 1.3 w)
    let fr = (w * 0.31).min(d * 0.31).min(2.0);
    let cy = if d < w * 1.3 { 0.0 } else { y - fr * 1.25 };
    add_fan(
        b,
        rr,
        [0.0, cy, zd],
        fr,
        0.24 * fr + 0.24,
        8,
        0.29,
        mat_trim,
        "metal_alu",
        false,
    );
    // distribution basins on the free deck strip + hot-water header pipe
    let free0 = -y;
    let free1 = cy - fr - 0.2;
    if free1 - free0 > 0.9 {
        let len = free1 - free0 - 0.3;
        for sx in [-1.0f32, 1.0] {
            let (a, bb) = if sx < 0.0 {
                (-(x - 0.55), -0.15)
            } else {
                (0.15, x - 0.55)
            };
            b.boxm(
                [a, free0 + 0.2, zd],
                [bb, free0 + 0.2 + len, zd + 0.22],
                mat_case,
                0.02,
                None,
                None,
                "",
            );
            let k = ((len / 0.8) as usize).max(2);
            for i in 0..k {
                let y0 = free0 + 0.2 + len * i as f32 / k as f32;
                b.boxm(
                    [a - 0.03, y0 + 0.012, zd + 0.22],
                    [bb + 0.03, y0 + len / k as f32 - 0.012, zd + 0.25],
                    mat_case,
                    0.008,
                    None,
                    None,
                    "",
                );
            }
        }
        let hy = free0 + 0.2 + len * 0.5;
        let pr = 0.11f32;
        let zh = h + 0.62;
        b.tube(
            &[
                [x + 0.42, hy, 0.3],
                [x + 0.42, hy, zh],
                [-x * 0.45, hy, zh],
                [-x * 0.45, hy, h + 0.2],
            ],
            pr,
            mat_trim,
            10,
            Some(0.28),
            true,
            None,
        );
        b.cyl(
            [x * 0.45, hy, zh],
            [x * 0.45, hy, h + 0.2],
            pr,
            mat_trim,
            10,
            None,
            true,
            None,
            true,
        );
        b.ring(
            [x + 0.42, hy, h * 0.45],
            pr + 0.07,
            pr + 0.015,
            0.04,
            mat_trim,
            10,
            None,
            None,
        );
    }
    // control box + conduit on +X face
    {
        let (f, _lu, lv) = bf_face(lo, hi, 'X');
        b.boxm(
            [lv * 0.5 - 0.25, lv * 0.4, 0.03],
            [lv * 0.5 + 0.25, lv * 0.4 + 0.7, 0.22],
            "metal_grey",
            0.012,
            Some(f),
            None,
            "",
        );
        let p0 = f.point([lv * 0.5, lv * 0.4, 0.12]);
        let p1 = f.point([lv * 0.5, 0.06, 0.12]);
        b.tube(
            &[p0, p1, [p1[0], p1[1], 0.1]],
            0.02,
            "metal_dark",
            6,
            Some(0.08),
            true,
            None,
        );
    }
    // guard rail round the deck (top + mid tube rails with rounded corners, posts, feet)
    let (rx, ry, rz) = (x - 0.02, y - 0.02, h + 0.04);
    for (dz, rr_, bend, caps) in [
        (0.0f32, 0.025f32, 0.09f32, false),
        (0.55f32, 0.02f32, 0.04f32, false),
    ] {
        let pts = [
            [-rx, -ry, rz + dz],
            [rx, -ry, rz + dz],
            [rx, ry, rz + dz],
            [-rx, ry, rz + dz],
            [-rx, -ry, rz + dz],
        ];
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
        b.cyl(
            [p[0], p[1], rz],
            [p[0], p[1], rz + 1.1],
            0.023,
            mat_trim,
            6,
            None,
            false,
            None,
            true,
        );
        b.boxm(
            [p[0] - 0.07, p[1] - 0.07, rz + 0.005],
            [p[0] + 0.07, p[1] + 0.07, rz + 0.02],
            mat_trim,
            0.0,
            None,
            None,
            "",
        );
    }
    // ladder with cage on -X side
    ladder(
        b,
        [-x - 0.3, y * 0.45, 0.0],
        [-x - 0.3, y * 0.45, h + 0.08],
        [-1.0, 0.0, 0.0],
        mat_trim,
        0.44,
        true,
        0.0,
    );
    // basin fittings: overflow / drain pipes on +X
    for (yy, q, mat) in [
        (y * 0.3, 0.035f32, "metal_dark"),
        (y * 0.15, 0.05f32, mat_trim),
    ] {
        b.tube(
            &[
                [x + 0.02, yy, zs + 0.2],
                [x + 0.34, yy, zs + 0.2],
                [x + 0.34, yy, 0.0],
            ],
            q,
            mat,
            6,
            Some(0.08),
            true,
            None,
        );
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
    b.boxm(
        [-x - 0.25, -y - 0.25, 0.0],
        [x + 0.25, y + 0.25, 0.05],
        "roof_membrane_grey",
        0.015,
        None,
        None,
        "",
    );
    b.boxm(
        [-x + 0.05, -y + 0.05, 0.02],
        [x - 0.05, y - 0.05, zc],
        "metal_galv_dirty",
        0.01,
        None,
        None,
        "",
    );
    b.boxm(
        [-x - 0.03, -y - 0.03, zc],
        [x + 0.03, y + 0.03, zc + 0.13],
        mat_trim,
        0.012,
        None,
        None,
        "",
    );
    for yy in [-0.5f32, 0.5] {
        for s in [-1.0f32, 1.0] {
            b.boxx(
                [s * (x + 0.034) - 0.004, yy - 0.13, zc + 0.03],
                [s * (x + 0.034) + 0.004, yy + 0.13, zc + 0.1],
                dark,
            );
        }
    }
    let z0 = zc + 0.13;
    let yc = y - d * 42.0 / 100.0;
    b.boxx(
        [-x + 0.05, -y + 0.05, z0],
        [x - 0.05, y - 0.05, h - 0.06],
        dark,
    );
    let lo = [-x, -y, z0];
    let hi = [x, y, h];
    // long sides: louvred condenser zone + panelled zone
    for s in ['x', 'X'] {
        let (f, lu, lv) = bf_face(lo, hi, s);
        let (a, bb) = if s == 'x' {
            (0.0, d * 0.42)
        } else {
            (d * 0.58, d)
        };
        let nslat = (((lv - 0.22) / 0.1) as usize).max(6);
        louvre(
            b,
            f.mul(Mat4::t(a + 0.07, 0.0, -0.015)),
            bb - a - 0.14,
            lv - 0.05,
            nslat,
            "metal_louvre_dark",
            0.05,
            0.006,
            32.0,
            Some(dark),
            0.04,
        );
        frame_rect(
            b,
            f.mul(Mat4::t(a, 0.0, 0.0)),
            bb - a,
            lv,
            0.07,
            mat_case,
            0.05,
            0.012,
            0.05,
        );
        let (c0, c1) = if s == 'x' { (bb, lu) } else { (0.0, a) };
        b.boxm(
            [c0, 0.0, -0.06],
            [c1, lv, -0.01],
            mat_case,
            0.0,
            Some(f),
            None,
            "",
        );
        let m = (((c1 - c0) / 0.85).round() as usize).max(2);
        let pw = (c1 - c0) / m as f32;
        for k in 0..m {
            let p0 = c0 + k as f32 * pw + 0.016;
            let p1 = c0 + (k as f32 + 1.0) * pw - 0.016;
            b.boxm(
                [p0, 0.02, -0.03],
                [p1, lv - 0.02, 0.035],
                mat_case,
                0.008,
                Some(f),
                None,
                "",
            );
            let uh = c0 + (k as f32 + 0.88) * pw;
            b.boxm(
                [uh - 0.012, lv * 0.5 - 0.09, 0.035],
                [uh + 0.012, lv * 0.5 + 0.09, 0.075],
                "metal_dark",
                0.0,
                Some(f),
                None,
                "",
            );
        }
        b.boxm(
            [c0 + 0.12, lv * 0.65, 0.04],
            [c0 + 0.32, lv * 0.65 + 0.14, 0.047],
            "paint_yellow",
            0.0,
            Some(f),
            None,
            "",
        );
    }
    // short sides: two panels each
    for s in ['y', 'Y'] {
        let (f, lu, lv) = bf_face(lo, hi, s);
        b.boxm(
            [0.0, 0.0, -0.06],
            [lu, lv, -0.01],
            mat_case,
            0.0,
            Some(f),
            None,
            "",
        );
        for k in 0..2 {
            let p0 = k as f32 * lu * 0.5 + 0.016;
            let p1 = (k as f32 + 1.0) * lu * 0.5 - 0.016;
            b.boxm(
                [p0, 0.02, -0.03],
                [p1, lv - 0.02, 0.035],
                mat_case,
                0.008,
                Some(f),
                None,
                "",
            );
        }
        // top and bottom flashing trims
        b.boxm(
            [0.0, lv - 0.06, -0.02],
            [lu, lv + 0.02, 0.04],
            mat_trim,
            0.008,
            Some(f),
            None,
            "",
        );
        b.boxm(
            [0.0, -0.02, -0.02],
            [lu, 0.06, 0.04],
            mat_trim,
            0.008,
            Some(f),
            None,
            "",
        );
    }
    // roof panels + standing seams + fans
    b.boxm(
        [-x - 0.02, -y - 0.02, h - 0.03],
        [x + 0.02, y + 0.02, h],
        mat_case,
        0.012,
        None,
        None,
        "",
    );
    for k in 0..=4 {
        let yy = -y + d * k as f32 / 4.0;
        b.boxm(
            [-x - 0.025, yy - 0.02, h],
            [x + 0.025, yy + 0.02, h + 0.045],
            mat_case,
            0.008,
            None,
            None,
            "",
        );
    }
    let fr = (w * 0.38).min((y - yc) / fans as f32 * 0.42);
    for k in 0..fans {
        let fy = yc + (y - yc) * (k as f32 + 0.5) / fans as f32;
        add_fan(
            b,
            rr,
            [0.0, fy, h + 0.006],
            fr,
            0.16,
            5,
            0.55,
            mat_trim,
            "metal_alu",
            true,
        );
    }
    // fresh-air hood on the -Y end: side plates, sloped louvred face, fresh-air intake
    let hd = 0.62f32;
    let zt = h - 0.08;
    let zb = h * 0.45;
    for s in [-1.0f32, 1.0] {
        let px = s * (x - 0.12);
        let p = [
            [px, -y, zb],
            [px, -y, zt],
            [px, -y - hd, zt - 0.28],
            [px, -y - hd, zb + 0.1],
        ];
        plate2(b, p, [s, 0.0, 0.0], 0.03, mat_case);
    }
    let (hf, hlu, hlv) = face_mat(
        [-x + 0.12, -y - hd, zt - 0.28],
        [2.0 * (x - 0.12), 0.0, 0.0],
        [0.0, hd, 0.28],
    );
    let hn = m_col(hf, 2);
    let hp = [
        hf.point([0.0, 0.0, 0.0]),
        hf.point([hlu, 0.0, 0.0]),
        hf.point([hlu, hlv, 0.0]),
        hf.point([0.0, hlv, 0.0]),
    ];
    plate2(b, hp, hn, 0.02, mat_case);
    b.boxm(
        [-x + 0.12, -y - hd - 0.01, zt - 0.44],
        [x - 0.12, -y - hd + 0.01, zt - 0.28],
        mat_case,
        0.0,
        None,
        None,
        "",
    );
    louvre(
        b,
        hf.mul(Mat4::t(0.05, 0.05, 0.014)),
        hlu - 0.1,
        hlv - 0.09,
        6,
        "metal_galv_dirty",
        0.06,
        0.008,
        40.0,
        Some(dark),
        0.02,
    );
    // open intake below the hood (front face between the plates): slats over a dark opening
    let (ff, flu, flv) = face_mat(
        [-x + 0.14, -y - hd + 0.04, zb + 0.16],
        [2.0 * (x - 0.14), 0.0, 0.0],
        [0.0, 0.0, zt - 0.66 - zb - 0.16],
    );
    louvre(
        b,
        ff,
        flu,
        flv,
        7,
        "metal_galv_dirty",
        0.07,
        0.008,
        40.0,
        Some(dark),
        0.05,
    );
    // gas line (yellow) + valve, condensate line (white), disconnect box
    b.tube(
        &[
            [x + 0.02, -y * 0.2, z0 + 0.3],
            [x + 0.22, -y * 0.2, z0 + 0.3],
            [x + 0.22, -y * 0.2, 0.08],
            [x + 0.22, y + 0.5, 0.08],
        ],
        0.03,
        "paint_yellow",
        8,
        Some(0.12),
        true,
        None,
    );
    b.cyl(
        [x + 0.22, -y * 0.2, z0 + 0.05],
        [x + 0.22, -y * 0.2, z0 + 0.17],
        0.028,
        "paint_red",
        8,
        None,
        true,
        None,
        true,
    );
    b.tube(
        &[
            [x + 0.02, y * 0.1, z0 + 0.1],
            [x + 0.12, y * 0.1, z0 + 0.1],
            [x + 0.12, y * 0.1, zc * 0.5],
            [x + 0.6, y * 0.1, 0.06],
        ],
        0.022,
        "plastic_white",
        8,
        Some(0.08),
        true,
        None,
    );
    let (fx, lux, lvx) = bf_face(lo, hi, 'x');
    b.boxm(
        [lux * 0.46, lvx * 0.35, 0.0],
        [lux * 0.46 + 0.3, lvx * 0.35 + 0.42, 0.16],
        "metal_grey",
        0.012,
        Some(fx),
        None,
        "",
    );
    for sx in [-1.0f32, 1.0] {
        for yy in [-y * 0.85, y * 0.85] {
            b.cyl(
                [sx * (x + 0.03), yy, zc + 0.07],
                [sx * (x + 0.09), yy, zc + 0.07],
                0.035,
                "metal_dark",
                6,
                None,
                true,
                None,
                true,
            );
        }
    }
}

fn prop_vent_mushroom(b: &mut Builder, rr: &mut Rng) {
    let r = rr.range(0.30, 0.42);
    let h = rr.range(0.62, 0.82);
    let mat = "metal_galv";
    b.boxm(
        [-r, -r, 0.0],
        [r, r, 0.24],
        "metal_galv_dirty",
        0.015,
        None,
        None,
        "",
    );
    b.boxm(
        [-r * 1.5, -r * 1.5, 0.0],
        [r * 1.5, r * 1.5, 0.04],
        "roof_tar",
        0.01,
        None,
        None,
        "",
    );
    lathe(
        b,
        &[(r * 0.75, 0.22), (r * 0.62, 0.32), (r * 0.62, h * 0.7)],
        mat,
        18,
        None,
        None,
        true,
    );
    for k in 0..6 {
        let a = (k as f32 * 60.0).to_radians();
        b.cyl(
            [a.cos() * r * 0.66, a.sin() * r * 0.66, h * 0.5],
            [a.cos() * r * 0.9, a.sin() * r * 0.9, h * 0.74],
            0.01,
            mat,
            5,
            None,
            false,
            None,
            true,
        );
    }
    lathe(
        b,
        &[
            (0.0, h * 0.62),
            (r * 1.22, h * 0.60),
            (r * 1.28, h * 0.60),
            (r * 1.3, h * 0.68),
            (r * 1.1, h * 0.83),
            (r * 0.65, h * 0.95),
            (0.0, h),
        ],
        mat,
        22,
        None,
        None,
        true,
    );
    b.ring(
        [0.0, 0.0, h * 0.62 - 0.02],
        r * 1.305,
        r * 1.27,
        0.045,
        mat,
        22,
        None,
        None,
    );
    for k in 0..6 {
        let a = (k as f32 * 60.0).to_radians();
        b.cbox(
            [a.cos() * r * 0.8, a.sin() * r * 0.8, h * 0.9],
            [0.03, 0.03, 0.03],
            "metal_dark",
            0.0,
            0.0,
            None,
            "",
        );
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
        glazed(
            b,
            [c[k], c[(k + 1) % 4], t[(k + 1) % 4], t[k]],
            2,
            2,
            mat_bar,
            0.045,
            rr,
        );
    }
    lathe(
        b,
        &[(0.09, 0.0), (0.09, 0.03), (0.0, 0.06)],
        mat_bar,
        10,
        Some(Mat4::t(0.0, 0.0, h)),
        None,
        true,
    );
}

fn prop_skylight_ridge(b: &mut Builder, rr: &mut Rng) {
    let (w, d, h) = (2.2f32, 4.5f32, 0.95f32);
    let mb = "metal_galv_dirty";
    curb(b, w, d, 0.35, mb);
    let (x, y, z) = (w * 0.5, d * 0.5, 0.37f32);
    let nv = ((d / 0.6) as usize).max(3);
    glazed(
        b,
        [[x, -y, z], [x, y, z], [0.0, y, h], [0.0, -y, h]],
        nv,
        2,
        mb,
        0.05,
        rr,
    );
    glazed(
        b,
        [[-x, y, z], [-x, -y, z], [0.0, -y, h], [0.0, y, h]],
        nv,
        2,
        mb,
        0.05,
        rr,
    );
    for s in [-1.0f32, 1.0] {
        let v = [[-x, s * y, z], [x, s * y, z], [0.0, s * y, h]];
        let f: Vec<u32> = if s < 0.0 {
            vec![0, 1, 2]
        } else {
            vec![2, 1, 0]
        };
        b.add(v.to_vec(), vec![f], "glass_skylight", None, None, false);
        let off = [0.0, s * 0.015, 0.0];
        for (p, q) in [
            (v[0], v[2]),
            (v[1], v[2]),
            (v[0], v[1]),
            ([0.0, s * y, z], v[2]),
        ] {
            b.beam(
                add(p, off),
                add(q, off),
                0.06,
                0.05,
                mb,
                [0.0, s, 0.0],
                0.0,
                None,
            );
        }
    }
    b.cyl(
        [0.0, -y - 0.04, h + 0.02],
        [0.0, y + 0.04, h + 0.02],
        0.05,
        mb,
        8,
        None,
        true,
        None,
        true,
    );
    for yy in [-y * 0.6, y * 0.6] {
        lathe(
            b,
            &[
                (0.07, 0.0),
                (0.07, 0.14),
                (0.14, 0.14),
                (0.14, 0.17),
                (0.0, 0.24),
            ],
            mb,
            10,
            Some(Mat4::t(0.0, yy, h + 0.03)),
            None,
            true,
        );
    }
}

fn prop_hatch(b: &mut Builder, _rr: &mut Rng) {
    let (w, d) = (1.0f32, 1.2f32);
    let mat = "metal_galv_dirty";
    curb(b, w, d, 0.32, mat);
    let m = Mat4::t(0.0, 0.0, 0.33);
    let rl: Option<f32> = Some(b.rnd());
    b.boxm(
        [-w * 0.5 - 0.05, -d * 0.5 - 0.05, 0.0],
        [w * 0.5 + 0.05, d * 0.5 + 0.05, 0.07],
        mat,
        0.02,
        Some(m),
        rl,
        "",
    );
    for x in [-w * 0.2, w * 0.2] {
        b.boxm(
            [x - 0.02, -d * 0.5, 0.07],
            [x + 0.02, d * 0.5, 0.09],
            mat,
            0.006,
            Some(m),
            rl,
            "",
        );
        b.cyl(
            [x - 0.08, d * 0.5 + 0.05, 0.35],
            [x + 0.08, d * 0.5 + 0.05, 0.35],
            0.02,
            "metal_dark",
            6,
            None,
            true,
            None,
            true,
        );
    }
    handle(
        b,
        m.mul(Mat4::t(0.0, 0.0, 0.07)),
        0.0,
        -d * 0.38,
        0.2,
        "metal_dark",
        false,
    );
    for s in [-1.0f32, 1.0] {
        b.cyl(
            [s * w * 0.3, -d * 0.5 - 0.2, 0.0],
            [s * w * 0.3, -d * 0.5 - 0.2, 0.95],
            0.02,
            "paint_yellow",
            6,
            None,
            true,
            None,
            true,
        );
    }
}

fn prop_vent_goose(b: &mut Builder, rr: &mut Rng) {
    let r = rr.range(0.14, 0.18);
    let h = rr.range(0.85, 1.1);
    let mat = "metal_galv";
    lathe(
        b,
        &[
            (r * 2.6, 0.0),
            (r * 2.6, 0.02),
            (r * 1.15, 0.1),
            (r * 1.15, 0.16),
            (r, 0.16),
        ],
        "metal_galv_dirty",
        10,
        None,
        None,
        true,
    );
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
    lathe(
        b,
        &[(r, -0.02), (r * 1.12, -0.02), (r * 1.12, 0.03), (r, 0.03)],
        mat,
        12,
        Some(fm),
        None,
        true,
    );
}

fn prop_condenser(b: &mut Builder, rr: &mut Rng) {
    let w = 0.95f32;
    let h = 1.0f32;
    let mat_case = "metal_white";
    let x = w * 0.5;
    b.boxm(
        [-x - 0.12, -x - 0.12, 0.0],
        [x + 0.12, x + 0.12, 0.09],
        "concrete_dirty",
        0.02,
        None,
        None,
        "",
    );
    b.boxm(
        [-x, -x, 0.09],
        [x, x, 0.18],
        mat_case,
        0.015,
        None,
        None,
        "",
    );
    b.boxx(
        [-x + 0.07, -x + 0.07, 0.18],
        [x - 0.07, x - 0.07, h - 0.1],
        "interior_dark",
    );
    let lo = [-x, -x, 0.18];
    let hi = [x, x, h - 0.12];
    for s in ['x', 'X', 'y', 'Y'] {
        let (f, _, _) = bf_face(lo, hi, s);
        louvre(
            b,
            f.mul(Mat4::t(0.06, 0.0, -0.01)),
            w - 0.12,
            h - 0.3,
            (((h - 0.3) / 0.1) as usize).max(5),
            mat_case,
            0.035,
            0.006,
            38.0,
            None,
            0.0,
        );
    }
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            b.cbox(
                [sx * (x - 0.04), sy * (x - 0.04), h * 0.5 + 0.03],
                [0.09, 0.09, h - 0.24],
                mat_case,
                0.02,
                0.0,
                None,
                "",
            );
        }
    }
    b.boxm(
        [-x - 0.01, -x - 0.01, h - 0.13],
        [x + 0.01, x + 0.01, h],
        mat_case,
        0.025,
        None,
        None,
        "",
    );
    add_fan(
        b,
        rr,
        [0.0, 0.0, h - 0.012],
        x * 0.8,
        0.07,
        4,
        0.62,
        "metal_dark",
        "metal_grey",
        true,
    );
    b.tube(
        &[
            [x, 0.1, 0.3],
            [x + 0.16, 0.1, 0.3],
            [x + 0.16, 0.1, 0.05],
            [x + 0.16, 1.1, 0.05],
        ],
        0.03,
        "rubber_black",
        8,
        Some(0.1),
        true,
        None,
    );
    b.tube(
        &[
            [x, 0.22, 0.26],
            [x + 0.1, 0.22, 0.26],
            [x + 0.1, 0.22, 0.04],
            [x + 0.1, 1.1, 0.04],
        ],
        0.012,
        "metal_rust",
        6,
        Some(0.08),
        true,
        None,
    );
    b.boxm(
        [x, -0.2, 0.4],
        [x + 0.07, 0.04, 0.72],
        "metal_grey",
        0.01,
        None,
        None,
        "",
    );
}

fn prop_stack(b: &mut Builder, rr: &mut Rng) {
    let r = rr.range(0.38, 0.46);
    let h = rr.range(2.3, 2.9);
    let n = 3usize;
    let mat = "metal_galv";
    let gap = r * 2.75;
    let l = gap * (n - 1) as f32 + r * 3.2;
    b.boxm(
        [-l * 0.5, -r * 1.5, 0.0],
        [l * 0.5, r * 1.5, 0.28],
        "concrete_dirty",
        0.025,
        None,
        None,
        "",
    );
    b.boxm(
        [-l * 0.5 - 0.05, -r * 1.5 - 0.05, 0.24],
        [l * 0.5 + 0.05, r * 1.5 + 0.05, 0.3],
        "metal_galv_dirty",
        0.01,
        None,
        None,
        "",
    );
    for k in 0..n {
        let x = (k as f32 - (n - 1) as f32 * 0.5) * gap;
        let hh = h * rr.range(0.96, 1.04);
        let m = Some(Mat4::t(x, 0.0, 0.3));
        let rn: Option<f32> = Some(b.rnd());
        lathe(
            b,
            &[
                (r * 1.35, 0.0),
                (r * 1.35, 0.03),
                (r * 1.08, 0.12),
                (r, 0.12),
            ],
            mat,
            18,
            m,
            rn,
            true,
        );
        let nc = ((hh / 0.9) as usize).max(2);
        let zb = 0.12f32;
        for q in 0..nc {
            let z0 = zb + (hh - zb) * q as f32 / nc as f32;
            let z1 = zb + (hh - zb) * (q + 1) as f32 / nc as f32;
            lathe(b, &[(r, z0), (r, z1)], mat, 18, m, rn, true);
            lathe(
                b,
                &[
                    (r, z1 - 0.03),
                    (r + 0.03, z1 - 0.03),
                    (r + 0.03, z1 + 0.03),
                    (r, z1 + 0.03),
                ],
                mat,
                18,
                m,
                rn,
                false,
            );
        }
        let zt = hh;
        lathe(
            b,
            &[
                (r + 0.03, zt - 0.02),
                (r + 0.07, zt - 0.02),
                (r + 0.07, zt + 0.02),
                (r - 0.03, zt + 0.02),
                (r - 0.05, zt - 0.5),
            ],
            mat,
            18,
            m,
            rn,
            true,
        );
        lathe(
            b,
            &[(r - 0.04, zt - 0.45), (0.0, zt - 0.45)],
            "interior_dark",
            14,
            m,
            rn,
            false,
        );
        lathe(
            b,
            &[
                (0.0, zt + r * 0.62),
                (r * 1.32, zt + r * 0.62),
                (r * 1.35, zt + r * 0.64),
                (r * 1.3, zt + r * 0.72),
                (r * 0.5, zt + r * 1.0),
                (0.0, zt + r * 1.08),
            ],
            mat,
            18,
            m,
            rn,
            true,
        );
        for a in 0..4 {
            let aa = (a as f32 * 90.0 + 45.0).to_radians();
            b.cyl(
                [
                    x + aa.cos() * r * 0.98,
                    aa.sin() * r * 0.98,
                    0.3 + zt + r * 0.6,
                ],
                [
                    x + aa.cos() * r * 0.98,
                    aa.sin() * r * 0.98,
                    0.3 + zt + r * 0.86,
                ],
                0.012,
                mat,
                5,
                None,
                false,
                None,
                true,
            );
        }
    }
    for z in [h * 0.45, h * 0.82] {
        for s in [-1.0f32, 1.0] {
            b.beam(
                [-l * 0.5 + r * 0.6, s * (r + 0.06), z],
                [l * 0.5 - r * 0.6, s * (r + 0.06), z],
                0.06,
                0.06,
                "metal_rust",
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
    for s in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            b.beam(
                [s * (l * 0.5 - r * 0.7), sy * (r + 0.06), 0.28],
                [s * (l * 0.5 - r * 0.7), sy * (r + 0.06), h * 0.85],
                0.06,
                0.06,
                "metal_rust",
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        b.cyl(
            [s * (l * 0.5 - r * 0.7), r + 0.06, h * 0.8],
            [s * (l * 0.5 - r * 0.5), r + 1.2, 0.04],
            0.022,
            "metal_rust",
            6,
            None,
            true,
            None,
            true,
        );
    }
}

fn prop_bulkhead(b: &mut Builder, rr: &mut Rng) {
    let (w, d, h) = (3.2f32, 4.2f32, 2.9f32);
    let mat_wall = if rr.f32() < 0.65 {
        "brick_tan"
    } else {
        "brick_red"
    };
    let mat_cap = "limestone";
    let mat_roof = "roof_silver";
    let door_mat = "metal_grey";
    let (x, y) = (w * 0.5, d * 0.5);
    let (dw, dh) = (1.0f32, 2.1f32);
    let rw: Option<f32> = Some(b.rnd());
    // walls with the door opening on -Y
    b.boxm(
        [-x, -y, 0.0],
        [-dw * 0.5 - 0.08, y, h],
        mat_wall,
        0.0,
        None,
        rw,
        "",
    );
    b.boxm(
        [dw * 0.5 + 0.08, -y, 0.0],
        [x, y, h],
        mat_wall,
        0.0,
        None,
        rw,
        "",
    );
    b.boxm(
        [-dw * 0.5 - 0.08, -y, dh + 0.1],
        [dw * 0.5 + 0.08, y, h],
        mat_wall,
        0.0,
        None,
        rw,
        "",
    );
    b.boxm(
        [-dw * 0.5 - 0.08, -y + 0.5, 0.0],
        [dw * 0.5 + 0.08, y, dh + 0.1],
        mat_wall,
        0.0,
        None,
        rw,
        "",
    );
    b.boxm(
        [-dw * 0.5 - 0.2, -y - 0.03, dh + 0.1],
        [dw * 0.5 + 0.2, -y + 0.1, dh + 0.3],
        mat_cap,
        0.015,
        None,
        None,
        "",
    );
    b.boxm(
        [-dw * 0.5 - 0.15, -y - 0.18, 0.0],
        [dw * 0.5 + 0.15, -y + 0.2, 0.13],
        "concrete_dirty",
        0.02,
        None,
        None,
        "",
    );
    // door frame, leaf ajar, panels, handle, closer
    let (f, lu, lv) = face_mat(
        [-dw * 0.5 - 0.08, -y + 0.1, 0.13],
        [dw + 0.16, 0.0, 0.0],
        [0.0, 0.0, dh - 0.03],
    );
    frame_rect(b, f, lu, lv, 0.07, "metal_dark", 0.03, 0.006, 0.06);
    let aj = rr.range(0.0, 14.0);
    let g = f.mul(Mat4::t(0.08, 0.0, 0.0)).mul(Mat4::r(-aj, 1));
    b.boxm(
        [0.0, 0.0, -0.04],
        [dw, dh - 0.1, 0.012],
        door_mat,
        0.006,
        Some(g),
        None,
        "",
    );
    for vv in [0.35f32, 1.25] {
        frame_rect(
            b,
            g.mul(Mat4::t(0.14, vv, 0.012)),
            dw - 0.28,
            0.65,
            0.02,
            door_mat,
            0.008,
            0.002,
            0.0,
        );
    }
    handle(
        b,
        g.mul(Mat4::t(0.0, 0.0, 0.012)),
        dw - 0.12,
        1.0,
        0.16,
        "metal_dark",
        true,
    );
    b.boxm(
        [dw * 0.2, dh - 0.25, 0.012],
        [dw * 0.8, dh - 0.18, 0.07],
        "metal_dark",
        0.005,
        Some(g),
        None,
        "",
    );
    // roof slab
    b.boxm(
        [-x + 0.2, -y + 0.2, h],
        [x - 0.2, y - 0.2, h + 0.05],
        mat_roof,
        0.01,
        None,
        None,
        "",
    );
    // parapet + jointed coping
    for (a, bb) in [
        ([-x, -y], [x, -y]),
        ([x, -y], [x, y]),
        ([x, y], [-x, y]),
        ([-x, y], [-x, -y]),
    ] {
        let p0 = [a[0], a[1], h];
        let p1 = [bb[0], bb[1], h];
        let l = len(sub(p1, p0));
        let ang = (p1[1] - p0[1]).atan2(p1[0] - p0[0]).to_degrees();
        let m = Mat4::tv(p0).mul(Mat4::r(ang, 2));
        b.boxm(
            [0.0, 0.0, 0.0],
            [l, 0.2, 0.22],
            mat_wall,
            0.0,
            Some(m),
            rw,
            "",
        );
        let mm = ((l / 0.9) as usize).max(2);
        for k in 0..mm {
            let x0 = l * k as f32 / mm as f32 + if k == 0 { -0.05 } else { 0.004 };
            let x1 = l * (k + 1) as f32 / mm as f32 + if k + 1 == mm { 0.05 } else { 0.0 } - 0.004;
            b.boxm(
                [x0, -0.05, 0.22],
                [x1, 0.25, 0.31 + rr.range(-0.004, 0.006)],
                mat_cap,
                0.012,
                Some(m),
                None,
                "",
            );
        }
    }
    // membrane turn-up flashing with clamping bar on x, X, Y faces
    for s in ['x', 'X', 'Y'] {
        let (f, lu, _) = bf_face([-x, -y, 0.0], [x, y, 0.3], s);
        let hh = 0.28 + rr.range(0.0, 0.05);
        b.boxm(
            [0.0, 0.0, 0.0],
            [lu, hh, 0.015],
            "roof_tar",
            0.0,
            Some(f),
            None,
            "",
        );
        b.boxm(
            [0.0, 0.27, 0.0],
            [lu, 0.30, 0.022],
            "metal_galv",
            0.0,
            Some(f),
            None,
            "",
        );
    }
    // louvre on the -X face
    let (fx, lux, _) = bf_face([-x, -y, 0.0], [x, y, h], 'x');
    frame_rect(
        b,
        fx.mul(Mat4::t(lux * 0.3, 1.3, 0.0)),
        0.9,
        0.8,
        0.07,
        "metal_dark",
        0.03,
        0.006,
        0.0,
    );
    louvre(
        b,
        fx.mul(Mat4::t(lux * 0.3 + 0.07, 1.37, 0.03)),
        0.76,
        0.66,
        6,
        "metal_louvre_dark",
        0.06,
        0.008,
        42.0,
        Some("interior_dark"),
        0.025,
    );
    // lamp in a wire cage on a conduit beside the door
    let lx = dw * 0.5 + 0.42;
    b.cyl(
        [lx, -y - 0.02, 0.3],
        [lx, -y - 0.02, 2.3],
        0.014,
        "metal_galv",
        6,
        None,
        true,
        None,
        true,
    );
    b.cbox(
        [lx, -y - 0.04, 2.36],
        [0.14, 0.08, 0.14],
        "metal_dark",
        0.01,
        0.0,
        None,
        "",
    );
    b.tube(
        &[
            [lx, -y - 0.04, 2.4],
            [lx, -y - 0.3, 2.5],
            [lx, -y - 0.32, 2.4],
        ],
        0.016,
        "metal_dark",
        6,
        Some(0.08),
        true,
        None,
    );
    lathe(
        b,
        &[(0.17, 0.0), (0.165, 0.02), (0.06, 0.1), (0.0, 0.12)],
        "metal_dark",
        12,
        Some(Mat4::t(lx, -y - 0.32, 2.36)),
        None,
        true,
    );
    lathe(
        b,
        &[(0.0, -0.1), (0.04, -0.09), (0.055, -0.04), (0.05, 0.02)],
        "plastic_white",
        8,
        Some(Mat4::t(lx, -y - 0.32, 2.36)),
        None,
        true,
    );
    // downspout
    b.tube(
        &[
            [x + 0.07, y - 0.3, h - 0.05],
            [x + 0.07, y - 0.3, 0.12],
            [x + 0.35, y - 0.3, 0.08],
        ],
        0.05,
        "metal_galv",
        8,
        Some(0.12),
        true,
        None,
    );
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
    let pdir = |deg: f32, rad: f32, z: f32| -> V3 {
        let a = deg.to_radians();
        [a.cos() * rad, a.sin() * rad, z]
    };
    let rad = |z: f32| -> f32 { r0 * (1.0 - 0.25 * z / h) };
    let leg = |k: usize, z: f32| -> V3 { pdir(ang_of(k % ns), rad(z), z) };
    // concrete footing + base plates + bolt heads
    b.boxm(
        [-w * 0.95, -w * 0.95, 0.0],
        [w * 0.95, w * 0.95, 0.32],
        "concrete_dirty",
        0.04,
        None,
        None,
        "",
    );
    for k in 0..ns {
        let p = pdir(ang_of(k), rad(0.0), 0.0);
        b.cbox(
            [p[0], p[1], 0.335],
            [0.34, 0.34, 0.04],
            steel,
            0.005,
            ang_of(k),
            None,
            "",
        );
        for a in [-1.0f32, 1.0] {
            for bb in [-1.0f32, 1.0] {
                b.boxm(
                    [p[0] + a * 0.12 - 0.025, p[1] + bb * 0.12 - 0.025, 0.355],
                    [p[0] + a * 0.12 + 0.025, p[1] + bb * 0.12 + 0.025, 0.41],
                    steel,
                    0.0,
                    None,
                    None,
                    "",
                );
            }
        }
    }
    // legs in 5 angle-steel sections, flanges with bolts between sections
    let leg_z: Vec<f32> = (0..=4)
        .map(|i| 0.34 + (h - 0.34) * i as f32 / 4.0)
        .collect();
    for k in 0..ns {
        let up = pdir(ang_of(k) - 45.0, -1.0, 0.0);
        for i in 0..4 {
            b.angle(
                leg(k, leg_z[i]),
                leg(k, leg_z[i + 1]),
                0.11,
                steel,
                0.016,
                up,
                None,
            );
            let p = leg(k, leg_z[i + 1]);
            if leg_z[i + 1] < h - 0.1 {
                b.cbox(p, [0.2, 0.2, 0.05], steel, 0.004, ang_of(k), None, "");
            }
        }
    }
    // bays: horizontal angles, one diagonal angle per face, node plates, plan bracing every 3 bays
    let nb = ((h / (w * 1.02)).round() as usize).max(6);
    let zs: Vec<f32> = (0..=nb)
        .map(|i| 0.34 + (h - 0.34) * i as f32 / nb as f32)
        .collect();
    let rl: Option<f32> = Some(b.rnd());
    for i in 0..nb {
        let (z0, z1) = (zs[i], zs[i + 1]);
        for k in 0..ns {
            let (pa, pb, pc, pd) = (leg(k, z0), leg(k + 1, z0), leg(k + 1, z1), leg(k, z1));
            let n = pdir(ang_of(k) + 45.0, 1.0, 0.0);
            let sw = 0.055f32;
            b.angle(pa, pb, sw, steel, 0.008, n, rl);
            b.angle(
                add(pa, mul(n, 0.012)),
                add(pc, mul(n, 0.012)),
                sw,
                steel,
                0.008,
                n,
                rl,
            );
            b.angle(
                sub(pb, mul(n, 0.012)),
                sub(pd, mul(n, 0.012)),
                sw,
                steel,
                0.008,
                n,
                rl,
            );
        }
        if i % 3 == 0 {
            for k in 0..ns / 2 {
                b.angle(
                    leg(k, z0),
                    leg(k + 2, z0),
                    0.05,
                    steel,
                    0.008,
                    [0.0, 0.0, 1.0],
                    rl,
                );
            }
        }
    }
    // top cap, lightning rod, beacon
    let cap: Vec<[f32; 2]> = (0..ns)
        .map(|k| {
            let p = leg(k, h);
            [p[0] * 1.06, p[1] * 1.06]
        })
        .collect();
    b.prism(
        &cap,
        h - 0.02,
        h + 0.03,
        steel,
        true,
        true,
        true,
        None,
        None,
    );
    b.cyl(
        [0.0, 0.0, h],
        [0.0, 0.0, h + 2.2],
        0.02,
        steel,
        5,
        Some(0.004),
        true,
        None,
        true,
    );
    lathe(
        b,
        &[
            (0.07, 0.0),
            (0.07, 0.1),
            (0.1, 0.12),
            (0.1, 0.26),
            (0.04, 0.34),
            (0.0, 0.35),
        ],
        "paint_red",
        10,
        Some(Mat4::tv([0.16, 0.1, h + 0.03])),
        None,
        true,
    );
    // ladder
    let ly = rad(0.0) * (PI / ns as f32).cos();
    let ly1 = rad(h) * (PI / ns as f32).cos();
    ladder(
        b,
        [0.0, -ly + 0.16, 0.4],
        [0.0, -ly1 + 0.13, h],
        [0.0, 1.0, 0.0],
        steel,
        0.38,
        false,
        0.0,
    );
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
        b.cyl(
            add(base, [0.0, 0.0, -lp * 0.56]),
            add(base, [0.0, 0.0, lp * 0.56]),
            0.042,
            steel,
            6,
            None,
            true,
            None,
            true,
        );
        for s in [-1.0f32, 1.0] {
            let z = (zc + s * lp * 0.36).clamp(0.0, h);
            let pa = pdir(a_deg, rad(z) * 0.82, z);
            let pc = [base[0], base[1], z];
            for e in [-1.0f32, 1.0] {
                b.beam(
                    add(pa, mul(x, e * 0.2)),
                    add(pc, mul(x, e * 0.03)),
                    0.05,
                    0.05,
                    steel,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
        if rr.f32() < 0.42 {
            let q = rr.range(0.14, 0.22);
            let m = Some(Mat4::tv(add(c, mul(n, 0.16))));
            lathe(
                b,
                &[
                    (0.0, -lp * 0.5),
                    (q * 0.9, -lp * 0.5),
                    (q, -lp * 0.5 + 0.05),
                    (q, lp * 0.5 - 0.06),
                    (q * 0.86, lp * 0.5),
                    (0.0, lp * 0.5 + 0.03),
                ],
                "kit_radome",
                12,
                m,
                None,
                true,
            );
        } else {
            let pw = [0.3f32, 0.38, 0.46][rr.usize(3)];
            let pd = 0.16f32;
            let bev = 0.045f32;
            let poly = [
                [-0.02, -pw * 0.5],
                [pd - bev, -pw * 0.5],
                [pd - bev * 0.3, -pw * 0.5 + bev * 0.35],
                [pd, -pw * 0.5 + bev],
                [pd, pw * 0.5 - bev],
                [pd - bev * 0.3, pw * 0.5 - bev * 0.35],
                [pd - bev, pw * 0.5],
                [-0.02, pw * 0.5],
            ];
            let m = Mat4([
                n[0], x[0], 0.0, c[0], n[1], x[1], 0.0, c[1], 0.0, 0.0, 1.0, zc, 0.0, 0.0, 0.0, 1.0,
            ]);
            let mut pb = Builder::new("painel");
            pb.prism(
                &poly,
                -lp * 0.5,
                lp * 0.5,
                "kit_radome",
                true,
                true,
                true,
                None,
                Some(0.5),
            );
            let pm = pb.build();
            b.stamp(&pm, &[m]);
        }
        if rr.f32() < 0.6 {
            let rc = sub(sub(c, mul(n, 0.34)), [0.0, 0.0, lp * rr.range(0.05, 0.3)]);
            let m = Mat4::tv(rc).mul(Mat4::r(a_deg, 2));
            b.boxm(
                [-0.1, -0.16, -0.25],
                [0.05, 0.16, 0.25],
                "metal_white",
                0.015,
                Some(m),
                None,
                "",
            );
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
        lathe(
            b,
            &[
                (0.0, -dp * 0.45),
                (q * 0.45, -dp * 0.45),
                (q, -dp * 0.12),
                (q, dp * 0.5),
                (q * 1.03, dp * 0.5),
                (q * 1.03, dp * 0.56),
                (q * 0.6, dp * 0.64),
                (0.0, dp * 0.67),
            ],
            "kit_radome",
            16,
            Some(fm),
            None,
            true,
        );
        b.cyl(
            pdir(a_deg, rad(z) * 0.7, z),
            pdir(a_deg, so - dp * 0.4, z),
            0.05,
            steel,
            6,
            None,
            true,
            None,
            true,
        );
    }
    // whips at the top
    for k in 0..3 {
        let p = leg(k, h);
        let l = rr.range(1.2, 3.0);
        b.cyl(
            p,
            add(p, [0.0, 0.0, 0.5]),
            0.03,
            steel,
            5,
            None,
            false,
            None,
            true,
        );
        b.cyl(
            add(p, [0.0, 0.0, 0.5]),
            add(p, [0.0, 0.0, 0.5 + l]),
            0.016,
            "kit_radome",
            5,
            Some(0.008),
            true,
            None,
            true,
        );
    }
    // equipment cabinet at the foot
    b.boxm(
        [w * 0.5, -0.35, 0.32],
        [w * 0.5 + 0.4, 0.35, 1.32],
        "metal_grey",
        0.02,
        None,
        None,
        "",
    );
    let (fx, lux, lvx) = bf_face([w * 0.5, -0.35, 0.32], [w * 0.5 + 0.4, 0.35, 1.32], 'X');
    b.boxm(
        [0.06, 0.08, 0.0],
        [lux - 0.06, lvx - 0.08, 0.02],
        "metal_grey",
        0.006,
        Some(fx),
        None,
        "",
    );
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
    b.boxm(
        [-0.7, -0.12, 0.0],
        [0.7, 0.02, 1.9],
        "metal_dark",
        0.0,
        None,
        r,
        "",
    );
    b.quad(
        [-0.6, -0.13, 0.1],
        [0.6, -0.13, 0.1],
        [0.6, -0.13, 1.8],
        [-0.6, -0.13, 1.8],
        "glass_window",
        None,
        r,
    );
    b.boxm(
        [-0.62, -0.16, 0.92],
        [0.62, -0.12, 0.98],
        "metal_dark",
        0.0,
        None,
        r,
        "",
    );
    b.boxm(
        [-0.85, -0.26, -0.14],
        [0.85, 0.02, 0.0],
        "limestone",
        0.02,
        None,
        r,
        "",
    );
    b.boxm(
        [-0.82, -0.16, 1.9],
        [0.82, 0.02, 2.15],
        "limestone",
        0.02,
        None,
        r,
        "",
    );
    if seed % 5 == 0 {
        b.boxm(
            [-0.35, -0.5, 0.1],
            [0.35, -0.12, 0.55],
            "metal_white",
            0.02,
            None,
            r,
            "",
        );
    }
    b.build()
}

/// Scatter small roof litter (kit `debris`, simplified): paper sheets, card and leaves on the roof
/// slab, kept clear of the prop footprints. Density is pieces per square metre (the kit uses .10).
fn debris(
    b: &mut Builder,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    z: f32,
    density: f32,
    rr: &mut Rng,
    avoid: &[(f32, f32, f32)],
) {
    let n = (((x1 - x0) * (y1 - y0) * density).round() as usize).min(600);
    for _ in 0..n {
        let mut x = rr.range(x0 + 0.6, x1 - 0.6);
        let mut y = rr.range(y0 + 0.6, y1 - 0.6);
        let mut ok = true;
        for _ in 0..3 {
            if avoid
                .iter()
                .any(|&(ax, ay, ar)| (x - ax) * (x - ax) + (y - ay) * (y - ay) < ar * ar)
            {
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
fn example_block_body(
    b: &mut Builder,
    wins: &[Mesh],
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    z: f32,
    brick: &str,
    seed: i64,
) {
    let mut rr = Rng::from_str(&format!("blk{seed}"));
    b.boxx([x0, y0, 0.0], [x1, y1, z], brick);
    let n_bands = (((z - 5.0) / 3.6).floor() as i32 + 1).max(0);
    for k in 0..n_bands {
        if k % 3 == 0 {
            let zb = 4.0 + k as f32 * 3.6;
            b.boxm(
                [x0 - 0.12, y0 - 0.12, zb],
                [x1 + 0.12, y1 + 0.12, zb + 0.22],
                "limestone",
                0.02,
                None,
                None,
                "",
            );
        }
    }
    let floors = (((z - 6.0) / 3.6).floor() as i32).max(0) as usize;
    let faces: [(f32, V3, V3, f32); 3] = [
        (x1 - x0, [x0, y0, 0.0], [1.0, 0.0, 0.0], 0.0),
        (y1 - y0, [x0, y1, 0.0], [0.0, -1.0, 0.0], 270.0),
        (y1 - y0, [x1, y0, 0.0], [0.0, 1.0, 0.0], 90.0),
    ];
    for (a, p, q, rot) in faces {
        let n = (a / 3.1).floor() as usize;
        if n == 0 || floors == 0 {
            continue;
        }
        let r_rot = Mat4::r(rot, 2);
        for i in 0..n {
            let t = (i as f32 + 0.5) * a / n as f32;
            for k in 0..floors {
                let m =
                    Mat4::tv([p[0] + q[0] * t, p[1] + q[1] * t, 5.0 + k as f32 * 3.6]).mul(r_rot);
                let vi = rr.usize(wins.len());
                b.stamp(&wins[vi], &[m]);
            }
        }
    }
    // parapet walls + coping
    let walls = [
        ([x0 - 0.2, y0 - 0.2], [x1 + 0.2, y0 + 0.25]),
        ([x0 - 0.2, y1 - 0.25], [x1 + 0.2, y1 + 0.2]),
        ([x0 - 0.2, y0], [x0 + 0.25, y1]),
        ([x1 - 0.25, y0], [x1 + 0.2, y1]),
    ];
    for (lo, hi) in walls {
        b.boxm(
            [lo[0], lo[1], z],
            [hi[0], hi[1], z + 1.1],
            brick,
            0.0,
            None,
            None,
            "",
        );
        b.boxm(
            [lo[0] - 0.06, lo[1] - 0.06, z + 1.1],
            [hi[0] + 0.06, hi[1] + 0.06, z + 1.22],
            "limestone",
            0.02,
            None,
            None,
            "",
        );
    }
    // roof slab
    b.quad(
        [x0, y0, z + 0.02],
        [x1, y0, z + 0.02],
        [x1, y1, z + 0.02],
        [x0, y1, z + 0.02],
        "roof_silver",
        None,
        None,
    );
    // roof props exactly where the kit puts them: T(x0+w*.28, y0+d*.65, z), cooling tower rotated
    // 90°*(seed%2), rtu at (cx, y0+d*.82), vent at (x0+w*.5, y0+d*.2), skylight at (x0+w*.82, y0+d*.75)
    let cx = (x0 + x1) * 0.5;
    let (w, d) = (x1 - x0, y1 - y0);
    let ps = (seed as u32).max(1);
    put_prop(
        b,
        if seed % 2 != 0 {
            "tank_wood"
        } else {
            "tank_steel"
        },
        ps,
        Mat4::t(x0 + w * 0.28, y0 + d * 0.65, z),
    );
    put_prop(
        b,
        "cooling_tower",
        ps,
        Mat4::t(x0 + w * 0.7, y0 + d * 0.35, z).mul(Mat4::r(90.0 * (seed % 2) as f32, 2)),
    );
    put_prop(b, "rtu", ps, Mat4::t(cx, y0 + d * 0.82, z));
    put_prop(
        b,
        "vent_mushroom",
        ps,
        Mat4::t(x0 + w * 0.5, y0 + d * 0.2, z),
    );
    put_prop(
        b,
        "skylight_pyramid",
        ps,
        Mat4::t(x0 + w * 0.82, y0 + d * 0.75, z),
    );
    // roof litter, kept clear of the props (the kit calls K.debris(poly, z+.03, .10, seed))
    let avoid = [
        (x0 + w * 0.28, y0 + d * 0.65, 3.4),
        (x0 + w * 0.7, y0 + d * 0.35, 4.6),
        (cx, y0 + d * 0.82, 3.2),
        (x0 + w * 0.5, y0 + d * 0.2, 1.2),
        (x0 + w * 0.82, y0 + d * 0.75, 2.3),
    ];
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
        g.boxx(
            [-0.07, y, 0.005],
            [0.07, y + 3.0, 0.012],
            "paint_white_worn",
        );
        y += 6.0;
    }
    let mut x = -9.0f32;
    while x <= 9.1 {
        g.boxx(
            [x - 0.3, 178.0, 0.005],
            [x + 0.3, 182.0, 0.012],
            "paint_white_worn",
        );
        x += 1.2;
    }
    let mut parts = vec![Part {
        name: "chao".into(),
        mesh: g.build(),
        rnd: frac(Rng::from_str(&format!("chao{seed}")).f32()),
    }];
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
        parts.push(Part {
            name: format!("bloco_{}", bseed),
            mesh: b.build(),
            rnd: frac(Rng::from_str(&format!("bloco_{seed}_{bseed}_{i}")).f32()),
        });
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
    let andares_min = pget(v, "andares_min")
        .unwrap_or(4.0)
        .round()
        .clamp(1.0, 40.0) as usize;
    let andares_max = (pget(v, "andares_max")
        .unwrap_or(18.0)
        .round()
        .clamp(1.0, 60.0) as usize)
        .max(andares_min);
    let andar = pget(v, "andar").unwrap_or(3.6).clamp(3.4, 4.8);
    let recuo = pget(v, "recuo")
        .unwrap_or(0.4)
        .clamp(0.0, 4.0)
        .min(quarteirao * 0.06);
    let predios_por_lado = pget(v, "predios_por_lado")
        .unwrap_or(2.0)
        .round()
        .clamp(1.0, 4.0) as usize;
    let avenida = pget(v, "avenida").unwrap_or(0.0).clamp(0.0, 60.0);
    let praca = pget(v, "praca").unwrap_or(0.0) >= 0.5;
    CidadeParams {
        colunas,
        filas,
        quarteirao,
        rua,
        andares_min,
        andares_max,
        andar,
        recuo,
        predios_por_lado,
        avenida,
        praca,
    }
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
    (
        s.into_iter().map(|(a, b)| (a + off, b + off)).collect(),
        total,
    )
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
    b.boxm(
        [-0.72, -0.07, 0.0],
        [0.72, 0.02, 1.9],
        "metal_dark",
        0.0,
        None,
        r,
        "",
    );
    b.quad(
        [-0.6, -0.075, 0.1],
        [0.6, -0.075, 0.1],
        [0.6, -0.075, 1.8],
        [-0.6, -0.075, 1.8],
        "glass_window",
        None,
        r,
    );
    // projecting sill: top, front and two ends (8 tris, no hidden faces)
    let hw = 0.86f32;
    let yf = -0.2f32;
    let zb = -0.12f32;
    b.add(
        vec![
            [-hw, yf, 0.0],
            [hw, yf, 0.0],
            [hw, 0.0, 0.0],
            [-hw, 0.0, 0.0],
        ],
        vec![vec![0, 1, 2, 3]],
        "limestone",
        None,
        r,
        false,
    );
    b.add(
        vec![[-hw, yf, zb], [hw, yf, zb], [hw, yf, 0.0], [-hw, yf, 0.0]],
        vec![vec![0, 1, 2, 3]],
        "limestone",
        None,
        r,
        false,
    );
    b.quad(
        [-hw, yf, 0.0],
        [-hw, 0.0, 0.0],
        [-hw, 0.0, zb],
        [-hw, yf, zb],
        "limestone",
        None,
        r,
    );
    b.quad(
        [hw, 0.0, 0.0],
        [hw, yf, 0.0],
        [hw, yf, zb],
        [hw, 0.0, zb],
        "limestone",
        None,
        r,
    );
    if ac {
        b.boxm(
            [-0.36, -0.5, 0.08],
            [0.36, -0.07, 0.5],
            "metal_white",
            0.0,
            None,
            r,
            "",
        );
    }
    b.build()
}

fn city_shop_mesh() -> Mesh {
    let mut b = Builder::new("shop_city");
    let r = Some(0.5);
    b.boxm(
        [-1.3, -0.08, 0.0],
        [1.3, 0.02, 2.6],
        "metal_dark",
        0.0,
        None,
        r,
        "",
    );
    b.quad(
        [-1.16, -0.086, 0.1],
        [1.16, -0.086, 0.1],
        [1.16, -0.086, 2.5],
        [-1.16, -0.086, 2.5],
        "glass_window",
        None,
        r,
    );
    b.build()
}

/// Stamp the window grid of one street face of a building.
#[allow(clippy::too_many_arguments)]
fn stamp_windows(
    b: &mut Builder,
    rr: &mut Rng,
    wins: &Wins,
    side: Side,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    floors: usize,
    andar: f32,
    spacing: f32,
    shop_fronts: bool,
) {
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
    let floor_bottom = |k: usize| -> f32 {
        if k == 0 {
            0.0
        } else {
            andar + 1.0 + (k as f32 - 1.0) * andar
        }
    };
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
fn building(
    b: &mut Builder,
    rr: &mut Rng,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    faces: &[Side],
    floors: usize,
    allow_tower: bool,
    p: &CidadeParams,
    wins: &Wins,
    spacing: f32,
    _big_city: bool,
    seed: i64,
    prop_scale: f32,
) {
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
        wall = if rr.f32() < 0.55 {
            "glass_tower"
        } else {
            "glass_curtain"
        };
        trim = if rr.f32() < 0.5 {
            "limestone"
        } else {
            "concrete_clean"
        };
        roof_mat = if rr.f32() < 0.6 {
            "roof_membrane_grey"
        } else {
            "roof_silver"
        };
    } else {
        const PALETTE: [(&str, f32); 8] = [
            ("brick_tan", 2.0),
            ("brick_brown", 2.0),
            ("brick_red", 1.8),
            ("brick_grey", 1.3),
            ("stucco_cream", 1.8),
            ("stucco_grey", 1.2),
            ("stucco_white_dirty", 1.4),
            ("concrete_clean", 1.3),
        ];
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
        roof_mat = if k < 6 {
            "roof_silver"
        } else if k < 8 {
            "roof_tar"
        } else {
            "roof_membrane_grey"
        };
    }
    // ---------- body
    let rw: Option<f32> = Some(b.rnd());
    if glass {
        // curtain wall: beveled glass volume, masonry plinth, crown band, thin metal parapet
        b.boxm([x0, y0, 0.0], [x1, y1, h], wall, 0.35, None, rw, "");
        b.boxm(
            [x0 - 0.08, y0 - 0.08, 0.0],
            [x1 + 0.08, y1 + 0.08, p.andar + 1.0],
            trim,
            0.04,
            None,
            None,
            "",
        );
        b.boxm(
            [x0 - 0.14, y0 - 0.14, h - 0.42],
            [x1 + 0.14, y1 + 0.14, h + 0.3],
            trim,
            0.04,
            None,
            None,
            "",
        );
        // shop fronts on the plinth
        for &side in faces {
            let (l, rot, origin, dir): (f32, f32, V3, V3) = match side {
                Side::N => (
                    w + 0.16,
                    180.0,
                    [x1 + 0.08, y1 + 0.08, 0.0],
                    [-1.0, 0.0, 0.0],
                ),
                Side::S => (w + 0.16, 0.0, [x0 - 0.08, y0 - 0.08, 0.0], [1.0, 0.0, 0.0]),
                Side::W => (
                    d + 0.16,
                    270.0,
                    [x0 - 0.08, y1 + 0.08, 0.0],
                    [0.0, -1.0, 0.0],
                ),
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
        b.boxm(
            [x0, y0, pb],
            [x1, y0 + t, pb + ph],
            "metal_galv",
            0.0,
            None,
            None,
            "",
        );
        b.boxm(
            [x0, y1 - t, pb],
            [x1, y1, pb + ph],
            "metal_galv",
            0.0,
            None,
            None,
            "",
        );
        b.boxm(
            [x0, y0 + t, pb],
            [x0 + t, y1 - t, pb + ph],
            "metal_galv",
            0.0,
            None,
            None,
            "",
        );
        b.boxm(
            [x1 - t, y0 + t, pb],
            [x1, y1 - t, pb + ph],
            "metal_galv",
            0.0,
            None,
            None,
            "",
        );
        b.quad(
            [x0 + 0.05, y0 + 0.05, h + 0.02],
            [x1 - 0.05, y0 + 0.05, h + 0.02],
            [x1 - 0.05, y1 - 0.05, h + 0.02],
            [x0 + 0.05, y1 - 0.05, h + 0.02],
            roof_mat,
            None,
            None,
        );
    } else {
        b.boxm([x0, y0, 0.0], [x1, y1, h], wall, 0.0, None, rw, "");
        // plinth, band every 3 floors, top crown band
        b.boxm(
            [x0 - 0.04, y0 - 0.04, 0.0],
            [x1 + 0.04, y1 + 0.04, 0.55],
            "concrete_clean",
            0.0,
            None,
            None,
            "",
        );
        let floor_bottom = |k: usize| -> f32 {
            if k == 0 {
                0.0
            } else {
                p.andar + 1.0 + (k as f32 - 1.0) * p.andar
            }
        };
        let mut k = 3usize;
        while k < floors {
            let zb = floor_bottom(k) - 0.12;
            if zb > h - 1.3 {
                break;
            }
            b.boxm(
                [x0 - 0.1, y0 - 0.1, zb],
                [x1 + 0.1, y1 + 0.1, zb + 0.24],
                trim,
                0.0,
                None,
                None,
                "",
            );
            k += 3;
        }
        b.boxm(
            [x0 - 0.16, y0 - 0.16, h - 0.42],
            [x1 + 0.16, y1 + 0.16, h - 0.06],
            trim,
            0.02,
            None,
            None,
            "",
        );
        // parapet walls + coping
        let ph = 0.85f32;
        let walls = [
            ([x0 - 0.18, y0 - 0.18], [x1 + 0.18, y0 + 0.26]),
            ([x0 - 0.18, y1 - 0.26], [x1 + 0.18, y1 + 0.18]),
            ([x0 - 0.18, y0], [x0 + 0.26, y1]),
            ([x1 - 0.26, y0], [x1 + 0.18, y1]),
        ];
        for (lo, hi) in walls {
            b.boxm(
                [lo[0], lo[1], h],
                [hi[0], hi[1], h + ph],
                wall,
                0.0,
                None,
                rw,
                "",
            );
            b.boxm(
                [lo[0] - 0.05, lo[1] - 0.05, h + ph],
                [hi[0] + 0.05, hi[1] + 0.05, h + ph + 0.12],
                trim,
                0.02,
                None,
                None,
                "",
            );
        }
        b.quad(
            [x0, y0, h + 0.02],
            [x1, y0, h + 0.02],
            [x1, y1, h + 0.02],
            [x0, y1, h + 0.02],
            roof_mat,
            None,
            None,
        );
        // window grid on the street faces only
        for &side in faces {
            stamp_windows(
                b, rr, wins, side, x0, y0, x1, y1, floors, p.andar, spacing, false,
            );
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
    let place = |rr: &mut Rng,
                 pw: f32,
                 pd: f32,
                 occ: &mut Vec<(f32, f32, f32, f32)>|
     -> Option<(f32, f32)> {
        if rwi < pw || rdi < pd {
            return None;
        }
        for _ in 0..10 {
            let cx = rr.range(rx0 + pw * 0.5, rx1 - pw * 0.5);
            let cy = rr.range(ry0 + pd * 0.5, ry1 - pd * 0.5);
            let r = (
                cx - pw * 0.5 - 0.3,
                cy - pd * 0.5 - 0.3,
                cx + pw * 0.5 + 0.3,
                cy + pd * 0.5 + 0.3,
            );
            if !occ
                .iter()
                .any(|o| r.0 < o.2 && r.2 > o.0 && r.1 < o.3 && r.3 > o.1)
            {
                occ.push(r);
                return Some((cx, cy));
            }
        }
        None
    };
    let area = rwi * rdi;
    let pseed = (seed as u32).wrapping_mul(2_654_435_761)
        ^ x0.to_bits().rotate_left(7)
        ^ y0.to_bits().rotate_left(13)
        ^ h.to_bits().wrapping_mul(31);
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
                put_prop(
                    b,
                    "cooling_tower",
                    pseed + 5,
                    Mat4::t(cx, cy, h).mul(Mat4::r(rot, 2)),
                );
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
            put_prop(
                b,
                "condenser",
                pseed + 8,
                Mat4::t(cx, cy, h).mul(Mat4::r(rot, 2)),
            );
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
    let n_small = if prop_scale < 0.6 {
        1
    } else if rr.f32() < 0.35 {
        2
    } else {
        1
    };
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
                    put_prop(
                        b,
                        "vent_goose",
                        ps,
                        m.mul(Mat4::r(if rr.f32() < 0.5 { 0.0 } else { 180.0 }, 2)),
                    );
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
    b.boxm(
        [x0, y0, 0.0],
        [x1, y0 + c, 0.15],
        "concrete_sidewalk",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [x0, y1 - c, 0.0],
        [x1, y1, 0.15],
        "concrete_sidewalk",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [x0, y0 + c, 0.0],
        [x0 + c, y1 - c, 0.15],
        "concrete_sidewalk",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [x1 - c, y0 + c, 0.0],
        [x1, y1 - c, 0.15],
        "concrete_sidewalk",
        0.0,
        None,
        None,
        "",
    );
    // curb stones along the street edge, slightly proud of the sidewalk
    let cw = 0.2f32;
    b.boxm(
        [x0, y0, 0.0],
        [x1, y0 + cw, 0.17],
        "curb_stone",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [x0, y1 - cw, 0.0],
        [x1, y1, 0.17],
        "curb_stone",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [x1 - cw, y0 + cw, 0.0],
        [x1, y1 - cw, 0.17],
        "curb_stone",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [x0, y0 + cw, 0.0],
        [x0 + cw, y1 - cw, 0.17],
        "curb_stone",
        0.0,
        None,
        None,
        "",
    );
    // interior lot slab (from the back of the sidewalk inward)
    b.boxm(
        [x0 + c, y0 + c, 0.0],
        [x1 - c, y1 - c, 0.15],
        interior_mat,
        0.0,
        None,
        None,
        "",
    );
}

/// A block: perimeter lots on the four sides (N/S strips full width, W/E strips between them),
/// buildings with street-facing window grids and roof props, plus a small courtyard mews block.
fn build_quarteirao(
    b: &mut Builder,
    bx0: f32,
    by0: f32,
    p: &CidadeParams,
    rr: &mut Rng,
    seed: i64,
    wins: &Wins,
    spacing: f32,
    big_city: bool,
) {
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
        let (lx0, ly0, lx1, ly1) = (
            ix0 + k as f32 * lw,
            iy1 - depth,
            ix0 + (k + 1) as f32 * lw,
            iy1,
        );
        let wi = lx1 - lx0;
        let di = ly1 - ly0;
        let inset = p
            .recuo
            .min((wi - 4.0).max(0.0) * 0.5)
            .min((di - 4.0).max(0.0) * 0.5);
        let floors = p.andares_min + rr.usize(p.andares_max - p.andares_min + 1);
        building(
            b,
            rr,
            lx0 + inset,
            ly0 + inset,
            lx1 - inset,
            ly1 - inset,
            &faces,
            floors,
            true,
            p,
            wins,
            spacing,
            big_city,
            seed,
            1.0,
        );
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
        let (lx0, ly0, lx1, ly1) = (
            ix0 + k as f32 * lw,
            iy0,
            ix0 + (k + 1) as f32 * lw,
            iy0 + depth,
        );
        let (wi, di) = (lx1 - lx0, ly1 - ly0);
        let inset = p
            .recuo
            .min((wi - 4.0).max(0.0) * 0.5)
            .min((di - 4.0).max(0.0) * 0.5);
        let floors = p.andares_min + rr.usize(p.andares_max - p.andares_min + 1);
        building(
            b,
            rr,
            lx0 + inset,
            ly0 + inset,
            lx1 - inset,
            ly1 - inset,
            &faces,
            floors,
            true,
            p,
            wins,
            spacing,
            big_city,
            seed,
            1.0,
        );
    }
    // W and E strips between the N and S strips
    let mid_len = s - 2.0 * depth;
    if mid_len > 9.0 {
        let m = if mid_len > 26.0 && n > 1 {
            (mid_len / 14.0).round().max(1.0) as usize
        } else {
            1
        };
        let lh = mid_len / m as f32;
        for side in [Side::W, Side::E] {
            for k in 0..m {
                let (lx0, lx1) = if side == Side::W {
                    (ix0, ix0 + depth)
                } else {
                    (ix1 - depth, ix1)
                };
                let (ly0, ly1) = (
                    iy0 + depth + k as f32 * lh,
                    iy0 + depth + (k + 1) as f32 * lh,
                );
                let (wi, di) = (lx1 - lx0, ly1 - ly0);
                let inset = p
                    .recuo
                    .min((wi - 4.0).max(0.0) * 0.5)
                    .min((di - 4.0).max(0.0) * 0.5);
                let floors = p.andares_min + rr.usize(p.andares_max - p.andares_min + 1);
                building(
                    b,
                    rr,
                    lx0 + inset,
                    ly0 + inset,
                    lx1 - inset,
                    ly1 - inset,
                    &[side],
                    floors,
                    true,
                    p,
                    wins,
                    spacing,
                    big_city,
                    seed,
                    1.0,
                );
            }
        }
    }
    // courtyard: paved quad + a low mews building with windows on all four faces
    let (cx0, cy0, cx1, cy1) = (ix0 + depth, iy0 + depth, ix1 - depth, iy1 - depth);
    if cx1 - cx0 > 8.0 && cy1 - cy0 > 8.0 {
        b.quad(
            [cx0, cy0, 0.17],
            [cx1, cy0, 0.17],
            [cx1, cy1, 0.17],
            [cx0, cy1, 0.17],
            "pavers_brick",
            None,
            None,
        );
        let pad = 3.4f32.min((cx1 - cx0) * 0.22).min((cy1 - cy0) * 0.22);
        let mx0 = cx0 + pad;
        let mx1 = cx1 - pad;
        let my0 = cy0 + pad;
        let my1 = cy1 - pad;
        if mx1 - mx0 > 6.0 && my1 - my0 > 6.0 {
            let floors = (p.andares_min.min(3)).max(2);
            building(
                b,
                rr,
                mx0,
                my0,
                mx1,
                my1,
                &[Side::N, Side::S, Side::W, Side::E],
                floors,
                false,
                p,
                wins,
                spacing * 1.1,
                big_city,
                seed,
                0.5,
            );
        }
    }
}

/// Ground-level plaza instead of the center block (praca): paved square, crossing paths, a round
/// planter with soil and trees, benches and lamps.
fn build_praca(
    b: &mut Builder,
    bx0: f32,
    by0: f32,
    q: f32,
    rr: &mut Rng,
    tree_spots: &mut Vec<trees::PlantSpot>,
) {
    let c = CALADA;
    let (x0, y0, x1, y1) = (bx0 + c, by0 + c, bx0 + q - c, by0 + q - c);
    let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    let s = (x1 - x0).min(y1 - y0);
    // paved square + two crossing paths
    b.quad(
        [x0 + 0.2, y0 + 0.2, 0.165],
        [x1 - 0.2, y0 + 0.2, 0.165],
        [x1 - 0.2, y1 - 0.2, 0.165],
        [x0 + 0.2, y1 - 0.2, 0.165],
        "pavers_brick",
        None,
        None,
    );
    b.boxm(
        [x0, cy - 1.6, 0.15],
        [x1, cy + 1.6, 0.172],
        "concrete_sidewalk",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [cx - 1.6, y0, 0.15],
        [cx + 1.6, y1, 0.172],
        "concrete_sidewalk",
        0.0,
        None,
        None,
        "",
    );
    // central round planter: stone ring, soil, hedge blobs and a tree
    let rp = (s * 0.16).clamp(2.6, 5.5);
    b.ring(
        [cx, cy, 0.15],
        rp + 0.35,
        rp,
        0.55,
        "limestone",
        28,
        None,
        None,
    );
    lathe(
        b,
        &[(rp, 0.2), (rp, 0.62), (0.0, 0.62)],
        "soil",
        24,
        Some(Mat4::tv([cx, cy, 0.0])),
        None,
        false,
    );
    for k in 0..8 {
        let a = k as f32 * 45.0f32.to_radians() + rr.range(-0.2, 0.2);
        let d = rp * rr.range(0.25, 0.62);
        let r = rp * rr.range(0.26, 0.4);
        blob(
            b,
            [cx + d * a.cos(), cy + d * a.sin(), 0.62 + r * 0.55],
            [r, r, r * 0.75],
            "kit_leaf",
            Some(rr.f32()),
        );
    }
    // árvore central do canteiro (detalhada, via `trees`)
    {
        let v = rr.usize(4);
        let base_h = [5.2f32, 6.3, 7.4, 8.8][v];
        let th = rr.range(7.0, 9.0);
        tree_spots.push((
            cx,
            cy,
            0.62,
            v,
            (th / base_h).clamp(0.75, 1.35),
            rr.range(0.0, 360.0),
        ));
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
            b.boxm(
                [-0.9, -0.24, 0.4],
                [0.9, 0.24, 0.47],
                "wood_plank",
                0.01,
                Some(m),
                None,
                "",
            );
            b.boxm(
                [-0.9, 0.18, 0.47],
                [0.9, 0.25, 0.86],
                "wood_plank",
                0.01,
                Some(m),
                None,
                "",
            );
            for sx in [-0.72f32, 0.72] {
                b.boxm(
                    [sx - 0.04, -0.2, 0.0],
                    [sx + 0.04, 0.2, 0.4],
                    "metal_dark",
                    0.0,
                    Some(m),
                    None,
                    "",
                );
            }
        } else if k % 3 == 1 {
            street_lamp(b, [px, py, 0.172], [-a.cos(), -a.sin(), 0.0]);
        } else {
            let th = rr.range(7.0, 10.0);
            let v = rr.usize(4);
            let base_h = [5.2f32, 6.3, 7.4, 8.8][v];
            tree_pit(b, [px, py, 0.172]);
            tree_spots.push((
                px,
                py,
                0.172,
                v,
                (th / base_h).clamp(0.75, 1.35),
                rr.range(0.0, 360.0),
            ));
        }
    }
    // four beds in the corners left free
    for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let px = cx + sx * (s * 0.34);
        let py = cy + sy * (s * 0.34);
        b.boxm(
            [px - 1.6, py - 1.6, 0.15],
            [px + 1.6, py + 1.6, 0.4],
            "limestone",
            0.03,
            None,
            None,
            "",
        );
        b.quad(
            [px - 1.35, py - 1.35, 0.42],
            [px + 1.35, py - 1.35, 0.42],
            [px + 1.35, py + 1.35, 0.42],
            [px - 1.35, py + 1.35, 0.42],
            "soil",
            None,
            None,
        );
        for _ in 0..3 {
            let a = rr.range(0.0, 2.0 * PI);
            let d = rr.range(0.0, 0.9);
            let r = rr.range(0.45, 0.75);
            blob(
                b,
                [px + d * a.cos(), py + d * a.sin(), 0.42 + r * 0.5],
                [r, r, r * 0.8],
                "kit_leaf",
                Some(rr.f32()),
            );
        }
    }
}

/// Street lamp: cast base, tapered pole, curved arm reaching over the street and a lantern head
/// (glass body + dark cap). `dir` points from the sidewalk toward the street.
fn street_lamp(b: &mut Builder, p: V3, dir: V3) {
    let rl: Option<f32> = Some(b.rnd());
    let z = p[2];
    b.cyl(
        [p[0], p[1], z],
        [p[0], p[1], z + 0.6],
        0.15,
        "metal_dark",
        8,
        Some(0.095),
        true,
        rl,
        true,
    );
    b.cyl(
        [p[0], p[1], z + 0.6],
        [p[0], p[1], z + 6.1],
        0.075,
        "metal_dark",
        6,
        Some(0.05),
        false,
        rl,
        true,
    );
    let top = [p[0], p[1], z + 6.1];
    let reach = add(top, mul(dir, 1.3));
    let pts = [
        top,
        add(top, [0.0, 0.0, 0.5]),
        add(add(top, mul(dir, 0.55)), [0.0, 0.0, 0.82]),
        add(reach, [0.0, 0.0, 0.6]),
    ];
    b.tube(&pts, 0.042, "metal_dark", 5, Some(0.2), true, rl);
    let hc = add(reach, [0.0, 0.0, 0.2]);
    lathe(
        b,
        &[
            (0.05, 0.0),
            (0.2, 0.08),
            (0.26, 0.24),
            (0.15, 0.38),
            (0.07, 0.44),
        ],
        "plastic_white",
        6,
        Some(Mat4::tv(hc)),
        rl,
        true,
    );
    lathe(
        b,
        &[(0.3, 0.34), (0.3, 0.4), (0.14, 0.5), (0.035, 0.56)],
        "metal_dark",
        6,
        Some(Mat4::tv(hc)),
        rl,
        true,
    );
    lathe(
        b,
        &[(0.06, 0.43), (0.1, 0.5)],
        "metal_dark",
        6,
        Some(Mat4::tv(hc)),
        rl,
        true,
    );
}

/// Soil pit under a street tree (the tree itself is detailed geometry from `trees.rs`, planted
/// separately as a shared `Arc<Mesh>` / `InstanceSet`).
fn tree_pit(b: &mut Builder, p: V3) {
    let z = p[2];
    b.boxm(
        [p[0] - 0.7, p[1] - 0.7, z],
        [p[0] + 0.7, p[1] + 0.7, z + 0.012],
        "soil",
        0.0,
        None,
        None,
        "",
    );
}

/// White dashed lane line along Y at x = `xc` between `ya` and `yb`.
fn dashes_y(b: &mut Builder, xc: f32, ya: f32, yb: f32, mat: &str) {
    let mut y = ya;
    while y + 3.0 <= yb {
        b.boxm(
            [xc - 0.075, y, 0.004],
            [xc + 0.075, y + 3.0, 0.012],
            mat,
            0.0,
            None,
            None,
            "",
        );
        y += 6.5;
    }
}
/// White dashed lane line along X at y = `yc` between `xa` and `xb`.
fn dashes_x(b: &mut Builder, yc: f32, xa: f32, xb: f32, mat: &str) {
    let mut x = xa;
    while x + 3.0 <= xb {
        b.boxm(
            [x, yc - 0.075, 0.004],
            [x + 3.0, yc + 0.075, 0.012],
            mat,
            0.0,
            None,
            None,
            "",
        );
        x += 6.5;
    }
}
/// Solid line (yellow centre line of the avenue) from (xa, ya) to (xb, yb).
fn solid_line(b: &mut Builder, xa: f32, ya: f32, xb: f32, yb: f32, w: f32, mat: &str) {
    b.boxm(
        [
            xa.min(xb) - if xa == xb { w * 0.5 } else { 0.0 },
            ya.min(yb) - if ya == yb { w * 0.5 } else { 0.0 },
            0.004,
        ],
        [
            xa.max(xb) + if xa == xb { w * 0.5 } else { 0.0 },
            ya.max(yb) + if ya == yb { w * 0.5 } else { 0.0 },
            0.012,
        ],
        mat,
        0.0,
        None,
        None,
        "",
    );
}

/// Geometry produced by the city layout before choosing `Vec<Part>` (baked trees in `ruas`) or
/// `Collection` (shared tree `InstanceSet`).
struct CidadeGeom {
    rb: Builder,
    block_parts: Vec<Part>,
    tree_spots: Vec<trees::PlantSpot>,
    rnd_ruas: f32,
}

/// Cidade procedural para cenários de jogo (origem: kit cinematic-blender-shots). `params` (all optional, PT names; numbers or
/// numeric strings): `colunas` (blocks in X, 4), `filas` (blocks in Y, 4), `quarteirao` (block side
/// in m, 70), `rua` (street width, 16), `andares_min` (4), `andares_max` (18), `andar` (floor
/// height, 3.6), `recuo` (setback from the lot line, 0.4), `predios_por_lado` (lots per block
/// side, 2), `avenida` (central avenue width, 0 = none), `praca` (0/1: plaza in the central
/// block). Returns the parts: `ruas` (asphalt, sidewalks, curbs, lane paint, zebra crossings,
/// street lamps and detailed trees from `assets::trees`), one `quarteirao_r_c` per block (or
/// `praca_r_c`) with its buildings, windows, parapets, roofs and roof props.
pub fn cidade(params: &Value, seed: i64) -> Vec<Part> {
    let mut built = build_cidade_geom(params, seed);
    for &(x, y, z, v, s, yaw) in &built.tree_spots {
        let mesh = &trees::street_variants()[v.min(3)];
        let m = trees::tree_matrix(x, y, z, s, yaw);
        built.rb.stamp(mesh, &[m]);
    }
    let mut parts = Vec::with_capacity(1 + built.block_parts.len());
    parts.push(Part {
        name: "ruas".into(),
        mesh: built.rb.build(),
        rnd: built.rnd_ruas,
    });
    parts.extend(built.block_parts);
    parts
}

/// Versão em [`Collection`] da cidade: `ruas`/quarteirões como malhas `Arc` e as árvores de rua
/// como um `InstanceSet` compartilhando as 4 variantes compactas (sem clonar malha por árvore).
pub fn cidade_collection(params: &Value, seed: i64) -> Collection {
    let mut built = build_cidade_geom(params, seed);
    let mut coll = collection("cidade");
    coll.add_placed(Placed {
        name: "ruas".into(),
        mesh: Arc::new(built.rb.build()),
        matrix: Mat4::IDENTITY,
        obj_rnd: built.rnd_ruas,
    });
    for p in built.block_parts {
        coll.add_placed(Placed {
            name: p.name,
            mesh: Arc::new(p.mesh),
            matrix: Mat4::IDENTITY,
            obj_rnd: p.rnd,
        });
    }
    trees::add_street_trees("arvores_cidade", &built.tree_spots, &mut coll);
    coll
}

fn build_cidade_geom(params: &Value, seed: i64) -> CidadeGeom {
    let p = parse_params(params);
    let av_gap = if p.avenida > p.rua && p.colunas >= 2 {
        Some((p.colunas / 2 - 1, p.avenida))
    } else {
        None
    };
    let (xs, total_w) = spans(p.colunas, p.quarteirao, p.rua, av_gap);
    let (ys, total_h) = spans(p.filas, p.quarteirao, p.rua, None);
    let big_city = p.colunas * p.filas > 20;
    let spacing = if big_city { 3.9 } else { 3.3 };
    let praca_rc = if p.praca {
        Some((p.filas / 2, p.colunas / 2))
    } else {
        None
    };
    let mut tree_spots: Vec<trees::PlantSpot> = Vec::new();

    // ============================================================ streets part
    let mut rb = Builder::new(&format!("ruas_{seed}"));
    let ext = p.rua + 26.0;
    let (gx0, gx1, gy0, gy1) = (
        -total_w * 0.5 - ext,
        total_w * 0.5 + ext,
        -total_h * 0.5 - ext,
        total_h * 0.5 + ext,
    );
    rb.boxm(
        [gx0, gy0, -0.4],
        [gx1, gy1, 0.0],
        "asphalt",
        0.0,
        None,
        None,
        "",
    );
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
            rb.quad(
                [xc - w, yc - h, 0.003],
                [xc + w, yc - h, 0.003],
                [xc + w, yc + h, 0.003],
                [xc - w, yc + h, 0.003],
                "asphalt_patch",
                None,
                None,
            );
        }
    }
    // blocks: sidewalk ring + curbs + interior slab
    for r in 0..p.filas {
        for c in 0..p.colunas {
            let interior = if praca_rc == Some((r, c)) {
                "pavers_brick"
            } else {
                "concrete_clean"
            };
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
                solid_line(
                    &mut rb,
                    xc - 0.26,
                    ya,
                    xc - 0.26,
                    yb,
                    0.14,
                    "paint_yellow_worn",
                );
                solid_line(
                    &mut rb,
                    xc + 0.26,
                    ya,
                    xc + 0.26,
                    yb,
                    0.14,
                    "paint_yellow_worn",
                );
                for s in [-1.0f32, 1.0] {
                    dashes_y(
                        &mut rb,
                        xc + s * gw * 0.24,
                        ys[r].0 + 2.0,
                        ys[r].1 - 2.0,
                        "paint_white_worn",
                    );
                }
            } else {
                dashes_y(
                    &mut rb,
                    xc,
                    ys[r].0 + 2.2,
                    ys[r].1 - 2.2,
                    "paint_white_worn",
                );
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
            dashes_x(
                &mut rb,
                yc,
                xs[c].0 + 2.2,
                xs[c].1 - 2.2,
                "paint_white_worn",
            );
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
                        rb.boxm(
                            [x, yc0, 0.004],
                            [x + 0.6, yc1, 0.012],
                            "paint_white_worn",
                            0.0,
                            None,
                            None,
                            "",
                        );
                        x += 1.25;
                    }
                }
                // crossing the horizontal street on the west and east sides of the intersection
                for (xc0, xc1) in [(gx0i - 4.6, gx0i - 0.8), (gx1i + 0.8, gx1i + 4.6)] {
                    let mut y = gy0i + 0.8;
                    while y + 0.6 <= gy1i - 0.5 {
                        rb.boxm(
                            [xc0, y, 0.004],
                            [xc1, y + 0.6, 0.012],
                            "paint_white_worn",
                            0.0,
                            None,
                            None,
                            "",
                        );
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
            let sides: [(V3, V3, V3); 4] = [
                ([x0, y0, 0.0], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
                ([x1, y0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
                ([x1, y1, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                ([x0, y1, 0.0], [0.0, -1.0, 0.0], [-1.0, 0.0, 0.0]),
            ];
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
                    let v = rf.usize(4);
                    let base_h = [5.2f32, 6.3, 7.4, 8.8][v];
                    tree_pit(&mut rb, [px, py, zsw]);
                    tree_spots.push((
                        px,
                        py,
                        zsw,
                        v,
                        (th / base_h).clamp(0.75, 1.35),
                        rf.range(0.0, 360.0),
                    ));
                }
            }
        }
    }
    let rnd_ruas = frac(Rng::from_str(&format!("ruas_{seed}")).f32());

    // ============================================================ block parts
    let wins = Wins {
        masonry: [city_window_mesh(false), city_window_mesh(true)],
        shop: city_shop_mesh(),
    };
    let mut block_parts: Vec<Part> = Vec::new();
    for r in 0..p.filas {
        for c in 0..p.colunas {
            let mut bb = Builder::new(&format!("qrt_{seed}_{r}_{c}"));
            let mut rr = Rng::from_str(&format!("qrt_{seed}_{r}_{c}"));
            let is_praca = praca_rc == Some((r, c));
            if is_praca {
                build_praca(
                    &mut bb,
                    xs[c].0,
                    ys[r].0,
                    p.quarteirao,
                    &mut rr,
                    &mut tree_spots,
                );
            } else {
                build_quarteirao(
                    &mut bb, xs[c].0, ys[r].0, &p, &mut rr, seed, &wins, spacing, big_city,
                );
            }
            let mesh = bb.build();
            if mesh.faces.is_empty() {
                continue;
            }
            let name = if is_praca {
                format!("praca_{r}_{c}")
            } else {
                format!("quarteirao_{r}_{c}")
            };
            let rv = Rng::from_str(&format!("parte_{seed}_{r}_{c}")).f32();
            block_parts.push(Part {
                name,
                mesh,
                rnd: rv,
            });
        }
    }
    CidadeGeom {
        rb,
        block_parts,
        tree_spots,
        rnd_ruas,
    }
}

// =====================================================================================
// Urban tree planting generator ("arvores")
// =====================================================================================

fn parse_modo_area(params: &Value) -> bool {
    let Some(v) = params.get("modo") else {
        return false;
    };
    let low = match v {
        Value::String(s) => s.trim().to_ascii_lowercase(),
        other => other.to_string().trim().to_ascii_lowercase(),
    };
    matches!(
        low.as_str(),
        "area" | "área" | "aretangulo" | "retangulo" | "retângulo"
    )
}

fn parse_especie(v: Option<&Value>) -> Option<usize> {
    let v = v?;
    match v {
        Value::Number(n) => n.as_f64().map(|x| (x.round() as i64).clamp(0, 3) as usize),
        Value::String(s) => {
            let low = s.trim().to_ascii_lowercase();
            if low.is_empty()
                || matches!(
                    low.as_str(),
                    "mista" | "misto" | "mix" | "variada" | "aleatoria" | "aleatória" | "random"
                )
            {
                return None;
            }
            if let Ok(n) = low.parse::<f32>() {
                return Some((n.round() as i64).clamp(0, 3) as usize);
            }
            match low.as_str() {
                "pequena" | "pequeno" | "jovem" | "baixa" | "small" | "arvore_0" | "v0" => Some(0),
                "media" | "média" | "medio" | "médio" | "medium" | "arvore_1" | "v1" => Some(1),
                "alta" | "alto" | "tall" | "arvore_2" | "v2" => Some(2),
                "grande" | "frondosa" | "large" | "arvore_3" | "v3" => Some(3),
                _ => None,
            }
        }
        _ => None,
    }
}

fn safe_param(v: Option<f32>, default: f32, lo: f32, hi: f32) -> f32 {
    let x = v.filter(|x| x.is_finite()).unwrap_or(default);
    x.clamp(lo, hi)
}

fn tree_spot(
    x: f32,
    y: f32,
    z: f32,
    escala: f32,
    fixed: Option<usize>,
    r: &mut Rng,
) -> trees::PlantSpot {
    let v = fixed.unwrap_or_else(|| r.usize(4));
    let s = escala * r.range(0.88, 1.12);
    let yaw = r.range(0.0, 360.0);
    (x, y, z, v.min(3), s, yaw)
}

/// Spots determinísticos do gerador `"arvores"`. Parâmetros JSON (números ou strings numéricas):
/// - `modo`: `"calcadas"` (padrão) ou `"area"`/`"área"`;
/// - `quantidade`: inteiro > 0; omitido/0 calcula pela área (`area`) ou pelo perímetro das
///   calçadas (`calcadas`; ~1 árvore a cada 11 m, teto 64);
/// - `especie`: `"mista"` (padrão) ou `0..=3`/nomes `"pequena"`, `"media"`, `"alta"`, `"grande"`;
/// - `escala`: multiplicador global (padrão 1,0; clamp 0,4..=2,5);
/// - `area_x`, `area_y`: retângulo centrado na origem para `modo = "area"` (padrão 60×60 m);
/// - `colunas`, `filas`, `quarteirao`, `rua`, `avenida`, `praca`: layout da cidade para
///   `calcadas`; se `colunas`/`filas` forem omitidos usa 1×1 quarteirão padrão de 70 m e rua de
///   16 m (os demais campos seguem os defaults/clamps de [`cidade`]). As árvores ficam só no
///   anel de calçada (1,25 m para dentro da borda, nunca no leito da rua nem no lote/prédio/
///   praça), com espaçamento mínimo ~4 m.
pub fn arvores_spots(params: &Value, seed: i64) -> Vec<trees::PlantSpot> {
    let mut r = Rng::from_str(&format!("arvores_layout_{seed}"));
    let fixed = parse_especie(params.get("especie"));
    let escala = safe_param(pget(params, "escala"), 1.0, 0.4, 2.5);
    let qty_spec = pget(params, "quantidade")
        .filter(|x| x.is_finite())
        .map(|x| x.round() as i64)
        .filter(|&n| n > 0)
        .map(|n| n as usize);

    if parse_modo_area(params) {
        let ax = safe_param(pget(params, "area_x"), 60.0, 2.0, 2000.0);
        let ay = safe_param(pget(params, "area_y"), 60.0, 2.0, 2000.0);
        let auto = ((ax * ay) / 150.0).round().max(1.0) as usize;
        let n = qty_spec.unwrap_or(auto).min(200);
        let margin_x = 1.5f32.min(ax * 0.25);
        let margin_y = 1.5f32.min(ay * 0.25);
        let uw = (ax - 2.0 * margin_x).max(0.1);
        let uh = (ay - 2.0 * margin_y).max(0.1);
        let cap = ((uw * uh) / (3.5 * 3.5)).floor().max(1.0) as usize;
        let n = n.min(cap).max(1);
        let cols = (((n as f32 * ax / ay).sqrt().ceil() as usize).max(1)).min(n);
        let rows = ((n + cols - 1) / cols).max(1);
        let cw = uw / cols as f32;
        let ch = uh / rows as f32;
        let mut spots = Vec::with_capacity(n);
        for k in 0..n {
            let ci = k % cols;
            let ri = k / cols;
            let cx = -ax * 0.5 + margin_x + (ci as f32 + 0.5) * cw;
            let cy = -ay * 0.5 + margin_y + (ri as f32 + 0.5) * ch;
            let x =
                (cx + r.range(-0.20, 0.20) * cw).clamp(-ax * 0.5 + margin_x, ax * 0.5 - margin_x);
            let y =
                (cy + r.range(-0.20, 0.20) * ch).clamp(-ay * 0.5 + margin_y, ay * 0.5 - margin_y);
            spots.push(tree_spot(x, y, 0.0, escala, fixed, &mut r));
        }
        return spots;
    }

    // modo calcadas: mesmo grid de ruas/quarteirões da cidade; defaults 1×1 quando omitidos
    let mut p = parse_params(params);
    if params.get("colunas").is_none() {
        p.colunas = 1;
    }
    if params.get("filas").is_none() {
        p.filas = 1;
    }
    let av_gap = if p.avenida > p.rua && p.colunas >= 2 {
        Some((p.colunas / 2 - 1, p.avenida))
    } else {
        None
    };
    let (xs, _) = spans(p.colunas, p.quarteirao, p.rua, av_gap);
    let (ys, _) = spans(p.filas, p.quarteirao, p.rua, None);
    let mut segs: Vec<(V3, V3, V3)> = Vec::new();
    for r_i in 0..p.filas {
        for c_i in 0..p.colunas {
            let (x0, y0, x1, y1) = (xs[c_i].0, ys[r_i].0, xs[c_i].1, ys[r_i].1);
            segs.push(([x0, y0, 0.0], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0]));
            segs.push(([x1, y0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]));
            segs.push(([x1, y1, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
            segs.push(([x0, y1, 0.0], [0.0, -1.0, 0.0], [-1.0, 0.0, 0.0]));
        }
    }
    let along_margin = 2.4f32.min((p.quarteirao * 0.5 - 0.5).max(1.0));
    let usable = (p.quarteirao - 2.0 * along_margin).max(0.5);
    let total_len = usable * segs.len() as f32;
    let auto = ((total_len / 11.0).round().max(1.0) as usize).clamp(1, 64);
    let cap = ((total_len / 4.0).floor().max(1.0) as usize).max(1);
    let n = qty_spec.unwrap_or(auto).min(cap).min(200).max(1);
    let offset = 1.25f32;
    let mut spots = Vec::with_capacity(n);
    let mut k = 0usize;
    let mut acc = 0.0f32;
    for &(o, t, nrm) in &segs {
        let seg_start = acc;
        let seg_end = acc + usable;
        acc = seg_end;
        while k < n {
            let target = (k as f32 + 0.5) * total_len / n as f32;
            if target >= seg_end {
                break;
            }
            let d = along_margin + (target - seg_start).clamp(0.0, usable);
            let bx = o[0] - nrm[0] * offset;
            let by = o[1] - nrm[1] * offset;
            let x = bx + t[0] * d;
            let y = by + t[1] * d;
            spots.push(tree_spot(x, y, 0.15, escala, fixed, &mut r));
            k += 1;
        }
    }
    while k < n && !segs.is_empty() {
        let (o, t, nrm) = segs[k % segs.len()];
        let d = along_margin + usable * 0.5;
        let x = o[0] - nrm[0] * offset + t[0] * d;
        let y = o[1] - nrm[1] * offset + t[1] * d;
        spots.push(tree_spot(x, y, 0.15, escala, fixed, &mut r));
        k += 1;
    }
    spots
}

/// Gerador de cena `"arvores"`/`"vegetacao"`: plantio detalhado determinístico (madeira +
/// cachos de folhas de `assets::trees`, malhas compartilhadas via `Collection`/`InstanceSet`).
pub fn arvores_collection(params: &Value, seed: i64) -> Collection {
    let spots = arvores_spots(params, seed);
    trees::planting_collection("arvores", &spots, seed)
}

/// Midpoint of the street gap between block span `i` and `i + 1` in a span list.
fn span_gap_mid(spans: &[(f32, f32)], i: usize) -> f32 {
    if i + 1 < spans.len() {
        (spans[i].1 + spans[i + 1].0) * 0.5
    } else {
        spans[i].1 + 8.0
    }
}

// =====================================================================================
// People — faithful port of the kit's `source/assets/people.py` (+ `lib/mats/people.py`):
// crowd simulation on the real street plan, 16 CAST variants, walk/idle/alt/sit poses,
// carried objects, birds and drifting paper. Materials are the original `ppl_*`, `bird_*`
// and `litter_*` names. Static snapshot at frame 120 (the tables are baked at 24 fps).
// =====================================================================================

use std::collections::HashMap;

fn cmat(c: [f32; 3]) -> String {
    format!("__const:{:.3},{:.3},{:.3}", sat(c[0]), sat(c[1]), sat(c[2]))
}

fn pick_col(palette: &[[f32; 3]], r: f32) -> [f32; 3] {
    let i = ((r.max(0.0) * palette.len() as f32) as usize).min(palette.len() - 1);
    palette[i]
}

const PPL_TAU: f32 = std::f32::consts::TAU;
const PPL_NW: usize = 20;
const PPL_NI: usize = 3;
const PPL_FR: usize = 242;
const PPL_PER: usize = PPL_NW + 2 * PPL_NI;
const PPL_HZ: f32 = 0.925;
const PPL_HW: f32 = 0.088;
const PPL_THIGH: f32 = 0.425;
const PPL_SHANK: f32 = 0.425;
const PPL_ANK: f32 = 0.080;
const PPL_STRIDE: f32 = 1.42;

fn linspace(a: f32, b: f32, n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![a];
    }
    (0..n)
        .map(|i| a + (b - a) * i as f32 / (n - 1) as f32)
        .collect()
}

fn sign0(x: f32) -> f32 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

fn arr1(v: &[f32], n: usize) -> Vec<f32> {
    if v.len() == n {
        v.to_vec()
    } else if v.len() == 1 {
        vec![v[0]; n]
    } else {
        (0..n).map(|i| v[i % v.len()]).collect()
    }
}

/// `T(0, 0, 1)`-like helper: keep only the 3x3 linear part of a matrix.
fn rot_only(m: Mat4) -> Mat4 {
    let mut a = m.0;
    a[3] = 0.0;
    a[7] = 0.0;
    a[11] = 0.0;
    Mat4(a)
}

fn xf(m: Mat4, q: &[V3]) -> Vec<V3> {
    q.iter().map(|&p| m.point(p)).collect()
}

fn pt(m: Mat4, x: f32, y: f32, z: f32) -> V3 {
    m.point([x, y, z])
}

fn rng_range(r: &mut Rng, a: f32, b: f32) -> f32 {
    a + (b - a) * r.f32()
}

fn rng_normal(r: &mut Rng, mean: f32, sd: f32) -> f32 {
    mean + rng_standard_normal(r) * sd
}

fn rng_norm(r: &mut Rng, sd: f32) -> f32 {
    rng_standard_normal(r) * sd
}

fn rng_choice<T: Copy>(r: &mut Rng, items: &[T]) -> T {
    items[r.usize(items.len())]
}

fn rng_weighted(r: &mut Rng, w: &[f32]) -> usize {
    let total: f32 = w.iter().sum();
    let mut x = r.f32() * total;
    for (i, &wi) in w.iter().enumerate() {
        if x < wi {
            return i;
        }
        x -= wi;
    }
    w.len().saturating_sub(1)
}

fn rng_integers(r: &mut Rng, lo: usize, hi: usize) -> usize {
    if hi <= lo {
        return lo;
    }
    lo + (r.next_u64() as usize) % (hi - lo)
}

/// Marsaglia–Tsang gamma sampler, enough for the Beta(1.2, 2.2) kerb distribution.
fn rng_gamma(r: &mut Rng, shape: f32) -> f32 {
    if shape < 1.0 {
        let u = r.f32().max(1e-7);
        return rng_gamma(r, shape + 1.0) * u.powf(1.0 / shape);
    }
    let d = shape - 1.0 / 3.0;
    let c = 1.0 / (9.0 * d).sqrt();
    loop {
        let x = rng_standard_normal(r);
        let v = 1.0 + c * x;
        if v <= 0.0 {
            continue;
        }
        let v3 = v * v * v;
        let u = r.f32().max(1e-7);
        if u < 1.0 - 0.0331 * x * x * x * x || u.ln() < 0.5 * x * x + d * (1.0 - v3 + v3.ln()) {
            return d * v3;
        }
    }
}

fn rng_standard_normal(r: &mut Rng) -> f32 {
    // Box–Muller (deterministic; only shape matters).
    let u1 = r.f32().max(1e-7);
    let u2 = r.f32();
    (-2.0 * u1.ln()).sqrt() * (PPL_TAU * u2).cos()
}

fn rng_beta(r: &mut Rng, a: f32, b: f32) -> f32 {
    let x = rng_gamma(r, a);
    let y = rng_gamma(r, b);
    x / (x + y).max(1e-9)
}

// ================================================================ lofting primitives

/// `loft(b, rings, mat, rnd, caps, smooth)` — closed skin with metre UVs and ngon caps.
fn loft(
    b: &mut Builder,
    rings: &[Vec<V3>],
    mat: &str,
    rnd: Option<f32>,
    caps: (bool, bool),
    smooth: bool,
) {
    if rings.is_empty() || rings[0].is_empty() {
        return;
    }
    let nr = rings.len();
    let ns = rings[0].len();
    let rndv = rnd.unwrap_or_else(|| b.rnd());
    let mut per_sum = 0.0f32;
    for i in 0..ns {
        let j = (i + 1) % ns;
        for row in rings {
            per_sum += len(sub(row[j], row[i]));
        }
    }
    let per = per_sum / (nr * ns) as f32;
    let mut vcum = vec![0.0f32; nr];
    for k in 1..nr {
        let mut dsum = 0.0f32;
        for i in 0..ns {
            dsum += len(sub(rings[k][i], rings[k - 1][i]));
        }
        vcum[k] = vcum[k - 1] + dsum / ns as f32;
    }
    let mut verts = Vec::with_capacity(nr * ns);
    for row in rings {
        verts.extend_from_slice(row);
    }
    let mut faces = Vec::with_capacity((nr - 1) * ns);
    let mut uvs = Vec::with_capacity((nr - 1) * ns);
    for k in 0..nr - 1 {
        for i in 0..ns {
            let j = (i + 1) % ns;
            faces.push(vec![
                (i + k * ns) as u32,
                (j + k * ns) as u32,
                (j + (k + 1) * ns) as u32,
                (i + (k + 1) * ns) as u32,
            ]);
            let u0 = i as f32 * per;
            let u1 = (i + 1) as f32 * per;
            uvs.push(vec![
                [u0, vcum[k]],
                [u1, vcum[k]],
                [u1, vcum[k + 1]],
                [u0, vcum[k + 1]],
            ]);
        }
    }
    b.add(verts, faces, mat, Some(uvs), Some(rndv), smooth);
    if caps.0 {
        let f: Vec<u32> = (0..ns as u32).rev().collect();
        b.add(rings[0].clone(), vec![f], mat, None, Some(rndv), false);
    }
    if caps.1 {
        let f: Vec<u32> = (0..ns as u32).collect();
        b.add(rings[nr - 1].clone(), vec![f], mat, None, Some(rndv), false);
    }
}

/// `limb`: tube through centres `p` with elliptical radii `ru` (along `side`) and `rw`.
#[allow(clippy::too_many_arguments)]
fn limb(
    b: &mut Builder,
    p: &[V3],
    ru: &[f32],
    rw: &[f32],
    ns: usize,
    mat: &str,
    side: V3,
    rnd: Option<f32>,
    caps: (bool, bool),
    fold: f32,
    seed: f32,
) {
    let n = p.len();
    if n < 2 || ns < 3 {
        return;
    }
    let ru = arr1(ru, n);
    let rw = arr1(rw, n);
    let mut tang = vec![[0.0f32; 3]; n];
    for i in 0..n {
        let t = if i == 0 {
            sub(p[1], p[0])
        } else if i == n - 1 {
            sub(p[n - 1], p[n - 2])
        } else {
            mul(sub(p[i + 1], p[i - 1]), 0.5)
        };
        tang[i] = mul(t, 1.0 / (len(t) + 1e-12));
    }
    let angs: Vec<f32> = (0..ns).map(|j| j as f32 * PPL_TAU / ns as f32).collect();
    let mut rings = Vec::with_capacity(n);
    for q in 0..n {
        let t = tang[q];
        let u0 = sub(side, mul(t, dot(t, side)));
        let u = mul(u0, 1.0 / (len(u0) + 1e-9));
        let w = cross(t, u);
        let mut row = Vec::with_capacity(ns);
        for &a in &angs {
            let k = if fold != 0.0 {
                let qf = q as f32;
                1.0 + fold
                    * ((qf * 2.3 + 2.0 * a + seed).sin() * 0.6
                        + (qf * 3.9 - a * 3.0 + seed * 2.1).sin() * 0.5)
            } else {
                1.0
            };
            let cu = ru[q] * a.cos() * k;
            let sw = rw[q] * a.sin() * k;
            row.push(add(p[q], add(mul(u, cu), mul(w, sw))));
        }
        rings.push(row);
    }
    loft(b, &rings, mat, rnd, caps, true);
}

/// `ball`: ellipsoid (optionally rotated/scaled by the 3x3 part of `m`).
#[allow(clippy::too_many_arguments)]
fn ball(
    b: &mut Builder,
    c: V3,
    r: V3,
    mat: &str,
    ns: usize,
    nr: usize,
    m: Option<Mat4>,
    rnd: Option<f32>,
) {
    let th = linspace(0.05, PI - 0.05, nr);
    let angs: Vec<f32> = (0..ns).map(|i| i as f32 * PPL_TAU / ns as f32).collect();
    let mut rings = Vec::with_capacity(nr);
    for &t in &th {
        let mut row = Vec::with_capacity(ns);
        for &a in &angs {
            let mut q = [
                t.sin() * a.cos() * r[0],
                t.sin() * a.sin() * r[1],
                -t.cos() * r[2],
            ];
            if let Some(mm) = m {
                q = mm.dir(q);
            }
            row.push(add(c, q));
        }
        rings.push(row);
    }
    loft(b, &rings, mat, rnd, (true, true), true);
}

fn ball1(
    b: &mut Builder,
    c: V3,
    r: f32,
    mat: &str,
    ns: usize,
    nr: usize,
    m: Option<Mat4>,
    rnd: Option<f32>,
) {
    ball(b, c, [r, r, r], mat, ns, nr, m, rnd);
}

/// `soft`: pillow-like box with superellipse plan and rounded top/bottom.
#[allow(clippy::too_many_arguments)]
fn soft(
    b: &mut Builder,
    lo: V3,
    hi: V3,
    mat: &str,
    m: Option<Mat4>,
    r: f32,
    n: f32,
    ns: usize,
    rnd: Option<f32>,
) {
    let c = mul(add(lo, hi), 0.5);
    let h = mul(sub(hi, lo), 0.5);
    let f = |x: f32| sign0(x) * x.abs().powf(2.0 / n);
    let ts = [-1.0f32, -0.93, -0.6, 0.0, 0.6, 0.93, 1.0];
    let ss = [
        1.0 - r,
        1.0 - r * 0.35,
        1.0,
        1.02,
        1.0,
        1.0 - r * 0.35,
        1.0 - r,
    ];
    let mut rings = Vec::with_capacity(7);
    for (ti, &t) in ts.iter().enumerate() {
        let mut row = Vec::with_capacity(ns);
        for j in 0..ns {
            let a = j as f32 * PPL_TAU / ns as f32;
            let q = [
                ss[ti] * f(a.cos()) * h[0],
                ss[ti] * f(a.sin()) * h[1],
                t * h[2],
            ];
            let mut q = add(c, q);
            if let Some(mm) = m {
                q = mm.point(q);
            }
            row.push(q);
        }
        rings.push(row);
    }
    loft(b, &rings, mat, rnd, (true, true), true);
}

/// `bez`: P0 -> P1 -> P2 with rounded joints, `n` samples at even arc-length spacing.
fn bez(p0: V3, p1: V3, p2: V3, n: usize, k: f32) -> Vec<V3> {
    let a = add(p1, mul(sub(p0, p1), k));
    let c = add(p1, mul(sub(p2, p1), k));
    let t = linspace(0.0, 1.0, 7);
    let mut q = vec![p0];
    for &tt in &t {
        let s = 1.0 - tt;
        q.push(add(
            add(mul(a, s * s), mul(p1, 2.0 * tt * s)),
            mul(c, tt * tt),
        ));
    }
    q.push(p2);
    let mut s = vec![0.0f32; q.len()];
    for i in 1..q.len() {
        s[i] = s[i - 1] + len(sub(q[i], q[i - 1]));
    }
    let total = s[s.len() - 1];
    let params = linspace(0.0, total, n);
    let mut out = Vec::with_capacity(n);
    let xs = s.clone();
    let ys: [Vec<f32>; 3] = [
        q.iter().map(|v| v[0]).collect(),
        q.iter().map(|v| v[1]).collect(),
        q.iter().map(|v| v[2]).collect(),
    ];
    for &u in &params {
        out.push([
            interp(u, &xs, &ys[0]),
            interp(u, &xs, &ys[1]),
            interp(u, &xs, &ys[2]),
        ]);
    }
    out
}

// ================================================================ skeleton and poses

fn foot(ph: f32) -> ([f32; 2], f32, f32) {
    const DUTY: f32 = 0.60;
    const BALL: f32 = 0.135;
    const HEEL: f32 = -0.060;
    let stance = |p: f32| -> ([f32; 2], f32, f32) {
        let y = PPL_STRIDE * (DUTY / 2.0 - p) - 0.03;
        if p < 0.09 {
            let q = -20.0 * (1.0 - p / 0.09).powf(1.4);
            let a = q.to_radians();
            let h = 0.0 - HEEL;
            (
                [
                    y + HEEL + h * a.cos() + PPL_ANK * a.sin(),
                    PPL_ANK * a.cos() - h * a.sin(),
                ],
                q,
                0.0,
            )
        } else {
            let q = 60.0 * smoothstep(0.30, 0.66, p) / smoothstep(0.30, 0.66, 0.60);
            let a = q.to_radians();
            (
                [
                    y + BALL - BALL * a.cos() + PPL_ANK * a.sin(),
                    PPL_ANK * a.cos() + BALL * a.sin(),
                ],
                q,
                q.min(45.0),
            )
        }
    };
    let ph = ph.rem_euclid(1.0);
    if ph <= DUTY {
        return stance(ph);
    }
    let u = (ph - DUTY) / (1.0 - DUTY);
    let (a, qa, _) = stance(DUTY);
    let (b, qb, _) = stance(0.0);
    let w = smoothstep(0.0, 1.0, u) * 0.6 + u * 0.4;
    let extra = 0.045 * (PI * u).sin() - 0.02 * (PI * (1.0f32).min(u * 2.0)).sin();
    (
        [
            a[0] + (b[0] - a[0]) * w,
            a[1] + (b[1] - a[1]) * u.powf(0.8) + extra,
        ],
        qa + (qb - qa) * smoothstep(0.0, 0.85, u),
        45.0 * (1.0 - smoothstep(0.0, 0.3, u)),
    )
}

fn ik(h: V3, a: V3, pole: V3) -> (V3, V3) {
    let mut d = sub(a, h);
    let mut l = len(d);
    let m = PPL_THIGH + PPL_SHANK - 0.004;
    let mut aa = a;
    if l > m {
        aa = add(h, mul(d, m / l));
        l = m;
    }
    if l < 1e-9 {
        return (h, aa);
    }
    d = mul(sub(aa, h), 1.0 / l);
    let x = (l * l + PPL_THIGH * PPL_THIGH - PPL_SHANK * PPL_SHANK) / (2.0 * l);
    let mut p = sub(pole, mul(d, dot(pole, d)));
    let pl = len(p);
    if pl > 1e-9 {
        p = mul(p, 1.0 / pl);
    } else {
        p = [0.0, 0.0, 1.0];
    }
    (
        add(
            add(h, mul(d, x)),
            mul(p, (PPL_THIGH * PPL_THIGH - x * x).max(0.0).sqrt()),
        ),
        aa,
    )
}

#[derive(Clone, Copy, Debug, Default)]
struct ArmSet {
    gesture: bool,
    crossed: bool,
    pockets: bool,
    phone: bool,
    l: Option<[f32; 4]>,
    r: Option<[f32; 4]>,
    nod: Option<f32>,
}

impl ArmSet {
    fn merge(base: ArmSet, over: ArmSet) -> ArmSet {
        ArmSet {
            gesture: base.gesture || over.gesture,
            crossed: base.crossed || over.crossed,
            pockets: base.pockets || over.pockets,
            phone: base.phone || over.phone,
            l: over.l.or(base.l),
            r: over.r.or(base.r),
            nod: over.nod.or(base.nod),
        }
    }
}

fn ge() -> ArmSet {
    ArmSet {
        gesture: true,
        ..Default::default()
    }
}
fn ph_arm() -> ArmSet {
    ArmSet {
        phone: true,
        ..Default::default()
    }
}
fn cr() -> ArmSet {
    ArmSet {
        crossed: true,
        ..Default::default()
    }
}
fn pk() -> ArmSet {
    ArmSet {
        pockets: true,
        ..Default::default()
    }
}
fn arm_l(a: [f32; 4]) -> ArmSet {
    ArmSet {
        l: Some(a),
        ..Default::default()
    }
}
fn arm_r(a: [f32; 4]) -> ArmSet {
    ArmSet {
        r: Some(a),
        ..Default::default()
    }
}
fn arm_lr(l: [f32; 4], r: [f32; 4]) -> ArmSet {
    ArmSet {
        l: Some(l),
        r: Some(r),
        ..Default::default()
    }
}

#[derive(Clone, Copy, Debug)]
struct Cast {
    f: f32,
    h: f32,
    top: &'static str,
    shw: f32,
    seed: f32,
    tie: bool,
    hair: &'static str,
    hat: Option<&'static str>,
    carry: (Option<&'static str>, Option<&'static str>),
    grip: [bool; 2],
    arms: ArmSet,
    idle_arms: ArmSet,
    alt_arms: ArmSet,
    hem: Option<f32>,
    them: Option<f32>,
    girth: f32,
    lean: f32,
    swing: f32,
    legs: &'static str,
    boot: f32,
    pack: Option<f32>,
    sling: i32,
    skirt: Option<f32>,
    flare: Option<f32>,
    scarf: bool,
    cup: bool,
    stroller: bool,
    suitcase: bool,
    dog: bool,
    glasses: bool,
    phone: bool,
    sole: &'static str,
    head: f32,
    look: f32,
    chin: f32,
    sway: f32,
    vee: Option<bool>,
}

fn cast_base(f: f32, h: f32, top: &'static str) -> Cast {
    Cast {
        f,
        h,
        top,
        shw: if f != 0.0 { 0.160 } else { 0.182 },
        seed: 0.0,
        tie: false,
        hair: "short",
        hat: None,
        carry: (None, None),
        grip: [false, false],
        arms: ArmSet::default(),
        idle_arms: ArmSet::default(),
        alt_arms: ArmSet::default(),
        hem: None,
        them: None,
        girth: 1.0,
        lean: 3.0,
        swing: 25.0,
        legs: "trouser",
        boot: 0.0,
        pack: None,
        sling: 0,
        skirt: None,
        flare: None,
        scarf: false,
        cup: false,
        stroller: false,
        suitcase: false,
        dog: false,
        glasses: false,
        phone: false,
        sole: "ppl_sole",
        head: 1.0,
        look: 0.0,
        chin: 0.0,
        sway: 1.0,
        vee: None,
    }
}

fn cast_table() -> Vec<Cast> {
    let mut c = Vec::with_capacity(16);
    // 0 — office man with briefcase
    let mut v = cast_base(0.0, 1.80, "blazer");
    v.seed = 20.6;
    v.tie = true;
    v.hair = "short";
    v.carry = (None, Some("brief"));
    v.grip = [false, true];
    v.arms = arm_r([0.35, 5.0, 12.0, 5.0]);
    v.idle_arms = ge();
    v.alt_arms = ph_arm();
    v.sole = "ppl_black";
    c.push(v);
    // 1 — long overcoat, closed umbrella
    let mut v = cast_base(0.0, 1.82, "coat");
    v.seed = 21.74;
    v.hem = Some(0.46);
    v.scarf = true;
    v.hair = "short";
    v.carry = (None, Some("umbrella"));
    v.grip = [false, true];
    v.arms = arm_r([0.5, 6.0, 14.0, 5.0]);
    v.idle_arms = pk();
    v.alt_arms = ge();
    v.girth = 1.06;
    c.push(v);
    // 2 — hoodie, backpack
    let mut v = cast_base(0.0, 1.77, "hoodie");
    v.seed = 18.39;
    v.legs = "jeans";
    v.hair = "curly";
    v.pack = Some(1.0);
    v.sole = "ppl_sole_white";
    v.idle_arms = ph_arm();
    v.alt_arms = pk();
    c.push(v);
    // 3 — T-shirt, looking at phone
    let mut v = cast_base(0.0, 1.75, "tee");
    v.seed = 21.25;
    v.legs = "jeans";
    v.hair = "crop";
    v.glasses = true;
    v.arms = arm_r([30.0, 4.0, 104.0, 24.0]);
    v.arms.nod = Some(-20.0);
    v.phone = true;
    v.grip = [false, true];
    v.idle_arms = ph_arm();
    v.alt_arms = ge();
    v.sole = "ppl_sole_white";
    c.push(v);
    // 4 — puffer, beanie, coffee
    let mut v = cast_base(0.0, 1.78, "puffer");
    v.seed = 22.46;
    v.legs = "jeans";
    v.hat = Some("beanie");
    v.hair = "crop";
    v.cup = true;
    v.arms = arm_r([14.0, 8.0, 96.0, 14.0]);
    v.grip = [false, true];
    v.idle_arms = pk();
    v.alt_arms = arm_r([24.0, 8.0, 104.0, 16.0]);
    v.boot = 0.06;
    v.girth = 1.05;
    c.push(v);
    // 5 — bomber, cap, paper bag
    let mut v = cast_base(0.0, 1.74, "jacket");
    v.seed = 22.18;
    v.legs = "trouser";
    v.hat = Some("cap");
    v.hair = "crop";
    v.carry = (Some("shop"), None);
    v.grip = [true, false];
    v.arms = arm_l([0.4, 8.0, 12.0, 5.0]);
    v.idle_arms = ge();
    v.alt_arms = cr();
    v.sole = "ppl_sole_white";
    v.girth = 1.14;
    c.push(v);
    // 6 — long coat, long hair, handbag
    let mut v = cast_base(1.0, 1.68, "coat");
    v.seed = 19.76;
    v.hem = Some(0.42);
    v.legs = "tights";
    v.hair = "long";
    v.sling = -1;
    v.boot = 0.20;
    v.idle_arms = ge();
    v.alt_arms = ph_arm();
    v.flare = Some(0.055);
    c.push(v);
    // 7 — blazer and pencil skirt
    let mut v = cast_base(1.0, 1.66, "blazer");
    v.seed = 20.62;
    v.them = Some(0.86);
    v.legs = "bare";
    v.skirt = Some(0.54);
    v.hair = "bun";
    v.sling = 1;
    v.idle_arms = ph_arm();
    v.alt_arms = cr();
    v.swing = 20.0;
    v.sole = "ppl_black";
    c.push(v);
    // 8 — summer dress, wide hat
    let mut v = cast_base(1.0, 1.67, "dress");
    v.seed = 21.69;
    v.hem = Some(0.40);
    v.legs = "bare";
    v.hair = "long";
    v.hat = Some("brim");
    v.flare = Some(0.11);
    v.carry = (None, Some("shop_w"));
    v.grip = [false, true];
    v.arms = arm_r([0.4, 8.0, 14.0, 5.0]);
    v.idle_arms = ge();
    v.alt_arms = pk();
    c.push(v);
    // 9 — short puffer, leggings, coffee
    let mut v = cast_base(1.0, 1.65, "puffer");
    v.seed = 20.55;
    v.legs = "slim";
    v.hair = "pony";
    v.cup = true;
    v.arms = arm_r([16.0, 8.0, 98.0, 16.0]);
    v.grip = [false, true];
    v.idle_arms = arm_r([22.0, 8.0, 102.0, 16.0]);
    v.alt_arms = ge();
    v.sole = "ppl_sole_white";
    v.them = Some(0.90);
    c.push(v);
    // 10 — shopping bags
    let mut v = cast_base(1.0, 1.63, "sweater");
    v.seed = 19.41;
    v.legs = "jeans";
    v.hair = "bob";
    v.carry = (Some("shop_acc"), Some("shop"));
    v.grip = [true, true];
    v.arms = arm_lr([0.35, 11.0, 10.0, 4.0], [0.35, 11.0, 10.0, 4.0]);
    v.idle_arms = ArmSet::default();
    v.alt_arms = pk();
    v.boot = 0.10;
    c.push(v);
    // 11 — old man, flat cap, stick
    let mut v = cast_base(0.0, 1.71, "jacket");
    v.seed = 22.97;
    v.hat = Some("flat");
    v.hair = "short";
    v.them = Some(0.80);
    v.carry = (None, Some("cane"));
    v.grip = [false, true];
    v.arms = arm_r([16.0, 8.0, 26.0, 4.0]);
    v.idle_arms = arm_r([14.0, 8.0, 26.0, 4.0]);
    v.alt_arms = arm_r([14.0, 8.0, 26.0, 4.0]);
    v.swing = 14.0;
    v.girth = 1.16;
    v.lean = 7.0;
    c.push(v);
    // 12 — child with school bag
    let mut v = cast_base(0.0, 1.22, "hoodie");
    v.seed = 16.54;
    v.legs = "jeans";
    v.hair = "short";
    v.pack = Some(0.86);
    v.head = 1.26;
    v.swing = 32.0;
    v.idle_arms = ge();
    v.alt_arms = pk();
    v.sole = "ppl_sole_white";
    c.push(v);
    // 13 — stroller
    let mut v = cast_base(1.0, 1.68, "jacket");
    v.seed = 19.76;
    v.legs = "jeans";
    v.hair = "pony";
    v.stroller = true;
    v.grip = [true, true];
    v.arms = arm_lr([16.0, 5.0, 62.0, 8.0], [16.0, 5.0, 62.0, 8.0]);
    v.idle_arms = ArmSet::default();
    v.alt_arms = ArmSet::default();
    v.sole = "ppl_sole_white";
    c.push(v);
    // 14 — dog walker
    let mut v = cast_base(0.0, 1.79, "sweater");
    v.seed = 20.53;
    v.legs = "jeans";
    v.hair = "short";
    v.dog = true;
    v.grip = [false, true];
    v.arms = arm_r([26.0, 10.0, 30.0, 0.0]);
    v.idle_arms = ArmSet::default();
    v.alt_arms = ArmSet::default();
    v.boot = 0.06;
    c.push(v);
    // 15 — suitcase
    let mut v = cast_base(1.0, 1.70, "coat");
    v.seed = 21.9;
    v.hem = Some(0.60);
    v.legs = "slim";
    v.hair = "bob";
    v.scarf = true;
    v.suitcase = true;
    v.grip = [false, true];
    v.arms = arm_r([-24.0, 9.0, 8.0, 0.0]);
    v.idle_arms = arm_r([-20.0, 9.0, 8.0, 0.0]);
    v.alt_arms = arm_r([-20.0, 9.0, 8.0, 0.0]);
    v.boot = 0.16;
    c.push(v);
    c
}

#[derive(Clone)]
struct Pose {
    kind: &'static str,
    mp: Mat4,
    mc: Mat4,
    mh: Mat4,
    legs: [(V3, V3, V3, f32, f32, f32); 2],
    arms: [(V3, V3, V3, Mat4, f32); 2],
}

#[allow(unused_assignments)]
fn pose(kind: &'static str, i: usize, v: &Cast) -> Pose {
    let mut x = [-0.062f32, 0.062];
    let mut feet = [([0.0f32; 2], 0.0f32, 0.0f32); 2];
    let yaw;
    let roll;
    let lat;
    let lean;
    let chest;
    let mut hz;
    let mut head = (0.0f32, 0.0f32);
    let mut arms = [[0.0f32; 4], [0.0f32; 4]];
    if kind == "walk" {
        let ph = i as f32 / PPL_NW as f32;
        let c = (PPL_TAU * ph).cos();
        let s = (PPL_TAU * ph).sin();
        feet = [foot(ph), foot(ph + 0.5)];
        x = [-0.062, 0.062];
        let bob = -0.022 * (2.0 * PPL_TAU * (ph - 0.02)).cos() - 0.004;
        yaw = -6.0 * c;
        roll = 3.5 * s * v.sway;
        lat = -0.018 * s * v.sway;
        lean = v.lean;
        chest = 9.0 * c;
        let arm = v.swing;
        arms = [
            [-arm * c - 3.0, 7.0, 22.0 + 14.0 * (-c).max(0.0), 12.0],
            [arm * c - 3.0, 7.0, 22.0 + 14.0 * c.max(0.0), 12.0],
        ];
        head = (2.0 * s, -4.0);
        hz = PPL_HZ + bob - 0.012;
        for (fi, &xx) in feet.iter().zip(x.iter()) {
            let _ = xx;
            let reach = ((PPL_THIGH + PPL_SHANK - 0.006).powi(2) - fi.0[0] * fi.0[0]).max(0.1);
            let h = fi.0[1] + reach.sqrt() + 0.03;
            hz = hz.min(h);
        }
    } else if kind == "sit" {
        let fx = i as f32;
        feet = [
            ([0.40 + 0.06 * fx, PPL_ANK], 0.0, 0.0),
            ([0.44 - 0.12 * fx, PPL_ANK], 0.0, 0.0),
        ];
        x = [-0.11, 0.11];
        yaw = 0.0;
        roll = 0.0;
        lat = 0.0;
        lean = if i == 0 { 6.0 } else { 14.0 };
        chest = 0.0;
        hz = 0.45 + 0.115;
        arms = [[38.0, 8.0, 48.0, 30.0], [42.0, 8.0, 46.0 + 40.0 * fx, 30.0]];
        head = (14.0 - 28.0 * fx, -12.0 - 14.0 * fx);
    } else {
        let k = ((i as f32 / (PPL_NI as f32 - 1.0) - 0.5) * PI).sin();
        let alt = kind == "alt";
        feet = [([0.03, PPL_ANK], 0.0, 0.0), ([-0.05, PPL_ANK], 0.0, 0.0)];
        x = [-0.105, 0.12];
        yaw = 2.0 * k;
        roll = 2.5 + 1.5 * k;
        lat = 0.018 + 0.012 * k;
        lean = 1.0;
        chest = 3.0 * k;
        hz = PPL_HZ - 0.012;
        head = (9.0 * k, -5.0);
        arms = [
            [2.0 + 2.0 * k, 8.0, 16.0, 14.0],
            [4.0 - 2.0 * k, 8.0, 18.0, 14.0],
        ];
        let w = ArmSet::merge(v.arms, if alt { v.alt_arms } else { v.idle_arms });
        if w.gesture {
            arms[1] = [24.0 + 12.0 * k, 12.0, 82.0 + 22.0 * k, 10.0 - 25.0 * k];
        }
        if w.crossed {
            arms = [[24.0, 4.0, 92.0, 62.0], [20.0, 4.0, 96.0, 66.0]];
        }
        if w.pockets {
            arms = [[-14.0, 16.0, 34.0, 22.0], [-14.0, 16.0, 34.0, 22.0]];
        }
        if w.phone {
            arms[1] = [30.0, 4.0, 108.0, 26.0];
            head = (3.0 * k, -24.0);
        }
    }
    let merged = if kind == "walk" || kind == "sit" {
        v.arms
    } else if kind == "alt" {
        ArmSet::merge(v.arms, v.alt_arms)
    } else {
        ArmSet::merge(v.arms, v.idle_arms)
    };
    if kind != "sit" {
        let hold = [merged.l, merged.r];
        for s in 0..2 {
            if let Some(h) = hold[s] {
                if !(kind == "alt" && merged.phone && s == 1) {
                    arms[s] = h;
                }
            }
        }
    }
    if let Some(nod) = merged.nod {
        head.1 = nod;
    }
    let cy = if kind == "sit" { -0.02 } else { 0.0 };
    let mp = Mat4::t(lat, cy, hz)
        .mul(Mat4::r(yaw, 2))
        .mul(Mat4::r(roll, 1))
        .mul(Mat4::t(0.0, 0.0, -PPL_HZ));
    let mc = Mat4::t(lat * 0.55, cy, hz - PPL_HZ)
        .mul(Mat4::t(0.0, 0.0, 1.0))
        .mul(Mat4::r(chest, 2))
        .mul(Mat4::r(-lean, 0))
        .mul(Mat4::r(-roll * 0.5, 1))
        .mul(Mat4::t(0.0, 0.0, -1.0));
    let nk = pt(mc, 0.0, -0.018, 1.49);
    let mh = Mat4::tv(nk)
        .mul(Mat4::r(head.0 + v.look, 2))
        .mul(Mat4::r(head.1 + v.chin, 0))
        .mul(Mat4::t(0.0, 0.018, -1.49));
    let mut legs = [(nk, nk, nk, 0.0, 0.0, 0.0); 2];
    for idx in 0..2 {
        let sd = if idx == 0 { -1.0 } else { 1.0 };
        let h = pt(mp, sd * PPL_HW, 0.0, PPL_HZ);
        let pole = [sd * 0.10, 1.0, if kind == "sit" { 1.4 } else { 0.12 }];
        let target = [
            x[idx],
            feet[idx].0[0] + if kind == "sit" { cy } else { 0.0 },
            feet[idx].0[1],
        ];
        let (k, a3) = ik(h, target, pole);
        legs[idx] = (h, k, a3, feet[idx].1, feet[idx].2, sd);
    }
    let mut parms = [(nk, nk, nk, Mat4::IDENTITY, 1.0); 2];
    let shw = v.shw;
    let shz = 1.405;
    for idx in 0..2 {
        let sd = if idx == 0 { -1.0 } else { 1.0 };
        let [a, ab, fl, inr] = arms[idx];
        let m = mc
            .mul(Mat4::t(sd * shw, -0.012, shz))
            .mul(Mat4::r(-sd * ab, 1))
            .mul(Mat4::r(a, 0));
        let e = pt(m, 0.0, 0.0, -0.285);
        let m2a = m.mul(Mat4::r(sd * inr, 2));
        let m2 = Mat4::tv(e).mul(rot_only(m2a)).mul(Mat4::r(fl, 0));
        let s0 = pt(m, 0.0, 0.0, 0.0);
        let w = pt(m2, 0.0, 0.0, -0.245);
        parms[idx] = (s0, e, w, m2, sd);
    }
    Pose {
        kind,
        mp,
        mc,
        mh,
        legs,
        arms: parms,
    }
}
// ================================================================ body surfaces

const PPL_Z: [f32; 14] = [
    0.780, 0.83, 0.90, 0.97, 1.05, 1.13, 1.22, 1.30, 1.37, 1.415, 1.445, 1.470, 1.495, 1.56,
];
const PPL_CY: [f32; 14] = [
    0.0, 0.0, -0.006, -0.004, 0.0, 0.002, 0.004, 0.004, 0.0, -0.008, -0.014, -0.018, -0.018, -0.010,
];
const PPL_RX: [f32; 14] = [
    0.110, 0.165, 0.176, 0.165, 0.150, 0.156, 0.170, 0.184, 0.188, 0.176, 0.140, 0.092, 0.062,
    0.056,
];
const PPL_RF: [f32; 14] = [
    0.085, 0.112, 0.118, 0.112, 0.104, 0.108, 0.116, 0.122, 0.108, 0.092, 0.076, 0.062, 0.054,
    0.052,
];
const PPL_RB: [f32; 14] = [
    0.090, 0.120, 0.132, 0.112, 0.096, 0.098, 0.108, 0.114, 0.106, 0.092, 0.076, 0.062, 0.054,
    0.052,
];

fn profile3(v: &Cast) -> ([f32; 14], [f32; 14], [f32; 14]) {
    let mut rx = PPL_RX;
    let mut rf = PPL_RF;
    let mut rb = PPL_RB;
    if v.f != 0.0 {
        let fx = [
            1.02, 1.06, 1.07, 1.0, 0.88, 0.88, 0.90, 0.90, 0.90, 0.90, 0.92, 0.9, 0.86, 0.84,
        ];
        let ff = [
            1.0, 1.0, 1.0, 0.95, 0.90, 0.93, 1.07, 1.14, 1.05, 0.96, 0.92, 0.9, 0.86, 0.84,
        ];
        let fb = [
            1.03, 1.08, 1.08, 1.0, 0.92, 0.9, 0.88, 0.88, 0.9, 0.92, 0.92, 0.9, 0.86, 0.84,
        ];
        for i in 0..14 {
            rx[i] *= fx[i];
            rf[i] *= ff[i];
            rb[i] *= fb[i];
        }
    }
    let g = v.girth;
    let gg = [
        0.8, 0.9, 1.0, 1.2, 1.4, 1.4, 1.2, 0.9, 0.7, 0.5, 0.3, 0.2, 0.2, 0.2,
    ];
    for i in 0..14 {
        let m = 1.0 + (g - 1.0) * gg[i];
        rx[i] *= m;
        rf[i] *= m;
        rb[i] *= m;
    }
    (rx, rf, rb)
}

fn skin(p: &Pose, q: &[V3]) -> Vec<V3> {
    q.iter()
        .map(|&pt0| {
            let w = smoothstep(0.96, 1.16, pt0[2]);
            let a = p.mp.point(pt0);
            let b = p.mc.point(pt0);
            lerp3(a, b, w)
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn torso_ring(
    v: &Cast,
    zs: &[f32],
    offs: &[Vec<f32>],
    ns: usize,
    ang: Option<&[f32]>,
) -> Vec<Vec<V3>> {
    let (rx, rf, rb) = profile3(v);
    let default_a: Vec<f32> = if ang.is_none() {
        (0..ns).map(|i| i as f32 * PPL_TAU / ns as f32).collect()
    } else {
        Vec::new()
    };
    let zx = &PPL_Z;
    let mut out = Vec::with_capacity(zs.len());
    for (row, &z) in zs.iter().enumerate() {
        let rxv = interp(z, zx, &rx);
        let rfv = interp(z, zx, &rf);
        let rbv = interp(z, zx, &rb);
        let cy = interp(z, zx, &PPL_CY);
        let aa: &[f32] = ang.unwrap_or(&default_a);
        let mut ring = Vec::with_capacity(aa.len());
        for (j, &a) in aa.iter().enumerate() {
            let c = a.cos();
            let s = a.sin();
            let e = 0.86f32;
            let sx = sign0(c) * c.abs().powf(e);
            let sy = sign0(s) * s.abs().powf(e);
            let off = offs[row][j.min(offs[row].len() - 1)];
            let y = cy + if s > 0.0 { rfv + off } else { rbv + off } * sy;
            ring.push([(rxv + off) * sx, y, z]);
        }
        out.push(ring);
    }
    out
}

fn rows_off(vals: &[f32], ns: usize) -> Vec<Vec<f32>> {
    vals.iter().map(|&v| vec![v; ns]).collect()
}

#[allow(clippy::too_many_arguments)]
fn torso(
    b: &mut Builder,
    p: &Pose,
    v: &Cast,
    mat: &str,
    hem: f32,
    top: f32,
    off: f32,
    puff: f32,
    ns: usize,
    fold: f32,
    seed: f32,
    rnd: Option<f32>,
) {
    let n = if puff != 0.0 { 26 } else { 15 };
    let zs = linspace(hem, top, n);
    let ang: Vec<f32> = (0..ns).map(|j| j as f32 * PPL_TAU / ns as f32).collect();
    let mut d = vec![vec![0.0f32; ns]; n];
    for i in 0..n {
        let z = zs[i];
        let o =
            off - off * 0.75 * smoothstep(top - 0.07, top, z) + 0.014 * smoothstep(1.06, 0.92, z);
        let fade = 1.0 - smoothstep(1.36, 1.44, z);
        for j in 0..ns {
            let a = ang[j];
            let mut val = o + fold
                * ((3.0 * a + z * 17.0 + seed).sin()
                    + 0.8 * (5.0 * a - z * 31.0 + seed * 3.0).sin())
                * fade;
            if puff != 0.0 {
                val += puff
                    * ((PI * (z - hem) / 0.078).sin().abs().powf(0.6) - 0.6)
                    * (1.0 - smoothstep(1.42, 1.46, z));
            }
            d[i][j] = val;
        }
    }
    let mut rings = Vec::with_capacity(n + 1);
    let mut d0 = d[0].clone();
    for x in &mut d0 {
        *x -= 0.012;
    }
    rings.extend(torso_ring(v, &zs[..1], &[d0], ns, None));
    rings.extend(torso_ring(v, &zs, &d, ns, None));
    let mut flat = Vec::new();
    for row in &rings {
        flat.extend_from_slice(row);
    }
    let skinned = skin(p, &flat);
    let mut srings = Vec::with_capacity(rings.len());
    let mut it = skinned.chunks(ns);
    while let Some(ch) = it.next() {
        srings.push(ch.to_vec());
    }
    loft(b, &srings, mat, rnd, (true, true), true);
}

#[allow(clippy::too_many_arguments)]
fn skirt(
    b: &mut Builder,
    p: &Pose,
    v: &Cast,
    mat: &str,
    ztop: f32,
    hem: f32,
    off: f32,
    flare: f32,
    ns: usize,
    fold: f32,
    kf: f32,
    seed: f32,
    rnd: Option<f32>,
) {
    let n = 12usize;
    let ts = linspace(0.0, 1.0, n);
    let z0: Vec<f32> = ts.iter().map(|&u| ztop + (hem - ztop) * u).collect();
    let ang: Vec<f32> = (0..ns).map(|j| j as f32 * PPL_TAU / ns as f32).collect();
    let nx: Vec<f32> = ang.iter().map(|a| a.cos()).collect();
    let ny: Vec<f32> = ang.iter().map(|a| a.sin()).collect();
    let mut out: Vec<Vec<V3>> = Vec::with_capacity(n);
    for (row, &u) in ts.iter().enumerate() {
        let z = z0[row];
        let o = off - 0.010 * (1.0 - smoothstep(0.10, 0.30, u));
        let base0 = torso_ring(v, &[z.max(0.84)], &[vec![o; ns]], ns, None);
        let mut base = skin(p, &base0[0]);
        for q in &mut base {
            q[2] += 0.0f32.min(z - 0.84);
        }
        let r = interp(u, &[0.0, 0.5, 1.0], &[0.112, 0.104, 0.082]) + off;
        let zz: f32 = base.iter().map(|q| q[2]).sum::<f32>() / ns as f32;
        let mut h = Vec::with_capacity(2);
        for leg in &p.legs {
            let (hh, kk, aa) = (leg.0, leg.1, leg.2);
            let (pp, qq) = if zz > kk[2] { (hh, kk) } else { (kk, aa) };
            let k = ((pp[2] - zz) / (pp[2] - qq[2]).max(1e-3)).clamp(0.0, 1.0);
            let cc = add(pp, mul(sub(qq, pp), k));
            let mut hv = Vec::with_capacity(ns);
            for j in 0..ns {
                hv.push([
                    cc[0] + nx[j] * r,
                    cc[1] + ny[j] * r,
                    nx[j] * cc[0] + ny[j] * cc[1],
                ]);
            }
            h.push(hv);
        }
        let mut hull = Vec::with_capacity(ns);
        for j in 0..ns {
            let pick = h[0][j][2] >= h[1][j][2];
            if pick {
                hull.push([h[0][j][0], h[0][j][1], base[j][2]]);
            } else {
                hull.push([h[1][j][0], h[1][j][1], base[j][2]]);
            }
        }
        for _ in 0..2 {
            let prev = hull.clone();
            for j in 0..ns {
                let jp = (j + ns - 1) % ns;
                let jn = (j + 1) % ns;
                hull[j][0] = (prev[jp][0] + 2.0 * prev[j][0] + prev[jn][0]) / 4.0;
                hull[j][1] = (prev[jp][1] + 2.0 * prev[j][1] + prev[jn][1]) / 4.0;
            }
        }
        let w = smoothstep(0.05, 0.55, u);
        let mut qrow = Vec::with_capacity(ns);
        for j in 0..ns {
            let mut q = lerp3(base[j], hull[j], w);
            q[2] = base[j][2];
            let f = flare * u.powf(1.2)
                + fold
                    * u
                    * ((kf * ang[j] + seed + 1.2 * u).sin()
                        + 0.6 * ((kf - 4.0) * ang[j] + seed * 2.0 - 2.0 * u).sin());
            qrow.push([q[0] + nx[j] * f, q[1] + ny[j] * f, q[2]]);
        }
        out.push(qrow);
    }
    let lo0 = out[n - 1].clone();
    let m = [
        lo0.iter().map(|q| q[0]).sum::<f32>() / ns as f32,
        lo0.iter().map(|q| q[1]).sum::<f32>() / ns as f32,
        lo0.iter().map(|q| q[2]).sum::<f32>() / ns as f32,
    ];
    let lo: Vec<V3> = lo0
        .iter()
        .map(|&q| {
            [
                m[0] + (q[0] - m[0]) * 0.90,
                m[1] + (q[1] - m[1]) * 0.90,
                m[2] + (q[2] - m[2]) * 0.90 + 0.03,
            ]
        })
        .collect();
    let mut rings = out;
    rings.push(lo);
    rings.reverse();
    loft(b, &rings, mat, rnd, (true, false), true);
}

const PPL_SK: [(f32, f32, f32, f32); 11] = [
    (1.508, 0.022, 0.070, 0.020),
    (1.522, 0.040, 0.084, -0.010),
    (1.545, 0.056, 0.090, -0.030),
    (1.575, 0.066, 0.0945, -0.062),
    (1.605, 0.0715, 0.0955, -0.084),
    (1.635, 0.0745, 0.0945, -0.094),
    (1.665, 0.076, 0.0930, -0.097),
    (1.695, 0.0735, 0.0875, -0.092),
    (1.720, 0.064, 0.073, -0.077),
    (1.740, 0.046, 0.050, -0.054),
    (1.752, 0.020, 0.020, -0.024),
];

fn skull(grow: f32, ns: usize, zs: Option<&[f32]>) -> (Vec<Vec<V3>>, Vec<f32>) {
    let default_z: Vec<f32> = PPL_SK.iter().map(|r| r.0).collect();
    let z = zs.unwrap_or(&default_z);
    let angs: Vec<f32> = (0..ns).map(|i| i as f32 * PPL_TAU / ns as f32).collect();
    let skz: Vec<f32> = PPL_SK.iter().map(|r| r.0).collect();
    let skrx: Vec<f32> = PPL_SK.iter().map(|r| r.1).collect();
    let skyf: Vec<f32> = PPL_SK.iter().map(|r| r.2).collect();
    let skyb: Vec<f32> = PPL_SK.iter().map(|r| r.3).collect();
    let mut q = Vec::with_capacity(z.len());
    for &zz in z {
        let rx = interp(zz, &skz, &skrx);
        let yf = interp(zz, &skz, &skyf);
        let yb = interp(zz, &skz, &skyb);
        let cy = if zz < 1.56 { yf * 0.45 } else { 0.0 };
        let mut row = Vec::with_capacity(ns);
        for &a in &angs {
            let c = a.cos();
            let s = a.sin();
            let y = if s > 0.0 {
                cy + (yf - cy + grow) * s
            } else {
                cy + (cy - yb + grow) * s
            };
            row.push([(rx + grow) * c, y, zz]);
        }
        q.push(row);
    }
    (q, angs)
}

fn head(b: &mut Builder, p: &Pose, v: &Cast) {
    let hs = v.head;
    let m =
        p.mh.mul(Mat4::t(0.0, 0.01, 1.50))
            .mul(Mat4::s(hs, hs, hs))
            .mul(Mat4::t(0.0, 0.0, -1.50));
    let neck = [
        pt(p.mc, 0.0, -0.022, 1.43),
        pt(p.mc, 0.0, -0.016, 1.49),
        pt(m, 0.0, -0.004, 1.545),
        pt(m, 0.0, 0.004, 1.575),
    ];
    limb(
        b,
        &neck,
        &[0.060, 0.052, 0.050, 0.048],
        &[0.060, 0.053, 0.054, 0.052],
        12,
        "ppl_skin",
        [1.0, 0.0, 0.0],
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    let (q, _) = skull(0.0, 14, None);
    let qf: Vec<V3> = q.iter().flatten().copied().collect();
    // regroup into rings for loft
    let qrings: Vec<Vec<V3>> = q.iter().map(|r| r.clone()).collect();
    let _ = qf;
    let skinned_rings: Vec<Vec<V3>> = qrings
        .iter()
        .map(|r| r.iter().map(|&pt0| m.point(pt0)).collect())
        .collect();
    loft(b, &skinned_rings, "ppl_skin", Some(0.5), (true, true), true);
    let nose_local = [
        [-0.013, 0.088, 1.588],
        [0.013, 0.088, 1.588],
        [0.0, 0.116, 1.592],
        [0.0, 0.090, 1.640],
    ];
    b.add(
        xf(m, &nose_local),
        vec![vec![0, 1, 2], vec![1, 3, 2], vec![3, 0, 2]],
        "ppl_skin",
        None,
        Some(0.5),
        true,
    );
    for s in [-1.0f32, 1.0] {
        ball(
            b,
            pt(m, s * 0.076, -0.006, 1.612),
            [0.010, 0.020, 0.031],
            "ppl_skin",
            7,
            5,
            Some(m),
            Some(0.5),
        );
    }
    let mouth = [
        [-0.026, 0.0945, 1.555],
        [0.026, 0.0945, 1.555],
        [0.024, 0.0955, 1.564],
        [-0.024, 0.0955, 1.564],
    ];
    b.add(
        xf(m, &mouth),
        vec![vec![0, 1, 2, 3]],
        if v.f != 0.0 { "ppl_red" } else { "ppl_leather" },
        None,
        Some(0.5),
        false,
    );
    let st = v.hair;
    let hat = v.hat;
    if st != "bald" {
        let zs = linspace(1.545, 1.748, 9);
        let th: f32 = match st {
            "short" => 0.011,
            "crop" => 0.006,
            "afro" => 0.050,
            "curly" => 0.030,
            _ => 0.019,
        };
        let (q0, angs) = skull(0.0, 16, Some(&zs));
        let mut q = q0;
        let mut g = vec![vec![0.0f32; 16]; zs.len()];
        for (ri, &z) in zs.iter().enumerate() {
            for (ci, &a) in angs.iter().enumerate() {
                let s_ = a.sin();
                let line = if th < 0.04 {
                    if s_ > 0.0 {
                        interp(
                            s_.abs(),
                            &[0.0, 0.35, 0.8, 1.0],
                            &[1.60, 1.645, 1.69, 1.695],
                        )
                    } else {
                        interp(-s_, &[0.0, 0.5, 1.0], &[1.60, 1.56, 1.535])
                    }
                } else if s_ > 0.0 {
                    interp(s_, &[0.0, 0.4, 1.0], &[1.60, 1.65, 1.695])
                } else {
                    1.55
                };
                let cov = smoothstep(-0.012, 0.010, z - line);
                let lump = 1.0
                    + (if st == "afro" || st == "curly" {
                        0.35
                    } else {
                        0.22
                    }) * (a * 5.0 + z * 60.0).sin()
                        * (z * 90.0 + a * 3.0).sin();
                g[ri][ci] = if cov > 0.0 {
                    -0.010 + cov * (0.010 + th * lump)
                } else {
                    -0.010
                };
                let nvec = [a.cos(), a.sin(), smoothstep(1.68, 1.75, z)];
                q[ri][ci] = add(q[ri][ci], mul(nvec, g[ri][ci]));
            }
        }
        let rings: Vec<Vec<V3>> = q
            .iter()
            .map(|r| r.iter().map(|&q0| m.point(q0)).collect())
            .collect();
        loft(b, &rings, "ppl_hair", Some(0.5), (true, true), true);
        ball(
            b,
            pt(m, 0.0, -0.006, 1.732),
            [0.052 + th, 0.062 + th, 0.016 + th * 0.75],
            "ppl_hair",
            12,
            6,
            Some(m),
            Some(0.5),
        );
    }
    if st == "long" || st == "bob" {
        let long = st == "long";
        let e = if long { 1.30 } else { 1.50 };
        let mut pvec: Vec<V3> = vec![
            pt(m, 0.0, -0.045, 1.70),
            pt(m, 0.0, -0.070, 1.62),
            pt(m, 0.0, -0.072, 1.54),
        ];
        if long {
            pvec.extend([
                pt(p.mc, 0.0, -0.098, 1.44),
                pt(p.mc, 0.0, -0.142, 1.36),
                pt(p.mc, 0.0, -0.142, e),
            ]);
        } else {
            pvec.push(pt(m, 0.0, -0.060, e));
        }
        let n = pvec.len();
        let u = linspace(0.0, 1.0, n);
        let uru: Vec<f32> = u
            .iter()
            .map(|&x| interp(x, &[0.0, 0.3, 0.7, 1.0], &[0.060, 0.088, 0.096, 0.060]))
            .collect();
        let urw: Vec<f32> = u
            .iter()
            .map(|&x| interp(x, &[0.0, 0.4, 1.0], &[0.04, 0.048, 0.018]))
            .collect();
        limb(
            b,
            &pvec,
            &uru,
            &urw,
            14,
            "ppl_hair",
            [1.0, 0.0, 0.0],
            Some(0.5),
            (true, true),
            0.06,
            1.0,
        );
        for s in [-1.0f32, 1.0] {
            let mut p2 = vec![
                pt(m, s * 0.070, -0.005, 1.69),
                pt(m, s * 0.086, 0.006, 1.62),
                pt(m, s * 0.084, 0.012, 1.55),
            ];
            let ru2: Vec<f32>;
            if long {
                p2.extend([
                    pt(p.mc, s * 0.085, 0.050, 1.43),
                    pt(p.mc, s * 0.080, 0.100, 1.36),
                ]);
                ru2 = vec![0.020, 0.026, 0.026, 0.030, 0.014];
            } else {
                p2.push(pt(m, s * 0.070, 0.016, 1.505));
                ru2 = vec![0.020, 0.026, 0.026, 0.030];
            }
            let rw2 = vec![0.034; p2.len()];
            limb(
                b,
                &p2,
                &ru2,
                &rw2,
                8,
                "ppl_hair",
                [1.0, 0.0, 0.0],
                Some(0.5),
                (true, true),
                0.08,
                0.0,
            );
        }
    }
    if st == "bun" {
        ball(
            b,
            pt(m, 0.0, -0.095, 1.735),
            [0.040, 0.038, 0.036],
            "ppl_hair",
            10,
            6,
            Some(m),
            Some(0.5),
        );
    }
    if st == "pony" {
        let pts = [
            pt(m, 0.0, -0.085, 1.69),
            pt(m, 0.0, -0.135, 1.695),
            pt(m, 0.01, -0.165, 1.62),
            pt(p.mc, 0.0, -0.175, 1.50),
            pt(p.mc, 0.0, -0.150, 1.40),
        ];
        limb(
            b,
            &pts,
            &[0.016, 0.026, 0.030, 0.026, 0.006],
            &[0.016, 0.026, 0.028, 0.022, 0.006],
            9,
            "ppl_hair",
            [1.0, 0.0, 0.0],
            Some(0.5),
            (true, true),
            0.08,
            0.0,
        );
    }
    if hat == Some("beanie") {
        let mut zs = vec![1.640, 1.642, 1.672, 1.675];
        zs.extend(linspace(1.70, 1.752, 6));
        let (mut q, _) = skull(0.016, 16, Some(&zs));
        let (q00, _) = skull(0.004, 16, Some(&[1.640]));
        q[0] = q00[0].clone();
        for ri in 3..q.len() {
            for p0 in &mut q[ri] {
                p0[0] *= 0.965;
                p0[1] *= 0.965;
            }
        }
        for ri in 1..3 {
            for p0 in &mut q[ri] {
                p0[0] *= 1.035;
                p0[1] *= 1.035;
            }
        }
        let dz = linspace(0.004, 0.028, 6);
        for ri in 4..q.len() {
            for p0 in &mut q[ri] {
                p0[2] += dz[ri - 4];
            }
        }
        let rings: Vec<Vec<V3>> = q
            .iter()
            .map(|r| r.iter().map(|&q0| m.point(q0)).collect())
            .collect();
        loft(b, &rings, "ppl_knit", None, (true, true), true);
        ball1(
            b,
            pt(m, 0.0, -0.01, 1.787),
            0.020,
            "ppl_knit",
            8,
            5,
            None,
            None,
        );
    }
    if hat == Some("cap") {
        let mut zs = vec![1.668];
        zs.extend(linspace(1.67, 1.752, 8));
        let (mut q, angs) = skull(0.015, 20, Some(&zs));
        for p0 in &mut q[0] {
            p0[0] *= 0.97;
            p0[1] *= 0.97;
        }
        let dz = linspace(0.0, 0.016, 7);
        for ri in 2..q.len() {
            for p0 in &mut q[ri] {
                p0[2] += dz[ri - 2];
            }
        }
        let _ = angs;
        let rings: Vec<Vec<V3>> = q
            .iter()
            .map(|r| r.iter().map(|&q0| m.point(q0)).collect())
            .collect();
        loft(b, &rings, "ppl_acc", Some(0.4), (true, true), true);
        let t = linspace(-1.05, 1.05, 11);
        let ipts: Vec<V3> = t
            .iter()
            .map(|&tt| [0.083 * tt.sin(), 0.100 * tt.cos() + 0.004, 1.678])
            .collect();
        let opts: Vec<V3> = t
            .iter()
            .map(|&tt| {
                [
                    0.088 * tt.sin(),
                    0.100 * tt.cos() + 0.078 * (tt * 0.95).cos().max(0.0).sqrt(),
                    1.668 - 0.022 * tt.abs().powi(2),
                ]
            })
            .collect();
        for (dz, flip) in [(0.004f32, false), (-0.004, true)] {
            let mut vv = Vec::with_capacity(22);
            for &q0 in &ipts {
                vv.push([q0[0], q0[1], q0[2] + dz]);
            }
            for &q0 in &opts {
                vv.push([q0[0], q0[1], q0[2] + dz]);
            }
            let mut faces = Vec::new();
            for k in 0..10usize {
                let mut f = vec![(k + 1) as u32, k as u32, (k + 11) as u32, (k + 12) as u32];
                if flip {
                    f.reverse();
                }
                faces.push(f);
            }
            b.add(xf(m, &vv), faces, "ppl_acc", None, Some(0.45), true);
        }
        ball1(
            b,
            pt(m, 0.0, -0.002, 1.772),
            0.009,
            "ppl_acc",
            7,
            4,
            None,
            None,
        );
    }
    if hat == Some("brim") || hat == Some("flat") {
        let a: Vec<f32> = (0..22).map(|i| i as f32 * PPL_TAU / 22.0).collect();
        let pr: Vec<(f32, f32)> = if hat == Some("brim") {
            vec![
                (0.105, 1.684),
                (0.162, 1.672),
                (0.164, 1.679),
                (0.108, 1.694),
                (0.103, 1.700),
                (0.099, 1.745),
                (0.090, 1.782),
                (0.060, 1.790),
                (0.020, 1.782),
            ]
        } else {
            vec![
                (0.094, 1.692),
                (0.114, 1.698),
                (0.124, 1.712),
                (0.112, 1.742),
                (0.070, 1.764),
                (0.020, 1.768),
            ]
        };
        let q: Vec<Vec<V3>> = pr
            .iter()
            .map(|&(r, z)| {
                a.iter()
                    .map(|&ang| {
                        [
                            r * 0.90 * ang.cos(),
                            r * 1.10 * ang.sin(),
                            z + if r > 0.12 {
                                0.010 * (2.0 * ang).cos()
                            } else {
                                0.0
                            },
                        ]
                    })
                    .collect()
            })
            .collect();
        let rings: Vec<Vec<V3>> = q
            .iter()
            .map(|row| row.iter().map(|&q0| m.point(q0)).collect())
            .collect();
        loft(b, &rings, "ppl_acc", Some(0.5), (true, true), true);
        if hat == Some("brim") {
            let pr2 = [
                (0.101, 1.695),
                (0.107, 1.697),
                (0.104, 1.722),
                (0.098, 1.724),
            ];
            let q2: Vec<Vec<V3>> = pr2
                .iter()
                .map(|&(r, z)| {
                    a.iter()
                        .map(|&ang| [r * 0.905 * ang.cos(), r * 1.105 * ang.sin(), z])
                        .collect()
                })
                .collect();
            let rings2: Vec<Vec<V3>> = q2
                .iter()
                .map(|row| row.iter().map(|&q0| m.point(q0)).collect())
                .collect();
            loft(b, &rings2, "ppl_black", Some(0.5), (true, true), true);
        }
    }
    if v.glasses {
        let gl = [
            [-0.064, 0.097, 1.630],
            [0.064, 0.097, 1.630],
            [0.062, 0.098, 1.606],
            [-0.062, 0.098, 1.606],
        ];
        b.add(
            xf(m, &gl),
            vec![vec![3, 2, 1, 0]],
            "ppl_black",
            None,
            Some(0.5),
            false,
        );
    }
}

fn hand(b: &mut Builder, m2: Mat4, wv: V3, sd: f32, grip: bool) -> V3 {
    let m = Mat4::tv(wv).mul(rot_only(m2));
    let c = if grip { 0.055 } else { 0.022 };
    let p = [
        pt(m, 0.0, 0.0, 0.015),
        pt(m, 0.0, 0.002, -0.03),
        pt(m, 0.0, 0.006, -0.075),
        pt(m, -sd * c * 0.4, 0.012, -0.115),
        pt(m, -sd * c, 0.016, -0.150 + c * 0.5),
        pt(m, -sd * c * 1.5, 0.018, -0.170 + c),
    ];
    limb(
        b,
        &p,
        &[0.020, 0.021, 0.022, 0.019, 0.016, 0.008],
        &[0.026, 0.036, 0.043, 0.040, 0.034, 0.018],
        8,
        "ppl_skin",
        m_col(m, 0),
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    let p2 = [
        pt(m, 0.0, 0.028, -0.03),
        pt(m, -sd * 0.010, 0.056, -0.062),
        pt(m, -sd * 0.022, 0.060, -0.092),
    ];
    limb(
        b,
        &p2,
        &[0.013, 0.012, 0.006],
        &[0.013, 0.012, 0.006],
        6,
        "ppl_skin",
        m_col(m, 0),
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    pt(m, -sd * 0.012, 0.010, -0.095)
}

fn shoe(b: &mut Builder, a3: V3, q: f32, tb: f32, sd: f32, v: &Cast) {
    let boot = v.boot;
    let m = Mat4::tv(a3)
        .mul(Mat4::r(-sd * 7.0, 2))
        .mul(Mat4::r(-q, 0))
        .mul(Mat4::t(0.0, 0.0, -PPL_ANK));
    let st = [
        (-0.068f32, 0.016f32, 0.050f32),
        (-0.057, 0.032, 0.083),
        (-0.030, 0.038, 0.102),
        (0.020, 0.040, 0.096),
        (0.065, 0.0425, 0.077),
        (0.115, 0.047, 0.058),
        (0.160, 0.044, 0.046),
        (0.192, 0.031, 0.036),
        (0.206, 0.012, 0.026),
    ];
    let angs: Vec<f32> = (0..10).map(|j| j as f32 * PPL_TAU / 10.0).collect();
    let mut qrings: Vec<Vec<V3>> = Vec::with_capacity(9);
    for &(sy, sw, sz) in &st {
        let mut row = Vec::with_capacity(10);
        for &ang in &angs {
            row.push([
                sw * ang.sin(),
                sy,
                0.016 + (sz - 0.016) * (0.5 + 0.5 * ang.cos()),
            ]);
        }
        qrings.push(row);
    }
    let mut lrings: Vec<Vec<V3>> = Vec::with_capacity(9);
    for &(sy, sw, _sz) in &st {
        let y = sy * 1.03;
        let w = sw * 1.07;
        lrings.push(vec![
            [-w, y, 0.0],
            [-w, y, 0.022],
            [w, y, 0.022],
            [w, y, 0.0],
        ]);
    }
    let bend = |rings: &[Vec<V3>]| -> Vec<Vec<V3>> {
        rings
            .iter()
            .map(|row| {
                row.iter()
                    .map(|&p0| {
                        let k = smoothstep(0.105, 0.150, p0[1]);
                        let r = tb.to_radians() * k;
                        let y = p0[1] - 0.125;
                        let z = p0[2];
                        if k > 0.0 {
                            [
                                p0[0],
                                0.125 + y * r.cos() - z * r.sin(),
                                y * r.sin() + z * r.cos(),
                            ]
                        } else {
                            p0
                        }
                    })
                    .collect()
            })
            .collect()
    };
    let bq: Vec<Vec<V3>> = bend(&qrings)
        .iter()
        .map(|row| row.iter().map(|&p0| m.point(p0)).collect())
        .collect();
    loft(b, &bq, "ppl_shoe", Some(0.5), (true, true), true);
    let bl: Vec<Vec<V3>> = bend(&lrings)
        .iter()
        .map(|row| row.iter().map(|&p0| m.point(p0)).collect())
        .collect();
    loft(b, &bl, v.sole, Some(0.5), (true, true), false);
    if boot != 0.0 {
        let pts = [
            pt(m, 0.0, -0.012, 0.06),
            pt(m, 0.0, -0.010, 0.12),
            pt(m, 0.0, -0.006, 0.12 + boot * 0.5),
            pt(m, 0.0, -0.004, 0.12 + boot),
        ];
        limb(
            b,
            &pts,
            &[0.040, 0.045, 0.052, 0.056],
            &[0.050, 0.050, 0.056, 0.060],
            12,
            "ppl_shoe",
            [1.0, 0.0, 0.0],
            Some(0.5),
            (true, true),
            0.0,
            0.0,
        );
    }
}

fn body(b: &mut Builder, p: &Pose, v: &Cast) -> [V3; 2] {
    let t = v.top;
    let e: f32 = match t {
        "shirt" => 0.006,
        "tee" => 0.005,
        "sweater" => 0.012,
        "hoodie" => 0.017,
        "jacket" => 0.018,
        "blazer" => 0.016,
        "puffer" => 0.030,
        "coat" => 0.022,
        "dress" => 0.006,
        _ => 0.010,
    };
    let mo = if t == "puffer" {
        "ppl_nylon"
    } else {
        "ppl_outer"
    };
    let sd_ = v.seed;
    // legs
    let kind = v.legs;
    let (le0, le1, le2): (f32, f32, f32) = match kind {
        "trouser" => (0.012, 0.020, 0.062),
        "jeans" => (0.008, 0.012, 0.050),
        "slim" => (0.003, 0.004, 0.038),
        "bare" => (0.0, 0.0, 0.032),
        "tights" => (0.001, 0.001, 0.033),
        _ => (0.012, 0.020, 0.062),
    };
    let lm = match kind {
        "bare" => "ppl_skin",
        "tights" => "ppl_bottom",
        _ => "ppl_bottom",
    };
    let ns = 10;
    if kind != "bare" {
        let top = if t != "coat" && t != "dress" {
            1.00
        } else {
            1.04
        };
        let z = linspace(0.79, top, 7);
        let offs = rows_off(&vec![0.001; 7], 18);
        let flat: Vec<V3> = torso_ring(v, &z, &offs, 18, None)
            .into_iter()
            .flatten()
            .collect();
        let sk = skin(p, &flat);
        let mut rings = Vec::new();
        for ch in sk.chunks(18) {
            rings.push(ch.to_vec());
        }
        loft(b, &rings, "ppl_bottom", Some(0.5), (true, true), true);
    }
    for leg in &p.legs {
        let (h, kk, aa, qleg, tbl, sd) = *leg;
        let k = 13usize;
        let p0 = add(h, [-sd * 0.004, 0.0, 0.03]);
        let p2 = add(
            aa,
            [
                0.0,
                -0.004,
                if kind == "trouser" || kind == "jeans" {
                    0.012
                } else {
                    0.0
                },
            ],
        );
        let pp = bez(p0, kk, p2, k, 0.22);
        let u = linspace(0.0, 1.0, k);
        let mut rr = Vec::with_capacity(k);
        for (j, &uj) in u.iter().enumerate() {
            let base = interp(
                uj,
                &[0.0, 0.12, 0.30, 0.48, 0.56, 0.68, 0.80, 1.0],
                &[
                    0.090,
                    0.088,
                    0.076,
                    0.060,
                    0.057,
                    0.058,
                    0.047,
                    if kind == "trouser" || kind == "jeans" {
                        le2
                    } else {
                        0.034
                    },
                ],
            ) * (1.0 + (v.girth - 1.0) * 0.5);
            let adj = interp(
                uj,
                &[0.0, 0.10, 0.26, 0.5, 0.85, 1.0],
                &[
                    -0.020,
                    -0.006,
                    le0,
                    le0,
                    le1,
                    if kind != "trouser" { 0.0 } else { 0.004 },
                ],
            );
            let mut val = base + adj;
            if (kind == "trouser" || kind == "jeans") && j >= k - 3 {
                let addv = [0.002, 0.006, 0.0][j - (k - 3)] * if sd > 0.0 { 1.0 } else { 0.8 };
                val += addv;
            }
            rr.push(val);
        }
        let ru: Vec<f32> = rr.iter().map(|&x| x * 0.95).collect();
        let rw: Vec<f32> = rr.iter().map(|&x| x * 1.05).collect();
        let fold = if kind == "trouser" {
            0.035
        } else if kind == "jeans" {
            0.025
        } else {
            0.0
        };
        limb(
            b,
            &pp,
            &ru,
            &rw,
            ns,
            lm,
            [1.0, 0.0, 0.0],
            Some(0.5),
            (true, true),
            fold,
            sd * 2.0 + sd_,
        );
        shoe(b, aa, qleg, tbl, sd, v);
    }
    if let Some(hem) = v.skirt {
        skirt(
            b,
            p,
            v,
            "ppl_bottom",
            1.04,
            hem,
            0.010,
            v.flare.unwrap_or(0.03),
            22,
            0.012,
            8.0,
            sd_,
            Some(0.5),
        );
    }
    if t == "dress" {
        skirt(
            b,
            p,
            v,
            mo,
            1.08,
            v.hem.unwrap_or(0.50),
            0.008,
            v.flare.unwrap_or(0.05),
            22,
            0.012,
            9.0,
            sd_,
            Some(0.5),
        );
    }
    if t == "coat" {
        skirt(
            b,
            p,
            v,
            mo,
            1.06,
            v.hem.unwrap_or(0.50),
            e + 0.002,
            v.flare.unwrap_or(0.035),
            22,
            0.010,
            7.0,
            sd_,
            Some(0.5),
        );
    }
    // torso
    let base_hem: f32 = match t {
        "shirt" => 0.86,
        "tee" => 0.87,
        "sweater" => 0.875,
        "hoodie" => 0.865,
        "jacket" => 0.85,
        "blazer" => 0.80,
        "puffer" => 0.83,
        "coat" => 0.955,
        "dress" => 0.965,
        _ => 0.86,
    };
    let hem = v.them.unwrap_or(base_hem);
    torso(
        b,
        p,
        v,
        mo,
        hem,
        1.478,
        e,
        if t == "puffer" { 0.010 } else { 0.0 },
        18,
        0.0035,
        sd_,
        Some(0.5),
    );
    let vee = v.vee.unwrap_or(matches!(t, "blazer" | "coat" | "jacket"));
    if vee {
        let z = linspace(if t == "blazer" { 1.20 } else { 1.30 }, 1.476, 7);
        let u = linspace(0.0, 1.0, 7);
        let wd: Vec<f32> = u.iter().map(|&uu| 0.004 + 0.050 * uu.powf(1.3)).collect();
        let grid_a: Vec<f32> = linspace(1.0, -1.0, 7);
        let mut q = Vec::with_capacity(49);
        for i in 0..7 {
            let arow: Vec<f32> = grid_a
                .iter()
                .map(|&g| PI / 2.0 + (wd[i] / 0.13) * g)
                .collect();
            let offv = e * (1.0 - 0.75 * smoothstep(1.41, 1.478, z[i])) + 0.004;
            let ring = torso_ring(v, &z[i..i + 1], &[vec![offv; 7]], 0, Some(&arow));
            q.extend_from_slice(&ring[0]);
        }
        let sk = skin(p, &q);
        let mut faces = Vec::with_capacity(36);
        for ri in 0..6 {
            for cj in 0..6 {
                let idx = (ri * 7 + cj) as u32;
                faces.push(vec![idx + 7, idx + 8, idx + 1, idx]);
            }
        }
        b.add(sk, faces, "ppl_inner", None, Some(0.3), true);
        for s in [-1.0f32, 1.0] {
            let mut q = Vec::with_capacity(14);
            for i in 0..7 {
                let col: Vec<f32> = [
                    PI / 2.0 - s * (wd[i] / 0.13 - 0.02),
                    PI / 2.0 - s * (wd[i] / 0.13 + 0.10 + 0.34 * u[i] * (1.0 - 0.45 * u[i])),
                ]
                .to_vec();
                let offv = e * (1.0 - 0.75 * smoothstep(1.41, 1.478, z[i])) + 0.010;
                let ring = torso_ring(v, &z[i..i + 1], &[vec![offv; 2]], 0, Some(&col));
                q.extend_from_slice(&ring[0]);
            }
            let sk = skin(p, &q);
            let mut faces = Vec::with_capacity(6);
            for i in 0..6usize {
                let base = i * 2;
                let mut f = vec![
                    base as u32,
                    (base + 1) as u32,
                    (base + 3) as u32,
                    (base + 2) as u32,
                ];
                if s < 0.0 {
                    f.reverse();
                }
                faces.push(f);
            }
            b.add(sk, faces, mo, None, Some(0.72), false);
        }
        if v.tie {
            let tw = [0.13f32, 0.17, 0.17, 0.15, 0.13, 0.11, 0.15];
            let mut q = Vec::with_capacity(14);
            for i in 0..7 {
                let col = [PI / 2.0 + tw[i], PI / 2.0 - tw[i]];
                let offv = e * 0.5 + 0.010;
                let ring = torso_ring(v, &z[i..i + 1], &[vec![offv; 2]], 0, Some(&col));
                q.extend_from_slice(&ring[0]);
            }
            let sk = skin(p, &q);
            let mut faces = Vec::new();
            for i in 0..6usize {
                let base = i * 2;
                faces.push(vec![
                    (base + 2) as u32,
                    (base + 3) as u32,
                    (base + 1) as u32,
                    base as u32,
                ]);
            }
            b.add(sk, faces, "ppl_acc", None, Some(0.5), false);
        }
    }
    if matches!(t, "blazer" | "coat" | "jacket" | "shirt" | "puffer") {
        let a = linspace(PI / 2.0 + 0.55, PI / 2.0 - 0.55 + PPL_TAU, 17);
        let hh = if t == "puffer" {
            0.075
        } else if t == "shirt" {
            0.030
        } else {
            0.045
        };
        let rfac = if t == "puffer" { 1.14 } else { 1.0 };
        let r0 = [0.070 * rfac, 0.060 * rfac];
        let cr = |r: f32, zz: f32| -> Vec<V3> {
            a.iter()
                .map(|&ang| {
                    [
                        r * r0[0] * ang.cos(),
                        -0.016 + r * r0[1] * ang.sin(),
                        zz - 0.022 * if ang.sin() > 0.0 { ang.sin() } else { 0.0 },
                    ]
                })
                .collect()
        };
        let mut q = Vec::with_capacity(68);
        q.extend(cr(1.10, 1.462));
        q.extend(cr(1.22, 1.462 + hh));
        q.extend(cr(1.06, 1.466 + hh));
        q.extend(cr(0.96, 1.47));
        let qw = xf(p.mc, &q);
        let k: Vec<u32> = (0..16).collect();
        for j in 0..3usize {
            let mut faces = Vec::with_capacity(16);
            for &kk in &k {
                let b0 = (kk as usize) + j * 17;
                faces.push(vec![
                    b0 as u32,
                    (b0 + 1) as u32,
                    (b0 + 18) as u32,
                    (b0 + 17) as u32,
                ]);
            }
            b.add(qw.clone(), faces, mo, None, Some(0.6), true);
        }
    }
    if t == "hoodie" {
        let a = linspace(-2.75, -0.39, 9);
        let c: Vec<V3> = a
            .iter()
            .map(|&q| {
                pt(
                    p.mc,
                    0.088 * q.cos(),
                    -0.020 + 0.092 * q.sin(),
                    1.462 - 0.020 * q.sin().abs() + 0.016,
                )
            })
            .collect();
        let u = linspace(0.0, 1.0, 9);
        let ru: Vec<f32> = u
            .iter()
            .map(|&x| interp(x, &[0.0, 0.5, 1.0], &[0.016, 0.052, 0.016]))
            .collect();
        let rw: Vec<f32> = u
            .iter()
            .map(|&x| interp(x, &[0.0, 0.5, 1.0], &[0.018, 0.036, 0.018]))
            .collect();
        limb(
            b,
            &c,
            &ru,
            &rw,
            9,
            mo,
            [0.0, 0.0, 1.0],
            Some(0.6),
            (true, true),
            0.05,
            0.0,
        );
    }
    if v.scarf {
        let qs = linspace(0.0, PPL_TAU, 15);
        let c: Vec<V3> = qs
            .iter()
            .map(|&q| {
                pt(
                    p.mc,
                    0.074 * q.cos(),
                    -0.012 + 0.072 * q.sin(),
                    1.492 - 0.020 * q.sin(),
                )
            })
            .collect();
        limb(
            b,
            &c,
            &[0.030],
            &[0.028],
            8,
            "ppl_knit",
            [0.0, 0.0, 1.0],
            Some(0.5),
            (true, true),
            0.10,
            0.0,
        );
        let c2 = [
            pt(p.mc, 0.045, 0.075, 1.46),
            pt(p.mc, 0.050, 0.125 + e, 1.36),
            pt(p.mc, 0.052, 0.135 + e, 1.24),
            pt(p.mc, 0.055, 0.130 + e, 1.12),
        ];
        limb(
            b,
            &c2,
            &[0.050],
            &[0.012],
            8,
            "ppl_knit",
            [1.0, 0.0, 0.0],
            Some(0.5),
            (true, true),
            0.08,
            0.0,
        );
    }
    // arms
    let mut hands = [[0.0f32; 3]; 2];
    for (i, arm) in p.arms.iter().enumerate() {
        let (s0, ept, wpt, m2, sd) = *arm;
        let short = t == "tee";
        let inn = pt(p.mc, sd * (v.shw - 0.060), -0.014, 1.432);
        let bezp = bez(add(s0, mul(sub(ept, s0), 0.16)), ept, wpt, 10, 0.25);
        let mut pv: Vec<V3> = vec![inn, pt(p.mc, sd * (v.shw - 0.006), -0.012, 1.420)];
        pv.extend_from_slice(&bezp);
        let base_raw = [
            0.048, 0.058, 0.056, 0.051, 0.047, 0.045, 0.0435, 0.042, 0.040, 0.036, 0.031, 0.027,
        ];
        let base: Vec<f32> = base_raw.iter().map(|&x| x * (1.0 - 0.10 * v.f)).collect();
        if short {
            let b88: Vec<f32> = base.iter().map(|&x| x * 0.88).collect();
            limb(
                b,
                &pv,
                &b88,
                &b88,
                10,
                "ppl_skin",
                m_col(m2, 0),
                Some(0.5),
                (true, true),
                0.0,
                0.0,
            );
            let mut qv: Vec<V3> = pv[..2].to_vec();
            qv.extend_from_slice(&bezp[..4]);
            let lin = linspace(0.004, 0.012, 6);
            let rr: Vec<f32> = (0..6).map(|j| base[j] + lin[j]).collect();
            limb(
                b,
                &qv,
                &rr,
                &rr,
                10,
                mo,
                m_col(m2, 0),
                Some(0.5),
                (true, true),
                0.03,
                0.0,
            );
        } else {
            let lin = linspace(0.75, 1.0, 12);
            let mut rr: Vec<f32> = (0..12)
                .map(|j| base[j] + e * lin[j] * if j < 2 { 0.8 } else { 1.0 })
                .collect();
            let mut pv2 = pv.clone();
            if t == "puffer" {
                let xin = linspace(0.0, 11.0, 24);
                let xsrc: Vec<f32> = (0..12).map(|j| j as f32).collect();
                let npv: Vec<Vec<f32>> = (0..3)
                    .map(|q| {
                        let ys: Vec<f32> = pv.iter().map(|v0| v0[q]).collect();
                        xin.iter()
                            .map(|&x| interp(x, &xsrc, &ys))
                            .collect::<Vec<f32>>()
                    })
                    .collect();
                let mut p2 = vec![[0.0f32; 3]; 24];
                for j in 0..24 {
                    p2[j] = [npv[0][j], npv[1][j], npv[2][j]];
                }
                let rbase: Vec<f32> = xin.iter().map(|&x| interp(x, &xsrc, &rr)).collect();
                let pat = [1.0, -0.4, 0.6];
                rr = rbase
                    .iter()
                    .enumerate()
                    .map(|(j, &x)| x + 0.009 * pat[j % 3])
                    .collect();
                rr[23] = 0.032;
                pv2 = p2;
            }
            limb(
                b,
                &pv2,
                &rr,
                &rr,
                10,
                mo,
                m_col(m2, 0),
                Some(0.5),
                (true, true),
                if t == "puffer" { 0.01 } else { 0.045 },
                sd + sd_,
            );
        }
        let pk = p.kind != "walk"
            && p.kind != "sit"
            && if p.kind == "alt" {
                v.alt_arms.pockets
            } else {
                v.idle_arms.pockets
            };
        hands[i] = if pk {
            wpt
        } else {
            hand(b, m2, wpt, sd, v.grip[i])
        };
    }
    head(b, p, v);
    hands
}

// ================================================================ carried things

fn backpack(b: &mut Builder, p: &Pose, _v: &Cast, s: f32) {
    let m = p.mc;
    let e = 0.03f32;
    let y = -0.115 - e;
    soft(
        b,
        [-0.155 * s, y - 0.165 * s, 1.43 - 0.44 * s],
        [0.155 * s, y + 0.010, 1.43],
        "ppl_acc",
        Some(m),
        0.30,
        4.0,
        18,
        Some(0.5),
    );
    soft(
        b,
        [-0.12 * s, y - 0.215 * s, 1.43 - 0.41 * s],
        [0.12 * s, y - 0.14 * s, 1.43 - 0.19 * s],
        "ppl_acc",
        Some(m),
        0.3,
        4.0,
        14,
        Some(0.7),
    );
    b.tube(
        &[
            pt(m, -0.03, y - 0.05, 1.425),
            pt(m, -0.02, y - 0.05, 1.465),
            pt(m, 0.02, y - 0.05, 1.465),
            pt(m, 0.03, y - 0.05, 1.425),
        ],
        0.006,
        "ppl_black",
        5,
        None,
        true,
        None,
    );
    for k in [-1.0f32, 1.0] {
        let pts = [
            pt(m, k * 0.085, y + 0.01, 1.40),
            pt(m, k * 0.098, -0.06, 1.475),
            pt(m, k * 0.105, 0.03, 1.468),
            pt(m, k * 0.118, 0.125, 1.38),
            pt(m, k * 0.135, 0.135, 1.26),
            pt(m, k * 0.170, 0.02, 1.12),
            pt(m, k * 0.14, y + 0.02, 1.05),
        ];
        limb(
            b,
            &pts,
            &[0.022],
            &[0.007],
            6,
            "ppl_black",
            [1.0, 0.0, 0.0],
            Some(0.3),
            (true, true),
            0.0,
            0.0,
        );
    }
}

fn sling(b: &mut Builder, p: &Pose, v: &Cast, sd: f32, drop: f32) {
    let m = p.mc;
    let x = sd * (v.shw + 0.045);
    let z = 1.40 - drop;
    let size = (0.15f32, 0.055f32, 0.11f32);
    soft(
        b,
        [x - size.1, -size.0 - 0.02, z - size.2 * 2.0],
        [x + size.1, size.0 - 0.02, z],
        "ppl_acc",
        Some(m),
        0.25,
        4.0,
        14,
        Some(0.5),
    );
    let pts = [
        [x + sd * (size.1 + 0.004), -size.0 * 0.9, z - 0.02],
        [x + sd * (size.1 + 0.004), size.0 * 0.82, z - 0.02],
        [x + sd * (size.1 + 0.004), size.0 * 0.7, z - size.2],
        [x + sd * (size.1 + 0.004), -size.0 * 0.75, z - size.2],
    ];
    let mut f: Vec<u32> = vec![0, 1, 2, 3];
    if sd < 0.0 {
        f.reverse();
    }
    b.add(xf(m, &pts), vec![f], "ppl_acc", None, Some(0.7), false);
    b.cyl(
        pt(m, x + sd * (size.1 + 0.003), 0.0, z - size.2 * 0.95),
        pt(m, x + sd * (size.1 + 0.010), 0.0, z - size.2 * 0.95),
        0.012,
        "ppl_metal",
        8,
        None,
        true,
        None,
        true,
    );
    let p2 = [
        pt(m, x, -0.13, z - 0.01),
        pt(m, x - sd * 0.045, -0.065, 1.36),
        pt(m, sd * (v.shw - 0.045), -0.015, 1.476),
        pt(m, x - sd * 0.035, 0.055, 1.36),
        pt(m, x, 0.11, z - 0.01),
    ];
    limb(
        b,
        &p2,
        &[0.012],
        &[0.005],
        5,
        "ppl_black",
        [1.0, 0.0, 0.0],
        Some(0.4),
        (true, true),
        0.0,
        0.0,
    );
}

fn carry(b: &mut Builder, h: V3, kind: &str, ph: f32, sd: f32, yaw: f32) {
    let sw = 7.0 * (PPL_TAU * ph + if sd > 0.0 { 0.0 } else { PI }).sin();
    let mut m = Mat4::tv(h).mul(Mat4::r(sw, 0)).mul(Mat4::r(yaw, 2));
    if matches!(kind, "shop" | "shop_w" | "shop_acc") {
        let mt = match kind {
            "shop" => "ppl_kraft",
            "shop_w" => "ppl_white",
            _ => "ppl_acc",
        };
        m = m.mul(Mat4::t(sd * 0.03, 0.0, 0.0));
        let (w, d, z0, z1) = (0.060f32, 0.155f32, -0.47f32, -0.14f32);
        let v = [
            [-w, -d, z0],
            [w, -d, z0],
            [w, d, z0],
            [-w, d, z0],
            [-w * 0.7, -d * 1.04, z1],
            [w * 0.7, -d * 1.04, z1],
            [w * 0.7, d * 1.04, z1],
            [-w * 0.7, d * 1.04, z1],
            [0.0, -d * 0.96, z1 - 0.10],
            [0.0, d * 0.96, z1 - 0.10],
        ];
        b.add(
            xf(m, &v),
            vec![vec![0, 3, 2, 1], vec![1, 2, 6, 5], vec![3, 0, 4, 7]],
            mt,
            None,
            Some(0.5),
            false,
        );
        b.add(
            xf(m, &v),
            vec![
                vec![0, 1, 8],
                vec![1, 5, 8],
                vec![5, 4, 8],
                vec![4, 0, 8],
                vec![2, 3, 9],
                vec![3, 7, 9],
                vec![7, 6, 9],
                vec![6, 2, 9],
            ],
            mt,
            None,
            Some(0.42),
            false,
        );
        let mut v2 = Vec::new();
        for p0 in &v {
            v2.push([p0[0] * 0.9, p0[1] * 0.95, p0[2] - 0.03]);
        }
        b.add(
            xf(m, &v2),
            vec![vec![4, 5, 6, 7]],
            "ppl_white",
            None,
            Some(0.5),
            false,
        );
        let side = [
            [sd * (w + 0.002), -d * 0.5, -0.38],
            [sd * (w + 0.002), d * 0.5, -0.38],
            [sd * (w * 0.86 + 0.002), d * 0.5, -0.26],
            [sd * (w * 0.86 + 0.002), -d * 0.5, -0.26],
        ];
        let mut f = vec![0, 1, 2, 3];
        if sd < 0.0 {
            f.reverse();
        }
        b.add(
            xf(m, &side),
            vec![f],
            if kind != "shop_acc" {
                "ppl_acc"
            } else {
                "ppl_white"
            },
            None,
            Some(0.5),
            false,
        );
        for s in [-1.0f32, 1.0] {
            let tube = [
                pt(m, s * w * 0.7, -0.06, z1),
                pt(m, s * 0.008, -0.03, -0.008),
                pt(m, s * 0.008, 0.03, -0.008),
                pt(m, s * w * 0.7, 0.06, z1),
            ];
            b.tube(&tube, 0.004, "ppl_black", 4, None, true, None);
        }
    }
    if kind == "brief" {
        soft(
            b,
            [-0.045, -0.20, -0.36],
            [0.045, 0.20, -0.07],
            "ppl_leather",
            Some(m),
            0.10,
            8.0,
            16,
            Some(0.5),
        );
        b.tube(
            &[
                pt(m, 0.0, -0.07, -0.08),
                pt(m, 0.0, -0.055, 0.0),
                pt(m, 0.0, 0.055, 0.0),
                pt(m, 0.0, 0.07, -0.08),
            ],
            0.009,
            "ppl_leather",
            6,
            None,
            true,
            None,
        );
        b.boxm(
            [-0.047, -0.20, -0.15],
            [0.047, 0.20, -0.143],
            "ppl_black",
            0.0,
            Some(m),
            None,
            "",
        );
    }
    if kind == "umbrella" {
        b.tube(
            &[
                pt(m, 0.0, 0.05, -0.02),
                pt(m, 0.0, 0.05, 0.03),
                pt(m, 0.0, -0.01, 0.03),
                pt(m, 0.0, 0.0, -0.06),
            ],
            0.009,
            "ppl_leather",
            6,
            None,
            true,
            None,
        );
        let zs = [-0.04f32, -0.10, -0.22, -0.45, -0.66, -0.74];
        let pts: Vec<V3> = zs.iter().map(|&z| pt(m, 0.0, 0.0, z)).collect();
        limb(
            b,
            &pts,
            &[0.010, 0.020, 0.034, 0.027, 0.012, 0.004],
            &[0.010, 0.020, 0.034, 0.027, 0.012, 0.004],
            10,
            "ppl_acc",
            [1.0, 0.0, 0.0],
            None,
            (true, true),
            0.10,
            0.0,
        );
        b.cyl(
            pt(m, 0.0, 0.0, -0.73),
            pt(m, 0.0, 0.0, -0.80),
            0.004,
            "ppl_metal",
            5,
            None,
            true,
            None,
            true,
        );
    }
    if kind == "cane" {
        b.cyl(
            pt(m, 0.0, 0.0, 0.02),
            [h[0], h[1] + 0.02, 0.012],
            0.011,
            "ppl_leather",
            7,
            None,
            true,
            None,
            true,
        );
        b.tube(
            &[pt(m, 0.0, -0.045, 0.025), pt(m, 0.0, 0.06, 0.03)],
            0.013,
            "ppl_leather",
            6,
            None,
            true,
            None,
        );
    }
}

fn cup(b: &mut Builder, h: V3, _m2: Mat4) {
    let u = [0.0f32, 0.0, 1.0];
    let q = add(h, [0.0, 0.012, -0.035]);
    b.cyl(
        q,
        add(q, mul(u, 0.115)),
        0.028,
        "ppl_white",
        12,
        Some(0.038),
        true,
        None,
        true,
    );
    b.cyl(
        add(q, mul(u, 0.03)),
        add(q, mul(u, 0.08)),
        0.0325,
        "ppl_kraft",
        12,
        Some(0.037),
        false,
        None,
        true,
    );
    b.cyl(
        add(q, mul(u, 0.115)),
        add(q, mul(u, 0.127)),
        0.040,
        "ppl_black",
        12,
        Some(0.036),
        true,
        None,
        true,
    );
}

fn phone(b: &mut Builder, p: &Pose, h: V3) {
    let f = pt(p.mh, 0.0, 0.07, 1.63);
    let n = norm(sub(f, h));
    let (m, _) = frame(add(h, mul(n, 0.012)), add(h, mul(n, 0.1)), [0.0, 0.0, 1.0]);
    b.boxm(
        [-0.037, -0.055, 0.0],
        [0.037, 0.095, 0.008],
        "ppl_black",
        0.002,
        Some(m),
        Some(0.5),
        "",
    );
    let pts = [
        pt(m, -0.033, -0.050, 0.0085),
        pt(m, 0.033, -0.050, 0.0085),
        pt(m, 0.033, 0.090, 0.0085),
        pt(m, -0.033, 0.090, 0.0085),
    ];
    b.add(
        pts.to_vec(),
        vec![vec![0, 1, 2, 3]],
        "ppl_screen",
        None,
        Some(0.5),
        false,
    );
}

fn wheel(b: &mut Builder, c: V3, r: f32, w: f32, m: Mat4) {
    b.cyl(
        pt(m, c[0] - w / 2.0, c[1], c[2]),
        pt(m, c[0] + w / 2.0, c[1], c[2]),
        r,
        "ppl_rubber",
        16,
        None,
        true,
        None,
        true,
    );
    b.cyl(
        pt(m, c[0] - w / 2.0 - 0.003, c[1], c[2]),
        pt(m, c[0] + w / 2.0 + 0.003, c[1], c[2]),
        r * 0.62,
        "ppl_metal",
        12,
        None,
        true,
        None,
        true,
    );
}

fn stroller(b: &mut Builder, hs: [V3; 2]) {
    let y0 = (hs[0][1] + hs[1][1]) / 2.0;
    let zh = (hs[0][2] + hs[1][2]) / 2.0;
    let m = Mat4::t(0.0, y0, 0.0);
    b.tube(
        &[pt(m, -0.20, 0.0, zh), pt(m, 0.20, 0.0, zh)],
        0.014,
        "ppl_black",
        7,
        None,
        true,
        None,
    );
    for s in [-1.0f32, 1.0] {
        let x = s * 0.23;
        b.tube(
            &[
                pt(m, s * 0.20, 0.0, zh),
                pt(m, x, 0.04, zh - 0.04),
                pt(m, x, 0.40, 0.50),
                pt(m, x * 0.9, 0.80, 0.12),
            ],
            0.012,
            "ppl_metal",
            6,
            Some(0.05),
            true,
            None,
        );
        b.tube(
            &[pt(m, x, 0.30, 0.62), pt(m, x, 0.13, 0.13)],
            0.012,
            "ppl_metal",
            6,
            None,
            true,
            None,
        );
        wheel(b, [x + s * 0.03, 0.13, 0.13], 0.13, 0.035, m);
        wheel(b, [x * 0.9, 0.80, 0.085], 0.085, 0.03, m);
    }
    let tlin = linspace(-0.75, 0.95, 6);
    for (k, w) in tlin.windows(2).enumerate() {
        let (t0, t1) = (w[0], w[1] + 0.05);
        let a: Vec<f32> = linspace(0.0, PI, 9);
        let mut vv = Vec::with_capacity(18);
        for t in [t0, t1] {
            for &ang in &a {
                vv.push(m.point([
                    0.235 * ang.cos(),
                    0.42 + 0.30 * ang.sin() * t.sin() - 0.02,
                    0.66 + 0.30 * ang.sin() * t.cos(),
                ]));
            }
        }
        let mut faces = Vec::new();
        for i in 0..8usize {
            faces.push(vec![
                i as u32,
                (i + 1) as u32,
                (i + 10) as u32,
                (i + 9) as u32,
            ]);
        }
        b.add(
            vv.clone(),
            faces.clone(),
            "ppl_acc",
            None,
            Some(0.3 + 0.1 * (k % 2) as f32),
            true,
        );
        for f in &mut faces {
            f.reverse();
        }
        b.add(vv, faces, "ppl_acc", None, Some(0.3), true);
    }
    soft(
        b,
        [-0.20, 0.22, 0.34],
        [0.20, 0.78, 0.50],
        "ppl_acc",
        Some(m),
        0.2,
        5.0,
        16,
        Some(0.4),
    );
    soft(
        b,
        [-0.17, 0.20, 0.42],
        [0.17, 0.36, 0.78],
        "ppl_black",
        Some(m),
        0.2,
        5.0,
        14,
        Some(0.4),
    );
    soft(
        b,
        [-0.15, 0.34, 0.46],
        [0.15, 0.76, 0.60],
        "ppl_white",
        Some(m),
        0.3,
        4.0,
        14,
        Some(0.6),
    );
    ball1(
        b,
        pt(m, 0.0, 0.36, 0.70),
        0.062,
        "ppl_skin",
        10,
        7,
        None,
        None,
    );
    soft(
        b,
        [-0.18, 0.30, 0.16],
        [0.18, 0.62, 0.30],
        "ppl_black",
        Some(m),
        0.2,
        5.0,
        12,
        Some(0.4),
    );
}

fn suitcase(b: &mut Builder, h: V3, sd: f32) {
    let ang = (0.34f32).atan2(h[2] - 0.10).to_degrees();
    let m = Mat4::t(h[0] + sd * 0.03, h[1], h[2]).mul(Mat4::r(-ang, 0));
    let l = (h[2] - 0.05) / ang.to_radians().cos();
    let z0 = -l + 0.05;
    b.tube(
        &[
            pt(m, -0.07, 0.0, z0 + 0.5),
            pt(m, -0.07, 0.0, 0.0),
            pt(m, 0.07, 0.0, 0.0),
            pt(m, 0.07, 0.0, z0 + 0.5),
        ],
        0.008,
        "ppl_metal",
        6,
        Some(0.02),
        true,
        None,
    );
    soft(
        b,
        [-0.19, -0.12, z0 + 0.03],
        [0.19, 0.12, z0 + 0.60],
        "ppl_acc",
        Some(m),
        0.10,
        7.0,
        20,
        Some(0.5),
    );
    for x in [-0.11f32, -0.04, 0.04, 0.11] {
        b.boxm(
            [x - 0.008, -0.124, z0 + 0.09],
            [x + 0.008, 0.124, z0 + 0.55],
            "ppl_acc",
            0.003,
            Some(m),
            Some(0.75),
            "",
        );
    }
    for s in [-1.0f32, 1.0] {
        wheel(b, [s * 0.15, -0.08, z0 + 0.005], 0.035, 0.03, m);
    }
}

fn dog(b: &mut Builder, ph: f32, h: V3, stat: bool) {
    let m = Mat4::t(0.46, 0.95, 0.0);
    let mt = "ppl_dog";
    let tr = if stat { 0.0 } else { 1.0 };
    let bb = 0.012 * (2.0 * PPL_TAU * ph * 2.0).sin() * tr;
    let body_pts: Vec<V3> = [
        (-0.30, 0.42),
        (-0.25, 0.44),
        (-0.10, 0.43),
        (0.10, 0.42),
        (0.24, 0.44),
        (0.33, 0.50),
    ]
    .iter()
    .map(|&(y, z)| pt(m, 0.0, y, z + bb))
    .collect();
    limb(
        b,
        &body_pts,
        &[0.04, 0.085, 0.078, 0.092, 0.095, 0.055],
        &[0.04, 0.088, 0.085, 0.105, 0.10, 0.06],
        12,
        mt,
        [1.0, 0.0, 0.0],
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    let neck = [
        pt(m, 0.0, 0.28, 0.48 + bb),
        pt(m, 0.0, 0.37, 0.60 + bb),
        pt(m, 0.0, 0.42, 0.66 + bb),
    ];
    limb(
        b,
        &neck,
        &[0.07, 0.055, 0.05],
        &[0.07, 0.055, 0.05],
        10,
        mt,
        [1.0, 0.0, 0.0],
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    let headp = [
        pt(m, 0.0, 0.35, 0.68 + bb),
        pt(m, 0.0, 0.41, 0.695 + bb),
        pt(m, 0.0, 0.48, 0.68 + bb),
        pt(m, 0.0, 0.56, 0.65 + bb),
        pt(m, 0.0, 0.60, 0.64 + bb),
    ];
    limb(
        b,
        &headp,
        &[0.035, 0.062, 0.056, 0.032, 0.018],
        &[0.035, 0.062, 0.055, 0.032, 0.018],
        10,
        mt,
        [1.0, 0.0, 0.0],
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    ball1(
        b,
        pt(m, 0.0, 0.605, 0.652 + bb),
        0.012,
        "ppl_black",
        6,
        4,
        None,
        None,
    );
    for s in [-1.0f32, 1.0] {
        let ears = [
            [s * 0.045, 0.40, 0.74 + bb],
            [s * 0.075, 0.41, 0.72 + bb],
            [s * 0.085, 0.42, 0.645 + bb],
            [s * 0.055, 0.44, 0.67 + bb],
        ];
        b.add(
            xf(m, &ears),
            vec![vec![0, 1, 2, 3], vec![3, 2, 1, 0]],
            "ppl_dog_dark",
            None,
            Some(0.5),
            true,
        );
    }
    let tail = [
        pt(m, 0.0, -0.28, 0.45 + bb),
        pt(m, 0.02 * (PPL_TAU * ph * 2.0).sin(), -0.40, 0.54),
        pt(m, 0.05 * (PPL_TAU * ph * 2.0).sin(), -0.46, 0.66),
    ];
    limb(
        b,
        &tail,
        &[0.022, 0.018, 0.008],
        &[0.022, 0.018, 0.008],
        7,
        mt,
        [1.0, 0.0, 0.0],
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    for (s, y, o) in [
        (-1.0f32, 0.22f32, 0.0f32),
        (1.0, 0.22, 0.5),
        (-1.0, -0.22, 0.5),
        (1.0, -0.22, 0.0),
    ] {
        let q = PPL_TAU * (ph * 2.0 + o);
        let f = 0.13 * q.cos() * tr;
        let lift = 0.05 * (-q.sin()).max(0.0) * tr;
        let pts = [
            pt(m, s * 0.06, y, 0.42 + bb),
            pt(
                m,
                s * 0.06,
                y + f * 0.4 + if y > 0.0 { 0.03 } else { -0.05 },
                0.23 + lift * 0.6,
            ),
            pt(m, s * 0.06, y + f, 0.035 + lift),
            pt(m, s * 0.06, y + f + 0.04, 0.018 + lift),
        ];
        limb(
            b,
            &pts,
            &[0.045, 0.026, 0.019, 0.020],
            &[0.055, 0.028, 0.019, 0.018],
            8,
            mt,
            [1.0, 0.0, 0.0],
            Some(0.5),
            (true, true),
            0.0,
            0.0,
        );
    }
    let target = pt(m, 0.0, 0.34, 0.60);
    let mid = add(mul(add(h, target), 0.5), [0.0, 0.0, -0.06]);
    b.tube(
        &[h, mid, pt(m, 0.0, 0.34, 0.62 + bb)],
        0.005,
        "ppl_red",
        5,
        None,
        true,
        None,
    );
    let ks = linspace(0.0, PPL_TAU, 11);
    let collar: Vec<V3> = ks
        .iter()
        .map(|&k| {
            pt(
                m,
                0.062 * k.cos(),
                0.335 + 0.03 * k.sin(),
                0.575 + 0.058 * k.sin() + bb,
            )
        })
        .collect();
    limb(
        b,
        &collar,
        &[0.012],
        &[0.008],
        5,
        "ppl_red",
        [1.0, 0.0, 0.0],
        None,
        (true, true),
        0.0,
        0.0,
    );
}

/// Build one person mesh `p{v:02d}_{pose}_{i:02d}` (scaled by H/1.75, facing +Y).
fn person(v: usize, pose_: &'static str, i: usize, casts: &[Cast]) -> Mesh {
    let cv = casts[v];
    let mut b = Builder::new(&format!("person{v}"));
    let p = pose(pose_, i, &cv);
    let ph = if pose_ == "walk" {
        i as f32 / PPL_NW as f32
    } else {
        0.25
    };
    let h = body(&mut b, &p, &cv);
    let sit = pose_ == "sit";
    let alt = pose_ == "alt";
    if let Some(s) = cv.pack {
        if !sit {
            backpack(&mut b, &p, &cv, s);
        }
    }
    if cv.sling != 0 {
        sling(&mut b, &p, &cv, cv.sling as f32, 0.46);
    }
    if !sit {
        let empty = ArmSet::default();
        let a = if pose_ != "walk" {
            if alt {
                &cv.alt_arms
            } else {
                &cv.idle_arms
            }
        } else {
            &empty
        };
        let busy = [
            a.crossed || a.pockets,
            a.phone || a.gesture || a.crossed || a.pockets,
        ];
        let carries = [cv.carry.0, cv.carry.1];
        for s in 0..2 {
            let k = match carries[s] {
                Some(k) => k,
                None => continue,
            };
            let sd = if s == 0 { -1.0 } else { 1.0 };
            if busy[s] {
                if matches!(k, "brief" | "shop" | "shop_w" | "shop_acc") {
                    carry(
                        &mut b,
                        [sd * 0.30, 0.02, if k == "brief" { 0.37 } else { 0.48 }],
                        k,
                        0.0,
                        sd,
                        0.0,
                    );
                }
            } else {
                carry(&mut b, h[s], k, ph, sd, 0.0);
            }
        }
        if cv.cup && !busy[1] {
            cup(&mut b, h[1], p.arms[1].3);
        }
        if (cv.phone && pose_ == "walk") || a.phone {
            phone(&mut b, &p, h[1]);
        }
        if cv.stroller {
            stroller(&mut b, h);
        }
        if cv.suitcase {
            suitcase(&mut b, h[1], 1.0);
        }
        if cv.dog {
            dog(&mut b, ph, h[1], pose_ != "walk");
        }
    } else if i == 1 {
        phone(&mut b, &p, h[1]);
    }
    let mut mesh = b.build();
    let k = cv.h / 1.75;
    for q in &mut mesh.verts {
        *q = mul(*q, k);
    }
    mesh
}

fn mesh_pose_index(idx: usize) -> (usize, &'static str, usize) {
    let sit_base = 16 * PPL_PER;
    if idx >= sit_base {
        let si = (idx - sit_base) / 2;
        let i = (idx - sit_base) % 2;
        let v = match si {
            0 => 0,
            1 => 2,
            2 => 3,
            3 => 5,
            4 => 9,
            _ => 10,
        };
        (v, "sit", i)
    } else {
        let v = idx / PPL_PER;
        let r = idx % PPL_PER;
        if r < PPL_NW {
            (v, "walk", r)
        } else if r < PPL_NW + PPL_NI {
            (v, "idle", r - PPL_NW)
        } else {
            (v, "alt", r - PPL_NW - PPL_NI)
        }
    }
}
// ================================================================ street data (from assets/street.py)

const PPL_WALK: f32 = 0.15;
const PPL_UPPER: f32 = 0.45;
const PPL_PATIO: f32 = 0.60;

type P2 = (f32, f32);
fn poly_area(p: &[P2]) -> f32 {
    let n = p.len();
    let mut s = 0.0;
    for i in 0..n {
        let j = (i + 1) % n;
        s += p[i].0 * p[j].1 - p[j].0 * p[i].1;
    }
    s * 0.5
}
fn ccw(p: &[P2]) -> Vec<P2> {
    let mut v: Vec<P2> = p.to_vec();
    if poly_area(&v) < 0.0 {
        v.reverse();
    }
    v
}
fn rect_poly(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<P2> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}
fn rounded(poly: &[P2], radii: &[f32], n: usize) -> Vec<P2> {
    let mut out = Vec::new();
    let m = poly.len();
    for i in 0..m {
        let r = radii[i];
        if r == 0.0 {
            out.push(poly[i]);
            continue;
        }
        let p = [poly[i].0, poly[i].1];
        let prev = poly[(i + m - 1) % m];
        let next = poly[(i + 1) % m];
        let mut a = [prev.0 - p[0], prev.1 - p[1]];
        let mut b = [next.0 - p[0], next.1 - p[1]];
        let la = (a[0] * a[0] + a[1] * a[1]).sqrt().max(1e-9);
        let lb = (b[0] * b[0] + b[1] * b[1]).sqrt().max(1e-9);
        a = [a[0] / la, a[1] / la];
        b = [b[0] / lb, b[1] / lb];
        let dotv = (a[0] * b[0] + a[1] * b[1]).clamp(-1.0, 1.0);
        let h = dotv.acos() / 2.0;
        if h < 1e-6 {
            out.push(poly[i]);
            continue;
        }
        let d = r / h.tan();
        let bis = [a[0] + b[0], a[1] + b[1]];
        let bl = (bis[0] * bis[0] + bis[1] * bis[1]).sqrt().max(1e-9);
        let bis = [bis[0] / bl, bis[1] / bl];
        let c = [p[0] + bis[0] * r / h.sin(), p[1] + bis[1] * r / h.sin()];
        let s = [p[0] + a[0] * d - c[0], p[1] + a[1] * d - c[1]];
        let e = [p[0] + b[0] * d - c[0], p[1] + b[1] * d - c[1]];
        let t0 = s[1].atan2(s[0]);
        let dt = (e[1].atan2(e[0]) - t0 + PI).rem_euclid(PPL_TAU) - PI;
        for k in 0..=n {
            let ang = t0 + dt * k as f32 / n as f32;
            out.push((c[0] + r * ang.cos(), c[1] + r * ang.sin()));
        }
    }
    out
}

struct StreetGeom {
    walks: Vec<Vec<P2>>,
    z_up: Vec<P2>,
    z_upn: Vec<P2>,
    z_ramp: Vec<P2>,
    z_patio: Vec<P2>,
}

fn street_geom() -> &'static StreetGeom {
    use std::sync::OnceLock;
    static G: OnceLock<StreetGeom> = OnceLock::new();
    G.get_or_init(|| {
        let swa = ccw(&[
            (-120.0, -140.0),
            (-14.4, -140.0),
            (-14.4, -28.6),
            (-120.0, -28.6),
        ]);
        let mut swb_raw = vec![(-120.0, -28.6), (-14.4, -28.6), (-11.9, -26.0)];
        let r = rounded(
            &[(-11.9, -26.0), (-11.9, -10.6), (-120.0, -10.6)],
            &[0.0, 4.6, 0.0],
            10,
        );
        swb_raw.extend_from_slice(&r[1..]);
        let nw = ccw(&rounded(
            &rect_poly(-120.0, -0.6, -12.0, 72.0),
            &[0.0, 6.5, 5.5, 0.0],
            10,
        ));
        let nww = ccw(&rounded(
            &rect_poly(-120.0, 98.0, -12.6, 230.0),
            &[0.0, 6.0, 0.0, 0.0],
            10,
        ));
        let se = ccw(&rounded(
            &rect_poly(10.3, -140.0, 60.0, -10.6),
            &[0.0, 0.0, 0.0, 4.2],
            10,
        ));
        let ne = ccw(&rounded(
            &rect_poly(10.0, -0.6, 60.0, 72.0),
            &[4.5, 0.0, 0.0, 4.5],
            10,
        ));
        let nee = ccw(&rounded(
            &rect_poly(8.0, 98.0, 60.0, 230.0),
            &[4.5, 0.0, 0.0, 0.0],
            10,
        ));
        StreetGeom {
            walks: vec![swa, ccw(&swb_raw), nw, nww, se, ne, nee],
            z_up: ccw(&[
                (-58.0, -51.6),
                (-31.4, -51.6),
                (-24.6, -47.4),
                (-24.6, -19.2),
                (-58.0, -19.2),
            ]),
            z_upn: ccw(&[
                (-58.0, -19.2),
                (-41.1, -19.2),
                (-38.4, -15.6),
                (-58.0, -15.6),
            ]),
            z_ramp: ccw(&[
                (-41.1, -19.2),
                (-32.9, -19.2),
                (-29.9, -14.6),
                (-37.6, -14.6),
            ]),
            z_patio: ccw(&[
                (-35.6, -26.2),
                (-32.0, -21.9),
                (-32.0, -50.4),
                (-35.6, -46.2),
            ]),
        }
    })
}

fn in_poly(p: &[P2], x: f32, y: f32) -> bool {
    let n = p.len();
    for i in 0..n {
        let a = p[i];
        let b = p[(i + 1) % n];
        if (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) < -1e-6 {
            return false;
        }
    }
    true
}

/// `street.py: ground_z(x, y)` — road 0, sidewalk .15, plaza .15–.60.
fn ground_z(x: f32, y: f32) -> f32 {
    let g = street_geom();
    if in_poly(&g.z_patio, x, y) {
        return PPL_PATIO;
    }
    if in_poly(&g.z_up, x, y) || in_poly(&g.z_upn, x, y) {
        return PPL_UPPER;
    }
    if in_poly(&g.z_ramp, x, y) {
        let t = ((-14.6 - y) / 4.6).clamp(0.0, 1.0);
        return PPL_WALK + (PPL_UPPER - PPL_WALK) * t;
    }
    if g.walks.iter().any(|w| in_poly(w, x, y)) {
        PPL_WALK
    } else {
        0.0
    }
}

const TREEPITS: [(f32, f32); 21] = [
    (-13.8, -24.0),
    (-12.75, -18.8),
    (-15.9, -66.6),
    (-35.6, 1.1),
    (-27.5, -84.0),
    (-13.4, 110.0),
    (-13.4, 124.0),
    (-13.4, 137.5),
    (-13.4, 152.0),
    (-13.4, 168.0),
    (-13.4, 185.0),
    (-13.4, 200.0),
    (9.65, 108.0),
    (9.65, 143.0),
    (9.65, 158.0),
    (9.65, 174.0),
    (9.65, 192.0),
    (-46.5, 100.6),
    (-60.0, 100.6),
    (-32.0, 100.6),
    (-74.0, 100.6),
];

const GRATES: [(f32, f32, f32, usize); 13] = [
    (-20.6, -40.0, 1.5, 4),
    (-20.6, -70.0, 1.5, 5),
    (11.9, -33.0, 1.5, 3),
    (11.7, -56.0, 1.5, 4),
    (-15.4, 26.0, 1.5, 5),
    (-15.6, 51.0, 1.5, 4),
    (12.2, 24.0, 1.5, 4),
    (12.2, 52.0, 1.5, 4),
    (-16.0, 116.0, 1.5, 4),
    (-16.0, 160.0, 1.5, 4),
    (11.0, 150.0, 1.5, 4),
    (-58.7, 26.0, 1.5, 5),
    (-58.7, 56.0, 1.5, 4),
];

fn arange_f32(a: f32, b: f32, step: f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut i = 0i32;
    loop {
        let v = a + i as f32 * step;
        if (step > 0.0 && v >= b) || (step < 0.0 && v <= b) {
            break;
        }
        out.push(v);
        i += 1;
        if i > 10000 {
            break;
        }
    }
    out
}

fn put_rec(
    rec: &mut Vec<(String, Mat4)>,
    kind: &str,
    x: f32,
    y: f32,
    yaw: f32,
    z: Option<f32>,
    s: f32,
) {
    let zz = z.unwrap_or_else(|| ground_z(x, y));
    let m = Mat4::t(x, y, zz).mul(Mat4::r(yaw, 2)).mul(Mat4::s(s, s, s));
    rec.push((kind.to_string(), m));
}

struct StreetData {
    rec: Vec<(String, Mat4)>,
    foot: HashMap<String, [f32; 4]>,
    chairs: HashMap<String, Vec<Mat4>>,
}

/// Footprint of each street.py PROP: the x/y bounds of its vertices between z = .08 and
/// z = 1.9 m, exactly the filter `people.py:_street` applies before building the Plan.
fn prop_foot(kind: &str) -> [f32; 4] {
    match kind {
        "lamp" => [-0.12, -0.17, 0.12, 0.12],
        "signal" => [-0.14, -0.34, 0.14, 0.17],
        "ped" => [-0.08, -0.08, 0.08, 0.08],
        "booth" => [-0.72, -0.72, 0.72, 0.72],
        "bigbelly" => [-0.69, -0.36, 0.69, 0.37],
        "pillar" => [-0.62, -0.45, 0.62, 0.45],
        "linkkiosk" => [-0.36, -0.168, 0.36, 0.168],
        "bikerack" => [-2.22, -0.95, 2.55, 0.95],
        "mailbox" => [-0.27, -0.26, 0.27, 0.26],
        "bin" => [-0.305, -0.305, 0.305, 0.305],
        "newsstand" => [-1.15, -2.412, 1.112, 2.14],
        "foodcart" | "ped_foodcart" => [-0.95, -1.47, 0.92, 1.47],
        "vendor" | "ped_vendor" => [-0.95, -1.212, 0.672, 1.2],
        "shelter" => [-0.63, -2.168, 0.55, 2.05],
        "hydrant" => [-0.19, -0.15, 0.19, 0.19],
        "newsbox" => [-1.27, -0.21, 1.27, 0.21],
        "busdock" => [-0.315, -4.763, 1.415, 4.943],
        "bollard" => [-0.079, -0.079, 0.079, 0.079],
        "post" => [-0.15, 0.013, 0.15, 0.022],
        "stop" => [-0.2, 0.03, 0.2, 0.05],
        "mast" => [0.0, 0.0, 0.0, 0.0],
        "bench" | "ped_bench" => [-0.95, -0.382, 0.95, 0.262],
        "planter" => [-0.68, -0.68, 0.68, 0.68],
        "cone" => [-0.093, -0.093, 0.093, 0.093],
        "steam" => [-0.257, -0.257, 0.257, 0.257],
        "police" => [-1.2, -0.03, 1.25, 0.03],
        "treebox" => [-0.93, -0.93, 0.93, 0.93],
        _ => [0.0, 0.0, 0.0, 0.0],
    }
}

fn cafe_chairs(kind: &str) -> Vec<Mat4> {
    let (c, parasol): (&str, Option<&str>) = match kind {
        "cafe_red" | "ped_cafe_red" => ("st_c_red", None),
        "cafe_green" | "ped_cafe_green" => ("st_c_green", None),
        "cafe_um" | "ped_cafe_um" => ("st_c_white", Some("st_cloth_red")),
        "cafe_um2" | "ped_cafe_um2" => ("st_c_black", Some("st_cloth_white")),
        _ => return Vec::new(),
    };
    let seed = match parasol {
        Some(s) => format!("('{}', '{}')", c, s),
        None => format!("('{}', None)", c),
    };
    let mut r = Rng::from_str(&seed);
    let cnt = if parasol.is_some() { 3 } else { 4 };
    let base = if parasol.is_some() { 120.0 } else { 90.0 };
    let mut out = Vec::with_capacity(cnt);
    for k in 0..cnt {
        let a = k as f32 * base + rng_range(&mut r, -25.0, 25.0);
        let ar = a.to_radians();
        let x = 0.62 * ar.cos();
        let y = 0.62 * ar.sin();
        let yaw = a + 90.0 + rng_range(&mut r, -20.0, 20.0);
        out.push(Mat4::tv([x, y, 0.0]).mul(Mat4::r(yaw, 2)));
    }
    out
}

fn street_data() -> &'static StreetData {
    use std::sync::OnceLock;
    static D: OnceLock<StreetData> = OnceLock::new();
    D.get_or_init(|| {
        let mut rec: Vec<(String, Mat4)> = Vec::new();
        let mut r = Rng::from_str("furnish");
        let put = |rec: &mut Vec<(String, Mat4)>,
                   kind: &str,
                   x: f32,
                   y: f32,
                   yaw: f32,
                   z: Option<f32>,
                   s: f32| {
            put_rec(rec, kind, x, y, yaw, z, s);
        };
        for y in [-60.0f32, -88.0] {
            put(&mut rec, "lamp", -14.9, y, 0.0, None, 1.0);
        }
        put(&mut rec, "lamp", -14.9, -38.6, 0.0, None, 1.0);
        for y in [-27.0f32, -52.0, -78.0] {
            put(&mut rec, "lamp", 10.75, y, 180.0, None, 1.0);
        }
        for y in [22.0f32, 50.0] {
            put(&mut rec, "lamp", -12.5, y, 0.0, None, 1.0);
            put(&mut rec, "lamp", 10.5, y + 10.0, 180.0, None, 1.0);
        }
        for y in [116.0f32, 144.0, 173.0, 198.0] {
            put(&mut rec, "lamp", -13.1, y, 0.0, None, 1.0);
            put(&mut rec, "lamp", 8.5, y + 8.0, 180.0, None, 1.0);
        }
        for x in [-27.2f32, -50.0] {
            put(&mut rec, "lamp", x, -11.15, 90.0, None, 1.0);
        }
        for x in [-30.0f32, -52.0] {
            put(&mut rec, "lamp", x, -0.05, -90.0, None, 1.0);
            put(&mut rec, "lamp", x, 98.6, -90.0, None, 1.0);
            put(&mut rec, "lamp", x + 8.0, 71.4, 90.0, None, 1.0);
        }
        for (x, y, a) in [
            (-12.55f32, -14.0f32, 0.0f32),
            (10.9, -13.2, 180.0),
            (-13.2, 2.6, -90.0),
            (10.7, 4.1, 180.0),
            (-12.6, 65.2, 0.0),
            (10.6, 65.4, 180.0),
            (-13.4, 100.6, -90.0),
            (8.6, 103.4, 180.0),
        ] {
            put(&mut rec, "signal", x, y, a, None, 1.0);
        }
        for (x, y, a) in [
            (-20.5f32, -11.1f32, 0.0f32),
            (-20.5, -0.1, 180.0),
            (-12.5, 41.0, 0.0),
            (10.5, 41.0, 90.0),
            (-21.0, 98.5, 180.0),
            (-21.0, 71.4, 0.0),
        ] {
            put(&mut rec, "ped", x, y, a, None, 1.0);
        }
        put(&mut rec, "booth", -23.2, -13.2, 0.0, None, 1.0);
        put(&mut rec, "bigbelly", -20.9, -12.4, 0.0, None, 1.0);
        put(&mut rec, "pillar", -17.0, -13.3, 90.0, None, 1.0);
        put(&mut rec, "pillar", -31.8, -12.6, 90.0, None, 0.85);
        put(&mut rec, "linkkiosk", -42.6, -12.4, 90.0, None, 1.0);
        put(&mut rec, "bikerack", -36.6, -12.6, 0.0, None, 0.95);
        put(&mut rec, "mailbox", -40.4, -11.6, 0.0, None, 1.0);
        put(&mut rec, "bin", -33.4, -11.6, 0.0, None, 1.0);
        put(&mut rec, "newsstand", -14.75, -27.7 - 0.6, 0.0, None, 0.96);
        put(&mut rec, "foodcart", -15.4, -34.9, 0.0, None, 1.0);
        put(&mut rec, "vendor", -15.9, -43.4, 0.0, None, 1.0);
        put(&mut rec, "vendor", -15.8, -49.3, 0.0, None, 1.0);
        put(&mut rec, "foodcart", 12.1, -67.4, 180.0, None, 1.0);
        put(&mut rec, "shelter", -15.7, -56.4, 0.0, None, 1.0);
        put(&mut rec, "foodcart", -14.2, 11.8, 0.0, None, 1.0);
        put(&mut rec, "foodcart", 12.6, -86.0, 0.0, None, 1.0);
        put(&mut rec, "foodcart", -14.5, 34.0, 180.0, None, 1.0);
        put(&mut rec, "vendor", 11.6, -38.2, 180.0, None, 0.9);
        put(&mut rec, "vendor", -15.6, 113.5, 0.0, None, 1.0);
        put(&mut rec, "foodcart", 10.3, 121.0, 180.0, None, 1.0);
        put(&mut rec, "shelter", -14.3, 46.4, 0.0, None, 1.0);
        put(&mut rec, "newsstand", 11.9, 47.2, 180.0, None, 0.82);
        put(&mut rec, "newsstand", -16.6, 140.0, 0.0, None, 0.9);
        for (x, y) in [
            (-47.0f32, -13.0f32),
            (-19.2, -37.2),
            (-15.6, -71.8),
            (11.4, -21.5),
            (11.4, -44.6),
            (11.4, -62.0),
            (-13.4, 15.2),
            (-13.3, 31.0),
            (-13.4, 62.4),
            (11.1, 14.0),
            (11.1, 39.0),
            (11.0, 59.0),
            (-14.3, 107.0),
            (-14.0, 130.0),
            (9.2, 112.0),
            (9.2, 139.0),
            (9.2, 166.0),
            (-48.7, -28.4),
            (-37.0, -46.4),
            (-34.6, -73.0),
        ] {
            let yaw = rng_range(&mut r, 0.0, 360.0);
            put(&mut rec, "bin", x, y, yaw, None, 1.0);
        }
        for (x, y, a) in [
            (-15.5f32, -79.0f32, -90.0f32),
            (11.3, -30.6, 90.0),
            (-13.2, 27.4, -90.0),
            (11.0, 20.3, 90.0),
            (-28.0, -11.7, 180.0),
            (-14.1, 149.0, -90.0),
        ] {
            put(&mut rec, "newsbox", x, y, a, None, 1.0);
        }
        for (x, y) in [
            (-15.1f32, -64.0f32),
            (10.9, -34.6),
            (-12.7, 39.0),
            (10.6, 12.4),
            (-55.0, 0.0),
            (-13.4, 120.0),
            (8.6, 133.0),
        ] {
            let yaw = rng_range(&mut r, 0.0, 360.0);
            put(&mut rec, "hydrant", x, y, yaw, None, 1.0);
        }
        for (x, y, a) in [
            (-18.8f32, 2.9f32, 0.0f32),
            (11.0, -58.5, 90.0),
            (-13.1, 56.0, -90.0),
            (-14.0, 157.0, -90.0),
        ] {
            put(&mut rec, "mailbox", x, y, a, None, 1.0);
        }
        for (x, y, a) in [
            (-21.2f32, 1.0f32, 90.0f32),
            (-45.8, 1.3, 0.0),
            (11.0, -24.6, 0.0),
            (-13.1, 18.6, 0.0),
            (11.0, 56.0, 0.0),
            (-13.4, 134.0, 0.0),
            (-15.4, -82.0, 0.0),
        ] {
            put(&mut rec, "linkkiosk", x, y, a, None, 1.0);
        }
        put(&mut rec, "bikerack", 11.4, -47.8, 90.0, None, 0.9);
        put(&mut rec, "bikerack", -16.4, 8.4, 0.0, None, 0.8);
        put(&mut rec, "bikerack", -40.0, 2.4, 0.0, None, 1.0);
        put(&mut rec, "busdock", -13.0, 163.0, 0.0, None, 1.0);
        let mut bollards: Vec<(f32, f32)> = Vec::new();
        for y in arange_f32(-58.0, -72.0, -1.9) {
            bollards.push((-23.4, y));
        }
        for y in arange_f32(14.0, 40.0, 2.6) {
            bollards.push((7.55, y));
        }
        for y in arange_f32(48.4, 66.0, 2.6) {
            bollards.push((7.55, y));
        }
        for k in 0..4 {
            bollards.push((-22.6 + k as f32 * 1.5, -11.0));
        }
        for k in 0..3 {
            bollards.push((-35.0 - 1.5 * k as f32, -14.3));
        }
        for (x, y) in bollards {
            put(&mut rec, "bollard", x, y, 0.0, None, 1.0);
        }
        for y in [-73.4f32, -54.2, -46.9] {
            put(&mut rec, "post", -14.75, y, 0.0, None, 1.0);
        }
        for (x, y, a) in [
            (10.65f32, -47.0f32, 180.0f32),
            (10.65, -72.0, 180.0),
            (10.35, 28.0, 180.0),
            (10.35, 53.0, 180.0),
            (-12.4, 24.6, 0.0),
            (-12.4, 59.6, 0.0),
            (-36.0, -11.0, 90.0),
            (-33.0, -0.1, -90.0),
            (-56.0, -0.1, -90.0),
            (-13.0, 141.0, 0.0),
            (8.4, 125.0, 180.0),
            (8.4, 151.0, 180.0),
        ] {
            put(&mut rec, "post", x, y, a, None, 1.0);
        }
        put(&mut rec, "stop", -14.75, -59.2, 90.0, None, 1.0);
        put(&mut rec, "stop", -12.4, 43.0 + 6.2, 90.0, None, 1.0);
        for (x, y) in [(-37.4f32, -47.5f32), (-37.8, -59.3), (-38.1, -69.4)] {
            let yaw = rng_range(&mut r, -6.0, 6.0);
            put(&mut rec, "mast", x, y, yaw, None, 1.0);
        }
        let tb = [
            (-44.0f32, -48.6f32),
            (-41.6, -46.8),
            (-39.6, -49.2),
            (-46.9, -49.3),
            (-42.2, -55.6),
            (-46.1, -57.2),
            (-44.6, -61.8),
            (-39.9, -63.4),
            (-47.4, -66.4),
            (-43.6, -68.5),
            (-36.2, -56.5),
            (-35.6, -66.2),
        ];
        for (i, (x, y)) in tb.iter().enumerate() {
            let yaw = rng_range(&mut r, 0.0, 360.0);
            let kind = ["cafe_green", "cafe_red", "cafe_green"][i % 3];
            put(&mut rec, kind, *x, *y, yaw, None, 1.0);
        }
        for (x, y, a) in [
            (-34.6f32, -28.4f32, -90.0f32),
            (-34.6, -33.4, -90.0),
            (-34.6, -40.6, -90.0),
            (-48.6, -54.5, -90.0),
            (-48.6, -60.5, -90.0),
            (-27.4, -60.3, 150.0),
        ] {
            put(&mut rec, "bench", x, y, a, None, 1.0);
        }
        for (x, y) in [(-48.9f32, -44.4f32), (-48.9, -33.2)] {
            put(&mut rec, "planter", x, y, 0.0, None, 1.0);
        }
        for y in [19.0f32, 22.4, 25.8, 29.2, 36.0, 39.4, 50.5, 53.9, 57.3] {
            put(&mut rec, "planter", 8.55, y, 0.0, None, 1.0);
        }
        for (y, k) in [
            (16.2f32, "cafe_um"),
            (20.7, "cafe_red"),
            (24.1, "cafe_um"),
            (27.5, "cafe_red"),
            (31.2, "cafe_um2"),
            (33.6, "cafe_red"),
            (37.7, "cafe_um"),
            (49.0, "cafe_red"),
            (52.2, "cafe_um"),
            (55.6, "cafe_red"),
            (59.6, "cafe_um2"),
            (62.6, "cafe_red"),
        ] {
            let x = 8.85 + rng_norm(&mut r, 0.12);
            let yaw = rng_range(&mut r, 0.0, 360.0);
            put(&mut rec, k, x, y, yaw, None, 1.0);
        }
        for y in [15.0f32, 35.0, 60.8] {
            put(&mut rec, "bench", 10.9, y, 90.0, None, 1.0);
        }
        for (x, y) in [
            (-12.5f32, -47.4f32),
            (-12.2, -46.3),
            (-12.4, -45.1),
            (-13.6, -44.6),
            (-13.7, -48.0),
            (6.4, 127.8),
            (6.1, 129.6),
            (6.3, 131.6),
            (7.2, 132.4),
        ] {
            let yaw = rng_range(&mut r, 0.0, 90.0);
            put(&mut rec, "cone", x, y, yaw, None, 1.0);
        }
        put(&mut rec, "steam", -13.35, -46.2, 0.0, None, 1.0);
        put(&mut rec, "steam", 7.1, 129.8, 0.0, None, 1.0);
        for k in 0..4 {
            put(
                &mut rec,
                "jersey",
                7.7,
                100.2 + k as f32 * 3.1,
                0.0,
                None,
                1.0,
            );
        }
        for k in 0..3 {
            let yaw = rng_norm(&mut r, 4.0);
            put(
                &mut rec,
                "police",
                -17.5 + k as f32 * 2.7,
                70.6,
                yaw,
                None,
                1.0,
            );
        }
        for k in 0..7 {
            put(
                &mut rec,
                "shed",
                -16.7,
                176.0 + k as f32 * 3.0,
                0.0,
                None,
                1.0,
            );
        }
        for k in 0..6 {
            put(
                &mut rec,
                "shed",
                12.2,
                178.0 + k as f32 * 3.0,
                0.0,
                None,
                1.0,
            );
        }
        for (x, y) in [
            (-6.6f32, -27.2f32),
            (-2.4, -47.0),
            (5.4, -42.5),
            (-11.2, -50.8),
            (-6.8, -73.0),
            (1.7, -32.6),
            (5.8, -70.6),
            (-2.3, -84.0),
            (-8.5, -2.6),
            (-2.1, -5.4),
            (4.9, -2.4),
            (6.9, -9.2),
            (-30.0, -7.2),
            (-43.0, -4.6),
            (-25.5, -4.6),
            (-55.0, -7.4),
            (-3.5, 14.0),
            (2.7, 20.5),
            (-7.4, 24.0),
            (-0.2, 37.4),
            (-3.5, 52.0),
            (5.4, 49.6),
            (-7.2, 61.0),
            (-6.0, 78.0),
            (2.2, 84.2),
            (-1.2, 90.0),
            (-28.0, 81.0),
            (-40.0, 91.0),
            (-4.0, 109.0),
            (2.5, 115.5),
            (-7.6, 127.0),
            (-0.4, 141.0),
            (4.0, 154.0),
            (-5.0, 166.0),
            (-9.0, 179.0),
            (1.0, 188.0),
        ] {
            let kind = if r.f32() < 0.45 {
                "manhole2"
            } else {
                "manhole"
            };
            let yaw = rng_range(&mut r, 0.0, 360.0);
            put(&mut rec, kind, x, y, yaw, Some(0.013), 1.0);
        }
        for (x, y, a) in [
            (-6.6f32, -50.6f32, 2.0f32),
            (1.5, -40.3, -3.0),
            (-3.4, 21.6, 1.0),
            (-33.0, -2.2, 91.0),
            (0.5, 106.0, 2.0),
        ] {
            put(&mut rec, "plate", x, y, a, None, 1.0);
        }
        for (x, y, a) in [
            (-14.1f32, -46.0f32, 0.0f32),
            (-14.1, -78.0, 0.0),
            (10.0, -39.4, 0.0),
            (10.0, -66.0, 0.0),
            (-11.7, 14.0, 0.0),
            (-11.7, 48.6, 0.0),
            (-32.4, -10.3, 90.0),
            (-32.4, -0.9, 90.0),
            (9.7, 8.9 + 2.0, 0.0),
            (-12.3, 112.0, 0.0),
            (7.7, 112.0, 0.0),
            (-12.3, 158.0, 0.0),
        ] {
            put(&mut rec, "drain", x, y, a, Some(0.0), 1.0);
        }
        for (x, y, _w, n) in GRATES {
            for k in 0..n {
                put(
                    &mut rec,
                    "grate",
                    x,
                    y - n as f32 * 0.46 + 0.46 + k as f32 * 0.92,
                    0.0,
                    Some(PPL_WALK),
                    1.0,
                );
            }
        }
        put(&mut rec, "treebox", 8.6, 12.0, 2.0, Some(0.0), 1.0);
        for y in [12.0f32, 31.0, 50.5, 65.2] {
            put(&mut rec, "lamp", -58.0, y, 180.0, None, 1.0);
        }
        for y in [9.6f32, 15.4, 21.2, 38.4, 46.0, 52.2, 59.4] {
            put(&mut rec, "planter", -59.4, y, 0.0, None, 1.0);
        }
        let ped_cafes = [
            (-63.0f32, 11.5f32),
            (-63.8, 14.0),
            (-63.0, 16.4),
            (-63.8, 24.6),
            (-63.0, 27.0),
            (-63.8, 29.4),
            (-63.0, 41.6),
            (-63.8, 44.0),
            (-63.0, 51.0),
            (-63.8, 53.4),
            (-63.0, 55.8),
            (-63.8, 66.8),
        ];
        for (i, (x, y)) in ped_cafes.iter().enumerate() {
            let kind = [
                "ped_cafe_um",
                "ped_cafe_green",
                "ped_cafe_um2",
                "ped_cafe_red",
            ][i % 4];
            put(&mut rec, kind, *x, *y, (i * 77) as f32 % 360.0, None, 1.0);
        }
        put(&mut rec, "ped_foodcart", -59.2, 18.2, 180.0, None, 1.0);
        put(&mut rec, "ped_vendor", -59.0, 36.0, 180.0, None, 0.9);
        put(&mut rec, "ped_foodcart", -59.2, 62.6, 180.0, None, 1.0);
        put(&mut rec, "newsstand", -64.0, 33.4, 0.0, None, 0.8);
        put(&mut rec, "ped_vendor", -64.0, 59.6, 0.0, None, 0.9);
        put(&mut rec, "bikerack", -59.2, 48.8, 90.0, None, 0.8);
        put(&mut rec, "bikerack", -59.2, 6.6, 90.0, None, 0.8);
        for (x, y) in [
            (-59.4f32, 13.4f32),
            (-59.4, 29.4),
            (-64.4, 38.8),
            (-59.4, 57.6),
            (-64.4, 63.6),
        ] {
            put(&mut rec, "bin", x, y, (y * 31.0) % 360.0, None, 1.0);
        }
        for y in [24.0f32, 41.2, 55.0] {
            put(&mut rec, "ped_bench", -59.3, y, 90.0, None, 1.0);
        }
        for x in [-64.6f32, -63.3, -62.0, -60.7] {
            put(&mut rec, "bollard", x, 71.2, 0.0, None, 1.0);
        }
        for x in [-64.6f32, -63.3, -62.0, -60.7, -59.4, -58.1] {
            put(&mut rec, "bollard", x, 4.4, 0.0, None, 1.0);
        }
        put(&mut rec, "linkkiosk", -64.6, 69.6, 0.0, None, 1.0);
        put(&mut rec, "linkkiosk", -64.6, 21.4, 0.0, None, 1.0);

        let mut foot: HashMap<String, [f32; 4]> = HashMap::new();
        let mut chairs: HashMap<String, Vec<Mat4>> = HashMap::new();
        let mut kinds: Vec<String> = rec.iter().map(|(k, _)| k.clone()).collect();
        kinds.sort();
        kinds.dedup();
        for k in kinds {
            let f = if k.contains("cafe") {
                [0.0, 0.0, 0.0, 0.0]
            } else {
                prop_foot(&k)
            };
            if k.contains("cafe") {
                chairs.insert(k.clone(), cafe_chairs(&k));
            }
            foot.insert(k, f);
        }
        StreetData { rec, foot, chairs }
    })
}

const PPL_GX: f32 = -60.0;
const PPL_GY: f32 = -95.0;
const PPL_GW: usize = 304;
const PPL_GH: usize = 1228;
const PPL_CELL: f32 = 0.25;
const PPL_LANE_X0: f32 = -68.0;
const PPL_LANE_W: usize = 136;

type WalkRect = (f32, f32, f32, f32);

const WALKABLE: [WalkRect; 17] = [
    (-24.2, -95.0, -14.75, -28.6),
    (-24.2, -30.0, -11.75, -10.95),
    (-49.2, -74.2, -24.0, -15.8),
    (-60.0, -15.4, -20.0, -10.95),
    (-49.2, -95.0, -42.7, -74.0),
    (-21.2, -11.2, -14.1, 0.0),
    (-60.0, -0.3, -12.35, 3.1),
    (-17.7, -0.3, -12.35, 71.6),
    (-60.0, 66.6, -12.35, 71.6),
    (-19.3, 71.4, -13.3, 98.6),
    (-60.0, 98.4, -13.0, 104.6),
    (-18.4, 98.4, -13.0, 212.0),
    (10.65, -95.0, 14.7, -10.95),
    (10.95, -11.2, 14.1, 0.0),
    (10.35, -0.3, 14.2, 71.6),
    (8.7, 71.4, 12.3, 98.6),
    (8.4, 98.4, 12.8, 212.0),
];

const LANE: [WalkRect; 3] = [
    (-65.2, 3.0, -57.55, 71.6),
    (-65.2, -0.3, -37.0, 3.1),
    (-65.2, 66.6, -37.0, 71.6),
];

const GOALS: [(&str, f32, f32, f32, f32); 14] = [
    ("S", -24.0, -95.0, -14.0, -93.5),
    ("PS", -49.0, -95.0, -42.0, -93.5),
    ("N", -18.5, 210.0, -13.0, 212.0),
    ("AwS", -60.0, -15.0, -58.5, -10.9),
    ("AwN", -60.0, -0.5, -58.5, 3.0),
    ("BwS", -60.0, 66.0, -58.5, 71.6),
    ("BwN", -60.0, 98.0, -58.5, 104.7),
    ("PL", -47.0, -58.0, -36.0, -56.0),
    ("ES", 10.0, -95.0, 15.0, -93.5),
    ("EN", 8.0, 210.0, 13.0, 212.0),
    ("WS", -65.2, -0.3, -57.6, 1.2),
    ("WN", -65.2, 70.4, -57.6, 71.6),
    ("WSE", -38.5, -0.3, -37.0, 3.1),
    ("WNE", -38.5, 66.6, -37.0, 71.6),
];

fn goal_rect(name: &str) -> (f32, f32, f32, f32) {
    GOALS
        .iter()
        .find(|g| g.0 == name)
        .map(|g| (g.1, g.2, g.3, g.4))
        .expect("goal")
}

struct GoalField {
    ex: Vec<f32>,
    ey: Vec<f32>,
    #[allow(dead_code)]
    ok: Vec<bool>,
    i0: usize,
    rows: usize,
    cols: usize,
}

struct Plan {
    x0: f32,
    w: usize,
    split: bool,
    rec: Vec<(String, Mat4)>,
    foot: HashMap<String, [f32; 4]>,
    chairs: HashMap<String, Vec<Mat4>>,
    x: Vec<f32>,
    y: Vec<f32>,
    free: Vec<bool>,
    d: Vec<f32>,
    hard: Vec<f32>,
    gx: Vec<f32>,
    gy: Vec<f32>,
    fields: HashMap<String, GoalField>,
}

fn eik(u: &mut Vec<f32>, cost: Option<&[f32]>, cconst: f32, rows: usize, cols: usize, n: usize) {
    let mut next = vec![0.0f32; rows * cols];
    match cost {
        None => {
            for _ in 0..n {
                for i in 0..rows {
                    let base = i * cols;
                    for j in 0..cols {
                        let idx = base + j;
                        let l = if j > 0 { u[idx - 1] } else { 1e6 };
                        let r = if j + 1 < cols { u[idx + 1] } else { 1e6 };
                        let dn = if i > 0 { u[idx - cols] } else { 1e6 };
                        let up = if i + 1 < rows { u[idx + cols] } else { 1e6 };
                        let a = if l < r { l } else { r };
                        let b = if dn < up { dn } else { up };
                        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                        let g = hi - lo;
                        let c = cconst;
                        let val = if g >= c {
                            lo + c
                        } else {
                            (lo + hi + (2.0 * c * c - g * g).max(0.0).sqrt()) * 0.5
                        };
                        next[idx] = if u[idx] < val { u[idx] } else { val };
                    }
                }
                std::mem::swap(u, &mut next);
            }
        }
        Some(cs) => {
            for _ in 0..n {
                for i in 0..rows {
                    let base = i * cols;
                    for j in 0..cols {
                        let idx = base + j;
                        let l = if j > 0 { u[idx - 1] } else { 1e6 };
                        let r = if j + 1 < cols { u[idx + 1] } else { 1e6 };
                        let dn = if i > 0 { u[idx - cols] } else { 1e6 };
                        let up = if i + 1 < rows { u[idx + cols] } else { 1e6 };
                        let a = if l < r { l } else { r };
                        let b = if dn < up { dn } else { up };
                        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                        let g = hi - lo;
                        let c = cs[idx];
                        let val = if g >= c {
                            lo + c
                        } else {
                            (lo + hi + (2.0 * c * c - g * g).max(0.0).sqrt()) * 0.5
                        };
                        next[idx] = if u[idx] < val { u[idx] } else { val };
                    }
                }
                std::mem::swap(u, &mut next);
            }
        }
    }
}

fn poly_fill(free: &mut [bool], x: &[f32], y: &[f32], w: usize, q: &[(f32, f32)]) {
    if q.is_empty() {
        return;
    }
    let mut minx = f32::MAX;
    let mut miny = f32::MAX;
    let mut maxx = f32::MIN;
    let mut maxy = f32::MIN;
    for &(qx, qy) in q {
        minx = minx.min(qx);
        maxx = maxx.max(qx);
        miny = miny.min(qy);
        maxy = maxy.max(qy);
    }
    let x0 = minx - 0.3;
    let x1 = maxx + 0.3;
    let y0 = miny - 0.3;
    let y1 = maxy + 0.3;
    let ix: Vec<usize> = (0..w).filter(|&i| x[i] > x0 && x[i] < x1).collect();
    let iy: Vec<usize> = (0..PPL_GH).filter(|&i| y[i] > y0 && y[i] < y1).collect();
    if ix.is_empty() || iy.is_empty() {
        return;
    }
    for &jy in &iy {
        let py = y[jy];
        for &jx in &ix {
            let px = x[jx];
            let mut ins = false;
            let n = q.len();
            for i in 0..n {
                let (ax, ay) = q[i];
                let (bx, by) = q[(i + 1) % n];
                if ay != by {
                    if ((ay > py) != (by > py)) && px < (bx - ax) * (py - ay) / (by - ay) + ax {
                        ins = !ins;
                    }
                }
            }
            if ins {
                free[jy * w + jx] = false;
            }
        }
    }
}

fn seg_poly(p: (f32, f32), q: (f32, f32), w0: f32, w1: f32) -> Vec<P2> {
    let dx = q.0 - p.0;
    let dy = q.1 - p.1;
    let l = (dx * dx + dy * dy).sqrt().max(1e-9);
    let d = (dx / l, dy / l);
    let n = (-d.1, d.0);
    vec![
        (p.0 + n.0 * w0, p.1 + n.1 * w0),
        (q.0 + n.0 * w0, q.1 + n.1 * w0),
        (q.0 + n.0 * w1, q.1 + n.1 * w1),
        (p.0 + n.0 * w1, p.1 + n.1 * w1),
    ]
}

fn solid_polys() -> Vec<Vec<P2>> {
    let r = |a: f32, b: f32, c: f32, d: f32| -> Vec<P2> { vec![(a, b), (c, b), (c, d), (a, d)] };
    let mut out = Vec::new();
    out.push(vec![
        (-32.1, -21.4),
        (-30.5, -15.9),
        (-24.4, -15.9),
        (-24.4, -48.3),
        (-31.2, -52.7),
        (-32.1, -51.0),
    ]);
    out.push(seg_poly((-37.7, -25.2), (-30.35, -16.0), 0.1, -1.1));
    out.push(seg_poly((-38.25, -15.2), (-43.9, -22.9), -0.1, 1.1));
    out.push(r(-53.0, -15.7, -38.2, -15.0));
    out.push(r(-53.0, -24.8, -49.0, -15.0));
    let a = linspace(0.0, PPL_TAU, 20);
    out.push(
        a[..19]
            .iter()
            .map(|&q| (-40.1 + 2.5 * q.cos(), -35.35 + 4.0 * q.sin()))
            .collect(),
    );
    out.push(r(-46.75, -37.6, -43.75, -31.0));
    out.push(r(-46.75, -47.6, -43.75, -41.0));
    out.push(seg_poly((-34.1, -61.6), (-24.15, -55.75), 0.1, -0.55));
    out.push(seg_poly((-32.9, -69.3), (-24.1, -64.2), 0.1, -0.55));
    out.push(vec![
        (-31.3, -55.8),
        (-24.5, -51.3),
        (-24.2, -48.0),
        (-31.2, -52.6),
    ]);
    out.push(r(-42.4, -96.0, -17.8, -74.3));
    out.push(
        [
            (-4.5f32, 0.4f32),
            (-4.5, -2.3),
            (-3.3, -2.3),
            (-3.3, -5.4),
            (1.1, -5.4),
            (1.1, -2.3),
            (1.6, -2.3),
            (1.6, 0.4),
        ]
        .iter()
        .map(|&(a0, c0)| {
            (
                -26.0 + 0.832 * a0 - 0.555 * c0,
                -50.9 + 0.555 * a0 + 0.832 * c0,
            )
        })
        .collect(),
    );
    out
}

fn dist_field(free: &[bool], rows: usize, cols: usize) -> Vec<f32> {
    let mut u: Vec<f32> = free.iter().map(|&f| if f { 1e6 } else { 0.0 }).collect();
    eik(&mut u, None, PPL_CELL, rows, cols, 12);
    for x in &mut u {
        *x = x.min(3.0);
    }
    u
}

fn gradient(d: &[f32], rows: usize, cols: usize, cell: f32) -> (Vec<f32>, Vec<f32>) {
    let mut gx = vec![0.0f32; rows * cols];
    let mut gy = vec![0.0f32; rows * cols];
    for i in 0..rows {
        for j in 0..cols {
            let idx = i * cols + j;
            gx[idx] = if j == 0 {
                (d[idx + 1] - d[idx]) / cell
            } else if j + 1 == cols {
                (d[idx] - d[idx - 1]) / cell
            } else {
                (d[idx + 1] - d[idx - 1]) / (2.0 * cell)
            };
            gy[idx] = if i == 0 {
                (d[idx + cols] - d[idx]) / cell
            } else if i + 1 == rows {
                (d[idx] - d[idx - cols]) / cell
            } else {
                (d[idx + cols] - d[idx - cols]) / (2.0 * cell)
            };
        }
    }
    (gx, gy)
}

impl Plan {
    fn new(x0: f32, w: usize, walk: &[WalkRect], split: bool) -> Plan {
        let sd = street_data();
        let x: Vec<f32> = (0..w).map(|i| x0 + (i as f32 + 0.5) * PPL_CELL).collect();
        let y: Vec<f32> = (0..PPL_GH)
            .map(|i| PPL_GY + (i as f32 + 0.5) * PPL_CELL)
            .collect();
        let mut m = vec![false; PPL_GH * w];
        for &(x0r, y0r, x1r, y1r) in walk {
            for (jy, &yy) in y.iter().enumerate() {
                if yy > y0r && yy < y1r {
                    for (jx, &xx) in x.iter().enumerate() {
                        if xx > x0r && xx < x1r {
                            m[jy * w + jx] = true;
                        }
                    }
                }
            }
        }
        let mut polys = solid_polys();
        for &(px, py) in &TREEPITS {
            polys.push(vec![
                (px - 0.62, py - 0.62),
                (px + 0.62, py - 0.62),
                (px + 0.62, py + 0.62),
                (px - 0.62, py + 0.62),
            ]);
        }
        let flat = [
            "manhole", "manhole2", "plate", "drain", "grate", "shed", "jersey",
        ];
        for (k, mat) in &sd.rec {
            if flat.contains(&k.as_str()) {
                continue;
            }
            let f = sd.foot.get(k).copied().unwrap_or([0.0; 4]);
            let (a, b0, c, d) = (f[0], f[1], f[2], f[3]);
            let mut q = Vec::with_capacity(4);
            for (u, v) in [(a, b0), (c, b0), (c, d), (a, d)] {
                let p = mat.point([u, v, 0.0]);
                q.push((p[0], p[1]));
            }
            polys.push(q);
        }
        for q in &polys {
            poly_fill(&mut m, &x, &y, w, q);
        }
        let d = dist_field(&m, PPL_GH, w);
        let (gx, gy) = gradient(&d, PPL_GH, w, PPL_CELL);
        Plan {
            x0,
            w,
            split,
            rec: sd.rec.clone(),
            foot: sd.foot.clone(),
            chairs: sd.chairs.clone(),
            x,
            y,
            free: m,
            hard: d.clone(),
            d,
            gx,
            gy,
            fields: HashMap::new(),
        }
    }

    fn block(&mut self, pts: &[[f32; 2]], rad: f32) {
        let angs: Vec<f32> = (0..9).map(|i| i as f32 * PPL_TAU / 9.0 + 0.1).collect();
        for &[px, py] in pts {
            let poly: Vec<P2> = angs
                .iter()
                .map(|&a| (px + rad * a.cos(), py + rad * a.sin()))
                .collect();
            poly_fill(&mut self.free, &self.x, &self.y, self.w, &poly);
        }
        self.d = dist_field(&self.free, PPL_GH, self.w);
        let (gx, gy) = gradient(&self.d, PPL_GH, self.w, PPL_CELL);
        self.gx = gx;
        self.gy = gy;
        self.fields.clear();
    }

    fn at(&self, field: &[f32], x: f32, y: f32) -> f32 {
        let i = ((x - self.x0) / PPL_CELL - 0.5).clamp(0.0, self.w as f32 - 1.001);
        let j = ((y - PPL_GY) / PPL_CELL - 0.5).clamp(0.0, PPL_GH as f32 - 1.001);
        let a = i as usize;
        let b = j as usize;
        let u = i - a as f32;
        let v = j - b as f32;
        let f00 = field[b * self.w + a];
        let f10 = field[b * self.w + a + 1];
        let f01 = field[(b + 1) * self.w + a];
        let f11 = field[(b + 1) * self.w + a + 1];
        (f00 * (1.0 - u) + f10 * u) * (1.0 - v) + (f01 * (1.0 - u) + f11 * u) * v
    }

    fn compute_goal(&self, name: &str) -> GoalField {
        let (gx0, gy0, gx1, gy1) = goal_rect(name);
        let (i0, i1) = if !self.split {
            (0usize, self.w)
        } else if gx0 < -5.0 {
            (0usize, 196usize.min(self.w))
        } else {
            (264usize.min(self.w), PPL_GW)
        };
        let rows = PPL_GH / 2;
        let cols = (i1 - i0) / 2;
        let mut c = vec![0.0f32; rows * cols];
        let mut u = vec![0.0f32; rows * cols];
        for ri in 0..rows {
            let yi = ri * 2;
            let yy = self.y[yi];
            for ci in 0..cols {
                let xi = i0 + ci * 2;
                let xx = self.x[xi];
                let idx = yi * self.w + xi;
                let didx = ri * cols + ci;
                let dv = self.d[idx];
                let hv = self.hard[idx];
                c[didx] = if dv > 0.22 {
                    0.5 * (1.0 + 1.2 * (-(dv - 0.25) / 0.25).exp())
                } else if hv > 0.2 {
                    3.0
                } else {
                    1e5
                };
                let src = xx > gx0 && xx < gx1 && yy > gy0 && yy < gy1 && hv > 0.2;
                u[didx] = if src { 0.0 } else { 1e6 };
            }
        }
        // Fast sweeping solves the same eikonal equation |grad u| = c to the same
        // tolerance as the 60-step Jacobi blocks in people.py (much faster on the
        // 0.5 m goal grid and deterministic).
        for _outer in 0..40 {
            let mut maxdiff = 0.0f32;
            for sweep in 0..4 {
                let rev_i = sweep & 1 == 1;
                let rev_j = sweep & 2 == 2;
                for ii in 0..rows {
                    let i = if rev_i { rows - 1 - ii } else { ii };
                    let base = i * cols;
                    for jj in 0..cols {
                        let j = if rev_j { cols - 1 - jj } else { jj };
                        let idx = base + j;
                        let l = if j > 0 { u[idx - 1] } else { 1e6 };
                        let r = if j + 1 < cols { u[idx + 1] } else { 1e6 };
                        let dn = if i > 0 { u[idx - cols] } else { 1e6 };
                        let up = if i + 1 < rows { u[idx + cols] } else { 1e6 };
                        let a = if l < r { l } else { r };
                        let b = if dn < up { dn } else { up };
                        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                        let g = hi - lo;
                        let cc = c[idx];
                        let val = if g >= cc {
                            lo + cc
                        } else {
                            (lo + hi + (2.0 * cc * cc - g * g).max(0.0).sqrt()) * 0.5
                        };
                        if val < u[idx] {
                            let d = u[idx] - val;
                            if d < 1e5 && d > maxdiff {
                                maxdiff = d;
                            }
                            u[idx] = val;
                        }
                    }
                }
            }
            if maxdiff < 1e-4 {
                break;
            }
        }
        let n = rows * cols;
        let mut ex = vec![0.0f32; n];
        let mut ey = vec![0.0f32; n];
        let mut ok = vec![false; n];
        for i in 0..rows {
            for j in 0..cols {
                let idx = i * cols + j;
                let uv = u[idx];
                let l = if j > 0 { u[idx - 1] } else { 1e6 };
                let r = if j + 1 < cols { u[idx + 1] } else { 1e6 };
                let dn = if i > 0 { u[idx - cols] } else { 1e6 };
                let up = if i + 1 < rows { u[idx + cols] } else { 1e6 };
                let mut exv = if l < uv && l <= r {
                    -(uv - l)
                } else if r < uv {
                    uv - r
                } else {
                    0.0
                };
                let mut eyv = if dn < uv && dn <= up {
                    -(uv - dn)
                } else if up < uv {
                    uv - up
                } else {
                    0.0
                };
                let okv = uv < 1e4;
                if !okv {
                    exv = 0.0;
                    eyv = 0.0;
                }
                let norm = (exv * exv + eyv * eyv).sqrt() + 1e-9;
                ex[idx] = exv / norm;
                ey[idx] = eyv / norm;
                ok[idx] = okv;
            }
        }
        for _ in 0..2 {
            let old_ex = ex.clone();
            let old_ey = ey.clone();
            for i in 0..rows {
                for j in 0..cols {
                    let idx = i * cols + j;
                    let im = if i == 0 { rows - 1 } else { i - 1 };
                    let ip = if i + 1 == rows { 0 } else { i + 1 };
                    let jm = if j == 0 { cols - 1 } else { j - 1 };
                    let jp = if j + 1 == cols { 0 } else { j + 1 };
                    ex[idx] = (old_ex[ip * cols + j]
                        + old_ex[im * cols + j]
                        + old_ex[i * cols + jp]
                        + old_ex[i * cols + jm]
                        + 2.0 * old_ex[idx])
                        / 6.0;
                    ey[idx] = (old_ey[ip * cols + j]
                        + old_ey[im * cols + j]
                        + old_ey[i * cols + jp]
                        + old_ey[i * cols + jm]
                        + 2.0 * old_ey[idx])
                        / 6.0;
                }
            }
        }
        GoalField {
            ex,
            ey,
            ok,
            i0,
            rows,
            cols,
        }
    }

    fn ensure_goal(&mut self, name: &str) {
        if self.fields.contains_key(name) {
            return;
        }
        let f = self.compute_goal(name);
        self.fields.insert(name.to_string(), f);
    }

    fn ensure_goals(&mut self, names: &[&'static str]) {
        let mut missing: Vec<&'static str> = Vec::new();
        for &n in names {
            if !self.fields.contains_key(n) && !missing.contains(&n) {
                missing.push(n);
            }
        }
        if missing.is_empty() {
            return;
        }
        if missing.len() == 1 {
            self.ensure_goal(missing[0]);
            return;
        }
        use rayon::prelude::*;
        let computed: Vec<(String, GoalField)> = missing
            .par_iter()
            .map(|&n| (n.to_string(), self.compute_goal(n)))
            .collect();
        for (n, f) in computed {
            self.fields.insert(n, f);
        }
    }

    fn steer(&self, name: &str, x: f32, y: f32) -> (f32, f32) {
        let f = self.fields.get(name).unwrap();
        let i = (((x - self.x0) / PPL_CELL - f.i0 as f32) / 2.0).clamp(0.0, f.cols as f32 - 1.0)
            as usize;
        let j = (((y - PPL_GY) / PPL_CELL) / 2.0).clamp(0.0, f.rows as f32 - 1.0) as usize;
        (f.ex[j * f.cols + i], f.ey[j * f.cols + i])
    }
}
#[derive(Clone, Debug)]
struct StaticPerson {
    x: f32,
    y: f32,
    z: Option<f32>,
    yaw: f32,
    pose: &'static str,
    variant: usize,
}

type Zone = ((f32, f32, f32, f32), usize, &'static [&'static str]);

const ZONES: [Zone; 18] = [
    (
        (-24.0, -92.0, -14.8, -11.5),
        150,
        &["S", "S", "S", "N", "N", "AwS", "AwN", "PL"],
    ),
    (
        (-49.0, -74.0, -33.0, -16.0),
        88,
        &["PS", "S", "AwS", "N", "AwN", "S", "PL"],
    ),
    ((-34.0, -74.0, -24.0, -54.0), 16, &["S", "PS", "N"]),
    ((-35.5, -50.0, -32.0, -23.0), 9, &["PS", "AwS"]),
    ((-49.0, -92.0, -42.8, -74.0), 12, &["PL", "N", "PS"]),
    ((-58.0, -15.0, -20.0, -11.0), 24, &["AwS", "S", "N"]),
    ((-21.0, -10.8, -14.3, -0.4), 15, &["S", "N", "AwS", "AwN"]),
    ((-58.0, 0.0, -18.0, 3.0), 32, &["AwN", "S", "N"]),
    (
        (-17.6, 0.0, -12.6, 71.0),
        92,
        &["S", "N", "N", "S", "AwN", "BwS"],
    ),
    ((-58.0, 67.0, -18.0, 71.0), 14, &["BwS", "N", "S"]),
    ((-19.0, 72.0, -13.5, 98.0), 14, &["N", "S"]),
    ((-58.0, 99.0, -19.0, 104.0), 20, &["BwN", "N", "S"]),
    ((-18.0, 99.0, -13.2, 205.0), 74, &["N", "S", "S", "BwN"]),
    ((10.8, -92.0, 14.5, -11.5), 62, &["ES", "EN"]),
    ((11.1, -10.8, 14.0, -0.4), 7, &["ES", "EN"]),
    ((10.5, 0.0, 14.0, 71.0), 66, &["ES", "EN"]),
    ((8.9, 72.0, 12.2, 98.0), 9, &["ES", "EN"]),
    ((8.6, 99.0, 12.6, 205.0), 48, &["ES", "EN"]),
];

const LANE_ZONES: [Zone; 3] = [
    (
        (-64.8, 20.0, -58.0, 50.0),
        74,
        &["WN", "WS", "WN", "WS", "WSE", "WNE"],
    ),
    ((-64.8, 3.5, -58.0, 22.0), 34, &["WN", "WN", "WNE"]),
    ((-64.8, 48.0, -58.0, 70.5), 46, &["WS", "WS", "WSE"]),
];

const VP: [f32; 16] = [
    10.0, 7.0, 10.0, 9.0, 9.0, 8.0, 9.0, 8.0, 5.0, 8.0, 8.0, 4.0, 0.0, 0.0, 0.0, 0.0,
];
const VW: [f32; 16] = [
    11.0, 8.0, 11.0, 8.0, 9.0, 8.0, 9.0, 8.0, 5.0, 8.0, 7.0, 3.0, 2.0, 1.6, 1.6, 3.0,
];
const RAD: [f32; 16] = [
    0.27, 0.27, 0.27, 0.27, 0.27, 0.27, 0.27, 0.27, 0.27, 0.27, 0.27, 0.27, 0.22, 0.52, 0.50, 0.38,
];
const SITTERS: [usize; 6] = [0, 2, 3, 5, 9, 10];

fn face_dir(dx: f32, dy: f32) -> f32 {
    dy.atan2(dx).to_degrees() - 90.0
}

fn add_ok(plan: &Plan, out: &[StaticPerson], x: f32, y: f32, gap: f32, c: f32) -> bool {
    if plan.at(&plan.d, x, y) <= c {
        return false;
    }
    for o in out {
        let dx = x - o.x;
        let dy = y - o.y;
        if dx * dx + dy * dy <= gap * gap {
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn add_person(
    plan: &Plan,
    r: &mut Rng,
    out: &mut Vec<StaticPerson>,
    x: f32,
    y: f32,
    yaw: f32,
    ps: Option<&'static str>,
    variant: Option<usize>,
    gap: f32,
    c: f32,
) -> bool {
    if !add_ok(plan, out, x, y, gap, c) {
        return false;
    }
    let v = variant.unwrap_or_else(|| rng_weighted(r, &VP));
    let p = ps.unwrap_or_else(|| if r.f32() < 0.5 { "idle" } else { "alt" });
    out.push(StaticPerson {
        x,
        y,
        z: None,
        yaw,
        pose: p,
        variant: v,
    });
    true
}

const TALK_MAIN: [(f32, f32, f32, f32, usize); 13] = [
    (-48.0, -73.0, -34.0, -53.0, 10),
    (-43.0, -50.0, -35.8, -42.0, 2),
    (-48.0, -30.0, -39.0, -16.5, 4),
    (-32.0, -73.0, -25.0, -57.0, 3),
    (-23.5, -90.0, -18.0, -14.0, 6),
    (-56.0, -14.0, -24.0, -12.0, 2),
    (-56.0, 0.0, -20.0, 2.6, 2),
    (-17.0, 8.0, -14.5, 66.0, 3),
    (11.0, 10.0, 13.6, 66.0, 3),
    (11.4, -90.0, 14.0, -24.0, 4),
    (-57.0, 99.0, -20.0, 104.0, 4),
    (-18.0, 106.0, -14.5, 200.0, 6),
    (9.0, 106.0, 12.0, 200.0, 3),
];
const SOLO_MAIN: [(f32, f32, f32, f32, usize); 11] = [
    (-48.0, -73.0, -34.0, -53.0, 11),
    (-49.0, -50.0, -34.0, -17.0, 13),
    (-24.0, -90.0, -15.0, -12.0, 17),
    (11.0, -90.0, 14.6, -12.0, 12),
    (-56.0, 0.0, -18.0, 3.0, 8),
    (-17.6, 5.0, -12.6, 70.0, 12),
    (10.6, 5.0, 14.0, 70.0, 14),
    (-57.0, 99.0, -14.0, 104.4, 8),
    (-18.0, 106.0, -13.4, 200.0, 10),
    (8.8, 106.0, 12.6, 200.0, 8),
    (-56.0, -15.0, -22.0, -11.3, 6),
];

const TALK_LANE: [(f32, f32, f32, f32, usize); 3] = [
    (-64.4, 5.0, -58.4, 27.0, 4),
    (-64.4, 27.0, -58.4, 48.0, 5),
    (-64.4, 48.0, -58.4, 70.0, 5),
];
const SOLO_LANE: [(f32, f32, f32, f32, usize); 2] =
    [(-65.0, 4.0, -57.8, 36.0, 9), (-65.0, 36.0, -57.8, 71.0, 11)];

const KERBS: [(f32, f32, f32, f32, f32, usize); 10] = [
    (-13.4, -11.95, -22.5, -16.6, 1.0, 11),
    (-14.4, -12.6, 5.0, 10.2, 1.0, 9),
    (10.75, 12.2, -22.5, -16.6, -1.0, 9),
    (10.5, 12.0, 5.0, 10.2, -1.0, 8),
    (-14.4, -12.6, 41.0, 47.0, 1.0, 5),
    (10.5, 12.0, 41.0, 47.0, -1.0, 4),
    (-14.2, -12.6, 66.8, 70.5, 1.0, 7),
    (10.5, 12.0, 66.8, 70.5, -1.0, 6),
    (-15.0, -13.4, 99.2, 104.0, 1.0, 6),
    (8.7, 10.3, 99.2, 104.0, -1.0, 4),
];

fn groups(
    plan: &Plan,
    r: &mut Rng,
    out: &mut Vec<StaticPerson>,
    talk: &[(f32, f32, f32, f32, usize)],
    solo: &[(f32, f32, f32, f32, usize)],
) {
    for &(x0, y0, x1, y1, n) in talk {
        for _ in 0..n {
            for _t in 0..40 {
                let x = rng_range(r, x0, x1);
                let y = rng_range(r, y0, y1);
                let m = [2usize, 2, 3, 3, 4][r.usize(5)];
                let ra = match m {
                    2 => 0.40,
                    3 => 0.50,
                    _ => 0.60,
                };
                if plan.at(&plan.d, x, y) < ra + 0.40 {
                    continue;
                }
                let mut clash = false;
                for o in out.iter() {
                    let dx = x - o.x;
                    let dy = y - o.y;
                    if dx * dx + dy * dy < (ra + 0.8) * (ra + 0.8) {
                        clash = true;
                        break;
                    }
                }
                if clash {
                    continue;
                }
                let a0 = rng_range(r, 0.0, PPL_TAU);
                for q in 0..m {
                    let a = a0 + q as f32 * PPL_TAU / m as f32 + rng_norm(r, 0.16);
                    let s = ra * rng_range(r, 0.94, 1.12);
                    let yaw = face_dir(-a.cos(), -a.sin()) + rng_norm(r, 13.0);
                    let pose = if r.f32() < 0.5 { "idle" } else { "alt" };
                    let v = rng_weighted(r, &VP);
                    out.push(StaticPerson {
                        x: x + s * a.cos(),
                        y: y + s * a.sin(),
                        z: None,
                        yaw,
                        pose,
                        variant: v,
                    });
                }
                break;
            }
        }
    }
    for &(x0, y0, x1, y1, n) in solo {
        let mut c = 0usize;
        for _ in 0..n * 12 {
            let x = rng_range(r, x0, x1);
            let y = rng_range(r, y0, y1);
            if c < n && plan.at(&plan.d, x, y) < 1.5 {
                let yaw = rng_range(r, 0.0, 360.0);
                let pose = if r.f32() < 0.4 { "alt" } else { "idle" };
                let variant = if r.f32() < 0.75 {
                    Some(rng_choice(r, &[0usize, 3, 2, 6, 7, 8, 1, 9, 10]))
                } else {
                    None
                };
                if add_person(plan, r, out, x, y, yaw, Some(pose), variant, 0.62, 0.30) {
                    c += 1;
                }
            }
        }
    }
}

fn queue(plan: &Plan, r: &mut Rng, out: &mut Vec<StaticPerson>, k: &str, m: &Mat4, side: f32) {
    let foot = plan.foot.get(k).copied().unwrap_or([0.0; 4]);
    let hw = foot[0].abs().max(foot[2].abs());
    let n = rng_integers(r, 2, 5);
    let mut x = m.0[3] + side * (hw + 0.48);
    let mut y = m.0[7] + rng_range(r, -0.4, 0.4);
    let mut tx = m.0[3];
    let mut ty = m.0[7];
    let mut a = rng_range(r, -0.5, 0.5) + if side > 0.0 { 0.0 } else { PI };
    let turn = rng_choice(r, &[-1.0f32, 1.0]) * rng_range(r, 0.25, 0.55);
    for q in 0..n {
        let yaw = face_dir(tx - x, ty - y) + rng_norm(r, 9.0);
        if !add_person(plan, r, out, x, y, yaw, None, None, 0.55, 0.18) {
            break;
        }
        tx = x;
        ty = y;
        if q > 0 {
            a += turn;
        }
        x += 0.74 * a.cos();
        y += 0.74 * a.sin();
    }
    let vendor_x = m.0[3] - side * (hw + 0.33);
    if vendor_x.abs() > 11.0 && k.ends_with("foodcart") {
        let y2 = m.0[7] + rng_range(r, -0.3, 0.3);
        let yaw = face_dir(side, 0.0) + rng_norm(r, 12.0);
        let v = rng_choice(r, &[3usize, 5, 2]);
        out.push(StaticPerson {
            x: vendor_x,
            y: y2,
            z: None,
            yaw,
            pose: "alt",
            variant: v,
        });
    }
}

fn sitter_push(r: &mut Rng, out: &mut Vec<StaticPerson>, m: Mat4, z: f32) {
    let p = m.point([0.0, 0.0, z]);
    let yaw = face_dir(m.0[1], m.0[5]);
    let v = rng_integers(r, 0, SITTERS.len() * 2);
    out.push(StaticPerson {
        x: p[0],
        y: p[1],
        z: Some(p[2]),
        yaw,
        pose: "sit",
        variant: v,
    });
}

fn statics_main(plan: &Plan, r: &mut Rng) -> Vec<StaticPerson> {
    let mut out = Vec::new();
    for (k, m) in &plan.rec {
        if k == "foodcart" || k == "vendor" {
            let side = if m.0[3] < 0.0 { -1.0 } else { 1.0 };
            queue(plan, r, &mut out, k, m, side);
        }
    }
    for &(x0, x1, y0, y1, dx, n) in &KERBS {
        let mut c = 0usize;
        for _ in 0..90 {
            if c < n {
                let beta = rng_beta(r, 1.2, 2.2);
                let x = if dx < 0.0 {
                    x0 + (x1 - x0) * beta
                } else {
                    x1 - (x1 - x0) * beta
                };
                let y = rng_range(r, y0, y1);
                let yaw = face_dir(dx, 0.0) + rng_norm(r, 24.0);
                if add_person(plan, r, &mut out, x, y, yaw, None, None, 0.62, 0.16) {
                    c += 1;
                }
            }
        }
    }
    groups(plan, r, &mut out, &TALK_MAIN, &SOLO_MAIN);
    for (k, m) in &plan.rec {
        if k.starts_with("cafe") {
            if let Some(chs) = plan.chairs.get(k) {
                for c in chs {
                    if r.f32() < 0.62 {
                        sitter_push(r, &mut out, m.mul(*c), 0.0);
                    }
                }
            }
        }
        if k == "bench" {
            for x in [-0.62f32, 0.0, 0.62] {
                if r.f32() < 0.5 {
                    let dx = x + rng_norm(r, 0.05);
                    let mm = m.mul(Mat4::t(dx, -0.02, 0.01));
                    sitter_push(r, &mut out, mm, 0.0);
                }
            }
        }
    }
    let mut y = -22.6f32;
    while y > -49.6 {
        if r.f32() < 0.45 && (y + 37.7).abs() > 0.6 {
            let a = 90.0 + rng_norm(r, 8.0);
            let m = Mat4::t(-31.55, y, 1.06 - 0.46).mul(Mat4::r(a, 2));
            sitter_push(r, &mut out, m, 0.0);
        }
        y -= rng_choice(r, &[0.62f32, 0.66, 1.3, 2.1]);
    }
    out
}

fn statics_lane(plan: &Plan, r: &mut Rng) -> Vec<StaticPerson> {
    let mut out = Vec::new();
    let here: Vec<(String, Mat4)> = plan
        .rec
        .iter()
        .filter(|(_, m)| m.0[3] < -57.0 && m.0[7] > 3.0 && m.0[7] < 72.0)
        .map(|(k, m)| (k.clone(), *m))
        .collect();
    for (k, m) in &here {
        if k == "ped_foodcart" {
            let side = if m.0[3] > -61.5 { -1.0 } else { 1.0 };
            queue(plan, r, &mut out, k, m, side);
        }
        if k.starts_with("ped_cafe") {
            if let Some(chs) = plan.chairs.get(k) {
                for c in chs {
                    if r.f32() < 0.62 {
                        sitter_push(r, &mut out, m.mul(*c), 0.0);
                    }
                }
            }
        }
        if k == "ped_bench" {
            for x in [-0.62f32, 0.0, 0.62] {
                if r.f32() < 0.5 {
                    let dx = x + rng_norm(r, 0.05);
                    let mm = m.mul(Mat4::t(dx, -0.02, 0.01));
                    sitter_push(r, &mut out, mm, 0.0);
                }
            }
        }
    }
    groups(plan, r, &mut out, &TALK_LANE, &SOLO_LANE);
    out
}

#[derive(Clone, Debug)]
struct PersonSnap {
    pos: V3,
    yaw: f32,
    idx: usize,
    #[allow(dead_code)]
    variant: usize,
    scl: V3,
}

struct SimResult {
    #[allow(dead_code)]
    walkers: usize,
    n_people: usize,
    snap: Vec<PersonSnap>,
    track: Vec<[f32; 2]>,
}

enum StaticsKind {
    Main,
    Lane,
}

fn clear_spot(plan: &Plan, occ: &[[f32; 2]], x: f32, y: f32, g: f32) -> bool {
    if plan.at(&plan.d, x, y) <= 0.34 {
        return false;
    }
    for o in occ {
        let dx = x - o[0];
        let dy = y - o[1];
        if dx * dx + dy * dy <= g * g {
            return false;
        }
    }
    true
}

fn want_dir(
    plan: &Plan,
    p: &[[f32; 2]],
    goal_names: &[&'static str],
    gi: &HashMap<&'static str, Vec<usize>>,
    e: &mut [[f32; 2]],
) {
    let n = p.len();
    let mut q = vec![[0.0f32; 2]; n];
    for &g in goal_names {
        if let Some(idxs) = gi.get(g) {
            for &i in idxs {
                let (ex, ey) = plan.steer(g, p[i][0], p[i][1]);
                q[i] = [ex, ey];
            }
        }
    }
    for i in 0..n {
        let l = (q[i][0] * q[i][0] + q[i][1] * q[i][1]).sqrt();
        if l > 0.25 {
            e[i] = [q[i][0] / (l + 1e-9), q[i][1] / (l + 1e-9)];
        }
    }
}

fn lanes_dir(plan: &Plan, p: &[[f32; 2]], d: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let n = p.len();
    let mut out = vec![[0.0f32; 2]; n];
    for i in 0..n {
        let mut c = ((plan.at(&plan.d, p[i][0], p[i][1]) - 0.7) / 0.6).clamp(0.0, 1.0);
        if d[i][1].abs() <= 0.5 {
            c = 0.0;
        }
        if !(p[i][0].abs() < 24.5 && (p[i][1] < -14.0 || p[i][1] > 3.5)) {
            c = 0.0;
        }
        c *= 0.85;
        let qx = d[i][0] * (1.0 - c);
        let qy = if c > 0.0 {
            d[i][1] * (1.0 - c) + sign0(d[i][1]) * c
        } else {
            d[i][1]
        };
        let l = (qx * qx + qy * qy).sqrt() + 1e-9;
        out[i] = [qx / l, qy / l];
    }
    out
}

fn hanning_kernel(m: usize) -> Vec<f32> {
    let mut k: Vec<f32> = (1..m - 1)
        .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / (m - 1) as f32).cos())
        .collect();
    let s: f32 = k.iter().sum();
    for x in &mut k {
        *x /= s;
    }
    k
}

fn smooth_reflect(z: &[f32], kernel: &[f32]) -> Vec<f32> {
    let pad = (kernel.len() - 1) / 2;
    let n = z.len();
    let mut padded = Vec::with_capacity(n + 2 * pad);
    for k in 0..pad {
        padded.push(2.0 * z[0] - z[pad - k]);
    }
    padded.extend_from_slice(z);
    for k in 0..pad {
        padded.push(2.0 * z[n - 1] - z[n - 2 - k]);
    }
    let mut out = Vec::with_capacity(n);
    for t in 0..n {
        let mut s = 0.0;
        for (j, &kv) in kernel.iter().enumerate() {
            s += padded[t + j] * kv;
        }
        out.push(s);
    }
    out
}

fn smooth_series_rows(vals: &[f32], n: usize, fr: usize, kernel: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0f32; n * fr];
    for i in 0..n {
        let row = &vals[i * fr..(i + 1) * fr];
        let s = smooth_reflect(row, kernel);
        out[i * fr..(i + 1) * fr].copy_from_slice(&s);
    }
    out
}

fn smooth_edge(z: &[f32], kernel: &[f32]) -> Vec<f32> {
    let pad = (kernel.len() - 1) / 2;
    let n = z.len();
    let mut padded = Vec::with_capacity(n + 2 * pad);
    for _ in 0..pad {
        padded.push(z[0]);
    }
    padded.extend_from_slice(z);
    for _ in 0..pad {
        padded.push(z[n - 1]);
    }
    let mut out = Vec::with_capacity(n);
    for t in 0..n {
        let mut s = 0.0;
        for (j, &kv) in kernel.iter().enumerate() {
            s += padded[t + j] * kv;
        }
        out.push(s);
    }
    out
}

fn smooth_series_rows_edge(vals: &[f32], n: usize, fr: usize, kernel: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0f32; n * fr];
    for i in 0..n {
        let row = &vals[i * fr..(i + 1) * fr];
        let s = smooth_edge(row, kernel);
        out[i * fr..(i + 1) * fr].copy_from_slice(&s);
    }
    out
}

fn unwrap_angles(a: &[f32]) -> Vec<f32> {
    if a.is_empty() {
        return Vec::new();
    }
    let mut out = vec![0.0f32; a.len()];
    out[0] = a[0];
    for t in 1..a.len() {
        let dd = a[t] - a[t - 1];
        let mut ddmod = (dd + PI).rem_euclid(PPL_TAU) - PI;
        if (ddmod + PI).abs() < 1e-6 && dd > 0.0 {
            ddmod = PI;
        }
        out[t] = out[t - 1] + ddmod;
    }
    out
}

fn dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn round_even(x: f32) -> f32 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 && (r as i32) % 2 != 0 {
        r - x.signum()
    } else {
        r
    }
}

/// `people.py:_run_over` fallback: `traffic.py` is not ported, so only the built-in rule for
/// cross street B (nobody enters/moves inside y 72.2..97.8 after frame 60 / stays at 118+)
/// applies. The optional vehicle-footprint part degrades gracefully exactly like the script.
fn run_over_track(rec: &[[f32; 2]], n: usize) -> Vec<bool> {
    let mut bad = vec![false; n];
    for i in 0..n {
        let in_b = |t: usize| {
            let y = rec[i * PPL_FR + t][1];
            y > 72.2 && y < 97.8
        };
        let mut prev = in_b(60);
        for t in 61..PPL_FR {
            let cur = in_b(t);
            if cur && !prev {
                bad[i] = true;
            }
            prev = cur;
        }
        for t in 118..PPL_FR {
            let inb = rec[i * PPL_FR + t][1] > 72.2 && rec[i * PPL_FR + t][1] < 97.8;
            if inb {
                bad[i] = true;
            }
        }
    }
    bad
}

#[allow(clippy::too_many_arguments)]
fn simulate(
    seed: &str,
    nscale: f32,
    mut plan: Plan,
    statics_kind: &StaticsKind,
    zones: &[Zone],
    away: f32,
    other: Option<&SimResult>,
    frame: usize,
) -> SimResult {
    let casts = cast_table();
    let mut r = Rng::from_str(seed);
    let mut st = match statics_kind {
        StaticsKind::Main => statics_main(&plan, &mut r),
        StaticsKind::Lane => statics_lane(&plan, &mut r),
    };
    let mut sx: Vec<[f32; 2]> = st
        .iter()
        .filter(|o| o.pose != "sit")
        .map(|o| [o.x, o.y])
        .collect();
    let block_pts: Vec<[f32; 2]> = st.iter().map(|o| [o.x, o.y]).collect();
    plan.block(&block_pts, 0.32);
    if let Some(oth) = other {
        st.retain(|o| {
            let mut mind = f32::MAX;
            for person in 0..oth.n_people {
                for f in (0..PPL_FR).step_by(6) {
                    let q = oth.track[person * PPL_FR + f];
                    let dx = q[0] - o.x;
                    let dy = q[1] - o.y;
                    mind = mind.min((dx * dx + dy * dy).sqrt());
                }
            }
            mind > 0.8
        });
        sx = st
            .iter()
            .filter(|o| o.pose != "sit")
            .map(|o| [o.x, o.y])
            .collect();
    }
    let mut occ: Vec<[f32; 2]> = sx.clone();
    if let Some(oth) = other {
        for person in 0..oth.n_people {
            occ.push(oth.track[person * PPL_FR]);
        }
    }
    {
        let mut zgoals: Vec<&'static str> = Vec::new();
        for &(_, _, gs) in zones {
            for &g in gs {
                if !zgoals.contains(&g) {
                    zgoals.push(g);
                }
            }
        }
        plan.ensure_goals(&zgoals);
    }
    let mut wpts: Vec<[f32; 2]> = Vec::new();
    let mut goals: Vec<&'static str> = Vec::new();
    let mut vars: Vec<usize> = Vec::new();
    let mut mate: Vec<i32> = Vec::new();
    for &((x0, y0, x1, y1), mcnt, gs) in zones {
        let mut c = 0usize;
        let want = (mcnt as f32 * nscale * 1.3).round() as usize;
        for _ in 0..want * 14 {
            if c >= want {
                break;
            }
            let x = rng_range(&mut r, x0, x1);
            let y = rng_range(&mut r, y0, y1);
            let g = gs[r.usize(gs.len())];
            let q = goal_rect(g);
            let cx = (q.0 + q.2) / 2.0;
            let cy = (q.1 + q.3) / 2.0;
            if !clear_spot(&plan, &occ, x, y, 1.25)
                || ((x - cx).abs() < away && (y - cy).abs() < away)
            {
                continue;
            }
            let v = rng_weighted(&mut r, &VW);
            wpts.push([x, y]);
            goals.push(g);
            vars.push(v);
            mate.push(-1);
            occ.push([x, y]);
            c += 1;
            let couple = v == 12 || r.f32() < 0.24;
            if couple && !(v == 13 || v == 14 || v == 15) {
                let (ex, ey) = plan.steer(g, x, y);
                let s = rng_choice(&mut r, &[-1.0f32, 1.0]);
                let u = x - ey * 0.66 * s;
                let w = y + ex * 0.66 * s;
                if clear_spot(&plan, &occ, u, w, 0.55) {
                    let k = wpts.len() - 1;
                    wpts.push([u, w]);
                    goals.push(g);
                    let cv = if v == 12 {
                        rng_choice(&mut r, &[6usize, 10, 5, 2])
                    } else {
                        rng_weighted(&mut r, &VP[..12])
                    };
                    vars.push(cv);
                    mate[k] = k as i32 + 1;
                    mate.push(k as i32);
                    occ.push([u, w]);
                    c += 1;
                }
            }
        }
    }
    let nw = wpts.len();
    let mut p: Vec<[f32; 2]> = wpts;
    let n = p.len();
    let mut a_all: Vec<[f32; 2]> = p.clone();
    a_all.extend_from_slice(&sx);
    let na = a_all.len();
    let mut rad: Vec<f32> = vars.iter().map(|&v| RAD[v]).collect();
    rad.extend(std::iter::repeat(0.25).take(sx.len()));
    let hh: Vec<f32> = vars.iter().map(|&v| casts[v].h).collect();
    let mut vp = vec![0.0f32; n];
    for i in 0..n {
        let mut val = rng_normal(&mut r, 1.36, 0.14).clamp(1.02, 1.75);
        if vars[i] == 11 {
            val *= 0.68;
        }
        if vars[i] == 13 {
            val *= 0.9;
        }
        vp[i] = val;
    }
    let pr: Vec<usize> = (0..n).filter(|&i| mate[i] >= 0).collect();
    {
        let old = vp.clone();
        for &i in &pr {
            let m = mate[i] as usize;
            let mult = if vars[i] == 12 || vars[m] == 12 {
                0.9
            } else {
                1.0
            };
            vp[i] = old[i].min(old[m]) * mult;
        }
    }
    let mut e = vec![[0.0f32; 2]; n];
    let mut goal_names: Vec<&'static str> = goals.clone();
    goal_names.sort();
    goal_names.dedup();
    let mut gi: HashMap<&'static str, Vec<usize>> = HashMap::new();
    for i in 0..n {
        gi.entry(goals[i]).or_default().push(i);
    }
    want_dir(&plan, &p, &goal_names, &gi, &mut e);
    let mut v: Vec<[f32; 2]> = (0..n).map(|i| [e[i][0] * vp[i], e[i][1] * vp[i]]).collect();
    let dt = 1.0f32 / 24.0;
    let mut rec = vec![[0.0f32; 2]; n * PPL_FR];
    let mut dirs = vec![[0.0f32; 2]; n * PPL_FR];
    let mut wob = vec![[0.0f32; 2]; n];
    for i in 0..n {
        wob[i][0] = rng_range(&mut r, 0.0, PPL_TAU);
        wob[i][1] = rng_range(&mut r, 0.0, PPL_TAU);
    }
    let mut mflag: Vec<i32> = mate.clone();
    mflag.extend(std::iter::repeat(-2).take(sx.len()));
    let warm = 40i32;
    let mut ipairs: Vec<usize> = Vec::new();
    let mut jpairs: Vec<usize> = Vec::new();
    let mut i2pairs: Vec<usize> = Vec::new();
    let mut j2pairs: Vec<usize> = Vec::new();
    let mut gvec = vec![[0.0f32; 2]; n];
    for t in -warm..PPL_FR as i32 {
        if (t + warm) % 6 == 0 {
            for i in 0..n {
                a_all[i] = p[i];
            }
            ipairs.clear();
            jpairs.clear();
            i2pairs.clear();
            j2pairs.clear();
            let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
            for j in 0..na {
                let key = (
                    (a_all[j][0] / 6.0).floor() as i32,
                    (a_all[j][1] / 6.0).floor() as i32,
                );
                grid.entry(key).or_default().push(j);
            }
            let mut cand: Vec<usize> = Vec::new();
            for i in 0..n {
                let cx = (p[i][0] / 6.0).floor() as i32;
                let cy = (p[i][1] / 6.0).floor() as i32;
                cand.clear();
                for di in -1..=1 {
                    for dj in -1..=1 {
                        if let Some(bucket) = grid.get(&(cx + di, cy + dj)) {
                            for &j in bucket {
                                let dx = p[i][0] - a_all[j][0];
                                let dy = p[i][1] - a_all[j][1];
                                if dx * dx + dy * dy < 36.0 && i != j {
                                    cand.push(j);
                                }
                            }
                        }
                    }
                }
                cand.sort_unstable();
                for &j in &cand {
                    i2pairs.push(i);
                    j2pairs.push(j);
                    if mflag[j] != i as i32 {
                        ipairs.push(i);
                        jpairs.push(j);
                    }
                }
            }
        }
        for i in 0..n {
            a_all[i] = p[i];
        }
        let tf = t as f32;
        let mut wrot = vec![0.0f32; n];
        for i in 0..n {
            wrot[i] =
                0.16 * (wob[i][0] + tf * dt * 0.8).sin() + 0.07 * (wob[i][1] + tf * dt * 2.1).sin();
        }
        want_dir(&plan, &p, &goal_names, &gi, &mut e);
        let dl = lanes_dir(&plan, &p, &e);
        let mut dcur = vec![[0.0f32; 2]; n];
        for i in 0..n {
            let c = wrot[i].cos();
            let s = wrot[i].sin();
            dcur[i] = [dl[i][0] * c - dl[i][1] * s, dl[i][0] * s + dl[i][1] * c];
        }
        let mut fvec: Vec<[f32; 2]> = (0..n)
            .map(|i| {
                [
                    (dcur[i][0] * vp[i] - v[i][0]) / 0.5,
                    (dcur[i][1] * vp[i] - v[i][1]) / 0.5,
                ]
            })
            .collect();
        // pair forces
        for pair in 0..ipairs.len() {
            let i = ipairs[pair];
            let j = jpairs[pair];
            let vaj = if j < n { v[j] } else { [0.0, 0.0] };
            let x0 = p[i][0] - a_all[j][0];
            let x1 = p[i][1] - a_all[j][1];
            let q0 = v[i][0] - vaj[0];
            let q1 = v[i][1] - vaj[1];
            let rsum = rad[i] + rad[j];
            let dd = (x0 * x0 + x1 * x1).sqrt() + 1e-6;
            let aa = q0 * q0 + q1 * q1 + 1e-9;
            let bb = -(x0 * q0 + x1 * q1);
            let rr = rsum.min(dd * 0.98);
            let cc = dd * dd - rr * rr;
            let disc = bb * bb - aa * cc;
            let hit = disc > 1e-9 && bb > 0.0;
            let mut tt = if hit {
                (bb - disc.max(1e-9).sqrt()) / aa
            } else {
                99.0
            };
            tt = tt.max(0.12);
            let mag = if hit && tt < 6.0 {
                (if j < n { 2.2 } else { 3.4 }) * (-tt / 2.6).exp() / (aa * tt * tt)
                    * (2.0 / tt + 1.0 / 2.6)
            } else {
                0.0
            };
            let sq = disc.max(1e-9).sqrt();
            let f0 = -mag * (q0 - (q0 * bb - x0 * aa) / sq);
            let f1 = -mag * (q1 - (q1 * bb - x1 * aa) / sq);
            let mut fx = f0;
            let mut fy = f1;
            let fnorm = (fx * fx + fy * fy).sqrt() + 1e-9;
            let fs = (1.0f32).min(7.0 / fnorm);
            fx *= fs;
            fy *= fs;
            let near = (rsum + 0.16 - dd).max(0.0);
            let extra = near * 26.0
                + if j < n {
                    1.1 * (2.1 - dd).max(0.0)
                } else {
                    0.0
                };
            fx += x0 / dd * extra;
            fy += x1 / dd * extra;
            if j < n && hit && (v[i][0] * vaj[0] + v[i][1] * vaj[1]) < 0.0 {
                let op = 1.6 * (-dd / 1.6).exp();
                fx += op * dcur[i][1];
                fy += op * -dcur[i][0];
            }
            fvec[i][0] += fx;
            fvec[i][1] += fy;
        }
        // couples
        for &i in &pr {
            let m = mate[i] as usize;
            let o0 = p[m][0] - p[i][0];
            let o1 = p[m][1] - p[i][1];
            let h = dcur[i];
            let lat = h[0] * o1 - h[1] * o0;
            let sg = if lat >= 0.0 { 1.0 } else { -1.0 };
            let t0 = o0 - (-h[1]) * 0.64 * sg;
            let t1 = o1 - h[0] * 0.64 * sg;
            fvec[i][0] += t0 * 2.6;
            fvec[i][1] += t1 * 2.6;
        }
        // boundary gradient + direction alignment + integrate
        for i in 0..n {
            let dc = plan.at(&plan.d, p[i][0], p[i][1]);
            let gx = plan.at(&plan.gx, p[i][0], p[i][1]);
            let gy = plan.at(&plan.gy, p[i][0], p[i][1]);
            let gn = (gx * gx + gy * gy).sqrt() + 1e-6;
            let gv = [gx / gn, gy / gn];
            gvec[i] = gv;
            let push = (0.55 - dc).max(0.0) * 14.0;
            fvec[i][0] += gv[0] * push;
            fvec[i][1] += gv[1] * push;
            let al = fvec[i][0] * dcur[i][0] + fvec[i][1] * dcur[i][1];
            let vd = v[i][0] * dcur[i][0] + v[i][1] * dcur[i][1];
            let target = if vd < 0.62 * vp[i] { 1.2 } else { -2.2 };
            let addf = al.max(target) - al;
            fvec[i][0] += dcur[i][0] * addf;
            fvec[i][1] += dcur[i][1] * addf;
            let fnorm = (fvec[i][0] * fvec[i][0] + fvec[i][1] * fvec[i][1]).sqrt() + 1e-9;
            let fs = (1.0f32).min(6.0 / fnorm);
            fvec[i][0] *= fs;
            fvec[i][1] *= fs;
            v[i][0] += fvec[i][0] * dt;
            v[i][1] += fvec[i][1] * dt;
            let sp = (v[i][0] * v[i][0] + v[i][1] * v[i][1]).sqrt() + 1e-9;
            let vs = (1.0f32).min(vp[i] * 1.08 / sp);
            v[i][0] *= vs;
            v[i][1] *= vs;
            p[i][0] += v[i][0] * dt;
            p[i][1] += v[i][1] * dt;
        }
        // shoulders never overlap
        let p0 = p.clone();
        for _ in 0..3 {
            for i in 0..n {
                a_all[i] = p[i];
            }
            let mut pushsum = vec![[0.0f32; 2]; n];
            for pair in 0..i2pairs.len() {
                let i = i2pairs[pair];
                let j = j2pairs[pair];
                let dx = p[i][0] - a_all[j][0];
                let dy = p[i][1] - a_all[j][1];
                let dd = (dx * dx + dy * dy).sqrt() + 1e-6;
                let rsum = (rad[i] + rad[j]).min(0.9);
                let f = ((rsum - 0.03 - dd) * if j < n { 0.5 } else { 1.0 }).clamp(0.0, 0.05);
                pushsum[i][0] += dx / dd * f;
                pushsum[i][1] += dy / dd * f;
            }
            for i in 0..n {
                p[i][0] += pushsum[i][0];
                p[i][1] += pushsum[i][1];
            }
        }
        for i in 0..n {
            v[i][0] += (p[i][0] - p0[i][0]) / dt * 0.12;
            v[i][1] += (p[i][1] - p0[i][1]) / dt * 0.12;
            let dc = plan.at(&plan.d, p[i][0], p[i][1]);
            let push = (0.24 - dc).clamp(0.0, 0.05);
            p[i][0] += gvec[i][0] * push;
            p[i][1] += gvec[i][1] * push;
        }
        if t >= 0 {
            for i in 0..n {
                rec[i * PPL_FR + t as usize] = p[i];
                dirs[i * PPL_FR + t as usize] = dcur[i];
            }
        }
    }
    // quality gate
    let mut keep = vec![true; n];
    let run_bad = run_over_track(&rec, n);
    for i in 0..n {
        let mut sum = 0.0;
        for t in 0..PPL_FR - 1 {
            sum += dist2(rec[i * PPL_FR + t], rec[i * PPL_FR + t + 1]);
        }
        let mean = sum / (PPL_FR - 1) as f32 * 24.0;
        let mut ki = mean > 0.62;
        let mut minrun = f32::MAX;
        for t in 0..PPL_FR - 24 {
            let d = dist2(rec[i * PPL_FR + t + 24], rec[i * PPL_FR + t]);
            minrun = minrun.min(d);
        }
        ki &= minrun > 0.34;
        ki &= !run_bad[i];
        keep[i] = ki;
    }
    let nclash = na;
    let mut clash = vec![0i32; n * nclash];
    for t in (0..PPL_FR).step_by(4) {
        let mut pts: Vec<[f32; 2]> = Vec::with_capacity(na);
        for i in 0..n {
            pts.push(rec[i * PPL_FR + t]);
        }
        for j in 0..sx.len() {
            pts.push(sx[j]);
        }
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for j in 0..na {
            let key = (pts[j][0].floor() as i32, pts[j][1].floor() as i32);
            grid.entry(key).or_default().push(j);
        }
        for i in 0..n {
            let cx = pts[i][0].floor() as i32;
            let cy = pts[i][1].floor() as i32;
            for di in -1..=1 {
                for dj in -1..=1 {
                    if let Some(bucket) = grid.get(&(cx + di, cy + dj)) {
                        for &j in bucket {
                            if j == i {
                                continue;
                            }
                            let d = dist2(pts[i], pts[j]);
                            let thresh = 0.40f32.max((rad[i] + rad[j]) * 0.78);
                            if d < thresh {
                                clash[i * nclash + j] += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(oth) = other {
        for i in 0..n {
            let mut minh = f32::MAX;
            for t in 0..PPL_FR {
                let q = rec[i * PPL_FR + t];
                minh = minh.min(plan.at(&plan.hard, q[0], q[1]));
            }
            keep[i] &= minh > 0.12;
        }
        for t in (0..PPL_FR).step_by(4) {
            for i in 0..n {
                let mut mind = f32::MAX;
                for person in 0..oth.n_people {
                    let q = oth.track[person * PPL_FR + t];
                    mind = mind.min(dist2(rec[i * PPL_FR + t], q));
                }
                keep[i] &= mind > 0.55;
            }
        }
    }
    for i in 0..n {
        clash[i * nclash + i] = 0;
        let m = mate[i];
        if m >= 0 {
            clash[i * nclash + m as usize] = 0;
        }
    }
    for j in 0..n {
        if !keep[j] {
            for i in 0..n {
                clash[i * nclash + j] = 0;
            }
        }
    }
    loop {
        let mut best = usize::MAX;
        let mut bestk = 0i32;
        for i in 0..n {
            if !keep[i] {
                continue;
            }
            let mut k = 0i32;
            for j in 0..nclash {
                if clash[i * nclash + j] > 0 {
                    k += if j < n { 1 } else { 3 };
                }
            }
            if k > bestk {
                bestk = k;
                best = i;
            }
        }
        if bestk == 0 || best == usize::MAX {
            break;
        }
        keep[best] = false;
        for i in 0..n {
            clash[i * nclash + best] = 0;
        }
    }
    let mut ren = vec![-1i32; n];
    let mut cnt = 0usize;
    for i in 0..n {
        if keep[i] {
            ren[i] = cnt as i32;
            cnt += 1;
        }
    }
    let keep_idx: Vec<usize> = (0..n).filter(|&i| keep[i]).collect();
    let n = keep_idx.len();
    let mut rec2 = vec![[0.0f32; 2]; n * PPL_FR];
    let mut dirs2 = vec![[0.0f32; 2]; n * PPL_FR];
    let mut vars2 = Vec::with_capacity(n);
    let mut h2 = Vec::with_capacity(n);
    for (ni, &oi) in keep_idx.iter().enumerate() {
        rec2[ni * PPL_FR..(ni + 1) * PPL_FR].copy_from_slice(&rec[oi * PPL_FR..(oi + 1) * PPL_FR]);
        dirs2[ni * PPL_FR..(ni + 1) * PPL_FR]
            .copy_from_slice(&dirs[oi * PPL_FR..(oi + 1) * PPL_FR]);
        vars2.push(vars[oi]);
        h2.push(hh[oi]);
    }
    // smooth paths
    let ker = hanning_kernel(11);
    let k2 = hanning_kernel(25);
    let mut rec_x = vec![0.0f32; n * PPL_FR];
    let mut rec_y = vec![0.0f32; n * PPL_FR];
    for i in 0..n {
        for t in 0..PPL_FR {
            rec_x[i * PPL_FR + t] = rec2[i * PPL_FR + t][0];
            rec_y[i * PPL_FR + t] = rec2[i * PPL_FR + t][1];
        }
    }
    let xy_x = smooth_series_rows(&rec_x, n, PPL_FR, &ker);
    let xy_y = smooth_series_rows(&rec_y, n, PPL_FR, &ker);
    let mut vx = vec![0.0f32; n * PPL_FR];
    let mut vy = vec![0.0f32; n * PPL_FR];
    for i in 0..n {
        let base = i * PPL_FR;
        for t in 0..PPL_FR {
            let (dx, dy) = if t == 0 {
                (xy_x[base + 1] - xy_x[base], xy_y[base + 1] - xy_y[base])
            } else if t == PPL_FR - 1 {
                (
                    xy_x[base + PPL_FR - 1] - xy_x[base + PPL_FR - 2],
                    xy_y[base + PPL_FR - 1] - xy_y[base + PPL_FR - 2],
                )
            } else {
                (
                    (xy_x[base + t + 1] - xy_x[base + t - 1]) * 0.5,
                    (xy_y[base + t + 1] - xy_y[base + t - 1]) * 0.5,
                )
            };
            vx[base + t] = dx;
            vy[base + t] = dy;
        }
    }
    let mut sp = vec![0.0f32; n * PPL_FR];
    for idx in 0..n * PPL_FR {
        sp[idx] = (vx[idx] * vx[idx] + vy[idx] * vy[idx]).sqrt();
    }
    let sm_sp = smooth_series_rows(&sp, n, PPL_FR, &ker);
    let sm_sp2 = smooth_series_rows(&sm_sp, n, PPL_FR, &ker);
    let mut slow = vec![false; n * PPL_FR];
    for idx in 0..n * PPL_FR {
        slow[idx] = sm_sp2[idx] * 24.0 < 0.26;
    }
    // complex heading h = (vel*24*.8 + dirs), smoothed with hanning 25
    let mut hr = vec![0.0f32; n * PPL_FR];
    let mut hi = vec![0.0f32; n * PPL_FR];
    for i in 0..n {
        for t in 0..PPL_FR {
            let idx = i * PPL_FR + t;
            hr[idx] = vx[idx] * 24.0 * 0.8 + dirs2[idx][0];
            hi[idx] = vy[idx] * 24.0 * 0.8 + dirs2[idx][1];
        }
    }
    let hr = smooth_series_rows_edge(&hr, n, PPL_FR, &k2);
    let hi = smooth_series_rows_edge(&hi, n, PPL_FR, &k2);
    let mut yaw_all = vec![0.0f32; n * PPL_FR];
    for i in 0..n {
        let base = i * PPL_FR;
        let ang: Vec<f32> = (0..PPL_FR)
            .map(|t| hi[base + t].atan2(hr[base + t]))
            .collect();
        let unw = unwrap_angles(&ang);
        for t in 0..PPL_FR {
            yaw_all[base + t] = unw[t].to_degrees() - 90.0;
        }
        for t in 1..PPL_FR {
            let d = yaw_all[base + t] - yaw_all[base + t - 1];
            yaw_all[base + t] = yaw_all[base + t - 1] + d.clamp(-5.0, 5.0);
        }
    }
    // scales, stride, phase -> mesh index
    let mut scl_w = vec![0.0f32; n];
    for i in 0..n {
        scl_w[i] = rng_normal(&mut r, 1.0, 0.035).clamp(0.92, 1.08);
    }
    let rand_phase: Vec<f32> = (0..n).map(|_| r.f32()).collect();
    let mut idx_all = vec![0usize; n * PPL_FR];
    let mut z_raw = vec![0.0f32; n * PPL_FR];
    let zframes: Vec<usize> = (0..PPL_FR).step_by(6).collect();
    for i in 0..n {
        let stride = PPL_STRIDE * h2[i] / 1.75 * scl_w[i];
        let mut cum = 0.0f32;
        for t in 0..PPL_FR {
            let pidx = i * PPL_FR + t;
            cum += sp[pidx];
            let phs = (cum / stride + rand_phase[i]) * PPL_NW as f32;
            let phase = (phs.floor() as i64).rem_euclid(PPL_NW as i64) as usize;
            idx_all[pidx] = if slow[pidx] {
                vars2[i] * PPL_PER + PPL_NW + 1
            } else {
                vars2[i] * PPL_PER + phase
            };
        }
        // ground height sampled every 6 frames, interpolated, road forced, smoothed
        let xs: Vec<f32> = zframes.iter().map(|&f| f as f32).collect();
        let mut ys = Vec::with_capacity(zframes.len());
        for &f in &zframes {
            let px = xy_x[i * PPL_FR + f];
            let py = xy_y[i * PPL_FR + f];
            ys.push(ground_z(px, py));
        }
        let mut zrow = vec![0.0f32; PPL_FR];
        for t in 0..PPL_FR {
            let zv = interp(t as f32, &xs, &ys);
            let py = xy_y[i * PPL_FR + t];
            let road = (py > -10.6 && py < -0.6) || (py > 72.0 && py < 98.0);
            zrow[t] = if road { 0.012 } else { zv.max(0.0) };
        }
        let zs = smooth_reflect(&zrow, &ker);
        for t in 0..PPL_FR {
            z_raw[i * PPL_FR + t] = zs[t];
        }
    }
    // walkers snapshot
    let frame = frame.min(PPL_FR - 1);
    let mut snap: Vec<PersonSnap> = Vec::new();
    let mut walker_scl: Vec<f32> = Vec::with_capacity(nw);
    for i in 0..n {
        let pidx = i * PPL_FR + frame;
        snap.push(PersonSnap {
            pos: [xy_x[pidx], xy_y[pidx], z_raw[pidx]],
            yaw: yaw_all[pidx],
            idx: idx_all[pidx],
            variant: vars2[i],
            scl: [scl_w[i], scl_w[i], scl_w[i]],
        });
        walker_scl.push(scl_w[i]);
    }
    // static people tracks
    let mut static_scl: Vec<f32> = Vec::new();
    let mut static_pos: Vec<[f32; 2]> = Vec::new();
    for o in &st {
        let zq = o.z.unwrap_or_else(|| ground_z(o.x, o.y));
        let gest = o.pose != "sit"
            && match o.pose {
                "alt" => casts[o.variant].alt_arms.gesture,
                "idle" => casts[o.variant].idle_arms.gesture,
                _ => false,
            };
        let t_ = if gest {
            rng_range(&mut r, 1.3, 2.2)
        } else {
            rng_range(&mut r, 5.0, 9.0)
        };
        let p1 = rng_range(&mut r, 0.0, PPL_TAU);
        let p2 = rng_range(&mut r, 0.0, PPL_TAU);
        let amp = rng_range(&mut r, 1.0, 4.0);
        let per = rng_range(&mut r, 6.0, 12.0);
        let p3 = rng_range(&mut r, 0.0, PPL_TAU);
        let ss = rng_normal(&mut r, 1.0, 0.035).clamp(0.93, 1.07);
        let ff = frame as f32;
        let q = (PPL_TAU * ff / 24.0 / t_ + p1).sin() * (0.7 + 0.3 * (ff / 24.0 * 1.1 + p2).sin());
        let yaw = o.yaw
            + if o.pose == "sit" {
                0.0
            } else {
                amp * (ff / 24.0 * PPL_TAU / per + p3).sin()
            };
        let idx = if o.pose == "sit" {
            16 * PPL_PER + o.variant
        } else {
            let base = o.variant * PPL_PER + PPL_NW + if o.pose == "alt" { PPL_NI } else { 0 };
            let qi = round_even((q + 1.0) / 2.0 * (PPL_NI as f32 - 1.0))
                .clamp(0.0, (PPL_NI - 1) as f32) as usize;
            base + qi
        };
        let var = if o.pose == "sit" {
            SITTERS[o.variant / 2]
        } else {
            o.variant
        };
        snap.push(PersonSnap {
            pos: [o.x, o.y, zq],
            yaw,
            idx,
            variant: var,
            scl: [ss, ss, ss],
        });
        static_scl.push(ss);
        static_pos.push([o.x, o.y]);
    }
    // girth for all people
    let mut all_s = walker_scl;
    all_s.extend_from_slice(&static_scl);
    for (i, snap_i) in snap.iter_mut().enumerate() {
        let g = rng_normal(&mut r, 1.0, 0.045).clamp(0.92, 1.13);
        let s = all_s[i];
        snap_i.scl = [s * g, s, s];
    }
    // full tracks for lane-avoidance (`pos` includes walkers and static people)
    let mut track = vec![[0.0f32; 2]; (n + static_pos.len()) * PPL_FR];
    for i in 0..n {
        for t in 0..PPL_FR {
            track[i * PPL_FR + t] = [xy_x[i * PPL_FR + t], xy_y[i * PPL_FR + t]];
        }
    }
    for (si, sp2) in static_pos.iter().enumerate() {
        let row = n + si;
        for t in 0..PPL_FR {
            track[row * PPL_FR + t] = *sp2;
        }
    }
    let total_people = snap.len();
    SimResult {
        walkers: n,
        n_people: total_people,
        snap,
        track,
    }
}
// ================================================================ birds and paper

fn bird_mesh(kind: &str, i: usize) -> Mesh {
    let gull = kind == "gull";
    let (l_, half, ch) = if gull {
        (0.44f32, 0.56f32, 0.15f32)
    } else {
        (0.33f32, 0.33f32, 0.115f32)
    };
    let (bm, wm, tm) = if gull {
        ("bird_white", "bird_grey", "bird_white")
    } else {
        ("bird_grey", "bird_grey", "bird_dark")
    };
    let ph = PPL_TAU * i as f32 / 8.0;
    let mut b = Builder::new(&format!("bird{kind}{i}"));
    let y = [-0.50f32, -0.40, -0.22, 0.0, 0.20, 0.33, 0.40, 0.47, 0.53];
    let w = [
        0.02f32, 0.07, 0.13, 0.165, 0.135, 0.070, 0.092, 0.070, 0.015,
    ];
    let bob = -0.02 * ph.sin() * if i < 8 { 1.0 } else { 0.0 };
    let zc = [0.02f32, 0.01, 0.0, 0.0, 0.01, 0.035, 0.05, 0.05, 0.045];
    let pts: Vec<V3> = (0..9).map(|k| [0.0, y[k] * l_, zc[k] * l_ + bob]).collect();
    let ww: Vec<f32> = w.iter().map(|&v| v * l_).collect();
    let ww2: Vec<f32> = ww.iter().map(|&v| v * 0.92).collect();
    limb(
        &mut b,
        &pts,
        &ww,
        &ww2,
        10,
        bm,
        [1.0, 0.0, 0.0],
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    for e in [-1.0f32, 1.0] {
        b.cyl(
            [e * 0.070 * l_, 0.425 * l_, 0.065 * l_ + bob],
            [e * 0.094 * l_, 0.43 * l_, 0.068 * l_ + bob],
            0.016 * l_,
            "bird_dark",
            6,
            None,
            true,
            None,
            true,
        );
    }
    b.cyl(
        [0.0, 0.515 * l_, 0.045 * l_ + bob],
        [0.0, 0.60 * l_, 0.030 * l_ + bob],
        0.012 * l_ * 1.6,
        "bird_beak",
        6,
        Some(0.002),
        true,
        None,
        true,
    );
    let t = linspace(-1.0, 1.0, 7);
    let s: Vec<f32> = t.iter().map(|&u| (u * 0.42).sin()).collect();
    let c: Vec<f32> = t.iter().map(|&u| (u * 0.42).cos()).collect();
    let mut vtail = Vec::with_capacity(14);
    for k in 0..7 {
        vtail.push([0.05 * l_ * t[k], -0.40 * l_, bob]);
    }
    for k in 0..7 {
        vtail.push([0.44 * l_ * s[k], -0.40 * l_ - 0.34 * l_ * c[k], bob + 0.004]);
    }
    let mut f_tail = Vec::new();
    for k in 0..6usize {
        f_tail.push(vec![
            (k + 1) as u32,
            k as u32,
            (k + 7) as u32,
            (k + 8) as u32,
        ]);
    }
    b.add(vtail.clone(), f_tail.clone(), tm, None, Some(0.5), false);
    let vtail2: Vec<V3> = vtail.iter().map(|&p| [p[0], p[1], p[2] - 0.003]).collect();
    let f_rev: Vec<Vec<u32>> = f_tail
        .iter()
        .map(|f| f.iter().rev().copied().collect())
        .collect();
    b.add(vtail2, f_rev, tm, None, Some(0.5), false);
    let (a1, a2) = if i < 8 {
        (
            (38.0f32.to_radians()) * ph.sin() + 0.16,
            (34.0f32.to_radians()) * (ph - 1.1).sin() + 0.02,
        )
    } else {
        (0.20, -0.06)
    };
    let fold = if i < 8 {
        0.25 * ph.cos().max(0.0)
    } else {
        0.10
    };
    for sd in [-1.0f32, 1.0] {
        let sp = [0.0f32, 0.16, 0.34, 0.48, 0.62, 0.76, 0.88, 1.0];
        let lead0 = [0.30f32, 0.38, 0.50, 0.52, 0.40, 0.22, 0.02, -0.22];
        let cho0 = [1.5f32, 1.45, 1.32, 1.22, 1.10, 0.90, 0.62, 0.16];
        let lead: Vec<f32> = (0..8)
            .map(|k| lead0[k] * ch * 2.0 - fold * (sp[k] - 0.48).max(0.0) * half)
            .collect();
        let cho: Vec<f32> = cho0.iter().map(|&v| v * ch).collect();
        let mut xw = [0.0f32; 8];
        let mut zw = [0.0f32; 8];
        for k in 0..8 {
            let xv = if sp[k] < 0.48 {
                sp[k] * a1.cos()
            } else {
                0.48 * a1.cos() + (sp[k] - 0.48) * (a1 + a2).cos()
            };
            let zv = if sp[k] < 0.48 {
                sp[k] * a1.sin()
            } else {
                0.48 * a1.sin() + (sp[k] - 0.48) * (a1 + a2).sin()
            };
            xw[k] = xv * half * (1.0 - fold * 0.3);
            zw[k] = zv * half + 0.10 * l_ * 0.5 + bob;
        }
        let mut rows: Vec<[V3; 8]> = Vec::with_capacity(4);
        for &u in &[0.0f32, 0.3, 0.65, 1.0] {
            let mut row = [[0.0f32; 3]; 8];
            for k in 0..8 {
                row[k] = [
                    sd * (xw[k] + 0.02),
                    lead[k] - cho[k] * u + 0.1 * l_,
                    zw[k] + 0.014 * (PI * (1.0f32).min(u * 1.6)).sin() - 0.012 * u,
                ];
            }
            rows.push(row);
        }
        let pat = [0.0f32, 0.036 * ch, 0.0, 0.036 * ch, 0.0];
        for k in 0..5 {
            rows[3][3 + k][1] += pat[k];
        }
        let mut vv = Vec::with_capacity(32);
        for row in &rows {
            vv.extend_from_slice(row);
        }
        let n = 8usize;
        let mut faces = Vec::new();
        for ri in 0..3usize {
            for ci in 0..7usize {
                let k = ri * n + ci;
                let mut f = vec![k as u32, (k + n) as u32, (k + n + 1) as u32, (k + 1) as u32];
                if sd < 0.0 {
                    f.reverse();
                }
                faces.push(f);
            }
        }
        b.add(vv.clone(), faces.clone(), wm, None, Some(0.5), true);
        let vv2: Vec<V3> = vv.iter().map(|&p| [p[0], p[1], p[2] - 0.004]).collect();
        let f2: Vec<Vec<u32>> = faces
            .iter()
            .map(|f| f.iter().rev().copied().collect())
            .collect();
        b.add(vv2, f2, if gull { bm } else { wm }, None, Some(0.4), true);
        for q in 0..4usize {
            let k6 = 6 - q / 2;
            let tip = [
                sd * (xw[7] + 0.02 - q as f32 * 0.035 * half),
                lead[7] + 0.1 * l_ - cho[7] * 0.5 - q as f32 * 0.10 * ch * 2.0 - 0.03,
                zw[7] - 0.002 * q as f32,
            ];
            let rt = [
                sd * (xw[5] + 0.02),
                lead[5] + 0.1 * l_ - cho[5] * (0.35 + 0.18 * q as f32),
                zw[5] + 0.002,
            ];
            let dv = [0.0, 0.10 * ch, 0.0];
            let qv = [
                [rt[0] - dv[0], rt[1] - dv[1], rt[2] - dv[2]],
                [rt[0] + dv[0], rt[1] + dv[1], rt[2] + dv[2]],
                [
                    tip[0] + dv[0] * 0.7,
                    tip[1] + dv[1] * 0.7,
                    tip[2] + dv[2] * 0.7,
                ],
                [
                    tip[0] - dv[0] * 0.4,
                    tip[1] - dv[1] * 0.4,
                    tip[2] - dv[2] * 0.4,
                ],
            ];
            let _ = k6;
            b.add(
                qv.to_vec(),
                vec![vec![0, 1, 2, 3], vec![3, 2, 1, 0]],
                "bird_dark",
                None,
                Some(0.5),
                false,
            );
        }
    }
    b.build()
}

fn interp_vec(u: &[f32], xs: &[f32], ys: &[f32]) -> Vec<f32> {
    u.iter().map(|&x| interp(x, xs, ys)).collect()
}

fn smooth_box_edge(v: &[f32], half: usize) -> Vec<f32> {
    let n = v.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let mut s = 0.0;
        for d in -(half as isize)..=(half as isize) {
            let j = (i as isize + d).clamp(0, n as isize - 1) as usize;
            s += v[j];
        }
        out.push(s / (2 * half + 1) as f32);
    }
    out
}

fn grad_time(v: &[f32]) -> Vec<f32> {
    let n = v.len();
    let mut out = vec![0.0f32; n];
    if n < 2 {
        return out;
    }
    let inv = 24.0f32;
    for t in 0..n {
        if t == 0 {
            out[t] = (v[1] - v[0]) * inv;
        } else if t == n - 1 {
            out[t] = (v[n - 1] - v[n - 2]) * inv;
        } else {
            out[t] = (v[t + 1] - v[t - 1]) * inv * 0.5;
        }
    }
    out
}

struct FlockResult {
    pos: Vec<Vec<V3>>,
    rot: Vec<Vec<V3>>,
    idx: Vec<Vec<usize>>,
}

fn flock(
    path: &[V3],
    n: usize,
    speed: f32,
    spread: V3,
    seed: &str,
    beat: f32,
    wrap_loop: bool,
) -> FlockResult {
    let mut r = Rng::from_str(seed);
    let mut q: Vec<V3> = path.to_vec();
    if wrap_loop {
        let mut qq = path.to_vec();
        qq.extend_from_slice(path);
        qq.extend_from_slice(&path[..3]);
        q = qq;
    }
    let mut kpts: Vec<V3> = Vec::new();
    for k in 1..q.len() - 2 {
        let a = q[k - 1];
        let b = q[k];
        let c = q[k + 1];
        let d = q[k + 2];
        let tvals = linspace(0.0, 1.0, 40);
        let _ = tvals;
        for ti in 0..40 {
            let t = ti as f32 / 40.0;
            let t2 = t * t;
            let t3 = t2 * t;
            let mut p = [0.0f32; 3];
            for comp in 0..3 {
                p[comp] = 0.5
                    * (2.0 * b[comp]
                        + (c[comp] - a[comp]) * t
                        + (2.0 * a[comp] - 5.0 * b[comp] + 4.0 * c[comp] - d[comp]) * t2
                        + (3.0 * b[comp] - a[comp] - 3.0 * c[comp] + d[comp]) * t3);
            }
            kpts.push(p);
        }
    }
    let mut s = vec![0.0f32; kpts.len()];
    for i in 1..kpts.len() {
        let dx = kpts[i][0] - kpts[i - 1][0];
        let dy = kpts[i][1] - kpts[i - 1][1];
        let dz = kpts[i][2] - kpts[i - 1][2];
        s[i] = s[i - 1] + (dx * dx + dy * dy + dz * dz).sqrt();
    }
    let xsk: Vec<f32> = kpts.iter().map(|p| p[0]).collect();
    let ysk: Vec<f32> = kpts.iter().map(|p| p[1]).collect();
    let zsk: Vec<f32> = kpts.iter().map(|p| p[2]).collect();
    let f: Vec<f32> = (0..PPL_FR + 12).map(|k| (k as f32 - 6.0) / 24.0).collect();
    let nf = f.len();
    let at = |u: &[f32]| -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        (
            interp_vec(u, &s, &xsk),
            interp_vec(u, &s, &ysk),
            interp_vec(u, &s, &zsk),
        )
    };
    let mut offs: Vec<V3> = Vec::new();
    while offs.len() < n {
        let o = [
            rng_standard_normal(&mut r),
            rng_standard_normal(&mut r),
            rng_standard_normal(&mut r),
        ];
        if len(o) < 2.1
            && offs.iter().all(|&p0| {
                let d = [
                    (o[0] - p0[0]) * spread[0],
                    (o[1] - p0[1]) * spread[1],
                    (o[2] - p0[2]) * spread[2],
                ];
                len(d) > 1.15
            })
        {
            offs.push(o);
        }
    }
    let mut pos = vec![vec![[0.0f32; 3]; nf]; n];
    for (bi, o) in offs.iter().enumerate() {
        let wl_freq = rng_range(&mut r, 0.5, 1.1);
        let ph0 = rng_range(&mut r, 0.0, 6.0);
        let u: Vec<f32> = f
            .iter()
            .map(|&ff| speed * ff + o[1] * spread[1] + 14.0 + 0.9 * (ff * wl_freq + ph0).sin())
            .collect();
        let (cx, cy, cz) = at(&u);
        let u_plus: Vec<f32> = u.iter().map(|&x| x + 1.5).collect();
        let u_minus: Vec<f32> = u.iter().map(|&x| x - 1.5).collect();
        let (px, py, pz) = at(&u_plus);
        let (mx, my, mz) = at(&u_minus);
        let mut dx = vec![0.0f32; nf];
        let mut dy = vec![0.0f32; nf];
        let mut dz = vec![0.0f32; nf];
        for k in 0..nf {
            let vx = px[k] - mx[k];
            let vy = py[k] - my[k];
            let vz = pz[k] - mz[k];
            let l = (vx * vx + vy * vy + vz * vz).sqrt().max(1e-9);
            dx[k] = vx / l;
            dy[k] = vy / l;
            dz[k] = vz / l;
        }
        let wl = rng_range(&mut r, 0.35, 0.9);
        let wz = rng_range(&mut r, 0.35, 0.9);
        let ph_l = rng_range(&mut r, 0.0, 6.0);
        let ph_z = rng_range(&mut r, 0.0, 6.0);
        for k in 0..nf {
            let lat_amp = o[0] * spread[0] + 1.1 * (f[k] * wl * 2.0 + ph_l).sin();
            let z_amp = o[2] * spread[2] + 0.8 * (f[k] * wz * 2.0 + ph_z).sin();
            let lat = [dy[k], -dx[k], 0.0];
            pos[bi][k] = [
                cx[k] + lat[0] * lat_amp,
                cy[k] + lat[1] * lat_amp,
                cz[k] + z_amp,
            ];
        }
    }
    // smooth positions (box length 5, edge pad 2)
    for bi in 0..n {
        let mut xs: Vec<f32> = pos[bi].iter().map(|p| p[0]).collect();
        let mut ys: Vec<f32> = pos[bi].iter().map(|p| p[1]).collect();
        let mut zs: Vec<f32> = pos[bi].iter().map(|p| p[2]).collect();
        xs = smooth_box_edge(&xs, 2);
        ys = smooth_box_edge(&ys, 2);
        zs = smooth_box_edge(&zs, 2);
        for k in 0..nf {
            pos[bi][k] = [xs[k], ys[k], zs[k]];
        }
    }
    // velocities and accelerations
    let mut vel = vec![vec![[0.0f32; 3]; nf]; n];
    let mut acc = vec![vec![[0.0f32; 3]; nf]; n];
    for bi in 0..n {
        for comp in 0..3 {
            let arr: Vec<f32> = pos[bi].iter().map(|p| p[comp]).collect();
            let vv = grad_time(&arr);
            let av = grad_time(&vv);
            for k in 0..nf {
                vel[bi][k][comp] = vv[k];
                acc[bi][k][comp] = av[k];
            }
        }
    }
    let mut out_pos = Vec::with_capacity(n);
    let mut out_rot = Vec::with_capacity(n);
    let mut out_idx = Vec::with_capacity(n);
    for bi in 0..n {
        let mut yaw = vec![0.0f32; nf];
        let mut sp = vec![0.0f32; nf];
        let mut bank = vec![0.0f32; nf];
        let mut pit = vec![0.0f32; nf];
        for k in 0..nf {
            let vx = vel[bi][k][0];
            let vy = vel[bi][k][1];
            let vz = vel[bi][k][2];
            yaw[k] = vy.atan2(vx);
            sp[k] = (vx * vx + vy * vy).sqrt();
            let ax = acc[bi][k][0];
            let ay = acc[bi][k][1];
            let lat = (-vy * ax + vx * ay) / (sp[k] + 1e-6);
            bank[k] = -(lat / 9.8 * 1.4).atan().to_degrees();
            bank[k] = bank[k].clamp(-48.0, 48.0);
            pit[k] = vz.atan2(sp[k]).to_degrees() + 5.0;
        }
        let yawu = unwrap_angles(&yaw);
        bank = smooth_box_edge(&bank, 7);
        // glide decision
        let mut gl = vec![false; nf];
        if r.f32() < 0.9 {
            let w1 = rng_range(&mut r, 1.0, 1.9);
            let ph1 = rng_range(&mut r, 0.0, 6.0);
            let ph2 = rng_range(&mut r, 0.0, 6.0);
            let th = rng_range(&mut r, 0.1, 0.7);
            for k in 0..nf {
                gl[k] = (f[k] * w1 + ph1).sin() + 0.5 * (f[k] * 2.7 + ph2).sin() > th;
            }
        } else {
            for k in 0..nf {
                gl[k] = false;
            }
        }
        let off = rng_integers(&mut r, 0, 8);
        let mut wv = vec![0usize; nf];
        for k in 0..nf {
            wv[k] = (((k as f32 * beat) as i64 + off as i64).rem_euclid(8)) as usize;
        }
        let mut hold = false;
        let mut idx = vec![0usize; nf];
        for k in 0..nf {
            if hold != gl[k] && matches!(wv[k], 0 | 4 | 7 | 3) {
                hold = gl[k];
            }
            idx[k] = if hold { 8 } else { wv[k] };
        }
        let keep_range = 6..nf - 6;
        let mut pp = Vec::with_capacity(PPL_FR);
        let mut rr = Vec::with_capacity(PPL_FR);
        let mut ii = Vec::with_capacity(PPL_FR);
        for k in keep_range {
            pp.push(pos[bi][k]);
            rr.push([pit[k], bank[k], yawu[k].to_degrees() - 90.0]);
            ii.push(idx[k]);
        }
        out_pos.push(pp);
        out_rot.push(rr);
        out_idx.push(ii);
    }
    FlockResult {
        pos: out_pos,
        rot: out_rot,
        idx: out_idx,
    }
}

fn euler_mat(deg: V3) -> Mat4 {
    let r = rot_xyz(deg);
    Mat4([
        r[0][0], r[0][1], r[0][2], 0.0, r[1][0], r[1][1], r[1][2], 0.0, r[2][0], r[2][1], r[2][2],
        0.0, 0.0, 0.0, 0.0, 1.0,
    ])
}

fn transform_mesh(tmpl: &Mesh, world: Mat4) -> Mesh {
    let mut m = tmpl.clone();
    for v in &mut m.verts {
        *v = world.point(*v);
    }
    m
}

fn bird_parts(seed: &str, frame: usize) -> Vec<Part> {
    let frame = frame.min(PPL_FR - 1);
    let mut parts = Vec::new();
    let mut cache: HashMap<(&'static str, usize), Mesh> = HashMap::new();
    let mut add_flock = |kind: &'static str,
                         path: &[V3],
                         count: usize,
                         speed: f32,
                         spread: V3,
                         flock_seed: &str,
                         beat: f32,
                         wrap_loop: bool,
                         scale_seed: &str,
                         s0: f32,
                         s1: f32,
                         parts: &mut Vec<Part>| {
        let fl = flock(path, count, speed, spread, flock_seed, beat, wrap_loop);
        let mut rs = Rng::from_str(scale_seed);
        let mut scales = Vec::with_capacity(count);
        for _ in 0..count {
            scales.push(rng_range(&mut rs, s0, s1));
        }
        for i in 0..count {
            let idx = fl.idx[i][frame];
            let key = (kind, idx);
            if !cache.contains_key(&key) {
                cache.insert(key, bird_mesh(kind, idx));
            }
            let tmpl = cache.get(&key).unwrap();
            let world = Mat4::tv(fl.pos[i][frame])
                .mul(euler_mat(fl.rot[i][frame]))
                .mul(Mat4::s(scales[i], scales[i], scales[i]));
            parts.push(Part {
                name: format!("ave_{}_{}", kind, i),
                mesh: transform_mesh(tmpl, world),
                rnd: frac(Rng::from_str(&format!("ave_{kind}_{i}")).f32()),
            });
        }
    };
    let gull_path: Vec<V3> = vec![
        [-44.0, -176.0, 124.0],
        [-36.0, -150.0, 116.0],
        [-28.0, -126.0, 108.5],
        [-17.0, -104.0, 101.0],
        [-5.0, -82.0, 92.0],
        [3.0, -56.0, 80.0],
        [-2.0, -28.0, 69.0],
        [-12.0, -4.0, 62.0],
        [-14.0, 20.0, 58.0],
    ];
    add_flock(
        "gull",
        &gull_path,
        30,
        9.2,
        [3.4, 5.5, 2.0],
        &format!("birds{seed}g"),
        1.0,
        false,
        "gs",
        0.88,
        1.1,
        &mut parts,
    );
    let qs = linspace(0.3, 0.3 + PPL_TAU, 13);
    let pigeon_path: Vec<V3> = qs[..12]
        .iter()
        .map(|&q| {
            [
                -16.0 + 21.0 * q.cos(),
                -38.0 + 23.0 * q.sin(),
                55.0 + 6.0 * (q + 0.8).sin(),
            ]
        })
        .collect();
    add_flock(
        "pigeon",
        &pigeon_path,
        38,
        13.2,
        [2.8, 4.6, 1.7],
        &format!("birds{seed}p"),
        2.0,
        true,
        "ps",
        0.9,
        1.1,
        &mut parts,
    );
    parts
}

fn paper_parts(seed: &str, frame: usize) -> Vec<Part> {
    let frame = frame.min(PPL_FR - 1);
    let mut r = Rng::from_str(&format!("paper{seed}"));
    let mats: [(&str, f32, f32, f32); 5] = [
        ("litter_paper", 0.21, 0.29, 0.05),
        ("litter_news", 0.38, 0.55, 0.13),
        ("litter_bag", 0.30, 0.36, 0.12),
        ("litter_leaf", 0.07, 0.10, 0.02),
        ("litter_news", 0.56, 0.38, 0.16),
    ];
    let mut templates: Vec<Mesh> = Vec::new();
    for (k, &(mt, w, h, cu)) in mats.iter().enumerate() {
        let mut b = Builder::new(mt);
        let q = [
            rng_range(&mut r, 0.0, 6.0),
            rng_range(&mut r, 0.0, 6.0),
            rng_range(&mut r, 0.0, 6.0),
        ];
        let _ = k;
        let disp = move |u: f32, v: f32| -> V3 {
            [
                0.0,
                0.0,
                cu * ((3.0 * u + q[0]).sin() * 0.6
                    + (4.0 * v + 2.0 * u + q[1]).sin() * 0.5
                    + 0.25 * (9.0 * v - 7.0 * u + q[2]).sin()),
            ]
        };
        b.grid(
            [-w / 2.0, -h / 2.0, 0.0],
            [w, 0.0, 0.0],
            [0.0, h, 0.0],
            7,
            8,
            mt,
            Some(&disp),
            false,
            true,
            None,
        );
        templates.push(b.build());
    }
    let sp: [(f32, f32); 18] = [
        (-19.0, -30.0),
        (-21.0, -62.0),
        (-16.4, -75.0),
        (-8.0, -44.0),
        (-1.0, -33.0),
        (5.0, -58.0),
        (-5.0, -70.0),
        (-41.0, -57.0),
        (-37.0, -64.0),
        (8.8, -30.0),
        (-9.0, -15.0),
        (2.0, -6.0),
        (-26.0, -5.0),
        (-4.0, 20.0),
        (3.0, 34.0),
        (-7.0, 8.0),
        (-20.0, -50.0),
        (-29.0, -13.0),
    ];
    let f: Vec<f32> = (0..PPL_FR).map(|i| i as f32 / 24.0).collect();
    let idx_map = [0usize, 3, 1, 3, 0, 2, 4, 3];
    let mut parts = Vec::new();
    for (i, &(px, py)) in sp.iter().enumerate() {
        let wv = rng_range(&mut r, 0.5, 1.5);
        let ang = rng_normal(&mut r, -0.9, 0.35);
        let t_ = rng_range(&mut r, 1.6, 3.2);
        let o = rng_range(&mut r, 0.0, 1.0);
        let mut hi_arr = Vec::with_capacity(12);
        for _ in 0..12 {
            let v = if i % 3 != 0 {
                rng_range(&mut r, 0.12, 1.5)
            } else {
                rng_range(&mut r, 1.2, 3.8)
            };
            hi_arr.push(v);
        }
        let u: Vec<f32> = f.iter().map(|&ff| ff / t_ + o).collect();
        let hop: Vec<f32> = u
            .iter()
            .map(|&uu| (PI * uu).sin().abs().powf(0.8))
            .collect();
        let hi: Vec<f32> = u
            .iter()
            .enumerate()
            .map(|(k, &uu)| {
                let hi_idx = (uu.floor().max(0.0) as usize) % 12;
                let _ = k;
                hi_arr[hi_idx]
            })
            .collect();
        let z0: Vec<f32> = (0..PPL_FR).map(|k| 0.05 + hi[k] * hop[k]).collect();
        let mut go = vec![0.0f32; PPL_FR];
        let mut cum = 0.0;
        for k in 0..PPL_FR {
            cum += 0.35 + 0.9 * hop[k];
            go[k] = cum / 24.0 * wv;
        }
        let g0 = if !(-14.4 < px && px < 10.3) {
            0.15
        } else {
            0.0
        };
        let zs = smooth_box_edge(&z0, 3);
        let zadd = if -49.0 < px && px < -33.0 && py > -51.0 {
            0.47
        } else {
            g0
        };
        let xw1 = rng_range(&mut r, 60.0, 300.0);
        let xw0 = rng_range(&mut r, 0.0, 360.0);
        let yw1 = rng_range(&mut r, 40.0, 220.0);
        let zw1 = rng_range(&mut r, -120.0, 120.0);
        let zw0 = rng_range(&mut r, 0.0, 360.0);
        let mut tw = vec![0.0f32; PPL_FR];
        let mut c2 = 0.0;
        for k in 0..PPL_FR {
            c2 += hop[k];
            tw[k] = c2 / 24.0;
        }
        let mut pos = vec![[0.0f32; 3]; PPL_FR];
        let mut rot = vec![[0.0f32; 3]; PPL_FR];
        for k in 0..PPL_FR {
            pos[k] = [
                px + go[k] * ang.cos() + 0.35 * (f[k] * 1.3 + o * 9.0).sin(),
                py + go[k] * ang.sin() + 0.3 * (f[k] * 0.9 + o * 5.0).sin(),
                zs[k] + zadd,
            ];
            rot[k] = [
                tw[k] * xw1 + xw0,
                tw[k] * yw1 + 20.0 * (f[k] * 3.0 + o).sin(),
                tw[k] * zw1 + zw0,
            ];
        }
        let midx = idx_map[i % 8];
        let tmpl = &templates[midx];
        let world = Mat4::tv(pos[frame]).mul(euler_mat(rot[frame]));
        parts.push(Part {
            name: format!("papel_{}", i),
            mesh: transform_mesh(tmpl, world),
            rnd: frac(Rng::from_str(&format!("papel_{}", i)).f32()),
        });
    }
    parts
}

// ================================================================ public pessoas

fn pessoas_enabled(params: &Value, key: &str) -> bool {
    pget(params, key).map(|v| v > 0.5).unwrap_or(true)
}

/// Faithful port of `assets/people.py` (crowd + birds + paper), static at `quadro`
/// (default frame 120). Empty params reproduce the script: main crowd on the street
/// plan (`simulate('crowd')`, n = 1.0) + the pedestrian lane crowd (`simulate` with
/// `other` avoidance) + 30 gulls + 38 pigeons + 18 drifting paper sheets/leaves.
///
/// Optional params: `n`/`escala` (walker multiplier, default 1.0), `quantidade`
/// (caps the number of people kept, in deterministic output order: main walkers,
/// main statics, lane walkers, lane statics), `area_x`/`area_y` + `centro_x`/`centro_y`
/// (crop window in plan coordinates, default centred at 0,0), `quadro` (0..241,
/// default 120), `aves` / `papel` (false / 0 disables them).
fn crowd_snaps(seed_s: &str, nscale: f32, frame: usize) -> Vec<PersonSnap> {
    let main_plan = Plan::new(PPL_GX, PPL_GW, &WALKABLE, true);
    let d = simulate(
        seed_s,
        nscale,
        main_plan,
        &StaticsKind::Main,
        &ZONES,
        24.0,
        None,
        frame,
    );
    let lane_plan = Plan::new(PPL_LANE_X0, PPL_LANE_W, &LANE, false);
    let e = simulate(
        &format!("{seed_s}_lane"),
        nscale,
        lane_plan,
        &StaticsKind::Lane,
        &LANE_ZONES,
        19.0,
        Some(&d),
        frame,
    );
    let mut snaps = d.snap;
    snaps.extend(e.snap);
    snaps
}

fn pessoas_parts(
    snaps: &[PersonSnap],
    seed: i64,
    seed_s: &str,
    frame: usize,
    with_birds: bool,
    with_paper: bool,
) -> Vec<Part> {
    let casts = cast_table();
    let mut parts: Vec<Part> = Vec::with_capacity(snaps.len() + 120);
    if !snaps.is_empty() {
        use rayon::prelude::*;
        let mut uniq: Vec<usize> = snaps.iter().map(|s| s.idx).collect();
        uniq.sort_unstable();
        uniq.dedup();
        let cache: HashMap<usize, Mesh> = uniq
            .par_iter()
            .map(|&idx| {
                let (v, pose_, i) = mesh_pose_index(idx);
                (idx, person(v, pose_, i, &casts))
            })
            .collect();
        let ppl: Vec<Part> = snaps
            .par_iter()
            .enumerate()
            .map(|(k, s)| {
                let tmpl = cache.get(&s.idx).unwrap();
                let world = Mat4::tv(s.pos)
                    .mul(Mat4::r(s.yaw, 2))
                    .mul(Mat4::s(s.scl[0], s.scl[1], s.scl[2]));
                let rnd = frac(Rng::from_str(&format!("pessoa_{}_{}", seed, k)).f32());
                Part {
                    name: format!("pessoa_{k}"),
                    mesh: transform_mesh(tmpl, world),
                    rnd,
                }
            })
            .collect();
        parts.extend(ppl);
    }
    if with_birds {
        parts.extend(bird_parts(seed_s, frame));
    }
    if with_paper {
        parts.extend(paper_parts(seed_s, frame));
    }
    parts
}

pub fn pessoas(params: &Value, seed: i64) -> Vec<Part> {
    let frame = pget(params, "quadro")
        .unwrap_or(120.0)
        .round()
        .clamp(0.0, (PPL_FR - 1) as f32) as usize;
    let nscale = pget(params, "n")
        .or_else(|| pget(params, "escala"))
        .unwrap_or(1.0)
        .max(0.01);
    let seed_s = seed.to_string();
    let mut snaps = crowd_snaps(&seed_s, nscale, frame);

    // optional crop window (in plan coordinates)
    let ax = pget(params, "area_x");
    let ay = pget(params, "area_y");
    if ax.is_some() || ay.is_some() {
        let hx = ax.unwrap_or(10000.0).max(0.0) * 0.5;
        let hy = ay.unwrap_or(10000.0).max(0.0) * 0.5;
        let cx = pget(params, "centro_x").unwrap_or(0.0);
        let cy = pget(params, "centro_y").unwrap_or(0.0);
        snaps.retain(|s| (s.pos[0] - cx).abs() <= hx && (s.pos[1] - cy).abs() <= hy);
    }
    if let Some(qv) = pget(params, "quantidade") {
        let q = qv.round().max(0.0) as usize;
        if snaps.len() > q {
            snaps.truncate(q);
        }
    }
    pessoas_parts(
        &snaps,
        seed,
        &seed_s,
        frame,
        pessoas_enabled(params, "aves"),
        pessoas_enabled(params, "papel"),
    )
}

// =====================================================================================
// Vehicles (`assets/vehicles.py` structural inspiration, low-poly original implementation)
// =====================================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum VehKind {
    Sedan,
    Taxi,
    Van,
    Pickup,
    Truck,
}

/// Nominal bounding size (length X, width Y, height Z) in metres, used both for layout fit
/// and to keep every vehicle inside its lane band.
fn veh_dims(kind: VehKind) -> (f32, f32, f32) {
    match kind {
        VehKind::Sedan => (4.66, 1.84, 1.46),
        VehKind::Taxi => (4.66, 1.84, 1.58),
        VehKind::Van => (5.36, 2.00, 2.08),
        VehKind::Pickup => (5.50, 2.00, 1.74),
        VehKind::Truck => (7.12, 2.30, 2.84),
    }
}

const CAR_PAINTS: [[f32; 3]; 10] = [
    [0.44, 0.46, 0.48],
    [0.70, 0.70, 0.67],
    [0.045, 0.045, 0.05],
    [0.15, 0.17, 0.20],
    [0.07, 0.14, 0.29],
    [0.38, 0.06, 0.05],
    [0.08, 0.21, 0.14],
    [0.33, 0.22, 0.12],
    [0.52, 0.52, 0.50],
    [0.18, 0.24, 0.34],
];
const CARGO_COLORS: [[f32; 3]; 6] = [
    [0.72, 0.72, 0.69],
    [0.55, 0.56, 0.57],
    [0.10, 0.22, 0.42],
    [0.45, 0.08, 0.06],
    [0.10, 0.30, 0.14],
    [0.62, 0.55, 0.43],
];

fn add_wheel(b: &mut Builder, x: f32, y: f32, r: f32, w: f32, side: f32, tyre: &str, hub: &str) {
    b.cyl(
        [x, y - w * 0.5, r],
        [x, y + w * 0.5, r],
        r,
        tyre,
        10,
        None,
        true,
        None,
        true,
    );
    let face = y + side * w * 0.5;
    let p_in = face - side * 0.010;
    let p_out = face + side * 0.012;
    b.cyl(
        [x, p_in, r],
        [x, p_out, r],
        r * 0.46,
        hub,
        8,
        None,
        true,
        None,
        false,
    );
}

/// One low-poly vehicle in local space: +X front, +Y left, z=0 road, origin at mid-length.
fn build_vehicle(b: &mut Builder, kind: VehKind, paint: [f32; 3], rr: &mut Rng) {
    let paint_m = cmat(paint);
    let glass = cmat([0.035, 0.045, 0.055]);
    let tyre = cmat([0.012, 0.012, 0.013]);
    let hub = cmat([0.34, 0.35, 0.37]);
    let trim = cmat([0.045, 0.046, 0.050]);
    let head = cmat([1.0, 0.95, 0.80]);
    let tail = cmat([0.80, 0.05, 0.04]);
    let amber = cmat([0.85, 0.42, 0.04]);
    let plate = cmat([0.82, 0.82, 0.78]);
    let light = |b: &mut Builder, lo: V3, hi: V3, mat: &str| {
        b.boxm(lo, hi, mat, 0.0, None, None, "");
    };

    match kind {
        VehKind::Sedan | VehKind::Taxi => {
            b.boxm(
                [-2.20, -0.91, 0.30],
                [2.20, 0.91, 0.80],
                &paint_m,
                0.04,
                None,
                None,
                "",
            );
            b.boxm(
                [-1.18, -0.76, 0.80],
                [0.86, 0.76, 1.34],
                &glass,
                0.04,
                None,
                None,
                "",
            );
            b.boxm(
                [-1.10, -0.72, 1.33],
                [0.78, 0.72, 1.43],
                &paint_m,
                0.03,
                None,
                None,
                "",
            );
            for sy in [-1.0f32, 1.0] {
                b.boxm(
                    [-0.14, sy * 0.755, 0.80],
                    [0.02, sy * 0.80, 1.36],
                    &paint_m,
                    0.0,
                    None,
                    None,
                    "",
                );
                b.boxm(
                    [0.68, sy * 0.74, 0.80],
                    [0.80, sy * 0.79, 1.36],
                    &paint_m,
                    0.0,
                    None,
                    None,
                    "",
                );
            }
            b.boxm(
                [-2.31, -0.86, 0.38],
                [2.31, 0.86, 0.53],
                &trim,
                0.02,
                None,
                None,
                "",
            );
            for sy in [-1.0f32, 1.0] {
                let y0 = if sy > 0.0 { 0.44 } else { -0.72 };
                let y1 = if sy > 0.0 { 0.72 } else { -0.44 };
                light(b, [2.19, y0, 0.61], [2.30, y1, 0.72], &head);
                light(b, [-2.30, y0, 0.61], [-2.19, y1, 0.73], &tail);
                light(b, [2.29, y0 * 0.95, 0.40], [2.32, y1 * 0.95, 0.46], &amber);
                add_wheel(b, 1.42, sy * 0.785, 0.33, 0.22, sy, &tyre, &hub);
                add_wheel(b, -1.42, sy * 0.785, 0.33, 0.22, sy, &tyre, &hub);
            }
            b.boxm(
                [2.19, -0.36, 0.55],
                [2.31, 0.36, 0.72],
                &trim,
                0.0,
                None,
                None,
                "",
            );
            b.boxm(
                [2.31, -0.20, 0.39],
                [2.325, 0.20, 0.47],
                &plate,
                0.0,
                None,
                None,
                "",
            );
            b.boxm(
                [-2.325, -0.20, 0.39],
                [-2.31, 0.20, 0.47],
                &plate,
                0.0,
                None,
                None,
                "",
            );
            if kind == VehKind::Taxi {
                let sign = cmat([0.96, 0.86, 0.55]);
                b.boxm(
                    [-0.45, -0.17, 1.43],
                    [0.25, 0.17, 1.57],
                    &sign,
                    0.02,
                    None,
                    None,
                    "",
                );
                b.boxm(
                    [-0.30, -0.18, 1.40],
                    [0.10, 0.18, 1.44],
                    &trim,
                    0.0,
                    None,
                    None,
                    "",
                );
                for sx in [-1.4f32, 1.4] {
                    b.boxm(
                        [sx - 0.28, -0.745, 0.84],
                        [sx + 0.28, -0.735, 0.90],
                        &trim,
                        0.0,
                        None,
                        None,
                        "",
                    );
                    b.boxm(
                        [sx - 0.28, 0.735, 0.84],
                        [sx + 0.28, 0.745, 0.90],
                        &trim,
                        0.0,
                        None,
                        None,
                        "",
                    );
                }
            }
        }
        VehKind::Van => {
            b.boxm(
                [-2.55, -1.00, 0.30],
                [2.55, 1.00, 1.18],
                &paint_m,
                0.04,
                None,
                None,
                "",
            );
            b.boxm(
                [-2.52, -0.98, 1.18],
                [1.15, 0.98, 2.05],
                &paint_m,
                0.03,
                None,
                None,
                "",
            );
            b.boxm(
                [1.13, -0.94, 1.18],
                [2.38, 0.94, 1.92],
                &glass,
                0.03,
                None,
                None,
                "",
            );
            b.boxm(
                [-2.54, -0.97, 1.92],
                [2.40, 0.97, 2.06],
                &paint_m,
                0.03,
                None,
                None,
                "",
            );
            for sy in [-1.0f32, 1.0] {
                b.boxm(
                    [1.72, sy * 0.945, 1.18],
                    [1.82, sy * 0.968, 1.93],
                    &paint_m,
                    0.0,
                    None,
                    None,
                    "",
                );
                b.boxm(
                    [1.18, sy * 0.965, 1.18],
                    [2.38, sy * 0.985, 1.29],
                    &paint_m,
                    0.0,
                    None,
                    None,
                    "",
                );
                let y0 = if sy > 0.0 { 0.55 } else { -0.85 };
                let y1 = if sy > 0.0 { 0.85 } else { -0.55 };
                light(b, [2.53, y0, 0.66], [2.65, y1, 0.80], &head);
                light(b, [-2.65, y0, 0.68], [-2.53, y1, 0.84], &tail);
                add_wheel(b, 1.68, sy * 0.865, 0.36, 0.24, sy, &tyre, &hub);
                add_wheel(b, -1.68, sy * 0.865, 0.36, 0.24, sy, &tyre, &hub);
            }
            b.boxm(
                [2.54, -0.38, 0.58],
                [2.66, 0.38, 0.80],
                &trim,
                0.0,
                None,
                None,
                "",
            );
            b.boxm(
                [2.52, -0.95, 0.38],
                [2.66, 0.95, 0.55],
                &trim,
                0.02,
                None,
                None,
                "",
            );
            b.boxm(
                [-2.66, -0.95, 0.38],
                [-2.52, 0.95, 0.55],
                &trim,
                0.02,
                None,
                None,
                "",
            );
            b.boxm(
                [2.66, -0.20, 0.39],
                [2.675, 0.20, 0.47],
                &plate,
                0.0,
                None,
                None,
                "",
            );
            b.boxm(
                [-2.675, -0.20, 0.39],
                [-2.66, 0.20, 0.47],
                &plate,
                0.0,
                None,
                None,
                "",
            );
        }
        VehKind::Pickup => {
            let bed = cmat([0.10, 0.105, 0.11]);
            b.boxm(
                [-2.60, -0.99, 0.34],
                [2.60, 0.99, 0.94],
                &paint_m,
                0.04,
                None,
                None,
                "",
            );
            b.boxm(
                [0.95, -0.94, 0.92],
                [2.50, 0.94, 1.04],
                &paint_m,
                0.03,
                None,
                None,
                "",
            );
            b.boxm(
                [-0.45, -0.88, 0.94],
                [1.05, 0.88, 1.62],
                &glass,
                0.03,
                None,
                None,
                "",
            );
            b.boxm(
                [-0.40, -0.85, 1.61],
                [0.98, 0.85, 1.73],
                &paint_m,
                0.03,
                None,
                None,
                "",
            );
            b.boxm(
                [-0.52, -0.90, 0.94],
                [-0.43, 0.90, 1.63],
                &paint_m,
                0.02,
                None,
                None,
                "",
            );
            for sy in [-1.0f32, 1.0] {
                b.boxm(
                    [-2.58, sy * 0.87, 0.94],
                    [-0.52, sy * 0.99, 1.24],
                    &paint_m,
                    0.02,
                    None,
                    None,
                    "",
                );
                let y0 = if sy > 0.0 { 0.50 } else { -0.78 };
                let y1 = if sy > 0.0 { 0.78 } else { -0.50 };
                light(b, [2.61, y0, 0.66], [2.72, y1, 0.80], &head);
                light(b, [-2.72, y0, 0.66], [-2.61, y1, 0.82], &tail);
                add_wheel(b, 1.62, sy * 0.855, 0.37, 0.24, sy, &tyre, &hub);
                add_wheel(b, -1.62, sy * 0.855, 0.37, 0.24, sy, &tyre, &hub);
            }
            b.boxm(
                [-2.54, -0.88, 0.94],
                [-0.54, 0.88, 0.965],
                &bed,
                0.0,
                None,
                None,
                "",
            );
            b.boxm(
                [-2.62, -0.99, 0.94],
                [-2.54, 0.99, 1.24],
                &paint_m,
                0.02,
                None,
                None,
                "",
            );
            b.boxm(
                [2.60, -0.93, 0.40],
                [2.73, 0.93, 0.56],
                &trim,
                0.02,
                None,
                None,
                "",
            );
            b.boxm(
                [-2.73, -0.93, 0.40],
                [-2.60, 0.93, 0.56],
                &trim,
                0.02,
                None,
                None,
                "",
            );
            b.boxm(
                [2.62, -0.40, 0.58],
                [2.73, 0.40, 0.80],
                &trim,
                0.0,
                None,
                None,
                "",
            );
            b.boxm(
                [2.73, -0.20, 0.39],
                [2.745, 0.20, 0.47],
                &plate,
                0.0,
                None,
                None,
                "",
            );
            b.boxm(
                [-2.745, -0.20, 0.39],
                [-2.73, 0.20, 0.47],
                &plate,
                0.0,
                None,
                None,
                "",
            );
        }
        VehKind::Truck => {
            let cargo = cmat(pick_col(&CARGO_COLORS, rr.f32()));
            b.boxm(
                [-3.42, -0.82, 0.46],
                [3.42, 0.82, 0.72],
                &trim,
                0.02,
                None,
                None,
                "",
            );
            b.boxm(
                [2.05, -1.10, 0.55],
                [3.42, 1.10, 1.25],
                &paint_m,
                0.04,
                None,
                None,
                "",
            );
            b.boxm(
                [2.05, -1.06, 1.25],
                [3.30, 1.06, 2.06],
                &glass,
                0.03,
                None,
                None,
                "",
            );
            b.boxm(
                [2.10, -1.10, 2.05],
                [3.38, 1.10, 2.22],
                &paint_m,
                0.03,
                None,
                None,
                "",
            );
            b.boxm(
                [2.02, -1.08, 0.72],
                [2.10, 1.08, 2.08],
                &paint_m,
                0.02,
                None,
                None,
                "",
            );
            b.boxm(
                [-3.42, -1.14, 0.88],
                [1.95, 1.14, 2.82],
                &cargo,
                0.04,
                None,
                None,
                "",
            );
            b.boxm(
                [-3.44, -0.025, 0.94],
                [-3.41, 0.025, 2.76],
                &trim,
                0.0,
                None,
                None,
                "",
            );
            b.boxm(
                [-3.44, -1.08, 1.72],
                [-3.41, 1.08, 1.78],
                &trim,
                0.0,
                None,
                None,
                "",
            );
            b.boxm(
                [3.40, -1.02, 0.50],
                [3.54, 1.02, 0.68],
                &trim,
                0.02,
                None,
                None,
                "",
            );
            b.boxm(
                [-3.54, -1.14, 0.54],
                [-3.40, 1.14, 0.72],
                &trim,
                0.02,
                None,
                None,
                "",
            );
            b.boxm(
                [3.42, -0.72, 0.76],
                [3.54, 0.72, 1.12],
                &trim,
                0.0,
                None,
                None,
                "",
            );
            for sy in [-1.0f32, 1.0] {
                let y0 = if sy > 0.0 { 0.72 } else { -1.00 };
                let y1 = if sy > 0.0 { 1.00 } else { -0.72 };
                light(b, [3.43, y0, 0.72], [3.53, y1, 0.86], &head);
                light(b, [-3.55, y0, 0.82], [-3.43, y1, 1.00], &tail);
                light(b, [-3.55, y0, 0.62], [-3.43, y1, 0.70], &amber);
                add_wheel(b, 2.68, sy * 0.985, 0.42, 0.28, sy, &tyre, &hub);
                add_wheel(b, -1.85, sy * 0.985, 0.42, 0.28, sy, &tyre, &hub);
                add_wheel(b, -2.75, sy * 0.985, 0.42, 0.28, sy, &tyre, &hub);
            }
            b.boxm(
                [3.54, -0.20, 0.54],
                [3.555, 0.20, 0.62],
                &plate,
                0.0,
                None,
                None,
                "",
            );
            b.boxm(
                [-3.555, -0.20, 0.39],
                [-3.54, 0.20, 0.47],
                &plate,
                0.0,
                None,
                None,
                "",
            );
        }
    }
}

/// `veiculos`: deterministic low-poly traffic along X (sedan, yellow taxi, van, pickup, box
/// truck) in `faixas` parallel lanes along Y, alternating direction per lane. Params (optional):
/// `quantidade` 12 (1..=80), `comprimento` 60 (4..=300) along X, `faixas` 2 (1..=6),
/// `largura_faixa` 3.2 (2.0..=5.0). Returns one part per vehicle (`veiculo_0`, ...).
/// Static simplification of the kit's lofted, rigged `vehicles.py`; no moving traffic rig.
pub fn veiculos(params: &Value, seed: i64) -> Vec<Part> {
    let q = pget(params, "quantidade")
        .unwrap_or(12.0)
        .round()
        .clamp(1.0, 80.0) as usize;
    let comprimento = pget(params, "comprimento")
        .unwrap_or(60.0)
        .clamp(4.0, 300.0);
    let faixas = pget(params, "faixas")
        .unwrap_or(2.0)
        .round()
        .clamp(1.0, 6.0) as usize;
    let largura = pget(params, "largura_faixa").unwrap_or(3.2).clamp(2.0, 5.0);
    let mut rr = Rng::from_str(&format!("veiculos_{seed}"));
    let mut parts = Vec::with_capacity(q);
    let base = q / faixas;
    let rem = q % faixas;
    let mut idx = 0usize;
    for lane in 0..faixas {
        let m = base + usize::from(lane < rem);
        if m == 0 {
            continue;
        }
        let seg = comprimento / m as f32;
        let y_lane = (lane as f32 - (faixas as f32 - 1.0) * 0.5) * largura;
        let yaw = if lane % 2 == 0 { 0.0 } else { 180.0 };
        for j in 0..m {
            let roll = rr.f32();
            let kind = if roll < 0.36 {
                VehKind::Sedan
            } else if roll < 0.50 {
                VehKind::Taxi
            } else if roll < 0.66 {
                VehKind::Van
            } else if roll < 0.84 {
                VehKind::Pickup
            } else {
                VehKind::Truck
            };
            let paint = if kind == VehKind::Taxi {
                [0.86, 0.58, 0.06]
            } else {
                pick_col(&CAR_PAINTS, rr.f32())
            };
            let (bl, bw, _) = veh_dims(kind);
            let fit_len = (seg * 0.78) / bl;
            let fit_w = (largura * 0.76) / bw;
            let scale = fit_len.min(fit_w).min(1.0) * rr.range(0.93, 1.0);
            let band_c = -comprimento * 0.5 + (j as f32 + 0.5) * seg;
            let jitter = ((seg - bl * scale) * 0.5).max(0.0) * 0.6;
            let x = band_c + rr.range(-jitter, jitter);
            let yj = ((largura - bw * scale) * 0.5).max(0.0) * 0.25;
            let y = y_lane + rr.range(-yj, yj);
            let mut b = Builder::new(&format!("veiculo_{seed}_{idx}"));
            build_vehicle(&mut b, kind, paint, &mut rr);
            let mut mesh = b.build();
            let world = Mat4::tv([x, y, 0.0])
                .mul(Mat4::r(yaw, 2))
                .mul(Mat4::s(scale, scale, scale));
            for v in &mut mesh.verts {
                *v = world.point(*v);
            }
            let rnd = frac(Rng::from_str(&format!("veiculo_parte_{seed}_{idx}")).f32());
            parts.push(Part {
                name: format!("veiculo_{idx}"),
                mesh,
                rnd,
            });
            idx += 1;
        }
    }
    parts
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
        let kinds = [
            "tank_wood",
            "tank_steel",
            "cooling_tower",
            "rtu",
            "vent_mushroom",
            "skylight_pyramid",
            "skylight_ridge",
            "bulkhead",
            "lattice_mast",
            "stack",
            "condenser",
            "hatch",
            "vent_goose",
        ];
        for k in kinds {
            let mut b = Builder::new("t");
            assert!(kit_prop(k, 3, &mut b), "{k}");
            let m = b.build();
            assert!(m.ntris() > 30, "{k}: {} tris", m.ntris());
            assert!(
                m.slots
                    .iter()
                    .all(|s| s.starts_with("kit_") || crate::material::has(s)),
                "{k}: materiais fora da biblioteca: {:?}",
                m.slots
            );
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
            assert!(
                (x[0] - y[0]).abs() < 1e-6
                    && (x[1] - y[1]).abs() < 1e-6
                    && (x[2] - y[2]).abs() < 1e-6
            );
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
        assert!(
            tris > 100_000 && tris < 950_000,
            "triângulos do quarteirão fora do orçamento: {tris}"
        );
        // janelas de vidro presentes e materiais do kit usados
        let mut mats: HashSet<String> = HashSet::new();
        for p in &parts {
            for s in &p.mesh.slots {
                mats.insert(s.clone());
            }
        }
        for m in [
            "asphalt",
            "concrete_sidewalk",
            "paint_white_worn",
            "brick_tan",
            "brick_brown",
            "brick_red",
            "brick_grey",
            "concrete_clean",
            "limestone",
            "glass_window",
            "metal_dark",
            "roof_silver",
            "kit_cedar",
            "metal_galv",
            "metal_white",
        ] {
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
        println!(
            "cidade padrão: {} partes, {} triângulos, build {:?}",
            a.len(),
            total_tris(&a),
            dt
        );
        assert_eq!(a[0].name, "ruas");
        assert!(a.len() >= 1 + 1, "deve ter ruas e quarteirões");
        let qs: Vec<&Part> = a
            .iter()
            .filter(|p| p.name.starts_with("quarteirao_"))
            .collect();
        assert_eq!(qs.len(), 16, "4×4 quarteirões");
        let tris = total_tris(&a);
        assert!(
            tris < 950_000,
            "cidade padrão com {tris} triângulos (orçamento ~900 mil)"
        );
        assert!(tris > 100_000, "cidade suspeitamente vazia: {tris}");
        // ruas têm asfalto, calçada e pintura; quarteirões têm janelas de vidro e props de telhado
        let rmat: HashSet<&str> = a[0].mesh.slots.iter().map(String::as_str).collect();
        for m in [
            "asphalt",
            "concrete_sidewalk",
            "curb_stone",
            "paint_white_worn",
            "st_bark",
            "st_leaf",
            "metal_dark",
        ] {
            assert!(rmat.contains(m), "ruas sem {m}: {rmat:?}");
        }
        let mut bmats: HashSet<String> = HashSet::new();
        for p in &qs {
            for s in &p.mesh.slots {
                bmats.insert(s.clone());
            }
        }
        for m in [
            "glass_window",
            "limestone",
            "roof_silver",
            "metal_galv",
            "kit_cedar",
            "metal_white",
            "metal_rust_dark",
        ] {
            assert!(bmats.contains(m), "quarteirões sem {m}");
        }
        assert!(
            bmats
                .iter()
                .any(|m| m == "glass_tower" || m == "glass_curtain"),
            "faltaram torres de vidro: {bmats:?}"
        );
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
        let parts = cidade(
            &json!({"colunas": 3, "filas": 2, "quarteirao": 56, "rua": 14, "andares_min": 2, "andares_max": 6, "avenida": 26, "praca": 1, "predios_por_lado": 1}),
            5,
        );
        assert_eq!(parts[0].name, "ruas");
        let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains(&"praca_1_1"), "{names:?}");
        assert!(names.contains(&"quarteirao_0_0"));
        assert_eq!(
            names
                .iter()
                .filter(|n| n.starts_with("quarteirao_"))
                .count(),
            5
        );
        let rmat: HashSet<&str> = parts[0].mesh.slots.iter().map(String::as_str).collect();
        assert!(
            rmat.contains("paint_yellow_worn"),
            "avenida deveria ter faixa amarela"
        );
        // a avenida alarga o vão central: o vão entre as colunas 0 e 1 (colunas=3 → gap 0) tem 26 m
        let xs = spans(3, 56.0, 14.0, Some((0, 26.0)));
        assert!((xs.0[1].0 - xs.0[0].1 - 26.0).abs() < 1e-4);
        assert!((xs.0[2].0 - xs.0[1].1 - 14.0).abs() < 1e-4);
        // parâmetros inválidos são limitados sem panic
        let clamped = cidade(
            &json!({"colunas": 0, "filas": -3, "quarteirao": 1, "andar": 0.2, "andares_min": 9, "andares_max": 2, "praca": 1}),
            1,
        );
        assert!(!clamped.is_empty());
        // parâmetros como texto também funcionam
        let text = cidade(
            &json!({"colunas": "2", "filas": "2", "andares_min": "2", "andares_max": "3"}),
            7,
        );
        assert_eq!(
            text.iter()
                .filter(|p| p.name.starts_with("quarteirao_"))
                .count(),
            4
        );
    }

    #[test]
    fn arvores_calcadas_area_especie_escala_e_determinismo() {
        let base = json!({
            "colunas": 1, "filas": 1, "quarteirao": 70, "rua": 16, "quantidade": 16
        });
        let a = arvores_spots(&base, 7);
        assert_eq!(a, arvores_spots(&base, 7));
        assert_ne!(a, arvores_spots(&base, 8));
        assert_eq!(a.len(), 16);
        // sem quantidade: 1×1 padrão (70 m / rua 16) ≈ 1 árvore a cada 11 m = 24 árvores
        let defaults = arvores_spots(&json!({}), 1);
        assert_eq!(defaults.len(), 24);

        // Posições nas calçadas (anel de 3 m), fora do lote/prédio e do leito da rua.
        let cases = [
            base.clone(),
            json!({"colunas": 2, "filas": 1, "quarteirao": 50, "rua": 12, "quantidade": 30, "praca": 1}),
            json!({"quantidade": 64}),
            json!({}),
        ];
        for params in cases {
            let spots = arvores_spots(&params, 13);
            assert!(!spots.is_empty());
            let mut cp = parse_params(&params);
            // o gerador "arvores" usa 1×1 quando colunas/filas são omitidos
            if params.get("colunas").is_none() {
                cp.colunas = 1;
            }
            if params.get("filas").is_none() {
                cp.filas = 1;
            }
            let av_gap = if cp.avenida > cp.rua && cp.colunas >= 2 {
                Some((cp.colunas / 2 - 1, cp.avenida))
            } else {
                None
            };
            let (xs, _) = spans(cp.colunas, cp.quarteirao, cp.rua, av_gap);
            let (ys, _) = spans(cp.filas, cp.quarteirao, cp.rua, None);
            for &(x, y, z, v, s, yaw) in &spots {
                assert!(
                    [x, y, z, s, yaw].iter().all(|v| v.is_finite()),
                    "spot não finito"
                );
                assert!(v <= 3);
                assert!(s > 0.3 && s < 3.0);
                assert!((z - 0.15).abs() < 1e-6);
                let mut in_block = false;
                for &(x0, x1) in &xs {
                    for &(y0, y1) in &ys {
                        if x >= x0 && x <= x1 && y >= y0 && y <= y1 {
                            in_block = true;
                            let in_ring = x <= x0 + CALADA
                                || x >= x1 - CALADA
                                || y <= y0 + CALADA
                                || y >= y1 - CALADA;
                            assert!(in_ring, "árvore ({x},{y}) dentro do lote/praça em {params}");
                            assert!(
                                !(x > x0 + CALADA
                                    && x < x1 - CALADA
                                    && y > y0 + CALADA
                                    && y < y1 - CALADA),
                                "árvore ({x},{y}) invadiu o interior do quarteirão"
                            );
                        }
                    }
                }
                assert!(in_block, "árvore ({x},{y}) fora das calçadas/ruas");
            }
            // espaçamento mínimo razoável entre troncos
            for i in 0..spots.len() {
                for j in i + 1..spots.len() {
                    let dx = spots[i].0 - spots[j].0;
                    let dy = spots[i].1 - spots[j].1;
                    assert!(
                        (dx * dx + dy * dy).sqrt() > 2.5,
                        "árvores sobrepostas: {:?} {:?}",
                        spots[i],
                        spots[j]
                    );
                }
            }
        }

        // espécie fixa e escala global
        let e0 = arvores_spots(
            &json!({"modo": "area", "quantidade": 6, "especie": 0, "escala": 1.0}),
            3,
        );
        let e3 = arvores_spots(
            &json!({"modo": "area", "quantidade": 6, "especie": "grande", "escala": 2.0}),
            3,
        );
        assert_eq!(e0.len(), 6);
        assert!(e0.iter().all(|s| s.3 == 0));
        assert!(e3.iter().all(|s| s.3 == 3));
        let avg0 = e0.iter().map(|s| s.4).sum::<f32>() / 6.0;
        let avg3 = e3.iter().map(|s| s.4).sum::<f32>() / 6.0;
        assert!((avg3 / avg0 - 2.0).abs() < 0.06, "{avg0} {avg3}");

        // modo area: distribuição dentro do retângulo (centrado), determinística
        let area = json!({
            "modo": "area", "area_x": 40.0, "area_y": 30.0,
            "quantidade": 12, "especie": "media", "escala": 1.5
        });
        let ar = arvores_spots(&area, 9);
        assert_eq!(ar.len(), 12);
        assert_eq!(ar, arvores_spots(&area, 9));
        for &(x, y, z, v, s, _) in &ar {
            assert!(x >= -20.0 && x <= 20.0, "x {x}");
            assert!(y >= -15.0 && y <= 15.0, "y {y}");
            assert_eq!(z, 0.0);
            assert_eq!(v, 1);
            assert!((1.32..=1.68).contains(&s), "escala {s}");
        }
        let auto_area = arvores_spots(&json!({"modo": "area"}), 2);
        assert_eq!(auto_area.len(), 24);

        // parâmetros inválidos são limitados sem panic
        let bad = arvores_spots(
            &json!({
                "modo": "area", "quantidade": "x", "escala": -10,
                "area_x": 0, "area_y": "?", "especie": "desconhecida"
            }),
            1,
        );
        assert!(!bad.is_empty());
        assert!(bad.iter().all(|s| s.0.is_finite() && s.1.is_finite()));

        // Collection compartilha malhas (sem clonar por folha) e é determinística
        let cp = json!({"modo": "area", "quantidade": 2});
        let c1 = arvores_collection(&cp, 11);
        let c2 = arvores_collection(&cp, 11);
        let f1 = c1.flatten();
        let f2 = c2.flatten();
        assert_eq!(f1.len(), f2.len());
        assert_eq!(f1.iter().filter(|p| p.name == "arvores_wood").count(), 2);
        let leaves: Vec<_> = f1
            .iter()
            .filter(|p| p.name.starts_with("arvores_leaves_"))
            .collect();
        assert!(leaves.len() > 50, "folhas: {}", leaves.len());
        let ptrs: HashSet<usize> = leaves
            .iter()
            .map(|p| Arc::as_ptr(&p.mesh) as usize)
            .collect();
        assert!(
            ptrs.len() <= 5,
            "cachos deveriam compartilhar 5 malhas: {}",
            ptrs.len()
        );
        for (pa, pb) in f1.iter().zip(f2.iter()) {
            assert_eq!(pa.name, pb.name);
            assert_eq!(pa.matrix.0, pb.matrix.0);
        }
    }

    #[test]
    fn cidade_collection_usa_arvores_detalhadas_compartilhadas() {
        let params = json!({
            "colunas": 1, "filas": 1, "quarteirao": 70, "rua": 16,
            "andares_min": 2, "andares_max": 3
        });
        let c = cidade_collection(&params, 4);
        let trees = c
            .items
            .iter()
            .find_map(|it| match it {
                crate::mesh::CollectionItem::Instances(s) if s.name == "arvores_cidade" => {
                    Some(s.clone())
                }
                _ => None,
            })
            .expect("lote arvores_cidade");
        assert_eq!(trees.mats.len(), 8);
        assert_eq!(trees.sources.len(), 4);
        let src_tris: Vec<usize> = trees.sources.iter().map(|m| m.ntris()).collect();
        assert!(
            src_tris.iter().all(|&t| t > 300 && t < 5000),
            "{src_tris:?}"
        );
        assert!(trees.sources.iter().all(|m| {
            m.slots.iter().any(|s| s == "st_bark") && m.slots.iter().any(|s| s == "st_leaf")
        }));
        let flat = c.flatten();
        let tree_objs: Vec<_> = flat
            .iter()
            .filter(|p| p.name.starts_with("arvores_cidade_"))
            .collect();
        assert_eq!(tree_objs.len(), 8);
        let src_ptrs: HashSet<usize> = trees
            .sources
            .iter()
            .map(|m| Arc::as_ptr(m) as usize)
            .collect();
        for p in &tree_objs {
            assert!(src_ptrs.contains(&(Arc::as_ptr(&p.mesh) as usize)));
        }
        // Vec<Part> continua funcionando com as árvores detalhadas estampadas em `ruas`
        let parts = cidade(&params, 4);
        assert_eq!(parts[0].name, "ruas");
        let rmat: HashSet<&str> = parts[0].mesh.slots.iter().map(String::as_str).collect();
        assert!(
            rmat.contains("st_bark") && rmat.contains("st_leaf"),
            "{rmat:?}"
        );
        assert!(!rmat.contains("kit_leaf"), "{rmat:?}");
        // determinismo por seed
        let c2 = cidade_collection(&params, 4);
        let f2 = c2.flatten();
        assert_eq!(flat.len(), f2.len());
        for (a, b) in flat.iter().zip(f2.iter()) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.matrix.0, b.matrix.0);
        }
        let c3 = cidade_collection(&params, 5);
        let mats3 = c3
            .items
            .iter()
            .find_map(|it| match it {
                crate::mesh::CollectionItem::Instances(s) if s.name == "arvores_cidade" => {
                    Some(s.mats.clone())
                }
                _ => None,
            })
            .unwrap();
        assert_ne!(trees.mats, mats3);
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

    fn check_const_mats(parts: &[Part], label: &str) {
        let mut seen = 0usize;
        for p in parts {
            assert!(
                !p.mesh.faces.is_empty(),
                "{label}: malha vazia em {}",
                p.name
            );
            assert!(
                p.mesh.slots.iter().any(|s| s.starts_with("__const:")),
                "{label}: sem __const em {}",
                p.name
            );
            for s in &p.mesh.slots {
                let c = crate::io::parse_const(s)
                    .unwrap_or_else(|| panic!("{label}: material inválido {s:?} em {}", p.name));
                assert!(
                    c.iter().all(|v| (0.0..=1.0).contains(v)),
                    "{label}: cor fora de 0..1 em {s}"
                );
                seen += 1;
            }
        }
        assert!(seen > 0);
    }

    fn parts_equal(a: &[Part], b: &[Part]) {
        assert_eq!(a.len(), b.len());
        for (pa, pb) in a.iter().zip(b.iter()) {
            assert_eq!(pa.name, pb.name);
            assert_eq!(
                pa.mesh.verts, pb.mesh.verts,
                "vértices diferentes em {}",
                pa.name
            );
            assert_eq!(
                pa.mesh.slots, pb.mesh.slots,
                "slots diferentes em {}",
                pa.name
            );
            assert_eq!(pa.mesh.faces.len(), pb.mesh.faces.len());
            for (fa, fb) in pa.mesh.faces.iter().zip(pb.mesh.faces.iter()) {
                assert_eq!(fa.v, fb.v);
                assert_eq!(fa.mat, fb.mat);
                assert_eq!(fa.uv, fb.uv);
                assert_eq!(fa.smooth, fb.smooth);
            }
        }
    }

    const PPL_MATS: [&str; 21] = [
        "ppl_skin",
        "ppl_red",
        "ppl_leather",
        "ppl_hair",
        "ppl_knit",
        "ppl_acc",
        "ppl_black",
        "ppl_shoe",
        "ppl_sole",
        "ppl_sole_white",
        "ppl_nylon",
        "ppl_outer",
        "ppl_inner",
        "ppl_bottom",
        "ppl_metal",
        "ppl_white",
        "ppl_kraft",
        "ppl_screen",
        "ppl_rubber",
        "ppl_dog",
        "ppl_dog_dark",
    ];

    fn mesh_mats(m: &Mesh) -> HashSet<String> {
        m.slots.iter().cloned().collect()
    }

    #[test]
    fn pessoas_modelos_todas_variantes_poses_e_acessorios() {
        let casts = cast_table();
        assert_eq!(casts.len(), 16);
        assert_eq!(PPL_NW, 20);
        assert_eq!(PPL_NI, 3);
        assert_eq!(PPL_PER, PPL_NW + 2 * PPL_NI);
        assert_eq!(SITTERS, [0, 2, 3, 5, 9, 10]);
        let mut count = 0usize;
        let mut min_tris = usize::MAX;
        for v in 0..casts.len() {
            for (pose_, n) in [("walk", PPL_NW), ("idle", PPL_NI), ("alt", PPL_NI)] {
                for i in 0..n {
                    let m = person(v, pose_, i, &casts);
                    assert!(!m.faces.is_empty(), "v{v} {pose_} {i}");
                    assert!(
                        m.slots.iter().all(|s| PPL_MATS.contains(&s.as_str())),
                        "v{v}: {:?}",
                        m.slots
                    );
                    let (lo, hi) = m.bounds();
                    assert!(lo.iter().chain(hi.iter()).all(|x| x.is_finite()));
                    assert!(lo[2] > -1.5 && hi[2] < 4.0, "v{v} {pose_} z {lo:?} {hi:?}");
                    let tris = m.ntris();
                    assert!(tris > 500, "v{v} {pose_} {i}: {tris} tris");
                    min_tris = min_tris.min(tris);
                    count += 1;
                }
            }
        }
        for &v in &SITTERS {
            for i in 0..2 {
                let m = person(v, "sit", i, &casts);
                assert!(!m.faces.is_empty());
                assert!(m.slots.iter().all(|s| PPL_MATS.contains(&s.as_str())));
                count += 1;
            }
        }
        assert_eq!(count, 428);
        // acessórios característicos de cada variante do CAST
        let has = |v: usize, pose_: &'static str, i: usize, mat: &str| {
            mesh_mats(&person(v, pose_, i, &casts)).contains(mat)
        };
        assert!(has(0, "walk", 0, "ppl_leather") && has(0, "walk", 0, "ppl_inner")); // briefcase, tie
        assert!(has(1, "walk", 0, "ppl_knit") && has(1, "walk", 0, "ppl_leather")); // scarf, umbrella
        assert!(has(2, "walk", 0, "ppl_acc")); // backpack
        assert!(has(3, "walk", 0, "ppl_screen") && has(3, "walk", 0, "ppl_black")); // phone, glasses
        assert!(has(4, "walk", 0, "ppl_kraft")); // coffee cup
        assert!(has(5, "walk", 0, "ppl_kraft")); // paper bag
        assert!(has(6, "walk", 0, "ppl_acc") && has(6, "walk", 0, "ppl_metal")); // sling bag
        assert!(has(7, "walk", 0, "ppl_bottom") && has(7, "walk", 0, "ppl_metal")); // skirt, sling
        assert!(has(8, "walk", 0, "ppl_white") && has(8, "walk", 0, "ppl_acc")); // shop bag, hat
        assert!(has(9, "walk", 0, "ppl_kraft")); // coffee
        assert!(has(10, "walk", 0, "ppl_kraft") && has(10, "walk", 0, "ppl_white")); // two bags
        assert!(has(11, "walk", 0, "ppl_leather")); // cane
        assert!(has(12, "walk", 0, "ppl_acc")); // school bag
        assert!(has(13, "walk", 0, "ppl_rubber") && has(13, "walk", 0, "ppl_metal")); // stroller
        assert!(
            has(14, "walk", 0, "ppl_dog")
                && has(14, "walk", 0, "ppl_dog_dark")
                && has(14, "walk", 0, "ppl_red")
        );
        assert!(has(15, "walk", 0, "ppl_rubber") && has(15, "walk", 0, "ppl_knit")); // suitcase, scarf
        assert!(has(3, "sit", 1, "ppl_screen")); // sitter checking the phone
        eprintln!("modelos: {count} malhas, mínimo {min_tris} tris");
    }

    #[test]
    fn pessoas_default_multidao_aves_papel_e_materiais() {
        let a = pessoas(&json!({}), 42);
        let people: Vec<&Part> = a.iter().filter(|p| p.name.starts_with("pessoa_")).collect();
        let birds = a.iter().filter(|p| p.name.starts_with("ave_")).count();
        let paper = a.iter().filter(|p| p.name.starts_with("papel_")).count();
        assert!(
            people.len() > 1000 && people.len() < 1800,
            "pessoas: {}",
            people.len()
        );
        assert_eq!(birds, 30 + 38);
        assert_eq!(paper, 18);
        let mut mats: HashSet<String> = HashSet::new();
        let mut tris = 0usize;
        for p in &a {
            assert!(!p.mesh.faces.is_empty(), "{}", p.name);
            tris += p.mesh.ntris();
            for s in &p.mesh.slots {
                assert!(!s.starts_with("__const:"), "{}: {s}", p.name);
                mats.insert(s.clone());
            }
            let (lo, hi) = p.mesh.bounds();
            assert!(
                lo.iter().chain(hi.iter()).all(|v| v.is_finite()),
                "{}",
                p.name
            );
            if p.name.starts_with("pessoa_") {
                assert!(
                    lo[0] > -75.0 && hi[0] < 25.0,
                    "{}: {:?} {:?}",
                    p.name,
                    lo,
                    hi
                );
                assert!(
                    lo[1] > -105.0 && hi[1] < 220.0,
                    "{}: {:?} {:?}",
                    p.name,
                    lo,
                    hi
                );
                assert!(lo[2] > -0.4 && hi[2] < 4.5, "{}: {:?} {:?}", p.name, lo, hi);
            }
        }
        for m in PPL_MATS {
            assert!(mats.contains(m), "material ppl ausente: {m}");
        }
        for m in [
            "bird_white",
            "bird_grey",
            "bird_dark",
            "bird_beak",
            "litter_paper",
            "litter_news",
            "litter_bag",
            "litter_leaf",
        ] {
            assert!(mats.contains(m), "material ausente: {m}");
        }
        assert!(tris > 4_000_000, "poucos triângulos: {tris}");
        eprintln!(
            "pessoas default: {} partes, {tris} tris, {} materiais",
            a.len(),
            mats.len()
        );
    }

    #[test]
    fn pessoas_multidao_estatisticas_do_snapshot() {
        let snaps = crowd_snaps("42", 0.5, 120);
        assert!(
            snaps.len() > 500 && snaps.len() < 1200,
            "snapshot: {}",
            snaps.len()
        );
        let mut poses: HashMap<&str, usize> = HashMap::new();
        let mut variants: HashSet<usize> = HashSet::new();
        let mut sitters: HashSet<usize> = HashSet::new();
        for s in &snaps {
            let (v, pose_, i) = mesh_pose_index(s.idx);
            assert!(v < 16, "variante {v}");
            assert!(s.pos.iter().all(|x| x.is_finite()));
            assert!(s.yaw.is_finite());
            assert!(s.pos[0] > -75.0 && s.pos[0] < 25.0);
            assert!(s.pos[1] > -105.0 && s.pos[1] < 220.0);
            assert!(s.pos[2] > -0.4 && s.pos[2] < 3.0);
            assert!(s.scl.iter().all(|x| (0.8..1.3).contains(x)), "{:?}", s.scl);
            if pose_ == "sit" {
                assert!(SITTERS.contains(&v), "sentado fora de SITTERS: v{v}");
                assert!(s.idx >= 16 * PPL_PER && s.idx < 16 * PPL_PER + 12);
                assert!(i < 2);
                sitters.insert(v);
            } else {
                assert!(s.idx < 16 * PPL_PER);
                let r = s.idx % PPL_PER;
                match pose_ {
                    "walk" => assert_eq!(r, i),
                    "idle" => assert_eq!(r, PPL_NW + i),
                    "alt" => assert_eq!(r, PPL_NW + PPL_NI + i),
                    _ => unreachable!(),
                }
                variants.insert(v);
            }
            *poses.entry(pose_).or_default() += 1;
        }
        assert!(poses.get("walk").copied().unwrap_or(0) > 200);
        assert!(poses.get("idle").copied().unwrap_or(0) > 50);
        assert!(poses.get("alt").copied().unwrap_or(0) > 50);
        assert!(poses.get("sit").copied().unwrap_or(0) > 5);
        assert_eq!(sitters, SITTERS.into_iter().collect::<HashSet<_>>());
        assert_eq!(variants.len(), 16, "variantes vistas: {variants:?}");
        eprintln!("snapshot: {} pessoas, poses {:?}", snaps.len(), poses);
    }

    #[test]
    fn pessoas_determinismo_parametros_area_e_aves_papel() {
        let p = json!({"quantidade": 12, "n": 0.1, "aves": 0, "papel": 0});
        let a = pessoas(&p, 42);
        assert_eq!(a.len(), 12);
        assert!(a.iter().all(|x| x.name.starts_with("pessoa_")));
        let b = pessoas(&p, 42);
        parts_equal(&a, &b);
        let c = pessoas(&p, 43);
        assert_ne!(total_tris(&a), total_tris(&c));
        // texto e zero
        let z = pessoas(
            &json!({"quantidade": "0", "n": "0.1", "aves": 0, "papel": 0}),
            1,
        );
        assert!(z.is_empty());
        // recorte por área em coordenadas do plano
        let crop = pessoas(
            &json!({"area_x": 24.0, "area_y": 24.0, "centro_x": -18.0, "centro_y": 0.0, "n": 0.1, "aves": 0, "papel": 0}),
            7,
        );
        assert!(!crop.is_empty());
        for p in &crop {
            let (lo, hi) = p.mesh.bounds();
            assert!(
                lo[0] >= -32.0 && hi[0] <= -4.0,
                "{}: {:?} {:?}",
                p.name,
                lo,
                hi
            );
            assert!(
                lo[1] >= -14.0 && hi[1] <= 14.0,
                "{}: {:?} {:?}",
                p.name,
                lo,
                hi
            );
        }
        let birds = pessoas(&json!({"quantidade": 3, "n": 0.05, "papel": 0}), 7);
        assert_eq!(
            birds.iter().filter(|x| x.name.starts_with("ave_")).count(),
            68
        );
        assert_eq!(
            birds
                .iter()
                .filter(|x| x.name.starts_with("pessoa_"))
                .count(),
            3
        );
        let paper = pessoas(&json!({"quantidade": 3, "n": 0.05, "aves": 0}), 7);
        assert_eq!(
            paper
                .iter()
                .filter(|x| x.name.starts_with("papel_"))
                .count(),
            18
        );
    }

    #[test]
    fn veiculos_padrao_deterministico_bounds_e_materiais() {
        let a = veiculos(&json!({}), 9);
        assert_eq!(a.len(), 12);
        check_const_mats(&a, "veiculos");
        let mut total = 0usize;
        let mut types_seen = HashSet::new();
        for p in &a {
            assert!(p.name.starts_with("veiculo_"));
            assert!(p.mesh.ntris() > 50, "{}: {} tris", p.name, p.mesh.ntris());
            total += p.mesh.ntris();
            let (lo, hi) = p.mesh.bounds();
            assert!(
                lo[0] >= -30.001 && hi[0] <= 30.001,
                "{}: x {:?} {:?}",
                p.name,
                lo,
                hi
            );
            assert!(
                lo[1] >= -3.2001 && hi[1] <= 3.2001,
                "{}: y {:?} {:?}",
                p.name,
                lo,
                hi
            );
            assert!(
                lo[2] >= -1e-3 && hi[2] <= 3.0,
                "{}: z {:?} {:?}",
                p.name,
                lo,
                hi
            );
            assert!(hi[2] > 0.8, "{}: altura suspeita {}", p.name, hi[2]);
            assert!(lo.iter().chain(hi.iter()).all(|v| v.is_finite()));
            let (dx, dy, dz) = (hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
            types_seen.insert((dx > 1.0, dy > 1.0, dz > 0.8));
        }
        assert!(total > 12 * 300, "poucos triângulos: {total}");
        println!("veiculos padrão: {} partes, {total} triângulos", a.len());

        let b = veiculos(&json!({}), 9);
        parts_equal(&a, &b);
        let c = veiculos(&json!({}), 10);
        assert_ne!(total_tris(&a), total_tris(&c));
    }

    #[test]
    fn veiculos_faixas_espacamento_e_limites() {
        // 12 em 2 faixas => 6 por faixa, alternando o sentido; sem sobreposição em X na mesma faixa
        let parts = veiculos(
            &json!({"quantidade": 12, "comprimento": 60.0, "faixas": 2, "largura_faixa": 3.2}),
            5,
        );
        assert_eq!(parts.len(), 12);
        let lanes = [&parts[..6], &parts[6..]];
        for (li, lane) in lanes.iter().enumerate() {
            let mut prev_hi = f32::NEG_INFINITY;
            for p in lane.iter() {
                let (lo, hi) = p.mesh.bounds();
                if li == 0 {
                    assert!(
                        lo[1] >= -3.2001 && hi[1] <= 0.0001,
                        "faixa 0: y {:?} {:?}",
                        lo,
                        hi
                    );
                } else {
                    assert!(
                        lo[1] >= -0.0001 && hi[1] <= 3.2001,
                        "faixa 1: y {:?} {:?}",
                        lo,
                        hi
                    );
                }
                assert!(lo[0] >= -30.001 && hi[0] <= 30.001);
                assert!(
                    lo[0] >= prev_hi - 1e-3,
                    "sobreposição em X na faixa {li}: {} < {}",
                    lo[0],
                    prev_hi
                );
                assert!(
                    (hi[2] - lo[2]) > 0.9,
                    "veículo achatado demais: {:?}",
                    hi[2] - lo[2]
                );
                prev_hi = hi[0];
            }
        }
        // extremos: 0 vira 1, 5000 vira 80; faixas 100 vira 6; comprimento 1000 vira 300
        assert_eq!(veiculos(&json!({"quantidade": 0}), 1).len(), 1);
        let max = veiculos(&json!({"quantidade": 5000}), 2);
        assert_eq!(max.len(), 80);
        check_const_mats(&max[..3], "veiculos max");
        let many_lanes = veiculos(
            &json!({"quantidade": 1000, "faixas": 100, "largura_faixa": 100.0, "comprimento": 1000.0}),
            3,
        );
        assert_eq!(many_lanes.len(), 80);
        let (mut lx, mut hx, mut ly, mut hy) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in &many_lanes {
            let (lo, hi) = p.mesh.bounds();
            lx = lx.min(lo[0]);
            hx = hx.max(hi[0]);
            ly = ly.min(lo[1]);
            hy = hy.max(hi[1]);
        }
        assert!(
            lx >= -150.001 && hx <= 150.001,
            "comprimento máximo: {lx}..{hx}"
        );
        // 6 faixas × largura 5 => meia-largura 15
        assert!(ly >= -15.001 && hy <= 15.001, "largura máxima: {ly}..{hy}");
        // densidade extrema: 80 carros em 4 m e 2 faixas continuam sem sobreposição em X
        let dense = veiculos(
            &json!({"quantidade": 80, "comprimento": 4.0, "faixas": 2, "largura_faixa": 2.0}),
            4,
        );
        assert_eq!(dense.len(), 80);
        for lane in [&dense[..40], &dense[40..]] {
            let mut prev_hi = f32::NEG_INFINITY;
            for p in lane.iter() {
                let (lo, hi) = p.mesh.bounds();
                assert!(
                    lo[0] >= prev_hi - 1e-3,
                    "sobreposição densa: {} < {}",
                    lo[0],
                    prev_hi
                );
                assert!(lo[0] >= -2.001 && hi[0] <= 2.001);
                assert!(lo.iter().chain(hi.iter()).all(|v| v.is_finite()));
                prev_hi = hi[0];
            }
        }
    }

    #[test]
    fn cena_com_cidade_pessoas_e_veiculos_constroi_sem_erros() {
        use crate::project::{Project, SceneEntry, SceneSpec};
        let entry = |name: &str, gen: &str, seed: i64, params: Value| SceneEntry {
            name: name.into(),
            generator: Some(gen.into()),
            model: None,
            seed,
            location: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            params,
        };
        let mut proj = Project::default();
        proj.scene = SceneSpec {
            objects: vec![
                entry(
                    "cidade",
                    "cidade",
                    3,
                    json!({"colunas": 1, "filas": 1, "quarteirao": 40, "andares_min": 2, "andares_max": 3, "rua": 12}),
                ),
                entry(
                    "pessoas",
                    "pessoas",
                    5,
                    json!({"quantidade": 12, "n": 0.1, "aves": 0, "papel": 0}),
                ),
                entry(
                    "veiculos",
                    "veiculos",
                    6,
                    json!({"quantidade": 4, "comprimento": 40, "faixas": 2}),
                ),
            ],
        };
        let sc = crate::scene::build(&proj, std::path::Path::new("."), &|_, _| {});
        assert!(sc.errors.is_empty(), "{:?}", sc.errors);
        let names: Vec<&str> = sc.objects.iter().map(|o| o.name.as_str()).collect();
        assert!(names.contains(&"ruas"), "{names:?}");
        assert!(names.contains(&"quarteirao_0_0"), "{names:?}");
        assert!(
            names.contains(&"pessoa_0") && names.contains(&"pessoa_11"),
            "{names:?}"
        );
        assert!(
            names.contains(&"veiculo_0") && names.contains(&"veiculo_3"),
            "{names:?}"
        );
        // O port fiel de vehicles.py rende 4 partes por veículo (corpo + 2 rodas dianteiras + traseira/axle).
        // A cidade 1×1 agora vem como Collection: ruas + quarteirão + 8 árvores de rua (InstanceSet).
        assert!(
            names.iter().any(|n| n.starts_with("arvores_cidade_")),
            "{names:?}"
        );
        assert_eq!(sc.objects.len(), 2 + 8 + 12 + 4 * 4);
        let (lo, hi) = sc.bounds();
        assert!(
            lo.iter()
                .chain(hi.iter())
                .all(|v| v.is_finite() && v.abs() < 500.0),
            "{lo:?} {hi:?}"
        );
        assert!(sc.ntris() > 10_000);
    }
}
