// Port of KiCad 10.0.8 pcbnew/pcb_tablecell.cpp (the property registrations).

use crate::properties::prelude::*;

pub static PCB_TABLECELL: Class = Class {
    name: "PCB_TABLECELL",
    bases: &["BOARD_ITEM", "BOARD_CONNECTED_ITEM", "PCB_TEXTBOX", "PCB_SHAPE", "EDA_SHAPE", "EDA_TEXT"],
    props: &[
        Property { name: "Column Width", group: "Table", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Row Height", group: "Table", kind: K::Int, display: Display::Size, ..D },
    ],
    replaced: &[],
    masked: &[("BOARD_CONNECTED_ITEM", "Net"), ("BOARD_ITEM", "Position X"), ("BOARD_ITEM", "Position Y"), ("EDA_SHAPE", "Corner Radius"), ("EDA_SHAPE", "End X"), ("EDA_SHAPE", "End Y"), ("EDA_SHAPE", "Height"), ("EDA_SHAPE", "Line Color"), ("EDA_SHAPE", "Line Style"), ("EDA_SHAPE", "Line Width"), ("EDA_SHAPE", "Shape"), ("EDA_SHAPE", "Start X"), ("EDA_SHAPE", "Start Y"), ("EDA_SHAPE", "Width"), ("EDA_TEXT", "Color"), ("EDA_TEXT", "Hyperlink"), ("EDA_TEXT", "Orientation"), ("PCB_SHAPE", "Layer"), ("PCB_SHAPE", "Soldermask"), ("PCB_SHAPE", "Soldermask Margin Override"), ("PCB_TEXTBOX", "Border"), ("PCB_TEXTBOX", "Border Style"), ("PCB_TEXTBOX", "Border Width"), ("PCB_TEXTBOX", "Knockout")],
    avail_overrides: &[],
    write_overrides: &[],
};

