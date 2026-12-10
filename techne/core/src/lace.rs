//! Renda procedural: o desenho, o pano e os fios.
//!
//! A renda não é um tecido: é uma estrutura de fios com buracos desenhados.
//! O motor parte de uma receita (`LaceSpec`), desenha o rapport em duas
//! dimensões (motivos, cordonnet, fundo, picôs e borda festonada), mapeia cada
//! fio sobre uma superfície de tecido com dobras, e daí produz três produtos:
//!
//! - SVG, o desenho plano com largura em milímetros (bordado, laser, plotter);
//! - OBJ (+ MTL), a renda em 3D sobre o pano dobrado;
//! - PNG, uma prévia renderizada por software.
//!
//! Os estilos não são texturas: cada um muda a *construção* — Chantilly tem
//! fundo de tule e cordonnet fino; guipure não tem fundo e liga os motivos por
//! barras; Alençon leva contorno duplo e picôs; Cluny é geométrica; crochê usa
//! correntes; eyelet fura o próprio pano; point d'esprit é um tule pontuado.
//!
//! Tudo é determinístico: a mesma receita e a mesma semente dão o mesmo
//! desenho. `humanize` varia a colocação dos motivos como uma renda feita à
//! mão, sem perder a reprodutibilidade.

use crate::mesh::{Mesh, Vec3};
use serde::{Deserialize, Serialize};
use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};
use std::collections::HashSet;
use std::f32::consts::{PI, TAU};
use std::fmt::Write as _;

/* ─────────────────────────────── vetor 2D ─────────────────────────────── */

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Vec2 { x, y }
    }
    fn add(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x + o.x, self.y + o.y)
    }
    fn sub(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x - o.x, self.y - o.y)
    }
    fn mul(self, s: f32) -> Vec2 {
        Vec2::new(self.x * s, self.y * s)
    }
    fn len(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
    fn normalized(self) -> Vec2 {
        let l = self.len();
        if l < 1e-8 {
            Vec2::new(0.0, 1.0)
        } else {
            self.mul(1.0 / l)
        }
    }
    fn rotate(self, a: f32) -> Vec2 {
        let (s, c) = a.sin_cos();
        Vec2::new(self.x * c - self.y * s, self.x * s + self.y * c)
    }
}

/* ───────────────────────────── vocabulário ────────────────────────────── */

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    #[default]
    Chantilly,
    Guipure,
    Alencon,
    Cluny,
    Crochet,
    Eyelet,
    PointEsprit,
}

impl Style {
    pub const ALL: [Style; 7] = [Style::Chantilly, Style::Guipure, Style::Alencon, Style::Cluny, Style::Crochet, Style::Eyelet, Style::PointEsprit];

