//! `techne_eda_3d` — render 3D de placas do Techne EDA com o raytracer Kelvin.
//!
//! Renderiza um `.kicad_pcb` ou um projeto `.teda` (extraindo a árvore
//! `source/` preservada para um diretório temporário e aplicando as edições
//! tipadas de `edits/board.json`) usando o pipeline de raytracing vendorizado
//! do Kelvin (`kelvin-engine` + `kelvin-render`), em processo, sem shell-out.
//!
//! O fluxo espelha `kelvin_ax::cli::pcb_render::trace_picture_owned`, mas
//! usando as APIs públicas de `kelvin_engine`/`kelvin_render` para também
//! sintetizar modelos 3D "stand-in" para pegadas cujo modelo não está
//! instalado, e para compor a imagem exatamente nas dimensões pedidas (o
//! raytracer trabalha num buffer interno múltiplo de 8 px com margem de 36 px
//! e devolve `TracedPicture::offset`).
//!
//! # Limitações
//!
//! - Modelos ausentes viram stand-ins sintetizados no cache do usuário do
//!   Kelvin; se o cache não estiver disponível o render continua sem eles e
//!   registra um aviso em `meta.warnings`.
//! - O raytracer exige mais de 36 px por lado (a validação aceita 16..=8192,
//!   mas o render rejeita abaixo de 37 px com `InvalidArgument`).
//! - Em build debug o raytracer é lento, sobretudo em `High` com piso,
//!   perspectiva e pós-processamento; prefira `Basic` e resoluções pequenas em
//!   testes/CI.
//! - `Default`/`Transparent` em PNG têm fundo transparente; `Opaque` usa o
//!   fundo do tema (pode variar com configurações locais do KiCad).
//! - O raytracer não garante texto 3D legível; edições tipadas de valor podem
//!   alterar pouco os pixels, enquanto edições geométricas (via, trilha,
//!   pegada) mudam a imagem de forma inequívoca.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use kelvin_engine::jobs::{
    PcbRender, RenderBackground, RenderFormat, RenderQuality, RenderSide as KelvinSide,
};
use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::connectivity::ConnectivityData;
use kelvin_engine::pcb::export::vrml::loaded_board_owned;
use kelvin_engine::pcb::export::{Reporter, Severity};
use kelvin_engine::pcb::item_bbox::footprint_bbox;
use kelvin_engine::pcb::model3d::cache::ModelCache;
use kelvin_engine::pcb::model3d::viewer::board_adapter::{
    BoardAdapter, FOLLOW_PCB, FOLLOW_PLOT_SETTINGS, LEGACY_COLORS, RANGE_SCALE_3D,
};
use kelvin_engine::pcb::plot::jobs::get_board;
use kelvin_engine::pcb::units::mm_to_iu;
use kelvin_engine::project::Project;
use kelvin_engine::settings::color4d::Color4d;
use kelvin_engine::settings::color_settings::ColorSettings;
use kelvin_engine::settings::eda_3d_viewer_settings::{
    new_eda_3d_viewer_settings, Eda3dViewerSettings,
};
use kelvin_engine::settings::layer_ids::{LAYER_3D_BACKGROUND_BOTTOM, LAYER_3D_BACKGROUND_TOP};
use kelvin_engine::settings::settings_manager::{
    calculate_user_settings_path, Platform, SettingsManager,
};
use kelvin_render::model3d::camera::{ProjectionType, TrackBall, View3dType};
use kelvin_render::model3d::dimension_shapes;
use kelvin_render::model3d::encode_png;
use kelvin_render::model3d::raytrace_buffer::real_buffer;
use kelvin_render::model3d::raytracing::object_3d::Shape3d;
use kelvin_render::model3d::raytracing::render::{render_picture, TraceSettings, TracedPicture};
use kelvin_render::model3d::raytracing::scene as raytrace_scene;
use kelvin_render::model3d::synth;
use serde::{Deserialize, Serialize};
use techne_eda_edit::apply_edits_to_pcb;
use techne_eda_edit::teda::{edits_from_teda, materialize_teda_source, teda_board_source_rel};
use techne_teda::{sha256_hex, TedaError, TedaProject};

/// Lado mínimo aceito na validação de opções (o raytracer em si exige > 36 px;
/// ver [`Board3dOptions::validate`]).
pub const MIN_SIDE: u32 = 16;
/// Lado máximo aceito na validação de opções.
pub const MAX_SIDE: u32 = 8192;
/// Identificador do backend gravado em [`Board3dMeta::backend`].
pub const BACKEND: &str = "kelvin-raytrace-3d";

/// Lado de onde a câmera observa a placa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Board3dSide {
    Top,
    Bottom,
    Left,
    Right,
    Front,
    Back,
}

