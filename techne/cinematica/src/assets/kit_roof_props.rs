//! Kinds do kit de telhado (parte 1): tanques, torre de resfriamento, chillers, mastro e antenas.
//! Port fiel de `source/assets/kit_roof.py`.

use super::kr_core::*;
use crate::math::*;
use crate::mesh::{Builder, Mat4};
use serde_json::Value;

// ================================================================ tanques

pub fn tank_wood(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let r = pf(p, "r", 2.1);
    let h = pf(p, "h", 4.0);
    let leg = pf(p, "leg", 2.2);
    let roof = ps(p, "roof", "panel");
    let ladder_side = pf(p, "ladder_side", 215.0);
    let cage = pb(p, "cage", true);
    let pipes_on = pb(p, "pipes", true);
    let body_mat = ps(p, "body_mat", "kit_cedar");
    let roof_mat = popt_s(p, "roof_mat");
    let steel_mat = ps(p, "steel_mat", RUST);
    let hoops: Option<usize> = if has_param(p, "hoops") {
        let v = pi(p, "hoops", 0);
        if v > 0 {
            Some(v as usize)
        } else {
            None
        }
    } else {
        None
    };
    let rise = pf(p, "rise", 0.68);

    let half = r * 0.94;
    let joists_stand = ((r * 3.4) as i32).max(5) as usize;
    let zs = stand(
        mb,
        half,
        leg,
        &steel_mat,
        &StandOpt {
            joists: joists_stand,
            ..Default::default()
        },
    );
    let nj = ((r * 3.6) as i32).max(6) as usize;
    for k in 0..nj {
        let x = -r * 0.93 + 1.86 * r * k as f32 / (nj - 1) as f32;
        let l = ((r * 1.02) * (r * 1.02) - x * x).max(0.1).sqrt() + 0.05;
        mb.boxm(
            [x - 0.055, -l, zs],
            [x + 0.055, l, zs + 0.17],
            "kit_board",
            0.01,
            None,
            None,
            "",
        );
    }
    let zb = zs + 0.17;
    lathe(
        mb,
        &[(0.0, zb), (r - 0.05, zb), (r - 0.05, zb + 0.1)],
        &body_mat,
        48,
        None,
    );

    // tábuas: pranchas individuais com junta em V, pontas e deslocamentos irregulares, afunilando
    let n = (py_round(2.0 * std::f32::consts::PI * r / 0.135) as i32).max(1) as usize;
    let wd = std::f32::consts::PI / n as f32;
    let mut off: Vec<f32> = (0..n).map(|_| rr.normal(0.0025)).collect();
    let mask: Vec<bool> = (0..n).map(|_| rr.random() < 0.05).collect();
    for i in 0..n {
        if mask[i] {
            off[i] -= 0.008;
        }
    }
    let z0v: Vec<f32> = (0..n)
        .map(|_| zb - 0.015 - rr.uniform(0.0, 0.015))
        .collect();
    let z1v: Vec<f32> = (0..n).map(|_| zb + h + rr.uniform(0.0, 0.03)).collect();
    let tp = 0.965f32;
    let ch = 0.013 / r.max(1e-6);
    let lv = 5usize;
    let ts = linspace_f32(0.0, 1.0, lv);
    let rows_per = lv * 4;
    let mut verts: Vec<V3> = Vec::with_capacity(n * rows_per);
    for i in 0..n {
        let a = i as f32 * 2.0 * std::f32::consts::PI / n as f32;
        for &t in &ts {
            let r1 = r * (1.0 + (tp - 1.0) * t) + 0.012 * (std::f32::consts::PI * t).sin();
            for (da, dr) in [
                (-wd, -0.022f32),
                (-wd + ch, 0.0),
                (wd - ch, 0.0),
                (wd, -0.022),
            ] {
                let q = r1 + dr + if dr == 0.0 { off[i] } else { 0.0 };
                verts.push([
                    q * (a + da).cos(),
                    q * (a + da).sin(),
                    z0v[i] + (z1v[i] - z0v[i]) * t,
                ]);
            }
        }
    }
    let rn: Vec<f32> = (0..n).map(|_| rr.random()).collect();
    let w = 2.0 * r * wd;
    let mut faces: Vec<Vec<u32>> = Vec::with_capacity((lv - 1) * 3 * n);
    let mut uvs: Vec<Vec<[f32; 2]>> = Vec::with_capacity((lv - 1) * 3 * n);
    let mut rnds: Vec<f32> = Vec::with_capacity((lv - 1) * 3 * n);
    for k in 0..(lv - 1) {
        for j in 0..3 {
            let q = k * 4 + j;
            let u0 = j as f32 * w / 3.0;
            let u1 = (j as f32 + 1.0) * w / 3.0;
            let v0 = ts[k] * h;
            let v1 = ts[k + 1] * h;
            for i in 0..n {
                let base = (i * rows_per) as u32;
                faces.push(vec![
                    base + q as u32,
                    base + q as u32 + 1,
                    base + q as u32 + 5,
                    base + q as u32 + 4,
                ]);
                let du = i as f32 * w;
                let dv = rn[i] * 3.0;
                uvs.push(vec![
                    [u0 + du, v0 + dv],
                    [u1 + du, v0 + dv],
                    [u1 + du, v1 + dv],
                    [u0 + du, v1 + dv],
                ]);
                rnds.push(rn[i]);
            }
        }
    }
    add_face_rnds_uv(mb, verts, faces, &body_mat, Some(uvs), &rnds, false);

    lathe(
        mb,
        &[
            (r * tp, zb + h + 0.005),
            (r * tp - 0.08, zb + h + 0.005),
            (r * tp - 0.08, zb + h - 0.06),
        ],
        &body_mat,
        48,
        None,
    );

    // aros: espaçamento cresce com a altura (pressão d'água), lugs defasados
    let nh = hoops.unwrap_or_else(|| py_round(h * 2.9).max(8.0) as usize);
    let mut g: Vec<f32> = linspace_f32(0.0, 1.0, nh.max(1));
    for v in &mut g {
        *v = v.powf(1.38);
    }
    for (k, &t) in g.iter().enumerate() {
        let z = zb + 0.14 + t * (h - 0.4);
        let u = (z - zb) / h;
        let r1 = r * (1.0 + (tp - 1.0) * u) + 0.012 * (std::f32::consts::PI * u).sin() + 0.010;
        let nx = rr.normal(0.12);
        let ny = rr.normal(0.12);
        let tilt = rmat(nx, 0).mul(rmat(ny, 1));
        let rn = rr.random();
        torus_opt(
            mb,
            [0.0, 0.0, z],
            r1,
            0.016,
            &steel_mat,
            72,
            5,
            Some(tilt),
            Some(rn),
        );
        for s in 0..2 {
            let b = ((k * 37 % 90) + 25) as f32 + s as f32 * 180.0 + rr.uniform(-4.0, 4.0);
            let col0 = p_at(b + 90.0, 1.0, 0.0);
            let col2 = neg(p_at(b, -1.0, 0.0));
            let mut col1 = [0.0f32, 0.0, 1.0];
            let col3 = p_at(b, r1 + 0.006, z);
            let mut f = Mat4::IDENTITY;
            for row in 0..3 {
                f.0[row * 4] = col0[row];
                f.0[row * 4 + 1] = col1[row];
                f.0[row * 4 + 2] = col2[row];
                f.0[row * 4 + 3] = col3[row];
            }
            col1 = cross(col2, col0);
            for row in 0..3 {
                f.0[row * 4 + 1] = col1[row];
            }
            mb.boxm(
                [-0.075, -0.03, -0.012],
                [0.075, 0.03, 0.035],
                &steel_mat,
                0.008,
                Some(f),
                Some(rn),
                "",
            );
            for e in [-1.0f32, 1.0] {
                let q = f.point([e * 0.075, 0.0, 0.014]);
                let q2 = f.point([e * 0.14, 0.0, 0.010]);
                mb.cyl(q, q2, 0.016, &steel_mat, 6, None, true, Some(rn), true);
            }
        }
    }

    let rm = roof_mat.unwrap_or_else(|| {
        match roof.as_str() {
            "shingle" => "wood_tank_roof",
            "metal" => "metal_galv_dirty",
            _ => "kit_cedar_roof",
        }
        .to_string()
    });
    let on = cone_roof(
        mb,
        r * tp,
        zb + h + 0.02,
        r * rise,
        &rm,
        rr,
        &roof,
        0.14,
        None,
        14,
        Some(if roof == "metal" { 0.27 } else { 0.13 }),
    );
    roof_hatch(mb, &on, ladder_side, &rm, GALV);
    let o = p_at(ladder_side, 1.0, 0.0);
    let ladder_mat = if rr.random() < 0.5 { &steel_mat } else { GALV };
    let mut lo = LadderOpt::new(ladder_mat);
    lo.cage = cage;
    lo.standoff = 0.2;
    lo.ext = 0.55;
    ladder_fixed(
        mb,
        p_at(ladder_side, r + 0.2, 0.05),
        p_at(ladder_side, r + 0.2, zb + h + 0.1),
        o,
        &lo,
    );
    if pipes_on {
        tank_pipes(mb, r, zb, h, ladder_side, rr, GALV, 0.17);
    }
    Vec::new()
}

