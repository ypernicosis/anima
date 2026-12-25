// Port of KiCad 10.0.8 pcbnew/pcb_group.cpp (the property registrations).

use crate::properties::prelude::*;

pub static PCB_GROUP: Class = Class {
    name: "PCB_GROUP",
    bases: &["BOARD_ITEM", "EDA_GROUP"],
    props: &[
    ],
    replaced: &[],
    masked: &[("BOARD_ITEM", "Layer"), ("BOARD_ITEM", "Position X"), ("BOARD_ITEM", "Position Y")],
    avail_overrides: &[],
    write_overrides: &[],
};

