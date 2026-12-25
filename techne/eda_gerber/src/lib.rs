//! `techne_eda_gerber` — inspeção e render PNG de arquivos Gerber X2 e
//! Excellon usando o leitor e a cena retida do Kelvin (`kelvin-engine` +
//! `kelvin-render`).
//!
//! A entrada pode ser um arquivo Gerber/Excellon solto, uma pasta de
//! fabricação (como a gerada por `techne_eda_fab`) ou um ZIP determinístico
//! contendo essa pasta. Em pastas e ZIPs apenas os arquivos Gerber/Excellon
//! são considerados; manifesto, BOM, CPL, CSV, SVG, PDF, `.gbrjob` e afins são
//! ignorados.
//!
//! O render combina todas as imagens (Gerber e Excellon) numa única cena
//! `kelvin_render::gerber::build`, com uma cor por camada inferida por
//! `%TF.FileFunction`/nome, e desenha com `kelvin_render::Headless` (wgpu).
//! Requer dispositivo wgpu; não há fallback CPU neste crate.
//!
//! Limitações conhecidas:
//! - `Look` do renderizador Kelvin tem opacidade única para todas as imagens;
//!   a ordem de empilhamento é fixa (cobre → máscara → pasta → seda → borda →
//!   furos), sem controle interativo por camada.
//! - Excellon é renderizado como uma imagem de furos/flashes na mesma cena,
//!   sem simulação de usinagem ou distinção visual PTH/NPTH.
//! - O ZIP é lido inteiramente em memória e não há conferência
//!   Gerber×placa/netlist aqui (apenas parse, bounds e render).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use kelvin_engine::geom::V2;
use kelvin_engine::gerber::{
    is_excellon, is_rs274, read_excellon, read_gerber, Bounds, ExcellonDefaults, FileFunction,
    GerberImage, IU_PER_MM,
};
use kelvin_render::gerber::{build, view_scale, DisplayOptions, Look};
use kelvin_render::{Camera, Headless, Rgb};
use serde::{Deserialize, Serialize};

/// Schema do relatório de inspeção.
pub const GERBER_SCHEMA: &str = "techne.eda.gerber/1";
/// Identificador do backend de render.
pub const GERBER_BACKEND: &str = "kelvin-wgpu/gerber";
/// Menor lado aceito no render.
pub const MIN_SIDE: u32 = 16;
/// Maior lado aceito no render.
pub const MAX_SIDE: u32 = 8192;

/// Formato reconhecido de uma imagem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GerberFormat {
    Gerber,
    Excellon,
    /// Reservado para relatórios externos; a inspeção só emite Gerber/Excellon.
    Unknown,
}

/// Alias pedido pela API de visualização.
pub type GerberKind = GerberFormat;

impl GerberFormat {
    pub fn name(self) -> &'static str {
        match self {
            GerberFormat::Gerber => "gerber",
            GerberFormat::Excellon => "excellon",
            GerberFormat::Unknown => "unknown",
        }
    }
}

impl std::fmt::Display for GerberFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Erros do inspetor/renderizador de Gerber.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GerberError {
    Io(String),
    Parse(String),
    Zip(String),
    InvalidArgument(String),
    Gpu(String),
    Empty(String),
}

impl std::fmt::Display for GerberError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GerberError::Io(message) => write!(f, "erro de E/S: {message}"),
            GerberError::Parse(message) => {
                write!(f, "erro ao interpretar Gerber/Excellon: {message}")
            }
            GerberError::Zip(message) => write!(f, "erro de ZIP: {message}"),
            GerberError::InvalidArgument(message) => write!(f, "argumento inválido: {message}"),
            GerberError::Gpu(message) => write!(f, "sem dispositivo de render (wgpu): {message}"),
            GerberError::Empty(message) => write!(f, "nenhuma imagem Gerber/Excellon: {message}"),
        }
    }
}

impl std::error::Error for GerberError {}

/// Tema de cores do render. O tema escuro usa fundo quase preto e a paleta
/// clara do GerbView do Kelvin; o tema claro usa papel claro e cores escuras.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum GerberTheme {
    #[default]
    Dark,
    Light,
}

impl GerberTheme {
    pub fn parse(text: &str) -> Result<Self, GerberError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "dark" | "escuro" | "preto" => Ok(GerberTheme::Dark),
            "light" | "claro" => Ok(GerberTheme::Light),
            other => Err(GerberError::InvalidArgument(format!(
                "tema desconhecido {other:?} (use dark ou light)"
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            GerberTheme::Dark => "dark",
            GerberTheme::Light => "light",
        }
    }

    pub fn background(self) -> [u8; 3] {
        match self {
            GerberTheme::Dark => [10, 12, 16],
            GerberTheme::Light => [245, 244, 239],
        }
    }
}

/// Opções de inspeção/render de um pacote Gerber/Excellon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GerberRenderOptions {
    /// Largura do PNG em pixels (16..=8192).
    pub width: u32,
    /// Altura do PNG em pixels (16..=8192).
    pub height: u32,
    /// Tema claro/escuro; define o fundo e a paleta quando `background` é `None`.
    pub theme: GerberTheme,
    /// Fundo RGB explícito (sobrepõe o fundo do tema).
    pub background: Option<[u8; 3]>,
    /// Mostra rótulos D-code do Kelvin nas aberturas grandes.
    pub show_dcodes: bool,
    /// Margem em fração do menor lado (0.0..0.45).
    pub margin: f64,
    /// Opacidade uniforme das camadas (0.0..=1.0).
    pub opacity: f32,
    /// Preenche flashes/linhas/polígonos; `false` desenha só contornos.
    pub filled: bool,
}

impl Default for GerberRenderOptions {
    fn default() -> Self {
        GerberRenderOptions {
            width: 1400,
            height: 1000,
            theme: GerberTheme::Dark,
            background: None,
            show_dcodes: false,
            margin: 0.06,
            opacity: 1.0,
            filled: true,
        }
    }
}

