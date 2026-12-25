//! Port fiel de `examples/village/assets/church.py`: a igreja da vila (nave de estuque sob neve
//! funda, torre quadrada com aberturas de sino e relógio, spire de ardósia alto com neve do lado
//! do tempo) e o adro murado com lápides.

#![allow(clippy::too_many_arguments)]

use std::f32::consts::PI;

use crate::math::*;
use crate::mesh::{collection, Builder, Collection, Part};

use super::houses;
use super::util::{arange, linspace, ss};
use super::valley::{self, fb, Seed, CHURCH};

fn arch(b: &mut Builder, m: Mat4, w: f32, h: f32, _d: f32, seg: usize, mat: &str, frame: &str) {
    let aa = linspace(0.0, PI, seg);
    let mut p: Vec<[f32; 2]> = vec![[-w / 2.0, 0.0], [w / 2.0, 0.0]];
    for a in &aa {
        p.push([a.cos() * w / 2.0, h - w / 2.0 + a.sin() * w / 2.0]);
    }
    let k = b.rng.random();
    let verts: Vec<V3> = p.iter().map(|&q| m.point([q[0], -0.03, q[1]])).collect();
    let uv = vec![p
        .iter()
        .map(|&q| [q[0] / w + 0.5, q[1] / h])
        .collect::<Vec<[f32; 2]>>()];
    let face: Vec<u32> = (0..p.len() as u32).collect();
    b.add(verts, vec![face], mat, Some(uv), Some(k), false);
    let n = p.len();
    let c = [0.0f32, h * 0.45];
    let o = |z: [f32; 2], s: f32| -> [f32; 2] {
        let dx = z[0] - c[0];
        let dy = z[1] - c[1];
        let l = (dx * dx + dy * dy).sqrt().max(0.1);
        let f = 1.0 + s / l;
        [c[0] + dx * f, c[1] + dy * f]
    };
    for i in 0..n {
        let pp = p[i];
        let qq = p[(i + 1) % n];
        let q4 = [pp, qq, o(qq, 0.20), o(pp, 0.20)];
        let pts = [
            m.point([q4[0][0], -0.14, q4[0][1]]),
            m.point([q4[1][0], -0.14, q4[1][1]]),
            m.point([q4[2][0], -0.14, q4[2][1]]),
            m.point([q4[3][0], -0.14, q4[3][1]]),
        ];
        houses::slab(b, pts, mul(m.dir([0.0, 1.0, 0.0]), 0.16), frame, Some(k));
    }
    if mat == "win" {
        let xs = linspace(-w / 2.0, w / 2.0, 4);
        for &x in &xs[1..3] {
            b.boxm(
                [x - 0.025, -0.07, 0.0],
                [x + 0.025, -0.02, h - w * 0.2],
                "iron",
                0.0,
                Some(m),
                None,
                "",
            );
        }
        for z in arange(0.5, h - w * 0.3, 0.55) {
            b.boxm(
                [-w / 2.0, -0.07, z],
                [w / 2.0, -0.02, z + 0.035],
                "iron",
                0.0,
                Some(m),
                None,
                "",
            );
        }
    }
}

