//! Dev studio: four explicit modes with the grammar of their references.
//!
//! - **jogo** — Godot: `2d | 3d | script | luz`, play/pause/stop, scene
//!   tree, viewport, inspector and the bottom panel (saída, depuração,
//!   animação). The game project (`Dev/jogo.json`) is the source of truth.
//! - **código** — Zed: file tree, tabs, breadcrumbs, line numbers, real syntax
//!   colour, modification gutter, command palette and find. A node's script
//!   opens here; saving reloads the scene.
//! - **placa** — KiCad: `esquema | placa | biblioteca`, tool rail, layer panel
//!   with colours, DRC and ratsnest. The EDA engine is the existing one.
//! - **motor** — cidade cinemática: o crate `cinematica` (`.tcena` em
//!   `Dev/cenas/`, look, texturas procedurais, render em CPU e exportação de
//!   `.tmodel`/`.obj`), desenhado em `cine.rs`.
//!
//! The EDA model lives in `techne_core::eda`; the game scene in `game.rs`; the
//! text engine (buffers, tree, tokenizer) in `text.rs`.

mod board_drc;
mod board_lib;
mod board_spice;
mod cine;
mod code_lsp;
mod code_parse;
mod code_search;
mod code_terminal;
mod game;
mod text;

use crate::app::App;
use crate::studios::{header, Studio};
use crate::theme::Palette;
use eframe::egui::{self, Color32};
use game::{GameScene, NodeKind, NodeMotion, PlayInput, Runner};
use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use board_lib::library_match;
#[allow(unused_imports)]
use board_lib::{LIB_FOOTPRINTS, LIB_SYMBOLS};
use techne_core::dev::{solve, Circuit, Part, Solution};
use techne_core::eda::{
    from_kicad_pcb, Comp, DrcError, DrcReport, DrcRules, Label, Layer, Pcb, Schematic, Symbol,
    Track, Via, Wire,
};
use techne_core::spice::AnalysisResult;
use techne_core::native::{Kind as NativeKind, Package};
use text::{Buffer, Lang};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Jogo,
    Codigo,
    Placa,
    Motor,
}

impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Mode::Jogo => "jogo",
            Mode::Codigo => "codigo",
            Mode::Placa => "placa",
            Mode::Motor => "motor",
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Mode::Jogo => "jogo",
            Mode::Codigo => "código",
            Mode::Placa => "placa",
            Mode::Motor => "motor",
        }
    }

    #[allow(dead_code)]
    pub fn icon(self) -> &'static str {
        match self {
            Mode::Jogo => crate::icons::PUZZLE,
            Mode::Codigo => crate::icons::CODE,
            Mode::Placa => crate::icons::COMPONENT,
            Mode::Motor => crate::icons::LANDMARK,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Mode::Jogo => 0,
            Mode::Codigo => 1,
            Mode::Placa => 2,
            Mode::Motor => 3,
        }
    }

    pub fn from_index(i: usize) -> Mode {
        match i {
            1 => Mode::Codigo,
            2 => Mode::Placa,
            3 => Mode::Motor,
            _ => Mode::Jogo,
        }
    }

    #[allow(dead_code)]
    pub fn from_key(s: &str) -> Option<Mode> {
        match s.trim().to_ascii_lowercase().replace('ó', "o").as_str() {
            "jogo" | "game" | "godot" => Some(Mode::Jogo),
            "codigo" | "code" | "zed" | "código" => Some(Mode::Codigo),
            "placa" | "board" | "kicad" | "pcb" => Some(Mode::Placa),
            "motor" | "engine" | "cinematica" | "cine" | "cidade" => Some(Mode::Motor),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum GameView {
    #[default]
    TwoD,
    ThreeD,
    Script,
    Assets,
}

impl GameView {
    pub fn index(self) -> usize {
        match self {
            GameView::TwoD => 0,
            GameView::ThreeD => 1,
            GameView::Script => 2,
            GameView::Assets => 3,
        }
    }

    pub fn from_index(i: usize) -> GameView {
        match i {
            1 => GameView::ThreeD,
            2 => GameView::Script,
            3 => GameView::Assets,
            _ => GameView::TwoD,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PlacaView {
    Esquema,
    #[default]
    Placa,
    Biblioteca,
    Sim,
}

impl PlacaView {
    pub fn index(self) -> usize {
        match self {
            PlacaView::Esquema => 0,
            PlacaView::Biblioteca => 2,
            _ => 1,
        }
    }

    pub fn from_index(i: usize) -> PlacaView {
        match i {
            0 => PlacaView::Esquema,
            2 => PlacaView::Biblioteca,
            _ => PlacaView::Placa,
        }
    }

    #[allow(dead_code)]
    pub fn from_key(s: &str) -> Option<PlacaView> {
        match s.trim().to_ascii_lowercase().replace('ó', "o").as_str() {
            "esquema" | "schematic" | "sch" => Some(PlacaView::Esquema),
            "placa" | "board" | "pcb" => Some(PlacaView::Placa),
            "biblioteca" | "library" | "lib" => Some(PlacaView::Biblioteca),
            "sim" | "simulacao" | "spice" => Some(PlacaView::Sim),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BottomTab {
    #[default]
    Saida,
    Depuracao,
    Animacao,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SchTool {
    Select,
    Place(Symbol),
    Wire,
    Rotate,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PcbTool {
    Select,
    Route,
    Via,
    Delete,
}

/// A door that can leave with unsaved buffers: the answer decides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ExitAsk {
    Home,
    Notes,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AskChoice {
    Save,
    Discard,
    Cancel,
}

/// Bytes first, rename last: a save that dies halfway leaves the old file.
fn write_atomic_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "arquivo".into());
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.tmp-{}-{n}", std::process::id()));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    write_atomic_bytes(path, text.as_bytes())
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
struct Cfg {
    #[serde(default)]
    folder: String,
    #[serde(default)]
    command: String,
    #[serde(default)]
    schematic: String,
    #[serde(default)]
    pcb: String,
    #[serde(default)]
    mode: String,
}

/// The dev studio's own engine viewport: a worker owns the simulation and the
/// renderer, the UI only uploads the last frame as a texture.
pub struct Motor {
    pub tx: Option<mpsc::Sender<MotorCmd>>,
    pub rx: Option<Receiver<MotorMsg>>,
    pub tex: Option<egui::TextureHandle>,
    pub scene: usize,
    pub playing: bool,
    pub status: String,
    pub model: Option<PathBuf>,
    pub size: (usize, usize),
}

pub enum MotorCmd {
    Scene(usize),
    Play(bool),
    #[allow(dead_code)]
    Shot,
    Export(PathBuf),
}

pub enum MotorMsg {
    Frame(usize, usize, Vec<u8>),
    Status(String),
}

impl Default for Motor {
    fn default() -> Self {
        Motor {
            tx: None,
            rx: None,
            tex: None,
            scene: 0,
            playing: true,
            status: String::new(),
            model: None,
            size: (480, 270),
        }
    }
}

pub struct Dev {
    pub mode: Mode,
    pub game_view: GameView,
    pub placa_view: PlacaView,
    pub bottom: BottomTab,
    pub motor: Motor,
    /// O modo **motor**: a cidade cinemática (`cinematica`), em `cine.rs`.
    pub cine: cine::CineState,
    pub light: crate::studios::light::LightTool,
    pub folder: Option<PathBuf>,
    folder_from_env: bool,
    files: Vec<String>,
    listed_root: bool,
    pub buffers: Vec<Buffer>,
    active: usize,
    pub output: String,
    running: Option<Receiver<String>>,
    child: Option<Arc<Mutex<Option<std::process::Child>>>>,
    paused: bool,
    pub command: String,
    pub schematic: Schematic,
    pub pcb: Pcb,
    pub sch_tool: SchTool,
    pub sel_comp: Option<usize>,
    pub wire_start: Option<(f32, f32)>,
    pub sch_zoom: f32,
    pub pcb_tool: PcbTool,
    pub sel_fp: Option<usize>,
    pub sel_track: Option<usize>,
    pub sel_pad: Option<(usize, usize)>,
    pub route_start: Option<(f32, f32)>,
    pub route_net: String,
    pub pcb_layer: Layer,
    pub drc: Vec<DrcError>,
    pub show_ratsnest: bool,
    pub show_refs: bool,
    pub show_grid: bool,
    pub show_top: bool,
    pub show_bottom: bool,
    pub label_text: String,
    pub pcb_rel: Option<String>,
    pub status: Option<String>,
    pub new_file: String,
    pub circuit: Circuit,
    pub solution: Option<Solution>,
    pub circuit_error: Option<String>,
    /// Analysis fields and last non-DC result shown in the simulation panel.
    pub sim_setup: board_spice::SimSetup,
    pub sim_lines: Vec<String>,
    /// Configurable DRC rules, the last report grouped by rule and the
    /// project's own library entries.
    pub drc_rules: DrcRules,
    pub drc_report: DrcReport,
    pub user_library: board_lib::UserLibrary,
    pub scene: GameScene,
    pub sel_node: Option<u64>,
    pub expanded: BTreeSet<String>,
    pub palette_open: bool,
    pub palette_query: String,
    pub palette_sel: usize,
    pub find_open: bool,
    pub find_query: String,
    pub find_at: usize,
    find_jump: Option<(usize, usize)>,
    editor_id: Option<egui::Id>,
    /// Code mode: global search panel, integrated terminal and optional LSP.
    code_search: code_search::SearchPanel,
    terminal: code_terminal::Terminal,
    lsp: code_lsp::LspPanel,
    /// Lines (0-based fold heads) collapsed in the active editor.
    folded: BTreeSet<usize>,
    pub anim_time: f32,
    pub anim_playing: bool,
    drag_comp: Option<(usize, egui::Pos2, f32, f32)>,
    drag_fp: Option<(usize, egui::Pos2, f32, f32)>,
    drag_pad: Option<(usize, usize, egui::Pos2, f32, f32)>,
    drag_track: Option<(usize, egui::Pos2, (f32, f32), (f32, f32))>,
    drag_node: Option<(u64, egui::Pos2, f32, f32)>,
    pcb_zoom: f32,
    /// Scene snapshots before add/delete/move/rename, newest last.
    scene_undo: Vec<GameScene>,
    scene_redo: Vec<GameScene>,
    /// Board snapshots before moving a track/pad/footprint or routing.
    pcb_undo: Vec<Pcb>,
    pcb_redo: Vec<Pcb>,
    /// What the scene and board stacks tell the unified history.
    pub(crate) scene_history: crate::studios::history::Feed,
    pub(crate) pcb_history: crate::studios::history::Feed,
    /// One frame had an explicit snapshot: don't add a second at the end.
    scene_pushed: bool,
    /// The embedded runner that the play button drives.
    pub play: Runner,
    /// The line debugger of the game scripts (depuração tab).
    pub game_debug: game::debug::Debugger,
    library_query: String,
    /// A door of the dev studio waiting for the unsaved-changes answer.
    exit_ask: Option<ExitAsk>,
}

impl Default for Dev {
    fn default() -> Self {
        let mut circuit = Circuit {
            nodes: 3,
            parts: Vec::new(),
        };
        circuit.parts.push(Part::Fonte {
            a: 1,
            b: 0,
            volts: 5.0,
        });
        circuit.parts.push(Part::Resistor {
            a: 1,
            b: 2,
            ohms: 1000.0,
        });
        circuit.parts.push(Part::Resistor {
            a: 2,
            b: 0,
            ohms: 1000.0,
        });
        let schematic = Schematic::add_demo();
        let mut pcb = Pcb::new("placa", 100.0, 80.0);
        pcb.update_from_schematic(&schematic);
        let drc_rules = DrcRules::default();
        let drc = pcb.drc_with(&drc_rules);
        let drc_report = DrcReport::from_violations(drc.clone());
        let scene = GameScene::demo();
        let sel_node = scene
            .nodes
            .iter()
            .find(|n| n.name == "player")
            .map(|n| n.id);
        Dev {
            mode: Mode::Jogo,
            game_view: GameView::TwoD,
            placa_view: PlacaView::Placa,
            bottom: BottomTab::Saida,
            motor: Motor::default(),
            cine: cine::CineState::default(),
            light: crate::studios::light::LightTool::default(),
            folder: None,
            folder_from_env: false,
            files: Vec::new(),
            listed_root: false,
            buffers: Vec::new(),
            active: 0,
            output: String::new(),
            running: None,
            child: None,
            paused: false,
            command: "cargo run".into(),
            schematic,
            pcb,
            sch_tool: SchTool::Select,
            sel_comp: None,
            wire_start: None,
            sch_zoom: 1.0,
            pcb_tool: PcbTool::Select,
            sel_fp: None,
            sel_track: None,
            sel_pad: None,
            route_start: None,
            route_net: String::new(),
            pcb_layer: Layer::Top,
            drc,
            show_ratsnest: true,
            show_refs: true,
            show_grid: true,
            show_top: true,
            show_bottom: true,
            label_text: String::new(),
            pcb_rel: None,
            status: None,
            new_file: String::new(),
            circuit,
            solution: None,
            circuit_error: None,
            sim_setup: board_spice::SimSetup::default(),
            sim_lines: Vec::new(),
            drc_rules,
            drc_report,
            user_library: board_lib::UserLibrary::default(),
            scene,
            sel_node,
            expanded: BTreeSet::new(),
            palette_open: false,
            palette_query: String::new(),
            palette_sel: 0,
            find_open: false,
            find_query: String::new(),
            find_at: 0,
            find_jump: None,
            editor_id: None,
            code_search: code_search::SearchPanel::new(),
            terminal: code_terminal::Terminal::new(),
            lsp: code_lsp::LspPanel::default(),
            folded: BTreeSet::new(),
            anim_time: 0.0,
            anim_playing: false,
            drag_comp: None,
            drag_fp: None,
            drag_pad: None,
            drag_track: None,
            drag_node: None,
            pcb_zoom: 1.0,
            scene_undo: Vec::new(),
            scene_redo: Vec::new(),
            pcb_undo: Vec::new(),
            pcb_redo: Vec::new(),
            scene_history: crate::studios::history::Feed::fresh(),
            pcb_history: crate::studios::history::Feed::fresh(),
            scene_pushed: false,
            play: Runner::default(),
            game_debug: game::debug::Debugger::default(),
            library_query: String::new(),
            exit_ask: None,
        }
    }
}

fn cfg_path(root: &Path) -> PathBuf {
    root.join(".obsidian/techne/dev.json")
}

/// The six symbols always visible on the schematic bar (Hick: one row, six
/// choices). Everything else lives behind the `⋯` "mais símbolos…" glyph menu,
/// which lists the whole catalog; picking one arms placement just like a chip.
const SCH_QUICK_SYMBOLS: &[(Symbol, &str)] = &[
    (Symbol::Resistor, "R"),
    (Symbol::Capacitor, "C"),
    (Symbol::Inductor, "L"),
    (Symbol::Diode, "D"),
    (Symbol::Ground, "GND"),
    (Symbol::Source, "V"),
];

const SCH_MORE_SYMBOLS: &[(Symbol, &str)] = &[
    (Symbol::Led, "LED"),
    (Symbol::Transistor, "NPN"),
    (Symbol::Pnp, "PNP"),
    (Symbol::Crystal, "Y"),
    (Symbol::Connector, "J"),
    (Symbol::Ic, "IC"),
];

impl Dev {
    pub fn refresh(&mut self, root: &Path) {
        let cfg: Cfg = std::fs::read_to_string(cfg_path(root))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut folder = if cfg.folder.is_empty() {
            None
        } else {
            Some(PathBuf::from(&cfg.folder))
        };
        self.folder_from_env = false;
        if let Ok(env) = std::env::var("TECHNE_DEV_FOLDER") {
            let p = PathBuf::from(env);
            if p.is_dir() {
                folder = Some(p);
                self.folder_from_env = true;
            }
        }
        self.folder = folder.filter(|f| f.is_dir());
        if self.folder.is_some() {
            self.list_files();
        }
        if !cfg.command.is_empty() {
            self.command = cfg.command;
        }
        if let Ok(text) = std::fs::read_to_string(root.join(if cfg.schematic.is_empty() {
            "Dev/esquema.json"
        } else {
            &cfg.schematic
        })) {
            if let Ok(s) = serde_json::from_str::<Schematic>(&text) {
                self.schematic = s;
            }
        }
        if let Ok(text) = std::fs::read_to_string(root.join(if cfg.pcb.is_empty() {
            "Dev/placa.json"
        } else {
            &cfg.pcb
        })) {
            if let Ok(p) = serde_json::from_str::<Pcb>(&text) {
                self.pcb = p;
                self.pcb_rel = Some(if cfg.pcb.is_empty() {
                    "Dev/placa.json".into()
                } else {
                    cfg.pcb.clone()
                });
            }
        } else if self.pcb.footprints.is_empty() {
            self.pcb.update_from_schematic(&self.schematic);
        }
        if let Ok(text) = std::fs::read_to_string(root.join("Dev/circuito.json")) {
            if let Ok(c) = serde_json::from_str::<Circuit>(&text) {
                self.circuit = c;
            }
        }
        self.user_library = board_lib::UserLibrary::load(root);
        self.drc_rules = board_drc::load(root);
        if let Ok(text) = std::fs::read_to_string(root.join("Dev/jogo.json")) {
            if let Ok(s) = serde_json::from_str::<GameScene>(&text) {
                if !s.nodes.is_empty() {
                    self.scene = s;
                }
            }
        }
        self.scene.normalize();
        self.sel_node = self.scene.selected_or_first(self.sel_node);
        self.drc = self.pcb.drc_with(&self.drc_rules);
        self.drc_report = DrcReport::from_violations(self.drc.clone());
        if self.solution.is_none() {
            self.solution = solve(&self.circuit).ok();
        }
        self.mode = std::env::var("TECHNE_DEV_MODE")
            .ok()
            .and_then(|s| Mode::from_key(&s))
            .or_else(|| Mode::from_key(&cfg.mode))
            .unwrap_or(Mode::Jogo);
        if let Ok(t) = std::env::var("TECHNE_DEV_TAB") {
            self.apply_legacy_tab(&t);
        }
        if let Ok(open) = std::env::var("TECHNE_DEV_OPEN") {
            self.open_file(root, &open);
        } else if self.mode == Mode::Codigo {
            if let Some(rel) = self.selected_script() {
                self.open_file(root, &rel);
            }
        }
        // A screenshot driver can start the play already running; the input
        // itself comes from `TECHNE_DEV_PLAY` in `advance_play`.
        if std::env::var("TECHNE_DEV_PLAY").is_ok() && game::player_id(&self.scene).is_some() {
            self.play = Runner::start(&self.scene);
        }
    }

    /// The old `TECHNE_DEV_TAB` names still open the right workspace.
    fn apply_legacy_tab(&mut self, t: &str) {
        let t = t.trim().to_ascii_lowercase();
        match t.as_str() {
            "placa" | "board" | "pcb" => {
                self.mode = Mode::Placa;
                self.placa_view = PlacaView::Placa;
            }
            "esquema" | "schematic" | "sch" => {
                self.mode = Mode::Placa;
                self.placa_view = PlacaView::Esquema;
            }
            "biblioteca" | "library" | "lib" => {
                self.mode = Mode::Placa;
                self.placa_view = PlacaView::Biblioteca;
            }
            "sim" | "simulacao" => {
                self.mode = Mode::Placa;
                self.placa_view = PlacaView::Sim;
            }
            "projeto" | "code" | "codigo" => self.mode = Mode::Codigo,
            "script" => {
                self.mode = Mode::Codigo;
            }
            "motor" | "engine" => {
                self.mode = Mode::Jogo;
                self.game_view = GameView::ThreeD;
            }
            "luz" | "light" | "assetlib" | "assets" => {
                self.mode = Mode::Jogo;
                self.game_view = GameView::Assets;
            }
            "jogo" | "game" | "2d" => {
                self.mode = Mode::Jogo;
                self.game_view = GameView::TwoD;
            }
            _ => {}
        }
    }

    pub fn save(&mut self, root: &Path) {
        let cfg = Cfg {
            folder: if self.folder_from_env {
                String::new()
            } else {
                self.folder
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            },
            command: self.command.clone(),
            schematic: "Dev/esquema.json".into(),
            pcb: self
                .pcb_rel
                .clone()
                .unwrap_or_else(|| "Dev/placa.json".into()),
            mode: self.mode.key().into(),
        };
        if let Some(dir) = cfg_path(root).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = write_atomic(
            &cfg_path(root),
            &serde_json::to_string_pretty(&cfg).unwrap_or_default(),
        );
        let _ = std::fs::create_dir_all(root.join("Dev"));
        let _ = write_atomic(
            &root.join("Dev/esquema.json"),
            &serde_json::to_string_pretty(&self.schematic).unwrap_or_default(),
        );
        let _ = write_atomic(
            &root.join("Dev/circuito.json"),
            &serde_json::to_string_pretty(&self.circuit).unwrap_or_default(),
        );
        let _ = self.user_library.save(root);
        let _ = board_drc::save(root, &self.drc_rules);
        self.save_scene(root);
        if let Some(rel) = &self.pcb_rel {
            let _ = self.pcb.save(root, rel);
        } else {
            let rel = "Dev/placa.json";
            if self.pcb.save(root, rel).is_ok() {
                self.pcb_rel = Some(rel.into());
            }
        }
        self.save_buffers(root);
    }

    fn save_scene(&mut self, root: &Path) {
        let _ = std::fs::create_dir_all(root.join("Dev"));
        let _ = write_atomic(
            &root.join("Dev/jogo.json"),
            &serde_json::to_string_pretty(&self.scene).unwrap_or_default(),
        );
    }

    /// Writes every open buffer that differs from its file; returns how many
    /// went to disk. `Dev::save` calls it, so leaving the studio never loses
    /// an edit (bug b5) even when the dialog is not in the way.
    fn save_buffers(&mut self, root: &Path) -> usize {
        let base = self.base(root).to_path_buf();
        let mut saved = 0;
        for i in 0..self.buffers.len() {
            if !self.buffers[i].dirty() {
                continue;
            }
            let path = base.join(&self.buffers[i].rel);
            let ok = write_atomic(&path, &self.buffers[i].text).is_ok();
            if ok {
                self.buffers[i].mark_saved();
                saved += 1;
            }
        }
        saved
    }

    fn reload_scene(&mut self, root: &Path) {
        if let Ok(text) = std::fs::read_to_string(root.join("Dev/jogo.json")) {
            if let Ok(s) = serde_json::from_str::<GameScene>(&text) {
                if !s.nodes.is_empty() {
                    self.scene = s;
                    self.scene.normalize();
                    self.sel_node = self.scene.selected_or_first(self.sel_node);
                }
            }
        }
    }

    // ── desfazer ────────────────────────────────────────────────────────

    /// How many snapshots each stack keeps.
    const HISTORY: usize = 64;

    fn remember_scene(&mut self) {
        if self.scene_undo.last() == Some(&self.scene) {
            return;
        }
        if self.scene_undo.len() >= Self::HISTORY {
            self.scene_undo.remove(0);
        }
        self.scene_undo.push(self.scene.clone());
        self.scene_redo.clear();
        self.scene_history.push("editar cena");
        self.scene_pushed = true;
    }

    fn scene_changed(&mut self, before: &GameScene) -> bool {
        if &self.scene == before {
            return false;
        }
        if !self.scene_pushed {
            if self.scene_undo.len() >= Self::HISTORY {
                self.scene_undo.remove(0);
            }
            self.scene_undo.push(before.clone());
            self.scene_redo.clear();
            self.scene_history.push("editar cena");
        }
        true
    }

    pub(crate) fn undo_scene(&mut self, root: &Path) -> bool {
        let Some(prev) = self.scene_undo.pop() else {
            self.status = Some("nada para desfazer na cena.".into());
            return false;
        };
        self.scene_redo.push(self.scene.clone());
        self.scene = prev;
        self.scene.normalize();
        self.sel_node = self.scene.selected_or_first(self.sel_node);
        self.save_scene(root);
        self.play.stop();
        self.scene_history.note_undo();
        self.status = Some("cena restaurada.".into());
        true
    }

    pub(crate) fn redo_scene(&mut self, root: &Path) -> bool {
        let Some(next) = self.scene_redo.pop() else {
            self.status = Some("nada para refazer na cena.".into());
            return false;
        };
        self.scene_undo.push(self.scene.clone());
        self.scene = next;
        self.scene.normalize();
        self.sel_node = self.scene.selected_or_first(self.sel_node);
        self.save_scene(root);
        self.play.stop();
        self.scene_history.note_redo();
        self.status = Some("cena refeita.".into());
        true
    }

    fn remember_pcb(&mut self) {
        if self.pcb_undo.last() == Some(&self.pcb) {
            return;
        }
        if self.pcb_undo.len() >= Self::HISTORY {
            self.pcb_undo.remove(0);
        }
        self.pcb_undo.push(self.pcb.clone());
        self.pcb_redo.clear();
        self.pcb_history.push("editar placa");
    }

    fn save_pcb(&mut self, root: &Path) {
        if let Some(rel) = &self.pcb_rel {
            let _ = self.pcb.save(root, rel);
        } else {
            let rel = "Dev/placa.json";
            if self.pcb.save(root, rel).is_ok() {
                self.pcb_rel = Some(rel.into());
            }
        }
    }

    pub(crate) fn undo_pcb(&mut self, root: &Path) -> bool {
        let Some(prev) = self.pcb_undo.pop() else {
            self.status = Some("nada para desfazer na placa.".into());
            return false;
        };
        self.pcb_redo.push(self.pcb.clone());
        self.pcb = prev;
        self.recompute_drc();
        self.save_pcb(root);
        self.pcb_history.note_undo();
        self.status = Some("placa restaurada.".into());
        true
    }

    pub(crate) fn redo_pcb(&mut self, root: &Path) -> bool {
        let Some(next) = self.pcb_redo.pop() else {
            self.status = Some("nada para refazer na placa.".into());
            return false;
        };
        self.pcb_undo.push(self.pcb.clone());
        self.pcb = next;
        self.recompute_drc();
        self.save_pcb(root);
        self.pcb_history.note_redo();
        self.status = Some("placa refeita.".into());
        true
    }

    /// Empties the scene, board and code stacks and tells the unified history.
    pub(crate) fn clear_undo(&mut self) {
        self.scene_undo.clear();
        self.scene_redo.clear();
        self.scene_history.clear();
        self.pcb_undo.clear();
        self.pcb_redo.clear();
        self.pcb_history.clear();
        self.scene_pushed = false;
        for b in &mut self.buffers {
            b.clear_history();
        }
    }

    /// Undoes / redoes one code buffer by its vault-relative path (the key of
    /// the unified history entry).
    pub(crate) fn undo_buffer(&mut self, key: &str) -> bool {
        match self.buffers.iter_mut().find(|b| b.rel == key) {
            Some(b) => b.undo(),
            None => false,
        }
    }

    pub(crate) fn redo_buffer(&mut self, key: &str) -> bool {
        match self.buffers.iter_mut().find(|b| b.rel == key) {
            Some(b) => b.redo(),
            None => false,
        }
    }

    // ── saída com alterações não salvas ─────────────────────────────────

    fn unsaved_buffers(&self) -> usize {
        self.buffers.iter().filter(|b| b.dirty()).count()
    }

    fn discard_buffers(&mut self) {
        for b in &mut self.buffers {
            b.discard_changes();
        }
    }

    /// The `salvar / descartar / cancelar` door. Returns the answer and keeps
    /// `exit_ask` set; the caller performs the leave.
    fn exit_dialog(&mut self, ctx: &egui::Context, p: Palette) -> Option<AskChoice> {
        let ask = self.exit_ask?;
        let n = self.unsaved_buffers();
        let mut answer = None;
        let mut close = false;
        let names: Vec<String> = self
            .buffers
            .iter()
            .filter(|b| b.dirty())
            .map(|b| b.rel.clone())
            .take(5)
            .collect();
        egui::Window::new("alterações não salvas")
            .id(egui::Id::unique("dev-exit-ask"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([440.0, 190.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .stroke(egui::Stroke::new(1.0_f32, p.border_strong))
                    .corner_radius(10.0)
                    .inner_margin(14.0),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(crate::kit::icon(crate::icons::TRIANGLE_ALERT, 16.0).color(p.accent_strong));
                    ui.label(
                        egui::RichText::new(match ask {
                            ExitAsk::Home => "sair para techne",
                            ExitAsk::Notes => "voltar às notas",
                            ExitAsk::Close => "fechar a techne",
                        })
                        .font(crate::kit::medium(14.0))
                        .color(p.text),
                    );
                });
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{n} arquivo{} com alterações não salvas:",
                        if n == 1 { "" } else { "s" }
                    ))
                    .size(11.5)
                    .color(p.text),
                );
                for name in &names {
                    ui.label(egui::RichText::new(format!("· {name}")).monospace().size(10.5).color(p.muted));
                }
                if n > names.len() {
                    ui.label(
                        egui::RichText::new(format!("… e mais {}.", n - names.len()))
                            .size(10.5)
                            .color(p.faint),
                    );
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if crate::kit::primary(ui, "salvar", p).clicked() {
                        answer = Some(AskChoice::Save);
                    }
                    if crate::kit::quiet(ui, Some(crate::icons::TRASH_2), "descartar", p).clicked() {
                        answer = Some(AskChoice::Discard);
                    }
                    if crate::kit::quiet(ui, None, "cancelar", p).clicked() {
                        answer = Some(AskChoice::Cancel);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new("↵ salvar · esc cancelar")
                                .size(10.0)
                                .color(p.faint),
                        );
                        if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        if close {
                            answer = Some(AskChoice::Cancel);
                        } else if answer.is_none()
                            && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter))
                            && !ui.ctx().egui_wants_keyboard_input()
                        {
                            answer = Some(AskChoice::Save);
                        }
                    });
                });
            });
        answer
    }

    // ── biblioteca ──────────────────────────────────────────────────────

    fn free_schematic_spot(&self) -> (f32, f32) {
        for row in 0..7 {
            for col in 0..8 {
                let x = 12.0 + col as f32 * 13.0;
                let y = 10.0 + row as f32 * 9.0;
                let free = self
                    .schematic
                    .comps
                    .iter()
                    .all(|c| ((c.x - x).powi(2) + (c.y - y).powi(2)).sqrt() > 9.0);
                if free {
                    return (x, y);
                }
            }
        }
        (60.0, 40.0)
    }

    #[allow(dead_code)]
    fn insert_library_symbol(&mut self, root: &Path, symbol: Symbol) -> usize {
        let value = board_lib::symbol_views(&self.user_library)
            .into_iter()
            .find(|v| v.symbol == symbol)
            .map(|v| v.value);
        self.insert_library_symbol_value(root, symbol, value)
    }

    fn insert_library_symbol_value(
        &mut self,
        root: &Path,
        symbol: Symbol,
        value: Option<String>,
    ) -> usize {
        let (x, y) = self.free_schematic_spot();
        let i = self.schematic.add(symbol, x, y);
        if let Some(v) = value {
            if !v.is_empty() {
                self.schematic.comps[i].value = v;
            }
        }
        self.sel_comp = Some(i);
        let _ = write_atomic(
            &root.join("Dev/esquema.json"),
            &serde_json::to_string_pretty(&self.schematic).unwrap_or_default(),
        );
        let n = self.schematic.comps.len();
        self.status = Some(format!(
            "{} inserido no esquema · {n} componentes.",
            self.schematic.comps[i].reference
        ));
        i
    }

    fn next_reference(&self, prefix: &str) -> String {
        for n in 1..1000 {
            let candidate = format!("{prefix}{n}");
            if !self.pcb.footprints.iter().any(|f| f.reference == candidate) {
                return candidate;
            }
        }
        format!("{prefix}1")
    }

    fn free_board_spot(&self) -> (f32, f32) {
        let mut y = 8.0;
        while y < self.pcb.height - 5.0 {
            let mut x = 8.0;
            while x < self.pcb.width - 5.0 {
                let free = self
                    .pcb
                    .footprints
                    .iter()
                    .all(|f| ((f.x - x).powi(2) + (f.y - y).powi(2)).sqrt() > 10.0);
                if free {
                    return (snap(x, 1.25), snap(y, 1.25));
                }
                x += 5.0;
            }
            y += 5.0;
        }
        (snap(self.pcb.width / 2.0, 1.25), snap(self.pcb.height / 2.0, 1.25))
    }

    fn insert_library_footprint(&mut self, root: &Path, name: &str) -> Option<usize> {
        let view = board_lib::find_footprint(&self.user_library, name)?;
        let reference = self.next_reference(&view.prefix);
        let (x, y) = self.free_board_spot();
        self.remember_pcb();
        let fp = board_lib::make_footprint(&view, &reference, x, y);
        let pads = fp.pads.len();
        self.pcb.footprints.push(fp);
        self.sel_fp = Some(self.pcb.footprints.len() - 1);
        self.sel_pad = None;
        self.sel_track = None;
        self.recompute_drc();
        self.save_pcb(root);
        self.status = Some(format!(
            "{reference} ({}) inserida na placa · {pads} pads.",
            view.name
        ));
        Some(self.pcb.footprints.len() - 1)
    }

    fn base<'a>(&'a self, root: &'a Path) -> &'a Path {
        self.folder.as_deref().unwrap_or(root)
    }

    fn list_files(&mut self) {
        self.files.clear();
        let Some(folder) = &self.folder else { return };
        let mut out = Vec::new();
        walk(folder, folder, 0, &mut out);
        out.sort_by_key(|p| p.to_lowercase());
        self.files = out;
        self.listed_root = true;
    }

    fn ensure_files(&mut self, root: &Path) {
        if self.listed_root {
            return;
        }
        self.files.clear();
        if self.folder.is_some() {
            self.list_files();
        } else {
            let mut out = Vec::new();
            walk(root, root, 0, &mut out);
            out.sort_by_key(|p| p.to_lowercase());
            self.files = out;
            self.listed_root = true;
        }
    }

    #[allow(dead_code)]
    fn active_buffer(&self) -> Option<&Buffer> {
        self.buffers.get(self.active)
    }

    fn open_file(&mut self, root: &Path, rel: &str) {
        if let Some(i) = self.buffers.iter().position(|b| b.rel == rel) {
            self.active = i;
            return;
        }
        let path = self.base(root).join(rel);
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                self.buffers.push(Buffer::new(rel, text));
                self.active = self.buffers.len() - 1;
                if !self.files.iter().any(|f| f == rel) {
                    self.files.push(rel.to_string());
                    self.files.sort_by_key(|p| p.to_lowercase());
                }
                self.status = Some(format!("{rel} aberto."));
            }
            Err(e) => self.status = Some(format!("não consegui abrir {rel}: {e}")),
        }
    }

    fn save_active(&mut self, root: &Path) -> bool {
        let active = self.active;
        let Some(rel) = self.buffers.get(active).map(|b| b.rel.clone()) else {
            return false;
        };
        let path = self.base(root).join(&rel);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let written = {
            let Some(buf) = self.buffers.get_mut(active) else {
                return false;
            };
            match write_atomic(&path, &buf.text) {
                Ok(()) => {
                    buf.mark_saved();
                    true
                }
                Err(e) => {
                    self.status = Some(format!("não consegui salvar: {e}"));
                    false
                }
            }
        };
        if written {
            if rel.starts_with("Dev/jogo/") {
                self.save_scene(root);
                self.reload_scene(root);
                self.status = Some(format!("{rel} salvo · cena recarregada."));
            } else {
                self.status = Some(format!("{rel} salvo."));
            }
        }
        written
    }

    fn close_active(&mut self) {
        if self.buffers.is_empty() {
            return;
        }
        self.buffers.remove(self.active);
        if self.active >= self.buffers.len() {
            self.active = self.buffers.len().saturating_sub(1);
        }
        self.find_jump = None;
    }

    fn new_file(&mut self, root: &Path) {
        let name = self.new_file.trim().to_string();
        if name.is_empty() || name.contains("..") {
            return;
        }
        let path = self.base(root).join(&name);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if !path.exists() {
            if let Err(e) = write_atomic(&path, "") {
                self.status = Some(format!("{e}"));
                return;
            }
        }
        self.list_files();
        self.open_file(root, &name);
        self.new_file.clear();
    }

    fn selected_script(&self) -> Option<String> {
        let id = self.scene.selected_or_first(self.sel_node)?;
        self.scene.node(id).and_then(|n| n.script.clone())
    }

    fn open_node_script(&mut self, root: &Path, id: u64) {
        let Some(node) = self.scene.node(id).cloned() else {
            return;
        };
        let Some(rel) = node.script.clone() else {
            self.new_node_script(root, id);
            return;
        };
        let path = self.base(root).join(&rel);
        if !path.is_file() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let stub = script_stub(&node.name, node.kind);
            if let Err(e) = write_atomic(&path, &stub) {
                self.status = Some(format!("não consegui criar {rel}: {e}"));
                return;
            }
        }
        self.open_file(root, &rel);
        self.mode = Mode::Codigo;
        self.status = Some(format!("script de {} aberto.", node.name));
    }

    fn new_node_script(&mut self, root: &Path, id: u64) {
        let Some(node) = self.scene.node(id).cloned() else {
            return;
        };
        let stem = slug(&node.name);
        let rel = format!("Dev/jogo/scripts/{stem}.gd");
        let path = self.base(root).join(&rel);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if !path.exists() {
            if let Err(e) = write_atomic(&path, &script_stub(&node.name, node.kind)) {
                self.status = Some(format!("não consegui criar {rel}: {e}"));
                return;
            }
        }
        if let Some(n) = self.scene.node_mut(id) {
            n.script = Some(rel.clone());
        }
        self.save_scene(root);
        self.open_file(root, &rel);
        self.mode = Mode::Codigo;
        self.status = Some(format!("{rel} criado e aberto."));
    }

    fn pick_node_script(&mut self, root: &Path, id: u64) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("script", &["gd", "rs", "js"])
            .pick_file()
        else {
            return;
        };
        let base = self.base(root).to_path_buf();
        let rel = path
            .strip_prefix(&base)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| path.to_string_lossy().into_owned());
        if let Some(n) = self.scene.node_mut(id) {
            n.script = Some(rel.clone());
        }
        self.save_scene(root);
        self.status = Some(format!("script: {rel}"));
    }

    fn run(&mut self) {
        let Some(folder) = self.folder.clone() else {
            self.status = Some("abra uma pasta de projeto primeiro.".into());
            return;
        };
        self.run_in(folder);
    }

    fn run_in(&mut self, dir: PathBuf) {
        let cmd = self.command.clone();
        if cmd.trim().is_empty() {
            return;
        }
        self.stop();
        let (tx, rx) = mpsc::channel();
        self.output.push_str(&format!("\n$ {cmd}\n"));
        let shared: Arc<Mutex<Option<std::process::Child>>> = Arc::new(Mutex::new(None));
        let child_slot = shared.clone();
        let thread_cmd = cmd.clone();
        std::thread::spawn(move || {
            let mut c = if cfg!(windows) {
                std::process::Command::new("cmd")
            } else {
                std::process::Command::new("sh")
            };
            if cfg!(windows) {
                c.args(["/C", &thread_cmd]);
            } else {
                c.args(["-c", &thread_cmd]);
            }
            c.current_dir(dir)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            match c.spawn() {
                Ok(mut child) => {
                    use std::io::Read as _;
                    let out = child.stdout.take();
                    let err = child.stderr.take();
                    if let Ok(mut slot) = child_slot.lock() {
                        *slot = Some(child);
                    }
                    let err_reader = err.map(|mut err| {
                        let tx = tx.clone();
                        std::thread::spawn(move || {
                            let mut buf = [0u8; 4096];
                            while let Ok(n) = err.read(&mut buf) {
                                if n == 0 {
                                    break;
                                }
                                let _ = tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
                            }
                        })
                    });
                    if let Some(mut out) = out {
                        let tx = tx.clone();
                        let mut buf = [0u8; 4096];
                        while let Ok(n) = out.read(&mut buf) {
                            if n == 0 {
                                break;
                            }
                            let _ = tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
                        }
                    }
                    if let Some(handle) = err_reader {
                        let _ = handle.join();
                    }
                    let code = child_slot
                        .lock()
                        .ok()
                        .and_then(|mut slot| slot.as_mut().and_then(|c| c.wait().ok()))
                        .and_then(|s| s.code());
                    let _ = tx.send(format!(
                        "\n— fim ({}) —\n",
                        code.map(|c| c.to_string()).unwrap_or_else(|| "?".into())
                    ));
                }
                Err(e) => {
                    let _ = tx.send(format!("não consegui executar: {e}\n"));
                }
            }
        });
        self.child = Some(shared);
        self.paused = false;
        self.running = Some(rx);
        self.status = Some(format!("rodando · {cmd}"));
        self.bottom = BottomTab::Saida;
    }

    fn run_game(&mut self, root: &Path) {
        if self.folder.is_some() {
            self.run();
        } else {
            self.run_in(root.to_path_buf());
        }
    }

    fn stop(&mut self) {
        if self.play.active {
            self.play_stop();
        }
        if let Some(shared) = &self.child {
            if let Ok(mut slot) = shared.lock() {
                if let Some(child) = slot.as_mut() {
                    let _ = child.kill();
                }
            }
        }
        self.child = None;
        self.paused = false;
        self.status = Some("parado.".into());
    }

    fn toggle_pause(&mut self) {
        if self.play.active {
            self.play.paused = !self.play.paused;
            self.status = Some(if self.play.paused {
                "play pausado.".into()
            } else {
                "play seguindo.".into()
            });
            self.bottom = BottomTab::Saida;
            return;
        }
        let Some(shared) = &self.child else {
            self.anim_playing = !self.anim_playing;
            return;
        };
        let Ok(mut slot) = shared.lock() else { return };
        let Some(child) = slot.as_mut() else { return };
        let pid = child.id();
        let signal = if self.paused { "-CONT" } else { "-STOP" };
        #[cfg(unix)]
        {
            let _ = std::process::Command::new("kill")
                .args([signal, &pid.to_string()])
                .status();
        }
        #[cfg(not(unix))]
        {
            let _ = signal;
        }
        self.paused = !self.paused;
        self.status = Some(if self.paused {
            "pausado.".into()
        } else {
            "seguindo.".into()
        });
    }

    // ── play: o runner embutido ────────────────────────────────────────

    fn log_play(&mut self, text: &str) {
        if self.output.len() > 16_000 {
            self.output.drain(..6_000);
        }
        self.output.push_str(&format!("\n{text}\n"));
    }

    fn play_start(&mut self, _root: &Path) {
        if game::player_id(&self.scene).is_none() {
            self.status = Some("a cena não tem player para o play.".into());
            return;
        }
        self.play = Runner::start(&self.scene);
        self.bottom = BottomTab::Saida;
        self.status = Some("play · física 2d · setas/A-D, espaço pula.".into());
        let state = self.play.state();
        self.log_play(&format!("$ play 2d\n{state}"));
    }

    fn play_stop(&mut self) {
        let was = self.play.active;
        let state = self.play.state();
        self.play.stop();
        self.status = Some("play parado · player resetado.".into());
        if was {
            self.log_play(&format!("{state}\n— play parado · reset —"));
        }
    }

    /// Steps the runner once per frame with the keyboard (or the screenshot
    /// driver, `TECHNE_DEV_PLAY=direita|esquerda|pulo`).
    fn advance_play(&mut self, ctx: &egui::Context, _root: &Path) {
        if !self.play.active || self.play.paused {
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        let mut input = PlayInput::default();
        if !typing {
            ctx.input(|i| {
                input.left = i.key_down(egui::Key::ArrowLeft) || i.key_down(egui::Key::A);
                input.right = i.key_down(egui::Key::ArrowRight) || i.key_down(egui::Key::D);
                input.jump = i.key_down(egui::Key::Space)
                    || i.key_down(egui::Key::ArrowUp)
                    || i.key_down(egui::Key::W);
            });
        }
        if let Ok(auto) = std::env::var("TECHNE_DEV_PLAY") {
            match auto.to_lowercase().as_str() {
                "direita" | "right" => input.right = true,
                "esquerda" | "left" => input.left = true,
                "pulo" | "jump" => input.jump = true,
                _ => {}
            }
        }
        let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.05);
        let ev = self.play.step(&self.scene, dt, input);
        if ev.jumped {
            self.log_play(&format!("pulo · t {:.2}s", self.play.time));
        }
        if ev.landed {
            self.log_play(&format!("pousou · t {:.2}s", self.play.time));
        }
        for name in &ev.entered {
            self.log_play(&format!("área · {name} · t {:.2}s", self.play.time));
        }
        for name in &ev.exited {
            self.log_play(&format!("saiu de {name} · t {:.2}s", self.play.time));
        }
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    fn poll_run(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.running else { return };
        let mut done = false;
        loop {
            match rx.try_recv() {
                Ok(s) => self.output.push_str(&s),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    done = true;
                    break;
                }
            }
        }
        if done {
            self.running = None;
            self.child = None;
        } else {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }

    fn update_pcb(&mut self) {
        self.pcb.update_from_schematic(&self.schematic);
        self.status = Some(format!(
            "placa atualizada: {} pegadas, {} pads.",
            self.pcb.footprints.len(),
            self.pcb.pad_worlds().len()
        ));
    }

    fn recompute_drc(&mut self) {
        self.drc_report = board_drc::run(&self.pcb, &self.drc_rules);
        self.drc = self.drc_report.violations.clone();
    }

    fn drc(&mut self) {
        self.recompute_drc();
        let (errors, warnings) = drc_summary(&self.drc);
        self.status = Some(format!("DRC: {errors} erros, {warnings} avisos."));
    }

    fn export_board(&mut self, root: &Path, kind: &str) {
        let stem = self
            .pcb_rel
            .clone()
            .unwrap_or_else(|| "Dev/placa.json".into());
        let stem = stem.trim_end_matches(".json");
        let (path, text) = match kind {
            "kicad" => (format!("{stem}.kicad_pcb"), self.pcb.to_kicad_pcb()),
            "svg" => (format!("{stem}.svg"), self.pcb.to_svg()),
            "gbr-top" => (format!("{stem}-F_Cu.gbr"), self.pcb.to_gerber(Layer::Top)),
            _ => (
                format!("{stem}-B_Cu.gbr"),
                self.pcb.to_gerber(Layer::Bottom),
            ),
        };
        let abs = root.join(&path);
        if let Some(d) = abs.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        match write_atomic(&abs, &text) {
            Ok(()) => self.status = Some(format!("exportado: {path}")),
            Err(e) => self.status = Some(format!("não consegui exportar: {e}")),
        }
    }

    // ── jogo ────────────────────────────────────────────────────────────

    fn jogo(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        self.scene_pushed = false;
        // ⌘Z/⌘⇧Z restore whole scene snapshots (add, delete, move, rename).
        // While a text field owns the keyboard, the field keeps its own undo.
        if !ui.ctx().egui_wants_keyboard_input() {
            let mut undo = false;
            let mut redo = false;
            ui.input_mut(|i| {
                let cmd_shift = egui::Modifiers { command: true, shift: true, ..Default::default() };
                let ctrl_shift = egui::Modifiers { ctrl: true, shift: true, ..Default::default() };
                let cmd = egui::Modifiers::COMMAND;
                let ctrl = egui::Modifiers { ctrl: true, ..Default::default() };
                redo = i.consume_key(cmd_shift, egui::Key::Z)
                    || i.consume_key(ctrl_shift, egui::Key::Z);
                undo = !redo
                    && (i.consume_key(cmd, egui::Key::Z) || i.consume_key(ctrl, egui::Key::Z));
            });
            if redo {
                self.redo_scene(root);
            } else if undo {
                self.undo_scene(root);
            }
        }
        self.advance_play(ui.ctx(), root);
        let before_scene = self.scene.clone();

        let mut run = false;
        let mut stop = false;
        let mut pause = false;
        let mut export = false;
        let mut key_run = false;
        let mut key_stop = false;
        let mut key_pause = false;
        if !ui.ctx().egui_wants_keyboard_input() {
            ui.input_mut(|i| {
                key_run = i.consume_key(egui::Modifiers::NONE, egui::Key::F5);
                key_pause = i.consume_key(egui::Modifiers::NONE, egui::Key::F6);
                key_stop = i.consume_key(egui::Modifiers::NONE, egui::Key::F8);
            });
        }
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            let items = [("", "2d"), ("", "3d"), ("", "script"), ("", "luz")];
            if let Some(i) = crate::kit::tabs(ui, &items, self.game_view.index(), p) {
                self.game_view = GameView::from_index(i);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                if crate::kit::icon_button(ui, crate::icons::PLAY, "play (f5)", false, p).clicked() {
                    run = true;
                }
                let paused = (self.play.active && self.play.paused)
                    || (!self.play.active && self.paused);
                let pause_icon = if paused {
                    crate::icons::PLAY
                } else {
                    crate::icons::PAUSE
                };
                if crate::kit::icon_button(ui, pause_icon, "pausar / seguir (f6)", false, p).clicked()
                {
                    pause = true;
                }
                ui.separator();
                if crate::kit::icon_button(ui, crate::icons::CIRCLE_STOP, "parar (f8)", false, p)
                    .clicked()
                {
                    stop = true;
                }
                if crate::kit::quiet(ui, Some(crate::icons::DOWNLOAD), "exportar", p).clicked() {
                    export = true;
                }
                let name = self.scene.name.clone();
                ui.label(
                    egui::RichText::new(format!("cena · {name}"))
                        .monospace()
                        .size(9.5)
                        .color(p.faint),
                );
            });
        });
        crate::kit::hairline(ui, p);

        let full = fill_rect(ui);
        let bottom_h = 168.0;
        let body = egui::Rect::from_min_max(
            full.min,
            egui::pos2(full.max.x, (full.max.y - bottom_h).max(full.min.y + 180.0)),
        );
        let tree_w = 240.0;
        let side_w = 268.0;
        let tree = egui::Rect::from_min_max(body.min, egui::pos2(body.min.x + tree_w, body.max.y));
        let side = egui::Rect::from_min_max(egui::pos2(body.max.x - side_w, body.min.y), body.max);
        let center = egui::Rect::from_min_max(
            egui::pos2(tree.max.x + 1.0, body.min.y),
            egui::pos2(side.min.x - 1.0, body.max.y),
        );
        let bottom = egui::Rect::from_min_max(egui::pos2(full.min.x, body.max.y + 1.0), full.max);
        ui.painter().vline(
            tree.max.x,
            body.y_range(),
            egui::Stroke::new(1.0_f32, p.border),
        );
        ui.painter().vline(
            side.min.x,
            body.y_range(),
            egui::Stroke::new(1.0_f32, p.border),
        );
        ui.painter().hline(
            full.x_range(),
            body.max.y,
            egui::Stroke::new(1.0_f32, p.border),
        );

        ui.scope_builder(
            egui::UiBuilder::new().max_rect(tree.shrink2(egui::vec2(6.0, 5.0))),
            |ui| {
                self.game_tree(ui, root, p);
            },
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(center.shrink2(egui::vec2(0.0, 0.0))),
            |ui| match self.game_view {
                GameView::TwoD => self.game_view2d(ui, root, p),
                GameView::ThreeD => self.motor_ui(ui, root, p),
                GameView::Script => self.game_scripts(ui, root, p),
                GameView::Assets => self.assets(ui, root, p),
            },
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(side.shrink2(egui::vec2(8.0, 5.0))),
            |ui| {
                self.game_inspector(ui, root, p);
            },
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(bottom.shrink2(egui::vec2(8.0, 4.0))),
            |ui| {
                self.game_bottom(ui, root, p);
            },
        );

        self.scene_changed(&before_scene);
        if export {
            let dir = game::export_dir_for(self.base(root), &self.scene.name);
            let live = if self.play.active { Some(&self.play) } else { None };
            match game::export_game(&self.scene, live, self.base(root), &dir) {
                Ok(manifest) => {
                    let rel = dir
                        .strip_prefix(self.base(root))
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| dir.to_string_lossy().into_owned());
                    let line = format!(
                        "exportado: {rel} · {} nós · {} sólidos · {} áreas · {} scripts",
                        manifest.nodes,
                        manifest.solids,
                        manifest.triggers,
                        manifest
                            .scripts
                            .iter()
                            .filter(|s| s.file.is_some())
                            .count()
                    );
                    self.status = Some(line.clone());
                    self.log_play(&format!("$ exportar\n{line}"));
                }
                Err(e) => self.status = Some(format!("não consegui exportar: {e}")),
            }
        }
        if run || key_run {
            self.play_start(root);
        }
        if stop || key_stop {
            self.stop();
        }
        if pause || key_pause {
            self.toggle_pause();
        }
    }

    fn game_tree(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let arm_id = egui::Id::unique("dev-game-tree-delete-arm");
        let mut armed: Option<u64> = ui.data(|d| d.get_temp(arm_id)).unwrap_or(None);
        let mut add_kind: Option<NodeKind> = None;
        let mut duplicate = false;
        ui.horizontal(|ui| {
            crate::studios::chrome::panel_head(ui, Some(crate::icons::LIST_TREE), "cena", p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::kit::icon_button_sized(
                    ui,
                    crate::icons::COPY_PLUS,
                    "duplicar nó",
                    false,
                    p,
                    28.0,
                    12.0,
                )
                .clicked()
                {
                    duplicate = true;
                }
                glyph_menu(ui, crate::icons::PLUS, "criar nó", p, |ui| {
                    for k in NodeKind::ALL {
                        if crate::kit::menu_item(ui, k.icon(), k.label(), p) {
                            add_kind = Some(k);
                            ui.close();
                        }
                    }
                });
            });
        });
        ui.label(
            egui::RichText::new(format!(
                "{} nós · {} scripts",
                self.scene.nodes.len(),
                self.scene.script_nodes().len()
            ))
            .monospace()
            .size(9.5)
            .color(p.faint),
        );
        ui.add_space(3.0);
        let rows: Vec<(u64, usize, String, NodeKind, bool, bool)> = self
            .scene
            .ordered()
            .into_iter()
            .filter_map(|(id, depth)| {
                self.scene.node(id).map(|n| {
                    (
                        id,
                        depth,
                        n.name.clone(),
                        n.kind,
                        n.visible,
                        n.script.is_some(),
                    )
                })
            })
            .collect();
        let mut select = None;
        let mut ctx_dup = None;
        let mut ctx_del = None;
        let mut ctx_script = None;
        egui::ScrollArea::vertical()
            .id_salt("dev-game-tree")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (id, depth, name, kind, visible, has_script) in rows {
                    let selected = self.sel_node == Some(id);
                    let mut row = crate::kit::Row::new(&name)
                        .icon(kind.icon())
                        .depth(depth)
                        .selected(selected)
                        .dim(!visible);
                    if has_script {
                        row = row.trailing("script");
                    }
                    let r = row.show(ui, p);
                    if r.clicked() {
                        select = Some(id);
                    }
                    r.context_menu(|ui| {
                        if has_script
                            && crate::kit::menu_item(ui, crate::icons::CODE, "abrir script", p)
                        {
                            ctx_script = Some(id);
                            ui.close();
                        }
                        if crate::kit::menu_item(ui, crate::icons::COPY_PLUS, "duplicar", p) {
                            ctx_dup = Some(id);
                            ui.close();
                        }
                        crate::kit::menu_sep(ui, p);
                        let label = if armed == Some(id) { "confirmar apagar" } else { "apagar" };
                        if crate::kit::menu_danger(ui, crate::icons::TRASH_2, label, p) {
                            if armed == Some(id) {
                                ctx_del = Some(id);
                                armed = None;
                            } else {
                                armed = Some(id);
                            }
                        }
                    });
                }
                if self.scene.nodes.is_empty() {
                    ui.add_space(12.0);
                    ui.label(
                        egui::RichText::new("crie o primeiro nó no +")
                            .size(11.0)
                            .color(p.faint),
                    );
                }
            });
        ui.data_mut(|d| d.insert_temp(arm_id, armed));
        if let Some(id) = select {
            self.sel_node = Some(id);
        }
        if let Some(kind) = add_kind {
            let parent = self.sel_node.filter(|id| self.scene.node(*id).is_some());
            let id = self.scene.add(kind, parent);
            self.sel_node = Some(id);
            self.save_scene(root);
        }
        if duplicate {
            if let Some(id) = self.sel_node {
                if let Some(new_id) = self.scene.duplicate(id) {
                    self.sel_node = Some(new_id);
                    self.save_scene(root);
                }
            }
        }
        if let Some(id) = ctx_del {
            self.scene.remove(id);
            self.sel_node = self.scene.nodes.first().map(|n| n.id);
            self.save_scene(root);
        }
        if let Some(id) = ctx_script {
            self.open_node_script(root, id);
        }
    }

    fn game_view2d(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let rect = ui.available_rect_before_wrap();
        ui.painter().rect_filled(rect, 0.0, p.code_bg);
        let origin = egui::pos2(rect.center().x - 480.0, rect.center().y - 270.0);
        let to_screen = |x: f32, y: f32| egui::pos2(origin.x + x, origin.y + y);
        // grid and axes
        let grid = egui::Color32::from_rgba_unmultiplied(
            p.faint.r(),
            p.faint.g(),
            p.faint.b(),
            if p.dark { 30 } else { 26 },
        );
        let mut gx = 0.0;
        while gx <= 960.0 {
            ui.painter().vline(
                to_screen(gx, 0.0).x,
                rect.y_range(),
                egui::Stroke::new(0.6_f32, grid),
            );
            gx += 32.0;
        }
        let mut gy = 0.0;
        while gy <= 540.0 {
            ui.painter().hline(
                rect.x_range(),
                to_screen(0.0, gy).y,
                egui::Stroke::new(0.6_f32, grid),
            );
            gy += 32.0;
        }
        ui.painter().line_segment(
            [to_screen(0.0, 0.0), to_screen(960.0, 0.0)],
            egui::Stroke::new(1.0_f32, p.border_strong),
        );
        ui.painter().line_segment(
            [to_screen(0.0, 0.0), to_screen(0.0, 540.0)],
            egui::Stroke::new(1.0_f32, p.border_strong),
        );

        let nodes: Vec<(u64, f32, f32, NodeKind, String, bool)> = self
            .scene
            .ordered()
            .into_iter()
            .filter_map(|(id, _)| {
                self.scene.node(id).map(|n| {
                    (
                        id,
                        self.scene.world_pos(id).0,
                        self.scene.world_pos(id).1,
                        n.kind,
                        n.name.clone(),
                        n.visible,
                    )
                })
            })
            .collect();
        // The play owns a simulated position; the scene file keeps the start.
        let mut nodes = nodes;
        if self.play.active {
            if let Some(pid) = game::player_id(&self.scene) {
                for n in &mut nodes {
                    if n.0 == pid {
                        n.1 = self.play.pos.0;
                        n.2 = self.play.pos.1;
                    }
                }
            }
            for s in game::solids_at(&self.scene, self.play.time) {
                let r = egui::Rect::from_center_size(
                    to_screen(s.x, s.y),
                    egui::vec2(s.hw * 2.0, s.hh * 2.0),
                );
                let fill = Color32::from_rgba_unmultiplied(
                    p.accent.r(),
                    p.accent.g(),
                    p.accent.b(),
                    if p.dark { 26 } else { 20 },
                );
                ui.painter().rect_filled(r, 3.0, fill);
                ui.painter().rect_stroke(
                    r,
                    3.0,
                    egui::Stroke::new(
                        1.0_f32,
                        if s.one_way { p.accent_strong } else { p.accent },
                    ),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    r.left_top() + egui::vec2(4.0, 2.0),
                    egui::Align2::LEFT_TOP,
                    if s.one_way {
                        format!("{} · atravessável", s.name)
                    } else {
                        s.name.clone()
                    },
                    egui::FontId::monospace(8.5),
                    p.accent,
                );
            }
            // trigger areas: dashed circle, lit while the player is inside
            for t in game::triggers(&self.scene) {
                let on = self.play.areas.contains(&t.name);
                let color = if on { p.accent_strong } else { p.faint };
                dashed_circle(
                    ui.painter(),
                    to_screen(t.x, t.y),
                    t.radius,
                    egui::Stroke::new(if on { 1.8_f32 } else { 1.0_f32 }, color),
                );
                ui.painter().text(
                    to_screen(t.x, t.y) + egui::vec2(0.0, t.radius + 4.0),
                    egui::Align2::CENTER_TOP,
                    &t.name,
                    egui::FontId::monospace(8.5),
                    color,
                );
            }
        }
        // parent lines
        for (id, x, y, _, _, _) in &nodes {
            if let Some(parent) = self.scene.node(*id).and_then(|n| n.parent) {
                let (px, py) = self.scene.world_pos(parent);
                ui.painter().line_segment(
                    [to_screen(*x, *y), to_screen(px, py)],
                    egui::Stroke::new(0.7_f32, p.faint),
                );
            }
        }
        // camera frame
        if let Some((_, cx, cy, _, _, _)) = nodes
            .iter()
            .find(|(_, _, _, k, _, _)| *k == NodeKind::Camera)
        {
            let frame = egui::Rect::from_center_size(to_screen(*cx, *cy), egui::vec2(960.0, 540.0));
            ui.painter().rect_stroke(
                frame,
                0.0,
                egui::Stroke::new(1.0_f32, p.faint),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                frame.left_top() + egui::vec2(6.0, 4.0),
                egui::Align2::LEFT_TOP,
                "câmera",
                egui::FontId::proportional(9.0),
                p.faint,
            );
        }
        for (id, x, y, kind, name, visible) in &nodes {
            if !visible {
                continue;
            }
            let pos = to_screen(*x, *y);
            let selected = self.sel_node == Some(*id);
            let color = node_color(*kind, p);
            match kind {
                NodeKind::Sprite => {
                    let r = egui::Rect::from_center_size(pos, egui::vec2(58.0, 72.0));
                    ui.painter().rect_filled(r, 5.0, p.bg_secondary);
                    ui.painter().rect_stroke(
                        r,
                        5.0,
                        egui::Stroke::new(1.2_f32, if selected { p.accent_strong } else { color }),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        crate::kit::icon(crate::icons::IMAGE, 18.0).text(),
                        crate::kit::icon_font(18.0),
                        color,
                    );
                }
                NodeKind::Label => {
                    ui.painter().text(
                        pos,
                        egui::Align2::LEFT_CENTER,
                        name,
                        egui::FontId::proportional(16.0),
                        if selected { p.accent_strong } else { p.text },
                    );
                }
                NodeKind::Camera => {
                    ui.painter()
                        .circle_stroke(pos, 12.0, egui::Stroke::new(1.2_f32, color));
                    ui.painter().line_segment(
                        [pos - egui::vec2(18.0, 0.0), pos + egui::vec2(18.0, 0.0)],
                        egui::Stroke::new(1.0_f32, color),
                    );
                    ui.painter().line_segment(
                        [pos - egui::vec2(0.0, 18.0), pos + egui::vec2(0.0, 18.0)],
                        egui::Stroke::new(1.0_f32, color),
                    );
                }
                NodeKind::Light => {
                    ui.painter().circle_stroke(
                        pos,
                        30.0,
                        egui::Stroke::new(1.0_f32, color.gamma_multiply(0.7)),
                    );
                    ui.painter().circle_filled(pos, 5.0, color);
                    for i in 0..8 {
                        let a = i as f32 * std::f32::consts::TAU / 8.0;
                        let d = egui::vec2(a.cos(), a.sin());
                        ui.painter().line_segment(
                            [pos + d * 12.0, pos + d * 20.0],
                            egui::Stroke::new(1.0_f32, color),
                        );
                    }
                }
                NodeKind::Collision => {
                    let r = egui::Rect::from_center_size(pos, egui::vec2(44.0, 44.0));
                    dashed_rect(ui.painter(), r, egui::Stroke::new(1.2_f32, color));
                }
                NodeKind::Area => {
                    dashed_circle(ui.painter(), pos, 30.0, egui::Stroke::new(1.2_f32, color));
                }
                NodeKind::Audio => {
                    ui.painter().text(
                        pos,
                        egui::Align2::CENTER_CENTER,
                        crate::kit::icon(crate::icons::VOLUME_2, 18.0).text(),
                        crate::kit::icon_font(18.0),
                        color,
                    );
                }
                NodeKind::Script => {
                    ui.painter().text(
                        pos,
                        egui::Align2::CENTER_CENTER,
                        crate::kit::icon(crate::icons::CODE, 16.0).text(),
                        crate::kit::icon_font(16.0),
                        color,
                    );
                }
                NodeKind::Node2D => {
                    let d = 8.0;
                    ui.painter().add(egui::Shape::convex_polygon(
                        vec![
                            pos + egui::vec2(0.0, -d),
                            pos + egui::vec2(d, 0.0),
                            pos + egui::vec2(0.0, d),
                            pos + egui::vec2(-d, 0.0),
                        ],
                        Color32::TRANSPARENT,
                        egui::Stroke::new(1.2_f32, color),
                    ));
                }
            }
            let label_pos =
                pos + egui::vec2(0.0, if *kind == NodeKind::Label { 14.0 } else { 36.0 });
            ui.painter().text(
                label_pos,
                egui::Align2::CENTER_TOP,
                name,
                egui::FontId::proportional(10.0),
                if selected { p.accent_strong } else { p.muted },
            );
            if selected {
                ui.painter()
                    .circle_stroke(pos, 3.0, egui::Stroke::new(1.0_f32, p.accent_strong));
            }
        }

        if self.play.active {
            let state = self.play.state();
            let hint = if self.play.paused {
                "pausado · f6 segue · f8 para"
            } else {
                "setas / A-D move · espaço ou W pula · f6 pausa · f8 para"
            };
            let boxr = egui::Rect::from_min_size(
                rect.left_top() + egui::vec2(10.0, 10.0),
                egui::vec2(rect.width().min(560.0), 40.0),
            );
            ui.painter().rect_filled(
                boxr,
                5.0,
                Color32::from_rgba_unmultiplied(
                    p.bg.r(),
                    p.bg.g(),
                    p.bg.b(),
                    if p.dark { 220 } else { 210 },
                ),
            );
            ui.painter().rect_stroke(
                boxr,
                5.0,
                egui::Stroke::new(1.0_f32, p.accent),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                boxr.left_top() + egui::vec2(7.0, 5.0),
                egui::Align2::LEFT_TOP,
                &state,
                egui::FontId::monospace(9.5),
                p.text,
            );
            ui.painter().text(
                boxr.left_top() + egui::vec2(7.0, 22.0),
                egui::Align2::LEFT_TOP,
                hint,
                egui::FontId::proportional(9.5),
                p.faint,
            );
        }

        let resp = ui.interact(
            rect,
            egui::Id::unique("dev-game-2d"),
            egui::Sense::click_and_drag(),
        );
        if let Some(pos) = resp.interact_pointer_pos() {
            let mut hit = None;
            for (id, x, y, kind, _, visible) in nodes.iter().rev() {
                if !visible {
                    continue;
                }
                let c = to_screen(*x, *y);
                let size = match kind {
                    NodeKind::Sprite => egui::vec2(58.0, 72.0),
                    NodeKind::Label => egui::vec2(90.0, 22.0),
                    NodeKind::Camera | NodeKind::Light | NodeKind::Area => egui::vec2(60.0, 60.0),
                    _ => egui::vec2(44.0, 44.0),
                };
                if egui::Rect::from_center_size(c, size)
                    .expand(4.0)
                    .contains(pos)
                {
                    hit = Some(*id);
                    break;
                }
            }
            if resp.clicked() {
                if let Some(id) = hit {
                    self.sel_node = Some(id);
                }
            }
            if resp.drag_started() {
                if let Some(id) = hit {
                    self.sel_node = Some(id);
                    self.remember_scene();
                    if let Some(n) = self.scene.node(id) {
                        self.drag_node = Some((id, pos, n.x, n.y));
                    }
                }
            }
            if resp.dragged() {
                if let Some((id, start, ox, oy)) = self.drag_node {
                    let d = pos - start;
                    if let Some(n) = self.scene.node_mut(id) {
                        n.x = snap(ox + d.x, 4.0);
                        n.y = snap(oy + d.y, 4.0);
                    }
                }
            }
            if resp.drag_stopped() {
                if self.drag_node.take().is_some() {
                    self.save_scene(root);
                }
            }
        }
        let hint = self
            .sel_node
            .and_then(|id| self.scene.node(id))
            .map(|n| {
                format!(
                    "{} · {} · x {:.0}  y {:.0}",
                    n.name,
                    n.kind.label(),
                    n.x,
                    n.y
                )
            })
            .unwrap_or_else(|| "cena vazia".into());
        ui.painter().text(
            rect.left_bottom() + egui::vec2(8.0, -24.0),
            egui::Align2::LEFT_BOTTOM,
            hint,
            egui::FontId::monospace(9.5),
            p.faint,
        );
    }

    fn game_scripts(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            crate::studios::chrome::panel_head(ui, Some(crate::icons::CODE), "scripts do jogo", p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new("salvar recarrega a cena")
                        .size(9.5)
                        .color(p.faint),
                );
            });
        });
        ui.add_space(4.0);
        let scripts: Vec<(u64, String, String)> = self
            .scene
            .ordered()
            .into_iter()
            .filter_map(|(id, _)| {
                self.scene
                    .node(id)
                    .and_then(|n| n.script.clone().map(|s| (id, n.name.clone(), s)))
            })
            .collect();
        let mut open = None;
        if scripts.is_empty() {
            ui.label(
                egui::RichText::new("nenhum nó tem script. no inspetor, use novo script.")
                    .size(11.0)
                    .color(p.faint),
            );
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("dev-game-scripts")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (id, name, rel) in &scripts {
                    let exists = self.base(root).join(rel).is_file();
                    let r = crate::kit::Row::new(name)
                        .icon(crate::icons::FILE_TEXT)
                        .selected(self.sel_node == Some(*id))
                        .trailing(if exists {
                            rel.clone()
                        } else {
                            format!("{rel} · novo")
                        })
                        .show(ui, p);
                    if r.clicked() {
                        self.sel_node = Some(*id);
                    }
                    if r.double_clicked() {
                        open = Some(*id);
                    }
                }
            });
        ui.add_space(6.0);
        if crate::kit::primary(ui, "abrir script no editor", p).clicked() {
            if let Some(id) = self.sel_node {
                open = Some(id);
            }
        }
        if let Some(id) = open {
            self.open_node_script(root, id);
        }
    }

    fn game_inspector(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        crate::studios::chrome::panel_head(ui, Some(crate::icons::TARGET), "inspetor", p);
        let Some(id) = self.scene.selected_or_first(self.sel_node) else {
            ui.label(
                egui::RichText::new("selecione um nó na árvore")
                    .size(11.0)
                    .color(p.faint),
            );
            return;
        };
        self.sel_node = Some(id);
        let parent_name = self
            .scene
            .node(id)
            .and_then(|n| n.parent)
            .and_then(|pid| self.scene.node(pid))
            .map(|x| x.name.clone())
            .unwrap_or_else(|| "raiz".into());
        let mut open_script = false;
        let mut new_script = false;
        let mut pick_script = false;
        let mut duplicate = false;
        let mut delete = false;
        if let Some(n) = self.scene.node_mut(id) {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(crate::kit::icon(n.kind.icon(), 13.0).color(p.muted));
                ui.label(
                    egui::RichText::new(n.kind.label())
                        .size(11.0)
                        .color(p.faint),
                );
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("nome").size(10.0).color(p.faint));
                ui.add(egui::TextEdit::singleline(&mut n.name).desired_width(150.0));
            });
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("pai").size(10.0).color(p.faint));
                ui.label(egui::RichText::new(&parent_name).size(10.5).color(p.muted));
            });
            ui.add_space(4.0);
            crate::kit::section(ui, "transform", p);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("x").size(10.0).color(p.faint));
                ui.add(egui::DragValue::new(&mut n.x).speed(1.0));
                ui.label(egui::RichText::new("y").size(10.0).color(p.faint));
                ui.add(egui::DragValue::new(&mut n.y).speed(1.0));
            });
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("rot").size(10.0).color(p.faint));
                ui.add(egui::DragValue::new(&mut n.rotation).speed(1.0).suffix("°"));
                ui.label(egui::RichText::new("esc").size(10.0).color(p.faint));
                ui.add(
                    egui::DragValue::new(&mut n.scale)
                        .speed(0.01)
                        .range(0.05..=8.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("visível").size(10.0).color(p.faint));
                crate::kit::toggle(ui, &mut n.visible, p);
            });
            ui.add_space(4.0);
            crate::kit::section(ui, "física", p);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("atravessável")
                        .size(10.0)
                        .color(p.faint),
                );
                crate::kit::toggle(ui, &mut n.one_way, p);
                ui.label(
                    egui::RichText::new("(plataforma de cima)")
                        .size(9.0)
                        .color(p.faint),
                );
            });
            if let Some(m) = n.motion.as_mut() {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("dx").size(10.0).color(p.faint));
                    ui.add(egui::DragValue::new(&mut m.dx).speed(1.0));
                    ui.label(egui::RichText::new("dy").size(10.0).color(p.faint));
                    ui.add(egui::DragValue::new(&mut m.dy).speed(1.0));
                });
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("período")
                            .size(10.0)
                            .color(p.faint),
                    );
                    ui.add(
                        egui::DragValue::new(&mut m.period)
                            .speed(0.1)
                            .range(0.1..=60.0),
                    );
                    ui.label(egui::RichText::new("fase").size(10.0).color(p.faint));
                    ui.add(
                        egui::DragValue::new(&mut m.phase)
                            .speed(0.01)
                            .range(0.0..=1.0),
                    );
                });
                if crate::kit::quiet(ui, Some(crate::icons::X), "remover movimento", p).clicked() {
                    n.motion = None;
                }
            } else if crate::kit::quiet(
                ui,
                Some(crate::icons::MOVE),
                "movimento (plataforma móvel)",
                p,
            )
            .clicked()
            {
                n.motion = Some(NodeMotion {
                    dx: 40.0,
                    dy: 0.0,
                    period: 2.5,
                    phase: 0.0,
                });
            }
            ui.add_space(4.0);
            crate::kit::section(ui, "script", p);
            let script = n.script.clone();
            if let Some(rel) = script {
                ui.label(
                    egui::RichText::new(&rel)
                        .monospace()
                        .size(9.5)
                        .color(p.muted),
                );
                ui.horizontal(|ui| {
                    if crate::kit::quiet(ui, Some(crate::icons::CODE), "abrir script", p).clicked()
                    {
                        open_script = true;
                    }
                    if crate::kit::quiet(ui, Some(crate::icons::X), "remover", p).clicked() {
                        n.script = None;
                    }
                });
            } else {
                ui.label(egui::RichText::new("sem script").size(10.5).color(p.faint));
                if crate::kit::quiet(ui, Some(crate::icons::FILE_PLUS), "novo script", p).clicked()
                {
                    new_script = true;
                }
            }
            if crate::kit::quiet(ui, Some(crate::icons::FOLDER_OPEN), "escolher arquivo…", p)
                .clicked()
            {
                pick_script = true;
            }
        }
        ui.add_space(8.0);
        crate::kit::section(ui, "nó", p);
        ui.horizontal(|ui| {
            if crate::kit::quiet(ui, Some(crate::icons::COPY_PLUS), "duplicar", p).clicked() {
                duplicate = true;
            }
            if crate::kit::quiet(ui, Some(crate::icons::TRASH_2), "apagar", p).clicked() {
                delete = true;
            }
        });
        if let Some(msg) = &self.status {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(msg).size(9.5).color(p.faint));
        }
        if open_script {
            self.open_node_script(root, id);
        }
        if new_script {
            self.new_node_script(root, id);
        }
        if pick_script {
            self.pick_node_script(root, id);
        }
        if duplicate {
            if let Some(new_id) = self.scene.duplicate(id) {
                self.sel_node = Some(new_id);
                self.save_scene(root);
            }
        }
        if delete {
            self.scene.remove(id);
            self.sel_node = self.scene.nodes.first().map(|n| n.id);
            self.save_scene(root);
        }
    }

    fn game_bottom(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            if crate::kit::chip(ui, None, "saída", self.bottom == BottomTab::Saida, p).clicked() {
                self.bottom = BottomTab::Saida;
            }
            if crate::kit::chip(
                ui,
                None,
                "depuração",
                self.bottom == BottomTab::Depuracao,
                p,
            )
            .clicked()
            {
                self.bottom = BottomTab::Depuracao;
            }
            if crate::kit::chip(ui, None, "animação", self.bottom == BottomTab::Animacao, p)
                .clicked()
            {
                self.bottom = BottomTab::Animacao;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let state = if self.play.active {
                    if self.play.paused {
                        "play · pausado"
                    } else {
                        "play · rodando"
                    }
                } else if self.running.is_some() {
                    if self.paused {
                        "processo · pausado"
                    } else {
                        "processo · rodando"
                    }
                } else {
                    "parado"
                };
                let active = self.play.active || self.running.is_some();
                ui.label(egui::RichText::new(state).monospace().size(9.5).color(
                    if active { p.accent_strong } else { p.faint },
                ));
                if crate::kit::quiet(ui, Some(crate::icons::TRASH_2), "limpar", p).clicked() {
                    self.output.clear();
                }
            });
        });
        crate::kit::hairline(ui, p);
        match self.bottom {
            BottomTab::Saida => {
                if self.play.active {
                    let state = self.play.state();
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("física")
                                .font(crate::kit::medium(10.5))
                                .color(p.accent_strong),
                        );
                        ui.label(
                            egui::RichText::new(state)
                                .monospace()
                                .size(9.5)
                                .color(p.text),
                        );
                    });
                    crate::kit::hairline(ui, p);
                }
                if self.output.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(
                            "a saída do play aparece aqui. play simula a cena 2d; o comando do projeto roda no modo código.",
                        )
                        .size(10.5)
                        .color(p.faint),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("dev-game-out")
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&self.output)
                                        .monospace()
                                        .size(10.0)
                                        .color(p.text),
                                )
                                .wrap(),
                            );
                        });
                }
            }
            BottomTab::Depuracao => {
                let mut lines = self.scene.warnings();
                for (id, rel) in self.scene.script_nodes() {
                    if !self.base(root).join(&rel).is_file() {
                        let name = self
                            .scene
                            .node(id)
                            .map(|n| n.name.clone())
                            .unwrap_or_else(|| id.to_string());
                        lines.push(format!("{name}: script ainda não existe ({rel})"));
                    }
                }
                // script alvo do depurador: o do nó selecionado, senão o primeiro
                let debug_rel = self
                    .scene
                    .selected_or_first(self.sel_node)
                    .and_then(|id| self.scene.node(id))
                    .and_then(|n| n.script.clone())
                    .or_else(|| self.scene.script_nodes().into_iter().next().map(|(_, r)| r))
                    .unwrap_or_default();
                let debug_src = if debug_rel.is_empty() {
                    None
                } else {
                    self.buffers
                        .iter()
                        .find(|b| b.rel == debug_rel)
                        .map(|b| b.text.clone())
                        .or_else(|| std::fs::read_to_string(self.base(root).join(&debug_rel)).ok())
                };
                egui::ScrollArea::vertical()
                    .id_salt("dev-game-debug")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if lines.is_empty() {
                            ui.label(
                                egui::RichText::new("nenhum aviso. a cena está consistente.")
                                    .size(10.5)
                                    .color(p.faint),
                            );
                        }
                        for l in lines {
                            ui.label(
                                egui::RichText::new(format!("· {l}"))
                                    .size(10.0)
                                    .color(p.muted),
                            );
                        }
                        ui.add_space(4.0);
                        if let Some(id) = self.sel_node.and_then(|id| self.scene.node(id)) {
                            ui.label(
                                egui::RichText::new(format!(
                                    "seleção: {} ({}) · pai {}",
                                    id.name,
                                    id.kind.label(),
                                    id.parent
                                        .map(|p| p.to_string())
                                        .unwrap_or_else(|| "—".into())
                                ))
                                .monospace()
                                .size(9.5)
                                .color(p.faint),
                            );
                        }
                        crate::kit::hairline(ui, p);
                        game::debug::debug_panel(
                            ui,
                            &mut self.game_debug,
                            &debug_rel,
                            debug_src.as_deref(),
                            p,
                        );
                    });
            }
            BottomTab::Animacao => {
                if self.anim_playing {
                    self.anim_time = (self.anim_time + ui.ctx().input(|i| i.stable_dt)).min(8.0);
                    if self.anim_time >= 8.0 {
                        self.anim_time = 0.0;
                    }
                    ui.ctx().request_repaint();
                }
                ui.horizontal(|ui| {
                    if crate::kit::icon_button(
                        ui,
                        if self.anim_playing {
                            crate::icons::PAUSE
                        } else {
                            crate::icons::PLAY
                        },
                        "tocar animação",
                        false,
                        p,
                    )
                    .clicked()
                    {
                        self.anim_playing = !self.anim_playing;
                    }
                    ui.add(
                        egui::Slider::new(&mut self.anim_time, 0.0..=8.0)
                            .text("s")
                            .trailing_fill(true),
                    );
                    ui.label(
                        egui::RichText::new(format!("{:.2} s", self.anim_time))
                            .monospace()
                            .size(9.5)
                            .color(p.faint),
                    );
                });
                let rect = egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(ui.available_width(), 34.0),
                );
                ui.allocate_rect(rect, egui::Sense::hover());
                ui.painter().rect_filled(rect, 3.0, p.bg_secondary);
                for i in 0..=8 {
                    let x = rect.left() + rect.width() * i as f32 / 8.0;
                    ui.painter()
                        .vline(x, rect.y_range(), egui::Stroke::new(0.7_f32, p.border));
                    ui.painter().text(
                        egui::pos2(x + 3.0, rect.top() + 2.0),
                        egui::Align2::LEFT_TOP,
                        format!("{i}s"),
                        egui::FontId::monospace(8.5),
                        p.faint,
                    );
                }
                let x = rect.left() + rect.width() * self.anim_time / 8.0;
                ui.painter().vline(
                    x,
                    rect.y_range(),
                    egui::Stroke::new(1.2_f32, p.accent_strong),
                );
                ui.painter().text(
                    rect.left_center() + egui::vec2(6.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    "transform · sem chaves",
                    egui::FontId::monospace(9.0),
                    p.faint,
                );
            }
        }
    }

    // ── código ──────────────────────────────────────────────────────────

    fn codigo(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        self.ensure_files(root);
        let mut open_palette = false;
        let mut open_find = false;
        let mut save = false;
        let mut undo = false;
        let mut redo = false;
        let mut open_search = false;
        let mut toggle_terminal = false;
        let editor_focused = self.editor_id.is_some_and(|id| ui.memory(|m| m.has_focus(id)));
        let plain_p = editor_focused || !ui.ctx().egui_wants_keyboard_input();
        ui.input_mut(|i| {
            let shift_cmd = egui::Modifiers {
                command: true,
                shift: true,
                ..Default::default()
            };
            let shift_ctrl = egui::Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            };
            let cmd = egui::Modifiers::COMMAND;
            let ctrl = egui::Modifiers {
                ctrl: true,
                ..Default::default()
            };
            open_palette = i.consume_key(shift_cmd, egui::Key::P)
                || i.consume_key(shift_ctrl, egui::Key::P)
                || (plain_p && (i.consume_key(cmd, egui::Key::P) || i.consume_key(ctrl, egui::Key::P)));
            open_search =
                i.consume_key(shift_cmd, egui::Key::F) || i.consume_key(shift_ctrl, egui::Key::F);
            open_find = !open_search
                && (i.consume_key(cmd, egui::Key::F) || i.consume_key(ctrl, egui::Key::F));
            toggle_terminal = i.consume_key(cmd, egui::Key::Backtick)
                || i.consume_key(ctrl, egui::Key::Backtick);
            save = i.consume_key(cmd, egui::Key::S) || i.consume_key(ctrl, egui::Key::S);
            redo = i.consume_key(shift_cmd, egui::Key::Z)
                || i.consume_key(shift_ctrl, egui::Key::Z);
            undo = !redo
                && (i.consume_key(cmd, egui::Key::Z) || i.consume_key(ctrl, egui::Key::Z));
        });
        if open_palette {
            self.palette_open = true;
            self.palette_query.clear();
            self.palette_sel = 0;
        }
        if open_find {
            self.find_open = true;
        }
        if open_search {
            self.code_search.open = true;
        }
        if toggle_terminal {
            self.terminal.open = !self.terminal.open;
        }
        if save {
            self.save_active(root);
        }
        if redo || undo {
            let changed = match self.buffers.get_mut(self.active) {
                Some(buf) if redo => buf.redo(),
                Some(buf) => buf.undo(),
                None => false,
            };
            if changed {
                self.find_jump = None;
                self.status = Some(if redo {
                    "buffer refeito.".into()
                } else {
                    "buffer desfeito.".into()
                });
            } else {
                self.status = Some(if redo {
                    "nada para refazer neste arquivo.".into()
                } else {
                    "nada para desfazer neste arquivo.".into()
                });
            }
        }

        let mut pick_folder = false;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            if crate::kit::icon_button(
                ui,
                crate::icons::FOLDER_OPEN,
                "abrir pasta do projeto",
                false,
                p,
            )
            .clicked()
            {
                pick_folder = true;
            }
            let name = self
                .folder
                .as_ref()
                .and_then(|f| f.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "cofre".into());
            ui.label(
                egui::RichText::new(name)
                    .font(crate::kit::medium(12.0))
                    .color(p.text),
            );
            ui.label(egui::RichText::new("projeto").size(9.5).color(p.faint));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                if crate::kit::quiet(ui, Some(crate::icons::PLAY), "rodar", p).clicked() {
                    self.run_game(root);
                }
                if crate::kit::quiet(ui, Some(crate::icons::SAVE), "salvar", p).clicked() {
                    self.save_active(root);
                }
                if crate::kit::quiet(ui, Some(crate::icons::COMMAND), "comandos", p).clicked() {
                    self.palette_open = true;
                    self.palette_query.clear();
                    self.palette_sel = 0;
                }
                if crate::kit::quiet(ui, None, "busca", p)
                    .on_hover_text("busca global no projeto (⌘⇧F)")
                    .clicked()
                {
                    self.code_search.open = true;
                }
                if crate::kit::quiet(ui, None, "terminal", p)
                    .on_hover_text("terminal integrado (⌘`)")
                    .clicked()
                {
                    self.terminal.open = !self.terminal.open;
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.command)
                        .desired_width(140.0)
                        .font(egui::TextStyle::Monospace),
                );
            });
        });
        crate::kit::hairline(ui, p);

        let full = fill_rect(ui);
        let left_w = 248.0;
        let left = egui::Rect::from_min_max(full.min, egui::pos2(full.min.x + left_w, full.max.y));
        let right = egui::Rect::from_min_max(egui::pos2(left.max.x + 1.0, full.min.y), full.max);
        ui.painter().vline(
            left.max.x,
            full.y_range(),
            egui::Stroke::new(1.0_f32, p.border),
        );

        // file tree (or the project-wide search panel when it is open)
        let mut search_hit: Option<code_search::Hit> = None;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(left.shrink2(egui::vec2(6.0, 4.0))),
            |ui| {
                if self.code_search.open {
                    search_hit = self.code_search.ui(ui, root, p);
                    return;
                }
                ui.horizontal(|ui| {
                    crate::studios::chrome::panel_head(
                        ui,
                        Some(crate::icons::FILES),
                        "arquivos",
                        p,
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{}", self.files.len()))
                                .monospace()
                                .size(9.5)
                                .color(p.faint),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_file)
                            .hint_text("novo arquivo")
                            .desired_width(130.0),
                    );
                    if crate::kit::quiet(ui, Some(crate::icons::FILE_PLUS), "criar", p).clicked() {
                        self.new_file(root);
                    }
                });
                let rows = text::tree_rows(&self.files, &self.expanded);
                let mut open = None;
                let mut toggle = None;
                egui::ScrollArea::vertical()
                    .id_salt("dev-code-tree")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for row in rows {
                            let selected = self
                                .buffers
                                .get(self.active)
                                .map(|b| b.rel == row.path)
                                .unwrap_or(false);
                            let r = if row.dir {
                                crate::kit::Row::new(&row.name)
                                    .depth(row.depth)
                                    .chevron(row.open)
                                    .selected(false)
                                    .show(ui, p)
                            } else {
                                crate::kit::Row::new(&row.name)
                                    .depth(row.depth)
                                    .icon(file_icon(&row.path))
                                    .selected(selected)
                                    .show(ui, p)
                            };
                            if r.clicked() {
                                if row.dir {
                                    toggle = Some(row.path.clone());
                                } else {
                                    open = Some(row.path.clone());
                                }
                            }
                        }
                        if self.files.is_empty() {
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new("nenhum arquivo. abra uma pasta.")
                                    .size(10.5)
                                    .color(p.faint),
                            );
                            ui.add_space(4.0);
                            if crate::kit::button(
                                ui,
                                Some(crate::icons::FOLDER_OPEN),
                                "abrir pasta",
                                p,
                            )
                            .clicked()
                            {
                                pick_folder = true;
                            }
                        }
                    });
                if let Some(path) = toggle {
                    if !self.expanded.remove(&path) {
                        self.expanded.insert(path);
                    }
                }
                if let Some(path) = open {
                    self.folded.clear();
                    self.open_file(root, &path);
                }
            },
        );
        if pick_folder {
            if let Some(dir) = rfd::FileDialog::new()
                .set_title("Abrir pasta do projeto")
                .pick_folder()
            {
                self.folder = Some(dir);
                self.folder_from_env = false;
                self.buffers.clear();
                self.active = 0;
                self.files.clear();
                self.list_files();
                self.save(root);
                self.status = Some("pasta do projeto aberta.".into());
            }
        }
        if let Some(hit) = search_hit {
            self.open_file(root, &hit.file);
            if let Some(buf) = self.buffers.get(self.active) {
                self.folded.clear();
                self.find_jump = Some(code_search::jump_range(&buf.text, &hit));
                self.status = Some(format!("{}:{}", hit.file, hit.line));
            }
        }

        // tabs, breadcrumbs, find and editor
        ui.scope_builder(egui::UiBuilder::new().max_rect(right.shrink2(egui::vec2(4.0, 4.0))), |ui| {
            let tabs: Vec<(String, bool)> = self.buffers.iter().map(|b| (b.rel.rsplit('/').next().unwrap_or(&b.rel).to_string(), b.dirty())).collect();
            let mut select = None;
            let mut close = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (i, (name, dirty)) in tabs.iter().enumerate() {
                    let on = i == self.active;
                    let label = if *dirty { format!("{name} ·") } else { name.clone() };
                    if crate::kit::chip(ui, None, &label, on, p).clicked() {
                        select = Some(i);
                    }
                    if crate::kit::icon_button_sized(ui, crate::icons::X, "fechar", false, p, 24.0, 12.0).clicked() {
                        close = Some(i);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(b) = self.buffers.get(self.active) {
                        ui.label(egui::RichText::new(Lang::from_path(&b.rel).label()).monospace().size(9.0).color(p.faint));
                    }
                });
            });
            if let Some(i) = select {
                if i != self.active {
                    self.folded.clear();
                }
                self.active = i;
            }
            if let Some(i) = close {
                self.active = i;
                self.folded.clear();
                self.close_active();
            }
            let Some(buf) = self.buffers.get(self.active) else {
                ui.add_space(ui.available_height() * 0.22);
                ui.vertical_centered(|ui| {
                    ui.label(crate::kit::icon(crate::icons::CODE, 34.0).color(p.faint));
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("abra um arquivo à esquerda").font(crate::kit::medium(16.0)).color(p.text));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("o código do jogo abre aqui; o nó com script tem abrir script no inspetor.").size(11.0).color(p.muted));
                });
                return;
            };
            let rel = buf.rel.clone();
            let parts: Vec<&str> = rel.split('/').collect();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (i, part) in parts.iter().enumerate() {
                    if i > 0 {
                        ui.label(crate::kit::icon(crate::icons::CHEVRON_RIGHT, 9.0).color(p.faint));
                    }
                    ui.label(egui::RichText::new(*part).size(10.5).color(if i + 1 == parts.len() { p.text } else { p.faint }));
                }
                if buf.dirty() {
                    ui.label(egui::RichText::new("· modificado").size(9.5).color(p.accent_strong));
                }
            });
            // find bar
            if self.find_open {
                let mut next = false;
                let mut prev = false;
                let mut close_find = false;
                ui.horizontal(|ui| {
                    let r = crate::kit::search_field(ui, &mut self.find_query, "buscar no arquivo", p);
                    if r.changed() {
                        self.find_at = 0;
                        self.find_jump = text::find_all(&buf.text, &self.find_query).first().copied();
                    }
                    if crate::kit::icon_button_sized(ui, crate::icons::CHEVRON_UP, "anterior", false, p, 22.0, 12.0).clicked() {
                        prev = true;
                    }
                    if crate::kit::icon_button_sized(ui, crate::icons::CHEVRON_DOWN, "próxima", false, p, 22.0, 12.0).clicked() {
                        next = true;
                    }
                    let count = text::find_all(&buf.text, &self.find_query).len();
                    ui.label(egui::RichText::new(if self.find_query.is_empty() { "0".into() } else { format!("{}/{}", if count == 0 { 0 } else { self.find_at + 1 }, count) }).monospace().size(9.5).color(p.faint));
                    if crate::kit::icon_button_sized(ui, crate::icons::X, "fechar busca", false, p, 22.0, 12.0).clicked() {
                        close_find = true;
                    }
                });
                let matches = text::find_all(&buf.text, &self.find_query);
                if (next || prev) && !matches.is_empty() {
                    let n = matches.len();
                    self.find_at = if next { (self.find_at + 1) % n } else { (self.find_at + n - 1) % n };
                    self.find_jump = Some(matches[self.find_at]);
                }
                if close_find {
                    self.find_open = false;
                    self.find_query.clear();
                }
            }
            ui.add_space(2.0);
            // real syntax tree: highlight, symbols, folds and syntax errors
            let lang = Lang::from_path(&buf.rel);
            let parsed = code_parse::parse(lang, &buf.text);
            let mut sym_jump: Option<(usize, usize)> = None;
            let mut expand_all = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.menu_button(
                    egui::RichText::new(format!("símbolos · {}", parsed.symbols.len()))
                        .size(9.5)
                        .color(p.faint),
                    |ui| {
                        if parsed.symbols.is_empty() {
                            ui.label(
                                egui::RichText::new("nenhum símbolo").size(10.0).color(p.faint),
                            );
                        }
                        for s in parsed.symbols.iter().take(80) {
                            let label = format!("{} · {}  {}", s.kind, s.name, s.line + 1);
                            if ui.add(egui::Button::new(label).frame(false)).clicked() {
                                let start =
                                    code_search::line_start_char(&buf.text, s.line + 1);
                                sym_jump = Some((start, start));
                                ui.close();
                            }
                        }
                    },
                );
                if parsed.has_error {
                    ui.label(
                        egui::RichText::new("· erro de sintaxe")
                            .size(9.5)
                            .color(p.error),
                    );
                }
                if !self.folded.is_empty() && crate::kit::quiet(ui, None, "expandir tudo", p).clicked() {
                    expand_all = true;
                }
            });
            if expand_all {
                self.folded.clear();
            }
            if let Some((s, e)) = sym_jump {
                self.find_jump = Some((s, e));
            }
            let pending_insert = self.lsp.ui(ui, root, Some(&rel), &buf.text, self.editor_id, p);

            let folded_now = self
                .folded
                .iter()
                .any(|l| parsed.folds.iter().any(|f| f.start_line == *l && f.end_line > *l));
            let orig_lines = buf.text.split('\n').count().max(1);
            let (view_text, line_map): (String, Vec<usize>) = if folded_now {
                code_parse::fold_text(&buf.text, &parsed.folds, &self.folded)
            } else {
                (buf.text.clone(), (0..orig_lines).collect())
            };
            let changed_orig = text::changed_lines(&buf.text, &buf.saved);
            let parsed_view = if folded_now {
                code_parse::parse(lang, &view_text)
            } else {
                parsed.clone()
            };
            let parsed_ref = if matches!(lang, Lang::Rust | Lang::Gd) && parsed_view.has_spans() {
                Some(&parsed_view)
            } else {
                None
            };
            let line_count = line_map.len().max(1);
            let digits = line_count.to_string().len().max(2);
            let numbers: String = (1..=line_count)
                .map(|i| format!("{i:>digits$}", digits = digits))
                .collect::<Vec<_>>()
                .join("\n");
            let changed: Vec<bool> = line_map
                .iter()
                .map(|&i| changed_orig.get(i).copied().unwrap_or(false))
                .collect();
            let fold_col: String = (0..line_map.len())
                .map(|i| {
                    let src = line_map[i];
                    let is_fold = parsed
                        .folds
                        .iter()
                        .any(|f| f.start_line == src && f.end_line > src);
                    if !is_fold {
                        " ".to_string()
                    } else if folded_now && self.folded.contains(&src) {
                        if i > 0 && line_map[i - 1] == src {
                            " ".to_string()
                        } else {
                            "▸".to_string()
                        }
                    } else {
                        "▾".to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            let max_chars = view_text.split('\n').map(|l| l.chars().count()).max().unwrap_or(0).min(400).max(40);
            let char_w = ui.fonts_mut(|f| f.layout_no_wrap("m".repeat(max_chars), egui::FontId::monospace(12.0), egui::Color32::WHITE).size().x);
            let editor_w = (char_w + 30.0).max(ui.available_width());
            let mut jump = self.find_jump.take();
            let mut new_id = None;
            let mut diff_job = egui::text::LayoutJob::default();
            let mono = egui::FontId::monospace(12.0);
            for (i, c) in changed.iter().enumerate() {
                diff_job.append(if *c { "▎" } else { " " }, 0.0, egui::TextFormat { font_id: mono.clone(), color: if *c { p.accent_strong } else { egui::Color32::TRANSPARENT }, ..Default::default() });
                if i + 1 < changed.len() {
                    diff_job.append("\n", 0.0, egui::TextFormat { font_id: mono.clone(), color: egui::Color32::TRANSPARENT, ..Default::default() });
                }
            }
            let editor_h = (ui.available_height() - if self.output.is_empty() { 0.0 } else { 112.0 } - if self.terminal.open { 176.0 } else { 0.0 }).max(100.0);
            let mut fold_toggle: Option<usize> = None;
            egui::ScrollArea::both().id_salt(("dev-code-scroll", self.active)).auto_shrink([false, false]).max_height(editor_h).show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(egui::Label::new(diff_job).selectable(false));
                    ui.add(egui::Label::new(egui::RichText::new(numbers).font(egui::FontId::monospace(12.0)).color(p.faint)).selectable(false));
                    if !parsed.folds.is_empty() {
                        let fr = ui.add(
                            egui::Label::new(egui::RichText::new(&fold_col).font(egui::FontId::monospace(12.0)).color(p.faint))
                                .selectable(false)
                                .sense(egui::Sense::click()),
                        );
                        if fr.clicked() {
                            if let Some(pos) = fr.interact_pointer_pos() {
                                let row_h = ui.fonts_mut(|f| f.row_height(&mono)).max(1.0);
                                let li = (((pos.y - fr.rect.top()) / row_h).floor() as usize)
                                    .min(line_map.len().saturating_sub(1));
                                fold_toggle = Some(line_map[li]);
                            }
                        }
                    }
                    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, _wrap: f32| {
                        let mut job = match parsed_ref {
                            Some(pp) => code_parse::highlight(pp, buf.as_str(), lang, p),
                            None => text::highlight(buf.as_str(), lang, p),
                        };
                        job.wrap.max_width = f32::INFINITY;
                        ui.fonts_mut(|f| f.layout_job(job))
                    };
                    if folded_now {
                        let mut view_mut = view_text.clone();
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut view_mut)
                                .code_editor()
                                .interactive(false)
                                .frame(egui::Frame::NONE)
                                .id_salt("dev-code-editor")
                                .desired_width(editor_w)
                                .desired_rows(line_count)
                                .layouter(&mut layouter),
                        );
                        new_id = Some(resp.id);
                    } else {
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut self.buffers[self.active].text)
                                .code_editor()
                                .frame(egui::Frame::NONE)
                                .id_salt("dev-code-editor")
                                .desired_width(editor_w)
                                .desired_rows(line_count)
                                .layouter(&mut layouter),
                        );
                        if resp.changed() {
                            self.buffers[self.active].observe();
                        }
                        new_id = Some(resp.id);
                    }
                });
            });
            if let Some(src) = fold_toggle {
                if parsed.folds.iter().any(|f| f.start_line == src && f.end_line > src) && !self.folded.remove(&src) {
                    self.folded.insert(src);
                }
            }
            if let Some(id) = new_id {
                self.editor_id = Some(id);
            }
            if let Some((s, e)) = jump.take() {
                if let Some(id) = new_id.or(self.editor_id) {
                    let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
                    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(s), egui::text::CCursor::new(e))));
                    state.store(ui.ctx(), id);
                    ui.ctx().memory_mut(|m| m.request_focus(id));
                }
            }
            if !self.output.is_empty() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("saída").font(crate::kit::medium(10.5)).color(p.text));
                    if crate::kit::quiet(ui, Some(crate::icons::TRASH_2), "limpar", p).clicked() {
                        self.output.clear();
                    }
                });
                egui::ScrollArea::vertical().id_salt("dev-code-out").stick_to_bottom(true).max_height(96.0).show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&self.output).monospace().size(10.0).color(p.muted)).wrap());
                });
            }
            if let Some(ins) = pending_insert {
                if let Some(b) = self.buffers.get_mut(self.active) {
                    let byte = b.text.char_indices().nth(ins.at).map(|(i, _)| i).unwrap_or(b.text.len());
                    b.text.insert_str(byte, &ins.text);
                    b.observe();
                    let end = ins.at + ins.text.chars().count();
                    self.find_jump = Some((ins.at, end));
                }
            }
            let dir = self.base(root).to_path_buf();
            if self.terminal.open {
                self.terminal.ui(ui, &dir, p);
            }
        });

        if self.palette_open {
            self.palette_ui(ui.ctx(), root, p);
        }
    }

    fn palette_ui(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        #[derive(Clone)]
        enum Act {
            Save,
            Open(String),
            OpenFolder,
            Mode(Mode),
            Run,
            Stop,
            CloseTab,
            SaveScene,
            NewScript,
            Search,
            Terminal,
        }
        let mut entries: Vec<(String, Act)> = vec![
            ("salvar arquivo".into(), Act::Save),
            ("abrir pasta do projeto…".into(), Act::OpenFolder),
            ("rodar o jogo".into(), Act::Run),
            ("parar a execução".into(), Act::Stop),
            ("fechar a aba".into(), Act::CloseTab),
            ("salvar a cena do jogo".into(), Act::SaveScene),
            ("novo script do nó selecionado".into(), Act::NewScript),
            ("busca global no projeto".into(), Act::Search),
            ("terminal integrado".into(), Act::Terminal),
            ("ir para o modo jogo".into(), Act::Mode(Mode::Jogo)),
            ("ir para o modo código".into(), Act::Mode(Mode::Codigo)),
            ("ir para o modo placa".into(), Act::Mode(Mode::Placa)),
            ("ir para o modo motor (cidade cinemática)".into(), Act::Mode(Mode::Motor)),
        ];
        for f in self.files.iter().take(120) {
            entries.push((format!("abrir · {f}"), Act::Open(f.clone())));
        }
        let mut chosen: Option<Act> = None;
        let mut close = false;
        egui::Window::new("comandos")
            .id(egui::Id::unique("dev-palette"))
            .anchor(egui::Align2::CENTER_TOP, [0.0, 64.0])
            .fixed_size([540.0, 380.0])
            .title_bar(false)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .stroke(egui::Stroke::new(1.0_f32, p.border_strong))
                    .corner_radius(10.0)
                    .inner_margin(10.0),
            )
            .show(ctx, |ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.palette_query)
                        .hint_text("comando ou arquivo…")
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Monospace),
                );
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                if r.changed() {
                    self.palette_sel = 0;
                }
                const IDLE_MAX: usize = 7;
                let q = self.palette_query.trim().to_lowercase();
                let (filtered, total): (Vec<(String, Act)>, usize) = if q.is_empty() {
                    let mut idle: Vec<(String, Act)> = vec![
                        ("salvar arquivo".into(), Act::Save),
                        ("rodar o jogo".into(), Act::Run),
                        ("busca global no projeto".into(), Act::Search),
                        ("terminal integrado".into(), Act::Terminal),
                        ("abrir pasta do projeto…".into(), Act::OpenFolder),
                    ];
                    for (label, act) in &entries {
                        if idle.len() >= IDLE_MAX {
                            break;
                        }
                        if label.starts_with("abrir · ") {
                            idle.push((label.clone(), act.clone()));
                        }
                    }
                    for (label, act) in &entries {
                        if idle.len() >= IDLE_MAX {
                            break;
                        }
                        if idle.iter().any(|(l, _)| l == label) {
                            continue;
                        }
                        idle.push((label.clone(), act.clone()));
                    }
                    (idle, entries.len())
                } else {
                    let list: Vec<(String, Act)> = entries
                        .iter()
                        .filter(|(label, _)| label.to_lowercase().contains(&q))
                        .map(|(label, act)| (label.clone(), act.clone()))
                        .collect();
                    let n = list.len();
                    (list, n)
                };
                let len = filtered.len().min(60);
                if len == 0 {
                    self.palette_sel = 0;
                } else if self.palette_sel >= len {
                    self.palette_sel = len - 1;
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
                if !close && len > 0 {
                    let mut delta: i64 = 0;
                    ui.input(|i| {
                        if i.key_pressed(egui::Key::ArrowDown) {
                            delta += 1;
                        }
                        if i.key_pressed(egui::Key::ArrowUp) {
                            delta -= 1;
                        }
                        if i.key_pressed(egui::Key::PageDown) {
                            delta += 5;
                        }
                        if i.key_pressed(egui::Key::PageUp) {
                            delta -= 5;
                        }
                    });
                    if delta != 0 {
                        let n = len as i64;
                        self.palette_sel =
                            (((self.palette_sel as i64 + delta) % n + n) % n) as usize;
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        chosen = filtered.get(self.palette_sel).map(|(_, act)| act.clone());
                    }
                }
                ui.add_space(6.0);
                crate::kit::hairline(ui, p);
                let scroll_h = (ui.available_height() - 22.0).max(60.0);
                egui::ScrollArea::vertical()
                    .id_salt("dev-palette-list")
                    .max_height(scroll_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (i, (label, act)) in filtered.iter().take(len).enumerate() {
                            let selected = i == self.palette_sel;
                            let row = crate::kit::Row::new(label).selected(selected).show(ui, p);
                            if selected && !ui.clip_rect().contains(row.rect.center()) {
                                row.scroll_to_me(Some(egui::Align::Center));
                            }
                            if row.clicked() {
                                chosen = Some(act.clone());
                            }
                        }
                        if filtered.is_empty() {
                            ui.label(
                                egui::RichText::new("nada com esse nome")
                                    .size(11.0)
                                    .color(p.faint),
                            );
                        }
                        if total > filtered.len() {
                            ui.label(
                                egui::RichText::new(format!(
                                    "mais {} — digite para filtrar",
                                    total - filtered.len()
                                ))
                                .size(10.5)
                                .color(p.faint),
                            );
                        }
                    });
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new("↑↓ navegar · ↵ executar · esc fechar")
                        .size(10.0)
                        .color(p.faint),
                );
            });
        if close {
            self.palette_open = false;
        }
        let Some(act) = chosen else { return };
        self.palette_open = false;
        match act {
            Act::Save => {
                self.save_active(root);
            }
            Act::Open(rel) => self.open_file(root, &rel),
            Act::OpenFolder => {
                if let Some(dir) = rfd::FileDialog::new()
                    .set_title("Abrir pasta do projeto")
                    .pick_folder()
                {
                    self.folder = Some(dir);
                    self.folder_from_env = false;
                    self.files.clear();
                    self.buffers.clear();
                    self.active = 0;
                    self.list_files();
                    self.save(root);
                }
            }
            Act::Mode(m) => {
                self.mode = m;
                self.save(root);
            }
            Act::Run => self.run_game(root),
            Act::Stop => self.stop(),
            Act::CloseTab => self.close_active(),
            Act::SaveScene => self.save_scene(root),
            Act::NewScript => {
                if let Some(id) = self.scene.selected_or_first(self.sel_node) {
                    self.new_node_script(root, id);
                }
            }
            Act::Search => {
                self.code_search.open = true;
            }
            Act::Terminal => {
                self.terminal.open = !self.terminal.open;
            }
        }
    }

    // ── placa ───────────────────────────────────────────────────────────

    fn placa(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let mut sim = false;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            let items = [("", "esquema"), ("", "placa"), ("", "biblioteca")];
            if let Some(i) = crate::kit::tabs(ui, &items, self.placa_view.index(), p) {
                self.placa_view = PlacaView::from_index(i);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::kit::quiet(ui, Some(crate::icons::SIGMA), "simulação dc", p).clicked() {
                    sim = true;
                }
                if let Some(s) = &self.status {
                    ui.label(egui::RichText::new(s).size(9.5).color(p.faint));
                }
            });
        });
        crate::kit::hairline(ui, p);
        if sim {
            self.placa_view = PlacaView::Sim;
        }
        match self.placa_view {
            PlacaView::Esquema => self.schematic(ui, root, p),
            PlacaView::Placa => self.board(ui, root, p),
            PlacaView::Biblioteca => self.library(ui, root, p),
            PlacaView::Sim => {
                ui.horizontal(|ui| {
                    if crate::kit::quiet(ui, Some(crate::icons::CHEVRON_LEFT), "voltar à placa", p)
                        .clicked()
                    {
                        self.placa_view = PlacaView::Placa;
                    }
                    crate::studios::chrome::panel_head(
                        ui,
                        Some(crate::icons::SIGMA),
                        "simulação dc",
                        p,
                    );
                });
                crate::kit::hairline(ui, p);
                self.sim(ui, root, p);
            }
        }
    }

    fn library(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let mut place: Option<(Symbol, String)> = None;
        let mut foot: Option<String> = None;
        let syms = board_lib::symbol_views(&self.user_library);
        let lib_fps = board_lib::footprint_views(&self.user_library);
        egui::ScrollArea::vertical()
            .id_salt("dev-library")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    crate::studios::chrome::panel_head(
                        ui,
                        Some(crate::icons::LIBRARY),
                        "biblioteca kicad",
                        p,
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} símbolos · {} pegadas",
                                syms.len(),
                                lib_fps.len()
                            ))
                            .monospace()
                            .size(9.5)
                            .color(p.faint),
                        );
                    });
                });
                ui.add_space(3.0);
                crate::kit::search_field(ui, &mut self.library_query, "buscar símbolo ou pegada", p);
                ui.add_space(6.0);

                crate::kit::section(ui, "símbolos", p);
                ui.label(
                    egui::RichText::new(
                        "clique para inserir no esquema e salvar em Dev/esquema.json.",
                    )
                    .size(10.0)
                    .color(p.faint),
                );
                ui.add_space(3.0);
                let q = self.library_query.clone();
                ui.horizontal_wrapped(|ui| {
                    for entry in &syms {
                        if !library_match(&q, &entry.name, &entry.tags) {
                            continue;
                        }
                        let (rect, r) =
                            ui.allocate_exact_size(egui::vec2(140.0, 100.0), egui::Sense::click());
                        let fill = if r.hovered() { p.bg_hover } else { p.bg_secondary };
                        ui.painter().rect(
                            rect,
                            7.0,
                            fill,
                            egui::Stroke::new(
                                1.0_f32,
                                if r.hovered() { p.border_strong } else { p.border },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        let comp = Comp {
                            reference: entry.symbol.label().into(),
                            value: entry.value.clone(),
                            symbol: entry.symbol,
                            x: 60.0,
                            y: 40.0,
                            rotation: 0,
                        };
                        draw_symbol(ui.painter(), &comp, rect.shrink(12.0), 2.0, p.text);
                        ui.painter().text(
                            rect.center_bottom() - egui::vec2(0.0, 9.0),
                            egui::Align2::CENTER_BOTTOM,
                            format!("{} · {}", entry.name, entry.symbol.label()),
                            egui::FontId::monospace(9.5),
                            p.muted,
                        );
                        if r.clicked() {
                            place = Some((entry.symbol, entry.value.clone()));
                        }
                        r.on_hover_text(format!("colocar {} no esquema", entry.name));
                    }
                    if !syms
                        .iter()
                        .any(|e| library_match(&q, &e.name, &e.tags))
                    {
                        ui.label(
                            egui::RichText::new("nenhum símbolo com esse nome.")
                                .size(10.5)
                                .color(p.faint),
                        );
                    }
                });

                ui.add_space(8.0);
                crate::kit::section(ui, "pegadas", p);
                ui.label(
                    egui::RichText::new(
                        "clique para inserir na placa e salvar em Dev/placa.json.",
                    )
                    .size(10.0)
                    .color(p.faint),
                );
                ui.add_space(3.0);
                ui.horizontal_wrapped(|ui| {
                    let q = self.library_query.clone();
                    for entry in &lib_fps {
                        if !library_match(&q, &entry.name, &entry.tags) {
                            continue;
                        }
                        let (rect, r) =
                            ui.allocate_exact_size(egui::vec2(156.0, 78.0), egui::Sense::click());
                        let fill = if r.hovered() { p.bg_hover } else { p.bg_secondary };
                        ui.painter().rect(
                            rect,
                            7.0,
                            fill,
                            egui::Stroke::new(
                                1.0_f32,
                                if r.hovered() { p.border_strong } else { p.border },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        // a little top view of the pad layout
                        let draw = rect.shrink2(egui::vec2(18.0, 20.0));
                        let cx = draw.center().x;
                        let cy = draw.center().y - 5.0;
                        let scale = (draw.width() / 12.0).min(draw.height() / 10.0).max(1.0);
                        for pad in &entry.pads {
                            let c = egui::pos2(cx + pad.x * scale, cy + pad.y * scale);
                            let sz = egui::vec2(pad.w.max(0.6) * scale, pad.h.max(0.6) * scale);
                            let pr = egui::Rect::from_center_size(c, sz);
                            if pad.round {
                                ui.painter().circle_filled(pr.center(), sz.x.min(sz.y) / 2.0, p.accent);
                            } else {
                                ui.painter().rect_filled(pr, 1.0, p.accent);
                            }
                        }
                        ui.painter().text(
                            rect.center_bottom() - egui::vec2(0.0, 8.0),
                            egui::Align2::CENTER_BOTTOM,
                            format!("{} · {} pads", entry.name, entry.pads.len()),
                            egui::FontId::monospace(9.5),
                            p.muted,
                        );
                        if r.clicked() {
                            foot = Some(entry.name.clone());
                        }
                        r.on_hover_text(format!("inserir {} na placa", entry.name));
                    }
                    if !lib_fps
                        .iter()
                        .any(|e| library_match(&q, &e.name, &e.tags))
                    {
                        ui.label(
                            egui::RichText::new("nenhuma pegada com esse nome.")
                                .size(10.5)
                                .color(p.faint),
                        );
                    }
                });

                ui.add_space(8.0);
                crate::kit::section(ui, "minha biblioteca", p);
                ui.label(
                    egui::RichText::new(format!(
                        "{} símbolos e {} pegadas próprios em {}",
                        self.user_library.symbols.len(),
                        self.user_library.footprints.len(),
                        board_lib::UserLibrary::REL
                    ))
                    .size(10.0)
                    .color(p.faint),
                );
                ui.horizontal_wrapped(|ui| {
                    let mut changed = false;
                    if crate::kit::quiet(ui, Some(crate::icons::PLUS), "pegada 2p", p).clicked() {
                        let fp = board_lib::CustomFootprint {
                            name: "MINHA-2P".into(),
                            prefix: "J".into(),
                            tags: "minha custom conector 2 pinos".into(),
                            pads: vec![
                                board_lib::PadSpec { x: -1.27, y: 0.0, w: 1.6, h: 1.6, round: true },
                                board_lib::PadSpec { x: 1.27, y: 0.0, w: 1.6, h: 1.6, round: true },
                            ],
                        };
                        match self.user_library.add_footprint(fp) {
                            Ok(()) => {
                                changed = true;
                                self.status = Some("pegada MINHA-2P salva em Dev/biblioteca.json.".into());
                            }
                            Err(e) => self.status = Some(e),
                        }
                    }
                    if crate::kit::quiet(ui, Some(crate::icons::PLUS), "símbolo 10k", p).clicked() {
                        let sym = board_lib::CustomSymbol {
                            name: "resistor 10k".into(),
                            symbol: Symbol::Resistor,
                            tags: "meu resistor 10k".into(),
                            value: "10k".into(),
                        };
                        match self.user_library.add_symbol(sym) {
                            Ok(()) => {
                                changed = true;
                                self.status = Some("símbolo resistor 10k salvo em Dev/biblioteca.json.".into());
                            }
                            Err(e) => self.status = Some(e),
                        }
                    }
                    if changed {
                        match self.user_library.save(root) {
                            Ok(()) => {}
                            Err(e) => self.status = Some(e),
                        }
                    }
                });

                ui.add_space(8.0);
                crate::kit::section(ui, "pegadas na placa", p);
                let fps: Vec<(usize, String, String, usize)> = self
                    .pcb
                    .footprints
                    .iter()
                    .enumerate()
                    .map(|(i, f)| (i, f.reference.clone(), f.value.clone(), f.pads.len()))
                    .collect();
                if fps.is_empty() {
                    ui.label(
                        egui::RichText::new(
                            "a placa ainda não tem pegadas; atualize a partir do esquema.",
                        )
                        .size(10.5)
                        .color(p.faint),
                    );
                }
                for (i, reference, value, pads) in fps {
                    if crate::kit::Row::new(&format!("{reference} · {value}"))
                        .icon(crate::icons::COMPONENT)
                        .trailing(format!("{pads} pads"))
                        .selected(self.sel_fp == Some(i))
                        .show(ui, p)
                        .clicked()
                    {
                        self.sel_fp = Some(i);
                        self.placa_view = PlacaView::Placa;
                    }
                }
                ui.add_space(8.0);
                crate::kit::section(ui, "camadas", p);
                for (name, color, on) in [
                    (
                        "F.Cu",
                        egui::Color32::from_rgb(0xc9, 0xa2, 0x27),
                        self.show_top,
                    ),
                    (
                        "B.Cu",
                        egui::Color32::from_rgb(0x60, 0x90, 0xd0),
                        self.show_bottom,
                    ),
                    (
                        "F.SilkS",
                        egui::Color32::from_rgb(0xd9, 0xd4, 0xc5),
                        self.show_refs,
                    ),
                    ("Edge.Cuts", p.faint, self.show_grid),
                ] {
                    ui.horizontal(|ui| {
                        crate::studios::chrome::swatch(ui, color);
                        ui.label(egui::RichText::new(name).size(10.5).color(p.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::studios::chrome::eye(ui, on, p).clicked() {
                                match name {
                                    "F.Cu" => self.show_top = !self.show_top,
                                    "B.Cu" => self.show_bottom = !self.show_bottom,
                                    "F.SilkS" => self.show_refs = !self.show_refs,
                                    _ => self.show_grid = !self.show_grid,
                                }
                            }
                        });
                    });
                }
                ui.add_space(8.0);
                crate::kit::section(ui, "netlist e drc", p);
                let nets = self.schematic.netlist().nets.len();
                let (errors, warnings) = drc_summary(&self.drc);
                ui.label(
                    egui::RichText::new(format!(
                        "{nets} redes · DRC {errors} erros · {warnings} avisos"
                    ))
                    .monospace()
                    .size(10.0)
                    .color(p.muted),
                );
                if crate::kit::quiet(ui, Some(crate::icons::TRIANGLE_ALERT), "rodar DRC", p)
                    .clicked()
                {
                    self.drc();
                }
            });
        if let Some((sym, value)) = place {
            self.insert_library_symbol_value(root, sym, Some(value));
        }
        if let Some(name) = foot {
            self.insert_library_footprint(root, &name);
        }
    }

    fn sim(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("simulador spice")
                    .font(crate::kit::medium(13.0))
                    .color(p.text),
            );
            ui.label(
                egui::RichText::new(
                    "nó 0 é o terra; R em ohm, V em volt, I em ampère, C em farad, L em henry",
                )
                .size(11.0)
                .color(p.faint),
            );
        });
        ui.add_space(4.0);
        let mut export = false;
        let mut import = false;
        ui.horizontal_wrapped(|ui| {
            for mode in board_spice::SimMode::all() {
                if crate::kit::chip(ui, None, mode.label(), self.sim_setup.mode == mode, p)
                    .clicked()
                {
                    self.sim_setup.mode = mode;
                }
            }
            ui.separator();
            if crate::kit::quiet(ui, Some(crate::icons::DOWNLOAD), "exportar .cir", p).clicked() {
                export = true;
            }
            if crate::kit::quiet(ui, Some(crate::icons::UPLOAD), "abrir .cir", p).clicked() {
                import = true;
            }
        });
        ui.add_space(6.0);
        let mut remove = None;
        let max_node = self.circuit.nodes.saturating_sub(1);
        egui::Grid::new("circuit-parts")
            .num_columns(6)
            .spacing([10.0, 6.0])
            .striped(true)
            .show(ui, |ui| {
                ui.label(egui::RichText::new("componente").size(11.0).color(p.faint));
                ui.label(egui::RichText::new("nó A").size(11.0).color(p.faint));
                ui.label(egui::RichText::new("nó B").size(11.0).color(p.faint));
                ui.label(egui::RichText::new("controle").size(11.0).color(p.faint));
                ui.label(egui::RichText::new("valor").size(11.0).color(p.faint));
                ui.label("");
                ui.end_row();
                for (i, part) in self.circuit.parts.iter_mut().enumerate() {
                    let label = part.label();
                    egui::ComboBox::from_id_salt(("tipo", i))
                        .width(126.0)
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            for kind in Part::kinds() {
                                if ui.selectable_label(label == *kind, *kind).clicked() && label != *kind {
                                    let (a, b) = part.nodes();
                                    if let Some(np) = Part::from_kind(kind, a, b) {
                                        *part = np;
                                    }
                                }
                            }
                        });
                    let (mut a, mut b) = part.nodes();
                    let mut nodes_changed = false;
                    if ui
                        .add(egui::DragValue::new(&mut a).range(0..=max_node))
                        .changed()
                    {
                        nodes_changed = true;
                    }
                    if ui
                        .add(egui::DragValue::new(&mut b).range(0..=max_node))
                        .changed()
                    {
                        nodes_changed = true;
                    }
                    if nodes_changed {
                        part.set_nodes(a, b);
                    }
                    if let Some((mut ca, mut cb)) = part.control() {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut ca).range(0..=max_node));
                            ui.add(egui::DragValue::new(&mut cb).range(0..=max_node));
                        });
                        if part.control() != Some((ca, cb)) {
                            part.set_control(ca, cb);
                        }
                    } else {
                        ui.label(egui::RichText::new("—").size(10.0).color(p.faint));
                    }
                    let mut v = part.value();
                    let unit = part.unit();
                    let speed = match part {
                        Part::Resistor { .. } => 10.0,
                        Part::Corrente { .. } => 0.001,
                        Part::Capacitor { .. } => 1e-7,
                        Part::Indutor { .. } => 1e-4,
                        _ => 0.1,
                    };
                    if ui
                        .add(
                            egui::DragValue::new(&mut v)
                                .speed(speed)
                                .suffix(format!(" {unit}")),
                        )
                        .changed()
                    {
                        let v = if matches!(
                            part,
                            Part::Resistor { .. } | Part::Capacitor { .. } | Part::Indutor { .. }
                        ) {
                            v.max(1e-9)
                        } else {
                            v
                        };
                        part.set_value(v);
                    }
                    if ui.button("×").clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
        if let Some(i) = remove {
            self.circuit.parts.remove(i);
            self.solution = None;
            self.sim_lines.clear();
        }
        ui.horizontal_wrapped(|ui| {
            let n = self.circuit.nodes.max(2);
            for (label, part) in [
                ("resistor", Part::Resistor { a: 1, b: n - 1, ohms: 1000.0 }),
                ("fonte", Part::Fonte { a: 1, b: 0, volts: 5.0 }),
                ("corrente", Part::Corrente { a: 0, b: 1, amps: 0.001 }),
                ("capacitor", Part::Capacitor { a: 1, b: 0, farads: 1e-6 }),
                ("indutor", Part::Indutor { a: 1, b: 2.min(n - 1), henrys: 1e-3 }),
                (
                    "fonte controlada",
                    Part::FonteControlada { a: 2.min(n - 1), b: 0, volts_per_volt: 10.0, ca: 1, cb: 0 },
                ),
                (
                    "corrente controlada",
                    Part::FonteCorrenteControlada { a: 2.min(n - 1), b: 0, siemens: 0.01, ca: 1, cb: 0 },
                ),
            ] {
                if crate::kit::button(ui, Some(crate::icons::PLUS), label, p).clicked() {
                    self.circuit.parts.push(part);
                }
            }
            let mut nodes = self.circuit.nodes;
            if ui
                .add(egui::DragValue::new(&mut nodes).range(2..=16).prefix("nós "))
                .changed()
            {
                self.circuit.nodes = nodes;
            }
        });
        ui.add_space(4.0);
        match self.sim_setup.mode {
            board_spice::SimMode::Dc => {}
            board_spice::SimMode::Tran => {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("passo dt (s)").size(10.5).color(p.faint));
                    ui.add(
                        egui::DragValue::new(&mut self.sim_setup.dt)
                            .speed(1e-5)
                            .range(1e-9..=1.0),
                    );
                    ui.label(egui::RichText::new("passos").size(10.5).color(p.faint));
                    ui.add(egui::DragValue::new(&mut self.sim_setup.steps).range(1..=200_000));
                });
            }
            board_spice::SimMode::Sweep => {
                let names: Vec<String> = self
                    .circuit
                    .parts
                    .iter()
                    .enumerate()
                    .map(|(i, part)| format!("#{} {}", i + 1, part.label()))
                    .collect();
                let sel = names
                    .get(self.sim_setup.part)
                    .cloned()
                    .unwrap_or_else(|| "—".into());
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("sweep-part")
                        .width(150.0)
                        .selected_text(sel)
                        .show_ui(ui, |ui| {
                            for (i, name) in names.iter().enumerate() {
                                if ui.selectable_label(self.sim_setup.part == i, name).clicked() {
                                    self.sim_setup.part = i;
                                }
                            }
                        });
                    ui.label(egui::RichText::new("de").size(10.5).color(p.faint));
                    ui.add(egui::DragValue::new(&mut self.sim_setup.from).speed(0.1));
                    ui.label(egui::RichText::new("até").size(10.5).color(p.faint));
                    ui.add(egui::DragValue::new(&mut self.sim_setup.to).speed(0.1));
                    ui.label(egui::RichText::new("passo").size(10.5).color(p.faint));
                    ui.add(
                        egui::DragValue::new(&mut self.sim_setup.step)
                            .speed(0.05)
                            .range(1e-6..=1e6),
                    );
                });
            }
        }
        ui.horizontal(|ui| {
            if crate::kit::primary(ui, "calcular", p).clicked() {
                match board_spice::run(&self.circuit, &self.sim_setup) {
                    Ok(outcome) => {
                        self.circuit_error = None;
                        match outcome {
                            AnalysisResult::Dc(s) => {
                                self.solution = Some(s);
                                self.sim_lines.clear();
                            }
                            other => {
                                self.solution = None;
                                self.sim_lines = board_spice::summary_lines(&other);
                            }
                        }
                    }
                    Err(e) => {
                        self.circuit_error = Some(e);
                        self.solution = None;
                        self.sim_lines.clear();
                    }
                }
            }
        });
        if export {
            match board_spice::export_file(root, &self.circuit, &self.sim_setup) {
                Ok(rel) => self.status = Some(format!("netlist salva em {rel}")),
                Err(e) => self.status = Some(format!("não consegui exportar: {e}")),
            }
        }
        if import {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("SPICE netlist", &["cir", "sp", "net"])
                .pick_file()
            {
                match std::fs::read_to_string(&f)
                    .map_err(|e| e.to_string())
                    .and_then(|t| board_spice::import_text(&t))
                {
                    Ok(parsed) => {
                        board_spice::apply_directive(&mut self.sim_setup, &parsed);
                        self.circuit = parsed.circuit;
                        self.solution = None;
                        self.sim_lines.clear();
                        self.circuit_error = None;
                        self.status = Some(format!(
                            "netlist importada: {} componentes",
                            self.circuit.parts.len()
                        ));
                    }
                    Err(e) => self.circuit_error = Some(e),
                }
            }
        }
        if let Some(e) = &self.circuit_error {
            ui.label(egui::RichText::new(e).size(12.0).color(p.error));
        }
        if let Some(s) = &self.solution {
            ui.add_space(8.0);
            crate::kit::section(ui, "tensões nos nós", p);
            ui.horizontal_wrapped(|ui| {
                for (i, v) in s.volts.iter().enumerate() {
                    ui.label(
                        egui::RichText::new(format!("nó {i}: {v:.3} V"))
                            .monospace()
                            .size(12.0)
                            .color(p.text),
                    );
                    ui.add_space(12.0);
                }
            });
            ui.add_space(4.0);
            crate::kit::section(ui, "corrente e potência", p);
            for (i, part) in self.circuit.parts.iter().enumerate() {
                if let (Some(a), Some(w)) = (s.amps.get(i), s.watts.get(i)) {
                    let (na, nb) = part.nodes();
                    ui.label(
                        egui::RichText::new(format!(
                            "#{}  {}  {}→{}  {:.4} A  ·  {:.4} W",
                            i + 1,
                            part.label(),
                            na,
                            nb,
                            a,
                            w
                        ))
                        .monospace()
                        .size(11.5)
                        .color(p.muted),
                    );
                }
            }
        }
        if !self.sim_lines.is_empty() {
            ui.add_space(8.0);
            crate::kit::section(ui, "resultado", p);
            egui::ScrollArea::vertical()
                .id_salt("dev-sim-lines")
                .max_height(260.0)
                .show(ui, |ui| {
                    for line in &self.sim_lines {
                        ui.label(
                            egui::RichText::new(line)
                                .monospace()
                                .size(11.0)
                                .color(p.muted),
                        );
                    }
                });
        }
    }

    fn motor_ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        if self.motor.tx.is_none() {
            let found = self.motor.model.clone().or_else(|| find_model(root));
            if let Some(m) = found {
                start_motor(&mut self.motor, m);
            }
        }
        let mut frame = None;
        if let Some(rx) = &self.motor.rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    MotorMsg::Frame(w, h, px) => frame = Some((w, h, px)),
                    MotorMsg::Status(s) => self.motor.status = s,
                }
            }
        }
        if let Some((w, h, px)) = frame {
            let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &px);
            self.motor.tex = Some(ui.ctx().load_texture(
                "motor-preview",
                img,
                egui::TextureOptions::LINEAR,
            ));
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("motor 3d")
                    .font(crate::kit::medium(12.0))
                    .color(p.text),
            );
            ui.label(
                egui::RichText::new("fluidos estáveis, volume e rasterizador em cpu")
                    .size(10.0)
                    .color(p.faint),
            );
        });
        let mut cmd: Option<MotorCmd> = None;
        let mut open_model = false;
        let names: Vec<String> = self.motor_scene_names();
        ui.horizontal(|ui| {
            if crate::kit::button(ui, Some(crate::icons::FOLDER_OPEN), "abrir .glb", p).clicked() {
                open_model = true;
            }
            egui::ComboBox::from_id_salt("motor-scene")
                .width(150.0)
                .selected_text(names.get(self.motor.scene).cloned().unwrap_or_default())
                .show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        if ui.selectable_label(self.motor.scene == i, n).clicked() {
                            self.motor.scene = i;
                            cmd = Some(MotorCmd::Scene(i));
                        }
                    }
                });
            let label = if self.motor.playing {
                "pausar"
            } else {
                "tocar"
            };
            if crate::kit::button(ui, Some(crate::icons::PLAY), label, p).clicked() {
                self.motor.playing = !self.motor.playing;
                cmd = Some(MotorCmd::Play(self.motor.playing));
            }
            if crate::kit::primary(ui, "exportar filme", p).clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("andromeda-motor.mp4")
                    .add_filter("mp4", &["mp4"])
                    .save_file()
                {
                    cmd = Some(MotorCmd::Export(path));
                }
            }
        });
        if open_model {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("glTF", &["glb"])
                .pick_file()
            {
                self.motor.model = Some(path.clone());
                start_motor(&mut self.motor, path);
            }
        }
        if let Some(c) = cmd {
            if let Some(tx) = &self.motor.tx {
                let _ = tx.send(c);
            }
        }
        if !self.motor.status.is_empty() {
            ui.label(
                egui::RichText::new(&self.motor.status)
                    .size(10.5)
                    .color(p.faint),
            );
        }
        ui.add_space(2.0);
        let avail = ui.available_size();
        let (rect, _) = ui.allocate_exact_size(avail, egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 0.0, egui::Color32::from_rgb(0x10, 0x11, 0x14));
        if let Some(tex) = &self.motor.tex {
            let s = tex.resolution_vec2();
            let scale = (rect.width() / s.x).min(rect.height() / s.y);
            let size = egui::vec2(s.x * scale, s.y * scale);
            let dst = egui::Rect::from_center_size(rect.center(), size);
            ui.painter().image(
                tex.id(),
                dst,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            ui.painter().rect_stroke(
                dst,
                0.0,
                egui::Stroke::new(1.0_f32, p.border),
                egui::StrokeKind::Outside,
            );
        } else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "abra um .glb para a simulação",
                egui::FontId::proportional(12.0),
                p.faint,
            );
        }
    }

    fn assets(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(crate::kit::icon(crate::icons::SUN, 14.0).color(p.muted));
            ui.label(
                egui::RichText::new("luz de sprite")
                    .font(crate::kit::medium(12.0))
                    .color(p.text),
            );
            ui.label(
                egui::RichText::new("rim light e normal map")
                    .size(10.0)
                    .color(p.faint),
            );
        });
        let full = ui.available_rect_before_wrap();
        let left_w = (full.width() * 0.44).clamp(320.0, 430.0);
        let left = egui::Rect::from_min_max(full.min, egui::pos2(full.min.x + left_w, full.max.y));
        let right = egui::Rect::from_min_max(egui::pos2(left.max.x + 8.0, full.min.y), full.max);
        ui.painter().vline(
            left.max.x + 3.0,
            full.y_range(),
            egui::Stroke::new(1.0_f32, p.border),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("game-light")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.light
                        .ui(ui, p, root, crate::studios::light::Purpose::Game);
                });
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(right.shrink2(egui::vec2(6.0, 0.0))), |ui| {
            egui::ScrollArea::vertical().id_salt("game-shader").auto_shrink([false, false]).show(ui, |ui| {
                egui::CollapsingHeader::new("detalhes técnicos (GLSL)")
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if crate::kit::button(ui, Some(crate::icons::COPY), "copiar GLSL", p).clicked() {
                                ui.ctx().copy_text(techne_core::sprite_light::shader_glsl());
                                self.status = Some("shader copiado".into());
                            }
                            if crate::kit::button(ui, Some(crate::icons::SAVE), "salvar em modelos", p).clicked() {
                                let dir = root.join("Modelos");
                                let _ = std::fs::create_dir_all(&dir);
                                match std::fs::write(dir.join("rim-light.glsl"), techne_core::sprite_light::shader_glsl()) {
                                    Ok(()) => self.status = Some("Modelos/rim-light.glsl".into()),
                                    Err(e) => self.status = Some(e.to_string()),
                                }
                            }
                        });
                        ui.add_space(4.0);
                        let mut view = techne_core::sprite_light::shader_glsl();
                        ui.add(egui::TextEdit::multiline(&mut view).code_editor().interactive(false).desired_width(f32::INFINITY).desired_rows(16));
                        crate::kit::section(ui, "como usar", p);
                        ui.label(egui::RichText::new("1. o png do sprite sai com alfa; o normal map gerado usa opengl (verde para cima).\n2. no shader, u_light é a direção da luz em xy; u_behind é max(0, -light.z).\n3. um normal map directx precisa de u_flip_green = true.\n4. o mesmo efeito aparece no cinema, no inspetor da camada, como rim light.").size(10.0).color(p.muted));
                    });
            });
        });
    }

    fn schematic(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        if !ui.ctx().egui_wants_keyboard_input()
            && !ui.ctx().any_popup_open()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            if self.sch_tool != SchTool::Select {
                self.sch_tool = SchTool::Select;
                self.wire_start = None;
            } else {
                self.sel_comp = None;
            }
        }
        let mut save_tsch = false;
        let mut open_tsch = false;
        let mut export: Option<&str> = None;
        let mut update = false;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            crate::studios::chrome::menu(ui, "arquivo", p, |ui| {
                if crate::kit::menu_item(ui, crate::icons::SAVE, "salvar .tsch", p) {
                    save_tsch = true;
                    ui.close();
                }
                if crate::kit::menu_item(ui, crate::icons::FOLDER_OPEN, "abrir .tsch", p) {
                    open_tsch = true;
                    ui.close();
                }
                crate::kit::menu_sep(ui, p);
                if crate::kit::menu_item(ui, crate::icons::TABLE, "netlist csv (altium/proteus)", p)
                {
                    export = Some("csv");
                    ui.close();
                }
                if crate::kit::menu_item(ui, crate::icons::SIGMA, "netlist spice", p) {
                    export = Some("spice");
                    ui.close();
                }
            });
            crate::studios::chrome::menu(ui, "esquema", p, |ui| {
                if crate::kit::menu_item(
                    ui,
                    crate::icons::REFRESH_CW,
                    "atualizar placa a partir do esquema",
                    p,
                ) {
                    update = true;
                    ui.close();
                }
                if crate::kit::menu_item(ui, crate::icons::TRASH_2, "limpar fios", p) {
                    self.schematic.wires.clear();
                    ui.close();
                }
            });
            crate::studios::chrome::menu(ui, "ver", p, |ui| {
                if crate::kit::menu_item(ui, crate::icons::MAXIMIZE, "zoom 100%", p) {
                    self.sch_zoom = 1.0;
                    ui.close();
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                let counts = format!(
                    "{} comp · {} redes · {} fios",
                    self.schematic.comps.len(),
                    self.schematic.netlist().nets.len(),
                    self.schematic.wires.len()
                );
                if crate::kit::primary(ui, "atualizar placa", p)
                    .on_hover_text(counts)
                    .clicked()
                {
                    update = true;
                }
            });
        });
        crate::kit::hairline(ui, p);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(2.0);
            for &(sym, label) in SCH_QUICK_SYMBOLS {
                let on = self.sch_tool == SchTool::Place(sym);
                if crate::kit::chip(ui, Some(crate::icons::COMPONENT), label, on, p).clicked() {
                    self.sch_tool = if on {
                        SchTool::Select
                    } else {
                        SchTool::Place(sym)
                    };
                }
            }
            glyph_menu(ui, crate::icons::ELLIPSIS, "mais símbolos…", p, |ui| {
                for &(sym, label) in SCH_QUICK_SYMBOLS.iter().chain(SCH_MORE_SYMBOLS.iter()) {
                    if crate::kit::menu_item(ui, crate::icons::COMPONENT, label, p) {
                        self.sch_tool = SchTool::Place(sym);
                    }
                }
            });
            ui.separator();
            ui.label(egui::RichText::new("rótulo").size(10.0).color(p.faint));
            ui.add(
                egui::TextEdit::singleline(&mut self.label_text)
                    .hint_text("GND")
                    .desired_width(64.0),
            );
            if crate::kit::quiet(ui, Some(crate::icons::PLUS), "colocar", p).clicked() {
                let text = self.label_text.trim().to_string();
                if !text.is_empty() {
                    self.schematic.labels.push(Label {
                        text: text.clone(),
                        x: 50.0,
                        y: 50.0,
                    });
                    self.label_text.clear();
                    self.status = Some(format!(
                        "rótulo {text} posto no centro; arraste-o se quiser."
                    ));
                }
            }
        });
        crate::kit::hairline(ui, p);
        if save_tsch {
            let content = serde_json::to_value(&self.schematic).unwrap_or_default();
            let mut pkg = Package::new(NativeKind::Schematic, "esquema", content);
            pkg = pkg.with_source("Dev/esquema.tsch");
            match write_atomic_bytes(&root.join("Dev/esquema.tsch"), &pkg.to_bytes()) {
                Ok(()) => self.status = Some("salvo em Dev/esquema.tsch".into()),
                Err(e) => self.status = Some(e.to_string()),
            }
        }
        if open_tsch {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("Techne esquema", &["tsch"])
                .pick_file()
            {
                match Package::load(&f).and_then(|p| {
                    serde_json::from_value::<Schematic>(p.content).map_err(|e| e.to_string())
                }) {
                    Ok(s) => {
                        self.schematic = s;
                        self.sel_comp = None;
                        self.status = Some(format!("aberto: {}", f.display()));
                    }
                    Err(e) => self.status = Some(e),
                }
            }
        }
        if let Some(k) = export {
            let (rel, text) = if k == "csv" {
                ("Dev/netlist.csv", self.schematic.to_csv())
            } else {
                ("Dev/esquema.cir", self.schematic.to_spice())
            };
            match write_atomic(&root.join(rel), &text) {
                Ok(()) => self.status = Some(format!("salvo em {rel}")),
                Err(e) => self.status = Some(e.to_string()),
            }
        }
        if update {
            self.update_pcb();
            self.save(root);
            self.status = Some("placa atualizada a partir do esquema.".into());
        }

        let full = fill_rect(ui);
        let status_h = 20.0;
        let body = egui::Rect::from_min_max(
            full.min,
            egui::pos2(full.max.x, (full.max.y - status_h).max(full.min.y + 120.0)),
        );
        let rail_w = 34.0;
        let side_w = 236.0;
        let rail = egui::Rect::from_min_max(body.min, egui::pos2(body.min.x + rail_w, body.max.y));
        let side = egui::Rect::from_min_max(egui::pos2(body.max.x - side_w, body.min.y), body.max);
        let canvas = egui::Rect::from_min_max(
            egui::pos2(rail.max.x + 4.0, body.min.y),
            egui::pos2(side.min.x - 6.0, body.max.y),
        );
        ui.painter().vline(
            rail.max.x + 2.0,
            body.y_range(),
            egui::Stroke::new(1.0_f32, p.border),
        );
        ui.painter().vline(
            side.min.x - 3.0,
            body.y_range(),
            egui::Stroke::new(1.0_f32, p.border),
        );
        let active = match self.sch_tool {
            SchTool::Select => 0,
            SchTool::Wire => 1,
            SchTool::Rotate => 2,
            SchTool::Delete => 3,
            SchTool::Place(_) => 0,
        };
        let mut rail_click = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(rail), |ui| {
            rail_click = crate::studios::chrome::tool_rail(
                ui,
                &[
                    (crate::icons::MOUSE_POINTER_2, "selecionar"),
                    (crate::icons::SPLINE, "fio"),
                    (crate::icons::ROTATE_CW, "girar"),
                    (crate::icons::TRASH_2, "apagar"),
                ],
                Some(active),
                p,
            );
        });
        if let Some(i) = rail_click {
            self.sch_tool = match i {
                1 => SchTool::Wire,
                2 => SchTool::Rotate,
                3 => SchTool::Delete,
                _ => SchTool::Select,
            };
        }

        ui.painter().rect_filled(canvas, 4.0, p.code_bg);
        if self.show_grid {
            let s = sch_scale(canvas, self.sch_zoom);
            let grid =
                egui::Color32::from_rgba_unmultiplied(p.faint.r(), p.faint.g(), p.faint.b(), 46);
            let o = sch_origin(canvas, s);
            let mut x = 0.0;
            while x <= 120.0 {
                let gx = o.x + x * s;
                ui.painter()
                    .vline(gx, canvas.y_range(), egui::Stroke::new(0.6_f32, grid));
                x += 2.5;
            }
            let mut y = 0.0;
            while y <= 80.0 {
                let gy = o.y + y * s;
                ui.painter()
                    .hline(canvas.x_range(), gy, egui::Stroke::new(0.6_f32, grid));
                y += 2.5;
            }
        }
        for w in &self.schematic.wires {
            let a = sch_to_screen(w.a.0, w.a.1, canvas, self.sch_zoom);
            let b = sch_to_screen(w.b.0, w.b.1, canvas, self.sch_zoom);
            ui.painter().line_segment(
                [a, b],
                egui::Stroke::new(1.4_f32, egui::Color32::from_rgb(0x7f, 0xa8, 0x92)),
            );
        }
        for (i, c) in self.schematic.comps.iter().enumerate() {
            let sel = self.sel_comp == Some(i);
            draw_symbol(
                ui.painter(),
                c,
                canvas,
                self.sch_zoom,
                if sel { p.accent_strong } else { p.text },
            );
            let center = sch_to_screen(c.x, c.y, canvas, self.sch_zoom);
            let off = 5.0 * sch_scale(canvas, self.sch_zoom) + 4.0;
            let color = if sel { p.accent_strong } else { p.muted };
            match c.symbol {
                Symbol::Ground => {
                    ui.painter().text(
                        center + egui::vec2(0.0, off),
                        egui::Align2::CENTER_TOP,
                        &c.reference,
                        egui::FontId::proportional(9.0),
                        color,
                    );
                }
                _ => {
                    ui.painter().text(
                        center - egui::vec2(0.0, off),
                        egui::Align2::CENTER_BOTTOM,
                        &c.reference,
                        egui::FontId::proportional(9.0),
                        color,
                    );
                    if !c.value.is_empty() {
                        ui.painter().text(
                            center + egui::vec2(0.0, off),
                            egui::Align2::CENTER_TOP,
                            &c.value,
                            egui::FontId::proportional(9.0),
                            color,
                        );
                    }
                }
            }
        }
        for l in &self.schematic.labels {
            let pos = sch_to_screen(l.x, l.y, canvas, self.sch_zoom);
            ui.painter().text(
                pos + egui::vec2(7.0, -7.0),
                egui::Align2::LEFT_BOTTOM,
                &l.text,
                egui::FontId::monospace(9.0),
                p.accent,
            );
        }
        if let Some(a) = self.wire_start {
            let pa = sch_to_screen(a.0, a.1, canvas, self.sch_zoom);
            if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
                ui.painter()
                    .line_segment([pa, pos], egui::Stroke::new(1.0_f32, p.accent_strong));
            }
        }

        let resp = ui.interact(
            canvas,
            egui::Id::unique("dev-schematic"),
            egui::Sense::click_and_drag(),
        );
        let mut cursor_mm = None;
        if let Some(pos) = resp.interact_pointer_pos() {
            let (mx, my) = sch_to_mm(pos, canvas, self.sch_zoom);
            let (sx, sy) = (snap(mx, 2.5), snap(my, 2.5));
            cursor_mm = Some((sx, sy));
            match self.sch_tool {
                SchTool::Select => {
                    if resp.clicked() {
                        let mut best = None;
                        for (i, c) in self.schematic.comps.iter().enumerate() {
                            let d = ((c.x - mx).powi(2) + (c.y - my).powi(2)).sqrt();
                            if d < 9.0 && best.is_none_or(|(bd, _): (f32, usize)| d < bd) {
                                best = Some((d, i));
                            }
                        }
                        self.sel_comp = best.map(|(_, i)| i);
                    }
                    if resp.drag_started() {
                        let mut best: Option<(f32, usize)> = None;
                        for (i, c) in self.schematic.comps.iter().enumerate() {
                            let d = ((c.x - mx).powi(2) + (c.y - my).powi(2)).sqrt();
                            if d < 9.0 && best.is_none_or(|(bd, _)| d < bd) {
                                best = Some((d, i));
                            }
                        }
                        if let Some((_, i)) = best {
                            self.sel_comp = Some(i);
                        }
                        if let Some(i) = self.sel_comp {
                            let (ox, oy) = (self.schematic.comps[i].x, self.schematic.comps[i].y);
                            self.drag_comp = Some((i, pos, ox, oy));
                        }
                    }
                    if resp.dragged() {
                        if let Some((i, start, ox, oy)) = &self.drag_comp {
                            let d = pos - *start;
                            let s = sch_scale(canvas, self.sch_zoom);
                            if let Some(c) = self.schematic.comps.get_mut(*i) {
                                c.x = snap(*ox + d.x / s, 1.25);
                                c.y = snap(*oy + d.y / s, 1.25);
                            }
                        }
                    }
                    if resp.drag_stopped() {
                        self.drag_comp = None;
                    }
                }
                SchTool::Place(symbol) => {
                    if resp.clicked() {
                        let i = self.schematic.add(symbol, sx, sy);
                        self.sel_comp = Some(i);
                    }
                }
                SchTool::Wire => {
                    if resp.clicked() {
                        match self.wire_start {
                            None => self.wire_start = Some((sx, sy)),
                            Some(a) => {
                                self.schematic.wires.push(Wire { a, b: (sx, sy) });
                                self.wire_start = Some((sx, sy));
                            }
                        }
                    }
                    if resp.secondary_clicked() {
                        self.wire_start = None;
                    }
                }
                SchTool::Rotate => {
                    if resp.clicked() {
                        let mut best: Option<(f32, usize)> = None;
                        for (i, c) in self.schematic.comps.iter().enumerate() {
                            let d = ((c.x - mx).powi(2) + (c.y - my).powi(2)).sqrt();
                            if d < 9.0 && best.is_none_or(|(bd, _)| d < bd) {
                                best = Some((d, i));
                            }
                        }
                        let target = best.map(|(_, i)| i).or(self.sel_comp);
                        if let Some(i) = target {
                            self.sel_comp = Some(i);
                            if let Some(c) = self.schematic.comps.get_mut(i) {
                                c.rotation = (c.rotation + 90) % 360;
                            }
                        }
                    }
                }
                SchTool::Delete => {
                    if resp.clicked() {
                        let mut best: Option<(f32, usize)> = None;
                        for (i, c) in self.schematic.comps.iter().enumerate() {
                            let d = ((c.x - mx).powi(2) + (c.y - my).powi(2)).sqrt();
                            if d < 9.0 && best.is_none_or(|(bd, _)| d < bd) {
                                best = Some((d, i));
                            }
                        }
                        if let Some((_, i)) = best {
                            self.schematic.comps.remove(i);
                            self.sel_comp = None;
                        } else {
                            let mut wi = None;
                            for (i, w) in self.schematic.wires.iter().enumerate() {
                                if dist_seg((mx, my), w.a, w.b) < 1.5 {
                                    wi = Some(i);
                                    break;
                                }
                            }
                            if let Some(i) = wi {
                                self.schematic.wires.remove(i);
                            }
                        }
                    }
                }
            }
        }
        let hint = match self.sch_tool {
            SchTool::Select => "selecionar · arraste para mover",
            SchTool::Place(_) => "clique para colocar o componente",
            SchTool::Wire => "clique nos pontos do fio · direito termina",
            SchTool::Rotate => "clique num componente para girar 90°",
            SchTool::Delete => "clique num componente ou fio para apagar",
        };
        let srect =
            egui::Rect::from_min_max(egui::pos2(full.min.x, full.max.y - status_h), full.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(srect), |ui| {
            let left = cursor_mm
                .map(|(x, y)| format!("x {x:7.2}  y {y:7.2} mm · grade 2,5 mm"))
                .unwrap_or_else(|| "x —  y — mm · grade 2,5 mm".into());
            crate::studios::chrome::status_bar(ui, &left, &format!("esquema · {hint}"), p);
        });

        ui.scope_builder(egui::UiBuilder::new().max_rect(side.shrink2(egui::vec2(2.0, 6.0))), |ui| {
            crate::studios::chrome::panel_head(ui, Some(crate::icons::TARGET), "propriedades", p);
            if let Some(i) = self.sel_comp {
                if let Some(c) = self.schematic.comps.get_mut(i) {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("ref").size(10.0).color(p.faint));
                        ui.add(egui::TextEdit::singleline(&mut c.reference).desired_width(56.0));
                    });
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("valor").size(10.0).color(p.faint));
                        ui.add(egui::TextEdit::singleline(&mut c.value).desired_width(84.0));
                    });
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("x").size(10.0).color(p.faint));
                        ui.add(egui::DragValue::new(&mut c.x).speed(0.5));
                        ui.label(egui::RichText::new("y").size(10.0).color(p.faint));
                        ui.add(egui::DragValue::new(&mut c.y).speed(0.5));
                        if crate::kit::quiet(ui, Some(crate::icons::ROTATE_CW), "90°", p).clicked() {
                            c.rotation = (c.rotation + 90) % 360;
                        }
                    });
                }
            } else {
                ui.label(egui::RichText::new("escolha um componente no esquema").size(10.5).color(p.faint));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                crate::studios::chrome::panel_head(ui, Some(crate::icons::NETWORK), "netlist", p);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("{}", self.schematic.netlist().nets.len())).monospace().size(9.5).color(p.faint));
                });
            });
            egui::ScrollArea::vertical().id_salt("dev-nets").max_height((ui.available_height() - 70.0).max(80.0)).show(ui, |ui| {
                for n in self.schematic.netlist().nets {
                    let pins = n.pins.iter().map(|(r, p)| format!("{r}.{p}")).collect::<Vec<_>>().join(", ");
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(&n.name).size(10.5).color(if n.name == "GND" { p.muted } else { p.text }));
                        ui.label(egui::RichText::new(pins).monospace().size(9.0).color(p.faint));
                    });
                }
                if self.schematic.labels.is_empty() {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("um rótulo (GND, VCC) liga fios e pinos pelo nome, como no KiCad.").size(9.5).color(p.faint));
                }
            });
            ui.add(egui::Slider::new(&mut self.sch_zoom, 0.5..=2.5).text("zoom"));
            if let Some(s) = &self.status {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(s).size(9.5).color(p.faint));
            }
        });
    }

    fn board(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        if !ui.ctx().egui_wants_keyboard_input()
            && !ui.ctx().any_popup_open()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            if self.pcb_tool != PcbTool::Select {
                self.pcb_tool = PcbTool::Select;
                self.route_start = None;
            } else {
                self.sel_fp = None;
                self.sel_track = None;
                self.sel_pad = None;
            }
        }
        if !ui.ctx().egui_wants_keyboard_input() {
            let mut undo = false;
            let mut redo = false;
            ui.input_mut(|i| {
                let shift_cmd = egui::Modifiers { command: true, shift: true, ..Default::default() };
                let shift_ctrl = egui::Modifiers { ctrl: true, shift: true, ..Default::default() };
                let cmd = egui::Modifiers::COMMAND;
                let ctrl = egui::Modifiers { ctrl: true, ..Default::default() };
                redo = i.consume_key(shift_cmd, egui::Key::Z)
                    || i.consume_key(shift_ctrl, egui::Key::Z);
                undo = !redo
                    && (i.consume_key(cmd, egui::Key::Z) || i.consume_key(ctrl, egui::Key::Z));
            });
            if redo {
                self.redo_pcb(root);
            } else if undo {
                self.undo_pcb(root);
            }
        }
        let mut update = false;
        let mut drc = false;
        let mut clear_routes = false;
        let mut export: Option<&str> = None;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            crate::studios::chrome::menu(ui, "arquivo", p, |ui| {
                if crate::kit::menu_item(ui, crate::icons::SAVE, "salvar .tpcb", p) {
                    let mut pkg = Package::new(
                        NativeKind::Pcb,
                        &self.pcb.name,
                        serde_json::to_value(&self.pcb).unwrap_or_default(),
                    );
                    if let Some(rel) = &self.pcb_rel {
                        pkg = pkg.with_source(rel);
                    }
                    match write_atomic_bytes(&root.join("Dev/placa.tpcb"), &pkg.to_bytes()) {
                        Ok(()) => self.status = Some("salvo em Dev/placa.tpcb".into()),
                        Err(e) => self.status = Some(e.to_string()),
                    }
                    ui.close();
                }
                if crate::kit::menu_item(ui, crate::icons::FOLDER_OPEN, "abrir .tpcb", p) {
                    if let Some(f) = rfd::FileDialog::new()
                        .add_filter("Techne PCB", &["tpcb"])
                        .pick_file()
                    {
                        match Package::load(&f).and_then(|p| {
                            serde_json::from_value::<Pcb>(p.content).map_err(|e| e.to_string())
                        }) {
                            Ok(p) => {
                                self.pcb = p;
                                self.drc.clear();
                                self.status = Some(format!("aberto: {}", f.display()));
                            }
                            Err(e) => self.status = Some(e),
                        }
                    }
                    ui.close();
                }
                crate::kit::menu_sep(ui, p);
                if crate::kit::menu_item(ui, crate::icons::UPLOAD, "abrir .kicad_pcb", p) {
                    if let Some(f) = rfd::FileDialog::new()
                        .add_filter("KiCad PCB", &["kicad_pcb"])
                        .pick_file()
                    {
                        match std::fs::read_to_string(&f).and_then(|t| {
                            from_kicad_pcb(
                                &t,
                                f.file_stem()
                                    .map(|s| s.to_string_lossy())
                                    .unwrap_or_default()
                                    .as_ref(),
                            )
                            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))
                        }) {
                            Ok(p) => {
                                self.pcb = p;
                                self.drc.clear();
                                self.status = Some(format!("kicad importado: {}", f.display()));
                            }
                            Err(e) => self.status = Some(format!("{e}")),
                        }
                    }
                    ui.close();
                }
                if crate::kit::menu_item(ui, crate::icons::DOWNLOAD, "exportar .kicad_pcb", p) {
                    export = Some("kicad");
                    ui.close();
                }
                crate::kit::menu_sep(ui, p);
                if crate::kit::menu_item(ui, crate::icons::DOWNLOAD, "gerber F.Cu", p) {
                    export = Some("gbr-top");
                    ui.close();
                }
                if crate::kit::menu_item(ui, crate::icons::DOWNLOAD, "gerber B.Cu", p) {
                    export = Some("gbr-bot");
                    ui.close();
                }
                if crate::kit::menu_item(ui, crate::icons::DOWNLOAD, "svg da placa", p) {
                    export = Some("svg");
                    ui.close();
                }
            });
            crate::studios::chrome::menu(ui, "placa", p, |ui| {
                if crate::kit::menu_item(ui, crate::icons::REFRESH_CW, "atualizar do esquema", p) {
                    update = true;
                    ui.close();
                }
                if crate::kit::menu_item(
                    ui,
                    crate::icons::TRIANGLE_ALERT,
                    "DRC (clearance e conexões)",
                    p,
                ) {
                    drc = true;
                    ui.close();
                }
                if crate::kit::menu_check(ui, self.show_ratsnest, "ratsnest", p) {
                    self.show_ratsnest = !self.show_ratsnest;
                    ui.close();
                }
                crate::kit::menu_sep(ui, p);
                if crate::kit::menu_item(ui, crate::icons::TRASH_2, "limpar trilhas e vias", p) {
                    clear_routes = true;
                    ui.close();
                }
            });
            crate::studios::chrome::menu(ui, "ver", p, |ui| {
                if crate::kit::menu_check(ui, self.show_grid, "grade", p) {
                    self.show_grid = !self.show_grid;
                    ui.close();
                }
                if crate::kit::menu_check(ui, self.show_refs, "referências", p) {
                    self.show_refs = !self.show_refs;
                    ui.close();
                }
                if crate::kit::menu_check(ui, self.show_top, "camada F.Cu", p) {
                    self.show_top = !self.show_top;
                    ui.close();
                }
                if crate::kit::menu_check(ui, self.show_bottom, "camada B.Cu", p) {
                    self.show_bottom = !self.show_bottom;
                    ui.close();
                }
                crate::kit::menu_sep(ui, p);
                if crate::kit::menu_item(ui, crate::icons::MAXIMIZE, "zoom 100%", p) {
                    self.pcb_zoom = 1.0;
                    ui.close();
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                if crate::kit::primary(ui, "atualizar do esquema", p).clicked() {
                    update = true;
                }
                if crate::kit::button(ui, Some(crate::icons::TRIANGLE_ALERT), "DRC", p).clicked() {
                    drc = true;
                }
            });
        });
        crate::kit::hairline(ui, p);
        if clear_routes {
            self.remember_pcb();
            self.pcb.tracks.clear();
            self.pcb.vias.clear();
            self.save_pcb(root);
        }
        if update {
            self.remember_pcb();
            self.update_pcb();
            self.save(root);
        }
        if drc {
            self.drc();
        }
        if let Some(k) = export {
            self.export_board(root, k);
        }

        let full = fill_rect(ui);
        let status_h = 20.0;
        let body = egui::Rect::from_min_max(
            full.min,
            egui::pos2(full.max.x, (full.max.y - status_h).max(full.min.y + 120.0)),
        );
        let rail_w = 34.0;
        let side_w = 244.0;
        let rail = egui::Rect::from_min_max(body.min, egui::pos2(body.min.x + rail_w, body.max.y));
        let side = egui::Rect::from_min_max(egui::pos2(body.max.x - side_w, body.min.y), body.max);
        let col = egui::Rect::from_min_max(
            egui::pos2(rail.max.x + 4.0, body.min.y),
            egui::pos2(side.min.x - 6.0, body.max.y),
        );
        let tabs = egui::Rect::from_min_max(col.min, egui::pos2(col.max.x, col.min.y + 24.0));
        let canvas = egui::Rect::from_min_max(egui::pos2(col.min.x, tabs.max.y + 2.0), col.max);
        ui.painter().vline(
            rail.max.x + 2.0,
            body.y_range(),
            egui::Stroke::new(1.0_f32, p.border),
        );
        ui.painter().vline(
            side.min.x - 3.0,
            body.y_range(),
            egui::Stroke::new(1.0_f32, p.border),
        );
        let mut rail_click = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(rail), |ui| {
            rail_click = crate::studios::chrome::tool_rail(
                ui,
                &[
                    (crate::icons::MOUSE_POINTER_2, "selecionar"),
                    (crate::icons::SPLINE, "trilha"),
                    (crate::icons::CIRCLE_DOT, "via"),
                    (crate::icons::TRASH_2, "apagar"),
                ],
                Some(match self.pcb_tool {
                    PcbTool::Select => 0,
                    PcbTool::Route => 1,
                    PcbTool::Via => 2,
                    PcbTool::Delete => 3,
                }),
                p,
            );
        });
        if let Some(i) = rail_click {
            self.pcb_tool = match i {
                1 => PcbTool::Route,
                2 => PcbTool::Via,
                3 => PcbTool::Delete,
                _ => PcbTool::Select,
            };
        }
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(tabs.shrink2(egui::vec2(1.0, 2.0))),
            |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(2.0);
                    if crate::kit::chip(
                        ui,
                        Some(crate::icons::LAYERS),
                        "F.Cu",
                        self.pcb_layer == Layer::Top,
                        p,
                    )
                    .clicked()
                    {
                        self.pcb_layer = Layer::Top;
                    }
                    if crate::kit::chip(
                        ui,
                        Some(crate::icons::LAYERS),
                        "B.Cu",
                        self.pcb_layer == Layer::Bottom,
                        p,
                    )
                    .clicked()
                    {
                        self.pcb_layer = Layer::Bottom;
                    }
                    if crate::kit::chip(ui, Some(crate::icons::TYPE), "F.SilkS", self.show_refs, p)
                        .clicked()
                    {
                        self.show_refs = !self.show_refs;
                    }
                    if crate::kit::chip(
                        ui,
                        Some(crate::icons::SQUARE_DASHED),
                        "Edge.Cuts",
                        self.show_grid,
                        p,
                    )
                    .clicked()
                    {
                        self.show_grid = !self.show_grid;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{:.0} × {:.0} mm",
                                self.pcb.width, self.pcb.height
                            ))
                            .monospace()
                            .size(9.5)
                            .color(p.faint),
                        );
                    });
                });
            },
        );
        ui.painter().hline(
            tabs.x_range(),
            tabs.bottom(),
            egui::Stroke::new(1.0_f32, p.border),
        );
        ui.painter().rect_filled(canvas, 4.0, p.code_bg);
        let s = pcb_scale(canvas, &self.pcb, self.pcb_zoom);
        let o = pcb_origin(canvas, &self.pcb, s);
        let board =
            egui::Rect::from_min_size(o, egui::vec2(self.pcb.width * s, self.pcb.height * s));
        ui.painter()
            .rect_filled(board, 2.0, egui::Color32::from_rgb(0x0f, 0x3d, 0x2e));
        ui.painter().rect_stroke(
            board,
            2.0,
            egui::Stroke::new(1.2_f32, p.accent_strong),
            egui::StrokeKind::Inside,
        );
        if self.show_grid {
            let grid = egui::Color32::from_rgba_unmultiplied(0xd9, 0xd4, 0xc5, 26);
            let mut gx = 0.0;
            while gx <= self.pcb.width + 0.01 {
                let x = pcb_to_screen(gx, 0.0, canvas, &self.pcb, self.pcb_zoom).x;
                ui.painter()
                    .vline(x, board.y_range(), egui::Stroke::new(0.5_f32, grid));
                gx += 2.5;
            }
            let mut gy = 0.0;
            while gy <= self.pcb.height + 0.01 {
                let y = pcb_to_screen(0.0, gy, canvas, &self.pcb, self.pcb_zoom).y;
                ui.painter()
                    .hline(board.x_range(), y, egui::Stroke::new(0.5_f32, grid));
                gy += 2.5;
            }
        }
        if self.show_top || self.show_bottom {
            for (x, y, pad, f) in self.pcb.pad_worlds() {
                let c = pcb_to_screen(x, y, canvas, &self.pcb, self.pcb_zoom);
                let r = egui::Rect::from_center_size(c, egui::vec2(pad.w * s, pad.h * s));
                let selected = self.sel_pad
                    == Some((
                        self.pcb
                            .footprints
                            .iter()
                            .position(|fp| fp.reference == f.reference)
                            .unwrap_or(usize::MAX),
                        f.pads
                            .iter()
                            .position(|q| q.number == pad.number)
                            .unwrap_or(usize::MAX),
                    ));
                ui.painter()
                    .rect_filled(r, 1.0, egui::Color32::from_rgb(0xd9, 0xd4, 0xc5));
                ui.painter().rect_stroke(
                    r,
                    1.0,
                    egui::Stroke::new(
                        if selected { 1.6_f32 } else { 0.6_f32 },
                        if selected { p.accent_strong } else { p.text },
                    ),
                    egui::StrokeKind::Inside,
                );
            }
        }
        for (i, t) in self.pcb.tracks.iter().enumerate() {
            if (t.layer == Layer::Top && !self.show_top)
                || (t.layer == Layer::Bottom && !self.show_bottom)
            {
                continue;
            }
            let a = pcb_to_screen(t.a.0, t.a.1, canvas, &self.pcb, self.pcb_zoom);
            let b = pcb_to_screen(t.b.0, t.b.1, canvas, &self.pcb, self.pcb_zoom);
            let col = if t.layer == Layer::Top {
                egui::Color32::from_rgb(0xc9, 0xa2, 0x27)
            } else {
                egui::Color32::from_rgb(0x60, 0x90, 0xd0)
            };
            let width = (t.width * s).max(1.0);
            if self.sel_track == Some(i) {
                ui.painter()
                    .line_segment([a, b], egui::Stroke::new(width + 3.0, p.accent_strong));
            }
            ui.painter()
                .line_segment([a, b], egui::Stroke::new(width, col));
        }
        for v in &self.pcb.vias {
            let c = pcb_to_screen(v.x, v.y, canvas, &self.pcb, self.pcb_zoom);
            ui.painter()
                .circle_filled(c, (v.size * s / 2.0).max(2.0), p.text);
            ui.painter()
                .circle_filled(c, (v.drill * s / 2.0).max(1.0), p.code_bg);
        }
        if self.show_ratsnest {
            for (a, b, _) in self.pcb.ratsnest() {
                let a = pcb_to_screen(a.0, a.1, canvas, &self.pcb, self.pcb_zoom);
                let b = pcb_to_screen(b.0, b.1, canvas, &self.pcb, self.pcb_zoom);
                ui.painter()
                    .line_segment([a, b], egui::Stroke::new(0.7_f32, p.faint));
            }
        }
        if self.show_refs {
            for f in &self.pcb.footprints {
                let c = pcb_to_screen(f.x, f.y, canvas, &self.pcb, self.pcb_zoom);
                ui.painter().text(
                    c + egui::vec2(0.0, -3.0),
                    egui::Align2::CENTER_BOTTOM,
                    &f.reference,
                    egui::FontId::proportional(8.5),
                    p.text,
                );
            }
        }
        let resp = ui.interact(
            canvas,
            egui::Id::unique("dev-board"),
            egui::Sense::click_and_drag(),
        );
        let mut cursor_mm = None;
        if let Some(pos) = resp.interact_pointer_pos() {
            let (mx, my) = pcb_to_mm(pos, canvas, &self.pcb, self.pcb_zoom);
            cursor_mm = Some((snap(mx, 1.25), snap(my, 1.25)));
            match self.pcb_tool {
                PcbTool::Select => {
                    if resp.clicked() {
                        if let Some((fi, pi)) = hit_pad(&self.pcb, (mx, my)) {
                            self.sel_pad = Some((fi, pi));
                            self.sel_fp = Some(fi);
                            self.sel_track = None;
                        } else if let Some(t) = hit_track(&self.pcb, (mx, my)) {
                            self.sel_track = Some(t);
                            self.sel_pad = None;
                        } else {
                            let mut best = None;
                            for (i, f) in self.pcb.footprints.iter().enumerate() {
                                let d = ((f.x - mx).powi(2) + (f.y - my).powi(2)).sqrt();
                                if d < 10.0 && best.is_none_or(|(bd, _)| d < bd) {
                                    best = Some((d, i));
                                }
                            }
                            self.sel_fp = best.map(|(_, i)| i);
                            self.sel_pad = None;
                            self.sel_track = None;
                        }
                    }
                    if resp.drag_started() {
                        if let Some((fi, pi)) = hit_pad(&self.pcb, (mx, my)) {
                            self.remember_pcb();
                            self.sel_pad = Some((fi, pi));
                            self.sel_fp = Some(fi);
                            self.sel_track = None;
                            let pad = &self.pcb.footprints[fi].pads[pi];
                            self.drag_pad = Some((fi, pi, pos, pad.x, pad.y));
                        } else if let Some(t) = hit_track(&self.pcb, (mx, my)) {
                            self.remember_pcb();
                            self.sel_track = Some(t);
                            self.sel_pad = None;
                            let tr = &self.pcb.tracks[t];
                            self.drag_track = Some((t, pos, tr.a, tr.b));
                        } else if let Some(i) = self.sel_fp {
                            self.remember_pcb();
                            let f = &self.pcb.footprints[i];
                            self.drag_fp = Some((i, pos, f.x, f.y));
                        }
                    }
                    if resp.dragged() {
                        if let Some((fi, pi, start, ox, oy)) = &self.drag_pad {
                            let d = pos - *start;
                            let rot = self.pcb.footprints[*fi].rotation;
                            let (dx, dy) = rot_pt(d.x / s, d.y / s, -rot);
                            if let Some(f) = self.pcb.footprints.get_mut(*fi) {
                                if let Some(p) = f.pads.get_mut(*pi) {
                                    p.x = snap(*ox + dx, 0.1);
                                    p.y = snap(*oy + dy, 0.1);
                                }
                            }
                        } else if let Some((t, start, a, b)) = &self.drag_track {
                            let d = pos - *start;
                            let (dx, dy) = (d.x / s, d.y / s);
                            if let Some(tr) = self.pcb.tracks.get_mut(*t) {
                                tr.a = (a.0 + dx, a.1 + dy);
                                tr.b = (b.0 + dx, b.1 + dy);
                            }
                        } else if let Some((i, start, ox, oy)) = &self.drag_fp {
                            let d = pos - *start;
                            if let Some(f) = self.pcb.footprints.get_mut(*i) {
                                f.x = snap(*ox + d.x / s, 1.25);
                                f.y = snap(*oy + d.y / s, 1.25);
                            }
                        }
                    }
                    if resp.drag_stopped() {
                        if self.drag_pad.take().is_some()
                            || self.drag_track.take().is_some()
                            || self.drag_fp.take().is_some()
                        {
                            self.recompute_drc();
                            self.save_pcb(root);
                            self.status = Some("placa salva.".into());
                        }
                    }
                }
                PcbTool::Route => {
                    if resp.clicked() {
                        let (sx, sy) = (snap(mx, 1.25), snap(my, 1.25));
                        let pad = self.pcb.pad_worlds().into_iter().find(|(x, y, _, _)| {
                            ((x - mx).powi(2) + (y - my).powi(2)).sqrt() < 3.0
                        });
                        if let Some((_, _, pad, _)) = pad {
                            if !pad.net.is_empty() {
                                self.route_net = pad.net.clone();
                            }
                        }
                        match self.route_start {
                            None => self.route_start = Some((sx, sy)),
                            Some(a) => {
                                self.remember_pcb();
                                self.pcb.tracks.push(Track {
                                    a,
                                    b: (sx, sy),
                                    width: 0.25,
                                    layer: self.pcb_layer,
                                    net: self.route_net.clone(),
                                });
                                self.route_start = Some((sx, sy));
                            }
                        }
                    }
                    if resp.secondary_clicked() {
                        self.route_start = None;
                        self.route_net.clear();
                    }
                }
                PcbTool::Via => {
                    if resp.clicked() {
                        let (x, y) = (snap(mx, 1.25), snap(my, 1.25));
                        self.remember_pcb();
                        self.pcb.vias.push(Via {
                            x,
                            y,
                            size: 0.8,
                            drill: 0.4,
                            net: self.route_net.clone(),
                        });
                    }
                }
                PcbTool::Delete => {
                    if resp.clicked() {
                        if let Some(t) = hit_track(&self.pcb, (mx, my)) {
                            self.remember_pcb();
                            self.pcb.tracks.remove(t);
                            self.sel_track = None;
                            self.save_pcb(root);
                        }
                    }
                }
            }
        }
        if let Some(a) = self.route_start {
            let pa = pcb_to_screen(a.0, a.1, canvas, &self.pcb, self.pcb_zoom);
            if let Some(pos) = resp.hover_pos() {
                ui.painter()
                    .line_segment([pa, pos], egui::Stroke::new(1.0_f32, p.accent_strong));
            }
        }
        let srect =
            egui::Rect::from_min_max(egui::pos2(full.min.x, full.max.y - status_h), full.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(srect), |ui| {
            let left = cursor_mm
                .map(|(x, y)| format!("x {x:7.2}  y {y:7.2} mm · snap 1,25 mm"))
                .unwrap_or_else(|| "x —  y — mm · snap 1,25 mm".into());
            let layer = if self.pcb_layer == Layer::Top {
                "F.Cu"
            } else {
                "B.Cu"
            };
            let (errors, warnings) = drc_summary(&self.drc);
            crate::studios::chrome::status_bar(
                ui,
                &left,
                &format!(
                    "{layer} · {}×{} mm · {}% · {} trilhas · drc {errors}e/{warnings}a",
                    self.pcb.width,
                    self.pcb.height,
                    (self.pcb_zoom * 100.0).round(),
                    self.pcb.tracks.len()
                ),
                p,
            );
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(side.shrink2(egui::vec2(2.0, 6.0))), |ui| {
            crate::studios::chrome::panel_head(ui, Some(crate::icons::COMPONENT), "aparência", p);
            crate::kit::section(ui, "camadas", p);
            for (name, color, on) in [
                ("F.Cu", egui::Color32::from_rgb(0xc9, 0xa2, 0x27), self.show_top),
                ("B.Cu", egui::Color32::from_rgb(0x60, 0x90, 0xd0), self.show_bottom),
                ("F.SilkS", egui::Color32::from_rgb(0xd9, 0xd4, 0xc5), self.show_refs),
                ("Edge.Cuts", p.faint, self.show_grid),
            ] {
                ui.horizontal(|ui| {
                    crate::studios::chrome::swatch(ui, color);
                    ui.label(egui::RichText::new(name).size(11.0).color(p.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::studios::chrome::eye(ui, on, p).clicked() {
                            match name {
                                "F.Cu" => self.show_top = !self.show_top,
                                "B.Cu" => self.show_bottom = !self.show_bottom,
                                "F.SilkS" => self.show_refs = !self.show_refs,
                                _ => self.show_grid = !self.show_grid,
                            }
                        }
                    });
                });
            }
            crate::kit::section(ui, "sobreposições", p);
            for (label, on) in [("ratsnest", &mut self.show_ratsnest), ("referências", &mut self.show_refs), ("grade", &mut self.show_grid)] {
                ui.horizontal(|ui| {
                    crate::kit::toggle(ui, on, p);
                    ui.label(egui::RichText::new(label).size(10.5).color(p.muted));
                });
            }
            ui.add(egui::Slider::new(&mut self.pcb_zoom, 0.5..=3.0).text("zoom"));
            ui.separator();
            crate::studios::chrome::panel_head(ui, Some(crate::icons::TARGET), "seleção", p);
            if let Some(t) = self.sel_track {
                let mut delete_track = false;
                if let Some(track) = self.pcb.tracks.get_mut(t) {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("trilha").size(10.0).color(p.faint));
                        ui.label(egui::RichText::new(format!("{} → {}", fmt_pt(track.a), fmt_pt(track.b))).monospace().size(9.0).color(p.muted));
                    });
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("largura").size(10.0).color(p.faint));
                        ui.add(egui::DragValue::new(&mut track.width).speed(0.01).range(0.1..=4.0).suffix(" mm"));
                    });
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("net").size(10.0).color(p.faint));
                        ui.add(egui::TextEdit::singleline(&mut track.net).desired_width(90.0));
                    });
                    ui.horizontal(|ui| {
                        if crate::kit::chip(ui, None, "F.Cu", track.layer == Layer::Top, p).clicked() {
                            track.layer = Layer::Top;
                        }
                        if crate::kit::chip(ui, None, "B.Cu", track.layer == Layer::Bottom, p).clicked() {
                            track.layer = Layer::Bottom;
                        }
                        if crate::kit::quiet(ui, Some(crate::icons::TRASH_2), "apagar", p).clicked() {
                            delete_track = true;
                        }
                    });
                }
                if delete_track {
                    self.pcb.tracks.remove(t);
                    self.sel_track = None;
                }
            } else if let Some((fi, pi)) = self.sel_pad {
                if let Some(f) = self.pcb.footprints.get(fi) {
                    let reference = f.reference.clone();
                    let number = f.pads.get(pi).map(|p| p.number.clone()).unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("pad").size(10.0).color(p.faint));
                        ui.label(egui::RichText::new(format!("{reference}.{number}")).monospace().size(10.0).color(p.text));
                    });
                }
                if let Some(f) = self.pcb.footprints.get_mut(fi) {
                    if let Some(pad) = f.pads.get_mut(pi) {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("net").size(10.0).color(p.faint));
                            ui.add(egui::TextEdit::singleline(&mut pad.net).desired_width(90.0));
                        });
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("tamanho").size(10.0).color(p.faint));
                            ui.add(egui::DragValue::new(&mut pad.w).speed(0.05).range(0.4..=5.0));
                            ui.add(egui::DragValue::new(&mut pad.h).speed(0.05).range(0.4..=5.0));
                        });
                    }
                }
            } else if let Some(i) = self.sel_fp {
                if let Some(f) = self.pcb.footprints.get_mut(i) {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("ref").size(10.0).color(p.faint));
                        ui.add(egui::TextEdit::singleline(&mut f.reference).desired_width(55.0));
                        ui.label(egui::RichText::new("x").size(10.0).color(p.faint));
                        ui.add(egui::DragValue::new(&mut f.x).speed(0.5));
                        ui.label(egui::RichText::new("y").size(10.0).color(p.faint));
                        ui.add(egui::DragValue::new(&mut f.y).speed(0.5));
                    });
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("rot").size(10.0).color(p.faint));
                        ui.add(egui::DragValue::new(&mut f.rotation).speed(1.0).suffix("°"));
                        ui.label(egui::RichText::new(format!("{} pads", f.pads.len())).size(9.5).color(p.faint));
                    });
                }
            } else {
                ui.label(egui::RichText::new("clique num pad, trilha ou pegada").size(10.0).color(p.faint));
            }
            ui.label(egui::RichText::new(format!("{} pegadas · {} pads · {} trilhas · {} vias", self.pcb.footprints.len(), self.pcb.pad_worlds().len(), self.pcb.tracks.len(), self.pcb.vias.len())).size(10.0).color(p.faint));
            ui.separator();
            let (errors, warnings) = drc_summary(&self.drc);
            ui.horizontal(|ui| {
                crate::studios::chrome::panel_head(ui, Some(crate::icons::TRIANGLE_ALERT), "drc", p);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("{errors} erros · {warnings} avisos")).monospace().size(9.0).color(if errors > 0 { p.error } else { p.faint }));
                });
            });
            if self.drc.is_empty() {
                ui.label(egui::RichText::new("rode o DRC para conferir clearances e conexões.").size(10.0).color(p.faint));
            }
            egui::ScrollArea::vertical().id_salt("dev-drc").max_height(140.0).show(ui, |ui| {
                for (i, e) in self.drc.iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(format!("{}", i + 1)).monospace().size(8.5).color(p.faint));
                        ui.label(egui::RichText::new(&e.text).size(9.5).color(if e.error { p.error } else { p.muted }));
                    });
                }
            });
            ui.separator();
            crate::kit::section(ui, "regras drc", p);
            let mut rules_changed = false;
            {
                let r = &mut self.drc_rules;
                for (label, value, speed, max) in [
                    ("clearance", &mut r.clearance, 0.01, 5.0),
                    ("trilha mín.", &mut r.min_track_width, 0.01, 5.0),
                    ("via mín.", &mut r.min_via_size, 0.02, 5.0),
                    ("furo mín.", &mut r.min_via_drill, 0.01, 5.0),
                    ("anel mín.", &mut r.min_annular_ring, 0.01, 2.0),
                    ("pad mín.", &mut r.min_pad_size, 0.01, 5.0),
                    ("borda", &mut r.edge_clearance, 0.01, 5.0),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(label).size(9.5).color(p.faint));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            rules_changed |= ui
                                .add(
                                    egui::DragValue::new(value)
                                        .speed(speed)
                                        .range(0.0..=max)
                                        .suffix(" mm"),
                                )
                                .changed();
                        });
                    });
                }
            }
            if rules_changed {
                self.recompute_drc();
            }
            ui.horizontal(|ui| {
                if crate::kit::quiet(ui, Some(crate::icons::SAVE), "salvar regras", p).clicked() {
                    match board_drc::save(root, &self.drc_rules) {
                        Ok(()) => {
                            self.status = Some("regras de DRC salvas em Dev/drc-regras.json".into())
                        }
                        Err(e) => self.status = Some(e),
                    }
                }
                if crate::kit::quiet(ui, Some(crate::icons::REFRESH_CW), "padrão", p).clicked() {
                    self.drc_rules = DrcRules::default();
                    self.recompute_drc();
                }
            });
            let rule_lines = board_drc::report_lines(&self.drc_report);
            if rule_lines.is_empty() {
                ui.label(egui::RichText::new("nenhuma violação nas regras atuais.").size(9.5).color(p.faint));
            } else {
                for line in rule_lines {
                    ui.label(egui::RichText::new(line).monospace().size(9.5).color(p.muted));
                }
            }
            ui.label(egui::RichText::new("rota: clique no pad de origem, nos pontos e no pad de destino. botão direito termina. via fura a placa. kicad/gerber/svg saem em Dev/placas.").size(9.5).color(p.faint));
        });
    }
}

