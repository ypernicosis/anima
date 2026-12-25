//! Modo **motor** do estúdio dev: a cidade cinemática (crate `cinematica`).
//!
//! O projeto é um documento `.tcena` (JSON): `shot` (câmera, sol, céu), `look`
//! (névoa + grau) e `scene` (geradores `cidade`/`quarteirao` + modelos `.tmodel`
//! vindos do modo modelagem do visual). As abas seguem o desenho do estúdio:
//! cena, câmera & luz, look, texturas, render, exportar.
//!
//! Nada aqui bloqueia a interface: os 15 mapas procedurais e o render rodam em
//! threads de fundo e chegam por `mpsc`; a construção da cena (rápida) é
//! síncrona. Os arquivos do cofre ficam em:
//! - `Dev/cenas/<slug>.tcena` — o projeto (e `modelos/` ao lado, com os `.tmodel` importados)
//! - `Dev/cenas/texturas/` — os 15 mapas em PNG 16-bit
//! - `Dev/cenas/saidas/` — os PNGs do render
//! - `Modelos/<slug>.tmodel` e `Modelos/<slug>.obj` (+ `.mtl`) — as exportações

use crate::icons;
use crate::kit;
use crate::studios::chrome;
use crate::theme::Palette;
use cinematica::project::{CameraKey, Grade, Haze, Look, Project, SceneEntry, Shot};
use cinematica::{Maps, Scene, Still, StillOpts};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};
use techne_core::techne::{slug, Asset};

/// O que a aba exportar pede ao `dev_ui` (que tem o `Studio` inteiro).
#[derive(Clone, Debug)]
pub enum CineAct {
    /// Abrir o `.tmodel` exportado no modo modelagem do estúdio visual.
    OpenInModel(PathBuf),
    /// Abrir o diálogo "enviar para obra" do hub com este produto.
    SendToWork(Asset),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CineTab {
    #[default]
    Cena,
    Camera,
    Look,
    Texturas,
    Render,
    Exportar,
}

impl CineTab {
    pub fn index(self) -> usize {
        match self {
            CineTab::Cena => 0,
            CineTab::Camera => 1,
            CineTab::Look => 2,
            CineTab::Texturas => 3,
            CineTab::Render => 4,
            CineTab::Exportar => 5,
        }
    }

    pub fn from_index(i: usize) -> CineTab {
        match i {
            1 => CineTab::Camera,
            2 => CineTab::Look,
            3 => CineTab::Texturas,
            4 => CineTab::Render,
            5 => CineTab::Exportar,
            _ => CineTab::Cena,
        }
    }

    pub fn from_key(s: &str) -> Option<CineTab> {
        match s.trim().to_lowercase().replace('â', "a").as_str() {
            "cena" | "cenario" => Some(CineTab::Cena),
            "camera" | "cam" | "luz" | "camera & luz" | "camera e luz" => Some(CineTab::Camera),
            "look" | "grau" | "nevoa" => Some(CineTab::Look),
            "texturas" | "mapas" | "tex" => Some(CineTab::Texturas),
            "render" => Some(CineTab::Render),
            "exportar" | "export" => Some(CineTab::Exportar),
            _ => None,
        }
    }
}

const TABS: [(&str, &str); 6] = [
    ("", "cena"),
    ("", "câmera & luz"),
    ("", "look"),
    ("", "texturas"),
    ("", "render"),
    ("", "exportar"),
];

#[derive(Clone, Debug)]
pub struct CidadeForm {
    pub colunas: u32,
    pub filas: u32,
    pub quarteirao: f32,
    pub rua: f32,
    pub andares_min: u32,
    pub andares_max: u32,
    pub andar: f32,
    pub recuo: f32,
    pub avenida: f32,
    pub praca: bool,
    pub semente: i64,
}

impl Default for CidadeForm {
    fn default() -> Self {
        CidadeForm {
            colunas: 4,
            filas: 4,
            quarteirao: 70.0,
            rua: 16.0,
            andares_min: 4,
            andares_max: 18,
            andar: 3.6,
            recuo: 0.4,
            avenida: 0.0,
            praca: true,
            semente: 11,
        }
    }
}

impl CidadeForm {
    /// Os parâmetros vão em português, como o gerador `cidade` lê (`city.rs`):
    /// `praca` é 0/1 e a semente também segue em `SceneEntry::seed`.
    pub fn params(&self) -> serde_json::Value {
        let (lo, hi) = (
            self.andares_min.min(self.andares_max),
            self.andares_max.max(self.andares_min),
        );
        serde_json::json!({
            "colunas": self.colunas,
            "filas": self.filas,
            "quarteirao": self.quarteirao,
            "rua": self.rua,
            "andares_min": lo,
            "andares_max": hi,
            "andar": self.andar,
            "recuo": self.recuo,
            "avenida": self.avenida,
            "praca": if self.praca { 1 } else { 0 },
            "semente": self.semente,
        })
    }
}

/// Campos do gerador `pessoas` (multidão low-poly determinística).
#[derive(Clone, Debug)]
pub struct PessoasForm {
    pub quantidade: u32,
    pub area_x: f32,
    pub area_y: f32,
    pub semente: i64,
}

impl Default for PessoasForm {
    fn default() -> Self {
        PessoasForm {
            quantidade: 80,
            area_x: 40.0,
            area_y: 40.0,
            semente: 11,
        }
    }
}

impl PessoasForm {
    pub fn params(&self) -> serde_json::Value {
        serde_json::json!({
            "quantidade": self.quantidade,
            "area_x": self.area_x,
            "area_y": self.area_y,
        })
    }
}

/// Campos do card `veiculos` (port fiel de `vehicles.py`, faixas ao longo do eixo X).
#[derive(Clone, Debug)]
pub struct VeiculosForm {
    pub quantidade: u32,
    pub comprimento: f32,
    pub faixas: u32,
    pub largura_faixa: f32,
    pub semente: i64,
}

impl Default for VeiculosForm {
    fn default() -> Self {
        VeiculosForm {
            quantidade: 12,
            comprimento: 60.0,
            faixas: 2,
            largura_faixa: 3.2,
            semente: 12,
        }
    }
}

impl VeiculosForm {
    pub fn params(&self) -> serde_json::Value {
        serde_json::json!({
            "quantidade": self.quantidade,
            "comprimento": self.comprimento,
            "faixas": self.faixas,
            "largura_faixa": self.largura_faixa,
        })
    }
}

/// Um módulo/gerador de assets do kit exposto em *adicionar gerador → módulos do kit*.
#[derive(Clone, Copy, Debug)]
struct KitModule {
    id: &'static str,
    label: &'static str,
    desc: &'static str,
}

/// Todos os geradores de assets portados (`cinematica/src/assets/mod.rs::build`),
/// com os mesmos ids canônicos (+ alias PT aceitos pelo core). `veiculos` é o
/// mesmo id do card *veículos*; `traffic` é o tráfego animado/estático.
const KIT_MODULES: &[KitModule] = &[
    KitModule { id: "backdrop", label: "cortina de torres", desc: "backdrop.py — torres de cortina escuras, torre de alvenaria e fundo distante; params opcionais." },
    KitModule { id: "blockout", label: "caixas cinzas", desc: "blockout.py — volumes cinza para conferir a câmera (sem materiais finais)." },
    KitModule { id: "casters", label: "massa de sombra", desc: "casters.py — massa fora de quadro que projeta a sombra do sol." },
    KitModule { id: "kit_roof", label: "kit de telhado", desc: "kit_roof.py — props de telhado (caixas-d'água, ventiladores, antenas, dutos); ex.: {\"kind\":\"tank_wood\"} ou {\"all\":true}." },
    KitModule { id: "harbour", label: "porto", desc: "examples/harbour — porto completo (cais, gruas, navio, armazéns, fundo, greybox); ex.: {\"module\":\"cranes\"} ou {\"modules\":[\"ship\",\"quay\"]}." },
    KitModule { id: "mid", label: "bloco comercial", desc: "mid.py — bloco comercial sob as torres de LED." },
    KitModule { id: "r1", label: "bloco hero R1", desc: "r1.py — bloco hero de tijolo art déco, anexos e passarela; {\"roof_pipes_on\":bool}." },
    KitModule { id: "r1_roof", label: "cobertura R1", desc: "r1_roof.py — dressing das coberturas R1/P1/P2 (pombos, caixas, tubulações)." },
    KitModule { id: "r2", label: "bloco R2", desc: "r2.py — bloco R2, marquise, outdoor e vizinho cinza." },
    KitModule { id: "r2_roof", label: "cobertura R2", desc: "r2_roof.py — dressing das coberturas R2/MID/TRIPLE/backdrop; {\"pigeons\":bool}." },
    KitModule { id: "signs", label: "painéis e letreiros", desc: "signs.py — torres de LED, letreiros, quiosque e vitrines." },
    KitModule { id: "street", label: "ruas e praça", desc: "street.py — solo, ruas, calçadas, praça e mobiliário; {\"ground\":bool,\"plaza\":bool,\"furnish\":bool}." },
    KitModule { id: "tower", label: "torre", desc: "tower.py — torre modernista à esquerda (aletas, vidro, faixa de máquinas)." },
    KitModule { id: "tower_roof", label: "cobertura da torre", desc: "tower_roof.py — cobertura da torre (caixa-d'água, mastros, ventiladores)." },
    KitModule { id: "traffic", label: "tráfego", desc: "traffic.py — veículos animados/estacionados no quadro escolhido; {\"frame\":120,\"quantidade\":N,\"estacionados\":bool}." },
    KitModule { id: "veiculos", label: "veículos", desc: "vehicles.py — biblioteca fiel de veículos (faixas legadas ou kind único); {\"kind\":\"taxi\"} ou {\"quantidade\":12,\"comprimento\":60,\"faixas\":2,\"largura_faixa\":3.2}." },
    KitModule { id: "trees", label: "árvores e sebes", desc: "trees.py — árvores da rua/praça, arbustos e sebe; {\"trees\":bool,\"hedges\":bool}." },
    KitModule { id: "triple", label: "edifício triplo", desc: "triple.py — edifício de tijolo dos anos 1920 com outdoor." },
    KitModule { id: "village", label: "vila", desc: "examples/village — vila completa (igreja, casas, floresta, terreno)." },
];

fn kit_module_by_id(id: &str) -> Option<&'static KitModule> {
    let low = id.trim().to_ascii_lowercase();
    let canonical = match low.as_str() {
        "fundo" => "backdrop",
        "porto" => "harbour",
        "kitroof" => "kit_roof",
        "r1roof" => "r1_roof",
        "r2roof" => "r2_roof",
        "placas" => "signs",
        "rua" => "street",
        "torre" => "tower",
        "torreroof" => "tower_roof",
        "trafego" => "traffic",
        "vehicles" => "veiculos",
        "arvores" => "trees",
        "vila" => "village",
        _ => low.as_str(),
    };
    KIT_MODULES.iter().find(|m| m.id == canonical)
}

fn kit_module_label(id: &str) -> String {
    match kit_module_by_id(id) {
        Some(m) => m.label.to_string(),
        None => id.trim().to_ascii_lowercase(),
    }
}

/// Valida o texto de params do módulo: vazio ou `null` → `Value::Null` sem aviso;
/// objeto JSON → o objeto; qualquer outra coisa → `Value::Null` + aviso claro.
fn parse_module_params(text: &str) -> (serde_json::Value, Option<String>) {
    let t = text.trim();
    if t.is_empty() {
        return (serde_json::Value::Null, None);
    }
    match serde_json::from_str::<serde_json::Value>(t) {
        Ok(serde_json::Value::Null) => (serde_json::Value::Null, None),
        Ok(v @ serde_json::Value::Object(_)) => (v, None),
        Ok(_) => (
            serde_json::Value::Null,
            Some(
                "params deve ser um objeto JSON (ex.: {\"kind\":\"tank_wood\"}) — usando params vazios."
                    .into(),
            ),
        ),
        Err(e) => (
            serde_json::Value::Null,
            Some(format!("params JSON inválido ({e}) — usando params vazios.")),
        ),
    }
}

/// Resumo da entrada de um módulo na lista de cenário: `kind`, `módulo`, `quadro`
/// e os demais params; sem params, diz que usa o padrão do módulo.
fn module_summary(id: &str, v: &serde_json::Value) -> String {
    let label = kit_module_by_id(id).map(|m| m.label).unwrap_or(id);
    let mut bits: Vec<String> = Vec::new();
    if let Some(o) = v.as_object() {
        if let Some(k) = o.get("kind").and_then(|x| x.as_str()) {
            bits.push(format!("kind {k}"));
        }
        if let Some(m) = o
            .get("module")
            .or_else(|| o.get("modulo"))
            .and_then(|x| x.as_str())
        {
            bits.push(format!("módulo {m}"));
        }
        if let Some(ms) = o
            .get("modules")
            .or_else(|| o.get("modulos"))
            .or_else(|| o.get("only"))
            .or_else(|| o.get("apenas"))
        {
            let names = match ms {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Array(a) => a
                    .iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => String::new(),
            };
            if !names.is_empty() {
                bits.push(format!("módulos {names}"));
            }
        }
        if let Some(f) = o
            .get("frame")
            .or_else(|| o.get("quadro"))
            .and_then(|x| x.as_f64())
        {
            bits.push(format!("quadro {f:.0}"));
        }
        for (k, val) in o {
            if matches!(
                k.as_str(),
                "kind"
                    | "module"
                    | "modulo"
                    | "modules"
                    | "modulos"
                    | "only"
                    | "apenas"
                    | "frame"
                    | "quadro"
            ) {
                continue;
            }
            let vs = match val {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            bits.push(format!("{k}={vs}"));
        }
    } else if !v.is_null() {
        bits.push(v.to_string());
    }
    let base = format!("{id} · {label}");
    if bits.is_empty() {
        format!("{base} · params padrão do módulo")
    } else {
        let joined = bits.join(" · ");
        if joined.chars().count() > 140 {
            let cut: String = joined.chars().take(137).collect();
            format!("{base} · {cut}…")
        } else {
            format!("{base} · {joined}")
        }
    }
}

/// Resumo de uma construção de cena (a última).
#[derive(Clone, Debug)]
struct BuildInfo {
    objects: usize,
    ntris: usize,
    errors: Vec<String>,
    ms: f32,
}

struct RenderJob {
    rx: Receiver<RenderMsg>,
    started: Instant,
    label: String,
}

enum RenderMsg {
    Progress(f32, String),
    Done(RenderDone),
}

struct RenderDone {
    result: Result<Still, String>,
    secs: f32,
    spp: u32,
    frame: f32,
    is_final: bool,
}

struct MapDone {
    maps: Maps,
    exported: Option<Result<usize, String>>,
}

/// O estado do modo motor (vive dentro do `Dev`).
pub struct CineState {
    pub project: Project,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub tab: CineTab,
    init: bool,
    files: Vec<PathBuf>,
    examples: Vec<PathBuf>,
    kit_presets: Vec<PathBuf>,
    model_files: Vec<String>,
    pending_open: Option<PathBuf>,
    pending_kit: Option<PathBuf>,
    add_kind: usize,
    module_sel: usize,
    module_seed: i64,
    module_params: String,
    cidade: CidadeForm,
    pessoas: PessoasForm,
    veiculos: VeiculosForm,
    q_semente: i64,
    imp_loc: [f32; 3],
    imp_rot: [f32; 3],
    imp_scale: [f32; 3],
    build: Option<BuildInfo>,
    build_dirty: bool,
    maps: Option<Maps>,
    map_job: Option<Receiver<MapDone>>,
    map_export_rx: Option<Receiver<Result<usize, String>>>,
    thumbs: Vec<(&'static str, egui::TextureHandle, usize)>,
    map_status: String,
    render_w: usize,
    render_spp: u32,
    frame: i64,
    opt_haze: bool,
    opt_grade: bool,
    job: Option<RenderJob>,
    progress: f32,
    progress_label: String,
    still: Option<Still>,
    render_tex: Option<egui::TextureHandle>,
    render_info: String,
    render_error: Option<String>,
    last_png: Option<PathBuf>,
    last_tmodel: Option<PathBuf>,
    last_obj: Option<PathBuf>,
    pub status: String,
}

impl Default for CineState {
    fn default() -> Self {
        CineState {
            project: starter_project(),
            path: None,
            dirty: false,
            tab: CineTab::Cena,
            init: false,
            files: Vec::new(),
            examples: Vec::new(),
            kit_presets: Vec::new(),
            model_files: Vec::new(),
            pending_open: None,
            pending_kit: None,
            add_kind: 0,
            module_sel: 0,
            module_seed: 7,
            module_params: String::new(),
            cidade: CidadeForm::default(),
            pessoas: PessoasForm::default(),
            veiculos: VeiculosForm::default(),
            q_semente: 7,
            imp_loc: [0.0; 3],
            imp_rot: [0.0; 3],
            imp_scale: [1.0; 3],
            build: None,
            build_dirty: true,
            maps: None,
            map_job: None,
            map_export_rx: None,
            thumbs: Vec::new(),
            map_status: String::new(),
            render_w: 960,
            render_spp: 8,
            frame: 0,
            opt_haze: true,
            opt_grade: true,
            job: None,
            progress: 0.0,
            progress_label: String::new(),
            still: None,
            render_tex: None,
            render_info: String::new(),
            render_error: None,
            last_png: None,
            last_tmodel: None,
            last_obj: None,
            status: String::new(),
        }
    }
}

/// O projeto do botão *novo quarteirão*: o quarteirão do kit, de dia, com o
/// look de fábrica (sol 27°, força 6.9, céu 0.115 / 0.52, grau e névoa do kit).
fn starter_project() -> Project {
    Project {
        format: cinematica::FORMAT.into(),
        name: "quarteirão do cais".into(),
        scene: cinematica::project::SceneSpec {
            objects: vec![SceneEntry {
                name: "quarteirão".into(),
                generator: Some("quarteirao".into()),
                model: None,
                seed: 7,
                location: [0.0; 3],
                rotation: [0.0; 3],
                scale: [1.0; 3],
                visible: true,
                params: serde_json::Value::Null,
            }],
        },
        ..Project::default()
    }
}

/// O look de hora azul: sol abaixo do horizonte, luz quente e céu mais forte.
fn apply_blue_hour(shot: &mut Shot, look: &mut Look) {
    shot.sun.elevation = -2.5;
    shot.sun.shadow_direction = -57.5;
    shot.sun.strength = 0.45;
    shot.sun.color = [1.0, 0.55, 0.36];
    shot.sky.strength = 0.42;
    shot.sky.saturation = 0.78;
    look.haze.sun = [1.2, 0.85, 0.65];
    look.haze.sky = [0.16, 0.20, 0.30];
    look.grade.exposure = 2.3;
}

// ── caminhos ────────────────────────────────────────────────────────────────

fn cenas_dir(root: &Path) -> PathBuf {
    root.join("Dev/cenas")
}

fn rel_to(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.to_string_lossy().into_owned())
}

fn file_label(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn nice_stem(path: &Path) -> String {
    file_label(path).replace(['_', '-'], " ")
}

/// A pasta de exemplos do kit: `cinematica/exemplos/` ao lado do executável
/// de desenvolvimento, ou `TECHNE_CINE_EXEMPLOS` apontando outra.
fn exemplos_dir() -> Option<PathBuf> {
    if let Ok(e) = std::env::var("TECHNE_CINE_EXEMPLOS") {
        let p = PathBuf::from(e);
        if p.is_dir() {
            return Some(p);
        }
    }
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("cinematica/exemplos");
    if d.is_dir() {
        Some(d)
    } else {
        None
    }
}

/// A pasta com os presets do repositório oficial da skill (`harbour`,
/// `village`): `cinematica/exemplos/kit/`, ou `TECHNE_CINE_KIT` apontando
/// outra pasta com subpastas que tenham `shot.json` + `look.json`.
fn kit_presets_dir() -> Option<PathBuf> {
    if let Ok(e) = std::env::var("TECHNE_CINE_KIT") {
        let p = PathBuf::from(e);
        if p.is_dir() {
            return Some(p);
        }
    }
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("cinematica/exemplos/kit");
    if d.is_dir() {
        Some(d)
    } else {
        None
    }
}

/// Subpastas de `dir` que contêm o par `shot.json` + `look.json`.
fn list_kit_presets(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("shot.json").is_file() && p.join("look.json").is_file())
        .collect();
    out.sort();
    out
}

fn kit_preset_name(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "kit".into())
}

