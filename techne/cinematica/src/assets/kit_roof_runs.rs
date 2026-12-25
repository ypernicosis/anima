//! Runs de telhado e lixo (parte do port fiel de `source/assets/kit_roof.py`): `duct_run`,
//! `pipe_run`, `cable_run`, `railing`, `ladder`, `truss`, `steel_grid`, `trestle`,
//! `parapet_cap` e `debris` (com a biblioteca compartilhada de lixo).

use super::kr_core::*;
use crate::math::*;
use crate::mesh::{instances, place, Builder, Collection, Mat4, Mesh, Placed};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

static N_COUNTER: AtomicUsize = AtomicUsize::new(0);

fn next_n() -> usize {
    N_COUNTER.fetch_add(1, Ordering::SeqCst) + 1
}

fn emit(mb: &mut Builder, coll: &mut Collection, name: &str) -> Placed {
    let nm = format!("KR_{}_{}", name, next_n());
    mb.obj(&nm, coll, None)
}

fn emit_matrix(
    mb: &mut Builder,
    coll: &mut Collection,
    name: &str,
    matrix: Option<Mat4>,
) -> Placed {
    let nm = format!("KR_{}_{}", name, next_n());
    mb.obj(&nm, coll, matrix)
}

fn frm(p: V3, d: V3, s: V3) -> Mat4 {
    let x = s;
    let y = cross(d, s);
    Mat4([
        x[0], y[0], d[0], p[0], x[1], y[1], d[1], p[1], x[2], y[2], d[2], p[2], 0.0, 0.0, 0.0, 1.0,
    ])
}

// ================================================================ runs

pub fn duct_run(
    coll: &mut Collection,
    pts: &[V3],
    w: f32,
    h: f32,
    seed: i64,
    floor: Option<f32>,
    mat: &str,
) {
    let mut mb = Builder::new(&format!("duct{seed}"));
    let mut rr = Rng::from_str(&format!("duct{seed}"));
    let p = pts.to_vec();
    let ls = legs(&p);
    if ls.is_empty() || p.len() < 2 {
        let _ = emit(&mut mb, coll, "duct");
        return;
    }
    let mut s_vec: Vec<V3> = Vec::new();
    let sides_p = sides(&p);
    s_vec.push(sides_p[0]);
    for pair in ls.windows(2) {
        let (_, _, d0, _) = pair[0];
        let (_, _, d1, _) = pair[1];
        let ax = cross(d0, d1);
        let c = dot(d0, d1);
        let s_last = *s_vec.last().unwrap();
        if c > -0.99 {
            let t1 = cross(ax, s_last);
            let t2 = cross(ax, cross(ax, s_last));
            let next = add(add(s_last, t1), mul(t2, 1.0 / (1.0 + c)));
            s_vec.push(next);
        } else {
            s_vec.push(s_last);
        }
    }
    let mut cut: Vec<f32> = Vec::with_capacity(p.len());
    for k in 0..p.len() {
        if k > 0 && k < p.len() - 1 {
            let flat = dot(s_vec[k - 1], ls[k].2).abs() > 0.5;
            let c = (if flat { w } else { h }) * 0.5 + 0.16;
            let c = c.min(ls[k - 1].3 * 0.45).min(ls[k].3 * 0.45);
            cut.push(c);
        } else {
            cut.push(0.0);
        }
    }

    let flange = |mb: &mut Builder, m: Mat4, t: f32, e: f32, z: f32| {
        for (lo, hi) in [
            ((-w / 2.0 - e, h / 2.0), (w / 2.0 + e, h / 2.0 + e)),
            ((-w / 2.0 - e, -h / 2.0 - e), (w / 2.0 + e, -h / 2.0)),
            ((-w / 2.0 - e, -h / 2.0), (-w / 2.0, h / 2.0)),
            ((w / 2.0, -h / 2.0), (w / 2.0 + e, h / 2.0)),
        ] {
            mb.boxm(
                [lo.0, lo.1, z - t],
                [hi.0, hi.1, z + t],
                mat,
                0.0,
                Some(m),
                None,
                "",
            );
        }
    };

    for (k, &(a, _b, d, l)) in ls.iter().enumerate() {
        let p0 = add(a, mul(d, cut[k]));
        let l2 = l - cut[k] - cut[k + 1];
        if l2 <= 0.0 {
            continue;
        }
        let n = (py_round(l2 / 1.2) as i32).max(1) as usize;
        let q = l2 / n as f32;
        for i in 0..n {
            let m = frm(add(p0, mul(d, q * i as f32)), d, s_vec[k]);
            let j = rr.uniform(-0.003, 0.003);
            mb.boxm(
                [-w / 2.0 + j, -h / 2.0 + j, 0.0],
                [w / 2.0 - j, h / 2.0 - j, q],
                mat,
                0.0,
                Some(m),
                None,
                "zZ",
            );
            for sgn in [-1.0f32, 1.0] {
                mb.boxm(
                    [-w / 2.0 + 0.02, sgn * h / 2.0 - 0.006, q * 0.5 - 0.012],
                    [w / 2.0 - 0.02, sgn * h / 2.0 + 0.006, q * 0.5 + 0.012],
                    mat,
                    0.0,
                    Some(m),
                    None,
                    "",
                );
                mb.boxm(
                    [sgn * w / 2.0 - 0.006, -h / 2.0 + 0.02, q * 0.5 - 0.012],
                    [sgn * w / 2.0 + 0.006, h / 2.0 - 0.02, q * 0.5 + 0.012],
                    mat,
                    0.0,
                    Some(m),
                    None,
                    "",
                );
            }
            flange(&mut mb, m, 0.02, 0.035, 0.0);
            if rr.random() < 0.16 && q > 0.7 {
                let up_face = m.0[9] > 0.0;
                let (y0, y1) = if up_face {
                    (h / 2.0, h / 2.0 + 0.012)
                } else {
                    (-h / 2.0 - 0.012, -h / 2.0)
                };
                mb.boxm(
                    [-w * 0.28, y0, q * 0.2],
                    [w * 0.28, y1, q * 0.75],
                    "metal_galv_dirty",
                    0.0,
                    Some(m),
                    None,
                    "",
                );
            }
        }
        flange(
            &mut mb,
            frm(add(p0, mul(d, l2)), d, s_vec[k]),
            0.02,
            0.035,
            0.0,
        );
        if let Some(fl) = floor {
            if d[2].abs() < 0.3 {
                let lat = unit(cross(d, [0.0, 0.0, 1.0]));
                let (hw, hh) = if s_vec[k][2].abs() < 0.5 {
                    (w / 2.0, h / 2.0)
                } else {
                    (h / 2.0, w / 2.0)
                };
                for t in arange_f32(0.6, l2, 2.4) {
                    let c = add(p0, mul(d, t));
                    let zb = c[2] - hh;
                    if zb - fl < 0.05 {
                        continue;
                    }
                    for s in [-1.0f32, 1.0] {
                        let e = add(c, mul(lat, s * (hw + 0.06)));
                        mb.angle(
                            [e[0], e[1], fl],
                            [e[0], e[1], zb + hh],
                            0.05,
                            "metal_galv_dirty",
                            0.006,
                            d,
                            None,
                        );
                        let cm = if rr.random() < 0.5 {
                            "rubber_black"
                        } else {
                            "concrete_dirty"
                        };
                        mb.cbox(
                            [e[0], e[1], fl + 0.03],
                            [0.3, 0.3, 0.06],
                            cm,
                            0.01,
                            0.0,
                            None,
                            "",
                        );
                    }
                    let u = add(c, mul(lat, -(hw + 0.12)));
                    let v = add(c, mul(lat, hw + 0.12));
                    mb.beam(
                        [u[0], u[1], zb - 0.025],
                        [v[0], v[1], zb - 0.025],
                        0.05,
                        0.05,
                        "metal_galv_dirty",
                        [0.0, 0.0, 1.0],
                        0.0,
                        None,
                    );
                }
            }
        }
    }
    for k in 1..p.len().saturating_sub(1) {
        let d0 = ls[k - 1].2;
        let d1 = ls[k].2;
        let a = sub(p[k], mul(d0, cut[k]));
        let b = add(p[k], mul(d1, cut[k]));
        let ns = 7usize;
        let ts = linspace_f32(0.0, 1.0, ns);
        let corners = [
            [-w / 2.0, -h / 2.0, 0.0],
            [w / 2.0, -h / 2.0, 0.0],
            [w / 2.0, h / 2.0, 0.0],
            [-w / 2.0, h / 2.0, 0.0],
        ];
        let mut verts: Vec<V3> = Vec::with_capacity(ns * 4);
        for &t in &ts {
            let c = add(
                add(
                    mul(a, (1.0 - t) * (1.0 - t)),
                    mul(p[k], 2.0 * t * (1.0 - t)),
                ),
                mul(b, t * t),
            );
            let d = unit(add(mul(sub(p[k], a), 1.0 - t), mul(sub(b, p[k]), t)));
            let s0 = unit(add(mul(s_vec[k - 1], 1.0 - t), mul(s_vec[k], t)));
            let s = unit(sub(s0, mul(d, dot(s0, d))));
            let m = frm(c, d, s);
            for corner in corners {
                verts.push(m.point(corner));
            }
        }
        let mut faces: Vec<Vec<u32>> = Vec::new();
        let mut uvs: Vec<Vec<[f32; 2]>> = Vec::new();
        let arc = len(sub(b, a)) / (ns - 1) as f32;
        let per = [0.0f32, w, w + h, 2.0 * w + h, 2.0 * w + 2.0 * h];
        for i in 0..(ns - 1) {
            for j in 0..4 {
                let base = (i * 4 + j) as u32;
                let j1 = (j + 1) % 4;
                faces.push(vec![
                    base,
                    (i * 4 + j1) as u32,
                    ((i + 1) * 4 + j1) as u32,
                    ((i + 1) * 4 + j) as u32,
                ]);
                let p0 = per[j];
                let p1 = per[j + 1];
                let v0 = i as f32 * arc;
                let v1 = (i + 1) as f32 * arc;
                uvs.push(vec![[p0, v0], [p1, v0], [p1, v1], [p0, v1]]);
            }
        }
        mb.add(verts, faces, mat, Some(uvs), None, false);
    }
    for k in 0..2 {
        let (pt, dvec) = if k == 0 {
            (p[0], neg(ls[0].2))
        } else {
            (*p.last().unwrap(), ls.last().unwrap().2)
        };
        let m = if k == 0 {
            frm(pt, neg(dvec), s_vec[0])
        } else {
            frm(pt, dvec, *s_vec.last().unwrap())
        };
        let s = if k == 0 { -1.0f32 } else { 1.0 };
        let corners = [
            [-w / 2.0, -h / 2.0, 0.0],
            [w / 2.0, -h / 2.0, 0.0],
            [w / 2.0, h / 2.0, 0.0],
            [-w / 2.0, h / 2.0, 0.0],
        ];
        let mut c: Vec<V3> = corners
            .iter()
            .map(|q| m.point([q[0], q[1], s * -0.04]))
            .collect();
        if k == 0 {
            c.reverse();
        }
        mb.quad(c[0], c[1], c[2], c[3], DARK, None, None);
    }
    emit(&mut mb, coll, "duct");
}

