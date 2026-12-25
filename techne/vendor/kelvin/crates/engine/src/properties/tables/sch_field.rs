// Port of KiCad 10.0.8 eeschema/sch_field.cpp (the property registrations).

use crate::properties::prelude::*;

pub static SCH_FIELD: Class = Class {
    name: "SCH_FIELD",
    bases: &["SCH_ITEM", "EDA_TEXT"],
    props: &[
        Property { name: "Horizontal Justification", kind: K::Enum(Choices::Fixed(crate::properties::enums::GR_TEXT_H_ALIGN_T)), ..D },
        Property { name: "Vertical Justification", kind: K::Enum(Choices::Fixed(crate::properties::enums::GR_TEXT_V_ALIGN_T)), ..D },
        Property { name: "Show Field Name", kind: K::Bool, ..D },
        Property { name: "Allow Autoplacement", kind: K::Bool, ..D },
        Property { name: "Text Size", group: "Text Properties", kind: K::Int, display: Display::Size, ..D },
    ],
    replaced: &[("EDA_TEXT", "Horizontal Justification"), ("EDA_TEXT", "Vertical Justification")],
    masked: &[("EDA_TEXT", "Height"), ("EDA_TEXT", "Hyperlink"), ("EDA_TEXT", "Mirrored"), ("EDA_TEXT", "Orientation"), ("EDA_TEXT", "Thickness"), ("EDA_TEXT", "Width"), ("SCH_ITEM", "Body Style"), ("SCH_ITEM", "Unit")],
    avail_overrides: &[("SCH_ITEM", "Private", is_non_mandatory_field)],
    write_overrides: &[("EDA_TEXT", "Text", is_not_generated_field)],
};

fn is_non_mandatory_field(_: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::SchField(f) if !f.id.is_mandatory())
}

fn is_not_generated_field(_: &Cx, item: &ItemRef) -> bool {
    !matches!(item, ItemRef::SchField(f) if f.generated)
}

