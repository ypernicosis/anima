// Port of KiCad 10.0.8 eeschema/sch_label.cpp (the property registrations).

use crate::properties::prelude::*;
use crate::sch::label::LabelKind;

pub static SCH_DIRECTIVE_LABEL: Class = Class {
    name: "SCH_DIRECTIVE_LABEL",
    bases: &["SCH_LABEL_BASE"],
    props: &[
        Property { name: "Shape", kind: K::Enum(Choices::Fixed(crate::properties::enums::FLAG_SHAPE)), ..D },
        Property { name: "Pin length", kind: K::Int, display: Display::Size, ..D },
    ],
    replaced: &[],
    masked: &[("EDA_TEXT", "Bold"), ("EDA_TEXT", "Horizontal Justification"), ("EDA_TEXT", "Italic"), ("EDA_TEXT", "Text"), ("EDA_TEXT", "Thickness"), ("EDA_TEXT", "Vertical Justification")],
    avail_overrides: &[],
    write_overrides: &[],
};

pub static SCH_GLOBALLABEL: Class = Class {
    name: "SCH_GLOBALLABEL",
    bases: &["SCH_LABEL_BASE"],
    props: &[
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

pub static SCH_HIERLABEL: Class = Class {
    name: "SCH_HIERLABEL",
    bases: &["SCH_LABEL_BASE"],
    props: &[
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

pub static SCH_LABEL: Class = Class {
    name: "SCH_LABEL",
    bases: &["SCH_LABEL_BASE"],
    props: &[
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

pub static SCH_LABEL_BASE: Class = Class {
    name: "SCH_LABEL_BASE",
    bases: &["SCH_TEXT"],
    props: &[
        Property { name: "Shape", kind: K::Enum(Choices::Fixed(crate::properties::enums::LABEL_SHAPE)), avail: Some(has_label_shape), ..D },
    ],
    replaced: &[],
    masked: &[("EDA_TEXT", "Hyperlink")],
    avail_overrides: &[],
    write_overrides: &[],
};

fn has_label_shape(_: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::SchLabel(l) if matches!(l.kind, LabelKind::Global | LabelKind::Hierarchical)) || matches!(item, ItemRef::SchSheetPin(_))
}