impl Board3dSide {
    pub fn parse(s: &str) -> Result<Self, Board3dError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "top" | "superior" => Ok(Board3dSide::Top),
            "bottom" | "inferior" => Ok(Board3dSide::Bottom),
            "left" | "esquerda" => Ok(Board3dSide::Left),
            "right" | "direita" => Ok(Board3dSide::Right),
            "front" | "frente" => Ok(Board3dSide::Front),
            "back" | "tras" | "trás" => Ok(Board3dSide::Back),
            other => Err(Board3dError::InvalidArgument(format!(
                "lado desconhecido {other:?} (use top, bottom, left, right, front ou back)"
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Board3dSide::Top => "top",
            Board3dSide::Bottom => "bottom",
            Board3dSide::Left => "left",
            Board3dSide::Right => "right",
            Board3dSide::Front => "front",
            Board3dSide::Back => "back",
        }
    }

    fn kelvin(self) -> KelvinSide {
        match self {
            Board3dSide::Top => KelvinSide::Top,
            Board3dSide::Bottom => KelvinSide::Bottom,
            Board3dSide::Left => KelvinSide::Left,
            Board3dSide::Right => KelvinSide::Right,
            Board3dSide::Front => KelvinSide::Front,
            Board3dSide::Back => KelvinSide::Back,
        }
    }
}

impl std::fmt::Display for Board3dSide {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Qualidade do raytracer: `Basic` (mais rápido) ou `High` (reflexos,
/// texturas procedurais, sombras e pós-processamento).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Board3dQuality {
    Basic,
    High,
}

impl Board3dQuality {
    pub fn parse(s: &str) -> Result<Self, Board3dError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "basic" | "basica" | "básica" => Ok(Board3dQuality::Basic),
            "high" | "alta" => Ok(Board3dQuality::High),
            other => Err(Board3dError::InvalidArgument(format!(
                "qualidade desconhecida {other:?} (use basic ou high)"
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Board3dQuality::Basic => "basic",
            Board3dQuality::High => "high",
        }
    }

    fn kelvin(self) -> RenderQuality {
        match self {
            Board3dQuality::Basic => RenderQuality::Basic,
            Board3dQuality::High => RenderQuality::High,
        }
    }
}

impl std::fmt::Display for Board3dQuality {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Fundo da imagem. Em PNG, `Default` produz fundo transparente (como no
/// Kelvin/KiCad); `Transparent` força transparência; `Opaque` usa o fundo do
/// tema.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Board3dBackground {
    Default,
    Transparent,
    Opaque,
}

impl Board3dBackground {
    pub fn parse(s: &str) -> Result<Self, Board3dError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "default" | "padrao" | "padrão" => Ok(Board3dBackground::Default),
            "transparent" | "transparente" => Ok(Board3dBackground::Transparent),
            "opaque" | "opaco" => Ok(Board3dBackground::Opaque),
            other => Err(Board3dError::InvalidArgument(format!(
                "fundo desconhecido {other:?} (use default, transparent ou opaque)"
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Board3dBackground::Default => "default",
            Board3dBackground::Transparent => "transparent",
            Board3dBackground::Opaque => "opaque",
        }
    }

    fn kelvin(self) -> RenderBackground {
        match self {
            Board3dBackground::Default => RenderBackground::Default,
            Board3dBackground::Transparent => RenderBackground::Transparent,
            Board3dBackground::Opaque => RenderBackground::Opaque,
        }
    }
}

impl std::fmt::Display for Board3dBackground {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Opções de render 3D de uma placa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Board3dOptions {
    pub width: u32,
    pub height: u32,
    pub side: Board3dSide,
    /// Rotação da câmera em graus `[X, Y, Z]` (relativa ao lado escolhido).
    pub rotate_deg: [f64; 3],
    /// Fator de zoom da câmera (finito e > 0).
    pub zoom: f64,
    pub perspective: bool,
    /// Habilita piso, sombras e pós-processamento (no modo Basic).
    pub floor: bool,
    pub quality: Board3dQuality,
    pub background: Board3dBackground,
    pub use_board_stackup_colors: bool,
}

impl Default for Board3dOptions {
    fn default() -> Self {
        Board3dOptions {
            width: 1200,
            height: 900,
            side: Board3dSide::Top,
            rotate_deg: [0.0, 0.0, 0.0],
            zoom: 1.0,
            perspective: false,
            floor: false,
            quality: Board3dQuality::Basic,
            background: Board3dBackground::Default,
            use_board_stackup_colors: true,
        }
    }
}

impl Board3dOptions {
    pub fn validate(&self) -> Result<(), Board3dError> {
        if !(MIN_SIDE..=MAX_SIDE).contains(&self.width)
            || !(MIN_SIDE..=MAX_SIDE).contains(&self.height)
        {
            return Err(Board3dError::InvalidArgument(format!(
                "dimensões {}x{} fora do intervalo {MIN_SIDE}..={MAX_SIDE}",
                self.width, self.height
            )));
        }
        if !self.zoom.is_finite() || self.zoom <= 0.0 {
            return Err(Board3dError::InvalidArgument(format!(
                "zoom {} inválido (precisa ser finito e > 0)",
                self.zoom
            )));
        }
        if self.rotate_deg.iter().any(|angle| !angle.is_finite()) {
            return Err(Board3dError::InvalidArgument(format!(
                "rotação {:?} inválida (use três ângulos finitos em graus)",
                self.rotate_deg
            )));
        }
        Ok(())
    }

