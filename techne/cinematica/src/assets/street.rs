//! Port fiel de `source/assets/street.py`: solo, asfalto, calçadas, faixas, praça, quiosque,
//! barracas e todo o mobiliário de rua (`PROPS`, `furniture`/`furnish`, `ground_z`, layout).
//!
//! API pública extra para outros módulos (pessoas, harbour, village):
//! - [`ground_z`] — altura de caminhada no plano (rua 0, calçada .15, praça .15–.60);
//! - [`PROPS`] / [`prop_mesh`] / [`prop`] — malhas de mobiliário em cache (base no centro, frente +Y);
//! - [`furniture`] — pares `(kind, Mat4)` de todas as instâncias de mobiliário do script;
//! - [`furnish`] — materializa o mobiliário numa `Collection` (instâncias via `mesh::instances`);
//! - [`TREEPITS`], [`GRATES`], [`CELLAR`], [`COVERS`], [`RAMPS`], [`PED_POTS`], [`PED`],
//!   [`plaza_polygons`], [`walk_polygons`], [`bed_polygon`] — dados do plano;

#[path = "street_geom.rs"]
mod geom;
#[path = "street_ground.rs"]
mod ground;
#[path = "street_props.rs"]
mod props;

use crate::math::{rng, Mat4, V3};
use crate::mesh::{collection, instances, place, Builder, Collection, Mesh, Part};
use geom::{ccw, rect, rounded, Flat};
use serde_json::Value;
use std::sync::{Arc, OnceLock};

pub use geom::P2;
pub use geom::{arange, linspace};
pub use props::PROPS;

pub const WALK: f32 = 0.15;
pub const UPPER: f32 = 0.45;
pub const PATIO: f32 = 0.60;
pub const E: f32 = 1e-9;

/// (x, y do centro na linha da guia, rumo da descida para a rua, largura) — só largura > 0.
pub const RAMPS: [(f32, f32, f32, f32); 14] = [
    (-11.9, -19.4, 0.0, 3.2),
    (-17.6, -10.6, 90.0, 3.0),
    (-17.6, -0.6, -90.0, 3.0),
    (-12.0, 7.4, 0.0, 3.0),
    (10.3, -19.4, 180.0, 3.0),
    (10.0, 7.4, 180.0, 3.0),
    (-12.0, 44.0, 0.0, 2.6),
    (10.0, 44.0, 180.0, 2.6),
    (-12.0, 66.2, 0.0, 3.0),
    (-18.6, 72.0, 90.0, 2.6),
    (10.0, 66.2, 180.0, 3.0),
    (-18.6, 98.0, -90.0, 2.6),
    (-12.6, 105.0, 0.0, 2.4),
    (8.0, 105.0, 180.0, 2.4),
];

pub const TREEPITS: [(f32, f32); 21] = [
    (-13.8, -24.0),
    (-12.75, -18.8),
    (-15.9, -66.6),
    (-35.6, 1.1),
    (-27.5, -84.0),
    (-13.4, 110.0),
    (-13.4, 124.0),
    (-13.4, 137.5),
    (-13.4, 152.0),
    (-13.4, 168.0),
    (-13.4, 185.0),
    (-13.4, 200.0),
    (9.65, 108.0),
    (9.65, 143.0),
    (9.65, 158.0),
    (9.65, 174.0),
    (9.65, 192.0),
    (-46.5, 100.6),
    (-60.0, 100.6),
    (-32.0, 100.6),
    (-74.0, 100.6),
];

pub const GRATES: [(f32, f32, f32, usize); 13] = [
    (-20.6, -40.0, 1.5, 4),
    (-20.6, -70.0, 1.5, 5),
    (11.9, -33.0, 1.5, 3),
    (11.7, -56.0, 1.5, 4),
    (-15.4, 26.0, 1.5, 5),
    (-15.6, 51.0, 1.5, 4),
    (12.2, 24.0, 1.5, 4),
    (12.2, 52.0, 1.5, 4),
    (-16.0, 116.0, 1.5, 4),
    (-16.0, 160.0, 1.5, 4),
    (11.0, 150.0, 1.5, 4),
    (-58.7, 26.0, 1.5, 5),
    (-58.7, 56.0, 1.5, 4),
];

pub const CELLAR: [(f32, f32); 12] = [
    (-17.4, 13.2),
    (-17.4, 33.0),
    (-17.5, 59.0),
    (13.4, 14.0),
    (13.4, 37.0),
    (13.3, 63.0),
    (13.5, -24.0),
    (-17.8, 130.0),
    (-17.8, 146.0),
    (-64.4, 36.0),
    (-64.4, 61.0),
    (-58.2, 43.0),
];

pub const COVERS: [(f32, f32); 21] = [
    (-18.5, -20.6),
    (-19.4, -33.2),
    (-17.2, -56.2),
    (-22.1, -63.0),
    (12.6, -47.4),
    (11.6, -71.0),
    (-14.2, 18.3),
    (-14.3, 40.0),
    (11.6, 9.4),
    (11.7, 31.0),
    (-23.4, 1.4),
    (-41.8, 1.9),
    (-29.6, -12.6),
    (-45.5, -12.2),
    (-14.8, 106.0),
    (-62.9, 18.6),
    (-59.6, 33.4),
    (-62.7, 47.2),
    (-59.9, 66.2),
    (19.5, 3.2),
    (-70.4, 103.6),
];