fn kit_preset_label(dir: &Path) -> String {
    match kit_preset_name(dir).as_str() {
        "harbour" => "harbour — amanhecer".into(),
        "village" => "village — crepúsculo".into(),
        other => other.to_string(),
    }
}

/// O `look.json` irmão do `shot.json` escolhido (mesma pasta do preset).
fn kit_look_for(shot: &Path) -> Option<PathBuf> {
    let look = shot.with_file_name("look.json");
    if look.is_file() {
        Some(look)
    } else {
        None
    }
}

fn kit_missing_look_status(shot: &Path) -> String {
    format!(
        "não achei look.json ao lado de {} — escolha o shot.json de uma pasta com o par shot.json + look.json (ex.: exemplos/kit/harbour/).",
        shot.display()
    )
}

fn walk_files(dir: &Path, ext: &str, depth: usize, out: &mut Vec<PathBuf>) {
    if depth == 0 || out.len() > 600 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    let suffix = format!(".{}", ext.to_lowercase());
    for path in entries {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk_files(&path, ext, depth - 1, out);
        } else if name.to_lowercase().ends_with(&suffix) {
            out.push(path);
        }
    }
}

fn list_ext(dir: &Path, ext: &str, depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk_files(dir, ext, depth, &mut out);
    out.sort();
    out
}

