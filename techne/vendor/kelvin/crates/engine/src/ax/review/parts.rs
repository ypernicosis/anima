use crate::core::Design;
use crate::pcb::board::Board;
use crate::pcb::footprint::Footprint;
use crate::pcb::pad::Pad;
use crate::sch::screen::SchItem;

use super::super::names::Names;
use super::letters;

const CONNECTOR_WORDS: [&str; 17] = ["socket", "simm", "dimm", "conn", "header", "pinheader", "edge", "slot", "module", "bus", "pci", "terminal", "jack", "testpoint", "mountinghole", "receptacle", "typec"];
const CONNECTOR_REFERENCES: [&str; 7] = ["J", "P", "CN", "CON", "BUS", "TP", "USB"];
const CAPACITOR_REFERENCES: [&str; 4] = ["C", "CP", "CT", "CV"];
const PACKAGE_LIBRARIES: [&str; 2] = ["package_", "housings_"];
const PASSIVE_LIBRARIES: [&str; 2] = ["device", "jumper"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Active,
    Capacitor,
    Connector,
    Passive,
    Other,
    Inductor,
    Diode,
    Transistor,
    Antenna,
    RfConnector,
}

pub fn pin_type(pad: &Pad) -> &str {
    if pad.pin_type.ends_with("+no_connect") || pad.pin_type == "no_connect" { "" } else { &pad.pin_type }
}

pub fn is_power_in(pad: &Pad) -> bool {
    pin_type(pad) == "power_in"
}

pub fn is_power_pin(pad: &Pad) -> bool {
    matches!(pin_type(pad), "power_in" | "power_out")
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_ascii_lowercase)
}

fn connector_named(text: &str) -> bool {
    words(text).any(|word| {
        let sim = word.strip_prefix("sim").is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
        sim || CONNECTOR_WORDS.iter().any(|known| word.starts_with(known))
    })
}

fn symbol_id(design: &Design, names: &Names, reference: &str) -> Option<(String, String)> {
    let schematic = design.schematic.as_ref()?;
    let at = names.symbols(reference).ok()?.first()?;
    let SchItem::Symbol(symbol) = schematic.screens[at.screen].screen.items.get(at.item)? else { return None };
    Some((symbol.lib_id.lib_nickname.clone(), symbol.lib_id.item_name.clone()))
}

pub fn class_of(design: &Design, names: &Names, footprint: &Footprint) -> Class {
    let reference = letters(footprint.reference());
    let symbol = symbol_id(design, names, footprint.reference());
    let footprint_id = footprint.fpid.format();
    let footprint_library = footprint_id.split(':').next().unwrap_or_default().to_ascii_lowercase();
    let symbol_library = symbol.as_ref().map(|(library, _)| library.to_ascii_lowercase()).unwrap_or_default();
    let id = footprint_id.to_ascii_lowercase();
    if id.contains("antenna") {
        return Class::Antenna;
    }
    let coax = words(&footprint_id).any(|word| matches!(word.as_str(), "sma" | "smb" | "mmcx" | "ufl" | "coax" | "coaxial"));
    if reference != "D" && (coax || id.contains("u.fl") || id.contains("u_fl")) {
        return Class::RfConnector;
    }
    if reference == "L" || footprint_library.starts_with("inductor") || id.contains(":l_") {
        return Class::Inductor;
    }
    if reference == "D" {
        return Class::Diode;
    }
    if reference == "Q" {
        return Class::Transistor;
    }
    let capacitor_reference = CAPACITOR_REFERENCES.contains(&reference.as_str());
    let capacitor_library = footprint_library.starts_with("capacitor") || symbol.as_ref().is_some_and(|(library, item)| library.eq_ignore_ascii_case("device") && item.starts_with('C') && !item.starts_with("Crystal"));
    if footprint.pads.len() == 2 && (capacitor_reference || capacitor_library) {
        return Class::Capacitor;
    }
    let symbol_text = symbol.as_ref().map(|(library, item)| format!("{library}:{item}")).unwrap_or_default();
    let package = PACKAGE_LIBRARIES.iter().any(|prefix| footprint_library.starts_with(prefix));
    if CONNECTOR_REFERENCES.contains(&reference.as_str()) || (!package && connector_named(&footprint_id)) || connector_named(&symbol_text) {
        return Class::Connector;
    }
    if PASSIVE_LIBRARIES.contains(&symbol_library.as_str()) {
        return Class::Passive;
    }
    if footprint.pads.iter().any(is_power_in) { Class::Active } else { Class::Other }
}

pub struct Parts {
    pub class: Vec<Class>,
}

impl Parts {
    pub fn of(design: &Design, names: &Names, board: &Board) -> Parts {
        Parts { class: board.footprints.iter().map(|footprint| class_of(design, names, footprint)).collect() }
    }

    pub fn is(&self, index: usize, class: Class) -> bool {
        self.class.get(index) == Some(&class)
    }
}
