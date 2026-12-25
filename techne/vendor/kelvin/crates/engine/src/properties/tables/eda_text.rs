// Port of KiCad 10.0.8 common/eda_text.cpp (the property registrations).

use crate::properties::prelude::*;
use crate::properties::pred::eda_text::*;

pub static EDA_TEXT: Class = Class {
    name: "EDA_TEXT",
    bases: &[],
    props: &[
        Property { name: "Orientation", kind: K::Double, display: Display::Degree, ..D },
        Property { name: "Text", group: "Text Properties", kind: K::Str, ..D },
        Property { name: "Font", group: "Text Properties", kind: K::Str, hidden: HIDE_RULES_EDITOR, ..D },
        Property { name: "Auto Thickness", group: "Text Properties", kind: K::Bool, ..D },
        Property { name: "Thickness", group: "Text Properties", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Italic", group: "Text Properties", kind: K::Bool, ..D },
        Property { name: "Bold", group: "Text Properties", kind: K::Bool, ..D },
        Property { name: "Mirrored", group: "Text Properties", kind: K::Bool, ..D },
        Property { name: "Visible", group: "Text Properties", kind: K::Bool, avail: Some(is_field), ..D },
        Property { name: "Width", group: "Text Properties", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Height", group: "Text Properties", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Horizontal Justification", group: "Text Properties", kind: K::Enum(Choices::Fixed(crate::properties::enums::GR_TEXT_H_ALIGN_T)), ..D },
        Property { name: "Vertical Justification", group: "Text Properties", kind: K::Enum(Choices::Fixed(crate::properties::enums::GR_TEXT_V_ALIGN_T)), ..D },
        Property { name: "Color", group: "Text Properties", kind: K::Color, ..D },
        Property { name: "Hyperlink", group: "Text Properties", kind: K::Str, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

