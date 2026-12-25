//! Port fiel de `examples/village/assets/dressing.py`: postes com luz de verdade, cercas,
//! carros estacionados sob a neve, pessoas nas pistas, pegadas e um boneco de neve.

#![allow(clippy::too_many_arguments)]

use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

use crate::assets::vehicles;
use crate::math::*;
use crate::mesh::{collection, instances, place, Builder, Collection, Mesh, Part, Placed};

use super::people;
use super::util::{arange, choice_without_replacement, interp, ss};
use super::valley::{self, fb, Seed, CHURCH, P2, SQUARE};

pub const NW: usize = people::NW;
pub const FR: usize = people::FR;

/// Luzes pontuais criadas no `dressing.py` (não são geometria; expostas no relatório).
#[derive(Clone, Debug)]
pub struct LampLight {
    pub name: String,
    pub energy: f32,
    pub color: [f32; 3],
    pub shadow_soft_size: f32,
    pub location: V3,
}

pub struct DressingResult {
    pub collection: Collection,
    pub lights: Vec<LampLight>,
    pub wardrobe: people::Wardrobe,
    pub lamps: usize,
    pub cars: usize,
    pub people: usize,
    pub fences_vertices: usize,
    pub tracks_vertices: usize,
}

/// Pontos ao longo da pista `i` a cada `step` metros: posição, direção, meia largura.
pub fn along(i: usize, step: f32, start: f32) -> Vec<(P2, P2, f32)> {
    let lanes = valley::lanes();
    let (w, q) = &lanes[i];
    let mut s = vec![0.0f32];
    for k in 1..q.len() {
        let d = ((q[k][0] - q[k - 1][0]).powi(2) + (q[k][1] - q[k - 1][1]).powi(2)).sqrt();
        s.push(s[k - 1] + d);
    }
    let qx: Vec<f32> = q.iter().map(|p| p[0]).collect();
    let qy: Vec<f32> = q.iter().map(|p| p[1]).collect();
    let mut out = Vec::new();
    let last = *s.last().unwrap_or(&0.0);
    for d in arange(start, last - 2.0, step) {
        let p = [interp(d, &s, &qx), interp(d, &s, &qy)];
        let qq = [interp(d + 1.0, &s, &qx), interp(d + 1.0, &s, &qy)];
        let dx = qq[0] - p[0];
        let dy = qq[1] - p[1];
        let l = (dx * dx + dy * dy).sqrt().max(1e-9);
        out.push((p, [dx / l, dy / l], *w));
    }
    out
}

/// `free(x, y, d)`: nenhum lote a menos de `d` metros.
pub fn free(x: f32, y: f32, d: f32) -> bool {
    valley::plots()
        .iter()
        .all(|p| ((x - p.x).powi(2) + (y - p.y).powi(2)).sqrt() > d)
}

fn lamp_mesh() -> Arc<Mesh> {
    static M: OnceLock<Arc<Mesh>> = OnceLock::new();
    M.get_or_init(|| {
        let mut b = Builder::new("lamp");
        b.cyl(
            [0.0, 0.0, -0.6],
            [0.0, 0.0, 0.5],
            0.09,
            "iron",
            10,
            None,
            true,
            None,
            true,
        );
        b.cyl(
            [0.0, 0.0, 0.5],
            [0.0, 0.0, 4.1],
            0.045,
            "iron",
            8,
            None,
            true,
            None,
            true,
        );
        b.beam(
            [0.0, 0.0, 3.95],
            [0.75, 0.0, 4.15],
            0.04,
            0.04,
            "iron",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.tube(
            &[[0.0, 0.0, 3.4], [0.35, 0.0, 3.75], [0.62, 0.0, 4.1]],
            0.015,
            "iron",
            6,
            None,
            true,
            None,
        );
        b.cyl(
            [0.75, 0.0, 3.62],
            [0.75, 0.0, 3.92],
            0.10,
            "lamp_glow",
            10,
            Some(0.14),
            true,
            None,
            true,
        );
        b.cyl(
            [0.75, 0.0, 3.92],
            [0.75, 0.0, 4.12],
            0.27,
            "iron",
            14,
            Some(0.05),
            true,
            None,
            true,
        );
        b.cyl(
            [0.75, 0.0, 4.0],
            [0.75, 0.0, 4.24],
            0.26,
            "snow_roof",
            14,
            Some(0.04),
            true,
            None,
            true,
        );
        Arc::new(b.mesh("lamp"))
    })
    .clone()
}

fn villagers_sources() -> &'static Vec<Arc<Mesh>> {
    static S: OnceLock<Vec<Arc<Mesh>>> = OnceLock::new();
    S.get_or_init(|| {
        let casts = people::casts();
        let cast = [1usize, 4, 6, 9, 11, 12];
        let mut out = Vec::with_capacity(cast.len() * NW);
        for &w in &cast {
            for i in 0..NW {
                out.push(Arc::new(people::person_walk(w, i, &casts)));
            }
        }
        out
    })
}

