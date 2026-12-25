// Port of KiCad 10.0.8 pcbnew/pcb_dimension.cpp (the property registrations).

use crate::properties::prelude::*;

pub static PCB_DIMENSION_BASE: Class = Class {
    name: "PCB_DIMENSION_BASE",
    bases: &["PCB_TEXT", "BOARD_ITEM", "EDA_TEXT"],
    props: &[
        Property { name: "Prefix", group: "Dimension Properties", kind: K::Str, avail: Some(is_not_leader), ..D },
        Property { name: "Suffix", group: "Dimension Properties", kind: K::Str, avail: Some(is_not_leader), ..D },
        Property { name: "Override Text", group: "Dimension Properties", kind: K::Str, avail: Some(is_not_leader), ..D },
        Property { name: "Text", group: "Dimension Properties", kind: K::Str, avail: Some(is_leader), ..D },
        Property { name: "Units", group: "Dimension Properties", kind: K::Enum(Choices::Fixed(crate::properties::enums::DIM_UNITS_MODE)), avail: Some(is_not_leader), ..D },
        Property { name: "Units Format", group: "Dimension Properties", kind: K::Enum(Choices::Fixed(crate::properties::enums::DIM_UNITS_FORMAT)), avail: Some(is_not_leader), ..D },
        Property { name: "Precision", group: "Dimension Properties", kind: K::Enum(Choices::Fixed(crate::properties::enums::DIM_PRECISION)), avail: Some(is_not_leader), ..D },
        Property { name: "Suppress Trailing Zeroes", group: "Dimension Properties", kind: K::Bool, avail: Some(is_not_leader), ..D },
        Property { name: "Arrow Direction", group: "Dimension Properties", kind: K::Enum(Choices::Fixed(crate::properties::enums::DIM_ARROW_DIRECTION)), avail: Some(is_multi_arrow_direction), ..D },
        Property { name: "Line Thickness", group: "Dimension Properties", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Arrow Length", group: "Dimension Properties", kind: K::Int, display: Display::Size, avail: Some(is_not_center), ..D },
        Property { name: "Extension Line Offset", group: "Dimension Properties", kind: K::Int, display: Display::Size, avail: Some(is_not_center), ..D },
        Property { name: "Text Position", group: "Text Properties", kind: K::Enum(Choices::Fixed(crate::properties::enums::DIM_TEXT_POSITION)), avail: Some(is_not_leader), ..D },
        Property { name: "Keep Aligned with Dimension", group: "Text Properties", kind: K::Bool, ..D },
        Property { name: "Orientation", group: "Text Properties", kind: K::Double, display: Display::Degree, writable: Some(is_text_orientation_writeable), ..D },
    ],
    replaced: &[],
    masked: &[("EDA_TEXT", "Orientation")],
    avail_overrides: &[],
    write_overrides: &[],
};

pub static PCB_DIM_ALIGNED: Class = Class {
    name: "PCB_DIM_ALIGNED",
    bases: &["BOARD_ITEM", "EDA_TEXT", "PCB_TEXT", "PCB_DIMENSION_BASE"],
    props: &[
        Property { name: "Crossbar Height", group: "Dimension Properties", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Extension Line Overshoot", group: "Dimension Properties", kind: K::Int, display: Display::Size, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[("BOARD_ITEM", "Knockout", pcb_dim_aligned_knockout_avail), ("EDA_TEXT", "Hyperlink", pcb_dim_aligned_hyperlink_avail), ("EDA_TEXT", "Text", pcb_dim_aligned_text_avail), ("EDA_TEXT", "Vertical Justification", pcb_dim_aligned_vertical_justification_avail)],
    write_overrides: &[],
};

pub static PCB_DIM_CENTER: Class = Class {
    name: "PCB_DIM_CENTER",
    bases: &["BOARD_ITEM", "EDA_TEXT", "PCB_TEXT", "PCB_DIMENSION_BASE"],
    props: &[
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[("BOARD_ITEM", "Knockout", pcb_dim_center_knockout_avail), ("EDA_TEXT", "Hyperlink", pcb_dim_center_hyperlink_avail), ("EDA_TEXT", "Text", pcb_dim_center_text_avail), ("EDA_TEXT", "Vertical Justification", pcb_dim_center_vertical_justification_avail)],
    write_overrides: &[],
};

pub static PCB_DIM_LEADER: Class = Class {
    name: "PCB_DIM_LEADER",
    bases: &["BOARD_ITEM", "EDA_TEXT", "PCB_TEXT", "PCB_DIMENSION_BASE"],
    props: &[
        Property { name: "Text Frame", group: "Dimension Properties", kind: K::Enum(Choices::Fixed(crate::properties::enums::DIM_TEXT_BORDER)), ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[("BOARD_ITEM", "Knockout", pcb_dim_leader_knockout_avail), ("EDA_TEXT", "Hyperlink", pcb_dim_leader_hyperlink_avail), ("EDA_TEXT", "Text", pcb_dim_leader_text_avail), ("EDA_TEXT", "Vertical Justification", pcb_dim_leader_vertical_justification_avail)],
    write_overrides: &[],
};

pub static PCB_DIM_ORTHOGONAL: Class = Class {
    name: "PCB_DIM_ORTHOGONAL",
    bases: &["BOARD_ITEM", "EDA_TEXT", "PCB_TEXT", "PCB_DIMENSION_BASE", "PCB_DIM_ALIGNED"],
    props: &[
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[("BOARD_ITEM", "Knockout", pcb_dim_orthogonal_knockout_avail), ("EDA_TEXT", "Hyperlink", pcb_dim_orthogonal_hyperlink_avail), ("EDA_TEXT", "Text", pcb_dim_orthogonal_text_avail), ("EDA_TEXT", "Vertical Justification", pcb_dim_orthogonal_vertical_justification_avail)],
    write_overrides: &[],
};

pub static PCB_DIM_RADIAL: Class = Class {
    name: "PCB_DIM_RADIAL",
    bases: &["BOARD_ITEM", "EDA_TEXT", "PCB_TEXT", "PCB_DIMENSION_BASE"],
    props: &[
        Property { name: "Leader Length", group: "Dimension Properties", kind: K::Int, display: Display::Size, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[("BOARD_ITEM", "Knockout", pcb_dim_radial_knockout_avail), ("EDA_TEXT", "Hyperlink", pcb_dim_radial_hyperlink_avail), ("EDA_TEXT", "Text", pcb_dim_radial_text_avail), ("EDA_TEXT", "Vertical Justification", pcb_dim_radial_vertical_justification_avail)],
    write_overrides: &[],
};

fn is_leader(_: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::Dimension(d) if matches!(d.kind, crate::pcb::dimension::DimensionKind::Leader { .. }))
}

fn is_multi_arrow_direction(_: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::Dimension(d) if matches!(d.kind, crate::pcb::dimension::DimensionKind::Aligned { .. }))
}

fn is_not_center(_: &Cx, item: &ItemRef) -> bool {
    !matches!(item, ItemRef::Dimension(d) if matches!(d.kind, crate::pcb::dimension::DimensionKind::Center))
}

fn is_not_leader(_: &Cx, item: &ItemRef) -> bool {
    !matches!(item, ItemRef::Dimension(d) if matches!(d.kind, crate::pcb::dimension::DimensionKind::Leader { .. }))
}

fn is_text_orientation_writeable(_: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::Dimension(d) if !d.keep_text_aligned)
}

fn pcb_dim_aligned_hyperlink_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_aligned_knockout_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_aligned_text_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_aligned_vertical_justification_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_center_hyperlink_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_center_knockout_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_center_text_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_center_vertical_justification_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_leader_hyperlink_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_leader_knockout_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_leader_text_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_leader_vertical_justification_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_orthogonal_hyperlink_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_orthogonal_knockout_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_orthogonal_text_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_orthogonal_vertical_justification_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_radial_hyperlink_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_radial_knockout_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_radial_text_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

fn pcb_dim_radial_vertical_justification_avail(_: &Cx, _: &ItemRef) -> bool {
    false
}

