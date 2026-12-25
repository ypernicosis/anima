//! `techne_render` — renderização do Techne EDA.
//!
//! O backend principal usa a cena retida e o renderizador wgpu do Kelvin
//! (`kelvin-render`), com câmera de enquadramento automático, seleção de
//! camadas, paletas KiCad/Kelvin e PNG headless. O mesmo crate oferece
//! renderização de um `.kicad_pcb` ou diretamente de um projeto `.teda`
//! (extraindo a árvore `source/` preservada para um diretório temporário).

use kelvin_engine::geom::V2;
use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::board_bbox::document_extents;
use kelvin_engine::pcb::export::{Reporter, Severity};
use kelvin_engine::pcb::footprint_bbox::{compute_bounding_box, BoardVisibility};
use kelvin_engine::pcb::layer::{
    Lset, PcbLayerId, B_CU, B_FAB, B_SILKS, EDGE_CUTS, F_CU, F_FAB, F_SILKS, PCB_LAYER_ID_COUNT,
};
use kelvin_engine::pcb::plot::jobs::{all_layers_mask, get_board};
use kelvin_engine::settings::layer_ids::{
    LAYER_ANCHOR, LAYER_BOARD_OUTLINE_AREA, LAYER_DRAWINGSHEET, LAYER_PAD_NETNAMES, LAYER_POINTS,
    LAYER_RATSNEST, LAYER_VIA_NETNAMES,
};
use kelvin_render::pcb::{BoardScene, DisplayOptions, Inputs, Palette, ViewOptions, Visibility};
use kelvin_render::{Camera, Headless};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use techne_teda::{sha256_hex, TedaProject};

mod sch;
pub use sch::{
    render_sch_file, render_teda_sch_file, schematic_source_rel, SchRenderConfig, SchRenderMeta,
    SchRenderOutput, SchSheetInfo, SchTheme,
};

pub const MAX_SIDE: u32 = 8192;
const MIN_SIDE: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RenderPalette {
    Kelvin,
    Porcelain,
    Kicad,
    KicadClassic,
}

impl RenderPalette {
    pub fn parse(s: &str) -> Result<Self, RenderError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "kelvin" => Ok(RenderPalette::Kelvin),
            "porcelain" => Ok(RenderPalette::Porcelain),
            "kicad" => Ok(RenderPalette::Kicad),
            "kicad-classic" | "classic" | "kicadclassic" => Ok(RenderPalette::KicadClassic),
            other => Err(RenderError::InvalidConfig(format!(
                "paleta desconhecida {other:?} (use kicad, kelvin, porcelain ou classic)"
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            RenderPalette::Kelvin => "kelvin",
            RenderPalette::Porcelain => "porcelain",
            RenderPalette::Kicad => "kicad",
            RenderPalette::KicadClassic => "kicad-classic",
        }
    }

    fn kelvin(self) -> Palette {
        match self {
            RenderPalette::Kelvin => Palette::Kelvin,
            RenderPalette::Porcelain => Palette::Porcelain,
            RenderPalette::Kicad => Palette::KiCad,
            RenderPalette::KicadClassic => Palette::KiCadClassic,
        }
    }
}

impl Default for RenderPalette {
    fn default() -> Self {
        RenderPalette::Kicad
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RenderSide {
    Front,
    Back,
}

impl RenderSide {
    pub fn parse(s: &str) -> Result<Self, RenderError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "front" | "f" | "top" => Ok(RenderSide::Front),
            "back" | "b" | "bottom" => Ok(RenderSide::Back),
            other => Err(RenderError::InvalidConfig(format!(
                "lado desconhecido {other:?} (use front ou back)"
            ))),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            RenderSide::Front => "front",
            RenderSide::Back => "back",
        }
    }
}

/// Backend de rasterização de placas: GPU (wgpu/Kelvin), CPU (tiny-skia) ou
/// automático (GPU se houver; senão CPU).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RenderBackend {
    #[default]
    Auto,
    Gpu,
    Cpu,
}

impl RenderBackend {
    pub fn parse(s: &str) -> Result<Self, RenderError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(RenderBackend::Auto),
            "gpu" | "wgpu" => Ok(RenderBackend::Gpu),
            "cpu" => Ok(RenderBackend::Cpu),
            other => Err(RenderError::InvalidConfig(format!(
                "backend desconhecido {other:?} (use auto, gpu ou cpu)"
            ))),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            RenderBackend::Auto => "auto",
            RenderBackend::Gpu => "gpu",
            RenderBackend::Cpu => "cpu",
        }
    }
}

/// Configuração de uma imagem de placa.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderConfig {
    pub width: u32,
    pub height: u32,
    /// Margem em fração do menor lado (0.06 = 6%).
    pub margin: f64,
    pub palette: RenderPalette,
    /// Se definido, mostra as camadas do lado escolhido + Edge.Cuts.
    pub side: Option<RenderSide>,
    /// Camadas explícitas (nomes KiCad como "F.Cu", "Edge.Cuts", "*.Cu").
    /// Tem precedência sobre `side`, mas precisa pertencer ao lado se ambos forem dados.
    pub layers: Vec<String>,
    /// Camadas a excluir após a seleção.
    pub exclude_layers: Vec<String>,
    /// Oculta F.Fab/B.Fab (padrão; mostre com `show_fab_layers`).
    pub hide_fab: bool,
    pub show_fab_layers: bool,
    pub show_net_names: bool,
    pub show_pad_numbers: bool,
    pub show_page_limits: bool,
    pub flipped: bool,
    /// Escolha de backend; `Auto` usa GPU quando disponível e cai para CPU.
    pub backend: RenderBackend,
}

