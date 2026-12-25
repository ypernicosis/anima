// Port of KiCad 10.0.8 pcbnew/specctra_import_export/specctra.h and specctra.cpp: PCB, ANCESTOR, HISTORY, SUPPLY_PIN, NET_OUT, ROUTE, WAS_IS, SESSION.

use super::library::Library;
use super::model::{format_elem, Parser, Rule, Structure, StructureOut, UnitRes};
use super::network::{Network, PinRef, Wire, WireVia, Wiring};
use super::out::Out;
use super::placement::Placement;
use super::tokens::T;

#[derive(Debug, Clone, PartialEq)]
pub struct Pcb {
    pub pcbname: String,
    pub parser: Option<Parser>,
    pub resolution: Option<UnitRes>,
    pub unit: Option<UnitRes>,
    pub structure: Option<Structure>,
    pub placement: Option<Placement>,
    pub library: Option<Library>,
    pub network: Option<Network>,
    pub wiring: Option<Wiring>,
}

impl Pcb {
    pub fn new() -> Pcb {
        Pcb {
            pcbname: String::new(),
            parser: None,
            resolution: None,
            unit: None,
            structure: None,
            placement: None,
            library: None,
            network: None,
            wiring: None,
        }
    }

    pub fn make() -> Pcb {
        let mut structure = Structure::default();
        structure.boundary = Some(super::model::Boundary::new(T::boundary));
        structure.via = Some(super::model::Via::default());
        structure.rules = Some(Rule::new(T::rule));

        Pcb {
            pcbname: String::new(),
            parser: Some(Parser::new()),
            resolution: Some(UnitRes::new(T::resolution)),
            unit: Some(UnitRes::new(T::unit)),
            structure: Some(structure),
            placement: Some(Placement::default()),
            library: Some(Library::new(T::library)),
            network: Some(Network::default()),
            wiring: Some(Wiring::default()),
        }
    }

    pub fn format(&self, out: &mut Out, nest_level: usize) {
        out.print(nest_level, &format!("(pcb {}\n", out.quote(&self.pcbname)));

        if let Some(parser) = &self.parser {
            parser.format(out, nest_level + 1);
        }
        if let Some(resolution) = &self.resolution {
            resolution.format(out, nest_level + 1);
        }
        if let Some(unit) = &self.unit {
            unit.format(out, nest_level + 1);
        }
        if let Some(structure) = &self.structure {
            structure.format(out, nest_level + 1);
        }
        if let Some(placement) = &self.placement {
            placement.format(out, nest_level + 1);
        }
        if let Some(library) = &self.library {
            library.format(out, nest_level + 1);
        }
        if let Some(network) = &self.network {
            network.format(out, nest_level + 1);
        }
        if let Some(wiring) = &self.wiring {
            wiring.format(out, nest_level + 1);
        }

        out.print(nest_level, ")\n");
    }
}

