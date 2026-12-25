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
use cinematica::viewport::{ground_hit, project_bounds, ViewCamera, ViewportScene};
use cinematica::{Maps, Scene, Still, StillOpts};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind};
use std::fmt::Write as FmtWrite;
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
    let base = match kit_module_by_id(id) {
        Some(m) => format!("{} · {}", m.id, m.label),
        None => id.to_string(),
    };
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

/// Valida o texto de params do inspetor: vazio ou `null` → `Value::Null`; objeto JSON → o
/// objeto; qualquer outra coisa → erro legível (e os params atuais não mudam).
fn parse_inspector_params(text: &str) -> Result<serde_json::Value, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(serde_json::Value::Null);
    }
    match serde_json::from_str::<serde_json::Value>(t) {
        Ok(serde_json::Value::Null) => Ok(serde_json::Value::Null),
        Ok(v @ serde_json::Value::Object(_)) => Ok(v),
        Ok(_) => Err(
            "params deve ser um objeto JSON (ex.: {\"kind\":\"tank_wood\"}) — nada foi alterado."
                .into(),
        ),
        Err(e) => Err(format!("JSON inválido ({e}) — nada foi alterado.")),
    }
}

/// Linha secundária da lista de cenário: gerador, semente e um resumo curto dos params.
fn entry_sublabel(e: &SceneEntry) -> String {
    let gen = e
        .generator
        .as_deref()
        .filter(|g| !g.trim().is_empty())
        .map(str::trim)
        .unwrap_or("modelo");
    let mut s = format!("{gen} · semente {}", e.seed);
    if let Some(o) = e.params.as_object() {
        if let Some(k) = o.get("kind").and_then(|v| v.as_str()) {
            let _ = write!(s, " · {k}");
        }
        if let Some(m) = o
            .get("module")
            .or_else(|| o.get("modulo"))
            .and_then(|v| v.as_str())
        {
            let _ = write!(s, " · {m}");
        }
    }
    if !e.visible() {
        let _ = write!(s, " · escondida");
    }
    s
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

// ── prévia 3D ao vivo (viewport interativo) ─────────────────────────────────

/// Se a câmera do viewport segue o shot do projeto ou orbita livremente.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CamMode {
    Free,
    Shot,
}

/// Câmera orbital da prévia: posição no entorno de `target` (yaw/pitch em radianos, distância em
/// metros). O alvo fica no centro da tela; `F`/«enquadrar» recentraliza.
#[derive(Clone, Debug)]
struct OrbitCam {
    target: [f32; 3],
    yaw: f32,
    pitch: f32,
    dist: f32,
}

impl OrbitCam {
    fn from_shot(project: &Project, frame: f32) -> OrbitCam {
        let (loc, look) = project.camera_at(frame);
        let d = [loc[0] - look[0], loc[1] - look[1], loc[2] - look[2]];
        let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-3);
        OrbitCam {
            target: look,
            yaw: d[1].atan2(d[0]),
            pitch: (d[2] / dist).asin().clamp(-1.45, 1.45),
            dist: dist.clamp(2.0, 4000.0),
        }
    }

    fn loc(&self) -> [f32; 3] {
        let cp = self.pitch.cos();
        [
            self.target[0] + self.dist * cp * self.yaw.cos(),
            self.target[1] + self.dist * cp * self.yaw.sin(),
            self.target[2] + self.dist * self.pitch.sin(),
        ]
    }

    fn view_camera(&self, lens: f32, aspect: f32) -> ViewCamera {
        ViewCamera {
            loc: self.loc(),
            look: self.target,
            lens: lens.clamp(8.0, 300.0),
            aspect: aspect.max(0.1),
        }
    }
}

#[derive(Clone, Debug)]
enum DragKind {
    /// botão esquerdo no vazio: arrastar orbita; clique sem arrastar limpa a seleção
    Orbit { moved: bool },
    /// botão direito/médio ou shift+esquerdo: move a vista
    Pan,
    /// botão esquerdo sobre uma peça: arrasta no plano do chão
    Move {
        entry: usize,
        plane_z: f32,
        offset: [f32; 2],
        moved: bool,
    },
}

struct ViewJob {
    generation: u64,
    project: Project,
    root: PathBuf,
    struct_sig: String,
    cam: ViewCamera,
    w: usize,
    h: usize,
    frame: f32,
}

enum ViewMsg {
    Done {
        generation: u64,
        frame: cinematica::ViewFrame,
        rebuilt: bool,
        build_ms: f32,
        objects: usize,
        tris: usize,
        errors: Vec<String>,
    },
}

struct ViewWorker {
    tx: mpsc::Sender<ViewJob>,
    rx: mpsc::Receiver<ViewMsg>,
}

impl ViewWorker {
    fn spawn() -> ViewWorker {
        let (tx, job_rx) = mpsc::channel::<ViewJob>();
        let (out_tx, out_rx) = mpsc::channel::<ViewMsg>();
        std::thread::spawn(move || {
            // The preview uses neutral maps (fast start, no 15-map generation); the final render
            // tab still uses the full procedural maps.
            let maps = Maps::default();
            let mut cache: Option<(String, ViewportScene)> = None;
            while let Ok(mut job) = job_rx.recv() {
                // coalesce pending edits: always work on the newest request
                while let Ok(next) = job_rx.try_recv() {
                    job = next;
                }
                let t0 = Instant::now();
                let rebuilt = cache
                    .as_ref()
                    .map(|(s, _)| s != &job.struct_sig)
                    .unwrap_or(true);
                if rebuilt {
                    let vs = ViewportScene::build(&job.project, &job.root, &maps);
                    cache = Some((job.struct_sig.clone(), vs));
                }
                let Some((_, vs)) = cache.as_ref() else {
                    continue;
                };
                let build_ms = t0.elapsed().as_secs_f32() * 1000.0;
                let frame = vs.render(&job.project, &job.cam, job.w, job.h, job.frame);
                let msg = ViewMsg::Done {
                    generation: job.generation,
                    frame,
                    rebuilt,
                    build_ms,
                    objects: vs.objects,
                    tris: vs.tris_total,
                    errors: vs.errors.clone(),
                };
                if out_tx.send(msg).is_err() {
                    break;
                }
            }
        });
        ViewWorker { tx, rx: out_rx }
    }
}

struct ViewState {
    worker: Option<ViewWorker>,
    tex: Option<egui::TextureHandle>,
    /// id da entrada por pixel do último quadro (u32::MAX = céu), para pick com clique
    ids: Vec<u32>,
    ids_w: usize,
    ids_h: usize,
    /// limites mundiais por entrada no último quadro (caixa de seleção e enquadramento)
    bounds: Vec<Option<([f32; 3], [f32; 3])>>,
    /// câmera do quadro exibido (para converter clique → pixel do buffer de ids)
    frame_cam: Option<ViewCamera>,
    cam_mode: CamMode,
    orbit: OrbitCam,
    drag: Option<DragKind>,
    in_flight: bool,
    dirty: bool,
    generation: u64,
    requested_sig: String,
    info: String,
    error: Option<String>,
    warnings: Vec<String>,
    /// último retângulo do viewport desenhado (usado pelos testes de interação)
    last_img_area: Option<egui::Rect>,
}

impl ViewState {
    fn new(project: &Project) -> ViewState {
        ViewState {
            worker: None,
            tex: None,
            ids: Vec::new(),
            ids_w: 0,
            ids_h: 0,
            bounds: Vec::new(),
            frame_cam: None,
            cam_mode: CamMode::Free,
            orbit: OrbitCam::from_shot(project, project.default_frame()),
            drag: None,
            in_flight: false,
            dirty: false,
            generation: 0,
            requested_sig: String::new(),
            info: String::new(),
            error: None,
            warnings: Vec::new(),
            last_img_area: None,
        }
    }

    fn reset_for_project(&mut self, project: &Project) {
        self.orbit = OrbitCam::from_shot(project, project.default_frame());
        self.cam_mode = CamMode::Free;
        self.drag = None;
        self.bounds.clear();
        self.ids.clear();
        self.ids_w = 0;
        self.ids_h = 0;
        self.frame_cam = None;
        self.requested_sig.clear();
        self.dirty = true;
    }

    /// Entrada sob o ponteiro (pelo buffer de ids do último quadro; `None` = céu/vazio).
    fn pick_at(&self, pos: egui::Pos2, img_area: egui::Rect) -> Option<usize> {
        let _cam = self.frame_cam?;
        let (iw, ih) = (self.ids_w, self.ids_h);
        if iw == 0 || ih == 0 || self.ids.len() != iw * ih {
            return None;
        }
        let rect = fit_rect(img_area, iw as f32 / ih.max(1) as f32);
        if !rect.contains(pos) {
            return None;
        }
        let px = (((pos.x - rect.left()) / rect.width()) * iw as f32).floor() as isize;
        let py = (((pos.y - rect.top()) / rect.height()) * ih as f32).floor() as isize;
        if px < 0 || py < 0 {
            return None;
        }
        let idx = (py as usize).min(ih - 1) * iw + (px as usize).min(iw - 1);
        let id = *self.ids.get(idx)?;
        if id == u32::MAX || id as usize >= self.bounds.len() {
            None
        } else {
            Some(id as usize)
        }
    }
}

/// Retângulo do maior tamanho com o `aspecto` pedido, centrado na área.
fn fit_rect(area: egui::Rect, aspect: f32) -> egui::Rect {
    let a = if aspect.is_finite() {
        aspect.clamp(0.05, 20.0)
    } else {
        1.0
    };
    let mut w = area.width();
    let mut h = w / a;
    if h > area.height() {
        h = area.height();
        w = h * a;
    }
    egui::Rect::from_center_size(area.center(), egui::vec2(w.max(1.0), h.max(1.0)))
}

/// Converte a posição do ponteiro em pixels do quadro `w × h` dentro do `area` exibido.
fn pos_to_pixels(pos: egui::Pos2, area: egui::Rect, w: usize, h: usize) -> Option<(f32, f32)> {
    if w == 0 || h == 0 || !area.contains(pos) {
        return None;
    }
    Some((
        (pos.x - area.left()) / area.width() * w as f32,
        (pos.y - area.top()) / area.height() * h as f32,
    ))
}

/// Nome amigável de uma entrada do cenário (nome ou rótulo do módulo).
fn display_entry_label(e: &SceneEntry) -> String {
    let name = e.name.trim();
    if !name.is_empty() {
        return name.to_string();
    }
    e.generator
        .as_deref()
        .map(kit_module_label)
        .or_else(|| e.model.clone())
        .unwrap_or_else(|| "objeto".into())
}

/// Descrição curta e legível do gerador de uma entrada (para o inspetor).
fn entry_generator_desc(e: &SceneEntry) -> String {
    if let Some(g) = e.generator.as_deref() {
        let low = g.trim().to_ascii_lowercase();
        if let Some(m) = kit_module_by_id(&low) {
            return format!("{} — {}", m.label, m.desc);
        }
        return match low.as_str() {
            "cidade" => "cidade procedural: quarteirões, ruas, avenida, praça e prédios (params em JSON: colunas, filas, quarteirao, rua, andares_min, andares_max, andar, recuo, avenida, praca, semente).".into(),
            "quarteirao" | "example_block" => "quarteirão inicial do kit (calçada, prédios de tijolo/reboco e telhado) — determinístico pela semente.".into(),
            "pessoas" => "multidão procedural fiel (pessoas em volta da origem; params quantidade, area_x, area_y).".into(),
            "veiculos" | "vehicles" => "veículos procedurais fiéis ao longo do eixo X (params quantidade, comprimento, faixas, largura_faixa ou kind).".into(),
            _ => format!("gerador «{low}»"),
        };
    }
    if let Some(m) = e.model.as_deref() {
        return format!("modelo importado do modelagem: {m}");
    }
    "entrada sem gerador/modelo".into()
}

/// Resumo curto dos parâmetros atuais de uma entrada (usado no inspetor).
fn entry_params_summary(e: &SceneEntry) -> String {
    let Some(g) = e.generator.as_deref() else {
        return e
            .model
            .as_ref()
            .map(|m| format!("modelo · {m}"))
            .unwrap_or_default();
    };
    match g.trim().to_ascii_lowercase().as_str() {
        "cidade" => format!("cidade · {}", cidade_summary(&e.params)),
        "pessoas" => format!("pessoas · {}", pessoas_summary(&e.params)),
        "veiculos" | "vehicles" => format!("veículos · {}", veiculos_summary(&e.params)),
        low => module_summary(low, &e.params),
    }
}

/// Quadro efetivo: 0 = o quadro do meio do movimento; fora do intervalo fica preso em 1..=frames.
fn effective_frame(project: &Project, field: i64) -> f32 {
    let frames = project.shot.frames.max(1) as i64;
    if field <= 0 {
        project.default_frame()
    } else {
        field.clamp(1, frames) as f32
    }
}

/// Assinatura da *estrutura* da cena (sem transformações): o worker só re-monta a cena quando
/// isto muda; mover/rotacionar/escalar peças usa a transformação atual no próximo quadro.
fn view_struct_sig(project: &Project) -> String {
    let mut out = String::new();
    for (i, e) in project.scene.objects.iter().enumerate() {
        let _ = write!(
            out,
            "{i}:{}|{:?}|{:?}|{}|{}|{};",
            e.name,
            e.generator,
            e.model,
            e.seed,
            if e.visible() { 1 } else { 0 },
            e.params
        );
    }
    out
}

