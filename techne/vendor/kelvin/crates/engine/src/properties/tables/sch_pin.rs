// Port of KiCad 10.0.8 eeschema/sch_pin.cpp (the property registrations).

use crate::properties::prelude::*;

pub static SCH_PIN: Class = Class {
    name: "SCH_PIN",
    bases: &["SCH_ITEM"],
    props: &[
        Property { name: "Pin Name", kind: K::Str, writable: Some(is_symbol_editor), ..D },
        Property { name: "Pin Number", kind: K::Str, writable: Some(is_symbol_editor), ..D },
        Property { name: "Electrical Type", kind: K::Enum(Choices::Fixed(crate::properties::enums::ELECTRICAL_PINTYPE)), writable: Some(is_symbol_editor), ..D },
        Property { name: "Graphic Style", kind: K::Enum(Choices::Fixed(crate::properties::enums::GRAPHIC_PINSHAPE)), writable: Some(is_symbol_editor), ..D },
        Property { name: "Position X", kind: K::Int, display: Display::Coord, avail: Some(is_symbol_editor), ..D },
        Property { name: "Position Y", kind: K::Int, display: Display::Coord, avail: Some(is_symbol_editor), ..D },
        Property { name: "Orientation", kind: K::Enum(Choices::Fixed(crate::properties::enums::PIN_ORIENTATION)), writable: Some(is_symbol_editor), ..D },
        Property { name: "Length", kind: K::Int, display: Display::Size, writable: Some(is_symbol_editor), ..D },
        Property { name: "Name Text Size", kind: K::Int, display: Display::Size, avail: Some(is_symbol_editor), ..D },
        Property { name: "Number Text Size", kind: K::Int, display: Display::Size, avail: Some(is_symbol_editor), ..D },
        Property { name: "Visible", kind: K::Bool, avail: Some(is_symbol_editor), ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

fn is_symbol_editor(_: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::SchPin(_))
}

