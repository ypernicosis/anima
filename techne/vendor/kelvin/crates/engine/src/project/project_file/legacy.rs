// Port of KiCad 10.0.8 common/project/project_file.cpp (PROJECT_FILE::MigrateFromLegacy), common/settings/json_settings.cpp
// (JSON_SETTINGS::fromLegacy, fromLegacyString), pcbnew/board_design_settings.cpp (BOARD_DESIGN_SETTINGS::LoadFromFile, the
// legacy courtyard severities, and the track_widths, via_dimensions, diff_pair_dimensions and drc_exclusions parameters,
// whose load and store turn the migrated values into what the project file holds). The text variables of a .pro without
// any are an empty object, as the text_variables parameter stores the null that MigrateFromLegacy sets.

use serde_json::{Value, json};

use super::ProjectFile;
use crate::project::wx_file_config::{WxFileConfig, split};

const BP: &str = "board.design_settings.";

struct Migration<'a> {
    cfg: &'a mut WxFileConfig,
    file: ProjectFile,
}

impl Migration<'_> {
    fn string(&mut self, key: &str, dest: &str) -> bool {
        let Some(value) = self.cfg.read_string(key) else { return false };
        self.file.set(dest, json!(value));
        true
    }

    fn int(&mut self, key: &str, dest: &str) -> bool {
        let Some(value) = self.cfg.read_long(key) else { return false };
        self.file.set(dest, json!(value));
        true
    }

    fn double(&mut self, key: &str, dest: &str) -> bool {
        let Some(value) = self.cfg.read_double(key) else { return false };
        self.file.set(dest, json!(value));
        true
    }

    fn bool(&mut self, key: &str, dest: &str) -> bool {
        let Some(value) = self.cfg.read_bool(key) else { return false };
        self.file.set(dest, json!(value));
        true
    }

    fn double_or(&mut self, key: &str, fallback: &str, dest: &str) {
        if !self.double(key, dest) {
            self.double(fallback, dest);
        }
    }

    fn numbered_strings(&mut self, prefix: &str, delete: bool) -> Value {
        let mut list = Vec::new();
        for index in 1.. {
            let key = format!("{prefix}{index}");
            let Some(value) = self.cfg.read_string(&key) else { break };
            list.push(json!(value));
            if delete {
                self.cfg.delete_entry(&key, true);
            }
        }
        Value::Array(list)
    }

    fn pinned_libs(&mut self, path: &str, dest: &str) {
        self.cfg.set_path(path);
        let libs = self.numbered_strings("PinnedItems", true);
        self.file.set(dest, libs);
    }

    fn eeschema(&mut self) {
        self.cfg.set_path("/eeschema");
        self.string("LibDir", "schematic.legacy_lib_dir");
        self.cfg.set_path("/eeschema/libraries");
        let libs = self.numbered_strings("LibName", false);
        self.file.set("schematic.legacy_lib_list", libs);
    }

    fn text_variables(&mut self) {
        self.cfg.set_path("/text_variables");
        let mut vars = serde_json::Map::new();
        for index in 1.. {
            let Some(entry) = self.cfg.read_string(&index.to_string()) else { break };
            if let [name, value] = &split(&entry, ':')[..] {
                vars.insert(name.clone(), json!(value));
            }
        }
        self.file.set("text_variables", Value::Object(vars));
    }

    fn schematic_editor(&mut self) {
        self.cfg.set_path("/schematic_editor");
        self.string("PageLayoutDescrFile", "schematic.page_layout_descr_file");
        self.string("PlotDirectoryName", "schematic.plot_directory");
        self.string("NetFmtName", "schematic.net_format_name");
        self.bool("SpiceAjustPassiveValues", "schematic.spice_adjust_passive_values");
        self.int("SubpartIdSeparator", "schematic.subpart_id_separator");
        self.int("SubpartFirstId", "schematic.subpart_first_id");
        self.int("LineThickness", "schematic.drawing.default_line_thickness");
        self.int("WireThickness", "schematic.drawing.default_wire_thickness");
        self.int("BusThickness", "schematic.drawing.default_bus_thickness");
        self.int("LabSize", "schematic.drawing.default_text_size");
        if !self.int("PinSymbolSize", "schematic.drawing.pin_symbol_size") {
            self.file.set("schematic.drawing.pin_symbol_size", json!(0));
        }
        self.int("JunctionSize", "schematic.drawing.default_junction_size");
        self.string("FieldNameTemplates", "schematic.drawing.field_names");
        if !self.double("TextOffsetRatio", "schematic.drawing.text_offset_ratio") {
            self.file.set("schematic.drawing.text_offset_ratio", json!(0.08));
            self.file.set("schematic.drawing.label_size_ratio", json!(0.25));
        }
    }

    fn pcbnew(&mut self) {
        self.cfg.set_path("/pcbnew");
        self.string("PageLayoutDescrFile", "pcbnew.page_layout_descr_file");
        self.string("LastNetListRead", "pcbnew.last_paths.netlist");
        self.string("LastSTEPExportPath", "pcbnew.last_paths.step");
        self.string("LastIDFExportPath", "pcbnew.last_paths.idf");
        self.string("LastVRMLExportPath", "pcbnew.last_paths.vmrl");
        self.string("LastSpecctraDSNExportPath", "pcbnew.last_paths.specctra_dsn");
        self.string("LastGenCADExportPath", "pcbnew.last_paths.gencad");
        let exclusions = self.numbered_strings("DRCExclusion", false);
        self.file.set(&format!("{BP}drc_exclusions"), exclusions);
        let bp = |key: &str| format!("{BP}{key}");
        self.bool("AllowMicroVias", &bp("rules.allow_microvias"));
        self.bool("AllowBlindVias", &bp("rules.allow_blind_buried_vias"));
        self.double("MinClearance", &bp("rules.min_clearance"));
        self.double("MinTrackWidth", &bp("rules.min_track_width"));
        self.double("MinViaAnnulus", &bp("rules.min_via_annulus"));
        self.double("MinViaDiameter", &bp("rules.min_via_diameter"));
        self.double_or("MinThroughDrill", "MinViaDrill", &bp("rules.min_through_hole_diameter"));
        self.double("MinMicroViaDiameter", &bp("rules.min_microvia_diameter"));
        self.double("MinMicroViaDrill", &bp("rules.min_microvia_drill"));
        self.double("MinHoleToHole", &bp("rules.min_hole_to_hole"));
        self.double("CopperEdgeClearance", &bp("rules.min_copper_edge_clearance"));
        self.double("SolderMaskClearance", &bp("rules.solder_mask_clearance"));
        self.double("SolderMaskMinWidth", &bp("rules.solder_mask_min_width"));
        self.double("SolderPasteClearance", &bp("rules.solder_paste_clearance"));
        self.double("SolderPasteRatio", &bp("rules.solder_paste_margin_ratio"));
        self.double_or("SilkLineWidth", "ModuleOutlineThickness", &bp("defaults.silk_line_width"));
        self.double_or("SilkTextSizeV", "ModuleTextSizeV", &bp("defaults.silk_text_size_v"));
        self.double_or("SilkTextSizeH", "ModuleTextSizeH", &bp("defaults.silk_text_size_h"));
        self.double_or("SilkTextSizeThickness", "ModuleTextSizeThickness", &bp("defaults.silk_text_thickness"));
        self.bool("SilkTextItalic", &bp("defaults.silk_text_italic"));
        self.bool("SilkTextUpright", &bp("defaults.silk_text_upright"));
        self.double_or("CopperLineWidth", "DrawSegmentWidth", &bp("defaults.copper_line_width"));
        self.double_or("CopperTextSizeV", "PcbTextSizeV", &bp("defaults.copper_text_size_v"));
        self.double_or("CopperTextSizeH", "PcbTextSizeH", &bp("defaults.copper_text_size_h"));
        self.double_or("CopperTextThickness", "PcbTextThickness", &bp("defaults.copper_text_thickness"));
        self.bool("CopperTextItalic", &bp("defaults.copper_text_italic"));
        self.bool("CopperTextUpright", &bp("defaults.copper_text_upright"));
        self.double_or("EdgeCutLineWidth", "BoardOutlineThickness", &bp("defaults.board_outline_line_width"));
        self.double("CourtyardLineWidth", &bp("defaults.courtyard_line_width"));
        self.double("FabLineWidth", &bp("defaults.fab_line_width"));
        self.double("FabTextSizeV", &bp("defaults.fab_text_size_v"));
        self.double("FabTextSizeH", &bp("defaults.fab_text_size_h"));
        self.double("FabTextSizeThickness", &bp("defaults.fab_text_thickness"));
        self.bool("FabTextItalic", &bp("defaults.fab_text_italic"));
        self.bool("FabTextUpright", &bp("defaults.fab_text_upright"));
        self.double_or("OthersLineWidth", "ModuleOutlineThickness", &bp("defaults.other_line_width"));
        self.double("OthersTextSizeV", &bp("defaults.other_text_size_v"));
        self.double("OthersTextSizeH", &bp("defaults.other_text_size_h"));
        self.double("OthersTextSizeThickness", &bp("defaults.other_text_thickness"));
        self.bool("OthersTextItalic", &bp("defaults.other_text_italic"));
        self.bool("OthersTextUpright", &bp("defaults.other_text_upright"));
        self.int("DimensionUnits", &bp("defaults.dimension_units"));
        self.int("DimensionPrecision", &bp("defaults.dimension_precision"));
        self.bool("RequireCourtyardDefinitions", &bp("rule_severitieslegacy_no_courtyard_defined"));
        self.bool("ProhibitOverlappingCourtyards", &bp("rule_severitieslegacy_courtyards_overlap"));
        let mut widths = Vec::new();
        for index in 1.. {
            let Some(width) = self.cfg.read_double(&format!("TrackWidth{index}")) else { break };
            widths.push(json!(width));
        }
        self.file.set(&bp("track_widths"), Value::Array(widths));
        let mut vias = Vec::new();
        let mut drill = 1.0;
        for index in 1.. {
            let Some(diameter) = self.cfg.read_double(&format!("ViaDiameter{index}")) else { break };
            drill = self.cfg.read_double(&format!("ViaDrill{index}")).unwrap_or(drill);
            vias.push(json!({ "diameter": diameter, "drill": drill }));
        }
        self.file.set(&bp("via_dimensions"), Value::Array(vias));
        let mut pairs = Vec::new();
        let (mut gap, mut via_gap) = (1.0, 1.0);
        for index in 1.. {
            let Some(width) = self.cfg.read_double(&format!("dPairWidth{index}")) else { break };
            gap = self.cfg.read_double(&format!("dPairGap{index}")).unwrap_or(gap);
            via_gap = self.cfg.read_double(&format!("dPairViaGap{index}")).unwrap_or(via_gap);
            pairs.push(json!({ "width": width, "gap": gap, "via_gap": via_gap }));
        }
        self.file.set(&bp("diff_pair_dimensions"), Value::Array(pairs));
    }

    fn sheet_names(&mut self) {
        self.cfg.set_path("/sheetnames");
        let mut sheets = Vec::new();
        for index in 1.. {
            let Some(entry) = self.cfg.read_string(&index.to_string()) else { break };
            if let [uuid, name] = &split(&entry, ':')[..] {
                sheets.push(json!([uuid, name]));
            }
        }
        self.file.set("sheets", Value::Array(sheets));
        self.cfg.set_path("/");
    }

    fn legacy_groups(&mut self, blacklist: &[&str]) {
        let mut groups = vec![String::new()];
        let mut index = 0;
        while index < groups.len() {
            let group = groups[index].clone();
            index += 1;
            self.cfg.set_path(if group.is_empty() { "/" } else { &group });
            if group == "/sheetnames" {
                self.sheet_names();
                continue;
            }
            for key in ["last_client", "update", "version"] {
                self.cfg.delete_entry(key, true);
            }
            if !self.cfg.entry_names().is_empty() {
                self.file.document["legacy"] = json!([]);
            }
            for name in self.cfg.group_names() {
                let child = format!("{group}/{name}");
                if !blacklist.contains(&child.as_str()) {
                    groups.push(child);
                }
            }
            self.cfg.set_path("/");
        }
    }
}

