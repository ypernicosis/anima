// Port of KiCad 10.0.8 pcbnew/pcb_text.cpp (the property registrations).

use crate::properties::prelude::*;
use crate::properties::pred::pcb_text::*;

pub static PCB_TEXT: Class = Class {
    name: "PCB_TEXT",
    bases: &["BOARD_ITEM", "EDA_TEXT"],
    props: &[
        Property { name: "Knockout", group: "Text Properties", kind: K::Bool, base: "BOARD_ITEM", ..D },
        Property { name: "Keep Upright", group: "Text Properties", kind: K::Bool, base: "EDA_TEXT", ..D },
    ],
    replaced: &[],
    masked: &[("EDA_TEXT", "Color"), ("EDA_TEXT", "Hyperlink")],
    avail_overrides: &[("EDA_TEXT", "Keep Upright", is_footprint_text)],
    write_overrides: &[],
};