fn f2u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn mil(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

fn cidade_summary(v: &serde_json::Value) -> String {
    let f = |k: &str, d: f32| {
        v.get(k)
            .and_then(|x| x.as_f64())
            .map(|x| x as f32)
            .unwrap_or(d)
    };
    format!(
        "{}×{} quarteirões · lado {:.0} m · rua {:.0} m · andares {:.0}–{:.0} · andar {:.1} m · recuo {:.2} m · avenida {:.0} m · praça {}",
        f("colunas", 4.0),
        f("filas", 4.0),
        f("quarteirao", 70.0),
        f("rua", 16.0),
        f("andares_min", 4.0),
        f("andares_max", 18.0),
        f("andar", 3.6),
        f("recuo", 0.4),
        f("avenida", 0.0),
        if f("praca", 0.0) != 0.0 { "sim" } else { "não" }
    )
}

fn pessoas_summary(v: &serde_json::Value) -> String {
    let n = |k: &str, d: f64| v.get(k).and_then(|x| x.as_f64()).unwrap_or(d);
    format!(
        "{:.0} pessoas · área {:.0}×{:.0} m · z=0 em torno da origem",
        n("quantidade", 80.0),
        n("area_x", 40.0),
        n("area_y", 40.0)
    )
}

fn veiculos_summary(v: &serde_json::Value) -> String {
    let n = |k: &str, d: f64| v.get(k).and_then(|x| x.as_f64()).unwrap_or(d);
    format!(
        "{:.0} veículos · comprimento {:.0} m · {:.0} faixas de {:.1} m · eixo x em torno da origem",
        n("quantidade", 12.0),
        n("comprimento", 60.0),
        n("faixas", 2.0),
        n("largura_faixa", 3.2)
    )
}

// ── o estado: projeto, arquivos, threads ────────────────────────────────────

impl CineState {
    pub fn project_dir(&self, root: &Path) -> PathBuf {
        self.path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|d| !d.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cenas_dir(root))
    }

    pub fn slug(&self) -> String {
        let name = self.project.name.trim();
        if name.is_empty() {
            "cidade".into()
        } else {
            slug(name)
        }
    }

    fn refresh_files(&mut self, root: &Path) {
        self.files = list_ext(&cenas_dir(root), "tcena", 2);
        self.examples = exemplos_dir()
            .map(|d| list_ext(&d, "tcena", 1))
            .unwrap_or_default();
        self.kit_presets = kit_presets_dir()
            .map(|d| list_kit_presets(&d))
            .unwrap_or_default();
        let mut models = Vec::new();
        walk_files(&root.join("Modelos"), "tmodel", 4, &mut models);
        let pdir = self.project_dir(root);
        walk_files(&pdir.join("modelos"), "tmodel", 2, &mut models);
        let mut labels: Vec<String> = Vec::new();
        for m in models {
            let label = match m.strip_prefix(root) {
                Ok(r) => r.to_string_lossy().replace('\\', "/"),
                Err(_) => m.to_string_lossy().into_owned(),
            };
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
        labels.sort();
        self.model_files = labels;
    }

    fn init(&mut self, root: &Path, ctx: &egui::Context) {
        if self.init {
            return;
        }
        self.init = true;
        let _ = std::fs::create_dir_all(cenas_dir(root));
        self.refresh_files(root);
        if let Ok(t) = std::env::var("TECHNE_CINE_TAB") {
            if let Some(tab) = CineTab::from_key(&t) {
                self.tab = tab;
            }
        }
        if let Ok(path) = std::env::var("TECHNE_CINE_OPEN") {
            let pb = PathBuf::from(path);
            if pb.is_file() {
                self.load_from(root, pb);
            } else {
                self.status = format!("TECHNE_CINE_OPEN: {} não existe", pb.display());
            }
        }
        if self.build.is_none() {
            self.rebuild(root);
        }
        let _ = ctx;
    }

    fn reset_outputs(&mut self) {
        self.still = None;
        self.render_tex = None;
        self.render_info.clear();
        self.render_error = None;
        self.last_png = None;
        self.last_tmodel = None;
        self.last_obj = None;
        self.job = None;
        self.progress = 0.0;
        self.progress_label.clear();
    }

    fn new_quarteirao(&mut self, root: &Path) {
        self.project = starter_project();
        self.path = None;
        self.dirty = true;
        self.pending_open = None;
        self.pending_kit = None;
        self.reset_outputs();
        self.rebuild(root);
        self.refresh_files(root);
        self.status = "novo quarteirão — dia, sol 27°, força 6.9. salve em Dev/cenas/.".into();
    }

    fn load_from(&mut self, root: &Path, path: PathBuf) {
        match Project::load(&path) {
            Ok(proj) => {
                let mut proj = proj;
                if proj.format.is_empty() {
                    proj.format = cinematica::FORMAT.into();
                }
                self.project = proj;
                self.path = Some(path.clone());
                self.dirty = false;
                self.pending_open = None;
                self.pending_kit = None;
                self.reset_outputs();
                self.rebuild(root);
                self.refresh_files(root);
                self.status = format!("aberta {}", file_label(&path));
            }
            Err(e) => {
                self.pending_open = None;
                self.pending_kit = None;
                self.status = format!("não consegui abrir {}: {e}", path.display());
            }
        }
    }

    fn ask_path(&self, root: &Path) -> Option<PathBuf> {
        let mut dir = cenas_dir(root);
        let _ = std::fs::create_dir_all(&dir);
        if let Some(cur) = &self.path {
            if let Some(parent) = cur.parent() {
                if parent.is_dir() {
                    dir = parent.to_path_buf();
                }
            }
        }
        let name = format!("{}.tcena", self.slug());
        let mut out = rfd::FileDialog::new()
            .add_filter("cena cinemática (.tcena)", &["tcena"])
            .set_directory(&dir)
            .set_file_name(&name)
            .save_file()?;
        if out.extension().is_none() {
            out.set_extension("tcena");
        }
        Some(out)
    }

    fn save(&mut self, root: &Path, save_as: bool) {
        let target = if !save_as {
            match &self.path {
                Some(p) => Some(p.clone()),
                None => self.ask_path(root),
            }
        } else {
            self.ask_path(root)
        };
        if let Some(path) = target {
            self.save_to(root, path);
        }
    }

    /// Grava o `.tcena`; se mudou de pasta, leva junto os `.tmodel` de `modelos/`
    /// para que os caminhos relativos continuem resolvendo.
    fn save_to(&mut self, root: &Path, path: PathBuf) -> bool {
        let old_dir = self.project_dir(root);
        let new_dir = path
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cenas_dir(root));
        if old_dir != new_dir {
            for e in &self.project.scene.objects {
                if let Some(m) = e.model.as_deref() {
                    let mp = Path::new(m);
                    if !mp.is_absolute() {
                        let src = old_dir.join(mp);
                        let dst = new_dir.join(mp);
                        if src.is_file() && !dst.exists() {
                            if let Some(d) = dst.parent() {
                                let _ = std::fs::create_dir_all(d);
                            }
                            let _ = std::fs::copy(&src, &dst);
                        }
                    }
                }
            }
        }
        self.project.format = cinematica::FORMAT.to_string();
        match self.project.save(&path) {
            Ok(()) => {
                self.path = Some(path.clone());
                self.dirty = false;
                self.refresh_files(root);
                self.status = format!("salvo em {}", rel_to(root, &path));
                true
            }
            Err(e) => {
                self.status = format!("não consegui salvar: {e}");
                false
            }
        }
    }

    fn build_scene(&self, root: &Path) -> (Scene, f32) {
        let t0 = Instant::now();
        let dir = self.project_dir(root);
        let sc = cinematica::scene::build(&self.project, &dir, &|_, _| {});
        (sc, t0.elapsed().as_secs_f32() * 1000.0)
    }

    fn info_of(sc: &Scene, ms: f32) -> BuildInfo {
        BuildInfo {
            objects: sc.objects.len(),
            ntris: sc.ntris(),
            errors: sc.errors.clone(),
            ms,
        }
    }

    fn rebuild(&mut self, root: &Path) {
        let (sc, ms) = self.build_scene(root);
        self.build = Some(Self::info_of(&sc, ms));
        self.build_dirty = false;
    }

    fn import_model(&mut self, root: &Path, src: &Path) {
        let Some(fname) = src.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            self.status = "arquivo de modelo inválido".into();
            return;
        };
        let dir = self.project_dir(root).join("modelos");
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status = format!("não consegui criar modelos/: {e}");
            return;
        }
        let dst = dir.join(&fname);
        let same = std::fs::canonicalize(src)
            .ok()
            .zip(std::fs::canonicalize(&dst).ok())
            .map(|(a, b)| a == b)
            .unwrap_or(false);
        if !same {
            if let Err(e) = std::fs::copy(src, &dst) {
                self.status = format!("não consegui copiar o .tmodel: {e}");
                return;
            }
        }
        let stem = file_label(src);
        self.project.scene.objects.push(SceneEntry {
            name: if stem.is_empty() {
                "modelo".into()
            } else {
                stem
            },
            generator: None,
            model: Some(format!("modelos/{fname}")),
            seed: 0,
            location: self.imp_loc,
            rotation: self.imp_rot,
            scale: self.imp_scale,
            visible: true,
            params: serde_json::Value::Null,
        });
        self.dirty = true;
        self.build_dirty = true;
        self.status =
            format!("modelo importado: modelos/{fname} — construa ou renderize para ver.");
        self.refresh_files(root);
    }

    fn add_cidade(&mut self) {
        let c = &self.cidade;
        let params = c.params();
        self.project.scene.objects.push(SceneEntry {
            name: format!("cidade {}×{}", c.colunas, c.filas),
            generator: Some("cidade".into()),
            model: None,
            seed: c.semente,
            location: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            params,
        });
        self.dirty = true;
        self.build_dirty = true;
        self.status = "gerador «cidade» adicionado — clique em construir cena ou renderize.".into();
    }

    fn add_quarteirao(&mut self) {
        self.project.scene.objects.push(SceneEntry {
            name: "quarteirão".into(),
            generator: Some("quarteirao".into()),
            model: None,
            seed: self.q_semente,
            location: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            params: serde_json::Value::Null,
        });
        self.dirty = true;
        self.build_dirty = true;
        self.status =
            "gerador «quarteirao» adicionado — clique em construir cena ou renderize.".into();
        self.q_semente += 1;
    }

    fn add_pessoas(&mut self) {
        let f = &self.pessoas;
        self.project.scene.objects.push(SceneEntry {
            name: "pessoas".into(),
            generator: Some("pessoas".into()),
            model: None,
            seed: f.semente,
            location: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            params: f.params(),
        });
        self.dirty = true;
        self.build_dirty = true;
        self.status = "gerador «pessoas» adicionado — construa ou renderize.".into();
        self.pessoas.semente += 1;
    }

    fn add_veiculos(&mut self) {
        let f = &self.veiculos;
        self.project.scene.objects.push(SceneEntry {
            name: "veículos".into(),
            generator: Some("veiculos".into()),
            model: None,
            seed: f.semente,
            location: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            params: f.params(),
        });
        self.dirty = true;
        self.build_dirty = true;
        self.status = "gerador «veiculos» adicionado — construa ou renderize.".into();
        self.veiculos.semente += 1;
    }

    /// Adiciona um módulo do kit (`assets::build`) à cena: valida os params em
    /// JSON (vazio/`null`/inválido → `Value::Null`, sem panic) e devolve `Err`
    /// com o aviso quando o texto não era um objeto JSON válido (a entrada é
    /// adicionada mesmo assim, com `params` nulo).
    pub fn add_module(&mut self, id: &str, seed: i64, params_text: &str) -> Result<(), String> {
        let id = id.trim().to_ascii_lowercase();
        if id.is_empty() {
            let msg = "módulo sem id — escolha um módulo do kit.".to_string();
            self.status = msg.clone();
            return Err(msg);
        }
        let (params, warn) = parse_module_params(params_text);
        let label = kit_module_label(&id);
        self.project.scene.objects.push(SceneEntry {
            name: id.clone(),
            generator: Some(id.clone()),
            model: None,
            seed,
            location: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            params,
        });
        self.dirty = true;
        self.build_dirty = true;
        match warn {
            Some(msg) => {
                self.status =
                    format!("módulo «{id}» ({label}) adicionado com params vazios — {msg}");
                Err(msg)
            }
            None => {
                self.status =
                    format!("módulo «{id}» ({label}) adicionado — construa ou renderize.");
                Ok(())
            }
        }
    }

    /// Adiciona o módulo selecionado no painel *módulos do kit* com a semente e
    /// o texto de params atuais do estado (mesmo caminho do botão da UI).
    pub fn add_selected_module(&mut self) -> Result<(), String> {
        let i = self.module_sel.min(KIT_MODULES.len().saturating_sub(1));
        let m = KIT_MODULES[i];
        let seed = self.module_seed;
        let params = self.module_params.clone();
        self.add_module(m.id, seed, &params)
    }

    // ── kit shot.json + look.json ──────────────────────────────────────────

    /// Aplica só `shot` + `look` de um par do kit ao projeto atual, preservando
    /// a cena e o nome. Em erro nada muda (o core garante a atomicidade).
    fn apply_kit_files(&mut self, label: &str, shot: &Path, look: &Path) -> bool {
        match self.project.apply_kit(shot, look) {
            Ok(()) => {
                self.dirty = true;
                self.reset_outputs();
                self.status = format!("shot+look do kit '{label}' aplicados; cena preservada");
                true
            }
            Err(e) => {
                self.status = format!("não consegui aplicar o shot+look do kit '{label}': {e}");
                false
            }
        }
    }

    fn apply_kit_preset(&mut self, preset: &Path) -> bool {
        let name = kit_preset_name(preset);
        let shot = preset.join("shot.json");
        let look = preset.join("look.json");
        self.apply_kit_files(&name, &shot, &look)
    }

    /// Pede para abrir um projeto novo a partir do par do kit; se houver
    /// edições não salvas, guarda o pedido em `pending_kit` para confirmação.
    fn try_open_kit(&mut self, root: &Path, shot: &Path) {
        if kit_look_for(shot).is_none() {
            self.pending_kit = None;
            self.status = kit_missing_look_status(shot);
            return;
        }
        if self.dirty {
            self.pending_kit = Some(shot.to_path_buf());
        } else {
            self.open_kit_project(root, shot);
        }
    }

    fn confirm_pending_kit(&mut self, root: &Path) -> bool {
        match self.pending_kit.take() {
            Some(shot) => self.open_kit_project(root, &shot),
            None => false,
        }
    }

    /// Abre um projeto do kit (cena vazia, nome da pasta do shot.json, não
    /// salvo ainda): `from_kit` lê o par e guarda os extras em `meta["kit"]`.
    fn open_kit_project(&mut self, root: &Path, shot: &Path) -> bool {
        let Some(look) = kit_look_for(shot) else {
            self.pending_kit = None;
            self.status = kit_missing_look_status(shot);
            return false;
        };
        let name = shot
            .parent()
            .and_then(|d| d.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "cidade do kit".into());
        match Project::from_kit(shot, &look) {
            Ok(mut proj) => {
                if proj.format.is_empty() {
                    proj.format = cinematica::FORMAT.into();
                }
                proj.name = name.clone();
                self.project = proj;
                self.path = None;
                self.dirty = true;
                self.pending_open = None;
                self.pending_kit = None;
                self.reset_outputs();
                self.rebuild(root);
                self.refresh_files(root);
                self.status = format!(
                    "projeto do kit '{name}' aberto — cena vazia; adicione geradores em «adicionar gerador»."
                );
                true
            }
            Err(e) => {
                self.pending_kit = None;
                self.status = format!("não consegui abrir o projeto do kit '{name}': {e}");
                false
            }
        }
    }

    /// Exporta `shot.json` + `look.json` do projeto em memória para `dir`
    /// (funciona mesmo sem o `.tcena` estar salvo).
    fn export_kit_to(&mut self, root: &Path, dir: &Path) -> bool {
        match self.project.save_kit(dir) {
            Ok((shot, look)) => {
                self.status = format!(
                    "shot+look do kit exportados: {} e {}",
                    rel_to(root, &shot),
                    rel_to(root, &look)
                );
                true
            }
            Err(e) => {
                self.status = format!("não consegui exportar o shot+look do kit: {e}");
                false
            }
        }
    }

    // ── mapas procedurais ───────────────────────────────────────────────────

    fn build_thumbs(&mut self, ctx: &egui::Context) {
        self.thumbs.clear();
        let Some(maps) = &self.maps else { return };
        const N: usize = 32;
        for &name in cinematica::texture::NAMES.iter() {
            let Some(m) = maps.get(name) else { continue };
            let mut px = Vec::with_capacity(N * N * 4);
            for y in 0..N {
                for x in 0..N {
                    let mut acc = [0.0f32; 3];
                    // 4 amostras por pixel para a miniatura não serrilhar
                    for (sy, sx) in [(0.25f32, 0.25f32), (0.25, 0.75), (0.75, 0.25), (0.75, 0.75)] {
                        let u = (x as f32 + sx) / N as f32;
                        let v = (y as f32 + sy) / N as f32;
                        let c = m.sample(u, v);
                        for k in 0..3 {
                            acc[k] += c[k] * 0.25;
                        }
                    }
                    px.extend_from_slice(&[f2u8(acc[0]), f2u8(acc[1]), f2u8(acc[2]), 255]);
                }
            }
            let img = egui::ColorImage::from_rgba_unmultiplied([N, N], &px);
            let tex = ctx.load_texture(
                format!("cine-mapa-{name}"),
                img,
                egui::TextureOptions::LINEAR,
            );
            self.thumbs.push((name, tex, m.w));
        }
    }

    fn start_maps(&mut self, export_dir: Option<PathBuf>, ctx: &egui::Context) {
        if self.map_job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel::<MapDone>();
        std::thread::spawn(move || {
            let maps = Maps::generate();
            let exported = export_dir.map(|d| maps.write_pngs(&d));
            let _ = tx.send(MapDone { maps, exported });
        });
        self.map_job = Some(rx);
        self.map_status = "gerando os 15 mapas procedurais em segundo plano…".into();
        ctx.request_repaint();
    }

    fn export_maps(&mut self, root: &Path, dir: &Path, ctx: &egui::Context) {
        if self.map_job.is_some() || self.map_export_rx.is_some() {
            return;
        }
        let _ = std::fs::create_dir_all(dir);
        if let Some(maps) = self.maps.clone() {
            let (tx, rx) = mpsc::channel();
            let d = dir.to_path_buf();
            std::thread::spawn(move || {
                let _ = tx.send(maps.write_pngs(&d));
            });
            self.map_export_rx = Some(rx);
            self.map_status = format!("exportando 15 PNGs para {}…", rel_to(root, dir));
            ctx.request_repaint();
        } else {
            // Sem mapas em memória: gera e já grava na pasta.
            self.start_maps(Some(dir.to_path_buf()), ctx);
        }
    }

    // ── render ──────────────────────────────────────────────────────────────

    fn start_render(
        &mut self,
        root: &Path,
        ctx: &egui::Context,
        width: usize,
        spp: u32,
        is_final: bool,
    ) {
        if self.job.is_some() {
            return;
        }
        let project = self.project.clone();
        let dir = self.project_dir(root);
        let frames = project.shot.frames.max(1) as i64;
        let frame_field = self.frame.clamp(0, frames);
        let frame_opt = if frame_field <= 0 {
            None
        } else {
            Some(frame_field as f32)
        };
        let frame_used = frame_opt.unwrap_or_else(|| project.default_frame());
        let opts = StillOpts {
            width,
            spp,
            frame: frame_opt,
            haze: self.opt_haze,
            grade: self.opt_grade,
            bits: 16,
        };
        let (tx, rx) = mpsc::channel::<RenderMsg>();
        let started = Instant::now();
        let label = if is_final {
            "render final".to_string()
        } else {
            "prévia".to_string()
        };
        let label_t = label.clone();
        std::thread::spawn(move || {
            let ptx = std::sync::Mutex::new(tx.clone());
            let res = cinematica::render_still(&project, &dir, &opts, &|f, s| {
                if let Ok(t) = ptx.lock() {
                    let _ = t.send(RenderMsg::Progress(f, s.to_string()));
                }
            });
            let _ = tx.send(RenderMsg::Done(RenderDone {
                result: res,
                secs: started.elapsed().as_secs_f32(),
                spp,
                frame: frame_used,
                is_final,
            }));
        });
        self.job = Some(RenderJob { rx, started, label });
        self.progress = 0.0;
        self.progress_label = "preparando…".into();
        self.render_error = None;
        self.status =
            format!(
            "{label_t} em segundo plano: {width} px · {spp} spp · quadro {frame_used:.0} · {} · {}",
            if self.opt_haze { "com névoa" } else { "sem névoa" },
            if self.opt_grade { "com grau" } else { "sem grau" }
        );
        ctx.request_repaint();
    }

    fn save_png_dialog(&mut self, root: &Path) {
        if self.still.is_none() {
            return;
        }
        let dir = cenas_dir(root).join("saidas");
        let _ = std::fs::create_dir_all(&dir);
        let default_name = format!("{}_render.png", self.slug());
        let Some(mut path) = rfd::FileDialog::new()
            .add_filter("PNG", &["png"])
            .set_directory(&dir)
            .set_file_name(&default_name)
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("png");
        }
        let res = match &self.still {
            Some(s) => s.save_png(&path, 16),
            None => return,
        };
        match res {
            Ok(()) => {
                self.last_png = Some(path.clone());
                self.status = format!("PNG 16-bit salvo em {}", rel_to(root, &path));
            }
            Err(e) => self.status = format!("não consegui salvar o PNG: {e}"),
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        // ── mapas procedurais ──
        if let Some(rx) = &self.map_job {
            let mut got: Option<Result<MapDone, ()>> = None;
            match rx.try_recv() {
                Ok(d) => got = Some(Ok(d)),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => got = Some(Err(())),
            }
            match got {
                Some(Ok(d)) => {
                    self.map_job = None;
                    self.map_status = match d.exported {
                        Some(Ok(n)) => {
                            format!("{n} mapas PNG 16-bit exportados para Dev/cenas/texturas/")
                        }
                        Some(Err(e)) => format!("mapas prontos, mas a exportação falhou: {e}"),
                        None => format!(
                            "{} mapas prontos em memória — exporte os PNGs se quiser.",
                            cinematica::texture::NAMES.len()
                        ),
                    };
                    self.maps = Some(d.maps);
                    self.build_thumbs(ctx);
                }
                Some(Err(())) => {
                    self.map_job = None;
                    self.map_status =
                        "a geração dos mapas falhou (a thread terminou sem resposta).".into();
                }
                None => ctx.request_repaint_after(Duration::from_millis(80)),
            }
        }
        if let Some(rx) = &self.map_export_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.map_export_rx = None;
                    self.map_status = match res {
                        Ok(n) => {
                            format!("{n} mapas PNG 16-bit exportados para Dev/cenas/texturas/")
                        }
                        Err(e) => format!("não consegui exportar os mapas: {e}"),
                    };
                }
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(80)),
                Err(TryRecvError::Disconnected) => {
                    self.map_export_rx = None;
                    self.map_status = "a exportação dos mapas falhou.".into();
                }
            }
        }
        // ── render ──
        if self.job.is_some() {
            let mut last: Option<(f32, String)> = None;
            let mut done: Option<RenderDone> = None;
            let mut gone = false;
            if let Some(job) = &self.job {
                loop {
                    match job.rx.try_recv() {
                        Ok(RenderMsg::Progress(f, s)) => last = Some((f, s)),
                        Ok(RenderMsg::Done(d)) => {
                            done = Some(d);
                            break;
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            gone = true;
                            break;
                        }
                    }
                }
            }
            if let Some((f, s)) = last {
                self.progress = f.clamp(0.0, 1.0);
                self.progress_label = s;
            }
            if let Some(d) = done {
                self.job = None;
                self.progress = 1.0;
                self.progress_label = "pronto".into();
                match d.result {
                    Ok(still) => {
                        let mut px = Vec::with_capacity(still.w * still.h * 4);
                        for c in &still.rgb {
                            px.extend_from_slice(&[f2u8(c[0]), f2u8(c[1]), f2u8(c[2]), 255]);
                        }
                        let img = egui::ColorImage::from_rgba_unmultiplied([still.w, still.h], &px);
                        self.render_tex = Some(ctx.load_texture(
                            "cine-render",
                            img,
                            egui::TextureOptions::LINEAR,
                        ));
                        self.render_info = format!(
                            "{} · {}×{} px · {} spp · quadro {:.0} · {:.1} s",
                            if d.is_final { "final" } else { "prévia" },
                            still.w,
                            still.h,
                            d.spp,
                            d.frame,
                            d.secs
                        );
                        self.status = format!(
                            "render pronto: {}×{} px em {:.1} s",
                            still.w, still.h, d.secs
                        );
                        self.render_error = None;
                        self.still = Some(still);
                    }
                    Err(e) => {
                        self.render_error = Some(e.clone());
                        self.status = format!("o render falhou: {e}");
                    }
                }
            } else if gone {
                self.job = None;
                self.render_error = Some("a thread do render terminou sem resposta".into());
                self.status = "o render foi interrompido.".into();
            } else {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }
    }

    // ── exportações ─────────────────────────────────────────────────────────

    fn export_tmodel(&mut self, root: &Path) {
        let (sc, ms) = self.build_scene(root);
        self.build = Some(Self::info_of(&sc, ms));
        self.build_dirty = false;
        if sc.objects.is_empty() {
            let why = if sc.errors.is_empty() {
                "a cena está vazia".to_string()
            } else {
                sc.errors.join("; ")
            };
            self.status = format!("nada a exportar: {why}");
            return;
        }
        let dir = root.join("Modelos");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("{}.tmodel", self.slug()));
        match cinematica::io::export_tmodel(&sc, &path) {
            Ok(()) => {
                self.last_tmodel = Some(path.clone());
                self.status = format!(
                    ".tmodel exportado: {} ({} peças, {} triângulos)",
                    rel_to(root, &path),
                    sc.objects.len(),
                    mil(sc.ntris())
                );
            }
            Err(e) => self.status = format!("não consegui exportar o .tmodel: {e}"),
        }
    }

    fn export_obj(&mut self, root: &Path) {
        let (sc, ms) = self.build_scene(root);
        self.build = Some(Self::info_of(&sc, ms));
        self.build_dirty = false;
        if sc.objects.is_empty() {
            let why = if sc.errors.is_empty() {
                "a cena está vazia".to_string()
            } else {
                sc.errors.join("; ")
            };
            self.status = format!("nada a exportar: {why}");
            return;
        }
        let dir = root.join("Modelos");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("{}.obj", self.slug()));
        match cinematica::io::export_obj(&sc, &path) {
            Ok(()) => {
                self.last_obj = Some(path.clone());
                self.status = format!(
                    ".obj (+ .mtl) exportado: {} ({} peças, {} triângulos)",
                    rel_to(root, &path),
                    sc.objects.len(),
                    mil(sc.ntris())
                );
            }
            Err(e) => self.status = format!("não consegui exportar o .obj: {e}"),
        }
    }

    // ── a tela ──────────────────────────────────────────────────────────────

    pub fn ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) -> Option<CineAct> {
        let ctx = ui.ctx().clone();
        self.init(root, &ctx);
        self.poll(&ctx);
        let mut act: Option<CineAct> = None;
        self.project_bar(ui, root, p);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            if let Some(i) = kit::tabs(ui, &TABS, self.tab.index(), p) {
                self.tab = CineTab::from_index(i);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(6.0);
                if !self.status.is_empty() {
                    ui.label(RichText::new(&self.status).size(9.5).color(p.faint));
                }
            });
        });
        kit::hairline(ui, p);
        ui.add_space(2.0);
        match self.tab {
            CineTab::Cena => self.tab_cena(ui, root, p),
            CineTab::Camera => self.tab_camera(ui, root, p),
            CineTab::Look => self.tab_look(ui, p),
            CineTab::Texturas => self.tab_texturas(ui, root, &ctx, p),
            CineTab::Render => self.tab_render(ui, root, &ctx, p),
            CineTab::Exportar => act = self.tab_exportar(ui, root, &ctx, p),
        }
        self.poll(&ctx);
        act
    }

    fn project_bar(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let mut do_new = false;
        let mut do_open = false;
        let mut do_save = false;
        let mut do_save_as = false;
        let mut do_kit_apply = false;
        let mut do_kit_open = false;
        let mut do_kit_export = false;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            chrome::panel_head(ui, Some(icons::LANDMARK), "cidade cinemática", p);
            ui.add_space(6.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.project.name)
                    .desired_width(200.0)
                    .hint_text("nome da cidade"),
            );
            if r.changed() {
                self.dirty = true;
            }
            if self.dirty {
                ui.label(
                    RichText::new("• não salvo")
                        .size(10.0)
                        .color(p.accent_strong),
                );
            } else if let Some(path) = &self.path {
                ui.label(
                    RichText::new(rel_to(root, path))
                        .monospace()
                        .size(9.5)
                        .color(p.faint),
                );
            } else {
                ui.label(
                    RichText::new("novo · ainda não salvo")
                        .size(10.0)
                        .color(p.faint),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::button(ui, None, "salvar como…", p).clicked() {
                    do_save_as = true;
                }
                if kit::button(ui, Some(icons::SAVE), "salvar", p).clicked() {
                    do_save = true;
                }
                if kit::button(ui, Some(icons::FOLDER_OPEN), "abrir…", p).clicked() {
                    do_open = true;
                }
                if kit::button(ui, Some(icons::PLUS), "novo quarteirão", p).clicked() {
                    do_new = true;
                }
                let kit_menu = ui
                    .menu_button(kit::icon(icons::GLOBE, 14.0).color(p.muted), |ui| {
                        ui.set_min_width(240.0);
                        if kit::menu_item(ui, icons::SPARKLES, "aplicar shot+look do kit…", p) {
                            do_kit_apply = true;
                        }
                        if kit::menu_item(
                            ui,
                            icons::BOOK_OPEN,
                            "abrir projeto do kit (shot+look)…",
                            p,
                        ) {
                            do_kit_open = true;
                        }
                        if kit::menu_item(ui, icons::FILE_DOWN, "exportar shot+look do kit…", p) {
                            do_kit_export = true;
                        }
                    })
                    .response;
                let _ = kit_menu.on_hover_text(
                    "kit da skill: shot.json + look.json (aplicar, abrir, exportar)",
                );
            });
        });
        if do_new {
            self.new_quarteirao(root);
        }
        if do_open {
            let dir = cenas_dir(root);
            let _ = std::fs::create_dir_all(&dir);
            let start = self
                .path
                .as_ref()
                .and_then(|c| c.parent())
                .filter(|d| d.is_dir())
                .map(Path::to_path_buf)
                .unwrap_or(dir);
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("cena cinemática (.tcena)", &["tcena"])
                .set_directory(start)
                .pick_file()
            {
                if self.dirty {
                    self.pending_kit = None;
                    self.pending_open = Some(path);
                } else {
                    self.load_from(root, path);
                }
            }
        }
        if do_save {
            self.save(root, false);
        }
        if do_save_as {
            self.save(root, true);
        }
        if do_kit_apply {
            let dir = cenas_dir(root);
            let start = if dir.is_dir() {
                dir
            } else {
                self.project_dir(root)
            };
            if let Some(shot) = rfd::FileDialog::new()
                .add_filter("shot do kit (.json)", &["json"])
                .set_title("escolher shot.json do kit (look.json ao lado)")
                .set_directory(&start)
                .pick_file()
            {
                match kit_look_for(&shot) {
                    Some(look) => {
                        let label = shot
                            .parent()
                            .and_then(|d| d.file_name())
                            .map(|n| n.to_string_lossy().into_owned())
                            .filter(|n| !n.is_empty())
                            .unwrap_or_else(|| file_label(&shot));
                        self.apply_kit_files(&label, &shot, &look);
                    }
                    None => {
                        self.status = kit_missing_look_status(&shot);
                    }
                }
            }
        }
        if do_kit_open {
            let dir = cenas_dir(root);
            let start = if dir.is_dir() {
                dir
            } else {
                self.project_dir(root)
            };
            if let Some(shot) = rfd::FileDialog::new()
                .add_filter("shot do kit (.json)", &["json"])
                .set_title("abrir projeto do kit (shot.json + look.json ao lado)")
                .set_directory(&start)
                .pick_file()
            {
                self.pending_open = None;
                self.try_open_kit(root, &shot);
            }
        }
        if do_kit_export {
            let dir = cenas_dir(root);
            let _ = std::fs::create_dir_all(&dir);
            if let Some(dest) = rfd::FileDialog::new()
                .set_title("pasta para exportar shot.json + look.json")
                .set_directory(&dir)
                .pick_folder()
            {
                self.export_kit_to(root, &dest);
            }
        }
    }

    // ── aba: cena ───────────────────────────────────────────────────────────

    fn tab_cena(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let (left, right) = cols(ui, 380.0, p);
        let mut load_path: Option<PathBuf> = None;
        let mut rebuild_now = false;
        let mut add_cidade = false;
        let mut add_quarteirao = false;
        let mut add_pessoas = false;
        let mut add_veiculos = false;
        let mut add_module = false;
        let mut import_path: Option<PathBuf> = None;
        let mut apply_preset: Option<PathBuf> = None;
        let mut confirm_kit = false;

        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            egui::ScrollArea::vertical().id_salt("cine-cena-left").auto_shrink([false, false]).show(ui, |ui| {
                // ── cenas no cofre ──
                ui.horizontal(|ui| {
                    chrome::panel_head(ui, Some(icons::FOLDER_OPEN), "cenas no cofre", p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::icon_button_sized(ui, icons::REFRESH_CW, "atualizar as listas", false, p, 22.0, 12.0).clicked() {
                            self.refresh_files(root);
                        }
                        ui.label(RichText::new("Dev/cenas").monospace().size(9.0).color(p.faint));
                    });
                });
                if self.files.is_empty() {
                    ui.label(RichText::new("nenhum .tcena ainda — crie um novo quarteirão e salve.").size(10.5).color(p.faint));
                } else {
                    let mut pick: Option<PathBuf> = None;
                    for f in &self.files {
                        let cur = self.path.as_deref() == Some(f.as_path());
                        let name = file_label(f);
                        let r = ui.add(egui::Button::new(RichText::new(name).size(11.5).color(if cur { p.accent_strong } else { p.text })).frame(false));
                        if r.clicked() && !cur {
                            pick = Some(f.clone());
                        }
                    }
                    if let Some(f) = pick {
                        if self.dirty {
                            self.pending_kit = None;
                            self.pending_open = Some(f);
                        } else {
                            load_path = Some(f);
                        }
                    }
                }
                if let Some(pend) = self.pending_open.clone() {
                    ui.add_space(3.0);
                    egui::Frame::new().fill(p.accent_soft).corner_radius(7.0).inner_margin(8.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(format!("abrir «{}» e descartar as mudanças não salvas do projeto atual?", nice_stem(&pend))).size(10.5).color(p.text));
                        ui.horizontal(|ui| {
                            if kit::button(ui, None, "abrir mesmo assim", p).clicked() {
                                load_path = Some(pend.clone());
                                self.pending_open = None;
                                self.pending_kit = None;
                            }
                            if kit::quiet(ui, None, "cancelar", p).clicked() {
                                self.pending_open = None;
                            }
                        });
                    });
                }
                if let Some(pend) = self.pending_kit.clone() {
                    ui.add_space(3.0);
                    let pname = pend
                        .parent()
                        .map(kit_preset_name)
                        .unwrap_or_else(|| file_label(&pend));
                    egui::Frame::new().fill(p.accent_soft).corner_radius(7.0).inner_margin(8.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(format!("abrir o projeto do kit «{pname}» e descartar as mudanças não salvas do projeto atual?")).size(10.5).color(p.text));
                        ui.horizontal(|ui| {
                            if kit::button(ui, None, "abrir do kit mesmo assim", p).clicked() {
                                confirm_kit = true;
                            }
                            if kit::quiet(ui, None, "cancelar", p).clicked() {
                                self.pending_kit = None;
                            }
                        });
                    });
                }
                if !self.examples.is_empty() {
                    ui.add_space(6.0);
                    chrome::panel_head(ui, Some(icons::SPARKLES), "exemplos do kit", p);
                    let mut pick: Option<PathBuf> = None;
                    for f in &self.examples {
                        let cur = self.path.as_deref() == Some(f.as_path());
                        let r = ui.add(egui::Button::new(RichText::new(nice_stem(f)).size(11.0).color(if cur { p.accent_strong } else { p.muted })).frame(false));
                        if r.clicked() && !cur {
                            pick = Some(f.clone());
                        }
                    }
                    if let Some(f) = pick {
                        if self.dirty {
                            self.pending_kit = None;
                            self.pending_open = Some(f);
                        } else {
                            load_path = Some(f);
                        }
                    }
                }
                if !self.kit_presets.is_empty() {
                    ui.add_space(6.0);
                    chrome::panel_head(ui, Some(icons::GLOBE), "presets do repo da skill", p);
                    ui.label(RichText::new("shot.json + look.json oficiais do kit (MIT): trocam câmera, sol, céu, névoa e grau sem mexer na cena.").size(9.0).color(p.faint));
                    for dir in &self.kit_presets {
                        let r = ui
                            .add(egui::Button::new(RichText::new(kit_preset_label(dir)).size(11.0).color(p.muted)).frame(false))
                            .on_hover_text(format!("aplicar shot+look de {} ao projeto atual (cena preservada)", dir.display()));
                        if r.clicked() {
                            apply_preset = Some(dir.clone());
                        }
                    }
                }

                kit::hairline(ui, p);
                ui.add_space(4.0);
                // ── cenário ──
                ui.horizontal(|ui| {
                    chrome::panel_head(ui, Some(icons::LAYERS), "cenário", p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let total = self.project.scene.objects.len();
                        let vis = self.project.scene.objects.iter().filter(|e| e.visible).count();
                        ui.label(RichText::new(format!("{vis} de {total} visíveis")).monospace().size(9.0).color(p.faint));
                    });
                });
                ui.label(RichText::new("o olho liga e desliga a entrada; o nome, a posição, a rotação e a escala são editáveis; módulos do kit mostram o resumo dos params (kind/módulo/quadro).").size(9.5).color(p.faint));
                ui.add_space(3.0);
                if self.project.scene.objects.is_empty() {
                    ui.label(RichText::new("a cena está vazia. adicione um gerador ou importe um .tmodel ao lado.").size(10.5).color(p.faint));
                }
                let mut remove: Option<usize> = None;
                let n = self.project.scene.objects.len();
                for i in 0..n {
                    let (changed, rm) = scene_entry_ui(ui, &mut self.project.scene.objects[i], p);
                    if changed {
                        self.dirty = true;
                        self.build_dirty = true;
                    }
                    if rm {
                        remove = Some(i);
                    }
                    ui.add_space(4.0);
                }
                if let Some(i) = remove {
                    if i < self.project.scene.objects.len() {
                        self.project.scene.objects.remove(i);
                        self.dirty = true;
                        self.build_dirty = true;
                        self.status = "entrada removida da cena.".into();
                    }
                }
                ui.add_space(4.0);
            });
        });

        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            egui::ScrollArea::vertical().id_salt("cine-cena-right").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(620.0);
                // ── adicionar gerador ──
                chrome::panel_head(ui, Some(icons::PLUS), "adicionar gerador", p);
                ui.add_space(2.0);
                let kinds = [
                    ("", "cidade"),
                    ("", "quarteirão"),
                    ("", "pessoas"),
                    ("", "veículos"),
                    ("", "módulos do kit"),
                ];
                if let Some(i) = kit::segmented(ui, &kinds, self.add_kind, p) {
                    self.add_kind = i;
                }
                ui.add_space(4.0);
                match self.add_kind {
                    0 => {
                        ui.label(RichText::new("cidade — quarteirões, ruas, avenida, praça e prédios com andares; tudo determinístico pela semente.").size(10.0).color(p.faint));
                        ui.add_space(3.0);
                        let c = &mut self.cidade;
                        egui::Grid::new("cine-cidade-form").num_columns(4).spacing([10.0, 6.0]).show(ui, |ui| {
                            field_u32(ui, "colunas", &mut c.colunas, 1..=12, p);
                            field_u32(ui, "filas", &mut c.filas, 1..=12, p);
                            ui.end_row();
                            field_f32(ui, "lado do quarteirão", &mut c.quarteirao, 0.5, 20.0..=160.0, " m", p);
                            field_f32(ui, "rua", &mut c.rua, 0.5, 6.0..=40.0, " m", p);
                            ui.end_row();
                            field_u32(ui, "andares mín.", &mut c.andares_min, 1..=40, p);
                            field_u32(ui, "andares máx.", &mut c.andares_max, 1..=60, p);
                            ui.end_row();
                            field_f32(ui, "altura do andar", &mut c.andar, 0.05, 2.5..=6.0, " m", p);
                            field_f32(ui, "recuo", &mut c.recuo, 0.02, 0.0..=4.0, " m", p);
                            ui.end_row();
                            field_f32(ui, "avenida central", &mut c.avenida, 0.5, 0.0..=60.0, " m", p);
                            field_i64(ui, "semente", &mut c.semente, p);
                            ui.end_row();
                            ui.label(RichText::new("praça central", ).size(10.5).color(p.muted));
                            ui.checkbox(&mut c.praca, "com praça");
                            ui.label("");
                            ui.label("");
                            ui.end_row();
                        });
                        ui.add_space(4.0);
                        if kit::button(ui, Some(icons::PLUS), "adicionar cidade", p).clicked() {
                            add_cidade = true;
                        }
                    }
                    1 => {
                        ui.label(RichText::new("quarteirão — o bloco inicial do kit (calçada, prédios de tijolo e reboco, telhado).").size(10.0).color(p.faint));
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            ui.add_sized([110.0, 18.0], egui::Label::new(RichText::new("semente").size(10.5).color(p.muted)));
                            ui.add(egui::DragValue::new(&mut self.q_semente).speed(1.0).range(0..=999_999));
                        });
                        ui.add_space(4.0);
                        if kit::button(ui, Some(icons::PLUS), "adicionar quarteirão", p).clicked() {
                            add_quarteirao = true;
                        }
                    }
                    2 => {
                        ui.label(RichText::new("pessoas — port fiel de people.py: multidão determinística (CAST, poses, acessórios, aves e papéis) sobre o plano de ruas; quantidade limita o recorte, área x/y recorta a janela do plano em torno da origem e a semente escolhe o quadro determinístico (use posição/rotação da entrada para encaixar na cidade).").size(10.0).color(p.faint));
                        ui.add_space(3.0);
                        let f = &mut self.pessoas;
                        egui::Grid::new("cine-pessoas-form").num_columns(4).spacing([10.0, 6.0]).show(ui, |ui| {
                            field_u32(ui, "quantidade", &mut f.quantidade, 1..=400, p);
                            field_i64(ui, "semente", &mut f.semente, p);
                            ui.end_row();
                            field_f32(ui, "área x", &mut f.area_x, 0.5, 4.0..=300.0, " m", p);
                            field_f32(ui, "área y", &mut f.area_y, 0.5, 4.0..=300.0, " m", p);
                            ui.end_row();
                        });
                        ui.add_space(4.0);
                        if kit::button(ui, Some(icons::PLUS), "adicionar pessoas", p).clicked() {
                            add_pessoas = true;
                        }
                    }
                    3 => {
                        ui.label(RichText::new("veículos — port fiel de vehicles.py (sedan, táxi, van, pickup, caminhão e demais kinds) ao longo do eixo X em faixas de sentidos alternados, em z=0 em torno da origem (use posição/rotação da entrada para encaixar na cidade; modos kind/preview também via módulos do kit).").size(10.0).color(p.faint));
                        ui.add_space(3.0);
                        let f = &mut self.veiculos;
                        egui::Grid::new("cine-veiculos-form").num_columns(4).spacing([10.0, 6.0]).show(ui, |ui| {
                            field_u32(ui, "quantidade", &mut f.quantidade, 1..=80, p);
                            field_u32(ui, "faixas", &mut f.faixas, 1..=6, p);
                            ui.end_row();
                            field_f32(ui, "comprimento (eixo x)", &mut f.comprimento, 0.5, 4.0..=300.0, " m", p);
                            field_f32(ui, "largura da faixa", &mut f.largura_faixa, 0.05, 2.0..=5.0, " m", p);
                            ui.end_row();
                            field_i64(ui, "semente", &mut f.semente, p);
                            ui.end_row();
                        });
                        ui.add_space(4.0);
                        if kit::button(ui, Some(icons::PLUS), "adicionar veículos", p).clicked() {
                            add_veiculos = true;
                        }
                    }
                    _ => {
                        ui.label(RichText::new("módulos do kit — geradores de assets portados do repositório oficial (MIT); escolha o módulo, a semente e, se quiser, params em JSON (vazio = padrão do módulo).").size(10.0).color(p.faint));
                        ui.add_space(3.0);
                        let selected = self.module_sel.min(KIT_MODULES.len().saturating_sub(1));
                        self.module_sel = selected;
                        let cur = KIT_MODULES[selected];
                        egui::Grid::new("cine-modulo-form").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            ui.label(RichText::new("módulo").size(10.5).color(p.muted));
                            egui::ComboBox::from_id_salt("cine-modulo-id")
                                .width(300.0)
                                .selected_text(format!("{} · {}", cur.id, cur.label))
                                .show_ui(ui, |ui| {
                                    for (i, m) in KIT_MODULES.iter().enumerate() {
                                        ui.selectable_value(
                                            &mut self.module_sel,
                                            i,
                                            format!("{} · {}", m.id, m.label),
                                        );
                                    }
                                });
                            ui.end_row();
                            ui.label(RichText::new("semente").size(10.5).color(p.muted));
                            ui.add(
                                egui::DragValue::new(&mut self.module_seed)
                                    .speed(1.0)
                                    .range(0..=999_999),
                            );
                            ui.end_row();
                        });
                        let cur = KIT_MODULES[self.module_sel.min(KIT_MODULES.len().saturating_sub(1))];
                        ui.add_space(2.0);
                        ui.label(RichText::new(cur.desc).size(9.5).color(p.muted));
                        ui.add_space(3.0);
                        ui.label(RichText::new("params JSON (opcional)").size(10.0).color(p.muted));
                        ui.add(
                            egui::TextEdit::multiline(&mut self.module_params)
                                .hint_text("ex.: {\"kind\":\"tank_wood\"}")
                                .desired_rows(2)
                                .desired_width(f32::INFINITY)
                                .font(egui::TextStyle::Monospace),
                        );
                        let trimmed = self.module_params.trim();
                        if !trimmed.is_empty() {
                            match parse_module_params(&self.module_params) {
                                (_, Some(warn)) => {
                                    ui.label(RichText::new(warn).size(9.0).color(p.error));
                                }
                                (serde_json::Value::Null, None) => {
                                    ui.label(
                                        RichText::new("JSON nulo — params padrão do módulo.")
                                            .size(9.0)
                                            .color(p.faint),
                                    );
                                }
                                (_, None) => {
                                    ui.label(
                                        RichText::new(
                                            "JSON válido — será enviado ao gerador como params.",
                                        )
                                        .size(9.0)
                                        .color(p.faint),
                                    );
                                }
                            }
                        }
                        ui.add_space(4.0);
                        if kit::button(ui, Some(icons::PLUS), "adicionar módulo", p).clicked() {
                            add_module = true;
                        }
                    }
                }

                kit::hairline(ui, p);
                ui.add_space(4.0);
                // ── importar do modelagem ──
                chrome::panel_head(ui, Some(icons::FILE_DOWN), "importar do modelagem (.tmodel)", p);
                ui.label(RichText::new("o .tmodel é copiado para modelos/ ao lado do .tcena e entra na cena com a posição, a rotação e a escala abaixo.").size(9.5).color(p.faint));
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    if kit::button(ui, Some(icons::FOLDER_OPEN), "escolher .tmodel…", p).clicked() {
                        let dir = root.join("Modelos");
                        let start = if dir.is_dir() { dir } else { root.to_path_buf() };
                        if let Some(path) = rfd::FileDialog::new().add_filter("techne model (.tmodel)", &["tmodel"]).set_directory(start).pick_file() {
                            import_path = Some(path);
                        }
                    }
                    if kit::quiet(ui, Some(icons::REFRESH_CW), "atualizar lista", p).clicked() {
                        self.refresh_files(root);
                    }
                });
                let _ = vec3_row(ui, "posição", &mut self.imp_loc, 0.5, "", p);
                let _ = vec3_row(ui, "rotação", &mut self.imp_rot, 1.0, "°", p);
                let _ = vec3_row(ui, "escala", &mut self.imp_scale, 0.01, "", p);
                ui.add_space(2.0);
                if self.model_files.is_empty() {
                    ui.label(RichText::new("nenhum .tmodel em Modelos/ ainda — crie um no visual → modelagem ou escolha um arquivo acima.").size(10.0).color(p.faint));
                } else {
                    ui.label(RichText::new("modelos no cofre (clique para importar)").size(9.5).color(p.faint));
                    let list: Vec<String> = self.model_files.iter().take(24).cloned().collect();
                    for rel in list {
                        let r = ui.add(egui::Button::new(RichText::new(&rel).size(10.5).color(p.muted)).frame(false));
                        if r.clicked() {
                            let pb = PathBuf::from(&rel);
                            import_path = Some(if pb.is_absolute() { pb } else { root.join(&rel) });
                        }
                    }
                }

                kit::hairline(ui, p);
                ui.add_space(4.0);
                // ── construção ──
                ui.horizontal(|ui| {
                    chrome::panel_head(ui, Some(icons::REFRESH_CW), "construção da cena", p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.build_dirty {
                            ui.label(RichText::new("• há mudanças não construídas").size(9.5).color(p.accent_strong));
                        }
                    });
                });
                ui.add_space(2.0);
                if kit::button(ui, Some(icons::REFRESH_CW), "construir cena", p).clicked() {
                    rebuild_now = true;
                }
                if let Some(b) = &self.build {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!(
                            "{} peça{} · {} triângulos · {:.0} ms",
                            mil(b.objects),
                            if b.objects == 1 { "" } else { "s" },
                            mil(b.ntris),
                            b.ms
                        ))
                        .monospace()
                        .size(9.5)
                        .color(p.muted),
                    );
                    if b.errors.is_empty() {
                        ui.label(RichText::new("sem erros.").size(10.0).color(p.faint));
                    } else {
                        ui.add_space(2.0);
                        for e in &b.errors {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(kit::icon(icons::TRIANGLE_ALERT, 11.0).color(p.error));
                                ui.label(RichText::new(e).size(10.0).color(p.error));
                            });
                        }
                    }
                }
                ui.add_space(6.0);
            });
        });

        if confirm_kit {
            self.confirm_pending_kit(root);
        }
        if let Some(dir) = apply_preset {
            self.apply_kit_preset(&dir);
        }
        if let Some(path) = load_path {
            self.load_from(root, path);
        }
        if add_cidade {
            self.add_cidade();
        }
        if add_quarteirao {
            self.add_quarteirao();
        }
        if add_pessoas {
            self.add_pessoas();
        }
        if add_veiculos {
            self.add_veiculos();
        }
        if add_module {
            let _ = self.add_selected_module();
        }
        if let Some(path) = import_path {
            self.import_model(root, &path);
        }
        if rebuild_now {
            self.rebuild(root);
            self.status = "cena construída.".into();
        }
    }

    // ── aba: câmera & luz ───────────────────────────────────────────────────

    fn tab_camera(&mut self, ui: &mut egui::Ui, _root: &Path, p: Palette) {
        let w = ui.available_width();
        let (left, right) = cols(ui, (w * 0.5).max(340.0), p);
        let mut changed = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            egui::ScrollArea::vertical().id_salt("cine-cam-left").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(520.0);
                let shot = &mut self.project.shot;
                chrome::panel_head(ui, Some(icons::TARGET), "câmera", p);
                ui.add_space(3.0);
                egui::Grid::new("cine-cam-form").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(RichText::new("lente").size(10.5).color(p.muted));
                    if ui.add(egui::DragValue::new(&mut shot.lens).speed(0.5).range(8.0..=200.0).suffix(" mm")).changed() {
                        changed = true;
                    }
                    ui.end_row();
                    ui.label(RichText::new("aspecto").size(10.5).color(p.muted));
                    if ui.add(egui::DragValue::new(&mut shot.aspect).speed(0.01).range(0.4..=4.0).max_decimals(3)).changed() {
                        changed = true;
                    }
                    ui.end_row();
                    ui.label(RichText::new("quadros").size(10.5).color(p.muted));
                    ui.horizontal(|ui| {
                        if ui.add(egui::DragValue::new(&mut shot.frames).speed(1.0).range(1..=4800)).changed() {
                            changed = true;
                        }
                        ui.label(RichText::new("fps").size(10.0).color(p.faint));
                        if ui.add(egui::DragValue::new(&mut shot.fps).speed(0.5).range(1.0..=60.0)).changed() {
                            changed = true;
                        }
                    });
                    ui.end_row();
                    ui.label(RichText::new("float").size(10.5).color(p.muted));
                    if ui.add(egui::DragValue::new(&mut shot.float).speed(0.1).range(0.0..=10.0).suffix(" cm")).on_hover_text("deriva do drone e inclinação: centímetros e centésimos de grau").changed() {
                        changed = true;
                    }
                    ui.end_row();
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("proporções:").size(9.5).color(p.faint));
                    for (label, aspect) in [("2.39 cinema", 2.388f32), ("1.85", 1.85), ("16:9", 16.0 / 9.0), ("4:3", 4.0 / 3.0), ("1:1", 1.0), ("9:16", 9.0 / 16.0)] {
                        if kit::quiet(ui, None, label, p).clicked() {
                            shot.aspect = aspect;
                            changed = true;
                        }
                    }
                });
                if ui.checkbox(&mut shot.ease, "ease (suaviza o movimento com smoothstep)").changed() {
                    changed = true;
                }

                kit::hairline(ui, p);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    chrome::panel_head(ui, Some(icons::FRAME), "chaves de câmera", p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("{}", shot.camera_keys.len())).monospace().size(9.5).color(p.faint));
                    });
                });
                ui.label(RichText::new("a câmera vai da primeira à última chave; «at» é a posição (0..1) no movimento. chaves fora de ordem são reordenadas.").size(9.5).color(p.faint));
                ui.add_space(3.0);
                if shot.camera_keys.is_empty() {
                    ui.label(RichText::new("sem chaves — a câmera usa a pose padrão do kit.").size(10.5).color(p.faint));
                }
                let mut remove_key: Option<usize> = None;
                let nkeys = shot.camera_keys.len();
                for (i, k) in shot.camera_keys.iter_mut().enumerate() {
                    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(8.0).inner_margin(8.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("chave {}", i + 1)).font(kit::medium(11.0)).color(p.text));
                            ui.add_space(8.0);
                            ui.label(RichText::new("at").size(9.5).color(p.faint));
                            if ui.add(egui::DragValue::new(&mut k.at).speed(0.01).range(0.0..=1.0).max_decimals(3)).changed() {
                                changed = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add_enabled_ui(nkeys > 1, |ui| {
                                    if kit::icon_button_sized(ui, icons::TRASH_2, "remover chave", false, p, 22.0, 12.0).clicked() {
                                        remove_key = Some(i);
                                    }
                                });
                            });
                        });
                        ui.add_space(2.0);
                        if vec3_row(ui, "posição", &mut k.loc, 1.0, " m", p) {
                            changed = true;
                        }
                        if vec3_row(ui, "alvo", &mut k.look, 1.0, " m", p) {
                            changed = true;
                        }
                    });
                    ui.add_space(4.0);
                }
                if let Some(i) = remove_key {
                    if i < shot.camera_keys.len() && shot.camera_keys.len() > 1 {
                        shot.camera_keys.remove(i);
                        changed = true;
                    }
                }
                if kit::button(ui, Some(icons::PLUS), "adicionar chave", p).clicked() {
                    if let Some(last) = shot.camera_keys.last().cloned() {
                        let at = if shot.camera_keys.len() >= 2 && last.at >= 0.999 {
                            // encaixa no meio do último trecho (a ordenação põe a chave no lugar)
                            let prev = shot.camera_keys[shot.camera_keys.len() - 2].at;
                            ((prev + last.at) * 0.5).clamp(0.0, 1.0)
                        } else if shot.camera_keys.len() == 1 {
                            1.0
                        } else {
                            (last.at + 0.25).clamp(0.0, 1.0)
                        };
                        shot.camera_keys.push(CameraKey { at, loc: last.loc, look: last.look });
                    } else {
                        shot.camera_keys.push(CameraKey::default());
                    }
                    changed = true;
                }
                // mantém `at` crescente para a interpolação de `Project::camera_at`
                {
                    let keys = &mut shot.camera_keys;
                    if keys.windows(2).any(|w| w[0].at > w[1].at) {
                        keys.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
                    }
                }
                ui.add_space(4.0);
            });
        });

        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            egui::ScrollArea::vertical().id_salt("cine-cam-right").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(520.0);
                let shot = &mut self.project.shot;
                let look = &mut self.project.look;
                ui.horizontal(|ui| {
                    chrome::panel_head(ui, Some(icons::SUN), "sol e céu", p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::quiet(ui, None, "hora azul", p).clicked() {
                            apply_blue_hour(shot, look);
                            changed = true;
                        }
                        if kit::quiet(ui, None, "dia do kit", p).clicked() {
                            shot.sun = cinematica::Sun::default();
                            shot.sky = cinematica::Sky::default();
                            look.haze = Haze::default();
                            look.grade = Grade::default();
                            changed = true;
                        }
                    });
                });
                ui.add_space(2.0);
                if slider_f(ui, "elevação do sol", &mut shot.sun.elevation, -10.0..=90.0, 1, "°", p) {
                    changed = true;
                }
                if slider_f(ui, "direção da sombra", &mut shot.sun.shadow_direction, -180.0..=180.0, 1, "°", p) {
                    changed = true;
                }
                if slider_f(ui, "força do sol", &mut shot.sun.strength, 0.0..=20.0, 2, "", p) {
                    changed = true;
                }
                if rgb_row(ui, "cor do sol", &mut shot.sun.color, p) {
                    changed = true;
                }
                ui.add_space(2.0);
                ui.label(RichText::new("elevação negativa é hora azul (sol abaixo do horizonte).").size(9.5).color(p.faint));
                ui.add_space(6.0);
                if slider_f(ui, "força do céu", &mut shot.sky.strength, 0.0..=1.0, 3, "", p) {
                    changed = true;
                }
                if slider_f(ui, "saturação do céu", &mut shot.sky.saturation, 0.0..=1.0, 2, "", p) {
                    changed = true;
                }
                kit::hairline(ui, p);
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "sol {:.1}° · sombra {:.1}° · força {:.2} · cor {:.2}, {:.2}, {:.2} · céu {:.3} / {:.2}",
                        shot.sun.elevation, shot.sun.shadow_direction, shot.sun.strength, shot.sun.color[0], shot.sun.color[1], shot.sun.color[2], shot.sky.strength, shot.sky.saturation
                    ))
                    .monospace()
                    .size(9.5)
                    .color(p.muted),
                );
                ui.add_space(4.0);
                ui.label(RichText::new("o sol e o céu também iluminam a névoa (aba look: «luz do sol na névoa» e «luz do céu»).").size(9.5).color(p.faint));
            });
        });

        if changed {
            self.dirty = true;
        }
        // resumo da pose no quadro escolhido para o render
        let frames = self.project.shot.frames.max(1) as i64;
        let f = if self.frame <= 0 {
            self.project.default_frame()
        } else {
            self.frame.clamp(1, frames) as f32
        };
        let (loc, look) = self.project.camera_at(f);
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!(
                "no quadro {:.0}: câmera em ({:.0}, {:.0}, {:.0}) → alvo ({:.0}, {:.0}, {:.0})",
                f, loc[0], loc[1], loc[2], look[0], look[1], look[2]
            ))
            .monospace()
            .size(9.5)
            .color(p.faint),
        );
    }

    // ── aba: look ───────────────────────────────────────────────────────────

    fn tab_look(&mut self, ui: &mut egui::Ui, p: Palette) {
        let w = ui.available_width();
        let (left, right) = cols(ui, (w * 0.5).max(360.0), p);
        let mut changed = false;
        let look = &mut self.project.look;

        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            egui::ScrollArea::vertical().id_salt("cine-look-left").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(520.0);
                let h = &mut look.haze;
                ui.horizontal(|ui| {
                    chrome::panel_head(ui, Some(icons::ALIGN_JUSTIFY), "névoa", p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::quiet(ui, Some(icons::ROTATE_CCW), "padrão", p).clicked() {
                            *h = Haze::default();
                            changed = true;
                        }
                    });
                });
                ui.label(RichText::new("ar volumétrico entre a câmera e a cena: densidade, altura, alcance, grumos e a luz que o acende.").size(9.5).color(p.faint));
                ui.add_space(4.0);
                if slider_f(ui, "dens (densidade)", &mut h.dens, 0.0..=0.008, 4, "", p) {
                    changed = true;
                }
                if slider_f(ui, "h0 (base)", &mut h.h0, -20.0..=80.0, 1, " m", p) {
                    changed = true;
                }
                if slider_f(ui, "hs (altura)", &mut h.hs, 4.0..=160.0, 1, " m", p) {
                    changed = true;
                }
                if slider_f(ui, "floor (piso)", &mut h.floor, 0.0..=1.0, 3, "", p) {
                    changed = true;
                }
                if slider_f(ui, "lo (banco)", &mut h.lo, 0.0..=1.0, 3, "", p) {
                    changed = true;
                }
                if slider_f(ui, "y0 (início)", &mut h.y0, -100.0..=200.0, 1, " m", p) {
                    changed = true;
                }
                if slider_f(ui, "y1 (fim)", &mut h.y1, -20.0..=400.0, 1, " m", p) {
                    changed = true;
                }
                if slider_f(ui, "near", &mut h.near, 1.0..=400.0, 1, " m", p) {
                    changed = true;
                }
                if slider_f(ui, "far", &mut h.far, 20.0..=2000.0, 1, " m", p) {
                    changed = true;
                }
                if slider_f(ui, "x_clear (clareira)", &mut h.x_clear, -200.0..=200.0, 1, " m", p) {
                    changed = true;
                }
                if slider_f(ui, "g (fase)", &mut h.g, -0.95..=0.95, 2, "", p) {
                    changed = true;
                }
                if slider_f(ui, "noise (grumos)", &mut h.noise, 0.0..=1.5, 2, "", p) {
                    changed = true;
                }
                ui.add_space(4.0);
                ui.label(RichText::new("luz do sol na névoa (rgb)").size(10.0).color(p.muted));
                if rgb_row(ui, "sun", &mut h.sun, p) {
                    changed = true;
                }
                if rgb_row(ui, "sky", &mut h.sky, p) {
                    changed = true;
                }
                if vec3_row(ui, "cell (m)", &mut h.cell, 0.1, "", p) {
                    changed = true;
                }
                ui.add_space(6.0);
            });
        });

        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            egui::ScrollArea::vertical().id_salt("cine-look-right").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(520.0);
                let g = &mut look.grade;
                ui.horizontal(|ui| {
                    chrome::panel_head(ui, Some(icons::CONTRAST), "grau", p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::quiet(ui, Some(icons::ROTATE_CCW), "padrão", p).clicked() {
                            *g = Grade::default();
                            changed = true;
                        }
                    });
                });
                ui.label(RichText::new("o grau de filme em oito passos: brilho, vinheta, exposição, saturação, contraste, tom dividido, curva e grão.").size(9.5).color(p.faint));
                ui.add_space(4.0);
                if slider_f(ui, "exposure", &mut g.exposure, 0.2..=4.0, 2, "", p) {
                    changed = true;
                }
                if slider_f(ui, "contrast", &mut g.contrast, 0.5..=2.5, 2, "", p) {
                    changed = true;
                }
                if slider_f(ui, "pivot", &mut g.pivot, 0.05..=0.95, 2, "", p) {
                    changed = true;
                }
                if slider_f(ui, "sat", &mut g.sat, 0.0..=2.5, 2, "", p) {
                    changed = true;
                }
                if rgb_row(ui, "shadow", &mut g.shadow, p) {
                    changed = true;
                }
                if rgb_row(ui, "high", &mut g.high, p) {
                    changed = true;
                }
                if slider_f(ui, "vig (vinheta)", &mut g.vig, 0.0..=1.2, 2, "", p) {
                    changed = true;
                }
                if slider_f(ui, "burn (cantos)", &mut g.burn, 0.0..=1.0, 2, "", p) {
                    changed = true;
                }
                if slider_f(ui, "grain", &mut g.grain, 0.0..=0.05, 4, "", p) {
                    changed = true;
                }
                if slider_f(ui, "glow", &mut g.glow, 0.0..=0.6, 3, "", p) {
                    changed = true;
                }
                if slider_f(ui, "lift", &mut g.lift, 0.0..=0.03, 4, "", p) {
                    changed = true;
                }
                if slider_f(ui, "black", &mut g.black, 0.0..=0.2, 3, "", p) {
                    changed = true;
                }
                ui.add_space(6.0);
                ui.label(RichText::new("névoa e grau podem ser ligados e desligados no render (aba render) para comparar.").size(9.5).color(p.faint));
            });
        });

        if changed {
            self.dirty = true;
        }
    }

    // ── aba: texturas ───────────────────────────────────────────────────────

    fn tab_texturas(&mut self, ui: &mut egui::Ui, root: &Path, ctx: &egui::Context, p: Palette) {
        let full = fill_rect(ui);
        let col_w = full.width().min(1080.0);
        let col = egui::Rect::from_min_max(full.min, egui::pos2(full.min.x + col_w, full.max.y));
        ui.allocate_rect(full, Sense::hover());
        let tex_dir = cenas_dir(root).join("texturas");
        let busy = self.map_job.is_some() || self.map_export_rx.is_some();
        ui.scope_builder(egui::UiBuilder::new().max_rect(col.shrink2(egui::vec2(12.0, 8.0))), |ui| {
            egui::ScrollArea::vertical().id_salt("cine-texturas").auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        if kit::primary_icon(ui, icons::SPARKLES, "gerar mapas procedurais", p).clicked() {
                            self.start_maps(None, ctx);
                        }
                        if kit::button(ui, Some(icons::DOWNLOAD), "exportar PNGs", p).clicked() {
                            self.export_maps(root, &tex_dir, ctx);
                        }
                    });
                    if busy {
                        let _ = ui.spinner();
                    }
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("15 mapas sem cor, sem emenda: R = tom, G = altura (relevo), B = máscara. gerados em segundo plano (uma vez) e guardados na memória; os PNGs de 16-bit vão para Dev/cenas/texturas/.")
                        .size(10.0)
                        .color(p.faint),
                );
                if !self.map_status.is_empty() {
                    ui.add_space(2.0);
                    ui.label(RichText::new(&self.map_status).size(10.5).color(if self.maps.is_some() { p.muted } else { p.faint }));
                }
                ui.add_space(8.0);
                if self.thumbs.is_empty() {
                    let card = egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12.0).inner_margin(16.0);
                    card.show(ui, |ui| {
                        ui.set_width(360.0);
                        ui.label(RichText::new("os mapas ainda não foram gerados").font(kit::serif(20.0)).color(p.text));
                        ui.add_space(3.0);
                        ui.label(RichText::new("clique em «gerar mapas procedurais». são 15 texturas procedurais (tijolo, reboco, asfalto, calçada, ferrugem, madeira…) que os materiais da cidade usam no render.").size(11.0).color(p.muted));
                    });
                } else {
                    let desc = |name: &str| -> &'static str {
                        match name {
                            "grime" => "manchas e sujeira",
                            "streaks" => "escorridos",
                            "brick" => "tijolo",
                            "stucco" => "reboco e rachaduras",
                            "roof" => "telhado",
                            "asphalt" => "asfalto",
                            "sidewalk" => "calçada",
                            "gravel" => "cascalho",
                            "asph_macro" => "asfalto macro",
                            "pavers" => "pedras de piso",
                            "limestone" => "pedra calcária",
                            "concrete" => "concreto",
                            "galv" => "metal galvanizado",
                            "rust" => "ferrugem",
                            "wood" => "madeira",
                            _ => "",
                        }
                    };
                    egui::Grid::new("cine-map-grid").num_columns(4).spacing([14.0, 14.0]).show(ui, |ui| {
                        for (i, (name, tex, size)) in self.thumbs.iter().enumerate() {
                            egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(8.0).inner_margin(8.0).show(ui, |ui| {
                                ui.set_width(128.0);
                                let (rect, resp) = ui.allocate_exact_size(egui::vec2(112.0, 112.0), Sense::hover());
                                ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                                ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
                                let _ = resp.on_hover_text(format!("{name} · {size}×{size} px · R tom, G altura, B máscara"));
                                ui.add_space(4.0);
                                ui.label(RichText::new(*name).font(kit::medium(11.0)).color(p.text));
                                ui.label(RichText::new(format!("{} · {size} px", desc(name))).size(9.0).color(p.faint));
                            });
                            if (i + 1) % 4 == 0 {
                                ui.end_row();
                            }
                        }
                    });
                }
                ui.add_space(8.0);
            });
        });
    }

    // ── aba: render ─────────────────────────────────────────────────────────

    fn tab_render(&mut self, ui: &mut egui::Ui, root: &Path, ctx: &egui::Context, p: Palette) {
        let (left, right) = cols(ui, 330.0, p);
        let mut start_preview = false;
        let mut start_final = false;
        let mut pick_save = false;
        let busy = self.job.is_some();
        let frames = self.project.shot.frames.max(1) as i64;

        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            egui::ScrollArea::vertical().id_salt("cine-render-left").auto_shrink([false, false]).show(ui, |ui| {
                chrome::panel_head(ui, Some(icons::CLAPPERBOARD), "render", p);
                ui.add_space(3.0);
                egui::Grid::new("cine-render-form").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label(RichText::new("largura").size(10.5).color(p.muted));
                    ui.add(egui::DragValue::new(&mut self.render_w).speed(4.0).range(64..=3840).suffix(" px"));
                    ui.end_row();
                    ui.label(RichText::new("amostras").size(10.5).color(p.muted));
                    ui.add(egui::DragValue::new(&mut self.render_spp).speed(0.5).range(1..=256).suffix(" spp"));
                    ui.end_row();
                    ui.label(RichText::new("quadro").size(10.5).color(p.muted));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.frame).speed(1.0).range(0..=frames));
                        if kit::quiet(ui, None, "meio", p).on_hover_text("o quadro do meio do movimento (0 = automático)").clicked() {
                            self.frame = 0;
                        }
                    });
                    ui.end_row();
                });
                ui.label(RichText::new(format!("0 = quadro do meio ({}); o movimento vai de 1 a {}.", self.project.default_frame().round() as i64, frames)).size(9.5).color(p.faint));
                ui.add_space(4.0);
                ui.checkbox(&mut self.opt_haze, "névoa volumétrica");
                ui.checkbox(&mut self.opt_grade, "grau de filme");
                ui.add_space(8.0);
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal(|ui| {
                        if kit::primary(ui, "prévia", p).clicked() {
                            start_preview = true;
                        }
                        if kit::button(ui, Some(icons::SPARKLES), "renderizar final", p).clicked() {
                            start_final = true;
                        }
                    });
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new(format!(
                        "prévia: {} px · {} spp (largura e amostras acima). final: {} px · {} spp (mínimo 1200 px e 48 spp).",
                        self.render_w,
                        self.render_spp,
                        self.render_w.max(1200),
                        self.render_spp.max(48)
                    ))
                    .size(9.5)
                    .color(p.faint),
                );
                ui.add_space(8.0);
                if let Some(job) = &self.job {
                    progress_bar(ui, self.progress, p);
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{:.0}%", self.progress * 100.0)).monospace().size(10.0).color(p.text));
                        ui.label(RichText::new(format!("{} · {}", job.label, self.progress_label)).size(10.0).color(p.muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{:.1} s", job.started.elapsed().as_secs_f32())).monospace().size(9.5).color(p.faint));
                        });
                    });
                    ui.label(RichText::new("roda em segundo plano; pode trocar de aba enquanto isso.").size(9.5).color(p.faint));
                } else if !self.render_info.is_empty() {
                    ui.label(RichText::new(&self.render_info).size(10.0).color(p.muted));
                } else {
                    ui.label(RichText::new("nenhum render ainda.").size(10.0).color(p.faint));
                }
                if let Some(e) = &self.render_error {
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(kit::icon(icons::TRIANGLE_ALERT, 11.0).color(p.error));
                        ui.label(RichText::new(e).size(10.0).color(p.error));
                    });
                }
                ui.add_space(8.0);
                ui.add_enabled_ui(self.still.is_some() && !busy, |ui| {
                    if kit::button(ui, Some(icons::SAVE), "salvar PNG 16-bit…", p).clicked() {
                        pick_save = true;
                    }
                });
                ui.label(RichText::new(format!("padrão: Dev/cenas/saidas/{}_render.png", self.slug())).monospace().size(9.0).color(p.faint));
                if let Some(last) = &self.last_png {
                    ui.label(RichText::new(format!("último salvo: {}", rel_to(root, last))).monospace().size(9.0).color(p.faint));
                }
                ui.add_space(8.0);
            });
        });

        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            egui::ScrollArea::vertical().id_salt("cine-render-right").auto_shrink([false, false]).show(ui, |ui| {
                if let (Some(tex), Some(still)) = (&self.render_tex, &self.still) {
                    let avail_w = ui.available_width().max(200.0);
                    let max_h = (right.height() - 10.0).max(200.0);
                    let mut w = avail_w;
                    let mut h = w * still.h as f32 / still.w.max(1) as f32;
                    if h > max_h {
                        h = max_h;
                        w = h * still.w as f32 / still.h.max(1) as f32;
                    }
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(avail_w, h), Sense::hover());
                    let img_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(w, h));
                    ui.painter().image(tex.id(), img_rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                    ui.painter().rect_stroke(img_rect.expand(1.0), 0.0, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
                    ui.add_space(6.0);
                    ui.label(RichText::new(&self.render_info).size(10.0).color(p.faint));
                } else {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12.0).inner_margin(18.0).show(ui, |ui| {
                            ui.set_width(360.0);
                            ui.label(RichText::new(if busy { "renderizando…" } else { "nenhuma prévia ainda" }).font(kit::serif(22.0)).color(p.text));
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(if busy {
                                    "o render roda em segundo plano; a imagem aparece aqui quando fica pronta."
                                } else {
                                    "escolha a largura e as amostras à esquerda e clique em prévia. a imagem aparece aqui ao terminar."
                                })
                                .size(11.0)
                                .color(p.muted),
                            );
                        });
                    });
                }
            });
        });

        if start_preview {
            let w = self.render_w.clamp(64, 3840);
            let spp = self.render_spp.clamp(1, 256);
            self.start_render(root, ctx, w, spp, false);
        }
        if start_final {
            let w = self.render_w.clamp(64, 3840).max(1200);
            let spp = self.render_spp.clamp(1, 256).max(48);
            self.start_render(root, ctx, w, spp, true);
        }
        if pick_save {
            self.save_png_dialog(root);
        }
    }

    // ── aba: exportar ───────────────────────────────────────────────────────

    fn tab_exportar(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        ctx: &egui::Context,
        p: Palette,
    ) -> Option<CineAct> {
        let mut act: Option<CineAct> = None;
        let mut save_png = false;
        let mut do_tmodel = false;
        let mut do_obj = false;
        let mut do_maps = false;
        let mut do_save = false;
        let mut do_save_as = false;
        let mut open_model: Option<PathBuf> = None;
        let mut send_work = false;
        let full = fill_rect(ui);
        let col_w = full.width().min(820.0);
        let col = egui::Rect::from_min_max(full.min, egui::pos2(full.min.x + col_w, full.max.y));
        ui.allocate_rect(full, Sense::hover());
        let tex_dir = cenas_dir(root).join("texturas");
        let maps_busy = self.map_job.is_some() || self.map_export_rx.is_some();
        let slug_s = self.slug();

        ui.scope_builder(egui::UiBuilder::new().max_rect(col.shrink2(egui::vec2(12.0, 8.0))), |ui| {
            egui::ScrollArea::vertical().id_salt("cine-exportar").auto_shrink([false, false]).show(ui, |ui| {
                // ── imagem ──
                card(ui, p, icons::IMAGE_DOWN, "imagem", |ui| {
                    if let Some(still) = &self.still {
                        ui.label(RichText::new(format!("último render na memória: {}×{} px — {}", still.w, still.h, self.render_info)).size(10.5).color(p.muted));
                    } else {
                        ui.label(RichText::new("nenhum render na memória ainda — faça uma prévia ou o final na aba render.").size(10.5).color(p.faint));
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(self.still.is_some(), |ui| {
                            if kit::button(ui, Some(icons::IMAGE_DOWN), "salvar PNG 16-bit…", p).clicked() {
                                save_png = true;
                            }
                        });
                        ui.label(RichText::new(format!("padrão: Dev/cenas/saidas/{}_render.png", slug_s)).monospace().size(9.0).color(p.faint));
                    });
                    if let Some(last) = &self.last_png {
                        ui.label(RichText::new(format!("salvo: {}", rel_to(root, last))).monospace().size(9.0).color(p.faint));
                    }
                });
                ui.add_space(8.0);

                // ── modelos ──
                card(ui, p, icons::SHAPES, "modelos para o visual e o jogo", |ui| {
                    ui.label(RichText::new("o motor constrói a cena (geradores + .tmodel) e grava em Modelos/. o .tmodel abre no modo modelagem do estúdio visual; o .obj (+ .mtl) serve ao jogo e a outras ferramentas.").size(10.0).color(p.faint));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if kit::button(ui, Some(icons::FILE_DOWN), "exportar .tmodel", p).clicked() {
                            do_tmodel = true;
                        }
                        if kit::button(ui, Some(icons::FILE_DOWN), "exportar .obj (+ .mtl)", p).clicked() {
                            do_obj = true;
                        }
                        ui.add_enabled_ui(self.last_tmodel.is_some(), |ui| {
                            if kit::button(ui, Some(icons::PEN_TOOL), "abrir no modelagem", p).clicked() {
                                open_model = self.last_tmodel.clone();
                            }
                        });
                    });
                    ui.label(RichText::new(format!("destino: Modelos/{}.tmodel · Modelos/{}.obj", slug_s, slug_s)).monospace().size(9.0).color(p.faint));
                    if let Some(t) = &self.last_tmodel {
                        ui.label(RichText::new(format!("último .tmodel: {}", rel_to(root, t))).monospace().size(9.0).color(p.muted));
                    }
                    if let Some(o) = &self.last_obj {
                        ui.label(RichText::new(format!("último .obj: {}", rel_to(root, o))).monospace().size(9.0).color(p.muted));
                    }
                });
                ui.add_space(8.0);

                // ── texturas ──
                card(ui, p, icons::LAYERS, "mapas PNG", |ui| {
                    ui.label(RichText::new("os 15 mapas procedurais em PNG 16-bit (R tom, G altura, B máscara). se ainda não foram gerados, são gerados agora em segundo plano e gravados direto na pasta.").size(10.0).color(p.faint));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!maps_busy, |ui| {
                            if kit::button(ui, Some(icons::DOWNLOAD), "exportar mapas PNG", p).clicked() {
                                do_maps = true;
                            }
                        });
                        if maps_busy {
                            let _ = ui.spinner();
                        }
                        ui.label(RichText::new(format!("destino: {}", rel_to(root, &tex_dir))).monospace().size(9.0).color(p.faint));
                    });
                    if !self.map_status.is_empty() {
                        ui.label(RichText::new(&self.map_status).size(10.0).color(p.muted));
                    }
                });
                ui.add_space(8.0);

                // ── projeto e obra ──
                card(ui, p, icons::SHARE_2, "projeto e obra", |ui| {
                    if let Some(path) = &self.path {
                        ui.label(
                            RichText::new(format!("projeto: {} · {}", rel_to(root, path), if self.dirty { "com mudanças não salvas" } else { "salvo" }))
                                .monospace()
                                .size(10.0)
                                .color(p.muted),
                        );
                    } else {
                        ui.label(RichText::new(format!("projeto ainda não salvo — «salvar» grava em Dev/cenas/{}.tcena.", slug_s)).size(10.5).color(p.muted));
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if kit::button(ui, Some(icons::SAVE), "salvar projeto", p).clicked() {
                            do_save = true;
                        }
                        if kit::button(ui, None, "salvar como…", p).clicked() {
                            do_save_as = true;
                        }
                        if kit::primary_icon(ui, icons::SHARE_2, "enviar para obra", p).clicked() {
                            send_work = true;
                        }
                    });
                    ui.label(RichText::new("o .tcena fica em Dev/cenas/; PNGs em Dev/cenas/saidas/ e mapas em Dev/cenas/texturas/ (mídia do cofre, visível no cinema e no visual); .tmodel e .obj em Modelos/ (modelagem e jogo). «enviar para obra» leva o .tcena para a obra aberta no hub.").size(9.5).color(p.faint));
                });
                ui.add_space(8.0);
            });
        });

        if save_png {
            self.save_png_dialog(root);
        }
        if do_tmodel {
            self.export_tmodel(root);
        }
        if do_obj {
            self.export_obj(root);
        }
        if do_maps {
            self.export_maps(root, &tex_dir, ctx);
        }
        if do_save {
            self.save(root, false);
        }
        if do_save_as {
            self.save(root, true);
        }
        if let Some(path) = open_model {
            self.status = format!("abrindo {} no modelagem…", rel_to(root, &path));
            act = Some(CineAct::OpenInModel(path));
        }
        if send_work {
            if self.path.is_none() {
                self.save(root, false);
            }
            if let Some(path) = self.path.clone() {
                match path.strip_prefix(root) {
                    Ok(rel) => {
                        let rel = rel.to_string_lossy().replace('\\', "/");
                        let title = if self.project.name.trim().is_empty() {
                            "cidade cinemática".to_string()
                        } else {
                            self.project.name.clone()
                        };
                        act = Some(CineAct::SendToWork(Asset::new(
                            techne_core::techne::Studio::Dev,
                            rel,
                            title,
                            "cidade cinemática",
                        )));
                    }
                    Err(_) => {
                        self.status = "salve o .tcena dentro do cofre para enviar à obra.".into();
                    }
                }
            }
        }
        act
    }
}

