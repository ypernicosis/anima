// Port of KiCad 10.0.8 eeschema/sim/sim_model.cpp (SIM_MODEL::MigrateSimModel for a schematic symbol).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::project::env_vars::Environment;
use crate::geom::util::ki_round;
use crate::sch::bounding_box::symbol_field_bbox;
use crate::sch::connectivity::design::Design;
use crate::sch::common::{EdaText, HAlign};
use crate::sch::field::{Field, FieldId};
use crate::sch::hierarchy::Schematic;
use crate::sch::lib_symbol::{LibItem, str_num_cmp_ignore_case};
use crate::sch::screen::SchItem;
use crate::sch::std_sort;
use crate::sch::symbol::Symbol;

use super::lib_mgr::SimLibMgr;
use super::model::{
    SIM_DEVICE_FIELD, SIM_DEVICE_SUBTYPE_FIELD, SIM_LEGACY_ENABLE_FIELD, SIM_LEGACY_LIBRARY_FIELD, SIM_LEGACY_MODEL_FIELD,
    SIM_LEGACY_PINS_FIELD, SIM_LEGACY_PRIMITIVE_FIELD, SIM_LIBRARY_FIELD, SIM_NAME_FIELD, SIM_PARAMS_FIELD, SIM_PINS_FIELD, SimModel,
    strtol,
};
use super::types::{ALL_TYPES, DeviceType, device_info, spice_info, type_info};
use super::value::Notation;
use super::Reporter;

#[derive(Clone)]
struct FieldInfo {
    text: String,
    look: EdaText,
}

impl FieldInfo {
    fn new() -> FieldInfo {
        let mut look = EdaText::new("");
        look.visible = false;
        FieldInfo { text: String::new(), look }
    }

    fn from_field(text: String, field: &Field) -> FieldInfo {
        FieldInfo { text, look: field.text.clone() }
    }

    fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    fn add_to(&self, symbol: &mut Symbol, name: &str) {
        let mut field = Field::new(FieldId::User, name, symbol.next_field_ordinal());
        field.text = self.look.clone();
        field.text.text = self.text.clone();
        field.text.hyperlink.clear();
        symbol.fields.push(field);
    }
}

fn field<'s>(symbol: &'s Symbol, name: &str) -> Option<&'s Field> {
    symbol.field_by_name(name).map(|index| &symbol.fields[index])
}

fn field_mut<'s>(symbol: &'s mut Symbol, name: &str) -> Option<&'s mut Field> {
    symbol.field_by_name(name).map(|index| &mut symbol.fields[index])
}

fn remove_field(symbol: &mut Symbol, name: &str) {
    if let Some(index) = symbol.fields.iter().position(|f| !f.id.is_mandatory() && f.name == name) {
        symbol.fields.remove(index);
    }
}

fn value_field(symbol: &mut Symbol) -> Option<&mut Field> {
    symbol.fields.iter_mut().find(|f| f.id == FieldId::Value)
}

pub fn tokenize<'t>(text: &'t str, delimiters: &str, return_empty: bool) -> Vec<&'t str> {
    let mut tokens: Vec<&str> = text.split(|c| delimiters.contains(c)).collect();
    if return_empty {
        while tokens.last().is_some_and(|t| t.is_empty()) {
            tokens.pop();
        }
        tokens
    } else {
        tokens.retain(|t| !t.is_empty());
        tokens
    }
}

fn string_split(text: &str, splitter: char) -> Vec<&str> {
    let mut pieces: Vec<&str> = text.split(splitter).collect();
    if pieces.last().is_some_and(|p| p.is_empty()) {
        pieces.pop();
    }
    pieces
}

static MEG: LazyLock<Regex> = LazyLock::new(|| Regex::new("([^a-z])(M)(e|E)(g|G)($|[^a-z])").expect("the Meg pattern is valid"));

fn si_value(text: &str) -> String {
    MEG.replace_all(text, "${1}${2}${5}").into_owned()
}

fn default_pin_map(source_pins: &[String]) -> String {
    source_pins.iter().enumerate().map(|(ii, number)| format!("{number}={}", ii + 1)).collect::<Vec<_>>().join(" ")
}