pub const PED_POTS: [f32; 7] = [9.6, 15.4, 21.2, 38.4, 46.0, 52.2, 59.4];

/// `PED = rect(-65.6, 3.8, -57.0, 72)`.
pub fn ped_rect() -> Vec<P2> {
    rect(-65.6, 3.8, -57.0, 72.0)
}

/// `FINE2` — três recortes de piso fino.
pub fn fine2_rects() -> Vec<Vec<P2>> {
    vec![
        rect(15.0, -0.7, 47.0, 7.0),
        rect(-100.0, 98.0, -60.0, 106.0),
        rect(-66.0, -0.7, -58.0, 3.8),
    ]
}

pub struct Plan {
    pub walks: Vec<Vec<P2>>,
    pub z_up: Vec<P2>,
    pub z_upn: Vec<P2>,
    pub z_ramp: Vec<P2>,
    pub z_patio: Vec<P2>,
    pub z_low: Vec<P2>,
    pub z_low2: Vec<P2>,
    pub z_stair: Vec<P2>,
    pub z_g1: Vec<P2>,
    pub z_g2: Vec<P2>,
    pub plaza: Vec<Vec<P2>>,
    pub bed: Vec<P2>,
    pub ped: Vec<P2>,
    pub fine_walk: Vec<Vec<P2>>,
    pub fine2: Vec<Vec<P2>>,
}

pub(crate) fn plan() -> &'static Plan {
    static P: OnceLock<Plan> = OnceLock::new();
    P.get_or_init(|| {
        let swa = ccw(&[
            (-120.0, -140.0),
            (-14.4, -140.0),
            (-14.4, -28.6),
            (-120.0, -28.6),
        ]);
        let mut swb: Vec<P2> = vec![(-120.0, -28.6), (-14.4, -28.6), (-11.9, -26.0)];
        let rr = rounded(
            &[(-11.9, -26.0), (-11.9, -10.6), (-120.0, -10.6)],
            &[0.0, 4.6, 0.0],
            10,
        );
        swb.extend_from_slice(&rr[1..]);
        let swb = ccw(&swb);
        let nw = ccw(&rounded(
            &rect(-120.0, -0.6, -12.0, 72.0),
            &[0.0, 6.5, 5.5, 0.0],
            10,
        ));
        let nww = ccw(&rounded(
            &rect(-120.0, 98.0, -12.6, 230.0),
            &[0.0, 6.0, 0.0, 0.0],
            10,
        ));
        let se = ccw(&rounded(
            &rect(10.3, -140.0, 60.0, -10.6),
            &[0.0, 0.0, 0.0, 4.2],
            10,
        ));
        let ne = ccw(&rounded(
            &rect(10.0, -0.6, 60.0, 72.0),
            &[4.5, 0.0, 0.0, 4.5],
            10,
        ));
        let nee = ccw(&rounded(
            &rect(8.0, 98.0, 60.0, 230.0),
            &[4.5, 0.0, 0.0, 0.0],
            10,
        ));
        let z_up = ccw(&[
            (-58.0, -51.6),
            (-31.4, -51.6),
            (-24.6, -47.4),
            (-24.6, -19.2),
            (-58.0, -19.2),
        ]);
        let z_upn = ccw(&[
            (-58.0, -19.2),
            (-41.1, -19.2),
            (-38.4, -15.6),
            (-58.0, -15.6),
        ]);
        let z_ramp = ccw(&[
            (-41.1, -19.2),
            (-32.9, -19.2),
            (-29.9, -14.6),
            (-37.6, -14.6),
        ]);
        let z_patio = ccw(&[
            (-35.6, -26.2),
            (-32.0, -21.9),
            (-32.0, -50.4),
            (-35.6, -46.2),
        ]);
        let z_low = ccw(&[
            (-58.0, -52.3),
            (-31.0, -52.3),
            (-34.1, -61.6),
            (-33.1, -74.6),
            (-58.0, -74.6),
        ]);
        let z_low2 = ccw(&rect(-58.0, -112.0, -42.0, -74.6));
        let z_stair = ccw(&[
            (-31.0, -52.6),
            (-24.3, -48.4),
            (-24.0, -55.6),
            (-34.1, -61.6),
        ]);
        let z_g1 = ccw(&[
            (-34.1, -61.6),
            (-24.0, -55.6),
            (-24.0, -64.1),
            (-33.0, -69.4),
        ]);
        let z_g2 = ccw(&[
            (-33.0, -69.4),
            (-24.0, -64.1),
            (-24.0, -74.6),
            (-33.0, -74.6),
        ]);
        let plaza = vec![
            z_up.clone(),
            z_upn.clone(),
            z_ramp.clone(),
            z_low.clone(),
            z_low2.clone(),
            z_stair.clone(),
            z_g1.clone(),
            z_g2.clone(),
            ccw(&[
                (-31.4, -51.6),
                (-24.6, -47.4),
                (-24.3, -48.4),
                (-31.0, -52.6),
            ]),
            ccw(&rect(-58.0, -52.3, -31.0, -51.6)),
            ccw(&rect(-29.95, -19.2, -24.6, -15.9)),
            ccw(&[(-32.9, -19.2), (-29.95, -19.2), (-29.95, -14.7)]),
        ];
        let bed = ccw(&[
            (-35.9, -27.0),
            (-33.0, -20.6),
            (-30.4, -17.0),
            (-24.8, -17.0),
            (-24.8, -47.9),
            (-31.1, -51.4),
        ]);
        let fine_walk = vec![
            rect(-58.0, -90.0, -11.0, -10.4),
            rect(-58.0, -0.7, -11.9, 3.8),
            rect(-25.0, 3.8, -11.9, 72.0),
            rect(-58.0, 66.0, -25.0, 72.0),
            rect(-60.0, 98.0, -12.5, 106.0),
            rect(-36.0, 106.0, -12.5, 210.0),
            rect(10.0, -90.0, 18.2, -10.5),
            rect(9.9, -0.7, 15.0, 72.0),
            rect(8.0, 98.0, 18.0, 210.0),
        ];
        Plan {
            walks: vec![swa, swb, nw, nww, se, ne, nee],
            z_up,
            z_upn,
            z_ramp,
            z_patio,
            z_low,
            z_low2,
            z_stair,
            z_g1,
            z_g2,
            plaza,
            bed,
            ped: ped_rect(),
            fine_walk,
            fine2: fine2_rects(),
        }
    })
}

