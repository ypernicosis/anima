//! Port fiel de `examples/harbour/assets/far.py`: fundo atrás da névoa — silos, galpões,
//! segundo navio fundeado, quebra-mar com farol, rebocador, colinas e gaivotas.

use super::stacks;
use super::{arange, beam0, bx, cyl0, cyl2, linspace, quad0, text};
use crate::math::{rng, Mat4, Rng, V3};
use crate::mesh::{collection, instances, Builder, Mesh, Part};
use serde_json::Value;
use std::sync::Arc;

/// `gull(k)`: gaivota em voo (corpo, bico, cauda, duas asas com ponta escura).
pub fn gull(k: usize) -> Mesh {
    let mut b = Builder::new(&format!("('gull', {})", k));
    let a = [-0.28f32, 0.10, 0.34, 0.02][k];
    let u = [0.1f32, -0.25, 0.3, 0.15][k];
    cyl2(
        &mut b,
        [0.0, -0.26, 0.0],
        [0.0, 0.12, 0.0],
        0.05,
        "hb_gull",
        8,
        0.085,
    );
    cyl2(
        &mut b,
        [0.0, 0.12, 0.0],
        [0.0, 0.30, 0.02],
        0.085,
        "hb_gull",
        8,
        0.03,
    );
    cyl2(
        &mut b,
        [0.0, 0.30, 0.02],
        [0.0, 0.36, 0.01],
        0.018,
        "paint_yellow",
        5,
        0.0,
    );
    b.add(
        vec![
            [-0.07, -0.26, 0.0],
            [0.07, -0.26, 0.0],
            [0.12, -0.42, 0.0],
            [-0.12, -0.42, 0.0],
        ],
        vec![vec![0, 1, 2, 3]],
        "hb_gull",
        None,
        None,
        false,
    );
    for &s in &[-1.0f32, 1.0] {
        let p = [s * 0.33, 0.10, 0.33 * u.tan() + 0.02];
        let q = [p[0] + s * 0.40, p[1] - 0.14, p[2] + 0.40 * a.tan()];
        b.add(
            vec![
                [s * 0.05, 0.12, 0.03],
                [s * 0.05, -0.12, 0.03],
                [p[0], p[1] - 0.20, p[2]],
                [p[0], p[1] + 0.04, p[2]],
                [q[0], q[1] - 0.03, q[2]],
                q,
            ],
            vec![vec![0, 1, 2, 3], vec![3, 2, 4, 5]],
            "hb_gull",
            None,
            None,
            false,
        );
        b.add(
            vec![
                q,
                [q[0], q[1] - 0.03, q[2]],
                [q[0] + s * 0.16, q[1] - 0.10, q[2]],
            ],
            vec![vec![0, 1, 2]],
            "hb_gull_tip",
            None,
            None,
            false,
        );
    }
    b.mesh(&format!("gull{}", k))
}