impl Default for RenderConfig {
    fn default() -> Self {
        RenderConfig {
            width: 1600,
            height: 1100,
            margin: 0.06,
            palette: RenderPalette::Kicad,
            side: None,
            layers: Vec::new(),
            exclude_layers: Vec::new(),
            hide_fab: true,
            show_fab_layers: false,
            show_net_names: false,
            show_pad_numbers: false,
            show_page_limits: false,
            flipped: false,
            backend: RenderBackend::Auto,
        }
    }
}

impl RenderConfig {
    pub fn validate(&self) -> Result<(), RenderError> {
        if !(MIN_SIDE..=MAX_SIDE).contains(&self.width)
            || !(MIN_SIDE..=MAX_SIDE).contains(&self.height)
        {
            return Err(RenderError::InvalidConfig(format!(
                "dimensões {}x{} fora do intervalo {MIN_SIDE}..={MAX_SIDE}",
                self.width, self.height
            )));
        }
        if !self.margin.is_finite() || !(0.0..0.45).contains(&self.margin) {
            return Err(RenderError::InvalidConfig(format!(
                "margem {} inválida (use 0.0 a 0.45)",
                self.margin
            )));
        }
        Ok(())
    }
    pub fn with_size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }
    pub fn with_palette(mut self, palette: RenderPalette) -> Self {
        self.palette = palette;
        self
    }
    pub fn with_side(mut self, side: RenderSide) -> Self {
        self.side = Some(side);
        self
    }
    pub fn with_layers<I, S>(mut self, layers: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.layers = layers.into_iter().map(Into::into).collect();
        self
    }
    pub fn with_backend(mut self, backend: RenderBackend) -> Self {
        self.backend = backend;
        self
    }
}

impl RenderPalette {
    fn cpu(self) -> techne_eda_raster::CpuPalette {
        match self {
            RenderPalette::Kelvin => techne_eda_raster::CpuPalette::Kelvin,
            RenderPalette::Porcelain => techne_eda_raster::CpuPalette::Porcelain,
            RenderPalette::Kicad => techne_eda_raster::CpuPalette::Kicad,
            RenderPalette::KicadClassic => techne_eda_raster::CpuPalette::KicadClassic,
        }
    }
}

#[derive(Debug)]
pub enum RenderError {
    Io(String),
    Teda(String),
    Load(String),
    InvalidConfig(String),
    Gpu(String),
    Cpu(String),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenderError::Io(e) => write!(f, "erro de E/S: {e}"),
            RenderError::Teda(e) => write!(f, "erro no .teda: {e}"),
            RenderError::Load(e) => write!(f, "não foi possível ler a placa: {e}"),
            RenderError::InvalidConfig(e) => write!(f, "configuração inválida: {e}"),
            RenderError::Gpu(e) => write!(f, "sem dispositivo de render (wgpu): {e}"),
            RenderError::Cpu(e) => write!(f, "erro no rasterizador CPU: {e}"),
        }
    }
}
impl std::error::Error for RenderError {}

/// Metadados de uma imagem renderizada (serializáveis para relatórios/CLI).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RenderMeta {
    pub source: String,
    pub width: u32,
    pub height: u32,
    pub output_px_per_mm: f64,
    pub bounds_min_mm: [f64; 2],
    pub bounds_max_mm: [f64; 2],
    pub layers: Vec<String>,
    pub palette: String,
    pub side: Option<String>,
    pub primitives: usize,
    pub backend: String,
    pub load_ms: f64,
    pub build_ms: f64,
    pub draw_ms: f64,
    pub png_bytes: usize,
    pub png_sha256: String,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct RenderOutput {
    pub png: Vec<u8>,
    pub meta: RenderMeta,
}

impl RenderOutput {
    pub fn save(&self, path: &Path) -> Result<(), RenderError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| RenderError::Io(e.to_string()))?;
            }
        }
        fs::write(path, &self.png).map_err(|e| RenderError::Io(format!("{}: {e}", path.display())))
    }
}