impl App {
    pub(crate) fn dev_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        let p = self.palette;
        // Closing the window with unsaved buffers asks first. The OS close is
        // cancelled while the dialog is up; answering "salvar" or "descartar"
        // sends Close again with nothing dirty, so it goes through.
        if ui.ctx().input(|i| i.viewport().close_requested()) {
            if st.dev.exit_ask.is_some() || st.dev.unsaved_buffers() > 0 {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if st.dev.exit_ask.is_none() {
                    st.dev.exit_ask = Some(ExitAsk::Close);
                }
            }
        }
        let act = header(self, st, ui, "dev studio", "jogo, código, placa e motor");
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return true;
        };
        if act.back {
            if st.dev.unsaved_buffers() > 0 {
                st.dev.exit_ask = Some(ExitAsk::Home);
            } else {
                st.dev.save(&root);
                st.kind = crate::studios::Kind::Home;
                return true;
            }
        }
        if act.notes {
            if st.dev.unsaved_buffers() > 0 {
                st.dev.exit_ask = Some(ExitAsk::Notes);
            } else {
                st.dev.save(&root);
                return false;
            }
        }
        st.dev.poll_run(ui.ctx());
        ui.add_space(6.0);
        let before = st.dev.mode;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            let items = [
                (crate::icons::PUZZLE, "jogo"),
                (crate::icons::CODE, "código"),
                (crate::icons::COMPONENT, "placa"),
                (crate::icons::LANDMARK, "motor"),
            ];
            if let Some(i) = crate::kit::segmented(ui, &items, st.dev.mode.index(), p) {
                st.dev.mode = Mode::from_index(i);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(s) = &st.dev.status {
                    ui.label(egui::RichText::new(s).size(9.5).color(p.faint));
                }
            });
        });
        if st.dev.mode != before {
            st.dev.save(&root);
        }
        crate::kit::hairline(ui, p);
        ui.add_space(2.0);
        match st.dev.mode {
            Mode::Jogo => st.dev.jogo(ui, &root, p),
            Mode::Codigo => st.dev.codigo(ui, &root, p),
            Mode::Placa => st.dev.placa(ui, &root, p),
            Mode::Motor => match st.dev.cine.ui(ui, &root, p) {
                Some(cine::CineAct::OpenInModel(path)) => {
                    if st.model.dirty {
                        st.dev.cine.status = "o modelagem tem mudanças não salvas no modelo atual — salve-o antes de abrir outro.".into();
                    } else {
                        match st.model.open(&path) {
                            Ok(()) => {
                                st.model.rel = path.strip_prefix(&root).ok().map(|r| r.to_string_lossy().replace('\\', "/"));
                                st.visual.tab = crate::studios::visual::Tab::Model;
                                st.visual.tool = None;
                                st.kind = crate::studios::Kind::Visual;
                                st.toast = Some(format!("modelo aberto no modelagem: {}", path.display()));
                            }
                            Err(e) => st.dev.cine.status = format!("não consegui abrir o .tmodel no modelagem: {e}"),
                        }
                    }
                }
                Some(cine::CineAct::SendToWork(asset)) => {
                    if st.works.items.is_empty() {
                        st.dev.cine.status = "Crie uma obra no techne (hub) para juntar os estúdios.".into();
                    } else {
                        st.pending_asset = Some(asset);
                        st.kind = crate::studios::Kind::Home;
                    }
                }
                None => {}
            },
        }
        if st.dev.exit_ask.is_some() {
            if let Some(answer) = st.dev.exit_dialog(ui.ctx(), p) {
                let ask = st.dev.exit_ask.take().unwrap_or(ExitAsk::Home);
                match answer {
                    AskChoice::Save => {
                        st.dev.save_buffers(&root);
                        st.dev.save(&root);
                    }
                    AskChoice::Discard => st.dev.discard_buffers(),
                    AskChoice::Cancel => return true,
                }
                match ask {
                    ExitAsk::Home => {
                        st.dev.save(&root);
                        st.kind = crate::studios::Kind::Home;
                    }
                    ExitAsk::Notes => {
                        st.dev.save(&root);
                        return false;
                    }
                    ExitAsk::Close => {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        }
        true
    }
}

fn script_stub(name: &str, kind: NodeKind) -> String {
    let base = match kind {
        NodeKind::Sprite => "Sprite2D",
        NodeKind::Label => "Label",
        NodeKind::Camera => "Camera2D",
        NodeKind::Light => "PointLight2D",
        NodeKind::Collision => "StaticBody2D",
        NodeKind::Area => "Area2D",
        NodeKind::Audio => "AudioStreamPlayer",
        _ => "Node2D",
    };
    format!("extends {base}\n\n# {name} — gerado pelo techne dev\n\nfunc _ready() -> void:\n\tpass\n\nfunc _process(delta: float) -> void:\n\tpass\n")
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if c == ' ' || c == '-' || c == '_' {
            if !out.ends_with('_') {
                out.push('_');
            }
        }
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() {
        "script".into()
    } else {
        out
    }
}

fn file_icon(path: &str) -> &'static str {
    match text::Lang::from_path(path) {
        Lang::Plain => crate::icons::FILE,
        _ => crate::icons::FILE_TEXT,
    }
}

