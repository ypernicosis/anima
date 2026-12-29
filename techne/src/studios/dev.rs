//! Dev studio: três áreas com a gramática de suas referências.
//!
//! - **techne engine** — a engine 3D própria (`motor`): editor de **jogo 3d**
//!   (`.tanima`/`.tcena`/`.tmat`, árvore, inspetor, preview software, play e
//!   bundle `anima.game` v2, em `jogo3d.rs`) com a ferramenta interna de
//!   **construção de cidade/cenários** (crate `cinematica`, `.tcidade` em
//!   `Dev/cenas/`, árvores, quarteirões, cidade, texturas procedurais, render
//!   em CPU e exportação de `.tmodel`/`.obj` para os cenários do jogo, em
//!   `cine.rs`; a origem na skill cinematic-blender-shots é só referência).
//! - **ide** — Zed: file tree, tabs, breadcrumbs, line numbers, real syntax
//!   colour, modification gutter, command palette, find, terminal e LSP.
//! - **pcb** — KiCad: `esquema | placa | biblioteca | simulação`, rail de
//!   ferramentas, camadas com cores, DRC e ratsnest. A EDA engine é a de
//!   `techne_core::eda`.
//!
//! O projeto 2D antigo (`Dev/jogo.json`) não é mais carregado: o arquivo é
//! preservado no cofre e a interface só avisa que o formato foi aposentado.
//! O texto do IDE vive em `text.rs`; a prancha/EDA em `board_*`.

mod board_drc;
mod board_lib;
mod board_spice;
mod cine;
mod code_lsp;
mod code_parse;
mod code_search;
mod code_terminal;
mod jogo3d;
mod keymap;
mod pcb_preview;
mod pcb_ui;
mod peel;
mod safe_path;
mod synth;
mod text;

use crate::app::App;
use crate::studios::{header, Studio};
use crate::theme::Palette;
use board_lib::library_match;
#[allow(unused_imports)]
use board_lib::{LIB_FOOTPRINTS, LIB_SYMBOLS};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use techne_core::dev::{solve, Circuit, Part, Solution};
use techne_core::eda::{
    Comp, DrcError, DrcReport, DrcRules, Label, Layer, Pcb, Schematic, Symbol, Track, Via, Wire,
};
use techne_core::native::Package;
use techne_core::spice::AnalysisResult;
use text::{Buffer, Lang};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// techne engine: motor de jogos 3D (`.tanima`/`.tcena`/`.tmat`) com as
    /// ferramentas de construção de cidade dentro do mesmo editor.
    #[default]
    Engine,
    /// IDE: código, terminal, busca e LSP.
    Ide,
    /// PCB: esquema, placa, biblioteca e simulação.
    Pcb,
}

impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Mode::Engine => "engine",
            Mode::Ide => "ide",
            Mode::Pcb => "pcb",
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Mode::Engine => "techne engine",
            Mode::Ide => "techne IDE",
            Mode::Pcb => "techne eda",
        }
    }

    #[allow(dead_code)]
    pub fn icon(self) -> &'static str {
        match self {
            Mode::Engine => crate::icons::PUZZLE,
            Mode::Ide => crate::icons::CODE,
            Mode::Pcb => crate::icons::COMPONENT,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Mode::Engine => 0,
            Mode::Ide => 1,
            Mode::Pcb => 2,
        }
    }

    pub fn from_index(i: usize) -> Mode {
        match i {
            1 => Mode::Ide,
            2 => Mode::Pcb,
            _ => Mode::Engine,
        }
    }

    /// Aceita as chaves novas (`engine`, `ide`, `pcb`) e as antigas do
    /// `dev.json`: `jogo`/`game` caem em Engine/Jogo 3D, `motor`/`cinematica`
    /// abrem a ferramenta de construção de cidade/cenários, `codigo`/`code` em
    /// IDE e `placa`/`pcb` em PCB (veja `EngineWorkspace::from_legacy_key`).
    #[allow(dead_code)]
    pub fn from_key(s: &str) -> Option<Mode> {
        decode_mode_key(s).map(|(mode, _)| mode)
    }

    /// Decodifica a chave antiga e devolve o workspace implícito, quando há.
    pub fn decode_key(s: &str) -> Option<(Mode, Option<EngineWorkspace>)> {
        decode_mode_key(s)
    }
}

fn decode_mode_key(s: &str) -> Option<(Mode, Option<EngineWorkspace>)> {
    let key = normalize_key(s);
    match key.as_str() {
        "engine" => Some((Mode::Engine, None)),
        "ide" | "codigo" | "code" | "zed" => Some((Mode::Ide, None)),
        "pcb" | "placa" | "board" | "kicad" => Some((Mode::Pcb, None)),
        _ => {
            let ws = EngineWorkspace::from_legacy_mode(&key)?;
            Some((Mode::Engine, Some(ws)))
        }
    }
}

/// Os dois workspaces da área Engine.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EngineWorkspace {
    #[default]
    Jogo3D,
    Cidade,
}

impl EngineWorkspace {
    pub fn key(self) -> &'static str {
        match self {
            EngineWorkspace::Jogo3D => "jogo3d",
            EngineWorkspace::Cidade => "cidade",
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            EngineWorkspace::Jogo3D => "jogo 3d",
            EngineWorkspace::Cidade => "construção de cidade",
        }
    }

    pub fn index(self) -> usize {
        match self {
            EngineWorkspace::Jogo3D => 0,
            EngineWorkspace::Cidade => 1,
        }
    }

    pub fn from_index(i: usize) -> EngineWorkspace {
        if i == 1 {
            EngineWorkspace::Cidade
        } else {
            EngineWorkspace::Jogo3D
        }
    }

    #[allow(dead_code)]
    pub fn from_key(s: &str) -> Option<EngineWorkspace> {
        match normalize_key(s).as_str() {
            "jogo3d" | "jogo" | "game" | "godot" | "3d" | "cena3d" | "jogo 3d" | "jogo_3d" => {
                Some(EngineWorkspace::Jogo3D)
            }
            "cidade" | "cinematica" | "cine" | "motor" | "city" | "engine" => {
                Some(EngineWorkspace::Cidade)
            }
            _ => None,
        }
    }

    /// Chave antiga do `mode` que carrega um workspace implícito. `"engine"`
    /// é a chave nova genérica e por isso não aparece aqui.
    pub fn from_legacy_mode(s: &str) -> Option<EngineWorkspace> {
        match normalize_key(s).as_str() {
            "jogo" | "game" | "godot" | "jogo3d" | "3d" => Some(EngineWorkspace::Jogo3D),
            "motor" | "cinematica" | "cine" | "cidade" => Some(EngineWorkspace::Cidade),
            _ => None,
        }
    }
}

fn normalize_key(s: &str) -> String {
    s.trim()
        .to_ascii_lowercase()
        .replace('ó', "o")
        .replace('á', "a")
        .replace('é', "e")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PlacaView {
    Esquema,
    #[default]
    Placa,
    Montagem,
    /// Legacy tab key: opens the library drawer over the current stage.
    Biblioteca,
    /// Legacy tab key: opens the simulation drawer in the schematic.
    Sim,
}

impl PlacaView {
    pub fn index(self) -> usize {
        match self {
            PlacaView::Esquema => 0,
            PlacaView::Montagem => 2,
            PlacaView::Biblioteca => 3,
            _ => 1,
        }
    }

    pub fn from_index(i: usize) -> PlacaView {
        match i {
            0 => PlacaView::Esquema,
            2 => PlacaView::Montagem,
            3 => PlacaView::Biblioteca,
            _ => PlacaView::Placa,
        }
    }

    /// One of the three real stages (`esquema`, `placa`, `montagem`).
    pub fn stage(self) -> PlacaView {
        match self {
            PlacaView::Esquema | PlacaView::Sim => PlacaView::Esquema,
            PlacaView::Montagem => PlacaView::Montagem,
            _ => PlacaView::Placa,
        }
    }

    #[allow(dead_code)]
    pub fn from_key(s: &str) -> Option<PlacaView> {
        match s.trim().to_ascii_lowercase().replace('ó', "o").as_str() {
            "esquema" | "schematic" | "sch" => Some(PlacaView::Esquema),
            "placa" | "board" | "pcb" => Some(PlacaView::Placa),
            "montagem" | "assembly" | "solda" => Some(PlacaView::Montagem),
            "biblioteca" | "library" | "lib" => Some(PlacaView::Biblioteca),
            "sim" | "simulacao" | "spice" => Some(PlacaView::Sim),
            _ => None,
        }
    }
}

/// A snapshot of the whole PCB document for the unified undo stack.
#[derive(Clone)]
pub(crate) struct PcbSnap {
    pub schematic: Schematic,
    pub pcb: Pcb,
    pub rules: DrcRules,
    pub montagem: BTreeMap<String, bool>,
    pub user_library: board_lib::UserLibrary,
}

/// A board object picked on the canvas (for repeated-click candidate cycling).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BoardPick {
    Pad(usize, usize),
    Via(usize),
    Track(usize),
    Fp(usize),
}

/// External on-disk change to the PCB documents waiting for the user's
/// choice ([recarregar] or [manter o meu]).
#[derive(Clone, Debug, Default)]
pub struct ExternalChange {
    /// Changed relative paths (e.g. `Dev/placa.json`).
    pub files: Vec<String>,
    /// New disk state captured for the "manter o meu" acknowledgement.
    pub state: BTreeMap<String, u64>,
    pub pcb: Option<Pcb>,
    pub schematic: Option<Schematic>,
    pub rules: Option<DrcRules>,
    pub errors: Vec<String>,
}

/// One stored PCB revision (`Dev/historico/*.json`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryDoc {
    pub time: String,
    #[serde(default)]
    pub label: String,
    pub schematic: Schematic,
    pub pcb: Pcb,
    #[serde(default)]
    pub rules: DrcRules,
    #[serde(default)]
    pub montagem: BTreeMap<String, bool>,
    #[serde(default)]
    pub user_library: board_lib::UserLibrary,
}

/// Editor state for a new footprint or symbol in the project library.
#[derive(Clone, Debug)]
pub struct PartEditor {
    /// true = symbol, false = footprint.
    pub symbol: bool,
    pub name: String,
    pub prefix: String,
    pub tags: String,
    pub value: String,
    pub glyph: Symbol,
    pub pads: Vec<board_lib::PadSpec>,
    pub msg: Option<String>,
}

