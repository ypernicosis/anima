// Port of KiCad 10.0.8 pcbnew/board_connected_item.cpp (the property registrations).

use crate::properties::prelude::*;
use crate::properties::pred::board_connected_item::*;

pub static BOARD_CONNECTED_ITEM: Class = Class {
    name: "BOARD_CONNECTED_ITEM",
    bases: &["BOARD_ITEM"],
    props: &[
        Property { name: "Layer", kind: K::Enum(Choices::AllLayers), ..D },
        Property { name: "Net", kind: K::Enum(Choices::Nets), display: Display::Net, hidden: HIDE_RULES_EDITOR | HIDE_LIBRARY_EDITORS, ..D },
        Property { name: "Net Class", kind: K::Str, hidden: HIDE_RULES_EDITOR | HIDE_PROPERTIES_MANAGER | HIDE_LIBRARY_EDITORS, read_only: true, ..D },
        Property { name: "NetClass", kind: K::Str, hidden: HIDE_PROPERTIES_MANAGER | HIDE_LIBRARY_EDITORS, read_only: true, ..D },
        Property { name: "NetName", kind: K::Str, hidden: HIDE_PROPERTIES_MANAGER | HIDE_LIBRARY_EDITORS, read_only: true, ..D },
        Property { name: "Enable Teardrops", group: "Teardrops", kind: K::Bool, avail: Some(supports_teardrops), ..D },
        Property { name: "Best Length Ratio", group: "Teardrops", kind: K::Double, avail: Some(supports_teardrops), validator: Some(Validator::PositiveRatio), ..D },
        Property { name: "Max Length", group: "Teardrops", kind: K::Int, display: Display::Size, avail: Some(supports_teardrops), ..D },
        Property { name: "Best Width Ratio", group: "Teardrops", kind: K::Double, avail: Some(supports_teardrops), validator: Some(Validator::PositiveRatio), ..D },
        Property { name: "Max Width", group: "Teardrops", kind: K::Int, display: Display::Size, avail: Some(supports_teardrops), ..D },
        Property { name: "Curved Teardrops", group: "Teardrops", kind: K::Bool, avail: Some(supports_teardrops), ..D },
        Property { name: "Prefer Zone Connections", group: "Teardrops", kind: K::Bool, avail: Some(supports_teardrop_prefer_zone_setting), ..D },
        Property { name: "Allow Teardrops To Span Two Tracks", group: "Teardrops", kind: K::Bool, avail: Some(supports_teardrops), ..D },
        Property { name: "Max Width Ratio", group: "Teardrops", kind: K::Double, avail: Some(supports_teardrops), ..D },
    ],
    replaced: &[("BOARD_ITEM", "Layer")],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

