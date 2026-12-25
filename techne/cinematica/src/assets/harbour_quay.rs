//! Port fiel de `examples/harbour/assets/quay.py`: lajes do cais com juntas, viga de
//! borda, trilhos de guindaste, postes, defensas, drenos, pintura, postes de luz, mastros,
//! tratores, pessoas, mar, pilhas de madeira, bobinas, empilhadeiras, cones, paletes
//! (`kit_roof`) e lixo (`K.debris`).

use super::stacks;
use super::{arange, beam0, bx, cyl0, cyl2, ell, push_part, py_float, quad0, ring0, tube0};
use crate::assets::{kit_roof as K, vehicles as V};
use crate::math::{rng, Mat4};
use crate::mesh::{collection, instances, place, Builder, Collection, Mesh, Part};
use serde_json::{json, Value};
use std::sync::Arc;

/// `lamp_post(h=12.0, arms=2)`: poste de luz com braços e luminárias (`MB(('lamp', h, arms))`).
pub fn lamp_post(h: f32, arms: usize) -> Mesh {
    let mut b = Builder::new(&format!("('lamp', {}, {})", py_float(h), arms));
    cyl0(
        &mut b,
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 0.5],
        0.30,
        "concrete_dirty",
        12,
    );
    cyl2(
        &mut b,
        [0.0, 0.0, 0.5],
        [0.0, 0.0, h],
        0.13,
        "metal_galv",
        10,
        0.07,
    );
    bx(
        &mut b,
        [-0.14, -0.2, 0.7],
        [0.14, -0.1, 1.5],
        "metal_galv_dirty",
        0.01,
    );
    for &s in [-1.0f32, 1.0].iter().take(arms) {
        tube0(
            &mut b,
            &[
                [0.0, 0.0, h - 0.4],
                [s * 0.6, 0.0, h + 0.25],
                [s * 2.1, 0.0, h + 0.42],
            ],
            0.045,
            "metal_galv",
            7,
            Some(0.5),
        );
        bx(
            &mut b,
            [s * 1.8, -0.17, h + 0.34],
            [s * 2.75, 0.17, h + 0.50],
            "metal_grey",
            0.03,
        );
        bx(
            &mut b,
            [s * 1.95, -0.13, h + 0.30],
            [s * 2.65, 0.13, h + 0.345],
            "hb_sodium",
            0.0,
        );
    }
    b.mesh(&format!("lamp{:.0}_{}", h, arms))
}

/// `high_mast(h=27.0)`: mastro alto com anel, oito projetores e para-raios.
pub fn high_mast(h: f32) -> Mesh {
    let mut b = Builder::new("mast");
    bx(
        &mut b,
        [-1.2, -1.2, 0.0],
        [1.2, 1.2, 0.7],
        "concrete_dirty",
        0.04,
    );
    cyl2(
        &mut b,
        [0.0, 0.0, 0.7],
        [0.0, 0.0, h],
        0.36,
        "metal_galv",
        14,
        0.15,
    );
    ring0(
        &mut b,
        [0.0, 0.0, h - 0.3],
        1.5,
        1.38,
        0.12,
        "metal_galv",
        20,
    );
    for k in 0..8 {
        let a = k as f32 * 45.0;
        let m = Mat4::t(0.0, 0.0, h - 0.25).mul(Mat4::r(a, 2));
        let p0 = m.point([0.0, 0.0, 0.0]);
        let p1 = m.point([1.5, 0.0, 0.0]);
        beam0(&mut b, p0, p1, 0.06, 0.06, "metal_galv");
        let m2 = m.mul(Mat4::t(1.75, 0.0, -0.1)).mul(Mat4::r(35.0, 1));
        b.boxm(
            [-0.12, -0.3, -0.22],
            [0.14, 0.3, 0.22],
            "metal_grey",
            0.02,
            Some(m2),
            None,
            "",
        );
        b.boxm(
            [0.142, -0.26, -0.18],
            [0.15, 0.26, 0.18],
            "hb_flood",
            0.0,
            Some(m2),
            None,
            "",
        );
    }
    cyl0(
        &mut b,
        [0.0, 0.0, h],
        [0.0, 0.0, h + 1.6],
        0.02,
        "metal_galv",
        5,
    );
    cyl0(
        &mut b,
        [0.0, 0.0, h + 0.1],
        [0.0, 0.0, h + 0.35],
        0.09,
        "hb_tail",
        8,
    );
    b.mesh("high_mast")
}

