// Port of KiCad 10.0.8 eeschema/sch_screen.cpp (SCH_SCREEN::GetLabelOrientationForPoint) and
// eeschema/symb_transforms_utils.cpp (GetPinSpinStyle).

use crate::geom::V2;
use crate::geom::seg::Seg;
use crate::sch::items::{BusEntry, Line, LineLayer};
use crate::sch::label::SpinStyle;
use crate::sch::lib_symbol::PinOrientation;
use crate::sch::screen::{SchItem, Screen};
use crate::sch::symbol::{SYM_MIRROR_X, SYM_MIRROR_Y, SYM_ORIENT_90, SYM_ORIENT_180, SYM_ORIENT_270, Symbol};
use crate::sch::transform::{spin_mirror_x, spin_mirror_y};
use crate::sch::wires::symbol_pins;

fn on_segment(a: V2, b: V2, p: V2) -> bool {
    Seg::new(a, b).nearest_point(p) == p
}

fn degrees(from: V2, to: V2) -> f64 {
    f64::from(to.y - from.y).atan2(f64::from(to.x - from.x)).to_degrees()
}

pub fn normalize90(mut angle: f64) -> f64 {
    while angle < -90.0 {
        angle += 180.0;
    }
    while angle > 90.0 {
        angle -= 180.0;
    }
    angle
}

fn pin_spin_style(orientation: PinOrientation, symbol: &Symbol) -> SpinStyle {
    let mut ret = match orientation {
        PinOrientation::Right => SpinStyle::Left,
        PinOrientation::Left => SpinStyle::Right,
        PinOrientation::Up => SpinStyle::Bottom,
        PinOrientation::Down => SpinStyle::Up,
    };
    let symbol_orientation = symbol.transform.orientation();
    ret = match symbol_orientation & !(SYM_MIRROR_X | SYM_MIRROR_Y) {
        SYM_ORIENT_90 => match ret {
            SpinStyle::Up => SpinStyle::Left,
            SpinStyle::Bottom => SpinStyle::Right,
            SpinStyle::Left => SpinStyle::Bottom,
            SpinStyle::Right => SpinStyle::Up,
        },
        SYM_ORIENT_270 => match ret {
            SpinStyle::Up => SpinStyle::Right,
            SpinStyle::Bottom => SpinStyle::Left,
            SpinStyle::Left => SpinStyle::Up,
            SpinStyle::Right => SpinStyle::Bottom,
        },
        SYM_ORIENT_180 => spin_mirror_y(spin_mirror_x(ret)),
        _ => ret,
    };
    if symbol_orientation & SYM_MIRROR_X != 0 {
        ret = spin_mirror_x(ret);
    }
    if symbol_orientation & SYM_MIRROR_Y != 0 {
        ret = spin_mirror_y(ret);
    }
    ret
}

fn bus_entry_spin(screen: &Screen, entry: &BusEntry, position: V2, default: SpinStyle) -> SpinStyle {
    let ends = [entry.position, V2::new(entry.position.x + entry.size.x, entry.position.y + entry.size.y)];
    let bus = screen.items.iter().find_map(|item| match item {
        SchItem::Line(line) if line.layer == LineLayer::Bus && ends.iter().any(|end| on_segment(line.start, line.end, *end)) => Some(line),
        _ => None,
    });
    let Some(bus) = bus else { return default };
    let angle = degrees(bus.start, bus.end);
    if angle == 90.0 {
        if position.x < bus.start.x {
            return SpinStyle::Left;
        }
        if position.x > bus.start.x {
            return SpinStyle::Right;
        }
    } else if angle == 0.0 {
        if position.y < bus.start.y {
            return SpinStyle::Up;
        }
        if position.y > bus.start.y {
            return SpinStyle::Bottom;
        }
    }
    default
}

fn line_spin(line: &Line, position: V2) -> SpinStyle {
    let angle = normalize90(degrees(line.start, line.end));
    let at_end = line.end == position;
    if -45.0 < angle && angle <= 45.0 {
        if (line.start.x <= line.end.x) == at_end { SpinStyle::Right } else { SpinStyle::Left }
    } else if (line.start.y <= line.end.y) == at_end {
        SpinStyle::Bottom
    } else {
        SpinStyle::Up
    }
}

pub fn label_orientation_for_point(screen: &Screen, position: V2, default: SpinStyle) -> SpinStyle {
    let mut ret = default;
    for item in &screen.items {
        match item {
            SchItem::BusEntry(entry) if on_segment(entry.position, V2::new(entry.position.x + entry.size.x, entry.position.y + entry.size.y), position) => {
                ret = bus_entry_spin(screen, entry, position, ret);
            }
            SchItem::Line(line) if on_segment(line.start, line.end, position) => ret = line_spin(line, position),
            SchItem::Symbol(symbol) => {
                let lib = screen.lib_symbols.get(&symbol.sch_symbol_library_name());
                for pin in symbol_pins(symbol, lib).iter().filter(|pin| pin.position == position) {
                    if let Some(lib_pin) = super::sch_create::lib_pin_of(symbol, lib, pin.uuid) {
                        ret = pin_spin_style(lib_pin.orientation, symbol);
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    ret
}
