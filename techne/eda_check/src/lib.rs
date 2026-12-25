//! Verificação DRC/ERC estruturada do Techne EDA sobre o engine Kelvin.
//!
//! A placa é carregada e verificada pelo mesmo caminho do comando
//! `kelvin pcb drc` (regras implícitas do board + `.kicad_dru`, conectividade,
//! exclusões do projeto e notas de leitura incompleta). O ERC usa o mesmo
//! carregamento de hierarquia e regras do `kelvin sch erc`.
//!
//! O relatório é determinístico: as violações são ordenadas por
//! severidade, regra, posição, mensagem e referências, e recebem índices
//! 1-based estáveis.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use kelvin_engine::geom::V2;
use kelvin_engine::jobs::{RPT_SEVERITY_ERROR, RPT_SEVERITY_WARNING};
use kelvin_engine::kicad11::incomplete_check;
use kelvin_engine::kiid::Kiid;
use kelvin_engine::libeval::drc_rule::Severity as RuleSeverity;
use kelvin_engine::libeval::units::{EdaUnits, PCB_IU_SCALE};
use kelvin_engine::pcb::drc::code::DrcCode;
use kelvin_engine::pcb::drc::describe::item_position;
use kelvin_engine::pcb::drc::job::{board_drawing_sheet, DrcBoard};
use kelvin_engine::pcb::drc::provider::RunOptions;
use kelvin_engine::pcb::drc::report::{
    effective_exclusions, resolve_exclusions, MarkerLayer, Providers, Violation,
};
use kelvin_engine::pcb::drc::run::run_tests;
use kelvin_engine::pcb::export::{Reporter, Severity as ReporterSeverity};
use kelvin_engine::pcb::expr::item::ItemId;
use kelvin_engine::pcb::layer::F_CU;
use kelvin_engine::properties::units::to_user_unit;
use kelvin_engine::sch::eeschema_helpers::load_schematic;
use kelvin_engine::sch::erc;
use kelvin_engine::sch::erc::describe::Units as ErcUnits;
use kelvin_engine::sch::erc::item::severity_name as erc_severity_name;
use kelvin_engine::sch::erc::settings::ErcSettings;
use kelvin_engine::sch::field::FieldId;
use kelvin_engine::sch::netlist::{with_loaded, Netlist};
use kelvin_engine::sch::screen::SchItem;
use techne_teda::{TedaError, TedaProject};

pub const SCHEMA: &str = "techne.eda.check/1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckKind {
    Drc,
    Erc,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CheckViolation {
    pub index: usize,
    pub rule: String,
    pub severity: String,
    pub message: String,
    pub at_mm: Option<[f64; 2]>,
    pub refs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CheckReport {
    pub schema: String,
    pub kind: CheckKind,
    pub source: String,
    pub violations: Vec<CheckViolation>,
    pub counts_by_rule: BTreeMap<String, usize>,
    pub errors: usize,
    pub warnings: usize,
    pub unconnected: usize,
    pub elapsed_ms: f64,
    pub notes: Vec<String>,
}

#[derive(Debug)]
pub enum CheckError {
    Io(String),
    Teda(String),
    Load(String),
    Unsupported(String),
    Engine(String),
}

impl std::fmt::Display for CheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckError::Io(e) => write!(f, "erro de E/S: {e}"),
            CheckError::Teda(e) => write!(f, "erro no .teda: {e}"),
            CheckError::Load(e) => write!(f, "não foi possível carregar o arquivo: {e}"),
            CheckError::Unsupported(e) => write!(f, "verificação não suportada: {e}"),
            CheckError::Engine(e) => write!(f, "erro do engine Kelvin: {e}"),
        }
    }
}

impl std::error::Error for CheckError {}

