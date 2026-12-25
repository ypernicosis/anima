//! Port fiel de `examples/harbour/assets/cranes.py`: dois guindastes STS (gantry de
//! navio) com vigas-caixão soldadas e enrijecedores, portal, contraventamento, A-frame,
//! estais, casa de máquinas, trole, cabine, cabos, spreader, escadas, bogies e letreiros.

use super::stacks;
use super::{arange, beam0, bx, cyl0, text, tube0};
use crate::math::{add, frame, mul, sub, Mat4, V3};
use crate::mesh::{collection, place, Builder, Part};
use serde_json::Value;

pub const XS: f32 = -3.5;
pub const XL: f32 = -28.0;
pub const ZG: f32 = 37.0;
const P: &str = "hb_crane";
const Q: &str = "hb_crane_white";

/// Viga-caixão soldada: corpo, flanges salientes, enrijecedores de alma.
#[allow(clippy::too_many_arguments)]
pub fn girder(b: &mut Builder, p0: V3, p1: V3, w: f32, h: f32, mat: &str, step: f32, up: V3) {
    let (m, l) = frame(p0, p1, up);
    let k = b.rng.random();
    b.boxm(
        [-w / 2.0, -h / 2.0, 0.0],
        [w / 2.0, h / 2.0, l],
        mat,
        0.02,
        Some(m),
        Some(k),
        "",
    );
    for &s in &[-1.0f32, 1.0] {
        b.boxm(
            [-w / 2.0 - 0.07, s * h / 2.0 - 0.03, 0.0],
            [w / 2.0 + 0.07, s * h / 2.0 + 0.03, l],
            mat,
            0.0,
            Some(m),
            Some(k),
            "",
        );
    }
    for z in arange(step as f64, (l - 0.2) as f64, step as f64) {
        for &s in &[-1.0f32, 1.0] {
            b.boxm(
                [s * w / 2.0, -h / 2.0 + 0.04, z - 0.02],
                [s * (w / 2.0 + 0.05), h / 2.0 - 0.04, z + 0.02],
                mat,
                0.0,
                Some(m),
                Some(k),
                "",
            );
        }
    }
}

/// Passarela de grelha com postes e dois corrimãos.
pub fn walk(b: &mut Builder, p0: V3, p1: V3, w: f32) {
    let d0 = sub(p1, p0);
    let l = crate::math::len(d0);
    let d = mul(d0, 1.0 / l);
    let n = [-d[1], d[0], 0.0];
    beam0(b, p0, p1, w, 0.05, "metal_galv_dirty");
    for &s in &[-1.0f32, 1.0] {
        let ee = mul(n, s * w / 2.0);
        for &h in &[0.55f32, 1.08] {
            let q0 = add(add(p0, ee), [0.0, 0.0, h]);
            let q1 = add(add(p1, ee), [0.0, 0.0, h]);
            b.cyl(q0, q1, 0.022, "paint_yellow", 5, None, false, None, true);
        }
        for k in arange(0.0, l as f64 + 0.01, 1.6) {
            let a = add(add(p0, ee), mul(d, k));
            b.cyl(
                a,
                add(a, [0.0, 0.0, 1.08]),
                0.022,
                "paint_yellow",
                5,
                None,
                false,
                None,
                true,
            );
        }
        beam0(
            b,
            add(add(p0, ee), [0.0, 0.0, 0.08]),
            add(add(p1, ee), [0.0, 0.0, 0.08]),
            0.01,
            0.12,
            "paint_yellow",
        );
    }
}

