//! Port fiel de `source/assets/tower.py`: a lâmina modernista oeste — aletas de concreto
//! pré-moldado, vidro escuro, faixa de casa de máquinas com louvres, poço de cobertura aberto.
//!
//! API pública (equivalente ao Python):
//! - [`build`]: contrato de `assets::build` (`params`, `seed`); o script não usa parâmetros nem
//!   seed externos (todos os fluxos são semeados por nomes fixos, como no Python).
//! - [`ROOF_Z`], [`ROOF_RECT`], [`ROOF_CLEAR`], [`RAIL_Z`], [`FIN_Y`], [`FIN_X`], [`CX`], [`CY`],
//!   dimensões (`X0`, `X1`, `Y0`, `Y1`, `H`, `NF`, `Z_LOBBY`, `Z_LEDGE`, `Z_LOUV0`, `Z_LOUV1`,
//!   `Z_TOP`, `SILL`, `HEAD`, `GX`, `GY`, `OUT_X`, `OUT_Y`, `PROUD`, `PIER`, `SH`, `BX`, `BY`).
//! - [`east`], [`south`], [`west`], [`north`]: frames locais → faces (+X, -Y, -X, +Y).
//! - geradores de malha/instâncias por face: [`bay_mesh`], [`ledge_mesh`], [`louvre_mesh`],
//!   [`fascia_mesh`], [`rail_mesh`], [`inner_mesh`], [`grating_mesh`], [`lobby_mesh`],
//!   [`fin_mesh`], [`column_mesh`], [`pier_mesh`], [`block_mesh`], [`drip_mesh`];
//! - montagem: [`static_parts`], [`drips`], [`davit_rail`], [`gondola`], [`office_variants`].
//!
//! Cada peça de fachada é modelada uma vez em frame local e instanciada (`x` ao longo da face,
//! `y` para dentro do prédio com `y=0` na linha do vidro, `z` para cima).

use crate::math::*;
use crate::mesh::{collection, instances, Builder, Collection, Mesh, Part};
use serde_json::Value;
use std::sync::Arc;

// ---------------------------------------------------------------- dimensions
pub const X0: f32 = -100.0;
pub const X1: f32 = -49.5;
pub const Y0: f32 = -132.0;
pub const Y1: f32 = -19.9;
pub const PROUD: f32 = 0.90;
pub const PIER: f32 = 1.23;
pub const SH: f32 = 0.49;
pub const BX: f32 = 6.15;
pub const BY: f32 = 6.85;
pub const NX: usize = 18;
pub const NY: usize = 7;
pub const H: f32 = 5.93;
pub const NF: usize = 18;
pub const Z_LOBBY: f32 = 9.20;
pub const Z_LEDGE: f32 = Z_LOBBY + NF as f32 * H; // 115.94
pub const Z_LOUV0: f32 = 116.66;
pub const Z_LOUV1: f32 = 124.75;
pub const Z_TOP: f32 = 126.30;
pub const SILL: f32 = 0.93;
pub const HEAD: f32 = 4.50;
pub const ROOF_Z: f32 = 120.5;
pub const RAIL_Z: f32 = 126.62;
pub const WALL_IN: f32 = 1.05;
pub const WALK: f32 = 1.15;
pub const GX: f32 = X1 - PROUD;
pub const GY: f32 = Y0 + PROUD;
pub const OUT_X: f32 = 0.50;
pub const OUT_Y: f32 = 0.15;
pub const ROOF_RECT: [f32; 4] = [
    X0 + PROUD + WALL_IN,
    GY + WALL_IN,
    GX - WALL_IN,
    Y1 - PROUD - WALL_IN,
];
pub const ROOF_CLEAR: [f32; 4] = [
    ROOF_RECT[0] + WALK,
    ROOF_RECT[1] + WALK,
    ROOF_RECT[2] - WALK,
    ROOF_RECT[3] - WALK,
];

pub const CON: &str = "tower_concrete";
pub const PALE: &str = "tower_concrete_pale";
pub const FLANK: &str = "tower_concrete_flank";

const fn make_cx() -> [f32; NX] {
    let mut a = [0.0f32; NX];
    let mut k = 0usize;
    while k < NX {
        a[k] = -128.225 + BX * k as f32;
        k += 1;
    }
    a
}
const fn make_cy() -> [f32; NY] {
    let mut a = [0.0f32; NY];
    let mut k = 0usize;
    while k < NY {
        a[k] = -53.625 - BY * k as f32;
        k += 1;
    }
    a
}
const fn make_fin_y() -> [f32; NX - 1] {
    let cx = make_cx();
    let mut a = [0.0f32; NX - 1];
    let mut k = 0usize;
    while k < NX - 1 {
        a[k] = cx[k] + BX / 2.0;
        k += 1;
    }
    a
}
const fn make_fin_x() -> [f32; NY - 1] {
    let cy = make_cy();
    let mut a = [0.0f32; NY - 1];
    let mut k = 0usize;
    while k < NY - 1 {
        a[k] = cy[k] - BY / 2.0;
        k += 1;
    }
    a
}

/// Centros das baías (eixo y) na face +X.
pub const CX: [f32; NX] = make_cx();
/// Centros das baías (eixo x) na face -Y.
pub const CY: [f32; NY] = make_cy();
/// Centros das aletas na face +X (eixo y).
pub const FIN_Y: [f32; NX - 1] = make_fin_y();
/// Centros das aletas na face -Y (eixo x).
pub const FIN_X: [f32; NY - 1] = make_fin_x();

const _HALF: [(f32, f32); 9] = [
    (SH, 0.25),
    (SH, -0.60),
    (0.375, -0.66),
    (0.375, -0.855),
    (0.330, -0.90),
    (0.215, -0.90),
    (0.200, -0.872),
    (0.168, -0.872),
    (0.153, -0.90),
];

const fn make_fin_profile() -> [(f32, f32); 18] {
    let mut p = [(0.0f32, 0.0f32); 18];
    let mut i = 0usize;
    while i < 9 {
        p[i] = (-_HALF[i].0, _HALF[i].1);
        i += 1;
    }
    let mut j = 0usize;
    while j < 9 {
        p[9 + j] = _HALF[8 - j];
        j += 1;
    }
    p
}
pub const FIN_PROFILE: [(f32, f32); 18] = make_fin_profile();
/// Arestas do perfil que olham a aleta vizinha (concreto mais encardido).
pub const FIN_FLANK: [usize; 6] = [0, 1, 2, 14, 15, 16];
/// Cantos que lascam (quinas frontais).
pub const FIN_CHIP: [usize; 4] = [3, 4, 13, 14];

pub const PIER_PROFILE: [(f32, f32); 20] = [
    (-PIER, 1.15),
    (-PIER, 0.30),
    (-1.13, 0.24),
    (-1.13, 0.05),
    (-1.08, 0.0),
    (-0.79, 0.0),
    (-0.775, 0.028),
    (-0.74, 0.028),
    (-0.725, 0.0),
    (-0.07, 0.0),
    (0.0, 0.07),
    (0.0, 0.725),
    (-0.028, 0.74),
    (-0.028, 0.775),
    (0.0, 0.79),
    (0.0, 1.08),
    (-0.05, 1.13),
    (-0.24, 1.13),
    (-0.30, PIER),
    (-1.15, PIER),
];
pub const PIER_FLANK: [usize; 6] = [0, 1, 2, 16, 17, 18];
pub const PIER_CHIP: [usize; 6] = [3, 4, 9, 10, 15, 16];

fn out(tag: &str) -> f32 {
    if tag == "x" {
        OUT_X
    } else {
        OUT_Y
    }
}

// ---------------------------------------------------------------- helpers
fn linspace(a: f32, b: f32, n: usize) -> Vec<f32> {
    if n == 0 {
        Vec::new()
    } else if n == 1 {
        vec![a]
    } else {
        (0..n)
            .map(|i| a + (b - a) * i as f32 / (n - 1) as f32)
            .collect()
    }
}

fn arange(a: f32, b: f32, step: f32) -> Vec<f32> {
    if step <= 0.0 || b <= a {
        return Vec::new();
    }
    let n = ((b - a) / step).ceil() as i64;
    (0..n.max(0)).map(|i| a + i as f32 * step).collect()
}

#[inline]
fn bx(b: &mut Builder, lo: V3, hi: V3, mat: &str) {
    b.boxm(lo, hi, mat, 0.0, None, None, "");
}

#[inline]
fn bxv(b: &mut Builder, lo: V3, hi: V3, mat: &str, bevel: f32) {
    b.boxm(lo, hi, mat, bevel, None, None, "");
}

#[inline]
fn bxm(b: &mut Builder, lo: V3, hi: V3, mat: &str, bevel: f32, m: Mat4) {
    b.boxm(lo, hi, mat, bevel, Some(m), None, "");
}

#[inline]
fn bxr(b: &mut Builder, lo: V3, hi: V3, mat: &str, bevel: f32, m: Option<Mat4>, rnd: f32) {
    b.boxm(lo, hi, mat, bevel, m, Some(rnd), "");
}

#[inline]
fn cyl0(b: &mut Builder, p0: V3, p1: V3, r: f32, mat: &str, seg: usize) {
    b.cyl(p0, p1, r, mat, seg, None, true, None, true);
}

// ---------------------------------------------------------------- face placement
/// Local frame → face +X. `out`: afastamento da linha do vidro para fora.
pub fn east(y: f32, z: f32, out_: f32) -> Mat4 {
    Mat4::t(GX + out_, y, z).mul(Mat4::r(90.0, 2))
}

pub fn south(x: f32, z: f32, out_: f32) -> Mat4 {
    Mat4::t(x, GY - out_, z)
}

pub fn west(y: f32, z: f32) -> Mat4 {
    Mat4::t(X0 + PROUD, y, z).mul(Mat4::r(-90.0, 2))
}

pub fn north(x: f32, z: f32) -> Mat4 {
    Mat4::t(x, Y1 - PROUD, z).mul(Mat4::r(180.0, 2))
}

// ---------------------------------------------------------------- sculpted concrete
/// Faces de parede entre anéis empilhados `V[row, ponto, 3]`; arestas em `flank` recebem o
/// concreto mais encardido. Equivale a `skin()`.
pub fn skin(b: &mut Builder, v: &[V3], nz: usize, n: usize, mat_: &str, flank: &[usize]) {
    let rn = b.rng.random();
    for want_flank in [false, true] {
        let mut faces: Vec<Vec<u32>> = Vec::new();
        for i in 0..n {
            let is_flank = flank.contains(&i);
            if is_flank != want_flank {
                continue;
            }
            let j = (i + 1) % n;
            for k in 0..nz - 1 {
                faces.push(vec![
                    (i + k * n) as u32,
                    (j + k * n) as u32,
                    (j + (k + 1) * n) as u32,
                    (i + (k + 1) * n) as u32,
                ]);
            }
        }
        if !faces.is_empty() {
            let mat = if want_flank { FLANK } else { mat_ };
            b.add(v.to_vec(), faces, mat, None, Some(rn), false);
        }
    }
}

/// Extruda um polígono de planta CCW por `rows` em z com ondulação de 2 mm, quinas lascadas e
/// junta rebaixada nas pontas. Equivale a `extrude()`.
pub fn extrude(
    b: &mut Builder,
    prof: &[(f32, f32)],
    rows: &[f32],
    mat_: &str,
    r: &mut Rng,
    chips: &[usize],
    rate: f32,
    flank: &[usize],
) {
    let nz = rows.len();
    let n = prof.len();
    if n == 0 || nz == 0 {
        return;
    }
    let mut cx = 0.0f32;
    let mut cy = 0.0f32;
    for p in prof {
        cx += p.0;
        cy += p.1;
    }
    cx /= n as f32;
    cy /= n as f32;
    let mut v = vec![[0.0f32; 3]; nz * n];
    for k in 0..nz {
        for i in 0..n {
            let nx = r.normal(0.0022);
            let ny = r.normal(0.0022);
            v[k * n + i] = [prof[i].0 + nx, prof[i].1 + ny, rows[k]];
        }
    }
    for &i in chips {
        if i >= n {
            continue;
        }
        let mut raw = vec![false; nz];
        for k in 0..nz {
            raw[k] = r.random() < rate;
        }
        let mut hit = vec![0.0f32; nz];
        for k in 0..nz {
            let rr = r.random();
            hit[k] = if raw[k] { rr * rr * 0.060 } else { 0.0 };
        }
        let old = hit.clone();
        for k in 1..nz {
            hit[k] = hit[k].max(old[k - 1] * 0.25);
        }
        let dx = cx - prof[i].0;
        let dy = cy - prof[i].1;
        let dl = (dx * dx + dy * dy).sqrt();
        if dl > 1e-12 {
            for k in 0..nz {
                v[k * n + i][0] += hit[k] * dx / dl;
                v[k * n + i][1] += hit[k] * dy / dl;
            }
        }
    }
    let mut minx = prof[0].0;
    let mut maxx = minx;
    let mut miny = prof[0].1;
    let mut maxy = miny;
    for p in prof {
        minx = minx.min(p.0);
        maxx = maxx.max(p.0);
        miny = miny.min(p.1);
        maxy = maxy.max(p.1);
    }
    let sx = 1.0 - 0.05 / (maxx - minx).max(1e-9);
    let sy = 1.0 - 0.05 / (maxy - miny).max(1e-9);
    for k in [0usize, nz - 1] {
        for i in 0..n {
            v[k * n + i][0] = cx + (prof[i].0 - cx) * sx;
            v[k * n + i][1] = cy + (prof[i].1 - cy) * sy;
        }
    }
    skin(b, &v, nz, n, mat_, flank);
}

