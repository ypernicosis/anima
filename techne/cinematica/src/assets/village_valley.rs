//! Port fiel de `examples/village/lib/valley.py`: o lugar único que sabe a altura do terreno,
//! as pistas (Catmull-Rom), os lotes das casas, o ruído `wave`/`fb` e a densidade de floresta
//! (`wood`). O RNG do crate é SplitMix64 (CRC-32 do seed do kit, stream diferente do PCG64 do
//! numpy), então o campo de ruído é estatisticamente equivalente mas não bit a bit ao Blender.

#![allow(dead_code)]

use crate::math::rng;
use std::sync::OnceLock;

use super::util::{self, ss};

pub type P2 = [f32; 2];

// ================================================================== ruído em tabela 64x64
/// Seeds nominais de `fb(...)` no `examples/village` (ordem fixa; cada octave tem tabela 64x64).
#[derive(Clone, Copy, Debug)]
pub enum Seed {
    E1 = 0,
    E2,
    A,
    B,
    C,
    D,
    Bank,
    Edge,
    Th,
    Th2,
    Rip,
    Slid,
    Rag,
    Hole,
    Heap,
    Caster,
    W1,
    W2,
    W3,
    W4,
    W5,
    W6,
    Spire,
    Cs,
}

const SEED_NAMES: [&str; 24] = [
    "e1", "e2", "a", "b", "c", "d", "bank", "edge", "th", "th2", "rip", "slid", "rag", "hole",
    "heap", "caster", "w1", "w2", "w3", "w4", "w5", "w6", "spire", "cs",
];
const SEED_OCT: [usize; 24] = [
    2, 2, 4, 4, 3, 3, 3, 2, 3, 2, 2, 3, 2, 2, 3, 4, 2, 2, 3, 3, 3, 3, 4, 2,
];
const FAR_BASE: usize = 66;

fn seed_offset(id: usize) -> usize {
    SEED_OCT[..id].iter().sum()
}

fn make_table(seed: &str) -> Box<[f32; 4096]> {
    let mut r = rng(seed);
    let mut t = Box::new([0.0f32; 4096]);
    for v in t.iter_mut() {
        *v = r.random();
    }
    t
}

fn tables() -> &'static Vec<Box<[f32; 4096]>> {
    static T: OnceLock<Vec<Box<[f32; 4096]>>> = OnceLock::new();
    T.get_or_init(|| {
        let mut all = Vec::with_capacity(FAR_BASE + 9);
        for (id, name) in SEED_NAMES.iter().enumerate() {
            for k in 0..SEED_OCT[id] {
                let key = format!("('ridge', ('{}', {}))", name, k);
                all.push(make_table(&key));
            }
        }
        for k in 0..9usize {
            let key = format!("('ridge', {})", k + 20);
            all.push(make_table(&key));
        }
        all
    })
}

#[inline]
fn table_fb(seed: Seed, k: usize) -> &'static [f32; 4096] {
    let id = seed as usize;
    &tables()[seed_offset(id) + k]
}

#[inline]
fn table_far(k: usize) -> &'static [f32; 4096] {
    &tables()[FAR_BASE + k]
}

/// `wave(x, y, size, seed)` de `valley.py` (interpolação bilinear suave na tabela 64x64).
fn wave_table(x: f32, y: f32, size: f32, g: &[f32; 4096]) -> f32 {
    let xf = x / size;
    let yf = y / size;
    let ix = xf.floor() as i64;
    let iy = yf.floor() as i64;
    let u = xf - ix as f32;
    let v = yf - iy as f32;
    let u = u * u * (3.0 - 2.0 * u);
    let v = v * v * (3.0 - 2.0 * v);
    let at = |a: i64, b: i64| -> f32 {
        g[(a.rem_euclid(64) as usize) * 64 + (b.rem_euclid(64) as usize)]
    };
    let top = at(ix, iy) * (1.0 - u) + at(ix + 1, iy) * u;
    let bot = at(ix, iy + 1) * (1.0 - u) + at(ix + 1, iy + 1) * u;
    top * (1.0 - v) + bot * v
}

