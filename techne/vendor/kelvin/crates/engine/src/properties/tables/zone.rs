// Port of KiCad 10.0.8 pcbnew/zone.cpp (the property registrations).

use crate::properties::prelude::*;
use crate::properties::pred::zone::*;

pub static ZONE: Class = Class {
    name: "ZONE",
    bases: &["BOARD_CONNECTED_ITEM"],
    props: &[
        Property { name: "Position X", kind: K::Int, display: Display::Coord, coord: CoordType::AbsX, hidden: HIDE_PROPERTIES_MANAGER, read_only: true, ..D },
        Property { name: "Position Y", kind: K::Int, display: Display::Coord, coord: CoordType::AbsY, hidden: HIDE_PROPERTIES_MANAGER, read_only: true, ..D },
        Property { name: "Layer", kind: K::Enum(Choices::AllLayers), hidden: HIDE_PROPERTIES_MANAGER, ..D },
        Property { name: "Priority", kind: K::Uint, avail: Some(is_copper_zone), ..D },
        Property { name: "Name", kind: K::Str, ..D },
        Property { name: "Keep Out Tracks", group: "Keepout", kind: K::Bool, avail: Some(is_rule_area), ..D },
        Property { name: "Keep Out Vias", group: "Keepout", kind: K::Bool, avail: Some(is_rule_area), ..D },
        Property { name: "Keep Out Pads", group: "Keepout", kind: K::Bool, avail: Some(is_rule_area), ..D },
        Property { name: "Keep Out Zone Fills", group: "Keepout", kind: K::Bool, avail: Some(is_rule_area), ..D },
        Property { name: "Keep Out Footprints", group: "Keepout", kind: K::Bool, avail: Some(is_rule_area), ..D },
        Property { name: "Enable", group: "Placement", kind: K::Bool, avail: Some(is_rule_area), ..D },
        Property { name: "Source Type", group: "Placement", kind: K::Enum(Choices::Fixed(crate::properties::enums::PLACEMENT_SOURCE_T)), avail: Some(is_rule_area), ..D },
        Property { name: "Source Name", group: "Placement", kind: K::Str, avail: Some(is_rule_area), ..D },
        Property { name: "Fill Mode", group: "Fill Style", kind: K::Enum(Choices::Fixed(crate::properties::enums::ZONE_FILL_MODE)), avail: Some(is_copper_zone), ..D },
        Property { name: "Hatch Orientation", group: "Fill Style", kind: K::Angle, display: Display::Degree, avail: Some(is_copper_zone), writable: Some(is_hatched_fill), ..D },
        Property { name: "Hatch Width", group: "Fill Style", kind: K::Int, display: Display::Size, avail: Some(is_copper_zone), writable: Some(is_hatched_fill), ..D },
        Property { name: "Hatch Gap", group: "Fill Style", kind: K::Int, display: Display::Size, avail: Some(is_copper_zone), writable: Some(is_hatched_fill), ..D },
        Property { name: "Hatch Minimum Hole Ratio", group: "Fill Style", kind: K::Double, avail: Some(is_copper_zone), writable: Some(is_hatched_fill), validator: Some(Validator::PositiveRatio), ..D },
        Property { name: "Smoothing Effort", group: "Fill Style", kind: K::Int, avail: Some(is_copper_zone), writable: Some(is_hatched_fill), ..D },
        Property { name: "Smoothing Amount", group: "Fill Style", kind: K::Double, avail: Some(is_copper_zone), writable: Some(is_hatched_fill), ..D },
        Property { name: "Remove Islands", group: "Fill Style", kind: K::Enum(Choices::Fixed(crate::properties::enums::ISLAND_REMOVAL_MODE)), avail: Some(is_copper_zone), ..D },
        Property { name: "Minimum Island Area", group: "Fill Style", kind: K::Long, display: Display::Area, avail: Some(is_copper_zone), writable: Some(is_area_based_island_removal), ..D },
        Property { name: "Clearance", group: "Electrical", kind: K::OptInt, display: Display::Size, avail: Some(is_copper_zone), validator: Some(Validator::RangeInt(0, 100_000_000)), ..D },
        Property { name: "Minimum Width", group: "Electrical", kind: K::Int, display: Display::Size, avail: Some(is_copper_zone), validator: Some(Validator::RangeInt(25_000, i32::MAX)), ..D },
        Property { name: "Pad Connections", group: "Electrical", kind: K::Enum(Choices::Fixed(crate::properties::enums::ZONE_CONNECTION)), avail: Some(is_copper_zone), ..D },
        Property { name: "Thermal Relief Gap", group: "Electrical", kind: K::Int, display: Display::Size, avail: Some(is_copper_zone), validator: Some(Validator::PositiveInt), ..D },
        Property { name: "Thermal Relief Spoke Width", group: "Electrical", kind: K::Int, display: Display::Size, avail: Some(is_copper_zone), ..D },
    ],
    replaced: &[("BOARD_ITEM", "Position X"), ("BOARD_ITEM", "Position Y"), ("BOARD_CONNECTED_ITEM", "Layer")],
    masked: &[],
    avail_overrides: &[("BOARD_CONNECTED_ITEM", "Net", is_copper_zone), ("BOARD_CONNECTED_ITEM", "Net Class", is_copper_zone)],
    write_overrides: &[],
};