fn node_color(kind: NodeKind, p: Palette) -> egui::Color32 {
    match kind {
        NodeKind::Sprite => p.accent_strong,
        NodeKind::Label => p.text,
        NodeKind::Camera => p.muted,
        NodeKind::Light => egui::Color32::from_rgb(0xc9, 0xa2, 0x27),
        NodeKind::Collision => p.error,
        NodeKind::Area => p.accent,
        NodeKind::Audio => egui::Color32::from_rgb(0x7f, 0xa8, 0x92),
        NodeKind::Script => p.accent_strong,
        NodeKind::Node2D => p.muted,
    }
}

fn dashed_rect(painter: &egui::Painter, r: egui::Rect, stroke: egui::Stroke) {
    let pts = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    painter.extend(egui::Shape::dashed_line(&pts, stroke, 5.0, 4.0));
}

fn dashed_circle(painter: &egui::Painter, center: egui::Pos2, radius: f32, stroke: egui::Stroke) {
    let mut pts = Vec::new();
    for i in 0..=28 {
        let a = i as f32 * std::f32::consts::TAU / 28.0;
        pts.push(center + egui::vec2(a.cos() * radius, a.sin() * radius));
    }
    painter.extend(egui::Shape::dashed_line(&pts, stroke, 5.0, 4.0));
}