fn mm_to_iu(mm: f64) -> i32 {
    (if mm < 0.0 { mm * 1e6 - 0.5 } else { mm * 1e6 + 0.5 }) as i32
}

fn round_trip(value: &Value) -> Value {
    json!(f64::from(mm_to_iu(value.as_f64().unwrap_or_default())) / 1e6)
}

impl ProjectFile {
    pub fn migrate_from_legacy(text: &str, legacy_file: &std::path::Path) -> ProjectFile {
        let directory = legacy_file.parent().map(|parent| parent.to_string_lossy().into_owned()).unwrap_or_default();
        let directory = if cfg!(windows) { directory.replace('/', "\\") } else { directory };
        let mut cfg = WxFileConfig::parse(text, &directory);
        let mut migration = Migration { cfg: &mut cfg, file: ProjectFile { document: json!({}) } };
        migration.pinned_libs("/LibeditFrame", "libraries.pinned_symbol_libs");
        migration.pinned_libs("/ModEditFrame", "libraries.pinned_footprint_libs");
        migration.cfg.set_path("/cvpcb/equfiles");
        let equivalences = migration.numbered_strings("EquName", false);
        migration.file.set("cvpcb.equivalence_files", equivalences);
        migration.eeschema();
        migration.text_variables();
        migration.schematic_editor();
        migration.pcbnew();
        migration.legacy_groups(&["/cvpcb", "/eeschema", "/text_variables", "/schematic_editor", "/pcbnew", "/general"]);
        migration.file
    }

