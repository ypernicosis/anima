// Port of KiCad 10.0.8 pcbnew/pcb_barcode.cpp (the property registrations).

use crate::properties::prelude::*;
use crate::properties::pred::pcb_barcode::*;

pub static PCB_BARCODE: Class = Class {
    name: "PCB_BARCODE",
    bases: &["BOARD_ITEM"],
    props: &[
        Property { name: "Text", group: "Barcode Properties", kind: K::Str, ..D },
        Property { name: "Show Text", group: "Barcode Properties", kind: K::Bool, ..D },
        Property { name: "Text Size", group: "Barcode Properties", kind: K::Int, display: Display::Coord, ..D },
        Property { name: "Width", group: "Barcode Properties", kind: K::Int, display: Display::Coord, ..D },
        Property { name: "Height", group: "Barcode Properties", kind: K::Int, display: Display::Coord, ..D },
        Property { name: "Orientation", group: "Barcode Properties", kind: K::Double, ..D },
        Property { name: "Barcode Type", group: "Barcode Properties", kind: K::Enum(Choices::Fixed(crate::properties::enums::BARCODE_T)), ..D },
        Property { name: "Error Correction", group: "Barcode Properties", kind: K::Enum(Choices::Fixed(crate::properties::enums::BARCODE_ECC_T)), avail: Some(is_q_r_code), ..D },
        Property { name: "Knockout", group: "Barcode Properties", kind: K::Bool, ..D },
        Property { name: "Margin X", group: "Barcode Properties", kind: K::Int, display: Display::Coord, avail: Some(has_knockout), ..D },
        Property { name: "Margin Y", group: "Barcode Properties", kind: K::Int, display: Display::Coord, avail: Some(has_knockout), ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