/// A glyph menu: frameless like the rest of the house chrome.
fn glyph_menu(
    ui: &mut egui::Ui,
    glyph: &str,
    tip: &str,
    p: Palette,
    content: impl FnOnce(&mut egui::Ui),
) {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            s.bg_stroke = egui::Stroke::NONE;
        }
        w.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
        w.hovered.weak_bg_fill = p.bg_hover;
        w.active.weak_bg_fill = p.bg_active;
        w.open.weak_bg_fill = p.bg_hover;
        let r = ui.menu_button(crate::kit::icon(glyph, 14.0).color(p.muted), content);
        if !tip.is_empty() {
            r.response.on_hover_text(tip);
        }
    });
}

/// The layer/DRC helpers are pure so the tests can prove them without a GPU.
fn drc_summary(errors: &[DrcError]) -> (usize, usize) {
    let e = errors.iter().filter(|e| e.error).count();
    (e, errors.len() - e)
}

fn hit_track(pcb: &Pcb, p: (f32, f32)) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (i, t) in pcb.tracks.iter().enumerate() {
        let d = dist_seg(p, t.a, t.b);
        if d < 1.5 && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| i)
}

fn hit_pad(pcb: &Pcb, p: (f32, f32)) -> Option<(usize, usize)> {
    for (fi, f) in pcb.footprints.iter().enumerate() {
        for (pi, pad) in f.pads.iter().enumerate() {
            let (x, y) = f.pad_world(pad);
            if ((x - p.0).powi(2) + (y - p.1).powi(2)).sqrt() < 3.0 {
                return Some((fi, pi));
            }
        }
    }
    None
}

