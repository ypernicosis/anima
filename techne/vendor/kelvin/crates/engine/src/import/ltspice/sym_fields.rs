// Port of KiCad 10.0.8 eeschema/sch_io/ltspice/sch_io_ltspice_parser.cpp: AddSymFields.

use std::path::Path;

use crate::sch::field::{Field, FieldId};
use crate::sch::symbol::Symbol;

use super::model::{Justification, LtSymbol};
use super::text_util::{convert_pwl_file_to_ngspice, set_text_justification, to_kicad_font_size, to_kicad_point, tokenize_quoted};

fn add_field(symbol: &mut Symbol, name: &str, value: &str) {
    let ordinal = symbol.next_field_ordinal();
    let mut field = Field::new(FieldId::User, name, ordinal);
    field.text.visible = false;
    field.set_text(value);
    symbol.fields.push(field);
}

fn setup_non_inferred_passive(symbol: &mut Symbol, device: &str, value_key: &str) {
    add_field(symbol, "Sim.Device", device);
    add_field(symbol, "Sim.Params", &format!("{value_key}=${{VALUE}}"));
}

fn setup_behavioral(symbol: &mut Symbol, device: &str, kind: &str, value: &str) {
    symbol.field_mut(FieldId::Value).set_text("${Sim.Params}");
    add_field(symbol, "Sim.Device", device);
    add_field(symbol, "Sim.Type", kind);
    add_field(symbol, "Sim.Params", value);
}

fn before_first(text: &str, separator: char) -> (&str, &str) {
    text.split_once(separator).unwrap_or((text, ""))
}

fn pwl_source(value: &str, value2: &str, reports: &mut Vec<String>) -> Option<(String, String)> {
    let upper = value.to_uppercase();
    let mut pwl_args = upper.strip_prefix("PWL ")?.to_string();
    if !upper.contains("FILE=") {
        return None;
    }
    if !value2.is_empty() {
        pwl_args.push(' ');
        pwl_args.push_str(value2);
    }
    let pwl_args = pwl_args.trim().to_string();
    let mut file_ref = String::new();
    for arg in tokenize_quoted(&pwl_args) {
        let (arg_key, arg_value) = before_first(&arg, '=');
        let arg_value = if arg_value.len() >= 2 && arg_value.starts_with('"') && arg_value.ends_with('"') {
            &arg_value[1..arg_value.len() - 1]
        } else {
            arg_value
        };
        if arg_key.to_uppercase() != "FILE" || arg_value.is_empty() {
            continue;
        }
        let source = Path::new(arg_value);
        let stem = source.file_stem().map(|name| name.to_string_lossy().to_lowercase().replace(' ', "_")).unwrap_or_default();
        let extension = source.extension().map(|ext| ext.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mut converted_name = format!("{stem}_ngspice");
        if !extension.is_empty() {
            converted_name.push('.');
            converted_name.push_str(&extension);
        }
        let converted = source.with_file_name(converted_name);
        if source.is_file() && !convert_pwl_file_to_ngspice(source, &converted) {
            reports.push(format!("Failed to convert PWL data file to ngspice format: {}", source.display()));
        }
        file_ref = converted.to_string_lossy().replace('\\', "/");
    }
    Some(("X".to_string(), format!("pwl_file file=\\\"{file_ref}\\\" timerelative=1")))
}

pub fn add_sym_fields(lt_symbol: &LtSymbol, symbol: &mut Symbol, reports: &mut Vec<String>) {
    let symbol_name = lt_symbol.name.to_uppercase();
    let mut kind = lt_symbol.attribute("TYPE").to_uppercase();
    let mut prefix = lt_symbol.attribute("PREFIX").to_uppercase();
    let inst_name = lt_symbol.attribute("INSTNAME").to_uppercase();
    let mut value = lt_symbol.attribute("VALUE");
    let mut value2 = lt_symbol.attribute("VALUE2");
    if value.is_empty() {
        value = std::mem::take(&mut value2);
    }

    match prefix.as_str() {
        "R" | "C" | "L" => setup_non_inferred_passive(symbol, &prefix.clone(), &prefix.clone()),
        "E" | "F" | "G" | "H" => setup_non_inferred_passive(symbol, &prefix.clone(), "gain"),
        "B" => {
            if symbol_name.starts_with("BV") {
                setup_behavioral(symbol, "V", "=", &value);
            } else if symbol_name.starts_with("BI") {
                setup_behavioral(symbol, "I", "=", &value);
            }
        }
        "T" => {
            symbol.field_mut(FieldId::Value).set_text("${Sim.Params}");
            add_field(symbol, "Sim.Device", "TLINE");
            add_field(symbol, "Sim.Params", &value);
        }
        _ if prefix == "V" || symbol_name == "I" => {
            add_field(symbol, "Sim.Device", "SPICE");
            if let Some((new_prefix, new_value)) = pwl_source(&value, &value2, reports) {
                prefix = new_prefix;
                value2 = String::new();
                value = new_value;
            }
            let mut sim_params = format!("type=\"{prefix}\" ");
            if value2.is_empty() {
                sim_params.push_str("model=\"${VALUE}\" ");
            } else {
                sim_params.push_str("model=\"${VALUE} ${VALUE2}\" ");
            }
            add_field(symbol, "Sim.Params", &sim_params);
        }
        _ => {
            let lib_file = lt_symbol.attribute("MODELFILE");
            if prefix == "X" {
                kind = "X".to_string();
            } else if lib_file.is_empty() && kind.is_empty() {
                kind = symbol_name.clone();
            }
            if !lib_file.is_empty() {
                add_field(symbol, "Sim.Library", &lib_file);
                add_field(symbol, "Sim.Name", &symbol_name);
            }
            let spice_line = lt_symbol.attribute("SPICELINE");
            if kind == "X" {
                add_field(symbol, "Sim.Device", "SUBCKT");
                if !spice_line.is_empty() {
                    add_field(symbol, "Sim.Params", &spice_line);
                }
            } else {
                add_field(symbol, "Sim.Device", "SPICE");
                if !spice_line.is_empty() {
                    add_field(symbol, "Sim.Params", &spice_line);
                } else {
                    add_field(symbol, "Sim.Params", &format!("model=\"{value}\""));
                }
            }
        }
    }

    symbol.field_mut(FieldId::Reference).set_text(&inst_name);
    symbol.field_mut(FieldId::Value).set_text(&value);
    if !value2.is_empty() {
        add_field(symbol, "Value2", &value2);
    }

    for window in &lt_symbol.windows {
        let index = match window.window_number {
            0 => symbol.fields.iter().position(|field| field.id == FieldId::Reference),
            3 => symbol.fields.iter().position(|field| field.id == FieldId::Value),
            38 => symbol.field_by_name("Sim.Name"),
            39 => symbol.field_by_name("Sim.Params"),
            _ => None,
        };
        let Some(index) = index else { continue };
        let field = &mut symbol.fields[index];
        field.text.pos = to_kicad_point(window.position);
        field.text.set_text_size(to_kicad_font_size(window.font_size), true);
        if window.justification == Justification::None {
            field.text.visible = false;
        }
        set_text_justification(&mut field.text, window.justification);
    }
}
