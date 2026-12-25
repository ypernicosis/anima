//! Port fiel de `source/assets/backdrop.py` (do kit cinematic-city-blender, MIT).
//!
//! BACKDROP: torres de cortina escuras, a torre de alvenaria STEP e vizinhas, o bloco BACK ao
//! fundo, prédios subindo a avenida, o prédio tan à esquerda do MID e massa fora de quadro que só
//! projeta sombra e aparece em reflexos.
//!
//! - `build(params, seed)` devolve `Vec<Part>` (contrato do crate `assets`): todas as paredes com
//!   buracos reais de janela, unidades de janela/loja instanciadas, letreiros, toldos, cornijas,
//!   telhados, palco de props de telhado (`kit_roof`) e texto extrudado.
//! - `build_scene(params, seed)` devolve a `Collection` original (`collection("backdrop")`) com os
//!   objetos-base e os lotes `InstanceSet` (chaves `bd_<key>`), preservando o compartilhamento de
//!   malhas e a ordem de inserção do Python, mais o relatório (`BackdropReport`).
//! - `build_collection(params, seed)` devolve só a coleção; `build_report(params, seed)` o relatório.
//!
//! Parâmetros opcionais em `params` (vazio = composição padrão do script): `offscreen` /
//! `fora_de_quadro`, `text` / `textos`, `props` / `pecas`, `clutter` / `bagunca` (booleanos,
//! padrão `true`). O argumento `seed` não altera a geometria (o script tem seeds fixas); ele só
//! tempera o `Part::rnd` dos objetos-base, de forma determinística.
//!
//! Animações: o backdrop em si é estático, mas os rotores dos props de telhado (`fan`,
//! `rtu`, `condenser`, `cooling_tower`, `chiller_bank`, `turbine`) giram em torno de Z com passo
//! constante (`_spin` de `kit_roof.py`); cada rotor aparece em [`BackdropReport::spins`] como
//! [`SpinInfo`] (rpm, pás, fase, passo em graus/frame, eixo, frames 0..=241).
//!
//! Flags de visibilidade do script (`shadow_card`: visível só para raios de sombra; `bd_cream` e
//! `bd_ci_*`: `visible_shadow = False`) ficam registradas em [`BackdropReport`] porque `Part` não
//! carrega flags de visibilidade.

#![allow(clippy::too_many_arguments)]

use crate::math::*;
use crate::mesh::{collection, instances, place, Builder, Collection, Mesh, Part, Placed};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

#[path = "backdrop_font.rs"]
mod font;
#[path = "backdrop_props.rs"]
mod props;

use props::{PropParams, Props};

pub const NAME: &str = "backdrop";
pub const KIT_VARIANTS: usize = 14;
pub const P_LIT: f32 = 0.022;
/// `DK` de `backdrop.py`: as duas torres ficam no plano y=16, atrás da TRIPLE.
pub const DK: f32 = 1.1625;
pub const FRAME_START: i32 = 0;
pub const FRAME_END: i32 = 241;

/// Rotor animado de um prop de telhado (porte de `_spin` de `kit_roof.py`).
pub struct SpinInfo {
    pub name: String,
    pub kind: String,
    /// matriz de mundo no frame 0 (a mesma do objeto)
    pub matrix: Mat4,
    /// rpm nominal do rotor (sinal = mão de giro)
    pub rpm: f32,
    pub blades: usize,
    /// fase 0..1 de `place`/`_spin`
    pub phase: f32,
    /// passo angular em graus/frame (limitado a 0.36 do espaçamento das pás)
    pub step_deg_per_frame: f32,
    /// fase em radianos somada à rotação Z
    pub phase_rad: f32,
    pub frame_start: i32,
    pub frame_end: i32,
}

/// Relatório derivado do build (contagens/estatísticas, materiais, bounds, animações).
pub struct BackdropReport {
    pub collection: String,
    /// objetos na coleção antes de expandir instâncias (paredes/letreiros/props/texto)
    pub objects: usize,
    /// lotes de instância (`bd_<key>`) e quantidade de cópias de cada
    pub kit: Vec<(String, usize)>,
    pub kit_copies: usize,
    /// total de `Part`s devolvidos por [`build`] (instâncias expandidas)
    pub parts: usize,
    pub tri_count: usize,
    pub vert_count: usize,
    pub face_count: usize,
    pub materials: Vec<String>,
    pub bounds: (V3, V3),
    pub spins: Vec<SpinInfo>,
    /// objetos que só aparecem para raios de sombra (`shadow_card`)
    pub shadow_only: Vec<String>,
    /// objetos com `visible_shadow = False`
    pub no_shadow: Vec<String>,
}

impl Default for BackdropReport {
    fn default() -> Self {
        BackdropReport {
            collection: String::new(),
            objects: 0,
            kit: Vec::new(),
            kit_copies: 0,
            parts: 0,
            tri_count: 0,
            vert_count: 0,
            face_count: 0,
            materials: Vec::new(),
            bounds: ([0.0; 3], [0.0; 3]),
            spins: Vec::new(),
            shadow_only: Vec::new(),
            no_shadow: Vec::new(),
        }
    }
}

/// Coleção + relatório do build.
pub struct BackdropScene {
    pub collection: Collection,
    pub report: BackdropReport,
}

#[derive(Clone, Copy, Debug)]
struct Options {
    offscreen: bool,
    text: bool,
    props: bool,
    clutter: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            offscreen: true,
            text: true,
            props: true,
            clutter: true,
        }
    }
}

fn opt_bool(v: &Value, keys: &[&str], default: bool) -> bool {
    for k in keys {
        if let Some(x) = v.get(*k) {
            if let Some(b) = x.as_bool() {
                return b;
            }
            if let Some(n) = x.as_f64() {
                return n != 0.0;
            }
            if let Some(s) = x.as_str() {
                let s = s.trim().to_ascii_lowercase();
                return !(s == "0" || s == "false" || s == "nao" || s == "não" || s == "off");
            }
        }
    }
    default
}

fn parse_options(params: &Value) -> Options {
    let mut o = Options::default();
    if !params.is_object() {
        return o;
    }
    o.offscreen = opt_bool(
        params,
        &["offscreen", "fora_de_quadro", "fora"],
        o.offscreen,
    );
    o.text = opt_bool(params, &["text", "textos", "letreiros"], o.text);
    o.props = opt_bool(params, &["props", "pecas", "peças"], o.props);
    o.clutter = opt_bool(params, &["clutter", "bagunca", "bagunça"], o.clutter);
    o
}

// ================================================================ small numeric helpers (numpy parity)

/// `np.linspace(a, b, n)` (n = 1 devolve `[a]`, como o numpy).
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

/// `np.arange(start, stop, step)` para passo positivo.
fn arange(start: f32, stop: f32, step: f32) -> Vec<f32> {
    if step <= 0.0 || stop <= start {
        return Vec::new();
    }
    let n = ((stop - start) / step).ceil().max(0.0) as usize;
    (0..n).map(|i| start + i as f32 * step).collect()
}

/// `int(round(x))` do Python (arredonda .5 para o par), devolvido como i32.
fn py_round(x: f32) -> i32 {
    x.round_ties_even() as i32
}

/// `np.round(x, 4)`.
fn round4(x: f32) -> f32 {
    (x * 10000.0).round_ties_even() / 10000.0
}

fn uniq_sorted(mut xs: Vec<f32>) -> Vec<f32> {
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<f32> = Vec::with_capacity(xs.len());
    for x in xs {
        if out.last().map(|&p| p != x).unwrap_or(true) {
            out.push(x);
        }
    }
    out
}

// ================================================================ frames
fn south(x0: f32, x1: f32, y: f32) -> (Mat4, f32) {
    (Mat4::t(x0, y, 0.0), x1 - x0)
}
fn east(y0: f32, y1: f32, x: f32) -> (Mat4, f32) {
    (Mat4::t(x, y0, 0.0).mul(Mat4::r(90.0, 2)), y1 - y0)
}
fn west(y0: f32, y1: f32, x: f32) -> (Mat4, f32) {
    (Mat4::t(x, y1, 0.0).mul(Mat4::r(-90.0, 2)), y1 - y0)
}
fn north(x0: f32, x1: f32, y: f32) -> (Mat4, f32) {
    (Mat4::t(x1, y, 0.0).mul(Mat4::r(180.0, 2)), x1 - x0)
}

// ================================================================ instanced unit queue (Kit)
struct Kit {
    keys: Vec<String>,
    src: HashMap<String, Vec<Arc<Mesh>>>,
    mats: HashMap<String, Vec<Mat4>>,
    which: HashMap<String, Vec<usize>>,
}

impl Kit {
    fn new() -> Kit {
        Kit {
            keys: Vec::new(),
            src: HashMap::new(),
            mats: HashMap::new(),
            which: HashMap::new(),
        }
    }
    fn define(&mut self, key: &str, meshes: Vec<Arc<Mesh>>) {
        if !self.src.contains_key(key) {
            self.keys.push(key.to_string());
            self.src.insert(key.to_string(), meshes);
            self.mats.insert(key.to_string(), Vec::new());
            self.which.insert(key.to_string(), Vec::new());
        }
    }
    fn len(&self, key: &str) -> usize {
        self.src.get(key).map(|v| v.len()).unwrap_or(0)
    }
    fn add(&mut self, key: &str, m: Mat4, which: usize) {
        if let Some(v) = self.mats.get_mut(key) {
            v.push(m);
        }
        if let Some(v) = self.which.get_mut(key) {
            v.push(which);
        }
    }
    fn flush(&self, coll: &mut Collection, report: &mut BackdropReport) {
        for key in &self.keys {
            let Some(mats) = self.mats.get(key) else {
                continue;
            };
            if mats.is_empty() {
                continue;
            }
            let sources = self.src.get(key).cloned().unwrap_or_default();
            let which = self.which.get(key).cloned().unwrap_or_default();
            let name = format!("bd_{key}");
            instances(&name, &sources, mats, coll, Some(&which));
            report.kit.push((name, mats.len()));
            report.kit_copies += mats.len();
        }
    }
}

// ================================================================ State

struct State {
    coll: Collection,
    kit: Kit,
    props: Props,
    report: BackdropReport,
    opts: Options,
    seed: i64,
    kit_mesh_hook: (),
}

impl State {
    fn new(opts: Options, seed: i64) -> State {
        let mut report = BackdropReport::default();
        report.collection = NAME.to_string();
        State {
            coll: collection(NAME),
            kit: Kit::new(),
            props: Props::new(),
            report,
            opts,
            seed,
            kit_mesh_hook: (),
        }
    }

    /// Nome único no estilo Blender (`.001`, `.002`, ...).
    fn unique_name(&self, base: &str) -> String {
        let exists = |n: &str| -> bool {
            self.coll.items.iter().any(|it| match it {
                crate::mesh::CollectionItem::Placed(p) => p.name == n,
                crate::mesh::CollectionItem::Instances(s) => s.name == n,
            })
        };
        if !exists(base) {
            return base.to_string();
        }
        for i in 1..100000 {
            let n = format!("{base}.{i:03}");
            if !exists(&n) {
                return n;
            }
        }
        format!("{base}.x")
    }

    fn place_named(&mut self, mesh: &Arc<Mesh>, matrix: Mat4, base: &str) -> Placed {
        let name = self.unique_name(base);
        place(mesh, matrix, &mut self.coll, Some(&name))
    }

    fn obj(&mut self, b: &mut Builder, name: &str) {
        let mesh = Arc::new(b.mesh(name));
        let rnd = frac(
            Rng::from_str(&format!(
                "backdrop_{}_{}_{}",
                self.seed,
                name,
                self.coll.items.len()
            ))
            .f32(),
        );
        let name = self.unique_name(name);
        let p = Placed {
            name,
            mesh,
            matrix: Mat4::IDENTITY,
            obj_rnd: rnd,
        };
        self.coll.items.push(crate::mesh::CollectionItem::Placed(p));
    }

    fn text(&mut self, s: &str, m: Mat4, size: f32, mat: &str, extrude: f32, width: Option<f32>) {
        if !self.opts.text {
            return;
        }
        let (mesh, minx, maxx) = font::text_mesh(s, size, mat, extrude);
        if mesh.faces.is_empty() && mesh.verts.is_empty() {
            return;
        }
        let sx = match width {
            Some(w) if !mesh.verts.is_empty() => w / (maxx - minx).max(0.01),
            _ => 1.0,
        };
        let mesh = Arc::new(mesh);
        let matrix = m.mul(Mat4::r(90.0, 0)).mul(Mat4::s(sx, 1.0, 1.0));
        let base: String = format!("bd_txt_{}", s.chars().take(12).collect::<String>());
        self.place_named(&mesh, matrix, &base);
    }

    fn shadow_card(&mut self, name: &str, boxes: &[(V3, V3)]) {
        let mut b = Builder::new(name);
        for &(lo, hi) in boxes {
            b.boxm(lo, hi, "metal_black", 0.0, None, None, "");
        }
        let mesh = Arc::new(b.mesh(name));
        let p = self.place_named(&mesh, Mat4::IDENTITY, name);
        self.report.shadow_only.push(p.name.clone());
    }

    fn no_shadow(&mut self, name: &str) {
        self.report.no_shadow.push(name.to_string());
    }

    fn prop(&mut self, kind: &str, m: Mat4, seed: u32, p: PropParams) {
        if !self.opts.props {
            return;
        }
        let parts = self.props.get(kind, seed, p);
        let mut i = 0usize;
        for part in parts {
            let w = m.mul(part.local);
            let base = if part.rotor {
                format!("{kind}_rotor")
            } else {
                kind.to_string()
            };
            let name = self.unique_name(&base);
            let placed = place(&part.mesh, w, &mut self.coll, Some(&name));
            if let Some((rpm, blades)) = part.spin {
                let lim = 0.36 * 360.0 / blades as f32;
                let phase_seed = format!("{}{}{}", seed, i, fmt_round2(w.0[3], w.0[7], w.0[11]));
                let phase = Rng::from_str(&phase_seed).random();
                let step = (rpm * 0.25).clamp(-lim, lim) * (0.9 + 0.1 * phase);
                self.report.spins.push(SpinInfo {
                    name: placed.name.clone(),
                    kind: kind.to_string(),
                    matrix: w,
                    rpm,
                    blades,
                    phase,
                    step_deg_per_frame: step,
                    phase_rad: phase * std::f32::consts::TAU,
                    frame_start: FRAME_START,
                    frame_end: FRAME_END,
                });
            }
            i += 1;
        }
    }
}

/// Formatação de `np.round(W[:3,3], 2).tolist()` parecida com a do Python para a fase dos rotores.
fn fmt_round2(x: f32, y: f32, z: f32) -> String {
    let r = |v: f32| -> f32 { (v * 100.0).round_ties_even() / 100.0 };
    format!("[{}, {}, {}]", r(x), r(y), r(z))
}

