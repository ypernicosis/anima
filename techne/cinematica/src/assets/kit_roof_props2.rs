//! Kinds do kit de telhado (parte 2): ar-condicionado, aberturas, exaustão, casa de máquinas e
//! entulho. Port fiel de `source/assets/kit_roof.py`.

use super::kr_core::*;
use crate::math::*;
use crate::mesh::{Builder, Mat4};
use serde_json::Value;

// ================================================================ ar-condicionado

pub fn rtu(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = pf(p, "w", 2.2);
    let d = pf(p, "d", 4.6);
    let h = pf(p, "h", 1.6);
    let fans = psz(p, "fans", 2).max(1);
    let mat_case = ps(p, "mat_case", "metal_white");
    let mat_trim = ps(p, "mat_trim", GALV);
    let mut rot: Vec<RotorPart> = Vec::new();
    let x = w / 2.0;
    let y = d / 2.0;
    let zc = 0.3f32;
    mb.boxm(
        [-x + 0.05, -y + 0.05, 0.0],
        [x - 0.05, y - 0.05, zc],
        "metal_galv_dirty",
        0.01,
        None,
        None,
        "",
    );
    mb.boxm(
        [-x - 0.25, -y - 0.25, -0.01],
        [x + 0.25, y + 0.25, 0.035],
        "roof_membrane_grey",
        0.015,
        None,
        None,
        "",
    );
    mb.boxm(
        [-x - 0.03, -y - 0.03, zc],
        [x + 0.03, y + 0.03, zc + 0.13],
        &mat_trim,
        0.012,
        None,
        None,
        "",
    );
    for yy in [-0.5f32, 0.5] {
        for s in [-1.0f32, 1.0] {
            mb.boxm(
                [s * (x + 0.032) - 0.004, yy - 0.13, zc + 0.03],
                [s * (x + 0.032) + 0.004, yy + 0.13, zc + 0.1],
                DARK,
                0.0,
                None,
                None,
                "",
            );
        }
    }
    let z0 = zc + 0.13;
    let yc = y - d * 0.42;
    mb.boxm(
        [-x + 0.05, -y + 0.05, z0],
        [x - 0.05, y - 0.05, h - 0.03],
        DARK,
        0.0,
        None,
        None,
        "",
    );
    for s in ['x', 'X', 'y', 'Y'] {
        let (f, lu, lv) = bf([-x, -y, z0], [x, y, h], s);
        if s == 'x' || s == 'X' {
            let (a, b) = if s == 'x' {
                (0.0f32, d * 0.42)
            } else {
                (d * 0.58, d)
            };
            let mut lo = LouvreOpt::default_dark();
            lo.depth = 0.05;
            lo.th = 0.006;
            lo.ang = 32.0;
            lo.back = true;
            lo.back_d = 0.04;
            lo.broken = 0.01;
            louvre(
                mb,
                (f.mul(tmat(a + 0.06, 0.08, -0.015)), b - a - 0.12, lv - 0.2),
                ((lv - 0.2) / 0.06) as i32 as usize,
                &lo,
            );
            frame_rect(
                mb,
                (f.mul(tmat(a, 0.0, 0.0)), b - a, lv),
                0.07,
                &mat_case,
                0.012,
                0.006,
                0.05,
            );
            let (c0, c1) = if s == 'x' { (b, lu) } else { (0.0, a) };
            let m = ((py_round((c1 - c0) / 0.85) as i32).max(2)) as usize;
            panels(
                mb,
                (f.mul(tmat(c0, 0.0, -0.03)), c1 - c0, lv),
                m,
                1,
                &mat_case,
                &PanelOpt {
                    th: 0.035,
                    drop: 0.12,
                    mat2: Some("metal_galv".to_string()),
                    ..Default::default()
                },
            );
            for k in 0..m {
                handle(
                    mb,
                    f.mul(tmat(c0, 0.0, 0.005)),
                    (k as f32 + 0.88) * (c1 - c0) / m as f32,
                    lv * 0.5,
                    0.16,
                    "metal_dark",
                    true,
                );
            }
            let mt = ["paint_yellow", "plastic_white", "paint_red"][rr.choice(3)];
            placard(
                mb,
                f.mul(tmat(0.0, 0.0, 0.01)),
                c0 + 0.12,
                lv * 0.65,
                0.2,
                0.14,
                mt,
            );
        } else {
            panels(
                mb,
                (f.mul(tmat(0.0, 0.0, -0.03)), lu, lv),
                2,
                1,
                &mat_case,
                &PanelOpt {
                    th: 0.035,
                    ..Default::default()
                },
            );
        }
    }
    panels(
        mb,
        bf([-x - 0.02, -y - 0.02, 0.0], [x + 0.02, yc, h - 0.01], 'Z'),
        1,
        (((yc + y) / 0.9) as i32).max(2) as usize,
        &mat_case,
        &PanelOpt {
            th: 0.03,
            drop: 0.1,
            mat2: Some("metal_galv".to_string()),
            ..Default::default()
        },
    );
    panels(
        mb,
        bf([-x - 0.02, yc, 0.0], [x + 0.02, y + 0.02, h - 0.01], 'Z'),
        1,
        fans,
        &mat_case,
        &PanelOpt {
            th: 0.022,
            ..Default::default()
        },
    );
    // re-apply the max(2, ...) of the python call (linspace count)
    let seam_n = ((yc + y) / 0.9) as i32;
    let seam_n = seam_n.max(2) as usize;
    for yy in linspace_f32(-y, yc, seam_n + 1) {
        mb.boxm(
            [-x - 0.025, yy - 0.02, h + 0.012],
            [x + 0.025, yy + 0.02, h + 0.05],
            &mat_case,
            0.008,
            None,
            None,
            "",
        );
    }
    let r = (w * 0.38).min((y - yc) / fans as f32 * 0.42);
    for k in 0..fans {
        add_fan(
            mb,
            &mut rot,
            rr,
            [
                0.0,
                yc + (y - yc) * (k as f32 + 0.5) / fans as f32,
                h + 0.006,
            ],
            r,
            0.16,
            5,
            None,
            true,
            &mat_trim,
            "metal_alu",
            true,
            0.55,
        );
    }
    let hd = 0.62f32;
    let zt = h - 0.08;
    let zb = h * 0.45;
    for s in [-1.0f32, 1.0] {
        let v = [
            [s * (x - 0.12), -y, zb],
            [s * (x - 0.12), -y, zt],
            [s * (x - 0.12), -y - hd, zt - 0.28],
            [s * (x - 0.12), -y - hd, zb + 0.1],
        ];
        let v2: Vec<V3> = v.iter().map(|q| [q[0] - s * 0.02, q[1], q[2]]).collect();
        let q: Vec<u32> = if s < 0.0 {
            vec![0, 1, 2, 3]
        } else {
            vec![3, 2, 1, 0]
        };
        let mut qr = q.clone();
        qr.reverse();
        mb.add(v.to_vec(), vec![qr], &mat_case, None, None, false);
        mb.add(v2, vec![q], &mat_case, None, None, false);
    }
    let w_ = x - 0.12;
    let (f, lu, lv) = face(
        [-w_, -y - hd, zt - 0.28],
        [2.0 * w_, 0.0, 0.0],
        [0.0, hd, 0.28],
    );
    mb.boxm(
        [-0.03, -0.03, 0.0],
        [lu + 0.03, lv, 0.02],
        &mat_case,
        0.004,
        Some(f),
        None,
        "",
    );
    mb.boxm(
        [-w_, -y - hd - 0.01, zt - 0.4],
        [w_, -y - hd + 0.01, zt - 0.27],
        &mat_case,
        0.0,
        None,
        None,
        "",
    );
    let mut lo = LouvreOpt::new("metal_galv_dirty");
    lo.depth = 0.09;
    lo.th = 0.008;
    lo.ang = 40.0;
    lo.back_d = 0.12;
    louvre(
        mb,
        face(
            [-w_ + 0.02, -y - hd, zb + 0.1],
            [2.0 * w_ - 0.04, 0.0, 0.0],
            [0.0, 0.0, zt - 0.5 - zb],
        ),
        9,
        &lo,
    );
    pipe(
        mb,
        &[
            [x + 0.02, -y * 0.2, z0 + 0.3],
            [x + 0.22, -y * 0.2, z0 + 0.3],
            [x + 0.22, -y * 0.2, 0.08],
            [x + 0.22, y + 0.5, 0.08],
        ],
        0.03,
        "paint_yellow",
        8,
        2.6,
        None,
        false,
    );
    valve(
        mb,
        [x + 0.22, -y * 0.2, z0 + 0.05],
        [0.0, 0.0, 1.0],
        0.028,
        "metal_dark",
        "paint_red",
        [1.0, 0.0, 0.0],
    );
    pipe(
        mb,
        &[
            [x + 0.02, y * 0.1, z0 + 0.1],
            [x + 0.12, y * 0.1, z0 + 0.1],
            [x + 0.12, y * 0.1, zc * 0.5],
            [x + 0.6, y * 0.1, 0.03],
        ],
        0.022,
        "plastic_white",
        8,
        2.6,
        None,
        false,
    );
    let (f, lu, lv) = bf([-x, -y, z0], [x, y, h], 'x');
    mb.boxm(
        [lu * 0.46, lv * 0.35, 0.0],
        [lu * 0.46 + 0.3, lv * 0.35 + 0.42, 0.16],
        "metal_grey",
        0.012,
        Some(f),
        None,
        "",
    );
    let pts = vec![
        f.point([lu * 0.46 + 0.15, lv * 0.35, 0.08]),
        f.point([lu * 0.46 + 0.15, -z0 + 0.03, 0.08]),
        f.point([lu * 0.46 - 0.8, -z0 + 0.03, 0.5]),
    ];
    mb.tube(&pts, 0.02, "metal_dark", 6, Some(0.06), true, None);
    for sx in [-1.0f32, 1.0] {
        for yy in [-y * 0.85, y * 0.85] {
            mb.cyl(
                [sx * (x + 0.03), yy, zc + 0.07],
                [sx * (x + 0.09), yy, zc + 0.07],
                0.035,
                "metal_dark",
                8,
                None,
                true,
                None,
                true,
            );
        }
    }
    rot
}