/// Escada de aço em zigue-zague encostada na perna do lado da terra.
pub fn stairs(b: &mut Builder, x: f32, y0: f32, z0: f32, z1: f32, rise: f32, run: f32) {
    let mut z = z0;
    let mut s = 1.0f32;
    while z < z1 - 0.5 {
        let h = rise.min(z1 - z);
        let a: V3 = [x, if s > 0.0 { y0 } else { y0 + run }, z];
        let e: V3 = [x, if s > 0.0 { y0 + run } else { y0 }, z + h];
        for &o in &[-0.36f32, 0.36] {
            beam0(
                b,
                add(a, [o, 0.0, 0.0]),
                add(e, [o, 0.0, 0.0]),
                0.05,
                0.20,
                "paint_yellow",
            );
            cyl0(
                b,
                add(a, [o, 0.0, 1.0]),
                add(e, [o, 0.0, 1.0]),
                0.02,
                "paint_yellow",
                5,
            );
            for &t in &[0.0f32, 0.33, 0.66, 1.0] {
                let p = add(a, mul(sub(e, a), t));
                cyl0(
                    b,
                    add(p, [o, 0.0, 0.0]),
                    add(p, [o, 0.0, 1.0]),
                    0.018,
                    "paint_yellow",
                    5,
                );
            }
        }
        for t in arange(0.05, 1.0, 0.075) {
            let c = add(a, mul(sub(e, a), t));
            bx(
                b,
                sub(c, [0.34, 0.13, 0.015]),
                add(c, [0.34, 0.13, 0.015]),
                "metal_galv_dirty",
                0.0,
            );
        }
        bx(
            b,
            sub(e, [0.5, 0.75, 0.03]),
            add(e, [0.5, 0.75, 0.03]),
            "metal_galv_dirty",
            0.0,
        );
        z += h;
        s = -s;
    }
}

