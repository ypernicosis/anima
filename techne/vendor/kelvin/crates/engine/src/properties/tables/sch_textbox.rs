// Port of KiCad 10.0.8 eeschema/sch_textbox.cpp (the property registrations).

use crate::properties::prelude::*;

pub static SCH_TEXTBOX: Class = Class {
    name: "SCH_TEXTBOX",
    bases: &["SCH_SHAPE", "EDA_SHAPE", "EDA_TEXT"],
    props: &[
        Property { name: "Margin Left", group: "Margins", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Margin Top", group: "Margins", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Margin Right", group: "Margins", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Margin Bottom", group: "Margins", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Text Size", group: "Text Properties", kind: K::Int, display: Display::Size, ..D },
    ],
    replaced: &[],
    masked: &[("EDA_SHAPE", "Corner Radius"), ("EDA_SHAPE", "Shape"), ("EDA_TEXT", "Height"), ("EDA_TEXT", "Orientation"), ("EDA_TEXT", "Thickness"), ("EDA_TEXT", "Width")],
    avail_overrides: &[],
    write_overrides: &[],
};

