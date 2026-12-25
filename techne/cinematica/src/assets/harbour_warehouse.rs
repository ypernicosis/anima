//! Port fiel de `examples/harbour/assets/warehouse.py`: galpão de trânsito com embasamento
//! de tijolo, paredes de chapa ondulada, portas de enrolar com marquises, lanternim
//! envidraçado e cobertura cheia de equipamentos, dutos, tubos, lixo e poças.

use super::stacks;
use super::{arange, beam0, bx, cyl0, quad0, text, weighted_pick};
use crate::assets::kit_roof as K;
use crate::math::{add, rng, Mat4};
use crate::mesh::{collection, Builder, Collection, Part};
use serde_json::{json, Value};

pub const X0: f32 = -106.0;
pub const X1: f32 = -64.0;
pub const Y0: f32 = 44.0;
pub const Y1: f32 = 102.0;
pub const Z: f32 = 11.0;
pub const MX0: f32 = -93.0;
pub const MX1: f32 = -83.5;
pub const MY0: f32 = 50.0;
pub const MY1: f32 = 97.0;
pub const MZ: f32 = 14.2;

fn walls(b: &mut Builder) {
    b.boxm(
        [X0, Y0, 0.0],
        [X1, Y1, 1.5],
        "brick_red",
        0.0,
        None,
        None,
        "zZ",
    );
    b.boxm(
        [X0 + 0.05, Y0 + 0.05, 1.5],
        [X1 - 0.05, Y1 - 0.05, Z],
        "hb_sheet",
        0.0,
        None,
        Some(0.42),
        "zZ",
    );
    bx(
        b,
        [X0 - 0.06, Y0 - 0.06, 1.5],
        [X1 + 0.06, Y1 + 0.06, 1.68],
        "concrete_dirty",
        0.02,
    );
    let doors = [(50.0f32, 1i32), (60.5, 0), (71.0, 1), (81.5, 1), (92.0, 0)];
    for y in arange(Y0 as f64 + 0.15, Y1 as f64, 0.32) {
        let in_door = doors.iter().any(|&(d, _)| y > d - 2.6 && y < d + 2.6);
        let zlo = if !in_door { 1.68 } else { 5.6 };
        b.boxm(
            [X1 - 0.05, y - 0.07, zlo],
            [X1 + 0.0, y + 0.07, Z - 0.5],
            "hb_sheet",
            0.0,
            None,
            Some(0.42),
            "",
        );
    }
    for x in arange(X0 as f64 + 0.15, X1 as f64, 0.32) {
        b.boxm(
            [x - 0.07, Y0, 1.68],
            [x + 0.07, Y0 + 0.05, Z - 0.5],
            "hb_sheet",
            0.0,
            None,
            Some(0.42),
            "",
        );
    }
    for y in arange(Y0 as f64 + 0.2, Y1 as f64 + 0.1, 5.25) {
        bx(
            b,
            [X1 - 0.02, y - 0.14, 0.0],
            [X1 + 0.16, y + 0.14, Z - 0.3],
            "metal_green",
            0.0,
        );
        cyl0(
            b,
            [X1 + 0.26, y + 0.34, 0.2],
            [X1 + 0.26, y + 0.34, Z - 0.4],
            0.065,
            "metal_galv",
            8,
        );
    }
    for &(d, o) in &doors {
        let dz = 5.2f32;
        bx(
            b,
            [X1 - 0.02, d - 2.5, 0.0],
            [X1 + 0.10, d - 2.25, dz + 0.2],
            "paint_yellow",
            0.01,
        );
        bx(
            b,
            [X1 - 0.02, d + 2.25, 0.0],
            [X1 + 0.10, d + 2.5, dz + 0.2],
            "paint_yellow",
            0.01,
        );
        bx(
            b,
            [X1 - 0.02, d - 2.5, dz],
            [X1 + 0.30, d + 2.5, dz + 0.5],
            "metal_grey",
            0.02,
        );
        let lo = if o == 0 { 3.4f32 } else { 0.0 };
        let mat = if o == 0 {
            "interior_dark"
        } else {
            "metal_grey"
        };
        bx(
            b,
            [X1 - 0.10, d - 2.25, 0.0],
            [X1 - 0.06, d + 2.25, dz],
            mat,
            0.0,
        );
        for q in arange(lo as f64, dz as f64, 0.19) {
            bx(
                b,
                [X1 - 0.06, d - 2.25, q],
                [X1 - 0.02, d + 2.25, q + 0.17],
                "metal_grey",
                0.0,
            );
        }
        bx(
            b,
            [X1, d - 3.0, 5.9],
            [X1 + 2.6, d + 3.0, 6.02],
            "metal_galv_dirty",
            0.02,
        );
        for &s in &[-1.0f32, 1.0] {
            beam0(
                b,
                [X1, d + s * 2.8, 7.4],
                [X1 + 2.5, d + s * 2.8, 6.05],
                0.05,
                0.05,
                "metal_galv",
            );
        }
        bx(
            b,
            [X1 + 0.9, d - 0.6, 5.82],
            [X1 + 1.2, d + 0.6, 5.895],
            "hb_flood",
            0.0,
        );
        let label = 1 + ((d - 50.0) / 10.5) as i32;
        text(
            b,
            &format!("{}", label),
            stacks::face(X1 + 0.18, d + 3.4, 4.2, 'E'),
            1.5,
            "hb_mark",
            1.0,
            0.03,
            0.0,
        );
        for &s in &[-1.0f32, 1.0] {
            cyl0(
                b,
                [X1 + 0.7, d + s * 2.7, 0.0],
                [X1 + 0.7, d + s * 2.7, 1.1],
                0.11,
                "paint_yellow",
                10,
            );
        }
    }
    text(
        b,
        "SHED 7",
        stacks::face(X1 + 0.18, 76.2, 8.7, 'E'),
        1.7,
        "hb_mark",
        1.3,
        0.03,
        0.0,
    );
}