pub(crate) fn reporter_messages(rep: &Reporter) -> Vec<String> {
    rep.messages
        .iter()
        .filter(|(sev, _)| matches!(sev, Severity::Error | Severity::Warning))
        .map(|(_, m)| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .collect()
}

fn layer_by_name(_board: &Board, token: &str) -> Option<PcbLayerId> {
    if let Some(l) = PcbLayerId::name_to_layer(token) {
        return Some(l);
    }
    // Fallback tolerante a caixa: "f.cu" → "F.Cu", nomes de usuário etc.
    let want = token.to_ascii_lowercase();
    for i in 0..PCB_LAYER_ID_COUNT {
        let l = PcbLayerId(i);
        if l.name().to_ascii_lowercase() == want {
            return Some(l);
        }
    }
    None
}

fn apply_layer_tokens(
    board: &Board,
    tokens: &[String],
    mask: &mut Lset,
    what: &str,
) -> Result<(), RenderError> {
    for raw in tokens {
        for token in raw.split(',') {
            let token = token.trim();
            if token.is_empty() {
                continue;
            }
            let lower = token.to_ascii_lowercase();
            match lower.as_str() {
                "front" | "top" | "f" | "front_mask" => {
                    *mask = mask.or(Lset::front_mask());
                }
                "back" | "bottom" | "b" | "back_mask" => {
                    *mask = mask.or(Lset::back_mask());
                }
                "*.cu" | "cu" | "copper" => {
                    *mask = mask.or(board.enabled_layers.and(Lset::all_cu()));
                }
                "*.silks" | "silks" => {
                    *mask = mask.or(Lset::of(&[F_SILKS, B_SILKS]));
                }
                _ => match layer_by_name(board, token) {
                    Some(l) => {
                        mask.set(l);
                    }
                    None => {
                        return Err(RenderError::InvalidConfig(format!(
                            "{what}: camada desconhecida {token:?} (exemplos: F.Cu, B.Cu, Edge.Cuts, F.Silkscreen, *.Cu)"
                        )))
                    }
                },
            };
        }
    }
    Ok(())
}

/// Resolve a máscara de camadas visíveis e valida a combinação `side` + `layers`.
fn resolve_mask(board: &Board, cfg: &RenderConfig) -> Result<Lset, RenderError> {
    let hide_fab = cfg.hide_fab && !cfg.show_fab_layers;
    let mut mask;
    if cfg.layers.iter().any(|l| !l.trim().is_empty()) {
        mask = Lset::EMPTY;
        apply_layer_tokens(board, &cfg.layers, &mut mask, "layers")?;
        if let Some(side) = cfg.side {
            let allowed = if side == RenderSide::Front {
                Lset::front_mask()
            } else {
                Lset::back_mask()
            }
            .or(Lset::of(&[EDGE_CUTS]));
            let forbidden: Vec<String> = mask
                .seq()
                .filter(|&l| !allowed.contains(l))
                .map(|l| l.name())
                .collect();
            if !forbidden.is_empty() {
                return Err(RenderError::InvalidConfig(format!(
                    "camadas fora do lado {}: {}",
                    side.name(),
                    forbidden.join(", ")
                )));
            }
        }
    } else if let Some(side) = cfg.side {
        let primary = if side == RenderSide::Front {
            F_CU
        } else {
            B_CU
        };
        let side_mask = if side == RenderSide::Front {
            Lset::front_mask()
        } else {
            Lset::back_mask()
        };
        let mut layers: Vec<PcbLayerId> = side_mask.or(Lset::of(&[EDGE_CUTS])).seq().collect();
        layers.sort_by_key(|&l| l != primary);
        mask = Lset::of(&layers);
    } else {
        // Prefere as camadas habilitadas no próprio arquivo (evita listar
        // In7..In62 inexistentes); cai para a máscara completa se vazio.
        mask = if board.enabled_layers.any() {
            board.enabled_layers
        } else {
            all_layers_mask()
        };
    }
    if hide_fab {
        mask.reset(F_FAB);
        mask.reset(B_FAB);
    }
    if !cfg.exclude_layers.is_empty() {
        let mut ex = Lset::EMPTY;
        apply_layer_tokens(board, &cfg.exclude_layers, &mut ex, "exclude_layers")?;
        mask = mask.without(ex);
    }
    if !mask.any() {
        return Err(RenderError::InvalidConfig(
            "nenhuma camada visível após a seleção".into(),
        ));
    }
    Ok(mask)
}

fn layer_names(mask: Lset) -> Vec<String> {
    mask.seq().map(|l| l.name()).collect()
}

pub(crate) struct ExtractedTeda {
    _temp: TempDir,
    pub(crate) path: PathBuf,
    pub(crate) rel: String,
}

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub(crate) struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn make_temp_dir() -> Result<TempDir, RenderError> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "techne-render-{}-{}-{}",
        std::process::id(),
        nanos,
        n
    ));
    fs::create_dir_all(&dir).map_err(|e| RenderError::Io(format!("{}: {e}", dir.display())))?;
    Ok(TempDir(dir))
}

fn safe_rel(rel: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in rel.replace('\\', "/").split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains('\0') {
            return None;
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Caminho da placa preservada em `source/` dentro de um `.teda` (com prefixo `source/`).
pub fn board_source_rel(proj: &TedaProject) -> Option<String> {
    let normalize = |s: &str| -> String {
        if s.starts_with("source/") {
            s.to_string()
        } else {
            format!("source/{s}")
        }
    };
    if let Some(project) = proj.documents.get("project.json") {
        if let Some(src) = project
            .pointer("/import/files/board/source")
            .and_then(|v| v.as_str())
        {
            return Some(normalize(src));
        }
        if project.pointer("/source_format").and_then(|v| v.as_str()) == Some("kicad_pcb") {
            if let Some(src) = project.pointer("/import/source").and_then(|v| v.as_str()) {
                return Some(normalize(src));
            }
        }
    }
    proj.blobs
        .keys()
        .find(|k| k.starts_with("source/") && k.ends_with(".kicad_pcb"))
        .cloned()
}

fn extract_teda_sources(proj: &TedaProject, temp: &TempDir) -> Result<(), RenderError> {
    for (key, data) in &proj.blobs {
        let Some(rel) = key.strip_prefix("source/") else {
            continue;
        };
        let Some(rel) = safe_rel(rel) else {
            continue;
        };
        let dest = temp.0.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| RenderError::Io(format!("{}: {e}", parent.display())))?;
        }
        fs::write(&dest, data).map_err(|e| RenderError::Io(format!("{}: {e}", dest.display())))?;
    }
    Ok(())
}

