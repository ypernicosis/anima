// Port of KiCad 10.0.8 eeschema/sch_symbol.cpp (the property registrations).

use crate::properties::prelude::*;

pub static SCH_SYMBOL: Class = Class {
    name: "SCH_SYMBOL",
    bases: &["SYMBOL"],
    props: &[
        Property { name: "Position X", kind: K::Int, display: Display::Coord, coord: CoordType::AbsX, ..D },
        Property { name: "Position Y", kind: K::Int, display: Display::Coord, coord: CoordType::AbsY, ..D },
        Property { name: "Orientation", kind: K::Enum(Choices::Fixed(crate::properties::enums::SYMBOL_ORIENTATION_PROP)), ..D },
        Property { name: "Mirror X", kind: K::Bool, ..D },
        Property { name: "Mirror Y", kind: K::Bool, ..D },
        Property { name: "Reference", group: "Fields", kind: K::Str, ..D },
        Property { name: "Value", group: "Fields", kind: K::Str, ..D },
        Property { name: "Library Link", group: "Fields", kind: K::Str, read_only: true, ..D },
        Property { name: "Library Description", group: "Fields", kind: K::Str, read_only: true, ..D },
        Property { name: "Keywords", group: "Fields", kind: K::Str, read_only: true, ..D },
        Property { name: "Unit", kind: K::Int, avail: Some(multi_unit), ..D },
        Property { name: "Body Style", kind: K::Str, avail: Some(multi_body_style), ..D },
        Property { name: "Exclude From Simulation", group: "Attributes", kind: K::Bool, ..D },
        Property { name: "Exclude From Bill of Materials", group: "Attributes", kind: K::Bool, ..D },
        Property { name: "Exclude From Board", group: "Attributes", kind: K::Bool, ..D },
        Property { name: "Exclude From Position Files", group: "Attributes", kind: K::Bool, ..D },
        Property { name: "Do not Populate", group: "Attributes", kind: K::Bool, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

fn multi_body_style(cx: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::SchSymbol(_)) && cx.has_lib_part && cx.parent_multi_body_style
}

fn multi_unit(cx: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::SchSymbol(_)) && cx.has_lib_part && cx.parent_multi_unit
}

