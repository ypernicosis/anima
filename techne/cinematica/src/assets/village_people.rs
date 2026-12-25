//! Helper privado do port de `examples/village`: o subconjunto de `people.py` usado por
//! `dressing.py` (16 CAST, poses walk/idle/alt/sit, `person`, `wardrobe` e o `table_cloud`
//! estático no quadro 120). O código de pessoas é o mesmo port fiel já usado em `city.rs`
//! (que hoje é privado); aqui fica uma cópia local para não editar arquivos fora do escopo.
#![allow(dead_code)]

use crate::math::*;
use crate::mesh::{Builder, Mesh};
use std::f32::consts::PI;

fn cmat(c: [f32; 3]) -> String {
    format!("__const:{:.3},{:.3},{:.3}", sat(c[0]), sat(c[1]), sat(c[2]))
}

fn pick_col(palette: &[[f32; 3]], r: f32) -> [f32; 3] {
    let i = ((r.max(0.0) * palette.len() as f32) as usize).min(palette.len() - 1);
    palette[i]
}

const PPL_TAU: f32 = std::f32::consts::TAU;
const PPL_NW: usize = 20;
const PPL_NI: usize = 3;
const PPL_FR: usize = 242;
const PPL_PER: usize = PPL_NW + 2 * PPL_NI;
const PPL_HZ: f32 = 0.925;
const PPL_HW: f32 = 0.088;
const PPL_THIGH: f32 = 0.425;
const PPL_SHANK: f32 = 0.425;
const PPL_ANK: f32 = 0.080;
const PPL_STRIDE: f32 = 1.42;

fn linspace(a: f32, b: f32, n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![a];
    }
    (0..n)
        .map(|i| a + (b - a) * i as f32 / (n - 1) as f32)
        .collect()
}

fn sign0(x: f32) -> f32 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

fn arr1(v: &[f32], n: usize) -> Vec<f32> {
    if v.len() == n {
        v.to_vec()
    } else if v.len() == 1 {
        vec![v[0]; n]
    } else {
        (0..n).map(|i| v[i % v.len()]).collect()
    }
}

/// `T(0, 0, 1)`-like helper: keep only the 3x3 linear part of a matrix.
fn rot_only(m: Mat4) -> Mat4 {
    let mut a = m.0;
    a[3] = 0.0;
    a[7] = 0.0;
    a[11] = 0.0;
    Mat4(a)
}

fn xf(m: Mat4, q: &[V3]) -> Vec<V3> {
    q.iter().map(|&p| m.point(p)).collect()
}

fn pt(m: Mat4, x: f32, y: f32, z: f32) -> V3 {
    m.point([x, y, z])
}

fn rng_range(r: &mut Rng, a: f32, b: f32) -> f32 {
    a + (b - a) * r.f32()
}

fn rng_normal(r: &mut Rng, mean: f32, sd: f32) -> f32 {
    mean + rng_standard_normal(r) * sd
}

fn rng_norm(r: &mut Rng, sd: f32) -> f32 {
    rng_standard_normal(r) * sd
}

fn rng_choice<T: Copy>(r: &mut Rng, items: &[T]) -> T {
    items[r.usize(items.len())]
}

fn rng_weighted(r: &mut Rng, w: &[f32]) -> usize {
    let total: f32 = w.iter().sum();
    let mut x = r.f32() * total;
    for (i, &wi) in w.iter().enumerate() {
        if x < wi {
            return i;
        }
        x -= wi;
    }
    w.len().saturating_sub(1)
}

fn rng_integers(r: &mut Rng, lo: usize, hi: usize) -> usize {
    if hi <= lo {
        return lo;
    }
    lo + (r.next_u64() as usize) % (hi - lo)
}

/// Marsaglia–Tsang gamma sampler, enough for the Beta(1.2, 2.2) kerb distribution.
fn rng_gamma(r: &mut Rng, shape: f32) -> f32 {
    if shape < 1.0 {
        let u = r.f32().max(1e-7);
        return rng_gamma(r, shape + 1.0) * u.powf(1.0 / shape);
    }
    let d = shape - 1.0 / 3.0;
    let c = 1.0 / (9.0 * d).sqrt();
    loop {
        let x = rng_standard_normal(r);
        let v = 1.0 + c * x;
        if v <= 0.0 {
            continue;
        }
        let v3 = v * v * v;
        let u = r.f32().max(1e-7);
        if u < 1.0 - 0.0331 * x * x * x * x || u.ln() < 0.5 * x * x + d * (1.0 - v3 + v3.ln()) {
            return d * v3;
        }
    }
}

fn rng_standard_normal(r: &mut Rng) -> f32 {
    // Box–Muller (deterministic; only shape matters).
    let u1 = r.f32().max(1e-7);
    let u2 = r.f32();
    (-2.0 * u1.ln()).sqrt() * (PPL_TAU * u2).cos()
}

fn rng_beta(r: &mut Rng, a: f32, b: f32) -> f32 {
    let x = rng_gamma(r, a);
    let y = rng_gamma(r, b);
    x / (x + y).max(1e-9)
}

// ================================================================ lofting primitives

/// `loft(b, rings, mat, rnd, caps, smooth)` — closed skin with metre UVs and ngon caps.
fn loft(
    b: &mut Builder,
    rings: &[Vec<V3>],
    mat: &str,
    rnd: Option<f32>,
    caps: (bool, bool),
    smooth: bool,
) {
    if rings.is_empty() || rings[0].is_empty() {
        return;
    }
    let nr = rings.len();
    let ns = rings[0].len();
    let rndv = rnd.unwrap_or_else(|| b.rnd());
    let mut per_sum = 0.0f32;
    for i in 0..ns {
        let j = (i + 1) % ns;
        for row in rings {
            per_sum += len(sub(row[j], row[i]));
        }
    }
    let per = per_sum / (nr * ns) as f32;
    let mut vcum = vec![0.0f32; nr];
    for k in 1..nr {
        let mut dsum = 0.0f32;
        for i in 0..ns {
            dsum += len(sub(rings[k][i], rings[k - 1][i]));
        }
        vcum[k] = vcum[k - 1] + dsum / ns as f32;
    }
    let mut verts = Vec::with_capacity(nr * ns);
    for row in rings {
        verts.extend_from_slice(row);
    }
    let mut faces = Vec::with_capacity((nr - 1) * ns);
    let mut uvs = Vec::with_capacity((nr - 1) * ns);
    for k in 0..nr - 1 {
        for i in 0..ns {
            let j = (i + 1) % ns;
            faces.push(vec![
                (i + k * ns) as u32,
                (j + k * ns) as u32,
                (j + (k + 1) * ns) as u32,
                (i + (k + 1) * ns) as u32,
            ]);
            let u0 = i as f32 * per;
            let u1 = (i + 1) as f32 * per;
            uvs.push(vec![
                [u0, vcum[k]],
                [u1, vcum[k]],
                [u1, vcum[k + 1]],
                [u0, vcum[k + 1]],
            ]);
        }
    }
    b.add(verts, faces, mat, Some(uvs), Some(rndv), smooth);
    if caps.0 {
        let f: Vec<u32> = (0..ns as u32).rev().collect();
        b.add(rings[0].clone(), vec![f], mat, None, Some(rndv), false);
    }
    if caps.1 {
        let f: Vec<u32> = (0..ns as u32).collect();
        b.add(rings[nr - 1].clone(), vec![f], mat, None, Some(rndv), false);
    }
}

/// `limb`: tube through centres `p` with elliptical radii `ru` (along `side`) and `rw`.
#[allow(clippy::too_many_arguments)]
fn limb(
    b: &mut Builder,
    p: &[V3],
    ru: &[f32],
    rw: &[f32],
    ns: usize,
    mat: &str,
    side: V3,
    rnd: Option<f32>,
    caps: (bool, bool),
    fold: f32,
    seed: f32,
) {
    let n = p.len();
    if n < 2 || ns < 3 {
        return;
    }
    let ru = arr1(ru, n);
    let rw = arr1(rw, n);
    let mut tang = vec![[0.0f32; 3]; n];
    for i in 0..n {
        let t = if i == 0 {
            sub(p[1], p[0])
        } else if i == n - 1 {
            sub(p[n - 1], p[n - 2])
        } else {
            mul(sub(p[i + 1], p[i - 1]), 0.5)
        };
        tang[i] = mul(t, 1.0 / (len(t) + 1e-12));
    }
    let angs: Vec<f32> = (0..ns).map(|j| j as f32 * PPL_TAU / ns as f32).collect();
    let mut rings = Vec::with_capacity(n);
    for q in 0..n {
        let t = tang[q];
        let u0 = sub(side, mul(t, dot(t, side)));
        let u = mul(u0, 1.0 / (len(u0) + 1e-9));
        let w = cross(t, u);
        let mut row = Vec::with_capacity(ns);
        for &a in &angs {
            let k = if fold != 0.0 {
                let qf = q as f32;
                1.0 + fold
                    * ((qf * 2.3 + 2.0 * a + seed).sin() * 0.6
                        + (qf * 3.9 - a * 3.0 + seed * 2.1).sin() * 0.5)
            } else {
                1.0
            };
            let cu = ru[q] * a.cos() * k;
            let sw = rw[q] * a.sin() * k;
            row.push(add(p[q], add(mul(u, cu), mul(w, sw))));
        }
        rings.push(row);
    }
    loft(b, &rings, mat, rnd, caps, true);
}

/// `ball`: ellipsoid (optionally rotated/scaled by the 3x3 part of `m`).
#[allow(clippy::too_many_arguments)]
fn ball(
    b: &mut Builder,
    c: V3,
    r: V3,
    mat: &str,
    ns: usize,
    nr: usize,
    m: Option<Mat4>,
    rnd: Option<f32>,
) {
    let th = linspace(0.05, PI - 0.05, nr);
    let angs: Vec<f32> = (0..ns).map(|i| i as f32 * PPL_TAU / ns as f32).collect();
    let mut rings = Vec::with_capacity(nr);
    for &t in &th {
        let mut row = Vec::with_capacity(ns);
        for &a in &angs {
            let mut q = [
                t.sin() * a.cos() * r[0],
                t.sin() * a.sin() * r[1],
                -t.cos() * r[2],
            ];
            if let Some(mm) = m {
                q = mm.dir(q);
            }
            row.push(add(c, q));
        }
        rings.push(row);
    }
    loft(b, &rings, mat, rnd, (true, true), true);
}

fn ball1(
    b: &mut Builder,
    c: V3,
    r: f32,
    mat: &str,
    ns: usize,
    nr: usize,
    m: Option<Mat4>,
    rnd: Option<f32>,
) {
    ball(b, c, [r, r, r], mat, ns, nr, m, rnd);
}

/// `soft`: pillow-like box with superellipse plan and rounded top/bottom.
#[allow(clippy::too_many_arguments)]
fn soft(
    b: &mut Builder,
    lo: V3,
    hi: V3,
    mat: &str,
    m: Option<Mat4>,
    r: f32,
    n: f32,
    ns: usize,
    rnd: Option<f32>,
) {
    let c = mul(add(lo, hi), 0.5);
    let h = mul(sub(hi, lo), 0.5);
    let f = |x: f32| sign0(x) * x.abs().powf(2.0 / n);
    let ts = [-1.0f32, -0.93, -0.6, 0.0, 0.6, 0.93, 1.0];
    let ss = [
        1.0 - r,
        1.0 - r * 0.35,
        1.0,
        1.02,
        1.0,
        1.0 - r * 0.35,
        1.0 - r,
    ];
    let mut rings = Vec::with_capacity(7);
    for (ti, &t) in ts.iter().enumerate() {
        let mut row = Vec::with_capacity(ns);
        for j in 0..ns {
            let a = j as f32 * PPL_TAU / ns as f32;
            let q = [
                ss[ti] * f(a.cos()) * h[0],
                ss[ti] * f(a.sin()) * h[1],
                t * h[2],
            ];
            let mut q = add(c, q);
            if let Some(mm) = m {
                q = mm.point(q);
            }
            row.push(q);
        }
        rings.push(row);
    }
    loft(b, &rings, mat, rnd, (true, true), true);
}

/// `bez`: P0 -> P1 -> P2 with rounded joints, `n` samples at even arc-length spacing.
fn bez(p0: V3, p1: V3, p2: V3, n: usize, k: f32) -> Vec<V3> {
    let a = add(p1, mul(sub(p0, p1), k));
    let c = add(p1, mul(sub(p2, p1), k));
    let t = linspace(0.0, 1.0, 7);
    let mut q = vec![p0];
    for &tt in &t {
        let s = 1.0 - tt;
        q.push(add(
            add(mul(a, s * s), mul(p1, 2.0 * tt * s)),
            mul(c, tt * tt),
        ));
    }
    q.push(p2);
    let mut s = vec![0.0f32; q.len()];
    for i in 1..q.len() {
        s[i] = s[i - 1] + len(sub(q[i], q[i - 1]));
    }
    let total = s[s.len() - 1];
    let params = linspace(0.0, total, n);
    let mut out = Vec::with_capacity(n);
    let xs = s.clone();
    let ys: [Vec<f32>; 3] = [
        q.iter().map(|v| v[0]).collect(),
        q.iter().map(|v| v[1]).collect(),
        q.iter().map(|v| v[2]).collect(),
    ];
    for &u in &params {
        out.push([
            interp(u, &xs, &ys[0]),
            interp(u, &xs, &ys[1]),
            interp(u, &xs, &ys[2]),
        ]);
    }
    out
}

// ================================================================ skeleton and poses

fn foot(ph: f32) -> ([f32; 2], f32, f32) {
    const DUTY: f32 = 0.60;
    const BALL: f32 = 0.135;
    const HEEL: f32 = -0.060;
    let stance = |p: f32| -> ([f32; 2], f32, f32) {
        let y = PPL_STRIDE * (DUTY / 2.0 - p) - 0.03;
        if p < 0.09 {
            let q = -20.0 * (1.0 - p / 0.09).powf(1.4);
            let a = q.to_radians();
            let h = 0.0 - HEEL;
            (
                [
                    y + HEEL + h * a.cos() + PPL_ANK * a.sin(),
                    PPL_ANK * a.cos() - h * a.sin(),
                ],
                q,
                0.0,
            )
        } else {
            let q = 60.0 * smoothstep(0.30, 0.66, p) / smoothstep(0.30, 0.66, 0.60);
            let a = q.to_radians();
            (
                [
                    y + BALL - BALL * a.cos() + PPL_ANK * a.sin(),
                    PPL_ANK * a.cos() + BALL * a.sin(),
                ],
                q,
                q.min(45.0),
            )
        }
    };
    let ph = ph.rem_euclid(1.0);
    if ph <= DUTY {
        return stance(ph);
    }
    let u = (ph - DUTY) / (1.0 - DUTY);
    let (a, qa, _) = stance(DUTY);
    let (b, qb, _) = stance(0.0);
    let w = smoothstep(0.0, 1.0, u) * 0.6 + u * 0.4;
    let extra = 0.045 * (PI * u).sin() - 0.02 * (PI * (1.0f32).min(u * 2.0)).sin();
    (
        [
            a[0] + (b[0] - a[0]) * w,
            a[1] + (b[1] - a[1]) * u.powf(0.8) + extra,
        ],
        qa + (qb - qa) * smoothstep(0.0, 0.85, u),
        45.0 * (1.0 - smoothstep(0.0, 0.3, u)),
    )
}