fn push_part(c: &mut Collection, p: Part) {
    c.add_placed(Placed {
        name: p.name,
        mesh: Arc::new(p.mesh),
        matrix: Mat4::IDENTITY,
        obj_rnd: p.rnd,
    });
}

fn vehicle_rig(kind: &str) -> Option<Arc<vehicles::VehicleRig>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<vehicles::VehicleRig>>>> = OnceLock::new();
    let m = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = format!("{}#0", kind);
    let mut g = m.lock().unwrap();
    if let Some(r) = g.get(&key) {
        return Some(r.clone());
    }
    let rig = vehicles::make(kind, 0)?;
    let arc = Arc::new(rig);
    g.insert(key, arc.clone());
    Some(arc)
}

fn put_vehicle(c: &mut Collection, kind: &str, name: &str, m: Mat4) {
    let Some(rig) = vehicle_rig(kind) else {
        return;
    };
    let root = vehicles::root_from_matrix(m);
    let (body_local, fl, fr, rear) = vehicles::static_locals(&rig.dims, 0.0);
    for p in vehicles::parts_from_rig(&rig, name, root, body_local, fl, fr, rear) {
        push_part(c, p);
    }
}

fn car_tops(kind: &str) -> (f32, f32, f32) {
    let boxy = kind == "van" || kind == "suv";
    let top = match kind {
        "hatch" => 1.46,
        "suv" => 1.68,
        "sedan" => 1.44,
        "pickup" => 1.80,
        "van" => 2.30,
        _ => 1.5,
    };
    let hood = match kind {
        "van" => 1.35,
        "pickup" => 1.18,
        _ => {
            if boxy {
                1.08
            } else {
                0.95
            }
        }
    };
    let tail = match kind {
        "sedan" => 1.05,
        "pickup" => 1.0,
        _ => top * 0.86,
    };
    (top, hood, tail)
}

