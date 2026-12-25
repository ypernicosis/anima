use std::path::PathBuf;

use crate::kiid::Kiid;
use crate::sch::lib_symbol::{LibItem, LibSymbol, Pin, PinOrientation, PinType};
use crate::sch::parse_symbol_lib;

use super::pins::synchronize_other_units;

fn corpus(path: &str) -> PathBuf {
    PathBuf::from(std::env::var("KELVIN_REF").expect("KELVIN_REF names the reference directory")).join("kicad/qa/data/eeschema").join(path)
}

fn quad_buffer() -> LibSymbol {
    let text = std::fs::read_to_string(corpus("variants/pic_programmer.kicad_sym")).unwrap();
    let mut symbol = parse_symbol_lib(&text).unwrap().symbol("74LS125").unwrap().clone();
    for item in &mut symbol.items {
        item.set_uuid(Kiid::random());
    }
    symbol
}

fn pins(symbol: &LibSymbol) -> Vec<&Pin> {
    symbol.items.iter().filter_map(|item| if let LibItem::Pin(pin) = item { Some(pin) } else { None }).collect()
}

fn first_gate_input(symbol: &LibSymbol) -> Pin {
    pins(symbol)
        .into_iter()
        .find(|pin| pin.unit == 1 && pin.kind == PinType::Input && pin.orientation == PinOrientation::Right)
        .unwrap()
        .clone()
}

fn count_matching_pins(symbol: &LibSymbol, edited: &Pin) -> usize {
    pins(symbol)
        .into_iter()
        .filter(|pin| {
            pin.uuid != edited.uuid
                && pin.unit != edited.unit
                && pin.position == edited.position
                && pin.orientation == edited.orientation
                && pin.kind == edited.kind
                && pin.visible == edited.visible
                && pin.name == edited.name
        })
        .count()
}

fn edit(symbol: &mut LibSymbol, id: Kiid, change: impl Fn(&mut Pin)) {
    for item in &mut symbol.items {
        if let LibItem::Pin(pin) = item
            && pin.uuid == id
        {
            change(pin);
        }
    }
}

#[test]
fn common_to_all_units_removes_subsumed_pins() {
    let mut symbol = quad_buffer();
    let original = first_gate_input(&symbol);
    let before = pins(&symbol).len();
    let expected = count_matching_pins(&symbol, &original);
    assert!(expected > 0);
    edit(&mut symbol, original.uuid, |pin| pin.unit = 0);
    let removed = synchronize_other_units(&mut symbol, original.uuid, &original);
    assert_eq!(removed, expected);
    assert_eq!(pins(&symbol).len(), before - expected);
    assert_eq!(pins(&symbol).iter().filter(|pin| pin.position == original.position).count(), 1);
}

#[test]
fn per_unit_edit_propagates_without_removing() {
    let mut symbol = quad_buffer();
    let original = first_gate_input(&symbol);
    let before = pins(&symbol).len();
    let expected = count_matching_pins(&symbol, &original);
    assert!(expected > 0);
    let size = original.name_text_size + crate::sch::format::mils_to_iu(10.0);
    edit(&mut symbol, original.uuid, |pin| {
        pin.set_name("SYNCED");
        pin.name_text_size = size;
    });
    assert_eq!(synchronize_other_units(&mut symbol, original.uuid, &original), 0);
    assert_eq!(pins(&symbol).len(), before);
    let propagated: Vec<&Pin> = pins(&symbol).into_iter().filter(|pin| pin.uuid != original.uuid && pin.position == original.position).collect();
    assert_eq!(propagated.len(), expected);
    assert!(propagated.iter().all(|pin| pin.name == "SYNCED" && pin.name_text_size == size));
}

fn pin_at(number: &str, x_mils: f64, unit: i32) -> Pin {
    let mut pin = Pin::new();
    pin.set_number(number);
    pin.position = crate::geom::V2::new(crate::sch::format::mils_to_iu(x_mils), 0);
    pin.unit = unit;
    pin
}

fn check(symbol: &LibSymbol) -> Vec<String> {
    super::checker::check_lib_symbol(symbol, crate::sch::format::mils_to_iu(50.0), crate::libeval::units::EdaUnits::Mils)
}

#[test]
fn duplicate_pin_detection_with_stacked_notation() {
    let mut symbol = LibSymbol::new("TestSymbol");
    symbol.items.push(LibItem::Pin(pin_at("[1-3]", 0.0, 0)));
    symbol.items.push(LibItem::Pin(pin_at("2", 100.0, 0)));
    let duplicates = |symbol: &LibSymbol| -> Vec<String> { check(symbol).into_iter().filter(|msg| msg.contains("Duplicate")).collect() };
    let messages = duplicates(&symbol);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].contains("Duplicate pin 2"));
    assert!(messages[0].contains("[1-3]"));
    if let LibItem::Pin(pin) = &mut symbol.items[1] {
        pin.set_number("5");
    }
    assert!(duplicates(&symbol).is_empty());
}

#[test]
fn checker_messages_follow_kicad_order_and_markup() {
    let mut symbol = LibSymbol::new("TestSymbol");
    symbol.field_mut(crate::sch::field::FieldId::Reference).unwrap().set_text("U1");
    symbol.unit_count = 2;
    symbol.items.push(LibItem::Pin(pin_at("1", 0.0, 1)));
    symbol.items.push(LibItem::Pin(pin_at("1", 100.0, 2)));
    let mut power = pin_at("3", 10.0, 1);
    power.set_name("VCC");
    power.kind = PinType::PowerIn;
    power.visible = false;
    symbol.items.push(LibItem::Pin(power));
    let corner = crate::geom::V2::new(crate::sch::format::mils_to_iu(50.0), crate::sch::format::mils_to_iu(50.0));
    let mut rectangle = crate::sch::shape::Shape::new(crate::sch::shape::ShapeKind::Rectangle, Kiid::random());
    rectangle.start = corner;
    rectangle.end = corner;
    symbol.items.push(LibItem::Shape(rectangle));
    assert_eq!(
        check(&symbol),
        [
            "<b>Warning: reference prefix</b><br>prefix ending by '0123456789?' can create issues if saved in a symbol library<br><br>",
            "<b>Duplicate pin 1</b>  at location <b>(100 mils, 0 mils)</b> conflicts with pin 1 at location <b>(0 mils, 0 mils)</b> in units B and A.<br><br>",
            "Info: <b>Hidden power pin 3</b> 'VCC' at location <b>(10 mils, 0 mils)</b> in unit A.<br>(Hidden power pins will drive their pin names on to any connected nets.)<br><br>",
            "<b>Off grid pin 3</b> 'VCC' at location <b>(10 mils, 0 mils)</b> in unit A.<br><br>",
            "<b>Graphic rectangle has size 0</b> at location <b>(50 mils, -50 mils)</b>.<br>",
        ]
    );
}

#[test]
fn a_power_symbol_without_pins_reports_the_pin_count_and_does_not_read_a_missing_pin() {
    let mut symbol = LibSymbol::new("PWR");
    symbol.power = crate::sch::lib_symbol::PowerKind::Global;
    let messages = check(&symbol);
    assert!(messages.contains(&"<b>A Power Symbol should have only one pin</b><br><br>".to_string()), "{messages:?}");
    assert!(!messages.iter().any(|message| message.contains("Suspicious Power Symbol")), "{messages:?}");
}
