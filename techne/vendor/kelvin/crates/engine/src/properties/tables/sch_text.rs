// Port of KiCad 10.0.8 eeschema/sch_text.cpp (the property registrations).

use crate::properties::prelude::*;

pub static SCH_TEXT: Class = Class {
    name: "SCH_TEXT",
    bases: &["SCH_ITEM", "EDA_TEXT"],
    props: &[
        Property { name: "Text Size", group: "Text Properties", kind: K::Int, display: Display::Size, ..D },
    ],
    replaced: &[],
    masked: &[("EDA_TEXT", "Height"), ("EDA_TEXT", "Mirrored"), ("EDA_TEXT", "Orientation"), ("EDA_TEXT", "Thickness"), ("EDA_TEXT", "Width")],
    avail_overrides: &[],
    write_overrides: &[],
};