pub fn build_collection() -> Collection {
    let mut c = collection("church");
    let (x, y, _lh, yaw) = CHURCH;
    let mut z = f32::INFINITY;
    for a in [-8.0f32, 0.0, 8.0] {
        for q in [-8.0f32, 0.0, 8.0] {
            z = z.min(valley::h(x + a, y + q));
        }
    }
    let w0 = Mat4::t(x, y, z).mul(Mat4::r(yaw, 2));
    let mut b = Builder::new("church");
    let mut r = rng("church");
    let (l, w, h, p) = (19.0f32, 9.6f32, 8.2f32, 52.0f32.to_radians());
    let zr = h + w / 2.0 * p.tan();
    b.boxm(
        [-l / 2.0, -w / 2.0, -4.0],
        [l / 2.0, w / 2.0, h],
        "plaster_white",
        0.05,
        None,
        None,
        "",
    );
    b.boxm(
        [-l / 2.0 - 0.15, -w / 2.0 - 0.15, -4.0],
        [l / 2.0 + 0.15, w / 2.0 + 0.15, 0.9],
        "limestone",
        0.04,
        None,
        None,
        "",
    );
    b.boxm(
        [-l / 2.0 - 0.14, -w / 2.0 - 0.14, h - 0.35],
        [l / 2.0 + 0.14, w / 2.0 + 0.14, h],
        "limestone",
        0.05,
        None,
        None,
        "",
    );
    for s in [-1.0f32, 1.0] {
        let v3 = [
            [s * l / 2.0, -w / 2.0, h],
            [s * l / 2.0, w / 2.0, h],
            [s * l / 2.0, 0.0, zr - 0.15],
        ];
        let mut verts = v3.to_vec();
        for q in v3 {
            verts.push(sub(q, [s * 0.5, 0.0, 0.0]));
        }
        let face = if s > 0.0 {
            vec![vec![0u32, 1, 2]]
        } else {
            vec![vec![2u32, 1, 0]]
        };
        b.add(verts, face, "plaster_white", None, None, false);
        for k in 0..5usize {
            let bx = -l / 2.0 + 2.1 + k as f32 * (l - 4.2) / 4.0;
            let m =
                Mat4::t(bx, s * w / 2.0, 2.6).mul(Mat4::r(if s < 0.0 { 0.0 } else { 180.0 }, 2));
            arch(&mut b, m, 1.25, 4.2, 0.28, 9, "win", "limestone");
            if k < 4 {
                let q = bx + (l - 4.2) / 8.0;
                b.boxm(
                    [q - 0.35, s * w / 2.0, -3.0],
                    [q + 0.35, s * (w / 2.0 + 0.95), 4.6],
                    "plaster_white",
                    0.04,
                    None,
                    None,
                    "",
                );
                b.boxm(
                    [q - 0.38, s * w / 2.0, 4.6],
                    [q + 0.38, s * (w / 2.0 + 0.55), 6.4],
                    "plaster_white",
                    0.04,
                    None,
                    None,
                    "",
                );
                b.boxm(
                    [q - 0.42, s * w / 2.0, 4.6],
                    [q + 0.42, s * (w / 2.0 + 1.0), 4.82],
                    "snow_roof",
                    0.06,
                    None,
                    None,
                    "",
                );
            }
        }
    }
    b.cyl(
        [l / 2.0, 0.0, -3.0],
        [l / 2.0, 0.0, h - 1.2],
        w / 2.0 - 1.2,
        "plaster_white",
        24,
        None,
        false,
        None,
        true,
    );
    b.cyl(
        [l / 2.0, 0.0, h - 1.2],
        [l / 2.0, 0.0, h + 2.4],
        w / 2.0 - 0.8,
        "snow_roof",
        24,
        Some(0.05),
        true,
        None,
        true,
    );
    for an in [-50.0f32, 0.0, 50.0] {
        let m = Mat4::t(l / 2.0, 0.0, 2.6)
            .mul(Mat4::r(90.0 + an, 2))
            .mul(Mat4::t(0.0, -(w / 2.0 - 1.2) - 0.02, 0.0));
        arch(&mut b, m, 1.0, 3.4, 0.28, 9, "win", "limestone");
    }
    houses::roof(
        &mut b,
        l,
        w,
        zr,
        p,
        0.55,
        0.45,
        &mut r,
        0.5,
        0.16,
        &[],
        "church roof",
        "timber_dark",
    );
    let (t, th) = (5.4f32, 21.5f32);
    let tx = -l / 2.0 - t / 2.0 + 0.6;
    b.boxm(
        [tx - t / 2.0, -t / 2.0, -4.0],
        [tx + t / 2.0, t / 2.0, th],
        "plaster_white",
        0.05,
        None,
        None,
        "",
    );
    for u in [-1.0f32, 1.0] {
        for v in [-1.0f32, 1.0] {
            for k in 0..(th / 0.62) as usize {
                let kf = k as f32;
                let e = if k % 2 == 1 { 0.55 } else { 0.85 };
                let f = if k % 2 == 1 { 0.85 } else { 0.55 };
                b.boxm(
                    [
                        tx + u * (t / 2.0 + 0.05),
                        v * (t / 2.0 + 0.05),
                        kf * 0.62 + 0.01,
                    ],
                    [
                        tx + u * (t / 2.0 + 0.05 - e),
                        v * (t / 2.0 + 0.05 - f),
                        kf * 0.62 + 0.60,
                    ],
                    "limestone",
                    0.02,
                    None,
                    None,
                    "",
                );
            }
        }
    }
    for q in [7.2f32, 14.2, th - 0.25] {
        b.boxm(
            [tx - t / 2.0 - 0.18, -t / 2.0 - 0.18, q],
            [tx + t / 2.0 + 0.18, t / 2.0 + 0.18, q + 0.3],
            "limestone",
            0.05,
            None,
            None,
            "",
        );
        b.boxm(
            [tx - t / 2.0 - 0.17, -t / 2.0 - 0.17, q + 0.3],
            [tx + t / 2.0 + 0.17, t / 2.0 + 0.17, q + 0.36],
            "snow_roof",
            0.0,
            None,
            None,
            "",
        );
    }
    for an in [0.0f32, 90.0, 180.0, 270.0] {
        let m = Mat4::t(tx, 0.0, 0.0)
            .mul(Mat4::r(an, 2))
            .mul(Mat4::t(0.0, -t / 2.0, 0.0));
        let up = m.dir([0.0, 1.0, 0.0]);
        for s in [-1.0f32, 1.0] {
            arch(
                &mut b,
                m.mul(Mat4::t(s * 1.05, 0.0, 16.6)),
                1.15,
                3.1,
                0.28,
                9,
                "interior_dark",
                "limestone",
            );
            for k in 0..8usize {
                let kf = k as f32;
                b.boxm(
                    [s * 1.05 - 0.55, -0.10, 16.75 + kf * 0.3],
                    [s * 1.05 + 0.55, -0.04, 16.82 + kf * 0.3],
                    "timber_dark",
                    0.0,
                    Some(m),
                    None,
                    "",
                );
            }
        }
        arch(
            &mut b,
            m.mul(Mat4::t(0.0, 0.0, 8.6)),
            0.7,
            1.9,
            0.28,
            9,
            "win",
            "limestone",
        );
        let p0 = m.point([0.0, -0.02, 12.6]);
        let p1 = m.point([0.0, -0.12, 12.6]);
        b.cyl(p0, p1, 1.22, "iron", 36, None, true, None, true);
        b.cyl(
            p1,
            m.point([0.0, -0.15, 12.6]),
            1.08,
            "clock",
            36,
            None,
            true,
            None,
            true,
        );
        for hh in 0..12 {
            let a = hh as f32 * PI / 6.0;
            b.beam(
                m.point([0.82 * a.sin(), -0.165, 12.6 + 0.82 * a.cos()]),
                m.point([1.0 * a.sin(), -0.165, 12.6 + 1.0 * a.cos()]),
                0.07,
                0.02,
                "iron",
                up,
                0.0,
                None,
            );
        }
        for (a, ll, ww) in [
            (142.0f32.to_radians(), 0.62f32, 0.11f32),
            (270.0f32.to_radians(), 0.92, 0.07),
        ] {
            b.beam(
                m.point([0.0, -0.18, 12.6]),
                m.point([ll * a.sin(), -0.18, 12.6 + ll * a.cos()]),
                ww,
                0.02,
                "iron",
                up,
                0.0,
                None,
            );
        }
    }
    let (hs, n) = (17.5f32, 8usize);
    let rz = move |q: f32| (t / 2.0 * 1.12) * (1.0 - q) + 0.30 * (-q * 9.0).exp() + 0.05;
    let cospi_n = (PI / n as f32).cos();
    for k in 0..58usize {
        let q0 = k as f32 / 58.0;
        let q1 = (k + 1) as f32 / 58.0 + 0.004;
        let s0 = rz(q0) / cospi_n + 0.02;
        let s1 = rz(q1) / cospi_n;
        let f0 = (1.0 - q0 * 7.0).clamp(0.0, 1.0);
        let sq = |a: f32, r0: f32, f: f32| -> f32 {
            r0 * (1.0 + f * (1.0 / a.cos().abs().max(a.sin().abs()) * 0.924 - 1.0))
        };
        let mut a0 = Vec::with_capacity(n);
        let mut a1 = Vec::with_capacity(n);
        for i in 0..n {
            let a = (i as f32 + 0.5) * 2.0 * PI / n as f32;
            let r0 = sq(a, s0, f0);
            let r1 = sq(a, s1, f0);
            a0.push([tx + r0 * a.cos(), r0 * a.sin(), th + 0.35 + q0 * hs]);
            a1.push([tx + r1 * a.cos(), r1 * a.sin(), th + 0.35 + q1 * hs]);
        }
        for i in 0..n {
            let j = (i + 1) % n;
            b.add(
                vec![a0[i], a0[j], a1[j], a1[i]],
                vec![vec![0u32, 1, 2, 3]],
                "spire",
                None,
                None,
                false,
            );
        }
    }
    b.boxm(
        [tx - t / 2.0 - 0.3, -t / 2.0 - 0.3, th],
        [tx + t / 2.0 + 0.3, t / 2.0 + 0.3, th + 0.42],
        "spire",
        0.04,
        None,
        None,
        "",
    );
    let sn = move |u: f32, v: f32| -> V3 {
        let a = u * 2.0 * PI;
        let st = 2.0 * PI / n as f32;
        let i = (a / st - 0.5).floor();
        let f0 = (1.0 - v * 7.0).clamp(0.0, 1.0);
        let r0 = (rz(v) + 0.03) / cospi_n;
        let vert = |an: f32| -> (f32, f32) {
            let rr = r0 * (1.0 + f0 * (1.0 / an.cos().abs().max(an.sin().abs()) * 0.924 - 1.0));
            (rr * an.cos(), rr * an.sin())
        };
        let (ax, ay) = vert((i + 0.5) * st);
        let (bx, by) = vert((i + 1.5) * st);
        let (dx, dy) = (a.cos(), a.sin());
        let mut rad = (ax * by - ay * bx).abs() / (dx * (by - ay) - dy * (bx - ax)).abs().max(1e-6);
        let m = ss(
            0.05,
            0.42,
            fb(a * 2.2, v * hs, 3.2, Seed::Spire, 4, 0.5) + 0.50 * (a - 2.2).cos() - 0.22
                + 0.35 * (1.0 - v).powi(4)
                - 0.25 * v,
        );
        rad += 0.13 * m - 0.14 * (1.0 - m);
        [
            tx + rad * a.cos(),
            rad * a.sin(),
            th + 0.37 + v * (hs - 0.5),
        ]
    };
    b.grid(
        [0.0, 0.0, 0.0],
        [1e-9, 0.0, 0.0],
        [0.0, 1e-9, 0.0],
        120,
        150,
        "snow_roof",
        Some(&sn),
        false,
        true,
        None,
    );
    let top = th + 0.35 + hs;
    b.cyl(
        [tx, 0.0, top - 0.5],
        [tx, 0.0, top + 2.3],
        0.05,
        "iron",
        8,
        None,
        true,
        None,
        true,
    );
    b.boxm(
        [tx - 0.5, -0.04, top + 1.5],
        [tx + 0.5, 0.04, top + 1.6],
        "iron",
        0.0,
        None,
        None,
        "",
    );
    for k in 0..6usize {
        let a0 = k as f32 * PI / 6.0 - PI / 2.0;
        let a1 = (k + 1) as f32 * PI / 6.0 - PI / 2.0;
        b.cyl(
            [tx, 0.0, top + 0.5 + 0.32 * a0.sin()],
            [tx, 0.0, top + 0.5 + 0.32 * a1.sin()],
            (0.32 * a0.cos()).max(0.001),
            "gold",
            14,
            Some((0.32 * a1.cos()).max(0.001)),
            false,
            None,
            true,
        );
    }
    b.boxm(
        [tx - 0.9, -t / 2.0 - 0.12, -0.3],
        [tx + 0.9, -t / 2.0 + 0.02, 3.0],
        "timber_dark",
        0.02,
        None,
        None,
        "",
    );
    b.obj("church", &mut c, Some(w0));

    let mut wb = Builder::new("churchyard");
    let poly = [
        (-16.0f32, -9.0f32),
        (15.0, -9.0),
        (17.0, 0.0),
        (15.0, 9.5),
        (-16.0, 9.5),
    ];
    let pp: Vec<[f32; 2]> = poly
        .iter()
        .map(|&(a, q)| {
            let v = w0.point([a, q, 0.0]);
            [v[0], v[1]]
        })
        .collect();
    for i in 0..pp.len() - 1 {
        let (p0, p1) = (pp[i], pp[i + 1]);
        let d = ((p1[0] - p0[0]).powi(2) + (p1[1] - p0[1]).powi(2)).sqrt();
        let k = (d / 0.8) as usize;
        for j in 0..k {
            let jf = j as f32 / k as f32;
            let jf1 = (j + 1) as f32 / k as f32;
            let a = [p0[0] + (p1[0] - p0[0]) * jf, p0[1] + (p1[1] - p0[1]) * jf];
            let e = [p0[0] + (p1[0] - p0[0]) * jf1, p0[1] + (p1[1] - p0[1]) * jf1];
            let m_ = [(a[0] + e[0]) / 2.0, (a[1] + e[1]) / 2.0];
            if valley::lane_dist(m_[0], m_[1]) < 0.4 {
                continue;
            }
            let zz = valley::h(m_[0], m_[1]) + 0.12;
            let an = (e[1] - a[1]).atan2(e[0] - a[0]).to_degrees();
            wb.cbox(
                [m_[0], m_[1], zz + 0.35],
                [d / k as f32 - 0.02, 0.5, 1.1 + r.uniform(-0.04, 0.04)],
                "limestone",
                0.05,
                an,
                None,
                "",
            );
            wb.cbox(
                [m_[0], m_[1], zz + 1.0],
                [d / k as f32 + 0.03, 0.62, 0.30 + r.uniform(-0.05, 0.06)],
                "snow_roof",
                0.10,
                an,
                None,
                "",
            );
        }
    }
    for _ in 0..60usize {
        let a = r.uniform(-8.0, 13.0);
        let q = (if r.choice(2) == 0 { -1.0f32 } else { 1.0 }) * r.uniform(6.6, 8.4);
        let gv = w0.point([a, q, 0.0]);
        let g = [gv[0], gv[1]];
        let zz = valley::h(g[0], g[1]);
        if valley::lane_dist(g[0], g[1]) < 1.0 {
            continue;
        }
        wb.cbox(
            [g[0], g[1], zz + 0.45],
            [0.55, 0.14, 1.0],
            "limestone",
            0.03,
            yaw + 90.0 + r.normal(5.0),
            None,
            "",
        );
        wb.cbox(
            [g[0], g[1], zz + 0.98],
            [0.6, 0.2, 0.12],
            "snow_roof",
            0.03,
            yaw + 90.0,
            None,
            "",
        );
    }
    wb.obj("churchyard", &mut c, None);
    c
}

pub fn build() -> Vec<Part> {
    build_collection().to_parts()
}