// ================================================================ walls with holes
fn wall(
    b: &mut Builder,
    m: Mat4,
    w: f32,
    z0: f32,
    z1: f32,
    holes: &[(f32, f32, f32, f32)],
    mat: &str,
    rnd: Option<f32>,
) {
    let mut zs_raw = vec![round4(z0), round4(z1)];
    for h in holes {
        zs_raw.push(round4(h.2));
        zs_raw.push(round4(h.3));
    }
    let mut zs = uniq_sorted(zs_raw);
    zs.retain(|&z| z >= z0 - 1e-6 && z <= z1 + 1e-6);
    let mut verts: Vec<V3> = Vec::new();
    let mut faces: Vec<Vec<u32>> = Vec::new();
    let mut n = 0u32;
    for pair in zs.windows(2) {
        let (a, c) = (pair[0], pair[1]);
        let mid = (a + c) / 2.0;
        let mut cuts: Vec<(f32, f32)> = holes
            .iter()
            .filter(|h| h.2 < mid && mid < h.3)
            .map(|h| (h.0, h.1))
            .collect();
        cuts.sort_by(|p, q| {
            p.0.partial_cmp(&q.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(p.1.partial_cmp(&q.1).unwrap_or(std::cmp::Ordering::Equal))
        });
        cuts.push((w, w));
        let mut x = 0.0f32;
        for (h0, h1) in cuts {
            if h0 - x > 1e-4 {
                let base = verts.len() as u32;
                verts.push(m.point([x, 0.0, a]));
                verts.push(m.point([h0, 0.0, a]));
                verts.push(m.point([h0, 0.0, c]));
                verts.push(m.point([x, 0.0, c]));
                faces.push(vec![base, base + 1, base + 2, base + 3]);
                n += 1;
            }
            x = x.max(h1);
        }
    }
    if n > 0 {
        b.add(verts, faces, mat, None, rnd, false);
    }
}

fn band(
    b: &mut Builder,
    m: Mat4,
    w: f32,
    z: f32,
    h: f32,
    d: f32,
    mat: &str,
    wrap: bool,
    bevel: f32,
    joint: f32,
) {
    let e = if wrap { d } else { 0.0 };
    let n = if joint != 0.0 {
        (py_round((w + 2.0 * e) / joint)).max(1) as usize
    } else {
        1
    };
    let xs = linspace(-e, w + e, n + 1);
    for pair in xs.windows(2) {
        let (a, c) = (pair[0], pair[1]);
        let j = if joint != 0.0 { 0.004 } else { 0.0 };
        b.boxm(
            [a + j, -d, z],
            [c - j, 0.05, z + h],
            mat,
            bevel,
            Some(m),
            None,
            "",
        );
    }
}

fn cornice(
    b: &mut Builder,
    m: Mat4,
    w: f32,
    z: f32,
    mat: &str,
    d: f32,
    h: f32,
    dent: f32,
    brackets: f32,
) {
    for (f0, f1, k) in [
        (0.0f32, 0.22f32, 0.28f32),
        (0.22, 0.46, 0.5),
        (0.60, 0.82, 0.9),
        (0.82, 1.0, 1.0),
    ] {
        band(
            b,
            m,
            w,
            z - h + f0 * h,
            (f1 - f0) * h - 0.006,
            d * k,
            mat,
            true,
            0.018,
            0.0,
        );
    }
    band(
        b,
        m,
        w,
        z - h + 0.46 * h,
        0.14 * h,
        d * 0.5,
        mat,
        true,
        0.0,
        0.0,
    );
    for x in arange(dent / 2.0, w, dent) {
        b.boxm(
            [x - dent * 0.28, -d * 0.78, z - h + 0.47 * h],
            [x + dent * 0.28, -d * 0.45, z - h + 0.60 * h],
            mat,
            0.0,
            Some(m),
            None,
            "Y",
        );
    }
    if brackets != 0.0 {
        let n = (((w / brackets) as i32 + 1).max(2)) as usize;
        for x in linspace(0.35, w - 0.35, n) {
            b.boxm(
                [x - 0.16, -d * 0.85, z - h + 0.05],
                [x + 0.16, -0.02, z - h + 0.60 * h],
                mat,
                0.02,
                Some(m),
                None,
                "",
            );
            b.boxm(
                [x - 0.12, -d * 0.5, z - h - 0.45],
                [x + 0.12, -0.02, z - h + 0.05],
                mat,
                0.02,
                Some(m),
                None,
                "",
            );
        }
    }
}

/// Evenly spaced centres (`steps` do kit).
fn steps(w: f32, pitch: f32, margin: f32, n: Option<usize>) -> Vec<f32> {
    let count = n.unwrap_or_else(|| (py_round((w - 2.0 * margin) / pitch) + 1).max(1) as usize);
    if count > 1 {
        linspace(margin, w - margin, count)
    } else {
        vec![w / 2.0]
    }
}

fn pairs(xs: &[f32], gap: f32) -> Vec<f32> {
    let mut out: Vec<f32> = Vec::with_capacity(xs.len() * 2);
    for &x in xs {
        out.push(x - gap / 2.0);
        out.push(x + gap / 2.0);
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    out
}

// ================================================================ window units
fn pane(
    b: &mut Builder,
    x0: f32,
    x1: f32,
    z0: f32,
    z1: f32,
    y: f32,
    blind: f32,
    r: &mut Rng,
    tilt: f32,
    blind_mat: &str,
    glass: &str,
) {
    let d = [
        r.uniform(-tilt, tilt),
        r.uniform(-tilt, tilt),
        r.uniform(-tilt, tilt),
        r.uniform(-tilt, tilt),
    ];
    let zc = z1 - blind * (z1 - z0);
    let p = |x: f32, z: f32, k: usize| -> V3 { [x, y + d[k], z] };
    if blind < 0.98 {
        b.quad(
            p(x0, z0, 0),
            p(x1, z0, 1),
            [x1, y, zc.min(z1)],
            [x0, y, zc.min(z1)],
            glass,
            None,
            None,
        );
    }
    if blind > 0.02 {
        b.quad(
            [x0, y, zc],
            [x1, y, zc],
            p(x1, z1, 2),
            p(x0, z1, 3),
            blind_mat,
            None,
            None,
        );
    }
}

fn sash(b: &mut Builder, x0: f32, x1: f32, z0: f32, z1: f32, y: f32, mat: &str, w: f32, t: f32) {
    let k = b.rng.random();
    for (lo, hi) in [
        ((x0, z0), (x1, z0 + w * 1.3)),
        ((x0, z1 - w), (x1, z1)),
        ((x0, z0 + w * 1.3), (x0 + w, z1 - w)),
        ((x1 - w, z0 + w * 1.3), (x1, z1 - w)),
    ] {
        b.boxm(
            [lo.0, y - t, lo.1],
            [hi.0, y + 0.01, hi.1],
            mat,
            0.0,
            None,
            Some(k),
            "Y",
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lintel {
    None,
    Box,
    Arch,
}

fn arch_head(b: &mut Builder, w: f32, h: f32, wall_mat: &str, trim: &str, seg: usize) {
    let r0 = w / 2.0;
    let zc = h - r0;
    let a = linspace(std::f32::consts::PI, 0.0, seg + 1);
    let x: Vec<f32> = a.iter().map(|t| r0 * t.cos()).collect();
    let z: Vec<f32> = a.iter().map(|t| zc + r0 * t.sin()).collect();
    let k = b.rng.random();
    for i in 0..seg {
        b.quad(
            [x[i], 0.0, z[i]],
            [x[i + 1], 0.0, z[i + 1]],
            [x[i + 1], 0.0, h],
            [x[i], 0.0, h],
            wall_mat,
            None,
            Some(k),
        );
        b.quad(
            [x[i], 0.2, z[i]],
            [x[i + 1], 0.2, z[i + 1]],
            [x[i + 1], 0.0, z[i + 1]],
            [x[i], 0.0, z[i]],
            wall_mat,
            None,
            Some(k),
        );
    }
    for i in 0..seg {
        let ro = r0 + 0.20;
        let xo: Vec<f32> = a.iter().map(|t| ro * t.cos()).collect();
        let zo: Vec<f32> = a.iter().map(|t| zc + ro * t.sin()).collect();
        let y = -0.07;
        b.quad(
            [x[i], y, z[i]],
            [x[i + 1], y, z[i + 1]],
            [xo[i + 1], y, zo[i + 1]],
            [xo[i], y, zo[i]],
            trim,
            None,
            Some(0.5),
        );
        b.quad(
            [xo[i], y, zo[i]],
            [xo[i + 1], y, zo[i + 1]],
            [xo[i + 1], 0.0, zo[i + 1]],
            [xo[i], 0.0, zo[i]],
            trim,
            None,
            Some(0.5),
        );
        b.quad(
            [x[i], 0.0, z[i]],
            [x[i + 1], 0.0, z[i + 1]],
            [x[i + 1], y, z[i + 1]],
            [x[i], y, z[i]],
            trim,
            None,
            Some(0.5),
        );
    }
    b.boxm(
        [-0.13, -0.13, h - 0.10],
        [0.13, 0.0, h + 0.30],
        trim,
        0.015,
        None,
        None,
        "",
    );
    for s in [-1.0f32, 1.0] {
        b.boxm(
            [s * (r0 + 0.10) - 0.13, -0.10, zc - 0.14],
            [s * (r0 + 0.10) + 0.13, 0.0, zc],
            trim,
            0.012,
            None,
            None,
            "",
        );
    }
}

fn window_unit_meshes(
    w: f32,
    h: f32,
    wall_mat: &str,
    trim: &str,
    sash_mat: &str,
    style: &str,
    depth: f32,
    lights: usize,
    seed: &str,
    ac: f32,
    muntin: bool,
    sill: bool,
    lintel: Lintel,
    dark: bool,
) -> Vec<Arc<Mesh>> {
    let mut out = Vec::with_capacity(KIT_VARIANTS);
    for i in 0..KIT_VARIANTS {
        let bseed = format!("{seed}{w}{h}{i}");
        let mut b = Builder::new(&bseed);
        let mut r = rng(format!("{seed}v{w}{h}{i}"));
        let hh = w / 2.0;
        let k = b.rng.random();
        let q = |b: &mut Builder, a: V3, bb: V3, c: V3, d: V3, mat: &str| {
            b.quad(a, bb, c, d, mat, None, Some(k));
        };
        q(
            &mut b,
            [-hh, 0.0, 0.0],
            [-hh, depth, 0.0],
            [-hh, depth, h],
            [-hh, 0.0, h],
            wall_mat,
        );
        q(
            &mut b,
            [hh, depth, 0.0],
            [hh, 0.0, 0.0],
            [hh, 0.0, h],
            [hh, depth, h],
            wall_mat,
        );
        q(
            &mut b,
            [-hh, depth, h],
            [hh, depth, h],
            [hh, 0.0, h],
            [-hh, 0.0, h],
            wall_mat,
        );
        q(
            &mut b,
            [-hh, 0.0, 0.0],
            [hh, 0.0, 0.0],
            [hh, depth, 0.02],
            [-hh, depth, 0.02],
            wall_mat,
        );
        if sill {
            b.boxm(
                [-hh - 0.09, -0.075, -0.13],
                [hh + 0.09, depth, 0.012],
                trim,
                0.014,
                None,
                None,
                "",
            );
        }
        match lintel {
            Lintel::Arch => arch_head(&mut b, w, h, wall_mat, trim, 12),
            Lintel::Box => {
                b.boxm(
                    [-hh - 0.12, -0.022, h],
                    [hh + 0.12, 0.05, h + 0.22],
                    trim,
                    0.010,
                    None,
                    None,
                    "",
                );
            }
            Lintel::None => {}
        }
        let (blind_mat, glass): (&str, &str) = if i == 0 {
            ("bd_lit", "bd_lit")
        } else if dark {
            ("bd_blind_dark", "glass_window")
        } else {
            ("bd_blind", "glass_window")
        };
        let pw = w / lights as f32;
        let has_ac = r.random() < ac;
        for j in 0..lights {
            let x0 = -hh + j as f32 * pw + 0.02;
            let x1 = -hh + (j + 1) as f32 * pw - 0.02;
            let mid = h * if style == "dh" { 0.5 } else { 0.72 };
            let opened = if style == "dh" {
                [0.0f32, 0.0, 0.0, 0.12, 0.3][r.choice(5)] * h
            } else {
                0.0
            };
            let f_choice = [0.0f32, 0.0, 0.0, 0.25, 0.5, 0.5, 0.8][r.choice(7)];
            let f = f_choice * r.uniform(0.8, 1.0) * if dark { 0.35 } else { 1.0 };
            sash(
                &mut b,
                x0,
                x1,
                mid - 0.03,
                h - 0.02,
                depth * 0.55,
                sash_mat,
                0.05,
                0.05,
            );
            sash(
                &mut b,
                x0,
                x1,
                0.03 + opened,
                mid + 0.03 + if opened < h * 0.2 { opened } else { 0.0 },
                depth * 0.85,
                sash_mat,
                0.05,
                0.05,
            );
            pane(
                &mut b,
                x0 + 0.045,
                x1 - 0.045,
                mid,
                h - 0.05,
                depth * 0.55,
                (f * 2.0).min(1.0),
                &mut r,
                0.004,
                blind_mat,
                glass,
            );
            pane(
                &mut b,
                x0 + 0.045,
                x1 - 0.045,
                0.06 + opened,
                mid,
                depth * 0.85,
                (f * 2.0 - 1.0).max(0.0),
                &mut r,
                0.004,
                blind_mat,
                glass,
            );
            if opened != 0.0 {
                b.quad(
                    [x0, depth, 0.02],
                    [x1, depth, 0.02],
                    [x1, depth, 0.06 + opened],
                    [x0, depth, 0.06 + opened],
                    "interior_dark",
                    None,
                    None,
                );
            }
            if muntin {
                for frac in [0.333f32, 0.667] {
                    let xm = x0 + (x1 - x0) * frac;
                    b.boxm(
                        [xm - 0.012, depth * 0.5, mid],
                        [xm + 0.012, depth * 0.56, h - 0.05],
                        sash_mat,
                        0.0,
                        None,
                        None,
                        "Y",
                    );
                }
            }
            if lights > 1 && j > 0 {
                let mull = if sash_mat != "metal_dark" {
                    sash_mat
                } else {
                    "metal_grey"
                };
                b.boxm(
                    [x0 - 0.06, 0.04, 0.0],
                    [x0 + 0.02, depth, h],
                    mull,
                    0.008,
                    None,
                    None,
                    "",
                );
            }
            if has_ac && j == 0 && opened == 0.0 {
                let cw = ((x1 - x0) - 0.06).min(0.66);
                let cx = (x0 + x1) / 2.0;
                let z = 0.05;
                let ac_mat = ["metal_white", "metal_galv_dirty", "plastic_white"][r.choice(3)];
                b.boxm(
                    [cx - cw / 2.0, -0.36, z],
                    [cx + cw / 2.0, depth * 0.8, z + 0.42],
                    ac_mat,
                    0.015,
                    None,
                    None,
                    "",
                );
                b.boxm(
                    [cx - cw / 2.0 + 0.04, -0.366, z + 0.05],
                    [cx + cw / 2.0 - 0.04, -0.352, z + 0.37],
                    "metal_louvre_dark",
                    0.0,
                    None,
                    None,
                    "",
                );
                for g in linspace(z + 0.08, z + 0.34, 6) {
                    b.boxm(
                        [cx - cw / 2.0 + 0.05, -0.376, g - 0.006],
                        [cx + cw / 2.0 - 0.05, -0.364, g + 0.006],
                        "metal_grey",
                        0.0,
                        None,
                        None,
                        "",
                    );
                }
                b.beam(
                    [cx - 0.2, -0.30, z],
                    [cx - 0.2, -0.02, z - 0.24],
                    0.025,
                    0.025,
                    "metal_dark",
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
                b.beam(
                    [cx + 0.2, -0.30, z],
                    [cx + 0.2, -0.02, z - 0.24],
                    0.025,
                    0.025,
                    "metal_dark",
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
        }
        out.push(Arc::new(b.mesh(&format!("win_{seed}_{i}"))));
    }
    out
}

fn shop_unit_meshes(w: f32, h: f32, frame: &str, seed: &str) -> Vec<Arc<Mesh>> {
    let mut out = Vec::with_capacity(8);
    for i in 0..8 {
        let mut b = Builder::new(&format!("{seed}{w}{i}"));
        let mut r = rng(format!("{seed}s{w}{i}"));
        let hh = w / 2.0;
        let d = 0.35;
        let k = b.rng.random();
        for (a, bb, c, dd) in [
            ([-hh, 0.0, 0.0], [-hh, d, 0.0], [-hh, d, h], [-hh, 0.0, h]),
            ([hh, d, 0.0], [hh, 0.0, 0.0], [hh, 0.0, h], [hh, d, h]),
            ([-hh, d, h], [hh, d, h], [hh, 0.0, h], [-hh, 0.0, h]),
        ] {
            b.quad(a, bb, c, dd, "metal_dark", None, Some(k));
        }
        let zb = 0.55;
        let zt = h - 0.7;
        b.boxm([-hh, 0.12, 0.0], [hh, d, zb], frame, 0.012, None, None, "");
        b.boxm(
            [-hh, 0.12, zt],
            [hh, d, zt + 0.09],
            frame,
            0.008,
            None,
            None,
            "",
        );
        b.boxm(
            [-hh, 0.12, h - 0.10],
            [hh, d, h],
            frame,
            0.0,
            None,
            None,
            "",
        );
        let n = ((py_round(w / 1.25)).max(2)) as usize;
        let xs = linspace(-hh, hh, n + 1);
        for &x in &xs {
            b.boxm(
                [x - 0.035, 0.10, zb],
                [x + 0.035, d, h],
                frame,
                0.006,
                None,
                None,
                "",
            );
        }
        for j in 0..n {
            let x0 = xs[j];
            let x1 = xs[j + 1];
            let g = if r.random() < 0.75 {
                "bd_shop"
            } else {
                "glass_window"
            };
            pane(
                &mut b,
                x0 + 0.035,
                x1 - 0.035,
                zb,
                zt,
                0.2,
                0.0,
                &mut r,
                0.003,
                "bd_blind",
                g,
            );
            let top_g = ["glass_window", "bd_lit", "bd_blind"][r.choice(3)];
            pane(
                &mut b,
                x0 + 0.035,
                x1 - 0.035,
                zt + 0.09,
                h - 0.1,
                0.2,
                0.0,
                &mut r,
                0.003,
                "bd_blind",
                top_g,
            );
        }
        let j = r.integers(0, n);
        let x0 = xs[j];
        let x1 = xs[j + 1];
        b.boxm(
            [x0 + 0.04, 0.06, 0.0],
            [x1 - 0.04, 0.13, 2.25],
            frame,
            0.01,
            None,
            None,
            "",
        );
        b.quad(
            [x0 + 0.14, 0.055, 0.25],
            [x1 - 0.14, 0.055, 0.25],
            [x1 - 0.14, 0.055, 2.12],
            [x0 + 0.14, 0.055, 2.12],
            "glass_window",
            None,
            None,
        );
        b.boxm(
            [x0 + 0.16, 0.01, 1.0],
            [x0 + 0.19, 0.04, 1.4],
            "metal_alu",
            0.0,
            None,
            None,
            "",
        );
        out.push(Arc::new(b.mesh(&format!("shop_{seed}_{i}"))));
    }
    out
}

fn awning(
    b: &mut Builder,
    m: Mat4,
    x0: f32,
    x1: f32,
    z: f32,
    d: f32,
    mat: &str,
    drop: f32,
    _rails: bool,
) {
    let mut mb = Builder::new("aw");
    let fn_disp = |u: f32, v: f32| -> V3 {
        let t = (u * std::f32::consts::PI * (x1 - x0) / 1.2).sin();
        [0.0, 0.0, -0.05 * t * t * (v * std::f32::consts::PI).sin()]
    };
    let nu = ((x1 - x0) / 0.3) as i32;
    mb.grid(
        [x0, -d, z - drop],
        [x1 - x0, 0.0, 0.0],
        [0.0, d, drop],
        nu.max(6) as usize,
        5,
        mat,
        Some(&fn_disp),
        false,
        true,
        None,
    );
    mb.quad(
        [x0, -d, z - drop - 0.28],
        [x1, -d, z - drop - 0.28],
        [x1, -d, z - drop],
        [x0, -d, z - drop],
        mat,
        None,
        None,
    );
    for (x, s) in [(x0, 1.0f32), (x1, -1.0)] {
        let tri = vec![[x, -d, z - drop], [x, 0.0, z - drop], [x, 0.0, z]];
        let f: Vec<u32> = if s > 0.0 {
            vec![0, 1, 2]
        } else {
            vec![2, 1, 0]
        };
        mb.add(tri, vec![f], mat, None, None, false);
    }
    b.stamp_mb(&mb, &[m], true);
}

// ================================================================ a whole facade
type Row<'a> = (f32, f32, f32, Vec<f32>, &'a str);

fn facade(
    b: &mut Builder,
    kit: &mut Kit,
    m: Mat4,
    w: f32,
    z0: f32,
    z1: f32,
    wall_mat: &str,
    rows: &[Row],
    r: &mut Rng,
    rnd: Option<f32>,
    blank: f32,
) {
    let mut holes: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (zs, h, ww, xs, key) in rows {
        for &x in xs {
            if r.random() < blank {
                continue;
            }
            holes.push((x - ww / 2.0, x + ww / 2.0, *zs, *zs + *h));
            let n = kit.len(key);
            let lit = n == KIT_VARIANTS;
            let which = if lit {
                if r.random() < P_LIT {
                    0
                } else {
                    r.integers(1, n)
                }
            } else {
                r.integers(0, n)
            };
            let tm = m.mul(Mat4::t(x, 0.0, *zs));
            kit.add(key, tm, which);
        }
    }
    wall(b, m, w, z0, z1, &holes, wall_mat, rnd);
}

fn parapet_roof(
    b: &mut Builder,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z: f32,
    mat_wall: &str,
    coping: &str,
    roof: &str,
    h: f32,
    t: f32,
    lead: bool,
    skip: &str,
) {
    let zf = z - h;
    b.quad(
        [x0, y0, zf],
        [x1, y0, zf],
        [x1, y1, zf],
        [x0, y1, zf],
        roof,
        None,
        None,
    );
    let sides: [(&str, (f32, f32), (f32, f32)); 4] = [
        ("S", (x0, y0), (x1, y0 + t)),
        ("N", (x0, y1 - t), (x1, y1)),
        ("W", (x0, y0 + t), (x0 + t, y1 - t)),
        ("E", (x1 - t, y0 + t), (x1, y1 - t)),
    ];
    for (s, lo, hi) in sides {
        if skip.contains(s) {
            continue;
        }
        b.boxm(
            [lo.0, lo.1, zf],
            [hi.0, hi.1, z - 0.1],
            mat_wall,
            0.0,
            None,
            None,
            "zZ",
        );
        let l = (hi.0 - lo.0).max(hi.1 - lo.1);
        let ax = if hi.0 - lo.0 > hi.1 - lo.1 { 0 } else { 1 };
        let n = ((l / 1.4) as i32).max(1) as usize;
        for i in 0..n {
            let mut a = [lo.0, lo.1, z - 0.1];
            let mut c = [hi.0, hi.1, z];
            let u0 = a[ax];
            let u1 = c[ax];
            a[ax] = u0 + (u1 - u0) * i as f32 / n as f32 + 0.005;
            c[ax] = u0 + (u1 - u0) * (i + 1) as f32 / n as f32 - 0.005;
            a[1 - ax] -= 0.05;
            c[1 - ax] += 0.05;
            c[2] += b.rng.uniform(-0.006, 0.006);
            b.boxm(a, c, coping, 0.015, None, None, "");
        }
        if lead {
            let p = match s {
                "S" => ((x0 + t, y0 + t), (x1 - t, y0 + t + 0.03)),
                "N" => ((x0 + t, y1 - t - 0.03), (x1 - t, y1 - t)),
                "W" => ((x0 + t, y0 + t), (x0 + t + 0.03, y1 - t)),
                _ => ((x1 - t - 0.03, y0 + t), (x1 - t, y1 - t)),
            };
            let m = if roof != "roof_tar" {
                "roof_tar"
            } else {
                "metal_galv_dirty"
            };
            b.boxm(
                [p.0 .0, p.0 .1, zf],
                [p.1 .0, p.1 .1, zf + 0.38],
                m,
                0.0,
                None,
                None,
                "",
            );
        }
    }
}

fn tar_seams(
    b: &mut Builder,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z: f32,
    r: &mut Rng,
    mat: &str,
    pitch: f32,
) {
    for y in arange(y0, y1 - 0.2, pitch) {
        let mut x = x0;
        while x < x1 - 0.3 {
            let l = r.uniform(4.0, 10.0).min(x1 - x);
            let hi_y = (y + pitch + 0.06).min(y1);
            let hi_z = z + 0.006 + r.uniform(0.0, 0.006);
            b.boxm(
                [x, y, z - 0.02],
                [x + l - 0.02, hi_y, hi_z],
                mat,
                0.0,
                None,
                None,
                "zxy",
            );
            x += l;
        }
    }
}

// ================================================================ roof props / clutter
type ClutterEntry = (&'static str, PropParams, f32, f32);

fn clutter_table() -> [ClutterEntry; 13] {
    [
        ("rtu", PropParams::new().w(2.2).d(4.6), 2.6, 5.2),
        ("condenser", PropParams::new(), 1.3, 1.3),
        ("condenser", PropParams::new(), 1.3, 1.3),
        ("vent_mushroom", PropParams::new(), 0.9, 0.9),
        ("vent_goose", PropParams::new(), 0.7, 0.7),
        ("turbine", PropParams::new(), 0.8, 0.8),
        ("hatch", PropParams::new(), 1.4, 1.6),
        ("exhaust_hood", PropParams::new(), 1.7, 1.9),
        ("skylight_ridge", PropParams::new().w(2.2).d(4.5), 2.8, 5.0),
        ("vent_pipe", PropParams::new(), 0.4, 0.4),
        ("ac_pad", PropParams::new(), 2.6, 2.6),
        ("chiller_bank", PropParams::new().w(4.6).d(3.2), 5.2, 3.8),
        ("skylight_pyramid", PropParams::new(), 2.4, 2.4),
    ]
}

fn clutter(
    st: &mut State,
    b: &mut Builder,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z: f32,
    seed: &str,
    n: usize,
    avoid: &[(f32, f32, f32, f32)],
    only: Option<&[ClutterEntry]>,
) {
    if !st.opts.clutter {
        return;
    }
    let table = clutter_table();
    let mut r = rng(seed);
    let mut used: Vec<(f32, f32, f32, f32)> = avoid.to_vec();
    let mut spots: Vec<(f32, f32)> = Vec::new();
    for _ in 0..n * 4 {
        if spots.len() >= n {
            break;
        }
        let e = if let Some(o) = only {
            o[r.integers(0, o.len())]
        } else {
            table[r.integers(0, table.len())]
        };
        let (kind, params, mut w, mut d) = e;
        let turn = r.random() < 0.5;
        if turn {
            std::mem::swap(&mut w, &mut d);
        }
        if x1 - x0 < w + 0.4 || y1 - y0 < d + 0.4 {
            continue;
        }
        let x = r.uniform(x0 + w / 2.0, x1 - w / 2.0);
        let y = r.uniform(y0 + d / 2.0, y1 - d / 2.0);
        let hit = used.iter().any(|&(a, q, c, e)| {
            x - w / 2.0 < c + 0.3
                && x + w / 2.0 > a - 0.3
                && y - d / 2.0 < e + 0.3
                && y + d / 2.0 > q - 0.3
        });
        if hit {
            continue;
        }
        used.push((x - w / 2.0, y - d / 2.0, x + w / 2.0, y + d / 2.0));
        spots.push((x, y));
        let rot = (if turn { 90.0 } else { 0.0 }) + r.uniform(-1.5, 1.5);
        let seed_i = r.integers(0, 3) as u32;
        st.prop(kind, Mat4::t(x, y, z).mul(Mat4::r(rot, 2)), seed_i, params);
    }
    let a_spots: Vec<(f32, f32)> = spots.iter().step_by(2).copied().collect();
    let b_spots: Vec<(f32, f32)> = spots.iter().skip(1).step_by(2).copied().collect();
    for (&(xa, ya), &(xb, yb)) in a_spots.iter().zip(b_spots.iter()) {
        let k = r.uniform(0.03, 0.07);
        let mat = ["metal_galv_dirty", "metal_rust", "metal_galv"][r.choice(3)];
        let pts = vec![[xa, ya, z + 0.16], [xb, ya, z + 0.16], [xb, yb, z + 0.16]];
        b.tube(&pts, k, mat, 8, None, true, None);
        for s in linspace(0.15, 0.85, 4) {
            b.cbox(
                [xa + (xb - xa) * s, ya, z + 0.05],
                [0.12, 0.35, 0.10],
                "wood_plank",
                0.0,
                0.0,
                None,
                "",
            );
        }
    }
}

fn bulkhead(
    b: &mut Builder,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z: f32,
    h: f32,
    mat: &str,
    coping: &str,
) {
    b.boxm([x0, y0, z], [x1, y1, z + h], mat, 0.0, None, None, "z");
    b.boxm(
        [x0 - 0.12, y0 - 0.12, z + h],
        [x1 + 0.12, y1 + 0.12, z + h + 0.14],
        coping,
        0.02,
        None,
        None,
        "",
    );
    b.boxm(
        [x0 + 0.5, y0 - 0.04, z],
        [x0 + 1.45, y0 + 0.02, z + 2.1],
        "metal_dark",
        0.01,
        None,
        None,
        "",
    );
    b.boxm(
        [x0 + 0.42, y0 - 0.06, z + 2.1],
        [x0 + 1.53, y0 + 0.02, z + 2.2],
        "metal_grey",
        0.01,
        None,
        None,
        "",
    );
    b.boxm(
        [x1 - 1.2, y0 - 0.03, z + h - 1.2],
        [x1 - 0.4, y0 + 0.01, z + h - 0.5],
        "metal_louvre_dark",
        0.0,
        None,
        None,
        "",
    );
}

// ================================================================ signs
fn sign_box(
    b: &mut Builder,
    m: Mat4,
    w: f32,
    h: f32,
    face: &str,
    d: f32,
    frame: &str,
    stand: Option<f32>,
) {
    b.boxm(
        [-w / 2.0, 0.0, -h / 2.0],
        [w / 2.0, d, h / 2.0],
        frame,
        0.02,
        Some(m),
        None,
        "",
    );
    b.boxm(
        [-w / 2.0 + 0.07, -0.02, -h / 2.0 + 0.07],
        [w / 2.0 - 0.07, 0.0, h / 2.0 - 0.07],
        face,
        0.0,
        Some(m),
        None,
        "",
    );
    if let Some(s) = stand {
        for x in [-w * 0.35, w * 0.35] {
            for z in [-h * 0.35, h * 0.35] {
                let p0 = m.point([x, d, z]);
                let p1 = m.point([x, d + s, z]);
                b.beam(p0, p1, 0.08, 0.08, frame, [0.0, 0.0, 1.0], 0.0, None);
            }
        }
    }
}

fn fire_escape(b: &mut Builder, m: Mat4, x: f32, zs: &[f32], w: f32, d: f32) {
    let i_mat = "metal_black";
    let mut mb = Builder::new("fe");
    for (i, &z) in zs.iter().enumerate() {
        for y in linspace(-d, -0.05, 12) {
            mb.boxm(
                [x, y, z - 0.02],
                [x + w, y + 0.035, z],
                i_mat,
                0.0,
                None,
                None,
                "",
            );
        }
        for s in [x, x + w - 0.05] {
            mb.boxm(
                [s, -d, z - 0.10],
                [s + 0.05, 0.0, z - 0.02],
                i_mat,
                0.0,
                None,
                None,
                "",
            );
        }
        for k in [0.5f32, 1.0] {
            mb.boxm(
                [x, -d, z + k],
                [x + w, -d + 0.035, z + k + 0.035],
                i_mat,
                0.0,
                None,
                None,
                "",
            );
            for s in [x, x + w - 0.035] {
                mb.boxm(
                    [s, -d, z + k],
                    [s + 0.035, 0.0, z + k + 0.035],
                    i_mat,
                    0.0,
                    None,
                    None,
                    "",
                );
            }
        }
        for s in linspace(x, x + w - 0.02, 22) {
            mb.boxm(
                [s, -d, z],
                [s + 0.018, -d + 0.018, z + 1.0],
                i_mat,
                0.0,
                None,
                None,
                "",
            );
        }
        for s in [x + 0.2, x + w - 0.2] {
            mb.beam(
                [s, -d + 0.1, z - 0.05],
                [s, 0.0, z - 0.85],
                0.04,
                0.04,
                i_mat,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
        if i + 1 < zs.len() {
            let z2 = zs[i + 1];
            let (a, c) = if i % 2 == 0 {
                (x + w - 0.35, x + 0.55)
            } else {
                (x + 0.35, x + w - 0.55)
            };
            for y in [-d + 0.12, -d + 0.62] {
                mb.beam(
                    [a, y, z],
                    [c, y, z2],
                    0.03,
                    0.16,
                    i_mat,
                    [0.0, 0.0, 1.0],
                    0.0,
                    None,
                );
            }
            for t in linspace(0.04, 0.96, 13) {
                mb.boxm(
                    [a + (c - a) * t - 0.09, -d + 0.12, z + (z2 - z) * t],
                    [a + (c - a) * t + 0.09, -d + 0.62, z + (z2 - z) * t + 0.025],
                    i_mat,
                    0.0,
                    None,
                    None,
                    "",
                );
            }
            mb.beam(
                [a, -d + 0.12, z + 0.9],
                [c, -d + 0.12, z2 + 0.9],
                0.03,
                0.03,
                i_mat,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
    b.stamp_mb(&mb, &[m], false);
}

// ================================================================ DARK1 / DARK2
fn cells_fin(bay: f32, fl: f32) -> Vec<Arc<Mesh>> {
    let mut out = Vec::with_capacity(18);
    for i in 0..18 {
        let mut b = Builder::new(&format!("d1{i}"));
        let mut r = rng(format!("d1v{i}"));
        let lit = i >= 16;
        let zs = 0.92f32;
        let bl = [0.0f32, 0.0, 0.35, 0.6, 0.85, 1.0][r.choice(6)];
        b.boxm(
            [0.06, 0.03, 0.03],
            [bay - 0.06, 0.10, zs - 0.05],
            "metal_dark",
            0.008,
            None,
            None,
            "",
        );
        b.boxm(
            [0.06, 0.0, zs - 0.05],
            [bay - 0.06, 0.12, zs + 0.02],
            "metal_grey",
            0.006,
            None,
            None,
            "",
        );
        b.boxm(
            [0.06, 0.02, fl - 0.03],
            [bay - 0.06, 0.12, fl + 0.03],
            "metal_dark",
            0.0,
            None,
            None,
            "",
        );
        b.boxm(
            [0.06, 0.02, 2.72],
            [bay - 0.06, 0.10, 2.77],
            "metal_dark",
            0.004,
            None,
            None,
            "",
        );
        for (x0, x1) in [(0.06, bay / 2.0 - 0.02), (bay / 2.0 + 0.02, bay - 0.06)] {
            let f = (bl + r.uniform(-0.12, 0.12)).clamp(0.0, 1.0);
            let (m1, m2): (&str, &str) = if lit {
                ("bd_lit_cool", "bd_lit_cool")
            } else {
                ("bd_blind_dark", "glass_curtain")
            };
            pane(
                &mut b,
                x0,
                x1,
                zs + 0.02,
                2.72,
                0.07,
                ((f * 2.6 - 0.8) / 1.8).clamp(0.0, 1.0),
                &mut r,
                0.005,
                m1,
                m2,
            );
            pane(
                &mut b,
                x0,
                x1,
                2.77,
                fl - 0.03,
                0.07,
                if f > 0.3 { 1.0 } else { 0.0 },
                &mut r,
                0.004,
                m1,
                m2,
            );
        }
        b.boxm(
            [bay / 2.0 - 0.022, -0.03, 0.0],
            [bay / 2.0 + 0.022, 0.1, fl],
            "metal_grey",
            0.0,
            None,
            None,
            "Y",
        );
        b.boxm(
            [-0.065, -0.27, 0.012],
            [0.065, -0.21, fl - 0.012],
            "bd_fin",
            0.012,
            None,
            None,
            "",
        );
        b.boxm(
            [-0.03, -0.21, 0.0],
            [0.03, 0.1, fl],
            "metal_grey",
            0.0,
            None,
            None,
            "yY",
        );
        out.push(Arc::new(b.mesh(&format!("d1_{i}"))));
    }
    out
}

fn cells_band(bay: f32, fl: f32, lit_at: usize) -> Vec<Arc<Mesh>> {
    let mut out = Vec::with_capacity(20);
    for i in 0..20 {
        let mut b = Builder::new(&format!("d2{i}"));
        let mut r = rng(format!("d2v{i}"));
        let lit = i >= lit_at;
        let bl = [0.0f32, 0.0, 0.2, 0.45, 0.7][r.choice(5)];
        for z in [0.0f32, 0.74] {
            b.boxm(
                [0.0, -0.17, z],
                [bay, 0.08, z + 0.085],
                "bd_fin",
                0.010,
                None,
                None,
                "",
            );
        }
        b.boxm(
            [0.05, 0.02, 0.10],
            [bay - 0.05, 0.10, 0.73],
            "metal_dark",
            0.008,
            None,
            None,
            "",
        );
        for z in linspace(0.2, 0.64, 5) {
            b.boxm(
                [0.08, -0.005, z - 0.012],
                [bay - 0.08, 0.03, z + 0.012],
                "metal_grey",
                0.0,
                None,
                None,
                "",
            );
        }
        let (m1, m2): (&str, &str) = if lit {
            ("bd_lit_cool", "bd_lit_cool")
        } else {
            ("bd_blind_dark", "glass_curtain")
        };
        let (x0, x1, zt) = (0.035f32, bay - 0.035, 3.35f32);
        let f = if bl != 0.0 {
            (bl + r.uniform(-0.1, 0.1)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        pane(&mut b, x0, x1, 0.84, zt, 0.06, f, &mut r, 0.006, m1, m2);
        pane(
            &mut b,
            x0,
            x1,
            zt + 0.05,
            fl,
            0.06,
            if f > 0.05 { 1.0 } else { 0.0 },
            &mut r,
            0.005,
            m1,
            m2,
        );
        b.boxm(
            [x0, 0.0, zt],
            [x1, 0.08, zt + 0.05],
            "metal_grey",
            0.0,
            None,
            None,
            "",
        );
        b.boxm(
            [-0.032, -0.13, 0.0],
            [0.032, 0.08, fl],
            "bd_fin",
            0.008,
            None,
            None,
            "",
        );
        out.push(Arc::new(b.mesh(&format!("d2_{i}"))));
    }
    out
}

fn curtain(
    kit: &mut Kit,
    key: &str,
    m: Mat4,
    w: f32,
    z0: f32,
    floors: usize,
    fl: f32,
    bays: usize,
    r: &mut Rng,
    nplain: usize,
    p_lit: f32,
    lit_floors: &[usize],
    p_floor: f32,
) {
    let bay = w / bays as f32;
    let n = kit.len(key);
    for k in 0..floors {
        let mood: Vec<usize> = (0..4).map(|_| r.integers(0, nplain)).collect();
        for i in 0..bays {
            let ww = if r.random() < p_lit || (lit_floors.contains(&k) && r.random() < p_floor) {
                r.integers(nplain, n)
            } else if r.random() < 0.55 {
                mood[r.integers(0, 4)]
            } else {
                r.integers(0, nplain)
            };
            let tm = m.mul(Mat4::t(i as f32 * bay, 0.0, z0 + k as f32 * fl));
            kit.add(key, tm, ww);
        }
    }
}

// ================================================================ DARK towers
fn dark_towers(st: &mut State) {
    let mut b = Builder::new("dark");
    let mut r = rng("dark");
    let (yf, yb, zt): (f32, f32, f32) = (16.0, 60.0, 172.0);
    // ---- DARK1
    let (x0, x1) = (47.3f32, 79.0f32);
    let fl = 3.55 * DK;
    let cw = 0.72f32;
    let z0 = -3.0f32;
    let nf = 42usize;
    let bays = 21usize;
    let w = x1 - x0 - 2.0 * cw;
    let bay = w / bays as f32;
    let cell = bay / DK;
    st.kit.define("d1", cells_fin(cell, 3.55));
    curtain(
        &mut st.kit,
        "d1",
        Mat4::t(x0 + cw, yf, z0).mul(Mat4::s(DK, DK, DK)),
        w / DK,
        0.0,
        nf,
        3.55,
        bays,
        &mut r,
        16,
        0.012,
        &[],
        0.2,
    );
    let wy = yb - yf - 2.0 * cw;
    let by = py_round(wy / bay).max(1) as usize;
    let fit = Mat4::s(wy / by as f32 / bay, 1.0, 1.0);
    for k in 0..nf {
        for i in 0..by {
            let tm = Mat4::t(x0, yb - cw, z0)
                .mul(Mat4::r(-90.0, 2))
                .mul(Mat4::t(i as f32 * wy / by as f32, 0.0, k as f32 * fl))
                .mul(fit)
                .mul(Mat4::s(DK, DK, DK));
            let which = r.integers(0, 16);
            st.kit.add("d1", tm, which);
        }
    }
    for (px, py) in [(x0, yf), (x1 - cw, yf), (x0, yb - cw)] {
        for k in 0..nf {
            let ylo = if py == yf { py - 0.31 } else { py };
            b.boxm(
                [px, ylo, z0 + k as f32 * fl + 0.012],
                [px + cw, py + cw, z0 + (k + 1) as f32 * fl - 0.012],
                "bd_fin",
                0.02,
                None,
                None,
                "",
            );
        }
    }
    b.boxm(
        [x0 + 0.12, yf + 0.14, 0.0],
        [x1, yb - 0.1, zt - 2.0],
        "interior_dark",
        0.0,
        None,
        None,
        "z",
    );
    // ---- recess between the towers
    let xr = 79.8f32;
    b.boxm(
        [x1, yf + 1.05, 0.0],
        [xr, yb, zt],
        "metal_dark",
        0.0,
        None,
        None,
        "z",
    );
    for z in arange(2.0, 168.0, fl) {
        b.boxm(
            [x1, yf + 0.95, z],
            [xr, yf + 1.07, z + 0.14],
            "metal_grey",
            0.0,
            None,
            None,
            "",
        );
    }
    b.tube(
        &[
            [(x1 + xr) / 2.0, yf + 0.7, 3.0],
            [(x1 + xr) / 2.0, yf + 0.7, 168.0],
        ],
        0.10,
        "metal_galv_dirty",
        8,
        None,
        true,
        None,
    );
    // ---- DARK2
    let (x0b, x1b) = (xr, 116.1f32);
    let fl2 = 4.345 * DK;
    let z0b = -1.88f32;
    let cw2 = 0.64f32;
    let nf2 = 34usize;
    let bays2 = 24usize;
    let w2 = x1b - x0b - 2.0 * cw2;
    let cell2 = w2 / bays2 as f32 / DK;
    st.kit.define("d2", cells_band(cell2, 4.345, 16));
    curtain(
        &mut st.kit,
        "d2",
        Mat4::t(x0b + cw2, yf, z0b).mul(Mat4::s(DK, DK, DK)),
        w2 / DK,
        0.0,
        nf2,
        4.345,
        bays2,
        &mut r,
        16,
        0.006,
        &[7, 9],
        0.2,
    );
    for px in [x0b, x1b - cw2] {
        for k in 0..nf2 {
            b.boxm(
                [px, yf - 0.23, z0b + k as f32 * fl2 + 0.012],
                [px + cw2, yf + cw2, z0b + (k + 1) as f32 * fl2 - 0.012],
                "bd_fin",
                0.02,
                None,
                None,
                "",
            );
        }
    }
    b.boxm(
        [x0b, yf + 0.12, 0.0],
        [x1b - 0.02, yb, zt - 4.0],
        "interior_dark",
        0.0,
        None,
        None,
        "z",
    );
    st.obj(&mut b, "bd_dark");
}

// ================================================================ STEP and neighbours
fn seams(b: &mut Builder, x0: f32, x1: f32, y0: f32, y1: f32, z: f32, p: f32, m: &str) {
    for x in arange(x0, x1, p) {
        b.boxm(
            [x - 0.012, y0, z],
            [x + 0.012, y1, z + 0.045],
            m,
            0.0,
            None,
            None,
            "",
        );
    }
}

fn vault(b: &mut Builder, x0: f32, x1: f32, y0: f32, y1: f32, z: f32, h: f32, mat: &str) {
    let xm = (x0 + x1) / 2.0;
    let u = 0.55f32;
    b.boxm(
        [x0, y0, z - 0.1],
        [x1, y1, z + u],
        "metal_galv_dirty",
        0.0,
        None,
        None,
        "zZ",
    );
    for (y, s) in [(y0, 1.0f32), (y1, -1.0)] {
        let tri = vec![[x0, y, z + u], [x1, y, z + u], [xm, y, z + u + h]];
        let f = if s > 0.0 {
            vec![0u32, 1, 2]
        } else {
            vec![2u32, 1, 0]
        };
        b.add(tri, vec![f], mat, None, None, false);
    }
    let o = 0.14f32;
    let k = o * h / (xm - x0);
    for yy in arange(y0, y1 - 0.01, 0.62) {
        let y2 = (yy + 0.62).min(y1);
        b.quad(
            [xm, yy, z + u + h],
            [xm, y2, z + u + h],
            [x0 - o, y2, z + u - k],
            [x0 - o, yy, z + u - k],
            mat,
            None,
            None,
        );
        b.quad(
            [xm, y2, z + u + h],
            [xm, yy, z + u + h],
            [x1 + o, yy, z + u - k],
            [x1 + o, y2, z + u - k],
            mat,
            None,
            None,
        );
        for xe in [x0 - o, x1 + o] {
            b.beam(
                [xm, yy, z + u + h + 0.015],
                [xe, yy, z + u - k + 0.015],
                0.03,
                0.05,
                mat,
                [0.0, 0.0, 1.0],
                0.0,
                None,
            );
        }
    }
    b.tube(
        &[
            [xm, y0 - 0.05, z + u + h + 0.03],
            [xm, y1 + 0.05, z + u + h + 0.03],
        ],
        0.07,
        mat,
        8,
        None,
        true,
        None,
    );
    for xe in [x0 - o - 0.05, x1 + o + 0.05] {
        b.tube(
            &[[xe, y0, z + u - k - 0.03], [xe, y1, z + u - k - 0.03]],
            0.07,
            "metal_galv",
            8,
            None,
            true,
            None,
        );
    }
    for q in linspace(z + u + 0.2, z + u + h * 0.55, 6) {
        b.boxm(
            [xm - 0.5, y0 - 0.03, q],
            [xm + 0.5, y0 + 0.01, q + 0.05],
            "metal_louvre_dark",
            0.0,
            None,
            None,
            "",
        );
    }
}

fn masonry_tower(st: &mut State) {
    let mut b = Builder::new("mas");
    let mut r = rng("mas");
    let m = "concrete_clean";
    st.kit.define(
        "mas",
        window_unit_meshes(
            1.95 * 1.149,
            1.85 * 1.149,
            m,
            "limestone",
            "metal_grey",
            "dh",
            0.34,
            2,
            "mas",
            0.10,
            false,
            true,
            Lintel::None,
            false,
        ),
    );
    let q = 1.149f32;
    let (x0, x1, y) = (116.2f32, 150.8f32, 14.5f32);
    let fl = 3.15 * q;
    let (m0, w0) = south(x0, x1, y);
    let z0 = 0.73f32;
    let pitch = 3.52 * q;
    let mut rows: Vec<Row> = Vec::new();
    for k in 1..41 {
        let xs: Vec<f32> = (0..8).map(|j| 1.75 * q + pitch * j as f32).collect();
        rows.push((z0 + k as f32 * fl, 1.85 * q, 1.95 * q, xs, "mas"));
    }
    facade(
        &mut b,
        &mut st.kit,
        m0,
        w0,
        0.0,
        150.0,
        m,
        &rows,
        &mut r,
        None,
        0.0,
    );
    for k in 1..41 {
        b.boxm(
            [0.0, -0.006, z0 + k as f32 * fl - 0.63],
            [w0, 0.0, z0 + k as f32 * fl - 0.61],
            "interior_dark",
            0.0,
            Some(m0),
            None,
            "",
        );
    }
    for j in 0..8 {
        let x = 3.51 * q + pitch * j as f32;
        b.boxm(
            [x - 0.25, -0.12, 0.0],
            [x + 0.25, 0.0, 150.0],
            m,
            0.02,
            Some(m0),
            None,
            "",
        );
    }
    let (m2, w2) = west(y, 44.0, x0);
    wall(&mut b, m2, w2, 0.0, 150.0, &[], m, None);
    st.obj(&mut b, "bd_masonry");
}

fn step_tower(st: &mut State) {
    let mut b = Builder::new("step");
    let mut r = rng("step");
    let w_mat = "limestone";
    let tr = "limestone";
    st.kit.define(
        "st_arch",
        window_unit_meshes(
            0.82,
            1.95,
            w_mat,
            tr,
            "metal_dark",
            "dh",
            0.26,
            1,
            "starch",
            0.0,
            false,
            true,
            Lintel::Arch,
            false,
        ),
    );
    st.kit.define(
        "st",
        window_unit_meshes(
            0.82,
            1.75,
            w_mat,
            tr,
            "metal_dark",
            "dh",
            0.24,
            1,
            "st",
            0.12,
            false,
            true,
            Lintel::Box,
            false,
        ),
    );
    let x1 = 126.0f32;
    let singles = |x0: f32, off: f32, n: usize| -> Vec<f32> {
        (0..n).map(|i| off - x0 + 1.6 * i as f32).collect()
    };
    let triples = |x0: f32, n: usize| -> Vec<f32> {
        let mut out = vec![92.7 - x0];
        for g in 0..n {
            for k in 0..3 {
                out.push(95.2 - x0 + 5.6 * g as f32 + 1.55 * k as f32);
            }
        }
        out
    };
    let studs = |xs: &[f32], is_list: bool| -> Vec<f32> {
        if is_list {
            xs[..xs.len() - 1].iter().map(|&x| x + 0.8).collect()
        } else {
            xs.windows(2).map(|p| (p[0] + p[1]) / 2.0).collect()
        }
    };
    // tier 1
    let (x0, yf, yb) = (91.0f32, -25.5f32, -15.2f32);
    let mist = [
        (south(x0, x1, yf), singles(x0, 92.5, 21), true),
        (west(yf, yb, x0), steps(yb - yf, 2.6, 1.5, None), false),
    ];
    for ((m, w), xs, is_list) in &mist {
        let rows = [
            (75.95f32, 1.95f32, 0.82f32, xs.clone(), "st_arch"),
            (71.35, 1.75, 0.82, xs.clone(), "st"),
        ];
        facade(
            &mut b,
            &mut st.kit,
            *m,
            *w,
            69.5,
            78.85,
            w_mat,
            &rows,
            &mut r,
            None,
            0.0,
        );
        band(&mut b, *m, *w, 74.25, 0.34, 0.22, tr, true, 0.02, 1.6);
        band(&mut b, *m, *w, 73.95, 0.22, 0.10, tr, true, 0.02, 1.6);
        cornice(&mut b, *m, *w, 79.75, tr, 0.62, 0.95, 0.5, 0.0);
        for x in studs(xs, *is_list) {
            b.boxm(
                [x - 0.16, -0.07, 75.2],
                [x + 0.16, 0.0, 78.75],
                tr,
                0.012,
                Some(*m),
                None,
                "",
            );
        }
    }
    parapet_roof(
        &mut b,
        x0,
        x1,
        yf,
        yb,
        80.1,
        w_mat,
        tr,
        "roof_silver",
        0.9,
        0.4,
        true,
        "",
    );
    for (i, vx) in [100.3f32, 106.9, 113.5, 120.1].iter().enumerate() {
        let _ = i;
        vault(
            &mut b,
            vx - 2.85,
            vx + 2.85,
            yf + 0.75,
            yb - 0.9,
            79.2,
            2.3,
            "bd_zinc",
        );
    }
    let only: [ClutterEntry; 5] = [
        ("condenser", PropParams::new(), 1.2, 1.2),
        ("vent_mushroom", PropParams::new(), 0.9, 0.9),
        ("fan", PropParams::new().r(0.55), 1.3, 1.3),
        ("vent_goose", PropParams::new(), 0.6, 0.6),
        ("exhaust_hood", PropParams::new(), 1.5, 1.7),
    ];
    clutter(
        st,
        &mut b,
        x0 + 0.7,
        97.1,
        yf + 0.8,
        yb - 0.8,
        79.25,
        "stepclut",
        12,
        &[(97.0, -30.0, 130.0, 0.0)],
        Some(&only),
    );
    // tier 2
    let (y2, x2) = (-29.0f32, 90.6f32);
    let t2 = [
        (south(x2, x1, y2), triples(x2, 6), true),
        (west(y2, -6.0, x2), steps(23.0, 2.6, 1.5, None), false),
    ];
    for ((m, w), xs, _) in &t2 {
        let rows = [(67.75f32, 1.75f32, 0.82f32, xs.clone(), "st")];
        facade(
            &mut b,
            &mut st.kit,
            *m,
            *w,
            66.2,
            70.0,
            w_mat,
            &rows,
            &mut r,
            None,
            0.0,
        );
        band(&mut b, *m, *w, 69.75, 0.30, 0.24, tr, true, 0.02, 1.5);
    }
    b.quad(
        [x2, y2, 69.95],
        [x1, y2, 69.95],
        [x1, -6.0, 69.95],
        [x2, -6.0, 69.95],
        "bd_zinc",
        None,
        None,
    );
    seams(&mut b, x2 + 0.2, x1, y2 + 0.1, yf, 69.95, 0.6, "bd_zinc");
    let (py, px, pz) = (y2, x2, 69.98f32);
    b.boxm(
        [px + 0.02, py + 0.02, pz],
        [x1, py + 0.22, pz + 0.32],
        tr,
        0.02,
        None,
        None,
        "",
    );
    b.boxm(
        [px + 0.02, py + 0.22, pz],
        [px + 0.22, -6.0, pz + 0.32],
        tr,
        0.02,
        None,
        None,
        "",
    );
    // tier 3
    let y3 = -31.2f32;
    let x3 = 90.0f32;
    let zr: Vec<f32> = (0..19).map(|i| 66.0 - 0.95 - 3.42 * i as f32).collect();
    let well: Vec<V3> = (0..19)
        .filter(|&i| zr[i] > 1.0)
        .map(|i| [zr[i], 1.75, 0.82])
        .collect();
    let t3 = [
        (south(x3, x1, y3), triples(x3, 6)),
        (west(y3, -6.0, x3), steps(25.2, 2.6, 1.5, None)),
    ];
    for ((m, w), xs) in &t3 {
        let rows: Vec<Row> = well
            .iter()
            .map(|&[z, h, ww]| (z, h, ww, xs.clone(), "st"))
            .collect();
        facade(
            &mut b,
            &mut st.kit,
            *m,
            *w,
            0.0,
            67.4,
            w_mat,
            &rows,
            &mut r,
            None,
            0.02,
        );
        band(&mut b, *m, *w, 67.1, 0.36, 0.34, tr, true, 0.02, 1.5);
        band(&mut b, *m, *w, 66.82, 0.22, 0.18, tr, true, 0.02, 1.5);
        for idx in [4usize, 9, 14] {
            band(
                &mut b,
                *m,
                *w,
                zr[idx] + 2.6,
                0.26,
                0.16,
                tr,
                true,
                0.02,
                1.6,
            );
        }
        b.tube(
            &[
                m.point([w * 0.985, -0.12, 4.0]),
                m.point([w * 0.985, -0.12, 66.7]),
            ],
            0.065,
            "bd_copper",
            8,
            None,
            true,
            None,
        );
    }
    b.quad(
        [x3, y3, 67.4],
        [x1, y3, 67.4],
        [x1, -6.0, 67.4],
        [x3, -6.0, 67.4],
        "bd_zinc",
        None,
        None,
    );
    seams(&mut b, x3 + 0.2, x1, y3 + 0.1, y2, 67.4, 0.6, "bd_zinc");
    b.quad(
        [x1, y3, 0.0],
        [x1, -6.0, 0.0],
        [x1, -6.0, 79.0],
        [x1, y3, 79.0],
        w_mat,
        None,
        None,
    );
    st.obj(&mut b, "bd_step");
    masonry_tower(st);
}

fn low_finned(st: &mut State) {
    let mut b = Builder::new("low");
    let mut r = rng("low");
    let (x0, x1, y0, y1, z) = (77.3f32, 86.3f32, -37.4f32, -14.2f32, 58.8f32);
    b.boxm(
        [x0 + 0.1, y0 + 0.12, 0.0],
        [x1 - 0.12, y1, z - 1.2],
        "interior_dark",
        0.0,
        None,
        None,
        "zZ",
    );
    let fl = 3.55f32;
    let (m, w) = south(x0, x1, y0);
    let n = 6usize;
    let bay = (w - 0.8) / n as f32;
    st.kit.define("lowc", cells_fin(bay, fl));
    curtain(
        &mut st.kit,
        "lowc",
        m.mul(Mat4::t(0.4, 0.0, 0.0)),
        w - 0.8,
        z - 1.4 - 12.0 * fl,
        12,
        fl,
        n,
        &mut r,
        16,
        0.03,
        &[],
        0.2,
    );
    let (me, we) = east(y0, y1, x1);
    let ne = ((we - 0.8) / bay) as i32;
    let ne = ne.max(1) as usize;
    curtain(
        &mut st.kit,
        "lowc",
        me.mul(Mat4::t(0.4, 0.0, 0.0))
            .mul(Mat4::s((we - 0.8) / (ne as f32 * bay), 1.0, 1.0)),
        ne as f32 * bay,
        z - 1.4 - 12.0 * fl,
        12,
        fl,
        ne,
        &mut r,
        16,
        0.03,
        &[],
        0.2,
    );
    for (px, py) in [(x0, y0), (x1 - 0.4, y0), (x1 - 0.4, y1 - 0.4)] {
        b.boxm(
            [px, py - 0.2, 0.0],
            [px + 0.4, py + 0.4, z - 1.4],
            "bd_fin",
            0.02,
            None,
            None,
            "",
        );
    }
    b.boxm(
        [x0, y0 - 0.3, z - 1.4],
        [x1 + 0.3, y0 + 0.1, z - 0.1],
        "metal_dark",
        0.02,
        None,
        None,
        "",
    );
    b.boxm(
        [x1 - 0.1, y0 + 0.1, z - 1.4],
        [x1 + 0.3, y1, z - 0.1],
        "metal_dark",
        0.02,
        None,
        None,
        "",
    );
    parapet_roof(
        &mut b,
        x0,
        x1 + 0.3,
        y0 - 0.3,
        y1,
        z,
        "stucco_grey",
        "metal_alu",
        "roof_membrane_grey",
        1.0,
        0.3,
        true,
        "",
    );
    let zf = z - 1.0;
    tar_seams(
        &mut b,
        x0 + 0.6,
        x1 - 0.4,
        y0 + 0.3,
        y1 - 0.6,
        zf,
        &mut r,
        "roof_membrane_grey",
        1.8,
    );
    b.boxm(
        [78.5, -22.0, zf],
        [85.2, -15.5, zf + 2.6],
        "metal_louvre_dark",
        0.03,
        None,
        None,
        "",
    );
    b.boxm(
        [78.3, -22.2, zf + 2.6],
        [85.4, -15.3, zf + 2.8],
        "metal_galv_dirty",
        0.03,
        None,
        None,
        "",
    );
    for x in arange(78.8, 85.1, 0.65) {
        b.boxm(
            [x, -22.10, zf + 0.1],
            [x + 0.07, -22.0, zf + 2.55],
            "metal_galv_dirty",
            0.0,
            None,
            None,
            "",
        );
    }
    for x in arange(78.4, 85.3, 1.2) {
        b.boxm(
            [x, -22.2, zf + 2.8],
            [x + 0.05, -15.3, zf + 2.86],
            "metal_grey",
            0.0,
            None,
            None,
            "",
        );
    }
    let low_props: [(f32, f32, &str); 4] = [
        (79.5, -20.4, "vent_mushroom"),
        (81.0, -17.6, "exhaust_hood"),
        (82.8, -20.2, "fan"),
        (84.4, -18.0, "turbine"),
    ];
    for (i, &(x, y, k)) in low_props.iter().enumerate() {
        let p = if i == 2 {
            PropParams::new().r(0.7)
        } else {
            PropParams::new()
        };
        st.prop(k, Mat4::t(x, y, zf + 2.8), i as u32, p);
    }
    b.tube(
        &[
            [79.0, -16.2, zf + 2.95],
            [84.9, -16.2, zf + 2.95],
            [84.9, -22.4, zf + 2.95],
            [84.9, -22.4, zf + 0.1],
        ],
        0.09,
        "metal_galv",
        10,
        None,
        true,
        None,
    );
    st.prop(
        "cooling_tower",
        Mat4::t(82.2, -32.5, zf),
        1,
        PropParams::new().w(5.5).d(3.4).h(2.8).nx(2).ny(1),
    );
    st.prop(
        "lattice_mast",
        Mat4::t(81.5, -25.5, zf),
        1,
        PropParams::new().h(11.0).w(0.9).panels(5).drums(3),
    );
    st.prop("whips", Mat4::t(84.0, -20.0, zf), 0, PropParams::new());
    clutter(
        st,
        &mut b,
        x0 + 1.0,
        x1 - 1.0,
        y0 + 1.0,
        -15.0,
        zf,
        "lowclut",
        12,
        &[
            (78.0, -23.0, 86.0, -15.0),
            (79.0, -35.0, 85.5, -30.0),
            (80.0, -27.5, 83.0, -24.0),
        ],
        None,
    );
    st.obj(&mut b, "bd_low");
    st.shadow_card(
        "bd_low_shade",
        &[([76.95, -38.0, 59.5], [77.05, -14.5, 70.0])],
    );
}

fn right_edge(st: &mut State) {
    let mut b = Builder::new("re");
    let mut r = rng("re");
    let mut m = "brick_brown";
    st.kit.define(
        "rb",
        window_unit_meshes(
            1.65,
            1.85,
            m,
            "limestone",
            "metal_dark",
            "dh",
            0.24,
            2,
            "rb",
            0.38,
            false,
            true,
            Lintel::Box,
            false,
        ),
    );
    let (x0, x1, y0, y1, z) = (98.2f32, 124.0f32, -59.5f32, -39.6f32, 76.0f32);
    let fl = 3.75f32;
    for (mm, ww) in [west(y0, y1, x0), south(x0, x1, y0)] {
        let xs: Vec<f32> = if ww < 21.0 {
            let k = (((ww - 5.0) / 4.15) as i32 + 1).max(1);
            (0..k).map(|i| 3.5 + 4.15 * i as f32).collect()
        } else {
            steps(ww, 4.15, 2.6, None)
        };
        let rows: Vec<Row> = (0..19)
            .filter(|&k| 71.9 - fl * k as f32 > 3.0)
            .map(|k| {
                let xs2 = xs.clone();
                (71.9 - 0.95 - fl * k as f32, 1.85, 1.65, xs2, "rb")
            })
            .collect();
        facade(
            &mut b,
            &mut st.kit,
            mm,
            ww,
            0.0,
            z - 0.1,
            m,
            &rows,
            &mut r,
            None,
            0.0,
        );
        for zz in [z - 1.5, 71.9 - 0.95 - fl * 5.0 - 0.5] {
            band(&mut b, mm, ww, zz, 0.28, 0.14, "limestone", true, 0.02, 1.6);
        }
    }
    let (mn, wn) = north(x0, x1, y1);
    wall(&mut b, mn, wn, 0.0, z - 0.1, &[], m, None);
    parapet_roof(
        &mut b,
        x0,
        x1,
        y0,
        y1,
        z,
        m,
        "limestone",
        "roof_tar",
        1.1,
        0.35,
        true,
        "",
    );
    let zf = z - 1.1;
    tar_seams(
        &mut b,
        x0 + 0.4,
        x1 - 0.4,
        y0 + 0.4,
        y1 - 0.4,
        zf,
        &mut r,
        "roof_tar",
        1.0,
    );
    bulkhead(
        &mut b,
        103.2,
        107.4,
        -48.5,
        -43.0,
        zf,
        3.3,
        "stucco_grey",
        "metal_galv_dirty",
    );
    bulkhead(
        &mut b,
        109.0,
        117.0,
        -52.0,
        -44.0,
        zf,
        4.6,
        "stucco_grey",
        "metal_galv_dirty",
    );
    clutter(
        st,
        &mut b,
        x0 + 0.8,
        x1 - 1.0,
        y0 + 0.8,
        y1 - 0.8,
        zf,
        "rbclut",
        12,
        &[(102.8, -49.5, 107.8, -42.5), (108.6, -53.0, 117.4, -43.5)],
        None,
    );
    // ---- orange loft
    m = "brick_tan";
    st.kit.define(
        "or",
        window_unit_meshes(
            1.55,
            1.95,
            m,
            "limestone",
            "metal_dark",
            "dh",
            0.26,
            1,
            "or",
            0.30,
            false,
            true,
            Lintel::Box,
            false,
        ),
    );
    let x1o = 112.0f32;
    let zz = 85.3f32;
    let fl2 = 3.65f32;
    for &(ya, yb, x, zt) in &[
        (-85.8f32, -80.2f32, 83.0f32, zz),
        (-102.8, -88.4, 83.0, zz),
        (-88.4, -85.8, 86.0, zz),
        (-96.0, -81.0, 85.2, 92.6),
    ] {
        let (mm, ww) = west(ya, yb, x);
        let n = ((ww / 2.75) as i32).max(1) as usize;
        let xs: Vec<f32> = (0..n).map(|i| (i as f32 + 0.5) * ww / n as f32).collect();
        let zb = if zt == zz { 0.0 } else { zz - 2.0 };
        let thresh = zb + if zb != 0.0 { 1.0 } else { 2.0 };
        let rows: Vec<Row> = if ww > 3.0 {
            (0..22)
                .filter(|&k| zt - 3.9 - fl2 * k as f32 > thresh)
                .map(|k| {
                    let xs2 = xs.clone();
                    (zt - 3.9 - fl2 * k as f32, 1.95, 1.55, xs2, "or")
                })
                .collect()
        } else {
            Vec::new()
        };
        facade(
            &mut b,
            &mut st.kit,
            mm,
            ww,
            zb,
            zt - 0.1,
            m,
            &rows,
            &mut r,
            None,
            0.0,
        );
        band(
            &mut b,
            mm,
            ww,
            zt - 1.0,
            0.22,
            0.10,
            "limestone",
            true,
            0.02,
            1.4,
        );
        band(
            &mut b,
            mm,
            ww,
            zt - 3.9 - fl2 * 3.0 - 0.55,
            0.24,
            0.10,
            "limestone",
            true,
            0.02,
            1.4,
        );
        let (ms, ws) = south(x, x1o, ya);
        wall(&mut b, ms, ws, zb, zt - 0.1, &[], m, None);
        let (mn2, wn2) = north(x, x1o, yb);
        wall(&mut b, mn2, wn2, zb, zt - 0.1, &[], m, None);
        if ww > 3.0 {
            parapet_roof(
                &mut b,
                x,
                x1o,
                ya,
                yb,
                zt,
                m,
                "metal_galv_dirty",
                "roof_tar",
                0.95,
                0.35,
                true,
                "",
            );
            b.tube(
                &[[x - 0.1, yb - 0.4, 4.0], [x - 0.1, yb - 0.4, zt - 1.2]],
                0.07,
                "metal_rust_dark",
                8,
                None,
                true,
                None,
            );
        }
    }
    b.quad(
        [86.0, -88.4, zz - 1.0],
        [x1o, -88.4, zz - 1.0],
        [x1o, -85.8, zz - 1.0],
        [86.0, -85.8, zz - 1.0],
        "roof_tar",
        None,
        None,
    );
    st.prop(
        "condenser",
        Mat4::t(84.3, -98.2, zz - 0.95),
        1,
        PropParams::new(),
    );
    st.prop(
        "vent_mushroom",
        Mat4::t(84.4, -100.2, zz - 0.95),
        1,
        PropParams::new(),
    );
    st.prop(
        "vent_goose",
        Mat4::t(84.2, -83.4, zz - 0.95),
        2,
        PropParams::new(),
    );
    st.prop(
        "tank_wood",
        Mat4::t(95.0, -90.0, 91.5),
        2,
        PropParams::new().r(2.0).h(3.8).leg(3.0),
    );
    clutter(
        st,
        &mut b,
        86.0,
        111.0,
        -95.0,
        -82.0,
        91.65,
        "orclut2",
        12,
        &[(92.0, -93.0, 98.0, -87.0)],
        None,
    );
    // low dark roofs in the gap
    let gaps = [
        (63.2f32, 82.7f32, -100.0f32, -71.5f32, 24.0f32),
        (63.2, 84.5, -69.0, -42.0, 31.0),
        (73.5, 112.0, -175.0, -103.0, 62.0),
        (87.5, 97.4, -70.0, -40.0, 14.0),
    ];
    let gap_roofs = ["roof_tar", "roof_silver", "roof_gravel", "roof_tar"];
    for (i, &(xa, xb, ya, yb, zt)) in gaps.iter().enumerate() {
        let (mm, ww) = west(ya, yb, xa);
        let xs = steps(ww, 3.4, 2.0, None);
        let rows: Vec<Row> = (0..16)
            .filter(|&k| zt - 4.0 - 3.75 * k as f32 > 2.0)
            .map(|k| (zt - 4.0 - 3.75 * k as f32, 1.85, 1.65, xs.clone(), "rb"))
            .collect();
        facade(
            &mut b,
            &mut st.kit,
            mm,
            ww,
            0.0,
            zt - 0.1,
            "brick_brown",
            &rows,
            &mut r,
            None,
            0.0,
        );
        b.boxm(
            [xa, ya, 0.0],
            [xb, yb, zt - 0.1],
            "brick_brown",
            0.0,
            None,
            None,
            "zZx",
        );
        parapet_roof(
            &mut b,
            xa,
            xb,
            ya,
            yb,
            zt,
            "brick_brown",
            "limestone",
            gap_roofs[i],
            1.0,
            0.35,
            true,
            "",
        );
        clutter(
            st,
            &mut b,
            xa + 1.0,
            xb - 1.0,
            ya + 1.0,
            yb - 1.0,
            zt - 1.0,
            &format!("gap{i}"),
            10,
            &[],
            None,
        );
    }
    st.obj(&mut b, "bd_right");
}

// ================================================================ BACK block
fn cream_iron(b: &mut Builder, kit: &mut Kit, r: &mut Rng) {
    let m = "stucco_cream";
    let (x0, x1, y, z) = (-97.6f32, -78.4f32, 105.0f32, 40.6f32);
    let (mm, w) = south(x0, x1, y);
    let n = 6usize;
    let xs: Vec<f32> = (0..n).map(|i| (i as f32 + 0.5) * w / n as f32).collect();
    kit.define(
        "ci_arch",
        window_unit_meshes(
            1.5,
            3.3,
            m,
            m,
            "metal_dark",
            "dh",
            0.42,
            1,
            "ciarch",
            0.0,
            true,
            true,
            Lintel::Arch,
            false,
        ),
    );
    kit.define(
        "ci_wide",
        window_unit_meshes(
            2.15,
            1.9,
            m,
            m,
            "metal_dark",
            "dh",
            0.42,
            2,
            "ciwide",
            0.1,
            false,
            true,
            Lintel::Box,
            false,
        ),
    );
    kit.define(
        "ci_small",
        window_unit_meshes(
            0.9,
            1.35,
            m,
            m,
            "metal_dark",
            "dh",
            0.36,
            1,
            "cismall",
            0.0,
            false,
            true,
            Lintel::Box,
            false,
        ),
    );
    kit.define(
        "ci_shop",
        shop_unit_meshes(2.5, 2.7, "metal_dark", "cishop"),
    );
    let mut rows: Vec<Row> = Vec::new();
    for zb in [1.0f32, 14.2, 27.4] {
        if zb > 2.0 {
            rows.push((zb - 0.1, 1.9, 2.15, xs.clone(), "ci_wide"));
        }
        rows.push((zb + 3.3, 1.35, 0.9, xs.clone(), "ci_small"));
        rows.push((zb + 7.2, 3.3, 1.5, xs.clone(), "ci_arch"));
    }
    rows.retain(|q| q.0 + q.1 < z - 1.5);
    rows.push((0.15, 2.7, 2.5, xs.clone(), "ci_shop"));
    facade(b, kit, mm, w, 0.0, z - 0.1, m, &rows, r, None, 0.0);
    for zb in [1.0f32, 14.2, 27.4] {
        for (dz, d, h) in [
            (6.55f32, 0.75f32, 0.32f32),
            (6.30, 0.5, 0.22),
            (2.45, 0.28, 0.24),
            (11.2, 0.34, 0.30),
        ] {
            if zb + dz < z - 2.0 {
                band(b, mm, w, zb + dz, h, d, m, true, 0.03, 0.0);
            }
        }
        if zb + 6.9 < z - 3.0 {
            for &x in &xs {
                for s in linspace(x - 1.2, x + 1.2, 15) {
                    b.boxm(
                        [s - 0.012, -0.70, zb + 6.87],
                        [s + 0.012, -0.676, zb + 7.65],
                        "metal_black",
                        0.0,
                        Some(mm),
                        None,
                        "",
                    );
                }
                b.boxm(
                    [x - 1.22, -0.72, zb + 7.62],
                    [x + 1.22, -0.66, zb + 7.68],
                    "metal_black",
                    0.0,
                    Some(mm),
                    None,
                    "",
                );
                for s in [x - 1.22, x + 1.19] {
                    b.boxm(
                        [s, -0.70, zb + 7.62],
                        [s + 0.03, 0.0, zb + 7.67],
                        "metal_black",
                        0.0,
                        Some(mm),
                        None,
                        "",
                    );
                }
            }
        }
    }
    for x0c in linspace(0.0, w, n + 1) {
        let x = x0c.clamp(0.22, w - 0.22);
        for (za, zc) in [
            (0.1f32, 3.3f32),
            (8.0, 12.1),
            (15.4, 20.4),
            (21.2, 25.3),
            (28.6, 33.6),
            (34.4, 38.6),
        ] {
            let p = mm.point([x, -0.06, za]);
            let q = mm.point([x, -0.06, zc]);
            b.cyl(p, q, 0.2, m, 14, Some(0.17), true, None, true);
            b.boxm(
                [x - 0.27, -0.33, zc],
                [x + 0.27, 0.0, zc + 0.18],
                m,
                0.02,
                Some(mm),
                None,
                "",
            );
            b.boxm(
                [x - 0.26, -0.32, za - 0.22],
                [x + 0.26, 0.0, za],
                m,
                0.02,
                Some(mm),
                None,
                "",
            );
        }
    }
    cornice(b, mm, w, z, m, 1.1, 1.5, 0.5, 1.6);
    let (m2, w2) = east(y, 139.0, x1);
    wall(b, m2, w2, 0.0, z - 0.1, &[], "brick_brown", None);
    parapet_roof(
        b,
        x0,
        x1,
        y,
        139.0,
        z + 0.2,
        "brick_brown",
        "limestone",
        "roof_silver",
        1.1,
        0.35,
        true,
        "",
    );
}

fn brown_loft(
    b: &mut Builder,
    kit: &mut Kit,
    r: &mut Rng,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z: f32,
    rows_z: &[f32],
    centres: &[f32],
    key: &str,
    m: &str,
    bands: bool,
    east_side: bool,
    corn: bool,
    west_side: bool,
) -> (Mat4, f32) {
    let (mm, w) = south(x0, x1, y0);
    let cs: Vec<f32> = centres.iter().map(|&c| c - x0).collect();
    let xs = pairs(&cs, 1.45);
    let rows: Vec<Row> = rows_z
        .iter()
        .map(|&q| (q, 1.85, 0.85, xs.clone(), key))
        .collect();
    facade(b, kit, mm, w, 0.0, z - 0.1, m, &rows, r, None, 0.03);
    if bands {
        for &q in rows_z {
            let bm = if m == "brick_brown" {
                "terracotta"
            } else {
                "limestone"
            };
            band(b, mm, w, q + 2.72, 0.20, 0.13, bm, true, 0.02, 1.5);
            band(b, mm, w, q + 2.60, 0.12, 0.07, m, true, 0.0, 0.0);
        }
    }
    for c in [0.0f32, w] {
        let lo_x = if c != 0.0 { c - 0.35 } else { 0.0 };
        let hi_x = if c != 0.0 { c } else { 0.35 };
        b.boxm(
            [lo_x, -0.10, 0.0],
            [hi_x, 0.0, z - 1.6],
            m,
            0.015,
            Some(mm),
            None,
            "",
        );
    }
    if corn {
        cornice(b, mm, w, z, "terracotta", 0.75, 1.35, 0.48, 1.9);
    }
    for (is_east, on) in [(true, east_side), (false, west_side)] {
        let (ms, ws) = if is_east {
            east(y0, y1, x1)
        } else {
            west(y0, y1, x0)
        };
        let ys = if on {
            steps(ws, 3.6, 3.0, None)
        } else {
            Vec::new()
        };
        let srows: Vec<Row> = if on {
            rows_z
                .iter()
                .map(|&q| (q, 1.85, 0.85, ys.clone(), key))
                .collect()
        } else {
            Vec::new()
        };
        facade(b, kit, ms, ws, 0.0, z - 0.1, m, &srows, r, None, 0.25);
        if on {
            cornice(b, ms, ws, z, "terracotta", 0.6, 1.2, 0.48, 0.0);
        }
    }
    (mm, w)
}

fn back_block(st: &mut State) {
    let mut b = Builder::new("back");
    let mut r = rng("back");
    st.kit.define(
        "lf",
        window_unit_meshes(
            0.85,
            1.85,
            "brick_brown",
            "terracotta",
            "metal_dark",
            "dh",
            0.22,
            1,
            "lf",
            0.10,
            false,
            true,
            Lintel::Box,
            false,
        ),
    );
    for (key, m) in [
        ("lf1", "brick_brown"),
        ("lf2", "bd_brick_mid"),
        ("lf3", "bd_brick_pale"),
    ] {
        st.kit.define(
            key,
            window_unit_meshes(
                0.85,
                1.85,
                m,
                "limestone",
                "metal_dark",
                "dh",
                0.24,
                1,
                key,
                0.10,
                false,
                true,
                Lintel::Box,
                true,
            ),
        );
    }
    st.kit.define(
        "sg",
        window_unit_meshes(
            0.8,
            1.6,
            "stucco_grey",
            "stucco_grey",
            "metal_dark",
            "dh",
            0.2,
            1,
            "sg",
            0.08,
            false,
            true,
            Lintel::Box,
            false,
        ),
    );
    st.kit.define(
        "sgw",
        window_unit_meshes(
            2.9,
            2.2,
            "stucco_grey",
            "stucco_grey",
            "metal_dark",
            "fx",
            0.28,
            4,
            "sgw",
            0.0,
            true,
            true,
            Lintel::None,
            false,
        ),
    );
    st.kit
        .define("sh3", shop_unit_meshes(3.9, 3.2, "metal_dark", "sh3"));
    st.kit
        .define("sh3w", shop_unit_meshes(4.1, 2.9, "metal_white", "sh3w"));
    let mut bc = Builder::new("backcream");
    {
        // cream_iron precisa de &mut Kit e &mut Rng, não de State; b é &mut Builder.
        cream_iron(&mut bc, &mut st.kit, &mut r);
    }
    b.boxm(
        [-78.4, 113.0, 0.0],
        [-77.1, 139.0, 33.0],
        "brick_brown",
        0.0,
        None,
        None,
        "z",
    );
    for z in [6.0f32, 12.0, 18.0, 24.0] {
        b.boxm(
            [-78.3, 112.4, z],
            [-77.2, 113.0, z + 0.9],
            "metal_galv_dirty",
            0.02,
            None,
            None,
            "",
        );
    }
    let z4 =
        |z0: f32, n: usize, p: f32| -> Vec<f32> { (0..n).map(|i| z0 + p * i as f32).collect() };
    let (m1, _w1) = brown_loft(
        &mut b,
        &mut st.kit,
        &mut r,
        -77.1,
        -62.9,
        109.0,
        139.0,
        40.0,
        &z4(14.0, 6, 4.06),
        &[-75.1, -71.3, -67.6, -64.8],
        "lf1",
        "brick_brown",
        true,
        false,
        true,
        false,
    );
    fire_escape(
        &mut b,
        m1,
        8.2,
        &(0..6).map(|i| 13.6 + 4.06 * i as f32).collect::<Vec<_>>(),
        3.4,
        1.05,
    );
    let (_m2, _w2) = brown_loft(
        &mut b,
        &mut st.kit,
        &mut r,
        -62.9,
        -40.6,
        105.8,
        139.0,
        36.4,
        &z4(13.75, 5, 4.1),
        &[-60.4, -56.8, -53.1, -49.4, -45.8, -42.6],
        "lf2",
        "bd_brick_mid",
        true,
        false,
        true,
        false,
    );
    let (_m3, _w3) = brown_loft(
        &mut b,
        &mut st.kit,
        &mut r,
        -39.7,
        -22.2,
        105.0,
        139.0,
        33.2,
        &z4(9.6, 5, 4.1),
        &[-37.6, -34.3, -29.4, -25.6],
        "lf3",
        "bd_brick_pale",
        false,
        false,
        true,
        false,
    );
    let x4 = -16.4f32;
    let z4t = 47.0f32;
    let (m4, w4) = south(-22.2, x4, 106.4);
    let rows4 = [22.2f32, 30.4, 38.6]
        .iter()
        .map(|&q| (q, 1.85, 0.85, vec![4.6f32], "lf"))
        .collect::<Vec<_>>();
    facade(
        &mut b,
        &mut st.kit,
        m4,
        w4,
        0.0,
        z4t - 0.1,
        "brick_brown",
        &rows4,
        &mut r,
        None,
        0.0,
    );
    for q in arange(6.5, 45.0, 4.1) {
        band(&mut b, m4, w4, q, 0.16, 0.06, "brick_brown", true, 0.0, 0.0);
    }
    for x in [1.1f32, 1.45] {
        b.tube(
            &[m4.point([x, -0.12, 5.8]), m4.point([x, -0.12, 45.0])],
            if x < 1.2 { 0.05 } else { 0.03 },
            "metal_galv_dirty",
            8,
            None,
            true,
            None,
        );
    }
    let tm = m4.mul(Mat4::t(3.0, -0.012, 33.5)).mul(Mat4::r(90.0, 1));
    st.text("STORAGE", tm, 2.6, "bd_ghost", 0.0, Some(15.0));
    let (me, we) = east(106.4, 139.0, x4);
    let rows_e: Vec<Row> = arange(6.4, 43.0, 4.1)
        .iter()
        .map(|&q| (q, 1.85, 0.85, steps(we, 2.5, 1.7, None), "lf"))
        .collect();
    facade(
        &mut b,
        &mut st.kit,
        me,
        we,
        0.0,
        z4t - 0.1,
        "brick_brown",
        &rows_e,
        &mut r,
        None,
        0.0,
    );
    for q in arange(6.4, 43.0, 4.1) {
        band(
            &mut b,
            me,
            we,
            q + 2.7,
            0.2,
            0.12,
            "terracotta",
            true,
            0.02,
            1.6,
        );
    }
    cornice(&mut b, me, we, z4t, "terracotta", 0.9, 1.4, 0.5, 2.0);
    b.quad(
        [x4, 139.0, 0.0],
        [-22.2, 139.0, 0.0],
        [-22.2, 139.0, z4t],
        [x4, 139.0, z4t],
        "brick_brown",
        None,
        None,
    );
    b.quad(
        [-22.2, 139.0, 30.0],
        [-22.2, 106.4, 30.0],
        [-22.2, 106.4, z4t],
        [-22.2, 139.0, z4t],
        "brick_brown",
        None,
        None,
    );
    parapet_roof(
        &mut b,
        -22.2,
        x4,
        106.4,
        139.0,
        z4t + 0.05,
        "brick_brown",
        "limestone",
        "roof_tar",
        1.2,
        0.35,
        true,
        "",
    );
    st.prop(
        "tank_wood",
        Mat4::t(-19.2, 121.0, 45.8),
        1,
        PropParams::new().r(2.1).h(4.0).leg(3.2),
    );
    b.boxm(
        [-40.6, 110.0, 0.0],
        [-39.7, 139.0, 30.0],
        "interior_dark",
        0.0,
        None,
        None,
        "z",
    );
    let roofs = [
        (-97.6f32, -78.4f32, 105.0f32, 40.8f32, "roof_silver"),
        (-77.1, -62.9, 109.0, 40.0, "roof_tar"),
        (-62.9, -40.6, 105.8, 36.4, "roof_gravel"),
        (-39.7, -22.2, 105.0, 33.2, "roof_silver"),
    ];
    for &(x0, x1, y0, z, rf) in &roofs {
        if x0 != -97.6 {
            parapet_roof(
                &mut b,
                x0,
                x1,
                y0,
                139.0,
                z + 0.05,
                "brick_brown",
                "limestone",
                rf,
                1.2,
                0.35,
                true,
                "",
            );
        }
        let bb = if x0 == -97.6 { &mut bc } else { &mut b };
        bb.quad(
            [x1, 139.0, 0.0],
            [x0, 139.0, 0.0],
            [x0, 139.0, z - 0.1],
            [x1, 139.0, z - 0.1],
            "brick_brown",
            None,
            None,
        );
        bulkhead(
            bb,
            x1 - 7.0,
            x1 - 3.0,
            126.0,
            131.0,
            z - 1.2,
            3.0,
            "brick_brown",
            "metal_galv_dirty",
        );
        clutter(
            st,
            &mut b,
            x0 + 1.0,
            x1 - 1.0,
            y0 + 4.0,
            138.0,
            z - 1.15,
            &format!("back{}", py_num(x0)),
            13,
            &[
                (x1 - 7.5, 125.0, x1 - 2.5, 132.0),
                (-70.0, 114.0, -62.0, 121.0),
                (-41.0, 104.0, -25.0, 110.0),
            ],
            None,
        );
    }
    st.prop(
        "tank_wood",
        Mat4::t(-66.5, 117.5, 38.8),
        1,
        PropParams::new().r(2.1).h(4.0).leg(3.2),
    );
    st.prop(
        "tank_wood",
        Mat4::t(-50.0, 121.0, 35.2),
        2,
        PropParams::new().r(2.0).h(3.8).leg(3.0),
    );
    grey_shops(st, &mut b, &mut r);
    back_signs(st, &mut b);
    st.obj(&mut b, "bd_back");
    st.obj(&mut bc, "bd_cream");
    st.no_shadow("bd_cream");
    st.shadow_card(
        "bd_cream_shade",
        &[([-97.5, 105.3, 0.0], [-78.5, 138.9, 25.5])],
    );
}

fn py_num(x: f32) -> String {
    if (x - x.round()).abs() < 1e-6 {
        format!("{}", x.round() as i64)
    } else {
        format!("{x}")
    }
}

fn grey_shops(st: &mut State, b: &mut Builder, r: &mut Rng) {
    let g = "stucco_grey";
    let (x0, x1, y, z) = (-77.1f32, -63.1f32, 105.0f32, 13.5f32);
    let (m, w) = south(x0, x1, y);
    let rows = [
        (
            10.0f32,
            1.6f32,
            0.8f32,
            vec![1.8f32, 5.25, 8.75, 12.2],
            "sg",
        ),
        (5.6, 2.2, 2.9, vec![2.4, 7.0, 11.6], "sgw"),
        (0.1, 2.9, 4.1, vec![2.45, 7.0, 11.55], "sh3w"),
    ];
    facade(b, &mut st.kit, m, w, 0.0, z - 0.1, g, &rows, r, None, 0.0);
    cornice(b, m, w, z, g, 0.55, 0.85, 0.45, 0.0);
    band(b, m, w, 8.9, 0.24, 0.14, g, true, 0.02, 0.0);
    band(b, m, w, 4.9, 0.3, 0.22, g, true, 0.02, 0.0);
    let sb = Mat4::t(-70.1, 105.0 - 0.12, 4.05);
    b.boxm(
        [-6.8, 0.0, -0.42],
        [6.8, 0.12, 0.42],
        "bd_sign_cream",
        0.015,
        Some(sb),
        None,
        "",
    );
    st.text(
        "MARLOW & FINCH  DRY GOODS",
        sb.mul(Mat4::t(0.0, -0.02, 0.0)),
        0.62,
        "metal_black",
        0.03,
        None,
    );
    parapet_roof(
        b,
        x0,
        x1,
        y,
        109.0,
        z + 0.05,
        g,
        g,
        "roof_membrane_grey",
        0.75,
        0.3,
        true,
        "N",
    );
    b.boxm([x1, y, 0.0], [x1 + 0.02, 109.0, z], g, 0.0, None, None, "");
    let gs_props: [(f32, &str); 3] = [
        (-75.6, "condenser"),
        (-72.4, "vent_mushroom"),
        (-66.5, "condenser"),
    ];
    for (i, &(x, k)) in gs_props.iter().enumerate() {
        st.prop(k, Mat4::t(x, 107.2, z - 0.7), i as u32, PropParams::new());
    }
    awning(b, m, 5.1, 8.9, 3.45, 0.9, "bd_awning_navy", 0.5, true);
    // base of brown 2
    let (x0b, x1b, yb) = (-62.9f32, -40.6f32, 105.5f32);
    let (mb, wb) = south(x0b, x1b, yb);
    let rows_b = [
        (10.1f32, 1.6f32, 0.8f32, vec![6.7f32, 8.1, 10.4, 11.8], "sg"),
        (6.0, 1.6, 0.8, vec![6.7, 8.1, 10.4, 11.8], "sg"),
        (0.1, 3.2, 3.9, vec![2.4, 6.9, 11.5], "sh3"),
    ];
    facade(b, &mut st.kit, mb, wb, 0.0, 13.2, g, &rows_b, r, None, 0.0);
    let mr = mb.mul(Mat4::t(14.2, 0.0, 0.0));
    let rows_r = [
        (10.1f32, 1.85f32, 0.85f32, vec![1.8f32, 5.3], "lf"),
        (5.6, 2.2, 2.9, vec![2.2, 6.0], "sgw"),
        (0.1, 2.7, 2.5, vec![2.2, 5.7], "ci_shop"),
    ];
    facade(
        b,
        &mut st.kit,
        mr,
        wb - 14.2,
        0.0,
        13.2,
        "brick_brown",
        &rows_r,
        r,
        None,
        0.0,
    );
    band(b, mb, wb, 13.1, 0.28, 0.3, "limestone", true, 0.02, 1.5);
    b.quad(
        [x0b, yb, 13.37],
        [x1b, yb, 13.37],
        [x1b, yb + 0.35, 13.37],
        [x0b, yb + 0.35, 13.37],
        "metal_galv_dirty",
        None,
        None,
    );
    band(b, mb, wb, 4.9, 0.25, 0.2, g, true, 0.02, 0.0);
    b.boxm(
        [0.3, -0.22, 3.45],
        [14.0, 0.0, 4.75],
        "bd_sign_red",
        0.02,
        Some(mb),
        None,
        "",
    );
    st.text(
        "ROSETTA PIZZA",
        mb.mul(Mat4::t(9.2, -0.25, 4.1)),
        0.95,
        "bd_sign_white",
        0.03,
        None,
    );
    for (a, c, k) in [
        (0.6f32, 4.6f32, "bd_awning_red"),
        (5.0, 9.2, "bd_awning_red"),
        (9.5, 13.8, "bd_awning_green"),
    ] {
        awning(b, mb, a, c, 3.4, 0.8, k, 0.5, true);
    }
    sign_box(
        b,
        mb.mul(Mat4::t(18.2, -0.15, 3.75)),
        6.6,
        0.85,
        "bd_sign_teal",
        0.15,
        "metal_dark",
        None,
    );
    st.text(
        "NORTHLINE OPTICAL",
        mb.mul(Mat4::t(18.2, -0.2, 3.75)),
        0.5,
        "bd_sign_white",
        0.03,
        None,
    );
    // corner building base
    let (mc, wc) = south(-39.7, -16.2, 104.75);
    let rows_c = [(
        0.1f32,
        3.2f32,
        3.9f32,
        vec![2.5f32, 7.1, 11.7, 16.3, 20.9],
        "sh3",
    )];
    facade(
        b,
        &mut st.kit,
        mc,
        wc,
        0.0,
        5.6,
        "limestone",
        &rows_c,
        r,
        None,
        0.0,
    );
    b.boxm(
        [-22.2, 104.85, 5.6],
        [-16.2, 106.5, 5.72],
        "metal_galv_dirty",
        0.02,
        None,
        None,
        "",
    );
    band(b, mc, wc, 5.4, 0.35, 0.3, "limestone", true, 0.02, 1.6);
    let awn_mats = [
        "bd_awning_green",
        "bd_awning_navy",
        "bd_awning_red",
        "bd_awning_black",
        "bd_awning_green",
    ];
    for i in [0usize, 2, 3, 4] {
        let k = awn_mats[i];
        awning(
            b,
            mc,
            0.6 + 4.6 * i as f32,
            4.4 + 4.6 * i as f32,
            3.5,
            1.1,
            k,
            0.6,
            true,
        );
    }
    b.boxm(
        [0.4, -0.14, 4.15],
        [wc - 0.4, 0.0, 5.2],
        "bd_sign_black",
        0.02,
        Some(mc),
        None,
        "",
    );
    st.text(
        "GOLDEN LOTUS TEA   *   HALSEY BOOKS   *   CAFE ORSO",
        mc.mul(Mat4::t(wc / 2.0, -0.17, 4.68)),
        0.62,
        "bd_sign_cream",
        0.03,
        Some(wc - 2.2),
    );
    let (me, we) = east(104.75, 139.0, -16.2);
    let ys: Vec<f32> = (0..7).map(|i| 3.2 + 4.6 * i as f32).collect();
    let rows_e = [(0.1f32, 3.2f32, 3.9f32, ys.clone(), "sh3")];
    facade(
        b,
        &mut st.kit,
        me,
        we,
        0.0,
        5.6,
        "limestone",
        &rows_e,
        r,
        None,
        0.0,
    );
    band(b, me, we, 5.4, 0.35, 0.3, "limestone", true, 0.02, 1.6);
    let awn3 = ["bd_awning_navy", "bd_awning_green", "bd_awning_red"];
    for (i, &q) in ys.iter().enumerate() {
        awning(b, me, q - 1.9, q + 1.9, 3.5, 1.4, awn3[i % 3], 0.85, true);
    }
    b.boxm(
        [0.4, -0.14, 4.15],
        [we - 0.4, 0.0, 5.2],
        "bd_sign_black",
        0.02,
        Some(me),
        None,
        "",
    );
    st.text(
        "PALACE CAMERA   *   DELI & GRILL   *   UPTOWN RECORDS   *   FLOWERS",
        me.mul(Mat4::t(we / 2.0, -0.17, 4.68)),
        0.62,
        "bd_sign_white",
        0.03,
        Some(we - 3.0),
    );
}

fn back_signs(st: &mut State, b: &mut Builder) {
    let m = Mat4::t(-74.8, 108.1, 24.0);
    sign_box(
        b,
        m,
        5.2,
        7.6,
        "bd_sign_yellow",
        0.3,
        "metal_dark",
        Some(0.6),
    );
    st.text(
        "WALK\nTHE\nCITY",
        m.mul(Mat4::t(0.5, -0.05, 0.4)),
        1.55,
        "bd_sign_cream",
        0.03,
        Some(3.2),
    );
    let m = Mat4::t(-24.4, 104.0, 20.2);
    sign_box(
        b,
        m,
        6.0,
        7.8,
        "bd_sign_red",
        0.35,
        "metal_dark",
        Some(0.65),
    );
    st.text(
        "LANTERNA",
        m.mul(Mat4::t(0.0, -0.05, -1.1)),
        0.72,
        "bd_sign_white",
        0.03,
        Some(4.4),
    );
    b.tube(
        &[[-21.3, 103.9, 15.6], [-21.3, 103.9, 26.6]],
        0.09,
        "metal_galv",
        10,
        None,
        true,
        None,
    );
    b.beam(
        [-21.3, 103.9, 25.5],
        [-22.3, 105.0, 25.5],
        0.08,
        0.08,
        "metal_galv",
        [0.0, 0.0, 1.0],
        0.0,
        None,
    );
    let m = Mat4::t(-19.5, 105.6, 15.8);
    sign_box(b, m, 4.0, 8.4, "metal_galv", 0.4, "metal_galv_dirty", None);
    st.text(
        "ARCADE",
        m.mul(Mat4::t(0.6, -0.05, 0.6)).mul(Mat4::r(90.0, 1)),
        1.25,
        "bd_sign_black",
        0.03,
        Some(5.6),
    );
    for z in [12.6f32, 18.6] {
        b.beam(
            [-19.5, 105.9, z],
            [-19.5, 106.5, z],
            0.12,
            0.12,
            "metal_dark",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    let rz = [4.0f32, -24.0, 2.0, -10.0, 26.0, -22.0, 3.0];
    let ry = [1.0f32, 7.0, -2.0, -9.0, 8.0, -6.0, 1.0];
    for i in 0..7 {
        let z = 17.9 - 1.98 * i as f32;
        let m = Mat4::t(-60.0, 103.6, z)
            .mul(Mat4::r(rz[i], 2))
            .mul(Mat4::r(ry[i], 1));
        b.boxm(
            [-2.35, -0.06, -0.90],
            [2.35, 0.06, 0.90],
            "bd_sign_black",
            0.02,
            Some(m),
            None,
            "",
        );
        st.text(
            "FITNESS",
            m.mul(Mat4::t(0.0, -0.075, 0.0)),
            1.75,
            "bd_sign_white",
            0.01,
            Some(4.3),
        );
        st.text(
            "FITNESS",
            m.mul(Mat4::t(0.0, 0.075, 0.0)).mul(Mat4::r(180.0, 2)),
            1.75,
            "bd_sign_white",
            0.01,
            Some(4.3),
        );
        b.beam(
            [-60.0, 103.7, z],
            [-60.0, 105.6, z + 0.1],
            0.07,
            0.07,
            "metal_dark",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    b.tube(
        &[[-60.0, 103.6, 3.9], [-60.0, 103.6, 18.6]],
        0.07,
        "metal_dark",
        8,
        None,
        true,
        None,
    );
    let m = Mat4::t(-33.1, 107.2, 36.9);
    sign_box(b, m, 11.4, 5.6, "bd_sign_black", 0.4, "metal_dark", None);
    b.boxm(
        [-5.5, -0.04, -2.6],
        [5.5, -0.015, -1.75],
        "bd_sign_green",
        0.0,
        Some(m),
        None,
        "",
    );
    st.text(
        "SCOOTER\nWRECK?",
        m.mul(Mat4::t(-1.4, -0.05, 0.75)),
        1.55,
        "bd_sign_white",
        0.03,
        Some(6.6),
    );
    st.text(
        "CALL  DOVER  &  PIKE",
        m.mul(Mat4::t(0.0, -0.06, -2.17)),
        0.55,
        "bd_sign_white",
        0.03,
        Some(7.0),
    );
    for x in linspace(-38.0, -28.0, 6) {
        b.beam(
            [x, 107.7, 32.0],
            [x, 107.7, 39.6],
            0.14,
            0.14,
            "metal_rust_dark",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [x, 110.2, 32.1],
            [x, 107.8, 38.6],
            0.1,
            0.1,
            "metal_rust_dark",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.beam(
            [x, 110.2, 32.1],
            [x, 107.8, 34.4],
            0.07,
            0.07,
            "metal_rust_dark",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    b.boxm(
        [-38.8, 106.0, 33.95],
        [-27.4, 106.9, 34.0],
        "metal_galv_dirty",
        0.0,
        None,
        None,
        "",
    );
    b.tube(
        &[[-38.8, 106.0, 35.0], [-27.4, 106.0, 35.0]],
        0.03,
        "metal_galv",
        6,
        None,
        true,
        None,
    );
    for x in linspace(-38.0, -28.2, 5) {
        b.beam(
            [x, 106.9, 34.0],
            [x, 105.9, 33.8],
            0.05,
            0.05,
            "metal_galv",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
        b.cbox(
            [x, 105.9, 34.2],
            [0.35, 0.25, 0.22],
            "metal_dark",
            0.02,
            0.0,
            None,
            "",
        );
    }
}

// ================================================================ further up the avenue
fn avenue_north(st: &mut State) {
    let mut b = Builder::new("north");
    let mut r = rng("north");
    st.kit.define(
        "nb",
        window_unit_meshes(
            1.2,
            1.9,
            "brick_red",
            "limestone",
            "metal_dark",
            "dh",
            0.22,
            1,
            "nb",
            0.2,
            false,
            true,
            Lintel::Box,
            false,
        ),
    );
    st.kit.define(
        "nt",
        window_unit_meshes(
            1.5,
            1.95,
            "brick_tan",
            "limestone",
            "metal_dark",
            "dh",
            0.24,
            2,
            "nt",
            0.15,
            false,
            true,
            Lintel::Box,
            false,
        ),
    );
    st.kit.define(
        "ng",
        window_unit_meshes(
            1.1,
            1.9,
            "brick_grey",
            "limestone",
            "metal_dark",
            "dh",
            0.22,
            1,
            "ng",
            0.2,
            false,
            true,
            Lintel::Box,
            false,
        ),
    );
    let x0 = 11.4f32;
    struct BlockArgs<'a> {
        xa: f32,
        xb: f32,
        ya: f32,
        yb: f32,
        z: f32,
        m: &'a str,
        key: &'a str,
        w: f32,
        p: f32,
        faces: &'a str,
        shop: bool,
        coping: &'a str,
        roof: &'a str,
        corn: bool,
        n: usize,
        zlow: f32,
    }
    let do_block = |st: &mut State, b: &mut Builder, r: &mut Rng, a: &BlockArgs| {
        for f in ['S', 'W', 'E', 'N'] {
            let (mm, ww) = match f {
                'S' => south(a.xa, a.xb, a.ya),
                'W' => west(a.ya, a.yb, a.xa),
                'E' => east(a.ya, a.yb, a.xb),
                _ => north(a.xa, a.xb, a.yb),
            };
            if !a.faces.contains(f) {
                wall(b, mm, ww, a.zlow, a.z - 0.1, &[], a.m, None);
                continue;
            }
            let xs = steps(ww, a.p, 1.9, None);
            let mut rows: Vec<Row> =
                arange(if a.shop { 6.2 } else { a.zlow + 1.2 }, a.z - 3.2, 3.75)
                    .iter()
                    .map(|&q| {
                        let h = if a.key != "nt" { 1.9 } else { 1.95 };
                        (q, h, a.w, xs.clone(), a.key)
                    })
                    .collect();
            if a.shop && a.zlow == 0.0 {
                rows.push((0.1, 3.2, 3.9, steps(ww, 4.5, 2.5, None), "sh3"));
            }
            facade(
                b,
                &mut st.kit,
                mm,
                ww,
                a.zlow,
                a.z - 0.1,
                a.m,
                &rows,
                r,
                None,
                0.04,
            );
            if a.shop && a.zlow == 0.0 {
                band(b, mm, ww, 5.0, 0.35, 0.28, "limestone", true, 0.02, 1.6);
                let sign_mats = [
                    "bd_sign_black",
                    "bd_sign_teal",
                    "bd_sign_cream",
                    "bd_sign_red",
                ];
                let sm = sign_mats[r.integers(0, 4)];
                b.boxm(
                    [0.3, -0.14, 3.7],
                    [ww - 0.3, 0.0, 4.85],
                    sm,
                    0.02,
                    Some(mm),
                    None,
                    "",
                );
                let aw_mats = [
                    "bd_awning_navy",
                    "bd_awning_green",
                    "bd_awning_red",
                    "bd_awning_black",
                ];
                for q in steps(ww, 4.5, 2.5, None) {
                    let am = aw_mats[r.integers(0, 4)];
                    awning(b, mm, q - 1.9, q + 1.9, 3.5, 1.3, am, 0.8, true);
                }
            }
            for q in [a.z - 4.3] {
                band(b, mm, ww, q, 0.25, 0.16, "limestone", true, 0.02, 1.6);
            }
            if a.corn {
                cornice(b, mm, ww, a.z, "limestone", 0.7, 1.2, 0.5, 0.0);
            }
        }
        parapet_roof(
            b,
            a.xa,
            a.xb,
            a.ya,
            a.yb,
            a.z + 0.05,
            a.m,
            a.coping,
            a.roof,
            1.1,
            0.35,
            true,
            "",
        );
        clutter(
            st,
            b,
            a.xa + 1.0,
            a.xb - 1.0,
            a.ya + 1.0,
            a.yb - 1.0,
            a.z - 1.05,
            &format!("av{}{}", py_num(a.xa), py_num(a.ya)),
            a.n,
            &[],
            None,
        );
    };
    let mk =
        |xa, xb, ya, yb, z, m, key, w, p, faces, shop, coping, roof, corn, n, zlow| BlockArgs {
            xa,
            xb,
            ya,
            yb,
            z,
            m,
            key,
            w,
            p,
            faces,
            shop,
            coping,
            roof,
            corn,
            n,
            zlow,
        };
    do_block(
        st,
        &mut b,
        &mut r,
        &mk(
            11.4,
            46.0,
            99.5,
            106.5,
            23.4,
            "brick_brown",
            "lf",
            0.85,
            2.1,
            "SW",
            true,
            "limestone",
            "roof_membrane_grey",
            true,
            6,
            0.0,
        ),
    );
    do_block(
        st,
        &mut b,
        &mut r,
        &mk(
            12.6,
            46.0,
            106.5,
            128.0,
            52.0,
            "brick_brown",
            "lf",
            0.85,
            2.4,
            "SW",
            false,
            "limestone",
            "roof_tar",
            true,
            8,
            0.0,
        ),
    );
    do_block(
        st,
        &mut b,
        &mut r,
        &mk(
            11.4,
            44.0,
            128.0,
            152.0,
            34.0,
            "brick_grey",
            "ng",
            1.1,
            2.7,
            "SW",
            true,
            "limestone",
            "roof_tar",
            true,
            9,
            0.0,
        ),
    );
    do_block(
        st,
        &mut b,
        &mut r,
        &mk(
            11.4,
            44.0,
            170.0,
            194.0,
            42.0,
            "brick_tan",
            "nt",
            1.5,
            3.1,
            "SW",
            true,
            "limestone",
            "roof_silver",
            true,
            9,
            0.0,
        ),
    );
    do_block(
        st,
        &mut b,
        &mut r,
        &mk(
            11.4,
            44.0,
            194.0,
            230.0,
            30.0,
            "brick_red",
            "nb",
            1.2,
            2.7,
            "SW",
            true,
            "limestone",
            "roof_tar",
            true,
            9,
            0.0,
        ),
    );
    st.prop(
        "tank_wood",
        Mat4::t(22.0, 180.0, 41.0),
        1,
        PropParams::new().r(2.1).h(4.0).leg(3.2),
    );
    st.prop(
        "tank_wood",
        Mat4::t(27.0, 140.0, 33.0),
        2,
        PropParams::new().r(2.0).h(3.8).leg(3.0),
    );
    do_block(
        st,
        &mut b,
        &mut r,
        &mk(
            -62.0,
            -17.5,
            157.0,
            170.8,
            5.9,
            "brick_red",
            "nb",
            1.2,
            2.7,
            "SE",
            true,
            "limestone",
            "roof_silver",
            false,
            10,
            0.0,
        ),
    );
    do_block(
        st,
        &mut b,
        &mut r,
        &mk(
            -62.0,
            -29.2,
            171.0,
            197.0,
            5.9,
            "brick_red",
            "nb",
            1.2,
            2.7,
            "S",
            true,
            "limestone",
            "roof_tar",
            false,
            10,
            0.0,
        ),
    );
    do_block(
        st,
        &mut b,
        &mut r,
        &mk(
            -29.0,
            -17.5,
            171.0,
            197.0,
            47.0,
            "brick_tan",
            "nt",
            1.5,
            3.1,
            "SE",
            true,
            "limestone",
            "roof_tar",
            true,
            3,
            0.0,
        ),
    );
    do_block(
        st,
        &mut b,
        &mut r,
        &mk(
            -62.0,
            -17.5,
            199.0,
            230.0,
            24.0,
            "brick_grey",
            "ng",
            1.1,
            2.7,
            "SE",
            true,
            "limestone",
            "roof_tar",
            true,
            10,
            0.0,
        ),
    );
    do_block(
        st,
        &mut b,
        &mut r,
        &mk(
            -100.0,
            -64.0,
            157.0,
            186.0,
            27.0,
            "brick_tan",
            "nt",
            1.5,
            3.1,
            "SE",
            false,
            "limestone",
            "roof_tar",
            true,
            8,
            0.0,
        ),
    );
    // corner sign
    let m = Mat4::t(9.9, 98.6, 11.9);
    sign_box(
        &mut b,
        m,
        5.2,
        6.2,
        "bd_sign_black",
        0.45,
        "metal_dark",
        None,
    );
    b.boxm(
        [-2.5, -0.05, -3.0],
        [2.5, -0.02, -1.9],
        "bd_sign_green",
        0.0,
        Some(m),
        None,
        "",
    );
    st.text(
        "SCOOTER\nWRECK?",
        m.mul(Mat4::t(0.0, -0.05, 0.6)),
        0.95,
        "bd_sign_white",
        0.03,
        Some(4.0),
    );
    for z in [10.0f32, 14.0] {
        b.beam(
            [11.0, 98.9, z],
            [11.5, 100.0, z],
            0.14,
            0.14,
            "metal_dark",
            [0.0, 0.0, 1.0],
            0.0,
            None,
        );
    }
    b.boxm(
        [9.5, 100.6, 15.5],
        [10.3, 100.95, 22.6],
        "metal_white",
        0.02,
        None,
        None,
        "",
    );
    b.boxm(
        [9.45, 100.55, 22.4],
        [11.4, 101.0, 22.6],
        "metal_grey",
        0.02,
        None,
        None,
        "",
    );
    for z in arange(16.0, 22.4, 0.42) {
        b.cyl(
            [9.9, 100.6, z],
            [9.9, 100.53, z],
            0.09,
            "bd_sign_white",
            10,
            None,
            true,
            None,
            true,
        );
    }
    st.obj(&mut b, "bd_north");
}

// ================================================================ tan building
fn broken_roof(b: &mut Builder, x0: f32, x1: f32, y0: f32, y1: f32, z: f32, r: &mut Rng) {
    let area = (x1 - x0) * (y1 - y0);
    let mats5 = [
        "roof_tar",
        "stucco_white_dirty",
        "stucco_white_dirty",
        "stucco_white_dirty",
        "roof_membrane_grey",
    ];
    for i in 0..(area * 0.16) as usize {
        let cx = r.uniform(x0 + 1.0, x1 - 1.0);
        let cy = r.uniform(y0 + 1.0, y1 - 1.0);
        let n = r.integers(7, 12);
        let ra = r.uniform(0.25, 1.15);
        let e = r.uniform(0.5, 1.5);
        let mut t: Vec<f32> = (0..n)
            .map(|_| r.uniform(0.0, 2.0 * std::f32::consts::PI))
            .collect();
        t.sort_by(|a, c| a.partial_cmp(c).unwrap_or(std::cmp::Ordering::Equal));
        let q: Vec<f32> = (0..n).map(|_| ra * r.uniform(0.55, 1.1)).collect();
        let poly: Vec<[f32; 2]> = (0..n)
            .map(|k| {
                [
                    (cx + t[k].cos() * q[k] * e).clamp(x0, x1),
                    (cy + t[k].sin() * q[k] / e).clamp(y0, y1),
                ]
            })
            .collect();
        let mat = mats5[r.integers(0, 5)];
        let z1 = z + 0.006 + 0.0006 * (i % 14) as f32;
        b.prism(&poly, z - 0.01, z1, mat, true, false, true, None, None);
    }
    let n = (area * 5.5) as usize;
    let hub: Vec<(f32, f32)> = (0..14)
        .map(|_| (r.uniform(x0, x1), r.uniform(y0, y1)))
        .collect();
    let mats4 = [
        "stucco_white_dirty",
        "limestone",
        "concrete_clean",
        "brick_tan",
    ];
    let cum = [0.45f32, 0.70, 0.90, 1.0];
    for _ in 0..n {
        let (px, py) = if r.random() < 0.6 {
            let h = hub[r.integers(0, 14)];
            (h.0 + r.normal(1.5), h.1 + r.normal(1.5))
        } else {
            (r.uniform(x0, x1), r.uniform(y0, y1))
        };
        if !(x0 < px && px < x1 && y0 < py && py < y1) {
            continue;
        }
        let s = (0.03 + r.normal(0.045).abs()).min(0.19);
        let ly = -s * r.uniform(0.5, 1.0);
        let hy = s * r.uniform(0.5, 1.0);
        let hz = s * r.uniform(0.5, 1.1);
        let u = r.random();
        let mut mi = 0usize;
        for (k, &c) in cum.iter().enumerate() {
            if u < c {
                mi = k;
                break;
            }
        }
        let rot = r.uniform(0.0, 180.0);
        b.boxm(
            [-s, ly, 0.0],
            [s, hy, hz],
            mats4[mi],
            0.0,
            Some(Mat4::t(px, py, z).mul(Mat4::r(rot, 2))),
            None,
            "z",
        );
    }
}

fn tan_building(st: &mut State) {
    let mut b = Builder::new("tan");
    let mut r = rng("tan");
    let (x0, x1, y0, y1, z) = (-88.0f32, -65.6f32, 28.0f32, 77.6f32, 11.2f32);
    let m = "stucco_cream";
    st.kit.define(
        "tn",
        window_unit_meshes(
            1.35,
            2.0,
            "brick_tan",
            "limestone",
            "metal_dark",
            "dh",
            0.24,
            1,
            "tn",
            0.12,
            false,
            true,
            Lintel::Box,
            false,
        ),
    );
    let faces = [
        (east(y0, y1, x1), 14usize),
        (south(x0, x1, y0), 6usize),
        (north(x0, x1, y1), 6usize),
    ];
    let awn = [
        "bd_awning_green",
        "bd_awning_red",
        "bd_awning_navy",
        "bd_awning_black",
    ];
    for ((mm, ww), n) in faces {
        let xs: Vec<f32> = (0..n).map(|i| (i as f32 + 0.5) * ww / n as f32).collect();
        let rows = [
            (5.9f32, 2.0f32, 1.35f32, xs.clone(), "tn"),
            (0.1, 2.7, 2.5, xs.clone(), "ci_shop"),
        ];
        facade(
            &mut b,
            &mut st.kit,
            mm,
            ww,
            0.0,
            z - 0.1,
            "brick_tan",
            &rows,
            &mut r,
            None,
            0.0,
        );
        band(&mut b, mm, ww, 4.6, 0.3, 0.2, "limestone", true, 0.02, 1.6);
        cornice(&mut b, mm, ww, z - 0.25, "limestone", 0.5, 0.9, 0.45, 0.0);
        for x in linspace(0.3, ww - 0.3, n + 1) {
            b.boxm(
                [x - 0.3, -0.12, 0.0],
                [x + 0.3, 0.0, z - 1.3],
                "brick_tan",
                0.015,
                Some(mm),
                None,
                "",
            );
        }
        b.boxm(
            [0.5, -0.12, 3.5],
            [ww - 0.5, 0.0, 4.4],
            "bd_sign_black",
            0.015,
            Some(mm),
            None,
            "",
        );
        for (i, &q) in xs.iter().enumerate() {
            if i % 3 != 1 {
                awning(
                    &mut b,
                    mm,
                    q - 1.35,
                    q + 1.35,
                    3.3,
                    1.2,
                    awn[i % 4],
                    0.75,
                    true,
                );
            }
        }
    }
    st.text(
        "BOWERY HARDWARE   *   LUNCHEONETTE   *   TAILOR   *   PRINT & COPY",
        Mat4::t(x1 + 0.15, (y0 + y1) / 2.0, 3.95).mul(Mat4::r(90.0, 2)),
        0.6,
        "bd_sign_cream",
        0.03,
        Some(40.0),
    );
    let (mw, ww) = west(y0, y1, x0);
    wall(&mut b, mw, ww, 0.0, z - 0.1, &[], "brick_tan", None);
    let ym = 52.5f32;
    let zs = z - 1.15;
    parapet_roof(
        &mut b,
        x0,
        x1,
        ym,
        y1,
        z,
        "brick_tan",
        "limestone",
        "roof_silver",
        0.80,
        0.4,
        true,
        "",
    );
    parapet_roof(
        &mut b,
        x0,
        x1,
        y0,
        ym - 0.9,
        z,
        "brick_tan",
        "limestone",
        "roof_silver",
        z - zs,
        0.4,
        true,
        "",
    );
    b.quad(
        [x0, ym - 0.95, zs - 0.4],
        [x1 - 0.3, ym - 0.95, zs - 0.4],
        [x1 - 0.3, ym + 0.05, zs - 0.4],
        [x0, ym + 0.05, zs - 0.4],
        "interior_dark",
        None,
        None,
    );
    broken_roof(
        &mut b,
        x0 + 0.45,
        x1 - 0.45,
        ym + 0.45,
        y1 - 0.45,
        z - 0.80,
        &mut r,
    );
    broken_roof(
        &mut b,
        x0 + 0.45,
        x1 - 0.45,
        y0 + 0.45,
        ym - 1.35,
        zs,
        &mut r,
    );
    bulkhead(
        &mut b,
        -73.6,
        -70.4,
        63.0,
        68.0,
        z - 0.8,
        2.7,
        m,
        "metal_galv_dirty",
    );
    bulkhead(
        &mut b,
        -72.0,
        -69.4,
        41.5,
        45.0,
        zs,
        2.5,
        "brick_tan",
        "metal_galv_dirty",
    );
    let east_props = [
        (-68.4f32, 73.6f32, "condenser"),
        (-70.2, 74.2, "condenser"),
        (-67.6, 58.6, "skylight_pyramid"),
        (-70.6, 56.6, "vent_mushroom"),
        (-67.5, 70.4, "vent_goose"),
        (-72.4, 71.6, "hatch"),
        (-67.9, 64.4, "exhaust_hood"),
        (-68.0, 48.6, "ac_pad"),
        (-70.9, 48.4, "vent_mushroom"),
        (-67.6, 36.4, "skylight_pyramid"),
        (-70.6, 33.0, "condenser"),
        (-67.4, 41.0, "vent_pipe"),
    ];
    let rots = [0.0f32, 90.0, 4.0, -7.0];
    for (i, &(px, py, k)) in east_props.iter().enumerate() {
        let zz = if py > ym { z - 0.80 } else { zs };
        st.prop(
            k,
            Mat4::t(px, py, zz).mul(Mat4::r(rots[i % 4], 2)),
            (i % 3) as u32,
            PropParams::new(),
        );
    }
    let pipes = [
        (-68.4f32, 72.6f32, -73.0f32, 69.2f32),
        (-67.0, 60.4, -67.0, 69.6),
        (-68.0, 47.0, -70.0, 45.6),
    ];
    for &(xa, ya, xb, yb) in &pipes {
        let z1 = if ya > ym { z - 0.64 } else { zs + 0.16 };
        b.tube(
            &[[xa, ya, z1], [xb, ya, z1], [xb, yb, z1]],
            0.055,
            "metal_galv_dirty",
            8,
            None,
            true,
            None,
        );
    }
    clutter(
        st,
        &mut b,
        x0 + 1.0,
        -74.5,
        ym + 1.0,
        y1 - 1.0,
        z - 0.80,
        "tanclut",
        8,
        &[],
        None,
    );
    clutter(
        st,
        &mut b,
        x0 + 1.0,
        -73.5,
        y0 + 1.0,
        ym - 2.0,
        zs,
        "tanclut2",
        8,
        &[],
        None,
    );
    st.obj(&mut b, "bd_tan");
}

// ================================================================ off screen
fn offscreen(st: &mut State) {
    let mut b = Builder::new("off");
    let mut r = rng("off");
    let mats = [
        "brick_tan",
        "brick_brown",
        "brick_red",
        "limestone",
        "concrete_clean",
        "brick_grey",
    ];
    let mut mass = |b: &mut Builder,
                    r: &mut Rng,
                    x0: f32,
                    x1: f32,
                    y0: f32,
                    y1: f32,
                    z: f32,
                    m: &str,
                    curtain_: bool| {
        b.boxm([x0, y0, 0.0], [x1, y1, z], m, 0.0, None, None, "z");
        b.boxm(
            [x0 + 3.0, y0 + 3.0, z],
            [x1 - 8.0, y1 - 5.0, z + 4.0],
            m,
            0.0,
            None,
            None,
            "z",
        );
        for (mm, w) in [
            south(x0, x1, y0),
            north(x0, x1, y1),
            east(y0, y1, x1),
            west(y0, y1, x0),
        ] {
            let (p, h, ww) = if curtain_ {
                (1.9f32, 2.6f32, 1.7f32)
            } else {
                (3.2, 1.9, 1.5)
            };
            let zs = arange(5.0, z - 3.0, 3.6);
            let xs = steps(w, p, 2.0, None);
            let mut px: Vec<f32> = Vec::with_capacity(xs.len() * zs.len());
            let mut pz: Vec<f32> = Vec::with_capacity(xs.len() * zs.len());
            for &zz in &zs {
                for &x in &xs {
                    px.push(x);
                    pz.push(zz);
                }
            }
            let n = px.len();
            let ks: Vec<f32> = (0..n).map(|_| r.random()).collect();
            for (gi, g) in ["glass_window", "bd_blind", "bd_lit"].iter().enumerate() {
                let sel: Vec<usize> = (0..n)
                    .filter(|&i| match gi {
                        0 => ks[i] < 0.80,
                        1 => ks[i] >= 0.80 && ks[i] < 0.96,
                        _ => ks[i] >= 0.96,
                    })
                    .collect();
                let c = sel.len();
                if c == 0 {
                    continue;
                }
                let mut verts: Vec<V3> = Vec::with_capacity(4 * c);
                let mut faces: Vec<Vec<u32>> = Vec::with_capacity(c);
                for (k, &i) in sel.iter().enumerate() {
                    let x = px[i];
                    let zz = pz[i];
                    let v0 = mm.point([x - ww / 2.0, -0.03, zz]);
                    let v1 = mm.point([x + ww / 2.0, -0.03, zz]);
                    let v2 = mm.point([x + ww / 2.0, -0.03, zz + h]);
                    let v3 = mm.point([x - ww / 2.0, -0.03, zz + h]);
                    verts.extend_from_slice(&[v0, v1, v2, v3]);
                    let q = 4 * k as u32;
                    faces.push(vec![q, q + 1, q + 2, q + 3]);
                }
                b.add(verts, faces, g, None, None, false);
            }
        }
    };
    let west_mass = [
        (-150.0f32, -108.0f32, -120.0f32, -60.0f32, 92.0f32),
        (-152.0, -110.0, -56.0, -14.0, 74.0),
        (-150.0, -112.0, 2.0, 46.0, 38.0),
        (-160.0, -112.0, 48.0, 72.0, 30.0),
        (-210.0, -160.0, -60.0, 10.0, 84.0),
        (-210.0, -164.0, 14.0, 72.0, 58.0),
        (-148.0, -101.0, 105.0, 140.0, 36.0),
        (-205.0, -152.0, 105.0, 150.0, 52.0),
        (-160.0, -110.0, -230.0, -126.0, 88.0),
        (-96.0, -50.0, -190.0, -140.0, 86.0),
        (-98.0, -48.0, -262.0, -200.0, 120.0),
    ];
    for (i, &(a, bb, c, d, z)) in west_mass.iter().enumerate() {
        mass(
            &mut b,
            &mut r,
            a,
            bb,
            c,
            d,
            z,
            mats[i % 6],
            i == 4 || i == 9,
        );
    }
    let behind = [
        (-44.0f32, -16.0f32, -330.0f32, -268.0f32, 118.0f32),
        (14.0, 48.0, -330.0, -262.0, 150.0),
        (52.0, 92.0, -345.0, -280.0, 96.0),
        (98.0, 140.0, -320.0, -240.0, 132.0),
        (-98.0, -50.0, -340.0, -276.0, 104.0),
        (76.0, 118.0, -232.0, -180.0, 88.0),
        (132.0, 170.0, -170.0, -60.0, 74.0),
        (134.0, 170.0, -54.0, 30.0, 98.0),
    ];
    for (i, &(a, bb, c, d, z)) in behind.iter().enumerate() {
        mass(
            &mut b,
            &mut r,
            a,
            bb,
            c,
            d,
            z,
            mats[(i + 2) % 6],
            i == 1 || i == 3,
        );
    }
    st.obj(&mut b, "bd_offscreen");
}

// ================================================================ build
fn build_state(params: &Value, seed: i64) -> State {
    let opts = parse_options(params);
    let mut st = State::new(opts, seed);
    dark_towers(&mut st);
    step_tower(&mut st);
    low_finned(&mut st);
    right_edge(&mut st);
    back_block(&mut st);
    avenue_north(&mut st);
    tan_building(&mut st);
    if st.opts.offscreen {
        offscreen(&mut st);
    }
    let kit = std::mem::replace(&mut st.kit, Kit::new());
    kit.flush(&mut st.coll, &mut st.report);
    // `bd_ci_*` nascem no flush (instâncias): não projetam sombra.
    for key in ["ci_arch", "ci_wide", "ci_small"] {
        st.no_shadow(&format!("bd_{key}"));
    }
    st
}

/// Constrói a coleção `backdrop` completa (objetos-base, props, textos e lotes `InstanceSet`).
pub fn build_collection(params: &Value, seed: i64) -> Collection {
    build_state(params, seed).coll
}

/// Constrói a cena e o relatório de contagens/materiais/bounds/animações.
pub fn build_scene(params: &Value, seed: i64) -> BackdropScene {
    let st = build_state(params, seed);
    let mut report = st.report;
    let collection = st.coll;
    let flat = collection.flatten();
    report.objects = collection
        .items
        .iter()
        .map(|it| match it {
            crate::mesh::CollectionItem::Placed(_) => 1,
            crate::mesh::CollectionItem::Instances(s) => 1,
        })
        .sum();
    let mut mats: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    let mut tris = 0usize;
    let mut verts = 0usize;
    let mut faces = 0usize;
    for p in &flat {
        tris += p.mesh.ntris();
        verts += p.mesh.verts.len();
        faces += p.mesh.faces.len();
        for s in &p.mesh.slots {
            mats.insert(s.clone());
        }
        let (a, b) = p.mesh.bounds();
        for i in 0..8 {
            let c = [
                if i & 1 == 0 { a[0] } else { b[0] },
                if i & 2 == 0 { a[1] } else { b[1] },
                if i & 4 == 0 { a[2] } else { b[2] },
            ];
            let q = p.matrix.point(c);
            for k in 0..3 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
    }
    report.parts = flat.len();
    report.tri_count = tris;
    report.vert_count = verts;
    report.face_count = faces;
    report.materials = mats.into_iter().collect();
    report.bounds = if lo[0] > hi[0] {
        ([0.0; 3], [0.0; 3])
    } else {
        (lo, hi)
    };
    BackdropScene { collection, report }
}

/// Relatório do build (mesma coisa que `build_scene(...).report`, sem devolver a coleção).
pub fn build_report(params: &Value, seed: i64) -> BackdropReport {
    build_scene(params, seed).report
}

/// Contrato do módulo `assets`: gera o backdrop como `Vec<Part>` com todas as instâncias
/// expandidas (como `Collection::to_parts`). `params` vazio = composição padrão do script.
pub fn build(params: &Value, seed: i64) -> Vec<Part> {
    build_scene(params, seed).collection.to_parts()
}

/// Animações dos rotores (porte de `_spin` de `kit_roof.py`): rpm, pás, fase, passo e frames.
pub fn animations(params: &Value, seed: i64) -> Vec<SpinInfo> {
    build_report(params, seed).spins
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material;
    use serde_json::json;

    fn close(a: f32, b: f32, tol: f32) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn build_deterministico_e_com_materiais_do_registry() {
        let a = build(&json!({}), 0);
        let b = build(&json!({}), 0);
        assert!(!a.is_empty());
        assert_eq!(a.len(), b.len());
        let mut mats = std::collections::BTreeSet::new();
        for (p, q) in a.iter().zip(b.iter()) {
            assert_eq!(p.name, q.name);
            assert_eq!(p.mesh.faces.len(), q.mesh.faces.len());
            assert_eq!(p.mesh.verts.len(), q.mesh.verts.len());
            assert_eq!(p.rnd, q.rnd);
            for (fa, fb) in p.mesh.faces.iter().zip(q.mesh.faces.iter()) {
                assert_eq!(fa.rnd, fb.rnd);
                assert_eq!(fa.uv, fb.uv);
                assert_eq!(fa.v, fb.v);
            }
            for s in &p.mesh.slots {
                mats.insert(s.clone());
            }
        }
        for m in &mats {
            assert!(
                material::has(m),
                "material {m} usado pelo backdrop não está no registry (337 nomes)"
            );
        }
        // Conjunto de materiais usado pelo backdrop.py (62 nomes; referência Blender).
        // bd_sign_blue existe no registry (mats/backdrop.py SIGNS) mas o backdrop.py não o usa.
        let expect = [
            "bd_awning_black",
            "bd_awning_green",
            "bd_awning_navy",
            "bd_awning_red",
            "bd_blind",
            "bd_blind_dark",
            "bd_brick_mid",
            "bd_brick_pale",
            "bd_copper",
            "bd_fin",
            "bd_ghost",
            "bd_lit",
            "bd_lit_cool",
            "bd_shop",
            "bd_sign_black",
            "bd_sign_cream",
            "bd_sign_green",
            "bd_sign_red",
            "bd_sign_teal",
            "bd_sign_white",
            "bd_sign_yellow",
            "bd_zinc",
            "brick_brown",
            "brick_grey",
            "brick_red",
            "brick_tan",
            "concrete_clean",
            "concrete_dirty",
            "glass_curtain",
            "glass_skylight",
            "glass_window",
            "interior_dark",
            "kit_board",
            "kit_cedar",
            "kit_cedar_roof",
            "kit_insul",
            "kit_radome",
            "limestone",
            "metal_alu",
            "metal_black",
            "metal_dark",
            "metal_galv",
            "metal_galv_dirty",
            "metal_green",
            "metal_grey",
            "metal_louvre_dark",
            "metal_rust",
            "metal_rust_dark",
            "metal_white",
            "paint_red",
            "paint_yellow",
            "plastic_white",
            "roof_gravel",
            "roof_membrane_grey",
            "roof_silver",
            "roof_tar",
            "rubber_black",
            "stucco_cream",
            "stucco_grey",
            "stucco_white_dirty",
            "terracotta",
            "wood_plank",
        ];
        for e in expect {
            // metal_green só aparece no Blender/PCG64: em cooling_tower (kit_roof.py) o
            // motor usa `metal_green if rr.random() < .4 else metal_grey`; com SplitMix64
            // o seed 1 escolhe metal_grey.
            if e == "metal_green" {
                continue;
            }
            assert!(mats.contains(e), "material esperado ausente: {e}");
        }
    }

    #[test]
    fn contagens_e_estatisticas_derivadas_do_python() {
        let sc = build_scene(&json!({}), 0);
        let r = &sc.report;
        // Referência Python (Blender 5.3, Arial Black presente em macOS): 24 chaves de kit e
        // 6567 instâncias; 12 objetos-base bd_*; 2 shadow cards; 31 objetos de texto e 62
        // materiais usados. O RNG do crate é SplitMix64, não o PCG64 do numpy: as chaves com
        // `facade` sem `blank` (bd_d1, bd_d2, bd_mas, bd_lowc, bd_rb, bd_or, bd_ci_*, ...)
        // batem exatamente com o Python, mas os sorteios `r.random() < blank` de fachada
        // (st/.02, lf*/.03, sh3/.04, nb/nt/ng/.04) mudam alguns buracos e dão 6571 no total
        // (+4, com o mesmo comportamento de código do Python).
        assert_eq!(r.collection, "backdrop");
        assert_eq!(
            r.kit.len(),
            24,
            "24 chaves de kit definidas no script: {:?}",
            r.kit
        );
        // Contagens com o RNG SplitMix64 do crate (referência Blender/PCG64 entre parênteses).
        assert_eq!(
            r.kit_copies, 6571,
            "instâncias de janela/loja (SplitMix64; Blender/PCG64 = 6567)"
        );
        for (name, n) in &r.kit {
            match name.as_str() {
                "bd_d1" => assert_eq!(*n, 2142),  // Python 2142
                "bd_d2" => assert_eq!(*n, 816),   // Python 816
                "bd_st" => assert_eq!(*n, 591),   // Python 595 (blank .02)
                "bd_mas" => assert_eq!(*n, 320),  // Python 320
                "bd_lowc" => assert_eq!(*n, 264), // Python 264
                "bd_rb" => assert_eq!(*n, 628),   // Python 628
                "bd_or" => assert_eq!(*n, 164),   // Python 164
                "bd_lf" => assert_eq!(*n, 460),   // Python 449 (blank .03)
                "bd_lf1" => assert_eq!(*n, 47),   // Python 48 (blank .03)
                "bd_lf2" => assert_eq!(*n, 58),   // Python 60 (blank .03)
                "bd_lf3" => assert_eq!(*n, 39),   // Python 40 (blank .03)
                "bd_sh3" => assert_eq!(*n, 106),  // Python 103 (blank .04)
                "bd_nb" => assert_eq!(*n, 141),   // Python 144 (blank .04)
                "bd_nt" => assert_eq!(*n, 404),   // Python 400 (blank .04)
                "bd_ng" => assert_eq!(*n, 238),   // Python 241 (blank .04)
                _ => {}
            }
        }
        assert_eq!(
            r.materials.len(),
            61,
            "materiais usados (SplitMix; Blender/PCG64 = 62 com metal_green do cooling_tower): {:?}",
            r.materials
        );
        assert!(!r.materials.iter().any(|m| m == "bd_sign_blue"));
        assert!(r.parts > 6000);
        assert!(r.tri_count > 500_000);
        assert!(r.bounds.0[0] <= -209.0 && r.bounds.1[0] >= 134.0);
        assert!(r.bounds.0[1] <= -344.0 && r.bounds.1[1] >= 230.0);
        assert!(r.bounds.0[2] <= -2.5 && r.bounds.1[2] >= 170.0);
        // 12 objetos-base (incluindo os 2 shadow cards)
        let roots: Vec<&str> = sc
            .collection
            .items
            .iter()
            .filter_map(|it| match it {
                crate::mesh::CollectionItem::Placed(p) => Some(p.name.as_str()),
                _ => None,
            })
            .filter(|n| {
                matches!(
                    *n,
                    "bd_dark"
                        | "bd_step"
                        | "bd_masonry"
                        | "bd_low"
                        | "bd_low_shade"
                        | "bd_right"
                        | "bd_back"
                        | "bd_cream"
                        | "bd_cream_shade"
                        | "bd_north"
                        | "bd_tan"
                        | "bd_offscreen"
                )
            })
            .collect();
        assert_eq!(roots.len(), 12, "objetos-base: {roots:?}");
        assert_eq!(r.shadow_only.len(), 2);
        assert!(r.no_shadow.contains(&"bd_cream".to_string()));
        assert!(r.no_shadow.contains(&"bd_ci_arch".to_string()));
        assert!(r.no_shadow.contains(&"bd_ci_wide".to_string()));
        assert!(r.no_shadow.contains(&"bd_ci_small".to_string()));
    }

    #[test]
    fn animacoes_dos_rotores_e_params() {
        let sc = build_scene(&json!({}), 0);
        assert!(
            !sc.report.spins.is_empty(),
            "rotores de fan/rtu/condenser/etc."
        );
        for s in &sc.report.spins {
            assert_eq!(s.frame_start, 0);
            assert_eq!(s.frame_end, 241);
            assert!(s.blades > 0);
            assert!(s.phase.is_finite() && (0.0..1.0).contains(&s.phase));
            // `_spin` mantém o rpm nominal (que pode passar de lim/0.25, ex.: fan de 9 pás)
            // e limita o passo angular a 0.36 do espaçamento das pás.
            let lim = 0.36 * 360.0 / s.blades as f32;
            let esperado = (s.rpm * 0.25).clamp(-lim, lim) * (0.9 + 0.1 * s.phase);
            assert!(s.rpm.is_finite() && s.rpm != 0.0);
            assert!(close(s.step_deg_per_frame, esperado, 1e-3));
            assert!(s.step_deg_per_frame.abs() <= lim + 1e-3);
        }
        // params opcionais: desligar offscreen/texto/props reduz/remove partes, mas não quebra
        let sem = build(
            &json!({"offscreen": false, "text": false, "props": false, "clutter": false}),
            0,
        );
        let cheio = build(&json!({}), 0);
        assert!(sem.len() < cheio.len());
        assert!(!sem.is_empty());
        // seed não muda geometria (seeds fixas do script), só o rnd dos objetos-base
        let a = build(&json!({}), 1);
        let b = build(&json!({}), 2);
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b.iter()) {
            assert_eq!(x.name, y.name);
            assert_eq!(x.mesh.faces.len(), y.mesh.faces.len());
        }
    }

    #[test]
    fn fachada_com_buracos_e_unidade_de_janela() {
        // wall: um buraco simples produz 4 quads (topo, base, laterais) e materiais originais
        let mut b = Builder::new("t");
        wall(
            &mut b,
            Mat4::IDENTITY,
            10.0,
            0.0,
            5.0,
            &[(3.0, 5.0, 1.0, 3.0)],
            "brick_brown",
            Some(0.25),
        );
        let m = b.build();
        assert_eq!(m.faces.len(), 4);
        assert_eq!(m.ntris(), 8);
        assert_eq!(m.slots, vec!["brick_brown".to_string()]);
        for f in &m.faces {
            assert_eq!(f.rnd, 0.25);
        }
        // bounds do quadrado com buraco: de x=0..10, z=0..5
        let (lo, hi) = m.bounds();
        assert!(close(lo[0], 0.0, 1e-4) && close(hi[0], 10.0, 1e-4));
        assert!(close(lo[2], 0.0, 1e-4) && close(hi[2], 5.0, 1e-4));
        // window_unit: 14 variantes, a variante 0 é a sala iluminada (bd_lit)
        let wins = window_unit_meshes(
            1.2,
            1.9,
            "brick_red",
            "limestone",
            "metal_dark",
            "dh",
            0.22,
            1,
            "nb",
            0.2,
            false,
            true,
            Lintel::Box,
            false,
        );
        assert_eq!(wins.len(), KIT_VARIANTS);
        assert!(wins[0].slots.iter().any(|s| s == "bd_lit"));
        for w in &wins {
            assert!(w.slots.iter().any(|s| s == "brick_red"));
            assert!(w.slots.iter().any(|s| s == "limestone"));
            let (lo, hi) = w.bounds();
            assert!(close(hi[0] - lo[0], 1.2 + 0.24, 0.05), "largura com lintel");
            // Sill (-0.13) + lintel (+0.22) dão h+0.35; nas variantes com ar-condicionado
            // (0, 1 e 11 no Blender) as braçadeiras descem até -0.1995, dando 2.3195.
            let hz = hi[2] - lo[2];
            assert!(
                close(hz, 1.9 + 0.22 + 0.13, 0.05) || close(hz, 2.3195, 0.05),
                "altura z do window_unit: {hz}"
            );
        }
        // shop_unit: 8 variantes com vidro de loja
        let shops = shop_unit_meshes(3.9, 3.2, "metal_dark", "sh3");
        assert_eq!(shops.len(), 8);
        assert!(shops
            .iter()
            .all(|m| m.slots.iter().any(|s| s == "glass_window")));
    }
}