    pub fn label(self) -> &'static str {
        match self {
            Style::Chantilly => "Chantilly",
            Style::Guipure => "Guipure",
            Style::Alencon => "Alençon",
            Style::Cluny => "Cluny",
            Style::Crochet => "Crochê",
            Style::Eyelet => "Eyelet",
            Style::PointEsprit => "Point d'esprit",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Style::Chantilly => "tule fino, florais dispersos, borda festonada",
            Style::Guipure => "sem fundo; motivos pesados ligados por barras",
            Style::Alencon => "contorno duplo em relevo, picôs, sobre tule",
            Style::Cluny => "renda de bilro geométrica, rodas e losangos",
            Style::Crochet => "correntes de crochê, fio grosso, caimento macio",
            Style::Eyelet => "buracos vazados no próprio pano, com anel bordado",
            Style::PointEsprit => "tule pontuado, motivos pequenos e espaçados",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Motif {
    #[default]
    Rose,
    Daisy,
    Vine,
    Medallion,
    Paisley,
    Butterfly,
    Fleur,
}

impl Motif {
    pub const ALL: [Motif; 7] = [Motif::Rose, Motif::Daisy, Motif::Vine, Motif::Medallion, Motif::Paisley, Motif::Butterfly, Motif::Fleur];

    pub fn label(self) -> &'static str {
        match self {
            Motif::Rose => "rosa",
            Motif::Daisy => "margarida",
            Motif::Vine => "ramo",
            Motif::Medallion => "medalhão",
            Motif::Paisley => "paisley",
            Motif::Butterfly => "borboleta",
            Motif::Fleur => "flor-de-lis",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Ground {
    #[default]
    HexNet,
    DiamondNet,
    SquareNet,
    Chain,
    Dots,
    Bars,
    None,
}

impl Ground {
    pub const ALL: [Ground; 7] = [Ground::HexNet, Ground::DiamondNet, Ground::SquareNet, Ground::Chain, Ground::Dots, Ground::Bars, Ground::None];

    pub fn label(self) -> &'static str {
        match self {
            Ground::HexNet => "tule hexagonal",
            Ground::DiamondNet => "rede losango",
            Ground::SquareNet => "rede quadrada",
            Ground::Chain => "correntes de crochê",
            Ground::Dots => "pontos (point d'esprit)",
            Ground::Bars => "barras (guipure)",
            Ground::None => "sem fundo",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Drape {
    #[default]
    Curtain,
    Flat,
    Gravity,
    Ripple,
    Wind,
    Body,
    Scrunch,
}

impl Drape {
    pub const ALL: [Drape; 7] = [Drape::Curtain, Drape::Flat, Drape::Gravity, Drape::Ripple, Drape::Wind, Drape::Body, Drape::Scrunch];

    pub fn label(self) -> &'static str {
        match self {
            Drape::Curtain => "cortina",
            Drape::Flat => "plano",
            Drape::Gravity => "caimento",
            Drape::Ripple => "ondas",
            Drape::Wind => "vento",
            Drape::Body => "corpo",
            Drape::Scrunch => "franzido",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Drape::Curtain => "dobras verticais que crescem para baixo",
            Drape::Flat => "o rapport esticado, para ler o desenho",
            Drape::Gravity => "manto pendurado, barriga e barra em catenária",
            Drape::Ripple => "ondas radiais, como um xale sobre os ombros",
            Drape::Wind => "ondas diagonais e torção, pano ao vento",
            Drape::Body => "painel frontal envolvendo um torso",
            Drape::Scrunch => "franzido no topo, dobras que se abrem embaixo",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Fabric {
    #[default]
    Chiffon,
    Silk,
    Tulle,
    Organza,
    Velvet,
    Crepe,
    Cotton,
}

impl Fabric {
    pub const ALL: [Fabric; 7] = [Fabric::Chiffon, Fabric::Silk, Fabric::Tulle, Fabric::Organza, Fabric::Velvet, Fabric::Crepe, Fabric::Cotton];

    pub fn label(self) -> &'static str {
        match self {
            Fabric::Chiffon => "chiffon",
            Fabric::Silk => "seda",
            Fabric::Tulle => "tule",
            Fabric::Organza => "organza",
            Fabric::Velvet => "veludo",
            Fabric::Crepe => "crepe",
            Fabric::Cotton => "algodão",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Fabric::Chiffon => "leve, quase transparente, dobras miúdas e fundas",
            Fabric::Silk => "caimento fluido, brilho alto, dobras médias",
            Fabric::Tulle => "rígido e transparente, dobras curtas e numerosas",
            Fabric::Organza => "estruturado, brilho discreto, dobras crispas",
            Fabric::Velvet => "pesado e opaco, dobras largas e profundas",
            Fabric::Crepe => "encorpado, opaco, dobras médias com queda",
            Fabric::Cotton => "estável e opaco, dobras suaves",
        }
    }

    /// 0 (mole) a 1 (rígido).
    pub fn stiffness(self) -> f32 {
        match self {
            Fabric::Chiffon => 0.12,
            Fabric::Silk => 0.30,
            Fabric::Tulle => 0.82,
            Fabric::Organza => 0.68,
            Fabric::Velvet => 0.42,
            Fabric::Crepe => 0.50,
            Fabric::Cotton => 0.62,
        }
    }

    /// 0 (transparente) a 1 (opaco).
    pub fn opacity(self) -> f32 {
        match self {
            Fabric::Chiffon => 0.42,
            Fabric::Silk => 0.74,
            Fabric::Tulle => 0.20,
            Fabric::Organza => 0.36,
            Fabric::Velvet => 0.97,
            Fabric::Crepe => 0.92,
            Fabric::Cotton => 0.96,
        }
    }

    pub fn sheen(self) -> f32 {
        match self {
            Fabric::Chiffon => 0.28,
            Fabric::Silk => 0.82,
            Fabric::Tulle => 0.10,
            Fabric::Organza => 0.52,
            Fabric::Velvet => 0.18,
            Fabric::Crepe => 0.14,
            Fabric::Cotton => 0.06,
        }
    }

    /// Amplitude, frequência e caimento sugeridos para esta fibra.
    pub fn drape_defaults(self) -> (f32, f32, f32) {
        match self {
            Fabric::Chiffon => (16.0, 3.4, 26.0),
            Fabric::Silk => (12.0, 2.6, 18.0),
            Fabric::Tulle => (6.0, 4.2, 6.0),
            Fabric::Organza => (8.0, 3.0, 10.0),
            Fabric::Velvet => (20.0, 1.7, 30.0),
            Fabric::Crepe => (14.0, 2.1, 22.0),
            Fabric::Cotton => (11.0, 2.3, 16.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadKind {
    Ground,
    Motif,
    Cordonnet,
    Bar,
    Picot,
    HoleRing,
    Stitch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Cloth,
    Ground,
    Motif,
    Cordonnet,
    Bar,
    Picot,
    Hole,
    Stitch,
}

impl Material {
    pub const ALL: [Material; 8] = [Material::Cloth, Material::Ground, Material::Motif, Material::Cordonnet, Material::Bar, Material::Picot, Material::Hole, Material::Stitch];

    pub fn label(self) -> &'static str {
        match self {
            Material::Cloth => "tecido",
            Material::Ground => "fundo",
            Material::Motif => "motivo",
            Material::Cordonnet => "cordonnet",
            Material::Bar => "barras",
            Material::Picot => "picôs",
            Material::Hole => "ilhas",
            Material::Stitch => "pontos",
        }
    }

    /// Nome estável para OBJ, MTL e grupos SVG (sem acentos nem espaços).
    pub fn id(self) -> &'static str {
        match self {
            Material::Cloth => "cloth",
            Material::Ground => "ground",
            Material::Motif => "motif",
            Material::Cordonnet => "cordonnet",
            Material::Bar => "bars",
            Material::Picot => "picot",
            Material::Hole => "hole",
            Material::Stitch => "stitch",
        }
    }

    pub fn from_thread(k: ThreadKind) -> Material {
        match k {
            ThreadKind::Ground => Material::Ground,
            ThreadKind::Motif => Material::Motif,
            ThreadKind::Cordonnet => Material::Cordonnet,
            ThreadKind::Bar => Material::Bar,
            ThreadKind::Picot => Material::Picot,
            ThreadKind::HoleRing => Material::Hole,
            ThreadKind::Stitch => Material::Stitch,
        }
    }
}

/* ────────────────────────────── a receita ─────────────────────────────── */

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LaceSpec {
    pub style: Style,
    pub motif: Motif,
    pub ground: Ground,
    /// Largura e altura do rapport, em milímetros.
    pub width_mm: f32,
    pub height_mm: f32,
    /// Tamanho dos motivos (1.0 = cerca de 18 mm de raio).
    pub motif_scale: f32,
    /// 0 = só os motivos; 1 = muitos ramos de preenchimento.
    pub density: f32,
    pub seed: u64,
    /// Irregularidade de mão (0 = repetição perfeita de máquina).
    pub humanize: f32,
    /// Diâmetro do fio comum, em milímetros.
    pub thread_mm: f32,
    /// Diâmetro do cordonnet / fio de contorno, em milímetros.
    pub cordonnet_mm: f32,
    /// Passo da malha de fundo, em milímetros.
    pub ground_step_mm: f32,
    pub picot: bool,
    pub border: bool,
    pub drape: Drape,
    pub fabric: Fabric,
    pub fold_amp_mm: f32,
    pub fold_freq: f32,
    pub sag_mm: f32,
    pub twist: f32,
    /// Ângulo total do painel no drape `corpo`, em graus.
    pub wrap_deg: f32,
    /// Resolução do pano (divisões no sentido da largura).
    pub drape_res: u32,
    pub thread_color: [u8; 3],
    pub cloth_color: [u8; 3],
    pub show_cloth: bool,
    pub sides: u32,
}

impl Default for LaceSpec {
    fn default() -> Self {
        Self::preset(Style::Chantilly)
    }
}

impl LaceSpec {
    pub fn preset(style: Style) -> Self {
        let (motif, ground, width, height, scale, density, thread, cordonnet, step, drape, fabric, amp, freq, sag, thread_color, cloth_color) = match style {
            Style::Chantilly => (Motif::Rose, Ground::HexNet, 150.0, 200.0, 0.95, 0.62, 0.24, 0.85, 5.5, Drape::Curtain, Fabric::Chiffon, 15.0, 3.2, 24.0, [246, 239, 222], [52, 42, 61]),
            Style::Guipure => (Motif::Medallion, Ground::Bars, 150.0, 200.0, 1.12, 0.55, 0.30, 1.15, 6.0, Drape::Gravity, Fabric::Organza, 9.0, 1.9, 30.0, [243, 226, 191], [35, 45, 50]),
            Style::Alencon => (Motif::Rose, Ground::HexNet, 150.0, 200.0, 1.02, 0.68, 0.22, 1.25, 4.4, Drape::Body, Fabric::Silk, 5.0, 2.2, 12.0, [250, 244, 232], [44, 37, 49]),
            Style::Cluny => (Motif::Medallion, Ground::DiamondNet, 150.0, 200.0, 0.88, 0.40, 0.32, 0.75, 7.0, Drape::Flat, Fabric::Cotton, 3.0, 2.0, 4.0, [241, 229, 204], [50, 40, 33]),
            Style::Crochet => (Motif::Daisy, Ground::Chain, 150.0, 200.0, 1.18, 0.50, 0.50, 0.90, 8.0, Drape::Gravity, Fabric::Cotton, 12.0, 2.4, 26.0, [247, 239, 218], [52, 43, 36]),
            Style::Eyelet => (Motif::Daisy, Ground::None, 150.0, 200.0, 1.00, 0.50, 0.36, 1.00, 16.0, Drape::Body, Fabric::Cotton, 4.0, 2.0, 10.0, [255, 252, 242], [201, 185, 156]),
            Style::PointEsprit => (Motif::Fleur, Ground::Dots, 150.0, 200.0, 0.68, 0.25, 0.18, 0.50, 6.0, Drape::Curtain, Fabric::Tulle, 10.0, 4.0, 8.0, [245, 240, 230], [34, 34, 44]),
        };
        LaceSpec {
            style,
            motif,
            ground,
            width_mm: width,
            height_mm: height,
            motif_scale: scale,
            density,
            seed: 7,
            humanize: 0.35,
            thread_mm: thread,
            cordonnet_mm: cordonnet,
            ground_step_mm: step,
            picot: style != Style::Cluny && style != Style::PointEsprit,
            border: true,
            drape,
            fabric,
            fold_amp_mm: amp,
            fold_freq: freq,
            sag_mm: sag,
            twist: 0.15,
            wrap_deg: 118.0,
            drape_res: 34,
            thread_color,
            cloth_color,
            show_cloth: true,
            sides: 5,
        }
    }

    /// Troca o estilo mantendo o tamanho, a semente e o tecido escolhidos.
    pub fn set_style(&mut self, style: Style) {
        let keep = (self.width_mm, self.height_mm, self.seed, self.fabric);
        *self = LaceSpec::preset(style);
        self.width_mm = keep.0;
        self.height_mm = keep.1;
        self.seed = keep.2;
        self.fabric = keep.3;
    }

    /// Aplica os valores de dobra sugeridos pela fibra.
    pub fn apply_fabric_drape(&mut self) {
        let (a, f, s) = self.fabric.drape_defaults();
        self.fold_amp_mm = a;
        self.fold_freq = f;
        self.sag_mm = s;
    }

    pub fn thread_radius(&self, kind: ThreadKind) -> f32 {
        let t = self.thread_mm.max(0.05);
        let c = self.cordonnet_mm.max(0.1);
        match kind {
            ThreadKind::Ground => t * 0.50,
            ThreadKind::Motif => t * 0.62,
            ThreadKind::Cordonnet => c * 0.50,
            ThreadKind::Bar => c * 0.46,
            ThreadKind::Picot => t * 0.85,
            ThreadKind::HoleRing => c * 0.54,
            ThreadKind::Stitch => t * 0.34,
        }
    }

    pub fn recipe_json(&self) -> String {
        #[derive(Serialize)]
        struct Recipe<'a> {
            app: &'static str,
            version: u32,
            spec: &'a LaceSpec,
        }
        serde_json::to_string_pretty(&Recipe { app: "techne/renda", version: 1, spec: self }).unwrap_or_else(|_| "{}".into())
    }

    pub fn from_json(text: &str) -> Result<LaceSpec, String> {
        #[derive(Deserialize)]
        struct Recipe {
            spec: LaceSpec,
        }
        if let Ok(r) = serde_json::from_str::<Recipe>(text) {
            return Ok(r.spec);
        }
        serde_json::from_str::<LaceSpec>(text).map_err(|e| format!("receita inválida: {e}"))
    }

    fn safe(&self) -> LaceSpec {
        let mut s = self.clone();
        s.width_mm = s.width_mm.clamp(40.0, 400.0);
        s.height_mm = s.height_mm.clamp(40.0, 500.0);
        s.motif_scale = s.motif_scale.clamp(0.25, 2.5);
        s.density = s.density.clamp(0.0, 1.0);
        s.humanize = s.humanize.clamp(0.0, 1.0);
        s.thread_mm = s.thread_mm.clamp(0.06, 1.2);
        s.cordonnet_mm = s.cordonnet_mm.clamp(0.15, 2.4);
        s.ground_step_mm = s.ground_step_mm.clamp(2.5, 30.0);
        s.fold_amp_mm = s.fold_amp_mm.clamp(0.0, 70.0);
        s.fold_freq = s.fold_freq.clamp(0.2, 9.0);
        s.sag_mm = s.sag_mm.clamp(0.0, 120.0);
        s.twist = s.twist.clamp(-1.5, 1.5);
        s.wrap_deg = s.wrap_deg.clamp(40.0, 170.0);
        s.drape_res = s.drape_res.clamp(10, 96);
        s.sides = s.sides.clamp(3, 8);
        s
    }
}

/* ───────────────────────────── entrelinhas ────────────────────────────── */

#[derive(Clone, Debug)]
pub struct Thread2 {
    pub kind: ThreadKind,
    pub pts: Vec<Vec2>,
    pub closed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Pattern {
    pub threads: Vec<Thread2>,
    pub motifs: usize,
    pub placements: Vec<Placement>,
}

#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub center: Vec2,
    pub size: f32,
    pub rot: f32,
    pub kind: Motif,
}

impl Pattern {
    pub fn count(&self, kind: ThreadKind) -> usize {
        self.threads.iter().filter(|t| t.kind == kind).count()
    }

    pub fn length_mm(&self) -> f32 {
        let mut total = 0.0;
        for t in &self.threads {
            let n = t.pts.len();
            if n < 2 {
                continue;
            }
            let lim = if t.closed { n } else { n - 1 };
            for i in 0..lim {
                total += t.pts[i].sub(t.pts[(i + 1) % n]).len();
            }
        }
        total
    }
}

fn hash01(mut x: u64) -> f32 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    (x & 0x00ff_ffff) as f32 / 0x00ff_ffff as f32
}

fn hash3(seed: u64, a: u32, b: u32) -> f32 {
    hash01(seed ^ (a as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (b as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f))
}

fn bezier_pts(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, n: usize) -> Vec<Vec2> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n.max(1) as f32;
            let u = 1.0 - t;
            p0.mul(u * u * u).add(p1.mul(3.0 * u * u * t)).add(p2.mul(3.0 * u * t * t)).add(p3.mul(t * t * t))
        })
        .collect()
}

fn clip_segment(a: Vec2, b: Vec2, w: f32, h: f32) -> Option<(Vec2, Vec2)> {
    let mut t0 = 0.0f32;
    let mut t1 = 1.0f32;
    let d = b.sub(a);
    for (p, q) in [(-d.x, a.x), (d.x, w - a.x), (-d.y, a.y), (d.y, h - a.y)] {
        if p.abs() < 1e-8 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
        }
    }
    if t0 > t1 {
        None
    } else {
        Some((a.add(d.mul(t0)), a.add(d.mul(t1))))
    }
}

/* ─────────────────────────────── o pincel ─────────────────────────────── */

struct Pen<'a> {
    cx: f32,
    cy: f32,
    scale: f32,
    rot: f32,
    out: &'a mut Vec<Thread2>,
}

impl<'a> Pen<'a> {
    fn new(out: &'a mut Vec<Thread2>, center: Vec2, size: f32, rot: f32) -> Pen<'a> {
        Pen { cx: center.x, cy: center.y, scale: size / 10.0, rot, out }
    }

    fn map(&self, p: Vec2) -> Vec2 {
        let q = p.rotate(self.rot).mul(self.scale);
        Vec2::new(self.cx + q.x, self.cy + q.y)
    }

    fn thread(&mut self, kind: ThreadKind, pts: &[Vec2], closed: bool) {
        if pts.len() < 2 {
            return;
        }
        let mapped: Vec<Vec2> = pts.iter().map(|p| self.map(*p)).collect();
        self.out.push(Thread2 { kind, pts: mapped, closed });
    }

    fn circle(&mut self, kind: ThreadKind, c: Vec2, r: f32, n: usize) {
        let pts: Vec<Vec2> = (0..n).map(|i| Vec2::new(c.x + r * (TAU * i as f32 / n as f32).cos(), c.y + r * (TAU * i as f32 / n as f32).sin())).collect();
        self.thread(kind, &pts, true);
    }

    fn dot(&mut self, c: Vec2, r: f32) {
        self.circle(ThreadKind::Picot, c, r, 8);
    }

    fn line(&mut self, kind: ThreadKind, a: Vec2, b: Vec2) {
        self.thread(kind, &[a, b], false);
    }

    fn petal(&mut self, kind: ThreadKind, len: f32, width: f32, rot: f32) {
        let mut pts = Vec::new();
        let base = Vec2::new(0.0, 0.7);
        let c1 = Vec2::new(width, 1.7);
        let c2 = Vec2::new(width * 0.88, len * 0.92);
        let tip = Vec2::new(0.0, len);
        let c3 = Vec2::new(-width * 0.88, len * 0.92);
        let c4 = Vec2::new(-width, 1.7);
        let mut a = bezier_pts(base, c1, c2, tip, 11);
        let mut b = bezier_pts(tip, c3, c4, base, 11);
        a.extend(b.drain(1..));
        pts.extend(a.into_iter().map(|p| p.rotate(rot)));
        self.thread(kind, &pts, true);
    }

    fn leaf(&mut self, base: Vec2, len: f32, width: f32, rot: f32, kind: ThreadKind) {
        let p0 = Vec2::new(0.0, 0.0);
        let c1 = Vec2::new(width, len * 0.25);
        let c2 = Vec2::new(width * 0.6, len * 0.8);
        let tip = Vec2::new(0.0, len);
        let c3 = Vec2::new(-width * 0.6, len * 0.8);
        let c4 = Vec2::new(-width, len * 0.25);
        let mut a = bezier_pts(p0, c1, c2, tip, 9);
        let mut b = bezier_pts(tip, c3, c4, p0, 9);
        a.extend(b.drain(1..));
        let t = base.rotate(rot);
        let pts: Vec<Vec2> = a.into_iter().map(|p| p.rotate(rot).add(t)).collect();
        self.thread(kind, &pts, true);
        let vein: Vec<Vec2> = (0..=8).map(|i| Vec2::new(0.0, len * i as f32 / 8.0).rotate(rot).add(t)).collect();
        self.thread(ThreadKind::Motif, &vein, false);
        for i in 1..4 {
            let y = len * i as f32 / 4.0;
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let a = Vec2::new(0.0, y).rotate(rot).add(t);
            let b = Vec2::new(side * width * 0.42, y + len * 0.10).rotate(rot).add(t);
            self.line(ThreadKind::Motif, a, b);
        }
    }
}

/* ─────────────────────────────── motivos ──────────────────────────────── */

fn draw_motif(kind: Motif, center: Vec2, size: f32, rot: f32, out: &mut Vec<Thread2>, spec: &LaceSpec) {
    let mut p = Pen::new(out, center, size, rot);
    match kind {
        Motif::Rose => rose(&mut p, spec),
        Motif::Daisy => daisy(&mut p),
        Motif::Vine => vine(&mut p),
        Motif::Medallion => medallion(&mut p, spec),
        Motif::Paisley => paisley(&mut p),
        Motif::Butterfly => butterfly(&mut p),
        Motif::Fleur => fleur(&mut p),
    }
}

fn rose(p: &mut Pen, spec: &LaceSpec) {
    // pétalas externas: seis, com o cordonnet como contorno
    for k in 0..6 {
        let a = k as f32 * TAU / 6.0 + 0.12;
        p.petal(ThreadKind::Cordonnet, 9.15, 4.25, a + PI);
        // nervura interna
        let mut vein = Vec::new();
        for i in 0..=10 {
            let y = 1.1 + i as f32 * 0.66;
            vein.push(Vec2::new(0.0, y).rotate(a + PI));
        }
        p.thread(ThreadKind::Motif, &vein, false);
    }
    // segunda coroa, menor e defasada
    for k in 0..5 {
        let a = k as f32 * TAU / 5.0 + 0.55;
        p.petal(ThreadKind::Cordonnet, 5.65, 2.55, a + PI);
    }
    // espiral do miolo
    let mut sp = Vec::new();
    for i in 0..=110 {
        let t = i as f32 / 110.0;
        let ang = t * TAU * 2.55;
        let r = 0.25 + t * 3.55;
        sp.push(Vec2::new(r * ang.cos(), r * ang.sin()));
    }
    p.thread(ThreadKind::Motif, &sp, false);
    // sépalas e folhas na base
    p.leaf(Vec2::new(-3.6, -7.1), 7.2, 2.1, -0.75, ThreadKind::Motif);
    p.leaf(Vec2::new(3.6, -7.1), 7.2, 2.1, 0.75, ThreadKind::Motif);
    if spec.style == Style::Alencon {
        // contorno duplo: uma segunda passada, menor, em relevo
        for k in 0..6 {
            let a = k as f32 * TAU / 6.0 + 0.12;
            p.petal(ThreadKind::Motif, 8.35, 3.75, a + PI);
        }
    }
}

fn daisy(p: &mut Pen) {
    for k in 0..10 {
        let a = k as f32 * TAU / 10.0;
        p.petal(ThreadKind::Cordonnet, 8.15, 1.55, a + PI);
    }
    p.circle(ThreadKind::Cordonnet, Vec2::new(0.0, 0.0), 2.55, 28);
    p.circle(ThreadKind::Motif, Vec2::new(0.0, 0.0), 1.55, 22);
    for k in 0..7 {
        let a = k as f32 * TAU / 7.0;
        p.circle(ThreadKind::Motif, Vec2::new(0.95 * a.cos(), 0.95 * a.sin()), 0.30, 7);
    }
    // cálice: pequenas folhas entre as pétalas
    for k in 0..5 {
        let a = k as f32 * TAU / 5.0 + 0.3;
        p.leaf(Vec2::new(0.0, 0.0), 3.2, 0.9, a, ThreadKind::Motif);
    }
}

fn vine(p: &mut Pen) {
    let mut stem = Vec::new();
    for i in 0..=64 {
        let x = -10.0 + 20.0 * i as f32 / 64.0;
        let y = 2.1 * (TAU * x / 15.0).sin();
        stem.push(Vec2::new(x, y));
    }
    p.thread(ThreadKind::Cordonnet, &stem, false);
    for (i, x) in [-7.2f32, -2.4, 3.2, 7.4].iter().enumerate() {
        let y = 2.1 * (TAU * x / 15.0).sin();
        let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
        let ang = dir * (0.85 + 0.18 * i as f32);
        p.leaf(Vec2::new(*x, y), 5.1, 1.55, ang, ThreadKind::Motif);
    }
    // gavinha em espiral na ponta
    let mut tendril = Vec::new();
    for i in 0..=40 {
        let t = i as f32 / 40.0;
        let a = t * TAU * 1.6;
        let r = 0.4 + t * 2.5;
        tendril.push(Vec2::new(9.5 + r * a.cos(), 1.0 + r * a.sin()));
    }
    p.thread(ThreadKind::Motif, &tendril, false);
    p.circle(ThreadKind::Cordonnet, Vec2::new(-3.0, 1.4), 2.0, 18);
    for k in 0..5 {
        let a = k as f32 * TAU / 5.0;
        p.petal(ThreadKind::Motif, 2.8, 0.8, a);
    }
}

fn medallion(p: &mut Pen, spec: &LaceSpec) {
    // anel externo festonado
    let mut ring = Vec::new();
    for i in 0..=160 {
        let t = i as f32 / 160.0;
        let a = t * TAU;
        let r = 9.05 + 0.55 * (16.0 * a).cos();
        ring.push(Vec2::new(r * a.cos(), r * a.sin()));
    }
    p.thread(ThreadKind::Cordonnet, &ring, true);
    p.circle(ThreadKind::Motif, Vec2::new(0.0, 0.0), 7.25, 72);
    // oito pétalas em gota
    for k in 0..8 {
        let a = k as f32 * TAU / 8.0;
        let mut pts = Vec::new();
        let base = Vec2::new(0.0, 2.4).rotate(a);
        let c1 = Vec2::new(1.25, 3.4).rotate(a);
        let c2 = Vec2::new(1.15, 6.0).rotate(a);
        let tip = Vec2::new(0.0, 6.9).rotate(a);
        let c3 = Vec2::new(-1.15, 6.0).rotate(a);
        let c4 = Vec2::new(-1.25, 3.4).rotate(a);
        let mut s = bezier_pts(base, c1, c2, tip, 8);
        let mut b = bezier_pts(tip, c3, c4, base, 8);
        s.extend(b.drain(1..));
        pts.extend(s);
        p.thread(ThreadKind::Motif, &pts, true);
        p.dot(Vec2::new(0.0, 7.55).rotate(a), 0.42);
    }
    // miolo: quatro lóbulos e um ponto
    for k in 0..4 {
        let a = k as f32 * TAU / 4.0;
        p.circle(ThreadKind::Motif, Vec2::new(1.05 * a.cos(), 1.05 * a.sin()), 0.95, 14);
    }
    p.circle(ThreadKind::Cordonnet, Vec2::new(0.0, 0.0), 0.52, 12);
    if spec.style == Style::Alencon {
        p.circle(ThreadKind::Motif, Vec2::new(0.0, 0.0), 8.1, 80);
    }
}

fn paisley(p: &mut Pen) {
    let p0 = Vec2::new(0.0, 9.4);
    let mut outline = Vec::new();
    outline.extend(bezier_pts(p0, Vec2::new(6.4, 7.9), Vec2::new(8.2, 1.4), Vec2::new(4.2, -3.3), 18));
    outline.extend(bezier_pts(Vec2::new(4.2, -3.3), Vec2::new(1.1, -7.1), Vec2::new(-5.7, -6.5), Vec2::new(-6.6, -0.8), 18).into_iter().skip(1));
    outline.extend(bezier_pts(Vec2::new(-6.6, -0.8), Vec2::new(-7.2, 4.2), Vec2::new(-2.4, 7.5), Vec2::new(0.7, 7.4), 18).into_iter().skip(1));
    outline.extend(bezier_pts(Vec2::new(0.7, 7.4), Vec2::new(3.0, 7.3), Vec2::new(3.4, 9.9), Vec2::new(1.2, 10.0), 10).into_iter().skip(1));
    p.thread(ThreadKind::Cordonnet, &outline, true);
    // contorno interno
    let inner: Vec<Vec2> = outline.iter().map(|q| Vec2::new(q.x * 0.76, -0.5 + (q.y + 0.5) * 0.76)).collect();
    p.thread(ThreadKind::Motif, &inner, true);
    // espiral interna
    let mut sp = Vec::new();
    for i in 0..=70 {
        let t = i as f32 / 70.0;
        let a = t * TAU * 2.0;
        let r = 0.6 + t * 3.4;
        sp.push(Vec2::new(1.4 + r * a.cos(), 1.7 + r * a.sin()));
    }
    p.thread(ThreadKind::Motif, &sp, false);
    for (x, y) in [(-3.4, -2.2), (-2.0, 2.4), (1.6, 4.6), (3.2, -1.8)] {
        p.dot(Vec2::new(x, y), 0.42);
    }
    p.leaf(Vec2::new(-6.0, -6.0), 4.6, 1.3, -2.4, ThreadKind::Motif);
}

fn butterfly(p: &mut Pen) {
    // corpo e cabeça
    let body: Vec<Vec2> = (0..=20)
        .map(|i| {
            let t = i as f32 / 20.0;
            let a = t * TAU;
            Vec2::new(0.55 * a.sin(), -4.8 + 9.6 * t)
        })
        .collect();
    p.thread(ThreadKind::Cordonnet, &body, false);
    p.circle(ThreadKind::Cordonnet, Vec2::new(0.0, 5.4), 0.85, 14);
    // asas superiores, direita e esquerda
    for s in [-1.0f32, 1.0] {
        let mut w = Vec::new();
        w.extend(bezier_pts(Vec2::new(s * 0.7, 3.7), Vec2::new(s * 6.0, 9.2), Vec2::new(s * 10.2, 6.7), Vec2::new(s * 8.5, 2.1), 18));
        w.extend(bezier_pts(Vec2::new(s * 8.5, 2.1), Vec2::new(s * 7.5, 0.2), Vec2::new(s * 3.0, 0.4), Vec2::new(s * 1.0, 1.4), 14).into_iter().skip(1));
        p.thread(ThreadKind::Cordonnet, &w, true);
        // asas inferiores
        let mut l = Vec::new();
        l.extend(bezier_pts(Vec2::new(s * 0.8, -1.0), Vec2::new(s * 5.6, -1.8), Vec2::new(s * 8.1, -4.4), Vec2::new(s * 6.1, -7.4), 16));
        l.extend(bezier_pts(Vec2::new(s * 6.1, -7.4), Vec2::new(s * 4.2, -9.4), Vec2::new(s * 1.2, -7.9), Vec2::new(s * 0.6, -5.6), 14).into_iter().skip(1));
        p.thread(ThreadKind::Cordonnet, &l, true);
        // nervuras e manchas
        p.line(ThreadKind::Motif, Vec2::new(s * 1.0, 2.4), Vec2::new(s * 7.2, 5.4));
        p.line(ThreadKind::Motif, Vec2::new(s * 1.0, 1.6), Vec2::new(s * 6.6, 1.2));
        p.circle(ThreadKind::Motif, Vec2::new(s * 5.5, 4.8), 1.15, 14);
        p.circle(ThreadKind::Motif, Vec2::new(s * 4.7, -5.0), 0.82, 12);
        p.dot(Vec2::new(s * 6.9, 3.1), 0.34);
        // antenas
        let mut ant = Vec::new();
        ant.extend(bezier_pts(Vec2::new(s * 0.3, 6.0), Vec2::new(s * 1.6, 7.6), Vec2::new(s * 3.0, 8.0), Vec2::new(s * 3.4, 9.0), 10));
        p.thread(ThreadKind::Motif, &ant, false);
        p.dot(Vec2::new(s * 3.4, 9.0), 0.26);
    }
}

fn fleur(p: &mut Pen) {
    p.petal(ThreadKind::Cordonnet, 8.6, 2.8, PI);
    p.petal(ThreadKind::Cordonnet, 7.2, 2.5, PI - 0.65);
    p.petal(ThreadKind::Cordonnet, 7.2, 2.5, PI + 0.65);
    p.thread(ThreadKind::Motif, &[Vec2::new(-4.3, -1.4), Vec2::new(4.3, -1.4)], false);
    p.thread(ThreadKind::Motif, &[Vec2::new(-3.4, -3.0), Vec2::new(3.4, -3.0)], false);
    p.petal(ThreadKind::Motif, 5.0, 1.5, 0.0);
    for k in 0..3 {
        let x = -1.4 + k as f32 * 1.4;
        p.thread(ThreadKind::Motif, &[Vec2::new(x, 2.0), Vec2::new(x * 1.4, 4.4)], false);
        p.dot(Vec2::new(x * 1.4, 4.4), 0.30);
    }
    p.thread(ThreadKind::Motif, &[Vec2::new(0.0, -3.0), Vec2::new(0.0, -8.0)], false);
    p.leaf(Vec2::new(0.0, -5.0), 3.6, 1.0, 0.65, ThreadKind::Motif);
    p.leaf(Vec2::new(0.0, -5.8), 3.6, 1.0, -0.65, ThreadKind::Motif);
}

/* ────────────────────────────── o rapport ─────────────────────────────── */

fn placements(spec: &LaceSpec) -> Vec<Placement> {
    let w = spec.width_mm;
    let h = spec.height_mm;
    let cell = (40.0 * spec.motif_scale).clamp(18.0, 110.0);
    let cols = (w / cell).round().max(1.0) as u32;
    let rows = (h / (cell * 1.12)).round().max(1.0) as u32;
    let mut out = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            let r1 = hash3(spec.seed, col, row);
            let r2 = hash3(spec.seed ^ 0x51ed_2701, col, row);
            let r3 = hash3(spec.seed ^ 0x9e37_79b9, col, row);
            let jx = (r1 - 0.5) * 0.30 * spec.humanize;
            let jy = (r2 - 0.5) * 0.26 * spec.humanize;
            let x = ((col as f32 + 0.5 + jx) / cols as f32) * w;
            let y = ((row as f32 + 0.5 + jy) / rows as f32) * h;
            let mut rot = (r3 - 0.5) * 1.0 * spec.humanize;
            if (row + col) % 3 == 0 {
                rot += PI;
            }
            let size = 18.0 * spec.motif_scale * (0.86 + 0.28 * hash3(spec.seed ^ 0xa5a5_5a5a, col, row));
            out.push(Placement { center: Vec2::new(x, y), size, rot, kind: spec.motif });
        }
    }
    // ramos de preenchimento nas encruzilhadas
    if spec.density > 0.28 && spec.style != Style::Eyelet {
        let fill = ((spec.density - 0.28) / 0.72).clamp(0.0, 1.0);
        for row in 0..rows.saturating_sub(1) {
            for col in 0..cols.saturating_sub(1) {
                let r = hash3(spec.seed ^ 0x1234_5678, col, row);
                if r > fill * 0.92 + 0.05 {
                    continue;
                }
                let x = (col as f32 + 1.0) / cols as f32 * w;
                let y = (row as f32 + 1.0) / rows as f32 * h;
                let jx = (hash3(spec.seed ^ 0x7777, col, row) - 0.5) * 5.0 * spec.humanize;
                let jy = (hash3(spec.seed ^ 0x8888, col, row) - 0.5) * 5.0 * spec.humanize;
                out.push(Placement { center: Vec2::new(x + jx, y + jy), size: 7.0 * spec.motif_scale, rot: hash3(spec.seed ^ 0x9999, col, row) * TAU, kind: Motif::Daisy });
            }
        }
    }
    out
}

fn draw_borders(spec: &LaceSpec, out: &mut Vec<Thread2>) {
    let w = spec.width_mm;
    let h = spec.height_mm;
    let target = (13.0 * spec.motif_scale).clamp(9.0, 22.0);
    let segments = (w / target).round().max(1.0);
    let scallop = w / segments;
    let r = scallop * 0.34;
    let n = segments as u32;
    for (edge, dir) in [(0.0f32, -1.0f32), (h, 1.0f32)] {
        // fio reto de base, no limite do pano
        out.push(Thread2 { kind: ThreadKind::Motif, pts: vec![Vec2::new(0.0, edge), Vec2::new(w, edge)], closed: false });
        for i in 0..n {
            let x0 = i as f32 * scallop;
            let mid = x0 + scallop * 0.5;
            let mut arc = Vec::new();
            for k in 0..=18 {
                let t = PI * k as f32 / 18.0;
                arc.push(Vec2::new(mid + r * t.cos(), edge + dir * r * t.sin()));
            }
            out.push(Thread2 { kind: ThreadKind::Cordonnet, pts: arc, closed: false });
            // picô no alto de cada arco
            out.push(Thread2 {
                kind: ThreadKind::Picot,
                pts: (0..10).map(|k| Vec2::new(mid + 0.75 * (TAU * k as f32 / 10.0).cos(), edge + dir * (r + 0.75) + 0.55 * (TAU * k as f32 / 10.0).sin())).collect(),
                closed: true,
            });
            if spec.picot {
                for t in [0.26f32, 0.5, 0.74] {
                    let a = PI * t;
                    let px = mid + r * a.cos();
                    let py = edge + dir * r * a.sin();
                    out.push(Thread2 {
                        kind: ThreadKind::Picot,
                        pts: (0..8).map(|k| Vec2::new(px + 0.50 * (TAU * k as f32 / 8.0).cos(), py + 0.50 * (TAU * k as f32 / 8.0).sin())).collect(),
                        closed: true,
                    });
                }
            }
            // ornamento da borda, dentro do pano
            let oc = Vec2::new(mid, edge - dir * 3.9);
            draw_border_ornament(spec, oc, 2.7 * spec.motif_scale.clamp(0.7, 1.4), out);
        }
        // segunda linha, dentro do pano
        let inset = 6.2;
        let y = edge - dir * inset;
        out.push(Thread2 { kind: ThreadKind::Motif, pts: vec![Vec2::new(0.0, y), Vec2::new(w, y)], closed: false });
        let step = scallop * 0.5;
        let mut x = step;
        while x < w - 0.5 {
            out.push(Thread2 { kind: ThreadKind::Motif, pts: vec![Vec2::new(x, y), Vec2::new(x, edge)], closed: false });
            x += step;
        }
    }
}

fn draw_border_ornament(spec: &LaceSpec, c: Vec2, size: f32, out: &mut Vec<Thread2>) {
    let mut p = Pen::new(out, c, size, 0.0);
    match spec.style {
        Style::Chantilly | Style::Alencon => {
            for k in 0..5 {
                p.petal(ThreadKind::Cordonnet, 7.5, 2.0, k as f32 * TAU / 5.0 + 0.3);
            }
            p.circle(ThreadKind::Motif, Vec2::new(0.0, 0.0), 2.1, 16);
            p.circle(ThreadKind::Motif, Vec2::new(0.0, 0.0), 0.8, 9);
            p.leaf(Vec2::new(-1.8, -1.2), 3.4, 0.9, -2.2, ThreadKind::Motif);
            p.leaf(Vec2::new(1.8, -1.2), 3.4, 0.9, 2.2, ThreadKind::Motif);
            if spec.style == Style::Alencon {
                p.circle(ThreadKind::Motif, Vec2::new(0.0, 0.0), 6.7, 26);
            }
        }
        Style::Guipure => {
            p.circle(ThreadKind::Cordonnet, Vec2::new(0.0, 0.0), 6.6, 26);
            p.circle(ThreadKind::Motif, Vec2::new(0.0, 0.0), 3.1, 16);
            for k in 0..4 {
                let a = k as f32 * TAU / 4.0;
                p.circle(ThreadKind::Motif, Vec2::new(4.6 * a.cos(), 4.6 * a.sin()), 0.65, 8);
            }
        }
        Style::Cluny => {
            p.thread(ThreadKind::Cordonnet, &[Vec2::new(0.0, 6.6), Vec2::new(6.0, 0.0), Vec2::new(0.0, -6.6), Vec2::new(-6.0, 0.0)], true);
            p.circle(ThreadKind::Motif, Vec2::new(0.0, 0.0), 2.4, 14);
            p.circle(ThreadKind::Motif, Vec2::new(0.0, 0.0), 0.7, 8);
        }
        Style::Crochet => {
            p.circle(ThreadKind::Cordonnet, Vec2::new(0.0, 0.0), 5.6, 24);
            p.circle(ThreadKind::Motif, Vec2::new(0.0, 0.0), 2.9, 16);
            p.circle(ThreadKind::Motif, Vec2::new(0.0, 0.0), 0.9, 8);
        }
        Style::Eyelet | Style::PointEsprit => {
            p.circle(ThreadKind::Cordonnet, Vec2::new(0.0, 0.0), 4.6, 20);
            for k in 0..3 {
                let a = k as f32 * TAU / 3.0;
                p.dot(Vec2::new(2.4 * a.cos(), 2.4 * a.sin()), 0.55);
            }
        }
    }
}

fn draw_ground(spec: &LaceSpec, out: &mut Vec<Thread2>) {
    let w = spec.width_mm;
    let h = spec.height_mm;
    let step = spec.ground_step_mm;
    match spec.ground {
        Ground::HexNet => {
            let r = step / 1.732_050_8;
            let dx = 1.5 * r;
            let dy = 1.732_050_8 * r;
            let cols = (w / dx).ceil() as i32 + 2;
            let rows = (h / dy).ceil() as i32 + 2;
            let mut seen: HashSet<(i64, i64, i64, i64)> = HashSet::new();
            for j in -1..=rows {
                for i in -1..=cols {
                    let cx = i as f32 * dx;
                    let cy = j as f32 * dy + if i & 1 == 0 { 0.0 } else { dy * 0.5 };
                    for k in 0..6 {
                        let a = Vec2::new(cx + r * (TAU * k as f32 / 6.0).cos(), cy + r * (TAU * k as f32 / 6.0).sin());
                        let b = Vec2::new(cx + r * (TAU * (k + 1) as f32 / 6.0).cos(), cy + r * (TAU * (k + 1) as f32 / 6.0).sin());
                        let Some((a, b)) = clip_segment(a, b, w, h) else { continue };
                        let ka = ((a.x * 100.0).round() as i64, (a.y * 100.0).round() as i64);
                        let kb = ((b.x * 100.0).round() as i64, (b.y * 100.0).round() as i64);
                        let key = if ka <= kb { (ka.0, ka.1, kb.0, kb.1) } else { (kb.0, kb.1, ka.0, ka.1) };
                        if seen.insert(key) {
                            out.push(Thread2 { kind: ThreadKind::Ground, pts: vec![a, b], closed: false });
                        }
                    }
                }
            }
        }
        Ground::DiamondNet => {
            let mut c = -h;
            while c <= w {
                if let Some((a, b)) = clip_segment(Vec2::new(c, 0.0), Vec2::new(c + h, h), w, h) {
                    out.push(Thread2 { kind: ThreadKind::Ground, pts: vec![a, b], closed: false });
                }
                if let Some((a, b)) = clip_segment(Vec2::new(c, h), Vec2::new(c + h, 0.0), w, h) {
                    out.push(Thread2 { kind: ThreadKind::Ground, pts: vec![a, b], closed: false });
                }
                c += step;
            }
        }
        Ground::SquareNet => {
            let mut x = 0.0;
            while x <= w {
                out.push(Thread2 { kind: ThreadKind::Ground, pts: vec![Vec2::new(x, 0.0), Vec2::new(x, h)], closed: false });
                x += step;
            }
            let mut y = 0.0;
            while y <= h {
                out.push(Thread2 { kind: ThreadKind::Ground, pts: vec![Vec2::new(0.0, y), Vec2::new(w, y)], closed: false });
                y += step;
            }
        }
        Ground::Chain => {
            let mut row = 0;
            let mut y = 0.0;
            while y <= h - step * 0.35 {
                let mut x = if row % 2 == 0 { 0.0 } else { step * 0.5 };
                while x + step <= w + 0.01 {
                    let mut pts = Vec::new();
                    for k in 0..=10 {
                        let t = PI * k as f32 / 10.0;
                        pts.push(Vec2::new(x + step * 0.5 * (1.0 - t.cos()), y + step * 0.34 * t.sin()));
                    }
                    out.push(Thread2 { kind: ThreadKind::Ground, pts, closed: false });
                    let mut pts2 = Vec::new();
                    for k in 0..=10 {
                        let t = PI * k as f32 / 10.0;
                        pts2.push(Vec2::new(x + step * 0.5 + step * 0.5 * t.cos(), y + step * 0.34 * t.sin()));
                    }
                    out.push(Thread2 { kind: ThreadKind::Ground, pts: pts2, closed: false });
                    x += step;
                }
                y += step * 0.78;
                row += 1;
            }
        }
        Ground::Dots => {
            let dx = step;
            let dy = step * 0.866;
            let mut j = 0;
            let mut y = 0.0;
            while y <= h {
                let mut x = if j % 2 == 0 { 0.0 } else { dx * 0.5 };
                while x <= w {
                    out.push(Thread2 { kind: ThreadKind::Ground, pts: (0..10).map(|k| Vec2::new(x + 0.62 * (TAU * k as f32 / 10.0).cos(), y + 0.62 * (TAU * k as f32 / 10.0).sin())).collect(), closed: true });
                    x += dx;
                }
                y += dy;
                j += 1;
            }
        }
        Ground::Bars | Ground::None => {}
    }
}

fn draw_bars(spec: &LaceSpec, pat: &mut Pattern) {
    if spec.ground != Ground::Bars {
        return;
    }
    let mut links: HashSet<(usize, usize)> = HashSet::new();
    let mut degree = vec![0usize; pat.placements.len()];
    for i in 0..pat.placements.len() {
        let mut cands: Vec<(f32, usize)> = Vec::new();
        for j in 0..pat.placements.len() {
            if i == j {
                continue;
            }
            let a = pat.placements[i];
            let b = pat.placements[j];
            let d = a.center.sub(b.center).len();
            if d < (a.size + b.size) * 1.65 + 4.0 {
                cands.push((d, j));
            }
        }
        cands.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for (_, j) in cands {
            if degree[i] >= 3 && degree[j] >= 3 {
                continue;
            }
            let key = if i < j { (i, j) } else { (j, i) };
            if !links.insert(key) {
                continue;
            }
            degree[i] += 1;
            degree[j] += 1;
            let a = pat.placements[i];
            let b = pat.placements[j];
            let dir = b.center.sub(a.center).normalized();
            let pa = a.center.add(dir.mul(a.size * 0.78));
            let pb = b.center.sub(dir.mul(b.size * 0.78));
            let mid = pa.add(pb).mul(0.5);
            let perp = Vec2::new(-dir.y, dir.x);
            let bend = (hash3(spec.seed, i as u32, j as u32) - 0.5) * pa.sub(pb).len() * 0.15;
            let ctrl = mid.add(perp.mul(bend));
            let pts: Vec<Vec2> = (0..=14).map(|k| {
                let t = k as f32 / 14.0;
                let u = 1.0 - t;
                pa.mul(u * u).add(ctrl.mul(2.0 * u * t)).add(pb.mul(t * t))
            }).collect();
            pat.threads.push(Thread2 { kind: ThreadKind::Bar, pts, closed: false });
            if spec.picot {
                let ring: Vec<Vec2> = (0..10).map(|k| Vec2::new(mid.x + 0.95 * (TAU * k as f32 / 10.0).cos(), mid.y + 0.95 * (TAU * k as f32 / 10.0).sin())).collect();
                pat.threads.push(Thread2 { kind: ThreadKind::Picot, pts: ring, closed: true });
            }
            if degree[i] >= 3 || degree[j] >= 3 {
                break;
            }
        }
    }
}

/* ────────────────────────────── eyelet ────────────────────────────────── */

#[derive(Clone, Copy, Debug)]
pub struct Hole {
    pub center: Vec2,
    pub radius: f32,
}

pub fn eyelet_holes(spec: &LaceSpec) -> Vec<Hole> {
    if spec.style != Style::Eyelet {
        return Vec::new();
    }
    let spacing = (spec.ground_step_mm * 1.55).clamp(14.0, 34.0);
    let radius = spacing * 0.31;
    let mut out = Vec::new();
    let mut row = 0;
    let mut y = spacing * 0.8;
    while y < spec.height_mm - spacing * 0.4 {
        let mut x = if row % 2 == 0 { spacing * 0.8 } else { spacing * 1.3 };
        while x < spec.width_mm - spacing * 0.4 {
            out.push(Hole { center: Vec2::new(x + (hash3(spec.seed ^ 0xabc0, row, (x * 10.0) as u32) - 0.5) * 1.2 * spec.humanize, y), radius });
            x += spacing;
        }
        y += spacing * 0.88;
        row += 1;
    }
    out
}

fn draw_eyelet(spec: &LaceSpec, pat: &mut Pattern) {
    for h in eyelet_holes(spec) {
        let outer = h.radius * 1.12;
        pat.threads.push(Thread2 {
            kind: ThreadKind::HoleRing,
            pts: (0..32).map(|k| Vec2::new(h.center.x + outer * (TAU * k as f32 / 32.0).cos(), h.center.y + outer * (TAU * k as f32 / 32.0).sin())).collect(),
            closed: true,
        });
        pat.threads.push(Thread2 {
            kind: ThreadKind::Motif,
            pts: (0..28).map(|k| Vec2::new(h.center.x + h.radius * 0.92 * (TAU * k as f32 / 28.0).cos(), h.center.y + h.radius * 0.92 * (TAU * k as f32 / 28.0).sin())).collect(),
            closed: true,
        });
        for k in 0..18 {
            let a = TAU * k as f32 / 18.0;
            let (s, c) = a.sin_cos();
            pat.threads.push(Thread2 {
                kind: ThreadKind::Stitch,
                pts: vec![Vec2::new(h.center.x + h.radius * 0.94 * c, h.center.y + h.radius * 0.94 * s), Vec2::new(h.center.x + outer * 1.04 * c, h.center.y + outer * 1.04 * s)],
                closed: false,
            });
        }
        // quatro pontos de sombra em volta da ilha
        for k in 0..4 {
            let a = TAU * k as f32 / 4.0 + 0.4;
            let c = Vec2::new(h.center.x + outer * 1.55 * a.cos(), h.center.y + outer * 1.55 * a.sin());
            pat.threads.push(Thread2 { kind: ThreadKind::Picot, pts: (0..8).map(|q| Vec2::new(c.x + 0.42 * (TAU * q as f32 / 8.0).cos(), c.y + 0.42 * (TAU * q as f32 / 8.0).sin())).collect(), closed: true });
        }
    }
}

/* ──────────────────────────── o rapport final ────────────────────────── */

pub fn generate(spec: &LaceSpec) -> Pattern {
    let spec = spec.safe();
    let mut pat = Pattern::default();
    if spec.style == Style::Eyelet {
        draw_eyelet(&spec, &mut pat);
    } else {
        let placements = placements(&spec);
        pat.motifs = placements.iter().filter(|p| p.size > 8.0).count();
        pat.placements = placements.clone();
        for p in &placements {
            draw_motif(p.kind, p.center, p.size, p.rot, &mut pat.threads, &spec);
        }
        draw_ground(&spec, &mut pat.threads);
        draw_bars(&spec, &mut pat);
    }
    if spec.border && spec.style != Style::Eyelet {
        draw_borders(&spec, &mut pat.threads);
    }
    if spec.style == Style::Eyelet && spec.border {
        // uma borda de ilhas pequenas, como um bainha bordada
        let step = 13.0;
        let mut x = step * 0.7;
        while x < spec.width_mm {
            for y in [1.2, spec.height_mm - 1.2] {
                pat.threads.push(Thread2 {
                    kind: ThreadKind::HoleRing,
                    pts: (0..20).map(|k| Vec2::new(x + 3.4 * (TAU * k as f32 / 20.0).cos(), y + 3.4 * (TAU * k as f32 / 20.0).sin())).collect(),
                    closed: true,
                });
                pat.threads.push(Thread2 {
                    kind: ThreadKind::Stitch,
                    pts: (0..20).map(|k| Vec2::new(x + 4.1 * (TAU * k as f32 / 20.0).cos(), y + 4.1 * (TAU * k as f32 / 20.0).sin())).collect(),
                    closed: true,
                });
            }
            x += step;
        }
    }
    pat
}

/* ─────────────────────────────── o pano ──────────────────────────────── */

fn wave(x: f32, fabric: Fabric) -> f32 {
    let p = match fabric {
        Fabric::Chiffon => 0.80,
        Fabric::Silk => 0.90,
        Fabric::Tulle => 1.20,
        Fabric::Organza => 1.10,
        Fabric::Velvet => 0.86,
        Fabric::Crepe => 0.96,
        Fabric::Cotton => 1.00,
    };
    x.signum() * x.abs().powf(p)
}

/// A superfície do pano num ponto (u,v) do rapport, em milímetros.
pub fn drape_point(spec: &LaceSpec, u: f32, v: f32) -> Vec3 {
    let w = spec.width_mm;
    let h = spec.height_mm;
    let x0 = (u - 0.5) * w;
    let y0 = (v - 0.5) * h;
    let amp = spec.fold_amp_mm;
    let freq = spec.fold_freq.max(0.2);
    let phase = (spec.seed % 997) as f32 / 997.0 * TAU * 0.31;
    let f = spec.fabric;
    match spec.drape {
        Drape::Flat => Vec3::new(x0, y0, 0.0),
        Drape::Curtain => {
            let depth = 0.28 + 0.72 * (1.0 - v);
            let a = freq * TAU * u + phase + spec.twist * (1.0 - v) * 1.7;
            let z = amp * depth * wave(a.sin(), f);
            let y = y0 - 0.16 * amp * (1.0 - v) * wave(a.sin(), f).abs();
            let x = x0 + 0.10 * amp * (freq * PI * u + phase * 0.7).sin() * (1.0 - v);
            Vec3::new(x, y, z)
        }
        Drape::Gravity => {
            let s = u * 2.0 - 1.0;
            let belly = (1.0 - s * s).max(0.0);
            let a = freq * TAU * u + phase + spec.twist * v * 1.2;
            let z = amp * (0.30 + 0.70 * (1.0 - v)) * wave(a.sin(), f) + spec.sag_mm * 0.82 * belly * (1.0 - v).max(0.0).powf(1.35);
            let y = y0 - spec.sag_mm * 0.30 * belly;
            Vec3::new(x0, y, z)
        }
        Drape::Ripple => {
            let dx = (u - 0.5) * w;
            let dy = (v - 0.45) * h;
            let r = (dx * dx + dy * dy).sqrt() / w.max(h);
            let z = amp * wave((freq * TAU * r * 2.0 + phase).sin(), f) * (-2.4 * r).exp() + spec.sag_mm * 0.16 * (1.0 - v);
            Vec3::new(x0, y0, z)
        }
        Drape::Wind => {
            let z = amp * 0.68 * (freq * TAU * (u * 1.18 + v * 0.34) + phase).sin()
                + amp * 0.34 * (freq * TAU * 2.15 * (u * 0.42 - v * 0.88) + phase * 1.7).sin();
            let x = x0 + amp * 0.24 * (freq * TAU * v + phase * 0.5).sin();
            let y = y0 - amp * 0.07 * (freq * TAU * u).cos();
            Vec3::new(x, y, z)
        }
        Drape::Body => {
            let wrap = spec.wrap_deg.to_radians().max(0.3);
            let radius = (w * 0.5) / (wrap * 0.5).sin().max(0.25);
            let ang = (u - 0.5) * wrap;
            let taper = 1.0 - 0.10 * ((v - 0.5) * PI).cos();
            let fold = amp * 0.30 * wave((freq * TAU * u + phase).sin(), f) * (0.45 + 0.55 * v);
            let x = radius * ang.sin() * taper;
            let z = radius * (ang.cos() - 1.0) * taper + fold;
            let y = y0 - spec.sag_mm * 0.10 * (1.0 - (u * 2.0 - 1.0).abs()) * (1.0 - v);
            Vec3::new(x, y, z)
        }
        Drape::Scrunch => {
            let g = v.max(0.0).powf(2.1);
            let a = freq * TAU * u + phase + spec.twist * (1.0 - v) * 2.4;
            let z = amp * (0.22 + 0.88 * g) * wave(a.sin(), f);
            let x = x0 * (1.0 - 0.10 * g);
            let y = y0 - amp * 0.13 * g - spec.sag_mm * 0.14 * (1.0 - v);
            Vec3::new(x, y, z)
        }
    }
}

pub fn drape_normal(spec: &LaceSpec, u: f32, v: f32) -> Vec3 {
    let e = 0.0015;
    let du = drape_point(spec, u + e, v).sub(drape_point(spec, u - e, v));
    let dv = drape_point(spec, u, v + e).sub(drape_point(spec, u, v - e));
    let n = du.cross(dv).normalized();
    if n.len() < 0.5 {
        Vec3::new(0.0, 0.0, 1.0)
    } else {
        n
    }
}

#[derive(Clone, Debug)]
pub struct Cloth {
    pub nu: usize,
    pub nv: usize,
    pub verts: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub faces: Vec<[u32; 4]>,
    pub holes: Vec<Hole>,
}

impl Cloth {
    pub fn build(spec: &LaceSpec) -> Cloth {
        let eyelet = spec.style == Style::Eyelet;
        let nu = if eyelet { spec.drape_res.max(96) } else { spec.drape_res.max(10) } as usize;
        let nv = (nu as f32 * spec.height_mm / spec.width_mm).round().clamp(12.0, 130.0) as usize;
        let holes = eyelet_holes(spec);
        let mut verts = Vec::with_capacity((nu + 1) * (nv + 1));
        let mut normals = Vec::with_capacity((nu + 1) * (nv + 1));
        for j in 0..=nv {
            let v = j as f32 / nv as f32;
            for i in 0..=nu {
                let u = i as f32 / nu as f32;
                verts.push(drape_point(spec, u, v));
                normals.push(drape_normal(spec, u, v));
            }
        }
        let mut faces = Vec::new();
        for j in 0..nv {
            for i in 0..nu {
                if eyelet {
                    let u = (i as f32 + 0.5) / nu as f32;
                    let v = (j as f32 + 0.5) / nv as f32;
                    let x = u * spec.width_mm;
                    let y = v * spec.height_mm;
                    if holes.iter().any(|h| (h.center.sub(Vec2::new(x, y))).len() < h.radius * 0.96) {
                        continue;
                    }
                }
                let a = (j * (nu + 1) + i) as u32;
                faces.push([a, a + 1, a + (nu + 1) as u32 + 1, a + (nu + 1) as u32]);
            }
        }
        Cloth { nu, nv, verts, normals, faces, holes }
    }

    pub fn surface(&self, u: f32, v: f32) -> Vec3 {
        // bilinear only for tests; the authoritative point is `drape_point`.
        let u = u.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        let x = (u * self.nu as f32).min(self.nu as f32 - 1e-4);
        let y = (v * self.nv as f32).min(self.nv as f32 - 1e-4);
        let i = x.floor() as usize;
        let j = y.floor() as usize;
        let fx = x - i as f32;
        let fy = y - j as f32;
        let p = |ii: usize, jj: usize| self.verts[jj * (self.nu + 1) + ii];
        let a = p(i, j).lerp(p(i + 1, j), fx);
        let b = p(i, j + 1).lerp(p(i + 1, j + 1), fx);
        a.lerp(b, fy)
    }
}

/* ──────────────────────────── os fios no espaço ──────────────────────── */

#[derive(Clone, Debug)]
pub struct Thread3 {
    pub kind: ThreadKind,
    pub pts: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<[f32; 2]>,
    pub closed: bool,
    pub radius: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub threads: usize,
    pub motifs: usize,
    pub points: usize,
    pub length_mm: f32,
    pub cloth_faces: usize,
    pub holes: usize,
    pub triangles: usize,
    pub build_ms: f32,
}

#[derive(Clone, Debug)]
pub struct LaceDoc {
    pub spec: LaceSpec,
    pub pattern: Pattern,
    pub cloth: Cloth,
    pub threads: Vec<Thread3>,
    pub stats: Stats,
}

fn resample(pts: &[Vec2], closed: bool, step: f32) -> Vec<Vec2> {
    let n = pts.len();
    if n < 2 {
        return pts.to_vec();
    }
    let mut out = Vec::new();
    let lim = if closed { n } else { n - 1 };
    for i in 0..lim {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let d = b.sub(a);
        let len = d.len();
        if len < 1e-4 {
            continue;
        }
        let k = (len / step).ceil().max(1.0) as usize;
        for j in 0..k {
            out.push(a.add(d.mul(j as f32 / k as f32)));
        }
    }
    if !closed {
        if let Some(last) = pts.last() {
            out.push(*last);
        }
    }
    out
}

impl LaceDoc {
    pub fn build(spec: &LaceSpec) -> LaceDoc {
        let t0 = std::time::Instant::now();
        let spec = spec.safe();
        let pattern = generate(&spec);
        let cloth = Cloth::build(&spec);
        let mut threads = Vec::with_capacity(pattern.threads.len());
        let step = (spec.thread_mm * 7.5).clamp(1.1, 3.2);
        for t in &pattern.threads {
            let pts2 = resample(&t.pts, t.closed, step);
            if pts2.len() < 2 {
                continue;
            }
            let mut pts = Vec::with_capacity(pts2.len());
            let mut normals = Vec::with_capacity(pts2.len());
            let mut uvs = Vec::with_capacity(pts2.len());
            for p in &pts2 {
                let u = p.x / spec.width_mm;
                let v = p.y / spec.height_mm;
                pts.push(drape_point(&spec, u, v));
                normals.push(drape_normal(&spec, u, v));
                uvs.push([u, v]);
            }
            threads.push(Thread3 { kind: t.kind, pts, normals, uvs, closed: t.closed, radius: spec.thread_radius(t.kind).max(0.025) });
        }
        let points: usize = threads.iter().map(|t| t.pts.len()).sum();
        let mut triangles = cloth.faces.len() * 2;
        for t in &threads {
            let seg = if t.closed { t.pts.len() } else { t.pts.len().saturating_sub(1) };
            triangles += seg * spec.sides as usize * 2 + if t.closed { 0 } else { spec.sides as usize * 2 };
        }
        let stats = Stats {
            threads: pattern.threads.len(),
            motifs: pattern.motifs,
            points,
            length_mm: pattern.length_mm(),
            cloth_faces: cloth.faces.len(),
            holes: cloth.holes.len(),
            triangles,
            build_ms: t0.elapsed().as_secs_f32() * 1000.0,
        };
        LaceDoc { spec, pattern, cloth, threads, stats }
    }

    pub fn model(&self) -> LaceModel {
        let mut mesh = Mesh::default();
        let mut face_mat = Vec::new();
        // o pano primeiro: os fios passam por cima pelo z-buffer. Sem o pano, o
        // OBJ sai só com os fios, que é o que se quer ao vestir um personagem.
        if self.spec.show_cloth {
            for v in &self.cloth.verts {
                mesh.verts.push(*v);
            }
            for f in &self.cloth.faces {
                mesh.faces.push(f.to_vec());
                face_mat.push(Material::Cloth);
            }
        }
        for t in &self.threads {
            add_tube(&mut mesh, &mut face_mat, t, self.spec.sides.max(3) as usize);
        }
        LaceModel { mesh, face_mat, spec: self.spec.clone() }
    }

    pub fn recipe_json(&self) -> String {
        self.spec.recipe_json()
    }
}

fn add_tube(mesh: &mut Mesh, face_mat: &mut Vec<Material>, t: &Thread3, sides: usize) {
    let n = t.pts.len();
    if n < 2 {
        return;
    }
    let sides = sides.max(3);
    let mut rings: Vec<Vec<u32>> = Vec::with_capacity(n);
    for i in 0..n {
        let prev = if t.closed { (i + n - 1) % n } else { i.saturating_sub(1) };
        let next = if t.closed { (i + 1) % n } else { (i + 1).min(n - 1) };
        let tangent = t.pts[next].sub(t.pts[prev]).normalized();
        let mut normal = t.normals[i].sub(tangent.mul(t.normals[i].dot(tangent)));
        if normal.len() < 1e-5 {
            normal = Vec3::new(1.0, 0.0, 0.0).sub(tangent.mul(tangent.x));
        }
        let normal = normal.normalized();
        let binormal = tangent.cross(normal).normalized();
        let mut ring = Vec::with_capacity(sides);
        for s in 0..sides {
            let a = TAU * s as f32 / sides as f32;
            let p = t.pts[i].add(normal.mul(a.cos() * t.radius)).add(binormal.mul(a.sin() * t.radius));
            mesh.verts.push(p);
            ring.push((mesh.verts.len() - 1) as u32);
        }
        rings.push(ring);
    }
    let material = Material::from_thread(t.kind);
    let seg = if t.closed { n } else { n - 1 };
    for i in 0..seg {
        let j = (i + 1) % n;
        for s in 0..sides {
            let s2 = (s + 1) % sides;
            mesh.faces.push(vec![rings[i][s], rings[i][s2], rings[j][s2], rings[j][s]]);
            face_mat.push(material);
        }
    }
    if !t.closed {
        // tampas
        let c0 = mesh.verts.len() as u32;
        mesh.verts.push(t.pts[0]);
        for s in 0..sides {
            let s2 = (s + 1) % sides;
            mesh.faces.push(vec![c0, rings[0][s2], rings[0][s]]);
            face_mat.push(material);
        }
        let c1 = mesh.verts.len() as u32;
        mesh.verts.push(t.pts[n - 1]);
        for s in 0..sides {
            let s2 = (s + 1) % sides;
            mesh.faces.push(vec![c1, rings[n - 1][s], rings[n - 1][s2]]);
            face_mat.push(material);
        }
    }
}

/* ─────────────────────────────── matérias ────────────────────────────── */

pub fn rgb(c: [u8; 3]) -> [f32; 3] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
}

fn scale_color(c: [f32; 3], s: f32) -> [f32; 3] {
    [(c[0] * s).clamp(0.0, 1.0), (c[1] * s).clamp(0.0, 1.0), (c[2] * s).clamp(0.0, 1.0)]
}

fn mix_color(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub fn material_color(spec: &LaceSpec, m: Material) -> [f32; 3] {
    let t = rgb(spec.thread_color);
    let c = rgb(spec.cloth_color);
    match m {
        Material::Cloth => c,
        Material::Ground => mix_color(scale_color(t, 0.84), c, 0.16),
        Material::Motif => scale_color(t, 0.96),
        Material::Cordonnet => scale_color(t, 1.06),
        Material::Bar => scale_color(t, 0.92),
        Material::Picot => scale_color(t, 1.02),
        Material::Hole => scale_color(t, 0.98),
        Material::Stitch => scale_color(t, 0.90),
    }
}

fn css(c: [f32; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", (c[0] * 255.0).round().clamp(0.0, 255.0) as u8, (c[1] * 255.0).round().clamp(0.0, 255.0) as u8, (c[2] * 255.0).round().clamp(0.0, 255.0) as u8)
}

/* ──────────────────────────────── o OBJ ──────────────────────────────── */

#[derive(Clone, Debug)]
pub struct LaceModel {
    pub mesh: Mesh,
    pub face_mat: Vec<Material>,
    pub spec: LaceSpec,
}

impl LaceModel {
    pub fn to_obj(&self, name: &str) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "# techne — renda procedural");
        let _ = writeln!(s, "# estilo: {} · semente: {} · {:.1} × {:.1} mm", self.spec.style.label(), self.spec.seed, self.spec.width_mm, self.spec.height_mm);
        let _ = writeln!(s, "mtllib {name}.mtl");
        let _ = writeln!(s, "o {name}");
        for v in &self.mesh.verts {
            let _ = writeln!(s, "v {:.5} {:.5} {:.5}", v.x, v.y, v.z);
        }
        let mut current: Option<Material> = None;
        for (fi, f) in self.mesh.faces.iter().enumerate() {
            let m = self.face_mat.get(fi).copied().unwrap_or(Material::Cloth);
            if current != Some(m) {
                current = Some(m);
                let _ = writeln!(s, "g {}", m.id());
                let _ = writeln!(s, "usemtl {}", m.id());
            }
            s.push('f');
            for i in f {
                let _ = write!(s, " {}", i + 1);
            }
            s.push('\n');
        }
        s
    }

    pub fn to_mtl(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "# techne — materiais da renda");
        for m in Material::ALL {
            let c = material_color(&self.spec, m);
            let specular = if matches!(m, Material::Cloth) { self.spec.fabric.sheen() } else { 0.22 };
            let _ = writeln!(s, "\nnewmtl {}", m.id());
            let _ = writeln!(s, "Kd {:.4} {:.4} {:.4}", c[0], c[1], c[2]);
            let _ = writeln!(s, "Ka 0.16 0.16 0.16");
            let _ = writeln!(s, "Ks {:.3} {:.3} {:.3}", specular, specular, specular);
            let _ = writeln!(s, "Ns {:.1}", if matches!(m, Material::Cloth) { 18.0 + 60.0 * specular } else { 24.0 });
            let _ = writeln!(s, "d 1.0");
            let _ = writeln!(s, "illum 2");
        }
        s
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.mesh.bounds()
    }
}