/// `tractor(v=0)`: trator de terminal com chassi esqueleto, frente em +Y.
pub fn tractor(v: usize) -> Mesh {
    let mut b = Builder::new(&format!("('tug', {})", v));
    let d = "metal_black";
    let p = if v % 2 == 1 {
        "hb_safety"
    } else {
        "paint_yellow"
    };
    let rail_mat = if v % 2 == 1 {
        "paint_red"
    } else {
        "metal_grey"
    };
    for &s in &[-1.0f32, 1.0] {
        b.ibeam(
            [s * 0.45, -13.2, 1.05],
            [s * 0.45, 1.0, 1.05],
            0.16,
            0.34,
            rail_mat,
            0.02,
            [0.0, 0.0, 1.0],
            None,
        );
    }
    for &y in &[-13.0f32, -9.0, -5.0, -1.0, 0.8] {
        bx(
            &mut b,
            [-1.2, y - 0.11, 1.0],
            [1.2, y + 0.11, 1.22],
            "metal_grey",
            0.01,
        );
    }
    for &y in &[-12.2f32, -10.9, -0.2, 4.1] {
        for &s in &[-1.0f32, 1.0] {
            cyl0(
                &mut b,
                [s * 0.72, y, 0.52],
                [s * 1.2, y, 0.52],
                0.52,
                "rubber_black",
                20,
            );
            cyl0(
                &mut b,
                [s * 1.16, y, 0.52],
                [s * 1.215, y, 0.52],
                0.28,
                "metal_white",
                12,
            );
        }
    }
    bx(&mut b, [-0.5, -0.8, 0.7], [0.5, 5.0, 1.0], d, 0.0);
    bx(&mut b, [-1.2, 3.1, 0.75], [1.2, 5.2, 1.35], p, 0.05);
    bx(&mut b, [-1.15, 3.2, 1.35], [0.15, 4.9, 2.95], p, 0.06);
    bx(
        &mut b,
        [-1.05, 4.905, 1.75],
        [0.05, 4.93, 2.75],
        "veh_glass_tint",
        0.0,
    );
    bx(
        &mut b,
        [-1.165, 3.5, 1.8],
        [-1.152, 4.7, 2.75],
        "veh_glass_tint",
        0.0,
    );
    bx(
        &mut b,
        [0.152, 3.5, 1.8],
        [0.165, 4.7, 2.75],
        "veh_glass_tint",
        0.0,
    );
    bx(&mut b, [0.25, 3.2, 1.35], [1.15, 4.8, 1.75], d, 0.04);
    cyl0(
        &mut b,
        [0.95, 3.1, 1.3],
        [0.95, 3.1, 3.2],
        0.07,
        "metal_galv",
        8,
    );
    cyl0(
        &mut b,
        [-0.5, 4.0, 2.95],
        [-0.5, 4.0, 3.15],
        0.10,
        "hb_beacon",
        10,
    );
    for &s in &[-1.0f32, 1.0] {
        bx(
            &mut b,
            [s * 0.75, 5.2, 0.95],
            [s * 1.08, 5.225, 1.15],
            "hb_head",
            0.0,
        );
        bx(
            &mut b,
            [s * 0.8, -13.3, 0.95],
            [s * 1.12, -13.26, 1.1],
            "hb_tail",
            0.0,
        );
    }
    b.mesh(&format!("tractor{}", v))
}

