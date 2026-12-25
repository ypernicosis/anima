//! Pré-visualização PNG de bibliotecas KiCad (`.kicad_mod` e `.kicad_sym`)
//! usando as cenas prontas do renderizador Kelvin (`kelvin_render::library`).
//!
//! Também renderiza bibliotecas preservadas em `source/` de projetos `.teda`
//! (extraindo o blob para um diretório temporário com limpeza garantida).
//!
//! # Limitações
//!
//! - Requer GPU wgpu (Metal/DX12/Vulkan) via `kelvin_render::Headless`; sem
//!   adaptador, os renders falham com [`LibRenderError::Gpu`].
//! - Cada chamada cria um dispositivo headless novo (sem cache de GPU entre
//!   renders); no corpus OpenPE cada render levou ~120–180 ms em Metal.
//! - `.kicad_mod`: um arquivo de biblioteca contém uma pegada; modelos 3D e
//!   fontes embutidas não aparecem na vista 2D do Kelvin. A cena de pegada do
//!   Kelvin sempre inclui a caixa da pegada (margem de 0,25 mm), então uma
//!   pegada "vazia" ainda pode renderizar; quando o Kelvin devolve `None`, o
//!   erro é [`LibRenderError::Render`].
//! - `.kicad_sym`: renderiza um símbolo por vez (o primeiro por padrão, ou
//!   `opts.symbol`). Símbolos derivados (`extends`) são resolvidos com
//!   `SymbolLib::flatten` (herdam campos e itens do pai). `unit = 0` desenha
//!   todas as unidades combinadas; `body_style` aceita `>= 1` (`1` normal,
//!   `2` De Morgan; um símbolo sem estilo 2 pode não desenhar nada e devolve
//!   [`LibRenderError::Render`]). Símbolos sem geometria visível (ex.: só
//!   propriedades ocultas) também devolvem [`LibRenderError::Render`].
//! - `.teda`: só considera blobs preservados em `source/` com extensão
//!   `.kicad_mod` ou `.kicad_sym`; não lê documentos JSON tipados de
//!   biblioteca em `library/`. Sem `name`, escolhe a primeira biblioteca em
//!   ordem de caminho e emite aviso se houver mais de uma. `name` aceita
//!   caminho relativo, nome de arquivo, stem, nome do item ou `Lib:Item`
//!   (heurística de seleção, não usa `sym-lib-table`/`fp-lib-table`).
//! - Determinismo: os bytes do PNG são iguais entre chamadas iguais no mesmo
//!   ambiente/adaptador; adaptadores ou versões de driver diferentes podem
//!   gerar pequenas diferenças de rasterização.
//! - Paleta `classic` é aceita como alias de `kicad-classic`; o nome canônico
//!   em [`LibPalette::name`] e nos metadados é `"kicad-classic"`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use kelvin_engine::pcb::parse_footprint;
use kelvin_engine::sch::lib_symbol::LibItem;
use kelvin_engine::sch::{parse_symbol_lib, SymbolLib};
use kelvin_render::library::{footprint_preview, symbol_preview, Preview};
use kelvin_render::pcb::Palette;
use kelvin_render::sch::{kelvin_sheet_theme, SchRenderSettings};
use kelvin_render::Headless;
use serde::{Deserialize, Serialize};
use techne_teda::{TedaError, TedaProject};

/// Largura/altura mínima e máxima aceitas para o PNG.
pub const MIN_SIDE: u32 = 16;
pub const MAX_SIDE: u32 = 8192;

/// Paleta de cores para pré-visualização de pegadas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum LibPalette {
    #[default]
    Kicad,
    Kelvin,
    Porcelain,
    KicadClassic,
}

impl LibPalette {
    pub fn parse(s: &str) -> Result<Self, LibRenderError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "kicad" => Ok(LibPalette::Kicad),
            "kelvin" => Ok(LibPalette::Kelvin),
            "porcelain" => Ok(LibPalette::Porcelain),
            "kicad-classic" | "classic" | "kicadclassic" => Ok(LibPalette::KicadClassic),
            other => Err(LibRenderError::InvalidArgument(format!(
                "paleta desconhecida {other:?} (use kicad, kelvin, porcelain ou classic)"
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            LibPalette::Kicad => "kicad",
            LibPalette::Kelvin => "kelvin",
            LibPalette::Porcelain => "porcelain",
            LibPalette::KicadClassic => "kicad-classic",
        }
    }

    fn kelvin_palette(self) -> Palette {
        match self {
            LibPalette::Kicad => Palette::KiCad,
            LibPalette::Kelvin => Palette::Kelvin,
            LibPalette::Porcelain => Palette::Porcelain,
            LibPalette::KicadClassic => Palette::KiCadClassic,
        }
    }
}

impl FromStr for LibPalette {
    type Err = LibRenderError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        LibPalette::parse(s)
    }
}