/// `fb(x, y, size, seed, octaves=4, fall=.5)` — ruído suave em camadas, ~ -1..1.
pub fn fb(x: f32, y: f32, size: f32, seed: Seed, octaves: usize, fall: f32) -> f32 {
    let mut z = 0.0f32;
    let mut a = 1.0f32;
    let mut n = 0.0f32;
    for k in 0..octaves {
        let sz = size / (1u32 << k) as f32;
        z += a * (2.0 * wave_table(x, y, sz, table_fb(seed, k)) - 1.0);
        n += a;
        a *= fall;
    }
    z / n * 1.6
}

// ================================================================== pistas
/// Raio e centros (mais o quadrado da igreja e o lote da igreja).
pub const SQUARE: (f32, f32, f32) = (19.0, 98.0, 15.0);
pub const CHURCH: (f32, f32, f32, f32) = (27.0, 104.0, 10.0, -62.0);

const LANE0: [(f32, f32); 13] = [
    (-10.0, -120.0),
    (-8.0, -60.0),
    (-4.0, -25.0),
    (6.0, 8.0),
    (10.0, 40.0),
    (4.0, 72.0),
    (-2.0, 100.0),
    (-14.0, 135.0),
    (-34.0, 175.0),
    (-50.0, 225.0),
    (-58.0, 290.0),
    (-74.0, 380.0),
    (-60.0, 470.0),
];
const LANE1: [(f32, f32); 5] = [
    (6.0, 8.0),
    (30.0, 16.0),
    (58.0, 12.0),
    (84.0, 24.0),
    (112.0, 48.0),
];
const LANE2: [(f32, f32); 6] = [
    (5.0, 70.0),
    (34.0, 80.0),
    (60.0, 96.0),
    (80.0, 124.0),
    (92.0, 160.0),
    (104.0, 200.0),
];
const LANE3: [(f32, f32); 5] = [
    (10.0, 40.0),
    (-18.0, 46.0),
    (-46.0, 40.0),
    (-72.0, 52.0),
    (-100.0, 78.0),
];
const LANE4: [(f32, f32); 4] = [(-14.0, 135.0), (14.0, 146.0), (40.0, 168.0), (58.0, 205.0)];
const LANE5: [(f32, f32); 4] = [(-46.0, 40.0), (-58.0, 84.0), (-76.0, 120.0), (-90.0, 165.0)];

fn lane_points(pts: &[(f32, f32)]) -> Vec<P2> {
    let p: Vec<P2> = pts.iter().map(|&(x, y)| [x, y]).collect();
    let n = p.len();
    let mut q: Vec<P2> = Vec::with_capacity(n + 2);
    q.push([2.0 * p[0][0] - p[1][0], 2.0 * p[0][1] - p[1][1]]);
    q.extend_from_slice(&p);
    q.push([
        2.0 * p[n - 1][0] - p[n - 2][0],
        2.0 * p[n - 1][1] - p[n - 2][1],
    ]);
    let mut out: Vec<P2> = Vec::new();
    for k in 1..q.len() - 2 {
        let (a, b, c, d) = (q[k - 1], q[k], q[k + 1], q[k + 2]);
        let len = ((c[0] - b[0]).powi(2) + (c[1] - b[1]).powi(2)).sqrt();
        let ns = ((len / 1.0) as usize).max(2);
        for i in 0..ns {
            let t = i as f32 / ns as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * (2.0 * b[0]
                    + (c[0] - a[0]) * t
                    + (2.0 * a[0] - 5.0 * b[0] + 4.0 * c[0] - d[0]) * t2
                    + (3.0 * b[0] - a[0] - 3.0 * c[0] + d[0]) * t3);
            let y = 0.5
                * (2.0 * b[1]
                    + (c[1] - a[1]) * t
                    + (2.0 * a[1] - 5.0 * b[1] + 4.0 * c[1] - d[1]) * t2
                    + (3.0 * b[1] - a[1] - 3.0 * c[1] + d[1]) * t3);
            out.push([x, y]);
        }
    }
    out.push(*p.last().unwrap());
    out
}