/// DRC de uma placa `.kicad_pcb` com conectividade, usando o caminho do
/// `kelvin pcb drc` (severidades padrão `error` e `warning`).
pub fn check_pcb(path: &Path) -> Result<CheckReport, CheckError> {
    let started = Instant::now();
    ensure_input_file(path)?;

    let mut drc = DrcBoard::load(path).map_err(CheckError::Load)?;
    let mut reporter = Reporter::default();
    drc.state.drawing_sheet = Some(board_drawing_sheet(
        path,
        &drc.board,
        drc.project.as_ref(),
        &mut reporter,
    ));
    drc.board.synchronize_properties();
    drc.finish_connectivity();

    let expr = drc.expr_board();
    let engine = drc.engine(&expr);
    let exclusions = effective_exclusions(&expr);
    let options = RunOptions {
        units: EdaUnits::Mm,
        report_all_track_errors: false,
        test_footprints: false,
    };
    let mut raw = run_tests(&engine, &expr, &drc.state, options, None);
    resolve_exclusions(&mut raw, &exclusions);
    // Mesmo que `kelvin_engine::pcb::drc::report::note_unread`, que é
    // pub(crate): uma placa KiCad 11 com itens não lidos gera um erro genérico.
    if let Some(message) = incomplete_check(&drc.board.unread()) {
        let mut violation = Violation::new(
            DrcCode::GenericError,
            Vec::new(),
            V2::default(),
            MarkerLayer::Board(F_CU),
        );
        violation.message = message;
        raw.push(violation);
    }

    let severity_bits = RPT_SEVERITY_ERROR | RPT_SEVERITY_WARNING;
    let providers = Providers::new(&raw, &drc.design, severity_bits);

    let mut violations = Vec::new();
    for &i in &providers.markers {
        let violation = &raw[i];
        let mut severity = violation.severity(&drc.design);
        if severity == RuleSeverity::Exclusion {
            severity = drc.design.severity(violation.code);
        }
        violations.push(normalize_pcb_violation(&expr, violation, severity));
    }
    for &i in &providers.ratsnest {
        let violation = &raw[i];
        let severity = drc.design.severity(violation.code);
        violations.push(normalize_pcb_violation(&expr, violation, severity));
    }

    let drc_count = providers.markers.len();
    let unconnected = providers.ratsnest.len();
    let mut notes = Vec::new();
    notes.push(format!(
        "DRC: {drc_count} violações; não-conectados: {unconnected} itens \
         (seção unconnected_items do relatório Kelvin; quando presentes entram \
         em violations com regra unconnected_items); paridade esquemática não \
         executada; severidades incluídas: error, warning."
    ));
    if let Some(note) = kelvin_engine::kicad11::rules_note(&drc.board.kicad11) {
        notes.push(note.to_string());
    }
    for (severity, message) in &reporter.messages {
        if matches!(
            severity,
            ReporterSeverity::Error | ReporterSeverity::Warning
        ) {
            let text = message.trim();
            if !text.is_empty() {
                notes.push(text.to_string());
            }
        }
    }

    Ok(build_report(
        CheckKind::Drc,
        path.display().to_string(),
        violations,
        unconnected,
        notes,
        started,
    ))
}

fn normalize_pcb_violation(
    expr: &kelvin_engine::pcb::expr::ExprBoard<'_>,
    violation: &Violation,
    severity: RuleSeverity,
) -> CheckViolation {
    let mut refs = Vec::new();
    for uuid in &violation.items {
        if *uuid == Kiid::NIL {
            continue;
        }
        let Some(item) = expr.item_by_uuid(uuid) else {
            continue;
        };
        let footprint = match item {
            ItemId::Footprint(index) => Some(index as usize),
            other => other.parent_footprint(),
        };
        if let Some(index) = footprint {
            if let Some(fp) = expr.board.footprints.get(index) {
                let reference = fp.reference().trim();
                if !reference.is_empty() {
                    refs.push(reference.to_string());
                }
            }
        }
    }
    refs.sort();
    refs.dedup();

    // O relatório JSON do Kelvin usa a posição dos itens afetados; o
    // marcador interno (`violation.position`) pode diferir um pouco. Usamos a
    // posição do primeiro item encontrado, como o CLI, com fallback para o
    // marcador quando não há item resolvível.
    let position = violation
        .items
        .iter()
        .filter(|uuid| **uuid != Kiid::NIL)
        .find_map(|uuid| {
            expr.item_by_uuid(uuid)
                .map(|item| item_position(expr, item))
        })
        .unwrap_or(violation.position);

    CheckViolation {
        index: 0,
        rule: violation.code.settings_key().to_string(),
        severity: rule_severity_name(severity).to_string(),
        message: violation.error_message().to_string(),
        at_mm: Some(pcb_position_mm(position)),
        refs,
    }
}

fn rule_severity_name(severity: RuleSeverity) -> &'static str {
    match severity {
        RuleSeverity::Error => "error",
        RuleSeverity::Warning => "warning",
        RuleSeverity::Action => "action",
        RuleSeverity::Info => "info",
        RuleSeverity::Exclusion => "exclusion",
        RuleSeverity::Debug => "debug",
        RuleSeverity::Ignore => "ignore",
        RuleSeverity::Undefined => "undefined",
    }
}

