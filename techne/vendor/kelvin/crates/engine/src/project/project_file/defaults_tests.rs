use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::ProjectFile;

fn corpus_files() -> Vec<PathBuf> {
    let root = crate::test_ref::reference("kicad");
    let mut found = Vec::new();
    let mut pending = vec![root.join("demos"), root.join("qa/data")];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "kicad_pro") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn leaves(value: &Value, path: &str, out: &mut BTreeMap<String, Value>) {
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (key, member) in map {
                leaves(member, &if path.is_empty() { key.clone() } else { format!("{path}.{key}") }, out);
            }
        }
        _ => {
            out.insert(path.to_owned(), value.clone());
        }
    }
}

fn read(path: &Path) -> Option<ProjectFile> {
    let file = ProjectFile::parse(&std::fs::read_to_string(path).ok()?).ok()?;
    (file.schema_version() == Some(3)).then_some(file)
}

fn defaults_of(board: bool, schematic: bool) -> BTreeMap<String, Value> {
    let mut file = ProjectFile::parse("{}").unwrap();
    file.apply_defaults(board, schematic);
    let mut out = BTreeMap::new();
    leaves(&file.document, "", &mut out);
    out
}

const NOT_PARAMS: [&str; 6] = ["meta.", "text_variables.", "schematic.bus_aliases.", "net_settings.netclass_assignments.", "net_settings.net_colors.", "board.design_settings.rule_severitieslegacy"];

const UNREGISTERED: [&str; 52] = [
    "board.design_settings.defaults.zones.45_degree_only",
    "board.design_settings.meta.filename",
    "board.design_settings.rule_severities.assertion_failure",
    "board.design_settings.rule_severities.footprint_scaled_with_pads",
    "board.design_settings.rule_severities.hole_near_hole",
    "board.design_settings.rule_severities.net_chain_return_path",
    "board.design_settings.rule_severities.net_chain_stub_length",
    "board.design_settings.rule_severities.via_diameter",
    "board.design_settings.rule_severities.zone_has_empty_net",
    "board.design_settings.rules.allow_blind_buried_vias",
    "board.design_settings.rules.allow_microvias",
    "erc.rule_severities.bus_label_syntax",
    "erc.rule_severities.conflicting_netclasses",
    "erc.rule_severities.global_label_dangling",
    "erc.rule_severities.overlapping_rule_areas",
    "erc.rule_severities.pin_map_bad_pad",
    "erc.rule_severities.pin_map_duplicate_pad",
    "erc.rule_severities.pin_map_stale_pin",
    "erc.rule_severities.pin_map_unmapped_pin",
    "board.design_settings.defaults",
    "board.design_settings.rule_severities.keepout_disallow",
    "board.design_settings.rule_severities.overlapping_pads",
    "board.design_settings.rule_severities.thermal_via",
    "board.design_settings.rules",
    "board.design_settings.rules.min_via_annulus",
    "board.design_settings.rules.solder_mask_clearance",
    "board.design_settings.rules.solder_mask_min_width",
    "board.design_settings.rules.solder_paste_clearance",
    "board.design_settings.rules.solder_paste_margin_ratio",
    "erc.rule_severities.bus_enissue23346_needed",
    "erc.rule_severities.connections_identical",
    "erc.rule_severities.different_unit_value",
    "erc.rule_severities.label_single_pin",
    "net_settings.hidden_nets",
    "schematic.drawing.default_bus_thickness",
    "schematic.drawing.default_junction_size",
    "schematic.drawing.default_wire_thickness",
    "schematic.net_format_name",
    "schematic.ngspice.fix_passive_vals",
    "schematic.space_save_all_events",
    "schematic.spice_adjust_passive_values",
    "schematic.spice_current_sheet_as_root",
    "schematic.spice_external_command",
    "schematic.spice_model_current_sheet_as_root",
    "schematic.spice_save_all_currents",
    "schematic.spice_save_all_dissipations",
    "schematic.spice_save_all_voltages",
    "time_domain_parameters.delay_profiles_user_defined",
    "time_domain_parameters.meta.version",
    "time_domain_parameters.via_override_parameters",
    "legacy.common.NetDir",
    "board.design_settings.zones_use_no_outline",
];

