// Port of KiCad 10.0.8 pcbnew/pcb_marker.cpp (the property registrations).

use crate::properties::prelude::*;

pub static PCB_MARKER: Class = Class {
    name: "PCB_MARKER",
    bases: &["BOARD_ITEM", "MARKER_BASE"],
    props: &[
    ],
    replaced: &[],
    masked: &[("BOARD_ITEM", "Layer"), ("BOARD_ITEM", "Locked")],
    avail_overrides: &[],
    write_overrides: &[],
};