pub fn lift_rows(h: f32, n: usize, r: &mut Rng) -> Vec<f32> {
    let mut z = linspace(0.03, h - 0.03, n);
    let sd = h / n as f32 * 0.22;
    for k in 1..n.saturating_sub(1) {
        z[k] += r.normal(sd);
    }
    z.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Vec::with_capacity(n + 4);
    out.push(0.0);
    out.push(0.012);
    out.extend_from_slice(&z);
    out.push(h - 0.012);
    out.push(h);
    out
}

pub fn fin_mesh(i: usize) -> Mesh {
    let seed = format!("tower fin {i}");
    let mut r = rng(&seed);
    let mut b = Builder::new(&seed);
    let rows = lift_rows(H, 56, &mut r);
    extrude(
        &mut b,
        &FIN_PROFILE,
        &rows,
        CON,
        &mut r,
        &FIN_CHIP,
        0.06,
        &FIN_FLANK,
    );
    for z in [0.75f32, 2.95, 5.15] {
        for s in [-1.0f32, 1.0] {
            cyl0(
                &mut b,
                [s * 0.378, -0.76, z],
                [s * 0.3705, -0.76, z],
                0.030,
                "tower_metal_dark",
                8,
            );
        }
    }
    if i % 3 == 0 {
        let z = r.uniform(1.0, 4.5);
        let hx = r.uniform(-0.1, 0.2);
        let hz = r.uniform(0.25, 0.7);
        bxv(&mut b, [-0.32, -0.906, z], [hx, -0.87, z + hz], PALE, 0.004);
    }
    b.mesh(&format!("tw_fin_{i}"))
}

/// Pier de canto; origem local = canto externo, prédio para -x,+y (espelhado por sx, sy).
pub fn pier_mesh(i: usize, sx: i32, sy: i32) -> Mesh {
    let seed = format!("tower pier {i}");
    let mut r = rng(&seed);
    let mut b = Builder::new(&seed);
    let sx_f = sx as f32;
    let sy_f = sy as f32;
    let mut prof: Vec<(f32, f32)> = PIER_PROFILE
        .iter()
        .map(|&(x, y)| (x * sx_f, y * sy_f))
        .collect();
    let mut chips: Vec<usize> = PIER_CHIP.to_vec();
    let mut flank: Vec<usize> = PIER_FLANK.to_vec();
    if sx * sy < 0 {
        prof.reverse();
        let n = prof.len();
        chips = chips.iter().map(|&k| n - 1 - k).collect();
        flank = flank
            .iter()
            .map(|&k| (n as isize - 2 - k as isize).rem_euclid(n as isize) as usize)
            .collect();
    }
    let rows = lift_rows(H, 64, &mut r);
    extrude(&mut b, &prof, &rows, CON, &mut r, &chips, 0.05, &flank);
    b.mesh(&format!("tw_pier_{i}_{sx}_{sy}"))
}

/// A aleta abaixo do primeiro pavimento: solta-se da fachada e varre até uma lâmina larga na praça.
pub fn column_mesh(i: usize) -> Mesh {
    let seed = format!("tower column {i}");
    let mut r = rng(&seed);
    let mut b = Builder::new(&seed);
    let n = FIN_PROFILE.len();
    let mut rows: Vec<f32> = vec![0.0, 0.05];
    rows.extend(linspace(0.15, Z_LOBBY - 0.05, 40));
    rows.push(Z_LOBBY);
    let mut v = vec![[0.0f32; 3]; rows.len() * n];
    for (k, &z) in rows.iter().enumerate() {
        let u = 1.0 - z / Z_LOBBY;
        let front = -0.90 - 0.22 * u.powf(2.6);
        let back =
            0.25 + 0.22 * ((std::f32::consts::PI * (u * 1.15).min(1.0) * 0.5).sin()).powf(1.5);
        let width = 1.0 - 0.20 * (std::f32::consts::PI * u).sin() + 0.16 * u * u * u;
        for j in 0..n {
            let p = FIN_PROFILE[j];
            let t = (p.1 + 0.90) / 1.15;
            v[k * n + j] = [
                p.0 * width * (1.0 - 0.22 * t * u),
                front + t * (back - front),
                z,
            ];
        }
    }
    for k in 1..rows.len().saturating_sub(1) {
        for j in 0..n {
            let nx = r.normal(0.002);
            let ny = r.normal(0.002);
            v[k * n + j][0] += nx;
            v[k * n + j][1] += ny;
        }
    }
    skin(&mut b, &v, rows.len(), n, CON, &FIN_FLANK);
    bxv(
        &mut b,
        [-0.62, -1.20, 0.0],
        [0.62, 0.62, 0.035],
        "tower_granite",
        0.008,
    );
    b.mesh(&format!("tw_column_{i}"))
}

// ---------------------------------------------------------------- office bay
/// Painel de vidro em um plano vertical.
pub fn pane(b: &mut Builder, x0: f32, x1: f32, z0: f32, z1: f32, y: f32, m: Option<Mat4>) {
    let mut v = vec![[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]];
    if let Some(mm) = m {
        for p in &mut v {
            *p = mm.point(*p);
        }
    }
    b.add(v, vec![vec![0, 1, 2, 3]], "tower_glass", None, None, false);
}