pub fn migrate_sim_models(schematic: &mut Schematic, project_dir: Option<&Path>, environment: &Environment, text_vars: &BTreeMap<String, String>) {
    let shown_subtypes = shown_subtypes(schematic, text_vars);
    let current_sheet = schematic.hierarchy.first().map(|sheet| sheet.path.clone()).unwrap_or_default();
    for (screen_index, loaded) in schematic.screens.iter_mut().enumerate() {
        let screen = &mut loaded.screen;
        for index in 0..screen.items.len() {
            let SchItem::Symbol(symbol) = &screen.items[index] else { continue };
            if !migration_touches(symbol, shown_subtypes.contains_key(&(screen_index, index))) {
                continue;
            }
            let lib = screen.lib_symbols.get(&symbol.sch_symbol_library_name());
            let unit = symbol.instance(&current_sheet).map_or(symbol.unit, |instance| instance.unit);
            let pins: Vec<String> = symbol
                .pins
                .iter()
                .filter(|pin| {
                    let pin_unit = match pin.lib_pin.and_then(|i| lib.and_then(|lib| lib.items.get(i))) {
                        Some(LibItem::Pin(lib_pin)) => lib_pin.unit,
                        _ => 0,
                    };
                    !(unit != 0 && pin_unit != 0 && pin_unit != unit)
                })
                .map(|pin| pin.number.clone())
                .collect();
            let SchItem::Symbol(symbol) = &mut screen.items[index] else { continue };
            migrate_sim_model(symbol, pins, project_dir, environment, shown_subtypes.get(&(screen_index, index)).cloned());
        }
    }
}

const MIGRATED_FIELDS: [&str; 12] = [
    SIM_DEVICE_FIELD,
    SIM_PINS_FIELD,
    SIM_PARAMS_FIELD,
    SIM_LEGACY_PRIMITIVE_FIELD,
    SIM_LEGACY_PINS_FIELD,
    SIM_LEGACY_MODEL_FIELD,
    SIM_LEGACY_ENABLE_FIELD,
    SIM_LEGACY_LIBRARY_FIELD,
    "Sim_Type",
    "Sim_Device",
    "Sim_Pins",
    "Sim_Params",
];

fn migration_touches(symbol: &Symbol, shown_subtype: bool) -> bool {
    shown_subtype || symbol.fields.iter().any(|field| !field.id.is_mandatory() && MIGRATED_FIELDS.contains(&field.name.as_str()))
}

fn shown_subtypes(schematic: &Schematic, text_vars: &BTreeMap<String, String>) -> HashMap<(usize, usize), String> {
    let design = Design::new(schematic, Vec::new(), text_vars.clone());
    let mut shown = HashMap::new();
    for (screen_index, loaded) in schematic.screens.iter().enumerate() {
        for (index, item) in loaded.screen.items.iter().enumerate() {
            let SchItem::Symbol(symbol) = item else { continue };
            if let Some(field) = field(symbol, SIM_DEVICE_SUBTYPE_FIELD) {
                let text = if schematic.hierarchy.is_empty() { field.text.text.clone() } else { design.symbol_field_text(screen_index, symbol, field, 0) };
                shown.insert((screen_index, index), text);
            }
        }
    }
    shown
}