// ================================================================= ground_z & elenco
#[inline]
pub(crate) fn ramp_z(x: f32, y: f32) -> f32 {
    let _ = x;
    WALK + (UPPER - WALK) * ((-14.6 - y) / 4.6).clamp(0.0, 1.0)
}

/// `ground_z(x, y)` do script: rua 0, calçada .15, rampa .15→.45, praça .45–.60.
pub fn ground_z(x: f32, y: f32) -> f32 {
    let p = plan();
    if geom::in_poly(&p.z_patio, x, y) {
        return PATIO;
    }
    if geom::in_poly(&p.z_up, x, y) || geom::in_poly(&p.z_upn, x, y) {
        return UPPER;
    }
    if geom::in_poly(&p.z_ramp, x, y) {
        return ramp_z(x, y);
    }
    if p.walks.iter().any(|w| geom::in_poly(w, x, y)) {
        WALK
    } else {
        0.0
    }
}

pub fn walk_polygons() -> Vec<Vec<P2>> {
    plan().walks.clone()
}

pub fn plaza_polygons() -> Vec<Vec<P2>> {
    plan().plaza.clone()
}

pub fn bed_polygon() -> Vec<P2> {
    plan().bed.clone()
}

/// `prop(kind)` do script (cópia da malha em cache; `None` se o kind não existe).
pub fn prop(kind: &str) -> Option<Mesh> {
    props::prop_mesh(kind).map(|m| (*m).clone())
}

/// Malha compartilhada em cache de um prop (base no centro, frente +Y).
pub fn prop_mesh(kind: &str) -> Option<Arc<Mesh>> {
    props::prop_mesh(kind)
}

pub fn prop_names() -> &'static [&'static str] {
    PROPS
}

// ================================================================= furniture / _furnish
fn push_mat(s: &mut Vec<(String, Vec<Mat4>)>, kind: &str, m: Mat4) {
    if let Some((_, v)) = s.iter_mut().find(|(k, _)| k == kind) {
        v.push(m);
    } else {
        s.push((kind.to_string(), vec![m]));
    }
}

#[allow(clippy::too_many_arguments)]
fn put(
    s: &mut Vec<(String, Vec<Mat4>)>,
    kind: &str,
    x: f32,
    y: f32,
    yaw: f32,
    z: Option<f32>,
    scale: f32,
) {
    let zz = z.unwrap_or_else(|| ground_z(x, y));
    let m = Mat4::t(x, y, zz)
        .mul(Mat4::r(yaw, 2))
        .mul(Mat4::s(scale, scale, scale));
    push_mat(s, kind, m);
}