fn pcb_position_mm(position: V2) -> [f64; 2] {
    [
        clean_zero(to_user_unit(
            &PCB_IU_SCALE,
            EdaUnits::Mm,
            f64::from(position.x),
        )),
        clean_zero(to_user_unit(
            &PCB_IU_SCALE,
            EdaUnits::Mm,
            f64::from(position.y),
        )),
    ]
}

/// ERC de um esquemático `.kicad_sch` (com hierarquia e `.kicad_pro` ao lado,
/// quando presentes), usando o mesmo caminho do `kelvin sch erc`.
pub fn check_schematic(path: &Path) -> Result<CheckReport, CheckError> {
    let started = Instant::now();
    ensure_input_file(path)?;

    let loaded = load_schematic(path).map_err(|error| CheckError::Load(error.to_string()))?;
    let mut notes = Vec::new();
    if let Some(note) = loaded.schematic.kicad11_rules_note() {
        notes.push(note.to_string());
    }

    let mut violations = Vec::new();
    with_loaded(&loaded, |netlist| {
        let settings = ErcSettings::from_project(netlist.loaded.project.as_ref());
        let markers = erc::run(netlist, &settings);
        let severity_bits = RPT_SEVERITY_ERROR | RPT_SEVERITY_WARNING;
        let (listed, counts) = erc::report::provider(netlist, &settings, &markers, severity_bits);
        for &index in &listed {
            let marker = &markers[index];
            let severity = erc::report::marker_severity(&settings, marker);
            let mut refs = Vec::new();
            for part in [marker.item.main, marker.item.aux].into_iter().flatten() {
                collect_schematic_refs(netlist, part, &mut refs);
            }
            refs.sort();
            refs.dedup();
            let position = marker.position;
            violations.push(CheckViolation {
                index: 0,
                rule: marker.item.code.key().to_string(),
                severity: erc_severity_name(severity).to_string(),
                message: marker.item.error_message().to_string(),
                at_mm: Some([
                    clean_zero(ErcUnits::Mm.to_user(f64::from(position.x))),
                    clean_zero(ErcUnits::Mm.to_user(f64::from(position.y))),
                ]),
                refs,
            });
        }
        notes.push(format!(
            "ERC: {} violações ({} erros, {} avisos); severidades incluídas: \
             error, warning; unconnected não se aplica a ERC (campo 0).",
            listed.len(),
            counts[0],
            counts[1],
        ));
        Ok::<(), kelvin_engine::io_error::IoError>(())
    })
    .map_err(|error| CheckError::Engine(error.to_string()))?;

    Ok(build_report(
        CheckKind::Erc,
        path.display().to_string(),
        violations,
        0,
        notes,
        started,
    ))
}

fn collect_schematic_refs(
    netlist: &Netlist<'_>,
    part: kelvin_engine::sch::erc::item::ItemRef,
    refs: &mut Vec<String>,
) {
    let items = &netlist.design.screen(part.screen).items;
    if let Some(SchItem::Symbol(symbol)) = items.get(part.index) {
        if let Some(field) = symbol
            .fields
            .iter()
            .find(|field| field.id == FieldId::Reference)
        {
            let reference = field.text.text.trim();
            if !reference.is_empty() {
                refs.push(reference.to_string());
            }
        }
    }
}