/// Monta a coleção `dressing` e devolve também as luzes, o guarda-roupa e as contagens.
pub fn build_with_lights() -> DressingResult {
    valley::ensure_paths();
    let mut c = collection("dressing");
    let mut r = rng("dressing");
    let lm = lamp_mesh();
    let mut lights: Vec<LampLight> = Vec::new();
    let mut n = 0usize;
    for (i, step) in [25.0f32, 33.0, 33.0, 33.0, 36.0, 36.0].iter().enumerate() {
        let mut side = 1.0f32;
        for (p, t, w) in along(i, *step, if i == 0 { 34.0 } else { 9.0 }) {
            side = -side;
            let a = [-t[1] * side, t[0] * side];
            let x = p[0] + a[0] * (w + 0.95);
            let y = p[1] + a[1] * (w + 0.95);
            if y < -50.0 || y > 330.0 || !free(x, y, 7.6) {
                continue;
            }
            let m =
                Mat4::t(x, y, valley::h(x, y)).mul(Mat4::r((-a[1]).atan2(-a[0]).to_degrees(), 2));
            place(&lm, m, &mut c, Some(&format!("lamp_{}", n)));
            let energy = r.uniform(650.0, 950.0);
            lights.push(LampLight {
                name: format!("lamp_{}", n),
                energy,
                color: [1.0, 0.50, 0.18],
                shadow_soft_size: 0.12,
                location: m.point([0.75, 0.0, 3.5]),
            });
            n += 1;
        }
    }
    for (k, (x, y)) in [(10.0f32, 90.0f32), (30.0, 88.0), (12.0, 110.0)]
        .iter()
        .enumerate()
    {
        let m = Mat4::t(*x, *y, valley::h(*x, *y)).mul(Mat4::r(k as f32 * 120.0, 2));
        place(&lm, m, &mut c, Some(&format!("sq_lamp_{}", k)));
        lights.push(LampLight {
            name: format!("sq_{}", k),
            energy: 900.0,
            color: [1.0, 0.50, 0.18],
            shadow_soft_size: 0.12,
            location: m.point([0.75, 0.0, 3.5]),
        });
    }
    let lamp_count = n + 3;

    // ---------------------------------------------------------------- cercas
    let mut f = Builder::new("fences");
    let mut fence_runs = 0usize;
    for i in 0..valley::lanes().len() {
        for side in [-1.0f32, 1.0] {
            let mut on = 0i32;
            let mut runs: Vec<Vec<V3>> = vec![Vec::new()];
            for (p, t, w) in along(i, 2.3, 3.0) {
                let a = [-t[1] * side, t[0] * side];
                let off = w + 2.3 + r.normal(0.05);
                let x = p[0] + a[0] * off;
                let y = p[1] + a[1] * off;
                on = if on != 0 {
                    on - 1
                } else if r.random() < 0.20 {
                    r.integers(5, 13) as i32
                } else {
                    0
                };
                let ok = on != 0
                    && y > -60.0
                    && y < 300.0
                    && free(x, y, 8.3)
                    && valley::lane_dist(x, y) > 1.0
                    && ((x - CHURCH.0).powi(2) + (y - CHURCH.1).powi(2)).sqrt() > 19.0;
                if ok {
                    runs.last_mut().unwrap().push([x, y, valley::h(x, y)]);
                } else if !runs.last().unwrap().is_empty() {
                    runs.push(Vec::new());
                }
            }
            for run in &runs {
                if run.len() < 3 {
                    continue;
                }
                fence_runs += 1;
                for (j, q) in run.iter().enumerate() {
                    let dx = r.normal(0.03);
                    let dy = r.normal(0.03);
                    let dz = 1.15 + r.uniform(-0.05, 0.08);
                    f.beam(
                        [q[0], q[1], q[2] - 0.5],
                        [q[0] + dx, q[1] + dy, q[2] + dz],
                        0.13,
                        0.12,
                        "timber_grey",
                        [0.0, 1.0, 0.0],
                        0.0,
                        None,
                    );
                    f.cbox(
                        [q[0], q[1], q[2] + 1.22],
                        [0.17, 0.17, 0.13],
                        "snow_roof",
                        0.05,
                        0.0,
                        None,
                        "",
                    );
                    if j > 0 {
                        for h in [0.45f32, 0.92] {
                            let e0 = [
                                run[j - 1][0],
                                run[j - 1][1],
                                run[j - 1][2] + h + r.normal(0.02),
                            ];
                            let e1 = [q[0], q[1], q[2] + h + r.normal(0.02)];
                            f.beam(
                                e0,
                                e1,
                                0.07,
                                0.10,
                                "timber_grey",
                                [0.0, 0.0, 1.0],
                                0.0,
                                None,
                            );
                            let bh = 0.08 + 0.03 * r.random();
                            f.beam(
                                [e0[0], e0[1], e0[2] + 0.09],
                                [e1[0], e1[1], e1[2] + 0.09],
                                0.09,
                                bh,
                                "snow_roof",
                                [0.0, 0.0, 1.0],
                                0.025,
                                None,
                            );
                        }
                    }
                }
            }
        }
    }
    let fence_vertices = f.blocks.iter().map(|b| b.v.len()).sum::<usize>();
    f.obj("fences", &mut c, None);

    // ---------------------------------------------------------------- carros
    let mut cars = 0usize;
    let kinds = ["hatch", "suv", "sedan", "suv", "pickup"];
    let cols: [[f32; 3]; 5] = [
        [0.25, 0.02, 0.015],
        [0.03, 0.04, 0.06],
        [0.5, 0.5, 0.5],
        [0.05, 0.09, 0.14],
        [0.10, 0.11, 0.10],
    ];
    let mut put_counter = 1usize;
    for (i, step) in [
        (0usize, 17.0f32),
        (1, 19.0),
        (2, 19.0),
        (3, 21.0),
        (4, 23.0),
    ] {
        for (p, t, w) in along(i, step, 14.0) {
            let side = if r.choice(2) == 0 { -1.0f32 } else { 1.0 };
            let a = [-t[1] * side, t[0] * side];
            let x = p[0] + a[0] * (w - 0.15);
            let y = p[1] + a[1] * (w - 0.15);
            let early = r.random() < 0.40;
            if early || cars > 13 {
                continue;
            }
            let other_lane = valley::lanes()
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, (lw, pts))| {
                    pts.iter()
                        .map(|q| ((q[0] - x).powi(2) + (q[1] - y).powi(2)).sqrt())
                        .fold(f32::INFINITY, f32::min)
                        - *lw
                })
                .fold(f32::INFINITY, f32::min);
            if other_lane < 7.0 {
                continue;
            }
            let path_min = valley::paths()
                .iter()
                .map(|(_, pts)| {
                    pts.iter()
                        .map(|q| ((q[0] - x).powi(2) + (q[1] - y).powi(2)).sqrt())
                        .fold(f32::INFINITY, f32::min)
                })
                .fold(f32::INFINITY, f32::min);
            if path_min < 4.0 {
                continue;
            }
            if y < -40.0
                || y > 210.0
                || !free(x, y, 9.2)
                || (valley::lane_dist(x, y) + 0.15).abs() > 0.5
            {
                continue;
            }
            let kd = kinds[cars % 5];
            let yaw = t[1].atan2(t[0]).to_degrees() + if side > 0.0 { 180.0 } else { 0.0 };
            let m = Mat4::t(x, y, valley::h(x, y) + 0.02).mul(Mat4::r(yaw, 2));
            let ci = r.integers(0, 5);
            let _ = cols[ci];
            let put_name = format!("stand_{}_{}", kd, put_counter);
            put_counter += 1;
            put_vehicle(&mut c, kd, &put_name, m);
            let dims = vehicles::dims(kd).unwrap();
            let lc = dims.l * 0.93;
            let wc = dims.w * 0.86;
            let (top, hood, tail) = car_tops(kd);
            let deep = r.uniform(0.16, 0.34);
            let boxy = kd != "sedan" && kd != "pickup";
            let cab_lo = -lc * if boxy { 0.50 } else { 0.30 };
            let cab_hi = -lc * if boxy { 0.40 } else { 0.16 };
            let cars_now = cars;
            let fn_ = move |u: f32, v: f32| -> V3 {
                let xx = (u - 0.5) * lc;
                let yy = (v - 0.5) * wc;
                let cab = ss(lc * 0.30, lc * 0.12, xx) * ss(cab_lo, cab_hi, xx);
                let h = if xx > 0.0 { hood } else { tail } * (1.0 - cab) + top * cab;
                let rim = ((1.0 - (2.0 * v - 1.0).abs().powi(5)).clamp(0.0, 1.0)
                    * (1.0 - (2.0 * u - 1.0).abs().powi(9)).clamp(0.0, 1.0))
                .sqrt();
                [
                    xx,
                    yy * (1.0 - 0.16 * cab),
                    h + deep
                        * rim
                        * (1.0 + 0.15 * fb(xx + cars_now as f32 * 7.0, yy, 1.1, Seed::Cs, 2, 0.5))
                        - 0.10 * (1.0 - rim),
                ]
            };
            let mut b = Builder::new(&format!("('carsnow', {})", cars));
            b.grid(
                [0.0, 0.0, 0.0],
                [1e-9, 0.0, 0.0],
                [0.0, 1e-9, 0.0],
                60,
                28,
                "snow_roof",
                Some(&fn_),
                false,
                true,
                None,
            );
            b.obj(&format!("carsnow_{}", cars), &mut c, Some(m));
            cars += 1;
        }
    }

    // ---------------------------------------------------------------- pessoas
    let mut spots: Vec<(f32, f32, f32)> = Vec::new();
    for (i, n_) in [(0usize, 13usize), (1, 4), (2, 4), (3, 4)] {
        let l: Vec<(P2, P2, f32)> = along(i, 3.1, if i == 0 { 30.0 } else { 5.0 })
            .into_iter()
            .filter(|q| q.0[1] > -14.0 && q.0[1] < 190.0)
            .collect();
        let k = n_.min(l.len());
        for idx in choice_without_replacement(&mut r, l.len(), k) {
            let (p, t, w) = l[idx];
            let s = if r.choice(2) == 0 { -1.0f32 } else { 1.0 };
            let yaw = (-t[0] * s).atan2(t[1] * s).to_degrees();
            let off = r.uniform(0.5, w - 0.4);
            let q = [p[0] - t[1] * s * off, p[1] + t[0] * s * off];
            spots.push((q[0], q[1], yaw));
            if r.random() < 0.4 {
                let dyaw = r.normal(5.0);
                spots.push((q[0] - t[1] * 0.75, q[1] + t[0] * 0.75, yaw + dyaw));
            }
        }
    }
    for _ in 0..9usize {
        let a = r.uniform(0.0, 360.0);
        let d = r.uniform(3.0, 11.0);
        spots.push((
            SQUARE.0 - 6.0 + d * a.cos(),
            SQUARE.1 - 6.0 + d * a.sin(),
            a * 57.0,
        ));
    }
    let n_people = spots.len();
    let cast = [1usize, 4, 6, 9, 11, 12];
    let who_pos: Vec<usize> = (0..n_people).map(|_| r.integers(0, cast.len())).collect();
    let phase: Vec<usize> = (0..n_people).map(|_| r.integers(0, NW)).collect();
    let mut mats = Vec::with_capacity(n_people);
    let mut which = Vec::with_capacity(n_people);
    for (k, &(x, y, yw)) in spots.iter().enumerate() {
        let z = valley::height(x, y, true) + 0.02;
        mats.push(Mat4::t(x, y, z).mul(Mat4::r(yw, 2)));
        which.push(who_pos[k] * NW + phase[k]);
    }
    let who: Vec<usize> = who_pos.iter().map(|&p| cast[p]).collect();
    let wardrobe = people::wardrobe(&who, "wardrobe");
    let sources = villagers_sources();
    instances("villagers", sources, &mats, &mut c, Some(&which));

    // ---------------------------------------------------------------- pegadas
    let mut t_ = Builder::new("tracks");
    let mut tracks_count = 0usize;
    while tracks_count < 34 {
        let mut x = r.uniform(-70.0, 100.0);
        let mut y = r.uniform(-34.0, 210.0);
        let mut a = r.uniform(0.0, 6.28);
        let n_ = r.integers(30, 110);
        let turn = r.normal(0.012);
        for k in 0..n_ {
            a += turn + r.normal(0.035);
            x += 0.62 * a.cos();
            y += 0.62 * a.sin();
            if valley::lane_dist(x, y) < 0.9
                || !free(x, y, 8.4)
                || ((x - CHURCH.0).powi(2) + (y - CHURCH.1).powi(2)).sqrt() < 15.0
            {
                break;
            }
            let sd = if k % 2 == 1 { 0.13f32 } else { -0.13f32 };
            let px = x - sd * a.sin();
            let py = y + sd * a.cos();
            let e = 0.6f32;
            let z = valley::height(px, py, true);
            let gx = valley::h(px + e, py) - valley::h(px - e, py);
            let gy = valley::h(px, py + e) - valley::h(px, py - e);
            let u = [
                a.cos() * 0.19,
                a.sin() * 0.19,
                (gx * a.cos() + gy * a.sin()) / (2.0 * e) * 0.19,
            ];
            let w = [
                -a.sin() * 0.085,
                a.cos() * 0.085,
                (-gx * a.sin() + gy * a.cos()) / (2.0 * e) * 0.085,
            ];
            let o = [px, py, z + 0.035];
            let verts = vec![
                sub(sub(o, u), mul(w, 0.7)),
                sub(sub(o, mul(u, 0.2)), mul(w, 0.8)),
                add(sub(o, w), u),
                add(o, mul(u, 1.15)),
                add(o, w),
                add(sub(o, mul(u, 0.2)), mul(w, 0.8)),
                add(sub(o, u), mul(w, 0.7)),
            ];
            t_.add(
                verts,
                vec![vec![0u32, 1, 2, 3, 4, 5, 6]],
                "print",
                None,
                None,
                false,
            );
        }
        tracks_count += 1;
    }
    let tracks_vertices = t_.blocks.iter().map(|b| b.v.len()).sum::<usize>();
    t_.obj("tracks", &mut c, None);

    // ---------------------------------------------------------------- boneco de neve
    let mut s = Builder::new("snowman");
    let (x, y) = (14.5f32, -1.5f32);
    let z = valley::h(x, y);
    for (hh, rr) in [(0.5f32, 0.62f32), (1.35, 0.45), (2.0, 0.30)] {
        for j in 0..9usize {
            let a0 = -PI / 2.0 + j as f32 * PI / 9.0;
            let a1 = -PI / 2.0 + (j + 1) as f32 * PI / 9.0;
            s.cyl(
                [x, y, z + hh + rr * a0.sin()],
                [x, y, z + hh + rr * a1.sin()],
                (rr * a0.cos()).max(0.002),
                "snow_roof",
                18,
                Some((rr * a1.cos()).max(0.002)),
                false,
                Some(0.5),
                true,
            );
        }
    }
    s.cyl(
        [x, y, z + 2.22],
        [x, y, z + 2.27],
        0.34,
        "iron",
        14,
        None,
        true,
        None,
        true,
    );
    s.cyl(
        [x, y, z + 2.27],
        [x, y, z + 2.60],
        0.21,
        "iron",
        14,
        None,
        true,
        None,
        true,
    );
    s.cyl(
        [x - 0.05, y - 0.28, z + 2.0],
        [x - 0.12, y - 0.62, z + 1.98],
        0.045,
        "carrot",
        7,
        Some(0.0),
        true,
        None,
        true,
    );
    s.ring(
        [x, y, z + 1.68],
        0.30,
        0.18,
        0.12,
        "shutter_red",
        16,
        None,
        None,
    );
    s.beam(
        [x - 0.4, y, z + 1.5],
        [x - 1.05, y - 0.1, z + 1.95],
        0.03,
        0.03,
        "bark",
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
    s.beam(
        [x + 0.4, y, z + 1.5],
        [x + 1.0, y - 0.15, z + 1.8],
        0.03,
        0.03,
        "bark",
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
    s.obj("snowman", &mut c, None);

    let _ = fence_runs;
    DressingResult {
        collection: c,
        lights,
        wardrobe,
        lamps: lamp_count,
        cars,
        people: n_people,
        fences_vertices: fence_vertices,
        tracks_vertices,
    }
}

pub fn build_collection() -> Collection {
    build_with_lights().collection
}

pub fn build() -> Vec<Part> {
    build_collection().to_parts()
}