/// Todas as colocações de mobiliário de `_furnish` na ordem do script: `(kind, matriz)`.
/// Determinístico (stream `rng('furnish')`).
pub fn furniture() -> Vec<(String, Mat4)> {
    let mut r = rng("furnish");
    let mut s: Vec<(String, Vec<Mat4>)> = Vec::new();
    let p = |s: &mut Vec<(String, Vec<Mat4>)>,
             kind: &str,
             x: f32,
             y: f32,
             yaw: f32,
             z: Option<f32>,
             sc: f32| { put(s, kind, x, y, yaw, z, sc) };
    // cobra lamps and signals
    for y in [-60.0f32, -88.0] {
        p(&mut s, "lamp", -14.9, y, 0.0, None, 1.0);
    }
    p(&mut s, "lamp", -14.9, -38.6, 0.0, None, 1.0);
    for y in [-27.0f32, -52.0, -78.0] {
        p(&mut s, "lamp", 10.75, y, 180.0, None, 1.0);
    }
    for y in [22.0f32, 50.0] {
        p(&mut s, "lamp", -12.5, y, 0.0, None, 1.0);
        p(&mut s, "lamp", 10.5, y + 10.0, 180.0, None, 1.0);
    }
    for y in [116.0f32, 144.0, 173.0, 198.0] {
        p(&mut s, "lamp", -13.1, y, 0.0, None, 1.0);
        p(&mut s, "lamp", 8.5, y + 8.0, 180.0, None, 1.0);
    }
    for x in [-27.2f32, -50.0] {
        p(&mut s, "lamp", x, -11.15, 90.0, None, 1.0);
    }
    for x in [-30.0f32, -52.0] {
        p(&mut s, "lamp", x, -0.05, -90.0, None, 1.0);
        p(&mut s, "lamp", x, 98.6, -90.0, None, 1.0);
        p(&mut s, "lamp", x + 8.0, 71.4, 90.0, None, 1.0);
    }
    for (x, y, a) in [
        (-12.55f32, -14.0f32, 0.0f32),
        (10.9, -13.2, 180.0),
        (-13.2, 2.6, -90.0),
        (10.7, 4.1, 180.0),
        (-12.6, 65.2, 0.0),
        (10.6, 65.4, 180.0),
        (-13.4, 100.6, -90.0),
        (8.6, 103.4, 180.0),
    ] {
        p(&mut s, "signal", x, y, a, None, 1.0);
    }
    for (x, y, a) in [
        (-20.5f32, -11.1f32, 0.0f32),
        (-20.5, -0.1, 180.0),
        (-12.5, 41.0, 0.0),
        (10.5, 41.0, 90.0),
        (-21.0, 98.5, 180.0),
        (-21.0, 71.4, 0.0),
    ] {
        p(&mut s, "ped", x, y, a, None, 1.0);
    }
    // plaza edge and west sidewalk, read off the plan
    p(&mut s, "booth", -23.2, -13.2, 0.0, None, 1.0);
    p(&mut s, "bigbelly", -20.9, -12.4, 0.0, None, 1.0);
    p(&mut s, "pillar", -17.0, -13.3, 90.0, None, 1.0);
    p(&mut s, "pillar", -31.8, -12.6, 90.0, None, 0.85);
    p(&mut s, "linkkiosk", -42.6, -12.4, 90.0, None, 1.0);
    p(&mut s, "bikerack", -36.6, -12.6, 0.0, None, 0.95);
    p(&mut s, "mailbox", -40.4, -11.6, 0.0, None, 1.0);
    p(&mut s, "bin", -33.4, -11.6, 0.0, None, 1.0);
    p(&mut s, "newsstand", -14.75, -27.7 - 0.6, 0.0, None, 0.96);
    p(&mut s, "foodcart", -15.4, -34.9, 0.0, None, 1.0);
    p(&mut s, "vendor", -15.9, -43.4, 0.0, None, 1.0);
    p(&mut s, "vendor", -15.8, -49.3, 0.0, None, 1.0);
    p(&mut s, "foodcart", 12.1, -67.4, 180.0, None, 1.0);
    p(&mut s, "shelter", -15.7, -56.4, 0.0, None, 1.0);
    p(&mut s, "foodcart", -14.2, 11.8, 0.0, None, 1.0);
    p(&mut s, "foodcart", 12.6, -86.0, 0.0, None, 1.0);
    p(&mut s, "foodcart", -14.5, 34.0, 180.0, None, 1.0);
    p(&mut s, "vendor", 11.6, -38.2, 180.0, None, 0.9);
    p(&mut s, "vendor", -15.6, 113.5, 0.0, None, 1.0);
    p(&mut s, "foodcart", 10.3, 121.0, 180.0, None, 1.0);
    p(&mut s, "shelter", -14.3, 46.4, 0.0, None, 1.0);
    p(&mut s, "newsstand", 11.9, 47.2, 180.0, None, 0.82);
    p(&mut s, "newsstand", -16.6, 140.0, 0.0, None, 0.9);
    for (x, y) in [
        (-47.0f32, -13.0f32),
        (-19.2, -37.2),
        (-15.6, -71.8),
        (11.4, -21.5),
        (11.4, -44.6),
        (11.4, -62.0),
        (-13.4, 15.2),
        (-13.3, 31.0),
        (-13.4, 62.4),
        (11.1, 14.0),
        (11.1, 39.0),
        (11.0, 59.0),
        (-14.3, 107.0),
        (-14.0, 130.0),
        (9.2, 112.0),
        (9.2, 139.0),
        (9.2, 166.0),
        (-48.7, -28.4),
        (-37.0, -46.4),
        (-34.6, -73.0),
    ] {
        let yaw = r.uniform(0.0, 360.0);
        p(&mut s, "bin", x, y, yaw, None, 1.0);
    }
    for (x, y, a) in [
        (-15.5f32, -79.0f32, -90.0f32),
        (11.3, -30.6, 90.0),
        (-13.2, 27.4, -90.0),
        (11.0, 20.3, 90.0),
        (-28.0, -11.7, 180.0),
        (-14.1, 149.0, -90.0),
    ] {
        p(&mut s, "newsbox", x, y, a, None, 1.0);
    }
    for (x, y) in [
        (-15.1f32, -64.0f32),
        (10.9, -34.6),
        (-12.7, 39.0),
        (10.6, 12.4),
        (-55.0, 0.0),
        (-13.4, 120.0),
        (8.6, 133.0),
    ] {
        let yaw = r.uniform(0.0, 360.0);
        p(&mut s, "hydrant", x, y, yaw, None, 1.0);
    }
    for (x, y, a) in [
        (-18.8f32, 2.9f32, 0.0f32),
        (11.0, -58.5, 90.0),
        (-13.1, 56.0, -90.0),
        (-14.0, 157.0, -90.0),
    ] {
        p(&mut s, "mailbox", x, y, a, None, 1.0);
    }
    for (x, y, a) in [
        (-21.2f32, 1.0f32, 90.0f32),
        (-45.8, 1.3, 0.0),
        (11.0, -24.6, 0.0),
        (-13.1, 18.6, 0.0),
        (11.0, 56.0, 0.0),
        (-13.4, 134.0, 0.0),
        (-15.4, -82.0, 0.0),
    ] {
        p(&mut s, "linkkiosk", x, y, a, None, 1.0);
    }
    p(&mut s, "bikerack", 11.4, -47.8, 90.0, None, 0.9);
    p(&mut s, "bikerack", -16.4, 8.4, 0.0, None, 0.8);
    p(&mut s, "bikerack", -40.0, 2.4, 0.0, None, 1.0);
    p(&mut s, "busdock", -13.0, 163.0, 0.0, None, 1.0);
    for (x, y) in [
        (-23.4f32, -58.0f32),
        (-23.4, -59.9),
        (-23.4, -61.8),
        (-23.4, -63.7),
        (-23.4, -65.6),
        (-23.4, -67.5),
        (-23.4, -69.4),
        (-23.4, -71.3),
        (7.55, 14.0),
        (7.55, 16.6),
        (7.55, 19.2),
        (7.55, 21.8),
        (7.55, 24.4),
        (7.55, 27.0),
        (7.55, 29.6),
        (7.55, 32.2),
        (7.55, 34.8),
        (7.55, 37.4),
        (7.55, 48.4),
        (7.55, 51.0),
        (7.55, 53.6),
        (7.55, 56.2),
        (7.55, 58.8),
        (7.55, 61.4),
        (7.55, 64.0),
        (-22.6, -11.0),
        (-21.1, -11.0),
        (-19.6, -11.0),
        (-18.1, -11.0),
        (-35.0, -14.3),
        (-36.5, -14.3),
        (-38.0, -14.3),
    ] {
        p(&mut s, "bollard", x, y, 0.0, None, 1.0);
    }
    for y in [-73.4f32, -54.2, -46.9] {
        p(&mut s, "post", -14.75, y, 0.0, None, 1.0);
    }
    for (x, y, a) in [
        (10.65f32, -47.0f32, 180.0f32),
        (10.65, -72.0, 180.0),
        (10.35, 28.0, 180.0),
        (10.35, 53.0, 180.0),
        (-12.4, 24.6, 0.0),
        (-12.4, 59.6, 0.0),
        (-36.0, -11.0, 90.0),
        (-33.0, -0.1, -90.0),
        (-56.0, -0.1, -90.0),
        (-13.0, 141.0, 0.0),
        (8.4, 125.0, 180.0),
        (8.4, 151.0, 180.0),
    ] {
        p(&mut s, "post", x, y, a, None, 1.0);
    }
    p(&mut s, "stop", -14.75, -59.2, 90.0, None, 1.0);
    p(&mut s, "stop", -12.4, 43.0 + 6.2, 90.0, None, 1.0);
    // plaza
    for (x, y) in [(-37.4f32, -47.5f32), (-37.8, -59.3), (-38.1, -69.4)] {
        let yaw = r.uniform(-6.0, 6.0);
        p(&mut s, "mast", x, y, yaw, None, 1.0);
    }
    let tb = [
        (-44.0f32, -48.6f32),
        (-41.6, -46.8),
        (-39.6, -49.2),
        (-46.9, -49.3),
        (-42.2, -55.6),
        (-46.1, -57.2),
        (-44.6, -61.8),
        (-39.9, -63.4),
        (-47.4, -66.4),
        (-43.6, -68.5),
        (-36.2, -56.5),
        (-35.6, -66.2),
    ];
    for (i, &(x, y)) in tb.iter().enumerate() {
        let kind = ["cafe_green", "cafe_red", "cafe_green"][i % 3];
        let yaw = r.uniform(0.0, 360.0);
        p(&mut s, kind, x, y, yaw, None, 1.0);
    }
    for (x, y, a) in [
        (-34.6f32, -28.4f32, -90.0f32),
        (-34.6, -33.4, -90.0),
        (-34.6, -40.6, -90.0),
        (-48.6, -54.5, -90.0),
        (-48.6, -60.5, -90.0),
        (-27.4, -60.3, 150.0),
    ] {
        p(&mut s, "bench", x, y, a, None, 1.0);
    }
    for (x, y) in [(-48.9f32, -44.4f32), (-48.9, -33.2)] {
        p(&mut s, "planter", x, y, 0.0, None, 1.0);
    }
    // pedestrian extension, right side of the north avenue
    for y in [19.0f32, 22.4, 25.8, 29.2, 36.0, 39.4, 50.5, 53.9, 57.3] {
        p(&mut s, "planter", 8.55, y, 0.0, None, 1.0);
    }
    for (y, k) in [
        (16.2f32, "cafe_um"),
        (20.7, "cafe_red"),
        (24.1, "cafe_um"),
        (27.5, "cafe_red"),
        (31.2, "cafe_um2"),
        (33.6, "cafe_red"),
        (37.7, "cafe_um"),
        (49.0, "cafe_red"),
        (52.2, "cafe_um"),
        (55.6, "cafe_red"),
        (59.6, "cafe_um2"),
        (62.6, "cafe_red"),
    ] {
        let x = 8.85 + r.normal(0.12);
        let yaw = r.uniform(0.0, 360.0);
        p(&mut s, k, x, y, yaw, None, 1.0);
    }
    for y in [15.0f32, 35.0, 60.8] {
        p(&mut s, "bench", 10.9, y, 90.0, None, 1.0);
    }
    // road works, barriers
    for (x, y) in [
        (-12.5f32, -47.4f32),
        (-12.2, -46.3),
        (-12.4, -45.1),
        (-13.6, -44.6),
        (-13.7, -48.0),
        (6.4, 127.8),
        (6.1, 129.6),
        (6.3, 131.6),
        (7.2, 132.4),
    ] {
        let yaw = r.uniform(0.0, 90.0);
        p(&mut s, "cone", x, y, yaw, None, 1.0);
    }
    p(&mut s, "steam", -13.35, -46.2, 0.0, None, 1.0);
    p(&mut s, "steam", 7.1, 129.8, 0.0, None, 1.0);
    for k in 0..4 {
        p(
            &mut s,
            "jersey",
            7.7,
            100.2 + k as f32 * 3.1,
            0.0,
            None,
            1.0,
        );
    }
    for k in 0..3 {
        let yaw = r.normal(4.0);
        p(
            &mut s,
            "police",
            -17.5 + k as f32 * 2.7,
            70.6,
            yaw,
            None,
            1.0,
        );
    }
    for k in 0..7 {
        p(
            &mut s,
            "shed",
            -16.7,
            176.0 + k as f32 * 3.0,
            0.0,
            None,
            1.0,
        );
    }
    for k in 0..6 {
        p(&mut s, "shed", 12.2, 178.0 + k as f32 * 3.0, 0.0, None, 1.0);
    }
    // road iron
    for (x, y) in [
        (-6.6f32, -27.2f32),
        (-2.4, -47.0),
        (5.4, -42.5),
        (-11.2, -50.8),
        (-6.8, -73.0),
        (1.7, -32.6),
        (5.8, -70.6),
        (-2.3, -84.0),
        (-8.5, -2.6),
        (-2.1, -5.4),
        (4.9, -2.4),
        (6.9, -9.2),
        (-30.0, -7.2),
        (-43.0, -4.6),
        (-25.5, -4.6),
        (-55.0, -7.4),
        (-3.5, 14.0),
        (2.7, 20.5),
        (-7.4, 24.0),
        (-0.2, 37.4),
        (-3.5, 52.0),
        (5.4, 49.6),
        (-7.2, 61.0),
        (-6.0, 78.0),
        (2.2, 84.2),
        (-1.2, 90.0),
        (-28.0, 81.0),
        (-40.0, 91.0),
        (-4.0, 109.0),
        (2.5, 115.5),
        (-7.6, 127.0),
        (-0.4, 141.0),
        (4.0, 154.0),
        (-5.0, 166.0),
        (-9.0, 179.0),
        (1.0, 188.0),
    ] {
        let kind = if r.random() < 0.45 {
            "manhole2"
        } else {
            "manhole"
        };
        let yaw = r.uniform(0.0, 360.0);
        p(&mut s, kind, x, y, yaw, Some(0.013), 1.0);
    }
    p(&mut s, "plate", -6.6, -50.6, 2.0, None, 1.0);
    p(&mut s, "plate", 1.5, -40.3, -3.0, None, 1.0);
    p(&mut s, "plate", -3.4, 21.6, 1.0, None, 1.0);
    p(&mut s, "plate", -33.0, -2.2, 91.0, None, 1.0);
    p(&mut s, "plate", 0.5, 106.0, 2.0, None, 1.0);
    for (x, y, a) in [
        (-14.1f32, -46.0f32, 0.0f32),
        (-14.1, -78.0, 0.0),
        (10.0, -39.4, 0.0),
        (10.0, -66.0, 0.0),
        (-11.7, 14.0, 0.0),
        (-11.7, 48.6, 0.0),
        (-32.4, -10.3, 90.0),
        (-32.4, -0.9, 90.0),
        (9.7, 8.9 + 2.0, 0.0),
        (-12.3, 112.0, 0.0),
        (7.7, 112.0, 0.0),
        (-12.3, 158.0, 0.0),
    ] {
        p(&mut s, "drain", x, y, a, Some(0.0), 1.0);
    }
    for &(x, y, _w, n) in GRATES.iter() {
        for k in 0..n {
            let yy = y - n as f32 * 0.46 + 0.46 + k as f32 * 0.92;
            p(&mut s, "grate", x, yy, 0.0, Some(WALK), 1.0);
        }
    }
    p(&mut s, "treebox", 8.6, 12.0, 2.0, Some(0.0), 1.0);
    // pedestrian street between the tan block and the retail block
    for y in [12.0f32, 31.0, 50.5, 65.2] {
        p(&mut s, "lamp", -58.0, y, 180.0, None, 1.0);
    }
    for y in PED_POTS {
        p(&mut s, "planter", -59.4, y, 0.0, None, 1.0);
    }
    let ped_cafes = [
        (-63.0f32, 11.5f32),
        (-63.8, 14.0),
        (-63.0, 16.4),
        (-63.8, 24.6),
        (-63.0, 27.0),
        (-63.8, 29.4),
        (-63.0, 41.6),
        (-63.8, 44.0),
        (-63.0, 51.0),
        (-63.8, 53.4),
        (-63.0, 55.8),
        (-63.8, 66.8),
    ];
    for (i, &(x, y)) in ped_cafes.iter().enumerate() {
        let kind = [
            "ped_cafe_um",
            "ped_cafe_green",
            "ped_cafe_um2",
            "ped_cafe_red",
        ][i % 4];
        let yaw = (i as f32 * 77.0) % 360.0;
        p(&mut s, kind, x, y, yaw, None, 1.0);
    }
    p(&mut s, "ped_foodcart", -59.2, 18.2, 180.0, None, 1.0);
    p(&mut s, "ped_vendor", -59.0, 36.0, 180.0, None, 0.9);
    p(&mut s, "ped_foodcart", -59.2, 62.6, 180.0, None, 1.0);
    p(&mut s, "newsstand", -64.0, 33.4, 0.0, None, 0.8);
    p(&mut s, "ped_vendor", -64.0, 59.6, 0.0, None, 0.9);
    p(&mut s, "bikerack", -59.2, 48.8, 90.0, None, 0.8);
    p(&mut s, "bikerack", -59.2, 6.6, 90.0, None, 0.8);
    for (x, y) in [
        (-59.4f32, 13.4f32),
        (-59.4, 29.4),
        (-64.4, 38.8),
        (-59.4, 57.6),
        (-64.4, 63.6),
    ] {
        let yaw = (y * 31.0) % 360.0;
        p(&mut s, "bin", x, y, yaw, None, 1.0);
    }
    for y in [24.0f32, 41.2, 55.0] {
        p(&mut s, "ped_bench", -59.3, y, 90.0, None, 1.0);
    }
    for x in [-64.6f32, -63.3, -62.0, -60.7] {
        p(&mut s, "bollard", x, 71.2, 0.0, None, 1.0);
    }
    for x in [-64.6f32, -63.3, -62.0, -60.7, -59.4, -58.1] {
        p(&mut s, "bollard", x, 4.4, 0.0, None, 1.0);
    }
    p(&mut s, "linkkiosk", -64.6, 69.6, 0.0, None, 1.0);
    p(&mut s, "linkkiosk", -64.6, 21.4, 0.0, None, 1.0);
    let mut out = Vec::new();
    for (k, ms) in s {
        for m in ms {
            out.push((k.clone(), m));
        }
    }
    out
}

