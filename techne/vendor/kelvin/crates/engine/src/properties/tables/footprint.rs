// Port of KiCad 10.0.8 pcbnew/footprint.cpp (the property registrations).

use crate::properties::prelude::*;
use crate::properties::pred::board_item::*;

pub static FOOTPRINT: Class = Class {
    name: "FOOTPRINT",
    bases: &["BOARD_ITEM", "BOARD_ITEM_CONTAINER"],
    props: &[
        Property { name: "Layer", kind: K::Enum(Choices::FootprintLayers), avail: Some(is_not_footprint_holder), ..D },
        Property { name: "Orientation", kind: K::Double, display: Display::Degree, avail: Some(is_not_footprint_holder), ..D },
        Property { name: "Reference", group: "Fields", kind: K::Str, ..D },
        Property { name: "Library Link", group: "Footprint Properties", kind: K::Str, read_only: true, ..D },
        Property { name: "Library Description", group: "Footprint Properties", kind: K::Str, read_only: true, ..D },
        Property { name: "Keywords", group: "Footprint Properties", kind: K::Str, read_only: true, ..D },
        Property { name: "Component Class", group: "Footprint Properties", kind: K::Str, hidden: HIDE_LIBRARY_EDITORS, read_only: true, ..D },
        Property { name: "Not in Schematic", group: "Attributes", kind: K::Bool, ..D },
        Property { name: "Exclude From Position Files", group: "Attributes", kind: K::Bool, ..D },
        Property { name: "Exclude From Bill of Materials", group: "Attributes", kind: K::Bool, ..D },
        Property { name: "Do not Populate", group: "Attributes", kind: K::Bool, ..D },
        Property { name: "Exempt From Courtyard Requirement", group: "Overrides", kind: K::Bool, ..D },
        Property { name: "Clearance Override", group: "Overrides", kind: K::OptInt, display: Display::Size, ..D },
        Property { name: "Solderpaste Margin Override", group: "Overrides", kind: K::OptInt, display: Display::Size, ..D },
        Property { name: "Solderpaste Margin Ratio Override", group: "Overrides", kind: K::OptDouble, display: Display::Ratio, ..D },
        Property { name: "Zone Connection Style", group: "Overrides", kind: K::Enum(Choices::Fixed(crate::properties::enums::ZONE_CONNECTION)), ..D },
    ],
    replaced: &[("BOARD_ITEM", "Layer")],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