pub fn condenser(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = pf(p, "w", 0.95);
    let h = pf(p, "h", 1.0);
    let mat_case = ps(p, "mat_case", "metal_white");
    let mut rot: Vec<RotorPart> = Vec::new();
    let x = w / 2.0;
    mb.boxm(
        [-x - 0.12, -x - 0.12, -0.02],
        [x + 0.12, x + 0.12, 0.09],
        "concrete_dirty",
        0.02,
        None,
        None,
        "",
    );
    mb.boxm(
        [-x, -x, 0.09],
        [x, x, 0.18],
        &mat_case,
        0.015,
        None,
        None,
        "",
    );
    mb.boxm(
        [-x + 0.07, -x + 0.07, 0.18],
        [x - 0.07, x - 0.07, h - 0.1],
        DARK,
        0.0,
        None,
        None,
        "",
    );
    for s in ['x', 'X', 'y', 'Y'] {
        let (f, _, _) = bf([-x, -x, 0.18], [x, x, h - 0.12], s);
        let mut lo = LouvreOpt::new(&mat_case);
        lo.depth = 0.035;
        lo.th = 0.005;
        lo.ang = 38.0;
        lo.back = false;
        lo.broken = 0.015;
        louvre(
            mb,
            (f.mul(tmat(0.06, 0.0, -0.01)), w - 0.12, h - 0.3),
            ((h - 0.3) / 0.055) as i32 as usize,
            &lo,
        );
    }
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            mb.cbox(
                [sx * (x - 0.04), sy * (x - 0.04), h / 2.0 + 0.03],
                [0.09, 0.09, h - 0.24],
                &mat_case,
                0.02,
                0.0,
                None,
                "",
            );
        }
    }
    mb.boxm(
        [-x - 0.01, -x - 0.01, h - 0.13],
        [x + 0.01, x + 0.01, h],
        &mat_case,
        0.025,
        None,
        None,
        "",
    );
    add_fan(
        mb,
        &mut rot,
        rr,
        [0.0, 0.0, h - 0.012],
        x * 0.8,
        0.07,
        4,
        None,
        true,
        "metal_dark",
        "metal_grey",
        false,
        0.62,
    );
    pipe(
        mb,
        &[
            [x, 0.1, 0.3],
            [x + 0.16, 0.1, 0.3],
            [x + 0.16, 0.1, 0.05],
            [x + 0.16, 1.1, 0.05],
        ],
        0.03,
        "rubber_black",
        8,
        2.6,
        None,
        false,
    );
    pipe(
        mb,
        &[
            [x, 0.22, 0.26],
            [x + 0.1, 0.22, 0.26],
            [x + 0.1, 0.22, 0.04],
            [x + 0.1, 1.1, 0.04],
        ],
        0.012,
        "metal_rust",
        6,
        2.6,
        None,
        false,
    );
    mb.boxm(
        [x, -0.2, 0.4],
        [x + 0.07, 0.04, 0.72],
        "metal_grey",
        0.01,
        None,
        None,
        "",
    );
    rot
}

pub fn split_unit(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let _ = rr;
    let w = pf(p, "w", 0.95);
    let d = pf(p, "d", 0.38);
    let h = pf(p, "h", 0.75);
    let mat_case = ps(p, "mat_case", "metal_white");
    let x = w / 2.0;
    let y = d / 2.0;
    for s in [-1.0f32, 1.0] {
        mb.boxm(
            [s * x * 0.6 - 0.035, -y - 0.06, 0.0],
            [s * x * 0.6 + 0.035, y + 0.06, 0.1],
            "rubber_black",
            0.012,
            None,
            None,
            "",
        );
    }
    let z = 0.1f32;
    mb.boxm([-x, -y, z], [x, y, z + h], &mat_case, 0.02, None, None, "");
    let r = (h * 0.43).min(w * 0.34);
    let c = [-x + r + 0.07, -y, z + h / 2.0];
    let f = tmat(c[0], c[1], c[2]).mul(rmat(90.0, 0));
    lathe(
        mb,
        &[
            (r + 0.03, 0.0),
            (r + 0.03, 0.018),
            (r, 0.018),
            (r - 0.01, 0.0),
        ],
        &mat_case,
        28,
        Some(f),
    );
    lathe(mb, &[(r, 0.002), (0.0, 0.002)], DARK, 28, Some(f));
    let mut b = Builder::new("bl");
    b.boxm(
        [0.04, -0.07, 0.0],
        [r * 0.9, 0.07, 0.006],
        "metal_grey",
        0.0,
        Some(rmat(16.0, 0)),
        None,
        "",
    );
    let ms: Vec<Mat4> = (0..3)
        .map(|k| {
            f.mul(tmat(0.0, 0.0, 0.006))
                .mul(rmat(k as f32 * 120.0 + 20.0, 2))
        })
        .collect();
    copies(mb, &b, &ms);
    for k in 1..7 {
        torus(
            mb,
            [0.0, 0.0, 0.0],
            r * k as f32 / 6.0,
            0.0045,
            "metal_dark",
            24,
            4,
            Some(f.mul(tmat(0.0, 0.0, 0.024))),
        );
    }
    for k in 0..4 {
        let (ax, ay) = q_at(k as f32 * 45.0, -r);
        let (bx, by) = q_at(k as f32 * 45.0, r);
        mb.cyl(
            f.point([ax, ay, 0.02]),
            f.point([bx, by, 0.02]),
            0.004,
            "metal_dark",
            4,
            None,
            true,
            None,
            true,
        );
    }
    let mut lo = LouvreOpt::default_dark();
    lo.depth = 0.02;
    lo.th = 0.004;
    lo.ang = 40.0;
    lo.back_d = -0.002;
    lo.broken = 0.02;
    louvre(
        mb,
        bf([-x, -y, z + 0.05], [x, y, z + h - 0.05], 'x'),
        12,
        &lo,
    );
    let (g, _, _) = bf([-x, -y, z], [x, y, z + h], 'X');
    mb.boxm(
        [0.06, 0.1, 0.0],
        [d - 0.06, h * 0.6, 0.05],
        &mat_case,
        0.012,
        Some(g),
        None,
        "",
    );
    pipe(
        mb,
        &[
            [x + 0.05, 0.0, z + 0.22],
            [x + 0.16, 0.0, z + 0.2],
            [x + 0.16, 0.0, 0.04],
            [x + 0.16, 0.9, 0.04],
        ],
        0.022,
        "rubber_black",
        8,
        2.6,
        None,
        false,
    );
    Vec::new()
}

