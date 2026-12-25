// Port of KiCad 10.0.8 eeschema/sch_item.cpp (the property registrations).

use crate::properties::prelude::*;

pub static SCH_ITEM: Class = Class {
    name: "SCH_ITEM",
    bases: &["EDA_ITEM"],
    props: &[
        Property { name: "Locked", kind: K::Bool, ..D },
        Property { name: "Unit", kind: K::Str, avail: Some(multi_unit), hidden: HIDE_DESIGN_EDITORS, ..D },
        Property { name: "Body Style", kind: K::Str, avail: Some(multi_body_style), hidden: HIDE_DESIGN_EDITORS, ..D },
        Property { name: "Private", kind: K::Bool, hidden: HIDE_DESIGN_EDITORS, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

fn multi_body_style(cx: &Cx, _: &ItemRef) -> bool {
    cx.parent_multi_body_style
}

fn multi_unit(cx: &Cx, _: &ItemRef) -> bool {
    cx.parent_multi_unit
}