fn build_lanes() -> Vec<(f32, Vec<P2>)> {
    vec![
        (2.6, lane_points(&LANE0)),
        (1.7, lane_points(&LANE1)),
        (1.7, lane_points(&LANE2)),
        (1.7, lane_points(&LANE3)),
        (1.6, lane_points(&LANE4)),
        (1.5, lane_points(&LANE5)),
    ]
}

/// `V._L`: (meia largura, pontos da pista).
pub fn lanes() -> &'static [(f32, Vec<P2>)] {
    static L: OnceLock<Vec<(f32, Vec<P2>)>> = OnceLock::new();
    L.get_or_init(build_lanes)
}

// ================================================================== índice espacial das pistas
struct Chunk {
    w: f32,
    pts: Vec<P2>,
    minx: f32,
    maxx: f32,
    miny: f32,
    maxy: f32,
}

struct LaneIndex {
    chunks: Vec<Chunk>,
}

impl LaneIndex {
    fn build(paths: &[(f32, Vec<P2>)]) -> LaneIndex {
        let mut chunks = Vec::new();
        for (w, p) in paths {
            let mut s = 0usize;
            while s < p.len() {
                let e = (s + 61).min(p.len());
                let q = &p[s..e];
                let mut minx = f32::INFINITY;
                let mut maxx = f32::NEG_INFINITY;
                let mut miny = f32::INFINITY;
                let mut maxy = f32::NEG_INFINITY;
                for pt in q {
                    minx = minx.min(pt[0]);
                    maxx = maxx.max(pt[0]);
                    miny = miny.min(pt[1]);
                    maxy = maxy.max(pt[1]);
                }
                chunks.push(Chunk {
                    w: *w,
                    pts: q.to_vec(),
                    minx,
                    maxx,
                    miny,
                    maxy,
                });
                s += 60;
            }
        }
        LaneIndex { chunks }
    }

    fn dist(&self, x: f32, y: f32) -> f32 {
        if !(x.abs() < 170.0 && y > -140.0 && y < 500.0) {
            return 1000.0;
        }
        let mut best = 1000.0f32;
        for c in &self.chunks {
            if x > c.minx - 30.0 && x < c.maxx + 30.0 && y > c.miny - 30.0 && y < c.maxy + 30.0 {
                for pt in &c.pts {
                    let d = ((x - pt[0]).powi(2) + (y - pt[1]).powi(2)).sqrt() - c.w;
                    if d < best {
                        best = d;
                    }
                }
            }
        }
        let sq = ((x - SQUARE.0).powi(2) + (y - SQUARE.1).powi(2)).sqrt() - SQUARE.2;
        best.min(sq)
    }
}

fn index_lanes() -> &'static LaneIndex {
    static IX: OnceLock<LaneIndex> = OnceLock::new();
    IX.get_or_init(|| LaneIndex::build(lanes()))
}

fn index_all() -> &'static LaneIndex {
    static IX: OnceLock<LaneIndex> = OnceLock::new();
    IX.get_or_init(|| {
        let mut all: Vec<(f32, Vec<P2>)> = lanes().to_vec();
        all.extend(paths().iter().cloned());
        LaneIndex::build(&all)
    })
}

/// Distância à borda da pista mais próxima (negativa dentro), só com as pistas principais.
pub fn lane_dist_base(x: f32, y: f32) -> f32 {
    index_lanes().dist(x, y)
}

/// Distância à borda da pista mais próxima, incluindo os caminhos das portas (`V.PATHS`).
pub fn lane_dist(x: f32, y: f32) -> f32 {
    index_all().dist(x, y)
}

