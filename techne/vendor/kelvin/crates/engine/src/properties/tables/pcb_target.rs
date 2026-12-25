// Port of KiCad 10.0.8 pcbnew/pcb_target.cpp (the property registrations).

use crate::properties::prelude::*;

pub static PCB_TARGET: Class = Class {
    name: "PCB_TARGET",
    bases: &["BOARD_ITEM"],
    props: &[
        Property { name: "Size", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Width", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Shape", kind: K::Int, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

