// Port of KiCad 10.0.8 pcbnew/pcb_field.cpp (the property registrations).

use crate::properties::prelude::*;

pub static PCB_FIELD: Class = Class {
    name: "PCB_FIELD",
    bases: &["BOARD_ITEM", "PCB_TEXT", "EDA_TEXT"],
    props: &[
        Property { name: "Name", kind: K::Str, hidden: HIDE_LIBRARY_EDITORS | HIDE_PROPERTIES_MANAGER, read_only: true, ..D },
    ],
    replaced: &[],
    masked: &[("EDA_TEXT", "Color"), ("EDA_TEXT", "Hyperlink")],
    avail_overrides: &[],
    write_overrides: &[],
};

