// Port of KiCad 10.0.8 pcbnew/pcb_generator.cpp (the property registrations).

use crate::properties::prelude::*;

pub static PCB_GENERATOR: Class = Class {
    name: "PCB_GENERATOR",
    bases: &["BOARD_ITEM"],
    props: &[
        Property { name: "Update Order", group: "Generator Properties", kind: K::Int, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