/// Cópia do projeto para um quadro da prévia: geradores de tráfego (`traffic`/`trafego`) são
/// avaliados no quadro atual da linha do tempo (o `frame` deles é o quadro do snapshot); o
/// projeto salvo não é alterado.
fn project_for_frame(project: &Project, frame: f32) -> Project {
    let mut p = project.clone();
    let f = frame.round() as i64;
    for e in &mut p.scene.objects {
        let low = e
            .generator
            .as_deref()
            .map(|g| g.trim().to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(low.as_str(), "traffic" | "trafego") {
            continue;
        }
        if !e.params.is_object() {
            e.params = serde_json::json!({});
        }
        if let Some(o) = e.params.as_object_mut() {
            o.insert("frame".into(), serde_json::json!(f));
        }
    }
    p
}

/// Assinatura completa do que entra na prévia (cena + transforms + shot + look + câmera + tamanho).
fn view_desired_sig(
    project: &Project,
    cam: &ViewCamera,
    w: usize,
    h: usize,
    frame: f32,
    mode: CamMode,
) -> String {
    let mut s = String::new();
    for (i, e) in project.scene.objects.iter().enumerate() {
        let _ = write!(
            s,
            "{}|{}|{:?}|{:?}|{}|{}|{:?}|{:?}|{:?}|{};",
            i,
            e.name,
            e.generator,
            e.model,
            e.seed,
            if e.visible() { 1 } else { 0 },
            e.location,
            e.rotation,
            e.scale,
            e.params
        );
    }
    let _ = write!(
        s,
        "shot={};",
        serde_json::to_string(&project.shot).unwrap_or_default()
    );
    let _ = write!(
        s,
        "look={};",
        serde_json::to_string(&project.look).unwrap_or_default()
    );
    let _ = write!(s, "cam={:?};{}x{};f={};m={:?}", cam, w, h, frame, mode);
    s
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
    /// entrada selecionada no cenário / viewport 3D
    selected: Option<usize>,
    /// diálogo «adicionar peça» aberto
    show_add: bool,
    /// reprodução do movimento do shot (quadros 1..=shot.frames a shot.fps)
    playing: bool,
    play_loop: bool,
    play_pos: f32,
    play_last: Option<Instant>,
    /// editor JSON dos params da entrada selecionada
    params_edit: String,
    params_edit_for: Option<usize>,
    params_error: Option<String>,
    /// viewport 3D ao vivo (worker, câmera orbital, seleção/drag)
    view: ViewState,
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
        let project = starter_project();
        let view = ViewState::new(&project);
        CineState {
            project,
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
            selected: None,
            show_add: false,
            playing: false,
            play_loop: true,
            play_pos: 0.0,
            play_last: None,
            params_edit: String::new(),
            params_edit_for: None,
            params_error: None,
            view,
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
        if std::env::var("TECHNE_CINE_ADD").is_ok() {
            self.show_add = true;
        }
        if let Ok(v) = std::env::var("TECHNE_CINE_SELECT") {
            if let Ok(i) = v.trim().parse::<usize>() {
                if i < self.project.scene.objects.len() {
                    self.select_entry(Some(i));
                }
            }
        }
        if std::env::var("TECHNE_CINE_SHOT").is_ok() {
            self.view.cam_mode = CamMode::Shot;
        }
        if let Ok(v) = std::env::var("TECHNE_CINE_FRAME") {
            if let Ok(f) = v.trim().parse::<i64>() {
                self.frame = f;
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

    /// Reinicia seleção/inspetor/câmera livre ao trocar de projeto.
    fn reset_editor_for_project(&mut self) {
        self.selected = None;
        self.params_edit.clear();
        self.params_edit_for = None;
        self.params_error = None;
        self.show_add = false;
        self.playing = false;
        self.play_last = None;
        self.play_pos = 0.0;
        let proj = self.project.clone();
        self.view.reset_for_project(&proj);
    }

    fn pause_play(&mut self) {
        self.playing = false;
        self.play_last = None;
    }

    fn start_play(&mut self) {
        let frames = self.project.shot.frames.max(1);
        let cur = effective_frame(&self.project, self.frame);
        self.view.cam_mode = CamMode::Shot;
        let mut f = cur;
        if f >= frames as f32 {
            f = 1.0;
        }
        self.play_pos = f;
        self.frame = f.round().clamp(1.0, frames as f32) as i64;
        self.playing = true;
        self.play_last = Some(Instant::now());
    }

    /// Avança o transporte (play) do shot: a câmera segue `Project::camera_at(frame)` e a
    /// prévia 3D re-renderiza o quadro atual; ao chegar no fim, para ou volta ao quadro 1.
    fn advance_playback_dt(&mut self, dt: f32) {
        if !self.playing {
            return;
        }
        if self.view.cam_mode != CamMode::Shot {
            self.view.cam_mode = CamMode::Shot;
        }
        let frames = self.project.shot.frames.max(1) as f32;
        let fps = self.project.shot.fps.clamp(1.0, 60.0);
        self.play_pos += dt.max(0.0) * fps;
        if self.play_pos > frames {
            if self.play_loop {
                self.play_pos = 1.0 + (self.play_pos - frames) % frames.max(1.0);
            } else {
                self.play_pos = frames;
                self.playing = false;
                self.play_last = None;
            }
        }
        let f = self.play_pos.clamp(1.0, frames).floor() as i64;
        if self.frame != f {
            self.frame = f;
        }
    }

    fn advance_playback(&mut self, ctx: &egui::Context) {
        if !self.playing {
            return;
        }
        let now = Instant::now();
        let dt = self
            .play_last
            .map(|t| now.duration_since(t).as_secs_f32().clamp(0.0, 0.25))
            .unwrap_or(0.0);
        self.play_last = Some(now);
        self.advance_playback_dt(dt);
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    /// Seleciona uma entrada do cenário, ressincronizando o editor de params.
    fn select_entry(&mut self, idx: Option<usize>) {
        let n = self.project.scene.objects.len();
        self.selected = idx.filter(|&i| i < n);
        self.params_edit_for = None;
        self.params_error = None;
    }

    /// Aplica o texto JSON do editor de params à entrada `sel` (usado pelo botão do inspetor).
    fn apply_params_edit(&mut self, sel: usize) {
        if sel >= self.project.scene.objects.len() {
            return;
        }
        match parse_inspector_params(&self.params_edit) {
            Ok(v) => {
                let label = display_entry_label(&self.project.scene.objects[sel]);
                self.project.scene.objects[sel].params = v;
                self.params_error = None;
                self.dirty = true;
                self.build_dirty = true;
                self.status = format!("parâmetros de «{label}» aplicados — prévia 3D atualizando…");
            }
            Err(msg) => {
                self.params_error = Some(msg.clone());
                self.status = format!("params não aplicados: {msg}");
            }
        }
    }

    /// Posterioriza a câmera orbital na pose do shot (para «enquadrar»/novo projeto/preset).
    fn orbit_from_shot(&mut self) {
        let f = effective_frame(&self.project, self.frame);
        self.view.orbit = OrbitCam::from_shot(&self.project, f);
    }

    /// Enquadra uma peça na câmera livre (usada pelo inspetor e pelo duplo clique).
    fn focus_entry(&mut self, idx: usize) {
        if let Some(Some((lo, hi))) = self.view.bounds.get(idx).copied() {
            let center = [
                (lo[0] + hi[0]) * 0.5,
                (lo[1] + hi[1]) * 0.5,
                (lo[2] + hi[2]) * 0.5,
            ];
            let r = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2))
                .sqrt()
                * 0.5;
            let lens = self.project.shot.lens.clamp(8.0, 300.0);
            let half_h = (18.0 / lens).atan();
            let aspect = 1.6_f32;
            let half_v = ((18.0 / lens) / aspect).atan();
            let dist = (r.max(2.0) / half_h.sin().min(half_v.sin()) * 1.12).clamp(3.0, 3500.0);
            self.view.orbit.target = center;
            self.view.orbit.dist = dist;
            self.view.cam_mode = CamMode::Free;
        }
    }

    /// Enquadra a cena inteira (ou uma peça selecionada) na câmera livre.
    fn frame_scene(&mut self, only: Option<usize>) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        let mut any = false;
        if let Some(i) = only {
            if let Some(Some((a, b))) = self.view.bounds.get(i).copied() {
                lo = a;
                hi = b;
                any = true;
            }
        } else {
            for (a, b) in self.view.bounds.iter().flatten() {
                any = true;
                for c in 0..3 {
                    lo[c] = lo[c].min(a[c]);
                    hi[c] = hi[c].max(b[c]);
                }
            }
        }
        if !any {
            self.orbit_from_shot();
            self.view.cam_mode = CamMode::Free;
            return;
        }
        let center = [
            (lo[0] + hi[0]) * 0.5,
            (lo[1] + hi[1]) * 0.5,
            (lo[2] + hi[2]) * 0.5,
        ];
        let r = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2))
            .sqrt()
            * 0.5;
        let lens = self.project.shot.lens.clamp(8.0, 300.0);
        let half_h = (18.0 / lens).atan();
        let aspect = 1.6_f32;
        let half_v = ((18.0 / lens) / aspect).atan();
        let dist = (r.max(3.0) / half_h.sin().min(half_v.sin()) * 1.05).clamp(4.0, 4000.0);
        self.view.orbit.target = center;
        self.view.orbit.dist = dist;
        self.view.cam_mode = CamMode::Free;
    }

    /// Converte a câmera do shot atual em câmera livre (ao começar a orbitar/zoom no modo shot).
    fn enter_free_from_shot(&mut self) {
        let f = effective_frame(&self.project, self.frame);
        self.view.orbit = OrbitCam::from_shot(&self.project, f);
        self.view.cam_mode = CamMode::Free;
    }

    fn new_quarteirao(&mut self, root: &Path) {
        self.project = starter_project();
        self.path = None;
        self.dirty = true;
        self.pending_open = None;
        self.pending_kit = None;
        self.reset_outputs();
        self.reset_editor_for_project();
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
                self.reset_editor_for_project();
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
        self.select_entry(self.project.scene.objects.len().checked_sub(1));
        self.status = format!("modelo importado: modelos/{fname} — já aparece na prévia 3D.");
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
        self.select_entry(self.project.scene.objects.len().checked_sub(1));
        self.status = "gerador «cidade» adicionado — a prévia 3D atualiza sozinha.".into();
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
        self.select_entry(self.project.scene.objects.len().checked_sub(1));
        self.status = "gerador «quarteirao» adicionado — arraste a peça na prévia 3D.".into();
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
        self.select_entry(self.project.scene.objects.len().checked_sub(1));
        self.status = "gerador «pessoas» adicionado — a prévia 3D atualiza sozinha.".into();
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
        self.select_entry(self.project.scene.objects.len().checked_sub(1));
        self.status = "gerador «veiculos» adicionado — a prévia 3D atualiza sozinha.".into();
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
        self.select_entry(self.project.scene.objects.len().checked_sub(1));
        match warn {
            Some(msg) => {
                self.status =
                    format!("módulo «{id}» ({label}) adicionado com params vazios — {msg}");
                Err(msg)
            }
            None => {
                self.status =
                    format!("módulo «{id}» ({label}) adicionado — arraste a peça na prévia 3D.");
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
                self.reset_editor_for_project();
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

    /// Lê um `camera.json` do kit (`source/matchmove/camera.json`) e troca as chaves de câmera
    /// e a lente do shot atual, preservando cena, sol, céu, névoa e grau. As chaves são
    /// amostradas por quadro com o polinômio grau 2 + float do shot (port fiel de `shot.py`).
    fn apply_camera_json(&mut self, path: &Path) -> bool {
        match cinematica::anim::CameraJson::from_path(path) {
            Ok(cam) => {
                match cam.validate() {
                    Ok(()) => {}
                    Err(e) => {
                        self.status = format!("camera.json inválido: {e}");
                        return false;
                    }
                }
                let frames = self.project.shot.frames.max(1);
                let fps = self.project.shot.fps;
                let float = self.project.shot.float;
                let keys = cam.keys(frames, fps, float);
                if keys.is_empty() {
                    self.status = "camera.json sem quadros para aplicar.".into();
                    return false;
                }
                self.project.shot.camera_keys = keys;
                self.project.shot.lens = cam.lens();
                self.dirty = true;
                self.pause_play();
                self.reset_outputs();
                self.orbit_from_shot();
                self.status = format!(
                    "câmera do kit aplicada ({} chaves · lente {:.1} mm) — toque o movimento na prévia 3D.",
                    self.project.shot.camera_keys.len(),
                    self.project.shot.lens
                );
                true
            }
            Err(e) => {
                self.status = format!("não consegui abrir camera.json: {e}");
                false
            }
        }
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
                self.reset_editor_for_project();
                self.rebuild(root);
                self.refresh_files(root);
                self.status = format!(
                    "projeto do kit '{name}' aberto — cena vazia; abra «adicionar peça» para montar a cidade."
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
            "render de teste".to_string()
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
                            if d.is_final {
                                "final"
                            } else {
                                "render de teste"
                            },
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

    // ── viewport 3D ao vivo ─────────────────────────────────────────────────

    fn poll_view(&mut self, ctx: &egui::Context) {
        let mut msgs = Vec::new();
        let mut disconnected = false;
        if let Some(w) = &self.view.worker {
            loop {
                match w.rx.try_recv() {
                    Ok(m) => msgs.push(m),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if disconnected {
            self.view.worker = None;
            if self.view.in_flight {
                self.view.in_flight = false;
                self.view.error = Some("o worker da prévia 3D terminou inesperadamente".into());
            }
        }
        for msg in msgs {
            match msg {
                ViewMsg::Done {
                    generation,
                    frame,
                    rebuilt,
                    build_ms,
                    objects,
                    tris,
                    errors,
                } => {
                    if generation != self.view.generation {
                        continue;
                    }
                    self.view.in_flight = false;
                    let img =
                        egui::ColorImage::from_rgba_unmultiplied([frame.w, frame.h], &frame.rgba);
                    self.view.tex = Some(ctx.load_texture(
                        "cine-viewport-3d",
                        img,
                        egui::TextureOptions::LINEAR,
                    ));
                    self.view.ids = frame.ids;
                    self.view.ids_w = frame.w;
                    self.view.ids_h = frame.h;
                    self.view.bounds = frame.bounds;
                    self.view.frame_cam = Some(frame.cam);
                    self.view.warnings = errors;
                    self.view.error = None;
                    let mut info = format!(
                        "{}×{} · {:.0} ms · {} peça{} · {} tri",
                        frame.w,
                        frame.h,
                        frame.ms,
                        objects,
                        if objects == 1 { "" } else { "s" },
                        mil(tris)
                    );
                    if rebuilt {
                        let _ = write!(info, " · cena montada em {:.0} ms", build_ms);
                    }
                    self.view.info = info;
                    ctx.request_repaint();
                }
            }
        }
        if self.view.in_flight {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn view_cam_and_size(&self, img_area: egui::Rect, frame: f32) -> (ViewCamera, usize, usize) {
        let lens = self.project.shot.lens.clamp(8.0, 300.0);
        let (cam, mut w, mut h) = match self.view.cam_mode {
            CamMode::Shot => {
                let aspect = self.project.shot.aspect.clamp(0.4, 4.0);
                let w = (img_area.width().max(160.0)).clamp(280.0, 960.0) as usize;
                let h = ((w as f32 / aspect).round() as usize).max(80);
                let (loc, look) = self.project.camera_at(frame);
                (
                    ViewCamera {
                        loc,
                        look,
                        lens,
                        aspect,
                    },
                    w,
                    h,
                )
            }
            CamMode::Free => {
                let aspect = (img_area.width() / img_area.height().max(1.0)).clamp(0.4, 4.0);
                let w = (img_area.width().max(160.0)).clamp(300.0, 960.0) as usize;
                let h = ((w as f32 / aspect).round() as usize).max(80);
                (self.view.orbit.view_camera(lens, aspect), w, h)
            }
        };
        // A prévia é um rascunho interativo: limita o total de pixels para manter o quadro
        // responsivo mesmo com o viewport alto (a imagem é exibida ampliada).
        const MAX_PIXELS: f32 = 240_000.0;
        let px = (w * h) as f32;
        if px > MAX_PIXELS {
            let k = (MAX_PIXELS / px).sqrt();
            w = ((w as f32 * k) as usize).max(200);
            h = ((h as f32 * k) as usize).max(80);
        }
        (cam, w, h)
    }

    fn ensure_view(
        &mut self,
        ctx: &egui::Context,
        root: &Path,
        cam: ViewCamera,
        w: usize,
        h: usize,
        frame: f32,
    ) {
        let frame_project = project_for_frame(&self.project, frame);
        let sig = view_desired_sig(&frame_project, &cam, w, h, frame, self.view.cam_mode);
        if self.view.requested_sig != sig {
            self.view.requested_sig = sig;
            self.view.dirty = true;
        }
        if self.view.in_flight || !self.view.dirty {
            return;
        }
        if self.view.worker.is_none() {
            self.view.worker = Some(ViewWorker::spawn());
        }
        self.view.generation += 1;
        let struct_sig = view_struct_sig(&frame_project);
        let job = ViewJob {
            generation: self.view.generation,
            project: frame_project,
            root: self.project_dir(root),
            struct_sig,
            cam,
            w,
            h,
            frame,
        };
        let sent = self
            .view
            .worker
            .as_ref()
            .map(|wk| wk.tx.send(job).is_ok())
            .unwrap_or(false);
        if sent {
            self.view.in_flight = true;
            self.view.dirty = false;
            self.view.error = None;
            ctx.request_repaint();
        } else {
            self.view.worker = None;
            self.view.error = Some("não consegui iniciar o worker da prévia 3D".into());
        }
    }

    /// Viewport 3D interativo com o preview ao vivo da cidade. Desenha no retângulo disponível
    /// do `ui` atual (cabeçalho + imagem + dica) e cuida de orbitar/mover/zoom/seleção.
    fn live_viewport(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let ctx = ui.ctx().clone();
        let frame = effective_frame(&self.project, self.frame);

        // ── cabeçalho do viewport ──
        let mut switch_mode: Option<CamMode> = None;
        let mut frame_all = false;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("prévia 3D")
                    .font(kit::medium(13.5))
                    .color(p.text),
            );
            ui.add_space(2.0);
            if self.view.in_flight {
                let _ = ui.add(egui::Spinner::new().size(11.0));
                ui.label(RichText::new("atualizando").size(10.5).color(p.faint));
            } else {
                ui.label(RichText::new("● ao vivo").size(10.0).color(p.accent_strong));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::quiet(ui, Some(icons::MAXIMIZE), "enquadrar", p)
                    .on_hover_text("enquadrar a cena inteira na câmera livre (F)")
                    .clicked()
                {
                    frame_all = true;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let items = [("", "livre"), ("", "câmera do shot")];
                    let idx = match self.view.cam_mode {
                        CamMode::Free => 0,
                        CamMode::Shot => 1,
                    };
                    if let Some(i) = kit::segmented(ui, &items, idx, p) {
                        let m = if i == 1 { CamMode::Shot } else { CamMode::Free };
                        if m != self.view.cam_mode {
                            switch_mode = Some(m);
                        }
                    }
                });
            });
        });
        if frame_all {
            self.frame_scene(None);
        }
        if let Some(m) = switch_mode {
            match m {
                CamMode::Free => {
                    self.pause_play();
                    self.enter_free_from_shot();
                }
                CamMode::Shot => self.view.cam_mode = CamMode::Shot,
            }
        }
        ui.add_space(6.0);

        let avail = ui.available_rect_before_wrap();
        let hint_h = 22.0;
        let transport_h = if self.view.cam_mode == CamMode::Shot {
            34.0
        } else {
            0.0
        };
        let img_area = egui::Rect::from_min_max(
            avail.min,
            egui::pos2(
                avail.max.x.max(avail.min.x + 80.0),
                (avail.max.y - hint_h - transport_h).max(avail.min.y + 60.0),
            ),
        );
        let resp = ui.allocate_rect(img_area, Sense::click_and_drag());
        self.view.last_img_area = Some(img_area);
        let painter = ui.painter_at(img_area);
        let bg = Color32::from_rgb(0x17, 0x18, 0x1c);
        painter.rect_filled(img_area, 10.0, bg);

        // ── exibe o último quadro (ou mensagem de espera/erro) ──
        let (dw, dh) = if self.view.tex.is_some() && self.view.ids_w > 0 {
            (self.view.ids_w, self.view.ids_h)
        } else {
            (0, 0)
        };
        let disp_fit = if dw > 0 {
            fit_rect(img_area, dw as f32 / dh.max(1) as f32)
        } else {
            img_area
        };
        if let Some(tex) = &self.view.tex {
            if dw > 0 {
                ui.painter()
                    .with_clip_rect(disp_fit.intersect(img_area))
                    .image(
                        tex.id(),
                        disp_fit,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
            }
        }
        painter.rect_stroke(
            img_area,
            10.0,
            Stroke::new(1.0_f32, p.border),
            StrokeKind::Inside,
        );
        if let Some(err) = &self.view.error {
            painter.text(
                img_area.center(),
                egui::Align2::CENTER_CENTER,
                format!("Prévia 3D indisponível: {err}"),
                egui::FontId::proportional(13.0),
                p.error,
            );
        } else if self.project.scene.objects.iter().all(|e| !e.visible()) {
            painter.text(
                img_area.center() - egui::vec2(0.0, 8.0),
                egui::Align2::CENTER_CENTER,
                "Cena vazia",
                egui::FontId::new(14.0, egui::FontFamily::Name("medium".into())),
                Color32::from_rgb(0xE8, 0xE6, 0xE0),
            );
            painter.text(
                img_area.center() + egui::vec2(0.0, 12.0),
                egui::Align2::CENTER_CENTER,
                "Adicione uma peça para começar.",
                egui::FontId::proportional(11.5),
                Color32::from_rgb(0x9A, 0x98, 0x92),
            );
        } else if self.view.tex.is_none() {
            painter.text(
                img_area.center(),
                egui::Align2::CENTER_CENTER,
                "Preparando a prévia 3D…",
                egui::FontId::proportional(12.5),
                Color32::from_rgb(0xC8, 0xC5, 0xBE),
            );
        }

        // ── interação: orbitar / mover vista / mover peça / selecionar / zoom ──
        let shift = ui.input(|i| i.modifiers.shift);
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let (primary_pressed, other_pressed, any_released, scroll) = ui.input(|i| {
            (
                i.pointer.button_pressed(egui::PointerButton::Primary),
                i.pointer.button_pressed(egui::PointerButton::Secondary)
                    || i.pointer.button_pressed(egui::PointerButton::Middle),
                i.pointer.button_released(egui::PointerButton::Primary)
                    || i.pointer.button_released(egui::PointerButton::Secondary)
                    || i.pointer.button_released(egui::PointerButton::Middle),
                if resp.hovered() {
                    i.smooth_scroll_delta.y
                } else {
                    0.0
                },
            )
        });
        if scroll.abs() > 0.01 && resp.hovered() {
            if self.view.cam_mode == CamMode::Shot {
                self.enter_free_from_shot();
            }
            self.view.orbit.dist =
                (self.view.orbit.dist * (-scroll * 0.0015).exp()).clamp(1.5, 3500.0);
        }
        if let Some(pos) = pointer {
            if primary_pressed && img_area.contains(pos) {
                let hit = self
                    .view
                    .pick_at(pos, img_area)
                    .filter(|&i| i < self.project.scene.objects.len());
                if let Some(entry) = hit {
                    self.select_entry(Some(entry));
                    let plane_z = self.project.scene.objects[entry].location[2];
                    let (cam_now, w_now, h_now) = self.view_cam_and_size(img_area, frame);
                    let hit_area = if self.view.cam_mode == CamMode::Free {
                        img_area
                    } else {
                        fit_rect(img_area, self.project.shot.aspect.clamp(0.4, 4.0))
                    };
                    let offset = pos_to_pixels(pos, hit_area, w_now, h_now)
                        .and_then(|(px, py)| {
                            ground_hit(&cam_now, px, py, w_now as f32, h_now as f32, plane_z)
                        })
                        .map(|h| {
                            let loc = self.project.scene.objects[entry].location;
                            [loc[0] - h[0], loc[1] - h[1]]
                        })
                        .unwrap_or([0.0, 0.0]);
                    self.view.drag = Some(DragKind::Move {
                        entry,
                        plane_z,
                        offset,
                        moved: false,
                    });
                } else if shift {
                    // shift no vazio: move a vista; sobre uma peça o shift fixa o arrasto em 1 m
                    if self.view.cam_mode == CamMode::Shot {
                        self.enter_free_from_shot();
                    }
                    self.view.drag = Some(DragKind::Pan);
                } else {
                    self.view.drag = Some(DragKind::Orbit { moved: false });
                }
            } else if other_pressed && img_area.contains(pos) {
                if self.view.cam_mode == CamMode::Shot {
                    self.enter_free_from_shot();
                }
                self.view.drag = Some(DragKind::Pan);
            }
        }
        let held = ui.input(|i| i.pointer.any_down());
        if held {
            let delta = ui.input(|i| i.pointer.delta());
            if delta != egui::Vec2::ZERO {
                match self.view.drag.as_mut() {
                    Some(DragKind::Orbit { moved }) => {
                        if delta.length() > 0.05 {
                            *moved = true;
                        }
                        self.view.orbit.yaw -= delta.x * 0.006;
                        self.view.orbit.pitch =
                            (self.view.orbit.pitch + delta.y * 0.006).clamp(-1.45, 1.45);
                    }
                    Some(DragKind::Pan) => {
                        let aspect =
                            (img_area.width() / img_area.height().max(1.0)).clamp(0.4, 4.0);
                        let lens = self.project.shot.lens.clamp(8.0, 300.0);
                        let cam = self.view.orbit.view_camera(lens, aspect);
                        let (right, up, _) = cam.basis();
                        let focal = (img_area.width() * lens / 36.0).max(1.0);
                        let wpp = self.view.orbit.dist / focal;
                        for c in 0..3 {
                            self.view.orbit.target[c] +=
                                -right[c] * delta.x * wpp + up[c] * delta.y * wpp;
                        }
                    }
                    Some(DragKind::Move {
                        entry,
                        plane_z,
                        offset,
                        moved: _,
                    }) => {
                        let entry = *entry;
                        let plane_z = *plane_z;
                        let offset = *offset;
                        if entry < self.project.scene.objects.len() {
                            if let Some(pos) = pointer {
                                let (cam_now, w_now, h_now) =
                                    self.view_cam_and_size(img_area, frame);
                                let hit_area = if self.view.cam_mode == CamMode::Free {
                                    img_area
                                } else {
                                    fit_rect(img_area, self.project.shot.aspect.clamp(0.4, 4.0))
                                };
                                if let Some((px, py)) = pos_to_pixels(pos, hit_area, w_now, h_now) {
                                    if let Some(h) = ground_hit(
                                        &cam_now,
                                        px,
                                        py,
                                        w_now as f32,
                                        h_now as f32,
                                        plane_z,
                                    ) {
                                        let mut nx = h[0] + offset[0];
                                        let mut ny = h[1] + offset[1];
                                        if shift {
                                            nx = nx.round();
                                            ny = ny.round();
                                        }
                                        let e = &mut self.project.scene.objects[entry];
                                        if (e.location[0] - nx).abs() > 1e-4
                                            || (e.location[1] - ny).abs() > 1e-4
                                        {
                                            e.location[0] = nx;
                                            e.location[1] = ny;
                                            self.dirty = true;
                                            if let Some(DragKind::Move { moved, .. }) =
                                                self.view.drag.as_mut()
                                            {
                                                *moved = true;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    None => {}
                }
            }
        }
        if any_released {
            match self.view.drag.take() {
                Some(DragKind::Orbit { moved: false }) => {
                    self.select_entry(None);
                }
                Some(DragKind::Move {
                    entry, moved: true, ..
                }) => {
                    if let Some(e) = self.project.scene.objects.get(entry) {
                        let label = display_entry_label(e);
                        self.status = format!(
                            "«{}» movida para ({:.1}, {:.1})",
                            label, e.location[0], e.location[1]
                        );
                    }
                }
                _ => {}
            }
        }
        // duplo clique numa peça enquadra ela na câmera livre
        if resp.double_clicked() {
            if let Some(pos) = pointer {
                if img_area.contains(pos) {
                    if let Some(entry) = self.view.pick_at(pos, img_area) {
                        self.select_entry(Some(entry));
                        self.focus_entry(entry);
                    }
                }
            }
        }
        if resp.hovered() && ui.input(|i| i.key_pressed(egui::Key::F)) {
            self.frame_scene(None);
        }

        // ── câmera/tamanho atuais → pede novo quadro ao worker ──
        let (cam, out_w, out_h) = self.view_cam_and_size(img_area, frame);
        self.ensure_view(&ctx, root, cam, out_w, out_h, frame);

        // ── overlay: estado de render, caixa da peça selecionada, avisos e medidas ──
        if dw > 0 && self.view.error.is_none() {
            if self.view.in_flight {
                let txt = "atualizando…";
                let gal = painter.layout_no_wrap(
                    txt.to_string(),
                    egui::FontId::proportional(10.0),
                    Color32::from_rgb(0xF0, 0xEE, 0xE8),
                );
                let sz = gal.size() + egui::vec2(16.0, 8.0);
                let r = egui::Rect::from_min_size(
                    disp_fit.right_top() + egui::vec2(-8.0, 8.0) - egui::vec2(sz.x, 0.0),
                    sz,
                );
                painter.rect_filled(r, 4.0, Color32::from_black_alpha(150));
                painter.galley(
                    r.min + egui::vec2(8.0, 4.0),
                    gal,
                    Color32::from_rgb(0xF0, 0xEE, 0xE8),
                );
            }
            if !self.view.info.is_empty() {
                let txt = fit_text(&self.view.info, (disp_fit.width() - 28.0).max(60.0), 5.7);
                let gal = painter.layout_no_wrap(
                    txt,
                    egui::FontId::proportional(10.0),
                    Color32::from_rgb(0xE8, 0xE6, 0xE0),
                );
                let sz = gal.size() + egui::vec2(16.0, 8.0);
                let r = egui::Rect::from_min_size(
                    disp_fit.right_bottom() + egui::vec2(-8.0, -8.0) - egui::vec2(sz.x, sz.y),
                    sz,
                );
                painter.rect_filled(r, 4.0, Color32::from_black_alpha(130));
                painter.galley(
                    r.min + egui::vec2(8.0, 4.0),
                    gal,
                    Color32::from_rgb(0xE8, 0xE6, 0xE0),
                );
            }
        }
        if let Some(sel) = self.selected {
            if let Some(Some((lo, hi))) = self.view.bounds.get(sel).copied() {
                let corners = project_bounds(&cam, lo, hi, out_w, out_h);
                // projeta no retângulo exibido (mantém a caixa certa mesmo antes do novo quadro)
                let to_disp = |q: [f32; 2]| -> egui::Pos2 {
                    egui::pos2(
                        disp_fit.left() + q[0] / out_w as f32 * disp_fit.width(),
                        disp_fit.top() + q[1] / out_h as f32 * disp_fit.height(),
                    )
                };
                let edges: [(usize, usize); 12] = [
                    (0, 1),
                    (1, 3),
                    (3, 2),
                    (2, 0),
                    (4, 5),
                    (5, 7),
                    (7, 6),
                    (6, 4),
                    (0, 4),
                    (1, 5),
                    (2, 6),
                    (3, 7),
                ];
                let scene_clip = painter.with_clip_rect(disp_fit);
                for (a, b) in edges {
                    if let (Some(pa), Some(pb)) = (corners[a], corners[b]) {
                        scene_clip.line_segment(
                            [to_disp(pa), to_disp(pb)],
                            Stroke::new(1.3_f32, Color32::from_rgb(0x86, 0xC6, 0xE3)),
                        );
                    }
                }
            }
        }
        if !self.view.warnings.is_empty() {
            let mut y = disp_fit.bottom() - 32.0;
            for w in self.view.warnings.iter().rev().take(3) {
                let txt = format!("aviso: {w}");
                painter.text(
                    egui::pos2(disp_fit.left() + 10.0, y),
                    egui::Align2::LEFT_CENTER,
                    txt,
                    egui::FontId::proportional(10.0),
                    Color32::from_rgb(0xF6, 0xC8, 0x8C),
                );
                y -= 14.0;
            }
        }
        // ── transporte do shot (só no modo câmera do shot) ──
        if transport_h > 0.0 {
            let tl = egui::Rect::from_min_max(
                egui::pos2(img_area.left(), img_area.bottom() + 7.0),
                egui::pos2(img_area.right(), img_area.bottom() + 7.0 + 28.0),
            );
            let mut toggle_play = false;
            let mut stop = false;
            let mut seek: Option<f32> = None;
            let mut toggle_loop = false;
            ui.scope_builder(egui::UiBuilder::new().max_rect(tl), |ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let icon = if self.playing {
                        icons::PAUSE
                    } else {
                        icons::PLAY
                    };
                    if kit::icon_button_sized(
                        ui,
                        icon,
                        if self.playing {
                            "pausar o movimento"
                        } else {
                            "tocar o movimento do shot (quadros 1..=frames)"
                        },
                        self.playing,
                        p,
                        28.0,
                        14.0,
                    )
                    .clicked()
                    {
                        toggle_play = true;
                    }
                    if kit::icon_button_sized(
                        ui,
                        icons::CIRCLE_STOP,
                        "parar e voltar ao quadro 1",
                        false,
                        p,
                        28.0,
                        13.0,
                    )
                    .clicked()
                    {
                        stop = true;
                    }
                    let frames_f = self.project.shot.frames.max(1) as f32;
                    let mut cur = effective_frame(&self.project, self.frame).clamp(1.0, frames_f);
                    let label_w = 86.0;
                    let loop_w = 28.0;
                    let slider_w = (ui.available_width() - label_w - loop_w - 10.0).max(60.0);
                    let slider = egui::Slider::new(&mut cur, 1.0..=frames_f)
                        .show_value(false)
                        .fixed_decimals(0);
                    if ui
                        .add_sized([slider_w, 20.0], slider)
                        .on_hover_text("quadro do shot")
                        .changed()
                    {
                        seek = Some(cur);
                    }
                    ui.add_sized(
                        [label_w, 20.0],
                        egui::Label::new(
                            RichText::new(format!("q {:.0} / {:.0}", cur.round(), frames_f))
                                .monospace()
                                .size(10.5)
                                .color(p.faint),
                        ),
                    );
                    if kit::icon_button_sized(
                        ui,
                        icons::REFRESH_CW,
                        "repetir ao chegar no fim",
                        self.play_loop,
                        p,
                        28.0,
                        13.0,
                    )
                    .clicked()
                    {
                        toggle_loop = true;
                    }
                });
            });
            if let Some(f) = seek {
                self.pause_play();
                self.frame = f.round().clamp(1.0, self.project.shot.frames.max(1) as f32) as i64;
                self.play_pos = self.frame as f32;
            }
            if stop {
                self.pause_play();
                self.frame = 1;
                self.play_pos = 1.0;
            }
            if toggle_play {
                if self.playing {
                    self.pause_play();
                } else {
                    self.start_play();
                }
            }
            if toggle_loop {
                self.play_loop = !self.play_loop;
            }
        }
        // ── dica de controles ──
        let hint = match self.view.cam_mode {
            CamMode::Free => {
                "arrastar: orbitar · botão direito: mover a vista · roda: zoom · clique: selecionar · arraste a peça: mover no chão"
            }
            CamMode::Shot => {
                "câmera do shot · use a barra abaixo para tocar o movimento; arraste na cena para voltar à câmera livre"
            }
        };
        ui.painter().text(
            egui::pos2(
                img_area.left() + 2.0,
                img_area.bottom() + 12.0 + transport_h,
            ),
            egui::Align2::LEFT_CENTER,
            hint,
            egui::FontId::proportional(10.5),
            p.faint,
        );
        let _ = resp;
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
        self.advance_playback(&ctx);
        self.poll(&ctx);
        self.poll_view(&ctx);
        let mut act: Option<CineAct> = None;
        self.project_bar(ui, root, p);
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            if let Some(i) = kit::tabs(ui, &TABS, self.tab.index(), p) {
                let new_tab = CineTab::from_index(i);
                if new_tab != self.tab {
                    self.view.drag = None;
                    self.tab = new_tab;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(10.0);
                if !self.status.is_empty() {
                    ui.add(
                        egui::Label::new(RichText::new(&self.status).size(10.5).color(p.faint))
                            .truncate(),
                    );
                }
            });
        });
        kit::hairline(ui, p);
        ui.add_space(4.0);
        self.pending_banners(ui, root, p);
        match self.tab {
            CineTab::Cena => self.tab_cena(ui, root, p),
            CineTab::Camera => self.tab_camera(ui, root, p),
            CineTab::Look => self.tab_look(ui, root, p),
            CineTab::Texturas => self.tab_texturas(ui, root, &ctx, p),
            CineTab::Render => self.tab_render(ui, root, &ctx, p),
            CineTab::Exportar => act = self.tab_exportar(ui, root, &ctx, p),
        }
        self.add_dialog(&ctx, root, p);
        self.poll(&ctx);
        self.poll_view(&ctx);
        act
    }

    fn project_bar(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let mut do_new = false;
        let mut do_open = false;
        let mut do_save = false;
        let mut do_save_as = false;
        let mut do_import = false;
        let mut do_kit_apply = false;
        let mut do_kit_cam = false;
        let mut do_kit_open = false;
        let mut do_kit_export = false;
        let mut apply_preset: Option<PathBuf> = None;
        let mut open_example: Option<PathBuf> = None;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            chrome::panel_head(ui, Some(icons::LANDMARK), "cidade cinemática", p);
            ui.add_space(8.0);
            let r = ui.add_sized(
                [230.0, 30.0],
                egui::TextEdit::singleline(&mut self.project.name)
                    .font(egui::FontId::proportional(14.0))
                    .hint_text("nome da cidade"),
            );
            if r.changed() {
                self.dirty = true;
            }
            ui.add_space(2.0);
            if self.dirty {
                ui.label(
                    RichText::new("● não salvo")
                        .size(11.0)
                        .color(p.accent_strong),
                );
            } else if let Some(path) = &self.path {
                let shown = fit_text(&rel_to(root, path), 240.0, 6.2);
                ui.label(RichText::new(shown).monospace().size(10.5).color(p.faint));
            } else {
                ui.label(RichText::new("novo projeto").size(11.0).color(p.faint));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(2.0);
                let saved = if self.dirty {
                    kit::primary_icon(ui, icons::SAVE, "salvar", p).clicked()
                } else {
                    kit::button(ui, Some(icons::SAVE), "salvar", p).clicked()
                };
                if saved {
                    do_save = true;
                }
                ui.add_space(4.0);
                let kit_menu = ui
                    .menu_button("kit ▾", |ui| {
                        ui.set_min_width(320.0);
                        kit::eyebrow(ui, "exemplos do kit", p);
                        if self.examples.is_empty() {
                            ui.label(
                                RichText::new("nenhum .tcena de exemplo encontrado")
                                    .size(11.0)
                                    .color(p.faint),
                            );
                        }
                        for f in &self.examples {
                            if kit::menu_item(ui, icons::FOLDER_OPEN, &nice_stem(f), p) {
                                open_example = Some(f.clone());
                            }
                        }
                        kit::menu_sep(ui, p);
                        kit::eyebrow(ui, "presets shot + look", p);
                        ui.label(
                            RichText::new(
                                "trocam câmera, sol, céu, névoa e grau sem mexer na cena.",
                            )
                            .size(10.5)
                            .color(p.faint),
                        );
                        if self.kit_presets.is_empty() {
                            ui.label(
                                RichText::new("nenhum preset encontrado")
                                    .size(11.0)
                                    .color(p.faint),
                            );
                        }
                        for dir in &self.kit_presets {
                            if kit::menu_item(ui, icons::GLOBE, &kit_preset_label(dir), p) {
                                apply_preset = Some(dir.clone());
                            }
                        }
                        kit::menu_sep(ui, p);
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
                        kit::menu_sep(ui, p);
                        if kit::menu_item(ui, icons::TARGET, "usar camera.json do kit…", p) {
                            do_kit_cam = true;
                        }
                    })
                    .response;
                let _ = kit_menu.on_hover_text(
                    "exemplos prontos e presets de câmera/look do repo oficial (MIT)",
                );
                let arquivo_menu = ui
                    .menu_button("arquivo ▾", |ui| {
                        ui.set_min_width(240.0);
                        if kit::menu_item(ui, icons::PLUS, "novo quarteirão", p) {
                            do_new = true;
                        }
                        if kit::menu_item(ui, icons::FOLDER_OPEN, "abrir cena…", p) {
                            do_open = true;
                        }
                        if kit::menu_item(ui, icons::SAVE, "salvar como…", p) {
                            do_save_as = true;
                        }
                        kit::menu_sep(ui, p);
                        if kit::menu_item(ui, icons::FILE_DOWN, "importar .tmodel…", p) {
                            do_import = true;
                        }
                    })
                    .response;
                let _ = arquivo_menu.on_hover_text("novo, abrir, salvar como e importar modelo");
            });
        });
        if do_new {
            self.new_quarteirao(root);
        }
        if let Some(dir) = apply_preset {
            self.apply_kit_preset(&dir);
        }
        if let Some(f) = open_example {
            if self.dirty {
                self.pending_kit = None;
                self.pending_open = Some(f);
            } else {
                self.load_from(root, f);
            }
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
        if do_import {
            let dir = root.join("Modelos");
            let start = if dir.is_dir() {
                dir
            } else {
                root.to_path_buf()
            };
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("techne model (.tmodel)", &["tmodel"])
                .set_directory(start)
                .pick_file()
            {
                self.import_model(root, &path);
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
        if do_kit_cam {
            let dir = cenas_dir(root);
            let start = if dir.is_dir() {
                dir
            } else {
                self.project_dir(root)
            };
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("câmera do kit (camera.json)", &["json"])
                .set_title("escolher camera.json (source/matchmove do kit)")
                .set_directory(&start)
                .pick_file()
            {
                self.apply_camera_json(&path);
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

    /// Avisos de confirmação (abrir cena/preset com mudanças não salvas) mostrados acima da aba.
    fn pending_banners(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let mut do_load: Option<PathBuf> = None;
        let mut confirm_kit = false;
        let mut cancel_open = false;
        let mut cancel_kit = false;
        if let Some(pend) = self.pending_open.clone() {
            egui::Frame::new()
                .fill(p.accent_soft)
                .corner_radius(7.0)
                .inner_margin(7.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "abrir «{}» e descartar as mudanças não salvas do projeto atual?",
                                nice_stem(&pend)
                            ))
                            .size(10.0)
                            .color(p.text),
                        );
                        if kit::button(ui, None, "abrir mesmo assim", p).clicked() {
                            do_load = Some(pend.clone());
                        }
                        if kit::quiet(ui, None, "cancelar", p).clicked() {
                            cancel_open = true;
                        }
                    });
                });
            ui.add_space(3.0);
        }
        if let Some(pend) = self.pending_kit.clone() {
            let pname = pend
                .parent()
                .map(kit_preset_name)
                .unwrap_or_else(|| file_label(&pend));
            egui::Frame::new()
                .fill(p.accent_soft)
                .corner_radius(7.0)
                .inner_margin(7.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "abrir o projeto do kit «{pname}» e descartar as mudanças não salvas do projeto atual?"
                            ))
                            .size(10.0)
                            .color(p.text),
                        );
                        if kit::button(ui, None, "abrir do kit mesmo assim", p).clicked() {
                            confirm_kit = true;
                        }
                        if kit::quiet(ui, None, "cancelar", p).clicked() {
                            cancel_kit = true;
                        }
                    });
                });
            ui.add_space(3.0);
        }
        if cancel_open {
            self.pending_open = None;
        }
        if cancel_kit {
            self.pending_kit = None;
        }
        if confirm_kit {
            self.confirm_pending_kit(root);
        }
        if let Some(path) = do_load {
            self.pending_open = None;
            self.pending_kit = None;
            self.load_from(root, path);
        }
    }

    // ── aba: cena (cenário + prévia 3D ao vivo + inspetor) ──────────────────

    fn tab_cena(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let full = fill_rect(ui);
        let total_w = full.width().max(360.0);
        let gap = 12.0_f32;
        let left_w = if total_w >= 1120.0 {
            268.0
        } else if total_w >= 880.0 {
            224.0
        } else {
            188.0
        };
        let right_w = if total_w >= 1120.0 {
            332.0
        } else if total_w >= 880.0 {
            276.0
        } else {
            228.0
        };
        let center_w = (total_w - left_w - right_w - gap * 2.0).max(120.0);
        let left_rect = egui::Rect::from_min_size(full.min, egui::vec2(left_w, full.height()));
        let center_rect = egui::Rect::from_min_size(
            full.min + egui::vec2(left_w + gap, 0.0),
            egui::vec2(center_w, full.height()),
        );
        let right_rect = egui::Rect::from_min_size(
            full.min + egui::vec2(left_w + gap + center_w + gap, 0.0),
            egui::vec2(right_w, full.height()),
        );

        // cartões de fundo dos dois painéis laterais (o centro é a cena)
        for r in [left_rect, right_rect] {
            ui.painter().rect_filled(r, 10.0, p.bg_secondary);
            ui.painter()
                .rect_stroke(r, 10.0, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
        }

        let mut open_add = false;
        let mut select: Option<Option<usize>> = None;
        let mut toggle_vis: Option<usize> = None;
        let mut remove: Option<usize> = None;

        let left_inner = left_rect.shrink(12.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(left_inner), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("cine-cena-outliner")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let cw = ui.available_width();
                    ui.horizontal(|ui| {
                        chrome::panel_head(ui, Some(icons::LAYERS), "cenário", p);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let n = self.project.scene.objects.len();
                            let vis = self
                                .project
                                .scene
                                .objects
                                .iter()
                                .filter(|e| e.visible())
                                .count();
                            let txt = if n == 0 {
                                "vazio".to_string()
                            } else if vis == n {
                                format!("{n} peça{}", if n == 1 { "" } else { "s" })
                            } else {
                                format!("{vis} de {n} visíveis")
                            };
                            ui.label(RichText::new(txt).size(11.0).color(p.faint));
                        });
                    });
                    ui.add_space(8.0);
                    if wide_button(ui, icons::PLUS, "adicionar peça", p)
                        .on_hover_text("abrir o catálogo de geradores: cidade, quarteirão, pessoas, veículos e módulos do kit")
                        .clicked()
                    {
                        open_add = true;
                    }
                    ui.add_space(10.0);
                    if self.project.scene.objects.is_empty() {
                        egui::Frame::new()
                            .fill(p.bg)
                            .stroke(Stroke::new(1.0_f32, p.border))
                            .corner_radius(8.0)
                            .inner_margin(egui::Margin::same(14))
                            .show(ui, |ui| {
                                ui.set_width((cw - 28.0).max(60.0));
                                ui.vertical_centered(|ui| {
                                    ui.label(kit::icon(icons::LAYERS, 22.0).color(p.faint));
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("Nenhuma peça ainda")
                                            .font(kit::medium(12.5))
                                            .color(p.text),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new("Adicione um quarteirão, uma cidade ou um módulo do kit para começar.")
                                            .size(11.0)
                                            .color(p.faint),
                                    );
                                });
                            });
                    }
                    let n = self.project.scene.objects.len();
                    for i in 0..n {
                        let selected = self.selected == Some(i);
                        let (label, sub, visible) = {
                            let e = &self.project.scene.objects[i];
                            (display_entry_label(e), entry_sublabel(e), e.visible())
                        };
                        let fill = if selected { p.accent_soft } else { p.bg };
                        let stroke = if selected {
                            Stroke::new(1.0_f32, p.accent_strong)
                        } else {
                            Stroke::new(1.0_f32, p.border)
                        };
                        let fr = egui::Frame::new()
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(8.0)
                            .inner_margin(egui::Margin::symmetric(5, 5))
                            .show(ui, |ui| {
                                ui.set_width((cw - 10.0).max(60.0));
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let eye = if visible { icons::EYE } else { icons::EYE_OFF };
                                    let tip = if visible {
                                        "esconder peça (sai da cena e da prévia)"
                                    } else {
                                        "mostrar peça"
                                    };
                                    if kit::icon_button_sized(ui, eye, tip, false, p, 28.0, 14.0)
                                        .clicked()
                                    {
                                        toggle_vis = Some(i);
                                    }
                                    let trash_w = if selected { 28.0 } else { 0.0 };
                                    let text_w =
                                        (ui.available_width() - trash_w - 6.0).max(36.0);
                                    let (rect, r) = ui.allocate_exact_size(
                                        egui::vec2(text_w, 38.0),
                                        Sense::click(),
                                    );
                                    let name_col = if visible { p.text } else { p.faint };
                                    let name = fit_text(&label, text_w - 3.0, 7.2);
                                    let sub = fit_text(&sub, text_w - 3.0, 5.9);
                                    let paint = ui.painter().with_clip_rect(rect);
                                    paint.text(
                                        rect.left_top() + egui::vec2(2.0, 1.0),
                                        egui::Align2::LEFT_TOP,
                                        name,
                                        egui::FontId::proportional(13.0),
                                        name_col,
                                    );
                                    paint.text(
                                        rect.left_bottom() + egui::vec2(2.0, -1.0),
                                        egui::Align2::LEFT_BOTTOM,
                                        sub,
                                        egui::FontId::proportional(10.5),
                                        p.faint,
                                    );
                                    if r.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if r.clicked() {
                                        select = Some(Some(i));
                                    }
                                    if selected
                                        && kit::icon_button_sized(
                                            ui,
                                            icons::TRASH_2,
                                            "remover peça da cena",
                                            false,
                                            p,
                                            28.0,
                                            14.0,
                                        )
                                        .clicked()
                                    {
                                        remove = Some(i);
                                    }
                                });
                            });
                        if selected {
                            let rr = fr.response.rect;
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    rr.left_top() + egui::vec2(0.0, 8.0),
                                    egui::vec2(3.0, (rr.height() - 16.0).max(6.0)),
                                ),
                                2.0,
                                p.accent_strong,
                            );
                        }
                        ui.add_space(6.0);
                    }
                });
        });

        ui.scope_builder(egui::UiBuilder::new().max_rect(center_rect), |ui| {
            self.live_viewport(ui, root, p);
        });

        let right_inner = right_rect.shrink(12.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(right_inner), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("cine-cena-inspector")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.inspector_ui(ui, p);
                });
        });

        if open_add {
            self.show_add = true;
        }
        if let Some(sel) = select {
            self.select_entry(sel);
        }
        if let Some(i) = toggle_vis {
            let mut new_status = None;
            if let Some(e) = self.project.scene.objects.get_mut(i) {
                e.visible = !e.visible;
                self.dirty = true;
                self.build_dirty = true;
                new_status = Some(format!(
                    "«{}» {}",
                    display_entry_label(e),
                    if e.visible { "visível" } else { "escondida" }
                ));
            }
            if let Some(s) = new_status {
                self.status = s;
            }
        }
        if let Some(i) = remove {
            if i < self.project.scene.objects.len() {
                let e = self.project.scene.objects.remove(i);
                let n = self.project.scene.objects.len();
                self.select_entry(if n == 0 { None } else { Some(i.min(n - 1)) });
                self.dirty = true;
                self.build_dirty = true;
                self.status = format!("«{}» removida da cena.", display_entry_label(&e));
            }
        }
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, p: Palette) {
        chrome::panel_head(ui, Some(icons::SCAN_SEARCH), "inspetor", p);
        ui.add_space(6.0);
        let n = self.project.scene.objects.len();
        let Some(sel) = self.selected.filter(|&i| i < n) else {
            ui.add_space(14.0);
            ui.vertical_centered(|ui| {
                ui.label(kit::icon(icons::TARGET, 26.0).color(p.faint));
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Nenhuma peça selecionada")
                        .font(kit::medium(14.0))
                        .color(p.text),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Clique numa peça no cenário ou na cena 3D para editar posição, escala e parâmetros.",
                    )
                    .size(11.5)
                    .color(p.muted),
                );
            });
            ui.add_space(16.0);
            if let Some(b) = &self.build {
                egui::Frame::new()
                    .fill(p.bg)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(8.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        kit::eyebrow(ui, "na cena", p);
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(format!(
                                "{} peça{} · {} triângulos · {:.0} ms",
                                b.objects,
                                if b.objects == 1 { "" } else { "s" },
                                mil(b.ntris),
                                b.ms
                            ))
                            .size(12.0)
                            .color(p.text),
                        );
                        if !b.errors.is_empty() {
                            ui.add_space(2.0);
                            for e in &b.errors {
                                ui.label(RichText::new(e).size(10.5).color(p.error));
                            }
                        }
                    });
                ui.add_space(12.0);
            }
            kit::eyebrow(ui, "na cena 3d", p);
            ui.add_space(4.0);
            shortcut_row(ui, "arrastar", "orbitar a câmera livre", p);
            shortcut_row(ui, "botão direito", "mover a vista", p);
            shortcut_row(ui, "roda", "aproximar / afastar", p);
            shortcut_row(ui, "clique", "selecionar uma peça", p);
            shortcut_row(ui, "arrastar peça", "mover no chão · shift = 1 m", p);
            shortcut_row(ui, "duplo clique", "enquadrar a peça", p);
            return;
        };
        if self.params_edit_for != Some(sel) {
            self.params_edit_for = Some(sel);
            let params = &self.project.scene.objects[sel].params;
            self.params_edit = if params.is_null() {
                String::new()
            } else {
                serde_json::to_string_pretty(params).unwrap_or_else(|_| params.to_string())
            };
            self.params_error = None;
        }
        let (gen_id, desc, summary, has_gen) = {
            let e = &self.project.scene.objects[sel];
            (
                e.generator.clone().unwrap_or_else(|| "modelo".into()),
                entry_generator_desc(e),
                entry_params_summary(e),
                e.generator.is_some(),
            )
        };
        let mut changed = false;
        let mut focus = false;
        let mut duplicate = false;
        let mut remove = false;
        let mut apply_params = false;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("peça {} de {}", sel + 1, n))
                    .size(11.0)
                    .color(p.faint),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button_sized(
                    ui,
                    icons::TARGET,
                    "enquadrar peça (duplo clique na cena)",
                    false,
                    p,
                    28.0,
                    14.0,
                )
                .clicked()
                {
                    focus = true;
                }
                if kit::icon_button_sized(
                    ui,
                    icons::COPY,
                    "duplicar peça (cópia +6 m em X)",
                    false,
                    p,
                    28.0,
                    14.0,
                )
                .clicked()
                {
                    duplicate = true;
                }
            });
        });
        ui.add_space(4.0);
        {
            let e = &mut self.project.scene.objects[sel];
            kit::eyebrow(ui, "nome", p);
            ui.add_space(2.0);
            if ui
                .add(
                    egui::TextEdit::singleline(&mut e.name)
                        .desired_width(f32::INFINITY)
                        .font(egui::FontId::proportional(13.5)),
                )
                .changed()
            {
                changed = true;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("semente").size(11.0).color(p.muted));
                if ui
                    .add(
                        egui::DragValue::new(&mut e.seed)
                            .speed(1.0)
                            .range(0..=999_999),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("gerador · {gen_id}"))
                            .monospace()
                            .size(10.5)
                            .color(p.faint),
                    );
                });
            });
        }
        ui.add_space(4.0);
        ui.label(RichText::new(desc).size(11.0).color(p.faint));
        ui.add_space(2.0);
        ui.label(RichText::new(summary).monospace().size(10.0).color(p.muted));
        ui.add_space(8.0);
        kit::hairline(ui, p);
        ui.add_space(6.0);
        kit::eyebrow(ui, "transformar", p);
        ui.add_space(5.0);
        {
            let e = &mut self.project.scene.objects[sel];
            if axis_row(ui, "posição (m)", &mut e.location, 0.5, "", p) {
                changed = true;
            }
            ui.add_space(4.0);
            if axis_row(ui, "rotação (°)", &mut e.rotation, 2.0, "°", p) {
                changed = true;
            }
            ui.add_space(4.0);
            if axis_row(ui, "escala", &mut e.scale, 0.02, "", p) {
                changed = true;
            }
        }
        ui.add_space(3.0);
        ui.label(
            RichText::new("arraste a peça na cena 3D para mover no chão.")
                .size(10.5)
                .color(p.faint),
        );
        if has_gen {
            ui.add_space(8.0);
            kit::hairline(ui, p);
            ui.add_space(6.0);
            kit::eyebrow(ui, "parâmetros do gerador", p);
            ui.add_space(2.0);
            ui.label(
                RichText::new(
                    "JSON opcional · vazio usa o padrão do gerador. ex.: {\"kind\":\"tank_wood\"} · {\"module\":\"cranes\"}.",
                )
                .size(10.5)
                .color(p.faint),
            );
            ui.add_space(4.0);
            ui.add(
                egui::TextEdit::multiline(&mut self.params_edit)
                    .hint_text("{}")
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Monospace)
                    .code_editor(),
            );
            if let Some(err) = &self.params_error {
                ui.add_space(2.0);
                ui.label(RichText::new(err).size(10.5).color(p.error));
            }
            ui.add_space(4.0);
            if kit::button(ui, Some(icons::CHECK), "aplicar parâmetros", p).clicked() {
                apply_params = true;
            }
        }
        ui.add_space(8.0);
        kit::hairline(ui, p);
        ui.add_space(6.0);
        if kit::danger_quiet(ui, "remover peça", p).clicked() {
            remove = true;
        }
        if changed {
            self.dirty = true;
            self.build_dirty = true;
        }
        if apply_params {
            self.apply_params_edit(sel);
        }
        if focus {
            self.focus_entry(sel);
        }
        if duplicate {
            if let Some(mut copy) = self.project.scene.objects.get(sel).cloned() {
                copy.location[0] += 6.0;
                if !copy.name.trim().is_empty() {
                    copy.name = format!("{} cópia", copy.name.trim());
                }
                self.project.scene.objects.push(copy);
                let new_i = self.project.scene.objects.len() - 1;
                self.select_entry(Some(new_i));
                self.dirty = true;
                self.build_dirty = true;
                let label = display_entry_label(&self.project.scene.objects[new_i]);
                self.status = format!("duplicada: «{label}»");
            }
        }
        if remove && sel < self.project.scene.objects.len() {
            let e = self.project.scene.objects.remove(sel);
            let n = self.project.scene.objects.len();
            self.select_entry(if n == 0 { None } else { Some(sel.min(n - 1)) });
            self.dirty = true;
            self.build_dirty = true;
            self.status = format!("«{}» removida da cena.", display_entry_label(&e));
        }
    }

    /// Diálogo «adicionar peça»: cidade, quarteirão, pessoas, veículos ou um módulo do kit com
    /// semente e params JSON. Um só lugar para criar; a cena e o inspetor ficam limpos.
    fn add_dialog(&mut self, ctx: &egui::Context, _root: &Path, p: Palette) {
        if !self.show_add {
            return;
        }
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut do_add = false;
        egui::Window::new("adicionar peça à cidade")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                    .corner_radius(12.0)
                    .inner_margin(egui::Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Adicionar peça")
                            .font(kit::serif(24.0))
                            .color(p.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::icon_button_sized(ui, icons::X, "fechar (Esc)", false, p, 28.0, 13.0)
                            .clicked()
                        {
                            close = true;
                        }
                    });
                });
                ui.label(
                    RichText::new("Escolha o gerador; a prévia 3D atualiza em seguida.")
                        .size(11.5)
                        .color(p.muted),
                );
                ui.add_space(10.0);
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
                ui.add_space(14.0);
                match self.add_kind {
                    0 => {
                        ui.label(RichText::new("Cidade procedural: quarteirões, ruas, avenida, praça e prédios com andares. Tudo determinístico pela semente.").size(11.5).color(p.muted));
                        ui.add_space(8.0);
                        let c = &mut self.cidade;
                        egui::Grid::new("cine-cidade-form")
                            .num_columns(4)
                            .spacing([14.0, 9.0])
                            .show(ui, |ui| {
                                field_u32(ui, "colunas", &mut c.colunas, 1..=12, p);
                                field_u32(ui, "filas", &mut c.filas, 1..=12, p);
                                ui.end_row();
                                field_f32(
                                    ui,
                                    "lado do quarteirão",
                                    &mut c.quarteirao,
                                    0.5,
                                    20.0..=160.0,
                                    " m",
                                    p,
                                );
                                field_f32(ui, "rua", &mut c.rua, 0.5, 6.0..=40.0, " m", p);
                                ui.end_row();
                                field_u32(ui, "andares mín.", &mut c.andares_min, 1..=40, p);
                                field_u32(ui, "andares máx.", &mut c.andares_max, 1..=60, p);
                                ui.end_row();
                                field_f32(
                                    ui,
                                    "altura do andar",
                                    &mut c.andar,
                                    0.05,
                                    2.5..=6.0,
                                    " m",
                                    p,
                                );
                                field_f32(ui, "recuo", &mut c.recuo, 0.02, 0.0..=4.0, " m", p);
                                ui.end_row();
                                field_f32(
                                    ui,
                                    "avenida central",
                                    &mut c.avenida,
                                    0.5,
                                    0.0..=60.0,
                                    " m",
                                    p,
                                );
                                field_i64(ui, "semente", &mut c.semente, p);
                                ui.end_row();
                                ui.label(RichText::new("praça central").size(11.5).color(p.muted));
                                ui.checkbox(&mut c.praca, "com praça");
                                ui.label("");
                                ui.label("");
                                ui.end_row();
                            });
                    }
                    1 => {
                        ui.label(RichText::new("Quarteirão: o bloco inicial do kit (calçada, prédios de tijolo e reboco, telhado).").size(11.5).color(p.muted));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("semente").size(11.5).color(p.muted));
                            ui.add(
                                egui::DragValue::new(&mut self.q_semente)
                                    .speed(1.0)
                                    .range(0..=999_999),
                            );
                        });
                    }
                    2 => {
                        ui.label(RichText::new("Pessoas: multidão determinística sobre o plano de ruas. A quantidade limita o recorte e a área x/y recorta a janela em torno da origem.").size(11.5).color(p.muted));
                        ui.add_space(8.0);
                        let f = &mut self.pessoas;
                        egui::Grid::new("cine-pessoas-form")
                            .num_columns(4)
                            .spacing([14.0, 9.0])
                            .show(ui, |ui| {
                                field_u32(ui, "quantidade", &mut f.quantidade, 1..=400, p);
                                field_i64(ui, "semente", &mut f.semente, p);
                                ui.end_row();
                                field_f32(ui, "área x", &mut f.area_x, 0.5, 4.0..=300.0, " m", p);
                                field_f32(ui, "área y", &mut f.area_y, 0.5, 4.0..=300.0, " m", p);
                                ui.end_row();
                            });
                    }
                    3 => {
                        ui.label(RichText::new("Veículos: port fiel (sedan, táxi, van, pickup, caminhão e demais kinds) ao longo do eixo X em faixas alternadas.").size(11.5).color(p.muted));
                        ui.add_space(8.0);
                        let f = &mut self.veiculos;
                        egui::Grid::new("cine-veiculos-form")
                            .num_columns(4)
                            .spacing([14.0, 9.0])
                            .show(ui, |ui| {
                                field_u32(ui, "quantidade", &mut f.quantidade, 1..=80, p);
                                field_u32(ui, "faixas", &mut f.faixas, 1..=6, p);
                                ui.end_row();
                                field_f32(
                                    ui,
                                    "comprimento (eixo x)",
                                    &mut f.comprimento,
                                    0.5,
                                    4.0..=300.0,
                                    " m",
                                    p,
                                );
                                field_f32(
                                    ui,
                                    "largura da faixa",
                                    &mut f.largura_faixa,
                                    0.05,
                                    2.0..=5.0,
                                    " m",
                                    p,
                                );
                                ui.end_row();
                                field_i64(ui, "semente", &mut f.semente, p);
                                ui.end_row();
                            });
                    }
                    _ => {
                        ui.label(RichText::new("Módulos do kit: geradores de assets portados do repositório oficial (MIT). Escolha o módulo, a semente e, se quiser, os parâmetros em JSON.").size(11.5).color(p.muted));
                        ui.add_space(8.0);
                        let selected = self.module_sel.min(KIT_MODULES.len().saturating_sub(1));
                        self.module_sel = selected;
                        let cur = KIT_MODULES[selected];
                        egui::Grid::new("cine-modulo-form")
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(RichText::new("módulo").size(11.5).color(p.muted));
                                egui::ComboBox::from_id_salt("cine-modulo-id")
                                    .width(400.0)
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
                                ui.label(RichText::new("semente").size(11.5).color(p.muted));
                                ui.add(
                                    egui::DragValue::new(&mut self.module_seed)
                                        .speed(1.0)
                                        .range(0..=999_999),
                                );
                                ui.end_row();
                            });
                        let cur =
                            KIT_MODULES[self.module_sel.min(KIT_MODULES.len().saturating_sub(1))];
                        ui.add_space(6.0);
                        ui.label(RichText::new(cur.desc).size(11.0).color(p.muted));
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Parâmetros em JSON (opcional)")
                                .size(11.5)
                                .color(p.muted),
                        );
                        ui.add_space(2.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut self.module_params)
                                .hint_text("ex.: {\"kind\":\"tank_wood\"}")
                                .desired_rows(2)
                                .desired_width(f32::INFINITY)
                                .font(egui::TextStyle::Monospace),
                        );
                        let trimmed = self.module_params.trim();
                        if !trimmed.is_empty() {
                            ui.add_space(2.0);
                            match parse_module_params(&self.module_params) {
                                (_, Some(warn)) => {
                                    ui.label(RichText::new(warn).size(10.5).color(p.error));
                                }
                                (serde_json::Value::Null, None) => {
                                    ui.label(
                                        RichText::new("JSON nulo — params padrão do módulo.")
                                            .size(10.5)
                                            .color(p.faint),
                                    );
                                }
                                (_, None) => {
                                    ui.label(
                                        RichText::new(
                                            "JSON válido — será enviado ao gerador como params.",
                                        )
                                        .size(10.5)
                                        .color(p.faint),
                                    );
                                }
                            }
                        }
                    }
                }
                ui.add_space(16.0);
                kit::hairline(ui, p);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if kit::quiet(ui, None, "cancelar", p).clicked() {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::primary_icon(ui, icons::PLUS, "adicionar à cena", p).clicked() {
                            do_add = true;
                        }
                    });
                });
            });
        if do_add {
            match self.add_kind {
                0 => self.add_cidade(),
                1 => self.add_quarteirao(),
                2 => self.add_pessoas(),
                3 => self.add_veiculos(),
                _ => {
                    let _ = self.add_selected_module();
                }
            }
            self.show_add = false;
        } else if close {
            self.show_add = false;
        }
    }

    // ── aba: câmera & luz (controles à esquerda, prévia 3D à direita) ──────

    fn tab_camera(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let full = fill_rect(ui);
        let w = full.width();
        let left_w = if w >= 1000.0 {
            390.0
        } else if w >= 760.0 {
            330.0
        } else {
            (w * 0.46).max(240.0)
        };
        let gap = 12.0;
        let left = egui::Rect::from_min_size(full.min, egui::vec2(left_w, full.height()));
        let right =
            egui::Rect::from_min_max(egui::pos2(full.min.x + left_w + gap, full.min.y), full.max);
        ui.painter().rect_filled(left, 10.0, p.bg_secondary);
        ui.painter().rect_stroke(
            left,
            10.0,
            Stroke::new(1.0_f32, p.border),
            StrokeKind::Inside,
        );
        let left_inner = left.shrink(12.0);
        let mut changed = false;
        let mut do_cam_json = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(left_inner), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("cine-cam-left")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(left_inner.width().max(120.0));
                    let project = &mut self.project;
                    let shot = &mut project.shot;
                    let look = &mut project.look;
                    chrome::panel_head(ui, Some(icons::TARGET), "câmera do shot", p);
                    ui.label(RichText::new("enquadramento do render final. no topo da prévia 3D, troque para «câmera do shot» para ver exatamente este quadro.").size(11.0).color(p.faint));
                    ui.add_space(6.0);
                    egui::Grid::new("cine-cam-form")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new("lente").size(10.5).color(p.muted));
                            if ui
                                .add(
                                    egui::DragValue::new(&mut shot.lens)
                                        .speed(0.5)
                                        .range(8.0..=200.0)
                                        .suffix(" mm"),
                                )
                                .on_hover_text("distância focal em mm (sensor de 36 mm); menor = mais grande angular")
                                .changed()
                            {
                                changed = true;
                            }
                            ui.end_row();
                            ui.label(RichText::new("aspecto").size(10.5).color(p.muted));
                            if ui
                                .add(
                                    egui::DragValue::new(&mut shot.aspect)
                                        .speed(0.01)
                                        .range(0.4..=4.0)
                                        .max_decimals(3),
                                )
                                .on_hover_text("largura ÷ altura do quadro (2.39 é cinema scope)")
                                .changed()
                            {
                                changed = true;
                            }
                            ui.end_row();
                            ui.label(RichText::new("quadros").size(10.5).color(p.muted));
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut shot.frames)
                                            .speed(1.0)
                                            .range(1..=4800),
                                    )
                                    .on_hover_text("duração do movimento em quadros")
                                    .changed()
                                {
                                    changed = true;
                                }
                                ui.label(RichText::new("fps").size(10.0).color(p.faint));
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut shot.fps)
                                            .speed(0.5)
                                            .range(1.0..=60.0),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            });
                            ui.end_row();
                            ui.label(RichText::new("float").size(10.5).color(p.muted));
                            if ui
                                .add(
                                    egui::DragValue::new(&mut shot.float)
                                        .speed(0.1)
                                        .range(0.0..=10.0)
                                        .suffix(" cm"),
                                )
                                .on_hover_text("deriva do drone e inclinação: centímetros e centésimos de grau")
                                .changed()
                            {
                                changed = true;
                            }
                            ui.end_row();
                        });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("proporções:").size(9.5).color(p.faint));
                        for (label, aspect) in [
                            ("2.39 cinema", 2.388f32),
                            ("1.85", 1.85),
                            ("16:9", 16.0 / 9.0),
                            ("4:3", 4.0 / 3.0),
                            ("1:1", 1.0),
                            ("9:16", 9.0 / 16.0),
                        ] {
                            if kit::quiet(ui, None, label, p).clicked() {
                                shot.aspect = aspect;
                                changed = true;
                            }
                        }
                    });
                    if ui
                        .checkbox(&mut shot.ease, "ease (suaviza o movimento com smoothstep)")
                        .changed()
                    {
                        changed = true;
                    }

                    kit::hairline(ui, p);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        chrome::panel_head(ui, Some(icons::FRAME), "chaves de câmera", p);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{}", shot.camera_keys.len()))
                                    .monospace()
                                    .size(10.5)
                                    .color(p.faint),
                            );
                            if kit::quiet(ui, None, "usar camera.json…", p)
                                .on_hover_text("carregar o camera.json do kit (source/matchmove) e recriar as chaves com o movimento fiel")
                                .clicked()
                            {
                                do_cam_json = true;
                            }
                        });
                    });
                    ui.label(RichText::new("chaves de câmera · a câmera interpola da primeira à última; «at» é a posição (0..1) no movimento.").size(11.0).color(p.faint));
                    ui.add_space(3.0);
                    if shot.camera_keys.is_empty() {
                        ui.label(
                            RichText::new("sem chaves — a câmera usa a pose padrão do kit.")
                                .size(10.5)
                                .color(p.faint),
                        );
                    }
                    let mut remove_key: Option<usize> = None;
                    let nkeys = shot.camera_keys.len();
                    for (i, k) in shot.camera_keys.iter_mut().enumerate() {
                        egui::Frame::new()
                            .fill(p.bg_secondary)
                            .stroke(Stroke::new(1.0_f32, p.border))
                            .corner_radius(8.0)
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("chave {}", i + 1))
                                            .font(kit::medium(11.0))
                                            .color(p.text),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(RichText::new("at").size(9.5).color(p.faint));
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut k.at)
                                                .speed(0.01)
                                                .range(0.0..=1.0)
                                                .max_decimals(3),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.add_enabled_ui(nkeys > 1, |ui| {
                                                if kit::icon_button_sized(
                                                    ui,
                                                    icons::TRASH_2,
                                                    "remover chave",
                                                    false,
                                                    p,
                                                    22.0,
                                                    12.0,
                                                )
                                                .clicked()
                                                {
                                                    remove_key = Some(i);
                                                }
                                            });
                                        },
                                    );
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
                            shot.camera_keys.push(CameraKey {
                                at,
                                loc: last.loc,
                                look: last.look,
                            });
                        } else {
                            shot.camera_keys.push(CameraKey::default());
                        }
                        changed = true;
                    }
                    // mantém `at` crescente para a interpolação de `Project::camera_at`
                    {
                        let keys = &mut shot.camera_keys;
                        if keys.windows(2).any(|w| w[0].at > w[1].at) {
                            keys.sort_by(|a, b| {
                                a.at.partial_cmp(&b.at)
                                    .unwrap_or(std::cmp::Ordering::Equal)
                            });
                        }
                    }

                    kit::hairline(ui, p);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        chrome::panel_head(ui, Some(icons::SUN), "sol e céu", p);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if kit::quiet(ui, None, "hora azul", p)
                                .on_hover_text("sol abaixo do horizonte, luz quente e céu crepuscular")
                                .clicked()
                            {
                                apply_blue_hour(shot, look);
                                changed = true;
                            }
                            if kit::quiet(ui, None, "dia do kit", p)
                                .on_hover_text("restaura sol, céu, névoa e grau padrão do kit")
                                .clicked()
                            {
                                shot.sun = cinematica::Sun::default();
                                shot.sky = cinematica::Sky::default();
                                look.haze = Haze::default();
                                look.grade = Grade::default();
                                changed = true;
                            }
                        });
                    });
                    ui.add_space(2.0);
                    if slider_f(
                        ui,
                        "elevação do sol",
                        &mut shot.sun.elevation,
                        -10.0..=90.0,
                        1,
                        "°",
                        p,
                    ) {
                        changed = true;
                    }
                    if slider_f(
                        ui,
                        "direção da sombra",
                        &mut shot.sun.shadow_direction,
                        -180.0..=180.0,
                        1,
                        "°",
                        p,
                    ) {
                        changed = true;
                    }
                    if slider_f(
                        ui,
                        "força do sol",
                        &mut shot.sun.strength,
                        0.0..=20.0,
                        2,
                        "",
                        p,
                    ) {
                        changed = true;
                    }
                    if rgb_row(ui, "cor do sol", &mut shot.sun.color, p) {
                        changed = true;
                    }
                    ui.label(
                        RichText::new("elevação negativa é hora azul (sol abaixo do horizonte).")
                            .size(9.5)
                            .color(p.faint),
                    );
                    ui.add_space(6.0);
                    if slider_f(
                        ui,
                        "força do céu",
                        &mut shot.sky.strength,
                        0.0..=1.0,
                        3,
                        "",
                        p,
                    ) {
                        changed = true;
                    }
                    if slider_f(
                        ui,
                        "saturação do céu",
                        &mut shot.sky.saturation,
                        0.0..=1.0,
                        2,
                        "",
                        p,
                    ) {
                        changed = true;
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "sol {:.1}° · sombra {:.1}° · força {:.2} · cor {:.2}, {:.2}, {:.2} · céu {:.3} / {:.2}",
                            shot.sun.elevation,
                            shot.sun.shadow_direction,
                            shot.sun.strength,
                            shot.sun.color[0],
                            shot.sun.color[1],
                            shot.sun.color[2],
                            shot.sky.strength,
                            shot.sky.saturation
                        ))
                        .monospace()
                        .size(9.5)
                        .color(p.muted),
                    );
                    let f = effective_frame(&self.project, self.frame);
                    let (loc, look) = self.project.camera_at(f);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "no quadro {:.0}: câmera em ({:.0}, {:.0}, {:.0}) → alvo ({:.0}, {:.0}, {:.0})",
                            f, loc[0], loc[1], loc[2], look[0], look[1], look[2]
                        ))
                        .monospace()
                        .size(9.0)
                        .color(p.faint),
                    );
                    ui.add_space(4.0);
                });
        });
        if do_cam_json {
            let dir = cenas_dir(root);
            let start = if dir.is_dir() {
                dir
            } else {
                self.project_dir(root)
            };
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("câmera do kit (camera.json)", &["json"])
                .set_title("escolher camera.json (source/matchmove do kit)")
                .set_directory(&start)
                .pick_file()
            {
                self.apply_camera_json(&path);
            }
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            self.live_viewport(ui, root, p);
        });
        if changed {
            self.dirty = true;
        }
    }

    // ── aba: look (controles à esquerda, prévia 3D à direita) ──────────────

    fn tab_look(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let full = fill_rect(ui);
        let w = full.width();
        let left_w = if w >= 1000.0 {
            390.0
        } else if w >= 760.0 {
            330.0
        } else {
            (w * 0.46).max(240.0)
        };
        let gap = 12.0;
        let left = egui::Rect::from_min_size(full.min, egui::vec2(left_w, full.height()));
        let right =
            egui::Rect::from_min_max(egui::pos2(full.min.x + left_w + gap, full.min.y), full.max);
        ui.painter().rect_filled(left, 10.0, p.bg_secondary);
        ui.painter().rect_stroke(
            left,
            10.0,
            Stroke::new(1.0_f32, p.border),
            StrokeKind::Inside,
        );
        let left_inner = left.shrink(12.0);
        let mut changed = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(left_inner), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("cine-look-left")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(left_inner.width().max(120.0));
                    let look = &mut self.project.look;
                    let h = &mut look.haze;
                    ui.horizontal(|ui| {
                        chrome::panel_head(ui, Some(icons::ALIGN_JUSTIFY), "névoa volumétrica", p);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if kit::quiet(ui, Some(icons::ROTATE_CCW), "padrão", p).clicked() {
                                *h = Haze::default();
                                changed = true;
                            }
                        });
                    });
                    ui.label(RichText::new("poeira no ar entre a câmera e a cena. a prévia 3D aproxima a névoa; o render final usa os froxels completos.").size(11.0).color(p.faint));
                    ui.add_space(6.0);
                    if slider_f(ui, "densidade", &mut h.dens, 0.0..=0.008, 4, "", p) {
                        changed = true;
                    }
                    if slider_f(ui, "base (altura)", &mut h.h0, -20.0..=80.0, 1, " m", p) {
                        changed = true;
                    }
                    if slider_f(ui, "altura da névoa", &mut h.hs, 4.0..=160.0, 1, " m", p) {
                        changed = true;
                    }
                    if slider_f(ui, "início do alcance", &mut h.near, 1.0..=400.0, 1, " m", p) {
                        changed = true;
                    }
                    if slider_f(ui, "fim do alcance", &mut h.far, 20.0..=2000.0, 1, " m", p) {
                        changed = true;
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new("luz do sol na névoa (rgb)").size(10.0).color(p.muted));
                    if rgb_row(ui, "sol", &mut h.sun, p) {
                        changed = true;
                    }
                    if rgb_row(ui, "céu", &mut h.sky, p) {
                        changed = true;
                    }
                    egui::CollapsingHeader::new("ajustes avançados da névoa")
                        .id_salt("cine-haze-adv")
                        .default_open(false)
                        .show(ui, |ui| {
                            if slider_f(ui, "piso (floor)", &mut h.floor, 0.0..=1.0, 3, "", p) {
                                changed = true;
                            }
                            if slider_f(ui, "banco (lo)", &mut h.lo, 0.0..=1.0, 3, "", p) {
                                changed = true;
                            }
                            if slider_f(ui, "início y (y0)", &mut h.y0, -100.0..=200.0, 1, " m", p) {
                                changed = true;
                            }
                            if slider_f(ui, "fim y (y1)", &mut h.y1, -20.0..=400.0, 1, " m", p) {
                                changed = true;
                            }
                            if slider_f(ui, "clareira x", &mut h.x_clear, -200.0..=200.0, 1, " m", p) {
                                changed = true;
                            }
                            if slider_f(ui, "fase (g)", &mut h.g, -0.95..=0.95, 2, "", p) {
                                changed = true;
                            }
                            if slider_f(ui, "grumos (noise)", &mut h.noise, 0.0..=1.5, 2, "", p) {
                                changed = true;
                            }
                            if vec3_row(ui, "célula (m)", &mut h.cell, 0.1, "", p) {
                                changed = true;
                            }
                        });

                    kit::hairline(ui, p);
                    ui.add_space(4.0);
                    let g = &mut look.grade;
                    ui.horizontal(|ui| {
                        chrome::panel_head(ui, Some(icons::CONTRAST), "grau de filme", p);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if kit::quiet(ui, Some(icons::ROTATE_CCW), "padrão", p).clicked() {
                                *g = Grade::default();
                                changed = true;
                            }
                        });
                    });
                    ui.label(RichText::new("O tratamento final da imagem: exposição, contraste, saturação, vinheta e grão. A prévia 3D aplica estes controles ao vivo (sem glow/grão); o render final aplica os oito passos.").size(11.0).color(p.faint));
                    ui.add_space(4.0);
                    if slider_f(ui, "exposição", &mut g.exposure, 0.2..=4.0, 2, "", p) {
                        changed = true;
                    }
                    if slider_f(ui, "contraste", &mut g.contrast, 0.5..=2.5, 2, "", p) {
                        changed = true;
                    }
                    if slider_f(ui, "saturação", &mut g.sat, 0.0..=2.5, 2, "", p) {
                        changed = true;
                    }
                    if slider_f(ui, "vinheta", &mut g.vig, 0.0..=1.2, 2, "", p) {
                        changed = true;
                    }
                    egui::CollapsingHeader::new("ajustes avançados do grau")
                        .id_salt("cine-grade-adv")
                        .default_open(false)
                        .show(ui, |ui| {
                            if slider_f(ui, "pivô do contraste", &mut g.pivot, 0.05..=0.95, 2, "", p) {
                                changed = true;
                            }
                            if rgb_row(ui, "sombras (shadow)", &mut g.shadow, p) {
                                changed = true;
                            }
                            if rgb_row(ui, "altas luzes (high)", &mut g.high, p) {
                                changed = true;
                            }
                            if slider_f(ui, "queimar cantos (burn)", &mut g.burn, 0.0..=1.0, 2, "", p) {
                                changed = true;
                            }
                            if slider_f(ui, "grão", &mut g.grain, 0.0..=0.05, 4, "", p) {
                                changed = true;
                            }
                            if slider_f(ui, "brilho (glow)", &mut g.glow, 0.0..=0.6, 3, "", p) {
                                changed = true;
                            }
                            if slider_f(ui, "lift", &mut g.lift, 0.0..=0.03, 4, "", p) {
                                changed = true;
                            }
                            if slider_f(ui, "preto (black)", &mut g.black, 0.0..=0.2, 3, "", p) {
                                changed = true;
                            }
                        });
                    ui.add_space(4.0);
                    ui.label(RichText::new("No render final (aba render), névoa e grau podem ser ligados ou desligados para comparar.").size(10.5).color(p.faint));
                });
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            self.live_viewport(ui, root, p);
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
        let full = fill_rect(ui);
        let left_w = if full.width() >= 960.0 { 368.0 } else { 316.0 };
        let gap = 12.0;
        let left = egui::Rect::from_min_size(full.min, egui::vec2(left_w, full.height()));
        let right =
            egui::Rect::from_min_max(egui::pos2(full.min.x + left_w + gap, full.min.y), full.max);
        ui.painter().rect_filled(left, 10.0, p.bg_secondary);
        ui.painter().rect_stroke(
            left,
            10.0,
            Stroke::new(1.0_f32, p.border),
            StrokeKind::Inside,
        );
        let left_inner = left.shrink(12.0);
        let right = right.shrink2(egui::vec2(2.0, 0.0));
        let mut start_preview = false;
        let mut start_final = false;
        let mut pick_save = false;
        let busy = self.job.is_some();
        let frames = self.project.shot.frames.max(1) as i64;

        ui.scope_builder(egui::UiBuilder::new().max_rect(left_inner), |ui| {
            egui::ScrollArea::vertical().id_salt("cine-render-left").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(left_inner.width().max(140.0));
                chrome::panel_head(ui, Some(icons::CLAPPERBOARD), "render final (path tracer)", p);
                ui.label(RichText::new("O render cinematográfico de verdade: mapas procedurais, ray tracing, névoa em froxels e grau completo. Para editar a cidade ao vivo, use a prévia 3D da aba cena.").size(11.0).color(p.faint));
                ui.add_space(6.0);
                egui::Grid::new("cine-render-form").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label(RichText::new("largura").size(11.5).color(p.muted));
                    ui.add(egui::DragValue::new(&mut self.render_w).speed(4.0).range(64..=3840).suffix(" px"));
                    ui.end_row();
                    ui.label(RichText::new("amostras").size(11.5).color(p.muted));
                    ui.add(egui::DragValue::new(&mut self.render_spp).speed(0.5).range(1..=256).suffix(" spp"));
                    ui.end_row();
                    ui.label(RichText::new("quadro").size(11.5).color(p.muted));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.frame).speed(1.0).range(0..=frames));
                        if kit::quiet(ui, None, "meio", p).on_hover_text("o quadro do meio do movimento (0 = automático)").clicked() {
                            self.frame = 0;
                        }
                    });
                    ui.end_row();
                });
                ui.label(RichText::new(format!("0 = quadro do meio ({}); o movimento vai de 1 a {}.", self.project.default_frame().round() as i64, frames)).size(10.5).color(p.faint));
                ui.add_space(6.0);
                ui.checkbox(&mut self.opt_haze, "névoa volumétrica");
                ui.checkbox(&mut self.opt_grade, "grau de filme");
                ui.add_space(10.0);
                ui.add_enabled_ui(!busy, |ui| {
                    if kit::button(ui, Some(icons::IMAGE), "render de teste", p).clicked() {
                        start_preview = true;
                    }
                    ui.add_space(4.0);
                    if kit::primary_icon(ui, icons::SPARKLES, "renderizar final", p).clicked() {
                        start_final = true;
                    }
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "teste: {} px · {} spp. final: {} px · {} spp (mínimo 1200 px e 48 spp). path tracer em CPU — use a prévia 3D ao vivo para editar.",
                        self.render_w,
                        self.render_spp,
                        self.render_w.max(1200),
                        self.render_spp.max(48)
                    ))
                    .size(10.5)
                    .color(p.faint),
                );
                ui.add_space(8.0);
                if let Some(job) = &self.job {
                    progress_bar(ui, self.progress, p);
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{:.0}%", self.progress * 100.0)).monospace().size(10.5).color(p.text));
                        ui.label(RichText::new(format!("{} · {}", job.label, self.progress_label)).size(10.5).color(p.muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{:.1} s", job.started.elapsed().as_secs_f32())).monospace().size(10.0).color(p.faint));
                        });
                    });
                    ui.label(RichText::new("roda em segundo plano; você pode trocar de aba enquanto isso.").size(10.5).color(p.faint));
                } else if !self.render_info.is_empty() {
                    ui.label(RichText::new(&self.render_info).size(10.5).color(p.muted));
                } else {
                    ui.label(RichText::new("nenhum render ainda.").size(10.5).color(p.faint));
                }
                if let Some(e) = &self.render_error {
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(kit::icon(icons::TRIANGLE_ALERT, 12.0).color(p.error));
                        ui.label(RichText::new(e).size(10.5).color(p.error));
                    });
                }
                ui.add_space(8.0);
                ui.add_enabled_ui(self.still.is_some() && !busy, |ui| {
                    if kit::button(ui, Some(icons::SAVE), "salvar PNG 16-bit…", p).clicked() {
                        pick_save = true;
                    }
                });
                ui.label(RichText::new(format!("padrão: Dev/cenas/saidas/{}_render.png", self.slug())).monospace().size(10.0).color(p.faint));
                if let Some(last) = &self.last_png {
                    ui.label(RichText::new(format!("último salvo: {}", rel_to(root, last))).monospace().size(10.0).color(p.faint));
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
                            ui.label(RichText::new(if busy { "renderizando…" } else { "nenhum render de teste ainda" }).font(kit::serif(22.0)).color(p.text));
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(if busy {
                                    "o path tracer roda em segundo plano; a imagem aparece aqui quando fica pronta."
                                } else {
                                    "escolha a largura e as amostras à esquerda e clique em «render de teste». a imagem aparece aqui ao terminar."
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
                        ui.label(RichText::new("nenhum render de teste ainda — faça um render de teste ou o final na aba render.").size(10.5).color(p.faint));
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

/// Botão largo de ação secundária (usado em «adicionar peça»): 36 px de altura, ícone de acento.
fn wide_button(ui: &mut egui::Ui, glyph: &str, label: &str, p: Palette) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        glyph,
        0.0,
        egui::TextFormat {
            font_id: kit::icon_font(15.0),
            color: p.accent_strong,
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    job.append(
        label,
        8.0,
        egui::TextFormat {
            font_id: kit::medium(13.0),
            color: p.text,
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    let r = ui.add(
        egui::Button::new(job)
            .frame(true)
            .corner_radius(8.0)
            .min_size(egui::vec2(ui.available_width(), 36.0)),
    );
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// Texto truncado por largura aproximada (caracteres por px), sem quebrar linha.
fn fit_text(s: &str, width: f32, char_w: f32) -> String {
    let max = ((width / char_w).floor() as usize).max(1);
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

/// Linha de atalho do inspetor: tecla/ação à esquerda, descrição à direita.
fn shortcut_row(ui: &mut egui::Ui, key: &str, desc: &str, p: Palette) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [104.0, 22.0],
            egui::Label::new(RichText::new(key).font(kit::medium(11.0)).color(p.muted)),
        );
        ui.label(RichText::new(desc).size(11.0).color(p.faint));
    });
}

/// Campo vetorial empilhado do inspetor (rótulo acima, X/Y/Z com 28 px de altura).
fn axis_row(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut [f32; 3],
    speed: f64,
    suffix: &'static str,
    p: Palette,
) -> bool {
    let mut changed = false;
    ui.label(RichText::new(label).size(11.0).color(p.muted));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let total = ui.available_width().max(90.0);
        let w = ((total - 8.0) / 3.0).max(28.0);
        for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
            let mut dv = egui::DragValue::new(&mut v[k])
                .speed(speed)
                .prefix(format!("{axis} "))
                .max_decimals(2);
            if !suffix.is_empty() {
                dv = dv.suffix(suffix);
            }
            if ui.add_sized([w, 28.0], dv).changed() {
                changed = true;
            }
        }
    });
    changed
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
            [132.0, 20.0],
            egui::Label::new(RichText::new(label).size(11.5).color(p.muted)),
        );
        let avail = (ui.available_width() - 6.0).clamp(110.0, 320.0);
        let mut s = egui::Slider::new(v, range).fixed_decimals(decimals);
        if !suffix.is_empty() {
            s = s.suffix(suffix);
        }
        if ui.add_sized([avail, 20.0], s).changed() {
            changed = true;
        }
    });
    changed
}

