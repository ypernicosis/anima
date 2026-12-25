//! Port fiel de `examples/harbour/assets/ship.py`: navio feeder atracado — casco loftado
//! com flare e rake, castelo de proa, escotilhas, carga de convés, pontes de amarração,
//! bloco de acomodação, amarras e passarela.

use super::stacks;
use super::{
    arange, beam0, bx, cyl0, cyl2, ell, integers_signed, linspace, quad0, ring0, text, tube0,
};
use crate::assets::kit_roof as K;
use crate::math::{add, mul, sub, Mat4, V3};
use crate::mesh::{collection, instances, Builder, Collection, Part};
use serde_json::{json, Value};
use std::sync::Arc;

pub const CX: f32 = 17.4;
pub const HB: f32 = 15.2;
pub const Y0: f32 = 61.0;
pub const Y1: f32 = 290.0;
pub const ZD: f32 = 8.5;
pub const ZF: f32 = 11.6;

/// `ss(a, b, x)` — smoothstep clipado [0,1].
pub fn ss(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `stem(z)` — linha de proa no plano YZ.
pub fn stem(z: f32) -> f32 {
    66.5 - 5.5 * ((z + 3.0) / 15.0).clamp(0.0, 1.1)
}

/// `hw(y, z)` — meia-boca do casco em (y, z).
pub fn hw(y: f32, z: f32) -> f32 {
    let s = y - stem(z);
    let l = 47.0 - 21.0 * ((z + 3.0) / 15.0).clamp(0.0, 1.0);
    let f = 1.0 - (1.0 - (s / l).clamp(0.0, 1.0)).powf(2.25);
    HB * f * (1.0 - 0.10 * ss(262.0, 290.0, y) * (1.0 - ss(-1.0, 6.0, z)))
}

/// `ztop(y)` — altura do convés / castelo de proa.
pub fn ztop(y: f32) -> f32 {
    ZD + (ZF + 1.15 - ZD) * (1.0 - ss(91.0, 93.5, y))
}

/// `hull(b)`: casco loftado (duas bordas, bulárcama interna, painéis, convés, amarração,
/// bico de proa, texto no casco e numeração de calado).
pub fn hull(b: &mut Builder) {
    let mut y: Vec<f32> = Vec::with_capacity(116);
    for v in linspace(0.0, 1.0, 56) {
        y.push(61.0 + 34.0 * v.powf(1.7));
    }
    y.extend(linspace(97.0, 290.0, 60));
    let t = linspace(0.0, 1.0, 22);
    for &s in &[-1.0f32, 1.0] {
        let m = y.len();
        let n = t.len();
        let mut verts: Vec<V3> = Vec::with_capacity(m * n);
        for &yy in &y {
            let zt = ztop(yy);
            for &ti in &t {
                let z = -3.4 + ti * (zt + 3.4);
                let yc = yy.max(stem(z));
                verts.push([CX + s * hw(yc, z), yc, z]);
            }
        }
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity((m - 1) * (n - 1));
        for i in 0..m - 1 {
            for j in 0..n - 1 {
                let k = (i * n + j) as u32;
                let f = vec![k, k + 1, k + n as u32 + 1, k + n as u32];
                if s > 0.0 {
                    let mut r = f.clone();
                    r.reverse();
                    faces.push(r);
                } else {
                    faces.push(f);
                }
            }
        }
        let mut uvs: Vec<Vec<[f32; 2]>> = Vec::with_capacity(faces.len());
        for f in &faces {
            uvs.push(
                f.iter()
                    .map(|&i| [verts[i as usize][1], verts[i as usize][2] + 3.4])
                    .collect(),
            );
        }
        b.add(verts, faces, "hb_hull", Some(uvs), Some(0.5), true);

        // borda do convés
        let mut e: Vec<V3> = Vec::with_capacity(y.len());
        for &yy in &y {
            let zt = ztop(yy);
            e.push([CX + s * (hw(yy, zt) - 0.02), yy.max(stem(zt)), zt + 0.03]);
        }
        tube0(b, &e, 0.10, "hb_crane_white", 6, Some(0.01));
        let e2: Vec<V3> = y
            .iter()
            .filter(|&&yy| yy > 64.5)
            .map(|&yy| [CX + s * (hw(yy, ZD - 0.6) + 0.03), yy, ZD - 0.6])
            .collect();
        tube0(b, &e2, 0.09, "hb_hull", 6, Some(0.01));

        // interior do bulárcama do castelo
        let q: Vec<f32> = y
            .iter()
            .copied()
            .filter(|&yy| yy > 61.5 && yy < 92.0)
            .collect();
        let mut iv: Vec<V3> = Vec::with_capacity(q.len() * 2);
        for &yy in &q {
            for &z in &[ZF, ZF + 1.1] {
                iv.push([CX + s * (hw(yy, z) - 0.12).max(0.0), yy, z]);
            }
        }
        let mut iff: Vec<Vec<u32>> = Vec::with_capacity(q.len().saturating_sub(1));
        for i in 0..q.len().saturating_sub(1) {
            let k = (i * 2) as u32;
            let f = vec![k, k + 1, k + 3, k + 2];
            if s > 0.0 {
                iff.push(f);
            } else {
                let mut r = f;
                r.reverse();
                iff.push(r);
            }
        }
        b.add(iv, iff, "hb_crane_white", None, Some(0.4), false);

        for yy in arange(64.0, 91.0, 1.2) {
            let eh = [(0.16f32, 0.0f32), (0.62, 0.0), (0.30, 1.0), (0.16, 1.0)];
            let verts: Vec<V3> = eh
                .iter()
                .map(|&(off, hh)| [CX + s * (hw(yy, ZF) - off).max(0.0), yy, ZF + hh])
                .collect();
            b.add(
                verts,
                vec![vec![0, 1, 2, 3], vec![3, 2, 1, 0]],
                "hb_crane_white",
                None,
                None,
                false,
            );
        }
    }
    let d: Vec<(f32, f32)> = linspace(61.6, 93.0, 30)
        .into_iter()
        .map(|yy| (CX - hw(yy, ZF), yy))
        .collect();
    let mut poly: Vec<[f32; 2]> = Vec::with_capacity(d.len() * 2);
    for &(x, yy) in &d {
        poly.push([x, yy]);
    }
    for &(x, yy) in d.iter().rev() {
        poly.push([2.0 * CX - x, yy]);
    }
    b.prism(
        &poly,
        ZF - 0.1,
        ZF,
        "hb_deck",
        true,
        false,
        true,
        None,
        None,
    );
    bx(
        b,
        [CX - HB + 0.3, 92.8, ZD],
        [CX + HB - 0.3, 93.0, ZF],
        "hb_crane_white",
        0.0,
    );
    quad0(
        b,
        [CX - HB, 93.0, ZD],
        [CX + HB, 93.0, ZD],
        [CX + HB, Y1, ZD],
        [CX - HB, Y1, ZD],
        "hb_deck",
    );
    quad0(
        b,
        [CX + HB, Y1, -3.4],
        [CX - HB, Y1, -3.4],
        [CX - HB, Y1, ZD],
        [CX + HB, Y1, ZD],
        "hb_hull",
    );
    text(
        b,
        "NORDVIK LINE",
        stacks::face(CX - HB - 0.03, 176.0, 3.6, 'W'),
        4.4,
        "hb_mark",
        1.25,
        0.02,
        0.0,
    );
    let onhull = |b: &mut Builder, s: &str, y: f32, z: f32, h: f32, wide: f32| {
        let mut tb = Builder::new("t");
        text(&mut tb, s, Mat4::IDENTITY, h, "hb_mark", wide, 0.02, 0.0);
        for blk in &tb.blocks {
            let verts: Vec<V3> = blk
                .v
                .iter()
                .map(|v| {
                    let yy = y - v[0];
                    let zz = z + v[1];
                    [CX - hw(yy, zz) - 0.035, yy, zz]
                })
                .collect();
            b.add(verts, blk.f.clone(), "hb_mark", None, Some(0.5), false);
        }
    };
    onhull(b, "NORDVIK STAR", 78.6, 9.7, 1.45, 1.15);
    for k in 0..9 {
        onhull(
            b,
            &format!("{}", 12 - k),
            69.6,
            5.6 - k as f32 * 0.85,
            0.42,
            1.0,
        );
        onhull(b, "-", 70.3, 5.6 - k as f32 * 0.85 + 0.42, 0.05, 6.0);
    }
    let n_frame = |y: f32, z: f32| -> Mat4 {
        let dy = hw(y + 0.5, z) - hw(y - 0.5, z);
        let ang = -dy.atan2(1.0).to_degrees();
        Mat4::t(CX - hw(y, z), y, z).mul(Mat4::r(ang, 2))
    };
    let m = n_frame(84.5, 7.2);
    b.ring(
        [0.0, 0.0, 0.0],
        0.75,
        0.42,
        0.22,
        "metal_black",
        22,
        Some(m.mul(Mat4::t(-0.05, 0.0, 0.0)).mul(Mat4::r(-90.0, 1))),
        None,
    );
    cyl0(
        b,
        m.point([-0.03, 0.0, 0.0]),
        m.point([-0.10, 0.0, 0.0]),
        0.44,
        "interior_dark",
        18,
    );
    let q = |x: f32, y: f32, z: f32| m.point([x, y, z]);
    beam0(
        b,
        q(-0.28, 0.0, 0.1),
        q(-0.30, 0.0, -2.0),
        0.28,
        0.30,
        "metal_black",
    );
    b.beam(
        q(-0.32, -1.05, -2.1),
        q(-0.32, 1.05, -2.1),
        0.42,
        0.42,
        "metal_black",
        [0.0, 0.0, 1.0],
        0.05,
        None,
    );
    for &e in &[-1.0f32, 1.0] {
        let verts = vec![
            q(-0.34, e * 0.62, -2.0),
            q(-0.34, e * 1.12, -2.0),
            q(-0.40, e * 1.02, -0.55),
            q(-0.16, e * 0.62, -2.0),
            q(-0.16, e * 1.12, -2.0),
        ];
        let faces = vec![
            vec![0, 1, 2],
            vec![2, 1, 0],
            vec![3, 2, 4],
            vec![4, 2, 3],
            vec![0, 2, 3],
            vec![3, 2, 0],
            vec![1, 4, 2],
            vec![2, 4, 1],
        ];
        b.add(verts, faces, "metal_black", None, None, false);
    }
    for e in linspace(0.0, 1.0, 7) {
        bx(
            b,
            [CX - HB - 0.06, 108.0 + e * 130.0 - 0.06, ZD - 2.6],
            [CX - HB, 108.0 + e * 130.0 + 0.06, ZD - 0.6],
            "metal_rust_dark",
            0.0,
        );
    }
}

fn foredeck(b: &mut Builder, c: &mut Collection) {
    for &s in &[-1.0f32, 1.0] {
        let x = CX + s * 4.0;
        bx(
            b,
            [x - 1.9, 73.0, ZF],
            [x + 1.9, 75.6, ZF + 0.35],
            "metal_green",
            0.03,
        );
        for &q in &[-1.2f32, 0.0, 1.2] {
            let mat = if q != 0.0 { "hb_rope" } else { "metal_green" };
            cyl0(
                b,
                [x + q - 0.5, 74.3, ZF + 1.15],
                [x + q + 0.5, 74.3, ZF + 1.15],
                0.52,
                mat,
                16,
            );
            for &e in &[-0.5f32, 0.5] {
                cyl0(
                    b,
                    [x + q + e - 0.05, 74.3, ZF + 1.15],
                    [x + q + e + 0.05, 74.3, ZF + 1.15],
                    0.85,
                    "metal_green",
                    18,
                );
            }
        }
        bx(
            b,
            [x - 1.8, 75.0, ZF + 0.35],
            [x - 0.9, 76.0, ZF + 1.6],
            "metal_green",
            0.05,
        );
        tube0(
            b,
            &[
                [x, 73.6, ZF + 0.9],
                [x * 0.75 + CX * 0.25, 70.0, ZF + 0.12],
                [x * 0.7 + CX * 0.3, 67.6, ZF + 0.1],
            ],
            0.12,
            "metal_rust_dark",
            6,
            None,
        );
        for &(yy, w) in &[(68.5f32, 3.4f32), (79.5, 9.2), (86.5, 11.6)] {
            for &q in &[-0.5f32, 0.5] {
                cyl0(
                    b,
                    [CX + s * w, yy + q, ZF],
                    [CX + s * w, yy + q, ZF + 0.95],
                    0.24,
                    "metal_black",
                    12,
                );
            }
            bx(
                b,
                [CX + s * w - 0.4, yy - 1.0, ZF],
                [CX + s * w + 0.4, yy + 1.0, ZF + 0.1],
                "metal_black",
                0.0,
            );
        }
        bx(
            b,
            [CX, 89.2, ZF],
            [CX + s * 0.1, 89.4, ZF + 2.4],
            "hb_crane_white",
            0.0,
        );
        let verts = vec![
            [CX, 87.6, ZF],
            [CX + s * 12.4, 90.8, ZF],
            [CX + s * 12.4, 91.0, ZF + 2.5],
            [CX, 87.9, ZF + 2.9],
        ];
        let face = if s > 0.0 {
            vec![vec![0u32, 1, 2, 3]]
        } else {
            vec![vec![3u32, 2, 1, 0]]
        };
        b.add(verts, face, "hb_crane_white", None, None, false);
        for q in arange(1.0, 12.0, 1.8) {
            beam0(
                b,
                [CX + s * q, 88.8 + q * 0.26, ZF],
                [CX + s * q, 88.2 + q * 0.26, ZF + 2.5],
                0.08,
                0.4,
                "hb_crane_white",
            );
        }
    }
    // quebra-mar: costuras da chapa, corrimão, aberturas de alívio
    for &s in &[-1.0f32, 1.0] {
        let e0: V3 = [CX + s * 0.1, 87.5, ZF];
        let e1: V3 = [CX + s * 12.4, 90.7, ZF];
        for t in linspace(0.02, 0.98, 9) {
            let p0 = add(e0, mul(sub(e1, e0), t));
            let p1 = add(p0, [0.0, 0.22 - 0.04 * t, 2.72 - 0.3 * t]);
            b.beam(
                p0,
                p1,
                0.07,
                0.05,
                "hb_crane_white",
                [0.0, 1.0, 0.0],
                0.0,
                None,
            );
        }
        cyl0(
            b,
            [e0[0], e0[1] + 0.28, e0[2] + 2.95],
            [e1[0], e1[1] + 0.25, e1[2] + 2.55],
            0.07,
            "paint_yellow",
            8,
        );
        for &t in &[0.2f32, 0.45, 0.7, 0.92] {
            let p0 = add(add(e0, mul(sub(e1, e0), t - 0.035)), [0.0, -0.04, 0.22]);
            let p1 = add(add(e0, mul(sub(e1, e0), t + 0.035)), [0.0, -0.04, 0.22]);
            beam0(b, p0, p1, 0.05, 0.26, "interior_dark");
        }
    }
    cyl2(
        b,
        [CX, 82.0, ZF],
        [CX, 82.0, ZF + 13.0],
        0.34,
        "hb_crane_white",
        12,
        0.18,
    );
    bx(
        b,
        [CX - 1.6, 81.6, ZF + 9.5],
        [CX + 1.6, 82.4, ZF + 9.62],
        "hb_crane_white",
        0.0,
    );
    for &q in &[-1.2f32, 1.2] {
        bx(
            b,
            [CX + q - 0.2, 81.4, ZF + 9.62],
            [CX + q + 0.2, 81.7, ZF + 9.95],
            "hb_flood",
            0.0,
        );
    }
    cyl0(
        b,
        [CX, 82.0, ZF + 13.0],
        [CX, 82.0, ZF + 13.3],
        0.12,
        "hb_flood",
        8,
    );
    bx(
        b,
        [CX - 1.1, 79.0, ZF],
        [CX + 1.1, 81.2, ZF + 0.9],
        "hb_crane_white",
        0.05,
    );
    for &q in &[-1.8f32, 1.6] {
        cyl0(
            b,
            [CX + q, 69.8, ZF],
            [CX + q, 69.8, ZF + 0.25],
            0.7,
            "hb_rope",
            14,
        );
    }
    for &s in &[-1.0f32, 1.0] {
        let paths: [Vec<(f32, f32)>; 2] = [
            vec![
                (CX + s * 1.4, 72.4),
                (CX + s * 7.4, 78.6),
                (CX + s * 11.4, 88.0),
            ],
            vec![
                (CX + s * 2.4, 92.0),
                (CX + s * 2.4, 76.4),
                (CX + s * 6.4, 76.4),
            ],
        ];
        for p in &paths {
            let pts: Vec<V3> = p.iter().map(|&(x, y)| [x, y, ZF + 0.14]).collect();
            tube0(
                b,
                &pts,
                0.05,
                if s > 0.0 {
                    "hb_crane_white"
                } else {
                    "metal_galv"
                },
                6,
                None,
            );
            for &(x, y) in p {
                bx(
                    b,
                    [x - 0.1, y - 0.1, ZF],
                    [x + 0.1, y + 0.1, ZF + 0.12],
                    "metal_black",
                    0.0,
                );
            }
        }
        bx(
            b,
            [CX + s * 5.4 - 0.35, 80.4, ZF],
            [CX + s * 5.4 + 0.35, 81.6, ZF + 1.1],
            "hb_crane_white",
            0.04,
        );
        bx(
            b,
            [CX + s * 8.4 - 0.5, 84.6, ZF],
            [CX + s * 8.4 + 0.5, 85.6, ZF + 0.55],
            "hb_crane_white",
            0.04,
        );
        bx(
            b,
            [CX + s * 3.0 - 0.06, 64.5, ZF + 0.004],
            [CX + s * 3.0 + 0.06, 72.2, ZF + 0.010],
            "paint_yellow_worn",
            0.0,
        );
        ring0(b, [CX + s * 9.4, 82.0, ZF], 0.62, 0.22, 0.22, "hb_rope", 18);
        ring0(b, [CX + s * 6.2, 71.4, ZF], 0.55, 0.2, 0.18, "hb_rope", 18);
    }
    for y in arange(66.0, 92.0, 2.6) {
        let hwv = (hw(y, ZF) - 0.7).max(0.0);
        bx(
            b,
            [CX - hwv, y - 0.02, ZF + 0.002],
            [CX + hwv, y + 0.02, ZF + 0.012],
            "hb_deck",
            0.0,
        );
    }
    for &(x, yy, k, s) in &[
        (CX - 6.0, 84.0f32, "vent_mushroom", 1i64),
        (CX + 6.0, 84.0, "vent_mushroom", 1),
        (CX - 2.8, 78.0, "vent_goose", 2),
        (CX + 7.2, 78.2, "crates", 1),
    ] {
        K::put(c, k, Mat4::t(x, yy, ZF), s, &json!({}));
    }
}

fn cargo(b: &mut Builder, c: &mut Collection) {
    let mut mats: Vec<Mat4> = Vec::new();
    let mut which: Vec<usize> = Vec::new();
    let mut r = crate::math::rng("deck");
    let hi: [i64; 10] = [1, 2, 0, 3, 4, 4, 3, 4, 2, 4];
    for k in 0..10 {
        let y0 = 101.5 + 14.3 * k as f32;
        bx(
            b,
            [CX - 13.9, y0 - 0.2, ZD],
            [CX + 13.9, y0 + 12.4, ZD + 1.7],
            "hb_crane_white",
            0.05,
        );
        for q in 0..3 {
            let x = CX - 13.7 + q as f32 * 9.2;
            bx(
                b,
                [x, y0 - 0.1, ZD + 1.7],
                [x + 9.0, y0 + 12.3, ZD + 2.1],
                "hb_deck",
                0.04,
            );
        }
        for q in arange(0.5, 27.6, 1.5) {
            bx(
                b,
                [CX - 13.9 + q, y0 - 0.3, ZD + 0.1],
                [CX - 13.8 + q, y0 - 0.2, ZD + 1.6],
                "hb_crane_white",
                0.0,
            );
        }
        for i in 0..11 {
            let n: usize = if hi[k] != 0 {
                let d = integers_signed(&mut r, -1, 1);
                (hi[k] + d).clamp(0, 4) as usize
            } else if i > 7 {
                2
            } else if i > 5 {
                1
            } else {
                0
            };
            for j in 0..n {
                let flip = if r.random() < 0.2 { 180.0 } else { 0.0 };
                mats.push(
                    Mat4::t(
                        CX - 12.5 + i as f32 * 2.5,
                        y0 + 6.1,
                        ZD + 2.12 + j as f32 * 2.61,
                    )
                    .mul(Mat4::r(flip, 2)),
                );
                which.push(r.integers(0, 8));
            }
        }
        let y = y0 + 13.25;
        if k < 9 {
            for x in linspace((CX - 13.7) as f64, (CX + 13.7) as f64, 7) {
                bx(
                    b,
                    [x - 0.16, y - 0.4, ZD],
                    [x + 0.16, y + 0.4, ZD + 7.4],
                    "metal_green",
                    0.02,
                );
            }
            for &z in &[ZD + 4.7f32, ZD + 7.3] {
                bx(
                    b,
                    [CX - 14.0, y - 0.5, z],
                    [CX + 14.0, y + 0.5, z + 0.10],
                    "metal_green",
                    0.0,
                );
                for &q in &[-0.48f32, 0.48] {
                    for &h in &[0.55f32, 1.05] {
                        cyl0(
                            b,
                            [CX - 14.0, y + q, z + h],
                            [CX + 14.0, y + q, z + h],
                            0.022,
                            "paint_yellow",
                            5,
                        );
                    }
                }
                for x in arange((CX - 14.0) as f64, (CX + 14.1) as f64, 2.0) {
                    cyl0(
                        b,
                        [x, y - 0.48, z],
                        [x, y - 0.48, z + 1.05],
                        0.02,
                        "paint_yellow",
                        5,
                    );
                }
            }
        }
    }
    let sources: Vec<Arc<crate::mesh::Mesh>> = (0..8).map(|v| stacks::mesh(12.19, v)).collect();
    instances("deckcargo", &sources, &mats, c, Some(&which));
}

fn house(b: &mut Builder, _c: &mut Collection) {
    let y0 = 248.5f32;
    let y1 = 263.0f32;
    let wm = "hb_crane_white";
    let mut z = ZD;
    for k in 0..8 {
        let w = if k < 2 { 14.6 } else { 12.6 };
        let h = 2.85f32;
        let yf = y0 + if k < 7 { 0.0 } else { 0.6 };
        bx(b, [CX - w, yf, z], [CX + w, y1, z + h], wm, 0.05);
        bx(
            b,
            [CX - w - 0.25, yf - 0.9, z + h - 0.12],
            [CX + w + 0.25, y1 + 0.4, z + h],
            wm,
            0.02,
        );
        if k >= 1 && k < 7 {
            for x in arange((CX - w + 1.2) as f64, (CX + w - 1.0) as f64, 2.05) {
                bx(
                    b,
                    [x - 0.36, yf - 0.05, z + 1.0],
                    [x + 0.36, yf, z + 1.95],
                    "metal_grey",
                    0.0,
                );
                let mat = if b.rng.random() < 0.28 {
                    "hb_cabin"
                } else {
                    "glass_tower"
                };
                quad0(
                    b,
                    [x - 0.29, yf - 0.06, z + 1.07],
                    [x + 0.29, yf - 0.06, z + 1.07],
                    [x + 0.29, yf - 0.06, z + 1.88],
                    [x - 0.29, yf - 0.06, z + 1.88],
                    mat,
                );
            }
            for &q in &[0.5f32, 1.0] {
                cyl0(
                    b,
                    [CX - w - 0.2, yf - 0.85, z + h + q],
                    [CX + w + 0.2, yf - 0.85, z + h + q],
                    0.022,
                    wm,
                    5,
                );
            }
            for x in arange((CX - w) as f64, (CX + w + 0.1) as f64, 1.6) {
                cyl0(
                    b,
                    [x, yf - 0.85, z + h],
                    [x, yf - 0.85, z + h + 1.0],
                    0.02,
                    wm,
                    5,
                );
            }
            bx(
                b,
                [CX - w - 0.02, yf + 2.0, z + 1.05],
                [CX - w, yf + 2.8, z + 1.9],
                "glass_tower",
                0.0,
            );
            bx(
                b,
                [CX - w - 0.02, yf + 6.0, z + 1.05],
                [CX - w, yf + 6.8, z + 1.9],
                "glass_tower",
                0.0,
            );
        }
        if k == 7 {
            for x in arange((CX - w + 1.0) as f64, (CX + w - 0.4) as f64, 1.82) {
                quad0(
                    b,
                    [x - 0.82, yf - 0.06, z + 1.0],
                    [x + 0.82, yf - 0.06, z + 1.0],
                    [x + 0.82, yf - 0.12, z + 2.3],
                    [x - 0.82, yf - 0.12, z + 2.3],
                    "glass_tower",
                );
            }
            bx(
                b,
                [CX - HB - 0.6, yf + 0.4, z - 0.1],
                [CX + HB + 0.6, yf + 3.6, z + 1.15],
                wm,
                0.04,
            );
            for &s in &[-1.0f32, 1.0] {
                let x = CX + s * (HB - 1.2);
                bx(
                    b,
                    [x - 1.5, yf + 0.6, z + 2.5],
                    [x + 1.5, yf + 3.4, z + 2.7],
                    wm,
                    0.03,
                );
            }
        }
        if k < 7 {
            for &s in &[-1.0f32, 1.0] {
                let x = CX + s * (w + 0.15);
                beam0(
                    b,
                    [x, y0 + 3.0 + 6.0 * (k % 2) as f32, z],
                    [x, y0 + 9.0 - 6.0 * (k % 2) as f32, z + h],
                    0.7,
                    0.12,
                    wm,
                );
            }
        }
        z += h;
    }
    for &(x, yy, h) in &[
        (CX, 252.5f32, 8.5f32),
        (CX - 5.0, 255.0, 3.2),
        (CX + 4.0, 256.0, 4.0),
    ] {
        cyl2(b, [x, yy, z], [x, yy, z + h], 0.22, wm, 10, 0.10);
    }
    for &q in &[3.5f32, 5.5] {
        bx(
            b,
            [CX - 2.2, 252.3, z + q],
            [CX + 2.2, 252.7, z + q + 0.12],
            wm,
            0.0,
        );
        bx(
            b,
            [CX - 1.7, 251.9, z + q + 0.3],
            [CX + 1.7, 252.1, z + q + 0.55],
            wm,
            0.03,
        );
    }
    cyl0(
        b,
        [CX, 252.5, z + 8.5],
        [CX, 252.5, z + 8.9],
        0.12,
        "hb_flood",
        8,
    );
    for &q in &[-5.0f32, 4.0] {
        ell(
            b,
            [CX + q, 256.0, z + 3.6],
            [0.8, 0.8, 0.9],
            "kit_radome",
            14,
            None,
            None,
        );
    }
    bx(
        b,
        [CX - 3.6, 266.0, ZD],
        [CX + 3.6, 274.0, z + 3.0],
        "hb_hull",
        0.15,
    );
    bx(
        b,
        [CX - 3.65, 265.95, z - 2.0],
        [CX + 3.65, 274.05, z],
        wm,
        0.0,
    );
    for &q in &[-1.5f32, 0.0, 1.5] {
        cyl0(
            b,
            [CX + q, 270.0, z + 3.0],
            [CX + q, 270.6, z + 5.0],
            0.42,
            "metal_black",
            12,
        );
    }
    ell(
        b,
        [CX - HB + 0.2, 258.0, ZD + 9.0],
        [1.5, 4.0, 1.35],
        "hb_safety",
        18,
        None,
        None,
    );
    bx(
        b,
        [CX - HB - 0.2, 256.5, ZD + 9.8],
        [CX - HB + 0.9, 259.5, ZD + 10.9],
        "hb_safety",
        0.2,
    );
    for &yy in &[255.0f32, 261.0] {
        beam0(
            b,
            [CX - 14.2, yy, ZD + 6.0],
            [CX - HB - 0.2, yy, ZD + 12.2],
            0.25,
            0.35,
            wm,
        );
    }
}

fn rope(b: &mut Builder, p0: V3, p1: V3, sag: f32, r: f32) {
    let ts = linspace(0.0, 1.0, 18);
    let pts: Vec<V3> = ts
        .iter()
        .map(|&t| {
            let mut p = [
                p0[0] * (1.0 - t) + p1[0] * t,
                p0[1] * (1.0 - t) + p1[1] * t,
                p0[2] * (1.0 - t) + p1[2] * t,
            ];
            p[2] -= sag * 4.0 * (t * (1.0 - t));
            p
        })
        .collect();
    tube0(b, &pts, r, "hb_rope", 6, Some(0.001));
}

/// Porto de `ship.py::build()`.
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    let mut c = collection("ship");
    let mut b = Builder::new("hull");
    hull(&mut b);
    b.obj("hull", &mut c, None);
    let mut b = Builder::new("gear");
    foredeck(&mut b, &mut c);
    cargo(&mut b, &mut c);
    house(&mut b, &mut c);
    let lead = |b: &mut Builder, y: f32| -> f32 {
        let x = CX - hw(y, ZF + 0.45);
        bx(
            b,
            [x - 0.10, y - 0.32, ZF + 0.14],
            [x + 0.22, y + 0.32, ZF + 0.78],
            "metal_black",
            0.05,
        );
        x - 0.14
    };
    let ropes: [((f32, f32, f32), f32, f32); 8] = [
        ((67.6, 9.2, 12.3), 42.5, 1.0),
        ((69.2, 9.2, 12.3), 57.5, 0.8),
        ((75.0, 9.2, 12.3), 57.5, 0.6),
        ((76.4, 9.2, 12.3), 72.5, 0.4),
        ((88.0, 11.6, 12.3), 117.5, 0.7),
        ((100.0, 15.1, 8.6), 132.5, 0.5),
        ((240.0, 15.1, 8.6), 207.5, 0.6),
        ((284.0, 14.8, 8.6), 312.5, 0.9),
    ];
    for &((yy, w, zz), by, sg) in &ropes {
        if yy < 92.0 {
            let x0 = lead(&mut b, yy);
            rope(&mut b, [x0, yy, ZF + 0.45], [-0.95, by, 0.72], sg, 0.042);
            let x1 = lead(&mut b, yy) + 0.3;
            let ty = if yy < 84.0 { 79.5 } else { 86.5 };
            rope(
                &mut b,
                [x1, yy, ZF + 0.45],
                [CX - w, ty, ZF + 0.7],
                0.0,
                0.042,
            );
        } else {
            rope(
                &mut b,
                [CX - w - 0.15, yy, zz],
                [-0.95, by, 0.72],
                sg,
                0.042,
            );
        }
    }
    let a: V3 = [CX - HB - 0.6, 96.5, ZD + 0.1];
    let e: V3 = [-1.6, 113.5, 0.5];
    beam0(&mut b, a, e, 0.9, 0.16, "metal_alu");
    for &q in &[-0.42f32, 0.42] {
        for &h in &[0.55f32, 1.05] {
            beam0(
                &mut b,
                [a[0] + q, a[1], a[2] + h],
                [e[0] + q, e[1], e[2] + h],
                0.04,
                0.04,
                "metal_alu",
            );
        }
    }
    for &q in &[-0.42f32, 0.42] {
        for t in linspace(0.0, 1.0, 14) {
            let p = [
                a[0] + (e[0] - a[0]) * t + q,
                a[1] + (e[1] - a[1]) * t,
                a[2] + (e[2] - a[2]) * t,
            ];
            beam0(
                &mut b,
                p,
                [p[0], p[1], p[2] + 1.05],
                0.035,
                0.035,
                "metal_alu",
            );
        }
    }
    b.obj("gear", &mut c, None);
    for &s in &[-1.0f32, 1.0] {
        let x = CX + s * (HB - 0.25);
        K::railing(
            &mut c,
            &[[x, 95.0, ZD], [x, 246.0, ZD]],
            1.05,
            0,
            false,
            0.0,
            1.8,
            false,
            "hb_crane_white",
            0.024,
        );
    }
    K::pipe_run(
        &mut c,
        &[
            [CX - HB + 0.9, 96.0, ZD + 0.25],
            [CX - HB + 0.9, 246.0, ZD + 0.25],
        ],
        0.09,
        2,
        1,
        None,
        Some(ZD),
        "metal_galv",
        true,
        false,
    );
    c.to_parts()
}
