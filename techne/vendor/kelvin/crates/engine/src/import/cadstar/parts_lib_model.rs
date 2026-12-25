// Port of KiCad 10.0.8 common/io/cadstar/cadstar_parts_lib_model.h.

use std::collections::BTreeMap;

use super::archive_parts::{CadstarPinPosition, CadstarPinType};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CadstarPartsLibModel {
    pub format_number: Option<i64>,
    pub hierarchy_nodes: BTreeMap<i64, CadstarPartNode>,
    pub part_entries: Vec<CadstarPartEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CadstarPartEntry {
    pub name: String,
    pub number: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub pcb_component: String,
    pub pcb_alternate: Option<String>,
    pub value: Option<String>,
    pub part_definition_name: Option<String>,
    pub component_stem: String,
    pub max_pin_count: Option<i64>,
    pub spice_part_name: Option<String>,
    pub spice_model: Option<String>,
    pub acceptance_part_name: Option<String>,
    pub acceptance_text: Option<String>,
    pub gate_swapping_allowed: bool,
    pub pins_visible: bool,
    pub pin_names_map: BTreeMap<i64, String>,
    pub pin_labels_map: BTreeMap<i64, String>,
    pub pin_equivalences: Vec<Vec<i64>>,
    pub internal_swap_group: Vec<CadstarSwapGroup>,
    pub external_swap_group: Vec<CadstarSwapGroup>,
    pub user_attributes: BTreeMap<String, String>,
    pub sch_attributes: BTreeMap<String, CadstarAttributeValue>,
    pub pcb_attributes: BTreeMap<String, CadstarAttributeValue>,
    pub sch_and_pcb_attributes: BTreeMap<String, CadstarAttributeValue>,
    pub part_attributes: BTreeMap<String, CadstarAttributeValue>,
    pub symbols: Vec<CadstarPartSymbolEntry>,
    pub hidden_pins: BTreeMap<String, Vec<CadstarPartPin>>,
}

impl Default for CadstarPartEntry {
    fn default() -> CadstarPartEntry {
        CadstarPartEntry {
            name: String::new(),
            number: None,
            version: None,
            description: None,
            pcb_component: String::new(),
            pcb_alternate: None,
            value: None,
            part_definition_name: None,
            component_stem: String::new(),
            max_pin_count: None,
            spice_part_name: None,
            spice_model: None,
            acceptance_part_name: None,
            acceptance_text: None,
            gate_swapping_allowed: true,
            pins_visible: true,
            pin_names_map: BTreeMap::new(),
            pin_labels_map: BTreeMap::new(),
            pin_equivalences: Vec::new(),
            internal_swap_group: Vec::new(),
            external_swap_group: Vec::new(),
            user_attributes: BTreeMap::new(),
            sch_attributes: BTreeMap::new(),
            pcb_attributes: BTreeMap::new(),
            sch_and_pcb_attributes: BTreeMap::new(),
            part_attributes: BTreeMap::new(),
            symbols: Vec::new(),
            hidden_pins: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CadstarPartPin {
    pub identifier: i64,
    pub position: CadstarPinPosition,
    pub pin_type: CadstarPinType,
    pub loading: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CadstarPartSymbolEntry {
    pub symbol_name: String,
    pub symbol_alternate_name: Option<String>,
    pub pins: Vec<CadstarPartPin>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CadstarAttributeValue {
    pub read_only: bool,
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CadstarSwapGroup {
    pub name: Option<String>,
    pub gates: Vec<Vec<i64>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CadstarPartNode {
    pub parent_node_idx: Option<i64>,
    pub name: String,
    pub part_names: Vec<String>,
}
