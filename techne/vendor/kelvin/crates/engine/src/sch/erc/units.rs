// Port of KiCad 10.0.8 eeschema/erc/erc.cpp (TestMultiunitFootprints, TestMissingUnits, TestMultUnitPinConflicts,
// TestDuplicatePinNets, TestGroundPins, TestStackedPinNotation) with SCH_SHEET_LIST::GetMultiUnitSymbols of
// eeschema/sch_sheet_path.cpp.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::sch::connectivity::design::letter_sub_reference;
use crate::sch::connectivity::items::{ItemId, ItemType, expand_stacked_pin_notation, symbol_pins};
use crate::sch::field::FieldId;
use crate::sch::lib_symbol::{LibItem, PinType};

use super::Erc;
use super::item::{ErcCode, ErcItem, ItemRef};
use super::screens::SCH_SYMBOL_T;

pub(super) struct Reference {
    screen: usize,
    index: usize,
    sheet: usize,
    unit: i32,
    footprint: String,
}

impl Erc<'_, '_> {
    pub(super) fn screen_symbols(&self, screen: usize) -> Vec<usize> {
        self.screens.items_of_type(screen, SCH_SYMBOL_T)
    }

    pub(super) fn multi_unit_symbols(&self) -> BTreeMap<String, Vec<Reference>> {
        let design = self.netlist.design;
        let mut map: BTreeMap<String, Vec<Reference>> = BTreeMap::new();
        for &sheet in &self.netlist.loaded.hierarchy {
            let screen = design.sheets[sheet].screen;
            for index in self.screen_symbols(screen) {
                let symbol = design.symbol(screen, index);
                let Some(lib) = design.lib_symbol(screen, symbol) else { continue };
                if lib.unit_count <= 1 {
                    continue;
                }
                let reference = design.symbol_ref(screen, symbol, sheet, false);
                let reference = if reference.is_empty() { "DefRef?".to_string() } else { reference };
                if reference.ends_with('?') {
                    continue;
                }
                let footprint = symbol
                    .fields
                    .iter()
                    .find(|f| f.id == FieldId::Footprint)
                    .map_or(String::new(), |f| design.symbol_field_text(screen, symbol, f, sheet));
                let unit = design.unit_selection(symbol, sheet);
                map.entry(reference).or_default().push(Reference { screen, index, sheet, unit, footprint });
            }
        }
        map
    }

    pub(super) fn test_multiunit_footprints(&mut self) {
        let design = self.netlist.design;
        let mut markers = Vec::new();
        for references in self.ref_map.values() {
            let name = |r: &Reference| design.symbol_ref(r.screen, design.symbol(r.screen, r.index), r.sheet, true);
            let Some(unit) = references.iter().find(|r| !r.footprint.is_empty()) else { continue };
            let unit_name = name(unit);
            for second in references {
                if !second.footprint.is_empty() && unit.footprint != second.footprint {
                    let message = format!("Different footprints assigned to {unit_name} and {}", name(second));
                    let item = ErcItem::new(ErcCode::DifferentUnitFp)
                        .message(message)
                        .items(Some(ItemRef::whole(unit.screen, unit.index)), Some(ItemRef::whole(second.screen, second.index)));
                    markers.push((item, design.symbol(second.screen, second.index).position, second.screen));
                }
            }
        }
        for (item, position, screen) in markers {
            self.add_marker(item, position, screen);
        }
    }