pub fn tank_steel(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let r = pf(p, "r", 3.2);
    let h = pf(p, "h", 7.0);
    let leg = pf(p, "leg", 2.4);
    let ladder_side = pf(p, "ladder_side", 200.0);
    let cage = pb(p, "cage", true);
    let courses = psz(p, "courses", 5);
    let body_mat = ps(p, "body_mat", GALV);
    let roof_mat = ps(p, "roof_mat", GALV);
    let steel_mat = ps(p, "steel_mat", "metal_galv_dirty");
    let pipes_on = pb(p, "pipes", true);

    let half = r * 1.12;
    let zs = stand(
        mb,
        half,
        leg,
        &steel_mat,
        &StandOpt {
            beam: 0.32,
            col: 0.26,
            joists: 0,
            style: "v".to_string(),
            timber: false,
        },
    );
    let nb = (r * 2.4) as i32;
    if nb > 1 {
        for k in 0..nb {
            let y = -r * 0.92 + 1.84 * r * k as f32 / (nb - 1) as f32;
            mb.ibeam(
                [-half, y, zs - 0.1],
                [half, y, zs - 0.1],
                0.14,
                0.2,
                &steel_mat,
                0.016,
                [0.0, 0.0, 1.0],
                None,
            );
        }
    }
    let zb = zs + 0.02;
    lathe(
        mb,
        &[
            (0.0, zb),
            (r + 0.07, zb),
            (r + 0.07, zb + 0.03),
            (r, zb + 0.03),
        ],
        &steel_mat,
        64,
        None,
    );
    let mut z = zb + 0.03;
    let hh = h / courses.max(1) as f32;
    let mut riv: Vec<(V3, V3)> = Vec::new();
    for k in 0..courses {
        let o = if k % 2 != 0 { 0.008 } else { 0.0 };
        let r1 = r + o + rr.uniform(-0.002, 0.002);
        let ns = 5usize;
        let st = rr.uniform(0.0, 72.0);
        for q in 0..ns {
            let a0 = st + q as f32 * 72.0;
            lathe_arc(
                mb,
                &[(r1, z), (r1, z + hh)],
                &body_mat,
                16,
                None,
                a0,
                a0 + 72.0,
            );
            lathe_arc(
                mb,
                &[
                    (r1, z + 0.01),
                    (r1 + 0.012, z + 0.01),
                    (r1 + 0.012, z + hh - 0.01),
                    (r1, z + hh - 0.01),
                ],
                &body_mat,
                2,
                None,
                a0 - 0.9,
                a0 + 0.9,
            );
            for e in [-0.55f32, 0.55] {
                for zz in arange_f32(z + 0.08, z + hh - 0.05, 0.11) {
                    riv.push((p_at(a0 + e, r1 + 0.012, zz), p_at(a0, 1.0, 0.0)));
                }
            }
        }
        if k != 0 {
            lathe(
                mb,
                &[
                    (r, z - 0.075),
                    (r + 0.02, z - 0.075),
                    (r + 0.02, z + 0.075),
                    (r, z + 0.075),
                ],
                &body_mat,
                72,
                None,
            );
            torus(mb, [0.0, 0.0, z], r + 0.026, 0.03, "metal_alu", 72, 6, None);
            torus(
                mb,
                [0.0, 0.0, z + hh * 0.42],
                r + 0.012,
                0.022,
                &body_mat,
                72,
                5,
                None,
            );
            let m = (2.0 * std::f32::consts::PI * r / 0.14) as i32;
            for s in [-0.055f32, 0.055] {
                for q in 0..m.max(0) {
                    let ang = q as f32 * 360.0 / m as f32;
                    riv.push((p_at(ang, r + 0.02, z + s), p_at(ang, 1.0, 0.0)));
                }
            }
        }
        z += hh;
    }
    let mut riv_mb = Builder::new("rivet");
    lathe(
        &mut riv_mb,
        &[(0.016, 0.0), (0.011, 0.009), (0.0, 0.013)],
        &body_mat,
        6,
        None,
    );
    let ms: Vec<Mat4> = riv.iter().map(|&(pp, nn)| facing(pp, nn)).collect();
    copies(mb, &riv_mb, &ms);
    lathe(
        mb,
        &[
            (r, z - 0.12),
            (r + 0.03, z - 0.12),
            (r + 0.03, z),
            (r + 0.09, z),
            (r + 0.09, z + 0.02),
        ],
        &body_mat,
        72,
        None,
    );
    let on = cone_roof(
        mb,
        r,
        z + 0.03,
        r * 0.56,
        &roof_mat,
        rr,
        "metal",
        0.1,
        None,
        18,
        None,
    );
    roof_hatch(mb, &on, ladder_side, &roof_mat, &roof_mat);
    let mut lo = LadderOpt::new(GALV);
    lo.cage = cage;
    lo.standoff = 0.24;
    lo.ext = 0.7;
    ladder_fixed(
        mb,
        p_at(ladder_side, r + 0.24, zb - leg + 0.2),
        p_at(ladder_side, r + 0.24, z + 0.1),
        p_at(ladder_side, 1.0, 0.0),
        &lo,
    );
    let a = ladder_side + 60.0;
    let f = facing(p_at(a, r, zb + 1.0), p_at(a, 1.0, 0.0));
    lathe(
        mb,
        &[
            (0.36, -0.05),
            (0.36, 0.16),
            (0.46, 0.16),
            (0.46, 0.2),
            (0.0, 0.2),
        ],
        &body_mat,
        24,
        Some(f),
    );
    let mut q: Vec<V3> = Vec::new();
    for k in 0..16 {
        let an = k as f32 * std::f32::consts::PI / 8.0;
        q.push(f.point([an.cos() * 0.41, an.sin() * 0.41, 0.2]));
    }
    bolts(mb, &q, p_at(a, 1.0, 0.0), 0.02, "metal_dark");
    if pipes_on {
        tank_pipes(mb, r + 0.02, zb, h, ladder_side + 95.0, rr, GALV, 0.2);
    }
    Vec::new()
}

// ================================================================ ventiladores e refrigeração

pub fn fan(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let r = pf(p, "r", 1.2);
    let rpm = popt_f32(p, "rpm");
    let guard = pb(p, "guard", false);
    let blades = psz(p, "blades", 9);
    let sh = popt_f32(p, "sh");
    let shroud_mat = ps(p, "shroud_mat", GALV);
    let blade_mat = ps(p, "blade_mat", "metal_alu");
    let mut rot = Vec::new();
    let shv = match sh {
        Some(v) if v != 0.0 => v,
        _ => 0.42 * r + 0.2,
    };
    add_fan(
        mb,
        &mut rot,
        rr,
        [0.0, 0.0, 0.0],
        r,
        shv,
        blades,
        rpm,
        guard,
        &shroud_mat,
        &blade_mat,
        true,
        0.29,
    );
    rot
}