pub fn migrate_sim_model(symbol: &mut Symbol, mut source_pins: Vec<String>, project_dir: Option<&Path>, environment: &Environment, shown_subtype: Option<String>) {
    let has = |symbol: &Symbol, name: &str| field(symbol, name).is_some();
    if has(symbol, SIM_DEVICE_FIELD) || shown_subtype.is_some() || has(symbol, SIM_PINS_FIELD) || has(symbol, SIM_PARAMS_FIELD) {
        migrate_current_fields(symbol, shown_subtype);
        return;
    }

    let prefix = symbol.prefix.clone();
    let mut sorted = false;
    let mut sort_source_pins = |pins: &mut Vec<String>| {
        if !sorted {
            std_sort::sort_by(pins, |a, b| str_num_cmp_ignore_case(a, b).is_lt());
        }
        sorted = true;
    };

    let mut device_info_ = FieldInfo::new();
    let mut model_info = FieldInfo::new();
    let mut subtype_info = FieldInfo::new();
    let mut lib_info = FieldInfo::new();
    let mut params_info = FieldInfo::new();
    let mut pin_map_info = FieldInfo::new();
    let mut model_from_value_field = false;

    let legacy = [SIM_LEGACY_PRIMITIVE_FIELD, SIM_LEGACY_PINS_FIELD, SIM_LEGACY_MODEL_FIELD, SIM_LEGACY_ENABLE_FIELD, SIM_LEGACY_LIBRARY_FIELD];
    if !legacy.iter().any(|name| has(symbol, name)) {
        migrate_v7_development_fields(symbol, &prefix, &mut source_pins, &mut sort_source_pins);
        return;
    }
    if let Some(primitive) = field(symbol, SIM_LEGACY_PRIMITIVE_FIELD) {
        device_info_ = FieldInfo::from_field(primitive.text.text.clone(), primitive);
        remove_field(symbol, SIM_LEGACY_PRIMITIVE_FIELD);
    }
    if let Some(node_sequence) = field(symbol, SIM_LEGACY_PINS_FIELD) {
        let mut pin_map = String::new();
        for (index, token) in tokenize(&node_sequence.text.text, "{:,; }", true).into_iter().enumerate() {
            if index > 0 {
                pin_map.push(' ');
            }
            pin_map.push_str(&format!("{}={}", strtol(token), index + 1));
        }
        pin_map_info = FieldInfo::from_field(pin_map, node_sequence);
        remove_field(symbol, SIM_LEGACY_PINS_FIELD);
    }
    if let Some(model) = field(symbol, SIM_LEGACY_MODEL_FIELD) {
        model_info = FieldInfo::from_field(si_value(&model.text.text), model);
        remove_field(symbol, SIM_LEGACY_MODEL_FIELD);
    } else if let Some(value) = symbol.fields.iter().find(|f| f.id == FieldId::Value) {
        model_info = FieldInfo::from_field(si_value(&value.text.text), value);
        model_from_value_field = true;
    }
    if let Some(lib_file) = field(symbol, SIM_LEGACY_LIBRARY_FIELD) {
        lib_info = FieldInfo::from_field(lib_file.text.text.clone(), lib_file);
        remove_field(symbol, SIM_LEGACY_LIBRARY_FIELD);
    }

    let device = device_info_.text.trim().to_string();
    device_info_.text = device.clone();
    let lib = lib_info.text.trim().to_string();
    lib_info.text = lib.clone();
    let mut model = model_info.text.trim().to_string();
    model_info.text = model.clone();
    let mut model_line_params = String::new();

    let mut library_model = false;
    let mut inferred_model = false;
    let mut internal_model = false;

    if !lib.is_empty() {
        let mut lib_mgr = SimLibMgr::new(project_dir.map(Path::to_path_buf), environment.clone());
        if let Some((name, params)) = model.split_once(' ') {
            model_line_params = params.to_string();
            model = name.to_string();
        }
        model_info.text = model.clone();
        sort_source_pins(&mut source_pins);
        let mut reporter = Reporter::default();
        let sim_model = lib_mgr.create_library_model(&lib, &model, &[], None, 0, &source_pins, &mut reporter);
        library_model = !reporter.has_message() && sim_model.is_ok();
        if pin_map_info.is_empty() {
            pin_map_info.text = sim_model.map_or(String::new(), |m| m.model.generate_pins());
            if pin_map_info.is_empty() {
                pin_map_info.text = default_pin_map(&source_pins);
            }
        }
    } else if matches!(device.as_str(), "R" | "L" | "C" | "V" | "I") && prefix.starts_with(device.as_str()) && model_from_value_field {
        inferred_model = true;
    } else if device == "V" || device == "I" {
        let tokens = tokenize(&model, "() ", false);
        if let Some(first) = tokens.first() {
            subtype_info.text = first.to_uppercase();
            let rest = &tokens[1..];
            let candidate = ALL_TYPES.into_iter().find(|&t| device == spice_info(t).item_type && subtype_info.text == spice_info(t).function_name);
            if let Some(model_type) = candidate {
                let mut sim_model = SimModel::create_type(model_type);
                if subtype_info.text == "DC" && rest.len() == 1 {
                    if let Some(value) = value_field(symbol) {
                        value.set_text(rest[0]);
                    }
                    model_from_value_field = false;
                    internal_model = true;
                } else if rest.len() <= sim_model.get_param_count() {
                    for (ii, token) in rest.iter().enumerate() {
                        sim_model.set_param_value(ii, token, Notation::Spice);
                    }
                    subtype_info.text = type_info(model_type).field_value.to_string();
                    params_info = model_info.clone();
                    params_info.text = sim_model.generate_params();
                    internal_model = true;
                }
                if internal_model && pin_map_info.is_empty() {
                    sort_source_pins(&mut source_pins);
                    sim_model.create_pins(&source_pins);
                    pin_map_info.text = sim_model.generate_pins();
                }
            }
        }
    }

    if library_model {
        lib_info.add_to(symbol, SIM_LIBRARY_FIELD);
        model_info.add_to(symbol, SIM_NAME_FIELD);
        if !model_line_params.is_empty() {
            let name_field = symbol.fields.last().expect("the name field was added");
            let name_bbox = symbol_field_bbox(symbol, name_field, &name_field.text.text);
            params_info = model_info.clone();
            params_info.look.pos.x += name_bbox.width() as i32;
            params_info.text = model_line_params;
            let name_width = name_bbox.width() as i32 + ki_round(name_bbox.height() as f64 * 1.25);
            if name_field.text.h_align == HAlign::Right {
                params_info.look.pos.x -= name_width;
            } else {
                params_info.look.pos.x += name_width;
            }
            params_info.add_to(symbol, SIM_PARAMS_FIELD);
        }
        if model_from_value_field && let Some(value) = value_field(symbol) {
            value.set_text("${SIM.NAME}");
        }
    } else if inferred_model {
    } else if internal_model {
        device_info_.add_to(symbol, SIM_DEVICE_FIELD);
        if !subtype_info.text.is_empty() {
            subtype_info.add_to(symbol, SIM_DEVICE_SUBTYPE_FIELD);
        }
        if !params_info.is_empty() {
            params_info.add_to(symbol, SIM_PARAMS_FIELD);
        }
        if model_from_value_field && let Some(value) = value_field(symbol) {
            value.set_text("${SIM.PARAMS}");
        }
    } else {
        if device.is_empty() && lib.is_empty() {
            params_info = model_info.clone();
        } else {
            params_info.text = format!("type=\"{device}\" model=\"{model}\" lib=\"{lib}\"");
        }
        device_info_.text = device_info(DeviceType::Spice).field_value.to_string();
        device_info_.add_to(symbol, SIM_DEVICE_FIELD);
        params_info.add_to(symbol, SIM_PARAMS_FIELD);
        if model_from_value_field && let Some(value) = value_field(symbol) {
            value.set_text("${SIM.PARAMS}");
        }
        if pin_map_info.is_empty() {
            sort_source_pins(&mut source_pins);
            pin_map_info.text = default_pin_map(&source_pins);
        }
    }
    if !pin_map_info.is_empty() {
        pin_map_info.add_to(symbol, SIM_PINS_FIELD);
    }
}

