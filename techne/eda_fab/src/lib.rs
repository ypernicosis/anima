//! Pacote de fabricação do Techne EDA.
//!
//! A biblioteca exporta artefatos de fabricação a partir de uma placa
//! `.kicad_pcb` ou de um projeto `.teda` (aplicando as edições tipadas em
//! `edits/board.json`):
//!
//! - Gerber X2 (cobre externo/interno habilitado, máscara, pasta, serigrafia e
//!   contorno) via jobs do engine Kelvin (`ExportPcbGerbers`), com
//!   `board-job.gbrjob` (X2);
//! - furos Excellon em mm via `ExportPcbDrill` (PTH/NPTH combinados por
//!   padrão);
//! - posição de montagem no formato CSV do engine (`ExportPcbPos`);
//! - BOM determinística (`<nome>-bom.csv`);
//! - CPL determinístico (`<nome>-cpl.csv`);
//! - pré-visualização SVG (`<nome>.svg`) e, opcionalmente, PDF
//!   (`<nome>.pdf`), ambos pelos jobs `ExportPcbSvg`/`ExportPcbPdf`;
//! - `manifest.json` canônico e, opcionalmente, um `.zip` determinístico
//!   (dados armazenados, sem relógio) contendo os arquivos e o manifesto.
//!
//! ## Formatos de BOM e CPL
//!
//! **BOM** (`<nome>-bom.csv`, uma linha por grupo, `\n`, UTF-8):
//! cabeçalho `Reference,Value,Footprint,Layer,Quantity,DNP`.
//! - `Reference`: designadores do grupo separados por `, `, em ordenação
//!   natural (`R1, R2, R10`), dentro do campo CSV (com aspas);
//! - `Value`: campo `Value` da pegada (respeitando a variante selecionada);
//! - `Footprint`: nome do footprint (`fpid.item`, sem biblioteca);
//! - `Layer`: `top` ou `bottom` conforme `footprint.layer` (`F.Cu`/`B.Cu`);
//! - `Quantity`: número de referências do grupo;
//! - `DNP`: `yes`/`no`. Pegadas marcadas com `exclude_from_bom` são omitidas;
//!   pegadas DNP permanecem no BOM com `DNP=yes`.
//! Grupos são formados por `(Value, Footprint, Layer, DNP)` e ordenados pela
//! primeira referência em ordem natural.
//!
//! **CPL** (`<nome>-cpl.csv`, uma linha por pegada, `\n`, UTF-8):
//! cabeçalho `Reference,Value,Package,PosX(mm),PosY(mm),Rot,Layer`.
//! - `Package` é o nome do footprint (`fpid.item`);
//! - `PosX`/`PosY` em milímetros derivados dos nanômetros do engine
//!   (`1 mm = 1_000_000 nm`); `PosY` usa a convenção do KiCad (eixo Y para
//!   cima, portanto `-pos.y/1e6`, igual ao arquivo de posição do engine);
//! - `Rot` em graus conforme `footprint.orient.degrees()`;
//! - `Layer` é `top`/`bottom` conforme `footprint.layer`;
//! - linhas ordenadas por referência em ordem natural; ficam de fora pegadas
//!   DNP, com `exclude_from_pos_files` ou `exclude_from_bom` e pegadas sem
//!   pads (além de respeitar `FabOptions::side`).
//!
//! ## Determinismo e timestamps
//!
//! Os jobs do engine Kelvin gravam timestamps de criação (Gerber
//! `%TF.CreationDate`/`G04 ... date`, cabeçalho Excellon, `CreationDate` do
//! `.gbrjob`, título do SVG e `CreationDate` do PDF). Por padrão
//! (`normalize_timestamps = true`) esses instantes são normalizados para
//! `1970-01-01T00:00:00` (ou `Epoch` equivalente) por substituição de mesma
//! largura, sem alterar a estrutura dos arquivos. Assim o `manifest.json` e o
//! `.zip` são determinísticos para a mesma entrada e opções. Com
//! `normalize_timestamps = false` os bytes originais do engine são mantidos e
//! os hashes podem variar entre execuções em segundos diferentes.
//!
//! ## Limitações honestas
//!
//! - O PDF é opcional e desabilitado por padrão (`FabOptions::pdf = false`)
//!   por ser mais pesado que o SVG; quando habilitado usa o job
//!   `ExportPcbPdf` do engine e falha com [`FabError::Engine`] se o job não
//!   puder gerar o arquivo.
//! - A BOM é derivada apenas dos campos da placa (sem ler esquemático): não
//!   extrai colunas como LCSC/MPN do esquemático.
//! - O CPL não aplica correções de rotação específicas de casa de montagem
//!   (ex.: JLCPCB); usa a orientação do engine.
//! - A lista padrão de Gerbers inclui os cobre habilitados (F.Cu/B.Cu e
//!   internas existentes) e, se habilitadas na placa, F/B.Mask, F/B.Paste,
//!   F/B.SilkS e Edge.Cuts; camadas Fab/CrtYd não são incluídas por padrão.

use std::cmp::Ordering;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use kelvin_engine::jobs::{
    DrillFormat, DrillOrigin, DrillUnits, ExportPcbDrill, ExportPcbGerbers, ExportPcbPdf,
    ExportPcbPos, ExportPcbSvg, Job, PdfGenMode, PosFormat, PosSide, PosUnits, SvgGenMode,
    ZerosFormat,
};
use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::board_cache::BoardCache;
use kelvin_engine::pcb::export::jobs::get_board_in;
use kelvin_engine::pcb::export::{Reporter, Severity};
use kelvin_engine::pcb::footprint::Footprint;
use kelvin_engine::pcb::layer::{
    PcbLayerId, B_CU, B_MASK, B_PASTE, B_SILKS, EDGE_CUTS, F_CU, F_MASK, F_PASTE, F_SILKS,
    PCB_LAYER_ID_COUNT,
};
use serde::{Deserialize, Serialize};
use techne_eda_edit::teda::{
    current_teda_board_text, materialize_teda_source, teda_board_source_rel, BOARD_EDITS_DOC,
};
use techne_teda::TedaProject;

/// Schema do relatório e do manifesto de fabricação.
pub const FAB_SCHEMA: &str = "techne.eda.fab/1";
/// Nome do manifesto dentro da pasta de saída e do ZIP.
pub const MANIFEST_NAME: &str = "manifest.json";