const DIFFER_IN_FILES_OF_OLDER_VERSIONS: [&str; 5] = [
    "board.design_settings.rule_severities.npth_inside_courtyard",
    "board.design_settings.rule_severities.pth_inside_courtyard",
    "board.design_settings.rules.min_track_width",
    "board.design_settings.teardrop_parameters",
    "schematic.bom_settings.fields_ordered",
];

const UNREGISTERED_FAMILIES: [&str; 3] = ["pcbnew.last_paths.", "net_settings.net_chain_classes", "pcbnew.find_by_properties"];

#[test]
fn a_file_without_params_gets_every_key_and_value_that_the_kicad_saved_files_of_the_corpus_hold() {
    let files: Vec<ProjectFile> = corpus_files().iter().filter_map(|path| read(path)).collect();
    assert!(!files.is_empty(), "the corpus holds project files");
    let defaults = defaults_of(true, true);
    let mut present: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
    for file in &files {
        let mut own = BTreeMap::new();
        leaves(&file.document, "", &mut own);
        for (path, value) in own {
            if NOT_PARAMS.iter().any(|prefix| path.starts_with(prefix)) {
                continue;
            }
            if defaults.contains_key(&path) {
                present.entry(path).or_default().push(value);
            } else if !UNREGISTERED.contains(&path.as_str()) && !UNREGISTERED_FAMILIES.iter().any(|prefix| path.starts_with(prefix)) {
                *unknown.entry(path).or_default() += 1;
            }
        }
    }
    let absent: Vec<&String> = defaults.keys().filter(|path| !present.contains_key(*path)).collect();
    assert!(absent.is_empty(), "keys that no KiCad file of the corpus holds: {absent:?}");
    let missing: Vec<&String> = unknown.keys().collect();
    assert!(missing.is_empty(), "keys that the corpus holds and the table lacks: {missing:?}");
    let mut wrong = Vec::new();
    for (path, values) in &present {
        let mut counts: Vec<(&Value, usize)> = Vec::new();
        for value in values {
            match counts.iter_mut().find(|(seen, _)| *seen == value) {
                Some(entry) => entry.1 += 1,
                None => counts.push((value, 1)),
            }
        }
        let most = counts.iter().map(|entry| entry.1).max().unwrap_or(0);
        let ours = counts.iter().find(|(value, _)| **value == defaults[path]).map_or(0, |entry| entry.1);
        if ours < most && !DIFFER_IN_FILES_OF_OLDER_VERSIONS.contains(&path.as_str()) {
            wrong.push(format!("{path}: default {} held by {ours} of {} files, the most common value by {most}", defaults[path], values.len()));
        }
    }
    assert!(wrong.is_empty(), "defaults that differ from the most common value:\n{}", wrong.join("\n"));
}

#[test]
fn missing_params_are_added_and_present_params_stay() {
    let mut file = ProjectFile::parse(
        &json!({
            "meta": { "version": 3 },
            "board": { "design_settings": { "rules": { "min_clearance": 0.15 }, "rule_severities": { "clearance": "warning" } } },
            "text_variables": { "A": "1" },
        })
        .to_string(),
    )
    .unwrap();
    file.apply_defaults(true, false);
    assert_eq!(file.get("board.design_settings.rules.min_clearance"), Some(&json!(0.15)));
    assert_eq!(file.get("board.design_settings.rules.min_track_width"), Some(&json!(0.2)));
    assert_eq!(file.get("board.design_settings.rule_severities.clearance"), Some(&json!("warning")));
    assert_eq!(file.get("board.design_settings.rule_severities.annular_width"), Some(&json!("error")));
    assert_eq!(file.get("text_variables"), Some(&json!({ "A": "1" })));
    assert!(file.get("erc").is_none());
    assert!(file.get("schematic.drawing").is_none());
    file.apply_defaults(true, true);
    assert_eq!(file.get("erc.rule_severities.endpoint_off_grid"), Some(&json!("warning")));
    assert_eq!(file.get("schematic.drawing.junction_size_choice"), Some(&json!(3)));
}
