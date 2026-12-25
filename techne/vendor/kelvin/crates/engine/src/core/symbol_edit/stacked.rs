// Port of KiCad 10.0.8 eeschema/tools/symbol_editor_edit_tool.cpp (ConvertStackedPins, ExplodeStackedPin).

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::kiid::Kiid;
use crate::sch::connectivity::items::expand_stacked_pin_notation;
use crate::sch::lib_symbol::{LibItem, Pin, PinType};

use super::super::args::{ArgDef, ArgKind, Args};
use super::super::commands::CommandDef;
use super::super::commit::Commit;
use super::super::CommandError;
use super::{Edit, LIBRARY, SYMBOL, item_index};

pub(in crate::core) const LIB_PIN_CONVERT_STACKED: CommandDef = CommandDef {
    name: "lib_pin.convert_stacked",
    effects: &[],
    title: "Convert stacked pins",
    description: "Makes one pin of several pins at one place, as Convert Stacked Pins does: the pin with the lowest \
                  number takes the stacked notation of all their numbers, such as [1-3,5], and the others are removed. \
                  One pin given stands for every pin at its place.",
    args: &[LIBRARY, SYMBOL, ArgDef::new("ids", ArgKind::Ids, "One pin, or two or more pins at one place.").required()],
    kicad_actions: &["eeschema.InteractiveEdit.convertStackedPins"],
    run: lib_pin_convert_stacked,
};

pub(in crate::core) const LIB_PIN_EXPLODE_STACKED: CommandDef = CommandDef {
    name: "lib_pin.explode_stacked",
    effects: &[],
    title: "Explode stacked pin",
    description: "Makes one pin for each number of a pin with stacked notation, as Explode Stacked Pin does: the pin \
                  keeps the lowest number and is shown; each other number gets a hidden copy at the same place (a \
                  power input copy becomes passive).",
    args: &[LIBRARY, SYMBOL, ArgDef::new("id", ArgKind::Id, "The pin with stacked notation.").required()],
    kicad_actions: &["eeschema.InteractiveEdit.explodeStackedPin"],
    run: lib_pin_explode_stacked,
};

fn to_long(text: &str) -> Option<i64> {
    text.trim_start_matches(|c: char| c.is_ascii_whitespace()).parse().ok()
}