fn extract_teda_board(proj: &TedaProject) -> Result<ExtractedTeda, RenderError> {
    let extracted = extract_teda_rel(
        proj,
        board_source_rel(proj),
        "placa",
        "projeto não tem placa KiCad preservada em source/",
    )?;
    // Se o .teda tem edições tipadas, renderiza o modelo atual (source + edits).
    let edits = techne_eda_edit::teda::edits_from_teda(proj)
        .map_err(|e| RenderError::Teda(format!("edits/board.json: {e}")))?;
    if !edits.is_empty() {
        let (text, _report) = techne_eda_edit::apply_edits_to_pcb(&extracted.path, &edits)
            .map_err(|e| RenderError::Teda(format!("aplicando edições da placa: {e}")))?;
        fs::write(&extracted.path, text)
            .map_err(|e| RenderError::Io(format!("{}: {e}", extracted.path.display())))?;
    }
    Ok(extracted)
}

pub(crate) fn extract_teda_rel(
    proj: &TedaProject,
    rel: Option<String>,
    what: &str,
    missing_msg: &str,
) -> Result<ExtractedTeda, RenderError> {
    let rel = rel.ok_or_else(|| RenderError::Teda(missing_msg.to_string()))?;
    let rel_clean = rel.strip_prefix("source/").unwrap_or(&rel).to_string();
    if !proj.blobs.contains_key(&rel) {
        return Err(RenderError::Teda(format!(
            "blob {rel} ausente no .teda ({what} preservada?)"
        )));
    }
    let temp = make_temp_dir()?;
    extract_teda_sources(proj, &temp)?;
    let root_rel = safe_rel(&rel_clean).ok_or_else(|| {
        RenderError::InvalidConfig(format!("caminho de {what} inválido: {rel_clean}"))
    })?;
    let path = temp.0.join(&root_rel);
    if !path.is_file() {
        return Err(RenderError::Teda(format!(
            "{what} extraída não encontrada em {}",
            path.display()
        )));
    }
    Ok(ExtractedTeda {
        _temp: temp,
        path,
        rel: rel_clean,
    })
}

struct SceneSetup {
    mask: Lset,
    layers: Vec<String>,
    min: V2,
    max: V2,
    camera: Camera,
    view: ViewOptions,
}

fn scene_setup(
    board: &Board,
    cfg: &RenderConfig,
    display_source: &str,
    size: (u32, u32),
) -> Result<SceneSetup, RenderError> {
    let mask = resolve_mask(board, cfg)?;
    let layers = layer_names(mask);

    // Caixa de conteúdo das camadas visíveis; fallback para a página se vazia.
    let bv = BoardVisibility {
        visible_layers: mask,
        ..BoardVisibility::default()
    };
    let mut bbox = compute_bounding_box(board, &bv, false, false);
    if bbox.width() <= 0 && bbox.height() <= 0 {
        bbox = document_extents(board, &bv);
    }
    if bbox.width() <= 0 && bbox.height() <= 0 {
        return Err(RenderError::Load(format!(
            "{}: nada visível nas camadas selecionadas",
            display_source
        )));
    }
    let min = bbox.origin();
    let max = bbox.end();
    let margin_px = cfg.margin * f64::from(size.0.min(size.1));
    let camera = Camera::fit(min, max, size, margin_px);

    // Cena e opções de visualização equivalentes ao preview de placa do Kelvin.
    let mut hidden = HashSet::new();
    hidden.extend([
        LAYER_RATSNEST,
        LAYER_ANCHOR,
        LAYER_DRAWINGSHEET,
        LAYER_VIA_NETNAMES,
        LAYER_POINTS,
        LAYER_BOARD_OUTLINE_AREA,
    ]);
    if !cfg.show_pad_numbers {
        hidden.insert(LAYER_PAD_NETNAMES);
    }
    let mut visibility = Visibility::all();
    visibility.layers = mask;
    visibility.hidden_elements = hidden;
    let display = DisplayOptions {
        net_names: if cfg.show_net_names { 3 } else { 0 },
        pad_numbers: cfg.show_pad_numbers,
        pad_clearance: false,
        show_page_limits: cfg.show_page_limits,
        ..DisplayOptions::default()
    };
    let view = ViewOptions {
        display,
        visibility,
        active_layer: F_CU.0,
        palette: cfg.palette.kelvin(),
        flipped: cfg.flipped,
        file_name: display_source.to_string(),
        ..ViewOptions::default()
    };
    Ok(SceneSetup {
        mask,
        layers,
        min,
        max,
        camera,
        view,
    })
}

/// Renderizador reutilizável: mantém o dispositivo wgpu e os caches de cena do
/// Kelvin entre chamadas (útil para miniaturas em lote e previews).
pub struct PcbRenderer {
    gpu: Option<Headless>,
}

impl PcbRenderer {
    /// Cria um renderizador: usa a GPU se houver; caso contrário fica pronto
    /// para o fallback CPU (rasterização de placas em tiny-skia).
    pub fn new() -> Result<Self, RenderError> {
        Ok(PcbRenderer {
            gpu: Headless::new().ok(),
        })
    }

    /// Exige GPU (retorna erro se o dispositivo wgpu não estiver disponível).
    pub fn new_gpu() -> Result<Self, RenderError> {
        let gpu = Headless::new().map_err(RenderError::Gpu)?;
        Ok(PcbRenderer { gpu: Some(gpu) })
    }