/// Um guindaste STS completo no sistema local do módulo `cranes`.
pub fn crane(b: &mut Builder, n: usize, trolley: f32, hook: f32, boom: f32) {
    let g = 3.3f32;
    for &x in &[XS, XL] {
        for &s in &[-1.0f32, 1.0] {
            let y = s * 9.2;
            bx(b, [x - 0.9, y - 3.6, 1.1], [x + 0.9, y + 3.6, 1.9], P, 0.05);
            for &qq in &[-2.5f32, -0.85, 0.85, 2.5] {
                cyl0(
                    b,
                    [x - 0.16, y + qq, 0.48],
                    [x + 0.16, y + qq, 0.48],
                    0.43,
                    "metal_rust_dark",
                    18,
                );
                bx(
                    b,
                    [x - 0.42, y + qq - 0.62, 0.42],
                    [x + 0.42, y + qq + 0.62, 1.05],
                    P,
                    0.04,
                );
                cyl0(
                    b,
                    [x + 0.42, y + qq, 0.5],
                    [x + 0.62, y + qq, 0.5],
                    0.2,
                    "metal_dark",
                    10,
                );
            }
            bx(
                b,
                [x - 0.2, y + s * 3.6, 1.2],
                [x + 0.2, y + s * 4.2, 1.6],
                "paint_yellow",
                0.03,
            );
            cyl0(
                b,
                [x, y + s * 4.2, 1.4],
                [x, y + s * 4.6, 1.4],
                0.2,
                "rubber_black",
                10,
            );
            girder(
                b,
                [x, y, 1.9],
                [x, s * 8.2, 14.2],
                1.25,
                1.55,
                P,
                2.0,
                [0.0, 1.0, 0.0],
            );
            girder(
                b,
                [x, s * 8.2, 14.2],
                [x, s * (g + 1.6), ZG - 1.6],
                1.10,
                1.35,
                P,
                2.0,
                [0.0, 1.0, 0.0],
            );
            bx(
                b,
                [x - 0.64, y - 0.80, 3.0],
                [x + 0.64, y + 0.80, 4.1],
                Q,
                0.0,
            );
        }
        girder(
            b,
            [x, -9.6, 2.7],
            [x, 9.6, 2.7],
            1.1,
            1.5,
            P,
            2.4,
            [0.0, 0.0, 1.0],
        );
        girder(
            b,
            [x, -8.6, 14.4],
            [x, 8.6, 14.4],
            1.15,
            1.7,
            P,
            2.4,
            [0.0, 0.0, 1.0],
        );
        girder(
            b,
            [x, -g - 2.4, ZG - 2.0],
            [x, g + 2.4, ZG - 2.0],
            1.2,
            1.5,
            P,
            2.4,
            [0.0, 0.0, 1.0],
        );
    }
    for &s in &[-1.0f32, 1.0] {
        girder(
            b,
            [XL, s * 8.2, 14.4],
            [XS, s * 8.2, 14.4],
            1.0,
            1.5,
            P,
            2.4,
            [0.0, 0.0, 1.0],
        );
        cyl0(
            b,
            [XL, s * 7.9, 15.2],
            [XS - 0.4, s * 5.3, ZG - 2.6],
            0.40,
            P,
            12,
        );
        cyl0(b, [XS, s * 7.9, 15.2], [-14.0, s * 6.6, 25.5], 0.28, P, 10);
        girder(
            b,
            [-50.0, s * g, ZG],
            [boom, s * g, ZG],
            0.95,
            1.9,
            P,
            2.6,
            [0.0, 0.0, 1.0],
        );
        bx(
            b,
            [-50.0, s * g - 0.06, ZG + 0.97],
            [boom, s * g + 0.06, ZG + 1.07],
            "metal_alu",
            0.0,
        );
        walk(
            b,
            [-49.0, s * (g + 1.25), ZG + 0.45],
            [boom - 1.0, s * (g + 1.25), ZG + 0.45],
            0.8,
        );
        for xx in arange(-48.0, boom as f64, 4.0) {
            beam0(
                b,
                [xx, s * (g + 0.45), ZG - 0.3],
                [xx, s * (g + 1.65), ZG + 0.4],
                0.07,
                0.10,
                P,
            );
        }
        for &xx in &[-46.0f32, -38.0, -16.0, 8.0, 18.0, 30.0, 42.0, boom - 2.0] {
            bx(
                b,
                [xx - 0.28, s * (g + 1.75) - 0.14, ZG - 0.55],
                [xx + 0.28, s * (g + 1.75) + 0.14, ZG - 0.25],
                "metal_grey",
                0.02,
            );
            bx(
                b,
                [xx - 0.24, s * (g + 1.75) - 0.11, ZG - 0.575],
                [xx + 0.24, s * (g + 1.75) + 0.11, ZG - 0.55],
                "hb_flood",
                0.0,
            );
        }
        let top: V3 = [XS + 1.0, s * 1.5, 60.0];
        girder(
            b,
            [XS, s * g, ZG + 0.9],
            top,
            0.75,
            0.95,
            P,
            2.4,
            [0.0, 1.0, 0.0],
        );
        girder(
            b,
            [XL + 6.0, s * g, ZG + 0.9],
            sub(top, [0.6, 0.0, 0.8]),
            0.55,
            0.65,
            P,
            3.0,
            [0.0, 1.0, 0.0],
        );
        for &xx in &[22.0f32, boom - 5.0] {
            let tgt = [xx, s * g, ZG + 1.3];
            cyl0(b, top, tgt, 0.13, P, 8);
            let m = mul(add(top, tgt), 0.5);
            bx(
                b,
                sub(m, [0.5, 0.16, 0.16]),
                add(m, [0.5, 0.16, 0.16]),
                P,
                0.02,
            );
            bx(
                b,
                [xx - 0.6, s * g - 0.2, ZG + 0.9],
                [xx + 0.6, s * g + 0.2, ZG + 1.7],
                P,
                0.03,
            );
        }
        cyl0(b, top, [-44.0, s * g, ZG + 1.2], 0.12, P, 8);
    }
    for &z in &[43.5f32, 50.0, 56.0] {
        let t = (z - ZG - 0.9) / (60.0 - ZG - 0.9);
        let w = g + (1.5 - g) * t;
        beam0(b, [XS + t, -w, z], [XS + t, w, z], 0.35, 0.45, P);
        cyl0(
            b,
            [XS + t, -w, z],
            [XS + t + 0.28, w * 0.8, z + 5.4],
            0.10,
            P,
            8,
        );
    }
    bx(b, [XS + 0.1, -2.1, 59.6], [XS + 2.0, 2.1, 60.6], P, 0.05);
    walk(b, [XS - 0.4, -2.4, 60.7], [XS - 0.4, 2.4, 60.7], 0.8);
    for &yy in &[-1.0f32, -0.5, 0.5, 1.0] {
        cyl0(
            b,
            [XS + 1.0, yy, 60.4],
            [XS + 1.0, yy, 61.5],
            0.75,
            "metal_grey",
            18,
        );
    }
    cyl0(
        b,
        [XS + 1.4, 0.0, 60.6],
        [XS + 1.4, 0.0, 64.5],
        0.04,
        "metal_galv",
        6,
    );
    cyl0(
        b,
        [XS + 1.4, 0.0, 64.5],
        [XS + 1.4, 0.0, 64.8],
        0.10,
        "hb_tail",
        8,
    );
    for xx in arange(-48.0, boom as f64 + 0.1, 8.7) {
        bx(
            b,
            [xx - 0.25, -g, ZG - 0.75],
            [xx + 0.25, g, ZG - 0.25],
            P,
            0.02,
        );
    }
    bx(
        b,
        [-50.4, -g - 0.6, ZG - 1.0],
        [-50.0, g + 0.6, ZG + 1.0],
        P,
        0.03,
    );
    bx(
        b,
        [boom, -g - 0.6, ZG - 1.0],
        [boom + 0.4, g + 0.6, ZG + 1.0],
        P,
        0.03,
    );
    for &yy in &[-g, g] {
        cyl0(
            b,
            [boom + 0.2, yy, ZG + 1.0],
            [boom + 0.2, yy, ZG + 1.4],
            0.10,
            "hb_tail",
            8,
        );
    }
    // casa de máquinas no back reach
    let x0 = -46.5f32;
    let x1 = -32.0f32;
    let zh = ZG + 1.15;
    bx(b, [x0, -4.6, zh], [x1, 4.6, zh + 5.0], Q, 0.05);
    for xx in arange(x0 as f64 + 0.3, x1 as f64, 0.72) {
        bx(
            b,
            [xx, -4.66, zh + 0.1],
            [xx + 0.09, 4.66, zh + 4.9],
            Q,
            0.0,
        );
    }
    bx(
        b,
        [x0 - 0.3, -4.9, zh + 5.0],
        [x1 + 0.3, 4.9, zh + 5.2],
        "metal_grey",
        0.03,
    );
    for &yy in &[-4.68f32, 4.62] {
        for &xx in &[x0 + 1.2, x0 + 4.2] {
            bx(
                b,
                [xx, yy, zh + 2.6],
                [xx + 1.6, yy + 0.06, zh + 3.9],
                "metal_louvre_dark",
                0.0,
            );
        }
        bx(
            b,
            [x0 + 7.6, yy, zh + 0.1],
            [x0 + 8.7, yy + 0.06, zh + 2.3],
            "paint_yellow",
            0.0,
        );
    }
    walk(
        b,
        [x0 - 0.2, -5.5, zh - 0.05],
        [x1 + 0.5, -5.5, zh - 0.05],
        0.9,
    );
    walk(
        b,
        [x0 - 0.2, 5.5, zh - 0.05],
        [x1 + 0.5, 5.5, zh - 0.05],
        0.9,
    );
    // trole
    bx(
        b,
        [trolley - 3.2, -g - 0.3, ZG + 0.95],
        [trolley + 3.2, g + 0.3, ZG + 1.5],
        "hb_safety",
        0.04,
    );
    bx(
        b,
        [trolley - 2.2, -1.9, ZG + 1.5],
        [trolley + 1.6, 1.9, ZG + 3.2],
        Q,
        0.05,
    );
    for &qq in &[-2.7f32, 2.5] {
        for &yy in &[-1.6f32, 1.6] {
            cyl0(
                b,
                [trolley + qq, yy - 0.5, ZG + 1.9],
                [trolley + qq, yy + 0.5, ZG + 1.9],
                0.5,
                "metal_dark",
                14,
            );
        }
    }
    for &qq in &[-1.0f32, 0.7] {
        bx(
            b,
            [trolley + qq - 0.9, -1.95, ZG + 3.2],
            [trolley + qq + 0.1, -0.6, ZG + 3.75],
            "metal_grey",
            0.03,
        );
    }
    // cabine
    let c0 = trolley - 5.6;
    bx(
        b,
        [c0 - 1.5, -1.3, ZG - 4.6],
        [c0 + 1.5, 1.3, ZG - 2.1],
        Q,
        0.08,
    );
    bx(
        b,
        [c0 - 1.2, -1.32, ZG - 4.2],
        [c0 + 1.2, -1.30, ZG - 2.9],
        "veh_glass_tint",
        0.0,
    );
    bx(
        b,
        [c0 + 1.50, -1.1, ZG - 4.5],
        [c0 + 1.52, 1.1, ZG - 2.8],
        "veh_glass_tint",
        0.0,
    );
    bx(
        b,
        [c0 - 0.5, -0.4, ZG - 2.35],
        [c0 + 0.5, 0.4, ZG - 2.12],
        "hb_cabin",
        0.0,
    );
    for &qq in &[-1.2f32, 1.2] {
        for &yy in &[-1.1f32, 1.1] {
            beam0(
                b,
                [c0 + qq, yy, ZG - 2.1],
                [c0 + qq, yy, ZG + 1.0],
                0.12,
                0.12,
                P,
            );
        }
    }
    // cabos do trole até o spreader
    for &xx in &[-2.7f32, 2.5] {
        for &yy in &[-1.9f32, -1.3, 1.3, 1.9] {
            b.cyl(
                [trolley + xx * 0.98, yy, ZG + 1.9],
                [trolley + xx * 0.36, yy * 1.15, hook + 1.7],
                0.024,
                "metal_black",
                5,
                None,
                false,
                None,
                true,
            );
        }
    }
    bx(
        b,
        [trolley - 1.1, -2.6, hook + 0.95],
        [trolley + 1.1, 2.6, hook + 1.7],
        "paint_yellow",
        0.05,
    );
    bx(
        b,
        [trolley - 0.35, -6.05, hook + 0.35],
        [trolley + 0.35, 6.05, hook + 0.85],
        "paint_yellow",
        0.03,
    );
    for &yy in &[-5.95f32, 5.95] {
        bx(
            b,
            [trolley - 1.2, yy - 0.16, hook + 0.02],
            [trolley + 1.2, yy + 0.16, hook + 0.6],
            "paint_yellow",
            0.03,
        );
    }
    // escada, passarela, tubo, polia e letreiros
    stairs(b, XL - 1.6, -2.2, 2.7, ZG - 1.5, 3.6, 4.4);
    walk(
        b,
        [XL - 1.6, -2.4, ZG - 1.5],
        [XL - 1.6, 4.8, ZG - 1.5],
        1.0,
    );
    tube0(
        b,
        &[
            [XS + 0.9, 8.4, 2.5],
            [XS + 0.9, 8.4, 13.4],
            [XS + 0.9, 5.4, 34.0],
        ],
        0.09,
        "metal_galv",
        6,
        None,
    );
    cyl0(
        b,
        [XL - 1.9, 9.2, 4.2],
        [XL - 1.2, 9.2, 4.2],
        2.1,
        "metal_grey",
        26,
    );
    b.ring(
        [XL - 1.95, 9.2, 4.2],
        2.25,
        2.05,
        0.05,
        "paint_yellow",
        26,
        Some(Mat4::r(90.0, 1)),
        None,
    );
    bx(b, [XL + 0.7, 5.6, 1.9], [XL + 1.9, 8.1, 4.3], Q, 0.04);
    text(
        b,
        "NORDHAVN TERMINAL",
        stacks::face(-15.8, -8.79, 14.42, 'S'),
        0.95,
        "hb_mark",
        1.05,
        0.03,
        0.0,
    );
    text(
        b,
        &format!("STS {}", n),
        stacks::face(-35.3, -4.73, zh + 3.1, 'S'),
        1.5,
        "hb_crane",
        1.0,
        0.04,
        0.0,
    );
    for &xx in &[XS, XL] {
        for &s in &[-1.0f32] {
            text(
                b,
                &format!("{}", n),
                stacks::face(xx, s * 9.2 - 0.83, 6.2, 'S'),
                1.6,
                "hb_mark",
                1.0,
                0.02,
                0.0,
            );
        }
    }
}

/// Porto de `cranes.py::build()`.
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    let mut c = collection("cranes");
    for &(n, y, trolley, hook, v) in &[
        (4usize, 137.0f32, 15.0f32, 24.5f32, 4usize),
        (5, 223.5, -15.6, 12.0, 2),
    ] {
        let mut b = Builder::new(&format!("('sts', {})", n));
        crane(&mut b, n, trolley, hook, 56.0);
        b.obj(&format!("sts{}", n), &mut c, Some(Mat4::t(0.0, y, 0.0)));
        place(
            &stacks::mesh(12.19, v),
            Mat4::t(trolley, y, hook - 2.6),
            &mut c,
            Some(&format!("cont_12_{}", v)),
        );
    }
    c.to_parts()
}