pub fn cooling_tower(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = pf(p, "w", 4.6);
    let d = pf(p, "d", 7.0);
    let h = pf(p, "h", 3.6);
    let nx = psz(p, "nx", 1).max(1);
    let ny = psz(p, "ny", 1).max(1);
    let frame: Option<String> = {
        let has = p.get("frame").is_some() && !p.get("frame").map(|v| v.is_null()).unwrap_or(false);
        if !has {
            Some("rail".to_string())
        } else {
            match p.get("frame") {
                Some(Value::Bool(true)) => Some("cage".to_string()),
                Some(Value::Bool(false)) => None,
                Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.clone()),
                Some(Value::Number(n)) => Some(n.to_string()),
                _ => Some("rail".to_string()),
            }
        }
    };
    let intake = ps(p, "intake", "y");
    let fan_r = popt_f32(p, "fan_r");
    let fan_at: Option<(f32, f32)> = if has_param(p, "fan_at") {
        Some(p2(p, "fan_at", (0.0, 0.0)))
    } else {
        None
    };
    let hoops = pb(p, "hoops", true);
    let have_ladder = pb(p, "ladder", true);
    let pipes_on = pb(p, "pipes", true);
    let guard = pb(p, "guard", false);
    let mat_case = ps(p, "mat_case", "metal_white");
    let mat_trim = ps(p, "mat_trim", GALV);
    let rpm = popt_f32(p, "rpm");
    let blades: Option<usize> = if has_param(p, "blades") {
        let v = pi(p, "blades", 0);
        if v > 0 {
            Some(v as usize)
        } else {
            None
        }
    } else {
        None
    };

    let mut rot: Vec<RotorPart> = Vec::new();
    let zs = 0.32f32;
    let zb = 0.32 + (0.55f32).min(h * 0.16);
    let x = w / 2.0;
    let y = d / 2.0;
    skid(
        mb,
        w,
        d,
        zs,
        "metal_dark",
        ((w / 1.5) as i32).max(3) as usize,
    );
    mb.boxm(
        [-x - 0.06, -y - 0.06, zs],
        [x + 0.06, y + 0.06, zb],
        &mat_case,
        0.02,
        None,
        None,
        "",
    );
    for z in [zs + 0.02, zb - 0.03] {
        mb.boxm(
            [-x - 0.1, -y - 0.1, z],
            [x + 0.1, y + 0.1, z + 0.05],
            &mat_trim,
            0.012,
            None,
            None,
            "",
        );
    }
    mb.boxm(
        [-x + 0.14, -y + 0.14, zb],
        [x - 0.14, y - 0.14, h - 0.06],
        DARK,
        0.0,
        None,
        None,
        "",
    );
    let cp = 0.13f32;
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            let cx = sx * (x - cp / 2.0);
            let cy = sy * (y - cp / 2.0);
            mb.boxm(
                [cx - cp / 2.0, cy - cp / 2.0, zb],
                [cx + cp / 2.0, cy + cp / 2.0, h],
                &mat_trim,
                0.02,
                None,
                None,
                "",
            );
        }
    }
    let lo = [-x, -y, zb];
    let hi = [x, y, h - 0.02];
    for s in ['x', 'X', 'y', 'Y'] {
        let (f, lu, lv) = bf(lo, hi, s);
        let n = (py_round((lu - 2.0 * cp) / 1.15) as i32).max(2) as usize;
        let us = linspace_f32(cp, lu - cp, n + 1);
        let is_intake = intake.contains(&s.to_ascii_lowercase().to_string());
        if is_intake {
            let tp_ = 0.34f32.min(lv * 0.14);
            mb.boxm(
                [cp, lv - tp_, -0.14],
                [lu - cp, lv, -0.005],
                &mat_case,
                0.01,
                Some(f),
                None,
                "",
            );
            for pair in us.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let nv = if lv > 2.6 { 2usize } else { 1 };
                let vs = linspace_f32(0.05, lv - tp_, nv + 1);
                for vp in vs.windows(2) {
                    let (c0, c1) = (vp[0], vp[1]);
                    let mut lo_ = LouvreOpt::default_dark();
                    lo_.depth = 0.15;
                    lo_.back_d = 0.2;
                    louvre(
                        mb,
                        (
                            f.mul(tmat(a + 0.03, c0 + 0.02, -0.03)),
                            b - a - 0.06,
                            c1 - c0 - 0.05,
                        ),
                        (((c1 - c0) / 0.135) as i32).max(5) as usize,
                        &lo_,
                    );
                    mb.boxm(
                        [a, c1 - 0.035, -0.09],
                        [b, c1 + 0.025, 0.012],
                        &mat_trim,
                        0.006,
                        Some(f),
                        None,
                        "",
                    );
                }
            }
            for &u in &us {
                mb.boxm(
                    [u - 0.035, 0.0, -0.12],
                    [u + 0.035, lv - 0.02, 0.025],
                    &mat_trim,
                    0.008,
                    Some(f),
                    None,
                    "",
                );
            }
        } else {
            panels(
                mb,
                (f.mul(tmat(cp, 0.0, -0.05)), lu - 2.0 * cp, lv),
                n,
                if lv > 2.4 { 2 } else { 1 },
                &mat_case,
                &PanelOpt {
                    th: 0.04,
                    ..Default::default()
                },
            );
            let mut sub = Builder::new("rib");
            sub.boxm(
                [-0.028, 0.1, -0.02],
                [0.028, lv - 0.12, 0.016],
                &mat_case,
                0.012,
                None,
                None,
                "",
            );
            let mut ks: Vec<Mat4> = Vec::new();
            for pair in us.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let m = ((b - a) / 0.24) as i32;
                let m = m.max(2) as usize;
                for k in 0..m {
                    ks.push(f.mul(tmat(a + (b - a) * (k as f32 + 0.5) / m as f32, 0.0, -0.005)));
                }
            }
            copies(mb, &sub, &ks);
            for &u in &us[1..us.len().saturating_sub(1)] {
                mb.boxm(
                    [u - 0.04, 0.0, -0.03],
                    [u + 0.04, lv, 0.03],
                    &mat_trim,
                    0.01,
                    Some(f),
                    None,
                    "",
                );
            }
            if hoops {
                let ins = 0.55f32.min(w * 0.14);
                for &u in &us {
                    let pts = [
                        f.point([u, -0.2, 0.10]),
                        f.point([u, lv + 0.09, 0.10]),
                        f.point([u, lv + 0.09, -ins]),
                        f.point([u, lv + 0.0, -ins]),
                    ];
                    mb.tube(&pts, 0.035, &mat_trim, 8, Some(0.22), true, None);
                    for q in linspace_f32(0.3, lv - 0.4, 3) {
                        mb.boxm(
                            [u - 0.03, q, 0.0],
                            [u + 0.03, q + 0.05, 0.09],
                            &mat_trim,
                            0.0,
                            Some(f),
                            None,
                            "",
                        );
                    }
                }
            }
            let k = (n / 2).max(1);
            let dw = 0.75f32.min(us[1] - us[0] - 0.2);
            door(
                mb,
                f,
                us[k - 1] + 0.12,
                0.12,
                dw,
                1.5f32.min(lv - 0.4),
                &mat_case,
                true,
                true,
                Some(&mat_trim),
            );
            placard(
                mb,
                f.mul(tmat(0.0, 0.0, 0.018)),
                us[us.len() - 2] + 0.25,
                lv * 0.62,
                0.34,
                0.2,
                "plastic_white",
            );
            placard(
                mb,
                f.mul(tmat(0.0, 0.0, 0.018)),
                us[us.len() - 2] + 0.28,
                lv * 0.62 - 0.26,
                0.2,
                0.2,
                "paint_yellow",
            );
        }
    }
    // deck
    let fdeck = bf(
        [-x - 0.03, -y - 0.03, 0.0],
        [x + 0.03, y + 0.03, h - 0.02],
        'Z',
    );
    panels(
        mb,
        fdeck,
        ((w / 1.5) as i32).max(2) as usize,
        ((d / 1.4) as i32).max(2) as usize,
        &mat_case,
        &PanelOpt {
            gap: 0.014,
            th: 0.035,
            screws: true,
            drop: 0.12,
            mat2: Some("metal_galv".to_string()),
            ..Default::default()
        },
    );
    let zd = h + 0.015;
    for s in ['x', 'X', 'y', 'Y'] {
        let (f, lu, lv) = bf(
            [-x - 0.05, -y - 0.05, h - 0.12],
            [x + 0.05, y + 0.05, h + 0.05],
            s,
        );
        mb.boxm(
            [0.0, 0.0, -0.006],
            [lu, lv, 0.012],
            &mat_trim,
            0.004,
            Some(f),
            None,
            "",
        );
    }
    let (fr, cs): (f32, Vec<(f32, f32)>) = if nx * ny == 1 {
        let fr = match fan_r {
            Some(v) if v != 0.0 => v,
            _ => (w * 0.31).min(d * 0.31).min(2.0),
        };
        let c = match fan_at {
            Some(c) if c.0 != 0.0 || c.1 != 0.0 || has_param(p, "fan_at") => c,
            _ => (0.0, if d < w * 1.3 { 0.0 } else { y - fr * 1.25 }),
        };
        (fr, vec![c])
    } else {
        let fr = match fan_r {
            Some(v) if v != 0.0 => v,
            _ => 0.39 * (w / nx as f32).min(d / ny as f32),
        };
        let mut cs = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                cs.push((
                    (i as f32 + 0.5) * w / nx as f32 - x,
                    (j as f32 + 0.5) * d / ny as f32 - y,
                ));
            }
        }
        (fr, cs)
    };
    let sh = 0.24 * fr + 0.24;
    for c in &cs {
        let bl = blades.unwrap_or(if fr > 0.9 { 9 } else { 7 });
        add_fan(
            mb,
            &mut rot,
            rr,
            [c.0, c.1, zd],
            fr,
            sh,
            bl,
            rpm,
            guard,
            &mat_trim,
            "metal_alu",
            true,
            0.29,
        );
        if fr > 0.9 {
            let a = if c.0 != 0.0 || c.1 != 0.0 {
                (-c.1).atan2(-c.0 + 0.01).to_degrees()
            } else {
                45.0
            };
            let pp = add([c.0, c.1, zd], p_at(a, fr + 0.42, 0.0));
            if pp[0].abs() < x - 0.3 && pp[1].abs() < y - 0.3 {
                mb.boxm(
                    sub(pp, [0.2, 0.16, 0.0]),
                    add(pp, [0.2, 0.16, 0.12]),
                    "metal_dark",
                    0.01,
                    None,
                    None,
                    "",
                );
                let mat = if rr.random() < 0.4 {
                    "metal_green"
                } else {
                    "metal_grey"
                };
                mb.cyl(
                    add(pp, [-0.22, 0.0, 0.26]),
                    add(pp, [0.22, 0.0, 0.26]),
                    0.14,
                    mat,
                    14,
                    None,
                    true,
                    None,
                    true,
                );
                for k in linspace_f32(-0.15, 0.15, 6) {
                    lathe(
                        mb,
                        &[(0.165, -0.006), (0.165, 0.006)],
                        "metal_grey",
                        14,
                        Some(tmat(pp[0] + k, pp[1], pp[2] + 0.26).mul(rmat(90.0, 1))),
                    );
                }
            }
        }
    }
    let free = (
        -y,
        cs.iter().map(|c| c.1).fold(f32::INFINITY, f32::min) - fr - 0.2,
    );
    if free.1 - free.0 > 0.9 {
        let l = free.1 - free.0 - 0.3;
        for sx in [-1.0f32, 1.0] {
            let (a, b) = {
                let p0 = sx * 0.15;
                let p1 = sx * (x - 0.55);
                if p0 < p1 {
                    (p0, p1)
                } else {
                    (p1, p0)
                }
            };
            mb.boxm(
                [a, free.0 + 0.2, zd],
                [b, free.0 + 0.2 + l, zd + 0.2],
                &mat_case,
                0.02,
                None,
                None,
                "",
            );
            let k = ((l / 0.8) as i32).max(2) as usize;
            for i in 0..k {
                let y0 = free.0 + 0.2 + l * i as f32 / k as f32;
                let top = zd + 0.235 + rr.uniform(0.0, 0.01);
                mb.boxm(
                    [a - 0.03, y0 + 0.012, zd + 0.2],
                    [b + 0.03, y0 + l / k as f32 - 0.012, top],
                    &mat_case,
                    0.01,
                    None,
                    None,
                    "",
                );
                handle(
                    mb,
                    tmat(0.0, 0.0, zd + 0.235),
                    (a + b) / 2.0,
                    y0 + l / k as f32 / 2.0,
                    0.2,
                    "metal_dark",
                    false,
                );
            }
        }
        if pipes_on {
            let yy = free.0 + 0.2 + l * 0.5;
            let pr = 0.11f32;
            pipe(
                mb,
                &[
                    [x + 0.42, yy, 0.3],
                    [x + 0.42, yy, h + 0.62],
                    [-x * 0.45, yy, h + 0.62],
                    [-x * 0.45, yy, h + 0.2],
                ],
                pr,
                &mat_trim,
                14,
                2.6,
                Some(0.28),
                false,
            );
            mb.cyl(
                [x * 0.45, yy, h + 0.62],
                [x * 0.45, yy, h + 0.2],
                pr,
                &mat_trim,
                14,
                None,
                true,
                None,
                true,
            );
            valve(
                mb,
                [x + 0.42, yy, h * 0.45],
                [0.0, 0.0, 1.0],
                pr,
                "metal_dark",
                "paint_red",
                [1.0, 0.0, 0.0],
            );
            flange(
                mb,
                [x * 0.45, yy, h + 0.3],
                [0.0, 0.0, 1.0],
                pr,
                &mat_trim,
                0.03,
                18,
                8,
            );
            flange(
                mb,
                [-x * 0.45, yy, h + 0.3],
                [0.0, 0.0, 1.0],
                pr,
                &mat_trim,
                0.03,
                18,
                8,
            );
            for z in [h * 0.25, h * 0.75] {
                mb.beam(
                    [x, yy, z],
                    [x + 0.42, yy, z],
                    0.06,
                    0.04,
                    &mat_trim,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
    } else if pipes_on {
        pipe(
            mb,
            &[
                [x + 0.05, -y * 0.6, h * 0.8],
                [x + 0.42, -y * 0.6, h * 0.8],
                [x + 0.42, -y * 0.6, 0.3],
                [x + 0.42, y * 0.2, 0.3],
            ],
            0.1,
            &mat_trim,
            14,
            2.6,
            Some(0.25),
            false,
        );
        valve(
            mb,
            [x + 0.42, -y * 0.6, h * 0.4],
            [0.0, 0.0, 1.0],
            0.1,
            "metal_dark",
            "paint_red",
            [1.0, 0.0, 0.0],
        );
        flange(
            mb,
            [x + 0.07, -y * 0.6, h * 0.8],
            [1.0, 0.0, 0.0],
            0.1,
            &mat_trim,
            0.03,
            18,
            8,
        );
    }
    for (k, &(yy, q)) in [(y * 0.72, 0.07f32), (y * 0.5, 0.05), (y * 0.32, 0.035)]
        .iter()
        .enumerate()
    {
        let m = if k == 0 {
            mat_trim.as_str()
        } else {
            "metal_dark"
        };
        pipe(
            mb,
            &[
                [x + 0.02, yy, zs + 0.2],
                [x + 0.3, yy, zs + 0.2],
                [x + 0.3, yy, 0.0],
            ],
            q,
            m,
            10,
            2.6,
            None,
            false,
        );
        if k != 0 {
            valve(
                mb,
                [x + 0.3, yy, 0.24],
                [0.0, 0.0, 1.0],
                q * 0.8,
                "metal_dark",
                "paint_red",
                [1.0, 0.0, 0.0],
            );
        }
    }
    let (f, lu, lv) = bf(lo, hi, 'X');
    mb.boxm(
        [lu * 0.5 - 0.25, lv * 0.4, 0.03],
        [lu * 0.5 + 0.25, lv * 0.4 + 0.7, 0.22],
        "metal_grey",
        0.012,
        Some(f),
        None,
        "",
    );
    handle(
        mb,
        f.mul(tmat(0.0, 0.0, 0.22)),
        lu * 0.5 + 0.17,
        lv * 0.4 + 0.35,
        0.12,
        "metal_dark",
        true,
    );
    let tpts = [
        f.point([lu * 0.5, lv * 0.4, 0.12]),
        f.point([lu * 0.5, -zb + 0.05, 0.12]),
    ];
    mb.tube(&tpts, 0.02, "metal_dark", 6, None, true, None);

    if frame.as_deref() == Some("cage") {
        let e = 0.35f32;
        let w_ = w + 2.0 * e;
        let d_ = d + 2.0 * e;
        for (z, q) in [
            (h + 1.15, 0.032f32),
            (h + 0.6, 0.026),
            (h - 0.1, 0.03),
            (h * 0.5, 0.026),
        ] {
            mb.tube(
                &loop_rect(w_, d_, z),
                q,
                &mat_trim,
                8,
                Some(0.28),
                false,
                None,
            );
        }
        let nys = ((py_round(d / 1.8) as i32) + 1).max(2) as usize;
        for sx in [-1.0f32, 1.0] {
            let ys = linspace_f32(-d_ / 2.0 + 0.28, d_ / 2.0 - 0.28, nys);
            for &yy in &ys {
                mb.cyl(
                    [sx * w_ / 2.0, yy, 0.0],
                    [sx * w_ / 2.0, yy, h + 1.15],
                    0.032,
                    &mat_trim,
                    8,
                    None,
                    false,
                    None,
                    true,
                );
                mb.cbox(
                    [sx * w_ / 2.0, yy, 0.008],
                    [0.2, 0.2, 0.016],
                    &mat_trim,
                    0.0,
                    0.0,
                    None,
                    "",
                );
                mb.cyl(
                    [sx * w_ / 2.0, yy, h - 0.1],
                    [sx * x, yy, h - 0.1],
                    0.022,
                    &mat_trim,
                    6,
                    None,
                    false,
                    None,
                    true,
                );
            }
        }
        let nxs = ((py_round(w / 2.0) as i32) + 1).max(2) as usize;
        for sy in [-1.0f32, 1.0] {
            let xs = linspace_f32(-w_ / 2.0 + 0.28, w_ / 2.0 - 0.28, nxs);
            for &xx in &xs {
                mb.cyl(
                    [xx, sy * d_ / 2.0, 0.0],
                    [xx, sy * d_ / 2.0, h + 1.15],
                    0.032,
                    &mat_trim,
                    8,
                    None,
                    false,
                    None,
                    true,
                );
                mb.cbox(
                    [xx, sy * d_ / 2.0, 0.008],
                    [0.2, 0.2, 0.016],
                    &mat_trim,
                    0.0,
                    0.0,
                    None,
                    "",
                );
            }
        }
    } else if frame.as_deref() == Some("rail") {
        let mut ro = RailOpt::new(&mat_trim);
        ro.h = 1.1;
        ro.r = 0.025;
        ro.dp = 1.5;
        ro.mid = 1;
        ro.toe = false;
        ro.closed = true;
        ro.foot = true;
        rail(
            mb,
            &[
                [-x + 0.02, -y + 0.02, h + 0.04],
                [x - 0.02, -y + 0.02, h + 0.04],
                [x - 0.02, y - 0.02, h + 0.04],
                [-x + 0.02, y - 0.02, h + 0.04],
            ],
            &ro,
        );
    }
    if have_ladder {
        let off = if frame.as_deref() == Some("cage") {
            0.62f32
        } else {
            0.3f32
        };
        let mut lo_ = LadderOpt::new(&mat_trim);
        lo_.cage = h > 3.2;
        lo_.cage_z = 2.1;
        lo_.standoff = off - 0.02;
        lo_.ext = 1.0;
        ladder_fixed(
            mb,
            [-x - off, y * 0.45, 0.0],
            [-x - off, y * 0.45, h + 0.05],
            [-1.0, 0.0, 0.0],
            &lo_,
        );
    }
    rot
}

pub fn chiller_bank(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let w = pf(p, "w", 4.6);
    let d = pf(p, "d", 3.2);
    let h = pf(p, "h", 1.5);
    let nxny: (usize, usize) = match p.get("n") {
        Some(Value::Array(a)) if a.len() >= 2 => (
            a[0].as_f64().unwrap_or(3.0).max(1.0) as usize,
            a[1].as_f64().unwrap_or(2.0).max(1.0) as usize,
        ),
        Some(Value::Number(nv)) => {
            let n = nv.as_f64().unwrap_or(1.0).max(1.0) as f32;
            let a = (n * w / d).sqrt().max(1.0).round().max(1.0);
            (
                (a) as usize,
                (1.0f32).max(py_round(n / a)).max(1.0) as usize,
            )
        }
        _ => (3, 2),
    };
    let (nx, ny) = nxny;
    let hoops = pb(p, "hoops", false);
    let guard = pb(p, "guard", true);
    let mat_case = ps(p, "mat_case", "metal_white");
    let mat_trim = ps(p, "mat_trim", GALV);
    let rpm = popt_f32(p, "rpm");
    let blades = psz(p, "blades", 6);

    let mut rot: Vec<RotorPart> = Vec::new();
    let x = w / 2.0;
    let y = d / 2.0;
    let zs = 0.24f32;
    skid(
        mb,
        w,
        d,
        zs,
        "metal_dark",
        ((w / 1.6) as i32).max(2) as usize,
    );
    mb.boxm(
        [-x, -y, zs],
        [x, y, zs + 0.14],
        &mat_trim,
        0.015,
        None,
        None,
        "",
    );
    mb.boxm(
        [-x + 0.12, -y + 0.12, zs + 0.1],
        [x - 0.12, y - 0.12, h - 0.1],
        DARK,
        0.0,
        None,
        None,
        "",
    );
    let top = h - 0.28f32.min(h * 0.2);
    mb.boxm(
        [-x - 0.02, -y - 0.02, top],
        [x + 0.02, y + 0.02, h - 0.01],
        &mat_case,
        0.012,
        None,
        None,
        "",
    );
    for s in ['x', 'X', 'y', 'Y'] {
        let (f, lu, lv) = bf([-x, -y, zs + 0.14], [x, y, top], s);
        let m = (py_round(lu / 1.2) as i32).max(2) as usize;
        let us = linspace_f32(0.0, lu, m + 1);
        let svc: i32 = if s == 'y' || s == 'Y' {
            rr.integers(0, m) as i32
        } else {
            -1
        };
        for (k, pair) in us.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            if k as i32 == svc {
                mb.boxm(
                    [a + 0.05, 0.01, -0.08],
                    [b - 0.05, lv - 0.01, -0.01],
                    &mat_case,
                    0.0,
                    Some(f),
                    None,
                    "",
                );
                door(
                    mb,
                    f.mul(tmat(0.0, 0.0, -0.01)),
                    a + 0.12,
                    0.08,
                    (b - a) - 0.24,
                    lv - 0.16,
                    &mat_case,
                    true,
                    false,
                    None,
                );
                placard(
                    mb,
                    f.mul(tmat(0.0, 0.0, 0.041)),
                    a + 0.25,
                    lv * 0.7,
                    0.16,
                    0.16,
                    "paint_yellow",
                );
            } else {
                let mut lo_ = LouvreOpt::default_dark();
                lo_.depth = 0.055;
                lo_.th = 0.006;
                lo_.ang = 30.0;
                lo_.back = true;
                lo_.back_d = 0.09;
                lo_.broken = 0.0;
                louvre(
                    mb,
                    (f.mul(tmat(a + 0.05, 0.03, -0.015)), b - a - 0.1, lv - 0.06),
                    ((lv / 0.062) as i32).max(8) as usize,
                    &lo_,
                );
                if lv > 1.4 {
                    mb.boxm(
                        [a, lv * 0.5 - 0.03, -0.05],
                        [b, lv * 0.5 + 0.03, 0.012],
                        &mat_trim,
                        0.0,
                        Some(f),
                        None,
                        "",
                    );
                }
            }
        }
        for (i, &u) in us.iter().enumerate() {
            let mt = if i == 0 || i == m {
                mat_case.as_str()
            } else {
                mat_trim.as_str()
            };
            mb.boxm(
                [u - 0.045, 0.0, -0.09],
                [u + 0.045, lv, 0.016],
                mt,
                0.008,
                Some(f),
                None,
                "",
            );
        }
        if hoops && (s == 'x' || s == 'X') {
            for u in linspace_f32(0.2, lu - 0.2, ((lu / 1.25) as i32).max(3) as usize) {
                let pts = [
                    f.point([u, -0.3, 0.34]),
                    f.point([u, lv * 0.97, 0.34]),
                    f.point([u, lv + (h - top) + 0.12, -0.1]),
                    f.point([u, lv + (h - top), -0.45]),
                ];
                mb.tube(&pts, 0.04, &mat_trim, 8, Some(0.3), true, None);
                mb.cyl(
                    f.point([u, lv * 0.4, 0.34]),
                    f.point([u, lv * 0.4, 0.0]),
                    0.025,
                    &mat_trim,
                    6,
                    None,
                    false,
                    None,
                    true,
                );
            }
        }
    }
    panels(
        mb,
        bf(
            [-x - 0.02, -y - 0.02, 0.0],
            [x + 0.02, y + 0.02, h - 0.012],
            'Z',
        ),
        nx,
        ny,
        &mat_case,
        &PanelOpt {
            th: 0.022,
            drop: 0.1,
            mat2: Some("metal_galv".to_string()),
            ..Default::default()
        },
    );
    let r = 0.39 * (w / nx as f32).min(d / ny as f32);
    for j in 0..ny {
        for i in 0..nx {
            let c = [
                (i as f32 + 0.5) * w / nx as f32 - x,
                (j as f32 + 0.5) * d / ny as f32 - y,
                h + 0.006,
            ];
            add_fan(
                mb,
                &mut rot,
                rr,
                c,
                r,
                0.12 + 0.2 * r,
                blades,
                rpm,
                guard,
                &mat_trim,
                "metal_alu",
                true,
                0.5,
            );
        }
    }
    pipe(
        mb,
        &[
            [x - 0.02, y * 0.55, zs + 0.5],
            [x + 0.3, y * 0.55, zs + 0.5],
            [x + 0.3, y * 0.55, 0.08],
            [x + 0.3, -y, 0.08],
        ],
        0.055,
        "kit_insul",
        12,
        2.6,
        None,
        true,
    );
    pipe(
        mb,
        &[
            [x - 0.02, y * 0.75, zs + 0.36],
            [x + 0.45, y * 0.75, zs + 0.36],
            [x + 0.45, y * 0.75, 0.06],
            [x + 0.45, -y, 0.06],
        ],
        0.035,
        "kit_insul",
        10,
        2.6,
        None,
        true,
    );
    valve(
        mb,
        [x + 0.3, 0.0, 0.08],
        [0.0, 1.0, 0.0],
        0.05,
        "metal_dark",
        "paint_red",
        [0.0, 0.0, 1.0],
    );
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            let f = tmat(sx * (x - 0.08), sy * (y + 0.02), h - 0.02);
            mb.boxm(
                [-0.05, -0.008, 0.0],
                [0.05, 0.008, 0.11],
                &mat_trim,
                0.0,
                Some(f),
                None,
                "",
            );
        }
    }
    rot
}