fn migrate_current_fields(symbol: &mut Symbol, shown_subtype: Option<String>) {
    let mut existing_subtype = shown_subtype.unwrap_or_default().to_uppercase();
    if existing_subtype == "POT"
        && let Some(pins) = field_mut(symbol, SIM_PINS_FIELD)
    {
        let pin_map = pins.text.text.replace("=+", "=r1").replace("=-", "=r0");
        pins.set_text(&pin_map);
    }
    if existing_subtype.starts_with("RAND") {
        existing_subtype = field(symbol, SIM_DEVICE_SUBTYPE_FIELD).map(|f| f.text.text.to_uppercase()).unwrap_or_default();
        if existing_subtype.contains("NORMAL") {
            existing_subtype = existing_subtype.replace("NORMAL", "GAUSSIAN");
            if let Some(subtype) = field_mut(symbol, SIM_DEVICE_SUBTYPE_FIELD) {
                subtype.set_text(&existing_subtype);
            }
        }
        if let Some(params_field) = field_mut(symbol, SIM_PARAMS_FIELD) {
            let mut params = params_field.text.text.to_lowercase();
            let mut count = 0;
            for (from, to) in [("min=0 ", ""), ("max=0 ", ""), ("dt=", "ts=")] {
                count += params.matches(from).count();
                params = params.replace(from, to);
            }
            if count > 0 {
                params_field.set_text(&params);
            }
        }
    }
    if existing_subtype == "MUTUAL" {
        remove_field(symbol, SIM_DEVICE_SUBTYPE_FIELD);
        match field_mut(symbol, SIM_DEVICE_FIELD) {
            Some(device) => device.set_text("K"),
            None => {
                let mut info = FieldInfo::new();
                info.text = "K".to_string();
                info.add_to(symbol, SIM_DEVICE_FIELD);
            }
        }
    }
}

fn migrate_v7_development_fields(symbol: &mut Symbol, prefix: &str, source_pins: &mut Vec<String>, sort_source_pins: &mut impl FnMut(&mut Vec<String>)) {
    if let Some(legacy_type) = field_mut(symbol, "Sim_Type") {
        legacy_type.set_name(SIM_DEVICE_SUBTYPE_FIELD);
    }
    if let Some(legacy_device) = field_mut(symbol, "Sim_Device") {
        legacy_device.set_name(SIM_DEVICE_FIELD);
    }
    if field(symbol, "Sim_Pins").is_some() {
        let is_passive = prefix.starts_with('R') || prefix.starts_with('L') || prefix.starts_with('C');
        sort_source_pins(source_pins);
        let legacy_pins = field_mut(symbol, "Sim_Pins").expect("the field was just found");
        let pin_indexes: Vec<String> = string_split(&legacy_pins.text.text, ' ').into_iter().map(str::to_string).collect();
        let pin_map = if is_passive && pin_indexes.len() == 2 && source_pins.len() == 2 {
            if pin_indexes[0] == "2" {
                format!("{}=- {}=+", source_pins[0], source_pins[1])
            } else {
                format!("{}=+ {}=-", source_pins[0], source_pins[1])
            }
        } else {
            pin_indexes.iter().zip(source_pins.iter()).map(|(index, number)| format!("{number}={index}")).collect::<Vec<_>>().join(" ")
        };
        legacy_pins.set_name(SIM_PINS_FIELD);
        legacy_pins.set_text(&pin_map);
    }
    if let Some(legacy_params) = field_mut(symbol, "Sim_Params") {
        legacy_params.set_name(SIM_PARAMS_FIELD);
    }
}