/// Tema de cores para pré-visualização de símbolos esquemáticos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SymbolTheme {
    #[default]
    #[serde(rename = "kicad")]
    Kicad,
    #[serde(rename = "kelvin")]
    KelvinDark,
    #[serde(rename = "kelvin-light")]
    KelvinLight,
}

impl SymbolTheme {
    pub fn parse(s: &str) -> Result<Self, LibRenderError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "kicad" => Ok(SymbolTheme::Kicad),
            "kelvin" | "kelvin-dark" | "dark" => Ok(SymbolTheme::KelvinDark),
            "kelvin-light" | "light" | "porcelain" => Ok(SymbolTheme::KelvinLight),
            other => Err(LibRenderError::InvalidArgument(format!(
                "tema de símbolo desconhecido {other:?} (use kicad, kelvin ou kelvin-light)"
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SymbolTheme::Kicad => "kicad",
            SymbolTheme::KelvinDark => "kelvin",
            SymbolTheme::KelvinLight => "kelvin-light",
        }
    }
}

impl FromStr for SymbolTheme {
    type Err = LibRenderError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        SymbolTheme::parse(s)
    }
}

/// Tipo de biblioteca preservada em um `.teda`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LibraryKind {
    Footprint,
    Symbol,
}

impl LibraryKind {
    pub fn parse(s: &str) -> Result<Self, LibRenderError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "footprint" | "pegada" | "mod" => Ok(LibraryKind::Footprint),
            "symbol" | "simbolo" | "símbolo" | "sym" => Ok(LibraryKind::Symbol),
            other => Err(LibRenderError::InvalidArgument(format!(
                "tipo de biblioteca desconhecido {other:?} (use footprint ou symbol)"
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            LibraryKind::Footprint => "footprint",
            LibraryKind::Symbol => "symbol",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            LibraryKind::Footprint => ".kicad_mod",
            LibraryKind::Symbol => ".kicad_sym",
        }
    }
}

/// Opções de renderização de pegada (`.kicad_mod`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FootprintRenderOptions {
    pub width: u32,
    pub height: u32,
    pub palette: LibPalette,
}

impl Default for FootprintRenderOptions {
    fn default() -> Self {
        FootprintRenderOptions {
            width: 800,
            height: 800,
            palette: LibPalette::Kicad,
        }
    }
}

impl FootprintRenderOptions {
    pub fn validate(&self) -> Result<(), LibRenderError> {
        validate_size(self.width, self.height)
    }
}

/// Opções de renderização de símbolo (`.kicad_sym`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SymbolRenderOptions {
    pub width: u32,
    pub height: u32,
    /// Nome do símbolo na biblioteca; `None` escolhe o primeiro.
    pub symbol: Option<String>,
    /// Unidade a desenhar; `0` inclui todas as unidades.
    pub unit: i32,
    /// Estilo de corpo; `1` = normal, `2` = De Morgan.
    pub body_style: i32,
    pub theme: SymbolTheme,
}

impl Default for SymbolRenderOptions {
    fn default() -> Self {
        SymbolRenderOptions {
            width: 800,
            height: 800,
            symbol: None,
            unit: 1,
            body_style: 1,
            theme: SymbolTheme::Kicad,
        }
    }
}

impl SymbolRenderOptions {
    pub fn validate(&self) -> Result<(), LibRenderError> {
        validate_size(self.width, self.height)?;
        if self.unit < 0 {
            return Err(LibRenderError::InvalidArgument(format!(
                "unidade {} inválida (use um inteiro >= 0; 0 = todas)",
                self.unit
            )));
        }
        if self.body_style < 1 {
            return Err(LibRenderError::InvalidArgument(format!(
                "estilo de corpo {} inválido (use >= 1: 1 = normal, 2 = De Morgan)",
                self.body_style
            )));
        }
        Ok(())
    }
}