/// `worker(v)`: trabalhador de capacete e colete (pernas, braços, tronco, cabeça).
pub fn worker(v: usize) -> Mesh {
    let mut b = Builder::new(&format!("('man', {})", v));
    let st = 0.16 + 0.1 * b.rng.random();
    for &s in &[-1.0f32, 1.0] {
        cyl2(
            &mut b,
            [s * 0.09, s * st, 0.0],
            [s * 0.09, 0.0, 0.88],
            0.062,
            "hb_cloth",
            7,
            0.085,
        );
        bx(
            &mut b,
            [s * 0.09 - 0.05, s * st - 0.08, 0.0],
            [s * 0.09 + 0.05, s * st + 0.17, 0.09],
            "rubber_black",
            0.02,
        );
        tube0(
            &mut b,
            &[
                [s * 0.22, 0.0, 1.42],
                [s * 0.29, -s * 0.07, 1.14],
                [s * 0.26, 0.10 - s * 0.06, 0.90],
            ],
            0.047,
            "hb_hivis",
            6,
            None,
        );
    }
    cyl2(
        &mut b,
        [0.0, 0.0, 0.84],
        [0.0, 0.0, 1.30],
        0.155,
        "hb_hivis",
        10,
        0.20,
    );
    cyl2(
        &mut b,
        [0.0, 0.0, 1.30],
        [0.0, 0.0, 1.50],
        0.20,
        "hb_hivis",
        10,
        0.08,
    );
    cyl0(
        &mut b,
        [0.0, 0.0, 1.48],
        [0.0, 0.01, 1.60],
        0.06,
        "hb_cloth",
        7,
    );
    ring0(
        &mut b,
        [0.0, 0.0, 1.02],
        0.185,
        0.17,
        0.05,
        "plastic_white",
        10,
    );
    ell(
        &mut b,
        [0.0, 0.01, 1.66],
        [0.085, 0.10, 0.12],
        "terracotta",
        8,
        None,
        None,
    );
    ell(
        &mut b,
        [0.0, 0.01, 1.72],
        [0.125, 0.145, 0.10],
        "hb_helmet",
        8,
        None,
        None,
    );
    b.mesh(&format!("man{}", v))
}

/// `reachstacker(c, m)`: empilhadeira de container + container 40 ft na lança.
pub fn reachstacker(c: &mut Collection, m: Mat4) {
    let mut b = Builder::new("reach");
    let p = "paint_yellow";
    bx(&mut b, [-1.6, -3.6, 1.0], [1.6, 3.2, 1.9], p, 0.08);
    bx(&mut b, [-1.5, -4.2, 0.9], [1.5, -3.2, 2.5], p, 0.15);
    for &(y, r_, w) in &[(2.4f32, 0.85f32, 1.0f32), (-2.6, 0.72, 0.6)] {
        for &s in &[-1.0f32, 1.0] {
            cyl0(
                &mut b,
                [s * 1.25, y, r_],
                [s * (1.25 + w), y, r_],
                r_,
                "rubber_black",
                22,
            );
            cyl0(
                &mut b,
                [s * (1.22 + w), y, r_],
                [s * (1.27 + w), y, r_],
                r_ * 0.5,
                "metal_white",
                12,
            );
        }
    }
    bx(&mut b, [-1.5, -1.5, 1.9], [-0.1, 0.4, 3.7], p, 0.06);
    bx(
        &mut b,
        [-1.42, 0.402, 2.4],
        [-0.18, 0.42, 3.55],
        "veh_glass_tint",
        0.0,
    );
    bx(
        &mut b,
        [-1.52, -1.3, 2.4],
        [-1.502, 0.2, 3.55],
        "veh_glass_tint",
        0.0,
    );
    b.beam(
        [0.5, -3.4, 2.9],
        [0.5, 5.4, 7.0],
        0.62,
        0.80,
        p,
        [0.0, 0.0, 1.0],
        0.03,
        None,
    );
    beam0(
        &mut b,
        [0.5, 3.5, 6.1],
        [0.5, 7.2, 7.8],
        0.48,
        0.62,
        "metal_grey",
    );
    beam0(
        &mut b,
        [0.5, 1.4, 1.7],
        [0.5, 2.8, 5.4],
        0.2,
        0.2,
        "metal_galv",
    );
    bx(&mut b, [-3.0, 6.9, 5.5], [3.0, 7.6, 5.9], p, 0.03);
    bx(&mut b, [0.2, 6.9, 5.8], [0.8, 7.5, 7.7], p, 0.0);
    cyl0(
        &mut b,
        [-0.8, -1.0, 3.7],
        [-0.8, -1.0, 3.95],
        0.10,
        "hb_beacon",
        10,
    );
    for &s in &[-1.0f32, 1.0] {
        bx(
            &mut b,
            [s * 1.1, 3.2, 1.4],
            [s * 1.4, 3.23, 1.65],
            "hb_head",
            0.0,
        );
    }
    b.obj("reachstacker", c, Some(m));
    place(
        &stacks::mesh(12.19, 4),
        m.mul(Mat4::t(0.0, 7.3, 2.85)).mul(Mat4::r(90.0, 2)),
        c,
        Some("cont_12_4"),
    );
}