pub fn duct_run_default(coll: &mut Collection, pts: &[V3], w: f32, h: f32, seed: i64) {
    duct_run(coll, pts, w, h, seed, None, GALV);
}

#[allow(clippy::too_many_arguments)]
pub fn pipe_run(
    coll: &mut Collection,
    pts: &[V3],
    r: f32,
    n: usize,
    seed: i64,
    gap: Option<f32>,
    floor: Option<f32>,
    mat: &str,
    valves: bool,
    insul: bool,
) {
    let mut mb = Builder::new(&format!("pipe{seed}"));
    let mut rr = Rng::from_str(&format!("pipe{seed}"));
    let p = pts.to_vec();
    let g = gap.unwrap_or(r * 3.4);
    for k in 0..n {
        let q = if k == 0 {
            r
        } else {
            let c = [1.0f32, 0.8, 0.62][rr.choice(3)];
            r * c
        };
        let off = (k as f32 - (n as f32 - 1.0) / 2.0) * g;
        let qpoly = offset_polyline(&p, off, q - r);
        let ins = if insul { rr.random() < 0.8 } else { false };
        let seg = if r > 0.05 { 14 } else { 10 };
        let mat_pipe = if ins { "kit_insul" } else { mat };
        pipe(&mut mb, &qpoly, q, mat_pipe, seg, 2.6, None, ins);
        let legs_q = legs(&qpoly);
        if let Some(lmax) = legs_q.iter().max_by(|a, b| a.3.partial_cmp(&b.3).unwrap()) {
            let (a2, _b2, d2, l2) = *lmax;
            let do_valve = if valves && l2 > 1.6 {
                if k == 0 {
                    true
                } else {
                    rr.random() < 0.5
                }
            } else {
                false
            };
            if do_valve {
                let t = rr.uniform(0.25, 0.75);
                let c = add(a2, mul(d2, l2 * t));
                let up = if d2[2].abs() < 0.8 {
                    [0.0, 0.0, 1.0]
                } else {
                    sides(&qpoly)[0]
                };
                let wheel = ["paint_red", "paint_blue", "metal_rust"][rr.choice(3)];
                valve(&mut mb, c, d2, q, "metal_dark", wheel, up);
            }
        }
        for e in [0i32, -1] {
            let d = if e == 0 {
                unit(sub(qpoly[1], qpoly[0]))
            } else {
                unit(sub(qpoly[qpoly.len() - 1], qpoly[qpoly.len() - 2]))
            };
            let pp = if e == 0 {
                qpoly[0]
            } else {
                *qpoly.last().unwrap()
            };
            flange(
                &mut mb,
                pp,
                d,
                q * 0.9,
                mat,
                (0.012f32).max(q * 0.12),
                14,
                6,
            );
        }
    }
    if let Some(fl) = floor {
        let s_all = sides(&p);
        let legs_p = legs(&p);
        for (k, &(a, _b, d, l)) in legs_p.iter().enumerate() {
            if d[2].abs() > 0.3 {
                continue;
            }
            let w_ = (n as f32 - 1.0) * g / 2.0 + r * 1.6 + 0.08;
            let t_end = (0.5f32).min(l * 0.3);
            for t in arange_f32(t_end, l, 1.8) {
                let c = add(a, mul(d, t));
                let zb = c[2] - r;
                let z = fl;
                let sk = s_all[k.min(s_all.len() - 1)];
                let u = sub(c, mul(sk, w_));
                let v = add(c, mul(sk, w_));
                if zb - z > 0.32 {
                    for e in [u, v] {
                        mb.beam(
                            [e[0], e[1], z],
                            [e[0], e[1], zb],
                            0.045,
                            0.045,
                            "metal_galv_dirty",
                            [0.0, 1.0, 0.0],
                            0.0,
                            None,
                        );
                        mb.cbox(
                            [e[0], e[1], z + 0.015],
                            [0.2, 0.2, 0.03],
                            "rubber_black",
                            0.0,
                            0.0,
                            None,
                            "",
                        );
                    }
                    mb.beam(
                        [u[0], u[1], zb - 0.025],
                        [v[0], v[1], zb - 0.025],
                        0.05,
                        0.05,
                        "metal_galv_dirty",
                        [0.0, 0.0, 1.0],
                        0.0,
                        None,
                    );
                } else if zb - z > 0.02 {
                    let cm = if rr.choice(2) == 0 {
                        "kit_board"
                    } else {
                        "rubber_black"
                    };
                    mb.beam(
                        [u[0], u[1], (z + zb) / 2.0],
                        [v[0], v[1], (z + zb) / 2.0],
                        0.14,
                        (0.02f32).max(zb - z),
                        cm,
                        [0.0, 0.0, 1.0],
                        0.008,
                        None,
                    );
                }
                for i in 0..n {
                    let e = add(c, mul(sk, (i as f32 - (n as f32 - 1.0) / 2.0) * g));
                    torus(
                        &mut mb,
                        [0.0, 0.0, 0.0],
                        r * 1.02,
                        0.008,
                        "metal_dark",
                        12,
                        4,
                        Some(facing(e, d)),
                    );
                }
            }
        }
    }
    emit(&mut mb, coll, "pipes");
}

pub fn pipe_run_default(coll: &mut Collection, pts: &[V3], r: f32, n: usize, seed: i64) {
    pipe_run(coll, pts, r, n, seed, None, None, GALV, true, false);
}