/* ──────────────────────────────── o SVG ──────────────────────────────── */

pub fn to_svg(doc: &LaceDoc) -> String {
    let spec = &doc.spec;
    let w = spec.width_mm;
    let h = spec.height_mm;
    let margin = 12.0;
    let mut s = String::new();
    let _ = writeln!(s, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(s, r#"<svg xmlns="http://www.w3.org/2000/svg" width="{:.2}mm" height="{:.2}mm" viewBox="{:.2} {:.2} {:.2} {:.2}">"#, w + margin * 2.0, h + margin * 2.0, -margin, -margin, w + margin * 2.0, h + margin * 2.0);
    let _ = writeln!(s, "<title>renda {} — techne</title>", spec.style.label());
    let _ = writeln!(s, "<desc>{} · motivo {} · fundo {} · semente {}</desc>", spec.style.label(), spec.motif.label(), spec.ground.label(), spec.seed);
    // papel e pano: o SVG é uma folha de padrão, com tinta escura legível
    let paper = "#f7f4ec";
    let cloth_tint = css(mix_color(rgb(spec.cloth_color), [0.97, 0.95, 0.90], 0.86));
    let _ = writeln!(s, r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{paper}"/>"#, -margin, -margin, w + margin * 2.0, h + margin * 2.0);
    let _ = writeln!(s, r#"<rect x="0" y="0" width="{w:.3}" height="{h:.3}" fill="{cloth_tint}"/>"#);
    // borda do pano
    let _ = writeln!(s, r##"<rect x="0" y="0" width="{w:.3}" height="{h:.3}" fill="none" stroke="#9b9486" stroke-opacity="0.65" stroke-width="0.18"/>"##);
    for m in Material::ALL {
        if m == Material::Cloth {
            continue;
        }
        let threads: Vec<&Thread2> = doc.pattern.threads.iter().filter(|t| Material::from_thread(t.kind) == m).collect();
        if threads.is_empty() {
            continue;
        }
        let ink = mix_color(material_color(spec, m), [0.08, 0.075, 0.065], 0.72);
        let color = css(ink);
        let width = match m {
            Material::Ground => spec.thread_mm,
            Material::Motif => spec.thread_mm * 0.9,
            Material::Cordonnet => spec.cordonnet_mm,
            Material::Bar => spec.cordonnet_mm * 0.9,
            Material::Picot => spec.thread_mm * 0.85,
            Material::Hole => spec.cordonnet_mm * 0.95,
            Material::Stitch => spec.thread_mm * 0.7,
            Material::Cloth => 0.1,
        };
        let opacity = match m {
            Material::Ground => 0.55,
            Material::Stitch => 0.70,
            Material::Motif => 0.86,
            Material::Bar => 0.90,
            Material::Picot => 0.92,
            Material::Hole => 0.95,
            Material::Cordonnet | Material::Cloth => 1.0,
        };
        let _ = writeln!(s, r#"<g id="{}" fill="none" stroke="{}" stroke-width="{:.3}" stroke-opacity="{:.2}" stroke-linecap="round" stroke-linejoin="round">"#, m.id(), color, width.max(0.05), opacity);
        for t in threads {
            if t.pts.len() < 2 {
                continue;
            }
            s.push_str("<path d=\"");
            for (i, p) in t.pts.iter().enumerate() {
                if i == 0 {
                    let _ = write!(s, "M{:.3} {:.3}", p.x, p.y);
                } else {
                    let _ = write!(s, " L{:.3} {:.3}", p.x, p.y);
                }
            }
            if t.closed {
                s.push('Z');
            }
            s.push_str("\"/>\n");
        }
        let _ = writeln!(s, "</g>");
    }
    let _ = writeln!(s, "</svg>");
    s
}

/* ──────────────────────────────── o PNG ──────────────────────────────── */

impl LaceDoc {
    /// Uma prévia de estúdio, com o pano e os fios em suas cores.
    pub fn render_preview(&self, width: u32, height: u32) -> Vec<u8> {
        let model = self.model();
        let (lo, hi) = model.bounds();
        let center = lo.add(hi).mul(0.5);
        let size = hi.sub(lo).len().max(20.0);
        let cam = crate::raster::Camera {
            target: center,
            yaw: -0.28,
            pitch: 0.10,
            distance: size * 1.32,
            fov: 0.72,
        };
        let eye = center.add(Vec3::new(
            cam.distance * cam.pitch.cos() * cam.yaw.sin(),
            cam.distance * cam.pitch.sin(),
            cam.distance * cam.pitch.cos() * cam.yaw.cos(),
        ));
        let bg = [0.058, 0.063, 0.080];
        let bg_bottom = [0.105, 0.108, 0.128];
        let cloth_base = material_color(&self.spec, Material::Cloth);
        let cloth_veil = mix_color(cloth_base, bg, (1.0 - self.spec.fabric.opacity()) * 0.42);
        let sheen = self.spec.fabric.sheen();
        let colors: Vec<[f32; 3]> = model
            .face_mat
            .iter()
            .enumerate()
            .map(|(fi, m)| {
                let base = material_color(&self.spec, *m);
                if *m == Material::Cloth {
                    let n = model.mesh.face_normal(fi);
                    let c = model.mesh.face_centroid(fi);
                    let view = eye.sub(c).normalized();
                    let fresnel = (1.0 - n.dot(view).abs()).clamp(0.0, 1.0).powf(2.2);
                    let mut out = cloth_veil;
                    let s = sheen * fresnel * 0.72;
                    out[0] = (out[0] + s * 0.62).min(1.0);
                    out[1] = (out[1] + s * 0.58).min(1.0);
                    out[2] = (out[2] + s * 0.50).min(1.0);
                    out
                } else {
                    base
                }
            })
            .collect();
        let ss = if width * height <= 1_600_000 { 2 } else { 1 };
        let rw = width * ss;
        let rh = height * ss;
        let opts = crate::raster::Options {
            background: [bg[0], bg[1], bg[2], 1.0],
            background_bottom: Some(bg_bottom),
            grid: false,
            axes: false,
            wireframe: false,
            backface: false,
            selected_faces: HashSet::new(),
            base_color: [0.8, 0.8, 0.8],
            selected_color: [1.0, 1.0, 1.0],
            face_colors: Some(colors),
            light: crate::raster::Light {
                direction: Vec3::new(-0.45, 0.65, 0.62).normalized(),
                color: [1.0, 0.985, 0.96],
                ambient: 0.44,
            },
        };
        let rgba = crate::raster::render(&model.mesh, &cam, rw, rh, &opts);
        // redução 2×2: antisserrilhado para os fios finos
        let mut small = vec![0u8; (width * height * 4) as usize];
        for y in 0..height as usize {
            for x in 0..width as usize {
                let mut acc = [0u32; 4];
                for dy in 0..ss as usize {
                    for dx in 0..ss as usize {
                        let i = ((y * ss as usize + dy) * rw as usize + (x * ss as usize + dx)) * 4;
                        for k in 0..4 {
                            acc[k] += rgba[i + k] as u32;
                        }
                    }
                }
                let n = (ss * ss).max(1) as u32;
                let i = (y * width as usize + x) * 4;
                for k in 0..4 {
                    small[i + k] = (acc[k] / n) as u8;
                }
            }
        }
        // vinheta de estúdio
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        for y in 0..height as usize {
            for x in 0..width as usize {
                let dx = (x as f32 / w - 0.5) * 2.0;
                let dy = (y as f32 / h - 0.5) * 2.0;
                let r = (dx * dx + dy * dy).min(1.6);
                let f = 0.92 + 0.14 * (1.0 - r).max(0.0);
                let i = (y * width as usize + x) * 4;
                small[i] = (small[i] as f32 * f).clamp(0.0, 255.0) as u8;
                small[i + 1] = (small[i + 1] as f32 * f).clamp(0.0, 255.0) as u8;
                small[i + 2] = (small[i + 2] as f32 * f).clamp(0.0, 255.0) as u8;
            }
        }
        small
    }

    pub fn save_png(&self, path: &std::path::Path, width: u32, height: u32) -> Result<(), String> {
        let rgba = self.render_preview(width, height);
        image::save_buffer(path, &rgba, width, height, image::ColorType::Rgba8).map_err(|e| e.to_string())
    }
}

/* ─────────────────────────────── presets ─────────────────────────────── */

/// Paletas rápidas para o fio, do marfim ao grafite.
pub const THREAD_COLORS: [(&str, [u8; 3]); 6] = [
    ("marfim", [246, 239, 222]),
    ("branco", [252, 251, 247]),
    ("champanhe", [233, 210, 164]),
    ("rosé", [232, 191, 184]),
    ("azul", [196, 219, 229]),
    ("grafite", [54, 52, 58]),
];

pub const CLOTH_COLORS: [(&str, [u8; 3]); 6] = [
    ("ameixa", [35, 29, 42]),
    ("marinho", [24, 34, 48]),
    ("garrafa", [29, 43, 36]),
    ("areia", [201, 185, 156]),
    ("carvão", [26, 27, 30]),
    ("vinho", [56, 24, 30]),
];



/// Deforma a textura de renda para acompanhar uma dobra desenhada em 2D:
/// rotação e um deslocamento senoidal (a "dobra") antes da amostragem.
pub fn warp_pattern_2d(
    src: &[u8],
    sw: u32,
    sh: u32,
    out_w: u32,
    out_h: u32,
    rotation: f32,
    fold: f32,
    freq: f32,
    phase: f32,
) -> Vec<u8> {
    let mut out = vec![0u8; (out_w.max(1) * out_h.max(1) * 4) as usize];
    if sw == 0 || sh == 0 {
        return out;
    }
    let (sin_r, cos_r) = rotation.sin_cos();
    for y in 0..out_h {
        for x in 0..out_w {
            let u = (x as f32 + 0.5) / out_w as f32 - 0.5;
            let v = (y as f32 + 0.5) / out_h as f32 - 0.5;
            let mut uu = u * cos_r - v * sin_r;
            let mut vv = u * sin_r + v * cos_r;
            let wave = (vv * freq * TAU + phase).sin();
            uu += fold * wave;
            vv += fold * 0.35 * (uu * freq * TAU * 1.3 + phase * 0.7).cos();
            let sx = (uu + 0.5) * sw as f32;
            let sy = (vv + 0.5) * sh as f32;
            if sx < 0.0 || sy < 0.0 || sx >= sw as f32 || sy >= sh as f32 {
                continue;
            }
            let s = sample_rgba(src, sw, sh, sx, sy);
            let i = ((y * out_w + x) * 4) as usize;
            out[i] = (s[0] * 255.0) as u8;
            out[i + 1] = (s[1] * 255.0) as u8;
            out[i + 2] = (s[2] * 255.0) as u8;
            out[i + 3] = (s[3] * 255.0) as u8;
        }
    }
    out
}

/* ─────────────────── a renda como imagem 2D (com alfa) ────────────────── */

fn pattern_bounds(doc: &LaceDoc) -> (Vec2, Vec2) {
    let mut lo = Vec2::new(f32::MAX, f32::MAX);
    let mut hi = Vec2::new(f32::MIN, f32::MIN);
    for t in &doc.pattern.threads {
        for p in &t.pts {
            lo.x = lo.x.min(p.x);
            lo.y = lo.y.min(p.y);
            hi.x = hi.x.max(p.x);
            hi.y = hi.y.max(p.y);
        }
    }
    if lo.x == f32::MAX {
        (Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0))
    } else {
        (lo, hi)
    }
}

fn thread_alpha(kind: ThreadKind) -> u8 {
    match kind {
        ThreadKind::Ground => 145,
        ThreadKind::Stitch => 180,
        ThreadKind::Motif => 220,
        ThreadKind::Cordonnet => 255,
        ThreadKind::Bar => 230,
        ThreadKind::Picot => 235,
        ThreadKind::HoleRing => 242,
    }
}

/// Rasteriza o rapport plano sobre fundo transparente, pronto para ser
/// aplicado a um desenho (ou usado como textura/decal no 3D).
pub fn render_pattern_rgba(doc: &LaceDoc, max_w: u32, max_h: u32) -> (Vec<u8>, u32, u32) {
    let (lo, hi) = pattern_bounds(doc);
    let pad = 1.6;
    let span_w = (hi.x - lo.x + pad * 2.0).max(1.0);
    let span_h = (hi.y - lo.y + pad * 2.0).max(1.0);
    let max_w = max_w.max(8);
    let max_h = max_h.max(8);
    let scale = (max_w as f32 / span_w).min(max_h as f32 / span_h);
    let w = ((span_w * scale).ceil() as u32).max(2).min(max_w);
    let h = ((span_h * scale).ceil() as u32).max(2).min(max_h);
    let ox = (w as f32 - span_w * scale) * 0.5;
    let oy = (h as f32 - span_h * scale) * 0.5;
    let map = |p: Vec2| {
        (
            ox + (p.x - lo.x + pad) * scale,
            h as f32 - (oy + (p.y - lo.y + pad) * scale),
        )
    };
    let Some(mut pixmap) = Pixmap::new(w, h) else {
        return (vec![0; 4], 1, 1);
    };
    for t in &doc.pattern.threads {
        if t.pts.len() < 2 {
            continue;
        }
        let mut pb = PathBuilder::new();
        let (x0, y0) = map(t.pts[0]);
        pb.move_to(x0, y0);
        for q in t.pts.iter().skip(1) {
            let (x, y) = map(*q);
            pb.line_to(x, y);
        }
        if t.closed {
            pb.close();
        }
        let Some(path) = pb.finish() else { continue };
        let c = material_color(&doc.spec, Material::from_thread(t.kind));
        let mut paint = Paint::default();
        paint.set_color_rgba8(
            (c[0] * 255.0).clamp(0.0, 255.0) as u8,
            (c[1] * 255.0).clamp(0.0, 255.0) as u8,
            (c[2] * 255.0).clamp(0.0, 255.0) as u8,
            thread_alpha(t.kind),
        );
        paint.anti_alias = true;
        let stroke = Stroke {
            width: (doc.spec.thread_radius(t.kind) * 2.0 * scale).max(0.45),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            miter_limit: 4.0,
            dash: None,
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
    let mut rgba = pixmap.data().to_vec();
    // tiny-skia guarda alfa pré-multiplicado; o composto e o PNG querem reto.
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u32 * 255) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255) / a).min(255) as u8;
        }
    }
    (rgba, w, h)
}

/// Resolve um sistema 8×8 por eliminação de Gauss.
fn solve8(mut a: [[f64; 8]; 8], mut b: [f64; 8]) -> Option<[f64; 8]> {
    for col in 0..8 {
        let mut pivot = col;
        let mut best = a[col][col].abs();
        for r in col + 1..8 {
            if a[r][col].abs() > best {
                best = a[r][col].abs();
                pivot = r;
            }
        }
        if best < 1e-12 {
            return None;
        }
        if pivot != col {
            a.swap(col, pivot);
            b.swap(col, pivot);
        }
        let div = a[col][col];
        for k in col..8 {
            a[col][k] /= div;
        }
        b[col] /= div;
        for r in 0..8 {
            if r == col {
                continue;
            }
            let f = a[r][col];
            if f.abs() < 1e-15 {
                continue;
            }
            for k in col..8 {
                a[r][k] -= f * a[col][k];
            }
            b[r] -= f * b[col];
        }
    }
    Some(b)
}

/// Homografia que leva um ponto do destino (quad na arte) para a textura.
fn homography(dst: [[f64; 2]; 4], src: [[f64; 2]; 4]) -> Option<[f64; 9]> {
    let mut a = [[0.0f64; 8]; 8];
    let mut b = [0.0f64; 8];
    for i in 0..4 {
        let (x, y) = (dst[i][0], dst[i][1]);
        let (u, v) = (src[i][0], src[i][1]);
        a[i * 2] = [x, y, 1.0, 0.0, 0.0, 0.0, -x * u, -y * u];
        b[i * 2] = u;
        a[i * 2 + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -x * v, -y * v];
        b[i * 2 + 1] = v;
    }
    let s = solve8(a, b)?;
    Some([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7], 1.0])
}

fn sample_rgba(img: &[u8], w: u32, h: u32, u: f32, v: f32) -> [f32; 4] {
    let x = u.clamp(0.0, (w.saturating_sub(1)) as f32);
    let y = v.clamp(0.0, (h.saturating_sub(1)) as f32);
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(w.saturating_sub(1));
    let y1 = (y0 + 1).min(h.saturating_sub(1));
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let px = |xx: u32, yy: u32| {
        let i = ((yy * w + xx) * 4) as usize;
        [
            img[i] as f32 / 255.0,
            img[i + 1] as f32 / 255.0,
            img[i + 2] as f32 / 255.0,
            img[i + 3] as f32 / 255.0,
        ]
    };
    let a = px(x0, y0);
    let b = px(x1, y0);
    let c = px(x0, y1);
    let d = px(x1, y1);
    let mut out = [0.0; 4];
    for k in 0..4 {
        let top = a[k] + (b[k] - a[k]) * fx;
        let bot = c[k] + (d[k] - c[k]) * fx;
        out[k] = top + (bot - top) * fy;
    }
    out
}

/// Compõe a textura de renda num quadrilátero da arte (coordenadas em pixels).
/// `transparent = true` devolve só a sobreposição com alfa; `false` devolve o
/// desenho com a renda por cima.
pub fn composite_warped(
    background: &[u8],
    bw: u32,
    bh: u32,
    lace: &[u8],
    lw: u32,
    lh: u32,
    quad: &[[f32; 2]; 4],
    opacity: f32,
    transparent: bool,
) -> Vec<u8> {
    let mut out = if transparent {
        vec![0u8; (bw * bh * 4) as usize]
    } else {
        background.to_vec()
    };
    if bw == 0 || bh == 0 || lw == 0 || lh == 0 {
        return out;
    }
    let dst = quad.map(|q| [q[0] as f64, q[1] as f64]);
    let src = [[0.0, 0.0], [lw as f64, 0.0], [lw as f64, lh as f64], [0.0, lh as f64]];
    let Some(h) = homography(dst, src) else { return out };
    let opacity = opacity.clamp(0.0, 1.0);
    let minx = quad.iter().map(|q| q[0]).fold(f32::MAX, f32::min).floor().max(0.0) as u32;
    let miny = quad.iter().map(|q| q[1]).fold(f32::MAX, f32::min).floor().max(0.0) as u32;
    let maxx = quad.iter().map(|q| q[0]).fold(f32::MIN, f32::max).ceil().min(bw as f32 - 1.0) as u32;
    let maxy = quad.iter().map(|q| q[1]).fold(f32::MIN, f32::max).ceil().min(bh as f32 - 1.0) as u32;
    if minx > maxx || miny > maxy {
        return out;
    }
    for y in miny..=maxy {
        for x in minx..=maxx {
            let px = x as f64 + 0.5;
            let py = y as f64 + 0.5;
            let den = h[6] * px + h[7] * py + h[8];
            if den.abs() < 1e-9 {
                continue;
            }
            let u = (h[0] * px + h[1] * py + h[2]) / den;
            let v = (h[3] * px + h[4] * py + h[5]) / den;
            if u < 0.0 || v < 0.0 || u >= lw as f64 || v >= lh as f64 {
                continue;
            }
            let s = sample_rgba(lace, lw, lh, u as f32, v as f32);
            let a = (s[3] * opacity).clamp(0.0, 1.0);
            if a <= 0.002 {
                continue;
            }
            let i = ((y * bw + x) * 4) as usize;
            if transparent {
                out[i] = (s[0] * 255.0) as u8;
                out[i + 1] = (s[1] * 255.0) as u8;
                out[i + 2] = (s[2] * 255.0) as u8;
                out[i + 3] = (a * 255.0) as u8;
            } else {
                out[i] = ((s[0] * a + (out[i] as f32 / 255.0) * (1.0 - a)) * 255.0).clamp(0.0, 255.0) as u8;
                out[i + 1] = ((s[1] * a + (out[i + 1] as f32 / 255.0) * (1.0 - a)) * 255.0).clamp(0.0, 255.0) as u8;
                out[i + 2] = ((s[2] * a + (out[i + 2] as f32 / 255.0) * (1.0 - a)) * 255.0).clamp(0.0, 255.0) as u8;
                out[i + 3] = 255;
            }
        }
    }
    out
}

/// Só a renda deformada, sobre fundo transparente, para colar em qualquer app.
pub fn warp_lace_overlay(lace: &[u8], lw: u32, lh: u32, out_w: u32, out_h: u32, quad: &[[f32; 2]; 4], opacity: f32) -> Vec<u8> {
    composite_warped(&vec![0u8; (out_w * out_h * 4) as usize], out_w, out_h, lace, lw, lh, quad, opacity, true)
}

/// A renda composta sobre o desenho do personagem.
pub fn composite_on_drawing(bg: &[u8], bw: u32, bh: u32, lace: &[u8], lw: u32, lh: u32, quad: &[[f32; 2]; 4], opacity: f32) -> Vec<u8> {
    composite_warped(bg, bw, bh, lace, lw, lh, quad, opacity, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finite(v: Vec3) -> bool {
        v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
    }

    fn checksum(p: &Pattern) -> f64 {
        let mut s = 0.0f64;
        for t in &p.threads {
            for q in &t.pts {
                s += (q.x as f64 * 0.731 + q.y as f64 * 1.137) * (t.kind as i32 as f64 + 1.0);
            }
        }
        s
    }

    #[test]
    fn cada_estilo_gera_renda() {
        for style in Style::ALL {
            let spec = LaceSpec::preset(style);
            let doc = LaceDoc::build(&spec);
            assert!(doc.pattern.threads.len() > 24, "{}: {}", style.label(), doc.pattern.threads.len());
            assert!(doc.threads.len() > 10, "{}", style.label());
            assert!(doc.stats.points > 200, "{}: {}", style.label(), doc.stats.points);
            assert!(doc.stats.length_mm > 200.0, "{}: {}", style.label(), doc.stats.length_mm);
            assert!(doc.cloth.faces.len() > 100, "{}", style.label());
            for t in &doc.threads {
                assert!(t.pts.iter().all(|p| finite(*p)), "{} gerou NaN", style.label());
                assert!(t.radius > 0.0);
            }
        }
    }

    #[test]
    fn a_mesma_semente_da_o_mesmo_desenho() {
        let a = LaceSpec::preset(Style::Chantilly);
        let mut b = a.clone();
        b.seed = a.seed;
        let da = generate(&a);
        let db = generate(&b);
        assert!((checksum(&da) - checksum(&db)).abs() < 1e-6);
        b.seed = a.seed + 1;
        let dc = generate(&b);
        assert!((checksum(&da) - checksum(&dc)).abs() > 1.0, "a semente precisa mudar o desenho");
    }

    #[test]
    fn chantilly_tem_fundo_e_guipure_vive_de_barras() {
        let chantilly = LaceDoc::build(&LaceSpec::preset(Style::Chantilly));
        let guipure = LaceDoc::build(&LaceSpec::preset(Style::Guipure));
        assert!(chantilly.pattern.count(ThreadKind::Ground) > 500, "{}", chantilly.pattern.count(ThreadKind::Ground));
        assert_eq!(guipure.pattern.count(ThreadKind::Ground), 0);
        assert!(guipure.pattern.count(ThreadKind::Bar) > 3, "{}", guipure.pattern.count(ThreadKind::Bar));
        assert!(guipure.pattern.count(ThreadKind::Picot) > 3);
    }

    #[test]
    fn o_pano_plano_e_o_pano_dobrado_sao_diferentes() {
        let mut flat = LaceSpec::preset(Style::Chantilly);
        flat.drape = Drape::Flat;
        flat.fold_amp_mm = 30.0;
        let doc = LaceDoc::build(&flat);
        let (lo, hi) = doc.cloth.verts.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.z), b.max(v.z)));
        assert!(hi - lo < 1e-4, "plano: {}..{}", lo, hi);

        let mut curtain = flat.clone();
        curtain.drape = Drape::Curtain;
        curtain.fold_amp_mm = 24.0;
        let doc = LaceDoc::build(&curtain);
        let (lo, hi) = doc.cloth.verts.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.z), b.max(v.z)));
        assert!(hi - lo > 20.0, "dobra: {}..{}", lo, hi);
    }

    #[test]
    fn o_tecido_muda_o_caimento() {
        let mut spec = LaceSpec::preset(Style::Chantilly);
        spec.fabric = Fabric::Tulle;
        spec.apply_fabric_drape();
        let tulle = LaceDoc::build(&spec);
        spec.fabric = Fabric::Velvet;
        spec.apply_fabric_drape();
        let velvet = LaceDoc::build(&spec);
        let zr = |d: &LaceDoc| {
            d.cloth.verts.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.z), b.max(v.z)))
        };
        let (tlo, thi) = zr(&tulle);
        let (vlo, vhi) = zr(&velvet);
        assert!((vhi - vlo) > (thi - tlo) * 1.1, "veludo {} deve ter dobras mais fundas que tule {}", vhi - vlo, thi - tlo);
        assert!(tulle.spec.fold_freq > velvet.spec.fold_freq);
    }

    #[test]
    fn os_fios_ficam_sobre_a_superficie() {
        let spec = LaceSpec::preset(Style::Chantilly);
        let doc = LaceDoc::build(&spec);
        for t in &doc.threads {
            for (i, p) in t.pts.iter().enumerate() {
                let expected = drape_point(&spec, t.uvs[i][0], t.uvs[i][1]);
                assert!(p.sub(expected).len() < 0.01, "{:?} fora do pano", t.kind);
            }
            for n in &t.normals {
                assert!((n.len() - 1.0).abs() < 0.01);
            }
        }
    }

    #[test]
    fn o_obj_da_renda_volta_pelo_mesh() {
        let doc = LaceDoc::build(&LaceSpec::preset(Style::Chantilly));
        let model = doc.model();
        let obj = model.to_obj("renda");
        assert!(obj.contains("usemtl cordonnet"));
        assert!(obj.contains("mtllib renda.mtl"));
        let mtl = model.to_mtl();
        assert!(mtl.contains("newmtl cloth"));
        let back = Mesh::from_obj(&obj).unwrap();
        assert_eq!(back.verts.len(), model.mesh.verts.len());
        assert_eq!(back.faces.len(), model.mesh.faces.len());
        assert!(back.faces.len() > 10_000, "faces: {}", back.faces.len());
        let (lo, hi) = back.bounds();
        assert!(hi.x - lo.x > 100.0 && hi.y - lo.y > 150.0);
    }

    #[test]
    fn o_svg_tem_grupos_e_milimetros() {
        let doc = LaceDoc::build(&LaceSpec::preset(Style::Guipure));
        let svg = to_svg(&doc);
        assert!(svg.starts_with("<?xml"));
        assert!(svg.contains("width=\"174.00mm\""));
        assert!(svg.contains("<g id=\"bars\""));
        assert!(svg.contains("stroke-width="));
        assert!(svg.ends_with("</svg>\n"));
        assert!(!svg.contains("NaN"));
    }

    #[test]
    fn a_previa_png_tem_renda_visivel() {
        let doc = LaceDoc::build(&LaceSpec::preset(Style::Chantilly));
        let img = doc.render_preview(480, 360);
        assert_eq!(img.len(), 480 * 360 * 4);
        let non_bg = img.chunks_exact(4).filter(|p| p[0] > 30 || p[1] > 30 || p[2] > 30).count();
        assert!(non_bg > 8_000, "pixels de renda: {non_bg}");
        let light = img.chunks_exact(4).filter(|p| p[0] > 150 && p[1] > 140).count();
        assert!(light > 500, "fios claros: {light}");
    }

    #[test]
    fn eyelet_fura_o_pano() {
        let mut solid = LaceSpec::preset(Style::Chantilly);
        solid.drape = Drape::Flat;
        let doc_solid = LaceDoc::build(&solid);
        let eyelet = LaceSpec::preset(Style::Eyelet);
        let doc_eyelet = LaceDoc::build(&eyelet);
        assert!(doc_eyelet.cloth.holes.len() > 20, "{}", doc_eyelet.cloth.holes.len());
        assert!(doc_eyelet.stats.holes > 20);
        assert!(doc_eyelet.cloth.faces.len() < doc_eyelet.cloth.nu * doc_eyelet.cloth.nv, "o eyelet precisa abrir buracos");
        let _ = doc_solid;
        assert!(doc_eyelet.pattern.count(ThreadKind::HoleRing) > 20);
    }

    #[test]
    fn a_receita_ida_e_volta() {
        let mut spec = LaceSpec::preset(Style::Alencon);
        spec.seed = 42;
        spec.fabric = Fabric::Velvet;
        let json = spec.recipe_json();
        let back = LaceSpec::from_json(&json).unwrap();
        assert_eq!(spec, back);
        assert!(json.contains("techne/renda"));
        let raw = serde_json::to_string(&spec).unwrap();
        assert_eq!(LaceSpec::from_json(&raw).unwrap(), spec);
    }

    #[test]
    fn o_mesh_tem_materiais_para_todos_os_fios() {
        let doc = LaceDoc::build(&LaceSpec::preset(Style::Chantilly));
        let model = doc.model();
        assert_eq!(model.mesh.faces.len(), model.face_mat.len());
        for m in [Material::Cloth, Material::Ground, Material::Motif, Material::Cordonnet, Material::Picot] {
            assert!(model.face_mat.contains(&m), "falta material {:?}", m);
        }
    }

    #[test]
    fn os_limites_do_padrao_respeitam_a_margem() {
        for style in Style::ALL {
            let spec = LaceSpec::preset(style);
            let doc = LaceDoc::build(&spec);
            for t in &doc.pattern.threads {
                for p in &t.pts {
                    assert!(p.x > -14.0 && p.x < spec.width_mm + 14.0, "{} x {}", style.label(), p.x);
                    assert!(p.y > -14.0 && p.y < spec.height_mm + 14.0, "{} y {}", style.label(), p.y);
                }
            }
        }
    }
    #[test]
    fn a_textura_plana_tem_alfa_e_fios() {
        let doc = LaceDoc::build(&LaceSpec::preset(Style::Guipure));
        let (img, w, h) = render_pattern_rgba(&doc, 240, 320);
        assert!(w > 20 && h > 20);
        assert_eq!(img.len(), (w * h * 4) as usize);
        assert!(img.chunks_exact(4).any(|p| p[3] == 255), "fio opaco");
        assert!(img.chunks_exact(4).any(|p| p[3] == 0), "fundo transparente");
    }

    #[test]
    fn a_renda_assenta_no_quadrilatero_da_arte() {
        let bg = [0u8, 0, 255, 255].repeat(40 * 40);
        let lace = [255u8, 0, 0, 255].repeat(8 * 8);
        let quad = [[8.0f32, 8.0], [32.0, 8.0], [32.0, 24.0], [8.0, 24.0]];
        let out = composite_on_drawing(&bg, 40, 40, &lace, 8, 8, &quad, 1.0);
        let at = |x: usize, y: usize| {
            let i = (y * 40 + x) * 4;
            [out[i], out[i + 1], out[i + 2]]
        };
        assert_eq!(at(20, 16), [255, 0, 0], "o meio recebe a renda");
        assert_eq!(at(1, 1), [0, 0, 255], "fora do quadrilátero fica o desenho");
        let overlay = warp_lace_overlay(&lace, 8, 8, 40, 40, &quad, 1.0);
        assert_eq!(overlay[(16 * 40 + 20) * 4 + 3], 255);
        assert_eq!(overlay[(1 * 40 + 1) * 4 + 3], 0);
    }

    #[test]
    fn sem_pano_o_obj_sai_so_com_os_fios() {
        let mut spec = LaceSpec::preset(Style::Guipure);
        spec.show_cloth = false;
        let doc = LaceDoc::build(&spec);
        let model = doc.model();
        assert!(!model.face_mat.contains(&Material::Cloth));
        assert!(model.face_mat.contains(&Material::Cordonnet));
        assert!(model.mesh.faces.len() > 1_000);
        assert!(model.to_obj("so_fio").contains("# techne"));
    }

    #[test]
    fn a_dobra_2d_desloca_a_textura_sem_sumir() {
        let src = [220u8, 40, 60, 255].repeat(8 * 8);
        let flat = warp_pattern_2d(&src, 8, 8, 16, 16, 0.0, 0.0, 1.0, 0.0);
        assert!(flat.chunks_exact(4).all(|p| p[3] == 255));
        assert_eq!(&flat[0..3], &[220, 40, 60]);
        let bent = warp_pattern_2d(&src, 8, 8, 16, 16, 0.2, 0.12, 1.5, 0.7);
        assert!(bent.chunks_exact(4).any(|p| p[3] == 0), "as bordas giradas ficam vazias");
        assert!(bent.chunks_exact(4).any(|p| p[3] == 255), "o miolo continua");
    }

}