    pub fn with_size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }
}

/// Metadados de um render 3D (serializáveis para relatórios/CLI).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Board3dMeta {
    pub source: String,
    pub width: u32,
    pub height: u32,
    pub side: Board3dSide,
    pub quality: Board3dQuality,
    pub background: Board3dBackground,
    pub perspective: bool,
    pub floor: bool,
    pub rotate_deg: [f64; 3],
    pub zoom: f64,
    pub use_board_stackup_colors: bool,
    pub backend: String,
    /// Triângulos de modelos 3D na cena (objetos `Triangle` do raytracer).
    pub triangles: usize,
    /// Quantidade de modelos sintetizados (stand-ins) para pegadas sem modelo.
    pub synthesized_parts: usize,
    pub elapsed_ms: f64,
    pub load_ms: f64,
    pub render_ms: f64,
    pub png_bytes: usize,
    pub png_sha256: String,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

/// Saída do render 3D: PNG RGBA e metadados.
#[derive(Clone, Debug)]
pub struct Board3dOutput {
    pub png: Vec<u8>,
    pub meta: Board3dMeta,
}

impl Board3dOutput {
    pub fn save(&self, path: &Path) -> Result<(), Board3dError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| Board3dError::Io(format!("{}: {e}", parent.display())))?;
            }
        }
        fs::write(path, &self.png).map_err(|e| Board3dError::Io(format!("{}: {e}", path.display())))
    }
}

/// Erros do render 3D.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Board3dError {
    Io(String),
    Teda(String),
    Load(String),
    InvalidArgument(String),
    Render(String),
    Unsupported(String),
}

impl std::fmt::Display for Board3dError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Board3dError::Io(e) => write!(f, "erro de E/S: {e}"),
            Board3dError::Teda(e) => write!(f, "erro no .teda: {e}"),
            Board3dError::Load(e) => write!(f, "não foi possível carregar a placa: {e}"),
            Board3dError::InvalidArgument(e) => write!(f, "argumento inválido: {e}"),
            Board3dError::Render(e) => write!(f, "falha no render 3D: {e}"),
            Board3dError::Unsupported(e) => write!(f, "recurso não suportado: {e}"),
        }
    }
}

impl std::error::Error for Board3dError {}

/// Renderiza um `.kicad_pcb` em PNG (raytracing Kelvin, em processo).
pub fn render_pcb_3d(path: &Path, opts: &Board3dOptions) -> Result<Board3dOutput, Board3dError> {
    let source = path.display().to_string();
    render_board_3d(path, &source, opts, Vec::new())
}

/// Renderiza bytes de um `.kicad_pcb` (gravados num diretório temporário
/// limpo ao final, inclusive em erro). Modelos relativos ao diretório do
/// arquivo não estarão disponíveis; modelos ausentes são sintetizados.
pub fn render_pcb_bytes_3d(
    bytes: &[u8],
    file_name: &str,
    opts: &Board3dOptions,
) -> Result<Board3dOutput, Board3dError> {
    opts.validate()?;
    ensure_renderable_size(opts)?;
    let temp = make_temp_dir("teda-3d-bytes")?;
    let safe_name = safe_board_file_name(file_name);
    let path = temp.0.join(&safe_name);
    fs::write(&path, bytes).map_err(|e| Board3dError::Io(format!("{}: {e}", path.display())))?;
    let source = format!("memoria:{file_name}");
    let out = render_board_3d(&path, &source, opts, Vec::new());
    drop(temp);
    out
}

/// Renderiza um projeto `.teda`: extrai `source/` para um temporário,
/// aplica `edits/board.json` (edições tipadas) e renderiza a placa atual.
pub fn render_teda_3d(path: &Path, opts: &Board3dOptions) -> Result<Board3dOutput, Board3dError> {
    opts.validate()?;
    ensure_renderable_size(opts)?;
    let proj = TedaProject::load(path).map_err(|e| match e {
        TedaError::Io(message) => Board3dError::Io(format!("{}: {message}", path.display())),
        other => Board3dError::Teda(other.to_string()),
    })?;
    let rel = teda_board_source_rel(&proj).ok_or_else(|| {
        Board3dError::Teda("projeto .teda não tem placa KiCad preservada em source/".into())
    })?;
    if !proj.blobs.contains_key(&rel) {
        return Err(Board3dError::Teda(format!(
            "blob {rel} ausente no .teda (placa preservada?)"
        )));
    }
    let rel_clean = rel.strip_prefix("source/").unwrap_or(&rel);
    let rel_path = safe_relative(rel_clean).ok_or_else(|| {
        Board3dError::Teda(format!("caminho de placa inválido no .teda: {rel_clean}"))
    })?;
    let edits =
        edits_from_teda(&proj).map_err(|e| Board3dError::Teda(format!("edits/board.json: {e}")))?;

    let temp = make_temp_dir("teda-3d")?;
    materialize_teda_source(&proj, &temp.0).map_err(|e| match e {
        techne_eda_edit::EditError::Io(message) => Board3dError::Io(message),
        other => Board3dError::Teda(format!("extraindo source/: {other}")),
    })?;
    let board_path = temp.0.join(&rel_path);
    if !board_path.is_file() {
        return Err(Board3dError::Teda(format!(
            "placa extraída não encontrada em {}",
            board_path.display()
        )));
    }
    let mut notes = Vec::new();
    if !edits.is_empty() {
        let (text, report) = apply_edits_to_pcb(&board_path, &edits)
            .map_err(|e| Board3dError::Teda(format!("aplicando edições da placa: {e}")))?;
        fs::write(&board_path, text.as_bytes())
            .map_err(|e| Board3dError::Io(format!("{}: {e}", board_path.display())))?;
        notes.push(format!(
            "{} edição(ões) tipada(s) aplicada(s) de edits/board.json ({} pegadas, {} trilhas, {} vias)",
            report.applied.len(),
            report.footprints,
            report.tracks,
            report.vias
        ));
    }
    let source = format!("{}#source/{}", path.display(), rel_clean);
    let out = render_board_3d(&board_path, &source, opts, notes);
    // Garante a limpeza do temporário mesmo em erro.
    drop(temp);
    out
}