impl GerberRenderOptions {
    pub fn validate(&self) -> Result<(), GerberError> {
        if !(MIN_SIDE..=MAX_SIDE).contains(&self.width)
            || !(MIN_SIDE..=MAX_SIDE).contains(&self.height)
        {
            return Err(GerberError::InvalidArgument(format!(
                "dimensões {}x{} fora do intervalo {MIN_SIDE}..={MAX_SIDE}",
                self.width, self.height
            )));
        }
        if !self.margin.is_finite() || !(0.0..0.45).contains(&self.margin) {
            return Err(GerberError::InvalidArgument(format!(
                "margem {} inválida (use 0.0 a 0.45)",
                self.margin
            )));
        }
        if !self.opacity.is_finite() || !(0.0..=1.0).contains(&self.opacity) {
            return Err(GerberError::InvalidArgument(format!(
                "opacidade {} inválida (use 0.0 a 1.0)",
                self.opacity
            )));
        }
        Ok(())
    }

    /// Fundo efetivo em RGB (override ou padrão do tema).
    pub fn effective_background(&self) -> [u8; 3] {
        self.background.unwrap_or_else(|| self.theme.background())
    }
}

/// Informações de uma imagem Gerber ou Excellon inspecionada.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GerberImageInfo {
    /// Nome relativo (pasta/ZIP) ou nome do arquivo (entrada avulsa).
    pub name: String,
    /// Caminho no disco, quando a origem foi um arquivo/pasta; `None` em ZIP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub kind: GerberFormat,
    /// Rótulos de camada inferidos (`F.Cu`, `Edge.Cuts`, `Drill`, ...).
    /// Vazio quando nada foi reconhecido pelo nome/X2.
    pub layers: Vec<String>,
    /// `%TF.FileFunction` quando o arquivo é Gerber X2 (ex.: `Copper,L1,Top`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_function: Option<String>,
    pub is_x2: bool,
    pub metric: bool,
    /// Número de objetos `DrawItem` parseados pelo Kelvin.
    pub items: usize,
    /// Número de entradas na tabela pública de aperturas do Kelvin.
    pub apertures: usize,
    /// Furos reportados por `GerberImage::holes()` para Excellon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holes: Option<usize>,
    pub bounds_min_mm: [f64; 2],
    pub bounds_max_mm: [f64; 2],
    pub size_mm: [f64; 2],
    pub warnings: Vec<String>,
}

/// Relatório de inspeção de uma ou mais imagens Gerber/Excellon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GerberInspectReport {
    pub schema: String,
    pub source: String,
    pub images: Vec<GerberImageInfo>,
    pub bounds_min_mm: [f64; 2],
    pub bounds_max_mm: [f64; 2],
    pub size_mm: [f64; 2],
    pub notes: Vec<String>,
}

/// Metadados do PNG renderizado.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GerberMeta {
    pub source: String,
    pub width: u32,
    pub height: u32,
    pub theme: String,
    pub background: [u8; 3],
    pub show_dcodes: bool,
    /// Nomes relativos das imagens incluídas na cena.
    pub files: Vec<String>,
    pub image_count: usize,
    /// Rótulo de camada por imagem (mesma ordem de `files`; `other` se incerto).
    pub layers: Vec<String>,
    pub bounds_min_mm: [f64; 2],
    pub bounds_max_mm: [f64; 2],
    pub size_mm: [f64; 2],
    pub output_px_per_mm: f64,
    pub primitives: usize,
    pub backend: String,
    pub load_ms: f64,
    pub build_ms: f64,
    pub draw_ms: f64,
    pub png_bytes: usize,
    pub png_sha256: String,
    pub notes: Vec<String>,
}

/// Resultado do render: bytes PNG e metadados.
#[derive(Clone, Debug)]
pub struct GerberRenderOutput {
    pub png: Vec<u8>,
    pub meta: GerberMeta,
}

impl GerberRenderOutput {
    /// Grava o PNG em `path`, criando os diretórios anteriores se necessário.
    pub fn save(&self, path: &Path) -> Result<(), GerberError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|error| GerberError::Io(format!("{}: {error}", parent.display())))?;
            }
        }
        fs::write(path, &self.png)
            .map_err(|error| GerberError::Io(format!("{}: {error}", path.display())))
    }
}

#[derive(Clone)]
struct RawEntry {
    name: String,
    path: Option<String>,
    bytes: Vec<u8>,
}