    pub(super) fn test_missing_units(&mut self) {
        let design = self.netlist.design;
        let mut markers = Vec::new();
        for (reference, references) in &self.ref_map {
            let base = &references[0];
            let symbol = design.symbol(base.screen, base.index);
            let lib = design.lib_symbol(base.screen, symbol).expect("a multi-unit symbol has its library symbol");
            if references.len() as i32 == lib.unit_count {
                continue;
            }
            let instance_units: BTreeSet<i32> = references.iter().map(|r| r.unit).collect();
            let missing_units: BTreeSet<i32> = (1..=lib.unit_count).filter(|u| !instance_units.contains(u)).collect();
            let mut report = |units: &BTreeSet<i32>, template: &str, code: ErcCode| {
                let mut text = String::from("[ ");
                for (i, &unit) in units.iter().enumerate() {
                    if i == 3 {
                        text.push_str("...");
                        break;
                    }
                    let name = lib.unit_display_names.get(&unit).cloned().unwrap_or_else(|| letter_sub_reference(unit, 'A' as u32));
                    text.push_str(&name);
                    text.push_str(", ");
                }
                let keep = text.chars().count().saturating_sub(2);
                let mut text: String = text.chars().take(keep).collect();
                text.push_str(" ]");
                let message = template.replacen("%s", reference, 1).replacen("%s", &text, 1);
                let item = ErcItem::new(code)
                    .message(message)
                    .item(ItemRef::whole(base.screen, base.index))
                    .sheet_specific(base.sheet)
                    .sheets(base.sheet, None);
                markers.push((item, symbol.position, base.screen));
            };
            if !missing_units.is_empty() && self.settings.is_test_enabled(ErcCode::MissingUnit) {
                report(&missing_units, "Symbol %s has unplaced units %s", ErcCode::MissingUnit);
            }
            let (mut missing_power, mut missing_input, mut missing_bidi) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
            for &unit in &missing_units {
                let body_style = references
                    .iter()
                    .find(|r| r.unit == unit)
                    .map_or(0, |r| design.symbol(r.screen, r.index).body_style);
                for item in &lib.items {
                    let LibItem::Pin(pin) = item else { continue };
                    if (pin.unit != 0 && pin.unit != unit) || (body_style != 0 && pin.body_style != 0 && pin.body_style != body_style) {
                        continue;
                    }
                    match pin.kind {
                        PinType::PowerIn => missing_power.insert(unit),
                        PinType::Bidi => missing_bidi.insert(unit),
                        PinType::Input => missing_input.insert(unit),
                        _ => false,
                    };
                }
            }
            if !missing_power.is_empty() && self.settings.is_test_enabled(ErcCode::MissingPowerInputPin) {
                report(&missing_power, "Symbol %s has input power pins in units %s that are not placed", ErcCode::MissingPowerInputPin);
            }
            if !missing_input.is_empty() && self.settings.is_test_enabled(ErcCode::MissingInputPin) {
                report(&missing_input, "Symbol %s has input pins in units %s that are not placed", ErcCode::MissingInputPin);
            }
            if !missing_bidi.is_empty() && self.settings.is_test_enabled(ErcCode::MissingBidiPin) {
                report(&missing_bidi, "Symbol %s has bidirectional pins in units %s that are not placed", ErcCode::MissingBidiPin);
            }
        }
        for (item, position, screen) in markers {
            self.add_marker(item, position, screen);
        }
    }

    pub(super) fn test_mult_unit_pin_conflicts(&mut self) {
        let graph = &self.netlist.graph;
        let design = self.netlist.design;
        let mut markers = Vec::new();
        let mut pin_to_net: HashMap<String, (String, ItemId)> = HashMap::new();
        for ((net_name, _), subgraphs) in graph.net_map.iter() {
            for &sg in subgraphs {
                let sheet = graph.subgraphs[sg].sheet;
                for &id in &graph.subgraphs[sg].items {
                    let item = &graph.table.items[id];
                    if item.ty != ItemType::Pin {
                        continue;
                    }
                    let symbol = design.symbol(item.screen, item.index);
                    if design.lib_symbol(item.screen, symbol).is_none_or(|lib| lib.unit_count <= 1) {
                        continue;
                    }
                    let number = &item.pin.as_ref().expect("a pin item has pin data").number;
                    let name = format!("{}:{number}", design.symbol_ref(item.screen, symbol, sheet, false));
                    match pin_to_net.get(&name) {
                        None => {
                            pin_to_net.insert(name, (net_name.clone(), id));
                        }
                        Some((other_net, other_pin)) if other_net != net_name => {
                            let message = format!("Pin {number} is connected to both {net_name} and {other_net}");
                            let erc = ErcItem::new(ErcCode::DifferentUnitNet)
                                .message(message)
                                .items(Some(graph.item_ref(id)), Some(graph.item_ref(*other_pin)))
                                .sheet_specific(sheet)
                                .sheets(sheet, Some(sheet));
                            markers.push((erc, item.start, design.sheets[sheet].screen));
                        }
                        Some(_) => {}
                    }
                }
            }
        }
        for (item, position, screen) in markers {
            self.add_marker(item, position, screen);
        }
    }

    fn pins_with_nets(&self, screen: usize, index: usize, sheet: usize) -> Vec<(ItemId, String)> {
        let graph = &self.netlist.graph;
        let design = self.netlist.design;
        let symbol = design.symbol(screen, index);
        symbol_pins(&graph.table, design, screen, index, symbol, sheet)
            .into_iter()
            .map(|pin| {
                let net = graph.connection(pin, sheet).map_or(String::new(), |c| graph.conns.name(c, false).to_string());
                (pin, net)
            })
            .collect()
    }