/// `_furnish(c)` — materializa os props na coleção (instâncias para kinds com >24 cópias).
pub fn furnish(c: &mut Collection) {
    let mut grouped: Vec<(String, Vec<Mat4>)> = Vec::new();
    for (kind, m) in furniture() {
        push_mat(&mut grouped, &kind, m);
    }
    for (k, ms) in grouped {
        let me = match props::prop_mesh(&k) {
            Some(m) => m,
            None => continue,
        };
        let name = format!("st_{k}");
        if ms.len() > 24 {
            instances(&name, &[me], &ms, c, None);
        } else {
            for m in ms {
                place(&me, m, c, Some(&name));
            }
        }
    }
}

/// Porto de `street.build()`.
///
/// Params opcionais (vazio = script completo): `ground` (bool, padrão true; solo/ruas/calçadas/
/// guias), `plaza` (bool, padrão true; praça/quiosque/barracas), `furnish` (bool, padrão true;
/// mobiliário). `seed` é reservado para compatibilidade — o script não usa seed.
pub fn build(params: &Value, _seed: i64) -> Vec<Part> {
    let do_ground = params
        .get("ground")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let do_plaza = params
        .get("plaza")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let do_furnish = params
        .get("furnish")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let mut c = collection("street");
    let mut b = Builder::new("street");
    let mut p = Builder::new("plaza");
    if do_ground {
        let mut f = Flat::new("flat");
        ground::build_roads_and_walks(&mut f, &mut b);
        let mut g = Builder::new("ground");
        f.out(&mut g);
        g.obj("ground", &mut c, None);
    }
    if do_plaza {
        let mut f2 = Flat::new("flat2");
        ground::build_plaza_part(&mut f2, &mut p);
        f2.out(&mut p);
        ground::build_kiosk_and_stands(&mut p);
    }
    if do_ground {
        b.obj("street_kerbs", &mut c, None);
    }
    if do_plaza {
        p.obj("plaza", &mut c, None);
    }
    if do_furnish {
        furnish(&mut c);
    }
    c.to_parts()
}