/// Wrapper reutilizável (o pipeline de raytracing é sem estado entre chamadas;
/// mantém a mesma API dos renderizadores do Techne EDA).
#[derive(Clone, Debug, Default)]
pub struct Board3dRenderer;

impl Board3dRenderer {
    pub fn new() -> Self {
        Board3dRenderer
    }

    pub fn render_pcb(
        &mut self,
        path: &Path,
        opts: &Board3dOptions,
    ) -> Result<Board3dOutput, Board3dError> {
        render_pcb_3d(path, opts)
    }

    pub fn render_teda(
        &mut self,
        path: &Path,
        opts: &Board3dOptions,
    ) -> Result<Board3dOutput, Board3dError> {
        render_teda_3d(path, opts)
    }

    pub fn render_pcb_bytes(
        &mut self,
        bytes: &[u8],
        file_name: &str,
        opts: &Board3dOptions,
    ) -> Result<Board3dOutput, Board3dError> {
        render_pcb_bytes_3d(bytes, file_name, opts)
    }
}

// ---------------------------------------------------------------------------
// Pipeline interno

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);
static SYNTH_LOCK: Mutex<()> = Mutex::new(());

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_temp_dir(prefix: &str) -> Result<TempDir, Board3dError> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{nanos}-{seq}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| Board3dError::Io(format!("{}: {e}", dir.display())))?;
    Ok(TempDir(dir))
}

fn safe_relative(rel: &str) -> Option<PathBuf> {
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

fn safe_board_file_name(file_name: &str) -> String {
    let base = Path::new(file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("placa.kicad_pcb");
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_control() || c == '/' || c == '\\' {
                '_'
            } else {
                c
            }
        })
        .collect();
    if clean.to_ascii_lowercase().ends_with(".kicad_pcb") {
        clean
    } else {
        format!("{clean}.kicad_pcb")
    }
}

fn ensure_renderable_size(opts: &Board3dOptions) -> Result<(), Board3dError> {
    if real_buffer((opts.width, opts.height)).is_none() {
        return Err(Board3dError::InvalidArgument(format!(
            "dimensões {}x{} não suportadas pelo raytracer Kelvin (use pelo menos 37 px em cada lado)",
            opts.width, opts.height
        )));
    }
    Ok(())
}

fn render_board_3d(
    board_path: &Path,
    source: &str,
    opts: &Board3dOptions,
    mut notes: Vec<String>,
) -> Result<Board3dOutput, Board3dError> {
    opts.validate()?;
    ensure_renderable_size(opts)?;
    let started = Instant::now();
    let load_started = Instant::now();

    let filename = board_path.display().to_string();
    let mut reporter = Reporter::default();
    // `pcb::plot::jobs::get_board` carrega a placa sem o efeito colateral de
    // `export::jobs::get_board_in`, que grava `<placa>.kicad_prl` ao lado do
    // arquivo de entrada quando ele não existe.
    let loaded = get_board(&filename, &mut reporter).ok_or_else(|| {
        Board3dError::Load(error_text(&reporter, "não foi possível abrir a placa"))
    })?;
    let (board, board_file) = (loaded.board, loaded.file);

    let job = build_job(opts, &filename);
    let mut warnings = reporter_warnings(&reporter);

    let project = Project::open(&board_file.path.with_extension("kicad_pro")).ok();
    let board_dir = board_file.path.parent().unwrap_or(Path::new(""));
    let mut cache = ModelCache::new(project.as_ref(), board_dir)
        .substituting_missing_wrl()
        .with_installed_libraries();
    let (mut board, connectivity) =
        loaded_board_owned(board, project.as_ref().map(|project| &project.file));

    let mut synthesized_parts = 0usize;
    {
        let _guard = SYNTH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        match synth::with_stand_ins(&board, &mut cache) {
            Ok((display, made)) => {
                synthesized_parts = made.len();
                board = display;
            }
            Err(error) => warnings.push(format!(
                "não foi possível sintetizar modelos 3D para pegadas sem modelo: {error}"
            )),
        }
    }
    let board = Arc::new(board);
    let connectivity = Arc::new(connectivity);
    cache.preload_footprints(&board);
    if synthesized_parts > 0 {
        notes.push(format!(
            "{synthesized_parts} modelo(s) 3D sintetizado(s) (stand-in) para pegadas sem modelo instalado"
        ));
    }

    let adapter = prepare_adapter(&job, board, connectivity, &mut reporter, false)?;

    let mut camera = new_camera(&job);
    let scene = raytrace_scene::reload(&adapter, &mut cache, &mut camera);
    let triangles = scene
        .container
        .objects
        .iter()
        .filter(|object| matches!(object.shape, Shape3d::Triangle(_)))
        .count();
    place_camera(&job, &adapter, &mut camera);

    warnings.extend(reporter_warnings(&reporter));
    dedupe(&mut warnings);

    let load_ms = load_started.elapsed().as_secs_f64() * 1000.0;

    let render_started = Instant::now();
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let settings = TraceSettings::from_adapter(&adapter);
    let picture = render_picture(
        &scene,
        &camera,
        &settings,
        adapter.bg_color_top,
        adapter.bg_color_bot,
        [opts.width, opts.height],
        threads,
        &AtomicBool::new(false),
    )
    .ok_or_else(|| Board3dError::Render("o raytracer não produziu imagem".into()))?;
    let render_ms = render_started.elapsed().as_secs_f64() * 1000.0;
    let picture_size = (picture.size[0], picture.size[1]);
    drop((scene, adapter, cache));

    let (rgba, padded) = pad_to_window(&picture, opts.width, opts.height);
    if padded {
        notes.push(format!(
            "buffer interno do raytracer {}x{} composto em {}x{} com preenchimento do fundo",
            picture_size.0, picture_size.1, opts.width, opts.height
        ));
    }
    let png = encode_png(&rgba, (opts.width, opts.height));
    let png_sha256 = sha256_hex(&png);
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    let png_bytes = png.len();

    let meta = Board3dMeta {
        source: source.to_string(),
        width: opts.width,
        height: opts.height,
        side: opts.side,
        quality: opts.quality,
        background: opts.background,
        perspective: opts.perspective,
        floor: opts.floor,
        rotate_deg: opts.rotate_deg,
        zoom: opts.zoom,
        use_board_stackup_colors: opts.use_board_stackup_colors,
        backend: BACKEND.to_string(),
        triangles,
        synthesized_parts,
        elapsed_ms,
        load_ms,
        render_ms,
        png_bytes,
        png_sha256,
        notes,
        warnings,
    };
    Ok(Board3dOutput { png, meta })
}