// ── peças de interface ──────────────────────────────────────────────────────

fn fill_rect(ui: &egui::Ui) -> egui::Rect {
    let mut r = ui.available_rect_before_wrap();
    let bottom = ui.ctx().content_rect().bottom() - 14.0;
    if bottom.is_finite() && bottom > r.min.y {
        r.max.y = r.max.y.min(bottom);
    }
    r
}

/// Duas colunas com um fio entre elas: a esquerda com a largura pedida, a
/// direita com o resto. Devolve os dois retângulos já com margem interna.
fn cols(ui: &mut egui::Ui, left_w: f32, p: Palette) -> (egui::Rect, egui::Rect) {
    let full = fill_rect(ui);
    let w = full.width();
    let lw = left_w.clamp(120.0, (w - 120.0).max(120.0));
    let left = egui::Rect::from_min_max(full.min, egui::pos2(full.min.x + lw, full.max.y));
    let right = egui::Rect::from_min_max(egui::pos2(left.max.x + 1.0, full.min.y), full.max);
    ui.painter()
        .vline(left.max.x, left.y_range(), Stroke::new(1.0_f32, p.border));
    ui.allocate_rect(full, Sense::hover());
    (
        left.shrink2(egui::vec2(10.0, 8.0)),
        right.shrink2(egui::vec2(14.0, 8.0)),
    )
}