    pub(super) fn test_duplicate_pin_nets(&mut self) {
        let design = self.netlist.design;
        for &sheet in &self.netlist.loaded.hierarchy {
            let screen = design.sheets[sheet].screen;
            self.for_each_of_type(screen, SCH_SYMBOL_T, |erc, index| {
                let symbol = design.symbol(screen, index);
                let Some(lib) = design.lib_symbol(screen, symbol) else { return };
                if lib.duplicate_pin_numbers_are_jumpers {
                    return;
                }
                let graph = &erc.netlist.graph;
                let mut markers = Vec::new();
                let mut by_number: BTreeMap<String, Vec<(ItemId, String)>> = BTreeMap::new();
                for (pin, net) in erc.pins_with_nets(screen, index, sheet) {
                    let number = graph.table.items[pin].pin.as_ref().expect("a pin item has pin data").number.clone();
                    by_number.entry(number).or_default().push((pin, net));
                }
                for (number, pairs) in by_number {
                    if pairs.len() < 2 {
                        continue;
                    }
                    let first_net = &pairs[0].1;
                    let Some((conflict, _)) = pairs[1..].iter().find(|(_, net)| net != first_net) else { continue };
                    let no_net = |net: &str| if net.is_empty() { "<no net>".to_string() } else { net.to_string() };
                    let message = format!(
                        "Pin {number} on symbol '{}' is connected to different nets: {} and {}",
                        design.symbol_ref(screen, symbol, sheet, false),
                        no_net(first_net),
                        no_net(&pairs[1].1)
                    );
                    let item = ErcItem::new(ErcCode::DuplicatePinError)
                        .message(message)
                        .items(Some(graph.item_ref(pairs[0].0)), Some(graph.item_ref(*conflict)))
                        .sheet_specific(sheet)
                        .sheets(sheet, Some(sheet));
                    markers.push((item, graph.table.items[pairs[0].0].start));
                }
                for (item, position) in markers {
                    erc.add_marker(item, position, screen);
                }
            });
        }
    }

    pub(super) fn test_ground_pins(&mut self) {
        let is_ground = |text: &str| {
            let upper = text.to_uppercase();
            upper.contains("GND") || upper == "EARTH" || upper.starts_with("EARTH_") || upper == "VSS" || upper == "VSSA"
        };
        let design = self.netlist.design;
        for &sheet in &self.netlist.loaded.hierarchy {
            let screen = design.sheets[sheet].screen;
            self.for_each_of_type(screen, SCH_SYMBOL_T, |erc, index| {
                let graph = &erc.netlist.graph;
                let mut has_ground_net = false;
                let mut mismatched = Vec::new();
                let mut markers = Vec::new();
                for (pin, net) in erc.pins_with_nets(screen, index, sheet) {
                    let data = graph.table.items[pin].pin.as_ref().expect("a pin item has pin data");
                    if !matches!(data.electrical, PinType::PowerOut | PinType::PowerIn) {
                        continue;
                    }
                    let net_is_ground = is_ground(&net);
                    has_ground_net |= net_is_ground;
                    if is_ground(&data.shown_name) && !net_is_ground {
                        mismatched.push(pin);
                    }
                }
                if has_ground_net {
                    for pin in mismatched {
                        let name = &graph.table.items[pin].pin.as_ref().expect("a pin item has pin data").shown_name;
                        let item = ErcItem::new(ErcCode::GroundPinNotGround)
                            .message(format!("Pin {name} not connected to ground net"))
                            .item(graph.item_ref(pin))
                            .sheet_specific(sheet)
                            .sheets(sheet, None);
                        markers.push((item, graph.table.items[pin].start));
                    }
                }
                for (item, position) in markers {
                    erc.add_marker(item, position, screen);
                }
            });
        }
    }

    pub(super) fn test_stacked_pin_notation(&mut self) {
        let design = self.netlist.design;
        for &sheet in &self.netlist.loaded.hierarchy {
            let screen = design.sheets[sheet].screen;
            self.for_each_of_type(screen, SCH_SYMBOL_T, |erc, index| {
                let graph = &erc.netlist.graph;
                let symbol = design.symbol(screen, index);
                let mut markers = Vec::new();
                for pin in symbol_pins(&graph.table, design, screen, index, symbol, sheet) {
                    let number = &graph.table.items[pin].pin.as_ref().expect("a pin item has pin data").number;
                    if !expand_stacked_pin_notation(number).1 {
                        let item = ErcItem::new(ErcCode::StackedPinSyntax).item(graph.item_ref(pin)).sheet_specific(sheet).sheets(sheet, None);
                        markers.push((item, graph.table.items[pin].start));
                    }
                }
                for (item, position) in markers {
                    erc.add_marker(item, position, screen);
                }
            });
        }
    }
}