fn validate_size(width: u32, height: u32) -> Result<(), LibRenderError> {
    if !(MIN_SIDE..=MAX_SIDE).contains(&width) || !(MIN_SIDE..=MAX_SIDE).contains(&height) {
        return Err(LibRenderError::InvalidArgument(format!(
            "dimensões {width}x{height} fora do intervalo permitido {MIN_SIDE}..={MAX_SIDE}"
        )));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FootprintMeta {
    pub source: String,
    pub width: u32,
    pub height: u32,
    pub footprint: Option<String>,
    pub pads: usize,
    pub drawings: usize,
    pub palette: LibPalette,
    pub backend: String,
    pub primitives: usize,
    pub elapsed_ms: f64,
    pub png_bytes: usize,
    pub png_sha256: String,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct FootprintOutput {
    pub png: Vec<u8>,
    pub meta: FootprintMeta,
}

impl FootprintOutput {
    pub fn save(&self, path: &Path) -> Result<(), LibRenderError> {
        save_png(path, &self.png)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SymbolMeta {
    pub source: String,
    pub width: u32,
    pub height: u32,
    /// Nomes de todos os símbolos disponíveis na biblioteca.
    pub symbols: Vec<String>,
    pub symbol: String,
    pub unit: i32,
    pub body_style: i32,
    pub unit_count: i32,
    pub pins: usize,
    pub drawings: usize,
    pub theme: SymbolTheme,
    pub backend: String,
    pub primitives: usize,
    pub elapsed_ms: f64,
    pub png_bytes: usize,
    pub png_sha256: String,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct SymbolOutput {
    pub png: Vec<u8>,
    pub meta: SymbolMeta,
}

impl SymbolOutput {
    pub fn save(&self, path: &Path) -> Result<(), LibRenderError> {
        save_png(path, &self.png)
    }
}

/// Erros da renderização de bibliotecas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibRenderError {
    Io(String),
    Parse(String),
    NotFound(String),
    Render(String),
    Gpu(String),
    InvalidArgument(String),
}

impl std::fmt::Display for LibRenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LibRenderError::Io(m) => write!(f, "erro de E/S: {m}"),
            LibRenderError::Parse(m) => write!(f, "arquivo inválido: {m}"),
            LibRenderError::NotFound(m) => write!(f, "não encontrado: {m}"),
            LibRenderError::Render(m) => write!(f, "não foi possível renderizar: {m}"),
            LibRenderError::Gpu(m) => write!(f, "GPU indisponível: {m}"),
            LibRenderError::InvalidArgument(m) => write!(f, "argumento inválido: {m}"),
        }
    }
}

impl std::error::Error for LibRenderError {}

/// Dimensões lidas do cabeçalho IHDR de um PNG.
pub fn png_dimensions(png: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if png.len() < 24 || &png[..8] != SIG || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(png[20..24].try_into().ok()?);
    Some((w, h))
}

/// Renderiza uma pegada `.kicad_mod` para PNG.
pub fn render_footprint_file(
    path: &Path,
    opts: &FootprintRenderOptions,
) -> Result<FootprintOutput, LibRenderError> {
    opts.validate()?;
    let display = path.display().to_string();
    render_footprint_impl(path, &display, "kelvin-wgpu/library", opts, Vec::new())
}

/// Renderiza um símbolo `.kicad_sym` para PNG.
pub fn render_symbol_file(
    path: &Path,
    opts: &SymbolRenderOptions,
) -> Result<SymbolOutput, LibRenderError> {
    opts.validate()?;
    let display = path.display().to_string();
    render_symbol_impl(
        path,
        &display,
        "kelvin-wgpu/library",
        opts,
        opts.symbol.clone(),
        Vec::new(),
    )
}

/// Renderiza a pegada preservada em `source/` de um `.teda`.
///
/// `name` pode ser um caminho relativo dentro de `source/`, o nome do arquivo,
/// o stem sem extensão, um nome de pegada ou `Lib:Item`. `None` escolhe a
/// primeira `.kicad_mod` preservada (emitindo aviso se houver mais de uma).
pub fn render_teda_footprint(
    teda_path: &Path,
    name: Option<&str>,
    opts: &FootprintRenderOptions,
) -> Result<FootprintOutput, LibRenderError> {
    opts.validate()?;
    let proj = load_teda(teda_path)?;
    let mut warnings = Vec::new();
    let (key, bytes) = select_teda_footprint(&proj, teda_path, name, &mut warnings)?;
    let (_guard, temp_path) = extract_teda_blob(&key, bytes)?;
    let display = format!("{}#{}", teda_path.display(), key);
    render_footprint_impl(
        &temp_path,
        &display,
        "kelvin-wgpu/library/teda",
        opts,
        warnings,
    )
}

/// Renderiza um símbolo preservado em `source/` de um `.teda`.
///
/// `name` pode ser um caminho relativo dentro de `source/`, o nome do arquivo,
/// o stem sem extensão, um nome de símbolo ou `Lib:Item`. Com `Lib:Item`, o
/// arquivo é localizado pelo apelido `Lib`; se nenhum arquivo tiver esse apelido,
/// procura-se um arquivo preservado que contenha o símbolo `Item`.
/// `opts.symbol` tem precedência sobre o `Item` de `Lib:Item`.
pub fn render_teda_symbol(
    teda_path: &Path,
    name: Option<&str>,
    opts: &SymbolRenderOptions,
) -> Result<SymbolOutput, LibRenderError> {
    opts.validate()?;
    let proj = load_teda(teda_path)?;
    let mut warnings = Vec::new();
    let (key, bytes, requested) = select_teda_symbol(&proj, teda_path, name, opts, &mut warnings)?;
    let (_guard, temp_path) = extract_teda_blob(&key, bytes)?;
    let display = format!("{}#{}", teda_path.display(), key);
    render_symbol_impl(
        &temp_path,
        &display,
        "kelvin-wgpu/library/teda",
        opts,
        requested,
        warnings,
    )
}

fn render_footprint_impl(
    path: &Path,
    display: &str,
    backend: &str,
    opts: &FootprintRenderOptions,
    warnings: Vec<String>,
) -> Result<FootprintOutput, LibRenderError> {
    opts.validate()?;
    let t0 = Instant::now();
    let text = read_source_text(path, display)?;
    let fp = parse_footprint(&text)
        .map_err(|e| LibRenderError::Parse(format!("{display}: pegada inválida: {e}")))?;
    let footprint_name = fp.fpid.format();
    let footprint = (!footprint_name.trim().is_empty()).then_some(footprint_name);
    let pads = fp.pads.len();
    let drawings = fp.drawings.len();
    let size = (opts.width, opts.height);
    let preview = footprint_preview(&fp, opts.palette.kelvin_palette(), size);
    let what = match &footprint {
        Some(name) => format!("pegada {name:?}"),
        None => "pegada".to_string(),
    };
    let (png, primitives) = render_preview_png(preview, &what, size)?;
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let meta = FootprintMeta {
        source: display.to_string(),
        width: opts.width,
        height: opts.height,
        footprint,
        pads,
        drawings,
        palette: opts.palette,
        backend: backend.to_string(),
        primitives,
        elapsed_ms,
        png_bytes: png.len(),
        png_sha256: techne_teda::sha256_hex(&png),
        warnings,
    };
    Ok(FootprintOutput { png, meta })
}

fn render_symbol_impl(
    path: &Path,
    display: &str,
    backend: &str,
    opts: &SymbolRenderOptions,
    requested_symbol: Option<String>,
    mut warnings: Vec<String>,
) -> Result<SymbolOutput, LibRenderError> {
    opts.validate()?;
    let t0 = Instant::now();
    let text = read_source_text(path, display)?;
    let lib = parse_symbol_lib(&text).map_err(|e| {
        LibRenderError::Parse(format!("{display}: biblioteca de símbolos inválida: {e}"))
    })?;
    let symbols: Vec<String> = lib.symbols.iter().map(|s| s.name.clone()).collect();
    if symbols.is_empty() {
        return Err(LibRenderError::NotFound(format!(
            "{display}: a biblioteca não contém símbolos"
        )));
    }
    let requested = requested_symbol
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let index = match requested {
        Some(wanted) => find_symbol_index(&lib, wanted).ok_or_else(|| {
            LibRenderError::NotFound(format!(
                "símbolo {wanted:?} não encontrado em {display}; disponíveis: {}",
                symbols.join(", ")
            ))
        })?,
        None => 0,
    };
    let original = &lib.symbols[index];
    if original.is_derived {
        warnings.push(format!(
            "símbolo {:?} é derivado (extends {:?}); itens e campos foram herdados do símbolo pai",
            original.name, original.parent_name
        ));
    }
    let flat = lib.flatten(original);
    let unit_count = flat.unit_count.max(1);
    if opts.unit > unit_count {
        return Err(LibRenderError::InvalidArgument(format!(
            "unidade {} inválida para o símbolo {:?}: a biblioteca define {} unidade(s) (use 1..={} ou 0 para todas)",
            opts.unit, flat.name, unit_count, unit_count
        )));
    }
    let (mut pins, mut drawings) = (0usize, 0usize);
    for item in &flat.items {
        let item_unit = item.unit();
        let item_body = item.body_style();
        let visible = (opts.unit == 0 || item_unit == 0 || item_unit == opts.unit)
            && (opts.body_style == 0 || item_body == 0 || item_body == opts.body_style);
        if !visible {
            continue;
        }
        match item {
            LibItem::Pin(_) => pins += 1,
            _ => drawings += 1,
        }
    }
    let size = (opts.width, opts.height);
    let theme = opts.theme;
    let preview = symbol_preview(&flat, opts.unit, opts.body_style, size, move |settings| {
        apply_symbol_theme(settings, theme);
    });
    let what = format!(
        "símbolo {:?} (unidade {}, estilo de corpo {})",
        flat.name, opts.unit, opts.body_style
    );
    let (png, primitives) = render_preview_png(preview, &what, size)?;
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let meta = SymbolMeta {
        source: display.to_string(),
        width: opts.width,
        height: opts.height,
        symbols,
        symbol: flat.name.clone(),
        unit: opts.unit,
        body_style: opts.body_style,
        unit_count,
        pins,
        drawings,
        theme: opts.theme,
        backend: backend.to_string(),
        primitives,
        elapsed_ms,
        png_bytes: png.len(),
        png_sha256: techne_teda::sha256_hex(&png),
        warnings,
    };
    Ok(SymbolOutput { png, meta })
}

fn find_symbol_index(lib: &SymbolLib, wanted: &str) -> Option<usize> {
    if let Some(index) = lib.symbols.iter().position(|s| s.name == wanted) {
        return Some(index);
    }
    if let Some((_, item)) = wanted.rsplit_once(':') {
        let item = item.trim();
        if !item.is_empty() {
            if let Some(index) = lib.symbols.iter().position(|s| s.name == item) {
                return Some(index);
            }
        }
    }
    None
}

fn apply_symbol_theme(settings: &mut SchRenderSettings, theme: SymbolTheme) {
    match theme {
        SymbolTheme::Kicad => {}
        SymbolTheme::KelvinDark => {
            settings.layer_colors = kelvin_sheet_theme(true)
                .into_iter()
                .collect::<HashMap<_, _>>();
        }
        SymbolTheme::KelvinLight => {
            settings.layer_colors = kelvin_sheet_theme(false)
                .into_iter()
                .collect::<HashMap<_, _>>();
        }
    }
}

fn render_preview_png(
    preview: Option<Preview>,
    what: &str,
    size: (u32, u32),
) -> Result<(Vec<u8>, usize), LibRenderError> {
    let Some(mut preview) = preview else {
        return Err(LibRenderError::Render(format!(
            "{what} não desenha nada (geometria vazia ou nenhuma primitiva visível)"
        )));
    };
    let primitives = preview.scene.primitive_count();
    let mut gpu = Headless::new().map_err(|e| {
        LibRenderError::Gpu(format!(
            "não foi possível iniciar o dispositivo wgpu headless: {e}"
        ))
    })?;
    let png = gpu.png(&mut preview.scene, &preview.camera, size);
    if png.is_empty() {
        return Err(LibRenderError::Gpu(
            "renderizador devolveu um PNG vazio".to_string(),
        ));
    }
    match png_dimensions(&png) {
        Some(dims) if dims == size => {}
        Some(dims) => {
            return Err(LibRenderError::Gpu(format!(
                "PNG fora do tamanho esperado {size:?}: veio {dims:?}"
            )));
        }
        None => {
            return Err(LibRenderError::Gpu(
                "renderizador devolveu bytes que não são um PNG válido".to_string(),
            ));
        }
    }
    Ok((png, primitives))
}

fn read_source_text(path: &Path, display: &str) -> Result<String, LibRenderError> {
    let bytes = fs::read(path).map_err(|e| LibRenderError::Io(format!("{display}: {e}")))?;
    String::from_utf8(bytes)
        .map_err(|e| LibRenderError::Parse(format!("{display}: conteúdo não é UTF-8 válido: {e}")))
}

fn save_png(path: &Path, png: &[u8]) -> Result<(), LibRenderError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                LibRenderError::Io(format!(
                    "não foi possível criar o diretório {}: {e}",
                    parent.display()
                ))
            })?;
        }
    }
    fs::write(path, png).map_err(|e| LibRenderError::Io(format!("{}: {e}", path.display())))
}