fn card(ui: &mut egui::Ui, p: Palette, glyph: &str, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(p.bg_secondary)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(10.0)
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            chrome::panel_head(ui, Some(glyph), title, p);
            ui.add_space(4.0);
            add(ui);
        });
}

fn slider_f(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    decimals: usize,
    suffix: &'static str,
    p: Palette,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized(
            [140.0, 18.0],
            egui::Label::new(RichText::new(label).size(10.5).color(p.muted)),
        );
        let avail = (ui.available_width() - 6.0).clamp(130.0, 300.0);
        let mut s = egui::Slider::new(v, range).fixed_decimals(decimals);
        if !suffix.is_empty() {
            s = s.suffix(suffix);
        }
        if ui.add_sized([avail, 18.0], s).changed() {
            changed = true;
        }
    });
    changed
}

fn rgb_row(ui: &mut egui::Ui, label: &str, c: &mut [f32; 3], p: Palette) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized(
            [140.0, 18.0],
            egui::Label::new(RichText::new(label).size(10.5).color(p.muted)),
        );
        if ui.color_edit_button_rgb(c).changed() {
            changed = true;
        }
        let sw = Color32::from_rgb(f2u8(c[0] / 1.5), f2u8(c[1] / 1.5), f2u8(c[2] / 1.5));
        let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 10.0), Sense::hover());
        ui.painter().rect_filled(r, 2.0, sw);
        ui.label(
            RichText::new(format!("{:.2}, {:.2}, {:.2}", c[0], c[1], c[2]))
                .monospace()
                .size(9.5)
                .color(p.faint),
        );
    });
    changed
}