fn ik(h: V3, a: V3, pole: V3) -> (V3, V3) {
    let mut d = sub(a, h);
    let mut l = len(d);
    let m = PPL_THIGH + PPL_SHANK - 0.004;
    let mut aa = a;
    if l > m {
        aa = add(h, mul(d, m / l));
        l = m;
    }
    if l < 1e-9 {
        return (h, aa);
    }
    d = mul(sub(aa, h), 1.0 / l);
    let x = (l * l + PPL_THIGH * PPL_THIGH - PPL_SHANK * PPL_SHANK) / (2.0 * l);
    let mut p = sub(pole, mul(d, dot(pole, d)));
    let pl = len(p);
    if pl > 1e-9 {
        p = mul(p, 1.0 / pl);
    } else {
        p = [0.0, 0.0, 1.0];
    }
    (
        add(
            add(h, mul(d, x)),
            mul(p, (PPL_THIGH * PPL_THIGH - x * x).max(0.0).sqrt()),
        ),
        aa,
    )
}

#[derive(Clone, Copy, Debug, Default)]
struct ArmSet {
    gesture: bool,
    crossed: bool,
    pockets: bool,
    phone: bool,
    l: Option<[f32; 4]>,
    r: Option<[f32; 4]>,
    nod: Option<f32>,
}

impl ArmSet {
    fn merge(base: ArmSet, over: ArmSet) -> ArmSet {
        ArmSet {
            gesture: base.gesture || over.gesture,
            crossed: base.crossed || over.crossed,
            pockets: base.pockets || over.pockets,
            phone: base.phone || over.phone,
            l: over.l.or(base.l),
            r: over.r.or(base.r),
            nod: over.nod.or(base.nod),
        }
    }
}