    /// Renderizador só-CPU (útil para CI/headless e para testar o fallback).
    pub fn new_cpu() -> Self {
        PcbRenderer { gpu: None }
    }

    pub fn has_gpu(&self) -> bool {
        self.gpu.is_some()
    }

    pub fn is_gpu_available() -> bool {
        Headless::new().is_ok()
    }

    fn gpu_mut(&mut self) -> Result<&mut Headless, RenderError> {
        self.gpu.as_mut().ok_or_else(|| {
            RenderError::Gpu("dispositivo wgpu indisponível (use o backend CPU para placas)".into())
        })
    }

    /// Renderiza um `.kicad_pcb` em disco.
    pub fn render_pcb(
        &mut self,
        path: &Path,
        cfg: &RenderConfig,
    ) -> Result<RenderOutput, RenderError> {
        let name = path.display().to_string();
        self.render_board_file(path, &name, None, None, cfg)
    }

    /// Renderiza a placa preservada dentro de um `.teda`.
    pub fn render_teda(
        &mut self,
        path: &Path,
        cfg: &RenderConfig,
    ) -> Result<RenderOutput, RenderError> {
        let proj = TedaProject::load(path).map_err(|e| RenderError::Teda(e.to_string()))?;
        let extracted = extract_teda_board(&proj)?;
        let display = format!("{}#source/{}", path.display(), extracted.rel);
        self.render_board_file(&extracted.path, &display, Some("teda"), None, cfg)
    }

    /// Renderiza a partir de bytes de um `.kicad_pcb` (grava num temporário).
    pub fn render_pcb_bytes(
        &mut self,
        bytes: &[u8],
        file_name: &str,
        cfg: &RenderConfig,
    ) -> Result<RenderOutput, RenderError> {
        cfg.validate()?;
        let temp = make_temp_dir()?;
        let base = Path::new(file_name)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("placa.kicad_pcb");
        let safe_name = if base.ends_with(".kicad_pcb") {
            base.to_string()
        } else {
            format!("{base}.kicad_pcb")
        };
        let path = temp.0.join(safe_name);
        fs::write(&path, bytes).map_err(|e| RenderError::Io(format!("{}: {e}", path.display())))?;
        self.render_board_file(&path, file_name, Some("bytes"), None, cfg)
    }

    fn render_board_file(
        &mut self,
        board_path: &Path,
        display_source: &str,
        backend_tag: Option<&str>,
        side_for_meta: Option<RenderSide>,
        cfg: &RenderConfig,
    ) -> Result<RenderOutput, RenderError> {
        cfg.validate()?;
        let t0 = Instant::now();
        let path_str = board_path.to_string_lossy().to_string();
        let mut rep = Reporter::default();
        let loaded = get_board(&path_str, &mut rep).ok_or_else(|| {
            let msgs = reporter_messages(&rep);
            RenderError::Load(if msgs.is_empty() {
                format!("{display_source}: arquivo não reconhecido como .kicad_pcb")
            } else {
                format!("{display_source}: {}", msgs.join("; "))
            })
        })?;
        let load_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let warnings = reporter_messages(&rep);
        let board = &loaded.board;

        let use_cpu = match cfg.backend {
            RenderBackend::Cpu => true,
            RenderBackend::Gpu => false,
            RenderBackend::Auto => self.gpu.is_none(),
        };
        if use_cpu {
            let mask = resolve_mask(board, cfg)?;
            let layers = layer_names(mask);
            let opts = techne_eda_raster::CpuRenderOptions {
                width: cfg.width,
                height: cfg.height,
                margin: cfg.margin,
                palette: cfg.palette.cpu(),
            };
            let t = Instant::now();
            let cpu = techne_eda_raster::render_board_cpu(board, mask, &opts)
                .map_err(RenderError::Cpu)?;
            let cpu_ms = t.elapsed().as_secs_f64() * 1000.0;
            let side = side_for_meta.or(cfg.side);
            let backend = match backend_tag {
                Some(tag) => format!("cpu-tiny-skia/{tag}"),
                None => "cpu-tiny-skia".to_string(),
            };
            let meta = RenderMeta {
                source: display_source.to_string(),
                width: cfg.width,
                height: cfg.height,
                output_px_per_mm: cpu.output_px_per_mm,
                bounds_min_mm: cpu.bounds_min_mm,
                bounds_max_mm: cpu.bounds_max_mm,
                layers,
                palette: cfg.palette.name().to_string(),
                side: side.map(|s| s.name().to_string()),
                primitives: cpu.primitives,
                backend,
                load_ms,
                build_ms: 0.0,
                draw_ms: cpu_ms,
                png_bytes: cpu.png.len(),
                png_sha256: sha256_hex(&cpu.png),
                warnings,
            };
            return Ok(RenderOutput { png: cpu.png, meta });
        }
        if cfg.backend == RenderBackend::Gpu && self.gpu.is_none() {
            return Err(RenderError::Gpu(
                "backend gpu pedido, mas o dispositivo wgpu não está disponível".into(),
            ));
        }

        let setup = scene_setup(board, cfg, display_source, (cfg.width, cfg.height))?;
        let (layers, min, max, camera, view) =
            (setup.layers, setup.min, setup.max, setup.camera, setup.view);
        let inputs = Inputs::from_connectivity(board, &loaded.connectivity);

        let t1 = Instant::now();
        let mut scene = BoardScene::build(board, &inputs, view, camera.pixels_per_nm);
        let primitives = scene.scene.primitive_count();
        let build_ms = t1.elapsed().as_secs_f64() * 1000.0;

        let t2 = Instant::now();
        let gpu = self
            .gpu
            .as_mut()
            .ok_or_else(|| RenderError::Gpu("dispositivo wgpu indisponível".into()))?;
        let png = gpu.png(&mut scene.scene, &camera, (cfg.width, cfg.height));
        let draw_ms = t2.elapsed().as_secs_f64() * 1000.0;

        if png.is_empty() {
            return Err(RenderError::Gpu("renderizador devolveu PNG vazio".into()));
        }
        let side = side_for_meta.or(cfg.side);
        let backend = match backend_tag {
            Some(tag) => format!("kelvin-wgpu/{tag}"),
            None => "kelvin-wgpu".to_string(),
        };
        let meta = RenderMeta {
            source: display_source.to_string(),
            width: cfg.width,
            height: cfg.height,
            output_px_per_mm: camera.pixels_per_nm * 1e6,
            bounds_min_mm: [f64::from(min.x) / 1e6, f64::from(min.y) / 1e6],
            bounds_max_mm: [f64::from(max.x) / 1e6, f64::from(max.y) / 1e6],
            layers,
            palette: cfg.palette.name().to_string(),
            side: side.map(|s| s.name().to_string()),
            primitives,
            backend,
            load_ms,
            build_ms,
            draw_ms,
            png_bytes: png.len(),
            png_sha256: sha256_hex(&png),
            warnings,
        };
        Ok(RenderOutput { png, meta })
    }
}