// ================================================================== terreno base / serra
fn base(x: f32, y: f32) -> f32 {
    let xc = -10.0 - 45.0 * ss(150.0, 420.0, y) - 120.0 * ss(420.0, 1200.0, y);
    let floor = 0.055 * (y + 30.0).clamp(0.0, 900.0) + 5.0 * ss(120.0, 320.0, y);
    let l = (xc - x - 62.0 + 8.0 * fb(y, 0.0, 90.0, Seed::E1, 2, 0.5)).max(0.0);
    let r = (x - xc - 92.0 + 9.0 * fb(y, 0.0, 110.0, Seed::E2, 2, 0.5)).max(0.0);
    let side = 0.30 * l * l / (l + 70.0)
        + 0.23 * l * ss(20.0, 320.0, l)
        + 0.26 * r * r / (r + 110.0)
        + 0.20 * r * ss(40.0, 420.0, r);
    let rough = side / (side + 30.0)
        * (22.0 * fb(x, y, 260.0, Seed::A, 4, 0.5) + 7.0 * fb(x, y, 50.0, Seed::B, 4, 0.5));
    floor
        + side
        + rough
        + 0.9 * fb(x, y, 60.0, Seed::C, 3, 0.5)
        + 0.10 * fb(x, y, 7.0, Seed::D, 3, 0.5)
}

fn far(x: f32, y: f32) -> f32 {
    let mut z = 0.0f32;
    let mut size = 1500.0f32;
    let mut tall = 760.0f32;
    for k in 0..9usize {
        let w = wave_table(x + 340.0, y + 210.0, size, table_far(k));
        z += tall * (1.0 - (2.0 * w - 1.0).abs()).powf(1.7);
        size /= 2.0;
        tall *= 0.45;
    }
    let rise = ss(420.0, 2700.0, (x * x + (y - 100.0).powi(2)).sqrt());
    let denom = 260.0 + 0.10 * y.max(0.0);
    let g = (x + 260.0 + 0.10 * y) / denom;
    let notch = 1.0 - 0.62 * (-(g * g)).exp() * ss(0.0, 400.0, y);
    z * rise * notch * 0.52
}

/// `height(x, y, lanes)` de `valley.py`.
pub fn height(x: f32, y: f32, lanes_on: bool) -> f32 {
    let mut z = base(x, y) + far(x, y);
    if lanes_on {
        let d = lane_dist(x, y);
        let sq = ((x - SQUARE.0).powi(2) + (y - SQUARE.1).powi(2)).sqrt();
        let bank = (-((d - 0.9) / 0.75).powi(2)).exp()
            * (0.42 + 0.35 * fb(x, y, 5.0, Seed::Bank, 3, 0.5))
            * if sq > 5.0 { 1.0 } else { 0.0 };
        if d < 60.0 {
            z += bank - 0.40 * (1.0 - ss(-0.1, 0.7, d));
        }
    }
    z
}

/// `H(x, y)`: altura do chão sem as pistas — o que todo módulo chama para pôr coisas no chão.
pub fn h(x: f32, y: f32) -> f32 {
    height(x, y, false)
}

// ================================================================== lotes
const HEROES: [(f32, f32, f32, usize); 30] = [
    (-32.0, -17.0, 50.0, 7),
    (33.0, -13.0, 64.0, 1),
    (-21.0, 8.0, 8.0, 2),
    (28.0, 33.0, 14.0, 3),
    (-9.0, 36.0, 72.0, 4),
    (30.0, 60.0, -18.0, 5),
    (-19.0, 64.0, 12.0, 6),
    (55.0, 5.0, 62.0, 8),
    (-47.0, 18.0, -18.0, 8),
    (-19.0, 101.0, 84.0, 10),
    (54.0, 47.0, 20.0, 0),
    (-44.0, 60.0, 60.0, 3),
    (44.0, 122.0, 20.0, 14),
    (-64.0, -4.0, 30.0, 11),
    (72.0, -10.0, -30.0, 12),
    (88.0, 92.0, 10.0, 11),
    (118.0, 150.0, 35.0, 12),
    (78.0, 196.0, -20.0, 11),
    (52.0, 236.0, 60.0, 12),
    (22.0, 196.0, 10.0, 13),
    (62.0, -24.0, 50.0, 12),
    (14.0, 22.0, 60.0, 13),
    (-30.0, 38.0, 10.0, 13),
    (46.0, 27.0, -10.0, 13),
    (70.0, 66.0, 30.0, 13),
    (-62.0, 66.0, 0.0, 12),
    (110.0, 108.0, -15.0, 13),
    (8.0, 246.0, 30.0, 11),
    (-6.0, 290.0, 10.0, 12),
    (36.0, 278.0, -30.0, 13),
];