fn load_teda(teda_path: &Path) -> Result<TedaProject, LibRenderError> {
    TedaProject::load(teda_path).map_err(|e| match e {
        TedaError::Io(m) => LibRenderError::Io(format!("{}: {m}", teda_path.display())),
        other => LibRenderError::Parse(format!("{}: .teda inválido: {other}", teda_path.display())),
    })
}

fn ends_with_ignore_ascii_case(s: &str, suffix: &str) -> bool {
    s.len() >= suffix.len()
        && s.is_char_boundary(s.len() - suffix.len())
        && s[s.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

fn source_rel(key: &str) -> &str {
    key.strip_prefix("source/").unwrap_or(key)
}

fn teda_sources<'a>(proj: &'a TedaProject, kind: LibraryKind) -> Vec<(&'a str, &'a [u8])> {
    let ext = kind.extension();
    proj.blobs
        .iter()
        .filter(|(key, _)| key.starts_with("source/") && ends_with_ignore_ascii_case(key, ext))
        .map(|(key, bytes)| (key.as_str(), bytes.as_slice()))
        .collect()
}

fn no_teda_library(teda_path: &Path, kind: LibraryKind) -> LibRenderError {
    let what = match kind {
        LibraryKind::Footprint => "pegada .kicad_mod",
        LibraryKind::Symbol => "biblioteca de símbolos .kicad_sym",
    };
    LibRenderError::NotFound(format!(
        "{}: projeto .teda não tem {} preservada em source/",
        teda_path.display(),
        what
    ))
}

fn name_matches_source(key: &str, name: &str, kind: LibraryKind) -> bool {
    let rel = source_rel(key);
    let want = name.trim().strip_prefix("source/").unwrap_or(name.trim());
    let want = want.trim_start_matches("./");
    if want.is_empty() {
        return false;
    }
    if rel.eq_ignore_ascii_case(want) {
        return true;
    }
    if rel
        .rsplit('/')
        .next()
        .is_some_and(|f| f.eq_ignore_ascii_case(want))
    {
        return true;
    }
    let ext = kind.extension();
    let rel_no_ext = rel
        .strip_suffix(ext)
        .or_else(|| {
            if ends_with_ignore_ascii_case(rel, ext) {
                Some(&rel[..rel.len() - ext.len()])
            } else {
                None
            }
        })
        .unwrap_or(rel);
    let want_no_ext = want
        .strip_suffix(ext)
        .or_else(|| {
            if ends_with_ignore_ascii_case(want, ext) {
                Some(&want[..want.len() - ext.len()])
            } else {
                None
            }
        })
        .unwrap_or(want);
    if want_no_ext.is_empty() {
        return false;
    }
    rel_no_ext.eq_ignore_ascii_case(want_no_ext)
        || rel_no_ext
            .rsplit('/')
            .next()
            .is_some_and(|f| f.eq_ignore_ascii_case(want_no_ext))
        || rel_no_ext
            .to_ascii_lowercase()
            .ends_with(&format!("/{}", want_no_ext.to_ascii_lowercase()))
}

fn pick_first_match<'a>(
    matches: &[(&'a str, &'a [u8])],
    what: &str,
    warnings: &mut Vec<String>,
) -> Option<(String, &'a [u8])> {
    let &(key, bytes) = matches.first()?;
    if matches.len() > 1 {
        let others: Vec<&str> = matches.iter().skip(1).map(|(k, _)| source_rel(k)).collect();
        warnings.push(format!(
            "{what}: {} correspondências ({}, {}); usando {}",
            matches.len(),
            source_rel(key),
            others.join(", "),
            key
        ));
    }
    Some((key.to_string(), bytes))
}