fn build_job(opts: &Board3dOptions, filename: &str) -> PcbRender {
    let mut job = PcbRender::default();
    job.filename = filename.to_string();
    job.format = RenderFormat::Png;
    job.width = opts.width as i32;
    job.height = opts.height as i32;
    job.side = opts.side.kelvin();
    job.rotation_x = opts.rotate_deg[0];
    job.rotation_y = opts.rotate_deg[1];
    job.rotation_z = opts.rotate_deg[2];
    job.zoom = opts.zoom;
    job.perspective = opts.perspective;
    job.floor = opts.floor;
    job.quality = opts.quality.kelvin();
    job.bg_style = opts.background.kelvin();
    job.use_board_stackup_colors = opts.use_board_stackup_colors;
    // Preset vazio = camadas 3D padrão visíveis (placa, cobre, máscara, seda,
    // modelos), sem depender das configurações de plot da placa.
    job.appearance_preset = String::new();
    job
}

fn error_text(reporter: &Reporter, fallback: &str) -> String {
    let errors: Vec<String> = reporter
        .messages
        .iter()
        .filter(|(severity, _)| *severity == Severity::Error)
        .map(|(_, message)| message.trim().to_string())
        .filter(|message| !message.is_empty())
        .collect();
    if errors.is_empty() {
        fallback.to_string()
    } else {
        errors.join("; ")
    }
}

fn reporter_warnings(reporter: &Reporter) -> Vec<String> {
    reporter
        .messages
        .iter()
        .filter(|(severity, _)| *severity == Severity::Warning)
        .map(|(_, message)| message.trim().to_string())
        .filter(|message| !message.is_empty())
        .collect()
}

fn dedupe(items: &mut Vec<String>) {
    let mut seen = Vec::new();
    items.retain(|item| {
        if seen.contains(item) {
            false
        } else {
            seen.push(item.clone());
            true
        }
    });
}

fn color([intensity_r, intensity_g, intensity_b]: [f64; 3]) -> Color4d {
    Color4d::new(intensity_r, intensity_g, intensity_b, 1.0)
}

fn user_settings() -> (Eda3dViewerSettings, ColorSettings) {
    let path = calculate_user_settings_path(
        Platform::current(),
        &|name| std::env::var(name).ok(),
        true,
        true,
    );
    let mut settings = new_eda_3d_viewer_settings();
    settings.write_file = false;
    let _ = settings.load_from_file(Some(&path));
    let mut manager = SettingsManager::new(path);
    let theme = manager.get_color_settings("user").values.clone();
    (settings.values, theme)
}

