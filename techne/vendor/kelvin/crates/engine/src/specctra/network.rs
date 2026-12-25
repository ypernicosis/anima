// Port of KiCad 10.0.8 pcbnew/specctra_import_export/specctra.h: PIN_REF, FROMTO, COMP_ORDER, NET, TOPOLOGY, CLASS, NETWORK, CONNECT, WIRE, WIRE_VIA, WIRING.

use super::model::{format_elem, LayerRule, Point, Rule, ShapeDescriptor, UnitRes, Window, T_NONE_CODE};
use super::out::{g6, Out};
use super::tokens::T;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PinRef {
    pub component_id: String,
    pub pin_id: String,
}

impl PinRef {
    pub fn format_it(&self, out: &mut Out, nest_level: usize) -> usize {
        let newline = if nest_level > 0 { "\n" } else { "" };
        let component = out.quote(&self.component_id);
        let pin = out.quote(&self.pin_id);
        out.print(nest_level, &format!("{component}-{pin}{newline}"))
    }

    pub fn format(&self, out: &mut Out, nest_level: usize) {
        format_elem(out, nest_level, "pin", |_, _| {});
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FromTo {
    pub from_text: String,
    pub to_text: String,
    pub fromto_type: T,
    pub net_id: String,
    pub rules: Option<Rule>,
    pub layer_rules: Vec<LayerRule>,
}

impl Default for FromTo {
    fn default() -> FromTo {
        FromTo {
            from_text: String::new(),
            to_text: String::new(),
            fromto_type: T::NONE,
            net_id: String::new(),
            rules: None,
            layer_rules: Vec::new(),
        }
    }
}

impl FromTo {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        out.print(nest_level, &format!("(fromto {} {} ", self.from_text, self.to_text));

        if self.fromto_type != T::NONE {
            out.print(0, &format!("(type {})", self.fromto_type.text()));
        }

        if !self.net_id.is_empty() {
            out.print(0, &format!("(net {})", out.quote(&self.net_id)));
        }

        let mut single_line = true;

        if self.rules.is_some() || !self.layer_rules.is_empty() {
            out.print(0, "\n");
            single_line = false;
        }

        if let Some(rules) = &self.rules {
            rules.format(out, nest_level + 1);
        }

        for layer_rule in &self.layer_rules {
            layer_rule.format(out, nest_level + 1);
        }

        out.print(if single_line { 0 } else { nest_level }, ")");

        if nest_level > 0 || !single_line {
            out.print(0, "\n");
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CompOrder {
    pub placement_ids: Vec<String>,
}

impl CompOrder {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        out.print(nest_level, "(comp_order");
        for placement_id in &self.placement_ids {
            out.print(0, &format!(" {}", out.quote(placement_id)));
        }
        out.print(0, ")");
        if nest_level > 0 {
            out.print(0, "\n");
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Net {
    pub net_id: String,
    pub unassigned: bool,
    pub net_number: i32,
    pub pins_type: T,
    pub pins: Vec<PinRef>,
    pub expose: Vec<PinRef>,
    pub noexpose: Vec<PinRef>,
    pub source: Vec<PinRef>,
    pub load: Vec<PinRef>,
    pub terminator: Vec<PinRef>,
    pub net_type: T,
    pub supply: T,
    pub rules: Option<Rule>,
    pub layer_rules: Vec<LayerRule>,
    pub fromtos: Vec<FromTo>,
    pub comp_order: Option<CompOrder>,
}

impl Default for Net {
    fn default() -> Net {
        Net {
            net_id: String::new(),
            unassigned: false,
            net_number: T_NONE_CODE,
            pins_type: T::pins,
            pins: Vec::new(),
            expose: Vec::new(),
            noexpose: Vec::new(),
            source: Vec::new(),
            load: Vec::new(),
            terminator: Vec::new(),
            net_type: T::NONE,
            supply: T::NONE,
            rules: None,
            layer_rules: Vec::new(),
            fromtos: Vec::new(),
            comp_order: None,
        }
    }
}

impl Net {

    pub fn format(&self, out: &mut Out, nest_level: usize) {
        let mut space = " ";

        out.print(nest_level, &format!("(net {}", out.quote(&self.net_id)));

        if self.unassigned {
            out.print(0, &format!("{space}(unassigned)"));
            space = "";
        }

        if self.net_number != T_NONE_CODE {
            out.print(0, &format!("{space}(net_number {})", self.net_number));
        }

        out.print(0, "\n");

        if !self.pins.is_empty() {
            const RIGHT_MARGIN: usize = 80;
            let mut per_line = out.print(nest_level + 1, &format!("({}", self.pins_type.text()));

            for pin in &self.pins {
                if per_line > RIGHT_MARGIN {
                    out.print(0, "\n");
                    per_line = out.print(nest_level + 2, "");
                } else {
                    per_line += out.print(0, " ");
                }
                per_line += pin.format_it(out, 0);
            }

            out.print(0, ")\n");
        }

        if let Some(comp_order) = &self.comp_order {
            comp_order.format(out, nest_level + 1);
        }

        if self.net_type != T::NONE {
            out.print(nest_level + 1, &format!("(type {})\n", self.net_type.text()));
        }

        if let Some(rules) = &self.rules {
            rules.format(out, nest_level + 1);
        }

        for layer_rule in &self.layer_rules {
            layer_rule.format(out, nest_level + 1);
        }

        for from_to in &self.fromtos {
            from_to.format(out, nest_level + 1);
        }

        out.print(nest_level, ")\n");
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Topology {
    pub fromtos: Vec<FromTo>,
    pub comp_orders: Vec<CompOrder>,
}

impl Topology {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        format_elem(out, nest_level, "topology", |out, nest| self.format_contents(out, nest));
    }

    pub fn format_contents(&self, out: &mut Out, nest_level: usize) {
        for from_to in &self.fromtos {
            from_to.format(out, nest_level);
        }
        for comp_order in &self.comp_orders {
            comp_order.format(out, nest_level);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Class {
    pub class_id: String,
    pub net_ids: Vec<String>,
    pub circuit: Vec<String>,
    pub rules: Option<Rule>,
    pub layer_rules: Vec<LayerRule>,
    pub topology: Option<Topology>,
}

impl Class {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        let mut per_line = out.print(nest_level, &format!("(class {}", out.quote(&self.class_id)));

        const RIGHT_MARGIN: usize = 72;

        for net_id in &self.net_ids {
            let mut space = " ";

            if per_line > RIGHT_MARGIN {
                out.print(0, "\n");
                per_line = out.print(nest_level + 1, "");
                space = "";
            }

            if net_id.is_empty() {
                continue;
            }

            per_line += out.print(0, &format!("{space}{}", out.quote(net_id)));
        }

        let mut new_line = false;

        if !self.circuit.is_empty() || self.rules.is_some() || !self.layer_rules.is_empty() || self.topology.is_some() {
            out.print(0, "\n");
            new_line = true;
        }

        if !self.circuit.is_empty() {
            out.print(nest_level + 1, "(circuit\n");
            for circuit in &self.circuit {
                out.print(nest_level + 2, &format!("{circuit}\n"));
            }
            out.print(nest_level + 1, ")\n");
        }

        if let Some(rules) = &self.rules {
            rules.format(out, nest_level + 1);
        }

        for layer_rule in &self.layer_rules {
            layer_rule.format(out, nest_level + 1);
        }

        if let Some(topology) = &self.topology {
            topology.format(out, nest_level + 1);
        }

        out.print(if new_line { nest_level } else { 0 }, ")\n");
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Network {
    pub nets: Vec<Net>,
    pub classes: Vec<Class>,
}

impl Network {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        format_elem(out, nest_level, "network", |out, nest| self.format_contents(out, nest));
    }

    pub fn format_contents(&self, out: &mut Out, nest_level: usize) {
        for net in &self.nets {
            net.format(out, nest_level);
        }
        for class in &self.classes {
            class.format(out, nest_level);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Connect;

impl Connect {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        format_elem(out, nest_level, "connect", |_, _| {});
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Wire {
    pub shape: Option<ShapeDescriptor>,
    pub net_id: String,
    pub turret: i32,
    pub wire_type: T,
    pub attr: T,
    pub shield: String,
    pub windows: Vec<Window>,
    pub connect: Option<Connect>,
    pub supply: bool,
}

impl Default for Wire {
    fn default() -> Wire {
        Wire {
            shape: None,
            net_id: String::new(),
            turret: -1,
            wire_type: T::NONE,
            attr: T::NONE,
            shield: String::new(),
            windows: Vec::new(),
            connect: None,
            supply: false,
        }
    }
}

impl Wire {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        out.print(nest_level, "(wire ");

        if let Some(shape) = &self.shape {
            shape.format(out, 0);
        }

        if !self.net_id.is_empty() {
            out.print(0, &format!("(net {})", out.quote(&self.net_id)));
        }

        if self.turret >= 0 {
            out.print(0, &format!("(turrent {})", self.turret));
        }

        if self.wire_type != T::NONE {
            out.print(0, &format!("(type {})", self.wire_type.text()));
        }

        if self.attr != T::NONE {
            out.print(0, &format!("(attr {})", self.attr.text()));
        }

        if !self.shield.is_empty() {
            out.print(0, &format!("(shield {})", out.quote(&self.shield)));
        }

        if !self.windows.is_empty() {
            out.print(0, "\n");
            for window in &self.windows {
                window.format(out, nest_level + 1);
            }
        }

        if let Some(connect) = &self.connect {
            connect.format(out, 0);
        }

        if self.supply {
            out.print(0, "(supply)");
        }

        out.print(0, ")\n");
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WireVia {
    pub padstack_id: String,
    pub vertexes: Vec<Point>,
    pub net_id: String,
    pub via_number: i32,
    pub via_type: T,
    pub attr: T,
    pub virtual_pin_name: String,
    pub contact_layers: Vec<String>,
    pub supply: bool,
}

impl Default for WireVia {
    fn default() -> WireVia {
        WireVia {
            padstack_id: String::new(),
            vertexes: Vec::new(),
            net_id: String::new(),
            via_number: -1,
            via_type: T::NONE,
            attr: T::NONE,
            virtual_pin_name: String::new(),
            contact_layers: Vec::new(),
            supply: false,
        }
    }
}

impl WireVia {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        const RIGHT_MARGIN: usize = 80;
        let mut per_line = out.print(nest_level, &format!("(via {}", out.quote(&self.padstack_id)));

        for point in &self.vertexes {
            if per_line > RIGHT_MARGIN {
                out.print(0, "\n");
                per_line = out.print(nest_level + 1, "");
            } else {
                per_line += out.print(0, "  ");
            }
            per_line += out.print(0, &format!("{} {}", g6(point.x), g6(point.y)));
        }

        if !self.net_id.is_empty() || self.via_number != -1 || self.via_type != T::NONE || self.attr != T::NONE || self.supply {
            out.print(0, " ");
        }

        let wrap = |out: &mut Out, per_line: &mut usize| {
            if *per_line > RIGHT_MARGIN {
                out.print(0, "\n");
                *per_line = out.print(nest_level + 1, "");
            }
        };

        if !self.net_id.is_empty() {
            wrap(out, &mut per_line);
            per_line += out.print(0, &format!("(net {})", out.quote(&self.net_id)));
        }

        if self.via_number != -1 {
            wrap(out, &mut per_line);
            per_line += out.print(0, &format!("(via_number {})", self.via_number));
        }

        if self.via_type != T::NONE {
            wrap(out, &mut per_line);
            per_line += out.print(0, &format!("(type {})", self.via_type.text()));
        }

        if self.attr != T::NONE {
            wrap(out, &mut per_line);
            if self.attr == T::virtual_pin {
                per_line += out.print(0, &format!("(attr virtual_pin {})", out.quote(&self.virtual_pin_name)));
            } else {
                per_line += out.print(0, &format!("(attr {})", self.attr.text()));
            }
        }

        if self.supply {
            wrap(out, &mut per_line);
            out.print(0, "(supply)");
        }

        if self.contact_layers.is_empty() {
            out.print(0, ")\n");
        } else {
            out.print(0, "\n");
            out.print(nest_level + 1, "(contact\n");
            for contact_layer in &self.contact_layers {
                out.print(nest_level + 2, &format!("{}\n", out.quote(contact_layer)));
            }
            out.print(nest_level + 1, "))\n");
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wiring {
    pub unit: Option<UnitRes>,
    pub wires: Vec<Wire>,
    pub wire_vias: Vec<WireVia>,
}

impl Wiring {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        format_elem(out, nest_level, "wiring", |out, nest| self.format_contents(out, nest));
    }

    pub fn format_contents(&self, out: &mut Out, nest_level: usize) {
        if let Some(unit) = &self.unit {
            unit.format(out, nest_level);
        }
        for wire in &self.wires {
            wire.format(out, nest_level);
        }
        for wire_via in &self.wire_vias {
            wire_via.format(out, nest_level);
        }
    }
}
