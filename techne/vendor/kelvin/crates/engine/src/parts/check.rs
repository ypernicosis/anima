use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use super::footprint::numbered_pads;
use crate::libeval::units::EdaUnits;
use crate::pcb::footprint::Footprint;
use crate::pcb::footprint_editor::EditorDesignSettings;
use crate::pcb::footprint_editor::checker::run_checks;
use crate::pcb::layer::RESCUE;
use crate::pcb::lexer::{PcbError, Tok};
use crate::pcb::parser::Parser;
use crate::sch::connectivity::items::expand_stacked_pin_notation;
use crate::sch::format::mils_to_iu;
use crate::sch::lib_symbol::{LibItem, LibSymbol, str_num_cmp};
use crate::sch::symbol_editor::checker::check_lib_symbol;

static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").expect("the pattern is valid"));

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Verification {
    pub pins: usize,
    pub pads: usize,
    pub pins_without_pad: Vec<String>,
    pub pads_without_pin: Vec<String>,
    pub symbol_messages: Vec<String>,
    pub footprint_messages: Vec<String>,
}

impl Verification {
    pub fn clean(&self) -> bool {
        self.pins_without_pad.is_empty() && self.pads_without_pin.is_empty() && self.symbol_messages.is_empty() && self.footprint_messages.is_empty()
    }
}

pub fn pin_numbers(symbol: &LibSymbol) -> BTreeSet<String> {
    symbol
        .items
        .iter()
        .filter_map(|item| match item {
            LibItem::Pin(pin) => Some(pin),
            _ => None,
        })
        .flat_map(|pin| {
            let (numbers, valid) = expand_stacked_pin_notation(&pin.number);
            if valid { numbers } else { vec![pin.number.clone()] }
        })
        .collect()
}

pub fn symbol_messages(symbol: &LibSymbol) -> Vec<String> {
    check_lib_symbol(symbol, mils_to_iu(50.0), EdaUnits::Mils).iter().map(|message| plain(message)).collect()
}

pub fn read_library_footprint(text: &str) -> Result<Footprint, PcbError> {
    let mut parser = Parser::new(text);
    let footprint = crate::pcb::read_footprint(&mut parser)?;
    if !parser.undefined_layers.is_empty() {
        let choices: Vec<_> = parser.layer_indices.keys().map(String::as_str).collect();
        let layers = parser.undefined_layers.iter().take(8).map(|name| {
            match crate::core::args::nearest_name(name, &choices) {
                Some(near) => format!("{name:?} (check {near:?})"),
                None => format!("{name:?}"),
            }
        }).collect::<Vec<_>>();
        return Err(parser.lx.error(format!("undefined footprint layers: {}", layers.join(", "))));
    }
    if let Some(pad) = footprint.pads.iter().find(|pad| pad.padstack.layer_set.contains(RESCUE)) {
        return Err(parser.lx.error(format!("pad {:?} has an undefined layer in its layers list", pad.number)));
    }
    if parser.next()? != Tok::Eof {
        return Err(parser.lx.error("expected a single footprint in a .kicad_mod file"));
    }
    Ok(footprint)
}

pub fn footprint_messages(footprint: &Footprint) -> Vec<String> {
    run_checks(footprint, None, &EditorDesignSettings::defaults())
        .into_iter()
        .map(|marker| {
            let mut message = marker.code.title().to_string();
            if !marker.detail.is_empty() {
                message.push(' ');
                message.push_str(&marker.detail);
            }
            if !marker.descriptions.is_empty() {
                message.push_str(&format!(": {}", marker.descriptions.join(", ")));
            }
            message
        })
        .collect()
}

fn plain(message: &str) -> String {
    let spaced = message.replace("<br>", " ");
    TAG.replace_all(&spaced, "").split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn verify(symbol: Option<&LibSymbol>, footprint: Option<&Footprint>) -> Verification {
    let pins = symbol.map(pin_numbers).unwrap_or_default();
    let pads: BTreeSet<String> = footprint.map(|footprint| numbered_pads(footprint).map(|pad| pad.number.clone()).collect()).unwrap_or_default();
    let missing = |from: &BTreeSet<String>, other: &BTreeSet<String>| {
        let mut numbers: Vec<String> = from.difference(other).cloned().collect();
        numbers.sort_by(|a, b| str_num_cmp(a, b));
        numbers
    };
    let both = symbol.is_some() && footprint.is_some();
    Verification {
        pins: pins.len(),
        pads: pads.len(),
        pins_without_pad: if both { missing(&pins, &pads) } else { Vec::new() },
        pads_without_pin: if both { missing(&pads, &pins) } else { Vec::new() },
        symbol_messages: symbol.map(symbol_messages).unwrap_or_default(),
        footprint_messages: footprint.map(footprint_messages).unwrap_or_default(),
    }
}