#[allow(clippy::too_many_arguments)]
pub fn cable_run(
    coll: &mut Collection,
    pts: &[V3],
    r: f32,
    n: usize,
    seed: i64,
    tray: bool,
    spread: f32,
) {
    let mut mb = Builder::new(&format!("cab{seed}"));
    let mut rr = Rng::from_str(&format!("cab{seed}"));
    let p = pts.to_vec();
    let mut dvec: Vec<V3> = Vec::new();
    for &(a, b, _d, l) in &legs(&p) {
        let m = ((l / 0.7) as i32).max(1) as usize;
        for i in 0..m {
            dvec.push(add(a, mul(sub(b, a), i as f32 / m as f32)));
        }
    }
    if let Some(&last) = p.last() {
        dvec.push(last);
    }
    let lift = if tray { 0.09 } else { 0.0 };
    for k in 0..n {
        let q = r * [0.7f32, 1.0, 1.3][rr.choice(3)];
        let o = (k as f32 - (n as f32 - 1.0) / 2.0) * spread / (n.saturating_sub(1).max(1)) as f32
            * if tray { 0.8 } else { 1.0 };
        let mut qpoly = offset_polyline(&dvec, o, lift + q);
        if !tray {
            let svec = sides(&dvec);
            let mut w: Vec<f32> = Vec::with_capacity(dvec.len());
            let mut acc = 0.0f32;
            for _ in 0..dvec.len() {
                acc += rr.normal(0.045);
                w.push(acc);
            }
            let w_last = *w.last().unwrap_or(&0.0);
            for (i, wi) in w.iter_mut().enumerate() {
                let lin = if dvec.len() > 1 {
                    w_last * i as f32 / (dvec.len() - 1) as f32
                } else {
                    w_last
                };
                *wi -= lin;
            }
            let mut u: Vec<f32> = Vec::with_capacity(dvec.len());
            for _ in 0..dvec.len() {
                u.push(rr.uniform(0.0, 0.012));
            }
            for i in 0..dvec.len() {
                let si = svec[i.min(svec.len().saturating_sub(1))];
                for c in 0..3 {
                    qpoly[i][c] += si[c] * w[i];
                }
                qpoly[i][2] += u[i];
            }
        }
        let mt = ["rubber_black", "rubber_black", "metal_dark", "metal_grey"][rr.choice(4)];
        mb.tube(&qpoly, q, mt, 6, Some(0.2), true, None);
    }
    let svec_p = sides(&p);
    for (k, &(a, b, d, l)) in legs(&p).iter().enumerate() {
        let sk = svec_p[k.min(svec_p.len().saturating_sub(1))];
        if tray {
            for s in [-1.0f32, 1.0] {
                let up = if d[2].abs() < 0.9 {
                    [0.0, 0.0, 1.0]
                } else {
                    sk
                };
                mb.beam(
                    add(add(a, mul(sk, s * spread * 0.6)), [0.0, 0.0, 0.1]),
                    add(add(b, mul(sk, s * spread * 0.6)), [0.0, 0.0, 0.1]),
                    0.012,
                    0.08,
                    GALV,
                    up,
                    0.0,
                    None,
                );
            }
            for t in arange_f32(0.15, l, 0.3) {
                let c = add(add(a, mul(d, t)), [0.0, 0.0, 0.075]);
                let up = if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { d };
                mb.beam(
                    sub(c, mul(sk, spread * 0.6)),
                    add(c, mul(sk, spread * 0.6)),
                    0.03,
                    0.015,
                    GALV,
                    up,
                    0.0,
                    None,
                );
            }
        }
        if d[2].abs() < 0.3 {
            let step = if tray { 1.6 } else { 2.2 };
            for t in arange_f32(0.4, l, step) {
                let c = add(a, mul(d, t));
                let cm = if tray { "rubber_black" } else { "kit_board" };
                mb.cbox(
                    [c[0], c[1], c[2] + 0.03],
                    [0.14, spread * 1.5, 0.06],
                    cm,
                    0.006,
                    d[1].atan2(d[0]).to_degrees(),
                    None,
                    "",
                );
            }
        }
    }
    emit(&mut mb, coll, "cables");
}

pub fn cable_run_default(coll: &mut Collection, pts: &[V3], r: f32, n: usize, seed: i64) {
    cable_run(coll, pts, r, n, seed, false, 0.25);
}

#[allow(clippy::too_many_arguments)]
pub fn railing(
    coll: &mut Collection,
    pts: &[V3],
    h: f32,
    seed: i64,
    closed: bool,
    bars: f32,
    dp: f32,
    toe: bool,
    mat: &str,
    r: f32,
) {
    let mut mb = Builder::new(&format!("rail{seed}"));
    let mut o = RailOpt::new(mat);
    o.h = h;
    o.r = r;
    o.dp = dp;
    o.mid = 1;
    o.toe = toe;
    o.closed = closed;
    o.bars = bars;
    o.foot = true;
    rail(&mut mb, pts, &o);
    emit(&mut mb, coll, "railing");
}

pub fn railing_default(coll: &mut Collection, pts: &[V3], h: f32, seed: i64) {
    railing(coll, pts, h, seed, false, 0.0, 1.5, true, GALV, 0.024);
}

#[allow(clippy::too_many_arguments)]
pub fn ladder(
    coll: &mut Collection,
    p0: V3,
    p1: V3,
    cage: bool,
    out: V3,
    seed: i64,
    mat: &str,
    ext: f32,
) {
    let mut mb = Builder::new(&format!("lad{seed}"));
    let mut o = LadderOpt::new(mat);
    o.cage = cage;
    o.ext = ext;
    ladder_fixed(&mut mb, p0, p1, out, &o);
    emit(&mut mb, coll, "ladder");
}

pub fn ladder_default(coll: &mut Collection, p0: V3, p1: V3, seed: i64) {
    ladder(coll, p0, p1, false, [0.0, -1.0, 0.0], seed, GALV, 0.9);
}

// ================================================================ treliças e estruturas

pub fn truss_into(mb: &mut Builder, p0: V3, p1: V3, h: f32, mat: &str, w: f32) {
    let l = len(sub(p1, p0)).max(1e-9);
    let d = mul(sub(p1, p0), 1.0 / l);
    let dn = [0.0, 0.0, -h];
    let s = unit(cross(d, [0.0, 0.0, 1.0]));
    let mut n = ((py_round(l / (h * 1.05)) as i32).max(2)) as usize;
    n += n % 2;
    let t: Vec<V3> = (0..=n)
        .map(|k| add(p0, mul(d, l * k as f32 / n as f32)))
        .collect();
    for e in [-1.0f32, 1.0] {
        let o = mul(s, e * 0.014);
        mb.angle(add(p0, o), add(p1, o), w * 0.7, mat, 0.014, mul(s, e), None);
        mb.angle(
            add(add(p0, dn), o),
            add(add(p1, dn), o),
            w * 0.7,
            mat,
            0.014,
            mul(s, e),
            None,
        );
    }
    for (k, &pp) in t.iter().enumerate() {
        mb.angle(
            add(pp, mul(s, 0.02)),
            add(add(pp, dn), mul(s, 0.02)),
            w * 0.5,
            mat,
            0.01,
            s,
            None,
        );
        for q in [pp, add(pp, dn)] {
            let origin = sub(sub(q, mul(d, 0.17)), [0.0, 0.0, 0.15]);
            let (f, _, _) = face(origin, mul(d, 0.34), [0.0, 0.0, 0.30]);
            mb.boxm(
                [0.0, 0.0, -0.007],
                [0.34, 0.30, 0.007],
                mat,
                0.0,
                Some(f),
                None,
                "",
            );
            let mut pts = Vec::new();
            for x in [0.06f32, 0.28] {
                for y in [0.06f32, 0.24] {
                    pts.push(f.point([x, y, 0.007]));
                }
            }
            bolts(mb, &pts, m_col(f, 2), 0.017, mat);
        }
        if k < n {
            let (a, b) = if (k as f32) < n as f32 / 2.0 {
                (t[k], add(t[k + 1], dn))
            } else {
                (add(pp, dn), t[k + 1])
            };
            mb.angle(
                sub(a, mul(s, 0.02)),
                sub(b, mul(s, 0.02)),
                w * 0.5,
                mat,
                0.01,
                s,
                None,
            );
        }
    }
}

pub fn truss(coll: &mut Collection, p0: V3, p1: V3, h: f32, seed: i64, mat: &str, w: f32) {
    let mut mb = Builder::new(&format!("truss{seed}"));
    truss_into(&mut mb, p0, p1, h, mat, w);
    emit(&mut mb, coll, "truss");
}

pub fn truss_default(coll: &mut Collection, p0: V3, p1: V3, h: f32, seed: i64) {
    truss(coll, p0, p1, h, seed, "metal_rust", 0.16);
}