fn ge() -> ArmSet {
    ArmSet {
        gesture: true,
        ..Default::default()
    }
}
fn ph_arm() -> ArmSet {
    ArmSet {
        phone: true,
        ..Default::default()
    }
}
fn cr() -> ArmSet {
    ArmSet {
        crossed: true,
        ..Default::default()
    }
}
fn pk() -> ArmSet {
    ArmSet {
        pockets: true,
        ..Default::default()
    }
}
fn arm_l(a: [f32; 4]) -> ArmSet {
    ArmSet {
        l: Some(a),
        ..Default::default()
    }
}
fn arm_r(a: [f32; 4]) -> ArmSet {
    ArmSet {
        r: Some(a),
        ..Default::default()
    }
}
fn arm_lr(l: [f32; 4], r: [f32; 4]) -> ArmSet {
    ArmSet {
        l: Some(l),
        r: Some(r),
        ..Default::default()
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Cast {
    f: f32,
    h: f32,
    top: &'static str,
    shw: f32,
    seed: f32,
    tie: bool,
    hair: &'static str,
    hat: Option<&'static str>,
    carry: (Option<&'static str>, Option<&'static str>),
    grip: [bool; 2],
    arms: ArmSet,
    idle_arms: ArmSet,
    alt_arms: ArmSet,
    hem: Option<f32>,
    them: Option<f32>,
    girth: f32,
    lean: f32,
    swing: f32,
    legs: &'static str,
    boot: f32,
    pack: Option<f32>,
    sling: i32,
    skirt: Option<f32>,
    flare: Option<f32>,
    scarf: bool,
    cup: bool,
    stroller: bool,
    suitcase: bool,
    dog: bool,
    glasses: bool,
    phone: bool,
    sole: &'static str,
    head: f32,
    look: f32,
    chin: f32,
    sway: f32,
    vee: Option<bool>,
}

fn cast_base(f: f32, h: f32, top: &'static str) -> Cast {
    Cast {
        f,
        h,
        top,
        shw: if f != 0.0 { 0.160 } else { 0.182 },
        seed: 0.0,
        tie: false,
        hair: "short",
        hat: None,
        carry: (None, None),
        grip: [false, false],
        arms: ArmSet::default(),
        idle_arms: ArmSet::default(),
        alt_arms: ArmSet::default(),
        hem: None,
        them: None,
        girth: 1.0,
        lean: 3.0,
        swing: 25.0,
        legs: "trouser",
        boot: 0.0,
        pack: None,
        sling: 0,
        skirt: None,
        flare: None,
        scarf: false,
        cup: false,
        stroller: false,
        suitcase: false,
        dog: false,
        glasses: false,
        phone: false,
        sole: "ppl_sole",
        head: 1.0,
        look: 0.0,
        chin: 0.0,
        sway: 1.0,
        vee: None,
    }
}

fn cast_table() -> Vec<Cast> {
    let mut c = Vec::with_capacity(16);
    // 0 — office man with briefcase
    let mut v = cast_base(0.0, 1.80, "blazer");
    v.seed = 20.6;
    v.tie = true;
    v.hair = "short";
    v.carry = (None, Some("brief"));
    v.grip = [false, true];
    v.arms = arm_r([0.35, 5.0, 12.0, 5.0]);
    v.idle_arms = ge();
    v.alt_arms = ph_arm();
    v.sole = "ppl_black";
    c.push(v);
    // 1 — long overcoat, closed umbrella
    let mut v = cast_base(0.0, 1.82, "coat");
    v.seed = 21.74;
    v.hem = Some(0.46);
    v.scarf = true;
    v.hair = "short";
    v.carry = (None, Some("umbrella"));
    v.grip = [false, true];
    v.arms = arm_r([0.5, 6.0, 14.0, 5.0]);
    v.idle_arms = pk();
    v.alt_arms = ge();
    v.girth = 1.06;
    c.push(v);
    // 2 — hoodie, backpack
    let mut v = cast_base(0.0, 1.77, "hoodie");
    v.seed = 18.39;
    v.legs = "jeans";
    v.hair = "curly";
    v.pack = Some(1.0);
    v.sole = "ppl_sole_white";
    v.idle_arms = ph_arm();
    v.alt_arms = pk();
    c.push(v);
    // 3 — T-shirt, looking at phone
    let mut v = cast_base(0.0, 1.75, "tee");
    v.seed = 21.25;
    v.legs = "jeans";
    v.hair = "crop";
    v.glasses = true;
    v.arms = arm_r([30.0, 4.0, 104.0, 24.0]);
    v.arms.nod = Some(-20.0);
    v.phone = true;
    v.grip = [false, true];
    v.idle_arms = ph_arm();
    v.alt_arms = ge();
    v.sole = "ppl_sole_white";
    c.push(v);
    // 4 — puffer, beanie, coffee
    let mut v = cast_base(0.0, 1.78, "puffer");
    v.seed = 22.46;
    v.legs = "jeans";
    v.hat = Some("beanie");
    v.hair = "crop";
    v.cup = true;
    v.arms = arm_r([14.0, 8.0, 96.0, 14.0]);
    v.grip = [false, true];
    v.idle_arms = pk();
    v.alt_arms = arm_r([24.0, 8.0, 104.0, 16.0]);
    v.boot = 0.06;
    v.girth = 1.05;
    c.push(v);
    // 5 — bomber, cap, paper bag
    let mut v = cast_base(0.0, 1.74, "jacket");
    v.seed = 22.18;
    v.legs = "trouser";
    v.hat = Some("cap");
    v.hair = "crop";
    v.carry = (Some("shop"), None);
    v.grip = [true, false];
    v.arms = arm_l([0.4, 8.0, 12.0, 5.0]);
    v.idle_arms = ge();
    v.alt_arms = cr();
    v.sole = "ppl_sole_white";
    v.girth = 1.14;
    c.push(v);
    // 6 — long coat, long hair, handbag
    let mut v = cast_base(1.0, 1.68, "coat");
    v.seed = 19.76;
    v.hem = Some(0.42);
    v.legs = "tights";
    v.hair = "long";
    v.sling = -1;
    v.boot = 0.20;
    v.idle_arms = ge();
    v.alt_arms = ph_arm();
    v.flare = Some(0.055);
    c.push(v);
    // 7 — blazer and pencil skirt
    let mut v = cast_base(1.0, 1.66, "blazer");
    v.seed = 20.62;
    v.them = Some(0.86);
    v.legs = "bare";
    v.skirt = Some(0.54);
    v.hair = "bun";
    v.sling = 1;
    v.idle_arms = ph_arm();
    v.alt_arms = cr();
    v.swing = 20.0;
    v.sole = "ppl_black";
    c.push(v);
    // 8 — summer dress, wide hat
    let mut v = cast_base(1.0, 1.67, "dress");
    v.seed = 21.69;
    v.hem = Some(0.40);
    v.legs = "bare";
    v.hair = "long";
    v.hat = Some("brim");
    v.flare = Some(0.11);
    v.carry = (None, Some("shop_w"));
    v.grip = [false, true];
    v.arms = arm_r([0.4, 8.0, 14.0, 5.0]);
    v.idle_arms = ge();
    v.alt_arms = pk();
    c.push(v);
    // 9 — short puffer, leggings, coffee
    let mut v = cast_base(1.0, 1.65, "puffer");
    v.seed = 20.55;
    v.legs = "slim";
    v.hair = "pony";
    v.cup = true;
    v.arms = arm_r([16.0, 8.0, 98.0, 16.0]);
    v.grip = [false, true];
    v.idle_arms = arm_r([22.0, 8.0, 102.0, 16.0]);
    v.alt_arms = ge();
    v.sole = "ppl_sole_white";
    v.them = Some(0.90);
    c.push(v);
    // 10 — shopping bags
    let mut v = cast_base(1.0, 1.63, "sweater");
    v.seed = 19.41;
    v.legs = "jeans";
    v.hair = "bob";
    v.carry = (Some("shop_acc"), Some("shop"));
    v.grip = [true, true];
    v.arms = arm_lr([0.35, 11.0, 10.0, 4.0], [0.35, 11.0, 10.0, 4.0]);
    v.idle_arms = ArmSet::default();
    v.alt_arms = pk();
    v.boot = 0.10;
    c.push(v);
    // 11 — old man, flat cap, stick
    let mut v = cast_base(0.0, 1.71, "jacket");
    v.seed = 22.97;
    v.hat = Some("flat");
    v.hair = "short";
    v.them = Some(0.80);
    v.carry = (None, Some("cane"));
    v.grip = [false, true];
    v.arms = arm_r([16.0, 8.0, 26.0, 4.0]);
    v.idle_arms = arm_r([14.0, 8.0, 26.0, 4.0]);
    v.alt_arms = arm_r([14.0, 8.0, 26.0, 4.0]);
    v.swing = 14.0;
    v.girth = 1.16;
    v.lean = 7.0;
    c.push(v);
    // 12 — child with school bag
    let mut v = cast_base(0.0, 1.22, "hoodie");
    v.seed = 16.54;
    v.legs = "jeans";
    v.hair = "short";
    v.pack = Some(0.86);
    v.head = 1.26;
    v.swing = 32.0;
    v.idle_arms = ge();
    v.alt_arms = pk();
    v.sole = "ppl_sole_white";
    c.push(v);
    // 13 — stroller
    let mut v = cast_base(1.0, 1.68, "jacket");
    v.seed = 19.76;
    v.legs = "jeans";
    v.hair = "pony";
    v.stroller = true;
    v.grip = [true, true];
    v.arms = arm_lr([16.0, 5.0, 62.0, 8.0], [16.0, 5.0, 62.0, 8.0]);
    v.idle_arms = ArmSet::default();
    v.alt_arms = ArmSet::default();
    v.sole = "ppl_sole_white";
    c.push(v);
    // 14 — dog walker
    let mut v = cast_base(0.0, 1.79, "sweater");
    v.seed = 20.53;
    v.legs = "jeans";
    v.hair = "short";
    v.dog = true;
    v.grip = [false, true];
    v.arms = arm_r([26.0, 10.0, 30.0, 0.0]);
    v.idle_arms = ArmSet::default();
    v.alt_arms = ArmSet::default();
    v.boot = 0.06;
    c.push(v);
    // 15 — suitcase
    let mut v = cast_base(1.0, 1.70, "coat");
    v.seed = 21.9;
    v.hem = Some(0.60);
    v.legs = "slim";
    v.hair = "bob";
    v.scarf = true;
    v.suitcase = true;
    v.grip = [false, true];
    v.arms = arm_r([-24.0, 9.0, 8.0, 0.0]);
    v.idle_arms = arm_r([-20.0, 9.0, 8.0, 0.0]);
    v.alt_arms = arm_r([-20.0, 9.0, 8.0, 0.0]);
    v.boot = 0.16;
    c.push(v);
    c
}

#[derive(Clone)]
struct Pose {
    kind: &'static str,
    mp: Mat4,
    mc: Mat4,
    mh: Mat4,
    legs: [(V3, V3, V3, f32, f32, f32); 2],
    arms: [(V3, V3, V3, Mat4, f32); 2],
}

#[allow(unused_assignments)]
fn pose(kind: &'static str, i: usize, v: &Cast) -> Pose {
    let mut x = [-0.062f32, 0.062];
    let mut feet = [([0.0f32; 2], 0.0f32, 0.0f32); 2];
    let yaw;
    let roll;
    let lat;
    let lean;
    let chest;
    let mut hz;
    let mut head = (0.0f32, 0.0f32);
    let mut arms = [[0.0f32; 4], [0.0f32; 4]];
    if kind == "walk" {
        let ph = i as f32 / PPL_NW as f32;
        let c = (PPL_TAU * ph).cos();
        let s = (PPL_TAU * ph).sin();
        feet = [foot(ph), foot(ph + 0.5)];
        x = [-0.062, 0.062];
        let bob = -0.022 * (2.0 * PPL_TAU * (ph - 0.02)).cos() - 0.004;
        yaw = -6.0 * c;
        roll = 3.5 * s * v.sway;
        lat = -0.018 * s * v.sway;
        lean = v.lean;
        chest = 9.0 * c;
        let arm = v.swing;
        arms = [
            [-arm * c - 3.0, 7.0, 22.0 + 14.0 * (-c).max(0.0), 12.0],
            [arm * c - 3.0, 7.0, 22.0 + 14.0 * c.max(0.0), 12.0],
        ];
        head = (2.0 * s, -4.0);
        hz = PPL_HZ + bob - 0.012;
        for (fi, &xx) in feet.iter().zip(x.iter()) {
            let _ = xx;
            let reach = ((PPL_THIGH + PPL_SHANK - 0.006).powi(2) - fi.0[0] * fi.0[0]).max(0.1);
            let h = fi.0[1] + reach.sqrt() + 0.03;
            hz = hz.min(h);
        }
    } else if kind == "sit" {
        let fx = i as f32;
        feet = [
            ([0.40 + 0.06 * fx, PPL_ANK], 0.0, 0.0),
            ([0.44 - 0.12 * fx, PPL_ANK], 0.0, 0.0),
        ];
        x = [-0.11, 0.11];
        yaw = 0.0;
        roll = 0.0;
        lat = 0.0;
        lean = if i == 0 { 6.0 } else { 14.0 };
        chest = 0.0;
        hz = 0.45 + 0.115;
        arms = [[38.0, 8.0, 48.0, 30.0], [42.0, 8.0, 46.0 + 40.0 * fx, 30.0]];
        head = (14.0 - 28.0 * fx, -12.0 - 14.0 * fx);
    } else {
        let k = ((i as f32 / (PPL_NI as f32 - 1.0) - 0.5) * PI).sin();
        let alt = kind == "alt";
        feet = [([0.03, PPL_ANK], 0.0, 0.0), ([-0.05, PPL_ANK], 0.0, 0.0)];
        x = [-0.105, 0.12];
        yaw = 2.0 * k;
        roll = 2.5 + 1.5 * k;
        lat = 0.018 + 0.012 * k;
        lean = 1.0;
        chest = 3.0 * k;
        hz = PPL_HZ - 0.012;
        head = (9.0 * k, -5.0);
        arms = [
            [2.0 + 2.0 * k, 8.0, 16.0, 14.0],
            [4.0 - 2.0 * k, 8.0, 18.0, 14.0],
        ];
        let w = ArmSet::merge(v.arms, if alt { v.alt_arms } else { v.idle_arms });
        if w.gesture {
            arms[1] = [24.0 + 12.0 * k, 12.0, 82.0 + 22.0 * k, 10.0 - 25.0 * k];
        }
        if w.crossed {
            arms = [[24.0, 4.0, 92.0, 62.0], [20.0, 4.0, 96.0, 66.0]];
        }
        if w.pockets {
            arms = [[-14.0, 16.0, 34.0, 22.0], [-14.0, 16.0, 34.0, 22.0]];
        }
        if w.phone {
            arms[1] = [30.0, 4.0, 108.0, 26.0];
            head = (3.0 * k, -24.0);
        }
    }
    let merged = if kind == "walk" || kind == "sit" {
        v.arms
    } else if kind == "alt" {
        ArmSet::merge(v.arms, v.alt_arms)
    } else {
        ArmSet::merge(v.arms, v.idle_arms)
    };
    if kind != "sit" {
        let hold = [merged.l, merged.r];
        for s in 0..2 {
            if let Some(h) = hold[s] {
                if !(kind == "alt" && merged.phone && s == 1) {
                    arms[s] = h;
                }
            }
        }
    }
    if let Some(nod) = merged.nod {
        head.1 = nod;
    }
    let cy = if kind == "sit" { -0.02 } else { 0.0 };
    let mp = Mat4::t(lat, cy, hz)
        .mul(Mat4::r(yaw, 2))
        .mul(Mat4::r(roll, 1))
        .mul(Mat4::t(0.0, 0.0, -PPL_HZ));
    let mc = Mat4::t(lat * 0.55, cy, hz - PPL_HZ)
        .mul(Mat4::t(0.0, 0.0, 1.0))
        .mul(Mat4::r(chest, 2))
        .mul(Mat4::r(-lean, 0))
        .mul(Mat4::r(-roll * 0.5, 1))
        .mul(Mat4::t(0.0, 0.0, -1.0));
    let nk = pt(mc, 0.0, -0.018, 1.49);
    let mh = Mat4::tv(nk)
        .mul(Mat4::r(head.0 + v.look, 2))
        .mul(Mat4::r(head.1 + v.chin, 0))
        .mul(Mat4::t(0.0, 0.018, -1.49));
    let mut legs = [(nk, nk, nk, 0.0, 0.0, 0.0); 2];
    for idx in 0..2 {
        let sd = if idx == 0 { -1.0 } else { 1.0 };
        let h = pt(mp, sd * PPL_HW, 0.0, PPL_HZ);
        let pole = [sd * 0.10, 1.0, if kind == "sit" { 1.4 } else { 0.12 }];
        let target = [
            x[idx],
            feet[idx].0[0] + if kind == "sit" { cy } else { 0.0 },
            feet[idx].0[1],
        ];
        let (k, a3) = ik(h, target, pole);
        legs[idx] = (h, k, a3, feet[idx].1, feet[idx].2, sd);
    }
    let mut parms = [(nk, nk, nk, Mat4::IDENTITY, 1.0); 2];
    let shw = v.shw;
    let shz = 1.405;
    for idx in 0..2 {
        let sd = if idx == 0 { -1.0 } else { 1.0 };
        let [a, ab, fl, inr] = arms[idx];
        let m = mc
            .mul(Mat4::t(sd * shw, -0.012, shz))
            .mul(Mat4::r(-sd * ab, 1))
            .mul(Mat4::r(a, 0));
        let e = pt(m, 0.0, 0.0, -0.285);
        let m2a = m.mul(Mat4::r(sd * inr, 2));
        let m2 = Mat4::tv(e).mul(rot_only(m2a)).mul(Mat4::r(fl, 0));
        let s0 = pt(m, 0.0, 0.0, 0.0);
        let w = pt(m2, 0.0, 0.0, -0.245);
        parms[idx] = (s0, e, w, m2, sd);
    }
    Pose {
        kind,
        mp,
        mc,
        mh,
        legs,
        arms: parms,
    }
}
// ================================================================ body surfaces

const PPL_Z: [f32; 14] = [
    0.780, 0.83, 0.90, 0.97, 1.05, 1.13, 1.22, 1.30, 1.37, 1.415, 1.445, 1.470, 1.495, 1.56,
];
const PPL_CY: [f32; 14] = [
    0.0, 0.0, -0.006, -0.004, 0.0, 0.002, 0.004, 0.004, 0.0, -0.008, -0.014, -0.018, -0.018, -0.010,
];
const PPL_RX: [f32; 14] = [
    0.110, 0.165, 0.176, 0.165, 0.150, 0.156, 0.170, 0.184, 0.188, 0.176, 0.140, 0.092, 0.062,
    0.056,
];
const PPL_RF: [f32; 14] = [
    0.085, 0.112, 0.118, 0.112, 0.104, 0.108, 0.116, 0.122, 0.108, 0.092, 0.076, 0.062, 0.054,
    0.052,
];
const PPL_RB: [f32; 14] = [
    0.090, 0.120, 0.132, 0.112, 0.096, 0.098, 0.108, 0.114, 0.106, 0.092, 0.076, 0.062, 0.054,
    0.052,
];

fn profile3(v: &Cast) -> ([f32; 14], [f32; 14], [f32; 14]) {
    let mut rx = PPL_RX;
    let mut rf = PPL_RF;
    let mut rb = PPL_RB;
    if v.f != 0.0 {
        let fx = [
            1.02, 1.06, 1.07, 1.0, 0.88, 0.88, 0.90, 0.90, 0.90, 0.90, 0.92, 0.9, 0.86, 0.84,
        ];
        let ff = [
            1.0, 1.0, 1.0, 0.95, 0.90, 0.93, 1.07, 1.14, 1.05, 0.96, 0.92, 0.9, 0.86, 0.84,
        ];
        let fb = [
            1.03, 1.08, 1.08, 1.0, 0.92, 0.9, 0.88, 0.88, 0.9, 0.92, 0.92, 0.9, 0.86, 0.84,
        ];
        for i in 0..14 {
            rx[i] *= fx[i];
            rf[i] *= ff[i];
            rb[i] *= fb[i];
        }
    }
    let g = v.girth;
    let gg = [
        0.8, 0.9, 1.0, 1.2, 1.4, 1.4, 1.2, 0.9, 0.7, 0.5, 0.3, 0.2, 0.2, 0.2,
    ];
    for i in 0..14 {
        let m = 1.0 + (g - 1.0) * gg[i];
        rx[i] *= m;
        rf[i] *= m;
        rb[i] *= m;
    }
    (rx, rf, rb)
}

fn skin(p: &Pose, q: &[V3]) -> Vec<V3> {
    q.iter()
        .map(|&pt0| {
            let w = smoothstep(0.96, 1.16, pt0[2]);
            let a = p.mp.point(pt0);
            let b = p.mc.point(pt0);
            lerp3(a, b, w)
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn torso_ring(
    v: &Cast,
    zs: &[f32],
    offs: &[Vec<f32>],
    ns: usize,
    ang: Option<&[f32]>,
) -> Vec<Vec<V3>> {
    let (rx, rf, rb) = profile3(v);
    let default_a: Vec<f32> = if ang.is_none() {
        (0..ns).map(|i| i as f32 * PPL_TAU / ns as f32).collect()
    } else {
        Vec::new()
    };
    let zx = &PPL_Z;
    let mut out = Vec::with_capacity(zs.len());
    for (row, &z) in zs.iter().enumerate() {
        let rxv = interp(z, zx, &rx);
        let rfv = interp(z, zx, &rf);
        let rbv = interp(z, zx, &rb);
        let cy = interp(z, zx, &PPL_CY);
        let aa: &[f32] = ang.unwrap_or(&default_a);
        let mut ring = Vec::with_capacity(aa.len());
        for (j, &a) in aa.iter().enumerate() {
            let c = a.cos();
            let s = a.sin();
            let e = 0.86f32;
            let sx = sign0(c) * c.abs().powf(e);
            let sy = sign0(s) * s.abs().powf(e);
            let off = offs[row][j.min(offs[row].len() - 1)];
            let y = cy + if s > 0.0 { rfv + off } else { rbv + off } * sy;
            ring.push([(rxv + off) * sx, y, z]);
        }
        out.push(ring);
    }
    out
}

fn rows_off(vals: &[f32], ns: usize) -> Vec<Vec<f32>> {
    vals.iter().map(|&v| vec![v; ns]).collect()
}

#[allow(clippy::too_many_arguments)]
fn torso(
    b: &mut Builder,
    p: &Pose,
    v: &Cast,
    mat: &str,
    hem: f32,
    top: f32,
    off: f32,
    puff: f32,
    ns: usize,
    fold: f32,
    seed: f32,
    rnd: Option<f32>,
) {
    let n = if puff != 0.0 { 26 } else { 15 };
    let zs = linspace(hem, top, n);
    let ang: Vec<f32> = (0..ns).map(|j| j as f32 * PPL_TAU / ns as f32).collect();
    let mut d = vec![vec![0.0f32; ns]; n];
    for i in 0..n {
        let z = zs[i];
        let o =
            off - off * 0.75 * smoothstep(top - 0.07, top, z) + 0.014 * smoothstep(1.06, 0.92, z);
        let fade = 1.0 - smoothstep(1.36, 1.44, z);
        for j in 0..ns {
            let a = ang[j];
            let mut val = o + fold
                * ((3.0 * a + z * 17.0 + seed).sin()
                    + 0.8 * (5.0 * a - z * 31.0 + seed * 3.0).sin())
                * fade;
            if puff != 0.0 {
                val += puff
                    * ((PI * (z - hem) / 0.078).sin().abs().powf(0.6) - 0.6)
                    * (1.0 - smoothstep(1.42, 1.46, z));
            }
            d[i][j] = val;
        }
    }
    let mut rings = Vec::with_capacity(n + 1);
    let mut d0 = d[0].clone();
    for x in &mut d0 {
        *x -= 0.012;
    }
    rings.extend(torso_ring(v, &zs[..1], &[d0], ns, None));
    rings.extend(torso_ring(v, &zs, &d, ns, None));
    let mut flat = Vec::new();
    for row in &rings {
        flat.extend_from_slice(row);
    }
    let skinned = skin(p, &flat);
    let mut srings = Vec::with_capacity(rings.len());
    let mut it = skinned.chunks(ns);
    while let Some(ch) = it.next() {
        srings.push(ch.to_vec());
    }
    loft(b, &srings, mat, rnd, (true, true), true);
}

#[allow(clippy::too_many_arguments)]
fn skirt(
    b: &mut Builder,
    p: &Pose,
    v: &Cast,
    mat: &str,
    ztop: f32,
    hem: f32,
    off: f32,
    flare: f32,
    ns: usize,
    fold: f32,
    kf: f32,
    seed: f32,
    rnd: Option<f32>,
) {
    let n = 12usize;
    let ts = linspace(0.0, 1.0, n);
    let z0: Vec<f32> = ts.iter().map(|&u| ztop + (hem - ztop) * u).collect();
    let ang: Vec<f32> = (0..ns).map(|j| j as f32 * PPL_TAU / ns as f32).collect();
    let nx: Vec<f32> = ang.iter().map(|a| a.cos()).collect();
    let ny: Vec<f32> = ang.iter().map(|a| a.sin()).collect();
    let mut out: Vec<Vec<V3>> = Vec::with_capacity(n);
    for (row, &u) in ts.iter().enumerate() {
        let z = z0[row];
        let o = off - 0.010 * (1.0 - smoothstep(0.10, 0.30, u));
        let base0 = torso_ring(v, &[z.max(0.84)], &[vec![o; ns]], ns, None);
        let mut base = skin(p, &base0[0]);
        for q in &mut base {
            q[2] += 0.0f32.min(z - 0.84);
        }
        let r = interp(u, &[0.0, 0.5, 1.0], &[0.112, 0.104, 0.082]) + off;
        let zz: f32 = base.iter().map(|q| q[2]).sum::<f32>() / ns as f32;
        let mut h = Vec::with_capacity(2);
        for leg in &p.legs {
            let (hh, kk, aa) = (leg.0, leg.1, leg.2);
            let (pp, qq) = if zz > kk[2] { (hh, kk) } else { (kk, aa) };
            let k = ((pp[2] - zz) / (pp[2] - qq[2]).max(1e-3)).clamp(0.0, 1.0);
            let cc = add(pp, mul(sub(qq, pp), k));
            let mut hv = Vec::with_capacity(ns);
            for j in 0..ns {
                hv.push([
                    cc[0] + nx[j] * r,
                    cc[1] + ny[j] * r,
                    nx[j] * cc[0] + ny[j] * cc[1],
                ]);
            }
            h.push(hv);
        }
        let mut hull = Vec::with_capacity(ns);
        for j in 0..ns {
            let pick = h[0][j][2] >= h[1][j][2];
            if pick {
                hull.push([h[0][j][0], h[0][j][1], base[j][2]]);
            } else {
                hull.push([h[1][j][0], h[1][j][1], base[j][2]]);
            }
        }
        for _ in 0..2 {
            let prev = hull.clone();
            for j in 0..ns {
                let jp = (j + ns - 1) % ns;
                let jn = (j + 1) % ns;
                hull[j][0] = (prev[jp][0] + 2.0 * prev[j][0] + prev[jn][0]) / 4.0;
                hull[j][1] = (prev[jp][1] + 2.0 * prev[j][1] + prev[jn][1]) / 4.0;
            }
        }
        let w = smoothstep(0.05, 0.55, u);
        let mut qrow = Vec::with_capacity(ns);
        for j in 0..ns {
            let mut q = lerp3(base[j], hull[j], w);
            q[2] = base[j][2];
            let f = flare * u.powf(1.2)
                + fold
                    * u
                    * ((kf * ang[j] + seed + 1.2 * u).sin()
                        + 0.6 * ((kf - 4.0) * ang[j] + seed * 2.0 - 2.0 * u).sin());
            qrow.push([q[0] + nx[j] * f, q[1] + ny[j] * f, q[2]]);
        }
        out.push(qrow);
    }
    let lo0 = out[n - 1].clone();
    let m = [
        lo0.iter().map(|q| q[0]).sum::<f32>() / ns as f32,
        lo0.iter().map(|q| q[1]).sum::<f32>() / ns as f32,
        lo0.iter().map(|q| q[2]).sum::<f32>() / ns as f32,
    ];
    let lo: Vec<V3> = lo0
        .iter()
        .map(|&q| {
            [
                m[0] + (q[0] - m[0]) * 0.90,
                m[1] + (q[1] - m[1]) * 0.90,
                m[2] + (q[2] - m[2]) * 0.90 + 0.03,
            ]
        })
        .collect();
    let mut rings = out;
    rings.push(lo);
    rings.reverse();
    loft(b, &rings, mat, rnd, (true, false), true);
}

const PPL_SK: [(f32, f32, f32, f32); 11] = [
    (1.508, 0.022, 0.070, 0.020),
    (1.522, 0.040, 0.084, -0.010),
    (1.545, 0.056, 0.090, -0.030),
    (1.575, 0.066, 0.0945, -0.062),
    (1.605, 0.0715, 0.0955, -0.084),
    (1.635, 0.0745, 0.0945, -0.094),
    (1.665, 0.076, 0.0930, -0.097),
    (1.695, 0.0735, 0.0875, -0.092),
    (1.720, 0.064, 0.073, -0.077),
    (1.740, 0.046, 0.050, -0.054),
    (1.752, 0.020, 0.020, -0.024),
];

fn skull(grow: f32, ns: usize, zs: Option<&[f32]>) -> (Vec<Vec<V3>>, Vec<f32>) {
    let default_z: Vec<f32> = PPL_SK.iter().map(|r| r.0).collect();
    let z = zs.unwrap_or(&default_z);
    let angs: Vec<f32> = (0..ns).map(|i| i as f32 * PPL_TAU / ns as f32).collect();
    let skz: Vec<f32> = PPL_SK.iter().map(|r| r.0).collect();
    let skrx: Vec<f32> = PPL_SK.iter().map(|r| r.1).collect();
    let skyf: Vec<f32> = PPL_SK.iter().map(|r| r.2).collect();
    let skyb: Vec<f32> = PPL_SK.iter().map(|r| r.3).collect();
    let mut q = Vec::with_capacity(z.len());
    for &zz in z {
        let rx = interp(zz, &skz, &skrx);
        let yf = interp(zz, &skz, &skyf);
        let yb = interp(zz, &skz, &skyb);
        let cy = if zz < 1.56 { yf * 0.45 } else { 0.0 };
        let mut row = Vec::with_capacity(ns);
        for &a in &angs {
            let c = a.cos();
            let s = a.sin();
            let y = if s > 0.0 {
                cy + (yf - cy + grow) * s
            } else {
                cy + (cy - yb + grow) * s
            };
            row.push([(rx + grow) * c, y, zz]);
        }
        q.push(row);
    }
    (q, angs)
}

fn head(b: &mut Builder, p: &Pose, v: &Cast) {
    let hs = v.head;
    let m =
        p.mh.mul(Mat4::t(0.0, 0.01, 1.50))
            .mul(Mat4::s(hs, hs, hs))
            .mul(Mat4::t(0.0, 0.0, -1.50));
    let neck = [
        pt(p.mc, 0.0, -0.022, 1.43),
        pt(p.mc, 0.0, -0.016, 1.49),
        pt(m, 0.0, -0.004, 1.545),
        pt(m, 0.0, 0.004, 1.575),
    ];
    limb(
        b,
        &neck,
        &[0.060, 0.052, 0.050, 0.048],
        &[0.060, 0.053, 0.054, 0.052],
        12,
        "ppl_skin",
        [1.0, 0.0, 0.0],
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    let (q, _) = skull(0.0, 14, None);
    let qf: Vec<V3> = q.iter().flatten().copied().collect();
    // regroup into rings for loft
    let qrings: Vec<Vec<V3>> = q.iter().map(|r| r.clone()).collect();
    let _ = qf;
    let skinned_rings: Vec<Vec<V3>> = qrings
        .iter()
        .map(|r| r.iter().map(|&pt0| m.point(pt0)).collect())
        .collect();
    loft(b, &skinned_rings, "ppl_skin", Some(0.5), (true, true), true);
    let nose_local = [
        [-0.013, 0.088, 1.588],
        [0.013, 0.088, 1.588],
        [0.0, 0.116, 1.592],
        [0.0, 0.090, 1.640],
    ];
    b.add(
        xf(m, &nose_local),
        vec![vec![0, 1, 2], vec![1, 3, 2], vec![3, 0, 2]],
        "ppl_skin",
        None,
        Some(0.5),
        true,
    );
    for s in [-1.0f32, 1.0] {
        ball(
            b,
            pt(m, s * 0.076, -0.006, 1.612),
            [0.010, 0.020, 0.031],
            "ppl_skin",
            7,
            5,
            Some(m),
            Some(0.5),
        );
    }
    let mouth = [
        [-0.026, 0.0945, 1.555],
        [0.026, 0.0945, 1.555],
        [0.024, 0.0955, 1.564],
        [-0.024, 0.0955, 1.564],
    ];
    b.add(
        xf(m, &mouth),
        vec![vec![0, 1, 2, 3]],
        if v.f != 0.0 { "ppl_red" } else { "ppl_leather" },
        None,
        Some(0.5),
        false,
    );
    let st = v.hair;
    let hat = v.hat;
    if st != "bald" {
        let zs = linspace(1.545, 1.748, 9);
        let th: f32 = match st {
            "short" => 0.011,
            "crop" => 0.006,
            "afro" => 0.050,
            "curly" => 0.030,
            _ => 0.019,
        };
        let (q0, angs) = skull(0.0, 16, Some(&zs));
        let mut q = q0;
        let mut g = vec![vec![0.0f32; 16]; zs.len()];
        for (ri, &z) in zs.iter().enumerate() {
            for (ci, &a) in angs.iter().enumerate() {
                let s_ = a.sin();
                let line = if th < 0.04 {
                    if s_ > 0.0 {
                        interp(
                            s_.abs(),
                            &[0.0, 0.35, 0.8, 1.0],
                            &[1.60, 1.645, 1.69, 1.695],
                        )
                    } else {
                        interp(-s_, &[0.0, 0.5, 1.0], &[1.60, 1.56, 1.535])
                    }
                } else if s_ > 0.0 {
                    interp(s_, &[0.0, 0.4, 1.0], &[1.60, 1.65, 1.695])
                } else {
                    1.55
                };
                let cov = smoothstep(-0.012, 0.010, z - line);
                let lump = 1.0
                    + (if st == "afro" || st == "curly" {
                        0.35
                    } else {
                        0.22
                    }) * (a * 5.0 + z * 60.0).sin()
                        * (z * 90.0 + a * 3.0).sin();
                g[ri][ci] = if cov > 0.0 {
                    -0.010 + cov * (0.010 + th * lump)
                } else {
                    -0.010
                };
                let nvec = [a.cos(), a.sin(), smoothstep(1.68, 1.75, z)];
                q[ri][ci] = add(q[ri][ci], mul(nvec, g[ri][ci]));
            }
        }
        let rings: Vec<Vec<V3>> = q
            .iter()
            .map(|r| r.iter().map(|&q0| m.point(q0)).collect())
            .collect();
        loft(b, &rings, "ppl_hair", Some(0.5), (true, true), true);
        ball(
            b,
            pt(m, 0.0, -0.006, 1.732),
            [0.052 + th, 0.062 + th, 0.016 + th * 0.75],
            "ppl_hair",
            12,
            6,
            Some(m),
            Some(0.5),
        );
    }
    if st == "long" || st == "bob" {
        let long = st == "long";
        let e = if long { 1.30 } else { 1.50 };
        let mut pvec: Vec<V3> = vec![
            pt(m, 0.0, -0.045, 1.70),
            pt(m, 0.0, -0.070, 1.62),
            pt(m, 0.0, -0.072, 1.54),
        ];
        if long {
            pvec.extend([
                pt(p.mc, 0.0, -0.098, 1.44),
                pt(p.mc, 0.0, -0.142, 1.36),
                pt(p.mc, 0.0, -0.142, e),
            ]);
        } else {
            pvec.push(pt(m, 0.0, -0.060, e));
        }
        let n = pvec.len();
        let u = linspace(0.0, 1.0, n);
        let uru: Vec<f32> = u
            .iter()
            .map(|&x| interp(x, &[0.0, 0.3, 0.7, 1.0], &[0.060, 0.088, 0.096, 0.060]))
            .collect();
        let urw: Vec<f32> = u
            .iter()
            .map(|&x| interp(x, &[0.0, 0.4, 1.0], &[0.04, 0.048, 0.018]))
            .collect();
        limb(
            b,
            &pvec,
            &uru,
            &urw,
            14,
            "ppl_hair",
            [1.0, 0.0, 0.0],
            Some(0.5),
            (true, true),
            0.06,
            1.0,
        );
        for s in [-1.0f32, 1.0] {
            let mut p2 = vec![
                pt(m, s * 0.070, -0.005, 1.69),
                pt(m, s * 0.086, 0.006, 1.62),
                pt(m, s * 0.084, 0.012, 1.55),
            ];
            let ru2: Vec<f32>;
            if long {
                p2.extend([
                    pt(p.mc, s * 0.085, 0.050, 1.43),
                    pt(p.mc, s * 0.080, 0.100, 1.36),
                ]);
                ru2 = vec![0.020, 0.026, 0.026, 0.030, 0.014];
            } else {
                p2.push(pt(m, s * 0.070, 0.016, 1.505));
                ru2 = vec![0.020, 0.026, 0.026, 0.030];
            }
            let rw2 = vec![0.034; p2.len()];
            limb(
                b,
                &p2,
                &ru2,
                &rw2,
                8,
                "ppl_hair",
                [1.0, 0.0, 0.0],
                Some(0.5),
                (true, true),
                0.08,
                0.0,
            );
        }
    }
    if st == "bun" {
        ball(
            b,
            pt(m, 0.0, -0.095, 1.735),
            [0.040, 0.038, 0.036],
            "ppl_hair",
            10,
            6,
            Some(m),
            Some(0.5),
        );
    }
    if st == "pony" {
        let pts = [
            pt(m, 0.0, -0.085, 1.69),
            pt(m, 0.0, -0.135, 1.695),
            pt(m, 0.01, -0.165, 1.62),
            pt(p.mc, 0.0, -0.175, 1.50),
            pt(p.mc, 0.0, -0.150, 1.40),
        ];
        limb(
            b,
            &pts,
            &[0.016, 0.026, 0.030, 0.026, 0.006],
            &[0.016, 0.026, 0.028, 0.022, 0.006],
            9,
            "ppl_hair",
            [1.0, 0.0, 0.0],
            Some(0.5),
            (true, true),
            0.08,
            0.0,
        );
    }
    if hat == Some("beanie") {
        let mut zs = vec![1.640, 1.642, 1.672, 1.675];
        zs.extend(linspace(1.70, 1.752, 6));
        let (mut q, _) = skull(0.016, 16, Some(&zs));
        let (q00, _) = skull(0.004, 16, Some(&[1.640]));
        q[0] = q00[0].clone();
        for ri in 3..q.len() {
            for p0 in &mut q[ri] {
                p0[0] *= 0.965;
                p0[1] *= 0.965;
            }
        }
        for ri in 1..3 {
            for p0 in &mut q[ri] {
                p0[0] *= 1.035;
                p0[1] *= 1.035;
            }
        }
        let dz = linspace(0.004, 0.028, 6);
        for ri in 4..q.len() {
            for p0 in &mut q[ri] {
                p0[2] += dz[ri - 4];
            }
        }
        let rings: Vec<Vec<V3>> = q
            .iter()
            .map(|r| r.iter().map(|&q0| m.point(q0)).collect())
            .collect();
        loft(b, &rings, "ppl_knit", None, (true, true), true);
        ball1(
            b,
            pt(m, 0.0, -0.01, 1.787),
            0.020,
            "ppl_knit",
            8,
            5,
            None,
            None,
        );
    }
    if hat == Some("cap") {
        let mut zs = vec![1.668];
        zs.extend(linspace(1.67, 1.752, 8));
        let (mut q, angs) = skull(0.015, 20, Some(&zs));
        for p0 in &mut q[0] {
            p0[0] *= 0.97;
            p0[1] *= 0.97;
        }
        let dz = linspace(0.0, 0.016, 7);
        for ri in 2..q.len() {
            for p0 in &mut q[ri] {
                p0[2] += dz[ri - 2];
            }
        }
        let _ = angs;
        let rings: Vec<Vec<V3>> = q
            .iter()
            .map(|r| r.iter().map(|&q0| m.point(q0)).collect())
            .collect();
        loft(b, &rings, "ppl_acc", Some(0.4), (true, true), true);
        let t = linspace(-1.05, 1.05, 11);
        let ipts: Vec<V3> = t
            .iter()
            .map(|&tt| [0.083 * tt.sin(), 0.100 * tt.cos() + 0.004, 1.678])
            .collect();
        let opts: Vec<V3> = t
            .iter()
            .map(|&tt| {
                [
                    0.088 * tt.sin(),
                    0.100 * tt.cos() + 0.078 * (tt * 0.95).cos().max(0.0).sqrt(),
                    1.668 - 0.022 * tt.abs().powi(2),
                ]
            })
            .collect();
        for (dz, flip) in [(0.004f32, false), (-0.004, true)] {
            let mut vv = Vec::with_capacity(22);
            for &q0 in &ipts {
                vv.push([q0[0], q0[1], q0[2] + dz]);
            }
            for &q0 in &opts {
                vv.push([q0[0], q0[1], q0[2] + dz]);
            }
            let mut faces = Vec::new();
            for k in 0..10usize {
                let mut f = vec![(k + 1) as u32, k as u32, (k + 11) as u32, (k + 12) as u32];
                if flip {
                    f.reverse();
                }
                faces.push(f);
            }
            b.add(xf(m, &vv), faces, "ppl_acc", None, Some(0.45), true);
        }
        ball1(
            b,
            pt(m, 0.0, -0.002, 1.772),
            0.009,
            "ppl_acc",
            7,
            4,
            None,
            None,
        );
    }
    if hat == Some("brim") || hat == Some("flat") {
        let a: Vec<f32> = (0..22).map(|i| i as f32 * PPL_TAU / 22.0).collect();
        let pr: Vec<(f32, f32)> = if hat == Some("brim") {
            vec![
                (0.105, 1.684),
                (0.162, 1.672),
                (0.164, 1.679),
                (0.108, 1.694),
                (0.103, 1.700),
                (0.099, 1.745),
                (0.090, 1.782),
                (0.060, 1.790),
                (0.020, 1.782),
            ]
        } else {
            vec![
                (0.094, 1.692),
                (0.114, 1.698),
                (0.124, 1.712),
                (0.112, 1.742),
                (0.070, 1.764),
                (0.020, 1.768),
            ]
        };
        let q: Vec<Vec<V3>> = pr
            .iter()
            .map(|&(r, z)| {
                a.iter()
                    .map(|&ang| {
                        [
                            r * 0.90 * ang.cos(),
                            r * 1.10 * ang.sin(),
                            z + if r > 0.12 {
                                0.010 * (2.0 * ang).cos()
                            } else {
                                0.0
                            },
                        ]
                    })
                    .collect()
            })
            .collect();
        let rings: Vec<Vec<V3>> = q
            .iter()
            .map(|row| row.iter().map(|&q0| m.point(q0)).collect())
            .collect();
        loft(b, &rings, "ppl_acc", Some(0.5), (true, true), true);
        if hat == Some("brim") {
            let pr2 = [
                (0.101, 1.695),
                (0.107, 1.697),
                (0.104, 1.722),
                (0.098, 1.724),
            ];
            let q2: Vec<Vec<V3>> = pr2
                .iter()
                .map(|&(r, z)| {
                    a.iter()
                        .map(|&ang| [r * 0.905 * ang.cos(), r * 1.105 * ang.sin(), z])
                        .collect()
                })
                .collect();
            let rings2: Vec<Vec<V3>> = q2
                .iter()
                .map(|row| row.iter().map(|&q0| m.point(q0)).collect())
                .collect();
            loft(b, &rings2, "ppl_black", Some(0.5), (true, true), true);
        }
    }
    if v.glasses {
        let gl = [
            [-0.064, 0.097, 1.630],
            [0.064, 0.097, 1.630],
            [0.062, 0.098, 1.606],
            [-0.062, 0.098, 1.606],
        ];
        b.add(
            xf(m, &gl),
            vec![vec![3, 2, 1, 0]],
            "ppl_black",
            None,
            Some(0.5),
            false,
        );
    }
}

fn hand(b: &mut Builder, m2: Mat4, wv: V3, sd: f32, grip: bool) -> V3 {
    let m = Mat4::tv(wv).mul(rot_only(m2));
    let c = if grip { 0.055 } else { 0.022 };
    let p = [
        pt(m, 0.0, 0.0, 0.015),
        pt(m, 0.0, 0.002, -0.03),
        pt(m, 0.0, 0.006, -0.075),
        pt(m, -sd * c * 0.4, 0.012, -0.115),
        pt(m, -sd * c, 0.016, -0.150 + c * 0.5),
        pt(m, -sd * c * 1.5, 0.018, -0.170 + c),
    ];
    limb(
        b,
        &p,
        &[0.020, 0.021, 0.022, 0.019, 0.016, 0.008],
        &[0.026, 0.036, 0.043, 0.040, 0.034, 0.018],
        8,
        "ppl_skin",
        m_col(m, 0),
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    let p2 = [
        pt(m, 0.0, 0.028, -0.03),
        pt(m, -sd * 0.010, 0.056, -0.062),
        pt(m, -sd * 0.022, 0.060, -0.092),
    ];
    limb(
        b,
        &p2,
        &[0.013, 0.012, 0.006],
        &[0.013, 0.012, 0.006],
        6,
        "ppl_skin",
        m_col(m, 0),
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    pt(m, -sd * 0.012, 0.010, -0.095)
}

fn shoe(b: &mut Builder, a3: V3, q: f32, tb: f32, sd: f32, v: &Cast) {
    let boot = v.boot;
    let m = Mat4::tv(a3)
        .mul(Mat4::r(-sd * 7.0, 2))
        .mul(Mat4::r(-q, 0))
        .mul(Mat4::t(0.0, 0.0, -PPL_ANK));
    let st = [
        (-0.068f32, 0.016f32, 0.050f32),
        (-0.057, 0.032, 0.083),
        (-0.030, 0.038, 0.102),
        (0.020, 0.040, 0.096),
        (0.065, 0.0425, 0.077),
        (0.115, 0.047, 0.058),
        (0.160, 0.044, 0.046),
        (0.192, 0.031, 0.036),
        (0.206, 0.012, 0.026),
    ];
    let angs: Vec<f32> = (0..10).map(|j| j as f32 * PPL_TAU / 10.0).collect();
    let mut qrings: Vec<Vec<V3>> = Vec::with_capacity(9);
    for &(sy, sw, sz) in &st {
        let mut row = Vec::with_capacity(10);
        for &ang in &angs {
            row.push([
                sw * ang.sin(),
                sy,
                0.016 + (sz - 0.016) * (0.5 + 0.5 * ang.cos()),
            ]);
        }
        qrings.push(row);
    }
    let mut lrings: Vec<Vec<V3>> = Vec::with_capacity(9);
    for &(sy, sw, _sz) in &st {
        let y = sy * 1.03;
        let w = sw * 1.07;
        lrings.push(vec![
            [-w, y, 0.0],
            [-w, y, 0.022],
            [w, y, 0.022],
            [w, y, 0.0],
        ]);
    }
    let bend = |rings: &[Vec<V3>]| -> Vec<Vec<V3>> {
        rings
            .iter()
            .map(|row| {
                row.iter()
                    .map(|&p0| {
                        let k = smoothstep(0.105, 0.150, p0[1]);
                        let r = tb.to_radians() * k;
                        let y = p0[1] - 0.125;
                        let z = p0[2];
                        if k > 0.0 {
                            [
                                p0[0],
                                0.125 + y * r.cos() - z * r.sin(),
                                y * r.sin() + z * r.cos(),
                            ]
                        } else {
                            p0
                        }
                    })
                    .collect()
            })
            .collect()
    };
    let bq: Vec<Vec<V3>> = bend(&qrings)
        .iter()
        .map(|row| row.iter().map(|&p0| m.point(p0)).collect())
        .collect();
    loft(b, &bq, "ppl_shoe", Some(0.5), (true, true), true);
    let bl: Vec<Vec<V3>> = bend(&lrings)
        .iter()
        .map(|row| row.iter().map(|&p0| m.point(p0)).collect())
        .collect();
    loft(b, &bl, v.sole, Some(0.5), (true, true), false);
    if boot != 0.0 {
        let pts = [
            pt(m, 0.0, -0.012, 0.06),
            pt(m, 0.0, -0.010, 0.12),
            pt(m, 0.0, -0.006, 0.12 + boot * 0.5),
            pt(m, 0.0, -0.004, 0.12 + boot),
        ];
        limb(
            b,
            &pts,
            &[0.040, 0.045, 0.052, 0.056],
            &[0.050, 0.050, 0.056, 0.060],
            12,
            "ppl_shoe",
            [1.0, 0.0, 0.0],
            Some(0.5),
            (true, true),
            0.0,
            0.0,
        );
    }
}

fn body(b: &mut Builder, p: &Pose, v: &Cast) -> [V3; 2] {
    let t = v.top;
    let e: f32 = match t {
        "shirt" => 0.006,
        "tee" => 0.005,
        "sweater" => 0.012,
        "hoodie" => 0.017,
        "jacket" => 0.018,
        "blazer" => 0.016,
        "puffer" => 0.030,
        "coat" => 0.022,
        "dress" => 0.006,
        _ => 0.010,
    };
    let mo = if t == "puffer" {
        "ppl_nylon"
    } else {
        "ppl_outer"
    };
    let sd_ = v.seed;
    // legs
    let kind = v.legs;
    let (le0, le1, le2): (f32, f32, f32) = match kind {
        "trouser" => (0.012, 0.020, 0.062),
        "jeans" => (0.008, 0.012, 0.050),
        "slim" => (0.003, 0.004, 0.038),
        "bare" => (0.0, 0.0, 0.032),
        "tights" => (0.001, 0.001, 0.033),
        _ => (0.012, 0.020, 0.062),
    };
    let lm = match kind {
        "bare" => "ppl_skin",
        "tights" => "ppl_bottom",
        _ => "ppl_bottom",
    };
    let ns = 10;
    if kind != "bare" {
        let top = if t != "coat" && t != "dress" {
            1.00
        } else {
            1.04
        };
        let z = linspace(0.79, top, 7);
        let offs = rows_off(&vec![0.001; 7], 18);
        let flat: Vec<V3> = torso_ring(v, &z, &offs, 18, None)
            .into_iter()
            .flatten()
            .collect();
        let sk = skin(p, &flat);
        let mut rings = Vec::new();
        for ch in sk.chunks(18) {
            rings.push(ch.to_vec());
        }
        loft(b, &rings, "ppl_bottom", Some(0.5), (true, true), true);
    }
    for leg in &p.legs {
        let (h, kk, aa, qleg, tbl, sd) = *leg;
        let k = 13usize;
        let p0 = add(h, [-sd * 0.004, 0.0, 0.03]);
        let p2 = add(
            aa,
            [
                0.0,
                -0.004,
                if kind == "trouser" || kind == "jeans" {
                    0.012
                } else {
                    0.0
                },
            ],
        );
        let pp = bez(p0, kk, p2, k, 0.22);
        let u = linspace(0.0, 1.0, k);
        let mut rr = Vec::with_capacity(k);
        for (j, &uj) in u.iter().enumerate() {
            let base = interp(
                uj,
                &[0.0, 0.12, 0.30, 0.48, 0.56, 0.68, 0.80, 1.0],
                &[
                    0.090,
                    0.088,
                    0.076,
                    0.060,
                    0.057,
                    0.058,
                    0.047,
                    if kind == "trouser" || kind == "jeans" {
                        le2
                    } else {
                        0.034
                    },
                ],
            ) * (1.0 + (v.girth - 1.0) * 0.5);
            let adj = interp(
                uj,
                &[0.0, 0.10, 0.26, 0.5, 0.85, 1.0],
                &[
                    -0.020,
                    -0.006,
                    le0,
                    le0,
                    le1,
                    if kind != "trouser" { 0.0 } else { 0.004 },
                ],
            );
            let mut val = base + adj;
            if (kind == "trouser" || kind == "jeans") && j >= k - 3 {
                let addv = [0.002, 0.006, 0.0][j - (k - 3)] * if sd > 0.0 { 1.0 } else { 0.8 };
                val += addv;
            }
            rr.push(val);
        }
        let ru: Vec<f32> = rr.iter().map(|&x| x * 0.95).collect();
        let rw: Vec<f32> = rr.iter().map(|&x| x * 1.05).collect();
        let fold = if kind == "trouser" {
            0.035
        } else if kind == "jeans" {
            0.025
        } else {
            0.0
        };
        limb(
            b,
            &pp,
            &ru,
            &rw,
            ns,
            lm,
            [1.0, 0.0, 0.0],
            Some(0.5),
            (true, true),
            fold,
            sd * 2.0 + sd_,
        );
        shoe(b, aa, qleg, tbl, sd, v);
    }
    if let Some(hem) = v.skirt {
        skirt(
            b,
            p,
            v,
            "ppl_bottom",
            1.04,
            hem,
            0.010,
            v.flare.unwrap_or(0.03),
            22,
            0.012,
            8.0,
            sd_,
            Some(0.5),
        );
    }
    if t == "dress" {
        skirt(
            b,
            p,
            v,
            mo,
            1.08,
            v.hem.unwrap_or(0.50),
            0.008,
            v.flare.unwrap_or(0.05),
            22,
            0.012,
            9.0,
            sd_,
            Some(0.5),
        );
    }
    if t == "coat" {
        skirt(
            b,
            p,
            v,
            mo,
            1.06,
            v.hem.unwrap_or(0.50),
            e + 0.002,
            v.flare.unwrap_or(0.035),
            22,
            0.010,
            7.0,
            sd_,
            Some(0.5),
        );
    }
    // torso
    let base_hem: f32 = match t {
        "shirt" => 0.86,
        "tee" => 0.87,
        "sweater" => 0.875,
        "hoodie" => 0.865,
        "jacket" => 0.85,
        "blazer" => 0.80,
        "puffer" => 0.83,
        "coat" => 0.955,
        "dress" => 0.965,
        _ => 0.86,
    };
    let hem = v.them.unwrap_or(base_hem);
    torso(
        b,
        p,
        v,
        mo,
        hem,
        1.478,
        e,
        if t == "puffer" { 0.010 } else { 0.0 },
        18,
        0.0035,
        sd_,
        Some(0.5),
    );
    let vee = v.vee.unwrap_or(matches!(t, "blazer" | "coat" | "jacket"));
    if vee {
        let z = linspace(if t == "blazer" { 1.20 } else { 1.30 }, 1.476, 7);
        let u = linspace(0.0, 1.0, 7);
        let wd: Vec<f32> = u.iter().map(|&uu| 0.004 + 0.050 * uu.powf(1.3)).collect();
        let grid_a: Vec<f32> = linspace(1.0, -1.0, 7);
        let mut q = Vec::with_capacity(49);
        for i in 0..7 {
            let arow: Vec<f32> = grid_a
                .iter()
                .map(|&g| PI / 2.0 + (wd[i] / 0.13) * g)
                .collect();
            let offv = e * (1.0 - 0.75 * smoothstep(1.41, 1.478, z[i])) + 0.004;
            let ring = torso_ring(v, &z[i..i + 1], &[vec![offv; 7]], 0, Some(&arow));
            q.extend_from_slice(&ring[0]);
        }
        let sk = skin(p, &q);
        let mut faces = Vec::with_capacity(36);
        for ri in 0..6 {
            for cj in 0..6 {
                let idx = (ri * 7 + cj) as u32;
                faces.push(vec![idx + 7, idx + 8, idx + 1, idx]);
            }
        }
        b.add(sk, faces, "ppl_inner", None, Some(0.3), true);
        for s in [-1.0f32, 1.0] {
            let mut q = Vec::with_capacity(14);
            for i in 0..7 {
                let col: Vec<f32> = [
                    PI / 2.0 - s * (wd[i] / 0.13 - 0.02),
                    PI / 2.0 - s * (wd[i] / 0.13 + 0.10 + 0.34 * u[i] * (1.0 - 0.45 * u[i])),
                ]
                .to_vec();
                let offv = e * (1.0 - 0.75 * smoothstep(1.41, 1.478, z[i])) + 0.010;
                let ring = torso_ring(v, &z[i..i + 1], &[vec![offv; 2]], 0, Some(&col));
                q.extend_from_slice(&ring[0]);
            }
            let sk = skin(p, &q);
            let mut faces = Vec::with_capacity(6);
            for i in 0..6usize {
                let base = i * 2;
                let mut f = vec![
                    base as u32,
                    (base + 1) as u32,
                    (base + 3) as u32,
                    (base + 2) as u32,
                ];
                if s < 0.0 {
                    f.reverse();
                }
                faces.push(f);
            }
            b.add(sk, faces, mo, None, Some(0.72), false);
        }
        if v.tie {
            let tw = [0.13f32, 0.17, 0.17, 0.15, 0.13, 0.11, 0.15];
            let mut q = Vec::with_capacity(14);
            for i in 0..7 {
                let col = [PI / 2.0 + tw[i], PI / 2.0 - tw[i]];
                let offv = e * 0.5 + 0.010;
                let ring = torso_ring(v, &z[i..i + 1], &[vec![offv; 2]], 0, Some(&col));
                q.extend_from_slice(&ring[0]);
            }
            let sk = skin(p, &q);
            let mut faces = Vec::new();
            for i in 0..6usize {
                let base = i * 2;
                faces.push(vec![
                    (base + 2) as u32,
                    (base + 3) as u32,
                    (base + 1) as u32,
                    base as u32,
                ]);
            }
            b.add(sk, faces, "ppl_acc", None, Some(0.5), false);
        }
    }
    if matches!(t, "blazer" | "coat" | "jacket" | "shirt" | "puffer") {
        let a = linspace(PI / 2.0 + 0.55, PI / 2.0 - 0.55 + PPL_TAU, 17);
        let hh = if t == "puffer" {
            0.075
        } else if t == "shirt" {
            0.030
        } else {
            0.045
        };
        let rfac = if t == "puffer" { 1.14 } else { 1.0 };
        let r0 = [0.070 * rfac, 0.060 * rfac];
        let cr = |r: f32, zz: f32| -> Vec<V3> {
            a.iter()
                .map(|&ang| {
                    [
                        r * r0[0] * ang.cos(),
                        -0.016 + r * r0[1] * ang.sin(),
                        zz - 0.022 * if ang.sin() > 0.0 { ang.sin() } else { 0.0 },
                    ]
                })
                .collect()
        };
        let mut q = Vec::with_capacity(68);
        q.extend(cr(1.10, 1.462));
        q.extend(cr(1.22, 1.462 + hh));
        q.extend(cr(1.06, 1.466 + hh));
        q.extend(cr(0.96, 1.47));
        let qw = xf(p.mc, &q);
        let k: Vec<u32> = (0..16).collect();
        for j in 0..3usize {
            let mut faces = Vec::with_capacity(16);
            for &kk in &k {
                let b0 = (kk as usize) + j * 17;
                faces.push(vec![
                    b0 as u32,
                    (b0 + 1) as u32,
                    (b0 + 18) as u32,
                    (b0 + 17) as u32,
                ]);
            }
            b.add(qw.clone(), faces, mo, None, Some(0.6), true);
        }
    }
    if t == "hoodie" {
        let a = linspace(-2.75, -0.39, 9);
        let c: Vec<V3> = a
            .iter()
            .map(|&q| {
                pt(
                    p.mc,
                    0.088 * q.cos(),
                    -0.020 + 0.092 * q.sin(),
                    1.462 - 0.020 * q.sin().abs() + 0.016,
                )
            })
            .collect();
        let u = linspace(0.0, 1.0, 9);
        let ru: Vec<f32> = u
            .iter()
            .map(|&x| interp(x, &[0.0, 0.5, 1.0], &[0.016, 0.052, 0.016]))
            .collect();
        let rw: Vec<f32> = u
            .iter()
            .map(|&x| interp(x, &[0.0, 0.5, 1.0], &[0.018, 0.036, 0.018]))
            .collect();
        limb(
            b,
            &c,
            &ru,
            &rw,
            9,
            mo,
            [0.0, 0.0, 1.0],
            Some(0.6),
            (true, true),
            0.05,
            0.0,
        );
    }
    if v.scarf {
        let qs = linspace(0.0, PPL_TAU, 15);
        let c: Vec<V3> = qs
            .iter()
            .map(|&q| {
                pt(
                    p.mc,
                    0.074 * q.cos(),
                    -0.012 + 0.072 * q.sin(),
                    1.492 - 0.020 * q.sin(),
                )
            })
            .collect();
        limb(
            b,
            &c,
            &[0.030],
            &[0.028],
            8,
            "ppl_knit",
            [0.0, 0.0, 1.0],
            Some(0.5),
            (true, true),
            0.10,
            0.0,
        );
        let c2 = [
            pt(p.mc, 0.045, 0.075, 1.46),
            pt(p.mc, 0.050, 0.125 + e, 1.36),
            pt(p.mc, 0.052, 0.135 + e, 1.24),
            pt(p.mc, 0.055, 0.130 + e, 1.12),
        ];
        limb(
            b,
            &c2,
            &[0.050],
            &[0.012],
            8,
            "ppl_knit",
            [1.0, 0.0, 0.0],
            Some(0.5),
            (true, true),
            0.08,
            0.0,
        );
    }
    // arms
    let mut hands = [[0.0f32; 3]; 2];
    for (i, arm) in p.arms.iter().enumerate() {
        let (s0, ept, wpt, m2, sd) = *arm;
        let short = t == "tee";
        let inn = pt(p.mc, sd * (v.shw - 0.060), -0.014, 1.432);
        let bezp = bez(add(s0, mul(sub(ept, s0), 0.16)), ept, wpt, 10, 0.25);
        let mut pv: Vec<V3> = vec![inn, pt(p.mc, sd * (v.shw - 0.006), -0.012, 1.420)];
        pv.extend_from_slice(&bezp);
        let base_raw = [
            0.048, 0.058, 0.056, 0.051, 0.047, 0.045, 0.0435, 0.042, 0.040, 0.036, 0.031, 0.027,
        ];
        let base: Vec<f32> = base_raw.iter().map(|&x| x * (1.0 - 0.10 * v.f)).collect();
        if short {
            let b88: Vec<f32> = base.iter().map(|&x| x * 0.88).collect();
            limb(
                b,
                &pv,
                &b88,
                &b88,
                10,
                "ppl_skin",
                m_col(m2, 0),
                Some(0.5),
                (true, true),
                0.0,
                0.0,
            );
            let mut qv: Vec<V3> = pv[..2].to_vec();
            qv.extend_from_slice(&bezp[..4]);
            let lin = linspace(0.004, 0.012, 6);
            let rr: Vec<f32> = (0..6).map(|j| base[j] + lin[j]).collect();
            limb(
                b,
                &qv,
                &rr,
                &rr,
                10,
                mo,
                m_col(m2, 0),
                Some(0.5),
                (true, true),
                0.03,
                0.0,
            );
        } else {
            let lin = linspace(0.75, 1.0, 12);
            let mut rr: Vec<f32> = (0..12)
                .map(|j| base[j] + e * lin[j] * if j < 2 { 0.8 } else { 1.0 })
                .collect();
            let mut pv2 = pv.clone();
            if t == "puffer" {
                let xin = linspace(0.0, 11.0, 24);
                let xsrc: Vec<f32> = (0..12).map(|j| j as f32).collect();
                let npv: Vec<Vec<f32>> = (0..3)
                    .map(|q| {
                        let ys: Vec<f32> = pv.iter().map(|v0| v0[q]).collect();
                        xin.iter()
                            .map(|&x| interp(x, &xsrc, &ys))
                            .collect::<Vec<f32>>()
                    })
                    .collect();
                let mut p2 = vec![[0.0f32; 3]; 24];
                for j in 0..24 {
                    p2[j] = [npv[0][j], npv[1][j], npv[2][j]];
                }
                let rbase: Vec<f32> = xin.iter().map(|&x| interp(x, &xsrc, &rr)).collect();
                let pat = [1.0, -0.4, 0.6];
                rr = rbase
                    .iter()
                    .enumerate()
                    .map(|(j, &x)| x + 0.009 * pat[j % 3])
                    .collect();
                rr[23] = 0.032;
                pv2 = p2;
            }
            limb(
                b,
                &pv2,
                &rr,
                &rr,
                10,
                mo,
                m_col(m2, 0),
                Some(0.5),
                (true, true),
                if t == "puffer" { 0.01 } else { 0.045 },
                sd + sd_,
            );
        }
        let pk = p.kind != "walk"
            && p.kind != "sit"
            && if p.kind == "alt" {
                v.alt_arms.pockets
            } else {
                v.idle_arms.pockets
            };
        hands[i] = if pk {
            wpt
        } else {
            hand(b, m2, wpt, sd, v.grip[i])
        };
    }
    head(b, p, v);
    hands
}

// ================================================================ carried things

fn backpack(b: &mut Builder, p: &Pose, _v: &Cast, s: f32) {
    let m = p.mc;
    let e = 0.03f32;
    let y = -0.115 - e;
    soft(
        b,
        [-0.155 * s, y - 0.165 * s, 1.43 - 0.44 * s],
        [0.155 * s, y + 0.010, 1.43],
        "ppl_acc",
        Some(m),
        0.30,
        4.0,
        18,
        Some(0.5),
    );
    soft(
        b,
        [-0.12 * s, y - 0.215 * s, 1.43 - 0.41 * s],
        [0.12 * s, y - 0.14 * s, 1.43 - 0.19 * s],
        "ppl_acc",
        Some(m),
        0.3,
        4.0,
        14,
        Some(0.7),
    );
    b.tube(
        &[
            pt(m, -0.03, y - 0.05, 1.425),
            pt(m, -0.02, y - 0.05, 1.465),
            pt(m, 0.02, y - 0.05, 1.465),
            pt(m, 0.03, y - 0.05, 1.425),
        ],
        0.006,
        "ppl_black",
        5,
        None,
        true,
        None,
    );
    for k in [-1.0f32, 1.0] {
        let pts = [
            pt(m, k * 0.085, y + 0.01, 1.40),
            pt(m, k * 0.098, -0.06, 1.475),
            pt(m, k * 0.105, 0.03, 1.468),
            pt(m, k * 0.118, 0.125, 1.38),
            pt(m, k * 0.135, 0.135, 1.26),
            pt(m, k * 0.170, 0.02, 1.12),
            pt(m, k * 0.14, y + 0.02, 1.05),
        ];
        limb(
            b,
            &pts,
            &[0.022],
            &[0.007],
            6,
            "ppl_black",
            [1.0, 0.0, 0.0],
            Some(0.3),
            (true, true),
            0.0,
            0.0,
        );
    }
}

fn sling(b: &mut Builder, p: &Pose, v: &Cast, sd: f32, drop: f32) {
    let m = p.mc;
    let x = sd * (v.shw + 0.045);
    let z = 1.40 - drop;
    let size = (0.15f32, 0.055f32, 0.11f32);
    soft(
        b,
        [x - size.1, -size.0 - 0.02, z - size.2 * 2.0],
        [x + size.1, size.0 - 0.02, z],
        "ppl_acc",
        Some(m),
        0.25,
        4.0,
        14,
        Some(0.5),
    );
    let pts = [
        [x + sd * (size.1 + 0.004), -size.0 * 0.9, z - 0.02],
        [x + sd * (size.1 + 0.004), size.0 * 0.82, z - 0.02],
        [x + sd * (size.1 + 0.004), size.0 * 0.7, z - size.2],
        [x + sd * (size.1 + 0.004), -size.0 * 0.75, z - size.2],
    ];
    let mut f: Vec<u32> = vec![0, 1, 2, 3];
    if sd < 0.0 {
        f.reverse();
    }
    b.add(xf(m, &pts), vec![f], "ppl_acc", None, Some(0.7), false);
    b.cyl(
        pt(m, x + sd * (size.1 + 0.003), 0.0, z - size.2 * 0.95),
        pt(m, x + sd * (size.1 + 0.010), 0.0, z - size.2 * 0.95),
        0.012,
        "ppl_metal",
        8,
        None,
        true,
        None,
        true,
    );
    let p2 = [
        pt(m, x, -0.13, z - 0.01),
        pt(m, x - sd * 0.045, -0.065, 1.36),
        pt(m, sd * (v.shw - 0.045), -0.015, 1.476),
        pt(m, x - sd * 0.035, 0.055, 1.36),
        pt(m, x, 0.11, z - 0.01),
    ];
    limb(
        b,
        &p2,
        &[0.012],
        &[0.005],
        5,
        "ppl_black",
        [1.0, 0.0, 0.0],
        Some(0.4),
        (true, true),
        0.0,
        0.0,
    );
}

fn carry(b: &mut Builder, h: V3, kind: &str, ph: f32, sd: f32, yaw: f32) {
    let sw = 7.0 * (PPL_TAU * ph + if sd > 0.0 { 0.0 } else { PI }).sin();
    let mut m = Mat4::tv(h).mul(Mat4::r(sw, 0)).mul(Mat4::r(yaw, 2));
    if matches!(kind, "shop" | "shop_w" | "shop_acc") {
        let mt = match kind {
            "shop" => "ppl_kraft",
            "shop_w" => "ppl_white",
            _ => "ppl_acc",
        };
        m = m.mul(Mat4::t(sd * 0.03, 0.0, 0.0));
        let (w, d, z0, z1) = (0.060f32, 0.155f32, -0.47f32, -0.14f32);
        let v = [
            [-w, -d, z0],
            [w, -d, z0],
            [w, d, z0],
            [-w, d, z0],
            [-w * 0.7, -d * 1.04, z1],
            [w * 0.7, -d * 1.04, z1],
            [w * 0.7, d * 1.04, z1],
            [-w * 0.7, d * 1.04, z1],
            [0.0, -d * 0.96, z1 - 0.10],
            [0.0, d * 0.96, z1 - 0.10],
        ];
        b.add(
            xf(m, &v),
            vec![vec![0, 3, 2, 1], vec![1, 2, 6, 5], vec![3, 0, 4, 7]],
            mt,
            None,
            Some(0.5),
            false,
        );
        b.add(
            xf(m, &v),
            vec![
                vec![0, 1, 8],
                vec![1, 5, 8],
                vec![5, 4, 8],
                vec![4, 0, 8],
                vec![2, 3, 9],
                vec![3, 7, 9],
                vec![7, 6, 9],
                vec![6, 2, 9],
            ],
            mt,
            None,
            Some(0.42),
            false,
        );
        let mut v2 = Vec::new();
        for p0 in &v {
            v2.push([p0[0] * 0.9, p0[1] * 0.95, p0[2] - 0.03]);
        }
        b.add(
            xf(m, &v2),
            vec![vec![4, 5, 6, 7]],
            "ppl_white",
            None,
            Some(0.5),
            false,
        );
        let side = [
            [sd * (w + 0.002), -d * 0.5, -0.38],
            [sd * (w + 0.002), d * 0.5, -0.38],
            [sd * (w * 0.86 + 0.002), d * 0.5, -0.26],
            [sd * (w * 0.86 + 0.002), -d * 0.5, -0.26],
        ];
        let mut f = vec![0, 1, 2, 3];
        if sd < 0.0 {
            f.reverse();
        }
        b.add(
            xf(m, &side),
            vec![f],
            if kind != "shop_acc" {
                "ppl_acc"
            } else {
                "ppl_white"
            },
            None,
            Some(0.5),
            false,
        );
        for s in [-1.0f32, 1.0] {
            let tube = [
                pt(m, s * w * 0.7, -0.06, z1),
                pt(m, s * 0.008, -0.03, -0.008),
                pt(m, s * 0.008, 0.03, -0.008),
                pt(m, s * w * 0.7, 0.06, z1),
            ];
            b.tube(&tube, 0.004, "ppl_black", 4, None, true, None);
        }
    }
    if kind == "brief" {
        soft(
            b,
            [-0.045, -0.20, -0.36],
            [0.045, 0.20, -0.07],
            "ppl_leather",
            Some(m),
            0.10,
            8.0,
            16,
            Some(0.5),
        );
        b.tube(
            &[
                pt(m, 0.0, -0.07, -0.08),
                pt(m, 0.0, -0.055, 0.0),
                pt(m, 0.0, 0.055, 0.0),
                pt(m, 0.0, 0.07, -0.08),
            ],
            0.009,
            "ppl_leather",
            6,
            None,
            true,
            None,
        );
        b.boxm(
            [-0.047, -0.20, -0.15],
            [0.047, 0.20, -0.143],
            "ppl_black",
            0.0,
            Some(m),
            None,
            "",
        );
    }
    if kind == "umbrella" {
        b.tube(
            &[
                pt(m, 0.0, 0.05, -0.02),
                pt(m, 0.0, 0.05, 0.03),
                pt(m, 0.0, -0.01, 0.03),
                pt(m, 0.0, 0.0, -0.06),
            ],
            0.009,
            "ppl_leather",
            6,
            None,
            true,
            None,
        );
        let zs = [-0.04f32, -0.10, -0.22, -0.45, -0.66, -0.74];
        let pts: Vec<V3> = zs.iter().map(|&z| pt(m, 0.0, 0.0, z)).collect();
        limb(
            b,
            &pts,
            &[0.010, 0.020, 0.034, 0.027, 0.012, 0.004],
            &[0.010, 0.020, 0.034, 0.027, 0.012, 0.004],
            10,
            "ppl_acc",
            [1.0, 0.0, 0.0],
            None,
            (true, true),
            0.10,
            0.0,
        );
        b.cyl(
            pt(m, 0.0, 0.0, -0.73),
            pt(m, 0.0, 0.0, -0.80),
            0.004,
            "ppl_metal",
            5,
            None,
            true,
            None,
            true,
        );
    }
    if kind == "cane" {
        b.cyl(
            pt(m, 0.0, 0.0, 0.02),
            [h[0], h[1] + 0.02, 0.012],
            0.011,
            "ppl_leather",
            7,
            None,
            true,
            None,
            true,
        );
        b.tube(
            &[pt(m, 0.0, -0.045, 0.025), pt(m, 0.0, 0.06, 0.03)],
            0.013,
            "ppl_leather",
            6,
            None,
            true,
            None,
        );
    }
}

fn cup(b: &mut Builder, h: V3, _m2: Mat4) {
    let u = [0.0f32, 0.0, 1.0];
    let q = add(h, [0.0, 0.012, -0.035]);
    b.cyl(
        q,
        add(q, mul(u, 0.115)),
        0.028,
        "ppl_white",
        12,
        Some(0.038),
        true,
        None,
        true,
    );
    b.cyl(
        add(q, mul(u, 0.03)),
        add(q, mul(u, 0.08)),
        0.0325,
        "ppl_kraft",
        12,
        Some(0.037),
        false,
        None,
        true,
    );
    b.cyl(
        add(q, mul(u, 0.115)),
        add(q, mul(u, 0.127)),
        0.040,
        "ppl_black",
        12,
        Some(0.036),
        true,
        None,
        true,
    );
}

fn phone(b: &mut Builder, p: &Pose, h: V3) {
    let f = pt(p.mh, 0.0, 0.07, 1.63);
    let n = norm(sub(f, h));
    let (m, _) = frame(add(h, mul(n, 0.012)), add(h, mul(n, 0.1)), [0.0, 0.0, 1.0]);
    b.boxm(
        [-0.037, -0.055, 0.0],
        [0.037, 0.095, 0.008],
        "ppl_black",
        0.002,
        Some(m),
        Some(0.5),
        "",
    );
    let pts = [
        pt(m, -0.033, -0.050, 0.0085),
        pt(m, 0.033, -0.050, 0.0085),
        pt(m, 0.033, 0.090, 0.0085),
        pt(m, -0.033, 0.090, 0.0085),
    ];
    b.add(
        pts.to_vec(),
        vec![vec![0, 1, 2, 3]],
        "ppl_screen",
        None,
        Some(0.5),
        false,
    );
}

fn wheel(b: &mut Builder, c: V3, r: f32, w: f32, m: Mat4) {
    b.cyl(
        pt(m, c[0] - w / 2.0, c[1], c[2]),
        pt(m, c[0] + w / 2.0, c[1], c[2]),
        r,
        "ppl_rubber",
        16,
        None,
        true,
        None,
        true,
    );
    b.cyl(
        pt(m, c[0] - w / 2.0 - 0.003, c[1], c[2]),
        pt(m, c[0] + w / 2.0 + 0.003, c[1], c[2]),
        r * 0.62,
        "ppl_metal",
        12,
        None,
        true,
        None,
        true,
    );
}

fn stroller(b: &mut Builder, hs: [V3; 2]) {
    let y0 = (hs[0][1] + hs[1][1]) / 2.0;
    let zh = (hs[0][2] + hs[1][2]) / 2.0;
    let m = Mat4::t(0.0, y0, 0.0);
    b.tube(
        &[pt(m, -0.20, 0.0, zh), pt(m, 0.20, 0.0, zh)],
        0.014,
        "ppl_black",
        7,
        None,
        true,
        None,
    );
    for s in [-1.0f32, 1.0] {
        let x = s * 0.23;
        b.tube(
            &[
                pt(m, s * 0.20, 0.0, zh),
                pt(m, x, 0.04, zh - 0.04),
                pt(m, x, 0.40, 0.50),
                pt(m, x * 0.9, 0.80, 0.12),
            ],
            0.012,
            "ppl_metal",
            6,
            Some(0.05),
            true,
            None,
        );
        b.tube(
            &[pt(m, x, 0.30, 0.62), pt(m, x, 0.13, 0.13)],
            0.012,
            "ppl_metal",
            6,
            None,
            true,
            None,
        );
        wheel(b, [x + s * 0.03, 0.13, 0.13], 0.13, 0.035, m);
        wheel(b, [x * 0.9, 0.80, 0.085], 0.085, 0.03, m);
    }
    let tlin = linspace(-0.75, 0.95, 6);
    for (k, w) in tlin.windows(2).enumerate() {
        let (t0, t1) = (w[0], w[1] + 0.05);
        let a: Vec<f32> = linspace(0.0, PI, 9);
        let mut vv = Vec::with_capacity(18);
        for t in [t0, t1] {
            for &ang in &a {
                vv.push(m.point([
                    0.235 * ang.cos(),
                    0.42 + 0.30 * ang.sin() * t.sin() - 0.02,
                    0.66 + 0.30 * ang.sin() * t.cos(),
                ]));
            }
        }
        let mut faces = Vec::new();
        for i in 0..8usize {
            faces.push(vec![
                i as u32,
                (i + 1) as u32,
                (i + 10) as u32,
                (i + 9) as u32,
            ]);
        }
        b.add(
            vv.clone(),
            faces.clone(),
            "ppl_acc",
            None,
            Some(0.3 + 0.1 * (k % 2) as f32),
            true,
        );
        for f in &mut faces {
            f.reverse();
        }
        b.add(vv, faces, "ppl_acc", None, Some(0.3), true);
    }
    soft(
        b,
        [-0.20, 0.22, 0.34],
        [0.20, 0.78, 0.50],
        "ppl_acc",
        Some(m),
        0.2,
        5.0,
        16,
        Some(0.4),
    );
    soft(
        b,
        [-0.17, 0.20, 0.42],
        [0.17, 0.36, 0.78],
        "ppl_black",
        Some(m),
        0.2,
        5.0,
        14,
        Some(0.4),
    );
    soft(
        b,
        [-0.15, 0.34, 0.46],
        [0.15, 0.76, 0.60],
        "ppl_white",
        Some(m),
        0.3,
        4.0,
        14,
        Some(0.6),
    );
    ball1(
        b,
        pt(m, 0.0, 0.36, 0.70),
        0.062,
        "ppl_skin",
        10,
        7,
        None,
        None,
    );
    soft(
        b,
        [-0.18, 0.30, 0.16],
        [0.18, 0.62, 0.30],
        "ppl_black",
        Some(m),
        0.2,
        5.0,
        12,
        Some(0.4),
    );
}

fn suitcase(b: &mut Builder, h: V3, sd: f32) {
    let ang = (0.34f32).atan2(h[2] - 0.10).to_degrees();
    let m = Mat4::t(h[0] + sd * 0.03, h[1], h[2]).mul(Mat4::r(-ang, 0));
    let l = (h[2] - 0.05) / ang.to_radians().cos();
    let z0 = -l + 0.05;
    b.tube(
        &[
            pt(m, -0.07, 0.0, z0 + 0.5),
            pt(m, -0.07, 0.0, 0.0),
            pt(m, 0.07, 0.0, 0.0),
            pt(m, 0.07, 0.0, z0 + 0.5),
        ],
        0.008,
        "ppl_metal",
        6,
        Some(0.02),
        true,
        None,
    );
    soft(
        b,
        [-0.19, -0.12, z0 + 0.03],
        [0.19, 0.12, z0 + 0.60],
        "ppl_acc",
        Some(m),
        0.10,
        7.0,
        20,
        Some(0.5),
    );
    for x in [-0.11f32, -0.04, 0.04, 0.11] {
        b.boxm(
            [x - 0.008, -0.124, z0 + 0.09],
            [x + 0.008, 0.124, z0 + 0.55],
            "ppl_acc",
            0.003,
            Some(m),
            Some(0.75),
            "",
        );
    }
    for s in [-1.0f32, 1.0] {
        wheel(b, [s * 0.15, -0.08, z0 + 0.005], 0.035, 0.03, m);
    }
}

fn dog(b: &mut Builder, ph: f32, h: V3, stat: bool) {
    let m = Mat4::t(0.46, 0.95, 0.0);
    let mt = "ppl_dog";
    let tr = if stat { 0.0 } else { 1.0 };
    let bb = 0.012 * (2.0 * PPL_TAU * ph * 2.0).sin() * tr;
    let body_pts: Vec<V3> = [
        (-0.30, 0.42),
        (-0.25, 0.44),
        (-0.10, 0.43),
        (0.10, 0.42),
        (0.24, 0.44),
        (0.33, 0.50),
    ]
    .iter()
    .map(|&(y, z)| pt(m, 0.0, y, z + bb))
    .collect();
    limb(
        b,
        &body_pts,
        &[0.04, 0.085, 0.078, 0.092, 0.095, 0.055],
        &[0.04, 0.088, 0.085, 0.105, 0.10, 0.06],
        12,
        mt,
        [1.0, 0.0, 0.0],
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    let neck = [
        pt(m, 0.0, 0.28, 0.48 + bb),
        pt(m, 0.0, 0.37, 0.60 + bb),
        pt(m, 0.0, 0.42, 0.66 + bb),
    ];
    limb(
        b,
        &neck,
        &[0.07, 0.055, 0.05],
        &[0.07, 0.055, 0.05],
        10,
        mt,
        [1.0, 0.0, 0.0],
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    let headp = [
        pt(m, 0.0, 0.35, 0.68 + bb),
        pt(m, 0.0, 0.41, 0.695 + bb),
        pt(m, 0.0, 0.48, 0.68 + bb),
        pt(m, 0.0, 0.56, 0.65 + bb),
        pt(m, 0.0, 0.60, 0.64 + bb),
    ];
    limb(
        b,
        &headp,
        &[0.035, 0.062, 0.056, 0.032, 0.018],
        &[0.035, 0.062, 0.055, 0.032, 0.018],
        10,
        mt,
        [1.0, 0.0, 0.0],
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    ball1(
        b,
        pt(m, 0.0, 0.605, 0.652 + bb),
        0.012,
        "ppl_black",
        6,
        4,
        None,
        None,
    );
    for s in [-1.0f32, 1.0] {
        let ears = [
            [s * 0.045, 0.40, 0.74 + bb],
            [s * 0.075, 0.41, 0.72 + bb],
            [s * 0.085, 0.42, 0.645 + bb],
            [s * 0.055, 0.44, 0.67 + bb],
        ];
        b.add(
            xf(m, &ears),
            vec![vec![0, 1, 2, 3], vec![3, 2, 1, 0]],
            "ppl_dog_dark",
            None,
            Some(0.5),
            true,
        );
    }
    let tail = [
        pt(m, 0.0, -0.28, 0.45 + bb),
        pt(m, 0.02 * (PPL_TAU * ph * 2.0).sin(), -0.40, 0.54),
        pt(m, 0.05 * (PPL_TAU * ph * 2.0).sin(), -0.46, 0.66),
    ];
    limb(
        b,
        &tail,
        &[0.022, 0.018, 0.008],
        &[0.022, 0.018, 0.008],
        7,
        mt,
        [1.0, 0.0, 0.0],
        Some(0.5),
        (true, true),
        0.0,
        0.0,
    );
    for (s, y, o) in [
        (-1.0f32, 0.22f32, 0.0f32),
        (1.0, 0.22, 0.5),
        (-1.0, -0.22, 0.5),
        (1.0, -0.22, 0.0),
    ] {
        let q = PPL_TAU * (ph * 2.0 + o);
        let f = 0.13 * q.cos() * tr;
        let lift = 0.05 * (-q.sin()).max(0.0) * tr;
        let pts = [
            pt(m, s * 0.06, y, 0.42 + bb),
            pt(
                m,
                s * 0.06,
                y + f * 0.4 + if y > 0.0 { 0.03 } else { -0.05 },
                0.23 + lift * 0.6,
            ),
            pt(m, s * 0.06, y + f, 0.035 + lift),
            pt(m, s * 0.06, y + f + 0.04, 0.018 + lift),
        ];
        limb(
            b,
            &pts,
            &[0.045, 0.026, 0.019, 0.020],
            &[0.055, 0.028, 0.019, 0.018],
            8,
            mt,
            [1.0, 0.0, 0.0],
            Some(0.5),
            (true, true),
            0.0,
            0.0,
        );
    }
    let target = pt(m, 0.0, 0.34, 0.60);
    let mid = add(mul(add(h, target), 0.5), [0.0, 0.0, -0.06]);
    b.tube(
        &[h, mid, pt(m, 0.0, 0.34, 0.62 + bb)],
        0.005,
        "ppl_red",
        5,
        None,
        true,
        None,
    );
    let ks = linspace(0.0, PPL_TAU, 11);
    let collar: Vec<V3> = ks
        .iter()
        .map(|&k| {
            pt(
                m,
                0.062 * k.cos(),
                0.335 + 0.03 * k.sin(),
                0.575 + 0.058 * k.sin() + bb,
            )
        })
        .collect();
    limb(
        b,
        &collar,
        &[0.012],
        &[0.008],
        5,
        "ppl_red",
        [1.0, 0.0, 0.0],
        None,
        (true, true),
        0.0,
        0.0,
    );
}

/// Build one person mesh `p{v:02d}_{pose}_{i:02d}` (scaled by H/1.75, facing +Y).
fn person(v: usize, pose_: &'static str, i: usize, casts: &[Cast]) -> Mesh {
    let cv = casts[v];
    let mut b = Builder::new(&format!("person{v}"));
    let p = pose(pose_, i, &cv);
    let ph = if pose_ == "walk" {
        i as f32 / PPL_NW as f32
    } else {
        0.25
    };
    let h = body(&mut b, &p, &cv);
    let sit = pose_ == "sit";
    let alt = pose_ == "alt";
    if let Some(s) = cv.pack {
        if !sit {
            backpack(&mut b, &p, &cv, s);
        }
    }
    if cv.sling != 0 {
        sling(&mut b, &p, &cv, cv.sling as f32, 0.46);
    }
    if !sit {
        let empty = ArmSet::default();
        let a = if pose_ != "walk" {
            if alt {
                &cv.alt_arms
            } else {
                &cv.idle_arms
            }
        } else {
            &empty
        };
        let busy = [
            a.crossed || a.pockets,
            a.phone || a.gesture || a.crossed || a.pockets,
        ];
        let carries = [cv.carry.0, cv.carry.1];
        for s in 0..2 {
            let k = match carries[s] {
                Some(k) => k,
                None => continue,
            };
            let sd = if s == 0 { -1.0 } else { 1.0 };
            if busy[s] {
                if matches!(k, "brief" | "shop" | "shop_w" | "shop_acc") {
                    carry(
                        &mut b,
                        [sd * 0.30, 0.02, if k == "brief" { 0.37 } else { 0.48 }],
                        k,
                        0.0,
                        sd,
                        0.0,
                    );
                }
            } else {
                carry(&mut b, h[s], k, ph, sd, 0.0);
            }
        }
        if cv.cup && !busy[1] {
            cup(&mut b, h[1], p.arms[1].3);
        }
        if (cv.phone && pose_ == "walk") || a.phone {
            phone(&mut b, &p, h[1]);
        }
        if cv.stroller {
            stroller(&mut b, h);
        }
        if cv.suitcase {
            suitcase(&mut b, h[1], 1.0);
        }
        if cv.dog {
            dog(&mut b, ph, h[1], pose_ != "walk");
        }
    } else if i == 1 {
        phone(&mut b, &p, h[1]);
    }
    let mut mesh = b.build();
    let k = cv.h / 1.75;
    for q in &mut mesh.verts {
        *q = mul(*q, k);
    }
    mesh
}

// ================================================================== API para dressing.rs

pub const NW: usize = PPL_NW;
pub const FR: usize = PPL_FR;

/// `P.person(v, 'walk', i)` — malha escalada por H/1.75, olhando +Y.
pub fn person_walk(v: usize, i: usize, casts: &[Cast]) -> Mesh {
    person(v, "walk", i, casts)
}

/// Tabela `CAST` (16 personagens) do kit.
pub fn casts() -> Vec<Cast> {
    cast_table()
}

/// Cores lineares do guarda-roupa (`people.wardrobe(var, seed)`), no formato do kit
/// `(r, g, b, 1)` por personagem. O port de materiais usa a paleta determinística por
/// `obj_rnd` porque `Part` não carrega atributos de instância; esta função mantém os dados
/// originais disponíveis para relatório/testes.
pub struct Wardrobe {
    pub c_out: Vec<[f32; 4]>,
    pub c_in: Vec<[f32; 4]>,
    pub c_bot: Vec<[f32; 4]>,
    pub c_shoe: Vec<[f32; 4]>,
    pub c_hair: Vec<[f32; 4]>,
    pub c_skin: Vec<[f32; 4]>,
    pub c_acc: Vec<[f32; 4]>,
}

const W_COLORS: [(&str, [f32; 3]); 26] = [
    ("black", [0.016, 0.016, 0.018]),
    ("char", [0.045, 0.046, 0.050]),
    ("navy", [0.016, 0.024, 0.060]),
    ("grey", [0.15, 0.155, 0.16]),
    ("pale", [0.40, 0.40, 0.39]),
    ("camel", [0.37, 0.225, 0.115]),
    ("olive", [0.095, 0.098, 0.045]),
    ("cream", [0.60, 0.53, 0.41]),
    ("wine", [0.14, 0.018, 0.026]),
    ("brown", [0.10, 0.055, 0.032]),
    ("white", [0.70, 0.69, 0.66]),
    ("denim", [0.065, 0.115, 0.215]),
    ("indigo", [0.022, 0.035, 0.075]),
    ("wash", [0.21, 0.29, 0.39]),
    ("khaki", [0.33, 0.265, 0.165]),
    ("stone", [0.46, 0.42, 0.35]),
    ("red", [0.50, 0.030, 0.028]),
    ("yellow", [0.70, 0.42, 0.035]),
    ("orange", [0.62, 0.17, 0.025]),
    ("teal", [0.02, 0.20, 0.21]),
    ("pink", [0.62, 0.20, 0.26]),
    ("cobalt", [0.030, 0.075, 0.27]),
    ("green", [0.03, 0.19, 0.07]),
    ("mint", [0.30, 0.50, 0.42]),
    ("sky", [0.28, 0.42, 0.58]),
    ("__dark_bg", [0.0, 0.0, 0.0]),
];

fn wcol(name: &str) -> [f32; 3] {
    W_COLORS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, c)| *c)
        .unwrap_or([0.5, 0.5, 0.5])
}

fn wpick(r: &mut Rng, d: &[(&str, f32)]) -> [f32; 3] {
    let weights: Vec<f32> = d.iter().map(|(_, w)| *w).collect();
    let i = super::util::weighted_index(r, &weights);
    let c = wcol(d[i].0);
    let k = r.uniform(0.8, 1.22);
    [c[0] * k, c[1] * k, c[2] * k]
}

const W_DARK: [(&str, f32); 13] = [
    ("black", 20.0),
    ("char", 15.0),
    ("navy", 14.0),
    ("grey", 11.0),
    ("brown", 5.0),
    ("olive", 6.0),
    ("camel", 8.0),
    ("wine", 4.0),
    ("pale", 5.0),
    ("cream", 4.0),
    ("stone", 4.0),
    ("indigo", 4.0),
    ("black", 0.0),
];
const W_POP: [(&str, f32); 11] = [
    ("red", 4.0),
    ("yellow", 2.0),
    ("orange", 2.0),
    ("teal", 3.0),
    ("pink", 2.0),
    ("cobalt", 2.5),
    ("white", 12.0),
    ("sky", 5.0),
    ("green", 2.0),
    ("mint", 2.0),
    ("black", 0.0),
];
const W_SKINS: [[f32; 3]; 7] = [
    [0.58, 0.36, 0.25],
    [0.50, 0.30, 0.20],
    [0.42, 0.235, 0.145],
    [0.32, 0.165, 0.095],
    [0.20, 0.095, 0.052],
    [0.105, 0.050, 0.030],
    [0.065, 0.032, 0.021],
];
const W_HAIRS: [[f32; 3]; 7] = [
    [0.010, 0.008, 0.007],
    [0.018, 0.011, 0.008],
    [0.045, 0.023, 0.012],
    [0.10, 0.050, 0.022],
    [0.30, 0.18, 0.07],
    [0.16, 0.045, 0.015],
    [0.33, 0.33, 0.32],
];
const W_SKIN_P: [f32; 7] = [0.20, 0.22, 0.17, 0.14, 0.11, 0.09, 0.07];
const W_HAIR_DARK: [f32; 7] = [0.75, 0.2, 0.03, 0.0, 0.0, 0.0, 0.02];
const W_HAIR_LIGHT: [f32; 7] = [0.20, 0.20, 0.22, 0.15, 0.12, 0.04, 0.07];
const W_IN: [(&str, f32); 6] = [
    ("white", 10.0),
    ("pale", 4.0),
    ("sky", 3.0),
    ("black", 3.0),
    ("char", 2.0),
    ("cream", 3.0),
];
const W_SHOE_W: [(&str, f32); 6] = [
    ("white", 5.0),
    ("pale", 2.0),
    ("black", 8.0),
    ("brown", 4.0),
    ("char", 3.0),
    ("camel", 1.0),
];
const W_SHOE: [(&str, f32); 4] = [
    ("black", 10.0),
    ("brown", 6.0),
    ("char", 3.0),
    ("camel", 1.0),
];
const W_JEANS: [(&str, f32); 5] = [
    ("indigo", 8.0),
    ("denim", 8.0),
    ("black", 6.0),
    ("wash", 3.0),
    ("char", 3.0),
];
const W_SLIM: [(&str, f32); 4] = [("black", 10.0), ("char", 6.0), ("navy", 4.0), ("wine", 1.0)];
const W_TROUSER: [(&str, f32); 8] = [
    ("char", 8.0),
    ("navy", 6.0),
    ("black", 6.0),
    ("khaki", 5.0),
    ("grey", 5.0),
    ("stone", 3.0),
    ("olive", 2.0),
    ("brown", 2.0),
];

pub fn wardrobe(vars: &[usize], seed: &str) -> Wardrobe {
    let mut r = rng(seed);
    let casts = casts();
    let mut out = Wardrobe {
        c_out: Vec::new(),
        c_in: Vec::new(),
        c_bot: Vec::new(),
        c_shoe: Vec::new(),
        c_hair: Vec::new(),
        c_skin: Vec::new(),
        c_acc: Vec::new(),
    };
    let clipc = |c: [f32; 3]| -> [f32; 4] {
        [
            c[0].clamp(0.01, 0.80),
            c[1].clamp(0.01, 0.80),
            c[2].clamp(0.01, 0.80),
            1.0,
        ]
    };
    for &v in vars {
        let cv = casts[v];
        let t = cv.top;
        let light = match t {
            "tee" => 0.36,
            "dress" => 0.38,
            "puffer" => 0.14,
            "hoodie" => 0.12,
            "sweater" => 0.15,
            "jacket" => 0.06,
            _ => 0.03,
        };
        let mut o = if r.random() < light {
            wpick(&mut r, &W_POP)
        } else {
            wpick(&mut r, &W_DARK)
        };
        if v == 12 {
            o = if r.random() < 0.6 {
                wpick(&mut r, &W_POP)
            } else {
                wpick(&mut r, &W_DARK)
            };
        }
        let bt = if cv.legs == "jeans" {
            wpick(&mut r, &W_JEANS)
        } else if cv.legs == "slim" || cv.legs == "tights" {
            wpick(&mut r, &W_SLIM)
        } else {
            wpick(&mut r, &W_TROUSER)
        };
        if t == "blazer" && cv.f == 0.0 && r.random() < 0.7 {
            let k = r.uniform(0.95, 1.05);
            o = [bt[0] * k, bt[1] * k, bt[2] * k];
        }
        let sk_i = super::util::weighted_index(&mut r, &W_SKIN_P);
        let skk = r.uniform(0.9, 1.1);
        let sk = [
            W_SKINS[sk_i][0] * skk,
            W_SKINS[sk_i][1] * skk,
            W_SKINS[sk_i][2] * skk,
        ];
        let dark = sk[0] < 0.25;
        let h = if v == 11 {
            W_HAIRS[6]
        } else {
            let hi = super::util::weighted_index(
                &mut r,
                if dark { &W_HAIR_DARK } else { &W_HAIR_LIGHT },
            );
            W_HAIRS[hi]
        };
        let cin = wpick(&mut r, &W_IN);
        let cshoe = if cv.sole == "ppl_sole_white" {
            wpick(&mut r, &W_SHOE_W)
        } else {
            wpick(&mut r, &W_SHOE)
        };
        let acc_d: Vec<(&str, f32)> =
            if matches!(cv.hat, Some("beanie") | Some("flat")) && r.random() < 0.75 {
                W_DARK.to_vec()
            } else {
                let mut m: Vec<(&str, f32)> = W_DARK.to_vec();
                for (k, w) in W_POP {
                    if w > 0.0 {
                        m.push((k, 0.7 * w));
                    }
                }
                m
            };
        let cacc = {
            let weights: Vec<f32> = acc_d.iter().map(|(_, w)| *w).collect();
            let i = super::util::weighted_index(&mut r, &weights);
            let c = wcol(acc_d[i].0);
            let k = r.uniform(0.8, 1.22);
            [c[0] * k, c[1] * k, c[2] * k]
        };
        out.c_out.push(clipc(o));
        out.c_in.push(clipc(cin));
        out.c_bot.push(clipc(bt));
        out.c_shoe.push(clipc(cshoe));
        out.c_hair.push(clipc(h));
        out.c_skin.push(clipc(sk));
        out.c_acc.push(clipc(cacc));
    }
    out
}