/// DRC de um projeto `.teda`, extraindo a árvore `source/` preservada para um
/// diretório temporário limpo ao fim (inclusive em erro).
pub fn check_teda(path: &Path) -> Result<CheckReport, CheckError> {
    let started = Instant::now();
    let project = match TedaProject::load(path) {
        Ok(project) => project,
        Err(TedaError::Io(error)) => return Err(CheckError::Io(error)),
        Err(error) => return Err(CheckError::Teda(error.to_string())),
    };

    let rel = board_source_rel(&project).ok_or_else(|| {
        CheckError::Teda("projeto .teda não tem placa KiCad preservada em source/".to_string())
    })?;
    if !project.blobs.contains_key(&rel) {
        return Err(CheckError::Teda(format!(
            "blob {rel} ausente no .teda (a placa foi preservada?)"
        )));
    }
    let rel_clean = rel.strip_prefix("source/").unwrap_or(&rel);
    let board_rel = safe_rel(rel_clean)
        .ok_or_else(|| CheckError::Teda(format!("caminho de placa inválido: {rel_clean}")))?;

    let temp = make_temp_dir()?;
    extract_teda_sources(&project, &temp)?;
    let board_path = temp.0.join(&board_rel);
    if !board_path.is_file() {
        return Err(CheckError::Teda(format!(
            "placa extraída não encontrada em {}",
            board_path.display()
        )));
    }

    // Se o .teda tem edições tipadas, verifica o modelo atual (source + edits).
    let edits = techne_eda_edit::teda::edits_from_teda(&project)
        .map_err(|e| CheckError::Teda(format!("edits/board.json: {e}")))?;
    let applied_edits = if !edits.is_empty() {
        let (text, _report) = techne_eda_edit::apply_edits_to_pcb(&board_path, &edits)
            .map_err(|e| CheckError::Teda(format!("aplicando edições da placa para DRC: {e}")))?;
        std::fs::write(&board_path, text)
            .map_err(|e| CheckError::Io(format!("{}: {e}", board_path.display())))?;
        edits.len()
    } else {
        0
    };

    let mut report = check_pcb(&board_path)?;
    report.source = format!("{}#{}", path.display(), rel);
    report.elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    report
        .notes
        .push(format!("placa extraída do .teda em {rel}"));
    if applied_edits > 0 {
        report.notes.push(format!(
            "{applied_edits} edição(ões) tipadas de edits/board.json aplicadas antes do DRC"
        ));
    }
    Ok(report)
}

/// Caminho (com prefixo `source/`) do esquemático raiz preservado no `.teda`.
pub fn schematic_source_rel(project: &TedaProject) -> Option<String> {
    let normalize = |s: &str| -> String {
        if s.starts_with("source/") {
            s.to_string()
        } else {
            format!("source/{s}")
        }
    };
    if let Some(project_json) = project.documents.get("project.json") {
        if let Some(sheets) = project_json
            .pointer("/import/files/schematics")
            .and_then(|v| v.as_object())
        {
            let mut entries: Vec<(&String, &serde_json::Value)> = sheets.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            let root = entries
                .iter()
                .find(|(_, v)| v.get("doc").and_then(|d| d.as_str()) == Some("schematic.json"))
                .or_else(|| entries.first());
            if let Some(src) = root
                .and_then(|(_, v)| v.get("source"))
                .and_then(|s| s.as_str())
            {
                return Some(normalize(src));
            }
        }
        if project_json
            .pointer("/source_format")
            .and_then(|v| v.as_str())
            == Some("kicad_sch")
        {
            if let Some(src) = project_json
                .pointer("/import/source")
                .and_then(|v| v.as_str())
            {
                return Some(normalize(src));
            }
        }
    }
    let mut candidates: Vec<&String> = project
        .blobs
        .keys()
        .filter(|key| key.starts_with("source/") && key.ends_with(".kicad_sch"))
        .collect();
    candidates.sort();
    candidates.first().map(|key| (*key).clone())
}

/// ERC de um projeto `.teda`: extrai a árvore `source/` preservada para um
/// diretório temporário (limpo inclusive em erro), localiza o esquemático raiz
/// (`import.files.schematics` com `doc == "schematic.json"`, import direto
/// `.kicad_sch` ou primeiro `source/*.kicad_sch`) e roda o mesmo ERC de
/// [`check_schematic`]. Edições de placa não afetam o ERC.
pub fn check_teda_schematic(path: &Path) -> Result<CheckReport, CheckError> {
    let started = Instant::now();
    let project = match TedaProject::load(path) {
        Ok(project) => project,
        Err(TedaError::Io(error)) => return Err(CheckError::Io(error)),
        Err(error) => return Err(CheckError::Teda(error.to_string())),
    };
    let rel = schematic_source_rel(&project).ok_or_else(|| {
        CheckError::Teda(
            "projeto .teda não tem esquemático KiCad preservado em source/".to_string(),
        )
    })?;
    if !project.blobs.contains_key(&rel) {
        return Err(CheckError::Teda(format!(
            "blob {rel} ausente no .teda (o esquemático foi preservado?)"
        )));
    }
    let rel_clean = rel.strip_prefix("source/").unwrap_or(&rel);
    let root_rel = safe_rel(rel_clean)
        .ok_or_else(|| CheckError::Teda(format!("caminho de esquemático inválido: {rel_clean}")))?;
    let temp = make_temp_dir()?;
    extract_teda_sources(&project, &temp)?;
    let root_path = temp.0.join(&root_rel);
    if !root_path.is_file() {
        return Err(CheckError::Teda(format!(
            "esquemático extraído não encontrado em {}",
            root_path.display()
        )));
    }
    let mut report = check_schematic(&root_path)?;
    report.source = format!("{}#{}", path.display(), rel);
    report.elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    report
        .notes
        .push(format!("esquemático extraído do .teda em {rel}"));
    Ok(report)
}