/// Folha aberta: moldura + vidro girados pelo topo ('top') ou pela lateral esquerda/direita.
pub fn sash(b: &mut Builder, x0: f32, x1: f32, z0: f32, z1: f32, kind: &str, ang: f32) {
    let (w, h, f) = (x1 - x0, z1 - z0, 0.045f32);
    let m = match kind {
        "top" => Mat4::t(x0, -0.02, z1)
            .mul(Mat4::r(-ang, 0))
            .mul(Mat4::t(0.0, 0.0, -h)),
        "l" => Mat4::t(x0, -0.02, z0).mul(Mat4::r(-ang, 2)),
        _ => Mat4::t(x1, -0.02, z0)
            .mul(Mat4::r(ang, 2))
            .mul(Mat4::t(-w, 0.0, 0.0)),
    };
    let k = b.rng.random();
    let frames = [
        ([0.0, -0.02, 0.0], [w, 0.025, f]),
        ([0.0, -0.02, h - f], [w, 0.025, h]),
        ([0.0, -0.02, f], [f, 0.025, h - f]),
        ([w - f, -0.02, f], [w, 0.025, h - f]),
    ];
    for (lo, hi) in frames {
        bxr(b, lo, hi, "tower_metal", 0.0, Some(m), k);
    }
    pane(b, f, w - f, f, h - f, 0.0, Some(m));
    if kind == "top" {
        for x in [x0 + 0.03, x1 - 0.03] {
            let p = m.point([x - x0, 0.0, 0.25 * h]);
            b.beam(
                [x, 0.02, z0 + 0.55 * h],
                p,
                0.014,
                0.014,
                "tower_metal_light",
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
}

/// Persiana (0), veneziana (1) ou vertical (2) pendurada do topo da janela.
pub fn blind(b: &mut Builder, x0: f32, x1: f32, r: &mut Rng, kind: usize, drop: f32, rnd: f32) {
    let (y, zt) = (0.17f32, HEAD - 0.04);
    let zb = zt - drop * (HEAD - SILL - 0.10);
    let w = x1 - x0;
    bx(
        b,
        [x0, y - 0.03, zt - 0.07],
        [x1, y + 0.05, zt],
        "tower_metal_light",
    );
    if kind == 0 {
        let sag = r.uniform(-0.012, 0.012);
        let k = r.random();
        let o = [x0 + 0.02, y, zb];
        let u = [w - 0.04, 0.0, sag];
        let v = [0.0, 0.0, zt - zb];
        let disp = move |uu: f32, vv: f32| -> V3 {
            [0.0, 0.012 * (uu * 9.0 + k * 6.0).sin() * (1.0 - vv), 0.0]
        };
        b.grid(
            o,
            u,
            v,
            6,
            4,
            "tower_blind",
            Some(&disp),
            false,
            true,
            Some(rnd),
        );
        bx(
            b,
            [x0 + 0.02, y - 0.012, zb - 0.03],
            [x1 - 0.02, y + 0.012, zb],
            "tower_metal_light",
        );
    } else if kind == 1 {
        let n = (((zt - zb) / 0.062) as i32).max(2) as usize;
        let a = r.uniform(22.0, 58.0).to_radians();
        let (dy, dz) = (0.032 * a.cos(), 0.032 * a.sin());
        let zs = linspace(zb, zt - 0.07, n);
        let tilt = if drop < 0.95 {
            r.uniform(-0.02, 0.02)
        } else {
            0.0
        };
        let mut v = Vec::with_capacity(4 * n);
        for &z in &zs {
            v.push([x0 + 0.02, y - dy, z - dz - tilt]);
            v.push([x1 - 0.02, y - dy, z - dz + tilt]);
            v.push([x1 - 0.02, y + dy, z + dz + tilt]);
            v.push([x0 + 0.02, y + dy, z + dz - tilt]);
        }
        let faces: Vec<Vec<u32>> = (0..n)
            .map(|i| {
                let k = (4 * i) as u32;
                vec![k, k + 1, k + 2, k + 3]
            })
            .collect();
        b.add(v, faces, "tower_blind", None, Some(rnd), false);
        for x in [x0 + 0.25 * w, x1 - 0.25 * w] {
            bxr(
                b,
                [x - 0.012, y - 0.036, zb],
                [x + 0.012, y - 0.033, zt],
                "tower_blind",
                0.0,
                None,
                rnd,
            );
        }
    } else {
        let a = r.uniform(25.0, 75.0).to_radians();
        let n = (w / 0.11) as i32;
        let runs = [1.0f32, 1.0, 0.6, 0.35];
        let run = w * runs[r.choice(4)];
        for k in 0..n {
            let x = x0 + (k as f32 + 0.5) / n as f32 * run;
            let e = a + r.normal(0.06);
            let (c, s) = (0.058 * e.cos(), 0.058 * e.sin());
            b.quad(
                [x - c, y - s, SILL + 0.06],
                [x + c, y + s, SILL + 0.06],
                [x + c, y + s, zt - 0.05],
                [x - c, y - s, zt - 0.05],
                "tower_blind",
                None,
                Some(rnd),
            );
        }
    }
}

/// O que a câmera alta vê no piso logo atrás do vidro: mesas, cadeiras, telas, caixas, bugigangas.
pub fn furniture(b: &mut Builder, half: f32, r: &mut Rng, mat_: &str) {
    bxv(
        b,
        [-half, 0.22, SILL - 0.62],
        [half, 0.62, SILL - 0.10],
        mat_,
        0.01,
    );
    let top = SILL - 0.10;
    for _ in 0..((half * 2.0) as i32) {
        let x = r.uniform(-half + 0.3, half - 0.3);
        let y = r.uniform(0.36, 0.48);
        let what = r.random();
        if what < 0.30 {
            let cnt = r.integers(1, 5);
            for q in 0..cnt {
                let sx = r.uniform(0.24, 0.34);
                let sy = r.uniform(0.18, 0.24);
                let rot = r.uniform(-12.0, 12.0);
                b.cbox(
                    [x, y, top + 0.02 + q as f32 * 0.04],
                    [sx, sy, 0.036],
                    "tower_blind",
                    0.003,
                    rot,
                    None,
                    "",
                );
            }
        } else if what < 0.42 {
            b.cyl(
                [x, y, top],
                [x, y, top + 0.17],
                0.075,
                "tower_room",
                10,
                Some(0.10),
                true,
                None,
                true,
            );
            for _ in 0..14 {
                let a = r.uniform(0.0, 2.0 * std::f32::consts::PI);
                let up = r.uniform(0.25, 0.60);
                let tip = [x + 0.24 * a.cos(), y + 0.12 * a.sin(), top + up];
                let side = [-a.sin() * 0.035, a.cos() * 0.035, 0.0];
                let mid = [
                    (tip[0] + x) * 0.5,
                    (tip[1] + y) * 0.5,
                    (tip[2] + top + 0.16) * 0.5 + 0.06,
                ];
                b.quad(
                    [x, y, top + 0.16],
                    add(mid, side),
                    tip,
                    sub(mid, side),
                    "tower_leaf",
                    None,
                    None,
                );
            }
        } else if what < 0.50 {
            let rot = r.uniform(-15.0, 15.0);
            b.cbox(
                [x, y, top + 0.24],
                [0.54, 0.03, 0.34],
                "tower_metal",
                0.006,
                rot,
                None,
                "",
            );
            b.cbox(
                [x, y, top + 0.04],
                [0.06, 0.10, 0.08],
                "tower_metal",
                0.0,
                0.0,
                None,
                "",
            );
        }
    }
    let desks = r.integers(1, 4);
    for _ in 0..desks {
        let x = r.uniform(-half + 0.9, half - 0.9);
        let y = r.uniform(1.3, 3.4);
        let opts = [0.0f32, 90.0];
        let a = opts[r.choice(2)] + r.normal(3.0);
        let m = Mat4::t(x, y, 0.0).mul(Mat4::r(a, 2));
        bxm(
            b,
            [-0.8, -0.4, 0.72],
            [0.8, 0.4, 0.755],
            "tower_blind",
            0.004,
            m,
        );
        for sx in [-0.74f32, 0.74] {
            bxm(
                b,
                [sx - 0.02, -0.36, 0.0],
                [sx + 0.02, 0.36, 0.72],
                mat_,
                0.0,
                m,
            );
        }
        bxm(
            b,
            [-0.3, 0.12, 0.86],
            [0.3, 0.15, 1.22],
            "tower_metal",
            0.0,
            m,
        );
        bxm(
            b,
            [-0.04, 0.13, 0.755],
            [0.04, 0.18, 0.9],
            "tower_metal",
            0.0,
            m,
        );
        let m2 = m.mul(Mat4::r(r.uniform(-25.0, 25.0), 2));
        bxm(
            b,
            [-0.2, -0.2, 0.756],
            [0.12, 0.06, 0.766],
            "tower_blind",
            0.0,
            m2,
        );
        cyl0(
            b,
            m.point([0.2, -0.85, 0.42]),
            m.point([0.2, -0.85, 0.50]),
            0.26,
            "tower_metal",
            10,
        );
        bxm(
            b,
            [-0.02, -1.12, 0.55],
            [0.42, -1.07, 1.05],
            "tower_metal",
            0.01,
            m,
        );
    }
    if r.random() < 0.4 {
        let x = r.uniform(-half + 0.5, half - 1.0);
        let cnt = r.integers(2, 5);
        for k in 0..cnt {
            let cx = x + r.uniform(-0.3, 0.3);
            let cy = r.uniform(0.9, 1.3);
            let rot = r.uniform(-30.0, 30.0);
            b.cbox(
                [cx, cy, 0.2 + 0.36 * (k / 2) as f32],
                [0.42, 0.36, 0.34],
                mat_,
                0.006,
                rot,
                None,
                "",
            );
        }
    }
}

/// Um andar × uma baía: painel entre janelas, peitoril, montante + trilho de limpeza,
/// 2 × (folha, luz principal, bandeira), persianas, sala.
/// `corner`: "host" = baía de canto -Y, cuja sala também serve as janelas de canto +X;
/// "guest" = baía de canto +X, sem sala própria.
pub fn bay_mesh(tag: &str, i: usize, bay: f32, lit: bool, corner: &str) -> Mesh {
    let seed = format!("tower bay {tag} {i}");
    let mut r = rng(&seed);
    let mut b = Builder::new(&seed);
    let c = bay / 2.0 - SH + 0.03;
    let low = HEAD - H;
    // painéis entre janelas com juntas, travessa intermediária e rufos
    for s in [-1.0f32, 1.0] {
        let (a0, a1) = {
            let x = s * 0.10;
            let y = s * c;
            if x < y {
                (x, y)
            } else {
                (y, x)
            }
        };
        let mid = (a0 + a1) / 2.0 + r.normal(0.004);
        for (u0, u1) in [(a0, mid - 0.008), (mid + 0.008, a1)] {
            let y0 = -0.035 + r.normal(0.003);
            bxv(
                &mut b,
                [u0, y0, low + 0.09],
                [u1, 0.10, low + 1.50],
                "tower_spandrel",
                0.004,
            );
            let y1 = -0.035 + r.normal(0.003);
            bxv(
                &mut b,
                [u0, y1, low + 1.53],
                [u1, 0.10, SILL - 0.09],
                "tower_spandrel",
                0.004,
            );
        }
    }
    bx(
        &mut b,
        [-c, -0.02, low + 0.09],
        [c, 0.09, SILL - 0.09],
        "tower_metal_dark",
    );
    bxv(
        &mut b,
        [-c, -0.075, low + 1.495],
        [c, 0.02, low + 1.535],
        "tower_metal_light",
        0.006,
    );
    bxv(
        &mut b,
        [-c, -0.090, SILL - 0.065],
        [c, 0.06, SILL],
        "tower_metal_light",
        0.008,
    );
    bx(
        &mut b,
        [-c, -0.090, SILL - 0.115],
        [c, -0.078, SILL - 0.06],
        "tower_metal_light",
    );
    bxv(
        &mut b,
        [-c, -0.085, low],
        [c, 0.06, low + 0.075],
        "tower_metal",
        0.006,
    );
    // montante central com trilho de limpeza inox e tirantes
    bxv(
        &mut b,
        [-0.10, -0.100, low],
        [0.10, 0.10, HEAD],
        "tower_metal",
        0.012,
    );
    for s in [-1.0f32, 1.0] {
        bx(
            &mut b,
            [s * 0.040 - 0.010, -0.125, low],
            [s * 0.040 + 0.010, -0.098, HEAD],
            "tower_metal_light",
        );
    }
    for z in [-0.9f32, 1.1, 3.1] {
        bxv(
            &mut b,
            [-0.075, -0.117, z],
            [0.075, -0.097, z + 0.10],
            "tower_metal_light",
            0.004,
        );
        for s in [-1.0f32, 1.0] {
            cyl0(
                &mut b,
                [s * 0.056, -0.117, z + 0.05],
                [s * 0.056, -0.125, z + 0.05],
                0.010,
                "tower_metal",
                6,
            );
        }
    }
    // envidraçamento
    let (f, tr, cw) = (0.055f32, HEAD - 0.70, if bay < 6.5 { 0.62 } else { 0.70 });
    let style = r.integers(0, 3);
    let colour = r.random();
    let base_drop = {
        let u = r.random();
        if u < 0.16 {
            0.0
        } else if u < 0.32 {
            0.35
        } else if u < 0.62 {
            0.70
        } else {
            1.0
        }
    };
    for s in [-1.0f32, 1.0] {
        let o = s * c;
        let inn = s * 0.10;
        let xs = {
            let a = o;
            let bb = o - s * cw;
            if a < bb {
                [a, bb]
            } else {
                [bb, a]
            }
        };
        let xm = {
            let a = o - s * cw;
            let bb = inn;
            if a < bb {
                [a, bb]
            } else {
                [bb, a]
            }
        };
        let split = o - s * cw;
        for x in [o, split, inn] {
            let extra = if x == inn && s > 0.0 { f / 2.0 } else { 0.0 };
            bxv(
                &mut b,
                [x - f / 2.0 - extra, -0.085, SILL],
                [x + f / 2.0, 0.075, HEAD],
                "tower_metal",
                0.005,
            );
        }
        bx(
            &mut b,
            [split.min(inn), -0.070, tr - 0.025],
            [split.max(inn), 0.06, tr + 0.025],
            "tower_metal",
        );
        bx(
            &mut b,
            [split.min(inn), -0.060, SILL],
            [split.max(inn), 0.06, SILL + 0.05],
            "tower_metal",
        );
        // folha junto à aleta
        let a0 = xs[0] + f / 2.0;
        let a1 = xs[1] - f / 2.0;
        if r.random() < 0.065 {
            let kind = if s < 0.0 { "l" } else { "r" };
            let ang = r.uniform(10.0, 32.0);
            sash(&mut b, a0, a1, SILL + 0.03, HEAD - 0.03, kind, ang);
        } else {
            let y = r.uniform(0.0, 0.02);
            pane(&mut b, a0, a1, SILL, HEAD, y, None);
        }
        // luz principal + bandeira
        let a0 = xm[0] + f / 2.0;
        let a1 = xm[1] - f / 2.0;
        if r.random() < 0.045 {
            let ang = r.uniform(2.5, 6.5);
            sash(&mut b, a0, a1, SILL + 0.05, tr - 0.025, "top", ang);
        } else {
            let y = r.uniform(0.0, 0.02);
            pane(&mut b, a0, a1, SILL + 0.04, tr - 0.02, y, None);
        }
        if r.random() < 0.05 {
            let ang = r.uniform(10.0, 32.0);
            sash(&mut b, a0, a1, tr + 0.025, HEAD - 0.02, "top", ang);
        } else {
            let y = r.uniform(0.0, 0.02);
            pane(&mut b, a0, a1, tr + 0.02, HEAD, y, None);
        }
        // persianas: geralmente um ajuste por escritório, às vezes o vizinho difere
        let d = if r.random() < 0.6 {
            base_drop
        } else {
            let opts = [0.0f32, 0.3, 0.55, 0.85, 1.0];
            opts[r.choice(5)]
        };
        if d > 0.0 {
            let bkind = if r.random() < 0.85 {
                style
            } else {
                r.integers(0, 3)
            };
            let drop = (d * r.uniform(0.9, 1.05)).min(1.0);
            let rnd = (colour + r.normal(0.015)).rem_euclid(1.0);
            blind(&mut b, a0, a1, &mut r, bkind, drop, rnd);
        }
        if r.random() < 0.5 && d > 0.5 {
            let drop = (d * r.uniform(0.6, 1.05)).min(1.0);
            blind(&mut b, xs[0] + 0.05, xs[1] - 0.05, &mut r, 0, drop, colour);
        }
    }
    // sala
    if corner == "guest" {
        return b.mesh(&format!("tw_bay_{tag}_{i}"));
    }
    let room = if lit { "tower_room_lit" } else { "tower_room" };
    let e = bay / 2.0;
    let er = if !corner.is_empty() {
        c - 0.02 + OUT_X
    } else {
        e
    };
    b.boxm(
        [-e, 0.10, -0.06],
        [er, 5.0, 0.0],
        room,
        0.0,
        None,
        None,
        "xXyYz",
    );
    b.boxm(
        [-e, 0.10, 4.62],
        [er, 5.0, 4.70],
        room,
        0.0,
        None,
        None,
        "xXyYZ",
    );
    b.quad(
        [-e, 5.0, 0.0],
        [er, 5.0, 0.0],
        [er, 5.0, 4.62],
        [-e, 5.0, 4.62],
        room,
        None,
        None,
    );
    bx(
        &mut b,
        [-e, 0.10, SILL - 0.12],
        [er, 0.22, SILL - 0.08],
        room,
    );
    let ss: Vec<f32> = if !corner.is_empty() {
        vec![-1.0]
    } else {
        vec![-1.0, 1.0]
    };
    for s in ss {
        bx(
            &mut b,
            [s * e - 0.35, 0.30, 0.0],
            [s * e + 0.35, 1.0, 4.62],
            room,
        );
        if r.random() < 0.45 {
            bx(
                &mut b,
                [s * e - 0.04, 1.0, 0.0],
                [s * e + 0.04, 5.0, 4.62],
                room,
            );
        }
    }
    if r.random() < 0.5 {
        let opts = [1.5f32, 4.62];
        let h = opts[r.choice(2)];
        bx(&mut b, [-0.04, 1.6, 0.0], [0.04, 5.0, h], room);
    }
    furniture(&mut b, c - 0.2, &mut r, room);
    for x in [-e * 0.5, e * 0.5] {
        for y in [1.3f32, 3.1] {
            bx(
                &mut b,
                [x - 0.6, y - 0.15, 4.585],
                [x + 0.6, y + 0.15, 4.615],
                if lit { "tower_lamp" } else { "tower_room" },
            );
        }
    }
    b.mesh(&format!("tw_bay_{tag}_{i}"))
}

// ---------------------------------------------------------------- crown
pub fn ledge_mesh(tag: &str, i: usize, bay: f32) -> Mesh {
    let seed = format!("tower ledge {tag} {i}");
    let mut r = rng(&seed);
    let mut b = Builder::new(&seed);
    let c = bay / 2.0 - 0.39;
    let (z0, z1, o) = (Z_LEDGE, Z_LOUV0, out(tag));
    let prof: [(f32, f32); 8] = [
        (-0.56, z0 + 0.03),
        (-0.60, z0 + 0.07),
        (-0.60, z1 - 0.10),
        (-0.565, z1 - 0.065),
        (0.35, z1),
        (0.35, z0 + 0.25),
        (-0.20, z0 + 0.25),
        (-0.20, z0 + 0.03),
    ];
    let j = r.uniform(-0.02, 0.02);
    for (u0, u1) in [(-c, j - 0.011), (j + 0.011, c)] {
        let n = prof.len();
        let mut v = Vec::with_capacity(2 * n);
        for u in [u0, u1] {
            for &(y, z) in &prof {
                v.push([u, y, z]);
            }
        }
        let rn = r.random();
        let mut f_side = Vec::with_capacity(n);
        for k in 0..n {
            let q = (k + 1) % n;
            f_side.push(vec![(k + n) as u32, (q + n) as u32, q as u32, k as u32]);
        }
        b.add(v.clone(), f_side, PALE, None, Some(rn), false);
        b.add(
            v.clone(),
            vec![(0..n as u32).collect::<Vec<u32>>()],
            PALE,
            None,
            Some(rn),
            false,
        );
        b.add(
            v,
            vec![(0..n as u32).rev().map(|k| k + n as u32).collect()],
            PALE,
            None,
            Some(rn),
            false,
        );
    }
    let head = z0 - H + HEAD;
    for s in [-1.0f32, 1.0] {
        let (a0, a1) = {
            let x = s * 0.10;
            let y = s * c;
            if x < y {
                (x, y)
            } else {
                (y, x)
            }
        };
        let um = (a0 + a1) / 2.0;
        for (p0, p1) in [(a0, um - 0.008), (um + 0.008, a1)] {
            bxv(
                &mut b,
                [p0, -0.035 - o, head + 0.09],
                [p1, 0.10 - o, z0 + 0.05],
                "tower_spandrel",
                0.004,
            );
        }
    }
    bx(
        &mut b,
        [-c, -0.02 - o, head],
        [c, 0.12 - o, z0 + 0.05],
        "tower_metal_dark",
    );
    bxv(
        &mut b,
        [-c, -0.085 - o, head],
        [c, 0.06 - o, head + 0.075],
        "tower_metal",
        0.006,
    );
    bxv(
        &mut b,
        [-0.10, -0.100 - o, head],
        [0.10, 0.10 - o, z0 + 0.02],
        "tower_metal",
        0.012,
    );
    bx(
        &mut b,
        [-c, -0.06 - o, z0 - 0.05],
        [c, 0.30, z0 + 0.24],
        "tower_metal_dark",
    );
    bx(
        &mut b,
        [-c, -0.10, z1 - 0.06],
        [c, -0.085, z1 + 0.16],
        "tower_metal_light",
    );
    for u in arange(-c + 0.4, c - 0.2, 0.62) {
        cyl0(
            &mut b,
            [u, -0.10, z1 + 0.10],
            [u, -0.108, z1 + 0.10],
            0.014,
            "tower_metal",
            6,
        );
    }
    for u in [-c * 0.52, c * 0.52] {
        cyl0(
            &mut b,
            [u, -0.60, z0 + 0.38],
            [u, -0.655, z0 + 0.38],
            0.045,
            "tower_metal_light",
            10,
        );
        b.tube(
            &[
                [u - 0.04, -0.65, z0 + 0.38],
                [u - 0.04, -0.74, z0 + 0.36],
                [u + 0.04, -0.74, z0 + 0.36],
                [u + 0.04, -0.65, z0 + 0.38],
            ],
            0.010,
            "tower_metal_light",
            6,
            Some(0.03),
            true,
            None,
        );
    }
    b.mesh(&format!("tw_ledge_{tag}_{i}"))
}

/// Bancada de louvres da casa de máquinas: moldura, 25 lâminas reais com dobra traseira,
/// montantes e porta de acesso em algumas.
pub fn louvre_mesh(tag: &str, i: usize, bay: f32) -> Mesh {
    let seed = format!("tower louvre {tag} {i}");
    let mut r = rng(&seed);
    let mut b = Builder::new(&seed);
    let c = bay / 2.0 - SH + 0.02;
    let (z0, z1) = (Z_LOUV0 + 0.02, Z_LOUV1);
    bxv(
        &mut b,
        [-c, -0.06, z0],
        [c, 0.20, z0 + 0.10],
        "tower_louvre",
        0.008,
    );
    bxv(
        &mut b,
        [-c, -0.06, z1 - 0.09],
        [c, 0.20, z1],
        "tower_louvre",
        0.008,
    );
    for s in [-1.0f32, 1.0] {
        bxv(
            &mut b,
            [s * c - 0.05, -0.08, z0],
            [s * c + 0.05, 0.20, z1],
            "tower_louvre",
            0.008,
        );
    }
    let n = 25;
    let pitch = (z1 - z0 - 0.19) / n as f32;
    let (d, t) = (0.065f32, 0.010f32);
    let door = if i == 1 {
        Some((c * 0.28, c * 0.28 + 0.95, ROOF_Z + 0.1, ROOF_Z + 2.2))
    } else {
        None
    };
    for side in 0..2 {
        let (u0, u1) = if side == 0 {
            (-c + 0.04, 0.0f32)
        } else {
            (0.0f32, c - 0.04)
        };
        let tone = 0.5 + r.uniform(-0.12, 0.12);
        for k in 0..n {
            let z = z0 + 0.10 + (k as f32 + 0.5) * pitch + r.normal(0.0025);
            let mut ang = 60.0 + r.normal(1.3);
            let mut roll = r.normal(0.035);
            if r.random() < 0.035 {
                ang += r.uniform(-28.0, 22.0);
                roll = r.uniform(-0.5, 0.5);
            }
            if r.random() < 0.005 {
                roll = 2.6;
                ang += 12.0;
            }
            let rn = (tone + r.normal(0.12)).clamp(0.0, 1.0);
            let mut runs: Vec<(f32, f32)> = Vec::new();
            let split = door
                .map(|(_, _, da0, da1)| z > da0 - 0.08 && z < da1 + 0.08)
                .unwrap_or(false);
            if door.is_some() && side == 1 && split {
                let (du0, du1, _, _) = door.unwrap();
                runs.push((u0, du0 + 0.03));
                runs.push((du1 - 0.03, u1));
            } else {
                runs.push((u0, u1));
            }
            for (a, e) in runs {
                let m = Mat4::t((a + e) / 2.0, 0.02, z)
                    .mul(Mat4::r(roll, 1))
                    .mul(Mat4::r(ang, 0));
                let hw = (e - a) / 2.0;
                bxr(
                    &mut b,
                    [-hw, -d, -t / 2.0],
                    [hw, d, t / 2.0],
                    "tower_louvre",
                    0.0,
                    Some(m),
                    rn,
                );
                bxr(
                    &mut b,
                    [-hw, -d, -t / 2.0 - 0.028],
                    [hw, -d + 0.008, t / 2.0],
                    "tower_louvre",
                    0.0,
                    Some(m),
                    rn,
                );
            }
        }
    }
    for u in [-c / 2.0, 0.0, c / 2.0] {
        bx(
            &mut b,
            [u - 0.03, 0.165, z0],
            [u + 0.03, 0.26, z1],
            "tower_metal_dark",
        );
    }
    if let Some((u0, u1, a0, a1)) = door {
        bxr(
            &mut b,
            [u0 + 0.05, -0.085, a0 + 0.05],
            [u1 - 0.05, -0.065, a1 - 0.05],
            "tower_louvre",
            0.0,
            None,
            0.12,
        );
        for z in linspace(a0 + 0.24, a1 - 0.24, 9) {
            bxr(
                &mut b,
                [u0 + 0.14, -0.100, z - 0.022],
                [u1 - 0.14, -0.083, z + 0.022],
                "tower_louvre",
                0.006,
                None,
                0.2,
            );
        }
        b.beam(
            [u1 - 0.10, -0.10, a1 - 0.10],
            [u1 - 0.42, -0.10, a1 - 0.05],
            0.018,
            0.018,
            "tower_metal_light",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        let frames = [
            ([u0, -0.12, a0], [u0 + 0.07, -0.02, a1]),
            ([u1 - 0.07, -0.12, a0], [u1, -0.02, a1]),
            ([u0, -0.12, a1 - 0.07], [u1, -0.02, a1]),
            ([u0, -0.12, a0], [u1, -0.02, a0 + 0.07]),
        ];
        for (lo, hi) in frames {
            bxv(&mut b, lo, hi, "tower_louvre", 0.008);
        }
        for z in [a0 + 0.3, a1 - 0.4] {
            cyl0(
                &mut b,
                [u0, -0.13, z],
                [u0, -0.13, z + 0.12],
                0.018,
                "tower_metal_light",
                8,
            );
        }
        bx(
            &mut b,
            [u1 - 0.06, -0.16, (a0 + a1) / 2.0 - 0.09],
            [u1 - 0.03, -0.12, (a0 + a1) / 2.0 + 0.09],
            "tower_metal_light",
        );
    }
    b.mesh(&format!("tw_louvre_{tag}_{i}"))
}

/// Viga-parapeito acima das louvres, com capeamento, canal de calha, juntas e extravasor.
pub fn fascia_mesh(tag: &str, i: usize, bay: f32) -> Mesh {
    let seed = format!("tower fascia {tag} {i}");
    let mut r = rng(&seed);
    let mut b = Builder::new(&seed);
    let c = bay / 2.0 - 0.385;
    let j = r.uniform(-0.02, 0.02);
    for (u0, u1) in [(-c, j - 0.010), (j + 0.010, c)] {
        let off = r.normal(0.004);
        bxv(
            &mut b,
            [u0, -0.66 + off, Z_LOUV1],
            [u1, 0.48, Z_TOP - 0.14],
            CON,
            0.022,
        );
        bxv(
            &mut b,
            [u0, -0.70 + off, Z_TOP - 0.13],
            [u1, 0.52, Z_TOP],
            PALE,
            0.02,
        );
    }
    bx(
        &mut b,
        [-c, -0.60, Z_LOUV1 + 0.05],
        [c, 0.42, Z_TOP - 0.05],
        "tower_metal_dark",
    );
    bx(
        &mut b,
        [-c, -0.64, Z_LOUV1 - 0.03],
        [c, -0.52, Z_LOUV1],
        "tower_metal_light",
    );
    bx(
        &mut b,
        [-c, -0.27, Z_TOP + 0.001],
        [c, -0.13, Z_TOP + 0.02],
        "tower_metal_dark",
    );
    if i == 0 {
        bx(
            &mut b,
            [c * 0.5 - 0.12, -0.80, Z_TOP - 0.52],
            [c * 0.5 + 0.12, -0.64, Z_TOP - 0.44],
            "tower_metal_light",
        );
        bx(
            &mut b,
            [c * 0.5 - 0.15, -0.672, Z_TOP - 0.56],
            [c * 0.5 + 0.15, -0.655, Z_TOP - 0.28],
            "tower_metal",
        );
    }
    b.mesh(&format!("tw_fascia_{tag}_{i}"))
}

/// Corrimão tubular duplo entre dois blocos: tubos, selas, luvas e um cabo esticado.
pub fn rail_mesh(tag: &str, bay: f32, i: usize) -> Mesh {
    let seed = format!("tower rail {tag} {i}");
    let mut r = rng(&seed);
    let mut b = Builder::new(&seed);
    let e = bay / 2.0 - 0.46;
    for y in [-0.46f32, -0.02] {
        cyl0(
            &mut b,
            [-e, y, RAIL_Z],
            [e, y, RAIL_Z],
            0.098,
            "tower_rail",
            18,
        );
        for u in [-e * 0.62, 0.0, e * 0.62] {
            bxv(
                &mut b,
                [u - 0.045, y - 0.05, Z_TOP],
                [u + 0.045, y + 0.05, RAIL_Z - 0.05],
                "tower_rail",
                0.006,
            );
            bxv(
                &mut b,
                [u - 0.07, y - 0.10, Z_TOP],
                [u + 0.07, y + 0.10, Z_TOP + 0.025],
                "tower_rail",
                0.004,
            );
        }
        let u = r.uniform(-0.7, 0.7) * e;
        cyl0(
            &mut b,
            [u - 0.07, y, RAIL_Z],
            [u + 0.07, y, RAIL_Z],
            0.110,
            "tower_rail",
            18,
        );
    }
    let us = linspace(-e, e, 12);
    let mut pts = Vec::with_capacity(12);
    for u in us {
        let ny = r.normal(0.02);
        pts.push([u, 0.16 + ny, Z_TOP + 0.022]);
    }
    b.tube(&pts, 0.016, "rubber_black", 6, None, true, None);
    b.mesh(&format!("tw_rail_{tag}_{i}"))
}

/// Bloco de corrimão no topo de cada aleta.
pub fn block_mesh(i: usize) -> Mesh {
    let seed = format!("tower block {i}");
    let mut b = Builder::new(&seed);
    let (z0, z1) = (Z_TOP, 126.86f32);
    bxv(
        &mut b,
        [-0.50, -0.86, z0],
        [0.50, 0.20, z1 - 0.04],
        "tower_rail",
        0.03,
    );
    bxv(
        &mut b,
        [-0.54, -0.90, z1 - 0.05],
        [0.54, 0.24, z1],
        "tower_rail",
        0.014,
    );
    for x in [-0.36f32, 0.36] {
        for y in [-0.72f32, 0.06] {
            b.cyl(
                [x, y, z1],
                [x, y, z1 + 0.025],
                0.028,
                "tower_metal_light",
                6,
                None,
                true,
                None,
                false,
            );
        }
    }
    if i == 1 {
        cyl0(
            &mut b,
            [0.0, -0.32, z1],
            [0.0, -0.32, z1 + 0.06],
            0.07,
            "tower_metal_light",
            12,
        );
        b.cyl(
            [0.0, -0.32, z1 + 0.05],
            [0.0, -0.32, z1 + 0.95],
            0.012,
            "tower_metal_light",
            8,
            Some(0.004),
            true,
            None,
            true,
        );
        b.tube(
            &[
                [0.0, -0.32, z1 + 0.03],
                [0.3, -0.34, z1 + 0.02],
                [0.55, -0.30, z1 + 0.01],
                [0.58, -0.24, Z_TOP + 0.05],
            ],
            0.008,
            "tower_metal_light",
            6,
            None,
            true,
            None,
        );
    }
    b.mesh(&format!("tw_block_{i}"))
}

/// Lado do poço de cobertura: pilares tocos, travessas, painéis nervurados (alguns faltando
/// para o sol alcançar as louvres). `cut`: -1 / +1 = ponta baixa / alta encontra o canto do prédio.
pub fn inner_mesh(tag: &str, i: usize, bay: f32, cut: i32) -> Mesh {
    let seed = format!("tower inner {tag} {i}");
    let mut r = rng(&seed);
    let mut b = Builder::new(&seed);
    let e = bay / 2.0;
    let (z0, z1) = (ROOF_Z, Z_LOUV1);
    let lo = -e + if cut < 0 { 1.30 } else { 0.0 };
    let hi = e - if cut > 0 { 1.30 } else { 0.0 };
    if cut >= 0 {
        bxv(
            &mut b,
            [-e - 0.44, 0.46, z1 - 0.02],
            [-e + 0.44, 0.80, Z_TOP - 0.01],
            CON,
            0.02,
        );
        bxv(
            &mut b,
            [-e - 0.24, 0.46, z0],
            [-e + 0.24, 0.94, z1 + 1.3],
            CON,
            0.02,
        );
        bxv(
            &mut b,
            [-e - 0.32, 0.42, z0],
            [-e + 0.32, 1.02, z0 + 0.18],
            CON,
            0.015,
        );
    }
    for z in [z0 + 1.15, z0 + 2.35, z1 - 0.12] {
        bx(
            &mut b,
            [(lo).max(-e + 0.24), 0.70, z - 0.06],
            [(hi).min(e - 0.24), 0.86, z + 0.06],
            "tower_metal_dark",
        );
    }
    bxv(&mut b, [lo, 0.86, z0], [hi, 1.03, z0 + 0.34], CON, 0.012);
    bx(
        &mut b,
        [lo, 0.80, z0 + 0.30],
        [hi, 1.045, z0 + 0.345],
        "tower_metal_light",
    );
    let n = 6;
    let w = bay / n as f32;
    let gone: &[usize] = match i {
        0 => &[],
        1 => &[3],
        2 => &[1, 2],
        3 => &[0, 1, 2, 3, 4],
        _ => &[],
    };
    for k in 0..n {
        if gone.contains(&k) {
            continue;
        }
        let a = lo.max(-e + k as f32 * w);
        let a1 = hi.min(-e + (k + 1) as f32 * w);
        let rn = r.random();
        if a1 - a < 0.25 {
            continue;
        }
        bxr(
            &mut b,
            [a + 0.006, 0.868, z0 + 0.35],
            [a1 - 0.006, 0.885, z1 + 0.1],
            "tower_panel",
            0.0,
            None,
            rn,
        );
        for q in 0..5 {
            let x = -e + k as f32 * w + (q as f32 + 0.5) * w / 5.0;
            if !(a + 0.06 < x && x < a1 - 0.06) {
                continue;
            }
            b.prism(
                &[
                    [x - 0.05, 0.885],
                    [x + 0.05, 0.885],
                    [x + 0.028, 0.925],
                    [x - 0.028, 0.925],
                ],
                z0 + 0.36,
                z1 + 0.08,
                "tower_panel",
                true,
                false,
                true,
                None,
                Some(rn),
            );
        }
    }
    bx(
        &mut b,
        [lo, 0.48, z1 - 0.02],
        [hi, 0.96, z1 + 0.10],
        "tower_metal_dark",
    );
    b.mesh(&format!("tw_inner_{tag}_{i}"))
}

/// Passarela galvanizada sobre calços ao pé da parede interna.
pub fn grating_mesh(tag: &str, bay: f32) -> Mesh {
    let seed = format!("tower grating {tag}");
    let mut b = Builder::new(&seed);
    let (e, y0, y1, z) = (bay / 2.0, WALL_IN + 0.03, WALL_IN + WALK, ROOF_Z + 0.22);
    for y in arange(y0 + 0.02, y1, 0.042) {
        bx(
            &mut b,
            [-e, y - 0.0025, z - 0.035],
            [e, y + 0.0025, z],
            "metal_galv_dirty",
        );
    }
    for x in arange(-e + 0.05, e, 0.11) {
        bx(
            &mut b,
            [x - 0.003, y0, z - 0.012],
            [x + 0.003, y1, z - 0.002],
            "metal_galv_dirty",
        );
    }
    for y in [y0, y1] {
        bx(
            &mut b,
            [-e, y - 0.012, z - 0.06],
            [e, y + 0.012, z + 0.004],
            "metal_galv_dirty",
        );
    }
    for x in arange(-e + 0.5, e, 1.3) {
        bxv(
            &mut b,
            [x - 0.06, y0, ROOF_Z],
            [x + 0.06, y1, z - 0.06],
            "rubber_black",
            0.01,
        );
    }
    b.mesh(&format!("tw_grating_{tag}"))
}

// ---------------------------------------------------------------- lobby
/// Lobby de vidro duplo-altura recuado sob as aletas.
pub fn lobby_mesh(tag: &str, i: usize, bay: f32) -> Mesh {
    let seed = format!("tower lobby {tag} {i}");
    let mut r = rng(&seed);
    let mut b = Builder::new(&seed);
    let (e, y, zt) = (bay / 2.0, 4.2f32, Z_LOBBY - 0.35);
    let n = 5;
    for k in 0..n {
        for q in 0..3 {
            let x0 = -e + k as f32 * bay / n as f32;
            let y0 = 0.12 + q as f32 * 1.38;
            b.boxm(
                [x0 + 0.012, y0 + 0.012, zt],
                [x0 + bay / n as f32 - 0.012, y0 + 1.37, zt + 0.05],
                PALE,
                0.0,
                None,
                None,
                "Z",
            );
        }
    }
    bx(
        &mut b,
        [-e, 0.05, zt + 0.04],
        [e, 4.3, Z_LOBBY - 0.1],
        "tower_metal_dark",
    );
    for x in [-e * 0.6, 0.0, e * 0.6] {
        cyl0(
            &mut b,
            [x, 1.5, zt - 0.004],
            [x, 1.5, zt + 0.01],
            0.13,
            "tower_lobby_lamp",
            14,
        );
        b.ring(
            [x, 1.5, zt - 0.02],
            0.17,
            0.13,
            0.03,
            "tower_metal_light",
            14,
            None,
            None,
        );
    }
    bxv(
        &mut b,
        [-e, -out(tag) - 0.13, Z_LOBBY - 0.45],
        [e, 0.12, Z_LOBBY + 0.10],
        CON,
        0.02,
    );
    b.boxm(
        [-e, -0.1, -0.02],
        [e, 9.5, 0.03],
        "tower_granite",
        0.0,
        None,
        None,
        "xXz",
    );
    for x in arange(-e + bay / 8.0, e, bay / 4.0) {
        bx(
            &mut b,
            [x - 0.006, -0.1, 0.03],
            [x + 0.006, 4.1, 0.0325],
            "tower_metal",
        );
    }
    for q in 0..4 {
        bx(
            &mut b,
            [-e, 0.9 + q as f32 * 1.1, 0.03],
            [e, 0.912 + q as f32 * 1.1, 0.0325],
            "tower_metal",
        );
    }
    let m = 4;
    let door = i == 1;
    for k in 0..=m {
        let x = -e + k as f32 * bay / m as f32;
        bxv(
            &mut b,
            [x - 0.04, y - 0.12, 0.03],
            [x + 0.04, y + 0.14, zt],
            "tower_metal",
            0.008,
        );
    }
    for z in [0.12f32, 2.75, 5.8, zt - 0.06] {
        bx(
            &mut b,
            [-e, y - 0.05, z - 0.045],
            [e, y + 0.07, z + 0.045],
            "tower_metal",
        );
    }
    for k in 0..m {
        let x0 = -e + k as f32 * bay / m as f32 + 0.04;
        let x1 = -e + (k + 1) as f32 * bay / m as f32 - 0.04;
        for (z0, z1) in [(0.16, 2.7), (2.8, 5.75), (5.85, zt - 0.1)] {
            let yy = y + r.uniform(0.0, 0.01);
            pane(&mut b, x0, x1, z0, z1, yy, None);
        }
        if door && k > 0 && k < 3 {
            let mx = (x0 + x1) / 2.0;
            bx(
                &mut b,
                [mx - 0.05, y - 0.07, 0.05],
                [mx + 0.05, y + 0.03, 2.7],
                "tower_metal_light",
            );
            for s in [-1.0f32, 1.0] {
                cyl0(
                    &mut b,
                    [mx + s * 0.12, y - 0.14, 0.75],
                    [mx + s * 0.12, y - 0.14, 1.95],
                    0.018,
                    "tower_metal_light",
                    8,
                );
                for z in [0.85f32, 1.85] {
                    cyl0(
                        &mut b,
                        [mx + s * 0.12, y - 0.14, z],
                        [mx + s * 0.12, y - 0.02, z],
                        0.012,
                        "tower_metal_light",
                        6,
                    );
                }
            }
        }
    }
    b.quad(
        [-e, 9.5, 0.0],
        [e, 9.5, 0.0],
        [e, 9.5, zt],
        [-e, 9.5, zt],
        "tower_room_lit",
        None,
        None,
    );
    b.boxm(
        [-e, y + 0.2, zt - 0.02],
        [e, 9.5, zt],
        "tower_room_lit",
        0.0,
        None,
        None,
        "xXyYZ",
    );
    bxv(
        &mut b,
        [-e * 0.55, 8.9, 0.03],
        [e * 0.55, 9.4, 4.2],
        "tower_granite",
        0.02,
    );
    if i == 2 {
        bxv(
            &mut b,
            [-1.6, 6.6, 0.03],
            [1.6, 7.3, 1.12],
            "tower_granite",
            0.02,
        );
        bxv(
            &mut b,
            [-1.7, 6.5, 1.12],
            [1.7, 7.4, 1.17],
            "tower_metal_light",
            0.01,
        );
    }
    for x in [-e * 0.5, e * 0.5] {
        cyl0(
            &mut b,
            [x, 6.6, zt - 0.03],
            [x, 6.6, zt - 0.02],
            0.22,
            "tower_lobby_lamp",
            14,
        );
    }
    b.mesh(&format!("tw_lobby_{tag}_{i}"))
}

// ---------------------------------------------------------------- maintenance kit
/// Trilho de berço inox fixado ao longo da saliência sobre duas baías e meia, com dois truques.
pub fn davit_rail(coll: &mut Collection) {
    let mut b = Builder::new("tower davit");
    let (x, z, y0, y1) = (X1 + 0.17, 116.40f32, -84.6f32, -69.6f32);
    cyl0(&mut b, [x, y0, z], [x, y1, z], 0.085, "tower_chrome", 20);
    for y in [y0, y1] {
        cyl0(
            &mut b,
            [x, y - 0.03, z],
            [x, y + 0.03, z],
            0.12,
            "tower_metal_dark",
            16,
        );
    }
    for y in linspace(y0 + 0.5, y1 - 0.5, 5) {
        bxv(
            &mut b,
            [GX + 0.55, y - 0.07, z - 0.16],
            [x + 0.10, y + 0.07, z - 0.09],
            "tower_metal_dark",
            0.01,
        );
        bxv(
            &mut b,
            [GX + 0.57, y - 0.11, z - 0.30],
            [GX + 0.64, y + 0.11, z + 0.26],
            "tower_metal_dark",
            0.008,
        );
        cyl0(
            &mut b,
            [x, y - 0.085, z],
            [x, y + 0.085, z],
            0.118,
            "tower_metal_dark",
            16,
        );
        for dz in [-0.22f32, 0.18] {
            cyl0(
                &mut b,
                [GX + 0.64, y + 0.06, z + dz],
                [GX + 0.675, y + 0.06, z + dz],
                0.022,
                "tower_metal_light",
                6,
            );
        }
    }
    for y in [-78.9f32, -75.5] {
        bxv(
            &mut b,
            [x - 0.12, y - 0.20, z - 0.36],
            [x + 0.16, y + 0.20, z + 0.14],
            "tower_metal_dark",
            0.02,
        );
        cyl0(
            &mut b,
            [x + 0.02, y - 0.24, z - 0.22],
            [x + 0.02, y + 0.24, z - 0.22],
            0.10,
            "tower_metal_dark",
            14,
        );
    }
    b.obj("tw_davit", coll, None);
}

/// Berço de limpeza de janelas suspenso em dois davits de saliência, estacionado alto dentro de uma baía.
pub fn gondola(coll: &mut Collection, z: f32) {
    let mut b = Builder::new("tower gondola");
    let (x0, x1, y0, y1) = (X1 + 0.12, X1 + 0.86, -106.0f32, -101.2f32);
    for x in [x0, x1] {
        for dz in [0.06f32, 0.55, 1.08] {
            cyl0(
                &mut b,
                [x, y0, z + dz],
                [x, y1, z + dz],
                0.022,
                "metal_grey",
                10,
            );
        }
        for y in linspace(y0, y1, 7) {
            cyl0(&mut b, [x, y, z], [x, y, z + 1.08], 0.018, "metal_grey", 8);
        }
        let ys = linspace(y0, y1, 7);
        for k in 0..6 {
            let z_a = if k % 2 == 0 { 0.55 } else { 0.06 };
            let z_b = if k % 2 == 0 { 0.06 } else { 0.55 };
            cyl0(
                &mut b,
                [x, ys[k], z + z_a],
                [x, ys[k + 1], z + z_b],
                0.010,
                "metal_grey",
                6,
            );
        }
    }
    for y in [y0, y1] {
        for dz in [0.06f32, 0.55, 1.08] {
            cyl0(
                &mut b,
                [x0, y, z + dz],
                [x1, y, z + dz],
                0.022,
                "metal_grey",
                10,
            );
        }
    }
    for y in arange(y0 + 0.05, y1, 0.115) {
        bx(
            &mut b,
            [x0, y, z - 0.02],
            [x1, y + 0.10, z + 0.012],
            "metal_grey",
        );
    }
    bx(
        &mut b,
        [x1 + 0.02, y0, z - 0.02],
        [x1 + 0.03, y1, z + 0.16],
        "metal_grey",
    );
    for y in [y0 + 0.7, y1 - 0.7] {
        bxv(
            &mut b,
            [GX + 0.30, y - 0.05, 116.40],
            [X1 + 0.34, y + 0.05, 116.50],
            "tower_metal_dark",
            0.01,
        );
        b.beam(
            [GX + 0.62, y, 116.12],
            [X1 + 0.22, y, 116.41],
            0.05,
            0.05,
            "tower_metal_dark",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        bxv(
            &mut b,
            [x0 + 0.12, y - 0.18, z + 0.95],
            [x0 + 0.52, y + 0.18, z + 1.55],
            "metal_dark",
            0.03,
        );
        cyl0(
            &mut b,
            [x0 + 0.32, y - 0.22, z + 1.2],
            [x0 + 0.32, y + 0.22, z + 1.2],
            0.13,
            "tower_metal",
            14,
        );
        b.tube(
            &[[x0, y, z], [x0, y, z + 1.75], [x1, y, z + 1.75], [x1, y, z]],
            0.028,
            "metal_grey",
            8,
            Some(0.12),
            true,
            None,
        );
        cyl0(
            &mut b,
            [X1 + 0.19, y, z + 1.5],
            [X1 + 0.19, y, 116.42],
            0.011,
            "tower_metal",
            6,
        );
        cyl0(
            &mut b,
            [X1 + 0.27, y + 0.05, z + 1.5],
            [X1 + 0.27, y + 0.05, 116.42],
            0.008,
            "rubber_black",
            6,
        );
    }
    for (y, c) in [
        (y0 + 1.7, "metal_dark"),
        (y0 + 3.0, "plastic_white"),
        (y0 + 2.4, "tower_metal"),
    ] {
        b.cyl(
            [x1 - 0.22, y, z + 0.015],
            [x1 - 0.22, y, z + 0.30],
            0.13,
            c,
            14,
            Some(0.155),
            true,
            None,
            true,
        );
    }
    for y in [y0 + 0.2, y1 - 0.2] {
        let xr = GX + OUT_X + 0.19;
        cyl0(
            &mut b,
            [xr, y - 0.12, z + 0.35],
            [xr, y + 0.12, z + 0.35],
            0.07,
            "rubber_black",
            12,
        );
        b.beam(
            [x0, y, z + 0.35],
            [xr, y, z + 0.35],
            0.03,
            0.03,
            "metal_grey",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    b.obj("tw_gondola", coll, None);
}

// ---------------------------------------------------------------- static parts
pub fn static_parts(coll: &mut Collection) {
    let mut b = Builder::new("tower static");
    let d = 5.1f32;
    let (ix0, iy0, ix1, iy1) = (X0 + PROUD + 0.3, GY + d, GX - d, Y1 - PROUD - 0.3);
    bx(
        &mut b,
        [ix0, iy0, Z_LOBBY],
        [ix1, iy1, ROOF_Z - 0.4],
        "interior_dark",
    );
    bx(
        &mut b,
        [ix0, iy0 + 4.5, 0.0],
        [ix1 - 4.5, iy1, Z_LOBBY],
        "interior_dark",
    );
    let [x0, y0, x1, y1] = ROOF_RECT;
    bx(
        &mut b,
        [x0 - 0.9, y0 - 0.9, ROOF_Z - 0.45],
        [x1 + 0.9, y1 + 0.9, ROOF_Z],
        "roof_membrane_grey",
    );
    bx(
        &mut b,
        [GX - 0.85, GY + 0.2, Z_LOUV0 - 0.2],
        [GX - 0.80, Y1 - PROUD, ROOF_Z - 0.4],
        "interior_dark",
    );
    bx(
        &mut b,
        [X0 + PROUD, GY + 0.80, Z_LOUV0 - 0.2],
        [GX - 0.2, GY + 0.85, ROOF_Z - 0.4],
        "interior_dark",
    );
    bx(
        &mut b,
        [GX - 5.2, GY + 0.3, Z_LEDGE - 0.05],
        [GX + OUT_X - 0.05, Y1 - PROUD, Z_LEDGE + 0.1],
        "interior_dark",
    );
    bx(
        &mut b,
        [X0 + PROUD, GY - OUT_Y + 0.05, Z_LEDGE - 0.05],
        [GX - 0.3, GY + 5.2, Z_LEDGE + 0.1],
        "interior_dark",
    );
    // paredes oeste e norte lisas: concreto com faixas de janela
    for (lo, hi) in [
        (
            [X0 + PROUD, GY, 0.0],
            [X0 + PROUD + 0.3, Y1 - PROUD, Z_LOUV1],
        ),
        (
            [X0 + PROUD, Y1 - PROUD - 0.3, 0.0],
            [GX, Y1 - PROUD, Z_LOUV1],
        ),
    ] {
        bx(&mut b, lo, hi, CON);
    }
    for k in 0..NF {
        let z = Z_LOBBY + k as f32 * H;
        bx(
            &mut b,
            [X0 + PROUD - 0.03, GY + 0.5, z + SILL],
            [X0 + PROUD + 0.02, Y1 - PROUD - 0.5, z + HEAD],
            "tower_spandrel",
        );
        bx(
            &mut b,
            [X0 + PROUD + 0.5, Y1 - PROUD - 0.02, z + SILL],
            [GX - 0.5, Y1 - PROUD + 0.03, z + HEAD],
            "tower_spandrel",
        );
    }
    bxv(
        &mut b,
        [X0 + 0.25, GY, Z_LOUV1],
        [X0 + PROUD + 0.5, Y1 - PROUD, Z_TOP],
        CON,
        0.02,
    );
    bxv(
        &mut b,
        [X0 + PROUD, Y1 - PROUD - 0.5, Z_LOUV1],
        [GX, Y1 - 0.25, Z_TOP],
        CON,
        0.02,
    );
    b.obj("tw_static", coll, None);
}

// ---------------------------------------------------------------- weathering
pub fn drip_mesh(i: usize, kind: &str) -> Mesh {
    let mut b = Builder::new(&format!("tower drip {i}"));
    b.quad_unit(
        [-0.5, 0.0, -1.0],
        [0.5, 0.0, -1.0],
        [0.5, 0.0, 0.0],
        [-0.5, 0.0, 0.0],
        kind,
        None,
    );
    b.mesh(&format!("tw_drip_{i}"))
}

/// Cartões alfa de manchas pendurados 6 mm fora do concreto: sob juntas da saliência, juntas
/// de elevação, blocos de corrimão e extravasores.
pub fn drips(coll: &mut Collection, fins: &[(Mat4, f32)]) {
    let mut r = rng("tower drips");
    let mut mats: Vec<Mat4> = Vec::new();
    let mut which: Vec<usize> = Vec::new();
    let mut card = |frame_: Mat4, u: f32, y: f32, z: f32, wide: f32, tall: f32, kind: usize| {
        mats.push(frame_.mul(Mat4::t(u, y, z)).mul(Mat4::s(wide, 1.0, tall)));
        which.push(kind);
    };
    for &(fr, side) in fins {
        let tall = r.uniform(1.6, 5.5);
        card(fr, 0.0, -0.9075, Z_TOP - 0.02, 0.64, tall, 0);
        for k in 0..(NF + 2) {
            let z = Z_LOBBY + k as f32 * H;
            if r.random() < 0.62 {
                let u = r.uniform(-0.03, 0.03);
                let wide = r.uniform(0.3, 0.62);
                let tall = r.uniform(0.8, 4.6);
                let kind = if r.random() < 0.10 { 1 } else { 0 };
                card(fr, u, -0.9075, z - 0.01, wide, tall, kind);
            }
        }
        for _ in 0..10 {
            let z = r.uniform(20.0, Z_TOP);
            let frame = fr
                .mul(Mat4::t(side * 0.3825, -0.757, z))
                .mul(Mat4::r(side * 90.0, 2));
            let wide = r.uniform(0.09, 0.18);
            let tall = r.uniform(1.2, 5.0);
            let kind = if r.random() < 0.08 { 1 } else { 0 };
            card(frame, 0.0, 0.0, 0.0, wide, tall, kind);
        }
    }
    for (frame_fn, cs, bay) in [(0usize, &CX[..], BX), (1usize, &CY[..], BY)] {
        for &c in cs {
            let base = if frame_fn == 0 {
                east(c, 0.0, 0.0)
            } else {
                south(c, 0.0, 0.0)
            };
            for _ in 0..3 {
                let u = r.uniform(-0.40, 0.40) * bay;
                let wide = r.uniform(0.35, 1.3);
                let tall = r.uniform(0.6, 1.4);
                let kind = if r.random() < 0.15 { 1 } else { 0 };
                card(base, u, -0.675, Z_TOP - 0.13, wide, tall, kind);
            }
            card(base, 0.0, -0.675, Z_TOP - 0.13, 0.5, 1.4, 0);
            for _ in 0..3 {
                let u = r.uniform(-0.38, 0.38) * bay;
                let wide = r.uniform(0.3, 1.4);
                let tall = r.uniform(0.25, 0.52);
                let kind = if r.random() < 0.2 { 1 } else { 0 };
                card(base, u, -0.607, Z_LOUV0 - 0.11, wide, tall, kind);
            }
        }
    }
    let sources = vec![
        Arc::new(drip_mesh(0, "tower_drip")),
        Arc::new(drip_mesh(1, "tower_drip_rust")),
    ];
    let _ = instances("tw_drips", &sources, &mats, coll, Some(&which));
}

// ---------------------------------------------------------------- assembly
/// Variante por [pavimento, baía]: salas acesas vêm em sequências ao longo do andar, nunca
/// o mesmo módulo ao lado de si mesmo.
pub fn office_variants(n_col: usize, n_var: usize, n_lit: usize, r: &mut Rng) -> Vec<Vec<usize>> {
    let mut out = vec![vec![0usize; n_col]; NF];
    for k in 0..NF {
        let lit_floor = r.random() < 0.30;
        for c in 0..n_col {
            let prob = if lit_floor { 0.72 } else { 0.10 };
            let pool: Vec<usize> = if r.random() < prob {
                (0..n_lit).collect()
            } else {
                (n_lit..n_var).collect()
            };
            let prev_c = if c > 0 { Some(out[k][c - 1]) } else { None };
            let prev_k = if k > 0 { Some(out[k - 1][c]) } else { None };
            let opts: Vec<usize> = pool
                .into_iter()
                .filter(|&p| Some(p) != prev_c && Some(p) != prev_k)
                .collect();
            let pick = opts[r.choice(opts.len())];
            out[k][c] = pick;
        }
    }
    out
}

fn bay_meshes(tag: &str, bay: f32, nv: usize, nl: usize) -> Vec<Arc<Mesh>> {
    let mut meshes = Vec::with_capacity(nv + 7);
    for i in 0..nv {
        meshes.push(Arc::new(bay_mesh(tag, i, bay, i < nl, "")));
    }
    for i in 0..7 {
        let corner = if tag == "x" { "guest" } else { "host" };
        meshes.push(Arc::new(bay_mesh(tag, nv + i, bay, i == 0, corner)));
    }
    meshes
}

/// Contrato de `assets::build`. O script original não recebe parâmetros nem seed externos;
/// todos os fluxos internos usam as sementes nominais do Python.
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    let mut coll = collection("tower");
    let mut r = rng("tower build");
    static_parts(&mut coll);
    // offices
    let (nv, nl) = (26usize, 8usize);
    for (tag, bay, frame_is_x, cs) in [("x", BX, true, &CX[..]), ("y", BY, false, &CY[..])] {
        let meshes = bay_meshes(tag, bay, nv, nl);
        let mut grid = office_variants(cs.len(), nv, nl, &mut r);
        for k in 0..NF {
            grid[k][0] = nv + (k * 3 + 2) % 7;
        }
        let out_tag = out(tag);
        let mut mats: Vec<Mat4> = Vec::with_capacity(NF * cs.len());
        for k in 0..NF {
            for &c in cs {
                mats.push(if frame_is_x {
                    east(c, Z_LOBBY + k as f32 * H, out_tag)
                } else {
                    south(c, Z_LOBBY + k as f32 * H, out_tag)
                });
            }
        }
        let which: Vec<usize> = grid.iter().flatten().copied().collect();
        let _ = instances(
            &format!("tw_offices_{tag}"),
            &meshes,
            &mats,
            &mut coll,
            Some(&which),
        );
        let here: Vec<Mat4> = cs
            .iter()
            .map(|&c| {
                if frame_is_x {
                    east(c, 0.0, 0.0)
                } else {
                    south(c, 0.0, 0.0)
                }
            })
            .collect();
        let n = cs.len();
        let ledge_src: Vec<Arc<Mesh>> = (0..4).map(|i| Arc::new(ledge_mesh(tag, i, bay))).collect();
        let _ = instances(
            &format!("tw_ledge_{tag}"),
            &ledge_src,
            &here,
            &mut coll,
            None,
        );
        let louvre_src: Vec<Arc<Mesh>> =
            (0..9).map(|i| Arc::new(louvre_mesh(tag, i, bay))).collect();
        let louvre_which: Vec<usize> = (0..n).map(|k| (k * 4 + 2) % 9).collect();
        let _ = instances(
            &format!("tw_louvre_{tag}"),
            &louvre_src,
            &here,
            &mut coll,
            Some(&louvre_which),
        );
        let fascia_src: Vec<Arc<Mesh>> =
            (0..4).map(|i| Arc::new(fascia_mesh(tag, i, bay))).collect();
        let fascia_which: Vec<usize> = (0..n).map(|k| (k * 3 + 1) % 4).collect();
        let _ = instances(
            &format!("tw_fascia_{tag}"),
            &fascia_src,
            &here,
            &mut coll,
            Some(&fascia_which),
        );
        let rail_src: Vec<Arc<Mesh>> = (0..3).map(|i| Arc::new(rail_mesh(tag, bay, i))).collect();
        let _ = instances(&format!("tw_rail_{tag}"), &rail_src, &here, &mut coll, None);
        let opts = [0usize, 0, 0, 1, 2];
        let mut which: Vec<usize> = (0..n)
            .map(|k| {
                if k == 0 {
                    2
                } else if k == 1 {
                    3
                } else {
                    opts[r.choice(5)]
                }
            })
            .collect();
        which[0] = 4;
        let mut inner_src: Vec<Arc<Mesh>> = (0..4)
            .map(|i| Arc::new(inner_mesh(tag, i, bay, 0)))
            .collect();
        inner_src.push(Arc::new(inner_mesh(
            tag,
            2,
            bay,
            if tag == "x" { -1 } else { 1 },
        )));
        let _ = instances(
            &format!("tw_inner_{tag}"),
            &inner_src,
            &here,
            &mut coll,
            Some(&which),
        );
        let back: Vec<Mat4> = cs
            .iter()
            .map(|&c| {
                if frame_is_x {
                    west(c, 0.0)
                } else {
                    north(c, 0.0)
                }
            })
            .collect();
        let mut rb = rng(format!("tw_inner_back_{tag}"));
        let mut which: Vec<usize> = (0..n).map(|_| rb.integers(0, 3)).collect();
        which[0] = 3;
        let back_tag = format!("{tag}b");
        let mut inner_back: Vec<Arc<Mesh>> = (0..3)
            .map(|i| Arc::new(inner_mesh(&back_tag, i, bay, 0)))
            .collect();
        inner_back.push(Arc::new(inner_mesh(
            &back_tag,
            1,
            bay,
            if tag == "x" { 1 } else { -1 },
        )));
        let _ = instances(
            &format!("tw_inner_back_{tag}"),
            &inner_back,
            &back,
            &mut coll,
            Some(&which),
        );
        let rail_back_src: Vec<Arc<Mesh>> = (0..2)
            .map(|i| Arc::new(rail_mesh(&back_tag, bay, i)))
            .collect();
        let _ = instances(
            &format!("tw_rail_back_{tag}"),
            &rail_back_src,
            &back,
            &mut coll,
            None,
        );
        let grating_src = vec![Arc::new(grating_mesh(tag, bay))];
        let _ = instances(
            &format!("tw_grating_{tag}"),
            &grating_src,
            &here[1..n - 1],
            &mut coll,
            None,
        );
        let lobby_src: Vec<Arc<Mesh>> = (0..3).map(|i| Arc::new(lobby_mesh(tag, i, bay))).collect();
        let lobby_which: Vec<usize> = (0..n).map(|k| (k + 1) % 3).collect();
        let _ = instances(
            &format!("tw_lobby_{tag}"),
            &lobby_src,
            &here,
            &mut coll,
            Some(&lobby_which),
        );
    }
    // aletas, altura cheia nos quatro lados
    let mut seen: Vec<(Mat4, f32)> = Vec::new();
    for y in FIN_Y {
        seen.push((east(y, 0.0, 0.0), -1.0));
    }
    for x in FIN_X {
        seen.push((south(x, 0.0, 0.0), 1.0));
    }
    let mut hidden: Vec<Mat4> = Vec::new();
    for y in FIN_Y {
        hidden.push(west(y, 0.0));
    }
    for x in FIN_X {
        hidden.push(north(x, 0.0));
    }
    let mut lifts: Vec<Mat4> = (0..NF)
        .map(|k| Mat4::t(0.0, 0.0, Z_LOBBY + k as f32 * H))
        .collect();
    let top_h = (Z_TOP - Z_LEDGE) / 2.0;
    for k in 0..2 {
        lifts.push(Mat4::t(0.0, 0.0, Z_LEDGE + k as f32 * top_h).mul(Mat4::s(1.0, 1.0, top_h / H)));
    }
    let mut every: Vec<Mat4> = seen.iter().map(|&(f, _)| f).collect();
    every.extend(hidden.iter().copied());
    let fin_src: Vec<Arc<Mesh>> = (0..9).map(|i| Arc::new(fin_mesh(i))).collect();
    let mut fin_mats: Vec<Mat4> = Vec::with_capacity(every.len() * lifts.len());
    for &f in &every {
        for &z in &lifts {
            fin_mats.push(f.mul(z));
        }
    }
    let _ = instances("tw_fins", &fin_src, &fin_mats, &mut coll, None);
    let col_src: Vec<Arc<Mesh>> = (0..3).map(|i| Arc::new(column_mesh(i))).collect();
    let _ = instances("tw_columns", &col_src, &every, &mut coll, None);
    let block_src: Vec<Arc<Mesh>> = (0..2).map(block_mesh).map(Arc::new).collect();
    let block_which: Vec<usize> = (0..every.len())
        .map(|k| if k % 4 == 1 { 1 } else { 0 })
        .collect();
    let _ = instances(
        "tw_blocks",
        &block_src,
        &every,
        &mut coll,
        Some(&block_which),
    );
    // piers de canto
    let down = [
        Mat4::t(0.0, 0.0, Z_LOBBY - H),
        Mat4::t(0.0, 0.0, 0.0).mul(Mat4::s(1.0, 1.0, (Z_LOBBY - H) / H)),
    ];
    let mut pier_mats: Vec<Mat4> = Vec::with_capacity(lifts.len() + 2);
    for &z in &lifts {
        pier_mats.push(z);
    }
    for &z in &down {
        pier_mats.push(z);
    }
    for (sx, sy, x, y) in [
        (1i32, 1i32, X1, Y0),
        (1, -1, X1, Y1),
        (-1, 1, X0, Y0),
        (-1, -1, X0, Y1),
    ] {
        let pier_src: Vec<Arc<Mesh>> = (0..5).map(|i| Arc::new(pier_mesh(i, sx, sy))).collect();
        let tm = Mat4::t(x, y, 0.0);
        let mats: Vec<Mat4> = pier_mats.iter().map(|&z| tm.mul(z)).collect();
        let _ = instances(
            &format!("tw_pier_{sx}_{sy}"),
            &pier_src,
            &mats,
            &mut coll,
            None,
        );
        let mut b = Builder::new(&format!("tower pier cap {sx} {sy}"));
        let (a, c) = {
            let p = x + sx as f32 * 0.02;
            let q = x - sx as f32 * 1.32;
            if p < q {
                (p, q)
            } else {
                (q, p)
            }
        };
        let (e, f) = {
            let p = y - sy as f32 * 0.02;
            let q = y + sy as f32 * 1.32;
            if p < q {
                (p, q)
            } else {
                (q, p)
            }
        };
        bxv(
            &mut b,
            [a + 0.04, e + 0.04, Z_TOP],
            [c - 0.04, f - 0.04, 126.82],
            "tower_rail",
            0.03,
        );
        bxv(&mut b, [a, e, 126.81], [c, f, 126.86], "tower_rail", 0.014);
        let cx = (a + c) / 2.0;
        let cy = (e + f) / 2.0;
        b.cyl(
            [cx, cy, 126.86],
            [cx, cy, 127.9],
            0.013,
            "tower_metal_light",
            8,
            Some(0.004),
            true,
            None,
            true,
        );
        cyl0(
            &mut b,
            [cx, cy, 126.86],
            [cx, cy, 126.93],
            0.08,
            "tower_metal_light",
            12,
        );
        b.obj(&format!("tw_pier_cap_{sx}_{sy}"), &mut coll, None);
    }
    drips(&mut coll, &seen);
    davit_rail(&mut coll);
    gondola(&mut coll, 110.3);
    coll.to_parts()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;

    fn summary(parts: &[Part]) -> (usize, usize, usize, usize, usize) {
        let verts: usize = parts.iter().map(|p| p.mesh.verts.len()).sum();
        let faces: usize = parts.iter().map(|p| p.mesh.faces.len()).sum();
        let tris: usize = parts.iter().map(|p| p.mesh.ntris()).sum();
        let mats: HashSet<String> = parts
            .iter()
            .flat_map(|p| p.mesh.slots.iter().cloned())
            .collect();
        (parts.len(), verts, faces, tris, mats.len())
    }

    #[test]
    fn dimensoes_constantes_batem_com_o_python() {
        assert!((Z_LEDGE - 115.94).abs() < 1e-4);
        assert!((GX - (-50.4)).abs() < 1e-4);
        assert!((GY - (-131.1)).abs() < 1e-4);
        assert!((ROOF_RECT[0] - (-98.05)).abs() < 1e-4);
        assert!((ROOF_RECT[2] - (-51.45)).abs() < 1e-4);
        assert!((ROOF_RECT[3] - (-21.85)).abs() < 1e-4);
        assert!((CX[0] - (-128.225)).abs() < 1e-4);
        assert!((CY[0] - (-53.625)).abs() < 1e-4);
        assert_eq!(FIN_Y.len(), 17);
        assert_eq!(FIN_X.len(), 6);
        assert_eq!(FIN_PROFILE.len(), 18);
        assert_eq!(PIER_PROFILE.len(), 20);
        // frames das faces
        let me = east(-100.0, 0.0, 0.0);
        assert!(close3(me.point([0.0, 0.0, 0.0]), [GX, -100.0, 0.0]));
        let ms = south(-60.0, 0.0, 0.0);
        assert!(close3(ms.point([0.0, 0.0, 0.0]), [-60.0, GY, 0.0]));
        let mw = west(-100.0, 0.0);
        assert!(close3(mw.point([0.0, 0.0, 0.0]), [X0 + PROUD, -100.0, 0.0]));
        let mn = north(-60.0, 0.0);
        assert!(close3(mn.point([0.0, 0.0, 0.0]), [-60.0, Y1 - PROUD, 0.0]));
    }

    fn close3(a: V3, b: V3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4)
    }

    #[test]
    fn pecas_unitarias_tem_materiais_e_contagens_plausiveis() {
        let f = fin_mesh(0);
        assert!(f.ntris() > 500, "fin: {}", f.ntris());
        for s in &f.slots {
            assert!(crate::material::has(s), "material {s} fora do registry");
        }
        assert!(f.slots.iter().any(|s| s == "tower_concrete"));
        assert!(f.slots.iter().any(|s| s == "tower_concrete_flank"));
        let b = bay_mesh("x", 0, BX, true, "");
        assert!(b.ntris() > 1000);
        assert!(b.slots.iter().any(|s| s == "tower_glass"));
        assert!(b.slots.iter().any(|s| s == "tower_room_lit"));
        let g = bay_mesh("x", 26, BX, false, "guest");
        assert!(!g.slots.iter().any(|s| s == "tower_room_lit"));
        let p = pier_mesh(0, 1, -1);
        assert!(p.ntris() > 100);
        let c = column_mesh(0);
        assert!(c.ntris() > 500);
        let l = lobby_mesh("x", 1, BX);
        assert!(l.ntris() > 200);
    }

    #[test]
    fn malhas_unitarias_batem_com_contagens_do_python() {
        // Estatísticas (vértices, faces, triângulos) extraídas do Python/Blender offline
        // para peças sem ramos aleatórios de contagem.
        let checks: Vec<(&str, Mesh, usize, usize, usize, &[&str])> = vec![
            (
                "fin0",
                fin_mesh(0),
                2496,
                1148,
                2336,
                &[
                    "tower_concrete",
                    "tower_concrete_flank",
                    "tower_metal_dark",
                    "tower_concrete_pale",
                ],
            ),
            (
                "fin1",
                fin_mesh(1),
                2448,
                1122,
                2292,
                &["tower_concrete", "tower_concrete_flank", "tower_metal_dark"],
            ),
            (
                "pier_1_1",
                pier_mesh(0, 1, 1),
                2720,
                1340,
                2680,
                &["tower_concrete", "tower_concrete_flank"],
            ),
            (
                "pier_1_-1",
                pier_mesh(0, 1, -1),
                2720,
                1340,
                2680,
                &["tower_concrete", "tower_concrete_flank"],
            ),
            (
                "column0",
                column_mesh(0),
                1596,
                782,
                1556,
                &["tower_concrete", "tower_concrete_flank", "tower_granite"],
            ),
            (
                "block0",
                block_mesh(0),
                240,
                84,
                168,
                &["tower_rail", "tower_metal_light"],
            ),
            (
                "block1",
                block_mesh(1),
                612,
                188,
                404,
                &["tower_rail", "tower_metal_light"],
            ),
            (
                "drip0",
                drip_mesh(0, "tower_drip"),
                4,
                1,
                2,
                &["tower_drip"],
            ),
            (
                "drip1",
                drip_mesh(1, "tower_drip_rust"),
                4,
                1,
                2,
                &["tower_drip_rust"],
            ),
            (
                "louvre_x0",
                louvre_mesh("x", 0, BX),
                1016,
                722,
                1412,
                &["tower_louvre", "tower_metal_dark"],
            ),
            (
                "louvre_x1",
                louvre_mesh("x", 1, BX),
                1872,
                1182,
                2244,
                &["tower_louvre", "tower_metal_dark", "tower_metal_light"],
            ),
            (
                "fascia_x0",
                fascia_mesh("x", 0, BX),
                232,
                134,
                236,
                &[
                    "tower_concrete",
                    "tower_concrete_pale",
                    "tower_metal_dark",
                    "tower_metal_light",
                    "tower_metal",
                ],
            ),
            (
                "ledge_x0",
                ledge_mesh("x", 0, BX),
                1320,
                442,
                916,
                &[
                    "tower_concrete_pale",
                    "tower_spandrel",
                    "tower_metal_dark",
                    "tower_metal",
                    "tower_metal_light",
                ],
            ),
            (
                "inner_x0",
                inner_mesh("x", 0, BX, 0),
                760,
                320,
                608,
                &[
                    "tower_concrete",
                    "tower_metal_dark",
                    "tower_metal_light",
                    "tower_panel",
                ],
            ),
            (
                "inner_x2cut",
                inner_mesh("x", 2, BX, -1),
                352,
                149,
                290,
                &[
                    "tower_metal_dark",
                    "tower_concrete",
                    "tower_metal_light",
                    "tower_panel",
                ],
            ),
            (
                "grating_x",
                grating_mesh("x", BX),
                920,
                640,
                1240,
                &["metal_galv_dirty", "rubber_black"],
            ),
            (
                "lobby_x0",
                lobby_mesh("x", 0, BX),
                1720,
                600,
                1244,
                &[
                    "tower_concrete_pale",
                    "tower_metal_dark",
                    "tower_lobby_lamp",
                    "tower_metal_light",
                    "tower_concrete",
                    "tower_granite",
                    "tower_metal",
                    "tower_glass",
                    "tower_room_lit",
                ],
            ),
        ];
        for (name, m, v, f, t, slots) in checks {
            assert_eq!(m.verts.len(), v, "{name}: vértices");
            assert_eq!(m.faces.len(), f, "{name}: faces");
            assert_eq!(m.ntris(), t, "{name}: triângulos");
            assert_eq!(
                m.slots,
                slots.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                "{name}: slots"
            );
        }
    }

    #[test]
    fn build_completo_deterministico_e_estatisticas_do_python() {
        let a = build(&json!({}), 0);
        let b = build(&json!({}), 0);
        let sa = summary(&a);
        let sb = summary(&b);
        assert_eq!(sa, sb, "estatísticas devem ser idênticas");
        // Referência Python (Blender/numpy, seed nominal): 2510 objetos expandidos
        // (1 estático + 324+126 offices + ... + 920 fins + 400 piers + 2 de manutenção +
        // 732 cartões de manchas `tw_drips_*`). O número de cartões depende das condições
        // aleatórias de `drips` (mesma distribuição, stream diferente); todo o resto é
        // determinístico: 1778 cópias/corpos.
        let drips = a.iter().filter(|p| p.name.starts_with("tw_drips_")).count();
        assert!(
            (550..=900).contains(&drips),
            "cartões de manchas {drips} (referência Python: 732)"
        );
        assert_eq!(
            sa.0 - drips,
            1778,
            "partes determinísticas (referência Python: 2510 - 732 drips = 1778)"
        );
        assert!(
            (2300..=2800).contains(&sa.0),
            "partes {} fora da faixa de referência (~2510)",
            sa.0
        );
        assert_eq!(sa.4, 28, "materiais usados (referência Python: 28)");
        // Referência Python: 3.920.782 vértices, 1.829.554 faces, 3.613.716 triângulos.
        // Ramificações aleatórias de detalhe (folhas abertas, persianas, mobiliário) mudam
        // a contagem fina porque o RNG do crate não é o PCG64 do numpy; a fidelidade
        // estrutural mantém os totais na mesma ordem de grandeza.
        assert!(
            sa.1 > 3_300_000 && sa.1 < 4_600_000,
            "vértices {} fora da faixa de referência (~3.92M)",
            sa.1
        );
        assert!(
            sa.2 > 1_500_000 && sa.2 < 2_200_000,
            "faces {} fora da faixa de referência (~1.83M)",
            sa.2
        );
        assert!(
            sa.3 > 3_000_000 && sa.3 < 4_300_000,
            "triângulos {} fora da faixa de referência (~3.61M)",
            sa.3
        );
        // bounds da referência Python: [-100.3, -132.3, -0.02] .. [-48.61, -19.6, 127.9]
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in &a {
            assert!(!p.mesh.faces.is_empty(), "parte vazia: {}", p.name);
            assert!(!p.mesh.verts.is_empty(), "parte sem vértices: {}", p.name);
            for s in &p.mesh.slots {
                assert!(
                    crate::material::has(s),
                    "{}: material {s} fora do registry",
                    p.name
                );
            }
            let (p0, p1) = p.mesh.bounds();
            for i in 0..3 {
                lo[i] = lo[i].min(p0[i]);
                hi[i] = hi[i].max(p1[i]);
            }
        }
        assert!(lo[0] <= -100.29 && lo[0] >= -100.32, "lo.x {}", lo[0]);
        assert!(lo[1] <= -132.29 && lo[1] >= -132.32, "lo.y {}", lo[1]);
        assert!(lo[2] <= -0.015 && lo[2] >= -0.025, "lo.z {}", lo[2]);
        assert!(hi[0] >= -48.62 && hi[0] <= -48.59, "hi.x {}", hi[0]);
        assert!(hi[1] >= -19.61 && hi[1] <= -19.58, "hi.y {}", hi[1]);
        assert!(hi[2] >= 127.89 && hi[2] <= 127.92, "hi.z {}", hi[2]);
        // determinismo vértice a vértice
        for (pa, pb) in a.iter().zip(b.iter()) {
            assert_eq!(pa.name, pb.name);
            assert_eq!(pa.mesh.verts.len(), pb.mesh.verts.len());
            assert_eq!(pa.mesh.ntris(), pb.mesh.ntris());
            assert_eq!(pa.mesh.slots, pb.mesh.slots);
            assert_eq!(pa.mesh.verts, pb.mesh.verts);
        }
        // grupos esperados de instâncias
        let names: Vec<&str> = a.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains(&"tw_static"));
        assert!(names.iter().filter(|n| n.starts_with("tw_fins_")).count() == 46 * 20);
        assert!(
            names
                .iter()
                .filter(|n| n.starts_with("tw_offices_x_"))
                .count()
                == 18 * 18
        );
        assert!(
            names
                .iter()
                .filter(|n| n.starts_with("tw_offices_y_"))
                .count()
                == 18 * 7
        );
        assert!(names.contains(&"tw_davit"));
        assert!(names.contains(&"tw_gondola"));
        let mats: HashSet<String> = a
            .iter()
            .flat_map(|p| p.mesh.slots.iter().cloned())
            .collect();
        for need in [
            "tower_concrete",
            "tower_concrete_pale",
            "tower_concrete_flank",
            "tower_glass",
            "tower_spandrel",
            "tower_metal",
            "tower_metal_light",
            "tower_metal_dark",
            "tower_blind",
            "tower_room",
            "tower_room_lit",
            "tower_lamp",
            "tower_lobby_lamp",
            "tower_louvre",
            "tower_panel",
            "tower_rail",
            "tower_chrome",
            "tower_granite",
            "tower_leaf",
            "tower_drip",
            "tower_drip_rust",
            "metal_galv_dirty",
            "roof_membrane_grey",
            "interior_dark",
        ] {
            assert!(mats.contains(need), "material esperado ausente: {need}");
        }
    }
}