fn rgb_row(ui: &mut egui::Ui, label: &str, c: &mut [f32; 3], p: Palette) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized(
            [132.0, 22.0],
            egui::Label::new(RichText::new(label).size(11.5).color(p.muted)),
        );
        if ui.color_edit_button_rgb(c).changed() {
            changed = true;
        }
        let sw = Color32::from_rgb(f2u8(c[0] / 1.5), f2u8(c[1] / 1.5), f2u8(c[2] / 1.5));
        let (r, _) = ui.allocate_exact_size(egui::vec2(22.0, 10.0), Sense::hover());
        ui.painter().rect_filled(r, 2.0, sw);
        ui.label(
            RichText::new(format!("{:.2}, {:.2}, {:.2}", c[0], c[1], c[2]))
                .monospace()
                .size(10.0)
                .color(p.muted),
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
            [66.0, 20.0],
            egui::Label::new(RichText::new(label).size(11.0).color(p.muted)),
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
    ui.label(RichText::new(label).size(11.5).color(p.muted));
    ui.add(egui::DragValue::new(v).speed(0.15).range(range));
}

fn field_i64(ui: &mut egui::Ui, label: &str, v: &mut i64, p: Palette) {
    ui.label(RichText::new(label).size(11.5).color(p.muted));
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
    ui.label(RichText::new(label).size(11.5).color(p.muted));
    let mut dv = egui::DragValue::new(v)
        .speed(speed)
        .range(range)
        .max_decimals(2);
    if !suffix.is_empty() {
        dv = dv.suffix(suffix);
    }
    ui.add(dv);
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
    fn camera_json_do_kit_troca_chaves_e_lente() {
        let cam_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("cinematica/exemplos/kit/camera.json");
        assert!(cam_path.is_file(), "{}", cam_path.display());
        let mut s = CineState::default();
        assert!(s.apply_camera_json(&cam_path));
        assert_eq!(
            s.project.shot.camera_keys.len(),
            s.project.shot.frames as usize
        );
        assert!((s.project.shot.lens - 31.880_937).abs() < 1e-3);
        assert!(s.dirty);
        assert!(s.status.contains("câmera do kit aplicada"));
        let keys = &s.project.shot.camera_keys;
        let k0 = &keys[0];
        let km = &keys[keys.len() / 2];
        assert!(k0.loc.iter().chain(k0.look.iter()).all(|v| v.is_finite()));
        assert!(
            (k0.loc[1] - km.loc[1]).abs() > 1.0,
            "o movimento do camera.json deveria deslocar a câmera: {:?} vs {:?}",
            k0.loc,
            km.loc
        );
        // determinístico
        let first = s.project.shot.camera_keys[0].loc;
        assert!(s.apply_camera_json(&cam_path));
        assert!((s.project.shot.camera_keys[0].loc[1] - first[1]).abs() < 1e-6);
        // inválido não destrói as chaves/lente atuais
        let d = tempfile::tempdir().unwrap();
        let bad = d.path().join("camera.json");
        std::fs::write(&bad, "{ não é json").unwrap();
        let n = s.project.shot.camera_keys.len();
        let lens = s.project.shot.lens;
        assert!(!s.apply_camera_json(&bad));
        assert_eq!(s.project.shot.camera_keys.len(), n);
        assert_eq!(s.project.shot.lens, lens);
        assert!(s.status.contains("não consegui abrir camera.json"));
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

    #[test]
    fn inspetor_valida_e_aplica_params_sem_quebrar() {
        let mut s = CineState::default();
        s.add_module("kit_roof", 3, r#"{"kind":"tank_wood"}"#)
            .unwrap();
        let idx = s.project.scene.objects.len() - 1;
        s.select_entry(Some(idx));
        assert_eq!(s.selected, Some(idx));
        assert_eq!(s.params_edit_for, None);
        s.params_edit = r#"{"kind":"vent_stack","x":1}"#.into();
        s.apply_params_edit(idx);
        assert_eq!(s.project.scene.objects[idx].params["kind"], "vent_stack");
        assert_eq!(s.project.scene.objects[idx].params["x"], 1);
        assert!(s.params_error.is_none());
        assert!(s.dirty && s.build_dirty);
        // inválido: os params atuais ficam intactos e o erro aparece no inspetor
        s.params_edit = "{ isto não é json".into();
        s.apply_params_edit(idx);
        assert_eq!(s.project.scene.objects[idx].params["kind"], "vent_stack");
        assert!(s
            .params_error
            .as_deref()
            .unwrap_or("")
            .contains("JSON inválido"));
        // não-objeto também é rejeitado
        s.params_edit = "[1, 2, 3]".into();
        s.apply_params_edit(idx);
        assert!(s.params_error.as_deref().unwrap_or("").contains("objeto"));
        assert_eq!(s.project.scene.objects[idx].params["kind"], "vent_stack");
        // vazio vira Null (padrão do gerador)
        s.params_edit = "   ".into();
        s.apply_params_edit(idx);
        assert!(s.project.scene.objects[idx].params.is_null());
        assert!(s.params_error.is_none());
        // parse direto
        assert!(parse_inspector_params("null").unwrap().is_null());
        assert!(parse_inspector_params(r#"{"a":1}"#).unwrap().is_object());
        // índice fora do intervalo não entra em pânico
        s.apply_params_edit(999);
    }

    #[test]
    fn viewport_pick_at_mapeia_pixels_do_quadro_para_entradas() {
        let proj = starter_project();
        let mut v = ViewState::new(&proj);
        v.ids_w = 2;
        v.ids_h = 2;
        v.ids = vec![0, u32::MAX, 1, u32::MAX];
        v.bounds = vec![None, None];
        v.frame_cam = Some(ViewCamera {
            loc: [0.0, -5.0, 0.0],
            look: [0.0; 3],
            lens: 32.0,
            aspect: 1.0,
        });
        let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 100.0));
        assert_eq!(v.pick_at(egui::pos2(25.0, 25.0), area), Some(0));
        assert_eq!(v.pick_at(egui::pos2(25.0, 75.0), area), Some(1));
        assert_eq!(v.pick_at(egui::pos2(75.0, 25.0), area), None);
        assert_eq!(v.pick_at(egui::pos2(150.0, 25.0), area), None);
        // sem quadro/câmera não há pick
        v.frame_cam = None;
        assert_eq!(v.pick_at(egui::pos2(25.0, 25.0), area), None);
    }

    #[test]
    fn camera_livre_orbita_e_enquadra_pela_caixa() {
        let mut s = CineState::default();
        let cam0 = OrbitCam::from_shot(&s.project, s.project.default_frame());
        let vc = cam0.view_camera(32.0, 1.5);
        assert_eq!(vc.look, cam0.target);
        let d = (vc.loc[0] - cam0.target[0]).powi(2)
            + (vc.loc[1] - cam0.target[1]).powi(2)
            + (vc.loc[2] - cam0.target[2]).powi(2);
        assert!((d.sqrt() - cam0.dist).abs() < 1e-2, "{d}");
        s.view.bounds = vec![Some(([-10.0, -10.0, 0.0], [10.0, 10.0, 20.0]))];
        s.select_entry(Some(0));
        s.focus_entry(0);
        assert_eq!(s.view.cam_mode, CamMode::Free);
        assert!(s.view.orbit.target[0].abs() < 1e-3);
        assert!((s.view.orbit.target[2] - 10.0).abs() < 1e-3);
        assert!(s.view.orbit.dist > 10.0);
        s.frame_scene(None);
        assert!(s.view.orbit.dist > 10.0);
        // sem bounds não quebra e volta ao enquadramento do shot
        s.view.bounds.clear();
        s.frame_scene(Some(0));
        assert_eq!(s.view.cam_mode, CamMode::Free);
    }

    #[test]
    fn transporte_do_shot_toca_avanca_e_respeita_loop() {
        let mut s = CineState::default();
        s.project.shot.frames = 10;
        s.project.shot.fps = 10.0;
        s.frame = 1;
        s.view.cam_mode = CamMode::Free;
        s.start_play();
        assert!(s.playing);
        assert_eq!(s.view.cam_mode, CamMode::Shot);
        assert_eq!(s.frame, 1);
        s.advance_playback_dt(0.5); // +5 quadros a 10 fps
        assert_eq!(s.frame, 6);
        // com loop, passa do fim e volta ao começo
        s.advance_playback_dt(0.5); // 11 → 1 + 1 = 2
        assert_eq!(s.frame, 2);
        assert!(s.playing);
        // sem loop, para no último quadro
        s.play_loop = false;
        s.play_pos = 9.5;
        s.advance_playback_dt(0.2); // 11.5 → 10
        assert_eq!(s.frame, 10);
        assert!(!s.playing);
        assert!(s.play_last.is_none());
        // tocar de novo a partir do fim recomeça do quadro 1
        s.start_play();
        assert!(s.playing);
        assert_eq!(s.frame, 1);
        s.pause_play();
        assert!(!s.playing);
        // pausado não avança
        s.advance_playback_dt(1.0);
        assert_eq!(s.frame, 1);
    }

    #[test]
    fn previa_injeta_o_quadro_no_trafego_sem_sujar_o_projeto() {
        let mut s = CineState::default();
        s.add_module("traffic", 7, r#"{"quantidade":4,"estacionados":false}"#)
            .unwrap();
        let idx = s.project.scene.objects.len() - 1;
        let p0 = project_for_frame(&s.project, 42.0);
        assert_eq!(p0.scene.objects[idx].params["frame"], 42);
        assert!(
            s.project.scene.objects[idx].params.get("frame").is_none(),
            "o projeto salvo não recebe o frame da prévia"
        );
        let p1 = project_for_frame(&s.project, 43.0);
        assert_eq!(p1.scene.objects[idx].params["frame"], 43);
        assert_ne!(view_struct_sig(&p0), view_struct_sig(&p1));
        assert_eq!(
            view_struct_sig(&p0),
            view_struct_sig(&project_for_frame(&s.project, 42.0))
        );
    }

    #[test]
    fn dialogo_adicionar_peca_e_abas_com_previa_desenham_sem_janela() {
        let d = tempfile::tempdir().unwrap();
        let p = Palette::new(&Default::default());
        for tab in [CineTab::Cena, CineTab::Camera, CineTab::Look] {
            for kind in 0..5usize {
                let ctx = egui::Context::default();
                let mut s = CineState {
                    init: true,
                    tab,
                    selected: Some(0),
                    show_add: tab == CineTab::Cena,
                    add_kind: kind,
                    ..Default::default()
                };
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
    }

    #[test]
    fn previa_3d_ao_vivo_gera_quadro_e_reage_a_camera_sem_janela() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let p = Palette::new(&Default::default());
        let ctx = egui::Context::default();
        let mut s = CineState {
            init: true,
            tab: CineTab::Cena,
            ..Default::default()
        };
        let pump = |s: &mut CineState, cond: &dyn Fn(&CineState) -> bool| -> bool {
            for _ in 0..200 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280.0, 800.0),
                    )),
                    ..Default::default()
                };
                let _ = crate::testutil::run_ui(&ctx, input, |ui| {
                    let _ = s.ui(ui, root, p);
                });
                if cond(s) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            cond(s)
        };
        assert!(
            pump(&mut s, &|s| s.view.tex.is_some() && !s.view.in_flight),
            "a prévia 3D não gerou quadro: erro={:?} info={}",
            s.view.error,
            s.view.info
        );
        assert_eq!(s.view.ids.len(), s.view.ids_w * s.view.ids_h);
        assert!(
            s.view.ids.contains(&0),
            "o quarteirão deveria aparecer no quadro da prévia"
        );
        assert!(s.view.bounds.first().is_some_and(|b| b.is_some()));
        assert!(s.view.info.contains("tri"), "info: {}", s.view.info);
        // orbitar muda a câmera e re-renderiza no worker (sem reconstruir a cena)
        let old_ids = s.view.ids.clone();
        let gen0 = s.view.generation;
        s.view.orbit.yaw += 0.9;
        assert!(
            pump(&mut s, &|s| {
                s.view.generation > gen0 && !s.view.in_flight && s.view.ids != old_ids
            }),
            "a prévia não reagiu à câmera: gen {} info {}",
            s.view.generation,
            s.view.info
        );
        assert!(s.view.error.is_none(), "{:?}", s.view.error);
        // mudar a cena (adicionar peça) refaz a cena no worker e mantém a prévia
        s.add_module(
            "street",
            3,
            r#"{"ground":true,"plaza":false,"furnish":false}"#,
        )
        .unwrap();
        let gen1 = s.view.generation;
        assert!(
            pump(&mut s, &|s| {
                s.view.generation > gen1 && !s.view.in_flight && s.view.tex.is_some()
            }),
            "a prévia não reagiu à cena nova: gen {} info {}",
            s.view.generation,
            s.view.info
        );
        assert!(s.view.bounds.get(1).is_some_and(|b| b.is_some()));
    }

    #[test]
    fn previa_3d_interage_com_ponteiro_seleciona_move_e_move_a_vista() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let p = Palette::new(&Default::default());
        let ctx = egui::Context::default();
        let mut s = CineState {
            init: true,
            tab: CineTab::Cena,
            ..Default::default()
        };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
        let pass = |s: &mut CineState, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = crate::testutil::run_ui(&ctx, input, |ui| {
                let _ = s.ui(ui, root, p);
            });
        };
        for _ in 0..200 {
            pass(&mut s, Vec::new());
            if s.view.ids_w > 0 && !s.view.in_flight && s.view.tex.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(s.view.ids.contains(&0));
        let area = s.view.last_img_area.expect("viewport desenhado");
        let fit = fit_rect(area, s.view.ids_w as f32 / s.view.ids_h.max(1) as f32);
        // um pixel do quarteirão perto do centro do quadro
        let (px, py) = {
            let (iw, ih) = (s.view.ids_w, s.view.ids_h);
            let mut found = None;
            'out: for yy in (ih / 4..ih * 3 / 4).step_by(3) {
                for xx in (iw / 4..iw * 3 / 4).step_by(3) {
                    if s.view.ids[yy * iw + xx] == 0 {
                        found = Some((xx, yy));
                        break 'out;
                    }
                }
            }
            found.expect("o quarteirão deveria estar no centro do quadro")
        };
        let pos = egui::pos2(
            fit.left() + (px as f32 + 0.5) / s.view.ids_w as f32 * fit.width(),
            fit.top() + (py as f32 + 0.5) / s.view.ids_h as f32 * fit.height(),
        );
        let modifiers = egui::Modifiers::default();
        // clique seleciona o quarteirão
        pass(&mut s, vec![egui::Event::PointerMoved(pos)]);
        pass(
            &mut s,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers,
            }],
        );
        pass(
            &mut s,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers,
            }],
        );
        assert_eq!(
            s.selected,
            Some(0),
            "clique no viewport deveria selecionar a peça (status: {})",
            s.status
        );
        // arrastar move a peça no plano do chão
        let before = s.project.scene.objects[0].location;
        let pos2 = pos + egui::vec2(30.0, 10.0);
        pass(&mut s, vec![egui::Event::PointerMoved(pos)]);
        pass(
            &mut s,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers,
            }],
        );
        pass(&mut s, vec![egui::Event::PointerMoved(pos2)]);
        pass(
            &mut s,
            vec![egui::Event::PointerButton {
                pos: pos2,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers,
            }],
        );
        let after = s.project.scene.objects[0].location;
        assert!(
            (after[0] - before[0]).abs() + (after[1] - before[1]).abs() > 0.01,
            "arrastar deveria mover a peça: {before:?} -> {after:?}"
        );
        assert!(s.dirty);
        // botão direito arrasta a vista (pan)
        let tgt = s.view.orbit.target;
        let p0 = area.center();
        let p1 = p0 + egui::vec2(40.0, 0.0);
        pass(&mut s, vec![egui::Event::PointerMoved(p0)]);
        pass(
            &mut s,
            vec![egui::Event::PointerButton {
                pos: p0,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers,
            }],
        );
        pass(&mut s, vec![egui::Event::PointerMoved(p1)]);
        pass(
            &mut s,
            vec![egui::Event::PointerButton {
                pos: p1,
                button: egui::PointerButton::Secondary,
                pressed: false,
                modifiers,
            }],
        );
        assert!(
            (s.view.orbit.target[0] - tgt[0]).abs() + (s.view.orbit.target[1] - tgt[1]).abs() > 0.1,
            "pan deveria mover o alvo: {tgt:?} -> {:?}",
            s.view.orbit.target
        );
        // roda do mouse aproxima/afasta
        let dist = s.view.orbit.dist;
        pass(&mut s, vec![egui::Event::PointerMoved(p0)]);
        pass(&mut s, vec![egui::Event::PointerMoved(p0)]);
        pass(
            &mut s,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 120.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers,
            }],
        );
        assert!(
            s.view.orbit.dist < dist,
            "a roda deveria aproximar: {dist} -> {}",
            s.view.orbit.dist
        );
    }
}
