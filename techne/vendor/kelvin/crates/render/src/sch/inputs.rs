// Port of KiCad 10.0.8 eeschema/sch_item.cpp (GetEffectiveNetClass), eeschema/sch_connection.cpp (IsBus) and the
// intersheet references and item flags (IsSelected, IsBrightened) that eeschema/sch_painter.cpp reads.

use std::collections::{HashMap, HashSet};

use kelvin_engine::geom::box2::Box2I;
use kelvin_engine::kiid::Kiid;
use kelvin_engine::sch::common::LineStyle;
use kelvin_engine::sch::field::FieldId;
use kelvin_engine::settings::color4d::Color4d;

use super::markers::ErcMarker;
use super::settings::SchematicSettings;

#[derive(Clone, Debug, PartialEq)]
pub struct NetStyle {
    pub color: Color4d,
    pub wire_width: i32,
    pub bus_width: i32,
    pub line_style: LineStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct ItemState {
    pub selected: bool,
    pub brightened: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct LabelNet {
    pub name: String,
    pub short_name: String,
    pub class: String,
}

#[derive(Clone, Debug)]
pub struct Connectivity {
    pub default_net: NetStyle,
    pub nets: HashMap<Kiid, NetStyle>,
    pub on_bus: HashSet<Kiid>,
    pub intersheet_refs: HashMap<Kiid, String>,
    pub label_nets: HashMap<Kiid, LabelNet>,
    pub operating_points: HashMap<Kiid, String>,
    pub markers: Vec<ErcMarker>,
    pub states: HashMap<Kiid, ItemState>,
    pub field_states: HashMap<(Kiid, FieldId), ItemState>,
    pub group_boxes: HashMap<Kiid, Box2I>,
}

impl Connectivity {
    pub fn defaults(settings: &SchematicSettings) -> Connectivity {
        Connectivity {
            default_net: NetStyle {
                color: Color4d::UNSPECIFIED,
                wire_width: settings.default_wire_width,
                bus_width: settings.default_bus_width,
                line_style: LineStyle::Solid,
            },
            nets: HashMap::new(),
            on_bus: HashSet::new(),
            intersheet_refs: HashMap::new(),
            label_nets: HashMap::new(),
            operating_points: HashMap::new(),
            markers: Vec::new(),
            states: HashMap::new(),
            field_states: HashMap::new(),
            group_boxes: HashMap::new(),
        }
    }

    pub fn net(&self, item: Kiid) -> &NetStyle {
        self.nets.get(&item).unwrap_or(&self.default_net)
    }

    pub fn state(&self, item: Kiid) -> ItemState {
        self.states.get(&item).copied().unwrap_or_default()
    }
}
