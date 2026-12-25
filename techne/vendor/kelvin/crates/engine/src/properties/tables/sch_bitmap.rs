// Port of KiCad 10.0.8 eeschema/sch_bitmap.cpp (the property registrations).

use crate::properties::prelude::*;

pub static SCH_BITMAP: Class = Class {
    name: "SCH_BITMAP",
    bases: &["SCH_ITEM"],
    props: &[
        Property { name: "Position X", kind: K::Int, display: Display::Coord, ..D },
        Property { name: "Position Y", kind: K::Int, display: Display::Coord, ..D },
        Property { name: "Scale", group: "Image Properties", kind: K::Double, ..D },
        Property { name: "Transform Offset X", group: "Image Properties", kind: K::Int, display: Display::Coord, coord: CoordType::AbsX, ..D },
        Property { name: "Transform Offset Y", group: "Image Properties", kind: K::Int, display: Display::Coord, coord: CoordType::AbsY, ..D },
        Property { name: "Width", group: "Image Properties", kind: K::Int, display: Display::Coord, ..D },
        Property { name: "Height", group: "Image Properties", kind: K::Int, display: Display::Coord, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

