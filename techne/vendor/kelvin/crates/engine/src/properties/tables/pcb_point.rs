// Port of KiCad 10.0.8 pcbnew/pcb_point.cpp (the property registrations).

use crate::properties::prelude::*;

pub static PCB_POINT: Class = Class {
    name: "PCB_POINT",
    bases: &["BOARD_ITEM"],
    props: &[
        Property { name: "Size", kind: K::Int, display: Display::Size, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