/// Tipo de artefato de fabricação.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FabFileKind {
    Gerber,
    Drill,
    Pos,
    Bom,
    Cpl,
    Svg,
    Pdf,
    Other,
}

/// Um arquivo gerado; `path` é relativo à pasta de saída / raiz do ZIP.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FabFile {
    pub path: String,
    pub bytes: usize,
    pub sha256: String,
    pub kind: FabFileKind,
}

/// Manifesto canônico gravado em `manifest.json` (chaves ordenadas, sem
/// timestamps voláteis). Lista todos os artefatos exportados, exceto o próprio
/// manifesto.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FabManifest {
    pub schema: String,
    pub source: String,
    pub files: Vec<FabFile>,
}

/// Relatório de uma exportação de fabricação.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FabReport {
    pub schema: String,
    /// Caminho absoluto (ou original normalizado) da fonte exportada.
    pub source: String,
    /// Arquivos exportados, ordenados por `path`; não inclui `manifest.json`.
    pub files: Vec<FabFile>,
    /// SHA-256 dos bytes canônicos de `manifest.json`.
    pub manifest_sha256: Option<String>,
    /// Caminho do `.zip` gravado, quando solicitado.
    pub zip: Option<String>,
    pub notes: Vec<String>,
}

/// Erros da camada de fabricação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FabError {
    Io(String),
    Teda(String),
    Load(String),
    Export(String),
    Engine(String),
    InvalidArgument(String),
}

impl std::fmt::Display for FabError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FabError::Io(message) => write!(f, "erro de I/O: {message}"),
            FabError::Teda(message) => write!(f, "erro .teda: {message}"),
            FabError::Load(message) => write!(f, "erro ao carregar placa: {message}"),
            FabError::Export(message) => write!(f, "erro de exportação: {message}"),
            FabError::Engine(message) => write!(f, "erro do engine: {message}"),
            FabError::InvalidArgument(message) => write!(f, "argumento inválido: {message}"),
        }
    }
}

impl std::error::Error for FabError {}

/// Lado alvo para posição/CPL e para o arquivo de posição do engine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FabSide {
    #[default]
    Both,
    Front,
    Back,
}

impl FabSide {
    fn pos_side(self) -> PosSide {
        match self {
            FabSide::Both => PosSide::Both,
            FabSide::Front => PosSide::Front,
            FabSide::Back => PosSide::Back,
        }
    }
}

/// Opções de exportação de fabricação.
///
/// O `Default` gera Gerber, furos, posição, BOM, CPL e SVG (sem PDF e sem
/// ZIP). `pdf` é opcional (default `false`) porque o job de PDF do engine é
/// mais pesado; habilite com `opts.pdf = true` ou `--pdf`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FabOptions {
    #[serde(default = "yes")]
    pub gerbers: bool,
    #[serde(default = "yes")]
    pub drill: bool,
    #[serde(default = "yes")]
    pub pos: bool,
    #[serde(default = "yes")]
    pub bom: bool,
    #[serde(default = "yes")]
    pub cpl: bool,
    #[serde(default = "yes")]
    pub svg: bool,
    /// PDF opcional; desabilitado por padrão (job mais pesado).
    #[serde(default)]
    pub pdf: bool,
    /// Lista explícita de camadas (nomes KiCad como `F.Cu`, `Edge.Cuts`).
    /// `None` usa a seleção automática documentada no módulo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<Vec<String>>,
    /// Variante da placa aplicada a BOM/CPL e aos jobs que a suportam.
    #[serde(default)]
    pub variant: String,
    /// Filtro de lado para posição/CPL.
    #[serde(default)]
    pub side: FabSide,
    /// Prefixo dos nomes de arquivo; `None` deriva do nome da placa (ou do
    /// projeto `.teda`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Se verdadeiro, gera um ZIP determinístico (em `zip_path` ou
    /// `<out_dir>/<nome>-fab.zip`).
    #[serde(default)]
    pub zip: bool,
    /// Caminho explícito do ZIP; implica `zip = true` quando presente.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zip_path: Option<PathBuf>,
    /// Normaliza timestamps voláteis dos jobs para `1970-01-01T00:00:00`
    /// (default `true`), tornando manifesto e ZIP determinísticos.
    #[serde(default = "yes")]
    pub normalize_timestamps: bool,
}

fn yes() -> bool {
    true
}

impl Default for FabOptions {
    fn default() -> Self {
        FabOptions {
            gerbers: true,
            drill: true,
            pos: true,
            bom: true,
            cpl: true,
            svg: true,
            pdf: false,
            layers: None,
            variant: String::new(),
            side: FabSide::Both,
            name: None,
            zip: false,
            zip_path: None,
            normalize_timestamps: true,
        }
    }
}

impl FabOptions {
    pub fn new() -> Self {
        Self::default()
    }
}

struct TempGuard(PathBuf);

impl Drop for TempGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_temp_dir(prefix: &str) -> Result<TempGuard, FabError> {
    let dir = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir()
        .map_err(|e| FabError::Io(format!("diretório temporário: {e}")))?;
    // `into_path` desarma a limpeza automática; o TempGuard garante remoção
    // inclusive em erro, inclusive antes de qualquer uso do diretório.
    let path = dir.keep();
    Ok(TempGuard(path))
}

impl TempGuard {
    fn path(&self) -> &Path {
        &self.0
    }
}

fn io_err(path: &Path, err: impl std::fmt::Display) -> FabError {
    FabError::Io(format!("{}: {err}", path.display()))
}

fn absolute_path(path: &Path) -> Result<PathBuf, FabError> {
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    let cwd = std::env::current_dir().map_err(|e| FabError::Io(format!("diretório atual: {e}")))?;
    Ok(cwd.join(path))
}

fn source_label(path: &Path) -> Result<String, FabError> {
    let abs = absolute_path(path)?;
    Ok(abs.to_string_lossy().replace('\\', "/"))
}

fn board_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "board".to_string())
}

fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('.');
    if trimmed.is_empty() {
        "board".to_string()
    } else {
        trimmed.to_string()
    }
}