fn select_teda_footprint<'a>(
    proj: &'a TedaProject,
    teda_path: &Path,
    name: Option<&str>,
    warnings: &mut Vec<String>,
) -> Result<(String, &'a [u8]), LibRenderError> {
    let candidates = teda_sources(proj, LibraryKind::Footprint);
    if candidates.is_empty() {
        return Err(no_teda_library(teda_path, LibraryKind::Footprint));
    }
    let Some(name) = name.map(str::trim).filter(|s| !s.is_empty()) else {
        if candidates.len() > 1 {
            warnings.push(format!(
                "{}: {} pegadas .kicad_mod preservadas; usando a primeira ({}); use --name para escolher",
                teda_path.display(),
                candidates.len(),
                candidates[0].0
            ));
        }
        return Ok((candidates[0].0.to_string(), candidates[0].1));
    };
    let path_matches: Vec<_> = candidates
        .iter()
        .copied()
        .filter(|(key, _)| name_matches_source(key, name, LibraryKind::Footprint))
        .collect();
    if let Some(found) =
        pick_first_match(&path_matches, "nome de arquivo ambíguo no .teda", warnings)
    {
        return Ok(found);
    }
    let item = name
        .rsplit_once(':')
        .map(|(_, item)| item.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(name);
    let mut matches = Vec::new();
    for (key, bytes) in &candidates {
        if name_matches_source(key, item, LibraryKind::Footprint) {
            matches.push((*key, *bytes));
            continue;
        }
        let Some(text) = std::str::from_utf8(bytes).ok() else {
            continue;
        };
        if let Ok(fp) = parse_footprint(text) {
            let full = fp.fpid.format();
            if fp.fpid.item.eq_ignore_ascii_case(item)
                || full.eq_ignore_ascii_case(name)
                || full.eq_ignore_ascii_case(item)
            {
                matches.push((*key, *bytes));
            }
        }
    }
    if let Some(found) = pick_first_match(&matches, "seleção ambígua no .teda", warnings) {
        return Ok(found);
    }
    let mut available = Vec::new();
    for (key, bytes) in &candidates {
        let rel = source_rel(key);
        let fp_name = std::str::from_utf8(bytes)
            .ok()
            .and_then(|text| parse_footprint(text).ok())
            .map(|fp| fp.fpid.format())
            .filter(|n| !n.is_empty());
        match fp_name {
            Some(fp_name) => available.push(format!("{rel} (pegada: {fp_name})")),
            None => available.push(rel.to_string()),
        }
    }
    Err(LibRenderError::NotFound(format!(
        "pegada {name:?} não encontrada em {}; preservadas em source/: {}",
        teda_path.display(),
        available.join("; ")
    )))
}

struct TempSource {
    dir: PathBuf,
}

impl Drop for TempSource {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn extract_teda_blob(key: &str, bytes: &[u8]) -> Result<(TempSource, PathBuf), LibRenderError> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "techne-edalib-{}-{nanos}-{seq}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).map_err(|e| {
        LibRenderError::Io(format!(
            "não foi possível criar o diretório temporário {}: {e}",
            dir.display()
        ))
    })?;
    let guard = TempSource { dir };
    let rel = source_rel(key);
    let file_name = Path::new(rel)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("biblioteca.kicad");
    let path = guard.dir.join(file_name);
    fs::write(&path, bytes).map_err(|e| {
        LibRenderError::Io(format!(
            "não foi possível extrair {key} para {}: {e}",
            path.display()
        ))
    })?;
    Ok((guard, path))
}