/// `shed(b, r, i, x, y, w, d, h)`: galpão de trânsito com duas águas, tiras de chapa,
/// claraboias, exaustores de cumeeira, pilares, portas e números.
#[allow(clippy::too_many_arguments)]
pub fn shed(b: &mut Builder, r: &mut Rng, i: usize, x: f32, y: f32, w: f32, d: f32, h: f32) {
    let (x0, x1, y0, y1) = (x - w / 2.0, x + w / 2.0, y - d / 2.0, y + d / 2.0);
    b.boxm(
        [x0, y0, 0.0],
        [x1, y1, h],
        "hb_sheet",
        0.0,
        None,
        Some(0.42),
        "Zz",
    );
    b.add(
        vec![[x0, y0, h], [x1, y0, h], [x, y0, h + 4.0]],
        vec![vec![0, 1, 2]],
        "hb_sheet",
        None,
        Some(0.42),
        false,
    );
    for q in arange(y0 as f64, y1 as f64 - 0.5, 2.0) {
        for &s in &[-1.0f32, 1.0] {
            let k = r.random();
            let qi = (q - y0) as i32;
            let m_ = if qi % 12 == 6 {
                "glass_skylight"
            } else if k < 0.5 {
                "metal_galv"
            } else if k < 0.93 {
                "metal_galv_dirty"
            } else {
                "metal_rust"
            };
            let e = [x + s * (w / 2.0 + 0.6), q, h - 0.05];
            let t = [x, q, h + 4.05];
            let verts = vec![t, [t[0], t[1] + 1.97, t[2]], [e[0], e[1] + 1.97, e[2]], e];
            let face = if s > 0.0 {
                vec![vec![0u32, 1, 2, 3]]
            } else {
                vec![vec![3u32, 2, 1, 0]]
            };
            b.add(verts, face, m_, None, None, false);
            beam0(
                b,
                [t[0], t[1], t[2] + 0.05],
                [e[0], e[1], e[2] + 0.05],
                0.08,
                0.08,
                "metal_galv",
            );
        }
        let qi = (q - y0) as i32;
        if qi % 10 == 0 {
            cyl0(
                b,
                [x, q + 1.0, h + 4.0],
                [x, q + 1.0, h + 5.3],
                0.55,
                "metal_galv",
                12,
            );
            cyl2(
                b,
                [x, q + 1.0, h + 5.3],
                [x, q + 1.0, h + 5.6],
                0.85,
                "metal_galv",
                12,
                0.2,
            );
        }
    }
    for q in arange(y0 as f64, y1 as f64 + 0.1, 6.0) {
        bx(
            b,
            [x1 - 0.02, q - 0.2, 0.0],
            [x1 + 0.25, q + 0.2, h],
            "metal_green",
            0.0,
        );
    }
    for (n, q) in arange(y0 as f64 + 6.0, y1 as f64 - 4.0, 12.0)
        .into_iter()
        .enumerate()
    {
        bx(
            b,
            [x1, q - 2.6, 0.0],
            [x1 + 0.12, q + 2.6, 5.6],
            "metal_grey",
            0.0,
        );
        let hi = if (n + i) % 3 != 0 { 5.2 } else { 1.6 };
        let mat = if (n + i) % 3 == 0 {
            "interior_dark"
        } else {
            "metal_louvre_dark"
        };
        bx(
            b,
            [x1 + 0.12, q - 2.3, 0.0],
            [x1 + 0.14, q + 2.3, hi],
            mat,
            0.0,
        );
        bx(
            b,
            [x1, q - 3.0, 6.1],
            [x1 + 2.4, q + 3.0, 6.25],
            "metal_galv_dirty",
            0.0,
        );
        bx(
            b,
            [x1 + 0.8, q - 0.7, 5.95],
            [x1 + 1.2, q + 0.7, 6.08],
            "hb_flood",
            0.0,
        );
    }
    for q in arange(x0 as f64 + 7.0, x1 as f64 - 5.0, 11.0) {
        bx(
            b,
            [q - 2.6, y0 - 0.12, 0.0],
            [q + 2.6, y0, 5.6],
            "metal_grey",
            0.0,
        );
        bx(
            b,
            [q - 2.3, y0 - 0.14, 0.0],
            [q + 2.3, y0 - 0.12, 5.2],
            "metal_louvre_dark",
            0.0,
        );
        bx(
            b,
            [q - 0.7, y0 - 1.0, 6.2],
            [q + 0.7, y0 - 0.6, 6.35],
            "hb_flood",
            0.0,
        );
        bx(
            b,
            [q - 3.0, y0 - 2.2, 6.4],
            [q + 3.0, y0, 6.52],
            "metal_galv_dirty",
            0.0,
        );
    }
    for q in arange(x0 as f64 + 1.0, x1 as f64, 1.0) {
        b.boxm(
            [q - 0.1, y0 - 0.05, 6.6],
            [q + 0.1, y0, h],
            "hb_sheet",
            0.0,
            None,
            Some(0.42),
            "",
        );
    }
    text(
        b,
        &format!("SHED {}", 8 + i),
        stacks::face(x, y0 - 0.06, h - 1.3 + 1.6, 'S'),
        1.7,
        "hb_mark",
        1.2,
        0.03,
        0.0,
    );
}

