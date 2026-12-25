// Port of KiCad 10.0.8 eeschema/sch_edit_frame.cpp (SCH_EDIT_FRAME::RefreshOperatingPointDisplay: the voltage of each net on its longest wire, the current of a two-pin symbol on its first pin) with eeschema/schematic.cpp (SCHEMATIC::GetOperatingPoint).

use std::collections::HashMap;

use kelvin_engine::kiid::Kiid;
use kelvin_engine::sch::connectivity::items::ItemType;
use kelvin_engine::sch::field::FieldId;
use kelvin_engine::sch::hierarchy::Schematic;
use kelvin_engine::sch::common::unescape_string;
use kelvin_engine::sch::netlist::spice::{convert_to_spice_markup, symbol_model_input};
use kelvin_engine::sch::operating_point::{SimProject, model_pin_signals};
use kelvin_engine::sch::screen::SchItem;
use kelvin_engine::sim::spice_value::{PFX_NONE, SpiceValue, SpiceValueFormat};

use super::nets::with_graph;
use super::settings::SchematicSettings;

const PRECISION: i32 = 3;

fn get_operating_point(values: &HashMap<String, f64>, name: &str, range: &str) -> String {
    let spice_name = convert_to_spice_markup(&name.to_lowercase());
    if spice_name == "gnd" || spice_name == "0" {
        return String::new();
    }
    match values.get(&spice_name) {
        Some(&value) => SpiceValue::new(value, PFX_NONE).to_formatted_string(&SpiceValueFormat { precision: PRECISION, range: range.to_owned() }),
        None if values.is_empty() => "--".to_owned(),
        None => "?".to_owned(),
    }
}

fn shown(text: &str) -> bool {
    !text.is_empty() && text != "--" && text != "?"
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OperatingOverlay {
    pub voltages: HashMap<Kiid, String>,
    pub currents: HashMap<Kiid, String>,
}

pub fn operating_point_overlay(schematic: &Schematic, settings: &SchematicSettings, values: &HashMap<String, f64>) -> Vec<OperatingOverlay> {
    with_graph(schematic, settings, |graph| {
        let design = graph.design;
        let mut sheets = vec![OperatingOverlay::default(); design.sheets.len()];
        let project_dir = schematic.screens.get(schematic.top_levels[0].screen).and_then(|root| root.file.parent()).filter(|dir| !dir.as_os_str().is_empty());
        let sim_project = SimProject { dir: project_dir, text_vars: &design.text_vars };
        for (sheet, overlay) in sheets.iter_mut().enumerate() {
            if design.excluded_from_sim(sheet) {
                continue;
            }
            let screen_index = design.sheets[sheet].screen;
            let screen = design.screen(screen_index);
            for item in &screen.items {
                let SchItem::Symbol(symbol) = item else { continue };
                let reference = symbol.fields.iter().find(|field| field.id == FieldId::Reference).map(|field| field.text.text.as_str()).unwrap_or_default();
                if reference.starts_with('#') || symbol.excluded_from_sim {
                    continue;
                }
                if symbol.pins.len() == 2 {
                    let text = get_operating_point(values, reference, "~A");
                    if shown(&text) {
                        overlay.currents.insert(symbol.pins[0].uuid, text);
                    }
                    continue;
                }
                let reference = design.symbol_ref(screen_index, symbol, sheet, false);
                let resolve = |text: &str, depth: i32| design.symbol_text(screen_index, symbol, &unescape_string(text), sheet, depth);
                let input = symbol_model_input(design, screen_index, symbol, sheet, sheet);
                for (number, signal) in model_pin_signals(&reference, input, Some(&resolve), 0, &sim_project) {
                    let text = get_operating_point(values, &signal, "~A");
                    if let (true, Some(pin)) = (shown(&text), symbol.pins.iter().find(|pin| pin.number == number)) {
                        overlay.currents.insert(pin.uuid, text);
                    }
                }
            }
        }
        for (name, subgraphs) in &graph.net_name_to_subgraphs {
            let text = get_operating_point(values, name, "~V");
            if !shown(&text) {
                continue;
            }
            for &sg in subgraphs {
                let subgraph = &graph.subgraphs[sg];
                if design.excluded_from_sim(subgraph.sheet) {
                    continue;
                }
                let mut longest: Option<(f64, Kiid)> = None;
                for &id in &subgraph.items {
                    let entry = &graph.table.items[id];
                    if entry.ty != ItemType::Wire {
                        continue;
                    }
                    let Some(SchItem::Line(line)) = design.screen(entry.screen).items.get(entry.index) else { continue };
                    let (dx, dy) = (f64::from(line.end.x) - f64::from(line.start.x), f64::from(line.end.y) - f64::from(line.start.y));
                    let length = dx.hypot(dy).round();
                    if longest.is_none_or(|(best, _)| length > best) {
                        longest = Some((length, line.uuid));
                    }
                }
                if let (Some((_, uuid)), Some(overlay)) = (longest, sheets.get_mut(subgraph.sheet)) {
                    overlay.voltages.insert(uuid, text.clone());
                }
            }
        }
        sheets
    })
}