fn roof(b: &mut Builder, c: &mut Collection) {
    let mut r = rng("shedroof");
    quad0(
        b,
        [X0, Y0, Z - 0.9],
        [X1, Y0, Z - 0.9],
        [X1, Y1, Z - 0.9],
        [X0, Y1, Z - 0.9],
        "roof_tar",
    );
    for x in arange(X0 as f64 + 0.4, X1 as f64 - 1.0, 2.02) {
        for y in arange(Y0 as f64 + 0.4, Y1 as f64 - 1.0, 8.2) {
            let ztop = Z - 0.880 + r.random() * 0.004;
            let mat = weighted_pick(
                &mut r,
                &[
                    ("roof_membrane_grey", 0.46),
                    ("roof_tar", 0.30),
                    ("roof_tar", 0.19),
                    ("roof_silver", 0.05),
                ],
            );
            let hx = (x + 2.0f32).min(X1 - 0.4);
            let hy = (y + 8.17f32).min(Y1 - 0.4);
            b.boxm([x, y, Z - 0.9], [hx, hy, ztop], mat, 0.0, None, None, "z");
        }
    }
    let mut opt = K::ParapetOpt::default();
    opt.w = 0.4;
    opt.h = 0.95;
    opt.mat_wall = "brick_red".to_string();
    opt.mat_cap = "limestone".to_string();
    opt.closed = true;
    K::parapet_cap(
        c,
        &[
            [X0 + 0.2, Y0 + 0.2, Z - 0.9],
            [X1 - 0.2, Y0 + 0.2, Z - 0.9],
            [X1 - 0.2, Y1 - 0.2, Z - 0.9],
            [X0 + 0.2, Y1 - 0.2, Z - 0.9],
        ],
        3,
        &opt,
    );
    b.boxm(
        [MX0, MY0, Z - 0.9],
        [MX1, MY1, Z + 0.1],
        "hb_sheet",
        0.0,
        None,
        None,
        "z",
    );
    bx(b, [MX0, MY0, MZ - 0.35], [MX1, MY1, MZ], "hb_sheet", 0.0);
    for y in arange(MY0 as f64, MY1 as f64 - 0.1, 1.57) {
        for &(x, n) in &[(MX0, -1.0f32), (MX1, 1.0)] {
            bx(
                b,
                [x - 0.05, y - 0.04, Z + 0.1],
                [x + 0.05, y + 0.04, MZ - 0.35],
                "metal_white",
                0.0,
            );
            let t = r.uniform(-0.02, 0.02);
            let mat = if r.random() < 0.10 {
                "hb_cabin"
            } else {
                "glass_window"
            };
            let q = [
                [x, y + 0.04, Z + 0.1],
                [x, y + 1.53, Z + 0.1],
                [x + n * t, y + 1.53, MZ - 0.35],
                [x + n * t, y + 0.04, MZ - 0.35],
            ];
            if n > 0.0 {
                quad0(b, q[0], q[1], q[2], q[3], mat);
            } else {
                quad0(b, q[3], q[2], q[1], q[0], mat);
            }
        }
    }
    for x in arange(MX0 as f64, MX1 as f64 + 0.1, 1.583) {
        bx(
            b,
            [x - 0.05, MY0 - 0.05, Z + 0.1],
            [x + 0.05, MY0 + 0.05, MZ - 0.35],
            "metal_white",
            0.0,
        );
        if x < MX1 - 0.2 {
            quad0(
                b,
                [x + 0.05, MY0, Z + 0.1],
                [x + 1.53, MY0, Z + 0.1],
                [x + 1.53, MY0, MZ - 0.35],
                [x + 0.05, MY0, MZ - 0.35],
                "glass_window",
            );
        }
    }
    let cx = (MX0 + MX1) / 2.0;
    for y in arange(MY0 as f64 - 0.4, MY1 as f64 + 0.3, 1.02) {
        for &s in &[-1.0f32, 1.0] {
            let a = [cx, y, MZ + 1.2];
            let e = [cx + s * (MX1 - cx + 0.5), y, MZ + 0.02 + r.random() * 0.012];
            let mat = weighted_pick(
                &mut r,
                &[
                    ("metal_galv", 0.45),
                    ("metal_galv_dirty", 0.45),
                    ("metal_rust", 0.10),
                ],
            );
            b.beam(
                add(a, [0.0, 0.51, 0.0]),
                add(e, [0.0, 0.51, 0.0]),
                0.995,
                0.03,
                mat,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
            beam0(
                b,
                add(a, [0.0, 0.0, 0.04]),
                add(e, [0.0, 0.0, 0.04]),
                0.05,
                0.05,
                "metal_galv",
            );
        }
    }
    beam0(
        b,
        [cx, MY0 - 0.4, MZ + 1.27],
        [cx, MY1 + 0.3, MZ + 1.27],
        0.5,
        0.05,
        "metal_galv",
    );
    bx(
        b,
        [MX0, MY0 - 0.02, MZ],
        [MX1, MY0 + 0.02, MZ + 0.1],
        "hb_sheet",
        0.0,
    );
    b.add(
        vec![[MX0, MY0, MZ], [MX1, MY0, MZ], [cx, MY0, MZ + 1.18]],
        vec![vec![0, 1, 2]],
        "hb_sheet",
        None,
        None,
        false,
    );
}

fn plant(c: &mut Collection) {
    let z = Z - 0.88;
    let p =
        |c: &mut Collection, k: &str, x: f32, y: f32, a: f32, s: i64, dz: f32, params: Value| {
            K::put(c, k, Mat4::t(x, y, z + dz).mul(Mat4::r(a, 2)), s, &params);
        };
    p(c, "cooling_tower", -69.8, 62.5, 0.0, 1, 0.35, json!({}));
    p(c, "rtu", -76.4, 57.5, 90.0, 1, 0.0, json!({}));
    p(c, "rtu", -76.4, 63.6, 90.0, 2, 0.0, json!({}));
    p(c, "rtu", -69.6, 72.4, 90.0, 1, 0.0, json!({}));
    p(c, "chiller_bank", -71.0, 80.2, 90.0, 1, 0.0, json!({}));
    p(c, "chiller_bank", -71.0, 85.2, 90.0, 1, 0.0, json!({}));
    p(
        c,
        "tank_wood",
        -68.8,
        93.5,
        0.0,
        1,
        0.0,
        json!({"r": 2.0, "h": 3.8, "leg": 2.2}),
    );
    p(
        c,
        "tank_steel",
        -77.4,
        93.0,
        0.0,
        1,
        0.0,
        json!({"r": 2.1, "h": 4.2, "leg": 1.8}),
    );
    p(
        c,
        "bulkhead",
        -79.2,
        72.5,
        180.0,
        1,
        0.0,
        json!({"mat_wall": "brick_red"}),
    );
    p(
        c,
        "lattice_mast",
        -79.9,
        80.2,
        0.0,
        1,
        0.0,
        json!({"h": 15, "w": 0.95, "panels": 3, "drums": 3}),
    );
    p(c, "sat_dish", -67.2, 56.0, 200.0, 1, 0.0, json!({}));
    p(c, "sat_dish", -67.0, 67.8, 150.0, 1, 0.0, json!({}));
    for (i, y) in arange(52.0, 99.0, 6.1).into_iter().enumerate() {
        let s = (i % 3) as i64;
        p(c, "turbine", -81.7, y, 0.0, s, 0.0, json!({}));
        p(c, "vent_mushroom", -66.2, y + 1.7, 0.0, s, 0.0, json!({}));
    }
    let items: [(&str, f32, f32, f32, i64); 31] = [
        ("skylight_ridge", -73.2, 52.4, 90.0, 1),
        ("skylight_ridge", -73.2, 49.2, 90.0, 1),
        ("skylight_pyramid", -80.2, 87.0, 0.0, 1),
        ("skylight_pyramid", -80.2, 66.3, 0.0, 1),
        ("hatch", -75.0, 77.4, 0.0, 1),
        ("stack", -74.4, 88.4, 0.0, 1),
        ("exhaust_hood", -74.8, 71.0, 90.0, 1),
        ("condenser", -66.9, 76.2, 0.0, 1),
        ("condenser", -66.9, 77.6, 0.0, 2),
        ("condenser", -68.2, 76.9, 0.0, 1),
        ("elec_box", -78.3, 68.8, 90.0, 1),
        ("tarp", -71.6, 67.6, 20.0, 1),
        ("pallet", -78.6, 60.4, 15.0, 1),
        ("plank_pile", -66.5, 50.3, 85.0, 1),
        ("crates", -79.8, 55.0, 10.0, 1),
        ("cable_spool", -79.2, 62.3, 0.0, 1),
        ("bucket_junk", -72.5, 75.3, 0.0, 1),
        ("gas_bottle", -80.4, 57.8, 0.0, 1),
        ("sandbags", -67.0, 88.2, 90.0, 1),
        ("whips", -66.2, 99.0, 0.0, 1),
        ("tv_aerial", -82.2, 96.5, 0.0, 1),
        ("vent_pipe", -76.8, 82.4, 0.0, 1),
        ("vent_goose", -75.6, 84.0, 40.0, 1),
        ("split_unit", -80.9, 76.6, 90.0, 1),
        ("split_unit", -80.9, 78.0, 90.0, 2),
        ("hvac_duct_stub", -72.6, 90.0, 0.0, 1),
        ("skylight_ridge", -98.0, 56.0, 0.0, 1),
        ("skylight_ridge", -98.0, 66.0, 0.0, 1),
        ("rtu", -99.5, 76.0, 0.0, 1),
        ("rtu", -99.5, 86.0, 0.0, 2),
        ("tank_steel", -100.0, 95.0, 0.0, 1),
    ];
    for &(k, x, y, a, s) in &items {
        p(c, k, x, y, a, s, 0.0, json!({}));
    }
    K::duct_run(
        c,
        &[
            [-76.4, 60.2, z + 1.1],
            [-72.9, 60.2, z + 1.1],
            [-72.9, 75.6, z + 1.1],
            [-76.6, 75.6, z + 1.1],
            [-76.6, 90.0, z + 1.1],
        ],
        0.8,
        0.6,
        1,
        Some(z),
        "metal_galv",
    );
    K::duct_run(
        c,
        &[
            [-69.6, 75.0, z + 0.9],
            [-69.6, 77.8, z + 0.9],
            [-75.6, 77.8, z + 0.9],
        ],
        0.6,
        0.45,
        2,
        Some(z),
        "metal_galv",
    );
    K::pipe_run(
        c,
        &[[-65.6, 47.5, z + 0.3], [-65.6, 98.0, z + 0.3]],
        0.10,
        3,
        1,
        None,
        Some(z),
        "metal_galv",
        true,
        false,
    );
    K::pipe_run(
        c,
        &[[-65.6, 60.0, z + 0.32], [-67.4, 60.0, z + 0.32]],
        0.08,
        2,
        2,
        None,
        Some(z),
        "metal_galv",
        true,
        false,
    );
    K::pipe_run(
        c,
        &[[-82.6, 49.5, z + 0.25], [-82.6, 98.5, z + 0.25]],
        0.07,
        2,
        3,
        None,
        Some(z),
        "metal_galv",
        true,
        true,
    );
    K::pipe_run(
        c,
        &[
            [-82.4, 84.6, z + 0.3],
            [-73.5, 84.6, z + 0.3],
            [-73.5, 82.2, z + 0.3],
        ],
        0.07,
        2,
        4,
        None,
        Some(z),
        "metal_galv",
        true,
        false,
    );
    let cables: [&[(f32, f32)]; 3] = [
        &[(-80.0, 80.2), (-78.1, 76.0), (-78.9, 70.2)],
        &[(-67.4, 68.0), (-70.5, 69.6), (-72.2, 74.6), (-74.4, 77.0)],
        &[(-79.0, 54.0), (-77.8, 59.6), (-79.2, 64.5), (-78.7, 68.4)],
    ];
    for (i, q) in cables.iter().enumerate() {
        let pts: Vec<[f32; 3]> = q.iter().map(|&(x, y)| [x, y, z + 0.02]).collect();
        K::cable_run(c, &pts, 0.018, 5, i as i64, false, 0.25);
    }
    K::railing(
        c,
        &[[-64.9, 46.0, Z + 0.2], [-64.9, 100.6, Z + 0.2]],
        0.75,
        1,
        false,
        0.0,
        1.8,
        false,
        "metal_galv",
        0.024,
    );
    K::ladder(
        c,
        [-63.55, 98.6, 0.0],
        [-63.55, 98.6, Z + 0.9],
        true,
        [1.0, 0.0, 0.0],
        1,
        "metal_galv",
        0.9,
    );
    // K.debris do Python usa seed string ('shed'); a API Rust usa i64.
    K::debris(
        c,
        &[
            [MX1 + 0.4, Y0 + 1.0],
            [X1 - 1.0, Y0 + 1.0],
            [X1 - 1.0, Y1 - 1.0],
            [MX1 + 0.4, Y1 - 1.0],
        ],
        z + 0.02,
        0.55,
        0,
        0.05,
        &[
            [-72.2, 58.8, -67.2, 66.4],
            [-79.2, 55.8, -73.6, 65.0],
            [-70.9, 70.0, -68.3, 75.0],
            [-72.8, 77.5, -69.2, 88.0],
        ],
    );
}

/// Porto de `warehouse.py::build()`.
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    let mut c = collection("warehouse");
    let mut b = Builder::new("shed");
    walls(&mut b);
    roof(&mut b, &mut c);
    b.obj("shed", &mut c, None);
    plant(&mut c);
    c.to_parts()
}