/// Data kept for the small line chart of transient/sweep results.
#[derive(Clone, Debug, Default)]
pub(crate) struct SimPlot {
    pub title: String,
    pub x: Vec<f64>,
    pub series: Vec<(String, Vec<f64>)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SchTool {
    Select,
    Place(Symbol),
    Wire,
    Label,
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

type TrackDrag = (usize, egui::Pos2, (f32, f32), (f32, f32));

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

fn file_mtime(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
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
    /// Chave nova `engine | ide | pcb`; chaves antigas são aceitas na leitura.
    #[serde(default)]
    mode: String,
    /// Workspace da Engine: `jogo3d | cidade`.
    #[serde(default)]
    engine_workspace: String,
    /// Caminho do último projeto `.tanima` aberto (relativo ao cofre ou absoluto).
    #[serde(default)]
    jogo3d_project: String,
}

pub struct Dev {
    pub mode: Mode,
    pub engine_ws: EngineWorkspace,
    /// Dock inferior visível na área Engine (oculto por padrão: o editor 3D usa a tela inteira).
    pub engine_dock_open: bool,
    pub placa_view: PlacaView,
    /// Workspace Jogo 3D da Engine (projeto `.tanima`, cena `.tcena`, preview e play).
    pub jogo3d: jogo3d::Jogo3D,
    /// Ferramenta de construção de cidade/cenários da Engine (`cinematica`, originada da skill
    /// cinematic-blender-shots), em `cine.rs`.
    pub cine: cine::CineState,
    /// Aviso discreto quando o antigo `Dev/jogo.json` ainda existe no cofre.
    pub legacy_notice: Option<String>,
    pub folder: Option<PathBuf>,
    folder_from_env: bool,
    files: Vec<String>,
    listed_root: bool,
    pub buffers: Vec<Buffer>,
    active: usize,
    pub output: String,
    running: Option<Receiver<String>>,
    child: Option<Arc<Mutex<Option<std::process::Child>>>>,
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
    /// Reference designators overlay (refs), separate from silkscreen.
    pub show_refs: bool,
    /// F.SilkS silkscreen visibility, separate from references.
    pub show_silk: bool,
    /// B.SilkS silkscreen visibility.
    pub show_silk_bottom: bool,
    pub show_grid: bool,
    /// Edge.Cuts visibility, separate from the grid.
    pub show_edge: bool,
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
    pub expanded: BTreeSet<String>,
    pub palette_open: bool,
    pub palette_query: String,
    pub palette_sel: usize,
    pub find_open: bool,
    pub find_query: String,
    pub find_at: usize,
    find_jump: Option<(usize, usize)>,
    editor_id: Option<egui::Id>,
    /// Aba com alterações aguardando confirmação de fechamento.
    close_ask: Option<String>,
    /// Última varredura de modificação externa dos buffers abertos.
    buffer_poll: Option<std::time::Instant>,
    /// Code mode: global search panel, integrated terminal and optional LSP.
    code_search: code_search::SearchPanel,
    terminal: code_terminal::Terminal,
    lsp: code_lsp::LspPanel,
    /// Lines (0-based fold heads) collapsed in the active editor.
    folded: BTreeSet<usize>,
    drag_comp: Option<(usize, egui::Pos2, f32, f32)>,
    drag_fp: Option<(usize, egui::Pos2, f32, f32)>,
    drag_pad: Option<(usize, usize, egui::Pos2, f32, f32)>,
    drag_track: Option<TrackDrag>,
    drag_via: Option<(usize, egui::Pos2, f32, f32)>,
    pcb_zoom: f32,
    /// Screen pan of each canvas (pixels) around the fitted centre.
    pub pcb_pan: egui::Vec2,
    pub sch_pan: egui::Vec2,
    /// Unified PCB undo/redo: schematic + board together.
    pcb_undo: Vec<PcbSnap>,
    pcb_redo: Vec<PcbSnap>,
    /// What the board stack tells the unified history.
    pub(crate) pcb_history: crate::studios::history::Feed,
    library_query: String,
    /// Inspector tab on the right dock: 0 objeto, 1 redes, 2 camadas, 3 verificação.
    pub inspector_tab: u8,
    /// Library drawer (opened by `B` or the top-bar button).
    pub library_open: bool,
    /// Value placed with the armed symbol.
    pub sch_place_value: String,
    /// Footprint armed for placement (name, template).
    pub arm_fp: Option<(String, techne_core::eda::Footprint)>,
    /// Inline feedback shown inside the current sheet/drawer (text, is_error).
    pub(crate) sheet_msg: Option<(String, bool)>,
    /// Inspector width (drag handle) and collapsed state (`⌘\`).
    pub(crate) inspector_w: f32,
    pub inspector_open: bool,
    /// One-shot focus request for the first inspector field (`E`).
    pub(crate) inspector_focus: bool,
    /// Debounced preference writes (`Dev/preferencias-pcb.json`).
    pub(crate) prefs_dirty: bool,
    prefs_last_edit: Option<std::time::Instant>,
    /// Revision counter for derived board caches (ratsnest, nets).
    pub(crate) pcb_rev: u64,
    pub(crate) ratsnest_cache: Option<(u64, Vec<((f32, f32), (f32, f32), String)>)>,
    /// (name, pads, islands, routed length mm) per board net, cached by rev.
    pub(crate) nets_cache: Option<(u64, Vec<(String, usize, usize, f32)>)>,
    /// Repeated-click candidate on the board canvas.
    pub(crate) click_pick: Option<(egui::Pos2, BoardPick)>,
    /// Multi-selection of footprints (marquee) and its drag rectangle.
    pub(crate) sel_fps: BTreeSet<usize>,
    pub(crate) marquee: Option<(egui::Pos2, egui::Pos2)>,
    /// Cached S-expression passed to the preview modal (regenerated on edit).
    pub(crate) preview_text: String,
    pub(crate) preview_text_rev: u64,
    /// Simulation drawer in the schematic.
    pub sim_open: bool,
    pub sim_derived: Option<techne_core::eda::sim::Derived>,
    pub sim_manual: bool,
    /// Fabrication review sheet.
    pub fab_open: bool,
    pub fab_report: Option<techne_core::eda::fab::FabReport>,
    /// Verification (ERC / DRC / parity) state.
    pub erc_report: DrcReport,
    pub parity_report: DrcReport,
    pub checks_stale: bool,
    /// Temporary marker of the last finding jumped to: (x, y, label).
    pub finding_marker: Option<(f32, f32, String)>,
    /// Cross-probed net highlight.
    pub sel_net: Option<String>,
    /// Assembly stage: soldered checkboxes and selection.
    pub montagem: BTreeMap<String, bool>,
    pub montagem_sel: Option<String>,
    pub montagem_query: String,
    /// Two-click confirmation for resetting the assembly progress.
    pub montagem_reset_armed: bool,
    /// Isometric preview in the assembly stage and its orbit angles.
    pub montage_3d: bool,
    pub montage_yaw: f32,
    pub montage_pitch: f32,
    /// Gerber viewer: layers/drills read from the fabrication package, which
    /// of them are visible, and the independent verification report.
    pub gerber_open: bool,
    /// Real board preview: 2D by `techne_render` (GPU/CPU), 3D raytracing by
    /// `techne_eda_3d`, plus `techne_eda_fab` ZIP export from the modal.
    pub(crate) pcb_preview: pcb_preview::PcbPreviewState,
    pub gerber_layers: Vec<techne_core::eda::gerber::GerberLayer>,
    pub gerber_drills: Vec<techne_core::eda::gerber::Drill>,
    pub gerber_visible: Vec<bool>,
    pub gerber_show_drills: bool,
    pub gerber_verify: Option<techne_core::eda::gerber::VerifyReport>,
    pub gerber_msg: Option<String>,
    /// True when the fab package on disk differs from the current board.
    pub gerber_stale: bool,
    pub gerber_zoom: f32,
    pub gerber_pan: egui::Vec2,
    /// One-shot focus for the library search field when the drawer opens.
    pub library_focus: bool,
    /// Finding waiting for an exclusion comment (inspector › verificação).
    pub excl_edit: Option<(DrcError, String)>,
    /// New footprint/symbol editor sheet (`nova peça`).
    pub part_editor: Option<PartEditor>,
    /// Version history sheet (`Dev/historico/`).
    pub history_open: bool,
    pub history_sel: Option<String>,
    last_history: Option<String>,
    /// External-change watcher for `Dev/esquema.json`, the board file and
    /// `Dev/drc-regras.json` (`pcb_disk_state` = per-file hashes last
    /// read/written by this app).
    pcb_disk_state: Option<BTreeMap<String, u64>>,
    pcb_disk_poll: Option<std::time::Instant>,
    pub external_change: Option<ExternalChange>,
    /// Multi-pane workbench ("bancada"): 3D + board + schematic at once,
    /// each with its own camera (read-only, linked selection).
    pub split_open: bool,
    pub split_board_zoom: f32,
    pub split_board_pan: egui::Vec2,
    pub split_sch_zoom: f32,
    pub split_sch_pan: egui::Vec2,
    pub split_3d_zoom: f32,
    pub split_3d_pan: egui::Vec2,
    pub split_3d_yaw: f32,
    pub split_3d_pitch: f32,
    /// Review-before-apply sheets.
    pub sync_preview: Option<(Pcb, techne_core::eda::SyncReport)>,
    pub import_preview: Option<(Pcb, techne_core::eda::kicad::ImportReport, String)>,
    pub new_project_open: bool,
    pub new_name: String,
    pub new_w: String,
    pub new_h: String,
    /// New-project template: 0 empty, 1 divider, 2 supply, 3 RC filter.
    pub new_template: u8,
    /// Unified search palette for the PCB area.
    pub pcb_palette_open: bool,
    pub pcb_palette_query: String,
    pub pcb_palette_sel: usize,
    /// Placement/routing gesture bases for cancel and single-step undo.
    pub route_base: Option<Box<PcbSnap>>,
    pub wire_base: Option<Box<PcbSnap>>,
    /// Snapshot captured when a property field gains focus; pushed on change.
    pub edit_before: Option<Box<PcbSnap>>,
    pub edit_label: String,
    pub edit_changed: bool,
    /// Autosave/checks state.
    pcb_dirty: bool,
    pcb_last_edit: Option<std::time::Instant>,
    pcb_saved_at: Option<String>,
    pcb_save_error: Option<String>,
    pcb_check_due: Option<std::time::Instant>,
    /// Camera focus request (world mm) from palette/finding.
    pub focus_pcb: Option<(f32, f32)>,
    pub focus_sch: Option<(f32, f32)>,
    /// More stage/inspector state.
    pub sel_via: Option<usize>,
    pub sel_label: Option<usize>,
    drag_label: Option<(usize, egui::Pos2, f32, f32)>,
    pub sch_dirty: bool,
    pub net_query: String,
    /// Text filter for the verification findings list.
    pub check_query: String,
    /// Verification tab: 0 ERC, 1 DRC, 2 parity.
    pub check_tab: u8,
    pub rules_reset_armed: bool,
    pub library_recent: Vec<String>,
    pub track_width: f32,
    pub via_size: f32,
    pub via_drill: f32,
    pub sim_plot: Option<SimPlot>,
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
        // The demo board starts as generated from the schematic (origin esquema).
        let _ = pcb.sync_from_schematic(
            &schematic,
            &board_lib::template_map(&board_lib::UserLibrary::default()),
        );
        let drc_rules = DrcRules::default();
        let drc = pcb.drc_with(&drc_rules);
        let drc_report = DrcReport::from_violations(drc.clone());
        let erc_report = DrcReport::from_violations(schematic.erc());
        let parity_report = DrcReport::from_violations(pcb.parity(&schematic));
        Dev {
            mode: Mode::Engine,
            engine_ws: EngineWorkspace::Jogo3D,
            engine_dock_open: false,
            placa_view: PlacaView::Placa,
            jogo3d: jogo3d::Jogo3D::default(),
            cine: cine::CineState::default(),
            legacy_notice: None,
            folder: None,
            folder_from_env: false,
            files: Vec::new(),
            listed_root: false,
            buffers: Vec::new(),
            active: 0,
            output: String::new(),
            running: None,
            child: None,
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
            show_silk: true,
            show_silk_bottom: true,
            show_grid: true,
            show_edge: true,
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
            expanded: BTreeSet::new(),
            palette_open: false,
            palette_query: String::new(),
            palette_sel: 0,
            find_open: false,
            find_query: String::new(),
            find_at: 0,
            find_jump: None,
            editor_id: None,
            close_ask: None,
            buffer_poll: None,
            code_search: code_search::SearchPanel::new(),
            terminal: code_terminal::Terminal::new(),
            lsp: code_lsp::LspPanel::default(),
            folded: BTreeSet::new(),
            drag_comp: None,
            drag_fp: None,
            drag_pad: None,
            drag_track: None,
            drag_via: None,
            pcb_zoom: 1.0,
            pcb_pan: egui::Vec2::ZERO,
            sch_pan: egui::Vec2::ZERO,
            pcb_undo: Vec::new(),
            pcb_redo: Vec::new(),
            pcb_history: crate::studios::history::Feed::fresh(),
            library_query: String::new(),
            inspector_tab: 0,
            library_open: false,
            sch_place_value: String::new(),
            arm_fp: None,
            sheet_msg: None,
            inspector_w: 328.0,
            inspector_open: true,
            inspector_focus: false,
            prefs_dirty: false,
            prefs_last_edit: None,
            pcb_rev: 0,
            ratsnest_cache: None,
            nets_cache: None,
            click_pick: None,
            sel_fps: BTreeSet::new(),
            marquee: None,
            preview_text: String::new(),
            preview_text_rev: u64::MAX,
            sim_open: false,
            sim_derived: None,
            sim_manual: false,
            fab_open: false,
            fab_report: None,
            erc_report,
            parity_report,
            checks_stale: false,
            finding_marker: None,
            sel_net: None,
            montagem: BTreeMap::new(),
            montagem_sel: None,
            montagem_query: String::new(),
            montagem_reset_armed: false,
            montage_3d: false,
            montage_yaw: -35.0,
            montage_pitch: 38.0,
            gerber_open: false,
            pcb_preview: pcb_preview::PcbPreviewState::default(),
            gerber_layers: Vec::new(),
            gerber_drills: Vec::new(),
            gerber_visible: Vec::new(),
            gerber_show_drills: true,
            gerber_verify: None,
            gerber_msg: None,
            gerber_stale: false,
            gerber_zoom: 1.0,
            gerber_pan: egui::Vec2::ZERO,
            library_focus: false,
            excl_edit: None,
            part_editor: None,
            history_open: false,
            history_sel: None,
            last_history: None,
            pcb_disk_state: None,
            pcb_disk_poll: None,
            external_change: None,
            split_open: false,
            split_board_zoom: 1.0,
            split_board_pan: egui::Vec2::ZERO,
            split_sch_zoom: 1.0,
            split_sch_pan: egui::Vec2::ZERO,
            split_3d_zoom: 1.0,
            split_3d_pan: egui::Vec2::ZERO,
            split_3d_yaw: -35.0,
            split_3d_pitch: 38.0,
            sync_preview: None,
            import_preview: None,
            new_project_open: false,
            new_name: String::new(),
            new_w: "100".into(),
            new_h: "80".into(),
            new_template: 0,
            pcb_palette_open: false,
            pcb_palette_query: String::new(),
            pcb_palette_sel: 0,
            route_base: None,
            wire_base: None,
            edit_before: None,
            edit_label: String::new(),
            edit_changed: false,
            pcb_dirty: false,
            pcb_last_edit: None,
            pcb_saved_at: None,
            pcb_save_error: None,
            pcb_check_due: None,
            focus_pcb: None,
            focus_sch: None,
            sel_via: None,
            sel_label: None,
            drag_label: None,
            sch_dirty: false,
            net_query: String::new(),
            check_query: String::new(),
            check_tab: 1,
            rules_reset_armed: false,
            library_recent: Vec::new(),
            track_width: 0.25,
            via_size: 0.8,
            via_drill: 0.4,
            sim_plot: None,
            exit_ask: None,
        }
    }
}

fn cfg_path(root: &Path) -> PathBuf {
    techne_core::vault::config_dir(root)
        .join("techne")
        .join("dev.json")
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
    /// A área Engine ocupa a tela inteira; o dock inferior fica oculto até o usuário pedir
    /// «painéis» (o dock continua disponível nas outras áreas e por toggle explícito).
    pub(crate) fn engine_uses_full_screen(&self) -> bool {
        self.mode == Mode::Engine && !self.engine_dock_open
    }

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
        self.legacy_notice = root.join("Dev/jogo.json").is_file().then(|| {
            "Dev/jogo.json (projeto 2D antigo) foi aposentado; o arquivo permanece preservado no cofre.".to_string()
        });
        self.montagem = std::fs::read_to_string(root.join("Dev/montagem.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| serde_json::from_value(v["soldados"].clone()).ok())
            .unwrap_or_default();
        if std::env::var("TECHNE_PCB_3D").is_ok() {
            self.montage_3d = true;
        }
        if let Some(v) = std::fs::read_to_string(root.join("Dev/preferencias-pcb.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        {
            if let Some(f) = v["track_width"].as_f64() {
                self.track_width = (f as f32).clamp(0.1, 4.0);
            }
            if let Some(f) = v["via_size"].as_f64() {
                self.via_size = (f as f32).clamp(0.4, 2.0);
            }
            if let Some(f) = v["via_drill"].as_f64() {
                self.via_drill = (f as f32).clamp(0.2, 1.5);
            }
            if let Some(arr) = v["library_recent"].as_array() {
                self.library_recent = arr
                    .iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .take(6)
                    .collect();
            }
            if let Some(t) = v["inspector_tab"].as_u64() {
                self.inspector_tab = (t as u8).min(3);
            }
            if let Some(b) = v["montage_3d"].as_bool() {
                self.montage_3d = b;
            }
            if let Some(f) = v["montage_yaw"].as_f64() {
                self.montage_yaw = f as f32;
            }
            if let Some(f) = v["montage_pitch"].as_f64() {
                self.montage_pitch = (f as f32).clamp(5.0, 85.0);
            }
            if let Some(b) = v["show_refs"].as_bool() {
                self.show_refs = b;
            }
            if let Some(b) = v["show_silk"].as_bool() {
                self.show_silk = b;
            }
            if let Some(b) = v["show_silk_bottom"].as_bool() {
                self.show_silk_bottom = b;
            }
            if let Some(b) = v["show_grid"].as_bool() {
                self.show_grid = b;
            }
            if let Some(b) = v["show_edge"].as_bool() {
                self.show_edge = b;
            }
            if let Some(b) = v["show_top"].as_bool() {
                self.show_top = b;
            }
            if let Some(b) = v["show_bottom"].as_bool() {
                self.show_bottom = b;
            }
            if let Some(b) = v["show_ratsnest"].as_bool() {
                self.show_ratsnest = b;
            }
            if let Some(f) = v["inspector_w"].as_f64() {
                self.inspector_w = (f as f32).clamp(260.0, 420.0);
            }
            if let Some(b) = v["inspector_open"].as_bool() {
                self.inspector_open = b;
            }
        }
        self.sheet_msg = None;
        self.prefs_dirty = false;
        self.prefs_last_edit = None;
        self.click_pick = None;
        self.sim_derived = None;
        self.gerber_stale = false;
        self.bump_pcb_rev();
        self.recompute_checks();
        self.pcb_dirty = false;
        self.pcb_last_edit = None;
        self.pcb_check_due = None;
        self.pcb_save_error = None;
        self.pcb_saved_at = Some("salvo".into());
        if self.solution.is_none() {
            self.solution = solve(&self.circuit).ok();
        }
        // Chave nova (`engine`/`ide`/`pcb`) ou antiga (`jogo`/`motor`/
        // `codigo`/`placa`) — a antiga pode trazer o workspace implícito.
        // A techne engine sempre abre na engine de jogo 3D. O antigo
        // `engine_workspace` e as chaves legadas de cidade continuam sendo
        // lidos sem erro, mas não sequestram mais a tela inicial: as
        // ferramentas de cidade são abertas como ferramenta dentro da engine
        // (ou por TECHNE_DEV_TAB=cidade, usado em capturas/testes).
        let env_mode = std::env::var("TECHNE_DEV_MODE")
            .ok()
            .and_then(|s| Mode::decode_key(&s));
        let cfg_mode = Mode::decode_key(&cfg.mode);
        let (mode, _) = env_mode.or(cfg_mode).unwrap_or((Mode::Engine, None));
        self.mode = mode;
        self.engine_ws = EngineWorkspace::Jogo3D;
        self.jogo3d = jogo3d::Jogo3D::default();
        if !cfg.jogo3d_project.trim().is_empty() {
            let path = PathBuf::from(&cfg.jogo3d_project);
            let path = if path.is_absolute() {
                path
            } else {
                root.join(path)
            };
            if path.is_file() {
                match jogo3d::Jogo3D::load_project(&path) {
                    Ok(loaded) => self.jogo3d = loaded,
                    Err(e) => {
                        self.jogo3d.status =
                            format!("não consegui abrir o projeto 3D {}: {e}", path.display());
                    }
                }
            } else {
                self.jogo3d.status =
                    format!("projeto 3D do dev.json não encontrado: {}", path.display());
            }
        }
        if let Ok(t) = std::env::var("TECHNE_DEV_TAB") {
            self.apply_legacy_tab(&t);
        }
        if let Ok(open) = std::env::var("TECHNE_DEV_OPEN") {
            self.open_file(root, &open);
        }
        // A screenshot driver can start the play already running; the input
        // itself comes from `TECHNE_DEV_PLAY` in `Jogo3D::advance_play`.
        if std::env::var("TECHNE_DEV_PLAY").is_ok() {
            if let Err(e) = self.jogo3d.play_start(root) {
                self.jogo3d.status = format!("play automático não iniciou: {e}");
            }
        }
        self.pcb_disk_state = Some(self.pcb_disk_state_of(root));
        self.pcb_disk_poll = None;
        self.external_change = None;
        // Screenshot/capture helper: open the Gerber viewer on start (export
        // the package first when it does not exist yet).
        if std::env::var("TECHNE_PCB_GERBER").is_ok() {
            let slug = techne_core::techne::slug(&self.pcb.name);
            let dir = root.join("Dev/fabricacao").join(&slug);
            if !dir.join("F_Cu.gbr").is_file() {
                let _ =
                    techne_core::eda::fab::write_fab_package(root, &self.pcb, &self.pcb.name, 0, 0);
            }
            self.open_gerber(root);
        }
        if std::env::var("TECHNE_PCB_SPLIT").is_ok() {
            self.split_open = true;
        }
    }

    /// The old `TECHNE_DEV_TAB` names still open the right workspace.
    fn apply_legacy_tab(&mut self, t: &str) {
        match normalize_key(t).as_str() {
            "placa" | "board" | "pcb" | "kicad" => {
                self.mode = Mode::Pcb;
                self.placa_view = PlacaView::Placa;
            }
            "esquema" | "schematic" | "sch" => {
                self.mode = Mode::Pcb;
                self.placa_view = PlacaView::Esquema;
            }
            "biblioteca" | "library" | "lib" => {
                self.mode = Mode::Pcb;
                self.placa_view = PlacaView::Biblioteca;
            }
            "montagem" | "assembly" | "solda" => {
                self.mode = Mode::Pcb;
                self.placa_view = PlacaView::Montagem;
            }
            "sim" | "simulacao" | "spice" => {
                self.mode = Mode::Pcb;
                self.placa_view = PlacaView::Sim;
            }
            "projeto" | "code" | "codigo" | "zed" | "ide" | "script" => {
                self.mode = Mode::Ide;
            }
            "motor" | "cinematica" | "cine" | "cidade" => {
                self.mode = Mode::Engine;
                self.engine_ws = EngineWorkspace::Cidade;
            }
            "filme" | "previa" | "preview" | "movie" => {
                self.mode = Mode::Engine;
                self.engine_ws = EngineWorkspace::Jogo3D;
                self.jogo3d.tab = jogo3d::JogoTab::Filme;
            }
            "peel" | "textura" | "texturas" | "foto" => {
                self.mode = Mode::Engine;
                self.engine_ws = EngineWorkspace::Jogo3D;
                self.jogo3d.tab = jogo3d::JogoTab::Peel;
            }
            "mapsynth" | "synth" | "superficies" | "materiais-procedurais" => {
                self.mode = Mode::Engine;
                self.engine_ws = EngineWorkspace::Jogo3D;
                self.jogo3d.tab = jogo3d::JogoTab::Synth;
            }
            "jogo3d" | "jogo" | "game" | "godot" | "3d" | "cena3d" | "engine" | "luz" | "light"
            | "assetlib" | "assets" | "2d" => {
                self.mode = Mode::Engine;
                self.engine_ws = EngineWorkspace::Jogo3D;
            }
            _ => {}
        }
    }

    pub fn save(&mut self, root: &Path) {
        // Grava primeiro o projeto 3D (inclusive um projeto novo sem .tanima,
        // em `Dev/jogo3d/projeto.tanima`) para o dev.json já guardar o caminho.
        self.save_jogo3d(root);
        let project_rel = self
            .jogo3d
            .project_path
            .as_ref()
            .map(|p| {
                p.strip_prefix(root)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| p.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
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
            engine_workspace: self.engine_ws.key().into(),
            jogo3d_project: project_rel,
        };
        if let Some(dir) = cfg_path(root).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = write_atomic(
            &cfg_path(root),
            &serde_json::to_string_pretty(&cfg).unwrap_or_default(),
        );
        let _ = std::fs::create_dir_all(root.join("Dev"));
        let _ = self.pcb_save_now(root);
        self.save_buffers(root);
    }

    /// Salva o projeto 3D: se ainda é novo (sem `.tanima`), grava em
    /// `<root>/Dev/jogo3d/projeto.tanima` para não descartar em troca de
    /// modo/workspace/saída.
    fn save_jogo3d(&mut self, root: &Path) {
        if self.jogo3d.project_path.is_none() {
            if !self.jogo3d.has_unsaved() {
                return;
            }
            let path = root.join("Dev/jogo3d/projeto.tanima");
            if let Err(e) = self.jogo3d.save_as(&path) {
                self.jogo3d.status = format!("não consegui salvar o projeto 3D: {e}");
            }
            return;
        }
        if let Err(e) = self.jogo3d.save(root) {
            self.jogo3d.status = format!("não consegui salvar o projeto 3D: {e}");
        }
    }

    /// Recarrega o projeto 3D salvo (ou volta ao starter) ao descartar.
    fn discard_jogo3d(&mut self) {
        if let Some(path) = self.jogo3d.project_path.clone() {
            if path.is_file() {
                if let Ok(mut loaded) = jogo3d::Jogo3D::load_project(&path) {
                    let motor = std::mem::take(&mut self.jogo3d.motor);
                    let peel = std::mem::take(&mut self.jogo3d.peel);
                    let synth = std::mem::take(&mut self.jogo3d.synth);
                    loaded.motor = motor;
                    loaded.peel = peel;
                    loaded.synth = synth;
                    self.jogo3d = loaded;
                    return;
                }
            }
        }
        let motor = std::mem::take(&mut self.jogo3d.motor);
        let peel = std::mem::take(&mut self.jogo3d.peel);
        let synth = std::mem::take(&mut self.jogo3d.synth);
        self.jogo3d = jogo3d::Jogo3D::default();
        self.jogo3d.motor = motor;
        self.jogo3d.peel = peel;
        self.jogo3d.synth = synth;
    }

    /// Writes every open buffer that differs from its file; returns how many
    /// went to disk. `Dev::save` calls it, so leaving the studio never loses
    /// an edit (bug b5) even when the dialog is not in the way.
    fn save_buffers(&mut self, root: &Path) -> usize {
        let mut saved = 0;
        for i in 0..self.buffers.len() {
            if !self.buffers[i].dirty() {
                continue;
            }
            if self.save_buffer_at(root, i) {
                saved += 1;
            }
        }
        saved
    }

    // ── desfazer ────────────────────────────────────────────────────────

    pub(crate) fn undo_scene(&mut self, root: &Path) -> bool {
        self.jogo3d.undo_scene(root)
    }

    pub(crate) fn redo_scene(&mut self, root: &Path) -> bool {
        self.jogo3d.redo_scene(root)
    }

    fn snap(&self) -> PcbSnap {
        PcbSnap {
            schematic: self.schematic.clone(),
            pcb: self.pcb.clone(),
            rules: self.drc_rules.clone(),
            montagem: self.montagem.clone(),
            user_library: self.user_library.clone(),
        }
    }

    /// Captures the whole PCB document (schematic + board) before an edit.
    #[allow(dead_code)]
    fn remember_pcb(&mut self) {
        self.remember_pcb_label("editar placa");
    }

    pub(crate) fn remember_pcb_label(&mut self, label: &str) {
        let snap = self.snap();
        if let Some(last) = self.pcb_undo.last() {
            if last.schematic == snap.schematic
                && last.pcb == snap.pcb
                && last.rules == snap.rules
                && last.montagem == snap.montagem
                && last.user_library == snap.user_library
            {
                return;
            }
        }
        if self.pcb_undo.len() >= 128 {
            self.pcb_undo.remove(0);
        }
        self.pcb_undo.push(snap);
        self.pcb_redo.clear();
        self.edit_label = label.to_string();
        self.pcb_history.push(label);
    }

    /// Pushes an already captured snapshot (used by field edits that only
    /// commit to history when the value actually changes).
    pub(crate) fn push_pcb_snapshot(&mut self, snap: PcbSnap, label: &str) {
        if self.pcb_undo.len() >= 128 {
            self.pcb_undo.remove(0);
        }
        self.pcb_undo.push(snap);
        self.pcb_redo.clear();
        self.edit_label = label.to_string();
        self.pcb_history.push(label);
    }

    /// Invalidates cached derived board data (ratsnest, net metrics).
    pub(crate) fn bump_pcb_rev(&mut self) {
        self.pcb_rev = self.pcb_rev.wrapping_add(1);
        self.ratsnest_cache = None;
        self.nets_cache = None;
    }

    /// Marks the PCB document changed and arms autosave + idle checks.
    pub(crate) fn pcb_touch(&mut self) {
        self.pcb_dirty = true;
        self.pcb_last_edit = Some(std::time::Instant::now());
        self.checks_stale = true;
        self.bump_pcb_rev();
        self.schedule_checks();
    }

    /// Marks a UI preference as changed; writes are debounced by `pcb_poll`.
    pub(crate) fn mark_prefs_dirty(&mut self) {
        self.prefs_dirty = true;
        self.prefs_last_edit = Some(std::time::Instant::now());
    }

    /// Marks a field edit as changed; the snapshot captured on focus becomes
    /// one undo step the first time the field really changes.
    pub(crate) fn pcb_field_changed(&mut self, label: &str) {
        if !self.edit_changed {
            self.edit_changed = true;
            if let Some(before) = self.edit_before.take() {
                self.push_pcb_snapshot(*before, label);
            }
        }
        self.pcb_touch();
    }

    /// Called when a property widget gains focus: remembers the pre-edit state.
    pub(crate) fn pcb_field_focus(&mut self, label: &str) {
        if self.edit_before.is_none() {
            self.edit_before = Some(Box::new(self.snap()));
            self.edit_label = label.to_string();
            self.edit_changed = false;
        }
    }

    /// Called when a property widget loses focus: commits save + checks.
    pub(crate) fn pcb_field_blur(&mut self, root: &Path) {
        self.edit_before = None;
        if self.edit_changed {
            self.edit_changed = false;
            self.pcb_save_now(root);
            self.recompute_checks();
        }
    }

    pub(crate) fn schedule_checks(&mut self) {
        self.pcb_check_due =
            Some(std::time::Instant::now() + std::time::Duration::from_millis(400));
    }

    /// Recomputes ERC, DRC and parity (all three are cheap on this model).
    pub(crate) fn recompute_checks(&mut self) {
        self.drc_report = board_drc::run(&self.pcb, &self.drc_rules);
        self.drc = self.drc_report.violations.clone();
        let erc = techne_core::eda::checks::apply_severities(self.schematic.erc(), &self.drc_rules);
        let parity = techne_core::eda::checks::apply_severities(
            self.pcb.parity(&self.schematic),
            &self.drc_rules,
        );
        self.erc_report = DrcReport::from_violations(erc);
        self.parity_report = DrcReport::from_violations(parity);
        self.checks_stale = false;
        self.pcb_check_due = None;
        // Derived caches may have been invalidated by direct edits.
        self.ratsnest_cache = None;
        self.nets_cache = None;
    }

    fn prefs_json(&self) -> serde_json::Value {
        serde_json::json!({
            "track_width": self.track_width,
            "via_size": self.via_size,
            "via_drill": self.via_drill,
            "library_recent": self.library_recent,
            "inspector_tab": self.inspector_tab,
            "montage_3d": self.montage_3d,
            "montage_yaw": self.montage_yaw,
            "montage_pitch": self.montage_pitch,
            "show_refs": self.show_refs,
            "show_silk": self.show_silk,
            "show_silk_bottom": self.show_silk_bottom,
            "show_grid": self.show_grid,
            "show_edge": self.show_edge,
            "show_top": self.show_top,
            "show_bottom": self.show_bottom,
            "show_ratsnest": self.show_ratsnest,
            "inspector_w": self.inspector_w,
            "inspector_open": self.inspector_open,
        })
    }

    /// Saves the small UI preferences (tool widths, library recents, tab).
    pub(crate) fn save_pcb_prefs(&self, root: &Path) {
        let _ = write_atomic(
            &root.join("Dev/preferencias-pcb.json"),
            &serde_json::to_string_pretty(&self.prefs_json()).unwrap_or_default(),
        );
    }

    /// Flushes deferred preference writes on release/timeout/force.
    pub(crate) fn flush_pcb_prefs(&mut self, root: &Path, force: bool) {
        if !self.prefs_dirty {
            return;
        }
        let due = self
            .prefs_last_edit
            .is_some_and(|t| t.elapsed() >= std::time::Duration::from_millis(450));
        if force || due {
            self.save_pcb_prefs(root);
            self.prefs_dirty = false;
            self.prefs_last_edit = None;
        }
    }

    #[allow(dead_code)]
    fn save_pcb(&mut self, root: &Path) {
        let _ = self.pcb_save_now(root);
    }

    /// Writes every PCB-area file that belongs to the project, atomically.
    /// Files whose bytes did not change are skipped; errors keep the dirty state.
    pub(crate) fn pcb_save_now(&mut self, root: &Path) -> bool {
        let _ = std::fs::create_dir_all(root.join("Dev"));
        let mut errors: Vec<String> = Vec::new();
        let mut dirty_files = false;
        let write = |rel: &str, text: &str, errors: &mut Vec<String>| -> bool {
            let path = root.join(rel);
            let same = std::fs::read(&path)
                .ok()
                .is_some_and(|old| old.as_slice() == text.as_bytes());
            if same {
                return false;
            }
            if let Err(e) = write_atomic(&path, text) {
                errors.push(format!("{rel}: {e}"));
                return false;
            }
            true
        };
        dirty_files |= write(
            "Dev/esquema.json",
            &serde_json::to_string_pretty(&self.schematic).unwrap_or_default(),
            &mut errors,
        );
        dirty_files |= write(
            "Dev/circuito.json",
            &serde_json::to_string_pretty(&self.circuit).unwrap_or_default(),
            &mut errors,
        );
        dirty_files |= write(
            "Dev/biblioteca.json",
            &serde_json::to_string_pretty(&self.user_library).unwrap_or_default(),
            &mut errors,
        );
        dirty_files |= write(
            board_drc::RULES_REL,
            &serde_json::to_string_pretty(&self.drc_rules).unwrap_or_default(),
            &mut errors,
        );
        dirty_files |= write(
            "Dev/montagem.json",
            &serde_json::to_string_pretty(&serde_json::json!({
                "soldados": self.montagem,
            }))
            .unwrap_or_default(),
            &mut errors,
        );
        dirty_files |= write(
            "Dev/preferencias-pcb.json",
            &serde_json::to_string_pretty(&self.prefs_json()).unwrap_or_default(),
            &mut errors,
        );
        let rel = self
            .pcb_rel
            .clone()
            .unwrap_or_else(|| "Dev/placa.json".into());
        match serde_json::to_string_pretty(&self.pcb) {
            Ok(text) => {
                if write(&rel, &text, &mut errors) {
                    dirty_files = true;
                    if self.pcb_rel.is_none() {
                        self.pcb_rel = Some(rel);
                    }
                } else if !errors.is_empty() {
                    // error captured by `write`
                } else if self.pcb_rel.is_none() {
                    self.pcb_rel = Some(rel);
                }
            }
            Err(e) => errors.push(format!("{rel}: {e}")),
        }
        if let Some(e) = errors.first() {
            self.pcb_save_error = Some(e.clone());
            self.status = Some(format!("não consegui salvar o PCB: {e}"));
            false
        } else {
            self.pcb_dirty = false;
            self.prefs_dirty = false;
            self.prefs_last_edit = None;
            self.edit_changed = false;
            self.edit_before = None;
            self.pcb_save_error = None;
            self.pcb_saved_at = Some(chrono::Local::now().format("%H:%M").to_string());
            self.pcb_disk_state = Some(self.pcb_disk_state_of(root));
            if dirty_files {
                self.record_history(root);
            }
            true
        }
    }

    /// Saves a revision snapshot in `Dev/historico/` when the document
    /// changed; keeps the newest 40 files.
    pub(crate) fn record_history(&mut self, root: &Path) {
        let doc = HistoryDoc {
            time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            label: self.edit_label.clone(),
            schematic: self.schematic.clone(),
            pcb: self.pcb.clone(),
            rules: self.drc_rules.clone(),
            montagem: self.montagem.clone(),
            user_library: self.user_library.clone(),
        };
        let Ok(text) = serde_json::to_string(&doc) else {
            return;
        };
        if self.last_history.as_deref() == Some(text.as_str()) {
            return;
        }
        let dir = root.join("Dev/historico");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let mut file = dir.join(format!(
            "{}.json",
            chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
        ));
        let mut n = 1;
        while file.exists() {
            file = dir.join(format!(
                "{}-{n}.json",
                chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
            ));
            n += 1;
        }
        if write_atomic(&file, &text).is_ok() {
            self.last_history = Some(text);
            let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
                .ok()
                .into_iter()
                .flatten()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("json"))
                .collect();
            files.sort();
            while files.len() > 40 {
                let old = files.remove(0);
                let _ = std::fs::remove_file(old);
            }
        }
    }

    /// Revision files, newest first.
    pub(crate) fn history_files(root: &Path) -> Vec<String> {
        let dir = root.join("Dev/historico");
        let mut files: Vec<String> = std::fs::read_dir(&dir)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        files.sort();
        files.reverse();
        files
    }

    fn load_history(root: &Path, file: &str) -> Result<HistoryDoc, String> {
        let path = root.join("Dev/historico").join(file);
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{file}: {e}"))?;
        serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))
    }

    /// Restores a stored revision as one undoable step.
    pub(crate) fn restore_history(&mut self, root: &Path, file: &str) -> Result<(), String> {
        let doc = Self::load_history(root, file)?;
        self.remember_pcb_label("restaurar histórico");
        self.schematic = doc.schematic;
        self.pcb = doc.pcb;
        self.drc_rules = doc.rules;
        self.montagem = doc.montagem;
        self.user_library = doc.user_library;
        self.bump_pcb_rev();
        self.sel_comp = None;
        self.sel_label = None;
        self.sel_fp = None;
        self.sel_pad = None;
        self.sel_track = None;
        self.sel_via = None;
        self.montagem_sel = None;
        self.sanitize_selection();
        self.sim_derived = None;
        self.solution = None;
        self.circuit_error = None;
        self.sim_lines.clear();
        self.sim_plot = None;
        self.sch_dirty = false;
        self.pcb_touch();
        self.recompute_checks();
        self.record_history(root);
        self.pcb_save_now(root);
        self.status = Some(format!(
            "histórico restaurado: {file} (undo volta ao estado anterior)."
        ));
        Ok(())
    }

    /// Autosave debounce and idle verification, called once per frame.
    /// Files watched for external changes.
    pub(crate) fn watched_disk_files(&self) -> Vec<String> {
        let mut files = vec![
            "Dev/esquema.json".to_string(),
            self.pcb_rel
                .clone()
                .unwrap_or_else(|| "Dev/placa.json".into()),
            "Dev/drc-regras.json".to_string(),
        ];
        files.sort();
        files.dedup();
        files
    }

    fn hash_bytes(bytes: &[u8]) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut h);
        h.finish()
    }

    /// Per-file content hash (0 when missing/unreadable).
    pub(crate) fn pcb_disk_state_of(&self, root: &Path) -> BTreeMap<String, u64> {
        self.watched_disk_files()
            .into_iter()
            .map(|f| {
                let h = std::fs::read(root.join(&f))
                    .map(|b| Self::hash_bytes(&b))
                    .unwrap_or(0);
                (f, h)
            })
            .collect()
    }

    /// Compares the watched files with the last known state; when something
    /// changed externally, parses the documents into `external_change` and
    /// returns true. Does not overwrite the user's work.
    pub(crate) fn check_external_change(&mut self, root: &Path) -> bool {
        let Some(old) = self.pcb_disk_state.clone() else {
            self.pcb_disk_state = Some(self.pcb_disk_state_of(root));
            return false;
        };
        if self.external_change.is_some() {
            return false;
        }
        let new = self.pcb_disk_state_of(root);
        let mut files: Vec<String> = old
            .keys()
            .chain(new.keys())
            .filter(|k| old.get(*k) != new.get(*k))
            .cloned()
            .collect();
        files.sort();
        files.dedup();
        if files.is_empty() {
            return false;
        }
        let pcb_file = self
            .pcb_rel
            .clone()
            .unwrap_or_else(|| "Dev/placa.json".into());
        let mut change = ExternalChange {
            files,
            state: new,
            ..ExternalChange::default()
        };
        for f in &change.files {
            let path = root.join(f);
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    change.errors.push(format!("{f}: {e}"));
                    continue;
                }
            };
            if f == "Dev/esquema.json" {
                match serde_json::from_str::<Schematic>(&text) {
                    Ok(s) => change.schematic = Some(s),
                    Err(e) => change.errors.push(format!("{f}: {e}")),
                }
            } else if f == &pcb_file {
                match serde_json::from_str::<Pcb>(&text) {
                    Ok(p) => change.pcb = Some(p),
                    Err(e) => change.errors.push(format!("{f}: {e}")),
                }
            } else if f == "Dev/drc-regras.json" {
                match serde_json::from_str::<DrcRules>(&text) {
                    Ok(r) => change.rules = Some(r),
                    Err(e) => change.errors.push(format!("{f}: {e}")),
                }
            }
        }
        self.external_change = Some(change);
        true
    }

    /// Applies the parsed external change as one undoable step.
    pub(crate) fn reload_external_change(&mut self, root: &Path) {
        let Some(ch) = self.external_change.take() else {
            return;
        };
        if !ch.errors.is_empty() {
            self.external_change = Some(ch);
            return;
        }
        self.remember_pcb_label("recarregar do disco");
        if let Some(s) = ch.schematic {
            self.schematic = s;
            self.sch_dirty = false;
        }
        if let Some(p) = ch.pcb {
            self.pcb = p;
        }
        if let Some(r) = ch.rules {
            self.drc_rules = r;
        }
        self.sel_comp = None;
        self.sel_label = None;
        self.sel_fp = None;
        self.sel_pad = None;
        self.sel_track = None;
        self.sel_via = None;
        self.montagem_sel = None;
        self.sanitize_selection();
        self.sim_derived = None;
        self.solution = None;
        self.circuit_error = None;
        self.sim_lines.clear();
        self.sim_plot = None;
        self.pcb_dirty = false;
        self.pcb_last_edit = None;
        self.pcb_check_due = None;
        self.pcb_save_error = None;
        self.pcb_saved_at = Some("recarregado".into());
        self.pcb_disk_state = Some(ch.state);
        self.pcb_disk_poll = Some(std::time::Instant::now());
        self.sheet_msg = None;
        self.bump_pcb_rev();
        self.recompute_checks();
        let _ = root;
        self.status = Some(format!(
            "recarregado do disco: {} (undo restaura o estado anterior).",
            ch.files.join(", ")
        ));
    }

    /// Keeps the current buffer and acknowledges the disk state as seen.
    pub(crate) fn keep_external_change(&mut self) {
        if let Some(ch) = self.external_change.take() {
            self.pcb_disk_state = Some(ch.state);
            self.pcb_disk_poll = Some(std::time::Instant::now());
            self.status =
                Some("manteve o documento atual; a próxima mudança no disco avisa de novo.".into());
        }
    }

    /// Whether any PCB sheet/drawer/modal is covering the stage.
    pub(crate) fn pcb_modal_open(&self) -> bool {
        self.pcb_palette_open
            || self.sync_preview.is_some()
            || self.import_preview.is_some()
            || self.new_project_open
            || self.fab_open
            || self.gerber_open
            || self.external_change.is_some()
            || self.part_editor.is_some()
            || self.history_open
            || self.pcb_preview.is_open()
    }

    pub(crate) fn pcb_poll(&mut self, ctx: &egui::Context, root: &Path) {
        let now = std::time::Instant::now();
        if self.pcb_dirty
            && self
                .pcb_last_edit
                .is_some_and(|t| now.duration_since(t) >= std::time::Duration::from_millis(300))
        {
            self.pcb_save_now(root);
        }
        // Preferences: flush on mouse release, blur or short debounce.
        if self.prefs_dirty {
            let released = ctx.input(|i| i.pointer.any_released());
            if released {
                self.flush_pcb_prefs(root, true);
            } else {
                self.flush_pcb_prefs(root, false);
                if self.prefs_dirty {
                    ctx.request_repaint_after(std::time::Duration::from_millis(160));
                }
            }
        }
        if let Some(due) = self.pcb_check_due {
            if now >= due {
                self.recompute_checks();
            }
        }
        if self.pcb_dirty || self.pcb_check_due.is_some() || self.prefs_dirty {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
        if self.external_change.is_none() && !self.pcb_dirty && !self.pcb_modal_open() {
            let due = self
                .pcb_disk_poll
                .map(|t| now.duration_since(t) >= std::time::Duration::from_millis(800))
                .unwrap_or(true);
            if due {
                self.pcb_disk_poll = Some(now);
                if self.pcb_disk_state.is_none() {
                    self.pcb_disk_state = Some(self.pcb_disk_state_of(root));
                } else {
                    self.check_external_change(root);
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(900));
            }
        }
    }

    /// Copies the current PCB files into `Dev/backups/<timestamp>-pcb/`
    /// before a new project or an import replaces them.
    pub(crate) fn backup_pcb(&mut self, root: &Path) -> Result<String, String> {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let mut rel = format!("Dev/backups/{stamp}-pcb");
        let mut n = 1;
        while root.join(&rel).exists() {
            rel = format!("Dev/backups/{stamp}-{n}-pcb");
            n += 1;
        }
        let dir = root.join(&rel);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut candidates = vec![
            "Dev/esquema.json".to_string(),
            "Dev/circuito.json".to_string(),
            "Dev/biblioteca.json".to_string(),
            "Dev/drc-regras.json".to_string(),
            "Dev/montagem.json".to_string(),
            self.pcb_rel
                .clone()
                .unwrap_or_else(|| "Dev/placa.json".into()),
        ];
        candidates.push("Dev/placa.json".into());
        for rel_file in candidates {
            let src = root.join(&rel_file);
            if src.is_file() {
                let name = rel_file.replace('/', "_");
                let _ = std::fs::copy(&src, dir.join(name));
            }
        }
        Ok(rel)
    }

    pub(crate) fn undo_pcb(&mut self, root: &Path) -> bool {
        let Some(prev) = self.pcb_undo.pop() else {
            self.status = Some("nada para desfazer no PCB.".into());
            return false;
        };
        self.pcb_redo.push(self.snap());
        self.schematic = prev.schematic;
        self.pcb = prev.pcb;
        self.drc_rules = prev.rules;
        self.montagem = prev.montagem;
        self.user_library = prev.user_library;
        self.bump_pcb_rev();
        self.sanitize_selection();
        self.recompute_checks();
        self.pcb_save_now(root);
        self.pcb_history.note_undo();
        self.status = Some("desfeito.".into());
        true
    }

    pub(crate) fn redo_pcb(&mut self, root: &Path) -> bool {
        let Some(next) = self.pcb_redo.pop() else {
            self.status = Some("nada para refazer no PCB.".into());
            return false;
        };
        self.pcb_undo.push(self.snap());
        self.schematic = next.schematic;
        self.pcb = next.pcb;
        self.drc_rules = next.rules;
        self.montagem = next.montagem;
        self.user_library = next.user_library;
        self.bump_pcb_rev();
        self.sanitize_selection();
        self.recompute_checks();
        self.pcb_save_now(root);
        self.pcb_history.note_redo();
        self.status = Some("refeito.".into());
        true
    }

    /// Keeps selections inside the current document after undo/redo/sync.
    fn sanitize_selection(&mut self) {
        if self
            .sel_comp
            .is_some_and(|i| i >= self.schematic.comps.len())
        {
            self.sel_comp = None;
        }
        if self.sel_fp.is_some_and(|i| i >= self.pcb.footprints.len()) {
            self.sel_fp = None;
        }
        let fps_len = self.pcb.footprints.len();
        self.sel_fps.retain(|i| *i < fps_len);
        if self.sel_fps.len() <= 1 {
            self.sel_fps.clear();
        }
        if self.sel_pad.is_some() {
            self.sel_fps.clear();
        }
        if self.sel_track.is_some_and(|i| i >= self.pcb.tracks.len()) {
            self.sel_track = None;
        }
        if let Some((fi, pi)) = self.sel_pad {
            let ok = self
                .pcb
                .footprints
                .get(fi)
                .is_some_and(|f| pi < f.pads.len());
            if !ok {
                self.sel_pad = None;
            }
        }
        if self
            .sel_comp
            .is_some_and(|i| i >= self.schematic.comps.len())
        {
            self.sel_comp = None;
        }
        if self
            .sel_label
            .is_some_and(|i| i >= self.schematic.labels.len())
        {
            self.sel_label = None;
        }
        if self.sel_via.is_some_and(|i| i >= self.pcb.vias.len()) {
            self.sel_via = None;
        }
        if self
            .montagem_sel
            .as_ref()
            .is_some_and(|r| !self.pcb.footprints.iter().any(|f| &f.reference == r))
        {
            self.montagem_sel = None;
        }
    }

    /// Empties the scene 3D, board and code stacks and tells the unified history.
    pub(crate) fn clear_undo(&mut self) {
        self.jogo3d.clear_undo();
        self.pcb_undo.clear();
        self.pcb_redo.clear();
        self.pcb_history.clear();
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

    pub(crate) fn has_unsaved_work(&self) -> bool {
        self.unsaved_buffers() > 0
            || self.jogo3d.has_unsaved()
            || self.pcb_dirty
            || self.sch_dirty
            || self.edit_changed
    }

    fn discard_buffers(&mut self) {
        for b in &mut self.buffers {
            b.discard_changes();
        }
    }

    /// Discards uncommitted PCB edits by reloading the saved project files.
    pub(crate) fn discard_pcb_changes(&mut self, root: &Path) {
        if let Ok(text) = std::fs::read_to_string(root.join("Dev/esquema.json")) {
            if let Ok(s) = serde_json::from_str::<Schematic>(&text) {
                self.schematic = s;
            }
        }
        let rel = self
            .pcb_rel
            .clone()
            .unwrap_or_else(|| "Dev/placa.json".into());
        if let Ok(text) = std::fs::read_to_string(root.join(&rel)) {
            if let Ok(p) = serde_json::from_str::<Pcb>(&text) {
                self.pcb = p;
            }
        }
        if let Ok(text) = std::fs::read_to_string(root.join("Dev/circuito.json")) {
            if let Ok(c) = serde_json::from_str::<Circuit>(&text) {
                self.circuit = c;
            }
        }
        self.user_library = board_lib::UserLibrary::load(root);
        self.drc_rules = board_drc::load(root);
        self.montagem = std::fs::read_to_string(root.join("Dev/montagem.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| serde_json::from_value(v["soldados"].clone()).ok())
            .unwrap_or_default();
        self.sch_dirty = false;
        self.pcb_dirty = false;
        self.edit_changed = false;
        self.edit_before = None;
        self.pcb_last_edit = None;
        self.pcb_check_due = None;
        self.pcb_save_error = None;
        self.sheet_msg = None;
        self.prefs_dirty = false;
        self.prefs_last_edit = None;
        self.click_pick = None;
        self.sel_comp = None;
        self.sel_label = None;
        self.sel_fp = None;
        self.sel_pad = None;
        self.sel_track = None;
        self.sel_via = None;
        self.sel_net = None;
        self.montagem_sel = None;
        self.sim_derived = None;
        self.solution = None;
        self.circuit_error = None;
        self.sim_lines.clear();
        self.sim_plot = None;
        self.bump_pcb_rev();
        self.sanitize_selection();
        self.recompute_checks();
        self.pcb_saved_at = Some("salvo".into());
        self.pcb_disk_state = Some(self.pcb_disk_state_of(root));
    }

    /// The `salvar / descartar / cancelar` door. Returns the answer and keeps
    /// `exit_ask` set; the caller performs the leave.
    fn exit_dialog(&mut self, ctx: &egui::Context, p: Palette) -> Option<AskChoice> {
        let ask = self.exit_ask?;
        let mut answer = None;
        let mut close = false;
        let mut names: Vec<String> = self
            .buffers
            .iter()
            .filter(|b| b.dirty())
            .map(|b| b.rel.clone())
            .collect();
        if self.jogo3d.has_unsaved() {
            names.push("projeto 3D".into());
        }
        if self.pcb_dirty || self.sch_dirty || self.edit_changed {
            names.push("projeto PCB (esquema/placa)".into());
        }
        let n = names.len();
        let extra = n.saturating_sub(5);
        names.truncate(5);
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
                    ui.label(
                        crate::kit::icon(crate::icons::TRIANGLE_ALERT, 16.0).color(p.accent_strong),
                    );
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
                    ui.label(
                        egui::RichText::new(format!("· {name}"))
                            .monospace()
                            .size(10.5)
                            .color(p.muted),
                    );
                }
                if extra > 0 {
                    ui.label(
                        egui::RichText::new(format!("… e mais {extra}."))
                            .size(10.5)
                            .color(p.faint),
                    );
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if crate::kit::primary(ui, "salvar", p).clicked() {
                        answer = Some(AskChoice::Save);
                    }
                    if crate::kit::quiet(ui, Some(crate::icons::TRASH_2), "descartar", p).clicked()
                    {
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

    pub(crate) fn insert_library_symbol_value(
        &mut self,
        root: &Path,
        symbol: Symbol,
        value: Option<String>,
    ) -> usize {
        let (x, y) = self.free_schematic_spot();
        self.remember_pcb_label("inserir símbolo");
        let i = self.schematic.add(symbol, x, y);
        if let Some(v) = value {
            if !v.is_empty() {
                self.schematic.comps[i].value = v;
            }
        }
        self.sel_comp = Some(i);
        self.pcb_touch();
        self.recompute_checks();
        self.pcb_save_now(root);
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

    #[allow(dead_code)]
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
        (
            snap(self.pcb.width / 2.0, 1.25),
            snap(self.pcb.height / 2.0, 1.25),
        )
    }

    #[allow(dead_code)]
    pub(crate) fn insert_library_footprint(&mut self, root: &Path, name: &str) -> Option<usize> {
        let view = board_lib::find_footprint(&self.user_library, name)?;
        let reference = self.next_reference(&view.prefix);
        let (x, y) = self.free_board_spot();
        self.remember_pcb_label("inserir pegada");
        let fp = board_lib::make_footprint(&view, &reference, x, y);
        let pads = fp.pads.len();
        self.pcb.footprints.push(fp);
        self.pcb.keep_footprint(&reference, "placa");
        self.sel_fp = Some(self.pcb.footprints.len() - 1);
        self.sel_pad = None;
        self.sel_track = None;
        self.recompute_checks();
        self.pcb_touch();
        self.pcb_save_now(root);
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
        let Some(rel) = safe_path::clean_rel(rel) else {
            self.status = Some(format!("caminho inválido: {rel}"));
            return;
        };
        if let Some(i) = self.buffers.iter().position(|b| safe_path::same_rel(&b.rel, &rel)) {
            self.active = i;
            self.close_ask = None;
            return;
        }
        let base = self.base(root).to_path_buf();
        let Some(path) = safe_path::resolve_under(&base, &rel) else {
            self.status = Some(format!("caminho fora do projeto: {rel}"));
            return;
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let mtime = file_mtime(&path);
                self.buffers.push(Buffer::new_with_mtime(&rel, text, mtime));
                self.active = self.buffers.len() - 1;
                self.close_ask = None;
                if !self.files.iter().any(|f| f == &rel) {
                    self.files.push(rel.clone());
                    self.files.sort_by_key(|p| p.to_lowercase());
                }
                self.status = Some(format!("{rel} aberto."));
            }
            Err(e) => self.status = Some(format!("não consegui abrir {rel}: {e}")),
        }
    }

    fn save_active(&mut self, root: &Path) -> bool {
        let active = self.active;
        self.save_buffer_at(root, active)
    }

    /// Salva um buffer específico pelo índice (não depende de qual aba está
    /// ativa — o aviso de fechamento pode estar apontando para outra aba).
    fn save_buffer_at(&mut self, root: &Path, idx: usize) -> bool {
        let Some((rel, text, dirty, external_changed, stored_mtime, stored_hash)) =
            self.buffers.get(idx).map(|b| {
                (
                    b.rel.clone(),
                    b.text.clone(),
                    b.dirty(),
                    b.external_changed,
                    b.mtime,
                    b.disk_hash,
                )
            })
        else {
            return false;
        };
        if external_changed {
            self.status = Some(format!(
                "{rel}: arquivo mudou no disco — escolha recarregar ou manter suas edições."
            ));
            return false;
        }
        let base = self.base(root).to_path_buf();
        let Some(path) = safe_path::resolve_under(&base, &rel) else {
            self.status = Some(format!("caminho fora do projeto: {rel}"));
            return false;
        };
        let disk_mtime = file_mtime(&path);
        let fast_same = stored_mtime.is_some() && disk_mtime == stored_mtime;
        if !fast_same {
            match std::fs::read_to_string(&path) {
                Ok(fresh) => {
                    let fresh_hash = text::content_hash(&fresh);
                    if Some(fresh_hash) != stored_hash {
                        if dirty {
                            if let Some(b) = self.buffers.get_mut(idx) {
                                b.external_changed = true;
                            }
                            self.status = Some(format!(
                                "{rel}: arquivo mudou no disco — alterações locais preservadas."
                            ));
                            return false;
                        }
                        if let Some(b) = self.buffers.get_mut(idx) {
                            b.reload_from_disk(fresh, disk_mtime);
                        }
                        self.status = Some(format!("{rel} recarregado do disco."));
                        return true;
                    }
                }
                Err(e) => {
                    if disk_mtime.is_some() {
                        if let Some(b) = self.buffers.get_mut(idx) {
                            b.external_changed = true;
                        }
                        self.status = Some(format!(
                            "{rel}: não consegui ler o disco antes de salvar ({e}); nada foi sobrescrito."
                        ));
                        return false;
                    }
                    if stored_hash.is_some() {
                        if dirty {
                            if let Some(b) = self.buffers.get_mut(idx) {
                                b.external_changed = true;
                            }
                            self.status = Some(format!(
                                "{rel}: o arquivo foi removido do disco — escolha recarregar ou manter suas edições."
                            ));
                            return false;
                        }
                        if let Some(b) = self.buffers.get_mut(idx) {
                            b.mtime = None;
                            b.disk_hash = None;
                        }
                        return true;
                    }
                }
            }
        }
        if let Some(dir) = path.parent() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                self.status = Some(format!("não consegui criar a pasta de {rel}: {e}"));
                return false;
            }
        }
        match write_atomic(&path, &text) {
            Ok(()) => {
                let mtime = file_mtime(&path);
                if let Some(b) = self.buffers.get_mut(idx) {
                    b.mark_saved_at(mtime);
                }
                self.status = Some(format!("{rel} salvo."));
                true
            }
            Err(e) => {
                self.status = Some(format!("não consegui salvar: {e}"));
                false
            }
        }
    }

    /// Fecha a aba já validada (usado quando limpa ou depois de salvar/descartar).
    fn close_buffer_at(&mut self, idx: usize) {
        if idx >= self.buffers.len() {
            return;
        }
        let rel = self.buffers[idx].rel.clone();
        self.buffers.remove(idx);
        if self.buffers.is_empty() {
            self.active = 0;
        } else if self.active >= self.buffers.len() {
            self.active = self.buffers.len() - 1;
        } else if idx < self.active {
            self.active -= 1;
        }
        if self
            .close_ask
            .as_deref()
            .is_some_and(|asked| safe_path::same_rel(asked, &rel))
        {
            self.close_ask = None;
        }
        self.find_jump = None;
    }

    /// Pede confirmação ao fechar uma aba com alterações não salvas.
    fn request_close_active(&mut self) {
        let Some(buf) = self.buffers.get(self.active) else {
            return;
        };
        if buf.dirty() {
            self.close_ask = Some(buf.rel.clone());
        } else {
            let active = self.active;
            self.close_buffer_at(active);
        }
    }

    fn current_disk_hash(&self, path: &Path) -> Option<u64> {
        std::fs::read_to_string(path)
            .ok()
            .map(|t| text::content_hash(&t))
    }

    /// Confere se algum arquivo aberto mudou no disco desde a última leitura.
    /// Usa `mtime` como atalho e o hash do conteúdo para não depender só do
    /// relógio do sistema de arquivos.
    fn poll_external_buffers(&mut self, root: &Path) {
        let base = self.base(root).to_path_buf();
        let mut reloaded: Option<String> = None;
        let mut removed: Option<String> = None;
        for i in 0..self.buffers.len() {
            let rel = self.buffers[i].rel.clone();
            let Some(path) = safe_path::resolve_under(&base, &rel) else {
                continue;
            };
            let disk = file_mtime(&path);
            let stored_mtime = self.buffers[i].mtime;
            if stored_mtime.is_some() && disk == stored_mtime {
                continue;
            }
            match std::fs::read_to_string(&path) {
                Ok(text) => {
                    let hash = text::content_hash(&text);
                    if Some(hash) == self.buffers[i].disk_hash {
                        // `touch`/mtime mudou sem conteúdo diferente: só atualiza a marca.
                        self.buffers[i].mtime = disk;
                        continue;
                    }
                    if self.buffers[i].dirty() {
                        self.buffers[i].external_changed = true;
                    } else {
                        self.buffers[i].reload_from_disk(text, disk);
                        reloaded = Some(rel);
                    }
                }
                Err(_) => {
                    if disk.is_none() && self.buffers[i].disk_hash.is_some() {
                        if self.buffers[i].dirty() {
                            self.buffers[i].external_changed = true;
                        } else {
                            self.buffers[i].mtime = None;
                            self.buffers[i].disk_hash = None;
                            removed = Some(rel);
                        }
                    } else if disk.is_some() {
                        // Arquivo ilegível (binário, permissão): bloqueia o save.
                        self.buffers[i].external_changed = true;
                    }
                }
            }
        }
        if let Some(rel) = reloaded {
            self.status = Some(format!("{rel} recarregado do disco."));
        } else if let Some(rel) = removed {
            self.status = Some(format!("{rel} foi removido do disco."));
        }
    }

    fn reload_buffer_from_disk(&mut self, root: &Path, idx: usize) {
        let Some(rel) = self.buffers.get(idx).map(|b| b.rel.clone()) else {
            return;
        };
        let base = self.base(root).to_path_buf();
        let Some(path) = safe_path::resolve_under(&base, &rel) else {
            self.status = Some(format!("caminho fora do projeto: {rel}"));
            return;
        };
        let mtime = file_mtime(&path);
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                self.buffers[idx].reload_from_disk(text, mtime);
                self.status = Some(format!("{rel} recarregado do disco."));
            }
            Err(e) => self.status = Some(format!("não consegui recarregar {rel}: {e}")),
        }
    }

    fn accept_external_buffer(&mut self, root: &Path, idx: usize) {
        let Some(rel) = self.buffers.get(idx).map(|b| b.rel.clone()) else {
            return;
        };
        let base = self.base(root).to_path_buf();
        let (mtime, disk_hash) = match safe_path::resolve_under(&base, &rel) {
            Some(path) => {
                let mtime = file_mtime(&path);
                let disk_hash = if path.is_file() {
                    self.current_disk_hash(&path)
                } else {
                    None
                };
                (mtime, disk_hash)
            }
            None => (None, None),
        };
        self.buffers[idx].accept_external(mtime, disk_hash);
        self.status = Some(format!("{rel}: edições locais mantidas; salvar vai sobrescrever o disco."));
    }

    fn new_file(&mut self, root: &Path) {
        let Some(name) = safe_path::clean_rel(&self.new_file) else {
            self.status = Some("nome de arquivo inválido.".into());
            return;
        };
        let base = self.base(root).to_path_buf();
        let Some(path) = safe_path::resolve_under(&base, &name) else {
            self.status = Some(format!("caminho fora do projeto: {name}"));
            return;
        };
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
        self.running = Some(rx);
        self.status = Some(format!("rodando · {cmd}"));
    }

    fn run_game(&mut self, root: &Path) {
        if self.folder.is_some() {
            self.run();
        } else {
            self.run_in(root.to_path_buf());
        }
    }

    fn stop(&mut self) {
        if let Some(shared) = &self.child {
            if let Ok(mut slot) = shared.lock() {
                if let Some(child) = slot.as_mut() {
                    let _ = child.kill();
                }
            }
        }
        self.child = None;
        self.status = Some("parado.".into());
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

    #[allow(dead_code)]
    fn update_pcb(&mut self) {
        let templates = board_lib::template_map(&self.user_library);
        let report = self.pcb.sync_from_schematic(&self.schematic, &templates);
        self.recompute_checks();
        self.status = Some(format!(
            "placa atualizada ({}) · {} pegadas, {} pads.",
            report.summary(),
            self.pcb.footprints.len(),
            self.pcb.pad_worlds().len()
        ));
    }

    #[allow(dead_code)]
    fn recompute_drc(&mut self) {
        self.drc_report = board_drc::run(&self.pcb, &self.drc_rules);
        self.drc = self.drc_report.violations.clone();
    }

    #[allow(dead_code)]
    fn drc(&mut self) {
        self.recompute_checks();
        let (errors, warnings) = drc_summary(&self.drc);
        self.status = Some(format!("DRC: {errors} erros, {warnings} avisos."));
    }

    fn export_board(&mut self, root: &Path, kind: &str) {
        if kind == "ibom" {
            match techne_core::eda::fab::write_ibom(root, &self.pcb, &self.montagem) {
                Ok(rel) => self.status = Some(format!("iBOM salvo em {rel}")),
                Err(e) => self.status = Some(format!("não consegui exportar: {e}")),
            }
            return;
        }
        let slug = techne_core::techne::slug(&self.pcb.name);
        let dir = format!("Dev/fabricacao/{slug}");
        let files = techne_core::eda::fab::fab_files(&self.pcb, &slug);
        let want = match kind {
            "kicad" => format!("{slug}.kicad_pcb"),
            "svg" => format!("{slug}.svg"),
            "gbr-top" => "F_Cu.gbr".into(),
            "gbr-bot" => "B_Cu.gbr".into(),
            "mask-top" => "F_Mask.gbr".into(),
            "mask-bot" => "B_Mask.gbr".into(),
            "edge" => "Edge_Cuts.gbr".into(),
            "drill" => "furos.drl".into(),
            "bom" => "bom.csv".into(),
            "pos" => "posicao.csv".into(),
            _ => String::new(),
        };
        let Some((name, bytes)) = files.into_iter().find(|(n, _)| n == &want) else {
            self.status = Some(format!("exportação desconhecida: {kind}"));
            return;
        };
        let path = format!("{dir}/{name}");
        match write_atomic_bytes(&root.join(&path), &bytes) {
            Ok(()) => self.status = Some(format!("exportado: {path}")),
            Err(e) => self.status = Some(format!("não consegui exportar: {e}")),
        }
    }

    // ── código ──────────────────────────────────────────────────────────

    fn codigo(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        self.ensure_files(root);
        if self
            .buffer_poll
            .map_or(true, |t| t.elapsed() >= Duration::from_millis(900))
        {
            self.buffer_poll = Some(std::time::Instant::now());
            self.poll_external_buffers(root);
        }
        if !self.buffers.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_millis(900));
        }
        let editor_focused = self
            .editor_id
            .is_some_and(|id| ui.memory(|m| m.has_focus(id)));
        let wants_keyboard = ui.ctx().egui_wants_keyboard_input();
        let commands = ui.input_mut(|i| keymap::resolve(i, editor_focused, wants_keyboard));
        for command in commands {
            match command {
                keymap::IdeCommand::Save => {
                    self.save_active(root);
                }
                keymap::IdeCommand::Palette => {
                    self.palette_open = true;
                    self.palette_query.clear();
                    self.palette_sel = 0;
                }
                keymap::IdeCommand::FindInFile => {
                    self.find_open = true;
                }
                keymap::IdeCommand::GlobalSearch => {
                    self.code_search.open = true;
                }
                keymap::IdeCommand::ToggleTerminal => {
                    self.terminal.open = !self.terminal.open;
                }
                keymap::IdeCommand::Undo | keymap::IdeCommand::Redo => {
                    let redo = command == keymap::IdeCommand::Redo;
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
                keymap::IdeCommand::CloseTab => {
                    self.request_close_active();
                }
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
            if self.unsaved_buffers() > 0 {
                self.status = Some(
                    "salve ou feche as abas modificadas antes de trocar de pasta.".into(),
                );
            } else if let Some(dir) = rfd::FileDialog::new()
                .set_title("Abrir pasta do projeto")
                .pick_folder()
            {
                self.folder = Some(dir);
                self.folder_from_env = false;
                self.buffers.clear();
                self.close_ask = None;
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
                    self.close_ask = None;
                }
                self.active = i;
            }
            if let Some(i) = close {
                self.active = i;
                self.folded.clear();
                self.close_ask = None;
                self.request_close_active();
            }
            if let Some(rel) = self.close_ask.clone() {
                if self.buffers.iter().any(|b| safe_path::same_rel(&b.rel, &rel)) {
                    let name = rel.rsplit('/').next().unwrap_or(&rel);
                    let mut save_close = false;
                    let mut discard = false;
                    let mut cancel = false;
                    ui.add_space(4.0);
                    egui::Frame::new()
                        .fill(p.bg_secondary)
                        .stroke(egui::Stroke::new(1.0_f32, p.accent_strong))
                        .corner_radius(7.0)
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("«{name}» tem alterações não salvas."))
                                        .size(11.0)
                                        .color(p.text),
                                );
                                if crate::kit::primary(ui, "salvar e fechar", p).clicked() {
                                    save_close = true;
                                }
                                if crate::kit::quiet(ui, Some(crate::icons::TRASH_2), "descartar", p).clicked() {
                                    discard = true;
                                }
                                if crate::kit::quiet(ui, None, "cancelar", p).clicked() {
                                    cancel = true;
                                }
                            });
                        });
                    if cancel {
                        self.close_ask = None;
                    } else if discard {
                        if let Some(idx) =
                            self.buffers.iter().position(|b| safe_path::same_rel(&b.rel, &rel))
                        {
                            self.close_buffer_at(idx);
                        }
                        self.close_ask = None;
                    } else if save_close {
                        if let Some(idx) =
                            self.buffers.iter().position(|b| safe_path::same_rel(&b.rel, &rel))
                        {
                            if self.save_buffer_at(root, idx) {
                                self.close_buffer_at(idx);
                                self.close_ask = None;
                            }
                        } else {
                            self.close_ask = None;
                        }
                    }
                } else {
                    self.close_ask = None;
                }
            }
            if let Some(rel) = self
                .buffers
                .get(self.active)
                .filter(|b| b.external_changed)
                .map(|b| b.rel.clone())
            {
                let mut reload = false;
                let mut keep = false;
                let idx = self.active;
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(p.bg_secondary)
                    .stroke(egui::Stroke::new(1.0_f32, p.accent_strong))
                    .corner_radius(7.0)
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{rel} mudou no disco fora do Techne."))
                                    .size(11.0)
                                    .color(p.text),
                            );
                            if crate::kit::quiet(ui, Some(crate::icons::REFRESH_CW), "recarregar do disco", p).clicked() {
                                reload = true;
                            }
                            if crate::kit::quiet(ui, Some(crate::icons::SAVE), "manter minhas edições", p).clicked() {
                                keep = true;
                            }
                        });
                    });
                if reload {
                    self.reload_buffer_from_disk(root, idx);
                } else if keep {
                    self.accept_external_buffer(root, idx);
                }
            }
            let Some(buf) = self.buffers.get(self.active) else {
                ui.add_space(ui.available_height() * 0.22);
                ui.vertical_centered(|ui| {
                    ui.label(crate::kit::icon(crate::icons::CODE, 34.0).color(p.faint));
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("abra um arquivo à esquerda").font(crate::kit::medium(16.0)).color(p.text));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("abra um arquivo na árvore, pela paleta (⌘P) ou pelo terminal; o editor guarda o desfazer por arquivo.").size(11.0).color(p.muted));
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
            let max_chars = view_text.split('\n').map(|l| l.chars().count()).max().unwrap_or(0).clamp(40, 400);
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
            Workspace(EngineWorkspace),
            Run,
            Stop,
            CloseTab,
            Search,
            Terminal,
        }
        let mut entries: Vec<(String, Act)> = vec![
            ("salvar arquivo".into(), Act::Save),
            ("abrir pasta do projeto…".into(), Act::OpenFolder),
            ("rodar comando do projeto".into(), Act::Run),
            ("parar a execução".into(), Act::Stop),
            ("fechar a aba".into(), Act::CloseTab),
            ("busca global no projeto".into(), Act::Search),
            ("terminal integrado".into(), Act::Terminal),
            ("ir para techne engine".into(), Act::Mode(Mode::Engine)),
            (
                "abrir construtor de cidade".into(),
                Act::Workspace(EngineWorkspace::Cidade),
            ),
            ("ir para a ide".into(), Act::Mode(Mode::Ide)),
            ("ir para techne eda".into(), Act::Mode(Mode::Pcb)),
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
                        ("rodar comando do projeto".into(), Act::Run),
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
                if self.unsaved_buffers() > 0 {
                    self.status = Some(
                        "salve ou feche as abas modificadas antes de trocar de pasta.".into(),
                    );
                } else if let Some(dir) = rfd::FileDialog::new()
                    .set_title("Abrir pasta do projeto")
                    .pick_folder()
                {
                    self.folder = Some(dir);
                    self.folder_from_env = false;
                    self.files.clear();
                    self.buffers.clear();
                    self.close_ask = None;
                    self.active = 0;
                    self.list_files();
                    self.save(root);
                }
            }
            Act::Mode(m) => {
                self.mode = m;
                self.save(root);
            }
            Act::Workspace(ws) => {
                self.mode = Mode::Engine;
                self.engine_ws = ws;
                self.save(root);
            }
            Act::Run => self.run_game(root),
            Act::Stop => self.stop(),
            Act::CloseTab => self.request_close_active(),
            Act::Search => {
                self.code_search.open = true;
            }
            Act::Terminal => {
                self.terminal.open = !self.terminal.open;
            }
        }
    }

    // ── placa ───────────────────────────────────────────────────────────

    /// Área **techne engine**: abre na engine de jogo 3D. O construtor de
    /// cidade é uma ferramenta interna (botão «cidade» no editor 3D), não uma
    /// aba/divisão no topo; a volta também é só um botão dentro da ferramenta.
    fn engine(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) -> Option<cine::CineAct> {
        if self.jogo3d.open_city_tool {
            self.jogo3d.open_city_tool = false;
            self.engine_ws = EngineWorkspace::Cidade;
        }
        match self.engine_ws {
            EngineWorkspace::Jogo3D => {
                self.jogo3d.ui(ui, root, p);
                if self.jogo3d.open_city_tool {
                    self.jogo3d.open_city_tool = false;
                    self.engine_ws = EngineWorkspace::Cidade;
                    ui.ctx().request_repaint();
                }
                None
            }
            EngineWorkspace::Cidade => {
                self.cine.back_requested = false;
                let act = self.cine.ui(ui, root, p);
                if self.cine.back_requested {
                    self.cine.back_requested = false;
                    self.engine_ws = EngineWorkspace::Jogo3D;
                    ui.ctx().request_repaint();
                }
                act
            }
        }
    }
}