fn vec3_row(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut [f32; 3],
    speed: f64,
    suffix: &'static str,
    p: Palette,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add_sized(
            [54.0, 18.0],
            egui::Label::new(RichText::new(label).size(9.5).color(p.faint)),
        );
        for (k, axis) in ["x ", "y ", "z "].iter().enumerate() {
            let mut dv = egui::DragValue::new(&mut v[k])
                .speed(speed)
                .prefix(*axis)
                .max_decimals(2);
            if !suffix.is_empty() {
                dv = dv.suffix(suffix);
            }
            if ui.add(dv).changed() {
                changed = true;
            }
        }
    });
    changed
}

fn field_u32(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    p: Palette,
) {
    ui.label(RichText::new(label).size(10.5).color(p.muted));
    ui.add(egui::DragValue::new(v).speed(0.15).range(range));
}

fn field_i64(ui: &mut egui::Ui, label: &str, v: &mut i64, p: Palette) {
    ui.label(RichText::new(label).size(10.5).color(p.muted));
    ui.add(egui::DragValue::new(v).speed(1.0).range(0..=999_999));
}

fn field_f32(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut f32,
    speed: f64,
    range: std::ops::RangeInclusive<f32>,
    suffix: &'static str,
    p: Palette,
) {
    ui.label(RichText::new(label).size(10.5).color(p.muted));
    let mut dv = egui::DragValue::new(v)
        .speed(speed)
        .range(range)
        .max_decimals(2);
    if !suffix.is_empty() {
        dv = dv.suffix(suffix);
    }
    ui.add(dv);
}