fn render_settings(job: &PcbRender, user: Eda3dViewerSettings) -> Eda3dViewerSettings {
    let defaults = Eda3dViewerSettings::default();
    let mut cfg = Eda3dViewerSettings {
        base: defaults.base,
        aui_show_layer_manager: defaults.aui_show_layer_manager,
        aui_right_panel_width: defaults.aui_right_panel_width,
        export_image_width: defaults.export_image_width,
        export_image_height: defaults.export_image_height,
        export_image_x_resolution: defaults.export_image_x_resolution,
        export_image_y_resolution: defaults.export_image_y_resolution,
        export_image_size_units: defaults.export_image_size_units,
        export_image_resolution_units: defaults.export_image_resolution_units,
        export_image_lock_aspect_ratio: defaults.export_image_lock_aspect_ratio,
        use_stackup_colors: defaults.use_stackup_colors,
        current_layer_preset: defaults.current_layer_preset,
        ..user
    };
    if job.appearance_preset.is_empty() {
        cfg.render_show_footprints_not_in_posfile = true;
        cfg.render_show_footprints_dnp = true;
        cfg.render_show_footprints_insert = true;
        cfg.render_show_footprints_normal = true;
        cfg.render_show_footprints_virtual = true;
    }
    match job.quality {
        RenderQuality::Basic => {
            cfg.render_raytrace_anti_aliasing = true;
            cfg.render_raytrace_backfloor = job.floor;
            cfg.render_raytrace_post_processing = job.floor;
            cfg.render_raytrace_procedural_textures = false;
            cfg.render_raytrace_reflections = false;
            cfg.render_raytrace_shadows = job.floor;
            cfg.render_plated_and_bare_copper = true;
            cfg.render_raytrace_refractions = true;
            cfg.render_raytrace_recursivelevel_refractions = 1;
        }
        RenderQuality::High => {
            cfg.render_raytrace_anti_aliasing = true;
            cfg.render_raytrace_backfloor = true;
            cfg.render_raytrace_post_processing = true;
            cfg.render_raytrace_procedural_textures = true;
            cfg.render_raytrace_reflections = true;
            cfg.render_raytrace_shadows = true;
            cfg.render_raytrace_refractions = true;
            cfg.render_plated_and_bare_copper = true;
        }
        RenderQuality::JobSettings => {
            cfg.render_raytrace_anti_aliasing = job.anti_alias;
            cfg.render_raytrace_backfloor = job.floor;
            cfg.render_raytrace_post_processing = job.post_process;
            cfg.render_raytrace_procedural_textures = job.procedural_textures;
        }
        RenderQuality::User => {}
    }
    cfg.render_raytrace_light_color_top = color(job.light_top_intensity);
    cfg.render_raytrace_light_color_bottom = color(job.light_bottom_intensity);
    cfg.render_raytrace_light_color_camera = color(job.light_camera_intensity);
    cfg.render_raytrace_light_color = vec![color(job.light_side_intensity); 8];
    let elevation = job.light_side_elevation;
    cfg.render_raytrace_light_elevation = vec![
        elevation, elevation, elevation, elevation, -elevation, -elevation, -elevation, -elevation,
    ];
    cfg.render_raytrace_light_azimuth = vec![45, 135, 225, 315, 45, 135, 225, 315];
    cfg.current_layer_preset = job.appearance_preset.clone();
    cfg.use_stackup_colors = job.use_board_stackup_colors;
    cfg
}

fn prepare_adapter(
    job: &PcbRender,
    board: Arc<Board>,
    connectivity: Arc<ConnectivityData>,
    reporter: &mut Reporter,
    opengl_copper_thickness: bool,
) -> Result<BoardAdapter, Board3dError> {
    let (user, theme) = user_settings();
    let mut cfg = render_settings(job, user);
    cfg.render_opengl_copper_thickness = opengl_copper_thickness;
    let mut adapter = BoardAdapter::new(board.clone(), connectivity, dimension_shapes, cfg);
    adapter.color_settings = theme;
    adapter.is_board_view = false;
    if job.appearance_preset == FOLLOW_PCB || job.appearance_preset == FOLLOW_PLOT_SETTINGS {
        let visible = adapter.visible_layers();
        adapter.set_visible_layers(&visible);
    } else if let Some(preset) = adapter.cfg.find_preset(&job.appearance_preset).cloned() {
        adapter.set_visible_layers(&preset.layers);
        adapter.set_layer_colors(&preset.colors);
        if preset.name.to_lowercase() == LEGACY_COLORS {
            adapter.cfg.use_stackup_colors = false;
        }
    }
    if job.bg_style == RenderBackground::Transparent
        || (job.bg_style == RenderBackground::Default && job.format == RenderFormat::Png)
    {
        adapter
            .color_overrides
            .insert(LAYER_3D_BACKGROUND_TOP, Color4d::new(1.0, 1.0, 1.0, 0.0));
        adapter
            .color_overrides
            .insert(LAYER_3D_BACKGROUND_BOTTOM, Color4d::new(1.0, 1.0, 1.0, 0.0));
    }
    let footprint_box =
        |index: usize| footprint_bbox(&board, &board.footprints[index], true).unwrap_or_default();
    if let Err(error) = adapter.init_settings(&footprint_box, reporter) {
        reporter.report(error.message.clone(), Severity::Error);
        return Err(Board3dError::Render(error.message));
    }
    Ok(adapter)
}

fn new_camera(job: &PcbRender) -> TrackBall {
    let mut camera = TrackBall::new(2.0 * RANGE_SCALE_3D);
    camera.set_projection(if job.perspective {
        ProjectionType::Perspective
    } else {
        ProjectionType::Ortho
    });
    camera.set_cur_window_size([job.width, job.height]);
    camera
}

