// Port of KiCad 10.0.8 eeschema/sch_bus_entry.cpp (the property registrations).

use crate::properties::prelude::*;

pub static SCH_BUS_BUS_ENTRY: Class = Class {
    name: "SCH_BUS_BUS_ENTRY",
    bases: &["SCH_BUS_ENTRY_BASE"],
    props: &[
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

pub static SCH_BUS_ENTRY_BASE: Class = Class {
    name: "SCH_BUS_ENTRY_BASE",
    bases: &["SCH_ITEM"],
    props: &[
        Property { name: "Wire Style", kind: K::Enum(Choices::Fixed(crate::properties::enums::WIRE_STYLE)), ..D },
        Property { name: "Line Width", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Color", kind: K::Color, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

pub static SCH_BUS_WIRE_ENTRY: Class = Class {
    name: "SCH_BUS_WIRE_ENTRY",
    bases: &["SCH_BUS_ENTRY_BASE"],
    props: &[
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