/// Uma entrada do cenário: olho, nome, gerador/modelo, semente, posição, rotação e
/// escala. Devolve (mudou, remover).
fn scene_entry_ui(ui: &mut egui::Ui, e: &mut SceneEntry, p: Palette) -> (bool, bool) {
    let mut changed = false;
    let mut remove = false;
    egui::Frame::new()
        .fill(p.bg_secondary)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(8.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if chrome::eye(ui, e.visible, p).clicked() {
                    e.visible = !e.visible;
                    changed = true;
                }
                let r = ui.add(
                    egui::TextEdit::singleline(&mut e.name)
                        .desired_width(150.0)
                        .hint_text("nome"),
                );
                if r.changed() {
                    changed = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::icon_button_sized(
                        ui,
                        icons::TRASH_2,
                        "remover da cena",
                        false,
                        p,
                        22.0,
                        12.0,
                    )
                    .clicked()
                    {
                        remove = true;
                    }
                });
            });
            let kind = match (e.generator.as_deref(), e.model.as_deref()) {
                (Some(g), _) if !g.is_empty() => format!("gerador · {g}"),
                (_, Some(m)) if !m.is_empty() => format!("modelo · {m}"),
                _ => "sem gerador nem modelo".to_string(),
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(&kind).monospace().size(9.0).color(
                    if e.generator.is_some() || e.model.is_some() {
                        p.faint
                    } else {
                        p.error
                    },
                ));
                if e.generator.is_some() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::DragValue::new(&mut e.seed)
                                    .speed(1.0)
                                    .range(0..=999_999)
                                    .prefix("semente "),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    });
                }
            });
            match e.generator.as_deref() {
                Some("cidade") => {
                    ui.label(
                        RichText::new(cidade_summary(&e.params))
                            .size(9.0)
                            .color(p.faint),
                    );
                }
                Some("pessoas") => {
                    ui.label(
                        RichText::new(pessoas_summary(&e.params))
                            .size(9.0)
                            .color(p.faint),
                    );
                }
                Some("veiculos") => {
                    let module_mode = ["kind", "tipo", "preview"]
                        .iter()
                        .any(|k| e.params.get(*k).is_some());
                    let text = if module_mode {
                        module_summary("veiculos", &e.params)
                    } else {
                        veiculos_summary(&e.params)
                    };
                    ui.label(RichText::new(text).size(9.0).color(p.faint))
                        .on_hover_text(
                            "posição, rotação e escala editáveis como nas demais entradas.",
                        );
                }
                Some(g) if kit_module_by_id(g).is_some() => {
                    ui.label(
                        RichText::new(module_summary(g, &e.params))
                            .size(9.0)
                            .color(p.faint),
                    )
                    .on_hover_text("posição, rotação e escala editáveis como nas demais entradas.");
                }
                Some(_) if !e.params.is_null() => {
                    let raw = e.params.to_string();
                    let cut: String = raw.chars().take(120).collect();
                    ui.label(
                        RichText::new(format!("params {cut}"))
                            .size(9.0)
                            .color(p.faint),
                    );
                }
                _ => {}
            }
            ui.add_space(2.0);
            if vec3_row(ui, "posição", &mut e.location, 0.5, "", p) {
                changed = true;
            }
            if vec3_row(ui, "rotação", &mut e.rotation, 1.0, "°", p) {
                changed = true;
            }
            if vec3_row(ui, "escala", &mut e.scale, 0.01, "", p) {
                changed = true;
            }
        });
    (changed, remove)
}