/// Gera a malha de um prop individual (sem cache) — conveniência para testar/inspecionar.
pub fn build_prop(kind: &str) -> Option<Mesh> {
    prop(kind)
}

// Some unused helpers are part of the public contract for other asset modules.
#[allow(dead_code)]
pub fn ground_z_v3(p: V3) -> f32 {
    ground_z(p[0], p[1])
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
    fn ground_z_plano_e_rampas() {
        // Z_PATIO é a faixa x -35.6..-32 (não a praça alta Z_UP); (-50,-40) fica em Z_UP.
        assert_eq!(ground_z(-34.0, -40.0), PATIO); // pátio
        assert_eq!(ground_z(-50.0, -40.0), UPPER); // praça alta (Z_UP)
        assert_eq!(ground_z(-45.0, -30.0), UPPER); // praça alta
        assert_eq!(ground_z(-40.0, -17.0), UPPER); // Z_UPN
        assert_eq!(ground_z(0.0, 0.0), 0.0); // asfalto
        assert_eq!(ground_z(-30.0, 20.0), WALK); // calçada noroeste
        let zr = ground_z(-35.0, -16.5);
        assert!(zr > WALK && zr < UPPER, "rampa: {zr}");
        // _ramp_z = WALK + (UPPER-WALK)*clamp((-14.6-y)/4.6): sobe para -y.
        assert_eq!(ground_z(-35.0, -14.6), WALK);
        assert_eq!(ground_z(-35.0, -19.2), UPPER);
    }

    #[test]
    fn todos_os_props_existem_e_tem_materiais_do_registry() {
        assert_eq!(PROPS.len(), 47);
        for &k in PROPS {
            let m = prop_mesh(k).unwrap_or_else(|| panic!("prop {k} ausente"));
            assert!(m.ntris() > 10, "{k}: {} tris", m.ntris());
            for s in &m.slots {
                assert!(
                    crate::material::has(s),
                    "prop {k}: material {s} fora do registry"
                );
            }
            let (lo, hi) = m.bounds();
            assert!(lo.iter().chain(hi.iter()).all(|v| v.is_finite()), "{k}");
        }
        assert!(prop_mesh("nao_existe").is_none());
    }

    #[test]
    fn build_completo_e_deterministico() {
        let a = build(&json!({}), 0);
        let b = build(&json!({}), 0);
        assert_eq!(a.len(), b.len());
        let sa = summary(&a);
        let sb = summary(&b);
        assert_eq!(sa, sb, "estatísticas devem ser idênticas");
        assert!(sa.0 > 100, "muitos objetos: {}", sa.0);
        assert!(sa.3 > 100_000, "triângulos: {}", sa.3);
        let names: Vec<&str> = a.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains(&"ground"));
        assert!(names.contains(&"street_kerbs"));
        assert!(names.contains(&"plaza"));
        // kinds com >24 cópias viram InstanceSet e são expandidos em to_parts() com sufixo _NNNN
        assert_eq!(
            names.iter().filter(|n| n.starts_with("st_lamp_")).count(),
            30
        );
        // mesmo conteúdo vértice a vértice
        for (pa, pb) in a.iter().zip(b.iter()) {
            assert_eq!(pa.name, pb.name);
            assert_eq!(pa.mesh.verts.len(), pb.mesh.verts.len());
            assert_eq!(pa.mesh.ntris(), pb.mesh.ntris());
            assert_eq!(pa.mesh.slots, pb.mesh.slots);
        }
        // todos os materiais usados existem no registry
        let mut mats = HashSet::new();
        for p in &a {
            for s in &p.mesh.slots {
                mats.insert(s.clone());
                assert!(
                    crate::material::has(s),
                    "material {s} fora do registry (peça {})",
                    p.name
                );
            }
        }
        // bounds coerentes com o plano do Python (mundo aprox. x -120..140, y -140..230, z -0.02..10.15)
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in &a {
            let (a0, b0) = p.mesh.bounds();
            for i in 0..3 {
                lo[i] = lo[i].min(a0[i]);
                hi[i] = hi[i].max(b0[i]);
            }
        }
        assert!(lo[0] > -180.0 && lo[0] < -100.0, "lo={lo:?}");
        assert!(hi[0] > 10.0 && hi[0] < 160.0, "hi={hi:?}");
        assert!(lo[1] < -139.0 && lo[1] > -145.0, "y={lo:?}..{hi:?}");
        assert!(hi[1] > 229.0 && hi[1] < 235.0, "y={lo:?}..{hi:?}");
        assert!(lo[2] < -0.01 && lo[2] > -0.05, "z={lo:?}..{hi:?}");
        assert!(hi[2] > 9.0, "z={lo:?}..{hi:?}");
    }

    #[test]
    fn filtros_de_params() {
        let only_furn = build(&json!({"ground": false, "plaza": false}), 0);
        assert!(only_furn.iter().all(|p| p.name.starts_with("st_")));
        let only_ground = build(&json!({"plaza": false, "furnish": false}), 0);
        assert_eq!(only_ground.len(), 2);
        assert_eq!(only_ground[0].name, "ground");
        assert_eq!(only_ground[1].name, "street_kerbs");
    }

    #[test]
    fn furniture_tem_as_contagens_do_script() {
        let f = furniture();
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for (k, _) in &f {
            *counts.entry(k.clone()).or_default() += 1;
        }
        assert_eq!(counts.get("lamp"), Some(&30));
        assert_eq!(counts.get("bin").copied(), Some(26));
        assert_eq!(counts.get("bollard").copied(), Some(42));
        assert_eq!(counts.get("signal").copied(), Some(8));
        assert_eq!(counts.get("ped").copied(), Some(6));
        assert_eq!(counts.get("shed").copied(), Some(13));
        assert_eq!(counts.get("planter").copied(), Some(18));
        assert_eq!(counts.get("bench").copied(), Some(9));
        assert!(f.iter().all(|(k, _)| PROPS.contains(&k.as_str())));
    }

    #[test]
    fn ground_container_recebe_faixas_e_paineis() {
        // malha de ground inclui asfalto e placas; plaza inclui piso e quiosque
        let parts = build(&json!({}), 0);
        let ground = parts.iter().find(|p| p.name == "ground").unwrap();
        assert!(ground.mesh.slots.contains(&"st_asphalt".to_string()));
        assert!(ground.mesh.slots.contains(&"st_slab".to_string()));
        assert!(ground.mesh.slots.contains(&"st_paint_white".to_string()));
        assert!(ground.mesh.slots.contains(&"st_leaf".to_string()));
        let plaza = parts.iter().find(|p| p.name == "plaza").unwrap();
        assert!(plaza.mesh.slots.contains(&"st_paver_red".to_string()));
        assert!(plaza.mesh.slots.contains(&"st_glass_dark".to_string()));
        assert!(plaza.mesh.slots.contains(&"st_poster".to_string()));
        let kerbs = parts.iter().find(|p| p.name == "street_kerbs").unwrap();
        assert!(kerbs.mesh.slots.contains(&"st_granite".to_string()));
    }
}