#[derive(Clone, Copy, Debug)]
pub struct Plot {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub d: usize,
}

fn build_plots() -> Vec<Plot> {
    let mut r = rng("plots 4");
    let mut out: Vec<(f32, f32, f32, usize)> = Vec::new();
    let mut taken: Vec<(f32, f32, f32)> = vec![(CHURCH.0, CHURCH.1, 17.0)];
    for &(x, y, yaw, d) in &HEROES {
        out.push((x, y, yaw, d));
        let rad = match d {
            10 => 12.0,
            14 => 11.5,
            11 => 8.5,
            12 => 6.5,
            13 => 4.5,
            _ => 9.0,
        };
        taken.push((x, y, rad));
    }
    let lns = lanes();
    for (w, p) in lns {
        let mut k = 4usize;
        while k + 3 < p.len() {
            let k2 = (k + 2).min(p.len() - 1);
            let tx = p[k2][0] - p[k - 2][0];
            let ty = p[k2][1] - p[k - 2][1];
            let tl = (tx * tx + ty * ty).sqrt().max(1e-9);
            let t = [tx / tl, ty / tl];
            let n = [-t[1], t[0]];
            for &sd in &[-1.0f32, 1.0f32] {
                let row = if r.choice(5) < 3 { 1.0 } else { 2.0 };
                let off = w + r.uniform(8.0, 11.5) + (row - 1.0) * r.uniform(17.0, 22.0);
                let x = p[k][0] + n[0] * sd * off;
                let y = p[k][1] + n[1] * sd * off;
                if y < 20.0 || y > 330.0 || r.random() > (if y < 220.0 { 0.95 } else { 0.62 }) {
                    continue;
                }
                if lane_dist_base(x, y) < 6.6
                    || taken
                        .iter()
                        .any(|&(a, b, c)| (x - a).powi(2) + (y - b).powi(2) < (8.6 + c).powi(2))
                {
                    continue;
                }
                let slope =
                    (h(x + 6.0, y) - h(x - 6.0, y)).abs() + (h(x, y + 6.0) - h(x, y - 6.0)).abs();
                if slope > 8.0 {
                    continue;
                }
                let p0 = if y < 125.0 { 0.45 } else { 0.74 };
                let choice = if r.random() < p0 { 0.0 } else { 90.0 };
                let yaw = ty.atan2(tx).to_degrees() + choice + r.normal(7.0);
                let wts = [
                    0.089, 0.089, 0.089, 0.089, 0.089, 0.089, 0.089, 0.089, 0.089, 0.089, 0.04,
                    0.07,
                ];
                let di = util::weighted_index(&mut r, &wts);
                let design = match di {
                    10 => 14,
                    11 => 12,
                    other => other,
                };
                out.push((x, y, yaw, design));
                taken.push((x, y, r.uniform(7.0, 9.0)));
            }
            k += r.integers(5, 9);
        }
    }
    let mut res = Vec::with_capacity(out.len());
    for &(x, y, yaw, d) in &out {
        let a = yaw.to_radians();
        let (s, c) = a.sin_cos();
        let (u, w) = match d {
            13 => (2.4f32, 1.8f32),
            12 => (4.2, 3.0),
            10 => (9.0, 6.0),
            14 => (8.0, 5.5),
            _ => (6.0, 4.5),
        };
        let mut q = Vec::with_capacity(9);
        for uu in [-u, 0.0, u] {
            for vv in [-w, 0.0, w] {
                q.push(h(x + c * uu - s * vv, y + s * uu + c * vv));
            }
        }
        let z = if d < 12 || d == 14 {
            q.iter().copied().fold(f32::INFINITY, f32::min)
        } else {
            q.iter().sum::<f32>() / q.len() as f32
        };
        res.push(Plot {
            x,
            y,
            z: z - 0.05,
            yaw,
            d,
        });
    }
    res
}