/// Renderiza um `.kicad_pcb` criando um dispositivo novo (conveniência).
pub fn render_pcb_file(path: &Path, cfg: &RenderConfig) -> Result<RenderOutput, RenderError> {
    let mut r = PcbRenderer::new()?;
    r.render_pcb(path, cfg)
}

/// Renderiza a placa de um `.teda` criando um dispositivo novo (conveniência).
pub fn render_teda_file(path: &Path, cfg: &RenderConfig) -> Result<RenderOutput, RenderError> {
    let mut r = PcbRenderer::new()?;
    r.render_teda(path, cfg)
}

/// Inspeciona o PNG (largura, altura) sem decodificar todos os pixels.
pub fn png_dimensions(png: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if png.len() < 24 || &png[..8] != SIG || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(png[20..24].try_into().ok()?);
    Some((w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valida_configuracao_e_paletas() {
        assert!(RenderConfig::default().validate().is_ok());
        assert!(RenderConfig::default().with_size(8, 8).validate().is_err());
        assert!(RenderConfig::default()
            .with_size(9000, 100)
            .validate()
            .is_err());
        assert!(RenderPalette::parse("kicad-classic").unwrap() == RenderPalette::KicadClassic);
        assert!(RenderPalette::parse("classic").unwrap() == RenderPalette::KicadClassic);
        assert!(RenderPalette::parse("nope").is_err());
        assert!(RenderSide::parse("top").unwrap() == RenderSide::Front);
        assert!(RenderSide::parse("bottom").unwrap() == RenderSide::Back);
    }

    #[test]
    fn png_dimensions_le_cabecalho() {
        let mut png = vec![0u8; 24];
        png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        png[12..16].copy_from_slice(b"IHDR");
        png[16..20].copy_from_slice(&640u32.to_be_bytes());
        png[20..24].copy_from_slice(&480u32.to_be_bytes());
        assert_eq!(png_dimensions(&png), Some((640, 480)));
        assert_eq!(png_dimensions(b"curto"), None);
    }
}

/// Imagem RGBA decodificada (para texturas egui/wgpu, miniaturas e testes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    /// Pixels em ordem RGBA, 8 bits por canal, `width * height * 4` bytes.
    pub pixels: Vec<u8>,
}

/// Decodifica um PNG RGBA/RGB/cinza de 8 bits para RGBA (usado para exibir o
/// render headless em texturas da UI sem depender de outro decoder).
pub fn decode_png_rgba(png_bytes: &[u8]) -> Result<RgbaImage, RenderError> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder
        .read_info()
        .map_err(|e| RenderError::Io(format!("PNG inválido: {e}")))?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| RenderError::Io("PNG grande demais".into()))?;
    let mut buf = vec![0u8; size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| RenderError::Io(format!("PNG inválido: {e}")))?;
    let data = &buf[..info.buffer_size()];
    let (w, h) = (info.width, info.height);
    let pixels = match (info.color_type, info.bit_depth) {
        (png::ColorType::Rgba, png::BitDepth::Eight) => data.to_vec(),
        (png::ColorType::Rgb, png::BitDepth::Eight) => {
            let mut out = Vec::with_capacity(data.len() / 3 * 4);
            for px in data.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        (png::ColorType::Grayscale, png::BitDepth::Eight) => {
            let mut out = Vec::with_capacity(data.len() * 4);
            for &v in data {
                out.extend_from_slice(&[v, v, v, 255]);
            }
            out
        }
        (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight) => {
            let mut out = Vec::with_capacity(data.len() / 2 * 4);
            for px in data.chunks_exact(2) {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            out
        }
        (ct, bd) => {
            return Err(RenderError::Io(format!(
                "PNG não suportado para decodificação: {ct:?}/{bd:?}"
            )))
        }
    };
    debug_assert_eq!(pixels.len(), w as usize * h as usize * 4);
    Ok(RgbaImage {
        width: w,
        height: h,
        pixels,
    })
}

/// Cena interativa retida: carrega a placa uma vez, mantém o `BoardScene` e o
/// dispositivo wgpu, e permite pan/zoom/fit/reconfiguração sem recarregar o
/// arquivo. É a base do canvas do Techne EDA (o app converte o PNG/RGBA em
/// textura ou usa o callback wgpu).
pub struct PcbScene {
    gpu: Headless,
    board: Board,
    inputs: Inputs,
    cfg: RenderConfig,
    size: (u32, u32),
    mask: Lset,
    source: String,
    backend_tag: Option<&'static str>,
    scene: BoardScene,
    camera: Camera,
    bounds_min: V2,
    bounds_max: V2,
    load_ms: f64,
    build_ms: f64,
    warnings: Vec<String>,
}

pub(crate) fn validate_size(width: u32, height: u32) -> Result<(), RenderError> {
    if !(MIN_SIDE..=MAX_SIDE).contains(&width) || !(MIN_SIDE..=MAX_SIDE).contains(&height) {
        return Err(RenderError::InvalidConfig(format!(
            "dimensões {width}x{height} fora do intervalo {MIN_SIDE}..={MAX_SIDE}"
        )));
    }
    Ok(())
}

impl PcbScene {
    /// Abre um `.kicad_pcb` em memória e prepara a cena para o tamanho da config.
    pub fn open(path: &Path, cfg: &RenderConfig) -> Result<Self, RenderError> {
        let name = path.display().to_string();
        Self::open_board_file(path, &name, None, cfg)
    }

    /// Abre a placa preservada em um `.teda`.
    pub fn open_teda(path: &Path, cfg: &RenderConfig) -> Result<Self, RenderError> {
        let proj = TedaProject::load(path).map_err(|e| RenderError::Teda(e.to_string()))?;
        let extracted = extract_teda_board(&proj)?;
        let display = format!("{}#source/{}", path.display(), extracted.rel);
        Self::open_board_file(&extracted.path, &display, Some("teda"), cfg)
    }

    /// Abre uma placa a partir dos bytes `.kicad_pcb` em memória (ex.: o texto
    /// exportado pelo modelo legado do app) gravando num temporário descartável.
    pub fn open_bytes(
        bytes: &[u8],
        file_name: &str,
        cfg: &RenderConfig,
    ) -> Result<Self, RenderError> {
        cfg.validate()?;
        let temp = make_temp_dir()?;
        let base = Path::new(file_name)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("placa.kicad_pcb");
        let safe_name = if base.ends_with(".kicad_pcb") {
            base.to_string()
        } else {
            format!("{base}.kicad_pcb")
        };
        let path = temp.0.join(safe_name);
        fs::write(&path, bytes).map_err(|e| RenderError::Io(format!("{}: {e}", path.display())))?;
        let display = format!("memoria:{file_name}");
        Self::open_board_file(&path, &display, Some("bytes"), cfg)
    }

    fn open_board_file(
        board_path: &Path,
        display_source: &str,
        backend_tag: Option<&'static str>,
        cfg: &RenderConfig,
    ) -> Result<Self, RenderError> {
        cfg.validate()?;
        let gpu = Headless::new().map_err(RenderError::Gpu)?;
        let t0 = Instant::now();
        let path_str = board_path.to_string_lossy().to_string();
        let mut rep = Reporter::default();
        let loaded = get_board(&path_str, &mut rep).ok_or_else(|| {
            let msgs = reporter_messages(&rep);
            RenderError::Load(if msgs.is_empty() {
                format!("{display_source}: arquivo não reconhecido como .kicad_pcb")
            } else {
                format!("{display_source}: {}", msgs.join("; "))
            })
        })?;
        let load_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let warnings = reporter_messages(&rep);
        let size = (cfg.width, cfg.height);
        let setup = scene_setup(&loaded.board, cfg, display_source, size)?;
        let inputs = Inputs::from_connectivity(&loaded.board, &loaded.connectivity);
        let t1 = Instant::now();
        let scene = BoardScene::build(
            &loaded.board,
            &inputs,
            setup.view,
            setup.camera.pixels_per_nm,
        );
        let build_ms = t1.elapsed().as_secs_f64() * 1000.0;
        Ok(PcbScene {
            gpu,
            board: loaded.board,
            inputs,
            cfg: cfg.clone(),
            size,
            mask: setup.mask,
            source: display_source.to_string(),
            backend_tag,
            scene,
            camera: setup.camera,
            bounds_min: setup.min,
            bounds_max: setup.max,
            load_ms,
            build_ms,
            warnings,
        })
    }

    pub fn board(&self) -> &Board {
        &self.board
    }
    pub fn config(&self) -> &RenderConfig {
        &self.cfg
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn camera(&self) -> Camera {
        self.camera
    }
    pub fn size(&self) -> (u32, u32) {
        self.size
    }
    pub fn layer_mask(&self) -> Lset {
        self.mask
    }
    pub fn layers(&self) -> Vec<String> {
        layer_names(self.mask)
    }
    pub fn bounds_nm(&self) -> (V2, V2) {
        (self.bounds_min, self.bounds_max)
    }
    pub fn is_teda(&self) -> bool {
        self.backend_tag == Some("teda")
    }
    pub fn load_ms(&self) -> f64 {
        self.load_ms
    }
    pub fn build_ms(&self) -> f64 {
        self.build_ms
    }

    fn fit_camera(&self) -> Camera {
        let margin_px = self.cfg.margin * f64::from(self.size.0.min(self.size.1));
        Camera::fit(self.bounds_min, self.bounds_max, self.size, margin_px)
    }

    fn fit_ppn(&self) -> f64 {
        self.fit_camera().pixels_per_nm
    }

    /// Reenquadra a placa inteira (zoom fit).
    pub fn fit(&mut self) {
        self.camera = self.fit_camera();
        self.scene.set_zoom(self.camera.pixels_per_nm);
    }

    /// Move a câmera em pixels de tela (arrastar conteúdo: dx>0 move para a direita).
    pub fn pan_px(&mut self, dx: f64, dy: f64) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        let ppn = self.camera.pixels_per_nm.max(1e-18);
        self.camera.center[0] -= dx / ppn;
        self.camera.center[1] -= dy / ppn;
    }

    /// Zoom em torno de um ponto em pixels da tela (ex.: posição do cursor).
    /// O fator é limitado entre 2% e 500× o enquadramento inicial.
    pub fn zoom_at(&mut self, pixel: [f64; 2], factor: f64) {
        if !factor.is_finite() || factor <= 0.0 || !pixel[0].is_finite() || !pixel[1].is_finite() {
            return;
        }
        let cur = self.camera.pixels_per_nm;
        if cur <= 0.0 {
            return;
        }
        let fit = self.fit_ppn().max(1e-18);
        let target = (cur * factor).clamp(fit * 0.02, fit * 500.0);
        let effective = target / cur;
        if (effective - 1.0).abs() < f64::EPSILON {
            return;
        }
        self.camera.zoom_about(pixel, self.size, effective);
        self.scene.set_zoom(self.camera.pixels_per_nm);
    }

    /// Zoom no centro da tela.
    pub fn zoom_by(&mut self, factor: f64) {
        let c = [f64::from(self.size.0) / 2.0, f64::from(self.size.1) / 2.0];
        self.zoom_at(c, factor);
    }

    /// Redimensiona a área de desenho; `refit` reenquadra a placa, senão preserva câmera/zoom.
    pub fn resize(&mut self, width: u32, height: u32, refit: bool) -> Result<(), RenderError> {
        validate_size(width, height)?;
        self.size = (width, height);
        self.cfg.width = width;
        self.cfg.height = height;
        if refit {
            self.fit();
        }
        Ok(())
    }

    /// Reconstrói a cena com outra configuração (camadas, paleta, lado, flip,
    /// nomes etc.) sem recarregar a placa do disco. O tamanho vem de `cfg`.
    pub fn reconfigure(&mut self, cfg: RenderConfig) -> Result<(), RenderError> {
        cfg.validate()?;
        validate_size(cfg.width, cfg.height)?;
        let setup = scene_setup(&self.board, &cfg, &self.source, (cfg.width, cfg.height))?;
        let t = Instant::now();
        let scene = BoardScene::build(
            &self.board,
            &self.inputs,
            setup.view,
            setup.camera.pixels_per_nm,
        );
        self.build_ms = t.elapsed().as_secs_f64() * 1000.0;
        self.cfg = cfg;
        self.size = (self.cfg.width, self.cfg.height);
        self.mask = setup.mask;
        self.camera = setup.camera;
        self.bounds_min = setup.min;
        self.bounds_max = setup.max;
        self.scene = scene;
        Ok(())
    }

    /// Renderiza o quadro atual (posição/zoom atuais) em PNG + metadados.
    pub fn render(&mut self) -> Result<RenderOutput, RenderError> {
        let t = Instant::now();
        self.scene.set_zoom(self.camera.pixels_per_nm);
        let png = self.gpu.png(&mut self.scene.scene, &self.camera, self.size);
        let draw_ms = t.elapsed().as_secs_f64() * 1000.0;
        if png.is_empty() {
            return Err(RenderError::Gpu("renderizador devolveu PNG vazio".into()));
        }
        let backend = match self.backend_tag {
            Some(tag) => format!("kelvin-wgpu/scene/{tag}"),
            None => "kelvin-wgpu/scene".to_string(),
        };
        let meta = RenderMeta {
            source: self.source.clone(),
            width: self.size.0,
            height: self.size.1,
            output_px_per_mm: self.camera.pixels_per_nm * 1e6,
            bounds_min_mm: [
                f64::from(self.bounds_min.x) / 1e6,
                f64::from(self.bounds_min.y) / 1e6,
            ],
            bounds_max_mm: [
                f64::from(self.bounds_max.x) / 1e6,
                f64::from(self.bounds_max.y) / 1e6,
            ],
            layers: layer_names(self.mask),
            palette: self.cfg.palette.name().to_string(),
            side: self.cfg.side.map(|s| s.name().to_string()),
            primitives: self.scene.scene.primitive_count(),
            backend,
            load_ms: self.load_ms,
            build_ms: self.build_ms,
            draw_ms,
            png_bytes: png.len(),
            png_sha256: sha256_hex(&png),
            warnings: self.warnings.clone(),
        };
        Ok(RenderOutput { png, meta })
    }

    /// Renderiza e devolve os pixels RGBA decodificados (para textura na UI).
    pub fn render_rgba(&mut self) -> Result<(RgbaImage, RenderMeta), RenderError> {
        let out = self.render()?;
        let img = decode_png_rgba(&out.png)?;
        Ok((img, out.meta))
    }
}