fn describe_symbol_sources(candidates: &[(&str, &[u8])]) -> String {
    let mut parts = Vec::new();
    for (key, bytes) in candidates {
        let rel = source_rel(key);
        let lib = std::str::from_utf8(bytes)
            .ok()
            .and_then(|text| parse_symbol_lib(text).ok());
        match lib {
            Some(lib) => {
                let names: Vec<&str> = lib.symbols.iter().map(|s| s.name.as_str()).collect();
                if names.is_empty() {
                    parts.push(format!("{rel} (sem símbolos)"));
                } else {
                    parts.push(format!("{rel} [{}]", names.join(", ")));
                }
            }
            None => parts.push(format!("{rel} (ilegível)")),
        }
    }
    parts.join("; ")
}

fn select_teda_symbol<'a>(
    proj: &'a TedaProject,
    teda_path: &Path,
    name: Option<&str>,
    opts: &SymbolRenderOptions,
    warnings: &mut Vec<String>,
) -> Result<(String, &'a [u8], Option<String>), LibRenderError> {
    let candidates = teda_sources(proj, LibraryKind::Symbol);
    if candidates.is_empty() {
        return Err(no_teda_library(teda_path, LibraryKind::Symbol));
    }
    let explicit = opts
        .symbol
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let Some(name) = name.map(str::trim).filter(|s| !s.is_empty()) else {
        if candidates.len() > 1 {
            warnings.push(format!(
                "{}: {} bibliotecas .kicad_sym preservadas; usando a primeira ({}); use --name para escolher",
                teda_path.display(),
                candidates.len(),
                candidates[0].0
            ));
        }
        return Ok((candidates[0].0.to_string(), candidates[0].1, explicit));
    };
    let path_matches: Vec<_> = candidates
        .iter()
        .copied()
        .filter(|(key, _)| name_matches_source(key, name, LibraryKind::Symbol))
        .collect();
    if let Some((key, bytes)) =
        pick_first_match(&path_matches, "nome de arquivo ambíguo no .teda", warnings)
    {
        return Ok((key, bytes, explicit));
    }
    if let Some((nickname, item)) = name.split_once(':') {
        let nickname = nickname.trim();
        let item = item.trim();
        if !nickname.is_empty() && !item.is_empty() {
            let nick_matches: Vec<_> = candidates
                .iter()
                .copied()
                .filter(|(key, _)| name_matches_source(key, nickname, LibraryKind::Symbol))
                .collect();
            if let Some((key, bytes)) = pick_first_match(
                &nick_matches,
                "apelido de biblioteca ambíguo no .teda",
                warnings,
            ) {
                let requested = explicit.or_else(|| Some(item.to_string()));
                return Ok((key, bytes, requested));
            }
            let target = explicit.clone().unwrap_or_else(|| item.to_string());
            let mut matches = Vec::new();
            for (key, bytes) in &candidates {
                let has = std::str::from_utf8(bytes)
                    .ok()
                    .and_then(|text| parse_symbol_lib(text).ok())
                    .is_some_and(|lib| lib.symbols.iter().any(|s| s.name == target));
                if has {
                    matches.push((*key, *bytes));
                }
            }
            if let Some((key, bytes)) = pick_first_match(
                &matches,
                "símbolo presente em várias bibliotecas no .teda",
                warnings,
            ) {
                return Ok((key, bytes, Some(target)));
            }
            return Err(LibRenderError::NotFound(format!(
                "símbolo {name:?} não encontrado nas bibliotecas .kicad_sym preservadas em {}; disponíveis: {}",
                teda_path.display(),
                describe_symbol_sources(&candidates)
            )));
        }
    }
    let target = explicit.clone().unwrap_or_else(|| name.to_string());
    if explicit.is_none() {
        let mut matches = Vec::new();
        for (key, bytes) in &candidates {
            let has = std::str::from_utf8(bytes)
                .ok()
                .and_then(|text| parse_symbol_lib(text).ok())
                .is_some_and(|lib| lib.symbols.iter().any(|s| s.name == target));
            if has {
                matches.push((*key, *bytes));
            }
        }
        if let Some((key, bytes)) = pick_first_match(
            &matches,
            "símbolo presente em várias bibliotecas no .teda",
            warnings,
        ) {
            return Ok((key, bytes, Some(target)));
        }
    }
    Err(LibRenderError::NotFound(format!(
        "arquivo ou símbolo {name:?} não encontrado nas bibliotecas .kicad_sym preservadas em {}; disponíveis: {}",
        teda_path.display(),
        describe_symbol_sources(&candidates)
    )))
}