fn reporter_errors(reporter: &Reporter) -> String {
    let errors: Vec<String> = reporter
        .messages
        .iter()
        .filter(|(severity, _)| *severity == Severity::Error)
        .map(|(_, message)| message.trim().to_string())
        .filter(|message| !message.is_empty())
        .collect();
    if !errors.is_empty() {
        return errors.join("; ");
    }
    reporter
        .messages
        .iter()
        .map(|(_, message)| message.trim().to_string())
        .filter(|message| !message.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

fn validate_options(opts: &FabOptions) -> Result<(), FabError> {
    if !(opts.gerbers || opts.drill || opts.pos || opts.bom || opts.cpl || opts.svg || opts.pdf) {
        return Err(FabError::InvalidArgument(
            "nenhuma saída de fabricação habilitada".into(),
        ));
    }
    if let Some(layers) = &opts.layers {
        if layers.iter().all(|layer| layer.trim().is_empty()) {
            return Err(FabError::InvalidArgument(
                "lista de camadas explícita está vazia".into(),
            ));
        }
    }
    Ok(())
}

/// Exporta o pacote de fabricação de uma placa `.kicad_pcb`.
///
/// Os jobs do engine rodam numa pasta temporária; só depois de todos os
/// artefatos serem gerados, validados e normalizados eles são gravados em
/// `out_dir` (escrita atômica por arquivo). Em erro, nada é gravado em
/// `out_dir` e o temporário é removido.
pub fn export_pcb_fab(
    pcb_path: &Path,
    out_dir: &Path,
    opts: &FabOptions,
) -> Result<FabReport, FabError> {
    validate_options(opts)?;
    let abs_pcb = absolute_path(pcb_path)?;
    if !abs_pcb.is_file() {
        return Err(FabError::Load(format!(
            "placa não encontrada: {}",
            abs_pcb.display()
        )));
    }
    let source = source_label(&abs_pcb)?;
    let src_stem = board_stem(&abs_pcb);
    let prefix_raw = opts
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(src_stem.as_str());
    let prefix = sanitize_name(prefix_raw);

    let temp = make_temp_dir("teda-fab-pcb-")?;
    let run_board = prepare_board_copy(&abs_pcb, &src_stem, &prefix, temp.path())?;
    export_board_inner(&run_board, source, prefix, out_dir, opts)
}

/// Exporta o pacote de fabricação de um projeto `.teda`.
///
/// Extrai `source/` para um temporário (preservando `.kicad_pro`, regras
/// `.kicad_dru` e demais originais), materializa a placa atual via
/// [`current_teda_board_text`] quando `edits/board.json` existe e executa os
/// jobs na placa resultante. Sem placa preservada em `source/`, devolve
/// [`FabError::Teda`].
pub fn export_teda_fab(
    teda_path: &Path,
    out_dir: &Path,
    opts: &FabOptions,
) -> Result<FabReport, FabError> {
    validate_options(opts)?;
    let abs_teda = absolute_path(teda_path)?;
    if !abs_teda.is_file() {
        return Err(FabError::Teda(format!(
            "projeto .teda não encontrado: {}",
            abs_teda.display()
        )));
    }
    let source = source_label(&abs_teda)?;
    let project = TedaProject::load(&abs_teda)
        .map_err(|e| FabError::Teda(format!("falha ao carregar '{}': {e}", abs_teda.display())))?;
    let source_rel = teda_board_source_rel(&project).ok_or_else(|| {
        FabError::Teda("projeto .teda não contém placa KiCad preservada em source/".into())
    })?;
    if project.blob(&source_rel).is_none() {
        return Err(FabError::Teda(format!(
            "blob da placa ausente no .teda: {source_rel}"
        )));
    }
    let rel_inside = source_rel.strip_prefix("source/").unwrap_or(&source_rel);
    let rel_path = safe_rel_path(rel_inside).ok_or_else(|| {
        FabError::Teda(format!("caminho de placa inválido no .teda: {source_rel}"))
    })?;

    let temp = make_temp_dir("teda-fab-teda-")?;
    let project_dir = temp.path().join("project");
    materialize_teda_source(&project, &project_dir)
        .map_err(|e| FabError::Teda(format!("falha ao extrair source/: {e}")))?;
    let board_path = project_dir.join(&rel_path);
    if !board_path.is_file() {
        return Err(FabError::Teda(format!(
            "placa extraída não encontrada em {}",
            board_path.display()
        )));
    }
    if project.has_doc(BOARD_EDITS_DOC) {
        let (text, _report) = current_teda_board_text(&project)
            .map_err(|e| FabError::Teda(format!("falha ao materializar a placa editada: {e}")))?;
        fs::write(&board_path, text.as_bytes()).map_err(|e| io_err(&board_path, e))?;
    }

    let src_stem = board_stem(&board_path);
    let project_name = project.name().trim().to_string();
    let default_name = if project_name.is_empty() {
        src_stem.clone()
    } else {
        project_name
    };
    let prefix_raw = opts
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(default_name.as_str());
    let prefix = sanitize_name(prefix_raw);
    let run_board = if prefix == src_stem {
        board_path.clone()
    } else {
        copy_board_with_stem(
            &board_path,
            &src_stem,
            &prefix,
            board_path.parent().unwrap_or(&project_dir),
        )?
    };
    export_board_inner(&run_board, source, prefix, out_dir, opts)
}

fn safe_rel_path(rel: &str) -> Option<PathBuf> {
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

fn prepare_board_copy(
    src: &Path,
    src_stem: &str,
    prefix: &str,
    temp_root: &Path,
) -> Result<PathBuf, FabError> {
    // Sempre copia a placa (e arquivos irmãos do projeto) para o temporário:
    // o engine cria `.kicad_prl` ao carregar o projeto e não devemos escrever
    // nada ao lado do arquivo de origem.
    let dir = temp_root.join("project");
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
    copy_board_with_stem(src, src_stem, prefix, &dir)
}

fn copy_board_with_stem(
    src: &Path,
    src_stem: &str,
    prefix: &str,
    dest_dir: &Path,
) -> Result<PathBuf, FabError> {
    fs::create_dir_all(dest_dir).map_err(|e| io_err(dest_dir, e))?;
    let dest = dest_dir.join(format!("{prefix}.kicad_pcb"));
    fs::copy(src, &dest).map_err(|e| io_err(src, e))?;
    let Some(parent) = src.parent() else {
        return Ok(dest);
    };
    for entry in fs::read_dir(parent).map_err(|e| io_err(parent, e))? {
        let entry = entry.map_err(|e| io_err(parent, e))?;
        let path = entry.path();
        if path == src || path.extension().is_none() {
            continue;
        }
        if path.file_stem().map(|stem| stem.to_string_lossy()) != Some(src_stem.into()) {
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .map(|ext| ext.to_string_lossy().into_owned())
            .unwrap_or_default();
        if ext == "kicad_pcb" {
            continue;
        }
        let target = dest_dir.join(format!("{prefix}.{ext}"));
        fs::copy(&path, &target).map_err(|e| io_err(&path, e))?;
    }
    Ok(dest)
}

fn natural_cmp(a: &str, b: &str) -> Ordering {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let (mut i, mut j) = (0usize, 0usize);
    while i < ac.len() && j < bc.len() {
        let ca = ac[i];
        let cb = bc[j];
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let si = i;
            while i < ac.len() && ac[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < bc.len() && bc[j].is_ascii_digit() {
                j += 1;
            }
            let da: String = ac[si..i].iter().collect();
            let db: String = bc[sj..j].iter().collect();
            let da = da.trim_start_matches('0');
            let db = db.trim_start_matches('0');
            let ord = da.len().cmp(&db.len()).then_with(|| da.cmp(db));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            if ca != cb {
                return ca.cmp(&cb);
            }
            i += 1;
            j += 1;
        }
    }
    i.cmp(&j).then_with(|| a.cmp(b))
}

fn csv_field(value: &str) -> String {
    if value.contains(',')
        || value.contains('"')
        || value.contains('\n')
        || value.contains('\r')
        || value.starts_with(' ')
        || value.ends_with(' ')
    {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn footprint_reference(footprint: &Footprint, variant: &str) -> String {
    let reference = kelvin_engine::font::strings::unescape_string(
        &footprint.field_value_for_variant(variant, "Reference"),
    );
    if reference.trim().is_empty() {
        footprint.reference().to_string()
    } else {
        reference
    }
}

fn footprint_value(footprint: &Footprint, variant: &str) -> String {
    kelvin_engine::font::strings::unescape_string(
        &footprint.field_value_for_variant(variant, "Value"),
    )
}

fn layer_label(footprint: &Footprint) -> &'static str {
    if footprint.layer == B_CU {
        "bottom"
    } else {
        "top"
    }
}

/// Gera a BOM CSV determinística (ver documentação do módulo).
pub fn build_bom_csv(board: &Board, variant: &str) -> String {
    struct Group {
        references: Vec<String>,
        value: String,
        footprint: String,
        layer: &'static str,
        dnp: bool,
    }
    let mut groups: Vec<Group> = Vec::new();
    for footprint in board.footprints.iter() {
        if footprint.excluded_from_bom_for_variant(variant) {
            continue;
        }
        let reference = footprint_reference(footprint, variant);
        let value = footprint_value(footprint, variant);
        let package = footprint.fpid.item.clone();
        let layer = layer_label(footprint);
        let dnp = footprint.dnp_for_variant(variant);
        if let Some(group) = groups.iter_mut().find(|group| {
            group.value == value
                && group.footprint == package
                && group.layer == layer
                && group.dnp == dnp
        }) {
            group.references.push(reference);
        } else {
            groups.push(Group {
                references: vec![reference],
                value,
                footprint: package,
                layer,
                dnp,
            });
        }
    }
    for group in &mut groups {
        group
            .references
            .sort_by(|a, b| natural_cmp(a, b).then_with(|| a.cmp(b)));
    }
    groups.sort_by(|a, b| {
        natural_cmp(&a.references[0], &b.references[0])
            .then_with(|| a.value.cmp(&b.value))
            .then_with(|| a.footprint.cmp(&b.footprint))
            .then_with(|| a.layer.cmp(b.layer))
            .then_with(|| a.dnp.cmp(&b.dnp))
    });
    let mut out = String::from("Reference,Value,Footprint,Layer,Quantity,DNP\n");
    for group in groups {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{}",
            csv_field(&group.references.join(", ")),
            csv_field(&group.value),
            csv_field(&group.footprint),
            group.layer,
            group.references.len(),
            if group.dnp { "yes" } else { "no" }
        );
    }
    out
}

fn format_mm_from_nm(nm: i64) -> String {
    let sign = if nm < 0 { "-" } else { "" };
    let abs = nm.unsigned_abs();
    let whole = abs / 1_000_000;
    let frac = abs % 1_000_000;
    if frac == 0 {
        format!("{sign}{whole}")
    } else {
        let frac = format!("{frac:06}");
        let frac = frac.trim_end_matches('0');
        format!("{sign}{whole}.{frac}")
    }
}

fn format_float_trim(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let mut text = format!("{value:.decimals$}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    if text == "-0" {
        "0".to_string()
    } else {
        text
    }
}

/// Gera o CPL CSV determinístico (ver documentação do módulo).
pub fn build_cpl_csv(board: &Board, side: FabSide, variant: &str) -> String {
    struct Row {
        reference: String,
        value: String,
        package: String,
        x_nm: i64,
        y_nm: i64,
        rotation: f64,
        layer: &'static str,
    }
    let mut rows: Vec<Row> = Vec::new();
    for footprint in board.footprints.iter() {
        if footprint.dnp_for_variant(variant)
            || footprint.excluded_from_pos_files_for_variant(variant)
            || footprint.excluded_from_bom_for_variant(variant)
            || footprint.pads.is_empty()
        {
            continue;
        }
        let bottom = footprint.layer == B_CU;
        if (side == FabSide::Front && bottom) || (side == FabSide::Back && !bottom) {
            continue;
        }
        rows.push(Row {
            reference: footprint_reference(footprint, variant),
            value: footprint_value(footprint, variant),
            package: footprint.fpid.item.clone(),
            x_nm: i64::from(footprint.pos.x),
            y_nm: -i64::from(footprint.pos.y),
            rotation: footprint.orient.degrees(),
            layer: layer_label(footprint),
        });
    }
    rows.sort_by(|a, b| {
        natural_cmp(&a.reference, &b.reference)
            .then_with(|| a.layer.cmp(b.layer))
            .then_with(|| a.package.cmp(&b.package))
    });
    let mut out = String::from("Reference,Value,Package,PosX(mm),PosY(mm),Rot,Layer\n");
    for row in rows {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{}",
            csv_field(&row.reference),
            csv_field(&row.value),
            csv_field(&row.package),
            format_mm_from_nm(row.x_nm),
            format_mm_from_nm(row.y_nm),
            format_float_trim(row.rotation, 4),
            row.layer
        );
    }
    out
}

fn layer_named(board: &Board, name: &str) -> Option<PcbLayerId> {
    (0..PCB_LAYER_ID_COUNT).map(PcbLayerId).find(|layer| {
        layer.name() == name || layer.standard_name() == name || board.layer_name(*layer) == name
    })
}

fn auto_gerber_layers(board: &Board) -> Vec<PcbLayerId> {
    let enabled = board.enabled_layers;
    let mut layers: Vec<PcbLayerId> = enabled.cu_stack();
    if layers.is_empty() {
        layers.extend([F_CU, B_CU]);
    }
    for layer in [
        F_PASTE, B_PASTE, F_SILKS, B_SILKS, F_MASK, B_MASK, EDGE_CUTS,
    ] {
        if enabled.contains(layer) && !layers.contains(&layer) {
            layers.push(layer);
        }
    }
    layers
}

fn auto_svg_layers(board: &Board) -> Vec<PcbLayerId> {
    let enabled = board.enabled_layers;
    let mut layers: Vec<PcbLayerId> = enabled.cu_stack();
    if layers.is_empty() {
        layers.extend([F_CU, B_CU]);
    }
    for layer in [F_SILKS, B_SILKS, EDGE_CUTS] {
        if enabled.contains(layer) && !layers.contains(&layer) {
            layers.push(layer);
        }
    }
    layers
}

fn resolve_requested_layers(
    board: &Board,
    requested: &[String],
) -> Result<Vec<PcbLayerId>, FabError> {
    let mut layers = Vec::new();
    for item in requested {
        for token in item.split(',') {
            let token = token.trim();
            if token.is_empty() {
                continue;
            }
            let Some(layer) = layer_named(board, token) else {
                return Err(FabError::InvalidArgument(format!(
                    "camada desconhecida: {token:?} (use nomes KiCad como F.Cu, F.SilkS, Edge.Cuts)"
                )));
            };
            if !board.enabled_layers.contains(layer) {
                return Err(FabError::InvalidArgument(format!(
                    "camada solicitada não está habilitada na placa: {token}"
                )));
            }
            if !layers.contains(&layer) {
                layers.push(layer);
            }
        }
    }
    if layers.is_empty() {
        return Err(FabError::InvalidArgument(
            "nenhuma camada válida informada".into(),
        ));
    }
    Ok(layers)
}

fn layer_list(layers: &[PcbLayerId]) -> String {
    layers
        .iter()
        .map(|layer| layer.name())
        .collect::<Vec<_>>()
        .join(",")
}

fn with_slash(path: &Path) -> String {
    let mut text = path.to_string_lossy().into_owned();
    if !text.ends_with('/') && !text.ends_with('\\') {
        text.push('/');
    }
    text
}

fn run_job_checked(job: &Job, what: &str) -> Result<(), FabError> {
    let outcome = kelvin_engine::pcb::export::jobs::run(job)
        .or_else(|| kelvin_engine::pcb::plot::jobs::run(job))
        .ok_or_else(|| FabError::Engine(format!("sem runner do engine para o job {what}")))?;
    if outcome.code != 0 {
        let messages = reporter_errors(&outcome.reporter);
        return Err(FabError::Engine(format!(
            "job {what} falhou (código {}): {}",
            outcome.code,
            if messages.is_empty() {
                "sem mensagem do engine".to_string()
            } else {
                messages
            }
        )));
    }
    Ok(())
}

fn load_board_cached(board_path: &Path, cache: &BoardCache) -> Result<Board, FabError> {
    let text = board_path.to_string_lossy();
    let mut reporter = Reporter::default();
    let loaded = get_board_in(Some(cache), &text, &mut reporter);
    match loaded {
        Some((board, _file)) => Ok(board),
        None => Err(FabError::Load(format!(
            "não foi possível carregar '{}': {}",
            board_path.display(),
            reporter_errors(&reporter)
        ))),
    }
}

struct Staged {
    path: String,
    bytes: Vec<u8>,
    kind: FabFileKind,
}

fn read_staged(path: &Path, name: &str, kind: FabFileKind) -> Result<Staged, FabError> {
    let bytes = fs::read(path).map_err(|e| io_err(path, e))?;
    if bytes.is_empty() {
        return Err(FabError::Export(format!("arquivo gerado vazio: {name}")));
    }
    Ok(Staged {
        path: name.to_string(),
        bytes,
        kind,
    })
}

fn collect_directory(
    dir: &Path,
    kind_for: impl Fn(&str) -> FabFileKind,
    validate: impl Fn(&str, &[u8]) -> Result<(), FabError>,
) -> Result<Vec<Staged>, FabError> {
    let mut entries: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| io_err(dir, e))? {
        let entry = entry.map_err(|e| io_err(dir, e))?;
        let path = entry.path();
        if path.is_file() {
            entries.push(path);
        }
    }
    entries.sort();
    if entries.is_empty() {
        return Err(FabError::Export(format!(
            "nenhum arquivo foi gerado em {}",
            dir.display()
        )));
    }
    let mut out = Vec::new();
    for path in entries {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let kind = kind_for(&name);
        let staged = read_staged(&path, &name, kind)?;
        validate(&name, &staged.bytes)?;
        out.push(staged);
    }
    Ok(out)
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn validate_gerber_file(name: &str, bytes: &[u8]) -> Result<(), FabError> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".gbrjob") {
        serde_json::from_slice::<serde_json::Value>(bytes)
            .map_err(|e| FabError::Export(format!("{name}: gbrjob inválido: {e}")))?;
        return Ok(());
    }
    if !contains_bytes(bytes, b"%FSLAX") || !contains_bytes(bytes, b"%MO") {
        return Err(FabError::Export(format!(
            "{name}: Gerber sem cabeçalho %FSLAX/%MO reconhecível"
        )));
    }
    if !contains_bytes(bytes, b"M02*") {
        return Err(FabError::Export(format!(
            "{name}: Gerber sem terminação M02*"
        )));
    }
    Ok(())
}

fn validate_drill_file(name: &str, bytes: &[u8]) -> Result<(), FabError> {
    if !contains_bytes(bytes, b"M48") {
        return Err(FabError::Export(format!(
            "{name}: Excellon sem cabeçalho M48"
        )));
    }
    Ok(())
}

fn normalize_timestamps(bytes: &[u8]) -> (Vec<u8>, bool) {
    fn digits(data: &[u8], at: usize, count: usize) -> bool {
        match at.checked_add(count) {
            Some(end) if end <= data.len() => data[at..end].iter().all(|b| b.is_ascii_digit()),
            _ => false,
        }
    }
    fn match_iso(data: &[u8], i: usize) -> bool {
        i + 19 <= data.len()
            && digits(data, i, 4)
            && data[i + 4] == b'-'
            && digits(data, i + 5, 2)
            && data[i + 7] == b'-'
            && digits(data, i + 8, 2)
            && (data[i + 10] == b'T' || data[i + 10] == b' ')
            && digits(data, i + 11, 2)
            && data[i + 13] == b':'
            && digits(data, i + 14, 2)
            && data[i + 16] == b':'
            && digits(data, i + 17, 2)
    }
    fn match_pdf_colon(data: &[u8], i: usize) -> bool {
        i + 21 <= data.len()
            && data[i] == b'D'
            && data[i + 1] == b':'
            && digits(data, i + 2, 4)
            && data[i + 6] == b':'
            && digits(data, i + 7, 2)
            && data[i + 9] == b':'
            && digits(data, i + 10, 2)
            && data[i + 12] == b':'
            && digits(data, i + 13, 2)
            && data[i + 15] == b':'
            && digits(data, i + 16, 2)
            && data[i + 18] == b':'
            && digits(data, i + 19, 2)
    }
    fn match_pdf_compact(data: &[u8], i: usize) -> bool {
        i + 16 <= data.len() && data[i] == b'D' && data[i + 1] == b':' && digits(data, i + 2, 14)
    }

    let mut out = bytes.to_vec();
    let mut changed = false;
    let mut i = 0usize;
    while i < out.len() {
        if match_iso(&out, i) {
            let replacement = if out[i + 10] == b' ' {
                &b"1970-01-01 00:00:00"[..]
            } else {
                &b"1970-01-01T00:00:00"[..]
            };
            if out[i..i + 19] != replacement[..] {
                out[i..i + 19].copy_from_slice(replacement);
                changed = true;
            }
            i += 19;
            continue;
        }
        if out[i] == b'D' && i + 1 < out.len() && out[i + 1] == b':' {
            if match_pdf_colon(&out, i) {
                if out[i + 2..i + 21] != b"1970:01:01:00:00:00"[..] {
                    out[i + 2..i + 21].copy_from_slice(b"1970:01:01:00:00:00");
                    changed = true;
                }
                i += 21;
                continue;
            }
            if match_pdf_compact(&out, i) {
                if out[i + 2..i + 16] != b"19700101000000"[..] {
                    out[i + 2..i + 16].copy_from_slice(b"19700101000000");
                    changed = true;
                }
                i += 16;
                continue;
            }
        }
        i += 1;
    }
    (out, changed)
}

fn commit_files(out_dir: &Path, files: &[(String, Vec<u8>)]) -> Result<(), FabError> {
    fs::create_dir_all(out_dir).map_err(|e| io_err(out_dir, e))?;
    let pid = std::process::id();
    let mut temps: Vec<PathBuf> = Vec::with_capacity(files.len());
    for (index, (name, bytes)) in files.iter().enumerate() {
        if name.contains('/') || name.contains('\\') || name == "." || name == ".." {
            return Err(FabError::Export(format!(
                "nome de arquivo inválido no pacote: {name:?}"
            )));
        }
        let tmp = out_dir.join(format!(".{name}.tmp-{pid}-{index}"));
        if let Err(e) = fs::write(&tmp, bytes) {
            for old in &temps {
                let _ = fs::remove_file(old);
            }
            let _ = fs::remove_file(&tmp);
            return Err(io_err(&tmp, e));
        }
        temps.push(tmp);
    }
    let mut renamed: Vec<PathBuf> = Vec::new();
    for ((name, _), tmp) in files.iter().zip(temps.iter()) {
        let dest = out_dir.join(name);
        if let Err(e) = fs::rename(tmp, &dest) {
            for pending in &temps {
                let _ = fs::remove_file(pending);
            }
            for old in &renamed {
                let _ = fs::remove_file(old);
            }
            return Err(io_err(&dest, e));
        }
        renamed.push(tmp.clone());
    }
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), FabError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, e))?;
        }
    }
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "out".to_string());
    let tmp = path.with_file_name(format!(".{file_name}.tmp-{}", std::process::id()));
    if let Err(e) = fs::write(&tmp, bytes) {
        let _ = fs::remove_file(&tmp);
        return Err(io_err(&tmp, e));
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(io_err(path, e));
    }
    Ok(())
}