/// Caminho da placa preservada em `source/` dentro de um `.teda` (mesma
/// lógica de `eda_render::board_source_rel`).
pub fn board_source_rel(project: &TedaProject) -> Option<String> {
    let normalize = |s: &str| -> String {
        if s.starts_with("source/") {
            s.to_string()
        } else {
            format!("source/{s}")
        }
    };
    if let Some(project_json) = project.documents.get("project.json") {
        if let Some(source) = project_json
            .pointer("/import/files/board/source")
            .and_then(|value| value.as_str())
        {
            return Some(normalize(source));
        }
        if project_json
            .pointer("/source_format")
            .and_then(|value| value.as_str())
            == Some("kicad_pcb")
        {
            if let Some(source) = project_json
                .pointer("/import/source")
                .and_then(|value| value.as_str())
            {
                return Some(normalize(source));
            }
        }
    }
    project
        .blobs
        .keys()
        .find(|key| key.starts_with("source/") && key.ends_with(".kicad_pcb"))
        .cloned()
}

fn extract_teda_sources(project: &TedaProject, temp: &TempDir) -> Result<(), CheckError> {
    for (key, data) in &project.blobs {
        let Some(rel) = key.strip_prefix("source/") else {
            continue;
        };
        let Some(rel) = safe_rel(rel) else {
            continue;
        };
        let destination = temp.0.join(rel);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| CheckError::Io(format!("{}: {error}", parent.display())))?;
        }
        fs::write(&destination, data)
            .map_err(|error| CheckError::Io(format!("{}: {error}", destination.display())))?;
    }
    Ok(())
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

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_temp_dir() -> Result<TempDir, CheckError> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "techne-eda-check-{}-{}-{}",
        std::process::id(),
        nanos,
        seq
    ));
    fs::create_dir_all(&dir)
        .map_err(|error| CheckError::Io(format!("{}: {error}", dir.display())))?;
    Ok(TempDir(dir))
}

fn ensure_input_file(path: &Path) -> Result<(), CheckError> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(CheckError::Io(format!(
            "{} não é um arquivo",
            path.display()
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(CheckError::Io(format!(
            "arquivo não encontrado: {}",
            path.display()
        ))),
        Err(error) => Err(CheckError::Io(format!("{}: {error}", path.display()))),
    }
}

fn clean_zero(value: f64) -> f64 {
    if value == 0.0 {
        0.0
    } else {
        value
    }
}

fn severity_rank(severity: &str) -> u8 {
    match severity {
        "error" => 0,
        "warning" => 1,
        "exclusion" => 2,
        "action" => 3,
        "info" => 4,
        "debug" => 5,
        _ => 6,
    }
}

fn cmp_option_pair(a: Option<[f64; 2]>, b: Option<[f64; 2]>) -> std::cmp::Ordering {
    match (a, b) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (Some(_), None) => std::cmp::Ordering::Less,
        (Some(a), Some(b)) => a[0].total_cmp(&b[0]).then_with(|| a[1].total_cmp(&b[1])),
    }
}

fn build_report(
    kind: CheckKind,
    source: String,
    mut violations: Vec<CheckViolation>,
    unconnected: usize,
    notes: Vec<String>,
    started: Instant,
) -> CheckReport {
    violations.sort_by(|a, b| {
        severity_rank(&a.severity)
            .cmp(&severity_rank(&b.severity))
            .then_with(|| a.rule.cmp(&b.rule))
            .then_with(|| cmp_option_pair(a.at_mm, b.at_mm))
            .then_with(|| a.message.cmp(&b.message))
            .then_with(|| a.refs.cmp(&b.refs))
    });
    let mut counts_by_rule = BTreeMap::new();
    let mut errors = 0;
    let mut warnings = 0;
    for (position, violation) in violations.iter_mut().enumerate() {
        violation.index = position + 1;
        *counts_by_rule.entry(violation.rule.clone()).or_insert(0) += 1;
        match violation.severity.as_str() {
            "error" => errors += 1,
            "warning" => warnings += 1,
            _ => {}
        }
    }
    CheckReport {
        schema: SCHEMA.to_string(),
        kind,
        source,
        violations,
        counts_by_rule,
        errors,
        warnings,
        unconnected,
        elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
        notes,
    }
}
