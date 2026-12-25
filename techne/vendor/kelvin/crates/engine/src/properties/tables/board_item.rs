// Port of KiCad 10.0.8 pcbnew/board_item.cpp (the property registrations).

use crate::properties::prelude::*;
use crate::properties::pred::board_item::*;

pub static BOARD_ITEM: Class = Class {
    name: "BOARD_ITEM",
    bases: &["EDA_ITEM"],
    props: &[
        Property { name: "Parent", kind: K::Str, hidden: HIDE_LIBRARY_EDITORS | HIDE_PROPERTIES_MANAGER, read_only: true, ..D },
        Property { name: "Position X", kind: K::Int, display: Display::Coord, coord: CoordType::AbsX, ..D },
        Property { name: "Position Y", kind: K::Int, display: Display::Coord, coord: CoordType::AbsY, ..D },
        Property { name: "Layer", kind: K::Enum(Choices::AllLayers), ..D },
        Property { name: "Locked", kind: K::Bool, avail: Some(is_not_footprint_holder), ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