fn export_board_inner(
    board_path: &Path,
    source: String,
    prefix: String,
    out_dir: &Path,
    opts: &FabOptions,
) -> Result<FabReport, FabError> {
    let cache = BoardCache::default();
    let board = load_board_cached(board_path, &cache)?;
    let board_str = board_path.to_string_lossy().into_owned();

    let explicit_layers = match &opts.layers {
        Some(requested) => Some(resolve_requested_layers(&board, requested)?),
        None => None,
    };
    let gerber_layers = explicit_layers
        .clone()
        .unwrap_or_else(|| auto_gerber_layers(&board));
    let svg_layers = explicit_layers
        .clone()
        .unwrap_or_else(|| auto_svg_layers(&board));
    if gerber_layers.is_empty() && opts.gerbers {
        return Err(FabError::InvalidArgument(
            "nenhuma camada disponível para Gerber".into(),
        ));
    }

    let temp = make_temp_dir("teda-fab-stage-")?;
    let stage = temp.path();
    let mut staged: Vec<Staged> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    if opts.gerbers {
        let dir = stage.join("gerbers");
        fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
        let mut job = ExportPcbGerbers::default();
        job.base.board_cache = Some(cache.clone());
        job.base.set_configured_output_path(&with_slash(&dir));
        job.plot.filename = board_str.clone();
        job.plot.arg_layers = Some(layer_list(&gerber_layers));
        job.plot.arg_common_layers = Some(String::new());
        job.plot.variant = opts.variant.clone();
        job.plot.plot_footprint_values = true;
        job.plot.plot_ref_des = true;
        job.plot.plot_drawing_sheet = false;
        job.plot.sketch_pads_on_fab_layers = false;
        job.plot.hide_dnp_fps_on_fab_layers = false;
        job.plot.sketch_dnp_fps_on_fab_layers = false;
        job.plot.crossout_dnp_fps_on_fab_layers = false;
        job.plot.subtract_solder_mask_from_silk = false;
        job.plot.use_drill_origin = false;
        job.plot.check_zones_before_plot = false;
        job.gerber.disable_aperture_macros = false;
        job.gerber.include_netlist_attributes = true;
        job.gerber.use_x2_format = true;
        job.gerber.use_protel_file_extension = true;
        job.gerber.precision = 6;
        job.create_jobs_file = true;
        run_job_checked(&Job::ExportPcbGerbers(job), "gerbers")?;
        let kind_for = |name: &str| {
            if name.to_ascii_lowercase().ends_with(".gbrjob") {
                FabFileKind::Other
            } else {
                FabFileKind::Gerber
            }
        };
        let files = collect_directory(&dir, kind_for, validate_gerber_file)?;
        if !files.iter().any(|file| file.kind == FabFileKind::Gerber) {
            return Err(FabError::Export(
                "o job de Gerbers não gerou nenhum arquivo Gerber".into(),
            ));
        }
        staged.extend(files);
    }

    if opts.drill {
        let dir = stage.join("drill");
        fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
        let mut job = ExportPcbDrill::default();
        job.base.board_cache = Some(cache.clone());
        job.filename = board_str.clone();
        job.base.set_configured_output_path(&with_slash(&dir));
        job.format = DrillFormat::Excellon;
        job.drill_units = DrillUnits::Mm;
        job.zero_format = ZerosFormat::Decimal;
        job.drill_origin = DrillOrigin::Abs;
        job.excellon_oval_drill_route = false;
        job.excellon_mirror_y = false;
        job.excellon_minimal_header = false;
        job.excellon_combine_pth_npth = true;
        job.generate_map = false;
        job.generate_report = false;
        job.generate_tenting = false;
        job.gerber_precision = 6;
        run_job_checked(&Job::ExportPcbDrill(job), "drill")?;
        let files = collect_directory(&dir, |_| FabFileKind::Drill, validate_drill_file)?;
        staged.extend(files);
    }

    if opts.pos {
        let dir = stage.join("pos");
        fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
        let pos_name = format!("{prefix}-pos.csv");
        let path = dir.join(&pos_name);
        let mut job = ExportPcbPos::default();
        job.base.board_cache = Some(cache.clone());
        job.filename = board_str.clone();
        job.base.set_configured_output_path(&path.to_string_lossy());
        job.format = PosFormat::Csv;
        job.units = PosUnits::Mm;
        job.side = opts.side.pos_side();
        job.single_file = true;
        job.naked_filename = true;
        job.smd_only = false;
        job.exclude_dnp = true;
        job.exclude_bom = true;
        job.exclude_footprints_with_th = false;
        job.use_drill_place_file_origin = false;
        job.negate_bottom_x = false;
        job.variant = opts.variant.clone();
        run_job_checked(&Job::ExportPcbPos(job), "pos")?;
        let file = read_staged(&path, &pos_name, FabFileKind::Pos)?;
        if !file
            .bytes
            .starts_with(b"Ref,Val,Package,PosX,PosY,Rot,Side")
        {
            return Err(FabError::Export(format!(
                "{pos_name}: cabeçalho inesperado no arquivo de posição"
            )));
        }
        staged.push(file);
    }

    if opts.svg {
        let dir = stage.join("plot");
        fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
        let svg_name = format!("{prefix}.svg");
        let path = dir.join(&svg_name);
        let mut job = ExportPcbSvg::default();
        job.base.board_cache = Some(cache.clone());
        job.plot.filename = board_str.clone();
        job.base.set_configured_output_path(&path.to_string_lossy());
        job.plot.arg_layers = Some(layer_list(&svg_layers));
        job.plot.arg_common_layers = Some(String::new());
        job.plot.variant = opts.variant.clone();
        job.plot.plot_drawing_sheet = false;
        job.plot.plot_ref_des = true;
        job.plot.plot_footprint_values = true;
        job.plot.sketch_pads_on_fab_layers = false;
        job.plot.hide_dnp_fps_on_fab_layers = false;
        job.plot.sketch_dnp_fps_on_fab_layers = false;
        job.plot.crossout_dnp_fps_on_fab_layers = false;
        job.plot.subtract_solder_mask_from_silk = false;
        job.plot.use_drill_origin = false;
        job.plot.check_zones_before_plot = false;
        job.fit_page_to_board = true;
        job.gen_mode = SvgGenMode::Single;
        job.scale = 1.0;
        run_job_checked(&Job::ExportPcbSvg(job), "svg")?;
        let file = read_staged(&path, &svg_name, FabFileKind::Svg)?;
        if !contains_bytes(&file.bytes, b"<svg") || !contains_bytes(&file.bytes, b"</svg>") {
            return Err(FabError::Export(format!(
                "{svg_name}: SVG gerado não contém <svg>...</svg>"
            )));
        }
        staged.push(file);
    }

    if opts.pdf {
        let dir = stage.join("plot");
        fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
        let pdf_name = format!("{prefix}.pdf");
        let path = dir.join(&pdf_name);
        let mut job = ExportPcbPdf::default();
        job.base.board_cache = Some(cache.clone());
        job.plot.filename = board_str.clone();
        job.base.set_configured_output_path(&path.to_string_lossy());
        job.plot.arg_layers = Some(layer_list(&svg_layers));
        job.plot.arg_common_layers = Some(String::new());
        job.plot.variant = opts.variant.clone();
        job.plot.plot_drawing_sheet = false;
        job.plot.plot_ref_des = true;
        job.plot.plot_footprint_values = true;
        job.plot.sketch_pads_on_fab_layers = false;
        job.plot.hide_dnp_fps_on_fab_layers = false;
        job.plot.sketch_dnp_fps_on_fab_layers = false;
        job.plot.crossout_dnp_fps_on_fab_layers = false;
        job.plot.subtract_solder_mask_from_silk = false;
        job.plot.use_drill_origin = false;
        job.plot.check_zones_before_plot = false;
        job.pdf_front_fp_property_popups = false;
        job.pdf_back_fp_property_popups = false;
        job.pdf_gen_mode = PdfGenMode::AllLayersOneFile;
        job.pdf_metadata = true;
        run_job_checked(&Job::ExportPcbPdf(job), "pdf")?;
        let file = read_staged(&path, &pdf_name, FabFileKind::Pdf)?;
        if !file.bytes.starts_with(b"%PDF-") {
            return Err(FabError::Export(format!(
                "{pdf_name}: PDF gerado não começa com %PDF-"
            )));
        }
        staged.push(file);
    }

    if opts.bom {
        let name = format!("{prefix}-bom.csv");
        let bytes = build_bom_csv(&board, &opts.variant).into_bytes();
        if bytes.is_empty() {
            return Err(FabError::Export(format!("{name}: BOM vazia")));
        }
        staged.push(Staged {
            path: name,
            bytes,
            kind: FabFileKind::Bom,
        });
    }

    if opts.cpl {
        let name = format!("{prefix}-cpl.csv");
        let bytes = build_cpl_csv(&board, opts.side, &opts.variant).into_bytes();
        if bytes.is_empty() {
            return Err(FabError::Export(format!("{name}: CPL vazio")));
        }
        staged.push(Staged {
            path: name,
            bytes,
            kind: FabFileKind::Cpl,
        });
    }

    staged.sort_by(|a, b| a.path.cmp(&b.path));
    for pair in staged.windows(2) {
        if pair[0].path == pair[1].path {
            return Err(FabError::Export(format!(
                "nome de artefato duplicado: {}",
                pair[0].path
            )));
        }
    }

    let mut normalized_any = false;
    if opts.normalize_timestamps {
        for file in &mut staged {
            let (normalized, changed) = normalize_timestamps(&file.bytes);
            if changed {
                normalized_any = true;
                file.bytes = normalized;
            }
        }
    }

    let files: Vec<FabFile> = staged
        .iter()
        .map(|file| FabFile {
            path: file.path.clone(),
            bytes: file.bytes.len(),
            sha256: techne_teda::sha256_hex(&file.bytes),
            kind: file.kind,
        })
        .collect();
    let manifest = FabManifest {
        schema: FAB_SCHEMA.to_string(),
        source: source.clone(),
        files: files.clone(),
    };
    let manifest_bytes = techne_teda::canonical_json(&manifest)
        .map_err(|e| FabError::Export(format!("manifesto: {e}")))?;
    let manifest_sha256 = techne_teda::sha256_hex(&manifest_bytes);

    notes.push(format!(
        "manifesto canônico {MANIFEST_NAME} (schema {FAB_SCHEMA}) gerado com {} arquivo(s)",
        files.len()
    ));
    if opts.normalize_timestamps {
        if normalized_any {
            notes.push(
                "timestamps de criação do engine normalizados para 1970-01-01T00:00:00 para determinismo".into(),
            );
        }
    } else {
        notes.push(
            "normalize_timestamps=false: timestamps do engine preservados; hashes/ZIP podem variar entre execuções".into(),
        );
    }
    if opts.bom || opts.cpl {
        notes.push(
            "BOM: Reference,Value,Footprint,Layer,Quantity,DNP (DNP=yes mantido; exclude_from_bom omitido)".into(),
        );
        notes.push(
            "CPL: Reference,Value,Package,PosX(mm),PosY(mm),Rot,Layer (DNP/exclude_from_pos_files/exclude_from_bom e pegadas sem pads excluídos)".into(),
        );
    }
    if !opts.variant.trim().is_empty() {
        notes.push(format!("variante aplicada: {}", opts.variant));
    }
    if !opts.pdf {
        notes.push("PDF desabilitado por padrão (habilite com opts.pdf/--pdf)".into());
    }

    let mut commit: Vec<(String, Vec<u8>)> = staged
        .into_iter()
        .map(|file| (file.path, file.bytes))
        .collect();
    commit.push((MANIFEST_NAME.to_string(), manifest_bytes.clone()));
    commit.sort_by(|a, b| a.0.cmp(&b.0));
    commit_files(out_dir, &commit)?;

    let mut zip_out: Option<String> = None;
    if opts.zip || opts.zip_path.is_some() {
        let zip_path = match &opts.zip_path {
            Some(path) => path.clone(),
            None => out_dir.join(format!("{prefix}-fab.zip")),
        };
        let refs: Vec<(String, &[u8])> = commit
            .iter()
            .map(|(name, bytes)| (name.clone(), bytes.as_slice()))
            .collect();
        let zip_bytes = techne_core::board::zip::write(&refs);
        write_atomic(&zip_path, &zip_bytes)?;
        zip_out = Some(zip_path.to_string_lossy().into_owned());
        notes.push(format!(
            "ZIP determinístico (stored, sem timestamp) com {} entrada(s), incluindo {MANIFEST_NAME}",
            commit.len()
        ));
    }

    Ok(FabReport {
        schema: FAB_SCHEMA.to_string(),
        source,
        files,
        manifest_sha256: Some(manifest_sha256),
        zip: zip_out,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normaliza_timestamps_iso_drill_svg_e_pdf() {
        let src = b"%TF.CreationDate,2026-12-25T16:18:20+00:00*%\n; DRILL date 2026-12-25T16:18:20\n<title>date 2026-12-25T16:18:20</title>\n%PDF /CreationDate (D:2026:12:25:16:18:20)";
        let (out, changed) = normalize_timestamps(src);
        assert!(changed);
        let text = String::from_utf8(out.clone()).unwrap();
        assert!(text.contains("%TF.CreationDate,1970-01-01T00:00:00+00:00*%"));
        assert!(text.contains("; DRILL date 1970-01-01T00:00:00"));
        assert!(text.contains("<title>date 1970-01-01T00:00:00</title>"));
        assert!(text.contains("/CreationDate (D:1970:01:01:00:00:00)"));
        assert!(!text.contains("2026"));
        let (out2, changed2) = normalize_timestamps(&out);
        assert!(!changed2);
        assert_eq!(out, out2);
    }

    #[test]
    fn normaliza_data_com_espaco_do_gerber() {
        let (out, changed) = normalize_timestamps(
            b"G04 Created by KiCad (10.0.8-kelvin) date 2026-12-25 16:18:20*\n",
        );
        assert!(changed);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "G04 Created by KiCad (10.0.8-kelvin) date 1970-01-01 00:00:00*\n"
        );
    }

    #[test]
    fn ordenacao_natural_de_referencias() {
        assert_eq!(natural_cmp("R2", "R10"), Ordering::Less);
        assert_eq!(natural_cmp("R10", "R2"), Ordering::Greater);
        assert_eq!(natural_cmp("R1", "R1"), Ordering::Equal);
        assert_eq!(natural_cmp("C1", "R1"), Ordering::Less);
    }

    #[test]
    fn csv_quoting_e_mm() {
        assert_eq!(csv_field("10k"), "10k");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("a\"b"), "\"a\"\"b\"");
        assert_eq!(format_mm_from_nm(44_125_000), "44.125");
        assert_eq!(format_mm_from_nm(-65_550_000), "-65.55");
        assert_eq!(format_mm_from_nm(0), "0");
    }
}
