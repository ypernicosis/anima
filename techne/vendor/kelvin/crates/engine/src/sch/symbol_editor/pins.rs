// Port of KiCad 10.0.8 eeschema/tools/symbol_editor_pin_tool.cpp (SynchronizeOtherUnits, CreateImagePins,
// PushPinProperties) and the library pin edits of eeschema/sch_pin.cpp (ChangeLength, RotatePin, MirrorHorizontallyPin,
// MirrorVerticallyPin).

use crate::geom::V2;
use crate::geom::eda_angle::{ANGLE_90, ANGLE_270};
use crate::geom::shape::FlipDirection;
use crate::geom::trigo::rotate_point_around;
use crate::kiid::Kiid;

use super::super::lib_symbol::{LibItem, LibSymbol, Pin, PinOrientation};

pub fn synchronized_by_default(symbol: &LibSymbol) -> bool {
    !symbol.is_derived && symbol.unit_count > 1 && !symbol.units_locked
}

pub fn change_length(pin: &mut Pin, length: i32) {
    let change = pin.length - length;
    let offset = match pin.orientation {
        PinOrientation::Right => V2::new(change, 0),
        PinOrientation::Left => V2::new(-change, 0),
        PinOrientation::Up => V2::new(0, -change),
        PinOrientation::Down => V2::new(0, change),
    };
    pin.position += offset;
    pin.length = length;
}

pub fn rotate(pin: &mut Pin, centre: V2, ccw: bool) {
    let angle = if ccw { ANGLE_90 } else { ANGLE_270 };
    rotate_point_around(&mut pin.position, centre, angle);
    pin.orientation = match (pin.orientation, ccw) {
        (PinOrientation::Right, true) => PinOrientation::Up,
        (PinOrientation::Up, true) => PinOrientation::Left,
        (PinOrientation::Left, true) => PinOrientation::Down,
        (PinOrientation::Down, true) => PinOrientation::Right,
        (PinOrientation::Right, false) => PinOrientation::Down,
        (PinOrientation::Up, false) => PinOrientation::Right,
        (PinOrientation::Left, false) => PinOrientation::Up,
        (PinOrientation::Down, false) => PinOrientation::Left,
    };
}

pub fn mirror(pin: &mut Pin, centre: i32, direction: FlipDirection) {
    match direction {
        FlipDirection::LeftRight => {
            pin.position.x = -(pin.position.x - centre) + centre;
            pin.orientation = match pin.orientation {
                PinOrientation::Right => PinOrientation::Left,
                PinOrientation::Left => PinOrientation::Right,
                other => other,
            };
        }
        FlipDirection::TopBottom => {
            pin.position.y = -(pin.position.y - centre) + centre;
            pin.orientation = match pin.orientation {
                PinOrientation::Up => PinOrientation::Down,
                PinOrientation::Down => PinOrientation::Up,
                other => other,
            };
        }
    }
}

fn pin_mut(symbol: &mut LibSymbol, id: Kiid) -> Option<&mut Pin> {
    symbol.items.iter_mut().find_map(|item| match item {
        LibItem::Pin(pin) if pin.uuid == id => Some(pin),
        _ => None,
    })
}

pub fn synchronize_other_units(symbol: &mut LibSymbol, edited: Kiid, original: &Pin) -> usize {
    let Some(pin) = pin_mut(symbol, edited).cloned() else { return 0 };
    let mut got_unit = vec![false; symbol.unit_count.max(0) as usize + 1];
    let mark = |got_unit: &mut Vec<bool>, unit: i32| {
        if unit >= 0 && (unit as usize) < got_unit.len() {
            got_unit[unit as usize] = true;
        }
    };
    let done = |got_unit: &Vec<bool>, unit: i32| unit >= 0 && (unit as usize) < got_unit.len() && got_unit[unit as usize];
    mark(&mut got_unit, pin.unit);
    let mut remove = Vec::new();
    for item in &mut symbol.items {
        let LibItem::Pin(other) = item else { continue };
        if other.uuid == edited || done(&got_unit, other.unit) {
            continue;
        }
        if other.position != original.position
            || other.orientation != original.orientation
            || other.kind != original.kind
            || other.visible != original.visible
            || other.name != original.name
        {
            continue;
        }
        if other.body_style == pin.body_style {
            change_length(other, pin.length);
            other.position = pin.position;
            other.shape = pin.shape;
        }
        other.orientation = pin.orientation;
        other.kind = pin.kind;
        other.visible = pin.visible;
        other.name = pin.name.clone();
        other.name_text_size = pin.name_text_size;
        other.number_text_size = pin.number_text_size;
        mark(&mut got_unit, other.unit);
        let covers_body_styles = pin.body_style == 0 && (pin.unit == 0 || other.unit == pin.unit);
        let covers_units = pin.unit == 0 && (pin.body_style == 0 || other.body_style == pin.body_style);
        if covers_body_styles || covers_units {
            remove.push(other.uuid);
        }
    }
    symbol.items.retain(|item| !matches!(item, LibItem::Pin(other) if remove.contains(&other.uuid)));
    remove.len()
}

pub fn image_pins(symbol: &LibSymbol, pin: &Pin) -> Vec<Pin> {
    if pin.unit == 0 {
        return Vec::new();
    }
    (1..=symbol.unit_count)
        .filter(|&unit| unit != pin.unit)
        .map(|unit| {
            let mut copy = pin.clone();
            let letter = char::from_u32('A' as u32 + unit as u32 - 1).unwrap_or('?');
            copy.number = format!("{}-U{letter}", pin.number);
            copy.unit = unit;
            copy.uuid = Kiid::random();
            copy
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushedProperty {
    Length,
    NameSize,
    NumberSize,
}

pub fn push_pin_properties(symbol: &mut LibSymbol, source: Kiid, property: PushedProperty, body_style: i32) {
    let Some(from) = pin_mut(symbol, source).cloned() else { return };
    for item in &mut symbol.items {
        let LibItem::Pin(pin) = item else { continue };
        if pin.uuid == source {
            continue;
        }
        match property {
            PushedProperty::Length => {
                if pin.body_style == 0 || pin.body_style == body_style {
                    change_length(pin, from.length);
                }
            }
            PushedProperty::NameSize => pin.name_text_size = from.name_text_size,
            PushedProperty::NumberSize => pin.number_text_size = from.number_text_size,
        }
    }
}