fn convert_order(a: &str, b: &str) -> Ordering {
    match (to_long(a), to_long(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a.cmp(b),
    }
}

fn collapse_ranges(numbers: &[&str]) -> String {
    let mut prefix_groups: BTreeMap<&str, Vec<i64>> = BTreeMap::new();
    let mut non_numeric_pins: Vec<&str> = Vec::new();
    for &pin_number in numbers {
        if pin_number.is_empty() {
            non_numeric_pins.push("(empty)");
            continue;
        }
        let num_start = pin_number.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let (prefix, numeric_part) = pin_number.split_at(num_start);
        match to_long(numeric_part).filter(|value| !numeric_part.is_empty() && *value >= 0) {
            Some(value) => prefix_groups.entry(prefix).or_default().push(value),
            None => non_numeric_pins.push(pin_number),
        }
    }
    let mut result = String::new();
    for (prefix, numbers) in &mut prefix_groups {
        if !result.is_empty() {
            result.push(',');
        }
        numbers.sort();
        let mut i = 0;
        while i < numbers.len() {
            if i > 0 {
                result.push(',');
            }
            let start = numbers[i];
            let mut end = start;
            while i + 1 < numbers.len() && numbers[i + 1] == numbers[i] + 1 {
                i += 1;
                end = numbers[i];
            }
            if end > start + 1 {
                result.push_str(&format!("{prefix}{start}-{prefix}{end}"));
            } else if end == start + 1 {
                result.push_str(&format!("{prefix}{start},{prefix}{end}"));
            } else {
                result.push_str(&format!("{prefix}{start}"));
            }
            i += 1;
        }
    }
    for non_num in non_numeric_pins {
        if !result.is_empty() {
            result.push(',');
        }
        result.push_str(non_num);
    }
    result
}

fn lib_pin_convert_stacked(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let mut edit = Edit::open_drawing(commit, args)?;
    let pin_at = |index: usize| match &edit.symbol.items[index] {
        LibItem::Pin(pin) => Some(pin.position),
        _ => None,
    };
    let selection = args.ids("ids");
    let selected_pin = match selection {
        [id] => pin_at(item_index(&edit.symbol, *id, "ids")?),
        _ => None,
    };
    let mut pins_to_convert: Vec<usize> = Vec::new();
    if let Some(pos) = selected_pin {
        pins_to_convert.extend((0..edit.symbol.items.len()).filter(|&index| pin_at(index) == Some(pos)));
    } else {
        for &id in selection {
            let index = item_index(&edit.symbol, id, "ids")?;
            if pin_at(index).is_some() && !pins_to_convert.contains(&index) {
                pins_to_convert.push(index);
            }
        }
    }
    if pins_to_convert.len() < 2 {
        return Err(CommandError::Refused("At least two pins are needed to convert to stacked pins".to_string()));
    }
    if pins_to_convert.iter().any(|&index| pin_at(index) != pin_at(pins_to_convert[0])) {
        return Err(CommandError::Refused("All pins must be at the same location".to_string()));
    }
    let number = |index: usize| match &edit.symbol.items[index] {
        LibItem::Pin(pin) => pin.number.as_str(),
        _ => unreachable!("only pins are converted"),
    };
    pins_to_convert.sort_by(|&a, &b| convert_order(number(a), number(b)));
    let numbers: Vec<&str> = pins_to_convert.iter().map(|&index| number(index)).collect();
    let stacked_notation = format!("[{}]", collapse_ranges(&numbers));
    let pins_to_remove: Vec<Kiid> = pins_to_convert[1..].iter().map(|&index| edit.symbol.items[index].uuid()).collect();
    if let LibItem::Pin(master_pin) = &mut edit.symbol.items[pins_to_convert[0]] {
        master_pin.set_number(&stacked_notation);
    }
    edit.symbol.items.retain(|item| !pins_to_remove.contains(&item.uuid()));
    edit.store(commit);
    Ok(())
}

fn explode_less(a: &str, b: &str) -> bool {
    match (to_long(a), to_long(b)) {
        (Some(a), Some(b)) => a < b,
        _ => a < b,
    }
}

fn insertion_sort(numbers: &mut [String]) {
    for i in 1..numbers.len() {
        if explode_less(&numbers[i], &numbers[0]) {
            numbers[..=i].rotate_right(1);
        } else {
            let mut j = i;
            while explode_less(&numbers[j], &numbers[j - 1]) {
                numbers.swap(j, j - 1);
                j -= 1;
            }
        }
    }
}

fn lib_pin_explode_stacked(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let mut edit = Edit::open_drawing(commit, args)?;
    let index = item_index(&edit.symbol, args.id("id"), "id")?;
    let LibItem::Pin(pin) = &mut edit.symbol.items[index] else {
        return Err(CommandError::Refused("Select a single pin with stacked notation to explode".to_string()));
    };
    let (mut stacked_numbers, is_valid) = expand_stacked_pin_notation(&pin.number);
    if !is_valid || stacked_numbers.len() <= 1 {
        return Err(CommandError::Refused("Selected pin does not have valid stacked notation".to_string()));
    }
    insertion_sort(&mut stacked_numbers);
    pin.set_number(&stacked_numbers[0]);
    pin.visible = true;
    let pin = pin.clone();
    for number in &stacked_numbers[1..] {
        let mut new_pin = Pin::new();
        new_pin.position = pin.position;
        new_pin.orientation = pin.orientation;
        new_pin.shape = pin.shape;
        new_pin.length = pin.length;
        new_pin.kind = if pin.kind == PinType::PowerIn { PinType::Passive } else { pin.kind };
        new_pin.set_name(&pin.name);
        new_pin.set_number(number);
        new_pin.name_text_size = pin.name_text_size;
        new_pin.number_text_size = pin.number_text_size;
        new_pin.unit = pin.unit;
        new_pin.body_style = pin.body_style;
        new_pin.visible = false;
        new_pin.uuid = Kiid::random();
        edit.symbol.items.push(LibItem::Pin(new_pin));
    }
    edit.store(commit);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::collapse_ranges;

    #[test]
    fn collapse_ranges_writes_runs_of_three_as_ranges_by_prefix() {
        let cases: [(&[&str], &str); 7] = [
            (&["1", "2", "3", "4"], "1-4"),
            (&["1", "2", "3", "4", "7", "8", "9"], "1-4,7-9"),
            (&["1", "3", "5"], "1,3,5"),
            (&["5", "6"], "5,6"),
            (&["1", "2", "4", "5", "6", "8", "9", "10", "11"], "1,2,4-6,8-11"),
            (&["AA1", "AA2", "AA3", "AB4", "CD12", "CD13", "CD14"], "AA1-AA3,AB4,CD12-CD14"),
            (&["GND", "7", "", "B2"], "7,B2,GND,(empty)"),
        ];
        for (numbers, expected) in cases {
            assert_eq!(collapse_ranges(numbers), expected, "{numbers:?}");
        }
    }
}