impl App {
    pub(crate) fn dev_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        let p = self.palette;
        // Closing the window with unsaved buffers asks first. The OS close is
        // cancelled while the dialog is up; answering "salvar" or "descartar"
        // sends Close again with nothing dirty, so it goes through.
        if ui.ctx().input(|i| i.viewport().close_requested())
            && (st.dev.exit_ask.is_some() || st.dev.has_unsaved_work())
        {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if st.dev.exit_ask.is_none() {
                st.dev.exit_ask = Some(ExitAsk::Close);
            }
        }
        let (hdr_title, hdr_sub) = match st.dev.mode {
            Mode::Pcb => ("techne eda", "esquema, placa, montagem e fabricação"),
            Mode::Engine => ("techne engine", "mundo 3d, cidade e jogos"),
            Mode::Ide => ("techne IDE", "código, terminal, busca e LSP"),
        };
        let act = header(self, st, ui, hdr_title, hdr_sub);
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return true;
        };
        if act.back {
            if st.dev.has_unsaved_work() {
                st.dev.exit_ask = Some(ExitAsk::Home);
            } else {
                st.dev.save(&root);
                st.kind = crate::studios::Kind::Home;
                return true;
            }
        }
        if act.notes {
            if st.dev.has_unsaved_work() {
                st.dev.exit_ask = Some(ExitAsk::Notes);
            } else {
                st.dev.save(&root);
                return false;
            }
        }
        st.dev.poll_run(ui.ctx());
        st.dev.pcb_poll(ui.ctx(), &root);
        ui.add_space(6.0);
        let before = st.dev.mode;
        let before_ws = st.dev.engine_ws;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            let items = [
                (crate::icons::PUZZLE, "techne engine"),
                (crate::icons::CODE, "techne IDE"),
                (crate::icons::COMPONENT, "techne eda"),
            ];
            if let Some(i) = crate::kit::segmented(ui, &items, st.dev.mode.index(), p) {
                st.dev.mode = Mode::from_index(i);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(2.0);
                if st.dev.mode == Mode::Engine {
                    let label = if st.dev.engine_dock_open {
                        "ocultar painéis"
                    } else {
                        "painéis"
                    };
                    if crate::kit::quiet(ui, Some(crate::icons::LAYOUT_GRID), label, p)
                        .on_hover_text(
                            "mostrar/ocultar o dock de obras, cofre, notas e atalhos (a tela inteira fica para a Engine)",
                        )
                        .clicked()
                    {
                        st.dev.engine_dock_open = !st.dev.engine_dock_open;
                    }
                    ui.add_space(6.0);
                }
                if let Some(s) = &st.dev.status {
                    ui.add(
                        egui::Label::new(egui::RichText::new(s).size(10.5).color(p.faint))
                            .truncate(),
                    );
                }
                if let Some(notice) = &st.dev.legacy_notice {
                    if st.dev.mode != Mode::Engine {
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(notice).size(9.5).color(p.faint));
                    }
                }
            });
        });
        if st.dev.mode != before || st.dev.engine_ws != before_ws {
            st.dev.save(&root);
        }
        crate::kit::hairline(ui, p);
        ui.add_space(4.0);
        match st.dev.mode {
            Mode::Engine => match st.dev.engine(ui, &root, p) {
                Some(cine::CineAct::OpenInModel(path)) => {
                    if st.model.dirty {
                        st.dev.cine.status = "o modelagem tem mudanças não salvas no modelo atual — salve-o antes de abrir outro.".into();
                    } else {
                        match st.model.open(&path) {
                            Ok(()) => {
                                st.model.rel = path
                                    .strip_prefix(&root)
                                    .ok()
                                    .map(|r| r.to_string_lossy().replace('\\', "/"));
                                st.visual.tab = crate::studios::visual::Tab::Model;
                                st.visual.tool = None;
                                st.kind = crate::studios::Kind::Visual;
                                st.toast =
                                    Some(format!("modelo aberto no modelagem: {}", path.display()));
                            }
                            Err(e) => {
                                st.dev.cine.status =
                                    format!("não consegui abrir o .tmodel no modelagem: {e}")
                            }
                        }
                    }
                }
                Some(cine::CineAct::SendToWork(asset)) => {
                    if st.works.items.is_empty() {
                        st.dev.cine.status =
                            "Crie uma obra no techne (hub) para juntar os estúdios.".into();
                    } else {
                        st.pending_asset = Some(asset);
                        st.kind = crate::studios::Kind::Home;
                    }
                }
                None => {}
            },
            Mode::Ide => st.dev.codigo(ui, &root, p),
            Mode::Pcb => st.dev.placa(ui, &root, p),
        }
        if st.dev.exit_ask.is_some() {
            if let Some(answer) = st.dev.exit_dialog(ui.ctx(), p) {
                let ask = st.dev.exit_ask.take().unwrap_or(ExitAsk::Home);
                match answer {
                    AskChoice::Save => {
                        st.dev.save_buffers(&root);
                        st.dev.save(&root);
                        if st.dev.has_unsaved_work() {
                            st.dev.status = Some(
                                "não foi possível salvar tudo — há conflito externo ou erro pendente.".into(),
                            );
                            return true;
                        }
                    }
                    AskChoice::Discard => {
                        st.dev.discard_buffers();
                        st.dev.discard_jogo3d();
                        st.dev.discard_pcb_changes(&root);
                    }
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

fn file_icon(path: &str) -> &'static str {
    match text::Lang::from_path(path) {
        Lang::Plain => crate::icons::FILE,
        _ => crate::icons::FILE_TEXT,
    }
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
fn sch_to_mm(p: egui::Pos2, rect: egui::Rect, zoom: f32) -> (f32, f32) {
    let s = sch_scale(rect, zoom);
    let o = sch_origin(rect, s);
    ((p.x - o.x) / s, (p.y - o.y) / s)
}

fn rot_pt(x: f32, y: f32, deg: i32) -> (f32, f32) {
    match deg.rem_euclid(360) {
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
            line(&[
                (-1.0, -3.0),
                (1.0, -3.0),
                (1.0, 3.0),
                (-1.0, 3.0),
                (-1.0, -3.0),
            ]);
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

#[allow(dead_code)]
fn pcb_scale(rect: egui::Rect, pcb: &Pcb, zoom: f32) -> f32 {
    (rect.width() / pcb.width.max(1.0)).min(rect.height() / pcb.height.max(1.0)) * 0.9 * zoom
}

#[allow(dead_code)]
fn pcb_origin(rect: egui::Rect, pcb: &Pcb, scale: f32) -> egui::Pos2 {
    rect.center() - egui::vec2(pcb.width * scale / 2.0, pcb.height * scale / 2.0)
}

#[allow(dead_code)]
fn pcb_to_screen(x: f32, y: f32, rect: egui::Rect, pcb: &Pcb, zoom: f32) -> egui::Pos2 {
    let s = pcb_scale(rect, pcb, zoom);
    pcb_origin(rect, pcb, s) + egui::vec2(x * s, y * s)
}

#[allow(dead_code)]
fn pcb_to_mm(p: egui::Pos2, rect: egui::Rect, pcb: &Pcb, zoom: f32) -> (f32, f32) {
    let s = pcb_scale(rect, pcb, zoom);
    let o = pcb_origin(rect, pcb, s);
    ((p.x - o.x) / s, (p.y - o.y) / s)
}

#[allow(dead_code)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use techne_core::native::Kind as NativeKind;

    fn grava_cfg(root: &Path, value: serde_json::Value) {
        let path = cfg_path(root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, serde_json::to_string(&value).unwrap()).unwrap();
    }

    #[test]
    fn os_tres_modos_e_a_engine_tem_dois_workspaces() {
        let dev = Dev::default();
        assert_eq!(dev.mode, Mode::Engine);
        assert_eq!(dev.engine_ws, EngineWorkspace::Jogo3D);
        assert_eq!(Mode::from_index(0), Mode::Engine);
        assert_eq!(Mode::from_index(1), Mode::Ide);
        assert_eq!(Mode::from_index(2), Mode::Pcb);
        assert_eq!(Mode::Engine.key(), "engine");
        assert_eq!(Mode::Engine.label(), "techne engine");
        assert_eq!(Mode::Ide.label(), "techne IDE");
        assert_eq!(Mode::Ide.key(), "ide");
        assert_eq!(Mode::Pcb.key(), "pcb");
        assert_eq!(Mode::from_key("engine"), Some(Mode::Engine));
        assert_eq!(Mode::from_key("código"), Some(Mode::Ide));
        assert_eq!(Mode::from_key("code"), Some(Mode::Ide));
        assert_eq!(Mode::from_key("placa"), Some(Mode::Pcb));
        assert_eq!(Mode::from_key("pcb"), Some(Mode::Pcb));
        // chaves antigas de jogo/motor caem na Engine e dizem o workspace
        assert_eq!(Mode::from_key("jogo"), Some(Mode::Engine));
        assert_eq!(Mode::from_key("motor"), Some(Mode::Engine));
        assert_eq!(
            Mode::decode_key("jogo"),
            Some((Mode::Engine, Some(EngineWorkspace::Jogo3D)))
        );
        assert_eq!(
            Mode::decode_key("motor"),
            Some((Mode::Engine, Some(EngineWorkspace::Cidade)))
        );
        assert_eq!(
            Mode::decode_key("cinematica"),
            Some((Mode::Engine, Some(EngineWorkspace::Cidade)))
        );
        assert_eq!(EngineWorkspace::Jogo3D.key(), "jogo3d");
        assert_eq!(EngineWorkspace::Cidade.key(), "cidade");
        assert_eq!(EngineWorkspace::Jogo3D.index(), 0);
        assert_eq!(EngineWorkspace::Cidade.index(), 1);
        assert_eq!(EngineWorkspace::from_index(1), EngineWorkspace::Cidade);
        assert_eq!(
            EngineWorkspace::from_key("cinematica"),
            Some(EngineWorkspace::Cidade)
        );
        assert_eq!(
            EngineWorkspace::from_key("jogo 3d"),
            Some(EngineWorkspace::Jogo3D)
        );
    }

    #[test]
    fn engine_ocupa_a_tela_inteira_e_o_dock_so_abre_quando_pedido() {
        let mut dev = Dev::default();
        assert!(
            dev.engine_uses_full_screen(),
            "Engine começa sem o dock inferior para dar espaço ao editor 3D"
        );
        dev.engine_dock_open = true;
        assert!(!dev.engine_uses_full_screen());
        dev.engine_dock_open = false;
        dev.mode = Mode::Ide;
        assert!(
            !dev.engine_uses_full_screen(),
            "IDE/PCB continuam com o dock compartilhado"
        );
    }

    #[test]
    fn a_config_do_dev_grava_os_tres_modos_e_a_engine_abre_no_jogo_3d() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev {
            mode: Mode::Engine,
            engine_ws: EngineWorkspace::Cidade,
            ..Dev::default()
        };
        dev.save(d.path());
        let raw: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(cfg_path(d.path())).unwrap()).unwrap();
        assert_eq!(raw["mode"], "engine");
        // a ferramenta interna ainda é lembrada no arquivo...
        assert_eq!(raw["engine_workspace"], "cidade");
        // ...mas abrir a techne engine sempre cai na engine de jogo 3D.
        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(back.mode, Mode::Engine);
        assert_eq!(back.engine_ws, EngineWorkspace::Jogo3D);

        dev.mode = Mode::Ide;
        dev.save(d.path());
        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(back.mode, Mode::Ide);

        dev.mode = Mode::Pcb;
        dev.save(d.path());
        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(back.mode, Mode::Pcb);

        // chaves antigas de jogo/motor/cidade continuam abrindo a techne
        // engine no jogo 3D; "codigo" -> IDE e "placa" -> PCB.
        for (old, mode) in [
            ("jogo", Mode::Engine),
            ("motor", Mode::Engine),
            ("cinematica", Mode::Engine),
            ("codigo", Mode::Ide),
            ("placa", Mode::Pcb),
        ] {
            grava_cfg(d.path(), serde_json::json!({ "mode": old }));
            let mut back = Dev::default();
            back.refresh(d.path());
            assert_eq!(back.mode, mode, "chave antiga {old}");
            if mode == Mode::Engine {
                assert_eq!(
                    back.engine_ws,
                    EngineWorkspace::Jogo3D,
                    "a engine abre no jogo 3d ({old})"
                );
            }
        }
        for cfg in [
            serde_json::json!({ "mode": "engine", "engine_workspace": "cidade" }),
            serde_json::json!({ "mode": "engine", "engine_workspace": "jogo3d" }),
            serde_json::json!({ "mode": "engine" }),
        ] {
            grava_cfg(d.path(), cfg);
            let mut back = Dev::default();
            back.refresh(d.path());
            assert_eq!(back.mode, Mode::Engine);
            assert_eq!(back.engine_ws, EngineWorkspace::Jogo3D);
        }
        // A ferramenta de cidade continua acessível (TECHNE_DEV_TAB=cidade /
        // paleta / botão «cidade» no editor 3D), mas não é uma aba fixa.
        let mut back = Dev::default();
        back.refresh(d.path());
        back.apply_legacy_tab("cidade");
        assert_eq!(back.mode, Mode::Engine);
        assert_eq!(back.engine_ws, EngineWorkspace::Cidade);
    }

    #[test]
    fn o_buffer_do_editor_abre_edita_e_salva() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("main.rs"), "fn main() {}\n").unwrap();
        let mut dev = Dev {
            folder: Some(d.path().to_path_buf()),
            ..Dev::default()
        };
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
        let mut dev = Dev {
            folder: Some(d.path().to_path_buf()),
            command: "printf techne".into(),
            ..Dev::default()
        };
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

    /// O dev guarda `.anima/techne/dev.json` (modo, workspace e projeto 3D),
    /// o projeto `.tanima`/`.tcena`, o esquema e a placa; fechar e reabrir
    /// encontra tudo igual.
    #[test]
    fn o_dev_guarda_e_relê_o_projeto_3d_o_esquema_e_a_placa() {
        let d = tempfile::tempdir().unwrap();
        let mut j = jogo3d::Jogo3D::new_starter("Guardado");
        let id = j.add_node(motor::cena::NodeKind::Marker, None);
        let project_path = d.path().join("Dev/jogo3d/projeto.tanima");
        j.save_as(&project_path).unwrap();
        let mut dev = Dev {
            jogo3d: j,
            mode: Mode::Engine,
            engine_ws: EngineWorkspace::Jogo3D,
            ..Dev::default()
        };
        let comps = dev.schematic.comps.len();
        dev.save(d.path());

        assert!(project_path.is_file());
        assert!(d.path().join("Dev/jogo3d/cenas/main.tcena").is_file());
        assert!(d.path().join("Dev/esquema.json").is_file());
        assert!(d.path().join("Dev/placa.json").is_file());
        assert!(!d.path().join("Dev/jogo.json").exists());
        let raw: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(cfg_path(d.path())).unwrap()).unwrap();
        assert_eq!(raw["mode"], "engine");
        assert_eq!(raw["engine_workspace"], "jogo3d");
        assert_eq!(raw["jogo3d_project"], "Dev/jogo3d/projeto.tanima");

        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(back.mode, Mode::Engine);
        assert_eq!(back.engine_ws, EngineWorkspace::Jogo3D);
        assert_eq!(back.jogo3d.project.name, "Guardado");
        assert!(back.jogo3d.cena.node(&id).is_some());
        assert_eq!(back.schematic.comps.len(), comps);
        assert_eq!(back.pcb.footprints.len(), dev.pcb.footprints.len());
    }

    #[test]
    fn o_jogo_json_antigo_fica_preservado_e_avisado() {
        let d = tempfile::tempdir().unwrap();
        let legacy = d.path().join("Dev/jogo.json");
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        let old = "{\"name\":\"antigo 2d\",\"nodes\":[{\"id\":1,\"name\":\"player\",\"kind\":\"sprite\"}]}";
        std::fs::write(&legacy, old).unwrap();
        let mut dev = Dev {
            mode: Mode::Engine,
            engine_ws: EngineWorkspace::Jogo3D,
            ..Dev::default()
        };
        dev.save(d.path());
        assert_eq!(std::fs::read_to_string(&legacy).unwrap(), old);
        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(std::fs::read_to_string(&legacy).unwrap(), old);
        assert!(
            back.legacy_notice
                .as_deref()
                .is_some_and(|s| s.contains("Dev/jogo.json") && s.contains("preservado")),
            "{:?}",
            back.legacy_notice
        );
        // o projeto aberto é o starter 3D, não o JSON 2D aposentado
        assert_eq!(back.jogo3d.project.format, "anima.projeto");
        assert_eq!(back.jogo3d.project.name, "projeto");
        assert!(back.jogo3d.cena.node("camera").is_some());
    }

    /// O histórico é do arquivo, não da aba: editar dois buffers, trocar de
    /// aba e voltar ainda desfaz só o texto daquele arquivo.
    #[test]
    fn o_desfazer_do_editor_fica_com_o_arquivo_ao_trocar_de_aba() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.rs"), "um\n").unwrap();
        std::fs::write(d.path().join("b.rs"), "dois\n").unwrap();
        let mut dev = Dev {
            folder: Some(d.path().to_path_buf()),
            ..Dev::default()
        };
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
        assert_eq!(
            dev.buffers[1].text, "dois\nb\n",
            "o outro arquivo não mudou"
        );
        assert!(dev.active_buffer().unwrap().text == "um\n");
    }

    #[test]
    fn a_cena_3d_desfaz_e_refaz_pelo_dev() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        let project_path = d.path().join("Dev/jogo3d/p.tanima");
        dev.jogo3d.save_as(&project_path).unwrap();
        let before = dev.jogo3d.cena.clone();
        let id = dev.jogo3d.add_node(motor::cena::NodeKind::Marker, None);
        dev.jogo3d.scene_changed(&before);
        assert!(dev.undo_scene(d.path()));
        assert!(dev.jogo3d.cena.node(&id).is_none(), "criar foi desfeito");
        assert!(dev.redo_scene(d.path()));
        assert!(dev.jogo3d.cena.node(&id).is_some(), "refazer trouxe o nó");
        let saved = motor::Cena::load(&d.path().join("Dev/jogo3d/cenas/main.tcena")).unwrap();
        assert!(saved.node(&id).is_some());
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
        let path = d.path().join("Dev/teste.json");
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
        let mut dev = Dev {
            folder: Some(d.path().to_path_buf()),
            ..Dev::default()
        };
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
    fn o_ide_nao_sai_da_pasta_e_protege_conflito_externo() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("nota.txt"), "v1").unwrap();
        let mut dev = Dev {
            folder: Some(d.path().to_path_buf()),
            ..Dev::default()
        };
        dev.open_file(d.path(), "../fora.txt");
        assert!(dev.buffers.is_empty(), "traversal não abre arquivo");
        dev.new_file = "../escrito.rs".into();
        dev.new_file(d.path());
        assert!(!d.path().parent().unwrap().join("escrito.rs").exists());
        dev.open_file(d.path(), "nota.txt");
        assert_eq!(dev.buffers.len(), 1);

        // mudança local + mudança no disco: salvar não pode sobrescrever em silêncio
        dev.buffers[0].text = "local".into();
        dev.buffers[0].observe();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(d.path().join("nota.txt"), "externo").unwrap();
        dev.poll_external_buffers(d.path());
        assert!(dev.buffers[0].external_changed);
        assert!(!dev.save_active(d.path()));
        assert_eq!(
            std::fs::read_to_string(d.path().join("nota.txt")).unwrap(),
            "externo"
        );
        // escolher manter as edições libera o salvamento
        dev.accept_external_buffer(d.path(), 0);
        assert!(!dev.buffers[0].external_changed);
        assert!(dev.save_active(d.path()));
        assert_eq!(
            std::fs::read_to_string(d.path().join("nota.txt")).unwrap(),
            "local"
        );

        // arquivo limpo é recarregado sozinho quando muda no disco
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(d.path().join("nota.txt"), "v2").unwrap();
        dev.poll_external_buffers(d.path());
        assert_eq!(dev.buffers[0].text, "v2");
        assert!(!dev.buffers[0].dirty());
        assert!(!dev.buffers[0].external_changed);

        // `touch` com o mesmo conteúdo não vira conflito falso
        dev.buffers[0].text = "mexido".into();
        dev.buffers[0].observe();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(d.path().join("nota.txt"), "local").unwrap();
        dev.poll_external_buffers(d.path());
        assert!(!dev.buffers[0].external_changed);
        dev.buffers[0].discard_changes();

        // salvar um buffer específico não depende da aba ativa
        std::fs::write(d.path().join("outra.txt"), "b").unwrap();
        dev.open_file(d.path(), "outra.txt");
        assert_eq!(dev.active, 1);
        dev.buffers[0].text = "mexido".into();
        dev.buffers[0].observe();
        assert!(dev.save_buffer_at(d.path(), 0));
        assert_eq!(
            std::fs::read_to_string(d.path().join("nota.txt")).unwrap(),
            "mexido"
        );
        assert_eq!(dev.buffers[1].text, "b");

        // fechar aba suja não descarta sem confirmação; abrir outra aba limpa o aviso
        dev.buffers[0].text = "mexido 2".into();
        dev.buffers[0].observe();
        dev.active = 0;
        dev.request_close_active();
        assert_eq!(dev.close_ask.as_deref(), Some("nota.txt"));
        assert_eq!(dev.buffers.len(), 2);
        dev.open_file(d.path(), "outra.txt");
        assert!(dev.close_ask.is_none(), "abrir outra aba cancela o aviso anterior");
        dev.active = 0;
        dev.close_buffer_at(0);
        assert_eq!(dev.buffers.len(), 1);
        assert!(dev.close_ask.is_none());
    }

    #[test]
    fn a_biblioteca_lista_busca_e_insere_símbolos_e_pegadas() {
        assert_eq!(LIB_SYMBOLS.len(), 12);
        assert_eq!(LIB_FOOTPRINTS.len(), 10);
        let nomes: Vec<&str> = LIB_SYMBOLS.iter().map(|s| s.name).collect();
        for n in [
            "resistor",
            "capacitor",
            "indutor",
            "diodo",
            "led",
            "transistor",
            "transistor pnp",
            "CI",
            "cristal",
            "conector",
            "fonte",
            "terra",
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
                    board_lib::PadSpec {
                        x: -1.27,
                        y: 0.0,
                        w: 1.6,
                        h: 1.6,
                        round: true,
                    },
                    board_lib::PadSpec {
                        x: 1.27,
                        y: 0.0,
                        w: 1.6,
                        h: 1.6,
                        round: true,
                    },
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
        assert!(dev
            .insert_library_footprint(d.path(), "NAO-EXISTE")
            .is_none());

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
        assert_eq!(
            dev.schematic.comps[q2].reference, "Q2",
            "NPN e PNP compartilham a numeração Q"
        );
        assert!(dev.schematic.to_spice().contains("QNPN"));
        assert!(dev.schematic.to_spice().contains("QPNP"));

        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(back.user_library, dev.user_library);
        assert!(back
            .pcb
            .footprints
            .iter()
            .any(|f| f.value == "MINHA-2P" && f.pads.len() == 2));
        assert!(back
            .pcb
            .footprints
            .iter()
            .any(|f| f.value == "QFP-32" && f.pads.len() == 32));
        assert!(back
            .schematic
            .comps
            .iter()
            .any(|c| c.symbol == Symbol::Crystal));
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
        assert!(
            dev.drc_report.count("borda") >= 1,
            "{:?}",
            dev.drc_report.by_rule
        );
        dev.save(d.path());
        assert!(d.path().join("Dev/drc-regras.json").is_file());
        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(back.drc_rules.edge_clearance, 6.0);
        assert!(back.drc_report.count("borda") >= 1);
        assert!(board_drc::report_lines(&back.drc_report)
            .iter()
            .any(|l| l.contains("borda")));
    }

    #[test]
    fn o_simulador_roda_transiente_e_varredura_pelo_painel() {
        let c = Circuit {
            nodes: 3,
            parts: vec![
                Part::Fonte {
                    a: 1,
                    b: 0,
                    volts: 10.0,
                },
                Part::Resistor {
                    a: 1,
                    b: 2,
                    ohms: 1000.0,
                },
                Part::Capacitor {
                    a: 2,
                    b: 0,
                    farads: 1e-6,
                },
            ],
        };
        let mut setup = board_spice::SimSetup {
            mode: board_spice::SimMode::Tran,
            dt: 1e-5,
            steps: 50,
            ..Default::default()
        };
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
    fn o_save_do_dev_protege_projeto_3d_novo_sem_caminho() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev {
            jogo3d: jogo3d::Jogo3D::new_starter("Novo 3D"),
            ..Dev::default()
        };
        assert!(dev.has_unsaved_work());
        assert_eq!(dev.unsaved_buffers(), 0);
        dev.save(d.path());
        let path = d.path().join("Dev/jogo3d/projeto.tanima");
        assert!(path.is_file());
        assert!(d.path().join("Dev/jogo3d/cenas/main.tcena").is_file());
        assert!(!dev.has_unsaved_work());
        assert_eq!(dev.jogo3d.project_path.as_deref(), Some(path.as_path()));
        let raw: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(cfg_path(d.path())).unwrap()).unwrap();
        assert_eq!(raw["jogo3d_project"], "Dev/jogo3d/projeto.tanima");

        // o starter implícito do Dev::default() não cria arquivo nem suja
        let d2 = tempfile::tempdir().unwrap();
        let mut def = Dev::default();
        assert!(!def.has_unsaved_work());
        def.save(d2.path());
        assert!(!d2.path().join("Dev/jogo3d/projeto.tanima").exists());
    }

    #[test]
    fn descartar_jogo3d_recarrega_o_salvo_ou_volta_ao_starter() {
        let d = tempfile::tempdir().unwrap();
        let mut j = jogo3d::Jogo3D::new_starter("Salvo");
        let path = d.path().join("Dev/jogo3d/projeto.tanima");
        j.save_as(&path).unwrap();
        let id = j.add_node(motor::cena::NodeKind::Marker, None);
        let mut dev = Dev {
            jogo3d: j,
            ..Dev::default()
        };
        dev.jogo3d.synth.seed = 99;
        assert!(dev.has_unsaved_work());
        dev.discard_jogo3d();
        assert!(!dev.has_unsaved_work());
        assert!(
            dev.jogo3d.cena.node(&id).is_none(),
            "descartar recarrega o arquivo salvo"
        );
        assert_eq!(dev.jogo3d.synth.seed, 99, "a aba mapsynth é preservada");

        let mut dev2 = Dev {
            jogo3d: jogo3d::Jogo3D::new_starter("Sujo"),
            ..Dev::default()
        };
        dev2.jogo3d.synth.texture_name = "Pedra".into();
        assert!(dev2.has_unsaved_work());
        dev2.discard_jogo3d();
        assert!(!dev2.has_unsaved_work());
        assert!(dev2.jogo3d.project_path.is_none());
        assert_eq!(dev2.jogo3d.synth.texture_name, "Pedra");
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
            SCH_QUICK_SYMBOLS
                .iter()
                .map(|(sym, _)| *sym)
                .collect::<Vec<_>>(),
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