/// `V.plots()`: os heróis à mão primeiro, depois as casas que marginam as pistas e olham para elas.
pub fn plots() -> &'static [Plot] {
    static P: OnceLock<Vec<Plot>> = OnceLock::new();
    P.get_or_init(build_plots)
}

// ================================================================== caminhos das portas
/// `V.PATHS`: caminhos estreitos pisados de cada porta até a pista (`assets/terrain.py`).
pub fn paths() -> &'static [(f32, Vec<P2>)] {
    static P: OnceLock<Vec<(f32, Vec<P2>)>> = OnceLock::new();
    P.get_or_init(|| {
        let pl = plots();
        let mut l: Vec<P2> = Vec::new();
        for (_, p) in lanes() {
            l.extend_from_slice(p);
        }
        let mut out: Vec<(f32, Vec<P2>)> = Vec::new();
        for (k, plot) in pl.iter().enumerate() {
            let door = super::houses::design_door_at(plot.d);
            let a_rad = plot.yaw.to_radians();
            let (s, c) = a_rad.sin_cos();
            let a = [
                plot.x + c * door[0] - s * door[1],
                plot.y + s * door[0] + c * door[1],
            ];
            let mut best_i = 0usize;
            let mut best_d = f32::INFINITY;
            for (i, q) in l.iter().enumerate() {
                let d = (q[0] - a[0]).powi(2) + (q[1] - a[1]).powi(2);
                if d < best_d {
                    best_d = d;
                    best_i = i;
                }
            }
            let q = l[best_i];
            let dx = q[0] - a[0];
            let dy = q[1] - a[1];
            let n = ((dx * dx + dy * dy).sqrt() as usize).max(2);
            if n > 34 {
                continue;
            }
            let count = n * 2;
            let mut pts = Vec::with_capacity(count);
            let sign = if k % 2 == 1 { 1.0f32 } else { -1.0f32 };
            for i in 0..count {
                let t = i as f32 / (count - 1) as f32;
                let sway = 0.10 * (t * std::f32::consts::PI).sin() * sign;
                let sx = -dy * sway;
                let sy = dx * sway;
                pts.push([a[0] + dx * t + sx, a[1] + dy * t + sy]);
            }
            out.push((0.45, pts));
        }
        out
    })
}

/// Garante que os caminhos das portas existam (equivalente a `terrain.paths()`).
pub fn ensure_paths() {
    let _ = paths();
}

// ================================================================== floresta
/// `V.wood(x, y)`: quanto de floresta há aqui, 0..1.
pub fn wood(x: f32, y: f32) -> f32 {
    let xc = -10.0 - 45.0 * ss(150.0, 420.0, y) - 120.0 * ss(420.0, 1200.0, y);
    let z = base(x, y) + far(x, y);
    let mut side = ss(
        -70.0,
        -112.0,
        x - xc + 14.0 * fb(x, y, 60.0, Seed::W1, 2, 0.5),
    )
    .max(ss(
        112.0,
        165.0,
        x - xc + 18.0 * fb(x, y, 70.0, Seed::W2, 2, 0.5),
    ));
    side = side.max(
        ss(330.0, 420.0, y)
            * ss(
                30.0,
                60.0,
                (x - xc).abs() + 26.0 * fb(x, y, 80.0, Seed::W5, 3, 0.5),
            ),
    );
    side = side.max(ss(540.0, 700.0, y + 120.0 * fb(x, y, 150.0, Seed::W6, 3, 0.5)) * 0.9);
    side * ss(-0.75, -0.10, fb(x, y, 190.0, Seed::W3, 3, 0.5) + 0.15)
        * (1.0 - ss(330.0, 470.0, z + 60.0 * fb(x, y, 300.0, Seed::W4, 3, 0.5)))
}