fn place_camera(job: &PcbRender, adapter: &BoardAdapter, camera: &mut TrackBall) {
    let cm_to_3d = (adapter.biu_to_3d_units * f64::from(mm_to_iu(10.0))) as f32;
    camera.view_command_t1(view_command(job.side));
    let [look_at_x, look_at_y, look_at_z] = camera.lookat_pos_t1;
    let [pivot_x, pivot_y, pivot_z] = [
        job.pivot_x as f32 * cm_to_3d,
        job.pivot_y as f32 * cm_to_3d,
        job.pivot_z as f32 * cm_to_3d,
    ];
    camera.set_look_at_pos_t1([
        look_at_x + pivot_x,
        look_at_y + pivot_y,
        look_at_z + pivot_z,
    ]);
    camera.pan_t1([job.pan_x as f32, job.pan_y as f32, job.pan_z as f32]);
    camera.zoom_t1(job.zoom as f32);
    camera.rotate_x_t1(deg2rad(job.rotation_x) as f32);
    camera.rotate_y_t1(deg2rad(job.rotation_y) as f32);
    camera.rotate_z_t1(deg2rad(job.rotation_z) as f32);
    camera.interpolate(1.0);
    camera.set_t0_and_t1_current_t();
    camera.parameters_changed();
}

fn view_command(side: KelvinSide) -> View3dType {
    match side {
        KelvinSide::Top => View3dType::Top,
        KelvinSide::Bottom => View3dType::Bottom,
        KelvinSide::Left => View3dType::Left,
        KelvinSide::Right => View3dType::Right,
        KelvinSide::Front => View3dType::Front,
        KelvinSide::Back => View3dType::Back,
    }
}

fn deg2rad(deg: f64) -> f64 {
    deg * std::f64::consts::PI / 180.0
}