impl Default for Pcb {
    fn default() -> Pcb {
        Pcb::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timestamp {
    pub month: usize,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
    pub year: i32,
}

impl Default for Timestamp {
    fn default() -> Timestamp {
        Timestamp { month: 0, day: 1, hour: 0, minute: 0, second: 0, year: 1970 }
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

impl Timestamp {
    pub fn format(&self) -> String {
        format!(
            "{} {:02} {:02} : {:02} : {:02} {}",
            MONTHS[self.month % 12],
            self.day,
            self.hour,
            self.minute,
            self.second,
            self.year
        )
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ancestor {
    pub filename: String,
    pub comment: String,
    pub time_stamp: Timestamp,
}

impl Ancestor {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        out.print(nest_level, &format!("(ancestor \"{}\" (created_time {})\n", self.filename, self.time_stamp.format()));

        if !self.comment.is_empty() {
            out.print(nest_level + 1, &format!("(comment {})\n", out.quote(&self.comment)));
        }

        out.print(nest_level, ")\n");
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct History {
    pub ancestors: Vec<Ancestor>,
    pub time_stamp: Timestamp,
    pub comments: Vec<String>,
}

impl History {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        format_elem(out, nest_level, "history", |out, nest| self.format_contents(out, nest));
    }

    pub fn format_contents(&self, out: &mut Out, nest_level: usize) {
        for ancestor in &self.ancestors {
            ancestor.format(out, nest_level);
        }

        out.print(nest_level, &format!("(self (created_time {})\n", self.time_stamp.format()));

        for comment in &self.comments {
            out.print(nest_level + 1, &format!("(comment {})\n", out.quote(comment)));
        }

        out.print(nest_level, ")\n");
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SupplyPin {
    pub pin_refs: Vec<PinRef>,
    pub net_id: String,
}

impl SupplyPin {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        let single_line = self.pin_refs.len() <= 1;
        out.print(nest_level, "(supply_pin");

        if single_line {
            out.print(0, " ");
            if let Some(pin_ref) = self.pin_refs.first() {
                pin_ref.format(out, 0);
            }
        } else {
            for pin_ref in &self.pin_refs {
                pin_ref.format_it(out, nest_level + 1);
            }
        }

        if !self.net_id.is_empty() {
            let newline = if single_line { "" } else { "\n" };
            let text = format!(" (net {}){}", out.quote(&self.net_id), newline);
            out.print(if single_line { 0 } else { nest_level + 1 }, &text);
        }

        out.print(if single_line { 0 } else { nest_level }, ")\n");
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NetOut {
    pub net_id: String,
    pub net_number: i32,
    pub rules: Option<Rule>,
    pub wires: Vec<Wire>,
    pub wire_vias: Vec<WireVia>,
    pub supply_pins: Vec<SupplyPin>,
}

impl Default for NetOut {
    fn default() -> NetOut {
        NetOut {
            net_id: String::new(),
            net_number: -1,
            rules: None,
            wires: Vec::new(),
            wire_vias: Vec::new(),
            supply_pins: Vec::new(),
        }
    }
}

impl NetOut {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        out.print(nest_level, &format!("(net {}\n", out.quote(&self.net_id)));

        if self.net_number >= 0 {
            out.print(nest_level + 1, &format!("(net_number {})\n", self.net_number));
        }

        if let Some(rules) = &self.rules {
            rules.format(out, nest_level + 1);
        }

        for wire in &self.wires {
            wire.format(out, nest_level + 1);
        }

        for wire_via in &self.wire_vias {
            wire_via.format(out, nest_level + 1);
        }

        for supply_pin in &self.supply_pins {
            supply_pin.format(out, nest_level + 1);
        }

        out.print(nest_level, ")\n");
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Route {
    pub resolution: Option<UnitRes>,
    pub parser: Option<Parser>,
    pub structure_out: Option<StructureOut>,
    pub library: Option<Library>,
    pub net_outs: Vec<NetOut>,
}

impl Route {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        format_elem(out, nest_level, "route", |out, nest| self.format_contents(out, nest));
    }

    pub fn format_contents(&self, out: &mut Out, nest_level: usize) {
        if let Some(resolution) = &self.resolution {
            resolution.format(out, nest_level);
        }

        if let Some(parser) = &self.parser {
            parser.format(out, nest_level);
        }

        if let Some(structure_out) = &self.structure_out {
            structure_out.format(out, nest_level);
        }

        if let Some(library) = &self.library {
            library.format(out, nest_level);
        }

        if !self.net_outs.is_empty() {
            out.print(nest_level, "(network_out\n");
            for net_out in &self.net_outs {
                net_out.format(out, nest_level + 1);
            }
            out.print(nest_level, ")\n");
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PinPair {
    pub was: PinRef,
    pub is: PinRef,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct WasIs {
    pub pin_pairs: Vec<PinPair>,
}

impl WasIs {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        format_elem(out, nest_level, "was_is", |out, nest| self.format_contents(out, nest));
    }

    pub fn format_contents(&self, out: &mut Out, nest_level: usize) {
        for pin_pair in &self.pin_pairs {
            out.print(nest_level, "(pins ");
            pin_pair.was.format(out, 0);
            out.print(0, " ");
            pin_pair.is.format(out, 0);
            out.print(0, ")\n");
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Session {
    pub session_id: String,
    pub base_design: String,
    pub history: Option<History>,
    pub structure: Option<Structure>,
    pub placement: Option<Placement>,
    pub was_is: Option<WasIs>,
    pub route: Option<Route>,
}

impl Session {
    pub fn format(&self, out: &mut Out, nest_level: usize) {
        out.print(nest_level, &format!("(session {}\n", out.quote(&self.session_id)));
        out.print(nest_level + 1, &format!("(base_design \"{}\")\n", self.base_design));

        if let Some(history) = &self.history {
            history.format(out, nest_level + 1);
        }
        if let Some(structure) = &self.structure {
            structure.format(out, nest_level + 1);
        }
        if let Some(placement) = &self.placement {
            placement.format(out, nest_level + 1);
        }
        if let Some(was_is) = &self.was_is {
            was_is.format(out, nest_level + 1);
        }
        if let Some(route) = &self.route {
            route.format(out, nest_level + 1);
        }

        out.print(nest_level, ")\n");
    }
}