/// Porto de `far.py::build()`.
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    let mut c = collection("far");
    let mut r = rng("far");
    let mut b = Builder::new("far");
    for i in 0..9 {
        let x = -330.0 + i as f32 * 13.2;
        cyl0(
            &mut b,
            [x, 560.0, 0.0],
            [x, 560.0, 36.0],
            6.2,
            "concrete_dirty",
            28,
        );
        cyl2(
            &mut b,
            [x, 560.0, 36.0],
            [x, 560.0, 39.0],
            6.2,
            "concrete_dirty",
            28,
            1.6,
        );
    }
    bx(
        &mut b,
        [-322.0, 556.0, 41.0],
        [-224.0, 564.0, 45.0],
        "hb_sheet",
        0.0,
    );
    bx(
        &mut b,
        [-222.0, 552.0, 0.0],
        [-206.0, 570.0, 58.0],
        "concrete_dirty",
        0.0,
    );
    beam0(
        &mut b,
        [-206.0, 560.0, 52.0],
        [-150.0, 560.0, 14.0],
        3.0,
        2.6,
        "hb_sheet",
    );
    for &x in &[-192.0f32, -176.0, -160.0] {
        beam0(
            &mut b,
            [x, 560.0, 0.0],
            [x, 560.0, 52.0 - (x + 206.0) * 0.68],
            0.8,
            0.8,
            "hb_sheet",
        );
    }
    cyl2(
        &mut b,
        [-128.0, 590.0, 0.0],
        [-128.0, 590.0, 66.0],
        2.6,
        "brick_red",
        22,
        1.6,
    );
    let sheds: [(f32, f32, f32, f32, f32); 5] = [
        (-200.0, 120.0, 46.0, 70.0, 13.0),
        (-204.0, 212.0, 50.0, 90.0, 15.0),
        (-206.0, 320.0, 48.0, 80.0, 12.0),
        (-84.0, 392.0, 60.0, 40.0, 14.0),
        (-150.0, 380.0, 44.0, 36.0, 10.0),
    ];
    for (i, &(x, y, w, d, h)) in sheds.iter().enumerate() {
        shed(&mut b, &mut r, i, x, y, w, d, h);
    }
    for x in arange(95.0, 620.0, 2.6) {
        let cx = x + r.normal(0.4);
        let cy = 470.0 + r.normal(2.2);
        let cz = -2.2 + r.uniform(0.0, 1.3);
        let sx = r.uniform(2.2, 4.6);
        let sy = r.uniform(2.2, 4.6);
        let sz = r.uniform(2.2, 4.6);
        let rot = r.uniform(0.0, 90.0);
        b.cbox(
            [cx, cy, cz],
            [sx, sy, sz],
            "concrete_dirty",
            0.2,
            rot,
            None,
            "",
        );
    }
    cyl2(
        &mut b,
        [95.0, 470.0, -1.0],
        [95.0, 470.0, 13.0],
        2.2,
        "hb_crane_white",
        18,
        1.6,
    );
    cyl0(
        &mut b,
        [95.0, 470.0, 13.0],
        [95.0, 470.0, 13.3],
        2.6,
        "metal_grey",
        18,
    );
    cyl0(
        &mut b,
        [95.0, 470.0, 13.3],
        [95.0, 470.0, 15.4],
        1.1,
        "hb_sodium",
        14,
    );
    cyl2(
        &mut b,
        [95.0, 470.0, 15.4],
        [95.0, 470.0, 17.0],
        1.5,
        "paint_red",
        14,
        0.0,
    );
    // segundo navio
    let ox = 66.0f32;
    let oy = 150.0f32;
    let sv = [
        (150.0f32, 270.0f32, -3.4f32),
        (186.0, 270.0, -3.4),
        (168.0, 252.0, -3.4),
        (148.0, 275.0, 9.0),
        (188.0, 275.0, 9.0),
        (168.0, 246.0, 11.0),
        (148.0, 400.0, 9.0),
        (188.0, 400.0, 9.0),
        (150.0, 400.0, -3.4),
        (186.0, 400.0, -3.4),
    ];
    let sverts: Vec<V3> = sv.iter().map(|&(x, y, z)| [x + ox, y + oy, z]).collect();
    b.add(
        sverts,
        vec![
            vec![0, 2, 5, 3],
            vec![2, 1, 4, 5],
            vec![0, 3, 6, 8],
            vec![1, 9, 7, 4],
            vec![3, 4, 7, 6],
        ],
        "hb_hull",
        None,
        None,
        false,
    );
    b.add(
        vec![
            [148.0 + ox, 275.0 + oy, 9.0],
            [188.0 + ox, 275.0 + oy, 9.0],
            [168.0 + ox, 246.0 + oy, 11.0],
        ],
        vec![vec![0, 1, 2]],
        "metal_dark",
        None,
        None,
        false,
    );
    for k in 0..7 {
        let kf = k as f32;
        let inset = if k > 4 { 1.0f32 } else { 0.0 };
        bx(
            &mut b,
            [155.0 + ox + inset, 376.0 + oy, 9.0 + kf * 3.0],
            [181.0 + ox - inset, 388.0 + oy, 12.0 + kf * 3.0],
            "hb_crane_white",
            0.05,
        );
        bx(
            &mut b,
            [154.0 + ox, 375.0 + oy, 11.8 + kf * 3.0],
            [182.0 + ox, 389.0 + oy, 12.0 + kf * 3.0],
            "hb_crane_white",
            0.0,
        );
        quad0(
            &mut b,
            [156.0 + ox, 375.9 + oy, 10.0 + kf * 3.0],
            [180.0 + ox, 375.9 + oy, 10.0 + kf * 3.0],
            [180.0 + ox, 375.9 + oy, 11.0 + kf * 3.0],
            [156.0 + ox, 375.9 + oy, 11.0 + kf * 3.0],
            "glass_tower",
        );
    }
    cyl0(
        &mut b,
        [168.0 + ox, 381.0 + oy, 30.0],
        [168.0 + ox, 381.0 + oy, 40.0],
        0.4,
        "hb_crane_white",
        8,
    );
    cyl0(
        &mut b,
        [168.0 + ox, 262.0 + oy, 10.0],
        [168.0 + ox, 262.0 + oy, 26.0],
        0.5,
        "hb_crane_white",
        8,
    );
    bx(
        &mut b,
        [164.0 + ox, 390.0 + oy, 9.0],
        [172.0 + ox, 396.0 + oy, 32.0],
        "hb_safety",
        0.0,
    );
    let mut far_m: Vec<Mat4> = Vec::new();
    for k in 0..6 {
        for i in 0..14 {
            let base = 2.6 + 1.6 * (k as f64 * 1.9).sin() + r.normal(0.6) as f64;
            let n = base.clamp(0.0, 5.0) as usize;
            for j in 0..n {
                far_m.push(Mat4::t(
                    151.5 + ox + i as f32 * 2.6,
                    290.0 + oy + k as f32 * 13.6,
                    9.6 + j as f32 * 2.6,
                ));
            }
        }
    }
    let far_src: Vec<Arc<Mesh>> = (0..8).map(|v| stacks::mesh(12.19, v)).collect();
    instances("farcargo", &far_src, &far_m, &mut c, None);
    // rebocador
    let mut t = Builder::new("tug");
    let hullpoly: [[f32; 2]; 7] = [
        [-3.4, -9.0],
        [3.4, -9.0],
        [4.2, 4.0],
        [2.6, 10.0],
        [0.0, 12.6],
        [-2.6, 10.0],
        [-4.2, 4.0],
    ];
    t.prism(
        &hullpoly,
        -1.0,
        1.9,
        "metal_black",
        true,
        false,
        true,
        None,
        None,
    );
    let poly94: Vec<[f32; 2]> = hullpoly
        .iter()
        .map(|p| [p[0] * 0.94, p[1] * 0.94])
        .collect();
    t.prism(&poly94, 1.9, 2.2, "hb_deck", true, false, true, None, None);
    bx(
        &mut t,
        [-2.6, -2.0, 2.2],
        [2.6, 6.0, 4.8],
        "hb_crane_white",
        0.08,
    );
    bx(
        &mut t,
        [-2.0, 0.4, 4.8],
        [2.0, 4.6, 7.2],
        "hb_crane_white",
        0.08,
    );
    bx(
        &mut t,
        [-2.03, 0.6, 5.7],
        [2.03, 4.63, 6.7],
        "veh_glass_tint",
        0.0,
    );
    cyl0(
        &mut t,
        [-1.5, -1.2, 4.8],
        [-1.5, -1.2, 8.0],
        0.45,
        "hb_safety",
        12,
    );
    cyl0(
        &mut t,
        [1.5, -1.2, 4.8],
        [1.5, -1.2, 8.0],
        0.45,
        "hb_safety",
        12,
    );
    cyl0(
        &mut t,
        [0.0, 2.0, 7.2],
        [0.0, 2.0, 13.0],
        0.1,
        "hb_crane_white",
        6,
    );
    cyl0(
        &mut t,
        [0.0, 2.0, 12.2],
        [0.0, 2.0, 12.5],
        0.16,
        "hb_flood",
        8,
    );
    for k in 0..16 {
        let a = k as f64 / 16.0 * 2.0 * std::f64::consts::PI;
        let cx = (4.2 * a.cos()) as f32;
        let cy = (1.0 + 10.5 * a.sin()) as f32;
        cyl0(
            &mut t,
            [cx, cy, 1.2],
            [cx + 0.05, cy, 1.8],
            0.42,
            "rubber_black",
            8,
        );
    }
    t.obj(
        "tug",
        &mut c,
        Some(Mat4::t(92.0, 196.0, -3.0).mul(Mat4::r(152.0, 2))),
    );
    // colinas ao fundo
    let u = linspace(0.0, 1.0, 90);
    let l2 = linspace(1.0, 0.25, 90);
    let mut hgt: Vec<f32> = Vec::with_capacity(90);
    for i in 0..90 {
        let rr = r.random() as f64;
        let hh = 70.0 * ((u[i] as f64 * 5.1 + 0.7).sin()).abs() * l2[i] as f64 + rr * 4.0;
        hgt.push(hh as f32);
    }
    let mut hv: Vec<V3> = Vec::with_capacity(180);
    for i in 0..90 {
        hv.push([-1400.0 + u[i] * 2600.0, 1700.0, -5.0]);
    }
    for i in 0..90 {
        hv.push([-1400.0 + u[i] * 2600.0, 1760.0, hgt[i] + 8.0]);
    }
    let mut hf: Vec<Vec<u32>> = Vec::with_capacity(89);
    for i in 0..89 {
        hf.push(vec![
            i as u32,
            (i + 1) as u32,
            (i + 91) as u32,
            (i + 90) as u32,
        ]);
    }
    b.add(hv, hf, "soil", None, None, false);
    b.obj("far", &mut c, None);
    // gaivotas
    let mut g = collection("gulls");
    let mut rp: Vec<V3> = Vec::with_capacity(35);
    for _ in 0..26 {
        let x = -2.0 + r.normal(26.0);
        let y = r.uniform(48.0, 150.0);
        let z = r.uniform(20.0, 52.0);
        rp.push([x, y, z]);
    }
    for _ in 0..9 {
        let x = 30.0 + r.normal(9.0);
        let y = r.uniform(70.0, 110.0);
        let z = r.uniform(16.0, 34.0);
        rp.push([x, y, z]);
    }
    let gull_src: Vec<Arc<Mesh>> = (0..4).map(|k| Arc::new(gull(k))).collect();
    let mut gm: Vec<Mat4> = Vec::with_capacity(35);
    for p in &rp {
        let yaw = 60.0 + r.normal(50.0);
        let tilt = r.normal(16.0);
        gm.push(
            Mat4::t(p[0], p[1], p[2])
                .mul(Mat4::r(yaw, 2))
                .mul(Mat4::r(tilt, 1))
                .mul(Mat4::s(1.15, 1.15, 1.15)),
        );
    }
    instances("gullflock", &gull_src, &gm, &mut g, None);
    let mut out = c.to_parts();
    out.extend(g.to_parts());
    out
}