/// Compõe o buffer interno do raytracer (múltiplo de 32 px, centrado com
/// `offset` na janela pedida) na imagem final exatamente `width`×`height`.
/// As bordas são preenchidas com a cor de fundo amostrada nas bordas do
/// buffer tracejado (transparente no modo padrão/transparente, opaca no modo
/// `Opaque`).
fn pad_to_window(picture: &TracedPicture, width: u32, height: u32) -> (Vec<u8>, bool) {
    let (rw, rh) = (picture.size[0] as usize, picture.size[1] as usize);
    let (w, h) = (width as usize, height as usize);
    let src = picture.top_down_rgba();
    if rw == w && rh == h {
        return (src, false);
    }
    let mut out = vec![0u8; w * h * 4];
    if rw == 0 || rh == 0 || w == 0 || h == 0 {
        return (out, true);
    }
    let ox = (picture.offset[0] as usize).min(w);
    let oy = (picture.offset[1] as usize).min(h);
    let pixel = |x: usize, y: usize| -> [u8; 4] {
        let at = (y * rw + x) * 4;
        [src[at], src[at + 1], src[at + 2], src[at + 3]]
    };
    for y in 0..h {
        if y < oy || y >= oy + rh {
            let sy = if y < oy { 0 } else { rh - 1 };
            let fill = pixel(0, sy);
            let row = &mut out[y * w * 4..(y + 1) * w * 4];
            for x in 0..w {
                row[x * 4..x * 4 + 4].copy_from_slice(&fill);
            }
            continue;
        }
        let sy = y - oy;
        let left = pixel(0, sy);
        let right = pixel(rw - 1, sy);
        let row = &mut out[y * w * 4..(y + 1) * w * 4];
        for x in 0..w.min(ox) {
            row[x * 4..x * 4 + 4].copy_from_slice(&left);
        }
        for x in (ox + rw).min(w)..w {
            row[x * 4..x * 4 + 4].copy_from_slice(&right);
        }
        let copy_w = rw.min(w.saturating_sub(ox));
        if copy_w > 0 {
            let src_start = sy * rw * 4;
            let dst_start = (y * w + ox) * 4;
            out[dst_start..dst_start + copy_w * 4]
                .copy_from_slice(&src[src_start..src_start + copy_w * 4]);
        }
    }
    (out, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_parse_nome_e_serde() {
        for (text, side) in [
            ("top", Board3dSide::Top),
            ("bottom", Board3dSide::Bottom),
            ("left", Board3dSide::Left),
            ("right", Board3dSide::Right),
            ("front", Board3dSide::Front),
            ("back", Board3dSide::Back),
        ] {
            assert_eq!(Board3dSide::parse(text).unwrap(), side);
            assert_eq!(side.name(), text);
            let json = serde_json::to_string(&side).unwrap();
            assert_eq!(json, format!("\"{text}\""));
            let back: Board3dSide = serde_json::from_str(&json).unwrap();
            assert_eq!(back, side);
        }
        assert!(Board3dSide::parse("diagonal").is_err());
        assert_eq!(Board3dSide::parse(" BOTTOM ").unwrap(), Board3dSide::Bottom);

        for (text, quality) in [
            ("basic", Board3dQuality::Basic),
            ("high", Board3dQuality::High),
        ] {
            assert_eq!(Board3dQuality::parse(text).unwrap(), quality);
            assert_eq!(quality.name(), text);
            assert_eq!(
                serde_json::to_string(&quality).unwrap(),
                format!("\"{text}\"")
            );
        }
        assert!(Board3dQuality::parse("ultra").is_err());

        for (text, bg) in [
            ("default", Board3dBackground::Default),
            ("transparent", Board3dBackground::Transparent),
            ("opaque", Board3dBackground::Opaque),
        ] {
            assert_eq!(Board3dBackground::parse(text).unwrap(), bg);
            assert_eq!(bg.name(), text);
            assert_eq!(serde_json::to_string(&bg).unwrap(), format!("\"{text}\""));
        }
        assert!(Board3dBackground::parse("preto").is_err());
    }

    #[test]
    fn opcoes_padrao_e_validacao() {
        let opts = Board3dOptions::default();
        assert!(opts.validate().is_ok());
        assert_eq!((opts.width, opts.height), (1200, 900));
        assert_eq!(opts.side, Board3dSide::Top);
        assert_eq!(opts.quality, Board3dQuality::Basic);
        assert_eq!(opts.background, Board3dBackground::Default);
        assert!(opts.validate().is_ok());

        let bad = [
            Board3dOptions {
                width: 8,
                ..opts.clone()
            },
            Board3dOptions {
                height: 8,
                ..opts.clone()
            },
            Board3dOptions {
                width: 9000,
                ..opts.clone()
            },
            Board3dOptions {
                height: 9000,
                ..opts.clone()
            },
            Board3dOptions {
                zoom: 0.0,
                ..opts.clone()
            },
            Board3dOptions {
                zoom: -1.0,
                ..opts.clone()
            },
            Board3dOptions {
                zoom: f64::NAN,
                ..opts.clone()
            },
            Board3dOptions {
                zoom: f64::INFINITY,
                ..opts.clone()
            },
            Board3dOptions {
                rotate_deg: [0.0, f64::NAN, 0.0],
                ..opts.clone()
            },
            Board3dOptions {
                rotate_deg: [0.0, 0.0, f64::INFINITY],
                ..opts.clone()
            },
        ];
        for candidate in bad {
            assert!(
                candidate.validate().is_err(),
                "deveria falhar: {candidate:?}"
            );
        }
        assert!(expect_invalid(&opts, 8, 100).is_err());
        assert!(expect_invalid(&opts, 20, 20).is_err());
        assert!(expect_invalid(&opts, 37, 37).is_ok());
    }

    fn expect_invalid(opts: &Board3dOptions, width: u32, height: u32) -> Result<(), Board3dError> {
        let candidate = opts.clone().with_size(width, height);
        candidate.validate()?;
        ensure_renderable_size(&candidate)
    }

    #[test]
    fn meta_serializa_com_campos_esperados() {
        let meta = Board3dMeta {
            source: "placa.kicad_pcb".into(),
            width: 240,
            height: 180,
            side: Board3dSide::Top,
            quality: Board3dQuality::Basic,
            background: Board3dBackground::Default,
            perspective: false,
            floor: false,
            rotate_deg: [0.0, 0.0, 0.0],
            zoom: 1.0,
            use_board_stackup_colors: true,
            backend: BACKEND.into(),
            triangles: 12,
            synthesized_parts: 2,
            elapsed_ms: 1.0,
            load_ms: 0.5,
            render_ms: 0.5,
            png_bytes: 100,
            png_sha256: "abc".into(),
            notes: vec![],
            warnings: vec![],
        };
        let value = serde_json::to_value(&meta).unwrap();
        assert_eq!(value["side"], "top");
        assert_eq!(value["quality"], "basic");
        assert_eq!(value["background"], "default");
        assert_eq!(value["backend"], BACKEND);
        assert_eq!(value["width"], 240);
        let back: Board3dMeta = serde_json::from_value(value).unwrap();
        assert_eq!(back, meta);
    }

    #[test]
    fn pad_to_window_compõe_dimensões_e_fundo() {
        // Buffer 2x2 (rgba guardado de baixo para cima): linha de baixo B, topo T.
        let picture = TracedPicture {
            size: [2, 2],
            offset: [1, 1],
            rgba: vec![
                1, 2, 3, 255, 4, 5, 6, 255, // linha de baixo
                7, 8, 9, 255, 10, 11, 12, 255, // linha de cima
            ],
        };
        let (rgba, padded) = pad_to_window(&picture, 4, 4);
        assert!(padded);
        assert_eq!(rgba.len(), 4 * 4 * 4);
        let px = |x: usize, y: usize| -> [u8; 4] {
            let at = (y * 4 + x) * 4;
            [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
        };
        // Canto superior esquerdo = fundo da linha de topo (7,8,9).
        assert_eq!(px(0, 0), [7, 8, 9, 255]);
        assert_eq!(px(1, 1), [7, 8, 9, 255]);
        assert_eq!(px(2, 1), [10, 11, 12, 255]);
        assert_eq!(px(1, 2), [1, 2, 3, 255]);
        assert_eq!(px(2, 2), [4, 5, 6, 255]);
        // Canto inferior direito = fundo da linha de baixo (1,2,3).
        assert_eq!(px(3, 3), [1, 2, 3, 255]);
    }
}
