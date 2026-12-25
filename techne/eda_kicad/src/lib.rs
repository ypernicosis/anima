//! Adaptador KiCad 10/11 ↔ Techne EDA.
//!
//! Usa o engine Rust do Kelvin vendorizado (`kelvin-engine`) para ler e
//! normalizar projetos KiCad; a importação cria um `.teda` com a origem
//! preservada em `source/` e um documento `board.json` tipado em nanômetros
//! inteiros. O `import_kicad_pcb` completo preserva o arquivo original sem
//! reescrevê-lo; `normalize_pcb` devolve a reescrita canônica do engine.

use kelvin_engine::pcb::export::{Reporter, Severity};
use kelvin_engine::pcb::plot::jobs::get_board;
use kelvin_engine::pcb::track::BoardTrack;
use kelvin_engine::sch::field::FieldId;
use kelvin_engine::sch::items::LineLayer;
use kelvin_engine::sch::label::LabelKind;
use kelvin_engine::sch::lib_symbol::LibItem;
use kelvin_engine::sch::screen::SchItem;
use kelvin_engine::sch::{
    parse_schematic, parse_symbol_lib, write_schematic, write_symbol_lib, Screen,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use techne_teda::{Nm, TedaProject};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardSummary {
    pub schema: String,
    pub units: String,
    pub file_format_version: i32,
    pub generator: String,
    pub thickness_nm: i32,
    pub copper_layers: Vec<String>,
    pub nets: Vec<String>,
    pub footprints: Vec<FootprintSummary>,
    pub tracks: usize,
    pub arcs: usize,
    pub vias: usize,
    pub zones: usize,
    pub drawings: usize,
    pub pads: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FootprintSummary {
    pub reference: String,
    pub value: String,
    pub library: String,
    pub item: String,
    pub layer: u32,
    pub x_nm: i32,
    pub y_nm: i32,
    pub rotation_deg: f64,
    pub pads: usize,
    pub sketches: usize,
    pub models: usize,
}

#[derive(Clone, Debug)]
pub struct LoadedKicadBoard {
    pub summary: BoardSummary,
    pub normalized: String,
    pub diagnostics: Vec<String>,
}

fn reporter_text(rep: &Reporter) -> String {
    rep.messages
        .iter()
        .filter(|(sev, _)| matches!(sev, Severity::Error | Severity::Warning))
        .map(|(_, m)| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

/// Lê um `.kicad_pcb` com o engine Kelvin, resume o conteúdo em nm inteiros e
/// devolve também a reescrita normalizada pelo engine.
pub fn load_kicad_pcb(path: &str) -> Result<LoadedKicadBoard, String> {
    let mut rep = Reporter::default();
    let loaded = get_board(path, &mut rep)
        .ok_or_else(|| format!("Kelvin não conseguiu ler {path}: {}", reporter_text(&rep)))?;
    let b = &loaded.board;
    let mut footprints = Vec::with_capacity(b.footprints.len());
    let mut pads = 0usize;
    for f in &b.footprints {
        pads += f.pads.len();
        footprints.push(FootprintSummary {
            reference: f.reference().to_string(),
            value: f.value().to_string(),
            library: f.fpid.library.clone(),
            item: f.fpid.item.clone(),
            layer: f.layer.0.max(0) as u32,
            x_nm: f.pos.x,
            y_nm: f.pos.y,
            rotation_deg: f.orient.degrees(),
            pads: f.pads.len(),
            sketches: f.drawings.len(),
            models: f.models.len(),
        });
    }
    let mut tracks = 0usize;
    let mut arcs = 0usize;
    let mut vias = 0usize;
    for t in b.tracks.iter() {
        match t {
            BoardTrack::Track(tr) => {
                if tr.mid.is_some() {
                    arcs += 1;
                } else {
                    tracks += 1;
                }
            }
            BoardTrack::Via(_) => vias += 1,
        }
    }
    let copper_layers: Vec<String> = b
        .layers
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            let id = kelvin_engine::pcb::layer::PcbLayerId(*i as i32);
            id.is_copper() && b.enabled_layers.contains(id)
        })
        .map(|(_, l)| l.name.clone())
        .collect();
    let summary = BoardSummary {
        schema: "techne.teda.board/1".into(),
        units: "nm".into(),
        file_format_version: b.file_format_version_at_load,
        generator: b.generator.clone(),
        thickness_nm: b.design.board_thickness,
        copper_layers,
        nets: b.nets.iter().filter(|n| !n.is_empty()).cloned().collect(),
        footprints,
        tracks,
        arcs,
        vias,
        zones: b.zones.len(),
        drawings: b.drawings.len(),
        pads,
    };
    let normalized = kelvin_engine::pcb::write_board(b);
    let diagnostics: Vec<String> = rep
        .messages
        .iter()
        .filter(|(sev, _)| matches!(sev, Severity::Error | Severity::Warning))
        .map(|(_, m)| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .collect();
    Ok(LoadedKicadBoard {
        summary,
        normalized,
        diagnostics,
    })
}

/// Importa um `.kicad_pcb` para um `.teda`: origem crua em `source/`, resumo
/// `board.json` (nm inteiros) e revisão inicial no histórico.
pub fn import_kicad_pcb(
    path: &Path,
    out: &Path,
    project_name: Option<&str>,
    logical_time: &str,
) -> Result<TedaProject, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let loaded = load_kicad_pcb(&path.to_string_lossy())?;
    let default_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("projeto")
        .to_string();
    let name = project_name.unwrap_or(&default_name);
    let mut proj = TedaProject::new(name, format!("techne_eda_kicad 0.1 · kelvin-engine 0.2.5"));
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("origem.kicad_pcb");
    let (source_path, source_hash) = proj
        .add_source(file_name, bytes)
        .map_err(|e| e.to_string())?;
    proj.put_json("board.json", &loaded.summary)
        .map_err(|e| e.to_string())?;
    let meta = serde_json::json!({
        "source": source_path,
        "source_sha256": source_hash,
        "importer": "kelvin-engine 0.2.5",
        "kicad_version": loaded.summary.file_format_version,
        "diagnostics": loaded.diagnostics,
        "coverage": {
            "read": true,
            "preserved": ["source original"],
            "approximated": [],
            "ignored": [],
            "unverified": []
        }
    });
    proj.put_json("project.json", {
        let mut p = proj.documents["project.json"].clone();
        if let Some(obj) = p.as_object_mut() {
            obj.insert("name".into(), serde_json::Value::String(name.into()));
            obj.insert(
                "source_format".into(),
                serde_json::Value::String("kicad_pcb".into()),
            );
            obj.insert("import".into(), meta);
        }
        p
    })
    .map_err(|e| e.to_string())?;
    proj.commit_history("import KiCad PCB", "techne_eda_kicad", logical_time)
        .map_err(|e| e.to_string())?;
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    proj.save_atomic(out).map_err(|e| e.to_string())?;
    Ok(proj)
}

/// Conferência de roundtrip: grava a reescrita normalizada do engine e relê.
pub fn roundtrip_normalize(path: &Path, out: &Path) -> Result<BoardSummary, String> {
    let loaded = load_kicad_pcb(&path.to_string_lossy())?;
    std::fs::write(out, &loaded.normalized).map_err(|e| format!("{}: {e}", out.display()))?;
    let again = load_kicad_pcb(&out.to_string_lossy())?;
    // comparação estrutural do resumo (ignora diferenças de formatação)
    if again.summary.footprints.len() != loaded.summary.footprints.len()
        || again.summary.tracks != loaded.summary.tracks
        || again.summary.vias != loaded.summary.vias
        || again.summary.zones != loaded.summary.zones
    {
        return Err("roundtrip divergiu em contagens".into());
    }
    Ok(again.summary)
}

/// Resumo direto para o CLI (JSON).
pub fn inspect_json(path: &str) -> Result<String, String> {
    let loaded = load_kicad_pcb(path)?;
    let v = serde_json::json!({
        "summary": loaded.summary,
        "normalized_bytes": loaded.normalized.len(),
        "diagnostics": loaded.diagnostics,
    });
    Ok(serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?)
}

/// Converte milímetros em `Nm` (reexportação para consumidores).
pub fn mm(v: f64) -> Nm {
    Nm::from_mm(v)
}

// ── KiCad schematic (.kicad_sch) ───────────────────────────────────────────

/// KiCad schematic internal unit: 100 nm (1e-4 mm).
const SCH_IU_NM: i64 = 100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SchSymbolSummary {
    pub reference: String,
    pub value: String,
    pub footprint: String,
    pub library: String,
    pub item: String,
    pub x_nm: i64,
    pub y_nm: i64,
    pub unit: i32,
    pub pins: usize,
    pub dnp: bool,
    pub excluded_from_bom: bool,
    pub excluded_from_board: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SchWireSummary {
    pub kind: String,
    pub a_nm: [i64; 2],
    pub b_nm: [i64; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SchLabelSummary {
    pub kind: String,
    pub text: String,
    pub x_nm: i64,
    pub y_nm: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SchSheetSummary {
    pub name: String,
    pub filename: String,
    pub x_nm: i64,
    pub y_nm: i64,
    pub width_nm: i64,
    pub height_nm: i64,
    pub pins: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SchSummary {
    pub schema: String,
    pub units: String,
    pub file_version: i32,
    pub generator_version: String,
    pub paper: String,
    pub lib_symbols: usize,
    pub symbols: Vec<SchSymbolSummary>,
    pub wires: Vec<SchWireSummary>,
    pub labels: Vec<SchLabelSummary>,
    pub sheets: Vec<SchSheetSummary>,
    pub junctions: usize,
    pub no_connects: usize,
    pub texts: usize,
    pub shapes: usize,
    pub bitmaps: usize,
    pub buses: usize,
    pub bus_entries: usize,
    pub rule_areas: usize,
    pub tables: usize,
    pub groups: usize,
}

#[derive(Clone, Debug)]
pub struct LoadedKicadSch {
    pub summary: SchSummary,
    pub normalized: String,
    pub warnings: Vec<String>,
}

fn field_text(fields: &[kelvin_engine::sch::field::Field], id: FieldId) -> String {
    fields
        .iter()
        .find(|f| f.id == id)
        .map(|f| f.text.text.clone())
        .unwrap_or_default()
}

/// Resume uma `Screen` do engine em nm inteiros; usado pelo import e pelos testes.
pub fn summarize_screen(screen: &Screen) -> SchSummary {
    let mut symbols = Vec::new();
    let mut wires = Vec::new();
    let mut labels = Vec::new();
    let mut sheets = Vec::new();
    let mut junctions = 0usize;
    let mut no_connects = 0usize;
    let mut texts = 0usize;
    let mut shapes = 0usize;
    let mut bitmaps = 0usize;
    let mut buses = 0usize;
    let mut bus_entries = 0usize;
    let mut rule_areas = 0usize;
    let mut tables = 0usize;
    let mut groups = 0usize;
    for item in &screen.items {
        match item {
            SchItem::Symbol(s) => symbols.push(SchSymbolSummary {
                reference: field_text(&s.fields, FieldId::Reference),
                value: field_text(&s.fields, FieldId::Value),
                footprint: field_text(&s.fields, FieldId::Footprint),
                library: s.lib_id.lib_nickname.clone(),
                item: s.lib_id.item_name.clone(),
                x_nm: i64::from(s.position.x) * SCH_IU_NM,
                y_nm: i64::from(s.position.y) * SCH_IU_NM,
                unit: s.unit,
                pins: s.pins.len(),
                dnp: s.dnp,
                excluded_from_bom: s.excluded_from_bom,
                excluded_from_board: s.excluded_from_board,
            }),
            SchItem::Line(l) => match l.layer {
                LineLayer::Wire => wires.push(SchWireSummary {
                    kind: "wire".into(),
                    a_nm: [
                        i64::from(l.start.x) * SCH_IU_NM,
                        i64::from(l.start.y) * SCH_IU_NM,
                    ],
                    b_nm: [
                        i64::from(l.end.x) * SCH_IU_NM,
                        i64::from(l.end.y) * SCH_IU_NM,
                    ],
                }),
                LineLayer::Bus => {
                    buses += 1;
                    wires.push(SchWireSummary {
                        kind: "bus".into(),
                        a_nm: [
                            i64::from(l.start.x) * SCH_IU_NM,
                            i64::from(l.start.y) * SCH_IU_NM,
                        ],
                        b_nm: [
                            i64::from(l.end.x) * SCH_IU_NM,
                            i64::from(l.end.y) * SCH_IU_NM,
                        ],
                    });
                }
                LineLayer::Notes => {
                    wires.push(SchWireSummary {
                        kind: "notes".into(),
                        a_nm: [
                            i64::from(l.start.x) * SCH_IU_NM,
                            i64::from(l.start.y) * SCH_IU_NM,
                        ],
                        b_nm: [
                            i64::from(l.end.x) * SCH_IU_NM,
                            i64::from(l.end.y) * SCH_IU_NM,
                        ],
                    });
                }
            },
            SchItem::Label(l) => labels.push(SchLabelSummary {
                kind: match l.kind {
                    LabelKind::Local => "local".into(),
                    LabelKind::Global => "global".into(),
                    LabelKind::Hierarchical => "hierarchical".into(),
                    LabelKind::Directive => "directive".into(),
                },
                text: l.text.text.clone(),
                x_nm: i64::from(l.text.pos.x) * SCH_IU_NM,
                y_nm: i64::from(l.text.pos.y) * SCH_IU_NM,
            }),
            SchItem::Sheet(sh) => sheets.push(SchSheetSummary {
                name: field_text(&sh.fields, FieldId::SheetName),
                filename: field_text(&sh.fields, FieldId::SheetFilename),
                x_nm: i64::from(sh.position.x) * SCH_IU_NM,
                y_nm: i64::from(sh.position.y) * SCH_IU_NM,
                width_nm: i64::from(sh.size.x) * SCH_IU_NM,
                height_nm: i64::from(sh.size.y) * SCH_IU_NM,
                pins: sh.pins.len(),
            }),
            SchItem::Junction(_) => junctions += 1,
            SchItem::NoConnect(_) => no_connects += 1,
            SchItem::Text(_) | SchItem::TextBox(_) => texts += 1,
            SchItem::Shape(_) => shapes += 1,
            SchItem::Bitmap(_) => bitmaps += 1,
            SchItem::BusEntry(_) => bus_entries += 1,
            SchItem::RuleArea(_) => rule_areas += 1,
            SchItem::Table(_) => tables += 1,
            SchItem::Group(_) => groups += 1,
        }
    }
    SchSummary {
        schema: "techne.teda.schematic/1".into(),
        units: "nm".into(),
        file_version: screen.version,
        generator_version: screen.generator_version.clone(),
        paper: format!("{:?}", screen.page.page_type),
        lib_symbols: screen.lib_symbols.len(),
        symbols,
        wires,
        labels,
        sheets,
        junctions,
        no_connects,
        texts,
        shapes,
        bitmaps,
        buses,
        bus_entries,
        rule_areas,
        tables,
        groups,
    }
}

/// Lê um `.kicad_sch` com o engine Kelvin, resume em nm e devolve a
/// reescrita normalizada pelo engine.
pub fn load_kicad_sch(path: &str) -> Result<LoadedKicadSch, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let screen =
        parse_schematic(&text).map_err(|e| format!("Kelvin não conseguiu ler {path}: {e}"))?;
    let summary = summarize_screen(&screen);
    let normalized = write_schematic(&screen);
    let mut warnings = Vec::new();
    if let Some(err) = &screen.load_error {
        warnings.push(format!("load_error: {err:?}"));
    }
    Ok(LoadedKicadSch {
        summary,
        normalized,
        warnings,
    })
}

/// Importa `.kicad_sch` para `.teda`: origem crua em `source/`, resumo
/// `schematic.json` em nm, metadados e revisão inicial.
pub fn import_kicad_sch(
    path: &Path,
    out: &Path,
    project_name: Option<&str>,
    logical_time: &str,
) -> Result<TedaProject, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let loaded = load_kicad_sch(&path.to_string_lossy())?;
    let default_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("esquema")
        .to_string();
    let name = project_name.unwrap_or(&default_name);
    let mut proj = TedaProject::new(name, "techne_eda_kicad 0.1 · kelvin-engine 0.2.5");
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("origem.kicad_sch");
    let (source_path, source_hash) = proj
        .add_source(file_name, bytes)
        .map_err(|e| e.to_string())?;
    proj.put_json("schematic.json", &loaded.summary)
        .map_err(|e| e.to_string())?;
    let mut p = proj.documents["project.json"].clone();
    if let Some(obj) = p.as_object_mut() {
        obj.insert("name".into(), serde_json::Value::String(name.into()));
        obj.insert(
            "source_format".into(),
            serde_json::Value::String("kicad_sch".into()),
        );
        obj.insert(
            "import".into(),
            serde_json::json!({
                "source": source_path,
                "source_sha256": source_hash,
                "importer": "kelvin-engine 0.2.5",
                "kicad_version": loaded.summary.file_version,
                "warnings": loaded.warnings,
                "coverage": {
                    "read": true,
                    "preserved": ["source original"],
                    "approximated": [],
                    "ignored": [],
                    "unverified": []
                }
            }),
        );
    }
    proj.put_json("project.json", p)
        .map_err(|e| e.to_string())?;
    proj.commit_history("import KiCad schematic", "techne_eda_kicad", logical_time)
        .map_err(|e| e.to_string())?;
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    proj.save_atomic(out).map_err(|e| e.to_string())?;
    Ok(proj)
}

/// Reabre a reescrita normalizada do `.kicad_sch` e confere contagens.
pub fn roundtrip_normalize_sch(path: &Path, out: &Path) -> Result<SchSummary, String> {
    let loaded = load_kicad_sch(&path.to_string_lossy())?;
    std::fs::write(out, &loaded.normalized).map_err(|e| format!("{}: {e}", out.display()))?;
    let again = load_kicad_sch(&out.to_string_lossy())?;
    let a = &loaded.summary;
    let b = &again.summary;
    if a.symbols.len() != b.symbols.len()
        || a.labels.len() != b.labels.len()
        || a.sheets.len() != b.sheets.len()
        || a.junctions != b.junctions
    {
        return Err(format!(
            "roundtrip divergiu: {}→{} símbolos, {}→{} labels, {}→{} sheets",
            a.symbols.len(),
            b.symbols.len(),
            a.labels.len(),
            b.labels.len(),
            a.sheets.len(),
            b.sheets.len()
        ));
    }
    Ok(again.summary)
}

// ── Bibliotecas KiCad (.kicad_sym / .kicad_mod) e projeto (.kicad_pro) ─────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibPinSummary {
    pub number: String,
    pub name: String,
    pub kind: String,
    pub x_nm: i64,
    pub y_nm: i64,
    pub length_nm: i64,
    pub unit: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibSymbolSummary {
    pub name: String,
    pub parent: String,
    pub power: bool,
    pub derived: bool,
    pub demorgan: bool,
    pub unit_count: i32,
    pub reference: String,
    pub value: String,
    pub footprint: String,
    pub keywords: String,
    pub pins: Vec<LibPinSummary>,
    pub shapes: usize,
    pub texts: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SymLibImport {
    pub schema: String,
    pub units: String,
    pub version: i32,
    pub generator_version: String,
    pub symbols: Vec<LibSymbolSummary>,
}

#[derive(Clone, Debug)]
pub struct LoadedKicadSym {
    pub summary: SymLibImport,
    pub normalized: String,
}

fn lib_field(fields: &[kelvin_engine::sch::field::Field], id: FieldId) -> String {
    field_text(fields, id)
}

pub fn load_kicad_sym(path: &str) -> Result<LoadedKicadSym, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let lib =
        parse_symbol_lib(&text).map_err(|e| format!("Kelvin não conseguiu ler {path}: {e}"))?;
    let mut symbols = Vec::with_capacity(lib.symbols.len());
    for sym in &lib.symbols {
        let mut pins = Vec::new();
        let mut shapes = 0usize;
        let mut texts = 0usize;
        for item in &sym.items {
            match item {
                LibItem::Pin(p) => pins.push(LibPinSummary {
                    number: p.number.clone(),
                    name: p.name.clone(),
                    kind: format!("{:?}", p.kind),
                    x_nm: i64::from(p.position.x) * SCH_IU_NM,
                    y_nm: i64::from(p.position.y) * SCH_IU_NM,
                    length_nm: i64::from(p.length) * SCH_IU_NM,
                    unit: p.unit,
                }),
                LibItem::Shape(_) => shapes += 1,
                LibItem::Text(_) | LibItem::TextBox(_) => texts += 1,
            }
        }
        symbols.push(LibSymbolSummary {
            name: sym.name.clone(),
            parent: sym.parent_name.clone(),
            power: !matches!(sym.power, kelvin_engine::sch::lib_symbol::PowerKind::Normal),
            derived: sym.is_derived,
            demorgan: sym.demorgan,
            unit_count: sym.unit_count,
            reference: lib_field(&sym.fields, FieldId::Reference),
            value: lib_field(&sym.fields, FieldId::Value),
            footprint: lib_field(&sym.fields, FieldId::Footprint),
            keywords: sym.keywords.clone(),
            pins,
            shapes,
            texts,
        });
    }
    let normalized = write_symbol_lib(&lib);
    Ok(LoadedKicadSym {
        summary: SymLibImport {
            schema: "techne.teda.symlib/1".into(),
            units: "nm".into(),
            version: lib.version,
            generator_version: lib.generator_version.clone(),
            symbols,
        },
        normalized,
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModPadSummary {
    pub number: String,
    pub kind: String,
    pub shape: String,
    pub x_nm: i64,
    pub y_nm: i64,
    pub w_nm: i64,
    pub h_nm: i64,
    pub drill_nm: i64,
    pub round: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModImportSummary {
    pub schema: String,
    pub units: String,
    pub library: String,
    pub item: String,
    pub layer: i32,
    pub x_nm: i64,
    pub y_nm: i64,
    pub rotation_deg: f64,
    pub pads: Vec<ModPadSummary>,
    pub sketches: usize,
    pub models: usize,
    pub zones: usize,
}

#[derive(Clone, Debug)]
pub struct LoadedKicadMod {
    pub summary: ModImportSummary,
    pub normalized: String,
}

pub fn load_kicad_mod(path: &str) -> Result<LoadedKicadMod, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let fp = kelvin_engine::pcb::parse_footprint(&text)
        .map_err(|e| format!("Kelvin não conseguiu ler {path}: {e}"))?;
    let mut pads = Vec::with_capacity(fp.pads.len());
    for p in &fp.pads {
        let shape = p
            .padstack
            .copper_layer(kelvin_engine::pcb::layer::F_CU)
            .shape
            .clone();
        pads.push(ModPadSummary {
            number: p.number.clone(),
            kind: format!("{:?}", p.attribute),
            shape: format!("{:?}", shape.shape),
            x_nm: i64::from(p.pos.x),
            y_nm: i64::from(p.pos.y),
            w_nm: i64::from(shape.size.x),
            h_nm: i64::from(shape.size.y),
            drill_nm: i64::from(p.padstack.drill.size.x),
            round: format!("{:?}", shape.shape).eq_ignore_ascii_case("Circle"),
        });
    }
    let summary = ModImportSummary {
        schema: "techne.teda.footprint/1".into(),
        units: "nm".into(),
        library: fp.fpid.library.clone(),
        item: fp.fpid.item.clone(),
        layer: fp.layer.0,
        x_nm: i64::from(fp.pos.x),
        y_nm: i64::from(fp.pos.y),
        rotation_deg: fp.orient.degrees(),
        pads,
        sketches: fp.drawings.len(),
        models: fp.models.len(),
        zones: fp.zones.len(),
    };
    let normalized = kelvin_engine::pcb::write_footprint(&fp);
    Ok(LoadedKicadMod {
        summary,
        normalized,
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProSummary {
    pub schema: String,
    pub bytes: usize,
    pub sha256: String,
    pub top_keys: Vec<String>,
    pub net_classes: Vec<String>,
    pub meta_filename: String,
    pub text_variables: Vec<String>,
}

/// Lê `.kicad_pro` (JSON) preservando os bytes originais e resumindo o
/// conteúdo; a validação sintática é a do JSON + chaves conhecidas.
pub fn load_kicad_pro(path: &Path) -> Result<(ProSummary, serde_json::Value), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let v: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut top_keys: Vec<String> = v
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    top_keys.sort();
    let mut net_classes = Vec::new();
    if let Some(classes) = v
        .get("net_settings")
        .and_then(|n| n.get("classes"))
        .and_then(|c| c.as_array())
    {
        for c in classes {
            if let Some(name) = c.get("name").and_then(|n| n.as_str()) {
                net_classes.push(name.to_string());
            }
        }
    }
    let meta_filename = v
        .pointer("/meta/filename")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let mut text_variables = Vec::new();
    if let Some(tv) = v.pointer("/text_variables").and_then(|x| x.as_object()) {
        let mut keys: Vec<String> = tv.keys().cloned().collect();
        keys.sort();
        text_variables = keys;
    }
    let summary = ProSummary {
        schema: "techne.teda.kicad_pro/1".into(),
        bytes: bytes.len(),
        sha256: techne_teda::sha256_hex(&bytes),
        top_keys,
        net_classes,
        meta_filename,
        text_variables,
    };
    Ok((summary, v))
}

fn collect_by_ext(dir: &Path, ext: &str) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "target" || name == "node_modules" {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|x| x.to_str()) == Some(ext) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// Importa um projeto KiCad (`.kicad_pro` + `.kicad_pcb` + `.kicad_sch` +
/// `.kicad_dru` irmãos) para um único `.teda`, preservando todos os originais
/// em `source/` e resumos tipados em documentos separados.
pub fn import_kicad_project(
    pro_path: &Path,
    out: &Path,
    logical_time: &str,
) -> Result<TedaProject, String> {
    let dir = pro_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = pro_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("projeto")
        .to_string();
    let (pro_summary, _) = load_kicad_pro(pro_path)?;
    let pro_bytes = std::fs::read(pro_path).map_err(|e| e.to_string())?;
    let mut proj = TedaProject::new(&stem, "techne_eda_kicad 0.1 · kelvin-engine 0.2.5");
    let (pro_src, pro_hash) = proj
        .add_source_rel(&format!("{stem}.kicad_pro"), pro_bytes)
        .map_err(|e| e.to_string())?;
    proj.put_json("kicad_pro.json", &pro_summary)
        .map_err(|e| e.to_string())?;
    let mut imported = serde_json::Map::new();
    imported.insert(
        "kicad_pro".into(),
        serde_json::Value::String(pro_src.clone()),
    );

    let pcb_path = dir.join(format!("{stem}.kicad_pcb"));
    if pcb_path.is_file() {
        let bytes = std::fs::read(&pcb_path).map_err(|e| e.to_string())?;
        let loaded = load_kicad_pcb(&pcb_path.to_string_lossy())?;
        let (src, hash) = proj
            .add_source_rel(&format!("{stem}.kicad_pcb"), bytes)
            .map_err(|e| e.to_string())?;
        proj.put_json("board.json", &loaded.summary)
            .map_err(|e| e.to_string())?;
        imported.insert(
            "board".into(),
            serde_json::json!({"source": src, "sha256": hash, "diagnostics": loaded.diagnostics}),
        );
    }
    let sch_path = dir.join(format!("{stem}.kicad_sch"));
    let mut sheets = serde_json::Map::new();
    let mut sch_files: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("kicad_sch"))
        .collect();
    sch_files.sort();
    for p in sch_files {
        let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
        let loaded = load_kicad_sch(&p.to_string_lossy())?;
        let fname = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("sheet.kicad_sch");
        let (src, hash) = proj
            .add_source_rel(fname, bytes)
            .map_err(|e| e.to_string())?;
        let path_key = if p == sch_path {
            "schematic.json".to_string()
        } else {
            let s = p.file_stem().and_then(|s| s.to_str()).unwrap_or("folha");
            format!("sheets/{s}.json")
        };
        proj.put_json(&path_key, &loaded.summary)
            .map_err(|e| e.to_string())?;
        sheets.insert(
            fname.to_string(),
            serde_json::json!({"source": src, "sha256": hash, "doc": path_key}),
        );
    }
    if !sheets.is_empty() {
        imported.insert("schematics".into(), serde_json::Value::Object(sheets));
    }
    let dru_path = dir.join(format!("{stem}.kicad_dru"));
    if dru_path.is_file() {
        let bytes = std::fs::read(&dru_path).map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&bytes).to_string();
        let (src, hash) = proj
            .add_source_rel(&format!("{stem}.kicad_dru"), bytes)
            .map_err(|e| e.to_string())?;
        let summary = serde_json::json!({
            "schema": "techne.teda.kicad_dru/1",
            "bytes": text.len(),
            "sha256": hash,
            "lines": text.lines().count(),
            "source": src,
        });
        proj.put_json("kicad_dru.json", summary)
            .map_err(|e| e.to_string())?;
        imported.insert("dru".into(), serde_json::Value::String(src));
    }

    // Bibliotecas locais do projeto (.kicad_mod/.kicad_sym em qualquer subpasta).
    let mut lib_files = Vec::new();
    for (ext, kind) in [("kicad_mod", "footprints"), ("kicad_sym", "symbols")] {
        for p in collect_by_ext(dir, ext) {
            let rel = p
                .strip_prefix(dir)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = match std::fs::read(&p) {
                Ok(b) => b,
                Err(e) => {
                    imported.insert(
                        format!("library_error:{rel}"),
                        serde_json::Value::String(e.to_string()),
                    );
                    continue;
                }
            };
            let normalized_rel = rel.clone();
            let (src, hash) = proj
                .add_source_rel(&rel, bytes)
                .map_err(|e| e.to_string())?;
            let doc_path = format!("libraries/{kind}/{normalized_rel}.json");
            let doc_path = doc_path.replace("//", "/");
            match ext {
                "kicad_mod" => match load_kicad_mod(&p.to_string_lossy()) {
                    Ok(m) => {
                        proj.put_json(&doc_path, &m.summary)
                            .map_err(|e| e.to_string())?;
                    }
                    Err(e) => {
                        imported
                            .insert(format!("library_error:{rel}"), serde_json::Value::String(e));
                    }
                },
                "kicad_sym" => match load_kicad_sym(&p.to_string_lossy()) {
                    Ok(m) => {
                        proj.put_json(&doc_path, &m.summary)
                            .map_err(|e| e.to_string())?;
                    }
                    Err(e) => {
                        imported
                            .insert(format!("library_error:{rel}"), serde_json::Value::String(e));
                    }
                },
                _ => {}
            }
            lib_files.push(serde_json::json!({
                "kind": kind,
                "path": rel,
                "source": src,
                "doc": doc_path,
                "sha256": hash,
            }));
        }
    }
    if !lib_files.is_empty() {
        imported.insert("libraries".into(), serde_json::Value::Array(lib_files));
    }

    // Arquivos de apoio do projeto: tabelas de bibliotecas (fp-lib-table/
    // sym-lib-table), preferências locais, folhas de desenho e modelos SPICE.
    // Sem eles o DRC/ERC dentro do .teda divergiria do projeto original.
    let mut support_paths: Vec<std::path::PathBuf> = Vec::new();
    for name in ["fp-lib-table", "sym-lib-table"] {
        let p = dir.join(name);
        if p.is_file() {
            support_paths.push(p);
        }
    }
    for ext in [
        "kicad_prl",
        "kicad_wks",
        "lib",
        "mod",
        "sub",
        "cir",
        "sp",
        "spice",
        "ibs",
    ] {
        support_paths.extend(collect_by_ext(dir, ext));
    }
    support_paths.sort();
    support_paths.dedup();
    let mut support = Vec::new();
    for p in support_paths {
        let rel = p
            .strip_prefix(dir)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) => {
                imported.insert(
                    format!("support_error:{rel}"),
                    serde_json::Value::String(e.to_string()),
                );
                continue;
            }
        };
        let (src, hash) = proj
            .add_source_rel(&rel, bytes)
            .map_err(|e| e.to_string())?;
        support.push(serde_json::json!({
            "path": rel,
            "source": src,
            "sha256": hash,
        }));
    }
    if !support.is_empty() {
        imported.insert("support".into(), serde_json::Value::Array(support));
    }

    let mut pdoc = proj.documents["project.json"].clone();
    if let Some(obj) = pdoc.as_object_mut() {
        obj.insert("name".into(), serde_json::Value::String(stem.clone()));
        obj.insert(
            "source_format".into(),
            serde_json::Value::String("kicad_project".into()),
        );
        obj.insert(
            "import".into(),
            serde_json::json!({
                "importer": "kelvin-engine 0.2.5",
                "kicad_pro": pro_src.clone(),
                "kicad_pro_sha256": pro_hash,
                "files": serde_json::Value::Object(imported),
                "coverage": {
                    "read": true,
                    "preserved": ["source original de projeto, placa, folhas, regras, bibliotecas, tabelas de bibliotecas e modelos de apoio"],
                    "approximated": [],
                    "ignored": [],
                    "unverified": []
                }
            }),
        );
    }
    proj.put_json("project.json", pdoc)
        .map_err(|e| e.to_string())?;
    proj.commit_history("import KiCad project", "techne_eda_kicad", logical_time)
        .map_err(|e| e.to_string())?;
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    proj.save_atomic(out).map_err(|e| e.to_string())?;
    Ok(proj)
}

// ── Exportação .teda → KiCad ────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportFile {
    pub path: String,
    pub bytes: usize,
    pub sha256: String,
    pub normalized: bool,
    /// Verdadeiro quando o arquivo veio do modelo tipado (placa + edições)
    /// em vez do blob original preservado em `source/`.
    #[serde(default)]
    pub edited: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExportReport {
    pub files: Vec<ExportFile>,
    pub normalized: bool,
    /// Verdadeiro quando o `.teda` tinha edições tipadas e a placa exportada
    /// foi gerada a partir de `source/` + `edits/board.json`.
    #[serde(default)]
    pub had_edits: bool,
}

fn write_atomic_file(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("tmp-export");
    std::fs::write(&tmp, data).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(())
}

/// Exporta os arquivos de origem preservados no `.teda` para uma pasta
/// KiCad. Com `normalize = true`, arquivos `.kicad_pcb/.kicad_sch/.kicad_mod/
/// .kicad_sym` são reescritos pelo engine Kelvin (validando o parse); sem
/// normalização, os bytes originais saem idênticos aos importados.
pub fn export_kicad_project(
    teda_path: &Path,
    out_dir: &Path,
    normalize: bool,
) -> Result<ExportReport, String> {
    let proj = TedaProject::load(teda_path).map_err(|e| e.to_string())?;
    let edits = techne_eda_edit::teda::edits_from_teda(&proj).map_err(|e| e.to_string())?;
    let had_edits = !edits.is_empty();
    // Quando há edições tipadas, o modelo (origem + edits/board.json) gera o
    // texto atual da placa; os demais arquivos continuam vindo de source/.
    let edited_board = if had_edits {
        Some(
            techne_eda_edit::teda::current_teda_board_text(&proj)
                .map_err(|e| e.to_string())?
                .0,
        )
    } else {
        None
    };
    let board_source = techne_eda_edit::teda::teda_board_source_rel(&proj)
        .map(|s| s.strip_prefix("source/").unwrap_or(&s).to_string());
    let mut report = ExportReport {
        normalized: normalize,
        had_edits,
        ..ExportReport::default()
    };
    let mut sources: Vec<(&String, &[u8])> = proj
        .blobs
        .iter()
        .filter(|(p, _)| p.starts_with("source/"))
        .map(|(p, b)| (p, b.as_slice()))
        .collect();
    sources.sort_by(|a, b| a.0.cmp(b.0));
    for (path, data) in sources {
        let rel = &path["source/".len()..];
        let edited_file = edited_board.is_some() && board_source.as_deref() == Some(rel);
        let data: &[u8] = if edited_file {
            edited_board.as_deref().map(str::as_bytes).unwrap_or(data)
        } else {
            data
        };
        let out_path = out_dir.join(rel);
        let ext = out_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let (final_bytes, did_norm) = if normalize {
            match ext.as_str() {
                "kicad_pcb" => {
                    // o parser precisa do arquivo em disco; grava primeiro e reescreve normalizado
                    write_atomic_file(&out_path, data)?;
                    let loaded = load_kicad_pcb(&out_path.to_string_lossy())?;
                    (loaded.normalized.into_bytes(), true)
                }
                "kicad_sch" => {
                    write_atomic_file(&out_path, data)?;
                    let loaded = load_kicad_sch(&out_path.to_string_lossy())?;
                    (loaded.normalized.into_bytes(), true)
                }
                "kicad_mod" => {
                    write_atomic_file(&out_path, data)?;
                    let loaded = load_kicad_mod(&out_path.to_string_lossy())?;
                    (loaded.normalized.into_bytes(), true)
                }
                "kicad_sym" => {
                    write_atomic_file(&out_path, data)?;
                    let loaded = load_kicad_sym(&out_path.to_string_lossy())?;
                    (loaded.normalized.into_bytes(), true)
                }
                _ => (data.to_vec(), false),
            }
        } else {
            (data.to_vec(), edited_file)
        };
        write_atomic_file(&out_path, &final_bytes)?;
        report.files.push(ExportFile {
            path: rel.to_string(),
            bytes: final_bytes.len(),
            sha256: techne_teda::sha256_hex(&final_bytes),
            normalized: did_norm,
            edited: edited_file,
        });
    }
    Ok(report)
}