fn progress_bar(ui: &mut egui::Ui, frac: f32, p: Palette) {
    let w = ui.available_width().clamp(120.0, 300.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 4.0), Sense::hover());
    ui.painter().rect_filled(rect, 2.0, p.border);
    let fw = rect.width() * frac.clamp(0.0, 1.0);
    if fw > 0.5 {
        let fill = egui::Rect::from_min_size(rect.min, egui::vec2(fw, rect.height()));
        ui.painter().rect_filled(fill, 2.0, p.accent_strong);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_novo_quarteirao_e_de_dia_com_o_look_do_kit() {
        let p = starter_project();
        assert_eq!(p.format, cinematica::FORMAT);
        assert_eq!(p.scene.objects.len(), 1);
        let e = &p.scene.objects[0];
        assert_eq!(e.generator.as_deref(), Some("quarteirao"));
        assert!(e.visible);
        assert_eq!(e.scale, [1.0, 1.0, 1.0]);
        assert_eq!(p.shot.sun.elevation, 27.0);
        assert_eq!(p.shot.sun.strength, 6.9);
        assert_eq!(p.shot.sky.strength, 0.115);
        assert_eq!(p.shot.sky.saturation, 0.52);
        let look = Look::default();
        assert_eq!(p.look.haze.dens, look.haze.dens);
        assert_eq!(p.look.grade.exposure, look.grade.exposure);
    }

    #[test]
    fn o_modo_salva_e_reabre_o_tcena_no_cofre() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mut s = CineState::default();
        assert!(s.save_to(root, cenas_dir(root).join("quarteirao-do-cais.tcena")));
        assert!(!s.dirty);
        assert!(root.join("Dev/cenas/quarteirao-do-cais.tcena").is_file());
        let mut back = CineState::default();
        back.load_from(root, root.join("Dev/cenas/quarteirao-do-cais.tcena"));
        assert_eq!(back.project.scene.objects.len(), 1);
        assert_eq!(back.project.name, "quarteirão do cais");
        assert_eq!(back.project.format, cinematica::FORMAT);
    }

    #[test]
    fn a_cidade_escreve_os_parametros_em_portugues() {
        let f = CidadeForm {
            colunas: 3,
            filas: 2,
            andares_min: 9,
            andares_max: 5,
            praca: true,
            semente: 42,
            ..Default::default()
        };
        let v = f.params();
        assert_eq!(v["colunas"], 3);
        assert_eq!(v["filas"], 2);
        assert_eq!(v["andares_min"], 5);
        assert_eq!(v["andares_max"], 9);
        assert_eq!(v["praca"], 1);
        assert_eq!(v["semente"], 42);
        assert!(v["quarteirao"].is_number());
        assert!(v["rua"].is_number());
        assert!(v["andar"].is_number());
        assert!(v["recuo"].is_number());
        assert!(v["avenida"].is_number());
    }

    #[test]
    fn importar_tmodel_copia_para_modelos_e_entra_na_cena() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let src_dir = root.join("Modelos");
        std::fs::create_dir_all(&src_dir).unwrap();
        let src = src_dir.join("torre.tmodel");
        std::fs::write(&src, "{}").unwrap();
        let mut s = CineState {
            imp_loc: [10.0, 20.0, 0.0],
            ..Default::default()
        };
        s.import_model(root, &src);
        let last = s.project.scene.objects.last().unwrap();
        assert_eq!(last.model.as_deref(), Some("modelos/torre.tmodel"));
        assert_eq!(last.location, [10.0, 20.0, 0.0]);
        assert!(root.join("Dev/cenas/modelos/torre.tmodel").is_file());
        assert!(s.dirty);
        // salvar em outra pasta leva os modelos junto
        let other = root.join("Dev/cenas/copia/cidade.tcena");
        assert!(s.save_to(root, other));
        assert!(root.join("Dev/cenas/copia/modelos/torre.tmodel").is_file());
    }

    #[test]
    fn a_hora_azul_poe_o_sol_abaixo_do_horizonte() {
        let mut shot = Shot::default();
        let mut look = Look::default();
        apply_blue_hour(&mut shot, &mut look);
        assert!(shot.sun.elevation < 0.0);
        assert!(shot.sky.strength > cinematica::Sky::default().strength);
    }

    fn preset(nome: &str) -> PathBuf {
        let dir = kit_presets_dir().expect("pasta de presets do kit");
        list_kit_presets(&dir)
            .into_iter()
            .find(|p| kit_preset_name(p) == nome)
            .unwrap_or_else(|| panic!("preset {nome} não encontrado em {}", dir.display()))
    }

    #[test]
    fn descobre_os_presets_harbour_e_village_do_repo_da_skill() {
        let dir = kit_presets_dir().expect("kit_presets_dir");
        assert!(dir.is_dir(), "{}", dir.display());
        let presets = list_kit_presets(&dir);
        let names: Vec<String> = presets.iter().map(|p| kit_preset_name(p)).collect();
        assert!(names.iter().any(|n| n == "harbour"), "{names:?}");
        assert!(names.iter().any(|n| n == "village"), "{names:?}");
        for p in &presets {
            assert!(p.join("shot.json").is_file());
            assert!(p.join("look.json").is_file());
        }
        assert_eq!(
            kit_preset_label(&dir.join("harbour")),
            "harbour — amanhecer"
        );
        assert_eq!(
            kit_preset_label(&dir.join("village")),
            "village — crepúsculo"
        );
        // pasta sem o par não entra na lista
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("vazio")).unwrap();
        std::fs::create_dir_all(d.path().join("so_shot")).unwrap();
        std::fs::write(d.path().join("so_shot/shot.json"), "{}").unwrap();
        assert!(list_kit_presets(d.path()).is_empty());
    }

    #[test]
    fn aplicar_preset_do_kit_troca_shot_e_look_preservando_a_cena() {
        let mut s = CineState::default();
        assert_eq!(s.project.name, "quarteirão do cais");
        assert_eq!(s.project.scene.objects.len(), 1);
        let gen = s.project.scene.objects[0].generator.clone();
        assert!(s.apply_kit_preset(&preset("harbour")));
        assert!(s.dirty);
        assert!((s.project.shot.lens - 26.5).abs() < 1e-3);
        assert!((s.project.look.grade.exposure - 1.85).abs() < 1e-3);
        assert_eq!(s.project.name, "quarteirão do cais");
        assert_eq!(s.project.scene.objects.len(), 1);
        assert_eq!(s.project.scene.objects[0].generator, gen);
        assert!(s.status.contains("harbour"));
        assert!(s.status.contains("cena preservada"));
        // village também aplica e troca sol/grau
        assert!(s.apply_kit_preset(&preset("village")));
        assert!((s.project.shot.sun.strength - 7.0).abs() < 1e-3);
        assert!((s.project.look.grade.contrast - 1.33).abs() < 1e-3);

        // par inválido: nada muda e o erro vira status
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("shot.json"), "{ não é json").unwrap();
        std::fs::write(d.path().join("look.json"), "{}").unwrap();
        let lens = s.project.shot.lens;
        let name = s.project.name.clone();
        assert!(!s.apply_kit_preset(d.path()));
        assert_eq!(s.project.shot.lens, lens);
        assert_eq!(s.project.name, name);
        assert_eq!(s.project.scene.objects.len(), 1);
        assert!(s.status.contains("não consegui aplicar"), "{}", s.status);
    }

    #[test]
    fn exporta_shot_look_do_kit_e_reabre_com_from_kit() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mut s = CineState::default();
        s.project.name = "praça exportada".into();
        assert!(s.path.is_none());
        let out = root.join("par-exportado");
        assert!(s.export_kit_to(root, &out));
        assert!(out.join("shot.json").is_file());
        assert!(out.join("look.json").is_file());
        let mut entries: Vec<String> = std::fs::read_dir(&out)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        entries.sort();
        assert_eq!(
            entries,
            vec!["look.json".to_string(), "shot.json".to_string()]
        );
        assert!(s.status.contains("exportados"), "{}", s.status);

        // o par exportado reabre pelo caminho oficial do core
        let back = Project::from_kit(&out.join("shot.json"), &out.join("look.json")).unwrap();
        assert!((back.shot.lens - s.project.shot.lens).abs() < 1e-6);
        assert_eq!(back.shot.frames, s.project.shot.frames);
        assert_eq!(back.shot.sun.elevation, s.project.shot.sun.elevation);
        assert_eq!(back.look.haze.dens, s.project.look.haze.dens);
        assert_eq!(back.look.grade.exposure, s.project.look.grade.exposure);
        assert!(back.scene.objects.is_empty());
    }

    #[test]
    fn abrir_projeto_do_kit_protege_edicoes_nao_salvas() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let shot = preset("harbour").join("shot.json");
        let mut s = CineState {
            project: starter_project(),
            ..Default::default()
        };
        s.project.name = "meu trabalho".into();
        s.dirty = true;

        // com dirty, só pede confirmação e não descarta nada
        s.try_open_kit(root, &shot);
        assert!(s.pending_kit.is_some());
        assert_eq!(s.project.name, "meu trabalho");
        assert_eq!(s.project.scene.objects.len(), 1);
        assert!(s.dirty);
        // confirmar abre o projeto do kit: nome da pasta, cena vazia, não salvo
        assert!(s.confirm_pending_kit(root));
        assert!(s.pending_kit.is_none());
        assert_eq!(s.project.name, "harbour");
        assert!(s.project.scene.objects.is_empty());
        assert!(s.path.is_none());
        assert!(s.dirty);
        assert!(s.status.contains("cena vazia"), "{}", s.status);
        assert!((s.project.shot.lens - 26.5).abs() < 1e-3);

        // sem dirty abre direto
        let mut s2 = CineState {
            dirty: false,
            ..Default::default()
        };
        s2.try_open_kit(root, &shot);
        assert!(s2.pending_kit.is_none());
        assert_eq!(s2.project.name, "harbour");

        // par sem look.json ao lado: erro na status, projeto intacto
        let broken = root.join("sem_look");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join("shot.json"), "{}").unwrap();
        let mut s3 = CineState::default();
        s3.project.name = "intacto".into();
        s3.dirty = true;
        s3.try_open_kit(root, &broken.join("shot.json"));
        assert!(s3.pending_kit.is_none());
        assert_eq!(s3.project.name, "intacto");
        assert!(s3.status.contains("look.json"), "{}", s3.status);
    }

    #[test]
    fn adicionar_pessoas_e_veiculos_cria_entradas_com_params_e_seed() {
        let mut s = CineState::default();
        let before = s.project.scene.objects.len();
        s.dirty = false;
        s.build_dirty = false;
        s.pessoas.quantidade = 25;
        s.pessoas.area_x = 30.0;
        s.pessoas.area_y = 12.0;
        s.pessoas.semente = 77;
        s.add_pessoas();
        let e = s.project.scene.objects.last().unwrap();
        assert_eq!(s.project.scene.objects.len(), before + 1);
        assert_eq!(e.name, "pessoas");
        assert_eq!(e.generator.as_deref(), Some("pessoas"));
        assert_eq!(e.seed, 77);
        assert_eq!(e.params["quantidade"], 25);
        assert_eq!(e.params["area_x"].as_f64(), Some(30.0));
        assert_eq!(e.params["area_y"].as_f64(), Some(12.0));
        assert_eq!(e.location, [0.0; 3]);
        assert!(e.visible);
        assert!(s.dirty && s.build_dirty);
        assert!(s.status.contains("«pessoas»"), "{}", s.status);
        assert_eq!(s.pessoas.semente, 78);
        let pessoas_params = s.project.scene.objects.last().unwrap().params.clone();

        s.dirty = false;
        s.build_dirty = false;
        s.veiculos.quantidade = 7;
        s.veiculos.comprimento = 45.0;
        s.veiculos.faixas = 3;
        s.veiculos.largura_faixa = 3.4;
        s.veiculos.semente = 99;
        s.add_veiculos();
        let e = s.project.scene.objects.last().unwrap();
        assert_eq!(e.name, "veículos");
        assert_eq!(e.generator.as_deref(), Some("veiculos"));
        assert_eq!(e.seed, 99);
        assert_eq!(e.params["quantidade"], 7);
        assert_eq!(e.params["comprimento"].as_f64(), Some(45.0));
        assert_eq!(e.params["faixas"], 3);
        assert!((e.params["largura_faixa"].as_f64().unwrap() - 3.4).abs() < 1e-5);
        assert!(s.dirty && s.build_dirty);
        assert!(s.status.contains("«veiculos»"), "{}", s.status);
        assert_eq!(s.veiculos.semente, 100);
        let veiculos_params = s.project.scene.objects.last().unwrap().params.clone();

        // resumos das entradas exibem os parâmetros e os padrões do core
        let ps = pessoas_summary(&pessoas_params);
        assert!(
            ps.contains("25") && ps.contains("30") && ps.contains("12"),
            "{ps}"
        );
        let vs = veiculos_summary(&veiculos_params);
        assert!(
            vs.contains("7") && vs.contains("45") && vs.contains("3 faixas"),
            "{vs}"
        );
        assert!(pessoas_summary(&serde_json::json!({})).contains("80"));
        assert!(veiculos_summary(&serde_json::json!({})).contains("12"));
    }

    #[test]
    fn modulos_do_kit_cobrem_os_geradores_portados() {
        for id in [
            "backdrop",
            "blockout",
            "casters",
            "kit_roof",
            "harbour",
            "mid",
            "r1",
            "r1_roof",
            "r2",
            "r2_roof",
            "signs",
            "street",
            "tower",
            "tower_roof",
            "traffic",
            "trees",
            "triple",
            "veiculos",
            "village",
        ] {
            assert!(kit_module_by_id(id).is_some(), "módulo {id} ausente");
        }
        // aliases PT do core continuam resolvendo para o mesmo módulo
        assert_eq!(kit_module_by_id("porto").map(|m| m.id), Some("harbour"));
        assert_eq!(kit_module_by_id("trafego").map(|m| m.id), Some("traffic"));
        assert_eq!(kit_module_by_id("vehicles").map(|m| m.id), Some("veiculos"));
        assert!(kit_module_by_id("nao_existe").is_none());
    }

    #[test]
    fn adicionar_modulo_do_kit_cria_entrada_com_generator_seed_e_params() {
        let mut s = CineState::default();
        let before = s.project.scene.objects.len();
        s.dirty = false;
        s.build_dirty = false;
        assert!(s.add_module("street", 7, "").is_ok());
        let e = s.project.scene.objects.last().unwrap();
        assert_eq!(s.project.scene.objects.len(), before + 1);
        assert_eq!(e.name, "street");
        assert_eq!(e.generator.as_deref(), Some("street"));
        assert_eq!(e.model, None);
        assert_eq!(e.seed, 7);
        assert!(e.params.is_null());
        assert_eq!(e.location, [0.0; 3]);
        assert_eq!(e.rotation, [0.0; 3]);
        assert_eq!(e.scale, [1.0; 3]);
        assert!(e.visible);
        assert!(s.dirty && s.build_dirty);
        assert!(s.status.contains("«street»"), "{}", s.status);

        s.dirty = false;
        s.build_dirty = false;
        assert!(s
            .add_module("kit_roof", 5, r#"{"kind":"tank_wood"}"#)
            .is_ok());
        let e = s.project.scene.objects.last().unwrap();
        assert_eq!(e.name, "kit_roof");
        assert_eq!(e.generator.as_deref(), Some("kit_roof"));
        assert_eq!(e.seed, 5);
        assert_eq!(e.params["kind"], "tank_wood");
        assert!(s.dirty && s.build_dirty);
        assert!(s.status.contains("«kit_roof»"), "{}", s.status);

        assert!(s.add_module("backdrop", 3, "{}").is_ok());
        let e = s.project.scene.objects.last().unwrap();
        assert_eq!(e.generator.as_deref(), Some("backdrop"));
        assert_eq!(e.seed, 3);
        assert!(e.params.is_object() && e.params.as_object().unwrap().is_empty());

        assert!(s.add_module("tower", 11, "").is_ok());
        let e = s.project.scene.objects.last().unwrap();
        assert_eq!(e.generator.as_deref(), Some("tower"));
        assert_eq!(e.seed, 11);
        assert!(e.params.is_null());

        assert!(s.add_module("harbour", 9, r#"{"module":"cranes"}"#).is_ok());
        let e = s.project.scene.objects.last().unwrap();
        assert_eq!(e.generator.as_deref(), Some("harbour"));
        assert_eq!(e.seed, 9);
        assert_eq!(e.params["module"], "cranes");

        // resumo da lista de cenário mostra kind/módulo/params
        let summary = module_summary("kit_roof", &serde_json::json!({"kind": "tank_wood"}));
        assert!(
            summary.contains("kit_roof") && summary.contains("kind tank_wood"),
            "{summary}"
        );
        let summary = module_summary("harbour", &serde_json::json!({"module": "cranes"}));
        assert!(summary.contains("módulo cranes"), "{summary}");
        let summary = module_summary("street", &serde_json::Value::Null);
        assert!(
            summary.contains("street") && summary.contains("padrão"),
            "{summary}"
        );
    }

    #[test]
    fn params_invalidos_do_modulo_caem_em_null_sem_panico() {
        let mut s = CineState::default();
        let before = s.project.scene.objects.len();
        let r = s.add_module("tower", 4, "{ isso não é json");
        assert!(r.is_err());
        assert_eq!(s.project.scene.objects.len(), before + 1);
        let e = s.project.scene.objects.last().unwrap();
        assert_eq!(e.generator.as_deref(), Some("tower"));
        assert_eq!(e.seed, 4);
        assert!(e.params.is_null());
        assert!(s.dirty && s.build_dirty);
        assert!(s.status.contains("inválido"), "{}", s.status);
        assert!(s.status.contains("«tower»"), "{}", s.status);

        // JSON válido que não é objeto também cai em Null com aviso
        let r = s.add_module("tower", 4, "[1, 2, 3]");
        assert!(r.is_err());
        let e = s.project.scene.objects.last().unwrap();
        assert!(e.params.is_null());
        assert!(s.status.contains("objeto"), "{}", s.status);

        // `null` e vazio são aceitos como params padrão (Null), sem aviso
        assert!(s.add_module("tower", 4, " null ").is_ok());
        assert!(s.project.scene.objects.last().unwrap().params.is_null());
        assert!(s.add_module("tower", 4, "   ").is_ok());
        assert!(s.project.scene.objects.last().unwrap().params.is_null());

        // id vazio é erro controlado e não adiciona entrada
        let n = s.project.scene.objects.len();
        assert!(s.add_module("   ", 1, "").is_err());
        assert_eq!(s.project.scene.objects.len(), n);
        assert!(s.status.contains("módulo"), "{}", s.status);
    }

    #[test]
    fn veiculos_e_traffic_mapeiam_para_os_ids_certos() {
        let mut s = CineState::default();
        s.veiculos.quantidade = 5;
        s.veiculos.comprimento = 42.0;
        s.veiculos.faixas = 2;
        s.veiculos.largura_faixa = 3.0;
        s.veiculos.semente = 21;
        s.add_veiculos();
        let e = s.project.scene.objects.last().unwrap();
        assert_eq!(e.name, "veículos");
        assert_eq!(e.generator.as_deref(), Some("veiculos"));
        assert_eq!(e.seed, 21);
        assert_eq!(e.params["quantidade"], 5);
        assert_eq!(e.params["comprimento"].as_f64(), Some(42.0));
        assert_eq!(e.params["faixas"], 2);
        assert!((e.params["largura_faixa"].as_f64().unwrap() - 3.0).abs() < 1e-5);

        assert!(s
            .add_module(
                "traffic",
                7,
                r#"{"frame":120,"quantidade":6,"estacionados":false}"#
            )
            .is_ok());
        let e = s.project.scene.objects.last().unwrap();
        assert_eq!(e.name, "traffic");
        assert_eq!(e.generator.as_deref(), Some("traffic"));
        assert_eq!(e.seed, 7);
        assert_eq!(e.params["frame"], 120);
        assert_eq!(e.params["quantidade"], 6);
        assert_eq!(e.params["estacionados"], false);
        let summary = module_summary("traffic", &e.params);
        assert!(
            summary.contains("quadro 120") && summary.contains("tráfego"),
            "{summary}"
        );

        // módulo de veículos também aceita o id canônico e params de kind
        assert!(s.add_module("veiculos", 8, r#"{"kind":"taxi"}"#).is_ok());
        let e = s.project.scene.objects.last().unwrap();
        assert_eq!(e.generator.as_deref(), Some("veiculos"));
        assert_eq!(e.seed, 8);
        assert_eq!(e.params["kind"], "taxi");
    }

    #[test]
    fn a_aba_cena_desenha_com_pessoas_veiculos_e_modulos_sem_janela() {
        let d = tempfile::tempdir().unwrap();
        let p = Palette::new(&Default::default());
        let kit_idx = KIT_MODULES.iter().position(|m| m.id == "kit_roof").unwrap();
        for kind in [2usize, 3, 4] {
            let ctx = egui::Context::default();
            let mut s = CineState {
                init: true,
                tab: CineTab::Cena,
                add_kind: kind,
                module_sel: kit_idx,
                module_seed: 7,
                module_params: r#"{"kind":"tank_wood"}"#.into(),
                ..Default::default()
            };
            s.add_pessoas();
            s.add_veiculos();
            s.add_module("street", 7, "").unwrap();
            s.add_module("traffic", 7, r#"{"frame":120,"quantidade":4}"#)
                .unwrap();
            // params inválidos no campo também não quebram o desenho da aba
            if kind == 4 {
                s.module_params = "{ quebrado".into();
            }
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                ..Default::default()
            };
            let _ = crate::testutil::run_ui(&ctx, input, |ui| {
                let _ = s.ui(ui, d.path(), p);
            });
        }
    }

    #[test]
    fn add_selected_module_usa_estado_selecionado() {
        let mut s = CineState::default();
        assert_eq!(s.module_seed, 7);
        assert!(s.module_params.is_empty());
        let idx = KIT_MODULES.iter().position(|m| m.id == "harbour").unwrap();
        s.module_sel = idx;
        s.module_seed = 13;
        s.module_params = r#"{"module":"cranes"}"#.into();
        assert!(s.add_selected_module().is_ok());
        let e = s.project.scene.objects.last().unwrap();
        assert_eq!(e.name, "harbour");
        assert_eq!(e.generator.as_deref(), Some("harbour"));
        assert_eq!(e.seed, 13);
        assert_eq!(e.params["module"], "cranes");
    }
}