/// Malha do feixe de madeira (`MB('timber')`) — usada pelas instâncias `timber`.
pub fn timber_mesh() -> Mesh {
    let mut t = Builder::new("timber");
    for i in 0..8 {
        for j in 0..13 {
            let x0 = -0.6 + i as f32 * 0.152;
            let x1 = x0 + 0.146;
            let nlo = t.rng.normal(0.03);
            let nhi = t.rng.normal(0.03);
            let z0 = 0.16 + j as f32 * 0.062;
            let z1 = z0 + 0.056;
            bx(
                &mut t,
                [x0, -2.4 + nlo, z0],
                [x1, 2.4 + nhi, z1],
                "wood_plank",
                0.0,
            );
        }
    }
    for &y in &[-1.9f32, -0.05, 1.8] {
        bx(
            &mut t,
            [-0.6, y, 0.0],
            [0.6, y + 0.1, 0.15],
            "wood_plank",
            0.0,
        );
    }
    for &y in &[-1.5f32, 1.5] {
        bx(
            &mut t,
            [-0.615, y, 0.15],
            [0.625, y + 0.03, 0.985],
            "metal_black",
            0.0,
        );
    }
    t.mesh("timber")
}

/// Porto de `quay.py::build()`.
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    let mut c = collection("quay");
    let mut r = rng("quay");

    // lajes do cais
    let mut b = Builder::new("slabs");
    b.boxm(
        [-600.0, -120.0, -5.0],
        [-0.02, 1500.0, -0.06],
        "interior_dark",
        0.0,
        None,
        None,
        "z",
    );
    for x in arange(-138.0, -1.5, 6.0) {
        for y in arange(30.0, 432.0, 6.0) {
            let z = r.normal(0.004);
            let hi_x = (x + 6.0f32).min(-1.6) - 0.014;
            b.boxm(
                [x + 0.014, y + 0.014, -0.3],
                [hi_x, y + 5.986, z],
                "hb_quay",
                0.012,
                None,
                None,
                "z",
            );
        }
    }
    quad0(
        &mut b,
        [-600.0, -120.0, -0.035],
        [-0.5, -120.0, -0.035],
        [-0.5, 30.0, -0.035],
        [-600.0, 30.0, -0.035],
        "hb_quay",
    );
    quad0(
        &mut b,
        [-600.0, 432.0, -0.035],
        [-0.5, 432.0, -0.035],
        [-0.5, 1500.0, -0.035],
        [-600.0, 1500.0, -0.035],
        "hb_quay",
    );
    quad0(
        &mut b,
        [-600.0, 30.0, -0.035],
        [-138.0, 30.0, -0.035],
        [-138.0, 432.0, -0.035],
        [-600.0, 432.0, -0.035],
        "hb_quay",
    );
    b.obj("slabs", &mut c, None);

    // viga de borda, trilhos, pintura, drenos
    let mut b = Builder::new("cope");
    for y in arange(20.0, 470.0, 5.0) {
        let z = 0.20 + r.normal(0.004);
        bx(
            &mut b,
            [-1.58, y + 0.012, -1.6],
            [0.12, y + 4.988, z],
            "concrete_clean",
            0.03,
        );
        quad0(
            &mut b,
            [-0.52, y + 0.1, 0.212],
            [-0.12, y + 0.1, 0.212],
            [-0.12, y + 4.9, 0.212],
            [-0.52, y + 4.9, 0.212],
            "paint_yellow_worn",
        );
    }
    bx(
        &mut b,
        [-0.6, 20.0, -5.0],
        [0.0, 470.0, -1.6],
        "concrete_dirty",
        0.0,
    );
    for &x in &[-3.5f32, -28.0] {
        bx(
            &mut b,
            [x - 0.22, 20.0, 0.002],
            [x + 0.22, 470.0, 0.012],
            "metal_rust_dark",
            0.0,
        );
        bx(
            &mut b,
            [x - 0.04, 20.0, 0.0],
            [x + 0.04, 470.0, 0.055],
            "metal_alu",
            0.0,
        );
    }
    for &(x, m, w) in &[
        (-31.2f32, "paint_yellow_worn", 0.16f32),
        (-8.3, "paint_white_worn", 0.12),
        (-13.2, "paint_white_worn", 0.12),
        (-18.1, "paint_white_worn", 0.12),
        (-23.0, "paint_white_worn", 0.12),
    ] {
        for y in arange(32.0, 430.0, 6.0) {
            let y1 = y + if w > 0.15 { 5.9 } else { 3.1 };
            bx(
                &mut b,
                [x - w / 2.0, y + 0.05, 0.008],
                [x + w / 2.0, y1, 0.014],
                m,
                0.0,
            );
        }
    }
    for &x0 in stacks::BLOCKS.iter() {
        for &x in &[x0 - 0.5, x0 + 16.2] {
            for y in arange(112.0, 345.0, 6.0) {
                bx(
                    &mut b,
                    [x - 0.08, y, 0.008],
                    [x + 0.08, y + 5.6, 0.014],
                    "paint_yellow_worn",
                    0.0,
                );
            }
        }
    }
    for y in arange(36.0, 430.0, 18.0) {
        bx(
            &mut b,
            [-25.9, y - 0.5, 0.006],
            [-25.3, y + 0.5, 0.02],
            "metal_rust_dark",
            0.0,
        );
        for k in 0..10 {
            bx(
                &mut b,
                [-25.86, y - 0.46 + k as f32 * 0.1, 0.02],
                [-25.34, y - 0.42 + k as f32 * 0.1, 0.028],
                "interior_dark",
                0.0,
            );
        }
    }
    b.obj("cope", &mut c, None);

    // postes de amarração
    let mut b = Builder::new("boll");
    cyl0(
        &mut b,
        [0.0, 0.0, 0.18],
        [0.0, 0.0, 0.26],
        0.42,
        "metal_rust_dark",
        16,
    );
    cyl2(
        &mut b,
        [0.0, 0.0, 0.26],
        [0.0, 0.0, 0.72],
        0.20,
        "paint_yellow",
        14,
        0.17,
    );
    cyl2(
        &mut b,
        [0.0, 0.0, 0.70],
        [0.1, 0.0, 0.90],
        0.31,
        "paint_yellow",
        14,
        0.26,
    );
    let boll = Arc::new(b.mesh("bollard"));
    let mats: Vec<Mat4> = arange(27.5, 460.0, 15.0)
        .into_iter()
        .map(|y| Mat4::t(-0.95, y, 0.02))
        .collect();
    instances("bollards", &[boll], &mats, &mut c, None);

    // defensas
    let mut b = Builder::new("fend");
    bx(
        &mut b,
        [0.02, -0.85, -3.4],
        [0.25, 0.85, -0.1],
        "metal_black",
        0.02,
    );
    for &y in &[-0.4f32, 0.4] {
        cyl0(
            &mut b,
            [0.2, y, -1.3],
            [1.15, y, -1.3],
            0.42,
            "rubber_black",
            14,
        );
    }
    bx(
        &mut b,
        [1.15, -1.0, -3.3],
        [1.45, 1.0, 0.1],
        "rubber_black",
        0.05,
    );
    for &y in &[-0.6f32, 0.0, 0.6] {
        bx(
            &mut b,
            [1.45, y - 0.1, -3.2],
            [1.48, y + 0.1, 0.0],
            "metal_white",
            0.0,
        );
    }
    tube0(
        &mut b,
        &[[0.1, 0.8, 0.1], [0.6, 0.9, -0.4], [1.3, 0.8, 0.05]],
        0.035,
        "metal_rust_dark",
        5,
        None,
    );
    let fend = Arc::new(b.mesh("fender"));
    let mats: Vec<Mat4> = arange(35.0, 460.0, 12.5)
        .into_iter()
        .map(|y| Mat4::t(0.0, y, 0.0))
        .collect();
    instances("fenders", &[fend], &mats, &mut c, None);

    // postes de luz
    let lamp2 = Arc::new(lamp_post(12.0, 2));
    let lamp1 = Arc::new(lamp_post(12.0, 1));
    let mut lm = Vec::new();
    for y in arange(62.0, 420.0, 33.0) {
        lm.push(Mat4::t(-33.2, y, 0.0));
    }
    for &x in &[-60.0f32, -110.0] {
        lm.push(Mat4::t(x, 108.5, 0.0).mul(Mat4::r(90.0, 2)));
    }
    for &y in &[66.0f32, 94.0] {
        lm.push(Mat4::t(-58.2, y, 0.0));
    }
    let mut lw = vec![0usize; 11];
    lw.extend_from_slice(&[0, 0, 1, 1]);
    instances("lamps", &[lamp2, lamp1], &lm, &mut c, Some(&lw));

    // mastros
    let mast = Arc::new(high_mast(27.0));
    let mm: Vec<Mat4> = [
        (-59.0f32, 160.0f32),
        (-59.0, 262.0),
        (-85.4, 206.0),
        (-112.0, 160.0),
        (-112.0, 285.0),
    ]
    .iter()
    .map(|&(x, y)| Mat4::t(x, y, 0.0))
    .collect();
    instances("masts", &[mast], &mm, &mut c, None);

    // tratores e cargas
    let tr: [(f32, f32, f32, usize); 7] = [
        (-10.8, 104.0, 180.0, 0),
        (-15.6, 168.0, 180.0, 1),
        (-20.5, 146.0, 0.0, 0),
        (-15.6, 232.0, 180.0, 1),
        (-20.5, 262.0, 0.0, 0),
        (-36.2, 196.0, 180.0, 1),
        (-35.6, 88.0, 4.0, 0),
    ];
    let tm = vec![Arc::new(tractor(0)), Arc::new(tractor(1))];
    let tr_m: Vec<Mat4> = tr
        .iter()
        .map(|&(x, y, a, _)| Mat4::t(x, y, 0.03).mul(Mat4::r(a, 2)))
        .collect();
    let tr_w: Vec<usize> = tr.iter().map(|&(_, _, _, v)| v).collect();
    instances("tractors", &tm, &tr_m, &mut c, Some(&tr_w));
    let loads_src = vec![
        stacks::mesh(12.19, 0),
        stacks::mesh(12.19, 2),
        stacks::mesh(12.19, 4),
    ];
    let loads_m: Vec<Mat4> = tr[..5]
        .iter()
        .map(|&(x, y, a, _)| {
            Mat4::t(x, y, 1.27)
                .mul(Mat4::r(a, 2))
                .mul(Mat4::t(0.0, -6.9, 0.0))
        })
        .collect();
    instances(
        "loads",
        &loads_src,
        &loads_m,
        &mut c,
        Some(&[0, 1, 2, 1, 0]),
    );

    // empilhadeira + container
    reachstacker(&mut c, Mat4::t(-41.0, 152.0, 0.02).mul(Mat4::r(95.0, 2)));

    // veículos da biblioteca (V.put)
    let veh = [
        ("pickup", -26.5f32, 74.0f32, 92.0f32, [0.70f32, 0.70, 0.68]),
        ("van", -53.6, 90.0, -86.0, [0.74, 0.74, 0.72]),
        ("pickup", -44.0, 235.0, 90.0, [0.5, 0.2, 0.02]),
        ("box", -58.5, 52.0, 90.0, [0.70, 0.70, 0.68]),
    ];
    for (idx, &(kind, x, y, a, col)) in veh.iter().enumerate() {
        let name = format!("stand_{}_{}", kind, idx + 1);
        let mat = Mat4::t(x, y, 0.02).mul(Mat4::r(a, 2));
        for p in V::put(kind, &name, mat, col, 1, 0.0, 0.4, 0.0) {
            push_part(&mut c, p);
        }
    }

    // pessoas
    let workers: Vec<Arc<Mesh>> = (0..6).map(|i| Arc::new(worker(i))).collect();
    let ppl: [(f32, f32); 16] = [
        (-25.2, 77.5),
        (-24.4, 78.1),
        (-6.2, 92.0),
        (-5.5, 93.2),
        (-2.2, 84.0),
        (-22.5, 118.0),
        (-9.2, 121.0),
        (-7.9, 121.7),
        (-6.5, 149.0),
        (-30.6, 99.0),
        (-31.4, 98.2),
        (-56.0, 79.0),
        (-23.0, 171.0),
        (-5.8, 190.0),
        (-46.0, 108.0),
        (-38.0, 137.0),
    ];
    let mut men_m: Vec<Mat4> = ppl
        .iter()
        .map(|&(x, y)| Mat4::t(x, y, 0.02).mul(Mat4::r(r.uniform(0.0, 360.0), 2)))
        .collect();
    for &(x, y, z, a) in &[
        (15.2f32, 72.0f32, 11.6f32, 200.0f32),
        (16.1, 71.2, 11.6, 60.0),
        (9.6, 81.5, 11.6, 120.0),
        (24.6, 77.0, 11.6, 10.0),
        (-74.6, 66.9, 10.14, 140.0),
        (-73.6, 55.2, 10.14, 30.0),
    ] {
        men_m.push(Mat4::t(x, y, z).mul(Mat4::r(a, 2)));
    }
    instances("men", &workers, &men_m, &mut c, None);

    // cones
    let mut b = Builder::new("cones");
    bx(
        &mut b,
        [-0.2, -0.2, 0.0],
        [0.2, 0.2, 0.04],
        "rubber_black",
        0.01,
    );
    cyl2(
        &mut b,
        [0.0, 0.0, 0.04],
        [0.0, 0.0, 0.75],
        0.15,
        "hb_safety",
        12,
        0.03,
    );
    cyl2(
        &mut b,
        [0.0, 0.0, 0.36],
        [0.0, 0.0, 0.50],
        0.10,
        "plastic_white",
        12,
        0.075,
    );
    let cone = Arc::new(b.mesh("cone"));
    let cone_p = [
        (-27.4f32, 82.0f32),
        (-24.6, 82.6),
        (-22.0, 82.4),
        (-20.0, 80.0),
        (-5.4, 112.0),
        (-5.4, 115.0),
        (-5.4, 139.0),
        (-5.4, 142.0),
        (-29.5, 110.0),
        (-29.5, 113.0),
    ];
    let cm: Vec<Mat4> = cone_p.iter().map(|&(x, y)| Mat4::t(x, y, 0.02)).collect();
    instances("cones", &[cone], &cm, &mut c, None);

    // props do kit_roof sobre o cais
    let kinds = [
        "pallet",
        "crates",
        "cable_spool",
        "pallet",
        "crates",
        "plank_pile",
    ];
    let props = [
        (-29.8f32, 66.0f32),
        (-30.1, 69.0),
        (-6.1, 71.0),
        (-6.3, 74.0),
        (-30.0, 122.0),
        (-5.9, 160.0),
    ];
    for (i, &(x, y)) in props.iter().enumerate() {
        let m = Mat4::t(x, y, 0.02).mul(Mat4::r(17.0 * i as f32, 2));
        K::put(&mut c, kinds[i], m, (i % 3) as i64, &json!({}));
    }
    // K.debris do Python aceita seed string ('apron'); a API Rust usa i64.
    K::debris(
        &mut c,
        &[[-32.0, 58.0], [-2.0, 58.0], [-2.0, 180.0], [-32.0, 180.0]],
        0.02,
        0.035,
        0,
        0.0,
        &[],
    );

    // feixes de madeira
    let timber = Arc::new(timber_mesh());
    let mut tmats = Vec::new();
    for i in 0..5 {
        for k in 0..3 {
            let count = r.integers(1, 4);
            for j in 0..count {
                let px = -45.8 + i as f32 * 1.5 + r.normal(0.05);
                let py = 68.0 + k as f32 * 5.3 + r.normal(0.1);
                let ang = r.normal(1.0);
                tmats.push(Mat4::t(px, py, 0.02 + j as f32 * 1.0).mul(Mat4::r(ang, 2)));
            }
        }
    }
    instances("timber", &[timber], &tmats, &mut c, None);

    // bobinas de aço
    let mut q = Builder::new("coil");
    ring0(&mut q, [0.0, 0.0, 0.0], 0.78, 0.34, 1.35, "metal_alu", 30);
    for &a in &[0.0f32, 2.1, 4.2] {
        let (sn, cs) = a.sin_cos();
        bx(
            &mut q,
            [0.74 * cs - 0.03, 0.74 * sn - 0.03, -0.01],
            [0.80 * cs + 0.03, 0.80 * sn + 0.03, 1.36],
            "metal_black",
            0.0,
        );
    }
    let coil = Arc::new(q.mesh("coil"));
    let mut com = Vec::new();
    for i in 0..2 {
        for k in 0..7 {
            let ang = r.uniform(0.0, 360.0);
            com.push(
                Mat4::t(-59.4 + i as f32 * 1.75, 70.0 + k as f32 * 2.0, 0.80)
                    .mul(Mat4::r(90.0, 0))
                    .mul(Mat4::r(ang, 2)),
            );
        }
    }
    instances("coils", &[coil], &com, &mut c, None);

    // empilhadeira pequena
    let mut f = Builder::new("fork");
    bx(
        &mut f,
        [-0.6, -1.2, 0.35],
        [0.6, 0.9, 1.15],
        "hb_safety",
        0.08,
    );
    bx(
        &mut f,
        [-0.62, -1.6, 0.4],
        [0.62, -1.1, 1.35],
        "metal_dark",
        0.12,
    );
    for &s in &[-1.0f32, 1.0] {
        for &y in &[-1.0f32, 0.75] {
            cyl0(
                &mut f,
                [s * 0.45, y, 0.33],
                [s * 0.68, y, 0.33],
                0.33,
                "rubber_black",
                16,
            );
        }
    }
    for &s in &[-1.0f32, 1.0] {
        for &y in &[-0.95f32, 0.8] {
            beam0(
                &mut f,
                [s * 0.5, y, 1.1],
                [s * 0.46, y * 0.75, 2.15],
                0.06,
                0.06,
                "metal_black",
            );
        }
    }
    bx(
        &mut f,
        [-0.52, -0.8, 2.15],
        [0.52, 0.68, 2.2],
        "metal_black",
        0.0,
    );
    for &s in &[-1.0f32, 1.0] {
        bx(
            &mut f,
            [s * 0.35 - 0.06, 1.0, 0.1],
            [s * 0.35 + 0.06, 1.1, 2.9],
            "metal_grey",
            0.0,
        );
        bx(
            &mut f,
            [s * 0.3 - 0.06, 1.1, 0.12],
            [s * 0.3 + 0.06, 2.25, 0.17],
            "metal_black",
            0.0,
        );
    }
    cyl0(
        &mut f,
        [0.0, -0.7, 2.2],
        [0.0, -0.7, 2.36],
        0.07,
        "hb_beacon",
        8,
    );
    cyl2(
        &mut f,
        [0.0, -0.35, 1.2],
        [0.0, -0.2, 1.75],
        0.19,
        "hb_hivis",
        8,
        0.15,
    );
    cyl0(
        &mut f,
        [0.0, -0.2, 1.78],
        [0.0, -0.2, 2.02],
        0.11,
        "hb_helmet",
        8,
    );
    let fork = Arc::new(f.mesh("fork"));
    let fm: Vec<Mat4> = [
        (-50.6f32, 73.5f32, 80.0f32),
        (-48.6, 91.0, -20.0),
        (-41.5, 86.5, 150.0),
    ]
    .iter()
    .map(|&(x, y, a)| Mat4::t(x, y, 0.02).mul(Mat4::r(a, 2)))
    .collect();
    instances("forks", &[fork], &fm, &mut c, None);

    // mar
    let mut b = Builder::new("sea");
    quad0(
        &mut b,
        [-0.1, -200.0, -3.0],
        [6000.0, -200.0, -3.0],
        [6000.0, 7000.0, -3.0],
        [-0.1, 7000.0, -3.0],
        "hb_sea",
    );
    quad0(
        &mut b,
        [-6000.0, 1500.0, -0.2],
        [0.0, 1500.0, -0.2],
        [0.0, 7000.0, -0.2],
        [-6000.0, 7000.0, -0.2],
        "hb_sea",
    );
    b.obj("sea", &mut c, None);

    c.to_parts()
}