fn fmt_pt(p: (f32, f32)) -> String {
    format!("{:.1},{:.1}", p.0, p.1)
}

fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > 5 || out.len() > 2000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.')
            || matches!(
                name.as_str(),
                "target" | "node_modules" | "dist" | "build" | ".git"
            )
        {
            continue;
        }
        let path = e.path();
        if path.is_dir() {
            walk(root, &path, depth + 1, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn snap(v: f32, step: f32) -> f32 {
    (v / step).round() * step
}

/// The page is taller than the content of some workspaces; a studio should
/// fill the sheet, not stop at its last widget.
fn fill_rect(ui: &egui::Ui) -> egui::Rect {
    let mut r = ui.available_rect_before_wrap();
    let bottom = ui.ctx().content_rect().bottom() - 14.0;
    if bottom.is_finite() && bottom > r.min.y {
        r.max.y = bottom;
    }
    r
}

fn sch_scale(rect: egui::Rect, zoom: f32) -> f32 {
    (rect.width() / 120.0).min(rect.height() / 80.0) * 0.9 * zoom
}

fn sch_origin(rect: egui::Rect, scale: f32) -> egui::Pos2 {
    rect.center() - egui::vec2(60.0 * scale, 40.0 * scale)
}

fn sch_to_screen(x: f32, y: f32, rect: egui::Rect, zoom: f32) -> egui::Pos2 {
    let s = sch_scale(rect, zoom);
    sch_origin(rect, s) + egui::vec2(x * s, y * s)
}

fn sch_to_mm(p: egui::Pos2, rect: egui::Rect, zoom: f32) -> (f32, f32) {
    let s = sch_scale(rect, zoom);
    let o = sch_origin(rect, s);
    ((p.x - o.x) / s, (p.y - o.y) / s)
}

fn rot_pt(x: f32, y: f32, deg: i32) -> (f32, f32) {
    match ((deg % 360) + 360) % 360 {
        90 => (-y, x),
        180 => (-x, -y),
        270 => (y, -x),
        _ => (x, y),
    }
}

/// The KiCad-ish glyph of a component: thin strokes, pin dots, no fills.
fn draw_symbol(
    painter: &egui::Painter,
    comp: &Comp,
    rect: egui::Rect,
    zoom: f32,
    color: egui::Color32,
) {
    let s = sch_scale(rect, zoom);
    let c = sch_to_screen(comp.x, comp.y, rect, zoom);
    let xf = |x: f32, y: f32| {
        let (rx, ry) = rot_pt(x, y, comp.rotation);
        c + egui::vec2(rx * s, ry * s)
    };
    let stroke = egui::Stroke::new(1.3_f32, color);
    let thin = egui::Stroke::new(1.0_f32, color);
    let line = |pts: &[(f32, f32)]| {
        let v: Vec<egui::Pos2> = pts.iter().map(|(x, y)| xf(*x, *y)).collect();
        painter.add(egui::Shape::line(v, stroke));
    };
    match comp.symbol {
        Symbol::Resistor => line(&[
            (-5.0, 0.0),
            (-3.4, 0.0),
            (-2.8, -2.0),
            (-1.4, 2.0),
            (0.0, -2.0),
            (1.4, 2.0),
            (2.8, -2.0),
            (3.4, 0.0),
            (5.0, 0.0),
        ]),
        Symbol::Capacitor => {
            line(&[(-5.0, 0.0), (-1.4, 0.0)]);
            line(&[(1.4, 0.0), (5.0, 0.0)]);
            line(&[(-1.4, -3.2), (-1.4, 3.2)]);
            line(&[(1.4, -3.2), (1.4, 3.2)]);
        }
        Symbol::Inductor => line(&[
            (-5.0, 0.0),
            (-3.2, 0.0),
            (-2.4, -2.2),
            (-1.2, 0.0),
            (0.0, -2.2),
            (1.2, 0.0),
            (2.4, -2.2),
            (3.2, 0.0),
            (5.0, 0.0),
        ]),
        Symbol::Diode | Symbol::Led => {
            line(&[(-5.0, 0.0), (-2.2, 0.0)]);
            line(&[(2.2, 0.0), (5.0, 0.0)]);
            line(&[(-2.2, -3.0), (2.2, 0.0), (-2.2, 3.0), (-2.2, -3.0)]);
            line(&[(2.2, -3.0), (2.2, 3.0)]);
            if comp.symbol == Symbol::Led {
                line(&[(1.0, -2.6), (3.8, -5.2)]);
                line(&[(3.8, -5.2), (2.9, -5.0)]);
                line(&[(3.8, -5.2), (3.6, -4.3)]);
                line(&[(2.2, -1.4), (5.0, -4.0)]);
                line(&[(5.0, -4.0), (4.1, -3.8)]);
                line(&[(5.0, -4.0), (4.8, -3.1)]);
            }
        }
        Symbol::Source => {
            line(&[(0.0, -6.0), (0.0, -4.0)]);
            line(&[(0.0, 4.0), (0.0, 6.0)]);
            painter.circle_stroke(c, 4.0 * s, stroke);
            line(&[(-1.6, -1.5), (1.6, -1.5)]);
            line(&[(-1.6, 1.5), (1.6, 1.5)]);
            line(&[(0.0, -3.1), (0.0, 0.1)]);
        }
        Symbol::Ground => {
            line(&[(0.0, -5.0), (0.0, 0.0)]);
            line(&[(-3.2, 0.0), (3.2, 0.0)]);
            line(&[(-2.1, 1.6), (2.1, 1.6)]);
            line(&[(-1.0, 3.2), (1.0, 3.2)]);
        }
        Symbol::Ic => {
            let r = egui::Rect::from_two_pos(xf(-10.0, -5.0), xf(10.0, 5.0));
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            for (x, y) in [(-13.0, -5.0), (-13.0, 5.0), (13.0, -5.0), (13.0, 5.0)] {
                let a = xf(if x < 0.0 { -10.0 } else { 10.0 }, y);
                let b = xf(x, y);
                painter.line_segment([a, b], thin);
            }
        }
        Symbol::Transistor => {
            line(&[(0.0, -6.0), (0.0, -3.0)]);
            line(&[(0.0, 3.0), (0.0, 6.0)]);
            line(&[(-2.2, -3.2), (-2.2, 3.2)]);
            line(&[(-6.0, 0.0), (-2.2, 0.0)]);
            line(&[(-2.2, -1.5), (-0.4, -3.0), (0.0, -3.0)]);
            line(&[(-2.2, 1.5), (-0.4, 3.0), (0.0, 3.0)]);
            // the emitter arrow, the only filled part of the glyph
            let tip = xf(-1.2, 1.0);
            let a = xf(-2.0, 2.1);
            let b = xf(-2.4, 0.9);
            painter.add(egui::Shape::convex_polygon(
                vec![tip, a, b],
                color,
                egui::Stroke::NONE,
            ));
        }
        Symbol::Pnp => {
            line(&[(0.0, -6.0), (0.0, -3.0)]);
            line(&[(0.0, 3.0), (0.0, 6.0)]);
            line(&[(-2.2, -3.2), (-2.2, 3.2)]);
            line(&[(-6.0, 0.0), (-2.2, 0.0)]);
            line(&[(-2.2, -1.5), (-0.4, -3.0), (0.0, -3.0)]);
            line(&[(-2.2, 1.5), (-0.4, 3.0), (0.0, 3.0)]);
            // PNP: the emitter arrow points toward the base
            let tip = xf(-2.05, 1.35);
            let a = xf(-1.1, 1.4);
            let b = xf(-1.75, 2.25);
            painter.add(egui::Shape::convex_polygon(
                vec![tip, a, b],
                color,
                egui::Stroke::NONE,
            ));
        }
        Symbol::Crystal => {
            line(&[(-5.0, 0.0), (-2.4, 0.0)]);
            line(&[(2.4, 0.0), (5.0, 0.0)]);
            line(&[(-1.6, -2.6), (-1.6, 2.6)]);
            line(&[(1.6, -2.6), (1.6, 2.6)]);
            line(&[(-1.0, -3.0), (1.0, -3.0), (1.0, 3.0), (-1.0, 3.0), (-1.0, -3.0)]);
        }
        Symbol::Connector => {
            line(&[(-5.0, 0.0), (-2.6, 0.0)]);
            line(&[(2.6, 0.0), (5.0, 0.0)]);
            let r = egui::Rect::from_two_pos(xf(-2.6, -2.6), xf(2.6, 2.6));
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            painter.circle_filled(xf(-1.2, 0.0), 0.9 * s.max(1.0), color);
            painter.circle_filled(xf(1.2, 0.0), 0.9 * s.max(1.0), color);
        }
    }
    for (_, px, py) in comp.pins() {
        painter.circle_filled(
            sch_to_screen(px, py, rect, zoom),
            (1.7 * s * 0.25).clamp(1.4, 3.0),
            color,
        );
    }
}

#[allow(dead_code)]
fn default_value(sym: Symbol) -> String {
    match sym {
        Symbol::Resistor => "1k".into(),
        Symbol::Capacitor => "100n".into(),
        Symbol::Inductor => "10u".into(),
        Symbol::Diode | Symbol::Led => "1N4148".into(),
        Symbol::Source => "5V".into(),
        Symbol::Ground => "GND".into(),
        Symbol::Ic => "CI".into(),
        Symbol::Transistor => "BC547".into(),
        Symbol::Pnp => "BC557".into(),
        Symbol::Crystal => "16MHz".into(),
        Symbol::Connector => "2P".into(),
    }
}

fn pcb_scale(rect: egui::Rect, pcb: &Pcb, zoom: f32) -> f32 {
    (rect.width() / pcb.width.max(1.0)).min(rect.height() / pcb.height.max(1.0)) * 0.9 * zoom
}

fn pcb_origin(rect: egui::Rect, pcb: &Pcb, scale: f32) -> egui::Pos2 {
    rect.center() - egui::vec2(pcb.width * scale / 2.0, pcb.height * scale / 2.0)
}

fn pcb_to_screen(x: f32, y: f32, rect: egui::Rect, pcb: &Pcb, zoom: f32) -> egui::Pos2 {
    let s = pcb_scale(rect, pcb, zoom);
    pcb_origin(rect, pcb, s) + egui::vec2(x * s, y * s)
}

fn pcb_to_mm(p: egui::Pos2, rect: egui::Rect, pcb: &Pcb, zoom: f32) -> (f32, f32) {
    let s = pcb_scale(rect, pcb, zoom);
    let o = pcb_origin(rect, pcb, s);
    ((p.x - o.x) / s, (p.y - o.y) / s)
}

fn dist_seg(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let ab = (b.0 - a.0, b.1 - a.1);
    let ap = (p.0 - a.0, p.1 - a.1);
    let l = ab.0 * ab.0 + ab.1 * ab.1;
    if l < 1e-9 {
        return ((p.0 - a.0).powi(2) + (p.1 - a.1).powi(2)).sqrt();
    }
    let t = ((ap.0 * ab.0 + ap.1 * ab.1) / l).clamp(0.0, 1.0);
    ((p.0 - (a.0 + ab.0 * t)).powi(2) + (p.1 - (a.1 + ab.1 * t)).powi(2)).sqrt()
}

fn find_model(root: &Path) -> Option<PathBuf> {
    let candidates = [
        root.join("Modelos/Andromeda_Kid.glb"),
        root.join("../arte/andromeda/modelos/Andromeda_Kid.glb"),
    ];
    candidates.into_iter().find(|p| p.exists())
}

/// The worker owns the engine: the UI never blocks on a frame.
fn start_motor(motor: &mut Motor, model: PathBuf) {
    let (cmd_tx, cmd_rx) = mpsc::channel::<MotorCmd>();
    let (msg_tx, msg_rx) = mpsc::channel::<MotorMsg>();
    motor.tx = Some(cmd_tx);
    motor.rx = Some(msg_rx);
    motor.model = Some(model.clone());
    motor.status = "carregando…".into();
    let (w, h) = motor.size;
    std::thread::spawn(move || {
        let mut engine = techne_core::engine::Engine::new(techne_core::engine::load_glb(&model));
        let mut playing = true;
        let mut last = std::time::Instant::now();
        loop {
            while let Ok(c) = cmd_rx.try_recv() {
                match c {
                    MotorCmd::Scene(i) => engine.set_scene(i),
                    MotorCmd::Play(b) => playing = b,
                    MotorCmd::Shot => {}
                    MotorCmd::Export(path) => {
                        let _ = msg_tx.send(MotorMsg::Status("exportando o filme…".into()));
                        let dir = std::env::temp_dir().join("techne-motor-film");
                        let _ = std::fs::remove_dir_all(&dir);
                        let mut fresh =
                            techne_core::engine::Engine::new(techne_core::engine::load_glb(&model));
                        let done = techne_core::engine::film::render_film(
                            &mut fresh,
                            &dir,
                            1280,
                            720,
                            0,
                            usize::MAX,
                            |_, _| {},
                        );
                        let status = match done {
                            Ok(_) => {
                                let out = path.to_string_lossy().to_string();
                                let st = std::process::Command::new("ffmpeg")
                                    .args(["-y", "-v", "error", "-framerate", "30", "-i"])
                                    .arg(dir.join("%05d.ppm"))
                                    .args([
                                        "-c:v",
                                        "libx264",
                                        "-pix_fmt",
                                        "yuv420p",
                                        "-crf",
                                        "19",
                                        "-movflags",
                                        "+faststart",
                                        &out,
                                    ])
                                    .status();
                                match st {
                                    Ok(s) if s.success() => format!("filme em {out}"),
                                    _ => "o ffmpeg falhou (instale com brew install ffmpeg)"
                                        .to_string(),
                                }
                            }
                            Err(e) => format!("erro ao renderizar: {e}"),
                        };
                        let _ = msg_tx.send(MotorMsg::Status(status));
                    }
                }
            }
            let now = std::time::Instant::now();
            let dt = now.duration_since(last).as_secs_f32().min(0.2);
            last = now;
            if playing {
                engine.update(dt);
            }
            let f = engine.frame(
                w,
                h,
                &techne_core::engine::Compose {
                    split: true,
                    labels: true,
                    exposure: 1.0,
                },
            );
            if msg_tx.send(MotorMsg::Frame(w, h, f.rgba)).is_err() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    });
}

impl Dev {
    pub fn motor_scene_names(&self) -> Vec<String> {
        techne_core::engine::default_scenes()
            .iter()
            .map(|s| s.look.label.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_troca_de_modo_fica_na_sessao_do_estudio() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        assert_eq!(dev.mode, Mode::Jogo);
        dev.mode = Mode::Codigo;
        dev.save(d.path());
        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(back.mode, Mode::Codigo);
        assert_eq!(Mode::from_key("código"), Some(Mode::Codigo));
        assert_eq!(Mode::from_key("placa"), Some(Mode::Placa));
        assert_eq!(Mode::from_key("jogo"), Some(Mode::Jogo));
        assert_eq!(Mode::from_index(2), Mode::Placa);
    }

    #[test]
    fn o_modo_motor_tem_chave_indice_e_persiste() {
        assert_eq!(Mode::Motor.key(), "motor");
        assert_eq!(Mode::Motor.label(), "motor");
        assert_eq!(Mode::Motor.index(), 3);
        assert_eq!(Mode::from_index(3), Mode::Motor);
        assert_eq!(Mode::from_key("motor"), Some(Mode::Motor));
        assert_eq!(Mode::from_key("cinematica"), Some(Mode::Motor));
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.mode = Mode::Motor;
        dev.save(d.path());
        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(back.mode, Mode::Motor);
    }

    #[test]
    fn a_arvore_de_cena_adiciona_e_remove() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        let root = dev
            .scene
            .nodes
            .iter()
            .find(|n| n.name == "mundo")
            .unwrap()
            .id;
        let before = dev.scene.nodes.len();
        let id = dev.scene.add(NodeKind::Sprite, Some(root));
        assert_eq!(dev.scene.nodes.len(), before + 1);
        assert_eq!(dev.scene.depth(id), 1);
        dev.save_scene(d.path());
        let text = std::fs::read_to_string(d.path().join("Dev/jogo.json")).unwrap();
        let saved: GameScene = serde_json::from_str(&text).unwrap();
        assert!(saved.nodes.iter().any(|n| n.id == id));
        assert_eq!(dev.scene.remove(root), before + 1);
        assert!(dev.scene.nodes.is_empty());
    }

    #[test]
    fn o_buffer_do_editor_abre_edita_e_salva() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("main.rs"), "fn main() {}\n").unwrap();
        let mut dev = Dev::default();
        dev.folder = Some(d.path().to_path_buf());
        dev.list_files();
        assert!(dev.files.contains(&"main.rs".to_string()));
        dev.open_file(d.path(), "main.rs");
        assert_eq!(dev.active_buffer().unwrap().text, "fn main() {}\n");
        dev.buffers[dev.active].text = "fn main() { println!(\"oi\"); }\n".into();
        assert!(dev.buffers[dev.active].dirty());
        assert!(dev.save_active(d.path()));
        assert!(std::fs::read_to_string(d.path().join("main.rs"))
            .unwrap()
            .contains("oi"));
        assert!(!dev.buffers[dev.active].dirty());
        dev.new_file = "src/novo.rs".into();
        dev.new_file(d.path());
        assert!(d.path().join("src/novo.rs").is_file());
        assert_eq!(dev.buffers[dev.active].rel, "src/novo.rs");
    }

    #[test]
    fn o_drc_conta_e_a_camada_escolhe_a_trilha() {
        let mut pcb = Pcb::new("teste", 50.0, 40.0);
        pcb.tracks.push(Track {
            a: (5.0, 5.0),
            b: (15.0, 5.0),
            width: 0.25,
            layer: Layer::Top,
            net: "n".into(),
        });
        assert_eq!(hit_track(&pcb, (10.0, 5.2)), Some(0));
        assert_eq!(hit_track(&pcb, (10.0, 25.0)), None);
        pcb.tracks.push(Track {
            a: (5.0, 5.0),
            b: (15.0, 5.0),
            width: 0.25,
            layer: Layer::Top,
            net: "m".into(),
        });
        let drc = pcb.drc();
        let (errors, warnings) = drc_summary(&drc);
        assert!(errors >= 1, "duas trilhas em cima uma da outra: {drc:?}");
        assert_eq!(errors + warnings, drc.len());
        assert_eq!(drc_summary(&[]), (0, 0));
    }

    #[test]
    fn o_projeto_roda_um_comando_e_mostra_a_saida() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.folder = Some(d.path().to_path_buf());
        dev.command = "printf techne".into();
        dev.run();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while dev.running.is_some() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
            let Some(rx) = &dev.running else { break };
            loop {
                match rx.try_recv() {
                    Ok(s) => dev.output.push_str(&s),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        dev.running = None;
                        break;
                    }
                }
            }
        }
        assert!(dev.output.contains("techne"), "{}", dev.output);
        assert!(dev.output.contains("fim"), "{}", dev.output);
    }

    #[test]
    fn a_placa_sai_do_esquema() {
        let mut dev = Dev::default();
        dev.update_pcb();
        assert_eq!(dev.pcb.footprints.len(), dev.schematic.comps.len());
        assert!(dev
            .pcb
            .pad_worlds()
            .iter()
            .any(|(_, _, p, _)| p.net == "GND"));
    }

    /// Os documentos vivos do dev são os JSON em `Dev/`; fechar e reabrir tem
    /// que encontrar a mesma cena, o mesmo esquema, a mesma placa e o modo em
    /// que a pessoa estava.
    #[test]
    fn o_dev_guarda_e_relê_o_jogo_o_esquema_e_a_placa() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        let world = dev
            .scene
            .nodes
            .iter()
            .find(|n| n.name == "mundo")
            .unwrap()
            .id;
        let sprite = dev.scene.add(NodeKind::Sprite, Some(world));
        let comps = dev.schematic.comps.len();
        dev.mode = Mode::Placa;
        dev.save(d.path());

        for rel in ["Dev/jogo.json", "Dev/esquema.json", "Dev/placa.json"] {
            assert!(d.path().join(rel).is_file(), "falta {rel}");
        }
        assert!(d.path().join(".obsidian/techne/dev.json").is_file());

        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(back.mode, Mode::Placa);
        assert_eq!(back.scene.nodes.len(), dev.scene.nodes.len());
        assert!(back.scene.nodes.iter().any(|n| n.id == sprite));
        assert_eq!(back.schematic.comps.len(), comps);
        assert_eq!(back.pcb.footprints.len(), dev.pcb.footprints.len());
    }

    /// O histórico é do arquivo, não da aba: editar dois buffers, trocar de
    /// aba e voltar ainda desfaz só o texto daquele arquivo.
    #[test]
    fn o_desfazer_do_editor_fica_com_o_arquivo_ao_trocar_de_aba() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.rs"), "um\n").unwrap();
        std::fs::write(d.path().join("b.rs"), "dois\n").unwrap();
        let mut dev = Dev::default();
        dev.folder = Some(d.path().to_path_buf());
        dev.open_file(d.path(), "a.rs");
        dev.buffers[0].text = "um\na\n".into();
        dev.buffers[0].observe();
        dev.open_file(d.path(), "b.rs");
        assert_eq!(dev.active, 1);
        dev.buffers[1].text = "dois\nb\n".into();
        dev.buffers[1].observe();
        // troca de aba e volta
        dev.active = 0;
        assert!(dev.buffers[0].undo());
        assert_eq!(dev.buffers[0].text, "um\n");
        assert_eq!(dev.buffers[1].text, "dois\nb\n", "o outro arquivo não mudou");
        assert!(dev.active_buffer().unwrap().text == "um\n");
    }

    #[test]
    fn a_cena_desfaz_e_refaz_criar_apagar_mover_e_renomear() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        let world = dev.scene.nodes.iter().find(|n| n.name == "mundo").unwrap().id;

        let before = dev.scene.clone();
        let id = dev.scene.add(NodeKind::Sprite, Some(world));
        dev.scene_changed(&before);
        assert!(dev.undo_scene(d.path()));
        assert!(dev.scene.node(id).is_none(), "criar foi desfeito");
        assert!(dev.redo_scene(d.path()));
        assert!(dev.scene.node(id).is_some(), "refazer trouxe o nó");

        // mover
        let before = dev.scene.clone();
        dev.scene.node_mut(id).unwrap().x = 111.0;
        dev.scene_changed(&before);
        assert!(dev.undo_scene(d.path()));
        assert_eq!(dev.scene.node(id).unwrap().x, 0.0);
        assert!(dev.redo_scene(d.path()));
        assert_eq!(dev.scene.node(id).unwrap().x, 111.0);

        // renomear
        let before = dev.scene.clone();
        dev.scene.rename(id, "peca");
        dev.scene_changed(&before);
        let old = dev.scene.node(id).unwrap().name.clone();
        assert_eq!(old, "peca");
        assert!(dev.undo_scene(d.path()));
        assert_ne!(dev.scene.node(id).unwrap().name, "peca");

        // apagar
        let before = dev.scene.clone();
        dev.scene.remove(id);
        dev.scene_changed(&before);
        assert!(dev.scene.node(id).is_none());
        assert!(dev.undo_scene(d.path()));
        assert!(dev.scene.node(id).is_some(), "apagar foi desfeito");

        // the restore was written, not only kept in memory
        let text = std::fs::read_to_string(d.path().join("Dev/jogo.json")).unwrap();
        let saved: GameScene = serde_json::from_str(&text).unwrap();
        assert!(saved.node(id).is_some());
    }

    #[test]
    fn a_placa_desfaz_mover_uma_pegada() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.update_pcb();
        assert!(!dev.pcb.footprints.is_empty());
        let before = dev.pcb.footprints[0].clone();
        dev.remember_pcb();
        dev.pcb.footprints[0].x += 10.0;
        dev.pcb.footprints[0].y += 4.0;
        assert!(dev.undo_pcb(d.path()));
        assert_eq!(dev.pcb.footprints[0].x, before.x);
        assert_eq!(dev.pcb.footprints[0].y, before.y);
        assert!(dev.redo_pcb(d.path()));
        assert_eq!(dev.pcb.footprints[0].x, before.x + 10.0);
    }

    #[test]
    fn os_saves_do_dev_são_atômicos_e_limpam_o_temporário() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("Dev/jogo.json");
        write_atomic(&path, "antigo").unwrap();
        write_atomic(&path, "novo").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "novo");
        let leftovers: Vec<String> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty(), "sobrou temporário: {leftovers:?}");
    }

    #[test]
    fn o_save_do_dev_grava_os_buffers_sujos() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("nota.txt"), "salvo").unwrap();
        let mut dev = Dev::default();
        dev.folder = Some(d.path().to_path_buf());
        dev.open_file(d.path(), "nota.txt");
        dev.buffers[0].text = "editado".into();
        dev.buffers[0].observe();
        assert_eq!(dev.unsaved_buffers(), 1);
        dev.save(d.path());
        assert_eq!(dev.unsaved_buffers(), 0);
        assert_eq!(
            std::fs::read_to_string(d.path().join("nota.txt")).unwrap(),
            "editado"
        );
        // e descartar volta ao arquivo salvo
        dev.buffers[0].text = "outra vez".into();
        dev.buffers[0].observe();
        assert_eq!(dev.unsaved_buffers(), 1);
        dev.discard_buffers();
        assert_eq!(dev.unsaved_buffers(), 0);
        assert_eq!(dev.buffers[0].text, "editado");
    }

    #[test]
    fn a_biblioteca_lista_busca_e_insere_símbolos_e_pegadas() {
        assert_eq!(LIB_SYMBOLS.len(), 12);
        assert_eq!(LIB_FOOTPRINTS.len(), 10);
        let nomes: Vec<&str> = LIB_SYMBOLS.iter().map(|s| s.name).collect();
        for n in [
            "resistor", "capacitor", "indutor", "diodo", "led", "transistor", "transistor pnp",
            "CI", "cristal", "conector", "fonte", "terra",
        ] {
            assert!(nomes.contains(&n), "falta {n}");
        }
        let fps: Vec<&str> = LIB_FOOTPRINTS.iter().map(|f| f.name).collect();
        for n in [
            "0402", "0603", "0805", "1206", "SOT-23", "SOIC-8", "DIP-8", "QFP-32", "PAD-1x1",
            "HC-49",
        ] {
            assert!(fps.contains(&n), "falta {n}");
        }
        assert!(library_match("", "LED", "diodo emissor"));
        assert!(library_match("cap", "capacitor", "c farad"));
        assert!(library_match("soic", "SOIC-8", "smd ci"));
        assert!(!library_match("transistor", "resistor", "ohm"));

        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        let before_syms = dev.schematic.comps.len();
        let i = dev.insert_library_symbol(d.path(), Symbol::Transistor);
        assert_eq!(dev.schematic.comps.len(), before_syms + 1);
        assert_eq!(dev.schematic.comps[i].symbol, Symbol::Transistor);
        assert_eq!(dev.sel_comp, Some(i));
        assert!(d.path().join("Dev/esquema.json").is_file());

        let before_fps = dev.pcb.footprints.len();
        let fi = dev.insert_library_footprint(d.path(), "SOIC-8").unwrap();
        assert_eq!(dev.pcb.footprints.len(), before_fps + 1);
        assert_eq!(dev.pcb.footprints[fi].value, "SOIC-8");
        assert_eq!(dev.pcb.footprints[fi].pads.len(), 8);
        assert!(d.path().join("Dev/placa.json").is_file());

        // reabrir o projeto encontra os dois escolhidos
        let mut back = Dev::default();
        back.refresh(d.path());
        assert!(back
            .schematic
            .comps
            .iter()
            .any(|c| c.symbol == Symbol::Transistor));
        assert!(back
            .pcb
            .footprints
            .iter()
            .any(|f| f.value == "SOIC-8" && f.pads.len() == 8));
        assert!(back
            .pcb
            .footprints
            .iter()
            .any(|f| f.reference == dev.pcb.footprints[fi].reference));
    }

    /// `.tsch` e `.tpcb` são pacotes (manifesto + conteúdo), e o caminho de
    /// abrir lê o mesmo JSON de volta nas structs vivas.
    #[test]
    fn os_pacotes_tsch_e_tpcb_vão_e_voltam() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.update_pcb();

        let tsch = Package::new(
            NativeKind::Schematic,
            "esquema",
            serde_json::to_value(&dev.schematic).unwrap(),
        )
        .with_source("Dev/esquema.tsch");
        let tsch_path = d.path().join("Dev/esquema.tsch");
        tsch.save(&tsch_path).unwrap();
        let back = Package::load(&tsch_path).unwrap();
        assert_eq!(back.manifest.kind, NativeKind::Schematic);
        let schematic: Schematic = serde_json::from_value(back.content).unwrap();
        assert_eq!(schematic.comps.len(), dev.schematic.comps.len());
        assert_eq!(schematic.to_csv(), dev.schematic.to_csv());

        let tpcb = Package::new(
            NativeKind::Pcb,
            &dev.pcb.name,
            serde_json::to_value(&dev.pcb).unwrap(),
        );
        let tpcb_path = d.path().join("Dev/placa.tpcb");
        tpcb.save(&tpcb_path).unwrap();
        let back = Package::load(&tpcb_path).unwrap();
        assert_eq!(back.manifest.kind, NativeKind::Pcb);
        let pcb: Pcb = serde_json::from_value(back.content).unwrap();
        assert_eq!(pcb.footprints.len(), dev.pcb.footprints.len());
        assert_eq!(pcb.tracks.len(), dev.pcb.tracks.len());
    }
    #[test]
    fn a_biblioteca_custom_persiste_e_insere_no_esquema_e_na_placa() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.user_library
            .add_footprint(board_lib::CustomFootprint {
                name: "MINHA-2P".into(),
                prefix: "J".into(),
                tags: "custom conector".into(),
                pads: vec![
                    board_lib::PadSpec { x: -1.27, y: 0.0, w: 1.6, h: 1.6, round: true },
                    board_lib::PadSpec { x: 1.27, y: 0.0, w: 1.6, h: 1.6, round: true },
                ],
            })
            .unwrap();
        dev.user_library
            .add_symbol(board_lib::CustomSymbol {
                name: "resistor 10k".into(),
                symbol: Symbol::Resistor,
                tags: "meu resistor".into(),
                value: "10k".into(),
            })
            .unwrap();
        dev.save(d.path());
        assert!(d.path().join("Dev/biblioteca.json").is_file());

        let fi = dev.insert_library_footprint(d.path(), "MINHA-2P").unwrap();
        assert_eq!(dev.pcb.footprints[fi].pads.len(), 2);
        assert_eq!(dev.pcb.footprints[fi].value, "MINHA-2P");
        assert_eq!(dev.pcb.footprints[fi].reference, "J1");

        let qfp = dev.insert_library_footprint(d.path(), "QFP-32").unwrap();
        assert_eq!(dev.pcb.footprints[qfp].pads.len(), 32);
        let pad = dev.insert_library_footprint(d.path(), "PAD-1x1").unwrap();
        assert_eq!(dev.pcb.footprints[pad].pads.len(), 1);
        assert!(dev.pcb.footprints[pad].pads[0].round);
        assert!(dev.insert_library_footprint(d.path(), "NAO-EXISTE").is_none());

        let view = board_lib::find_symbol(&dev.user_library, "resistor 10k").unwrap();
        let i = dev.insert_library_symbol_value(d.path(), view.symbol, Some(view.value.clone()));
        assert_eq!(dev.schematic.comps[i].value, "10k");
        assert_eq!(dev.schematic.comps[i].symbol, Symbol::Resistor);
        let p = dev.insert_library_symbol(d.path(), Symbol::Crystal);
        assert_eq!(dev.schematic.comps[p].value, "16MHz");
        assert_eq!(dev.schematic.comps[p].reference, "Y1");
        let q1 = dev.insert_library_symbol(d.path(), Symbol::Transistor);
        let q2 = dev.insert_library_symbol(d.path(), Symbol::Pnp);
        assert_eq!(dev.schematic.comps[q1].reference, "Q1");
        assert_eq!(dev.schematic.comps[q2].reference, "Q2", "NPN e PNP compartilham a numeração Q");
        assert!(dev.schematic.to_spice().contains("QNPN"));
        assert!(dev.schematic.to_spice().contains("QPNP"));

        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(back.user_library, dev.user_library);
        assert!(back.pcb.footprints.iter().any(|f| f.value == "MINHA-2P" && f.pads.len() == 2));
        assert!(back.pcb.footprints.iter().any(|f| f.value == "QFP-32" && f.pads.len() == 32));
        assert!(back.schematic.comps.iter().any(|c| c.symbol == Symbol::Crystal));
        assert!(back.schematic.comps.iter().any(|c| c.value == "10k"));
    }

    #[test]
    fn as_regras_de_drc_persistem_e_mudam_o_resultado() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.update_pcb();
        dev.pcb.tracks.push(Track {
            a: (5.0, 5.0),
            b: (20.0, 5.0),
            width: 0.12,
            layer: Layer::Top,
            net: "x".into(),
        });
        dev.drc_rules.min_track_width = 0.2;
        dev.recompute_drc();
        assert_eq!(dev.drc_report.count("largura_trilha"), 1);
        assert!(dev.drc.iter().any(|e| e.rule == "largura_trilha"));
        dev.drc_rules.min_track_width = 0.1;
        dev.recompute_drc();
        assert_eq!(dev.drc_report.count("largura_trilha"), 0);

        dev.drc_rules.edge_clearance = 6.0;
        dev.recompute_drc();
        assert!(dev.drc_report.count("borda") >= 1, "{:?}", dev.drc_report.by_rule);
        dev.save(d.path());
        assert!(d.path().join("Dev/drc-regras.json").is_file());
        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(back.drc_rules.edge_clearance, 6.0);
        assert!(back.drc_report.count("borda") >= 1);
        assert!(board_drc::report_lines(&back.drc_report).iter().any(|l| l.contains("borda")));
    }

    #[test]
    fn o_simulador_roda_transiente_e_varredura_pelo_painel() {
        let c = Circuit {
            nodes: 3,
            parts: vec![
                Part::Fonte { a: 1, b: 0, volts: 10.0 },
                Part::Resistor { a: 1, b: 2, ohms: 1000.0 },
                Part::Capacitor { a: 2, b: 0, farads: 1e-6 },
            ],
        };
        let mut setup = board_spice::SimSetup::default();
        setup.mode = board_spice::SimMode::Tran;
        setup.dt = 1e-5;
        setup.steps = 50;
        let out = board_spice::run(&c, &setup).unwrap();
        let lines = board_spice::summary_lines(&out);
        assert!(lines.iter().any(|l| l.contains("nó 2")), "{lines:?}");
        setup.mode = board_spice::SimMode::Sweep;
        setup.part = 0;
        setup.from = 0.0;
        setup.to = 10.0;
        setup.step = 2.5;
        let out = board_spice::run(&c, &setup).unwrap();
        let lines = board_spice::summary_lines(&out);
        assert!(lines[0].contains("5 pontos"), "{lines:?}");
    }

    #[test]
    fn o_esquema_mostra_seis_simbolos_e_os_demais_no_menu() {
        assert_eq!(SCH_QUICK_SYMBOLS.len(), 6);
        assert_eq!(SCH_QUICK_SYMBOLS.len() + SCH_MORE_SYMBOLS.len(), 12);
        let all: Vec<Symbol> = SCH_QUICK_SYMBOLS
            .iter()
            .chain(SCH_MORE_SYMBOLS.iter())
            .map(|(sym, _)| *sym)
            .collect();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(*a, *b, "cada símbolo aparece uma vez só");
            }
        }
        assert_eq!(
            SCH_QUICK_SYMBOLS.iter().map(|(sym, _)| *sym).collect::<Vec<_>>(),
            vec![
                Symbol::Resistor,
                Symbol::Capacitor,
                Symbol::Inductor,
                Symbol::Diode,
                Symbol::Ground,
                Symbol::Source,
            ]
        );
    }
}