#[derive(Clone, Debug)]
pub struct SteelGridOpt {
    pub beam: f32,
    pub joists: usize,
    pub brace: bool,
    pub missing: f32,
    pub plates: f32,
    pub mat: String,
    pub joist_mat: Option<String>,
    pub foot: bool,
}
impl Default for SteelGridOpt {
    fn default() -> Self {
        SteelGridOpt {
            beam: 0.32,
            joists: 2,
            brace: true,
            missing: 0.0,
            plates: 0.15,
            mat: "metal_rust".to_string(),
            joist_mat: None,
            foot: true,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn steel_grid(
    coll: &mut Collection,
    origin: V3,
    nx: usize,
    ny: usize,
    dx: f32,
    dy: f32,
    h: f32,
    seed: i64,
    opt: &SteelGridOpt,
) {
    let mut mb = Builder::new(&format!("grid{seed}"));
    let mut rr = Rng::from_str(&format!("grid{seed}"));
    let o = tmat(origin[0], origin[1], origin[2]);
    let zb = h - opt.beam / 2.0;
    let mut b2 = Builder::new(&format!("g{seed}"));
    let mat = opt.mat.as_str();
    let joist_mat = opt.joist_mat.as_deref().unwrap_or(mat);
    for i in 0..=nx {
        for j in 0..=ny {
            let x = i as f32 * dx;
            let y = j as f32 * dy;
            let z0 = if opt.foot {
                foot(&mut b2, [x, y, 0.0], mat, 0.5, 0.16)
            } else {
                0.0
            };
            b2.ibeam(
                [x, y, z0],
                [x, y, h - opt.beam],
                opt.beam * 0.75,
                opt.beam * 0.75,
                mat,
                0.022,
                [0.0, 1.0, 0.0],
                None,
            );
            b2.boxm(
                [
                    x - opt.beam * 0.55,
                    y - opt.beam * 0.55,
                    h - opt.beam - 0.025,
                ],
                [x + opt.beam * 0.55, y + opt.beam * 0.55, h - opt.beam],
                mat,
                0.0,
                None,
                None,
                "",
            );
            let mut pts = Vec::new();
            for a in [-1.0f32, 1.0] {
                for b in [-1.0f32, 1.0] {
                    pts.push([x + a * opt.beam * 0.4, y + b * opt.beam * 0.4, h]);
                }
            }
            bolts(&mut b2, &pts, [0.0, 0.0, 1.0], 0.02, mat);
        }
    }
    for j in 0..=ny {
        b2.ibeam(
            [-0.25, j as f32 * dy, zb],
            [nx as f32 * dx + 0.25, j as f32 * dy, zb],
            opt.beam * 0.62,
            opt.beam,
            mat,
            0.024,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    for i in 0..=nx {
        for j in 0..ny {
            b2.ibeam(
                [i as f32 * dx, j as f32 * dy + 0.02, zb],
                [i as f32 * dx, (j + 1) as f32 * dy - 0.02, zb],
                opt.beam * 0.6,
                opt.beam * 0.98,
                mat,
                0.022,
                [0.0, 0.0, 1.0],
                None,
            );
        }
    }
    for i in 0..nx {
        for j in 0..ny {
            for k in 0..opt.joists {
                if rr.random() < opt.missing {
                    continue;
                }
                let x = (i as f32 + (k as f32 + 1.0) / (opt.joists as f32 + 1.0)) * dx;
                b2.ibeam(
                    [x, j as f32 * dy + 0.03, h - opt.beam * 0.36],
                    [x, (j + 1) as f32 * dy - 0.03, h - opt.beam * 0.36],
                    opt.beam * 0.42,
                    opt.beam * 0.62,
                    joist_mat,
                    0.016,
                    [0.0, 0.0, 1.0],
                    None,
                );
                for (e, s) in [
                    (j as f32 * dy + 0.03, 1.0f32),
                    ((j + 1) as f32 * dy - 0.03, -1.0f32),
                ] {
                    b2.boxm(
                        [x - 0.05, e, h - opt.beam * 0.6],
                        [x + 0.05, e + s * 0.1, h - opt.beam * 0.12],
                        mat,
                        0.0,
                        None,
                        None,
                        "",
                    );
                }
            }
            if opt.brace && rr.random() < 0.55 {
                let z = h - opt.beam - 0.05;
                b2.angle(
                    [i as f32 * dx + 0.1, j as f32 * dy + 0.1, z],
                    [(i + 1) as f32 * dx - 0.1, (j + 1) as f32 * dy - 0.1, z],
                    0.08,
                    mat,
                    0.01,
                    [0.0, 0.0, 1.0],
                    None,
                );
                b2.angle(
                    [(i + 1) as f32 * dx - 0.1, j as f32 * dy + 0.1, z - 0.02],
                    [i as f32 * dx + 0.1, (j + 1) as f32 * dy - 0.1, z - 0.02],
                    0.08,
                    mat,
                    0.01,
                    [0.0, 0.0, 1.0],
                    None,
                );
            }
            if rr.random() < opt.plates {
                let a = i as f32 * dx + rr.uniform(0.1, 0.5);
                let c = j as f32 * dy + rr.uniform(0.1, 0.6);
                let gx = (dx * 0.6).min(1.6);
                let gy = (dy * 0.4).min(1.0);
                let mut sub = Builder::new("gb");
                sub.boxm(
                    [0.0, 0.0, 0.01],
                    [0.008, gy, 0.045],
                    mat,
                    0.0,
                    None,
                    None,
                    "",
                );
                let ms: Vec<Mat4> = arange_f32(0.0, gx, 0.05)
                    .into_iter()
                    .map(|u| tmat(a + u, c, h))
                    .collect();
                copies(&mut b2, &sub, &ms);
                for v in [0.0, gy / 2.0, gy] {
                    b2.boxm(
                        [a, c + v - 0.006, h + 0.01],
                        [a + gx, c + v + 0.006, h + 0.05],
                        mat,
                        0.0,
                        None,
                        None,
                        "",
                    );
                }
            }
        }
    }
    if opt.brace && h > 1.6 {
        let top = h - opt.beam - 0.06;
        for i in 0..nx {
            for (j, s) in [(0usize, -1.0f32), (ny, 1.0f32)] {
                if rr.random() < 0.7 {
                    let y = j as f32 * dy + s * opt.beam * 0.42;
                    let a0 = [i as f32 * dx + 0.1, y, 0.45];
                    let b0 = [(i + 1) as f32 * dx - 0.1, y, 0.45];
                    let (a, b) = if s < 0.0 { (a0, b0) } else { (b0, a0) };
                    let b_up = [b[0], b[1], top];
                    let a_up = [a[0], a[1], top];
                    xbrace(&mut b2, a, b, b_up, a_up, 0.085, mat, false, true, None);
                }
            }
        }
        for j in 0..ny {
            for (i, s) in [(0usize, -1.0f32), (nx, 1.0f32)] {
                if rr.random() < 0.7 {
                    let x = i as f32 * dx + s * opt.beam * 0.42;
                    let a0 = [x, j as f32 * dy + 0.1, 0.45];
                    let b0 = [x, (j + 1) as f32 * dy - 0.1, 0.45];
                    let (a, b) = if s < 0.0 { (b0, a0) } else { (a0, b0) };
                    let b_up = [b[0], b[1], top];
                    let a_up = [a[0], a[1], top];
                    xbrace(&mut b2, a, b, b_up, a_up, 0.085, mat, false, true, None);
                }
            }
        }
    }
    copies(&mut mb, &b2, &[o]);
    // reposiciona o rnd de 1 em cada 7 blocos: (rd + rng(k).random()) % 1
    for (k, blk) in mb.blocks.iter_mut().enumerate() {
        if k % 7 == 0 {
            let extra = Rng::from_str(&k.to_string()).random();
            if let Some(meta) = blk.meta.as_mut() {
                for fm in meta.iter_mut() {
                    fm.rnd = frac(fm.rnd + extra);
                }
            } else {
                blk.rnd = frac(blk.rnd + extra);
            }
        }
    }
    emit(&mut mb, coll, "steelgrid");
}

#[derive(Clone, Debug)]
pub struct TrestleOpt {
    pub tiers: Option<usize>,
    pub mat: String,
    pub cs: f32,
    pub bays: Option<(usize, usize)>,
}
impl Default for TrestleOpt {
    fn default() -> Self {
        TrestleOpt {
            tiers: None,
            mat: "metal_rust".to_string(),
            cs: 0.34,
            bays: None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn trestle(
    coll: &mut Collection,
    w: f32,
    d: f32,
    h: f32,
    seed: i64,
    matrix: Option<Mat4>,
    opt: &TrestleOpt,
) {
    let mut mb = Builder::new(&format!("tres{seed}"));
    let mut rr = Rng::from_str(&format!("tres{seed}"));
    let mat = opt.mat.as_str();
    let tiers = opt
        .tiers
        .unwrap_or((py_round(h / 3.0) as i32).max(1) as usize);
    let (nx, ny) = opt.bays.unwrap_or((
        (py_round(w / 3.2) as i32).max(1) as usize,
        (py_round(d / 3.2) as i32).max(1) as usize,
    ));
    let cs = opt.cs;
    let xv = linspace_f32(-w / 2.0 + cs / 2.0, w / 2.0 - cs / 2.0, nx + 1);
    let yv = linspace_f32(-d / 2.0 + cs / 2.0, d / 2.0 - cs / 2.0, ny + 1);
    let zv = linspace_f32(0.1, h - 0.3, tiers + 1);
    let mut on: Vec<(f32, f32)> = Vec::new();
    for (i, &x) in xv.iter().enumerate() {
        for (j, &y) in yv.iter().enumerate() {
            if i == 0 || i == nx || j == 0 || j == ny {
                on.push((x, y));
            }
        }
    }
    let q = cs / 2.0;
    for &(x, y) in &on {
        foot(&mut mb, [x, y, 0.0], mat, cs * 1.5, 0.1);
        for sx in [-1.0f32, 1.0] {
            for sy in [-1.0f32, 1.0] {
                for b in [[-sx * 0.09, -sy * 0.012], [-sx * 0.012, -sy * 0.09]] {
                    mb.boxm(
                        [x + sx * q, y + sy * q, 0.1],
                        [x + sx * q + b[0], y + sy * q + b[1], h - 0.3],
                        mat,
                        0.0,
                        None,
                        None,
                        "",
                    );
                }
            }
        }
        let nz = ((h - 0.4) / (cs * 0.95)) as i32;
        if nz > 0 {
            let zz = linspace_f32(0.2, h - 0.4, nz as usize + 1);
            for k in 0..nz as usize {
                let e = if k % 2 == 1 { 1.0f32 } else { -1.0 };
                for s in [-1.0f32, 1.0] {
                    mb.beam(
                        [x - q * e, y + s * q, zz[k]],
                        [x + q * e, y + s * q, zz[k + 1]],
                        0.05,
                        0.008,
                        mat,
                        [0.0, s, 0.0],
                        0.0,
                        None,
                    );
                    mb.beam(
                        [x + s * q, y - q * e, zz[k]],
                        [x + s * q, y + q * e, zz[k + 1]],
                        0.05,
                        0.008,
                        mat,
                        [s, 0.0, 0.0],
                        0.0,
                        None,
                    );
                }
            }
        }
        for &z in &zv[1..zv.len().saturating_sub(1)] {
            mb.boxm(
                [x - q - 0.02, y - q - 0.02, z - 0.12],
                [x + q + 0.02, y + q + 0.02, z + 0.12],
                mat,
                0.0,
                None,
                None,
                "",
            );
        }
        mb.boxm(
            [x - q - 0.05, y - q - 0.05, h - 0.32],
            [x + q + 0.05, y + q + 0.05, h - 0.28],
            mat,
            0.0,
            None,
            None,
            "",
        );
    }
    let wall = |mb: &mut Builder, rr: &mut Rng, a_in: V3, b_in: V3, n: V3| {
        let x = unit(sub(b_in, a_in));
        let a = add(a_in, mul(x, q));
        let b = sub(b_in, mul(x, q));
        for pair in zv.windows(2) {
            let (z0, z1) = (pair[0], pair[1]);
            let u0 = [0.0, 0.0, z0 + 0.06];
            let u1 = [0.0, 0.0, z1 - 0.06];
            for o in [-q * 0.95, q * 0.95] {
                let ao = add(a, mul(n, o));
                let bo = add(b, mul(n, o));
                xbrace(
                    mb,
                    add(ao, u0),
                    add(bo, u0),
                    add(bo, u1),
                    add(ao, u1),
                    0.07,
                    mat,
                    false,
                    true,
                    Some(n),
                );
                mb.angle(
                    add(ao, [0.0, 0.0, z1]),
                    add(bo, [0.0, 0.0, z1]),
                    0.085,
                    mat,
                    0.01,
                    n,
                    None,
                );
                if rr.random() < 0.5 {
                    let m = add(mul(add(a, b), 0.5), mul(n, o));
                    mb.angle(
                        add(m, [0.0, 0.0, (z0 + z1) / 2.0]),
                        add(m, [0.0, 0.0, z1]),
                        0.05,
                        mat,
                        0.008,
                        n,
                        None,
                    );
                }
            }
            let l = len(sub(b, a));
            let k = ((l / 0.45) as i32).max(2) as usize;
            for i in 0..k {
                let a2 = add(a, mul(x, l * i as f32 / k as f32));
                let b2 = add(a, mul(x, l * (i + 1) as f32 / k as f32));
                let e = if i % 2 == 1 { 1.0f32 } else { -1.0 };
                mb.beam(
                    add(add(a2, mul(n, q * 0.95 * e)), [0.0, 0.0, z1 + 0.01]),
                    add(sub(b2, mul(n, q * 0.95 * e)), [0.0, 0.0, z1 + 0.01]),
                    0.045,
                    0.008,
                    mat,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
    };
    for (j, n) in [(0usize, -1.0f32), (ny, 1.0f32)] {
        for i in 0..nx {
            let a = [xv[i], yv[j], 0.0];
            let b = [xv[i + 1], yv[j], 0.0];
            if n < 0.0 {
                wall(&mut mb, &mut rr, a, b, [0.0, n, 0.0]);
            } else {
                wall(&mut mb, &mut rr, b, a, [0.0, n, 0.0]);
            }
        }
    }
    for (i, n) in [(0usize, -1.0f32), (nx, 1.0f32)] {
        for j in 0..ny {
            let a = [xv[i], yv[j], 0.0];
            let b = [xv[i], yv[j + 1], 0.0];
            if n < 0.0 {
                wall(&mut mb, &mut rr, b, a, [n, 0.0, 0.0]);
            } else {
                wall(&mut mb, &mut rr, a, b, [n, 0.0, 0.0]);
            }
        }
    }
    for &z in &zv[1..] {
        for j in 0..ny {
            mb.angle(
                [xv[0], yv[j], z],
                [xv[nx], yv[j + 1], z],
                0.07,
                mat,
                0.01,
                [0.0, 0.0, 1.0],
                None,
            );
            mb.angle(
                [xv[nx], yv[j], z - 0.02],
                [xv[0], yv[j + 1], z - 0.02],
                0.07,
                mat,
                0.01,
                [0.0, 0.0, 1.0],
                None,
            );
        }
    }
    for &y in &yv[1..yv.len().saturating_sub(1)] {
        for pair in zv.windows(2) {
            let (z0, z1) = (pair[0], pair[1]);
            mb.angle(
                [xv[0] + q, y, z0],
                [xv[nx] - q, y, z1],
                0.07,
                mat,
                0.01,
                [0.0, 0.0, 1.0],
                None,
            );
            mb.angle(
                [xv[nx] - q, y + 0.02, z0],
                [xv[0] + q, y + 0.02, z1],
                0.07,
                mat,
                0.01,
                [0.0, 0.0, 1.0],
                None,
            );
        }
    }
    for x in [xv[0], xv[nx]] {
        mb.ibeam(
            [x, -d / 2.0 - 0.1, h - 0.14],
            [x, d / 2.0 + 0.1, h - 0.14],
            0.22,
            0.28,
            mat,
            0.02,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    for y in linspace_f32(
        -d / 2.0 + q,
        d / 2.0 - q,
        ((d / 1.3) as i32).max(3) as usize,
    ) {
        mb.ibeam(
            [-w / 2.0 - 0.1, y, h - 0.13],
            [w / 2.0 + 0.1, y, h - 0.13],
            0.16,
            0.24,
            mat,
            0.016,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    emit_matrix(&mut mb, coll, "trestle", matrix);
}

#[derive(Clone, Debug)]
pub struct ParapetOpt {
    pub w: f32,
    pub h: f32,
    pub mat_wall: String,
    pub mat_cap: String,
    pub closed: bool,
    pub cap_h: f32,
    pub over: f32,
    pub flashing: bool,
}
impl Default for ParapetOpt {
    fn default() -> Self {
        ParapetOpt {
            w: 0.35,
            h: 0.9,
            mat_wall: "brick_tan".to_string(),
            mat_cap: "limestone".to_string(),
            closed: false,
            cap_h: 0.12,
            over: 0.05,
            flashing: true,
        }
    }
}

pub fn parapet_cap(coll: &mut Collection, pts: &[V3], seed: i64, opt: &ParapetOpt) {
    let mut mb = Builder::new(&format!("par{seed}"));
    let mut rr = Rng::from_str(&format!("par{seed}"));
    let w = opt.w;
    let h = opt.h;
    let mat_wall = opt.mat_wall.as_str();
    let mat_cap = opt.mat_cap.as_str();
    let cap_h = opt.cap_h;
    let over = opt.over;
    let mut p = pts.to_vec();
    if opt.closed && !p.is_empty() {
        let p0 = p[0];
        let p1 = if p.len() > 1 { p[1] } else { p[0] };
        p.push(p0);
        p.push(p1);
    }
    let mut inner = offset_polyline(&p, -w / 2.0, 0.0);
    let mut outer = offset_polyline(&p, w / 2.0, 0.0);
    let mut ic = offset_polyline(&p, -w / 2.0 - over, 0.0);
    let mut oc = offset_polyline(&p, w / 2.0 + over, 0.0);
    let mut fl = offset_polyline(&p, -w / 2.0 - 0.012, 0.0);
    let n = p.len().saturating_sub(if opt.closed { 2 } else { 1 });
    if opt.closed && n < p.len() {
        inner[0] = inner[n];
        outer[0] = outer[n];
        ic[0] = ic[n];
        oc[0] = oc[n];
        fl[0] = fl[n];
    }
    let up = [0.0, 0.0, 1.0];
    let hexa = |mb: &mut Builder,
                a: V3,
                b: V3,
                c: V3,
                d: V3,
                z0: f32,
                z1: f32,
                mat: &str,
                rnd: Option<f32>| {
        let v = vec![
            add(a, mul(up, z0)),
            add(b, mul(up, z0)),
            add(c, mul(up, z0)),
            add(d, mul(up, z0)),
            add(a, mul(up, z1)),
            add(b, mul(up, z1)),
            add(c, mul(up, z1)),
            add(d, mul(up, z1)),
        ];
        let f = vec![
            vec![0, 1, 5, 4],
            vec![1, 2, 6, 5],
            vec![2, 3, 7, 6],
            vec![3, 0, 4, 7],
            vec![4, 5, 6, 7],
            vec![3, 2, 1, 0],
        ];
        mb.add(v, f, mat, None, rnd, false);
    };
    for k in 0..n {
        let l = len(sub(p[k + 1], p[k]));
        if l < 0.02 {
            continue;
        }
        hexa(
            &mut mb,
            outer[k],
            outer[k + 1],
            inner[k + 1],
            inner[k],
            -0.05,
            h,
            mat_wall,
            None,
        );
        let m = ((py_round(l / 1.1) as i32).max(1)) as usize;
        let ts = linspace_f32(0.0, 1.0, m + 1);
        let g = 0.005 / l;
        let lp = |a: &[V3], t: f32| -> V3 { add(a[k], mul(sub(a[k + 1], a[k]), t)) };
        for i in 0..m {
            let a = ts[i] + if i > 0 { g } else { 0.0 };
            let b = ts[i + 1] - if i < m - 1 { g } else { 0.0 };
            let dz = rr.uniform(-0.004, 0.006);
            let rn = rr.random();
            let o = mul(unit(sub(outer[k], inner[k])), rr.uniform(-0.006, 0.006));
            let e = 0.015f32;
            hexa(
                &mut mb,
                add(lp(&oc, a), o),
                add(lp(&oc, b), o),
                add(lp(&ic, b), o),
                add(lp(&ic, a), o),
                h + 0.004,
                h + cap_h - e + dz,
                mat_cap,
                Some(rn),
            );
            let q = e / (w / 2.0 + over);
            let qa = |t: f32| -> (V3, V3) {
                let ocp = lp(&oc, t);
                let icp = lp(&ic, t);
                (
                    add(add(mul(ocp, 1.0 - q / 2.0), mul(icp, q / 2.0)), o),
                    add(add(mul(icp, 1.0 - q / 2.0), mul(ocp, q / 2.0)), o),
                )
            };
            let (oa, ia) = qa(a);
            let (ob, ib) = qa(b);
            let z0 = h + cap_h - e + dz;
            let z1 = h + cap_h + dz;
            let v = vec![
                add(add(lp(&oc, a), o), mul(up, z0)),
                add(add(lp(&oc, b), o), mul(up, z0)),
                add(add(lp(&ic, b), o), mul(up, z0)),
                add(add(lp(&ic, a), o), mul(up, z0)),
                add(oa, mul(up, z1)),
                add(ob, mul(up, z1)),
                add(ib, mul(up, z1)),
                add(ia, mul(up, z1)),
            ];
            let f = vec![
                vec![0, 1, 5, 4],
                vec![1, 2, 6, 5],
                vec![2, 3, 7, 6],
                vec![3, 0, 4, 7],
                vec![4, 5, 6, 7],
            ];
            mb.add(v, f, mat_cap, None, Some(rn), false);
        }
        if opt.flashing {
            let hf = 0.32f32.min(h * 0.6);
            let mf = ((l / 2.2) as i32).max(1) as usize;
            for i in 0..mf {
                let a = i as f32 / mf as f32;
                let b = (i + 1) as f32 / mf as f32;
                let zt = hf + rr.uniform(-0.03, 0.05);
                hexa(
                    &mut mb,
                    lp(&inner, a),
                    lp(&inner, b),
                    lp(&fl, b),
                    lp(&fl, a),
                    -0.01,
                    zt,
                    "roof_tar",
                    None,
                );
                let flb = lp(&fl, b);
                let inb = lp(&inner, b);
                let fla = lp(&fl, a);
                let ina = lp(&inner, a);
                hexa(
                    &mut mb,
                    lp(&inner, a),
                    lp(&inner, b),
                    add(flb, mul(sub(flb, inb), 0.7)),
                    add(fla, mul(sub(fla, ina), 0.7)),
                    hf - 0.05,
                    hf - 0.015,
                    "metal_galv_dirty",
                    None,
                );
            }
            for t in arange_f32(2.5, l - 1.0, 7.5) {
                let c = add(p[k], mul(sub(p[k + 1], p[k]), t / l));
                let d = unit(sub(p[k + 1], p[k]));
                let s = unit(sub(outer[k], inner[k]));
                let (f, _, _) = face(
                    sub(add(c, mul(d, 0.17)), mul(s, w / 2.0 + 0.022)),
                    neg(d),
                    up,
                );
                mb.boxm(
                    [0.0, 0.02, -0.01],
                    [0.34, 0.2, 0.012],
                    DARK,
                    0.0,
                    Some(f),
                    None,
                    "",
                );
                frame_rect(
                    &mut mb,
                    (f.mul(tmat(-0.04, -0.02, 0.0)), 0.42, 0.27),
                    0.04,
                    "metal_galv_dirty",
                    0.02,
                    0.006,
                    0.0,
                );
            }
        }
    }
    emit(&mut mb, coll, "parapet");
}

// ================================================================ biblioteca de lixo

fn litter_build(name: &str, rr: &mut Rng) -> Mesh {
    let mut mb = Builder::new(&format!("lit{name}"));
    match name {
        "gravelA" => gravel(&mut mb, rr, 26, 0.2),
        "gravelB" => gravel(&mut mb, rr, 40, 0.36),
        "leafA" => leaves(&mut mb, rr, 24, 0.2),
        "leafB" => leaves(&mut mb, rr, 40, 0.36),
        "paper" => l_paper(&mut mb, rr),
        "bottle" => l_bottle(&mut mb, rr),
        "can" => l_can(&mut mb),
        "board" => l_board(&mut mb),
        "sheet" => l_sheet(&mut mb),
        "rag" => l_rag(&mut mb, rr),
        "offcut" => l_offcut(&mut mb),
        "wire" => l_wire(&mut mb, rr),
        "brick" => l_brick(&mut mb, rr),
        "pipebit" => l_pipebit(&mut mb),
        "bag" => l_bag(&mut mb, rr),
        "metal" => l_metal(&mut mb),
        "paver" => l_paver(&mut mb),
        _ => {}
    }
    mb.mesh(&format!("KR_lit_{name}"))
}

fn litter_lib() -> &'static Vec<(Arc<Mesh>, f32)> {
    static LIB: OnceLock<Vec<(Arc<Mesh>, f32)>> = OnceLock::new();
    LIB.get_or_init(|| {
        // Atenção: a ordem das chamadas e o rr compartilhado reproduzem `_litter()`.
        let mut rr = Rng::from_str("litter");
        let mut out: Vec<(Arc<Mesh>, f32)> = Vec::new();
        for (name, w) in [
            ("gravelA", 9.0),
            ("gravelB", 7.0),
            ("leafA", 7.0),
            ("leafB", 6.0),
            ("paper", 2.6),
            ("bottle", 1.6),
            ("can", 2.0),
            ("board", 1.6),
            ("sheet", 0.35),
            ("rag", 1.2),
            ("offcut", 0.8),
            ("wire", 1.6),
            ("brick", 1.2),
            ("pipebit", 1.0),
            ("bag", 0.25),
            ("metal", 0.4),
            ("paver", 0.7),
        ] {
            let mesh = litter_build(name, &mut rr);
            out.push((Arc::new(mesh), w));
        }
        out
    })
}

fn gravel(mb: &mut Builder, rr: &mut Rng, n: usize, s: f32) {
    for _ in 0..n {
        let sx = rr.normal(s).clamp(-1.6 * s, 1.6 * s);
        let sy = rr.normal(s).clamp(-1.6 * s, 1.6 * s);
        let q = rr.uniform(0.008, 0.028);
        let mt = ["roof_gravel", "concrete_dirty"][rr.choice(2)];
        blob(
            mb,
            [sx, sy, q * 0.5],
            [q, q * 0.8, q * 0.6],
            mt,
            rr,
            5,
            0.2,
            Some(-q * 0.5),
            None,
        );
    }
}

fn leaves(mb: &mut Builder, rr: &mut Rng, n: usize, s: f32) {
    for _ in 0..n {
        let px = rr.normal(s).clamp(-1.6 * s, 1.6 * s);
        let py = rr.normal(s).clamp(-1.6 * s, 1.6 * s);
        let q = rr.uniform(0.03, 0.065);
        let a = rr.uniform(0.0, 360.0);
        let z = 0.012 + rr.uniform(0.0, 0.02);
        let rx = rr.uniform(-25.0, 25.0);
        let ry = rr.uniform(-20.0, 20.0);
        let m = tmat(px, py, z)
            .mul(rmat(a, 2))
            .mul(rmat(rx, 0))
            .mul(rmat(ry, 1));
        let v = [
            [-q, 0.0, 0.0],
            [-0.2 * q, -0.5 * q, 0.15 * q],
            [q, 0.0, 0.1 * q],
            [-0.1 * q, 0.5 * q, 0.18 * q],
        ];
        let vv: Vec<V3> = v.iter().map(|&p| m.point(p)).collect();
        mb.add(
            vv,
            vec![vec![0, 1, 2], vec![0, 2, 3]],
            "kit_leaf",
            None,
            None,
            false,
        );
    }
}

fn l_bottle(mb: &mut Builder, rr: &mut Rng) {
    let mt = if rr.random() < 0.5 {
        "glass_window"
    } else {
        "metal_green"
    };
    lathe(
        mb,
        &[
            (0.0, -0.11),
            (0.033, -0.11),
            (0.035, 0.04),
            (0.013, 0.09),
            (0.013, 0.12),
            (0.0, 0.12),
        ],
        mt,
        10,
        Some(tmat(0.0, 0.0, 0.035).mul(rmat(90.0, 0))),
    );
}

fn l_can(mb: &mut Builder) {
    lathe(
        mb,
        &[
            (0.0, -0.06),
            (0.03, -0.06),
            (0.033, -0.05),
            (0.033, 0.05),
            (0.028, 0.06),
            (0.0, 0.055),
        ],
        "metal_alu",
        12,
        Some(tmat(0.0, 0.0, 0.033).mul(rmat(90.0, 1))),
    );
}

fn l_board(mb: &mut Builder) {
    mb.boxm(
        [-0.55, -0.06, 0.0],
        [0.55, 0.06, 0.028],
        "kit_board",
        0.003,
        None,
        None,
        "",
    );
    mb.boxm(
        [-0.3, -0.1, 0.028],
        [0.35, 0.02, 0.05],
        "kit_board",
        0.003,
        Some(rmat(27.0, 2)),
        None,
        "",
    );
}

fn l_sheet(mb: &mut Builder) {
    let disp = |u: f32, v: f32| -> V3 {
        [
            0.0,
            0.0,
            0.03 * (u * 5.0 + 1.0).sin() * v + 0.02 * (v * 7.0).sin().powi(2),
        ]
    };
    mb.grid(
        [-0.45, -0.3, 0.01],
        [0.9, 0.0, 0.0],
        [0.0, 0.6, 0.0],
        8,
        6,
        "kit_cardboard",
        Some(&disp),
        false,
        true,
        None,
    );
}

fn l_rag(mb: &mut Builder, rr: &mut Rng) {
    let f: Vec<f32> = (0..6).map(|_| rr.uniform(0.0, 6.0)).collect();
    let f = [f[0], f[1], f[2], f[3], f[4], f[5]];
    let disp = |u: f32, v: f32| -> V3 {
        [
            0.08 * (v * 9.0 + f[0]).sin(),
            0.08 * (u * 8.0 + f[1]).sin(),
            0.035
                + 0.03 * (u * 13.0 + f[2]).sin() * (v * 11.0 + f[3]).sin()
                + 0.012 * (u * 29.0 + v * 17.0).sin(),
        ]
    };
    mb.grid(
        [-0.3, -0.24, 0.0],
        [0.6, 0.0, 0.0],
        [0.0, 0.48, 0.0],
        14,
        12,
        "kit_tarp_grey",
        Some(&disp),
        false,
        true,
        None,
    );
}

fn l_paper(mb: &mut Builder, rr: &mut Rng) {
    for _ in 0..5 {
        let px = rr.uniform(-0.45, 0.45);
        let py = rr.uniform(-0.45, 0.45);
        let s = [0.1f32, 0.15, 0.21][rr.choice(3)];
        let a = rr.uniform(0.0, 360.0);
        let c = rr.uniform(0.02, 0.07);
        let disp = move |u: f32, v: f32| -> V3 {
            [
                0.0,
                0.0,
                c * (u - 0.4) * (u - 0.4) * 2.0 + 0.01 * (v * 5.0).sin(),
            ]
        };
        mb.grid(
            [px, py, 0.008],
            p_at(a, s, 0.0),
            p_at(a + 90.0, s * 0.7, 0.0),
            4,
            3,
            "kit_paper",
            Some(&disp),
            false,
            true,
            None,
        );
    }
}

fn l_offcut(mb: &mut Builder) {
    let ts = linspace_f32(0.0, 11.0, 34);
    let pts: Vec<V3> = ts
        .iter()
        .map(|&t| {
            [
                (0.2 + 0.006 * t) * t.cos(),
                (0.2 - 0.004 * t) * t.sin(),
                0.014 + 0.004 * t + 0.012 * (t * 2.7).sin(),
            ]
        })
        .collect();
    mb.tube(&pts, 0.011, "rubber_black", 5, Some(0.01), true, None);
}

fn l_wire(mb: &mut Builder, rr: &mut Rng) {
    let mut px = Vec::with_capacity(12);
    let mut acc = 0.0f32;
    for _ in 0..12 {
        acc += rr.normal(0.07);
        px.push(acc - 0.7);
    }
    let mut py = Vec::with_capacity(12);
    acc = 0.0;
    for _ in 0..12 {
        acc += rr.normal(0.1);
        py.push(acc);
    }
    let mat = ["rubber_black", "metal_rust"][rr.choice(2)];
    let pts: Vec<V3> = (0..12).map(|i| [px[i], py[i], 0.012]).collect();
    mb.tube(&pts, 0.008, mat, 5, Some(0.08), true, None);
}

fn l_brick(mb: &mut Builder, rr: &mut Rng) {
    for _ in 0..3 {
        let px = rr.normal(0.16);
        let py = rr.normal(0.16);
        let mt = ["brick_red", "brick_tan", "concrete_dirty"][rr.choice(3)];
        let rot = rr.uniform(0.0, 180.0);
        mb.cbox([px, py, 0.034], [0.2, 0.1, 0.066], mt, 0.006, rot, None, "");
    }
}

fn l_pipebit(mb: &mut Builder) {
    mb.cyl(
        [-0.5, 0.0, 0.03],
        [0.5, 0.08, 0.03],
        0.028,
        "metal_rust",
        10,
        None,
        true,
        None,
        true,
    );
    mb.cyl(
        [-0.2, 0.2, 0.02],
        [0.3, 0.12, 0.02],
        0.018,
        "metal_galv_dirty",
        8,
        None,
        true,
        None,
        true,
    );
}

fn l_bag(mb: &mut Builder, rr: &mut Rng) {
    blob(
        mb,
        [0.0, 0.0, 0.07],
        [0.27, 0.2, 0.11],
        "plastic_white",
        rr,
        12,
        0.24,
        Some(-0.07),
        None,
    );
    blob(
        mb,
        [0.22, 0.12, 0.04],
        [0.1, 0.08, 0.05],
        "plastic_white",
        rr,
        8,
        0.3,
        Some(-0.04),
        None,
    );
}

fn l_metal(mb: &mut Builder) {
    mb.boxm(
        [-0.4, -0.14, 0.0],
        [0.4, 0.14, 0.012],
        "metal_galv_dirty",
        0.0,
        Some(rmat(4.0, 1).mul(tmat(0.0, 0.0, 0.03))),
        None,
        "",
    );
}

fn l_paver(mb: &mut Builder) {
    mb.cbox(
        [0.0, 0.0, 0.025],
        [0.45, 0.45, 0.05],
        "concrete_dirty",
        0.008,
        0.0,
        None,
        "",
    );
}

fn decal_arc(name: &str) -> Arc<Mesh> {
    static STAIN: OnceLock<Arc<Mesh>> = OnceLock::new();
    static PUDDLE: OnceLock<Arc<Mesh>> = OnceLock::new();
    if name == "kit_stain" {
        STAIN
            .get_or_init(|| Arc::new(decal_mesh("kit_stain")))
            .clone()
    } else {
        PUDDLE
            .get_or_init(|| Arc::new(decal_mesh("kit_puddle")))
            .clone()
    }
}

/// `_in_poly(p, poly)`: teste ponto-dentro-de-polígono do numpy (mesmo critério de borda).
pub fn in_poly(p: &[[f32; 2]], poly: &[[f32; 2]]) -> Vec<bool> {
    let mut ins = vec![false; p.len()];
    let n = poly.len();
    for i in 0..n {
        let (x0, y0) = (poly[i][0], poly[i][1]);
        let (x1, y1) = (poly[(i + 1) % n][0], poly[(i + 1) % n][1]);
        let denom = if (y1 - y0).abs() < 1e-12 {
            1e-9
        } else {
            y1 - y0
        };
        for (k, pt) in p.iter().enumerate() {
            let (x, y) = (pt[0], pt[1]);
            let c = (y0 > y) != (y1 > y);
            if c && x < (x1 - x0) * (y - y0) / denom + x0 {
                ins[k] = !ins[k];
            }
        }
    }
    ins
}

fn edge_dist(p: &[[f32; 2]], poly: &[[f32; 2]]) -> Vec<f32> {
    let mut d = vec![1e9f32; p.len()];
    let n = poly.len();
    if n == 0 {
        return d;
    }
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let den = (dx * dx + dy * dy).max(1e-9);
        for (k, pt) in p.iter().enumerate() {
            let t = (((pt[0] - a[0]) * dx + (pt[1] - a[1]) * dy) / den).clamp(0.0, 1.0);
            let ex = pt[0] - (a[0] + t * dx);
            let ey = pt[1] - (a[1] + t * dy);
            let dist = (ex * ex + ey * ey).sqrt();
            if dist < d[k] {
                d[k] = dist;
            }
        }
    }
    d
}

fn scatter(
    rr: &mut Rng,
    n: usize,
    margin: f32,
    poly: &[[f32; 2]],
    lo: [f32; 2],
    hi: [f32; 2],
    avoid: &[[f32; 4]],
) -> Vec<[f32; 2]> {
    let mut out: Vec<[f32; 2]> = Vec::new();
    while n > 0 && out.len() < n {
        let m = (64usize).max(n * 3);
        let mut c: Vec<[f32; 2]> = Vec::with_capacity(m);
        for _ in 0..m {
            let x = rr.uniform(lo[0], hi[0]);
            let y = rr.uniform(lo[1], hi[1]);
            c.push([x, y]);
        }
        let inside = in_poly(&c, poly);
        let mut c2: Vec<[f32; 2]> = c
            .into_iter()
            .zip(inside)
            .filter(|(_, ok)| *ok)
            .map(|(pt, _)| pt)
            .collect();
        for a in avoid {
            let (x0, y0, x1, y1) = (a[0], a[1], a[2], a[3]);
            c2.retain(|q| {
                !(q[0] > x0 - margin
                    && q[0] < x1 + margin
                    && q[1] > y0 - margin
                    && q[1] < y1 + margin)
            });
        }
        if c2.is_empty() {
            return c2;
        }
        out.extend(c2);
    }
    out.truncate(n);
    out
}

fn choice_weighted(rr: &mut Rng, cdf: &[f32], count: usize) -> Vec<usize> {
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let u = rr.random();
        let mut idx = cdf.len().saturating_sub(1);
        for (i, &c) in cdf.iter().enumerate() {
            if u < c {
                idx = i;
                break;
            }
        }
        out.push(idx);
    }
    out
}

pub fn debris(
    coll: &mut Collection,
    poly: &[[f32; 2]],
    z: f32,
    density: f32,
    seed: i64,
    puddles: f32,
    avoid: &[[f32; 4]],
) -> Vec<Placed> {
    let mut rr = Rng::from_str(&format!("debris{seed}"));
    let q = poly.to_vec();
    if q.is_empty() {
        return Vec::new();
    }
    let mut lo = [f32::INFINITY; 2];
    let mut hi = [f32::NEG_INFINITY; 2];
    for p in &q {
        for c in 0..2 {
            lo[c] = lo[c].min(p[c]);
            hi[c] = hi[c].max(p[c]);
        }
    }
    let mut area2 = 0.0f32;
    for i in 0..q.len() {
        let j = (i + 1) % q.len();
        area2 += q[i][0] * q[j][1] - q[j][0] * q[i][1];
    }
    let area = area2.abs() / 2.0;
    let lib = litter_lib();
    let n = (area * density) as i64 as usize;
    let mut p = scatter(&mut rr, n * 3, 0.0, &q, lo, hi, avoid);
    let mut out: Vec<Placed> = Vec::new();
    if !p.is_empty() {
        let ed0 = edge_dist(&p, &q);
        let rand_keep: Vec<f32> = (0..p.len()).map(|_| rr.random()).collect();
        let keep: Vec<bool> = (0..p.len())
            .map(|i| rand_keep[i] < 0.16 + 0.84 * (-ed0[i] / 0.7).exp())
            .collect();
        let mut idx: Vec<usize> = Vec::new();
        for (i, &k) in keep.iter().enumerate() {
            if k {
                idx.push(i);
            }
        }
        for (i, &k) in keep.iter().enumerate() {
            if !k {
                idx.push(i);
            }
        }
        idx.truncate(n);
        let p_new: Vec<[f32; 2]> = idx.iter().map(|&i| p[i]).collect();
        p = p_new;
        let wt: Vec<f32> = lib.iter().map(|(_, w)| *w).collect();
        let total_w: f32 = wt.iter().sum();
        let mut cdf: Vec<f32> = Vec::with_capacity(wt.len());
        let mut acc = 0.0f32;
        for w in &wt {
            acc += *w / total_w;
            cdf.push(acc);
        }
        if let Some(last) = cdf.last_mut() {
            *last = 1.0;
        }
        let mut which = choice_weighted(&mut rr, &cdf, p.len());
        let rad: Vec<f32> = lib
            .iter()
            .map(|(m, _)| {
                m.verts
                    .iter()
                    .map(|v| (v[0] * v[0] + v[1] * v[1]).sqrt())
                    .fold(0.0f32, f32::max)
            })
            .collect();
        let mut ed = edge_dist(&p, &q);
        for _ in 0..6 {
            let bad_idx: Vec<usize> = (0..p.len())
                .filter(|&i| rad[which[i]] * 0.75 > ed[i])
                .collect();
            if !bad_idx.is_empty() {
                let repl = choice_weighted(&mut rr, &cdf, bad_idx.len());
                for (b, r) in bad_idx.into_iter().zip(repl) {
                    which[b] = r;
                }
            }
        }
        let ok: Vec<bool> = (0..p.len()).map(|i| rad[which[i]] * 0.5 <= ed[i]).collect();
        let p2: Vec<[f32; 2]> = p
            .iter()
            .zip(ok.iter())
            .filter(|(_, o)| **o)
            .map(|(pt, _)| *pt)
            .collect();
        let which2: Vec<usize> = which
            .iter()
            .zip(ok.iter())
            .filter(|(_, o)| **o)
            .map(|(w, _)| *w)
            .collect();
        let ed2: Vec<f32> = ed
            .iter()
            .zip(ok.iter())
            .filter(|(_, o)| **o)
            .map(|(e, _)| *e)
            .collect();
        p = p2;
        which = which2;
        ed = ed2;
        let mut mats: Vec<Mat4> = Vec::with_capacity(p.len());
        for i in 0..p.len() {
            let ang = rr.uniform(0.0, 360.0);
            let sc = rr.uniform(0.75, 1.3).min(ed[i] / rad[which[i]].max(1e-9));
            mats.push(
                tmat(p[i][0], p[i][1], z)
                    .mul(rmat(ang, 2))
                    .mul(smat(sc, sc, sc)),
            );
        }
        if !mats.is_empty() {
            let sources: Vec<Arc<Mesh>> = lib.iter().map(|(m, _)| m.clone()).collect();
            let nm = format!("KR_debris_{}", next_n());
            let _ = instances(&nm, &sources, &mats, coll, Some(&which));
        }
    }
    for (k, (nm, dens, a, b)) in [
        ("kit_stain", 0.07f32, 0.5f32, 2.6f32),
        ("kit_puddle", puddles, 0.7, 2.4),
    ]
    .into_iter()
    .enumerate()
    {
        let cnt = py_round(area * dens).max(0.0) as usize;
        let c = scatter(&mut rr, cnt, 0.1, &q, lo, hi, avoid);
        let ed = if c.is_empty() {
            Vec::new()
        } else {
            edge_dist(&c, &q)
        };
        for (i, &[x, y]) in c.iter().enumerate() {
            let u = rr.uniform(a, b);
            let s = u.min(2.0 * ed[i] - 0.05);
            if s < 0.3 {
                continue;
            }
            let sc_y = rr.uniform(0.55, 1.0);
            let m = tmat(x, y, z + 0.005 + 0.0011 * (i % 7) as f32 + 0.009 * k as f32).mul(smat(
                s,
                s * sc_y,
                1.0,
            ));
            let arc = decal_arc(nm);
            out.push(place(&arc, m, coll, Some(nm)));
        }
    }
    out
}