impl RawEntry {
    fn display(&self) -> String {
        match &self.path {
            Some(path) if !path.is_empty() => path.clone(),
            _ => self.name.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LayerRole {
    TopCopper,
    BottomCopper,
    InnerCopper(usize),
    TopMask,
    BottomMask,
    TopPaste,
    BottomPaste,
    TopSilk,
    BottomSilk,
    Edge,
    Drill,
    Other,
}

#[derive(Clone, Debug)]
struct ClassifiedLayer {
    role: LayerRole,
    label: Option<String>,
}

struct LoadedImage {
    name: String,
    kind: GerberFormat,
    image: GerberImage,
    class: ClassifiedLayer,
}

// ---------------------------------------------------------------------------
// API pública
// ---------------------------------------------------------------------------

/// Inspeciona arquivos Gerber/Excellon explícitos (sem expandir pastas/ZIP).
pub fn inspect_gerber_files(inputs: &[PathBuf]) -> Result<GerberInspectReport, GerberError> {
    if inputs.is_empty() {
        return Err(GerberError::Empty(
            "nenhum arquivo Gerber/Excellon informado".into(),
        ));
    }
    let mut entries = Vec::with_capacity(inputs.len());
    for input in inputs {
        let metadata = fs::metadata(input)
            .map_err(|error| GerberError::Io(format!("{}: {error}", input.display())))?;
        if !metadata.is_file() {
            return Err(GerberError::InvalidArgument(format!(
                "{}: esperado arquivo Gerber/Excellon (use inspect_gerber_input para pasta ou ZIP)",
                input.display()
            )));
        }
        let bytes = fs::read(input)
            .map_err(|error| GerberError::Io(format!("{}: {error}", input.display())))?;
        let name = file_name_of(input);
        entries.push(RawEntry {
            name,
            path: Some(input.to_string_lossy().into_owned()),
            bytes,
        });
    }
    inspect_entries(entries, source_label(inputs), Vec::new())
}

/// Inspeciona uma entrada única: arquivo Gerber/Excellon, pasta de fabricação
/// ou ZIP.
pub fn inspect_gerber_input(path: &Path) -> Result<GerberInspectReport, GerberError> {
    inspect_gerber_inputs(&[path.to_path_buf()])
}

/// Inspeciona várias entradas (arquivos, pastas ou ZIPs), preservando a ordem
/// determinística dentro de cada entrada.
pub fn inspect_gerber_inputs(inputs: &[PathBuf]) -> Result<GerberInspectReport, GerberError> {
    if inputs.is_empty() {
        return Err(GerberError::Empty("nenhuma entrada informada".into()));
    }
    let mut notes = Vec::new();
    let entries = collect_inputs(inputs, &mut notes)?;
    inspect_entries(entries, source_label(inputs), notes)
}

/// Renderiza arquivos Gerber/Excellon explícitos para PNG.
pub fn render_gerber_files(
    inputs: &[PathBuf],
    opts: &GerberRenderOptions,
) -> Result<GerberRenderOutput, GerberError> {
    opts.validate()?;
    if inputs.is_empty() {
        return Err(GerberError::Empty(
            "nenhum arquivo Gerber/Excellon informado".into(),
        ));
    }
    let started = Instant::now();
    let mut entries = Vec::with_capacity(inputs.len());
    for input in inputs {
        let metadata = fs::metadata(input)
            .map_err(|error| GerberError::Io(format!("{}: {error}", input.display())))?;
        if !metadata.is_file() {
            return Err(GerberError::InvalidArgument(format!(
                "{}: esperado arquivo Gerber/Excellon (use render_gerber_input para pasta ou ZIP)",
                input.display()
            )));
        }
        let bytes = fs::read(input)
            .map_err(|error| GerberError::Io(format!("{}: {error}", input.display())))?;
        entries.push(RawEntry {
            name: file_name_of(input),
            path: Some(input.to_string_lossy().into_owned()),
            bytes,
        });
    }
    render_collected(entries, source_label(inputs), opts, Vec::new(), started)
}

/// Renderiza uma entrada única (arquivo, pasta de fabricação ou ZIP) para PNG.
pub fn render_gerber_input(
    path: &Path,
    opts: &GerberRenderOptions,
) -> Result<GerberRenderOutput, GerberError> {
    render_gerber_inputs(&[path.to_path_buf()], opts)
}

/// Renderiza várias entradas (arquivos, pastas ou ZIPs) numa única cena PNG.
pub fn render_gerber_inputs(
    inputs: &[PathBuf],
    opts: &GerberRenderOptions,
) -> Result<GerberRenderOutput, GerberError> {
    opts.validate()?;
    if inputs.is_empty() {
        return Err(GerberError::Empty("nenhuma entrada informada".into()));
    }
    let started = Instant::now();
    let mut notes = Vec::new();
    let entries = collect_inputs(inputs, &mut notes)?;
    render_collected(entries, source_label(inputs), opts, notes, started)
}

// ---------------------------------------------------------------------------
// Coleta de entradas
// ---------------------------------------------------------------------------

fn source_label(inputs: &[PathBuf]) -> String {
    inputs
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn push_note(notes: &mut Vec<String>, note: String) {
    if !note.is_empty() && !notes.contains(&note) {
        notes.push(note);
    }
}

fn collect_inputs(
    inputs: &[PathBuf],
    notes: &mut Vec<String>,
) -> Result<Vec<RawEntry>, GerberError> {
    let mut entries = Vec::new();
    for input in inputs {
        let mut part = collect_input(input, notes)?;
        entries.append(&mut part);
    }
    if entries.is_empty() {
        return Err(GerberError::Empty(format!(
            "{}: nenhum arquivo Gerber/Excellon encontrado",
            source_label(inputs)
        )));
    }
    Ok(entries)
}

fn collect_input(input: &Path, notes: &mut Vec<String>) -> Result<Vec<RawEntry>, GerberError> {
    let metadata = fs::metadata(input)
        .map_err(|error| GerberError::Io(format!("{}: {error}", input.display())))?;
    if metadata.is_dir() {
        let entries = collect_directory(input)?;
        if entries.is_empty() {
            return Err(GerberError::Empty(format!(
                "{}: nenhum arquivo Gerber/Excellon no diretório",
                input.display()
            )));
        }
        push_note(
            notes,
            "diretório: apenas arquivos Gerber/Excellon considerados; ZIP/CSV/SVG/PDF/JSON/manifesto e kicad_* ignorados".into(),
        );
        return Ok(entries);
    }
    let bytes = fs::read(input)
        .map_err(|error| GerberError::Io(format!("{}: {error}", input.display())))?;
    let ext = extension_lower(&input.to_string_lossy());
    if ext == "zip" {
        let zipped = techne_core::board::zip::read(&bytes).map_err(|error| {
            GerberError::Zip(format!("{}: ZIP inválido: {error}", input.display()))
        })?;
        let mut entries = Vec::new();
        for (entry_name, data) in zipped {
            if entry_name.ends_with('/') {
                continue;
            }
            let name = entry_name.replace('\\', "/");
            if !should_include_in_container(&name, &data) {
                continue;
            }
            entries.push(RawEntry {
                name,
                path: None,
                bytes: data,
            });
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        if entries.is_empty() {
            return Err(GerberError::Empty(format!(
                "{}: nenhuma entrada Gerber/Excellon no ZIP",
                input.display()
            )));
        }
        push_note(
            notes,
            "ZIP: apenas entradas Gerber/Excellon consideradas; manifesto/BOM/CPL/CSV/SVG/PDF ignorados".into(),
        );
        return Ok(entries);
    }
    Ok(vec![RawEntry {
        name: file_name_of(input),
        path: Some(input.to_string_lossy().into_owned()),
        bytes,
    }])
}

fn collect_directory(dir: &Path) -> Result<Vec<RawEntry>, GerberError> {
    let mut paths = Vec::new();
    walk_dir(dir, &mut paths)?;
    let mut entries = Vec::new();
    for path in paths {
        let relative = path.strip_prefix(dir).unwrap_or(&path);
        let name = relative_name(relative);
        if is_ignored_name(&name) {
            continue;
        }
        let bytes = fs::read(&path)
            .map_err(|error| GerberError::Io(format!("{}: {error}", path.display())))?;
        if !should_include_in_container(&name, &bytes) {
            continue;
        }
        entries.push(RawEntry {
            name,
            path: Some(path.to_string_lossy().into_owned()),
            bytes,
        });
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

fn walk_dir(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), GerberError> {
    let read = fs::read_dir(dir)
        .map_err(|error| GerberError::Io(format!("{}: {error}", dir.display())))?;
    let mut children = Vec::new();
    for entry in read {
        let entry =
            entry.map_err(|error| GerberError::Io(format!("{}: {error}", dir.display())))?;
        children.push(entry);
    }
    children.sort_by_key(|entry| entry.file_name());
    for child in children {
        let name = child.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let path = child.path();
        let file_type = child
            .file_type()
            .map_err(|error| GerberError::Io(format!("{}: {error}", path.display())))?;
        if file_type.is_dir() {
            walk_dir(&path, out)?;
        } else if file_type.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn relative_name(relative: &Path) -> String {
    relative
        .components()
        .filter_map(|component| match component {
            std::path::Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn file_name_part(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

fn extension_lower(name: &str) -> String {
    let file = file_name_part(name);
    match file.rsplit_once('.') {
        Some((_, ext)) if !ext.is_empty() => ext.to_ascii_lowercase(),
        _ => String::new(),
    }
}

fn stem_lower(name: &str) -> String {
    let file = file_name_part(name);
    match file.rsplit_once('.') {
        Some((stem, _)) => stem.to_ascii_lowercase(),
        None => file.to_ascii_lowercase(),
    }
}

fn is_drill_extension(ext: &str) -> bool {
    matches!(ext, "drl" | "xln" | "exc" | "ncd" | "tap")
}

fn is_gerber_extension(ext: &str) -> bool {
    if matches!(
        ext,
        "gbr"
            | "ger"
            | "gtl"
            | "gbl"
            | "gts"
            | "gbs"
            | "gtp"
            | "gbp"
            | "gto"
            | "gbo"
            | "gm1"
            | "gm2"
            | "gm3"
            | "gko"
            | "pho"
            | "art"
            | "cmp"
            | "sol"
            | "stc"
            | "sts"
            | "plc"
            | "pls"
            | "crc"
            | "crs"
            | "ply"
            | "gbx"
            | "gdo"
            | "gpt"
            | "gpb"
            | "gdd"
            | "gds"
    ) {
        return true;
    }
    ext.len() >= 2 && ext.starts_with('g') && ext[1..].bytes().all(|byte| byte.is_ascii_digit())
}

fn is_ignored_name(name: &str) -> bool {
    let file = file_name_part(name);
    if file.is_empty() || file.starts_with('.') {
        return true;
    }
    let ext = extension_lower(name);
    matches!(
        ext.as_str(),
        "zip"
            | "csv"
            | "svg"
            | "pdf"
            | "json"
            | "gbrjob"
            | "kicad_pcb"
            | "kicad_sch"
            | "kicad_pro"
            | "kicad_prl"
            | "kicad_dru"
            | "kicad_wks"
            | "kicad_mod"
            | "kicad_sym"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "bmp"
            | "webp"
            | "md"
            | "html"
            | "htm"
            | "xml"
            | "log"
            | "lock"
    )
}

fn should_include_in_container(name: &str, bytes: &[u8]) -> bool {
    if is_ignored_name(name) {
        return false;
    }
    let ext = extension_lower(name);
    if is_gerber_extension(&ext) || is_drill_extension(&ext) {
        return true;
    }
    detect_format(name, bytes).is_some()
}

// ---------------------------------------------------------------------------
// Detecção e parse
// ---------------------------------------------------------------------------

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack.len() >= needle.len()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn recognized_gerber(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    if is_rs274(bytes) {
        return true;
    }
    // Cabeçalho RS-274X mínimo (mesmo sem geometria), usado por arquivos
    // gerados por CAMs que só têm atributos X2.
    contains_bytes(bytes, b"%FS")
        && contains_bytes(bytes, b"%MO")
        && bytes.contains(&b'*')
        && (contains_bytes(bytes, b"M02*") || contains_bytes(bytes, b"M00*"))
}

fn has_tool_digit(bytes: &[u8]) -> bool {
    bytes.split(|&byte| byte == b'\n').any(|raw| {
        let line = raw.trim_ascii();
        let line = line
            .split(|&byte| byte == b';')
            .next()
            .unwrap_or(line)
            .trim_ascii();
        line.iter()
            .position(|&byte| byte == b'T')
            .is_some_and(|index| line.get(index + 1).is_some_and(u8::is_ascii_digit))
    })
}

fn recognized_excellon(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    if is_excellon(bytes) {
        return true;
    }
    contains_bytes(bytes, b"M48")
        && has_tool_digit(bytes)
        && (contains_bytes(bytes, b"M30") || bytes.contains(&b'X') || bytes.contains(&b'Y'))
}

fn detect_format(name: &str, bytes: &[u8]) -> Option<GerberFormat> {
    let ext = extension_lower(name);
    if is_drill_extension(&ext) {
        return recognized_excellon(bytes).then_some(GerberFormat::Excellon);
    }
    if recognized_excellon(bytes) {
        return Some(GerberFormat::Excellon);
    }
    if is_rs274(bytes) || recognized_gerber(bytes) {
        return Some(GerberFormat::Gerber);
    }
    None
}

fn parse_source(entry: &RawEntry) -> Result<(GerberFormat, GerberImage), GerberError> {
    let label = entry.display();
    let Some(format) = detect_format(&entry.name, &entry.bytes) else {
        let reason = if entry.bytes.is_empty() {
            "arquivo vazio"
        } else {
            "arquivo não reconhecido como Gerber X2/Excellon"
        };
        return Err(GerberError::Parse(format!("{label}: {reason}")));
    };
    let parsed = match format {
        GerberFormat::Gerber => read_gerber(&entry.bytes),
        GerberFormat::Excellon => read_excellon(&entry.bytes, ExcellonDefaults::default()),
        GerberFormat::Unknown => {
            return Err(GerberError::Parse(format!("{label}: formato desconhecido")))
        }
    };
    match parsed {
        Ok(image) => Ok((format, image)),
        Err(error) => Err(GerberError::Parse(format!("{label}: {error}"))),
    }
}

// ---------------------------------------------------------------------------
// Inspeção
// ---------------------------------------------------------------------------

fn bounds_to_mm(bounds: &Bounds) -> Option<([f64; 2], [f64; 2], [f64; 2])> {
    if bounds.is_empty() {
        return None;
    }
    let min = [bounds.min_x / IU_PER_MM, bounds.min_y / IU_PER_MM];
    let max = [bounds.max_x / IU_PER_MM, bounds.max_y / IU_PER_MM];
    Some((min, max, [max[0] - min[0], max[1] - min[1]]))
}

fn inspect_entries(
    entries: Vec<RawEntry>,
    source: String,
    mut notes: Vec<String>,
) -> Result<GerberInspectReport, GerberError> {
    if entries.is_empty() {
        return Err(GerberError::Empty(format!(
            "{source}: nenhum arquivo Gerber/Excellon"
        )));
    }
    let mut images = Vec::with_capacity(entries.len());
    let mut union = Bounds::empty();
    for entry in &entries {
        let (kind, image) = parse_source(entry)?;
        let scene = image.scene();
        let bounds = scene.bounds();
        let (min, max, size) = bounds_to_mm(&bounds).unwrap_or(([0.0; 2], [0.0; 2], [0.0; 2]));
        let mut warnings: Vec<String> = image
            .messages
            .iter()
            .map(|message| message.trim().to_string())
            .filter(|message| !message.is_empty())
            .collect();
        if bounds.is_empty() {
            warnings.push("nenhum item de desenho reconhecido".into());
        } else {
            union.include(&bounds);
        }
        let class = classify_layer(&entry.name, kind, &image);
        let file_function = image.file_function.as_ref().map(FileFunction::identity);
        let holes = (kind == GerberFormat::Excellon).then(|| image.holes().len());
        images.push(GerberImageInfo {
            name: entry.name.clone(),
            path: entry.path.clone(),
            kind,
            layers: class.label.into_iter().collect(),
            file_function,
            is_x2: image.is_x2,
            metric: image.metric,
            items: image.items.len(),
            apertures: image.apertures.len(),
            holes,
            bounds_min_mm: min,
            bounds_max_mm: max,
            size_mm: size,
            warnings,
        });
    }
    let (bounds_min_mm, bounds_max_mm, size_mm) =
        bounds_to_mm(&union).unwrap_or(([0.0; 2], [0.0; 2], [0.0; 2]));
    let gerbers = images
        .iter()
        .filter(|image| image.kind == GerberFormat::Gerber)
        .count();
    let drills = images
        .iter()
        .filter(|image| image.kind == GerberFormat::Excellon)
        .count();
    push_note(
        &mut notes,
        format!(
            "{} imagem(ns): {} Gerber, {} Excellon",
            images.len(),
            gerbers,
            drills
        ),
    );
    Ok(GerberInspectReport {
        schema: GERBER_SCHEMA.to_string(),
        source,
        images,
        bounds_min_mm,
        bounds_max_mm,
        size_mm,
        notes,
    })
}

// ---------------------------------------------------------------------------
// Render
// ---------------------------------------------------------------------------

fn render_collected(
    entries: Vec<RawEntry>,
    source: String,
    opts: &GerberRenderOptions,
    mut notes: Vec<String>,
    load_started: Instant,
) -> Result<GerberRenderOutput, GerberError> {
    if entries.is_empty() {
        return Err(GerberError::Empty(format!(
            "{source}: nenhum arquivo Gerber/Excellon"
        )));
    }
    let mut loaded = Vec::with_capacity(entries.len());
    for entry in &entries {
        let (kind, image) = parse_source(entry)?;
        let class = classify_layer(&entry.name, kind, &image);
        for message in &image.messages {
            let message = message.trim();
            if !message.is_empty() {
                push_note(&mut notes, format!("aviso {}: {message}", entry.display()));
            }
        }
        loaded.push(LoadedImage {
            name: entry.name.clone(),
            kind,
            image,
            class,
        });
    }
    let load_ms = load_started.elapsed().as_secs_f64() * 1000.0;
    if loaded.is_empty() {
        return Err(GerberError::Empty(format!(
            "{source}: nenhum arquivo Gerber/Excellon"
        )));
    }

    let background = opts.effective_background();
    let background_f32 = rgb_f32(background);
    let has_excellon = loaded
        .iter()
        .any(|item| item.kind == GerberFormat::Excellon);
    if loaded.len() > 1 {
        push_note(
            &mut notes,
            format!(
                "imagens combinadas numa única cena (kelvin_render::gerber::build) com cores por camada e opacidade uniforme {:.2}",
                opts.opacity
            ),
        );
    }
    if has_excellon {
        push_note(
            &mut notes,
            "Excellon renderizado como imagem de furos/flashes na mesma cena (sem simulação de usinagem)".into(),
        );
    }
    if opts.show_dcodes {
        push_note(
            &mut notes,
            "rótulos D-code seguem o LOD do Kelvin (aberturas pequenas podem ficar sem rótulo)"
                .into(),
        );
    }

    let display = DisplayOptions {
        flashed_items_fill: opts.filled,
        lines_fill: opts.filled,
        polygons_fill: opts.filled,
    };
    let build_started = Instant::now();
    let images: Vec<&GerberImage> = loaded.iter().map(|item| &item.image).collect();
    let (mut scene, mut drawn) = build(&images, background_f32, &display);

    let colors: Vec<Rgb> = loaded
        .iter()
        .enumerate()
        .map(|(index, item)| layer_color(opts.theme, item.class.role, index))
        .collect();
    let mut order: Vec<usize> = (0..loaded.len()).collect();
    order.sort_by_key(|&index| (role_priority(loaded[index].class.role), index));
    let visible = vec![true; loaded.len()];
    let diff = vec![false; loaded.len()];
    let dcode_color = match opts.theme {
        GerberTheme::Dark => [0.88, 0.90, 0.94],
        GerberTheme::Light => [0.12, 0.14, 0.18],
    };
    let look = Look {
        colors: &colors,
        opacity: opts.opacity,
        visible: &visible,
        diff: &diff,
        order: &order,
        ghost: None,
        dcodes: opts.show_dcodes.then_some(dcode_color),
        page: &[],
    };
    drawn.show(&mut scene, &look);

    let (min_v, max_v) = drawn.bounds(0..loaded.len()).ok_or_else(|| {
        GerberError::Empty(format!(
            "{source}: nenhuma geometria desenhável nas imagens"
        ))
    })?;
    let margin_px = opts.margin * f64::from(opts.width.min(opts.height));
    let camera = Camera::fit(min_v, max_v, (opts.width, opts.height), margin_px);
    if opts.show_dcodes {
        let scale = view_scale(camera.pixels_per_nm);
        drawn.show_dcodes(&mut scene, Some(scale), false);
    }
    let primitives = scene.primitive_count();
    let build_ms = build_started.elapsed().as_secs_f64() * 1000.0;

    let draw_started = Instant::now();
    let mut gpu = Headless::new()
        .map_err(|error| GerberError::Gpu(format!("Headless wgpu indisponível: {error}")))?;
    let png = gpu.png(&mut scene, &camera, (opts.width, opts.height));
    let draw_ms = draw_started.elapsed().as_secs_f64() * 1000.0;
    if png.is_empty() || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(GerberError::Gpu(
            "renderizador devolveu PNG vazio ou inválido".into(),
        ));
    }

    let (bounds_min_mm, bounds_max_mm, size_mm) = v2_bounds_mm(min_v, max_v);
    let files: Vec<String> = loaded.iter().map(|item| item.name.clone()).collect();
    let layers: Vec<String> = loaded
        .iter()
        .map(|item| item.class.label.clone().unwrap_or_else(|| "other".into()))
        .collect();
    let meta = GerberMeta {
        source,
        width: opts.width,
        height: opts.height,
        theme: opts.theme.name().to_string(),
        background,
        show_dcodes: opts.show_dcodes,
        files,
        image_count: loaded.len(),
        layers,
        bounds_min_mm,
        bounds_max_mm,
        size_mm,
        output_px_per_mm: camera.pixels_per_nm * IU_PER_MM,
        primitives,
        backend: GERBER_BACKEND.to_string(),
        load_ms,
        build_ms,
        draw_ms,
        png_bytes: png.len(),
        png_sha256: techne_teda::sha256_hex(&png),
        notes,
    };
    Ok(GerberRenderOutput { png, meta })
}

fn v2_bounds_mm(min: V2, max: V2) -> ([f64; 2], [f64; 2], [f64; 2]) {
    let low = [f64::from(min.x) / IU_PER_MM, f64::from(min.y) / IU_PER_MM];
    let high = [f64::from(max.x) / IU_PER_MM, f64::from(max.y) / IU_PER_MM];
    (low, high, [high[0] - low[0], high[1] - low[1]])
}

// ---------------------------------------------------------------------------
// Camadas, cores e ordem
// ---------------------------------------------------------------------------

fn classify_layer(name: &str, kind: GerberFormat, image: &GerberImage) -> ClassifiedLayer {
    if kind == GerberFormat::Excellon {
        return ClassifiedLayer {
            role: LayerRole::Drill,
            label: Some("Drill".into()),
        };
    }
    if let Some(function) = &image.file_function {
        if let Some(classified) = layer_from_file_function(function) {
            return classified;
        }
        let identity = function.identity();
        if !identity.is_empty() {
            return ClassifiedLayer {
                role: LayerRole::Other,
                label: Some(identity),
            };
        }
    }
    layer_from_name(name).unwrap_or(ClassifiedLayer {
        role: LayerRole::Other,
        label: None,
    })
}

fn parse_layer_number(layer_id: &str) -> Option<usize> {
    let rest = layer_id.trim();
    let digits = rest
        .strip_prefix('L')
        .or_else(|| rest.strip_prefix('l'))
        .unwrap_or(rest);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn layer_from_file_function(function: &FileFunction) -> Option<ClassifiedLayer> {
    let kind = function.file_type().to_ascii_lowercase();
    let side = function.brd_layer_side().to_ascii_lowercase();
    let layer_id = function.layer_id();
    let top = side == "top";
    let bottom = side == "bot" || side == "bottom";
    let simple = |role: LayerRole, label: &str| ClassifiedLayer {
        role,
        label: Some(label.to_string()),
    };
    match kind.as_str() {
        "copper" => {
            if top {
                Some(simple(LayerRole::TopCopper, "F.Cu"))
            } else if bottom {
                Some(simple(LayerRole::BottomCopper, "B.Cu"))
            } else if let Some(number) = parse_layer_number(layer_id) {
                if number >= 2 {
                    let inner = number - 1;
                    Some(ClassifiedLayer {
                        role: LayerRole::InnerCopper(inner),
                        label: Some(format!("In{inner}.Cu")),
                    })
                } else {
                    Some(ClassifiedLayer {
                        role: LayerRole::InnerCopper(1),
                        label: Some("In1.Cu".into()),
                    })
                }
            } else {
                None
            }
        }
        "soldermask" | "solder_mask" => {
            if top {
                Some(simple(LayerRole::TopMask, "F.Mask"))
            } else if bottom {
                Some(simple(LayerRole::BottomMask, "B.Mask"))
            } else {
                None
            }
        }
        "legend" | "silks" | "silkscreen" | "silk" => {
            if top {
                Some(simple(LayerRole::TopSilk, "F.SilkS"))
            } else if bottom {
                Some(simple(LayerRole::BottomSilk, "B.SilkS"))
            } else {
                None
            }
        }
        "paste" | "solderpaste" | "solder_paste" => {
            if top {
                Some(simple(LayerRole::TopPaste, "F.Paste"))
            } else if bottom {
                Some(simple(LayerRole::BottomPaste, "B.Paste"))
            } else {
                None
            }
        }
        "profile" | "outline" | "edgecuts" | "edge_cuts" => {
            Some(simple(LayerRole::Edge, "Edge.Cuts"))
        }
        "plated" | "nonplated" | "non_plated" | "mixedplating" | "drill" => {
            Some(simple(LayerRole::Drill, "Drill"))
        }
        "glue" | "adhesive" => {
            if top {
                Some(simple(LayerRole::Other, "F.Adhes"))
            } else if bottom {
                Some(simple(LayerRole::Other, "B.Adhes"))
            } else {
                None
            }
        }
        "assemblydrawing" | "assembly" | "fab" => {
            if top {
                Some(simple(LayerRole::Other, "F.Fab"))
            } else if bottom {
                Some(simple(LayerRole::Other, "B.Fab"))
            } else {
                None
            }
        }
        "courtyard" => {
            if top {
                Some(simple(LayerRole::Other, "F.CrtYd"))
            } else if bottom {
                Some(simple(LayerRole::Other, "B.CrtYd"))
            } else {
                None
            }
        }
        "otherdrawing" | "other" | "drawing" => {
            if side.contains("draw") || top {
                Some(simple(LayerRole::Other, "Dwgs.User"))
            } else {
                Some(simple(LayerRole::Other, "Cmts.User"))
            }
        }
        _ => None,
    }
}

fn find_inner_layer(stem: &str) -> Option<usize> {
    let bytes = stem.as_bytes();
    let mut index = 0;
    while index + 2 < bytes.len() {
        if bytes[index] == b'i' && bytes[index + 1] == b'n' {
            let start = index + 2;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end > start {
                let rest = &stem[end..];
                let boundary = rest.is_empty()
                    || rest.starts_with('_')
                    || rest.starts_with('.')
                    || rest.starts_with('-');
                let looks_copper = rest.is_empty()
                    || rest.starts_with("_cu")
                    || rest.starts_with(".cu")
                    || rest.starts_with("-cu");
                if boundary && looks_copper {
                    if let Ok(number) = stem[start..end].parse::<usize>() {
                        if number >= 1 {
                            return Some(number);
                        }
                    }
                }
            }
        }
        index += 1;
    }
    None
}

fn layer_from_name(name: &str) -> Option<ClassifiedLayer> {
    let ext = extension_lower(name);
    let stem = stem_lower(name);
    let simple = |role: LayerRole, label: &str| ClassifiedLayer {
        role,
        label: Some(label.to_string()),
    };
    match ext.as_str() {
        "gtl" => return Some(simple(LayerRole::TopCopper, "F.Cu")),
        "gbl" => return Some(simple(LayerRole::BottomCopper, "B.Cu")),
        "gts" => return Some(simple(LayerRole::TopMask, "F.Mask")),
        "gbs" => return Some(simple(LayerRole::BottomMask, "B.Mask")),
        "gtp" => return Some(simple(LayerRole::TopPaste, "F.Paste")),
        "gbp" => return Some(simple(LayerRole::BottomPaste, "B.Paste")),
        "gto" => return Some(simple(LayerRole::TopSilk, "F.SilkS")),
        "gbo" => return Some(simple(LayerRole::BottomSilk, "B.SilkS")),
        "gm1" | "gko" => return Some(simple(LayerRole::Edge, "Edge.Cuts")),
        _ => {}
    }
    if ext.len() >= 2 && ext.starts_with('g') && ext[1..].bytes().all(|byte| byte.is_ascii_digit())
    {
        if let Ok(number) = ext[1..].parse::<usize>() {
            if number >= 1 {
                return Some(ClassifiedLayer {
                    role: LayerRole::InnerCopper(number),
                    label: Some(format!("In{number}.Cu")),
                });
            }
        }
    }
    if stem.contains("edge_cuts") || stem.contains("edge.cuts") || stem.contains("edge-cuts") {
        return Some(simple(LayerRole::Edge, "Edge.Cuts"));
    }
    if stem.contains("f_mask") || stem.contains("front_mask") {
        return Some(simple(LayerRole::TopMask, "F.Mask"));
    }
    if stem.contains("b_mask") || stem.contains("back_mask") {
        return Some(simple(LayerRole::BottomMask, "B.Mask"));
    }
    if stem.contains("f_paste") || stem.contains("front_paste") {
        return Some(simple(LayerRole::TopPaste, "F.Paste"));
    }
    if stem.contains("b_paste") || stem.contains("back_paste") {
        return Some(simple(LayerRole::BottomPaste, "B.Paste"));
    }
    if stem.contains("f_silk") || stem.contains("front_silk") {
        return Some(simple(LayerRole::TopSilk, "F.SilkS"));
    }
    if stem.contains("b_silk") || stem.contains("back_silk") {
        return Some(simple(LayerRole::BottomSilk, "B.SilkS"));
    }
    if let Some(inner) = find_inner_layer(&stem) {
        return Some(ClassifiedLayer {
            role: LayerRole::InnerCopper(inner),
            label: Some(format!("In{inner}.Cu")),
        });
    }
    if stem.contains("f_cu") || stem.contains("front_cu") {
        return Some(simple(LayerRole::TopCopper, "F.Cu"));
    }
    if stem.contains("b_cu") || stem.contains("back_cu") {
        return Some(simple(LayerRole::BottomCopper, "B.Cu"));
    }
    if stem.contains("f_fab") || stem.contains("front_fab") {
        return Some(simple(LayerRole::Other, "F.Fab"));
    }
    if stem.contains("b_fab") || stem.contains("back_fab") {
        return Some(simple(LayerRole::Other, "B.Fab"));
    }
    if stem.contains("f_crt") || stem.contains("f_courtyard") {
        return Some(simple(LayerRole::Other, "F.CrtYd"));
    }
    if stem.contains("b_crt") || stem.contains("b_courtyard") {
        return Some(simple(LayerRole::Other, "B.CrtYd"));
    }
    if stem.contains("dwgs") || stem.contains("drawing") {
        return Some(simple(LayerRole::Other, "Dwgs.User"));
    }
    if stem.contains("cmts") || stem.contains("comment") {
        return Some(simple(LayerRole::Other, "Cmts.User"));
    }
    None
}

fn role_priority(role: LayerRole) -> i32 {
    match role {
        LayerRole::BottomCopper => 10,
        LayerRole::InnerCopper(number) => 11 + (number.saturating_sub(1).min(29) as i32),
        LayerRole::TopCopper => 45,
        LayerRole::BottomMask => 50,
        LayerRole::TopMask => 51,
        LayerRole::BottomPaste => 55,
        LayerRole::TopPaste => 56,
        LayerRole::BottomSilk => 60,
        LayerRole::TopSilk => 61,
        LayerRole::Other => 65,
        LayerRole::Edge => 70,
        LayerRole::Drill => 80,
    }
}

const INNER_DARK: [[u8; 3]; 6] = [
    [70, 190, 170],
    [200, 120, 220],
    [230, 170, 60],
    [110, 200, 100],
    [230, 120, 170],
    [120, 170, 230],
];

const INNER_LIGHT: [[u8; 3]; 6] = [
    [25, 130, 115],
    [130, 70, 165],
    [165, 110, 15],
    [45, 130, 45],
    [165, 65, 120],
    [50, 105, 170],
];

// Paleta de camadas do GerbView do Kelvin (builtin_color_themes.rs) para
// camadas sem função conhecida.
const OTHER_DARK: [[u8; 3]; 14] = [
    [200, 52, 52],
    [127, 200, 127],
    [206, 125, 44],
    [79, 203, 203],
    [219, 98, 139],
    [167, 165, 198],
    [40, 204, 217],
    [232, 178, 167],
    [242, 237, 161],
    [141, 203, 129],
    [237, 124, 51],
    [91, 195, 235],
    [247, 111, 142],
    [77, 127, 196],
];

const OTHER_LIGHT: [[u8; 3]; 14] = [
    [190, 45, 45],
    [40, 140, 70],
    [180, 100, 25],
    [25, 140, 150],
    [180, 60, 120],
    [110, 105, 160],
    [20, 150, 165],
    [170, 95, 75],
    [150, 140, 50],
    [80, 140, 70],
    [190, 85, 30],
    [45, 130, 170],
    [200, 70, 95],
    [45, 85, 160],
];

fn rgb_f32(rgb: [u8; 3]) -> [f32; 3] {
    [
        f32::from(rgb[0]) / 255.0,
        f32::from(rgb[1]) / 255.0,
        f32::from(rgb[2]) / 255.0,
    ]
}

fn layer_color(theme: GerberTheme, role: LayerRole, index: usize) -> Rgb {
    let rgb = match theme {
        GerberTheme::Dark => match role {
            LayerRole::TopCopper => [230, 80, 70],
            LayerRole::BottomCopper => [74, 144, 226],
            LayerRole::InnerCopper(number) => {
                INNER_DARK[number.saturating_sub(1) % INNER_DARK.len()]
            }
            LayerRole::TopMask => [80, 200, 120],
            LayerRole::BottomMask => [160, 130, 230],
            LayerRole::TopPaste => [240, 150, 60],
            LayerRole::BottomPaste => [220, 120, 190],
            LayerRole::TopSilk => [240, 240, 232],
            LayerRole::BottomSilk => [175, 185, 230],
            LayerRole::Edge => [250, 215, 80],
            LayerRole::Drill => [120, 220, 240],
            LayerRole::Other => OTHER_DARK[index % OTHER_DARK.len()],
        },
        GerberTheme::Light => match role {
            LayerRole::TopCopper => [190, 40, 40],
            LayerRole::BottomCopper => [40, 90, 180],
            LayerRole::InnerCopper(number) => {
                INNER_LIGHT[number.saturating_sub(1) % INNER_LIGHT.len()]
            }
            LayerRole::TopMask => [30, 140, 70],
            LayerRole::BottomMask => [100, 70, 170],
            LayerRole::TopPaste => [200, 100, 20],
            LayerRole::BottomPaste => [170, 60, 140],
            LayerRole::TopSilk => [35, 35, 40],
            LayerRole::BottomSilk => [70, 80, 130],
            LayerRole::Edge => [150, 110, 0],
            LayerRole::Drill => [20, 120, 150],
            LayerRole::Other => OTHER_LIGHT[index % OTHER_LIGHT.len()],
        },
    };
    rgb_f32(rgb)
}