// ================================================================ mastros e antenas

pub fn lattice_mast(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let h = pf(p, "h", 22.0);
    let w = pf(p, "w", 1.15);
    let panels = psz(p, "panels", 9);
    let drums = psz(p, "drums", 5);
    let panel_len = popt_f32(p, "panel_len");
    let square = pb(p, "square", true);
    let taper = pf(p, "taper", 0.75);
    let have_ladder = pb(p, "ladder", true);
    let steel_mat = ps(p, "steel_mat", GALV);
    let ns = if square { 4usize } else { 3usize };
    let r0 = w / 2.0 / (std::f32::consts::PI / ns as f32).sin();
    let a0 = if square { 45.0f32 } else { 90.0f32 };
    let ang: Vec<f32> = (0..ns).map(|k| a0 + k as f32 * 360.0 / ns as f32).collect();
    let rad = |z: f32| r0 * (1.0 - (1.0 - taper) * z / h.max(1e-6));
    let leg = |k: usize, z: f32| p_at(ang[k % ns], rad(z), z);
    mb.boxm(
        [-w * 0.95, -w * 0.95, -0.02],
        [w * 0.95, w * 0.95, 0.3],
        "concrete_dirty",
        0.04,
        None,
        None,
        "",
    );
    let nb = (py_round(h / (w * 1.02)) as i32).max(6) as usize;
    let zs = linspace_f32(0.3, h, nb + 1);
    let l5 = linspace_f32(0.3, h, 5);
    for k in 0..ns {
        let plate = p_at(ang[k], rad(0.0), 0.0);
        mb.cbox(
            [plate[0], plate[1], 0.32],
            [0.34, 0.34, 0.04],
            &steel_mat,
            0.005,
            ang[k],
            None,
            "",
        );
        let mut bp: Vec<V3> = Vec::new();
        for a in [-1.0f32, 1.0] {
            for b in [-1.0f32, 1.0] {
                bp.push([plate[0] + a * 0.12, plate[1] + b * 0.12, 0.34]);
            }
        }
        bolts_opt(mb, &bp, [0.0, 0.0, 1.0], 0.02, &steel_mat, Some(0.05));
        for ww in l5.windows(2) {
            let (z0, z1) = (ww[0], ww[1]);
            if square {
                mb.angle(
                    leg(k, z0),
                    leg(k, z1),
                    0.11,
                    &steel_mat,
                    0.016,
                    p_at(ang[k] - 45.0, -1.0, 0.0),
                    None,
                );
            } else {
                mb.cyl(
                    leg(k, z0),
                    leg(k, z1),
                    0.055,
                    &steel_mat,
                    10,
                    None,
                    true,
                    None,
                    true,
                );
            }
            let pp = leg(k, z1);
            if z1 < h - 0.1 {
                mb.cbox(pp, [0.2, 0.2, 0.05], &steel_mat, 0.004, ang[k], None, "");
                let mut bpts: Vec<V3> = Vec::new();
                for q in 0..4 {
                    bpts.push(add(pp, p_at(ang[k] + q as f32 * 90.0 + 45.0, 0.1, 0.025)));
                }
                bolts(mb, &bpts, [0.0, 0.0, 1.0], 0.015, &steel_mat);
            }
        }
    }
    for (i, pair) in zs.windows(2).enumerate() {
        let (z0, z1) = (pair[0], pair[1]);
        for k in 0..ns {
            let (aa, bb, cc, dd) = (leg(k, z0), leg(k + 1, z0), leg(k + 1, z1), leg(k, z1));
            let n = p_at(ang[k] + 180.0 / ns as f32, 1.0, 0.0);
            let sw = 0.055f32;
            mb.angle(aa, bb, sw, &steel_mat, 0.008, n, None);
            mb.angle(
                add(aa, mul(n, 0.012)),
                add(cc, mul(n, 0.012)),
                sw,
                &steel_mat,
                0.008,
                n,
                None,
            );
            mb.angle(
                sub(bb, mul(n, 0.012)),
                sub(dd, mul(n, 0.012)),
                sw,
                &steel_mat,
                0.008,
                n,
                None,
            );
            let x = unit(sub(bb, aa));
            for (p_, s) in [(aa, 1.0f32), (bb, -1.0f32)] {
                let origin = add(
                    sub(
                        add(p_, mul(x, if s > 0.0 { 0.02 } else { -0.2 })),
                        [0.0, 0.0, 0.12],
                    ),
                    mul(n, 0.016),
                );
                let (f, _, _) = face(origin, mul(x, 0.18), [0.0, 0.0, 0.24]);
                mb.boxm(
                    [0.0, 0.0, 0.0],
                    [0.18, 0.24, 0.01],
                    &steel_mat,
                    0.0,
                    Some(f),
                    None,
                    "",
                );
            }
            let c = mul(add(add(aa, bb), add(cc, dd)), 0.25);
            mb.beam(
                sub(c, [0.0, 0.0, 0.06]),
                add(c, [0.0, 0.0, 0.06]),
                0.12,
                0.02,
                &steel_mat,
                n,
                0.0,
                None,
            );
        }
        if i % 3 == 0 {
            for k in 0..(ns / 2) {
                mb.angle(
                    leg(k, z0),
                    leg(k + 2, z0),
                    0.05,
                    &steel_mat,
                    0.008,
                    [0.0, 0.0, 1.0],
                    None,
                );
            }
        }
    }
    let top = [0.0, 0.0, h];
    let poly: Vec<[f32; 2]> = (0..ns)
        .map(|k| {
            let q = leg(k, h);
            [q[0] * 1.06, q[1] * 1.06]
        })
        .collect();
    mb.prism(
        &poly,
        h - 0.02,
        h + 0.03,
        &steel_mat,
        true,
        true,
        true,
        None,
        None,
    );
    if have_ladder {
        let y = rad(0.0) * (std::f32::consts::PI / ns as f32).cos();
        let y1 = rad(h) * (std::f32::consts::PI / ns as f32).cos();
        let mut lo = LadderOpt::new(&steel_mat);
        lo.w = 0.38;
        lo.standoff = 0.1;
        ladder_fixed(
            mb,
            [0.0, -y + 0.16, 0.4],
            [0.0, -y1 + 0.13, h],
            [0.0, 1.0, 0.0],
            &lo,
        );
    }
    // cabos alimentadores
    let f = if square { ns / 2 } else { 1 };
    let mid = |z: f32, off: f32| -> V3 {
        p_at(
            ang[f] + 180.0 / ns as f32,
            rad(z) * (std::f32::consts::PI / ns as f32).cos() + off,
            z,
        )
    };
    let nvec = p_at(ang[f] + 180.0 / ns as f32, 1.0, 0.0);
    let tvec = unit(cross([0.0, 0.0, 1.0], nvec));
    for s in [-1.0f32, 1.0] {
        mb.beam(
            add(mid(0.5, 0.09), mul(tvec, s * 0.24)),
            add(mid(h * 0.97, 0.09), mul(tvec, s * 0.24)),
            0.02,
            0.07,
            &steel_mat,
            nvec,
            0.0,
            None,
        );
    }
    for z in arange_f32(0.8, h * 0.97, 0.6) {
        mb.beam(
            sub(mid(z, 0.07), mul(tvec, 0.24)),
            add(mid(z, 0.07), mul(tvec, 0.24)),
            0.03,
            0.02,
            &steel_mat,
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let zt_ = arange_f32(0.15, h * 0.97, 1.2);
    for k in 0..15 {
        let o = (k % 8) as f32 - 3.5;
        let o = o * 0.055;
        let top_z = h * rr.uniform(0.55, 0.97);
        let zz: Vec<f32> = zt_.iter().copied().filter(|&z| z < top_z).collect();
        let mut ppts: Vec<V3> = Vec::new();
        for &z in &zz {
            let extra = if k > 7 { 0.04 } else { 0.0 };
            let off = 0.13 + extra + rr.uniform(0.0, 0.015);
            let side = o + rr.normal(0.006);
            ppts.push(add(mid(z.max(0.15), off), mul(tvec, side)));
        }
        let rad_choice = [0.012f32, 0.016, 0.022][rr.choice(3)];
        mb.tube(&ppts, rad_choice, "rubber_black", 5, Some(0.2), true, None);
        if ppts.len() > 2 && k < 12 {
            let q = *ppts.last().unwrap();
            let idx = rr.integers(0, ns);
            let ez = (h - 0.2).min(q[2] + rr.uniform(0.2, 1.2));
            let e = leg(idx, ez);
            let ez_proj = [0.0, 0.0, e[2]];
            let midpt = sub(
                add(add(mul(q, 0.4), mul(e, 0.6)), mul(sub(e, ez_proj), 0.25)),
                [0.0, 0.0, rr.uniform(0.2, 0.6)],
            );
            mb.tube(
                &[q, add(q, [0.0, 0.0, 0.3]), midpt, e],
                0.012,
                "rubber_black",
                5,
                Some(0.25),
                true,
                None,
            );
        }
    }
    // antenas
    for i in 0..panels {
        let row = i / 4;
        let base_len = panel_len.unwrap_or(h * 0.2);
        let lp = base_len * rr.uniform(0.55, 1.12);
        let zc = h * (0.955 - 0.20 * row as f32) - lp / 2.0 + rr.uniform(-0.5, 0.9);
        let a = (i % 4) as f32 * 90.0 + rr.uniform(-20.0, 20.0) + row as f32 * 38.0 + 20.0;
        let so = r0 + rr.uniform(0.45, 0.95);
        let c = p_at(a, so, zc);
        let xv = p_at(a + 90.0, 1.0, 0.0);
        let nv = p_at(a, 1.0, 0.0);
        mb.cyl(
            sub(sub(c, mul(nv, 0.2)), [0.0, 0.0, lp * 0.56]),
            add(sub(c, mul(nv, 0.2)), [0.0, 0.0, lp * 0.56]),
            0.042,
            &steel_mat,
            10,
            None,
            true,
            None,
            true,
        );
        let cxy = mulv(c, [1.0, 1.0, 0.0]);
        for s in [-1.0f32, 1.0] {
            let z = zc + s * lp * 0.36;
            let r0s = rad(z.clamp(0.0, h)) * 0.82;
            for e in [-1.0f32, 1.0] {
                let p0 = add(p_at(a, r0s, z), mul(xv, e * 0.2));
                let p1 = add(
                    add(add(cxy, mul(nv, -0.2)), [0.0, 0.0, z]),
                    mul(xv, e * 0.03),
                );
                mb.beam(p0, p1, 0.05, 0.05, &steel_mat, [0.0, 0.0, 1.0], 0.0, None);
            }
            mb.cbox(
                add(sub(cxy, mul(nv, 0.11)), [0.0, 0.0, z]),
                [0.2, 0.16, 0.12],
                &steel_mat,
                0.01,
                a,
                None,
                "",
            );
        }
        if rr.random() < 0.42 {
            let q = rr.uniform(0.14, 0.22);
            let mt = tmat(
                c[0] + nv[0] * 0.16,
                c[1] + nv[1] * 0.16,
                c[2] + nv[2] * 0.16,
            );
            lathe(
                mb,
                &[
                    (0.0, -lp / 2.0),
                    (q * 0.9, -lp / 2.0),
                    (q, -lp / 2.0 + 0.05),
                    (q, lp / 2.0 - 0.06),
                    (q * 0.86, lp / 2.0),
                    (0.0, lp / 2.0 + 0.03),
                ],
                "kit_radome",
                20,
                Some(mt),
            );
            for s in [-1.0f32, 1.0] {
                lathe(
                    mb,
                    &[
                        (q, s * lp * 0.36 - 0.03),
                        (q + 0.012, s * lp * 0.36 - 0.03),
                        (q + 0.012, s * lp * 0.36 + 0.03),
                        (q, s * lp * 0.36 + 0.03),
                    ],
                    &steel_mat,
                    20,
                    Some(mt),
                );
            }
        } else {
            let pw = [0.3f32, 0.38, 0.46][rr.choice(3)];
            let pd = 0.16f32;
            let my = rr.uniform(1.0, 5.0);
            let m = tmat(c[0], c[1], c[2]).mul(rmat(a, 2)).mul(rmat(my, 1));
            let bb = 0.045f32;
            let poly = [
                [-0.02, -pw / 2.0],
                [pd - bb, -pw / 2.0],
                [pd - bb * 0.3, -pw / 2.0 + bb * 0.35],
                [pd, -pw / 2.0 + bb],
                [pd, pw / 2.0 - bb],
                [pd - bb * 0.3, pw / 2.0 - bb * 0.35],
                [pd - bb, pw / 2.0],
                [-0.02, pw / 2.0],
            ];
            let mut pan_mb = Builder::new("pan");
            pan_mb.prism(
                &poly,
                -lp / 2.0,
                lp / 2.0,
                "kit_radome",
                true,
                true,
                true,
                None,
                None,
            );
            let poly2: Vec<[f32; 2]> = poly.iter().map(|q| [q[0] * 0.97, q[1] * 0.97]).collect();
            for z in [-lp / 2.0 - 0.02, lp / 2.0] {
                pan_mb.prism(
                    &poly2,
                    z,
                    z + 0.02,
                    "plastic_white",
                    true,
                    true,
                    true,
                    None,
                    None,
                );
            }
            for e in linspace_f32(-0.6, 0.6, 5) {
                let ee = e * pw / 2.0;
                pan_mb.cyl(
                    [pd * 0.4, ee, -lp / 2.0 - 0.09],
                    [pd * 0.4, ee, -lp / 2.0 - 0.01],
                    0.016,
                    "metal_dark",
                    6,
                    None,
                    true,
                    None,
                    true,
                );
            }
            copies(mb, &pan_mb, &[m]);
            for e in [-0.1f32, 0.0, 0.1] {
                let q0 = m.point([pd * 0.4, e, -lp / 2.0 - 0.08]);
                let u1 = rr.uniform(0.2, 0.4);
                let u2 = rr.uniform(0.2, 0.9);
                let p1 = sub(q0, [0.0, 0.0, u1]);
                let p2 = p_at(a, r0 * 1.05, zc - lp / 2.0 - u2);
                let p3 = p_at(a, r0 * 0.9, zc - lp / 2.0 - 1.2);
                mb.tube(
                    &[q0, p1, p2, p3],
                    0.011,
                    "rubber_black",
                    5,
                    Some(0.15),
                    true,
                    None,
                );
            }
        }
        if rr.random() < 0.7 {
            let u = rr.uniform(0.05, 0.3);
            let m = tmat(
                c[0] - nv[0] * 0.34,
                c[1] - nv[1] * 0.34,
                c[2] - nv[2] * 0.34 - lp * u,
            )
            .mul(rmat(a, 2));
            mb.boxm(
                [-0.1, -0.16, -0.25],
                [0.05, 0.16, 0.25],
                "metal_white",
                0.015,
                Some(m),
                None,
                "",
            );
            let mut fin = Builder::new("fin");
            fin.boxm(
                [-0.13, -0.004, -0.22],
                [-0.1, 0.004, 0.22],
                "metal_grey",
                0.0,
                None,
                None,
                "",
            );
            let ms: Vec<Mat4> = linspace_f32(-0.14, 0.14, 9)
                .into_iter()
                .map(|yy| m.mul(tmat(0.0, yy, 0.0)))
                .collect();
            copies(mb, &fin, &ms);
        }
    }
    // tambores de micro-ondas
    for i in 0..drums {
        let z = h * (0.28 + 0.42 * (i as f32 + 0.5) / drums.max(1) as f32) + rr.uniform(-0.5, 0.5);
        let a = rr.uniform(0.0, 360.0);
        let q = [0.3f32, 0.42, 0.55][rr.choice(3)];
        let so = rad(z) + 0.35 + q * 0.4;
        let m = tmat(p_at(a, so, z)[0], p_at(a, so, z)[1], p_at(a, so, z)[2])
            .mul(rmat(a, 2))
            .mul(rmat(90.0, 1));
        let dp = q * 0.95;
        lathe(
            mb,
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
            28,
            Some(m),
        );
        lathe(
            mb,
            &[
                (q * 1.0, dp * 0.1),
                (q * 1.035, dp * 0.1),
                (q * 1.035, dp * 0.16),
                (q, dp * 0.16),
            ],
            &steel_mat,
            28,
            Some(m),
        );
        mb.cyl(
            p_at(a, rad(z) * 0.7, z),
            p_at(a, so - dp * 0.4, z),
            0.05,
            &steel_mat,
            8,
            None,
            true,
            None,
            true,
        );
        mb.cyl(
            p_at(a, rad(z) * 0.8, z - 0.6),
            p_at(a, rad(z) * 0.8 + 0.2, z + 0.6),
            0.045,
            &steel_mat,
            8,
            None,
            true,
            None,
            true,
        );
        mb.cyl(
            p_at(a, rad(z) * 0.8, z - 0.5),
            p_at(a, so - dp * 0.3, z - q * 0.5),
            0.02,
            &steel_mat,
            6,
            None,
            true,
            None,
            true,
        );
        mb.tube(
            &[
                p_at(a, so - dp * 0.45, z),
                p_at(a, so - dp * 0.45 - 0.12, z - 0.3),
                p_at(a, rad(z), z - 0.7),
                p_at(a, rad(z) * 0.95, z - 1.6),
            ],
            0.014,
            "rubber_black",
            5,
            Some(0.1),
            true,
            None,
        );
    }
    // whips, para-raios, farolete
    for k in 0..3 {
        let pp = leg(k, h);
        let l = rr.uniform(1.2, 3.0);
        mb.cyl(
            pp,
            add(pp, [0.0, 0.0, 0.5]),
            0.03,
            &steel_mat,
            8,
            None,
            true,
            None,
            true,
        );
        mb.cyl(
            add(pp, [0.0, 0.0, 0.5]),
            add(pp, [0.0, 0.0, 0.5 + l]),
            0.016,
            "kit_radome",
            6,
            Some(0.008),
            true,
            None,
            true,
        );
    }
    mb.cyl(
        top,
        add(top, [0.0, 0.0, 2.2]),
        0.02,
        &steel_mat,
        6,
        Some(0.004),
        true,
        None,
        true,
    );
    lathe(
        mb,
        &[
            (0.07, 0.0),
            (0.07, 0.1),
            (0.1, 0.12),
            (0.1, 0.26),
            (0.04, 0.34),
            (0.0, 0.35),
        ],
        "paint_red",
        14,
        Some(tmat(0.16, 0.1, h + 0.03)),
    );
    mb.boxm(
        [w * 0.5, -0.35, 0.3],
        [w * 0.5 + 0.4, 0.35, 1.3],
        "metal_grey",
        0.02,
        None,
        None,
        "",
    );
    let (fdoor, _, _) = bf([w * 0.5, -0.35, 0.3], [w * 0.5 + 0.4, 0.35, 1.3], 'X');
    door(
        mb,
        fdoor,
        0.06,
        0.08,
        0.58,
        0.84,
        "metal_grey",
        true,
        false,
        None,
    );
    Vec::new()
}

pub fn whips(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let n = psz(p, "n", 4);
    let h = pf(p, "h", 4.5);
    let spread = pf(p, "spread", 1.4);
    mb.cyl(
        [-spread / 2.0 - 0.2, 0.0, 0.55],
        [spread / 2.0 + 0.2, 0.0, 0.55],
        0.035,
        GALV,
        8,
        None,
        true,
        None,
        true,
    );
    for s in [-1.0f32, 1.0] {
        let x = s * (spread / 2.0);
        mb.cyl(
            [x, 0.0, 0.0],
            [x, 0.0, 1.1],
            0.035,
            GALV,
            8,
            None,
            true,
            None,
            true,
        );
        mb.cyl(
            [x, 0.0, 0.9],
            [x, 0.6, 0.0],
            0.02,
            GALV,
            6,
            None,
            true,
            None,
            true,
        );
        mb.cbox(
            [x, 0.2, 0.05],
            [0.45, 0.95, 0.1],
            "concrete_dirty",
            0.02,
            0.0,
            None,
            "",
        );
    }
    for k in 0..n {
        let x =
            -spread / 2.0 - 0.1 + (spread + 0.2) * k as f32 / (n.saturating_sub(1).max(1)) as f32;
        let l = h * rr.uniform(0.55, 1.0);
        let tx = rr.normal(0.02) * l;
        let ty = rr.normal(0.02) * l;
        mb.cyl(
            [x, -0.06, 0.3],
            [x, -0.06, 0.95],
            0.026,
            GALV,
            8,
            None,
            true,
            None,
            true,
        );
        let mt = if rr.choice(2) == 0 {
            "kit_radome"
        } else {
            "metal_black"
        };
        mb.cyl(
            [x, -0.06, 0.95],
            [x + tx, -0.06 + ty, 0.95 + l],
            0.018,
            mt,
            6,
            Some(0.006),
            true,
            None,
            true,
        );
        if rr.random() < 0.5 {
            lathe(
                mb,
                &[(0.04, 0.0), (0.045, 0.25), (0.02, 0.3)],
                "kit_radome",
                10,
                Some(tmat(x, -0.06, 0.95)),
            );
        }
        mb.tube(
            &[
                [x, -0.06, 0.34],
                [x, -0.1, 0.16],
                [x + 0.1, 0.1, 0.03],
                [0.0, 0.7, 0.02],
            ],
            0.01,
            "rubber_black",
            5,
            Some(0.08),
            true,
            None,
        );
    }
    Vec::new()
}

pub fn sat_dish(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let r = pf(p, "r", 0.9);
    let elev = pf(p, "elev", 38.0);
    let zc = r * 1.15 + 0.25;
    mb.boxm(
        [-r * 0.6, -r * 0.6, 0.0],
        [r * 0.6, r * 0.6, 0.06],
        GALV,
        0.01,
        None,
        None,
        "",
    );
    for x in [-1.0f32, 1.0] {
        for y in [-1.0f32, 1.0] {
            mb.cbox(
                [x * r * 0.45, y * r * 0.45, 0.11],
                [0.38, 0.19, 0.1],
                "concrete_clean",
                0.012,
                rr.uniform(-4.0, 4.0),
                None,
                "",
            );
            mb.cyl(
                [x * r * 0.5, y * r * 0.5, 0.05],
                [0.0, 0.0, zc * 0.62],
                0.02,
                GALV,
                6,
                None,
                true,
                None,
                true,
            );
        }
    }
    mb.cyl(
        [0.0, 0.0, 0.0],
        [0.0, 0.0, zc - r * 0.2],
        0.06,
        GALV,
        12,
        None,
        true,
        None,
        true,
    );
    let m = tmat(0.0, 0.0, zc).mul(rmat(90.0 - elev, 0));
    let dep = r * 0.32;
    let tv = linspace_f32(0.0, 1.0, 7);
    let front: Vec<(f32, f32)> = tv.iter().map(|&q| (r * q, dep * q * q)).collect();
    let mut prof: Vec<(f32, f32)> = Vec::new();
    for &(a, b) in &front {
        prof.push((a, b - 0.025));
    }
    prof.push((r + 0.015, dep - 0.01));
    prof.push((r + 0.015, dep + 0.012));
    for &(a, b) in front.iter().rev() {
        prof.push((a, b));
    }
    lathe(mb, &prof, "plastic_white", 40, Some(m));
    for k in 0..8 {
        let mut pts: Vec<V3> = Vec::new();
        for &q in &tv[1..] {
            let (qx, qy) = q_at(k as f32 * 45.0, r * q);
            pts.push(m.point([qx, qy, dep * q * q - 0.045]));
        }
        mb.tube(&pts, 0.016, GALV, 5, Some(0.02), true, None);
    }
    let f = m.point([0.0, 0.0, r * 1.02]);
    for k in 0..3 {
        let (qx, qy) = q_at(k as f32 * 120.0 + 90.0, r * 0.97);
        mb.cyl(
            m.point([qx, qy, dep]),
            f,
            0.013,
            GALV,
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
            (0.0, -0.1),
            (0.07, -0.1),
            (0.07, 0.02),
            (0.035, 0.05),
            (0.035, 0.18),
            (0.06, 0.2),
            (0.0, 0.2),
        ],
        "metal_grey",
        14,
        Some(m.mul(tmat(0.0, 0.0, r * 1.02))),
    );
    mb.tube(
        &[
            f,
            m.point([0.0, r * 0.5, r * 0.55]),
            m.point([0.0, r * 0.98, dep + 0.02]),
            [0.0, 0.1, zc * 0.5],
            [0.0, 0.12, 0.04],
            [0.6, r, 0.02],
        ],
        0.01,
        "rubber_black",
        5,
        Some(0.1),
        true,
        None,
    );
    mb.boxm(
        [-0.12, -0.1, zc - r * 0.36],
        [0.12, 0.16, zc - r * 0.02],
        GALV,
        0.015,
        None,
        None,
        "",
    );
    Vec::new()
}

pub fn tv_aerial(mb: &mut Builder, rr: &mut Rng, p: &Value) -> Vec<RotorPart> {
    let h = pf(p, "h", 3.2);
    mb.cyl(
        [0.0, 0.0, 0.0],
        [0.0, 0.0, h],
        0.022,
        GALV,
        8,
        None,
        true,
        None,
        true,
    );
    for k in 0..3 {
        mb.cyl(
            p_at(k as f32 * 120.0, 0.7, 0.02),
            [0.0, 0.0, h * 0.4],
            0.008,
            GALV,
            5,
            None,
            true,
            None,
            true,
        );
    }
    for (z, l) in [(h - 0.1, 1.7f32), (h * 0.72, 1.1f32)] {
        let a = rr.uniform(0.0, 180.0);
        mb.cyl(
            p_at(a, -l / 2.0, z),
            p_at(a, l / 2.0, z),
            0.013,
            "metal_alu",
            6,
            None,
            true,
            None,
            true,
        );
        for (k, q) in linspace_f32(-l / 2.0, l / 2.0, 9).into_iter().enumerate() {
            let e = 0.62 - 0.035 * k as f32;
            let c = p_at(a, q, z);
            let off = p_at(a + 90.0, e / 2.0, 0.0);
            mb.cyl(
                sub(c, off),
                add(c, off),
                0.006,
                "metal_alu",
                5,
                None,
                true,
                None,
                true,
            );
        }
    }
    Vec::new()
}
