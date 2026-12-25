use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::project::env_vars::stock_data_dir;
use crate::sch::connectivity::items::expand_stacked_pin_notation;
use crate::sch::lib_symbol::{LibItem, PinType};
use crate::sch::parse_symbol_lib;

const SHORTEST_NAME: usize = 5;
const LONGEST_ORDER_SUFFIX: usize = 6;
const SCAN_PREFIX: usize = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct StockPin {
    pub name: String,
    pub kind: PinType,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StockSymbol {
    pub id: String,
    pub pins: BTreeMap<String, StockPin>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Fit {
    exact: bool,
    whole: bool,
    consumed: usize,
}

fn consumed(pattern: &[u8], number: &[u8]) -> Option<usize> {
    let Some((&first, rest)) = pattern.split_first() else { return Some(0) };
    if first == b'(' {
        let close = rest.iter().position(|byte| *byte == b')')?;
        let (choices, after) = (&rest[..close], &rest[close + 1..]);
        return choices.split(|byte| *byte == b'-').find_map(|choice| {
            let head = number.get(..choice.len())?;
            head.eq_ignore_ascii_case(choice).then_some(())?;
            consumed(after, &number[choice.len()..]).map(|used| used + choice.len())
        });
    }
    let (&actual, remaining) = number.split_first()?;
    if first != b'x' && !first.eq_ignore_ascii_case(&actual) {
        return None;
    }
    consumed(rest, remaining).map(|used| used + 1)
}

fn fit(name: &str, number: &str) -> Option<Fit> {
    if name.eq_ignore_ascii_case(number) {
        return Some(Fit { exact: true, whole: true, consumed: name.len() });
    }
    if name.len() < SHORTEST_NAME {
        return None;
    }
    let used = consumed(name.as_bytes(), number.as_bytes())?;
    let rest = number.get(used..)?;
    if rest.is_empty() {
        return Some(Fit { exact: false, whole: true, consumed: used });
    }
    let patterned = name.contains('x') || name.contains('(');
    let numbered_on = name.ends_with(|c: char| c.is_ascii_digit()) && rest.starts_with(|c: char| c.is_ascii_digit() || c == '.');
    (!patterned && !numbered_on && rest.len() <= LONGEST_ORDER_SUFFIX).then_some(Fit { exact: false, whole: false, consumed: used })
}

fn top_level_names(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| line.strip_prefix("\t(symbol \"")?.split('"').next())
}

fn best_in(dir: &Path, number: &str) -> Option<(PathBuf, String)> {
    let head = number.get(..SCAN_PREFIX)?.to_ascii_uppercase();
    let needle = format!("\t(symbol \"{head}");
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.filter_map(Result::ok).map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|e| e == "kicad_sym")).collect();
    files.sort();
    let mut best: Option<(Fit, PathBuf, String)> = None;
    for path in files {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        if !text.contains(&needle) {
            continue;
        }
        for name in top_level_names(&text) {
            if let Some(found) = fit(name, number)
                && best.as_ref().is_none_or(|(held, _, _)| found > *held)
            {
                best = Some((found, path.clone(), name.to_string()));
            }
        }
    }
    best.map(|(_, path, name)| (path, name))
}

pub fn symbol_in(dir: &Path, number: &str) -> Option<StockSymbol> {
    let (path, name) = best_in(dir, number.trim())?;
    let library = parse_symbol_lib(&std::fs::read_to_string(&path).ok()?).ok()?;
    let found = library.symbol(&name)?;
    let mut pins = BTreeMap::new();
    for item in &library.root(found).items {
        let LibItem::Pin(pin) = item else { continue };
        let (numbers, valid) = expand_stacked_pin_notation(&pin.number);
        for number in if valid { numbers } else { vec![pin.number.clone()] } {
            pins.entry(number).or_insert_with(|| StockPin { name: pin.name.clone(), kind: pin.kind });
        }
    }
    let supplies: BTreeSet<String> = pins.values().filter(|pin| pin.kind == PinType::PowerIn).map(|pin| pin.name.clone()).collect();
    for pin in pins.values_mut().filter(|pin| pin.kind == PinType::Passive && supplies.contains(&pin.name)) {
        pin.kind = PinType::PowerIn;
    }
    let nickname = path.file_stem()?.to_string_lossy().into_owned();
    (!pins.is_empty()).then(|| StockSymbol { id: format!("{nickname}:{name}"), pins })
}

pub fn symbol_for(number: &str) -> Option<StockSymbol> {
    symbol_in(&stock_data_dir()?.join("symbols"), number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stock_name_covers_its_ordering_codes_and_no_other_part() {
        for (name, number) in [("RP2040", "RP2040"), ("AP2112K-3.3", "AP2112K-3.3TRG1"), ("74HC14", "74HC14D"), ("STM32F103VETx", "STM32F103VET6"), ("STM32F103V(C-D-E)Tx", "STM32F103VDT6")] {
            assert!(fit(name, number).is_some(), "{name} {number}");
        }
        for (name, number) in [("74HC14", "74HC145"), ("AP2112K-1.8", "AP2112K-3.3TRG1"), ("LM317", "LM3178"), ("STM32F103VETx", "STM32F103VET"), ("R", "RP2040"), ("NE5532", "NE5534DR")] {
            assert!(fit(name, number).is_none(), "{name} {number}");
        }
        assert!(fit("NE5532A", "NE5532ADR") > fit("NE5532", "NE5532ADR"));
    }

    #[test]
    fn stacked_and_derived_stock_pins_are_found_by_number() {
        let dir = crate::test_ref::scratch("stock");
        let text = "(kicad_symbol_lib (version 20251024) (generator \"t\")\n\t(symbol \"BASE100\"\n\t\t(symbol \"BASE100_1_1\"\n\t\t\t(pin power_in line (at 0 0 0) (length 2.54) (name \"VDD\") (number \"[1,2]\"))\n\t\t\t(pin passive line (at 0 0 0) (length 2.54) (name \"VDD\") (number \"3\"))\n\t\t)\n\t)\n\t(symbol \"MORE200\"\n\t\t(extends \"BASE100\")\n\t)\n)\n";
        std::fs::write(dir.join("Test.kicad_sym"), text).unwrap();
        let found = symbol_in(&dir, "MORE200TR").unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found.id, "Test:MORE200");
        assert_eq!(found.pins.keys().collect::<Vec<_>>(), ["1", "2", "3"]);
        assert!(found.pins.values().all(|pin| pin.kind == PinType::PowerIn), "a supply pin stacked as passive in the stock symbol stands alone here");
    }
}
