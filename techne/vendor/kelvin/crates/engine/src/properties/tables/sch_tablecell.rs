// Port of KiCad 10.0.8 eeschema/sch_tablecell.cpp (the property registrations).

use crate::properties::prelude::*;

pub static SCH_TABLECELL: Class = Class {
    name: "SCH_TABLECELL",
    bases: &["SCH_TEXTBOX", "SCH_SHAPE", "EDA_SHAPE", "EDA_TEXT"],
    props: &[
        Property { name: "Column Width", group: "Table", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Row Height", group: "Table", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Background Fill", group: "Cell Properties", kind: K::Bool, base: "EDA_SHAPE", ..D },
        Property { name: "Background Fill Color", group: "Cell Properties", kind: K::Color, base: "EDA_SHAPE", hidden: HIDE_RULES_EDITOR, ..D },
    ],
    replaced: &[],
    masked: &[("EDA_SHAPE", "Corner Radius"), ("EDA_SHAPE", "End X"), ("EDA_SHAPE", "End Y"), ("EDA_SHAPE", "Fill"), ("EDA_SHAPE", "Fill Color"), ("EDA_SHAPE", "Height"), ("EDA_SHAPE", "Line Color"), ("EDA_SHAPE", "Line Style"), ("EDA_SHAPE", "Line Width"), ("EDA_SHAPE", "Shape"), ("EDA_SHAPE", "Start X"), ("EDA_SHAPE", "Start Y"), ("EDA_SHAPE", "Width"), ("EDA_TEXT", "Height"), ("EDA_TEXT", "Hyperlink"), ("EDA_TEXT", "Mirrored"), ("EDA_TEXT", "Orientation"), ("EDA_TEXT", "Thickness"), ("EDA_TEXT", "Visible"), ("EDA_TEXT", "Width")],
    avail_overrides: &[],
    write_overrides: &[],
};