pub fn window_ac(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = pf(p, "w", 0.66);
    let d = pf(p, "d", 0.55);
    let h = pf(p, "h", 0.42);
    let mat_case = popt_s(p, "mat_case").filter(|s| !s.is_empty());
    let mt = match mat_case {
        Some(m) => m,
        None => ["metal_white", "stucco_cream", "metal_grey"][rr.integers(0, 3)].to_string(),
    };
    let rot_x = rr.uniform(1.5, 4.0);
    let m = rmat(rot_x, 0).mul(tmat(0.0, 0.0, 0.02));
    let x = w / 2.0;
    mb.boxm([-x, -d, 0.0], [x, 0.06, h], &mt, 0.015, Some(m), None, "");
    let (bfy, _, _) = bf([-x, -d, 0.0], [x, 0.0, h], 'y');
    let f = m.mul(bfy);
    frame_rect(mb, (f, w, h), 0.035, &mt, 0.012, 0.006, 0.01);
    let mut lo = LouvreOpt::default_dark();
    lo.depth = 0.02;
    lo.th = 0.004;
    lo.ang = 35.0;
    lo.back_d = 0.006;
    lo.broken = 0.03;
    louvre(
        mb,
        (f.mul(tmat(0.04, 0.04, 0.01)), w - 0.08, h - 0.08),
        14,
        &lo,
    );
    for s in ['x', 'X'] {
        let (bfs, _, _) = bf([-x, -d, 0.0], [x, 0.0, h], s);
        let g = m.mul(bfs);
        let u = if s == 'X' { 0.06 } else { d - 0.06 - d * 0.45 };
        let mut los = LouvreOpt::new(&mt);
        los.depth = 0.02;
        los.th = 0.004;
        los.ang = 40.0;
        los.back_d = 0.004;
        los.broken = 0.0;
        louvre(
            mb,
            (g.mul(tmat(u, h * 0.28, 0.006)), d * 0.45, h * 0.5),
            8,
            &los,
        );
    }
    mb.boxm(
        [-x - 0.18, -0.02, 0.0],
        [-x, 0.0, h + 0.03],
        "plastic_white",
        0.0,
        Some(m),
        None,
        "",
    );
    mb.boxm(
        [x, -0.02, 0.0],
        [x + 0.18, 0.0, h + 0.03],
        "plastic_white",
        0.0,
        Some(m),
        None,
        "",
    );
    for s in [-1.0f32, 1.0] {
        mb.beam(
            [s * x * 0.7, 0.04, -0.01],
            [s * x * 0.7, -d * 0.8, -0.02],
            0.03,
            0.03,
            "metal_dark",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        mb.beam(
            [s * x * 0.7, 0.04, -0.42],
            [s * x * 0.7, -d * 0.75, -0.03],
            0.022,
            0.022,
            "metal_dark",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    if rr.random() < 0.4 {
        let a = rr.uniform(-6.0, 6.0);
        mb.boxm(
            [-x * 0.9, -d * 0.95, h],
            [x * 0.6, -0.05, h + 0.02],
            "kit_board",
            0.003,
            Some(m.mul(rmat(a, 2))),
            None,
            "",
        );
    }
    Vec::new()
}

pub fn ac_pad(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = pf(p, "w", 2.4);
    let d = pf(p, "d", 2.4);
    // Python: max(2, int(d/.8)) calculado em double — 2.4/0.8 = 2.9999999999999996 → 2 tábuas.
    let ny = ((pfd(p, "d", 2.4) / 0.8) as i32).max(2) as usize;
    for yy in linspace_f32(-d / 2.0 + 0.1, d / 2.0 - 0.1, ny) {
        let u1 = rr.uniform(-0.06, 0.06);
        let u2 = rr.uniform(-0.06, 0.06);
        mb.boxm(
            [-w / 2.0 + u1, yy - 0.09, 0.0],
            [w / 2.0 + u2, yy + 0.09, 0.16],
            "kit_board",
            0.015,
            None,
            None,
            "",
        );
    }
    for x in [-w * 0.36, w * 0.36] {
        mb.ibeam(
            [x, -d / 2.0, 0.24],
            [x, d / 2.0, 0.24],
            0.12,
            0.16,
            "metal_rust",
            0.012,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    Vec::new()
}

// ================================================================ aberturas e ventilações

pub fn skylight_ridge(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = pf(p, "w", 2.2);
    let d = pf(p, "d", 4.5);
    let h = pf(p, "h", 0.95);
    let mat_bar = ps(p, "mat_bar", "metal_galv_dirty");
    curb(mb, w, d, 0.35, "metal_galv_dirty");
    let z = 0.37f32;
    let x = w / 2.0;
    let y = d / 2.0;
    let nv = ((d / 0.6) as i32).max(3) as usize;
    glazed(
        mb,
        [[x, -y, z], [x, y, z], [0.0, y, h], [0.0, -y, h]],
        nv,
        2,
        &mat_bar,
        rr,
        0.05,
    );
    glazed(
        mb,
        [[-x, y, z], [-x, -y, z], [0.0, -y, h], [0.0, y, h]],
        nv,
        2,
        &mat_bar,
        rr,
        0.05,
    );
    for s in [-1.0f32, 1.0] {
        let v = [[-x, s * y, z], [x, s * y, z], [0.0, s * y, h]];
        let face = if s < 0.0 {
            vec![0, 1, 2]
        } else {
            vec![2, 1, 0]
        };
        mb.add(v.to_vec(), vec![face], "glass_skylight", None, None, false);
        let off = [0.0, s * 0.015, 0.0];
        for (a, b) in [
            (v[0], v[2]),
            (v[1], v[2]),
            (v[0], v[1]),
            ([0.0, s * y, z], v[2]),
        ] {
            mb.beam(
                add(a, off),
                add(b, off),
                0.06,
                0.05,
                &mat_bar,
                [0.0, s, 0.0],
                0.0,
                None,
            );
        }
    }
    mb.cyl(
        [0.0, -y - 0.04, h + 0.02],
        [0.0, y + 0.04, h + 0.02],
        0.05,
        &mat_bar,
        10,
        None,
        true,
        None,
        true,
    );
    for yy in linspace_f32(-y * 0.6, y * 0.6, 2) {
        lathe(
            mb,
            &[
                (0.07, 0.0),
                (0.07, 0.14),
                (0.14, 0.14),
                (0.14, 0.17),
                (0.0, 0.24),
            ],
            &mat_bar,
            12,
            Some(tmat(0.0, yy, h + 0.03)),
        );
    }
    Vec::new()
}

pub fn skylight_pyramid(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = pf(p, "w", 2.0);
    let d = {
        let v = pf(p, "d", 0.0);
        if v != 0.0 {
            v
        } else {
            w
        }
    };
    let h = pf(p, "h", 0.9);
    let mat_bar = ps(p, "mat_bar", "metal_alu");
    curb(mb, w, d, 0.32, "metal_galv_dirty");
    let x = w / 2.0;
    let y = d / 2.0;
    let z = 0.34f32;
    let c = [[-x, -y, z], [x, -y, z], [x, y, z], [-x, y, z]];
    let e = 0.04f32;
    let t = [[-e, -e, h], [e, -e, h], [e, e, h], [-e, e, h]];
    for k in 0..4 {
        glazed(
            mb,
            [c[k], c[(k + 1) % 4], t[(k + 1) % 4], t[k]],
            2,
            2,
            &mat_bar,
            rr,
            0.045,
        );
    }
    lathe(
        mb,
        &[(0.09, 0.0), (0.09, 0.03), (0.0, 0.06)],
        &mat_bar,
        10,
        Some(tmat(0.0, 0.0, h)),
    );
    Vec::new()
}

pub fn hatch(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let _ = rr;
    let w = pf(p, "w", 1.0);
    let d = pf(p, "d", 1.2);
    let open = pb(p, "open", false);
    let mat = ps(p, "mat", "metal_galv_dirty");
    curb(mb, w, d, 0.32, &mat);
    let m = tmat(0.0, d / 2.0, 0.33)
        .mul(rmat(if open { -68.0 } else { 0.0 }, 0))
        .mul(tmat(0.0, -d / 2.0, 0.0));
    mb.boxm(
        [-w / 2.0 - 0.05, -d / 2.0 - 0.05, 0.0],
        [w / 2.0 + 0.05, d / 2.0 + 0.05, 0.07],
        &mat,
        0.02,
        Some(m),
        None,
        "",
    );
    for x in [-w * 0.2, w * 0.2] {
        mb.boxm(
            [x - 0.02, -d / 2.0, 0.07],
            [x + 0.02, d / 2.0, 0.09],
            &mat,
            0.006,
            Some(m),
            None,
            "",
        );
        mb.cyl(
            [x - 0.08, d / 2.0 + 0.05, 0.35],
            [x + 0.08, d / 2.0 + 0.05, 0.35],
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
        mb,
        m.mul(tmat(0.0, 0.0, 0.07)),
        0.0,
        -d * 0.38,
        0.2,
        "metal_dark",
        false,
    );
    if open {
        mb.boxm(
            [-w / 2.0 + 0.06, -d / 2.0 + 0.06, 0.30],
            [w / 2.0 - 0.06, d / 2.0 - 0.06, 0.325],
            DARK,
            0.0,
            None,
            None,
            "",
        );
        mb.cyl(
            [w / 2.0 - 0.05, 0.0, 0.3],
            m.point([w / 2.0 - 0.05, 0.0, 0.0]),
            0.012,
            GALV,
            6,
            None,
            true,
            None,
            true,
        );
    }
    for s in [-1.0f32, 1.0] {
        mb.cyl(
            [s * w * 0.3, -d / 2.0 - 0.08, 0.0],
            [s * w * 0.3, -d / 2.0 - 0.08, 1.15],
            0.02,
            "paint_yellow",
            8,
            None,
            true,
            None,
            true,
        );
    }
    Vec::new()
}

pub fn vent_goose(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let _ = rr;
    let r = pf(p, "r", 0.16);
    let h = pf(p, "h", 1.0);
    let mat = ps(p, "mat", GALV);
    lathe(
        mb,
        &[
            (r * 2.6, 0.0),
            (r * 2.6, 0.02),
            (r * 1.15, 0.1),
            (r * 1.15, 0.16),
            (r, 0.16),
        ],
        "metal_galv_dirty",
        18,
        None,
    );
    let bb = r * 2.0;
    let mut ppts: Vec<V3> = vec![[0.0, 0.0, 0.0], [0.0, 0.0, h]];
    for a in linspace_f32(0.3, std::f32::consts::PI, 9) {
        ppts.push([0.0, -bb + bb * a.cos(), h + bb * a.sin()]);
    }
    ppts.push([0.0, -2.0 * bb, h - r * 1.2]);
    mb.tube(&ppts, r, &mat, 18, Some(0.01), true, None);
    for k in [1usize, 4, 7] {
        let pp = ppts[k];
        let qq = ppts[k + 1];
        let m = facing(pp, sub(qq, pp));
        lathe(
            mb,
            &[
                (r, -0.018),
                (r * 1.06, -0.018),
                (r * 1.06, 0.018),
                (r, 0.018),
            ],
            &mat,
            18,
            Some(m),
        );
    }
    let e = *ppts.last().unwrap();
    lathe(
        mb,
        &[(0.0, -0.004), (r * 0.95, -0.004)],
        DARK,
        16,
        Some(tv(e)),
    );
    lathe(
        mb,
        &[
            (r * 1.0, -0.01),
            (r * 1.12, -0.01),
            (r * 1.12, 0.04),
            (r, 0.04),
        ],
        &mat,
        18,
        Some(tv(e)),
    );
    Vec::new()
}

pub fn vent_mushroom(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let _ = rr;
    let r = pf(p, "r", 0.35);
    let h = pf(p, "h", 0.7);
    let mat = ps(p, "mat", GALV);
    mb.boxm(
        [-r, -r, -0.01],
        [r, r, 0.22],
        "metal_galv_dirty",
        0.015,
        None,
        None,
        "",
    );
    mb.boxm(
        [-r * 1.5, -r * 1.5, -0.01],
        [r * 1.5, r * 1.5, 0.025],
        "roof_tar",
        0.01,
        None,
        None,
        "",
    );
    lathe(
        mb,
        &[(r * 0.75, 0.2), (r * 0.62, 0.3), (r * 0.62, h * 0.7)],
        &mat,
        24,
        None,
    );
    for k in 0..6 {
        mb.cyl(
            p_at(k as f32 * 60.0, r * 0.66, h * 0.5),
            p_at(k as f32 * 60.0, r * 0.9, h * 0.74),
            0.01,
            &mat,
            5,
            None,
            true,
            None,
            true,
        );
    }
    lathe(
        mb,
        &[
            (0.0, h * 0.62),
            (r * 1.22, h * 0.60),
            (r * 1.28, h * 0.60),
            (r * 1.3, h * 0.68),
            (r * 1.1, h * 0.83),
            (r * 0.65, h * 0.95),
            (0.0, h),
        ],
        &mat,
        28,
        None,
    );
    torus(mb, [0.0, 0.0, h * 0.62], r * 1.29, 0.012, &mat, 28, 5, None);
    let pts: Vec<V3> = (0..6)
        .map(|k| p_at(k as f32 * 60.0, r * 0.9, h * 0.89))
        .collect();
    bolts(mb, &pts, [0.0, 0.0, 1.0], 0.012, "metal_dark");
    Vec::new()
}

pub fn vent_pipe(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let r = pf(p, "r", 0.06);
    let h = pf(p, "h", 0.9);
    let mat = ps(p, "mat", "metal_rust_dark");
    lathe(
        mb,
        &[
            (r * 3.2, 0.0),
            (r * 3.2, 0.012),
            (r * 1.5, 0.06),
            (r * 1.2, 0.22),
            (r, 0.24),
        ],
        "roof_tar",
        14,
        None,
    );
    let ex = rr.normal(0.02);
    let ey = rr.normal(0.02);
    let e = [ex, ey, h];
    mb.cyl([0.0, 0.0, 0.0], e, r, &mat, 14, None, false, None, true);
    lathe(
        mb,
        &[
            (r, -0.05),
            (r * 1.18, -0.05),
            (r * 1.18, 0.0),
            (r * 0.8, 0.0),
            (r * 0.8, -0.1),
        ],
        &mat,
        14,
        Some(tv(e)),
    );
    lathe(mb, &[(r * 0.8, -0.09), (0.0, -0.09)], DARK, 14, Some(tv(e)));
    Vec::new()
}

pub fn turbine(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let _ = rr;
    let r = pf(p, "r", 0.28);
    let h = pf(p, "h", 0.8);
    let mat = ps(p, "mat", "metal_alu");
    lathe(
        mb,
        &[
            (r * 1.7, 0.0),
            (r * 1.7, 0.02),
            (r * 0.9, 0.12),
            (r * 0.75, 0.16),
            (r * 0.75, h * 0.45),
        ],
        GALV,
        20,
        None,
    );
    let mut b = Builder::new("turb");
    let hh = r * 1.3;
    let mut v = Builder::new("vane");
    let ts = linspace_f32(-1.1, 1.1, 8);
    let tw = 0.22f32;
    let mut verts: Vec<V3> = Vec::with_capacity(16);
    let cs: Vec<f32> = ts.iter().map(|&t| r * t.cos() * 1.05 + r * 0.12).collect();
    let zs: Vec<f32> = ts
        .iter()
        .map(|&t| hh / 2.0 + hh / 2.0 * t.sin() / 1.1f32.sin())
        .collect();
    for i in 0..8 {
        verts.push([cs[i], 0.0, zs[i]]);
    }
    for i in 0..8 {
        verts.push([cs[i] * tw.cos() * 0.94, cs[i] * tw.sin() * 0.94, zs[i]]);
    }
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for i in 0..7 {
        faces.push(vec![i as u32, i as u32 + 8, i as u32 + 9, i as u32 + 1]);
    }
    v.add(verts.clone(), faces.clone(), &mat, None, None, true);
    let verts2: Vec<V3> = verts.iter().map(|q| sub(*q, [0.004, 0.0, 0.0])).collect();
    let faces2: Vec<Vec<u32>> = faces
        .iter()
        .map(|f| f.iter().rev().copied().collect())
        .collect();
    v.add(verts2, faces2, &mat, None, None, true);
    let ms: Vec<Mat4> = (0..24).map(|k| rmat(k as f32 * 360.0 / 24.0, 2)).collect();
    copies(&mut b, &v, &ms);
    lathe(
        &mut b,
        &[
            (0.0, hh - 0.01),
            (r * 0.62, hh - 0.01),
            (r * 0.62, hh + 0.02),
            (r * 0.2, hh + 0.06),
            (0.0, hh + 0.07),
        ],
        &mat,
        20,
        None,
    );
    lathe(
        &mut b,
        &[(r * 0.7, -0.02), (r * 0.72, 0.03), (r * 0.6, 0.03)],
        &mat,
        20,
        None,
    );
    lathe(&mut b, &[(r * 0.5, 0.0), (r * 0.5, hh)], DARK, 12, None);
    vec![RotorPart {
        builder: b,
        matrix: tmat(0.0, 0.0, h * 0.45 + 0.03),
        spin: Some((48.0, 3)),
    }]
}

pub fn stack(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let r = pf(p, "r", 0.42);
    let h = pf(p, "h", 2.6);
    let n = psz(p, "n", 3).max(1);
    let mat = ps(p, "mat", GALV);
    let gap = r * 2.75;
    let l = gap * (n as f32 - 1.0) + r * 3.2;
    mb.boxm(
        [-l / 2.0, -r * 1.5, -0.01],
        [l / 2.0, r * 1.5, 0.28],
        "concrete_dirty",
        0.025,
        None,
        None,
        "",
    );
    mb.boxm(
        [-l / 2.0 - 0.05, -r * 1.5 - 0.05, 0.24],
        [l / 2.0 + 0.05, r * 1.5 + 0.05, 0.3],
        "metal_galv_dirty",
        0.01,
        None,
        None,
        "",
    );
    for k in 0..n {
        let x = (k as f32 - (n as f32 - 1.0) / 2.0) * gap;
        let hh = h * rr.uniform(0.96, 1.04);
        let m = tmat(x, 0.0, 0.3);
        let mut z = 0.0f32;
        lathe(
            mb,
            &[
                (r * 1.35, 0.0),
                (r * 1.35, 0.03),
                (r * 1.08, 0.12),
                (r, 0.12),
            ],
            &mat,
            28,
            Some(m),
        );
        let nc = ((hh / 0.9) as i32).max(2) as usize;
        for q in 0..nc {
            lathe(
                mb,
                &[(r, z), (r + 0.002 * q as f32, z + hh / nc as f32)],
                &mat,
                28,
                Some(m),
            );
            z += hh / nc as f32;
            lathe(
                mb,
                &[
                    (r, z - 0.03),
                    (r + 0.03, z - 0.03),
                    (r + 0.03, z + 0.03),
                    (r, z + 0.03),
                ],
                &mat,
                28,
                Some(m),
            );
        }
        lathe(
            mb,
            &[
                (r + 0.03, z - 0.02),
                (r + 0.07, z - 0.02),
                (r + 0.07, z + 0.02),
                (r - 0.03, z + 0.02),
                (r - 0.05, z - 0.5),
            ],
            &mat,
            28,
            Some(m),
        );
        lathe(
            mb,
            &[(r - 0.04, z - 0.45), (0.0, z - 0.45)],
            DARK,
            24,
            Some(m),
        );
        for a in 0..4 {
            let (qx, qy) = q_at(a as f32 * 90.0 + 45.0, r * 0.97);
            let (qx2, qy2) = q_at(a as f32 * 90.0 + 45.0, r * 1.0);
            mb.cyl(
                m.point([qx, qy, z - 0.1]),
                m.point([qx2, qy2, z + r * 0.75]),
                0.016,
                &mat,
                6,
                None,
                true,
                None,
                true,
            );
        }
        lathe(
            mb,
            &[
                (0.0, z + r * 0.62),
                (r * 1.32, z + r * 0.62),
                (r * 1.35, z + r * 0.64),
                (r * 1.3, z + r * 0.72),
                (r * 0.5, z + r * 1.0),
                (0.0, z + r * 1.08),
            ],
            &mat,
            28,
            Some(m),
        );
    }
    for z in [h * 0.45, h * 0.82] {
        mb.beam(
            [-l / 2.0 + r * 0.6, r + 0.06, z],
            [l / 2.0 - r * 0.6, r + 0.06, z],
            0.06,
            0.06,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        mb.beam(
            [-l / 2.0 + r * 0.6, -r - 0.06, z],
            [l / 2.0 - r * 0.6, -r - 0.06, z],
            0.06,
            0.06,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    for s in [-1.0f32, 1.0] {
        mb.beam(
            [s * (l / 2.0 - r * 0.7), r + 0.06, 0.28],
            [s * (l / 2.0 - r * 0.7), r + 0.06, h * 0.85],
            0.06,
            0.06,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        mb.cyl(
            [s * (l / 2.0 - r * 0.7), r + 0.06, h * 0.8],
            [s * (l / 2.0 - r * 0.5), r + 1.2, 0.02],
            0.022,
            "metal_rust",
            6,
            None,
            true,
            None,
            true,
        );
    }
    Vec::new()
}

pub fn exhaust_hood(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let _ = rr;
    let w = pf(p, "w", 1.3);
    let d = pf(p, "d", 1.5);
    let h = pf(p, "h", 1.5);
    let mat = ps(p, "mat", GALV);
    curb(mb, w * 0.8, d * 0.8, 0.3, "metal_galv_dirty");
    mb.boxm(
        [-w * 0.34, -d * 0.34, 0.3],
        [w * 0.34, d * 0.34, h * 0.55],
        &mat,
        0.012,
        None,
        None,
        "",
    );
    for z in [0.42, h * 0.5] {
        mb.boxm(
            [-w * 0.38, -d * 0.38, z],
            [w * 0.38, d * 0.38, z + 0.035],
            &mat,
            0.005,
            None,
            None,
            "",
        );
    }
    let z0 = h * 0.55;
    let z1 = h;
    let prof: [[f32; 2]; 7] = [
        [d * 0.5, z0],
        [d * 0.5, z1 - 0.25],
        [d * 0.3, z1],
        [-d * 0.18, z1],
        [-d * 0.62, z0 + (z1 - z0) * 0.55],
        [-d * 0.62, z0 + 0.03],
        [-d * 0.5, z0],
    ];
    let mut hd_mb = Builder::new("hd");
    hd_mb.prism(
        &prof,
        -w / 2.0,
        w / 2.0,
        &mat,
        true,
        true,
        true,
        Some(&mat),
        None,
    );
    let m = Mat4([
        0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
    copies(mb, &hd_mb, &[m]);
    let a = [-w / 2.0 + 0.06, -d * 0.62, z0 + (z1 - z0) * 0.55];
    let bb = [-w / 2.0 + 0.06, -d * 0.18, z1];
    let (f, lu, lv) = face(
        add(a, mul(sub(bb, a), 0.06)),
        [w - 0.12, 0.0, 0.0],
        mul(sub(bb, a), 0.88),
    );
    let mut lo = LouvreOpt::new(&mat);
    lo.depth = 0.06;
    lo.th = 0.006;
    lo.ang = 60.0;
    lo.back_d = 0.02;
    louvre(mb, (f.mul(tmat(0.0, 0.0, 0.03)), lu, lv), 7, &lo);
    frame_rect(mb, (f, lu, lv), 0.04, &mat, 0.05, 0.006, 0.0);
    mb.cyl(
        [w / 2.0, d * 0.1, z0 + 0.28],
        [w / 2.0 + 0.34, d * 0.1, z0 + 0.28],
        0.13,
        "metal_dark",
        14,
        None,
        true,
        None,
        true,
    );
    mb.boxm(
        [w / 2.0, -d * 0.1, z0 + 0.05],
        [w / 2.0 + 0.14, d * 0.3, z0 + 0.16],
        "metal_dark",
        0.01,
        None,
        None,
        "",
    );
    mb.tube(
        &[
            [w / 2.0 + 0.2, d * 0.1, z0 + 0.2],
            [w / 2.0 + 0.25, d * 0.2, 0.4],
            [w / 2.0 + 0.25, d * 0.5, 0.03],
            [w / 2.0 + 0.2, d * 1.0, 0.02],
        ],
        0.014,
        "rubber_black",
        5,
        Some(0.1),
        true,
        None,
    );
    for s in [-1.0f32, 1.0] {
        mb.boxm(
            [s * w * 0.42 - 0.03, -d * 0.42, 0.0],
            [s * w * 0.42 + 0.03, d * 0.42, 0.06],
            "metal_rust_dark",
            0.005,
            None,
            None,
            "",
        );
    }
    Vec::new()
}

pub fn hvac_duct_stub(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let _ = rr;
    let w = pf(p, "w", 0.9);
    let h = pf(p, "h", 1.2);
    let mat = ps(p, "mat", GALV);
    curb(mb, w + 0.1, w + 0.1, 0.25, "metal_galv_dirty");
    mb.boxm(
        [-w / 2.0, -w / 2.0, 0.25],
        [w / 2.0, w / 2.0, h],
        &mat,
        0.01,
        None,
        None,
        "",
    );
    mb.boxm(
        [-w / 2.0 - 0.02, -w / 2.0 - 0.5, h - w * 0.75],
        [w / 2.0 + 0.02, -w / 2.0 + 0.01, h],
        &mat,
        0.01,
        None,
        None,
        "",
    );
    for z in [0.4, h - w * 0.85] {
        mb.boxm(
            [-w / 2.0 - 0.035, -w / 2.0 - 0.035, z],
            [w / 2.0 + 0.035, w / 2.0 + 0.035, z + 0.05],
            &mat,
            0.004,
            None,
            None,
            "",
        );
    }
    let (ff, _, _) = bf(
        [-w / 2.0, -w / 2.0 - 0.5, h - w * 0.75],
        [w / 2.0, 0.0, h],
        'y',
    );
    let mut lo = LouvreOpt::new(&mat);
    lo.depth = 0.07;
    lo.th = 0.006;
    lo.ang = 40.0;
    lo.back_d = 0.03;
    louvre(
        mb,
        (ff.mul(tmat(0.05, 0.05, 0.04)), w - 0.1, w * 0.75 - 0.1),
        8,
        &lo,
    );
    frame_rect(
        mb,
        bf(
            [-w / 2.0 - 0.02, -w / 2.0 - 0.5, h - w * 0.75],
            [w / 2.0 + 0.02, 0.0, h],
            'y',
        ),
        0.045,
        &mat,
        0.06,
        0.006,
        0.0,
    );
    Vec::new()
}

pub fn elec_box(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = pf(p, "w", 0.7);
    let h = pf(p, "h", 1.2);
    let mat = ps(p, "mat", "metal_grey");
    for s in [-1.0f32, 1.0] {
        mb.beam(
            [s * w * 0.4, 0.06, 0.0],
            [s * w * 0.4, 0.06, h + 0.25],
            0.05,
            0.05,
            GALV,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        mb.cbox(
            [s * w * 0.4, 0.06, 0.01],
            [0.16, 0.16, 0.02],
            GALV,
            0.0,
            0.0,
            None,
            "",
        );
    }
    for z in [0.45, h] {
        mb.beam(
            [-w * 0.55, 0.02, z],
            [w * 0.55, 0.02, z],
            0.042,
            0.042,
            GALV,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    mb.boxm(
        [-w / 2.0, -0.24, 0.35],
        [w / 2.0, 0.0, h + 0.12],
        &mat,
        0.015,
        None,
        None,
        "",
    );
    let (fy, _, _) = bf([-w / 2.0, -0.24, 0.35], [w / 2.0, 0.0, h + 0.12], 'y');
    door(
        mb,
        fy,
        0.05,
        0.05,
        w - 0.1,
        h - 0.33,
        &mat,
        true,
        false,
        None,
    );
    placard(
        mb,
        fy.mul(tmat(0.0, 0.0, 0.052)),
        w * 0.35,
        h * 0.5,
        0.18,
        0.16,
        "paint_yellow",
    );
    for k in 0..4 {
        let x = -w * 0.32 + k as f32 * w * 0.21;
        let u = rr.uniform(-0.2, 0.2);
        mb.tube(
            &[
                [x, -0.12, 0.36],
                [x, -0.12, 0.05 + k as f32 * 0.02],
                [x + u, 0.9 + k as f32 * 0.1, 0.03],
            ],
            0.018,
            GALV,
            6,
            Some(0.1),
            true,
            None,
        );
    }
    Vec::new()
}

// ================================================================ bulkhead

pub fn bulkhead(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = pf(p, "w", 3.2);
    let d = pf(p, "d", 4.2);
    let h = pf(p, "h", 2.9);
    let mat_wall = ps(p, "mat_wall", "brick_tan");
    let mat_cap = ps(p, "mat_cap", "limestone");
    let mat_roof = ps(p, "mat_roof", "roof_silver");
    let door_mat = ps(p, "door_mat", "metal_grey");
    let x = w / 2.0;
    let y = d / 2.0;
    let dw = 1.0f32;
    let dh = 2.1f32;
    mb.boxm(
        [-x, -y, -0.02],
        [-dw / 2.0 - 0.08, y, h],
        &mat_wall,
        0.0,
        None,
        None,
        "",
    );
    mb.boxm(
        [dw / 2.0 + 0.08, -y, -0.02],
        [x, y, h],
        &mat_wall,
        0.0,
        None,
        None,
        "",
    );
    mb.boxm(
        [-dw / 2.0 - 0.08, -y, dh + 0.1],
        [dw / 2.0 + 0.08, y, h],
        &mat_wall,
        0.0,
        None,
        None,
        "",
    );
    mb.boxm(
        [-dw / 2.0 - 0.08, -y + 0.5, -0.02],
        [dw / 2.0 + 0.08, y, dh + 0.1],
        &mat_wall,
        0.0,
        None,
        None,
        "",
    );
    mb.boxm(
        [-dw / 2.0 - 0.2, -y - 0.03, dh + 0.1],
        [dw / 2.0 + 0.2, -y + 0.1, dh + 0.3],
        &mat_cap,
        0.015,
        None,
        None,
        "",
    );
    mb.boxm(
        [-dw / 2.0 - 0.15, -y - 0.18, -0.01],
        [dw / 2.0 + 0.15, -y + 0.2, 0.12],
        "concrete_dirty",
        0.02,
        None,
        None,
        "",
    );
    let (f, lu, lv) = face(
        [-dw / 2.0 - 0.08, -y + 0.1, 0.12],
        [dw + 0.16, 0.0, 0.0],
        [0.0, 0.0, dh - 0.02],
    );
    frame_rect(mb, (f, lu, lv), 0.07, "metal_dark", 0.03, 0.006, 0.06);
    let aj = rr.uniform(0.0, 14.0);
    let g = f.mul(tmat(0.08, 0.0, 0.0)).mul(rmat(-aj, 1));
    mb.boxm(
        [0.0, 0.0, -0.04],
        [dw, dh - 0.1, 0.012],
        &door_mat,
        0.006,
        Some(g),
        None,
        "",
    );
    for v in [0.35, 1.25] {
        frame_rect(
            mb,
            (g.mul(tmat(0.14, v, 0.012)), dw - 0.28, 0.65),
            0.02,
            &door_mat,
            0.008,
            0.006,
            0.0,
        );
    }
    handle(
        mb,
        g.mul(tmat(0.0, 0.0, 0.012)),
        dw - 0.12,
        1.0,
        0.16,
        "metal_dark",
        true,
    );
    mb.boxm(
        [dw * 0.2, dh - 0.25, 0.012],
        [dw * 0.8, dh - 0.18, 0.07],
        "metal_dark",
        0.005,
        Some(g),
        None,
        "",
    );
    mb.boxm(
        [-x + 0.2, -y + 0.2, h],
        [x - 0.2, y - 0.2, h + 0.05],
        &mat_roof,
        0.01,
        None,
        None,
        "",
    );
    for (a, b) in [
        ([-x, -y], [x, -y]),
        ([x, -y], [x, y]),
        ([x, y], [-x, y]),
        ([-x, y], [-x, -y]),
    ] {
        let a = [a[0], a[1], 0.0];
        let b = [b[0], b[1], 0.0];
        let l = len(sub(b, a));
        let u = mul(sub(b, a), 1.0 / l.max(1e-9));
        let ang = u[1].atan2(u[0]).to_degrees();
        let m = tmat(a[0], a[1], h).mul(rmat(ang, 2));
        mb.boxm(
            [0.0, 0.0, 0.0],
            [l, 0.2, 0.22],
            &mat_wall,
            0.0,
            Some(m),
            None,
            "",
        );
        let cnt = ((l / 0.9) as i32).max(2) as usize;
        for k in 0..cnt {
            let x0 = l * k as f32 / cnt as f32 + if k == 0 { -0.05 } else { 0.0 } + 0.004;
            let x1 =
                l * (k + 1) as f32 / cnt as f32 + if k == cnt - 1 { 0.05 } else { 0.0 } - 0.004;
            let top = 0.31 + rr.uniform(-0.004, 0.006);
            mb.boxm(
                [x0, -0.05, 0.22],
                [x1, 0.25, top],
                &mat_cap,
                0.012,
                Some(m),
                None,
                "",
            );
        }
    }
    mb.boxm(
        [-x - 0.04, -y - 0.04, -0.01],
        [x + 0.04, -y, 0.0],
        "roof_tar",
        0.0,
        None,
        None,
        "",
    );
    for s in ['x', 'X', 'Y'] {
        let (f, lu, _lv) = bf([-x, -y, 0.0], [x, y, 0.3], s);
        let hgt = 0.28 + rr.uniform(0.0, 0.05);
        mb.boxm(
            [0.0, 0.0, 0.0],
            [lu, hgt, 0.015],
            "roof_tar",
            0.0,
            Some(f),
            None,
            "",
        );
        mb.boxm(
            [0.0, 0.27, 0.0],
            [lu, 0.30, 0.022],
            GALV,
            0.0,
            Some(f),
            None,
            "",
        );
    }
    let (f, lu, _lv) = bf([-x, -y, 0.0], [x, y, h], 'x');
    frame_rect(
        mb,
        (f.mul(tmat(lu * 0.3, 1.3, 0.0)), 0.9, 0.8),
        0.07,
        "metal_dark",
        0.03,
        0.006,
        0.0,
    );
    let mut lo = LouvreOpt::default_dark();
    lo.depth = 0.06;
    lo.th = 0.008;
    lo.ang = 42.0;
    lo.back_d = 0.025;
    louvre(
        mb,
        (f.mul(tmat(lu * 0.3 + 0.07, 1.37, 0.03)), 0.76, 0.66),
        7,
        &lo,
    );
    let lx = dw / 2.0 + 0.42;
    mb.tube(
        &[[lx, -y - 0.02, 0.3], [lx, -y - 0.02, 2.3]],
        0.014,
        GALV,
        6,
        None,
        true,
        None,
    );
    mb.cbox(
        [lx, -y - 0.04, 2.36],
        [0.14, 0.08, 0.14],
        "metal_dark",
        0.01,
        0.0,
        None,
        "",
    );
    mb.tube(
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
        mb,
        &[(0.17, 0.0), (0.165, 0.02), (0.06, 0.1), (0.0, 0.12)],
        "metal_dark",
        16,
        Some(tmat(lx, -y - 0.32, 2.36)),
    );
    lathe(
        mb,
        &[(0.0, -0.1), (0.04, -0.09), (0.055, -0.04), (0.05, 0.02)],
        "plastic_white",
        10,
        Some(tmat(lx, -y - 0.32, 2.36)),
    );
    pipe(
        mb,
        &[
            [x + 0.07, y - 0.3, h - 0.05],
            [x + 0.07, y - 0.3, 0.12],
            [x + 0.35, y - 0.3, 0.08],
        ],
        0.05,
        GALV,
        10,
        2.6,
        None,
        false,
    );
    mb.boxm(
        [x - 0.02, y - 0.42, h - 0.16],
        [x + 0.16, y - 0.18, h + 0.02],
        GALV,
        0.01,
        None,
        None,
        "",
    );
    Vec::new()
}

// ================================================================ entulho e miudezas

pub fn pallet(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let n = psz(p, "n", 1);
    for k in 0..n {
        let tx = rr.uniform(-0.05, 0.05) * if k > 0 { 1.0 } else { 0.0 };
        let ty = rr.uniform(-0.05, 0.05) * if k > 0 { 1.0 } else { 0.0 };
        let rz = rr.uniform(-5.0, 5.0) * if k > 0 { 1.0 } else { 0.0 };
        let m = tmat(tx, ty, k as f32 * 0.145).mul(rmat(rz, 2));
        for y in [-0.45f32, 0.0, 0.45] {
            for x in [-0.53f32, 0.0, 0.53] {
                mb.boxm(
                    [x - 0.07, y - 0.05, 0.02],
                    [x + 0.07, y + 0.05, 0.1],
                    "kit_board",
                    0.004,
                    Some(m),
                    None,
                    "",
                );
            }
            mb.boxm(
                [-0.6, y - 0.05, 0.0],
                [0.6, y + 0.05, 0.02],
                "kit_board",
                0.0,
                Some(m),
                None,
                "",
            );
        }
        for (i, x) in linspace_f32(-0.55, 0.55, 8).into_iter().enumerate() {
            let _ = i;
            if rr.random() > 0.06 {
                let u = rr.uniform(-0.01, 0.01);
                let nrm = rr.normal(0.5);
                mb.boxm(
                    [x - 0.048, -0.5 + u, 0.1],
                    [x + 0.048, 0.5, 0.122],
                    "kit_board",
                    0.003,
                    Some(m.mul(rmat(nrm, 2))),
                    None,
                    "",
                );
            }
        }
    }
    Vec::new()
}

pub fn bucket_junk(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let _ = p;
    for _k in 0..4 {
        let px = rr.uniform(-0.7, 0.7);
        let py = rr.uniform(-0.7, 0.7);
        let rot = rr.uniform(0.0, 360.0);
        let mut m = tmat(px, py, 0.0).mul(rmat(rot, 2));
        if rr.random() < 0.35 {
            m = m.mul(tmat(0.0, 0.0, 0.15)).mul(rmat(90.0, 0));
        }
        let mt = [
            "plastic_white",
            "plastic_white",
            "metal_rust",
            "paint_blue",
            "metal_black",
        ][rr.choice(5)];
        let rr_ = [0.13f32, 0.15, 0.17][rr.choice(3)];
        bucket(mb, m, mt, rr_, 0.36);
    }
    mb.cyl(
        [0.5, 0.8, 0.0],
        [-0.5, 0.95, 0.05],
        0.06,
        "metal_rust",
        12,
        None,
        true,
        None,
        true,
    );
    for _k in 0..3 {
        let a = rr.uniform(0.0, 360.0);
        let mt = ["metal_rust", "metal_dark", "plastic_white"][rr.choice(3)];
        mb.tube(
            &[
                p_at(a, 0.9, 0.03),
                p_at(a + 40.0, 0.3, 0.05),
                p_at(a + 170.0, 0.8, 0.03),
            ],
            0.016,
            mt,
            6,
            Some(0.02),
            true,
            None,
        );
    }
    let u = rr.uniform(0.0, 50.0);
    mb.boxm(
        [-0.9, -0.5, 0.0],
        [-0.1, 0.0, 0.03],
        "kit_board",
        0.004,
        Some(rmat(u, 2)),
        None,
        "",
    );
    blob(
        mb,
        [0.75, -0.45, 0.14],
        [0.28, 0.24, 0.2],
        "metal_black",
        rr,
        10,
        0.13,
        Some(-0.14),
        None,
    );
    for _k in 0..5 {
        let px = rr.uniform(-0.9, 0.9);
        let py = rr.uniform(-0.9, 0.9);
        let mt = ["brick_red", "brick_tan", "concrete_dirty"][rr.choice(3)];
        let rot = rr.uniform(0.0, 180.0);
        mb.cbox([px, py, 0.035], [0.2, 0.1, 0.065], mt, 0.005, rot, None, "");
    }
    Vec::new()
}

pub fn plank_pile(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let l = pf(p, "l", 3.2);
    let mut n = psz(p, "n", 14) as i32;
    for x in [-l * 0.32, l * 0.32] {
        mb.boxm(
            [x - 0.05, -0.5, 0.0],
            [x + 0.05, 0.5, 0.08],
            "kit_board",
            0.006,
            None,
            None,
            "",
        );
    }
    let mut z = 0.08f32;
    while n > 0 {
        let rnd_i = rr.integers(3, 6) as i32;
        let m = n.min(rnd_i);
        let mut y = -0.45f32;
        for _k in 0..m {
            let q = [0.14f32, 0.19, 0.24][rr.choice(3)];
            let ll = l * rr.uniform(0.6, 1.05);
            let nx = rr.normal(0.12);
            let nr = rr.normal(1.2);
            mb.boxm(
                [-ll / 2.0, y, z],
                [ll / 2.0, y + q, z + 0.04],
                "kit_board",
                0.004,
                Some(tmat(nx, 0.0, 0.0).mul(rmat(nr, 2))),
                None,
                "",
            );
            y += q + rr.uniform(0.005, 0.05);
        }
        z += 0.042;
        n -= m;
    }
    for k in 0..3 {
        mb.tube(
            &[
                [-l * 0.55 + k as f32 * 0.1, 0.62 + k as f32 * 0.07, 0.03],
                [l * 0.5 - k as f32 * 0.3, 0.6 + k as f32 * 0.09, 0.03],
            ],
            0.025,
            "metal_rust",
            8,
            None,
            true,
            None,
        );
    }
    Vec::new()
}

fn tarp_disp(u: f32, v: f32, w: f32, d: f32, h: f32, ph: &[f32; 8]) -> V3 {
    let x = (u - 0.5) * (w + 1.4);
    let y = (v - 0.5) * (d + 1.4);
    let sx = (x.abs() - (w / 2.0) * 0.8).max(0.0);
    let sy = (y.abs() - (d / 2.0) * 0.84).max(0.0);
    let e = (sx * sx + sy * sy).sqrt();
    let bump = h * (0.86 + 0.16 * (x * 2.2 + ph[0]).sin() * (y * 1.7 + ph[1]).sin());
    let ec = (e / 0.42).clamp(0.0, 1.0);
    let z0 = bump * (1.0 - ec * ec * (3.0 - 2.0 * ec));
    let a = y.atan2(x);
    let fold = (0.05 * (a * 17.0 + ph[2]).sin() + 0.035 * (a * 29.0 + ph[3]).sin())
        * (e / 0.25).clamp(0.0, 1.0);
    let fine = 0.012 * (x * 9.0 + y * 5.0 + ph[4]).sin()
        + 0.012 * (y * 11.0 - x * 4.0 + ph[5]).sin()
        + 0.006 * (x * 23.0 + ph[6]).sin() * (y * 19.0 + ph[7]).sin();
    let k = 1.0 - 0.42 * (e / 0.5).clamp(0.0, 1.0) * if e > 0.0 { 1.0 } else { 0.0 };
    let z = (z0 + fold * 0.9 + fine)
        .max(0.012 + 0.02 * (1.0 + (a * 21.0 + ph[3]).sin()) * e.clamp(0.0, 0.6));
    let dx = x.signum() * -sx * (1.0 - k) * 0.9 + a.cos() * fold * 1.2;
    let dy = y.signum() * -sy * (1.0 - k) * 0.9 + a.sin() * fold * 1.2;
    [dx, dy, z]
}

pub fn tarp(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = pf(p, "w", 2.2);
    let d = pf(p, "d", 3.0);
    let h = pf(p, "h", 0.7);
    let mat = ps(p, "mat", "kit_tarp_blue");
    let ph: Vec<f32> = (0..8).map(|_| rr.uniform(0.0, 6.28)).collect();
    let ph: [f32; 8] = ph.try_into().unwrap();
    let x = w / 2.0;
    let y = d / 2.0;
    let w_ = w + 1.4;
    let d_ = d + 1.4;
    let disp = |u: f32, v: f32| tarp_disp(u, v, w, d, h, &ph);
    mb.grid(
        [-w_ / 2.0, -d_ / 2.0, 0.0],
        [w_, 0.0, 0.0],
        [0.0, d_, 0.0],
        56,
        68,
        &mat,
        Some(&disp),
        false,
        true,
        None,
    );
    for k in 0..9 {
        let a = k as f32 * 40.0 + rr.uniform(-9.0, 9.0);
        let c = [
            (a.to_radians().cos()) * (x + 0.2),
            (a.to_radians().sin()) * (y + 0.22),
            0.08,
        ];
        let mt = ["brick_red", "concrete_dirty", "brick_tan"][rr.choice(3)];
        let rz = rr.uniform(0.0, 180.0);
        mb.cbox(c, [0.2, 0.1, 0.07], mt, 0.006, rz, None, "");
    }
    for yy in [-d * 0.22, d * 0.2] {
        mb.tube(
            &[
                [-x - 0.35, yy, 0.05],
                [-x * 0.82, yy, h * 0.98],
                [0.0, yy + 0.05, h * 1.08],
                [x * 0.82, yy, h * 0.98],
                [x + 0.35, yy, 0.05],
            ],
            0.011,
            "plastic_white",
            5,
            Some(0.25),
            true,
            None,
        );
    }
    Vec::new()
}

pub fn gas_bottle(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let n = psz(p, "n", 3).max(1);
    for k in 0..n {
        let (r, h) = if rr.random() < 0.5 {
            (0.15f32, 1.35f32)
        } else {
            (0.17f32, 0.75f32)
        };
        let ty = rr.uniform(-0.04, 0.04);
        let rot = rr.uniform(0.0, 360.0);
        let m = tmat((k as f32 - (n as f32 - 1.0) / 2.0) * 0.36, ty, 0.0).mul(rmat(rot, 2));
        let mt = [
            "paint_red",
            "metal_galv",
            "paint_blue",
            "metal_green",
            "metal_rust",
        ][rr.choice(5)];
        lathe(
            mb,
            &[
                (0.0, 0.0),
                (r * 0.95, 0.0),
                (r, 0.03),
                (r, h * 0.82),
                (r * 0.86, h * 0.9),
                (r * 0.45, h * 0.96),
                (0.03, h * 0.97),
            ],
            mt,
            20,
            Some(m),
        );
        lathe_opt(
            mb,
            &[
                (r * 0.5, h * 0.95),
                (r * 0.62, h * 0.95),
                (r * 0.62, h * 1.1),
                (r * 0.5, h * 1.1),
            ],
            mt,
            16,
            Some(m),
            None,
            20.0,
            340.0,
            true,
        );
        mb.cyl(
            m.point([0.0, 0.0, h * 0.95]),
            m.point([0.0, 0.0, h * 1.06]),
            0.022,
            "metal_dark",
            8,
            None,
            true,
            None,
            true,
        );
    }
    let l = n as f32 * 0.36 + 0.1;
    mb.tube(
        &[
            [-l / 2.0, 0.2, 0.55],
            [-l / 2.0, -0.2, 0.55],
            [l / 2.0, -0.2, 0.55],
            [l / 2.0, 0.2, 0.55],
        ],
        0.008,
        GALV,
        5,
        Some(0.1),
        true,
        None,
    );
    for s in [-1.0f32, 1.0] {
        mb.beam(
            [s * l / 2.0, 0.24, 0.0],
            [s * l / 2.0, 0.24, 1.3],
            0.05,
            0.05,
            "metal_rust",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    mb.beam(
        [-l / 2.0, 0.24, 0.6],
        [l / 2.0, 0.24, 0.6],
        0.05,
        0.05,
        "metal_rust",
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
    Vec::new()
}

pub fn crates(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let n = psz(p, "n", 4);
    let mut z = [0.0f32, 0.0f32];
    for _k in 0..n {
        let q = [0.42f32, 0.5, 0.6][rr.choice(3)];
        let i = if z[1] < z[0] { 1usize } else { 0usize };
        let tx = (if i == 1 { 0.68 } else { 0.0 }) - 0.34 + rr.normal(0.02);
        let ty = rr.normal(0.05);
        let rz = rr.normal(6.0);
        let m = tmat(tx, ty, z[i]).mul(rmat(rz, 2));
        if rr.random() < 0.5 {
            mb.boxm(
                [-0.27, -0.22, 0.01],
                [0.27, 0.22, q - 0.03],
                DARK,
                0.0,
                Some(m),
                None,
                "",
            );
            for v in arange_f32(0.03, q - 0.06, 0.1) {
                for (a, b) in [
                    ((-0.3f32, -0.25), (0.3f32, -0.23)),
                    ((-0.3, 0.23), (0.3, 0.25)),
                    ((-0.3, -0.23), (-0.28, 0.23)),
                    ((0.28, -0.23), (0.3, 0.23)),
                ] {
                    mb.boxm(
                        [a.0, a.1, v],
                        [b.0, b.1, v + 0.08],
                        "kit_board",
                        0.002,
                        Some(m),
                        None,
                        "",
                    );
                }
            }
            for yy in linspace_f32(-0.2, 0.2, 5) {
                mb.boxm(
                    [-0.3, yy - 0.042, q - 0.03],
                    [0.3, yy + 0.042, q - 0.01],
                    "kit_board",
                    0.002,
                    Some(m),
                    None,
                    "",
                );
            }
        } else {
            let idx = rr.choice(4);
            let mt = ["kit_cardboard", "paint_blue", "metal_grey", "kit_cardboard"][idx];
            mb.boxm(
                [-0.3, -0.24, 0.0],
                [0.3, 0.24, q - 0.01],
                mt,
                0.008,
                Some(m),
                None,
                "",
            );
            let stripe = if mt == "kit_cardboard" {
                "stucco_cream"
            } else {
                mt
            };
            mb.boxm(
                [-0.302, -0.03, 0.0],
                [0.302, 0.03, q - 0.006],
                stripe,
                0.0,
                Some(m),
                None,
                "",
            );
        }
        z[i] += q;
    }
    Vec::new()
}

pub fn sandbags(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let n = psz(p, "n", 9);
    for k in 0..n {
        let lay = if (k as f32) < n as f32 * 0.6 { 0 } else { 1 };
        let x = (if lay == 0 {
            k as f32
        } else {
            k as f32 - n as f32 * 0.6 + 0.5
        }) * 0.5
            - n as f32 * 0.6 * 0.25;
        let mt = ["kit_cardboard", "stucco_grey", "plastic_white"][rr.choice(3)];
        let mut sub = Builder::new("sb");
        blob(
            &mut sub,
            [0.0, 0.0, 0.07],
            [0.27, 0.17, 0.09],
            mt,
            rr,
            10,
            0.06,
            Some(-0.07),
            None,
        );
        let ny = rr.normal(0.04);
        let rot = rr.normal(9.0);
        copies(
            mb,
            &sub,
            &[tmat(x, ny, lay as f32 * 0.14).mul(rmat(rot, 2))],
        );
    }
    Vec::new()
}

pub fn cable_spool(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let r = pf(p, "r", 0.45);
    let flipped = rr.random() < 0.5;
    let mut m = if flipped {
        rmat(90.0, 0)
    } else {
        Mat4::IDENTITY
    };
    if m.0[5] < 0.5 {
        m = tmat(0.0, r * 0.45, r).mul(m);
    }
    for z in [0.0, r * 0.85] {
        lathe(
            mb,
            &[(0.0, z), (r, z), (r, z + 0.035), (0.0, z + 0.035)],
            "kit_board",
            28,
            Some(m),
        );
    }
    lathe(
        mb,
        &[(r * 0.62, 0.035), (r * 0.66, r * 0.4), (r * 0.6, r * 0.85)],
        "rubber_black",
        24,
        Some(m),
    );
    for k in 0..9 {
        torus(
            mb,
            [0.0, 0.0, 0.0],
            r * 0.64,
            0.02,
            "rubber_black",
            24,
            5,
            Some(m.mul(tmat(0.0, 0.0, 0.07 + k as f32 * (r * 0.78 / 9.0)))),
        );
    }
    Vec::new()
}

pub fn bird_spikes(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let l = pf(p, "l", 2.0);
    mb.boxm(
        [-l / 2.0, -0.02, 0.0],
        [l / 2.0, 0.02, 0.006],
        "plastic_white",
        0.0,
        None,
        None,
        "",
    );
    let mut sub = Builder::new("sp");
    sub.cyl(
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 0.13],
        0.0025,
        "metal_alu",
        4,
        Some(0.001),
        false,
        None,
        true,
    );
    let xs = arange_f32(-l / 2.0 + 0.02, l / 2.0, 0.045);
    let mut ms: Vec<Mat4> = Vec::new();
    for x in xs {
        for a in [-38.0f32, 0.0, 38.0] {
            let tilt = rr.uniform(-9.0, 9.0);
            ms.push(tmat(x, 0.0, 0.004).mul(rmat(a, 0)).mul(rmat(tilt, 1)));
        }
    }
    copies(mb, &sub, &ms);
    Vec::new()
}
