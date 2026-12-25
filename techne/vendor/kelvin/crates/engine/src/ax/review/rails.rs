use std::collections::HashMap;

use crate::core::Design;
use crate::font::strings::unescape_string;
use crate::pcb::board::Board;
use crate::sch::field::FieldId;
use crate::sch::lib_symbol::PowerKind;
use crate::sch::screen::SchItem;

use super::parts::{is_power_pin, pin_type};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rail {
    Ground,
    Power(Option<f64>),
    Signal,
}

const GROUND_SYMBOL_WORDS: [&str; 4] = ["GND", "VSS", "EARTH", "CHASSIS"];
const POWER_FLAG: &str = "PWR_FLAG";
const RAIL_MIN_USERS: usize = 2;

pub fn ground_named(net: &str) -> bool {
    let shown = unescape_string(net);
    let leaf = shown.rsplit('/').next().unwrap_or(&shown).trim().to_ascii_uppercase();
    leaf == "0V" || leaf.starts_with("GND") || leaf.ends_with("GND") || leaf.starts_with("VSS") || leaf.starts_with("EARTH")
}

fn power_symbols(design: &Design) -> HashMap<String, bool> {
    let mut found = HashMap::new();
    let Some(schematic) = design.schematic.as_ref() else { return found };
    for loaded in &schematic.screens {
        let screen = &loaded.screen;
        for item in &screen.items {
            let SchItem::Symbol(symbol) = item else { continue };
            let Some(lib) = screen.lib_symbols.get(&symbol.sch_symbol_library_name()) else { continue };
            if lib.power != PowerKind::Global || symbol.lib_id.item_name.eq_ignore_ascii_case(POWER_FLAG) {
                continue;
            }
            let Some(value) = symbol.fields.iter().find(|field| field.id == FieldId::Value).map(|field| field.text.text.clone()) else { continue };
            let ground = Rails::symbol_ground(&symbol.lib_id.item_name, &value);
            found.insert(value, ground);
        }
    }
    found
}

pub fn volts_of(name: &str) -> Option<f64> {
    let chars: Vec<char> = name.chars().collect();
    for (at, &c) in chars.iter().enumerate() {
        if !c.is_ascii_digit() || (at > 0 && (chars[at - 1].is_ascii_digit() || matches!(chars[at - 1], '.' | ','))) {
            continue;
        }
        let whole: String = chars[at..].iter().take_while(|c| c.is_ascii_digit()).collect();
        let mut end = at + whole.len();
        let mut fraction = String::new();
        if matches!(chars.get(end), Some('.' | ',' | 'P')) {
            let digits: String = chars[end + 1..].iter().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() && chars.get(end + 1 + digits.len()) == Some(&'V') {
                fraction = digits;
                end += 1 + fraction.len();
            }
        }
        if chars.get(end) != Some(&'V') {
            continue;
        }
        let after: String = chars[end + 1..].iter().take_while(|c| c.is_ascii_digit()).collect();
        let before_ok = at == 0 || !chars[at - 1].is_ascii_alphabetic() || matches!(chars[at - 1], 'P' | 'V' | 'N') || !after.is_empty() || !fraction.is_empty();
        if !before_ok {
            continue;
        }
        let text = if !fraction.is_empty() {
            format!("{whole}.{fraction}")
        } else if !after.is_empty() {
            format!("{whole}.{after}")
        } else {
            whole
        };
        if let Ok(volts) = text.parse::<f64>() {
            let negative = name.starts_with('-') && at == 1;
            return Some(if negative { -volts } else { volts });
        }
    }
    None
}

pub struct Rails {
    pub of: Vec<Rail>,
    pub symbols: HashMap<String, bool>,
}

impl Rails {
    pub(crate) fn symbol_ground(item: &str, value: &str) -> bool {
        let item = item.to_ascii_uppercase();
        GROUND_SYMBOL_WORDS.iter().any(|word| item.contains(word)) || ground_named(value)
    }

    pub fn of(design: &Design, board: &Board) -> Rails {
        let symbols = power_symbols(design);
        let mut feeders = vec![false; board.nets.len()];
        let mut users: Vec<Vec<usize>> = vec![Vec::new(); board.nets.len()];
        for (f, footprint) in board.footprints.iter().enumerate() {
            for pad in footprint.pads.iter().filter(|pad| is_power_pin(pad)) {
                let Some(code) = usize::try_from(pad.net).ok().filter(|&code| code < feeders.len()) else { continue };
                if pin_type(pad) == "power_out" {
                    feeders[code] = true;
                } else if !users[code].contains(&f) {
                    users[code].push(f);
                }
            }
        }
        let powered: Vec<bool> = feeders.iter().zip(&users).map(|(&fed, users)| fed || users.len() >= RAIL_MIN_USERS).collect();
        let of = board
            .nets
            .iter()
            .enumerate()
            .map(|(code, name)| {
                let shown = unescape_string(name);
                match symbols.get(&shown).or_else(|| symbols.get(name)) {
                    _ if code == 0 => Rail::Signal,
                    Some(true) => Rail::Ground,
                    Some(false) => Rail::Power(volts_of(&shown)),
                    None if !powered[code] => Rail::Signal,
                    None if ground_named(name) => Rail::Ground,
                    None => Rail::Power(volts_of(&shown)),
                }
            })
            .collect();
        Rails { of, symbols }
    }

    pub fn rail(&self, net: i32) -> Rail {
        usize::try_from(net).ok().and_then(|code| self.of.get(code)).copied().unwrap_or(Rail::Signal)
    }

    pub fn is_ground(&self, net: i32) -> bool {
        self.rail(net) == Rail::Ground
    }

    pub fn is_power(&self, net: i32) -> bool {
        matches!(self.rail(net), Rail::Power(_))
    }
}
