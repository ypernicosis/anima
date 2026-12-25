// Port of KiCad 10.0.8 eeschema/sch_line.cpp (the property registrations).

use crate::properties::prelude::*;
use crate::sch::items::LineLayer;

pub static SCH_LINE: Class = Class {
    name: "SCH_LINE",
    bases: &["SCH_ITEM"],
    props: &[
        Property { name: "Start X", kind: K::Int, display: Display::Coord, coord: CoordType::AbsX, ..D },
        Property { name: "Start Y", kind: K::Int, display: Display::Coord, coord: CoordType::AbsY, ..D },
        Property { name: "End X", kind: K::Int, display: Display::Coord, coord: CoordType::AbsX, ..D },
        Property { name: "End Y", kind: K::Int, display: Display::Coord, coord: CoordType::AbsY, ..D },
        Property { name: "Length", kind: K::Double, display: Display::Size, ..D },
        Property { name: "Line Style", kind: K::Enum(Choices::Fixed(crate::properties::enums::LINE_STYLE)), avail: Some(is_graphic_line), ..D },
        Property { name: "Wire Style", kind: K::Enum(Choices::Fixed(crate::properties::enums::WIRE_STYLE)), avail: Some(is_wire_or_bus), ..D },
        Property { name: "Line Width", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Color", kind: K::Color, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

fn is_graphic_line(_: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::SchLine(l) if l.layer == LineLayer::Notes)
}

fn is_wire_or_bus(_: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::SchLine(l) if matches!(l.layer, LineLayer::Wire | LineLayer::Bus))
}