    pub(crate) fn load_migrated_board_settings(&mut self) {
        let severities = format!("{BP}rule_severities");
        for (legacy, code) in [("legacy_no_courtyard_defined", "missing_courtyard"), ("legacy_courtyards_overlap", "courtyards_overlap")] {
            let path = format!("{severities}.{legacy}");
            if let Some(on) = self.get(&path).and_then(Value::as_bool) {
                self.set(&format!("{severities}.{code}"), json!(if on { "error" } else { "ignore" }));
                if let Some(Value::Object(members)) = json_at_mut(&mut self.document, &severities) {
                    members.remove(legacy);
                }
            }
        }
        if let Some(Value::Array(widths)) = self.get(&format!("{BP}track_widths")).cloned() {
            let widths = widths.iter().filter(|width| !crate::http_lib::connection::json_empty(width)).map(round_trip).collect();
            self.set(&format!("{BP}track_widths"), Value::Array(widths));
        }
        for (list, keys) in [("via_dimensions", &["diameter", "drill"][..]), ("diff_pair_dimensions", &["width", "gap", "via_gap"][..])] {
            let Some(Value::Array(entries)) = self.get(&format!("{BP}{list}")).cloned() else { continue };
            let kept = entries.iter().filter(|entry| !crate::http_lib::connection::json_empty(entry) && entry.is_object() && keys.iter().all(|key| entry.get(*key).is_some()));
            let entries = kept.map(|entry| Value::Object(keys.iter().map(|key| (key.to_string(), round_trip(&entry[*key]))).collect())).collect();
            self.set(&format!("{BP}{list}"), Value::Array(entries));
        }
        if let Some(Value::Array(entries)) = self.get(&format!("{BP}drc_exclusions")).cloned() {
            let mut exclusions: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
            for entry in &entries {
                match entry {
                    Value::Array(pair) => {
                        let serialized = pair.first().and_then(Value::as_str).unwrap_or_default().to_string();
                        exclusions.insert(serialized, pair.get(1).and_then(Value::as_str).unwrap_or_default().to_string());
                    }
                    Value::String(serialized) => {
                        exclusions.entry(serialized.clone()).or_default();
                    }
                    _ => {}
                }
            }
            self.set(&format!("{BP}drc_exclusions"), Value::Array(exclusions.into_iter().map(|(entry, comment)| json!([entry, comment])).collect()));
        }
    }
}

fn json_at_mut<'a>(document: &'a mut Value, path: &str) -> Option<&'a mut Value> {
    document.pointer_mut(&format!("/{}", path.replace('.', "/")))
}
