// Port of KiCad 10.0.8 common/eda_item.cpp (the property registrations).

use crate::properties::prelude::*;

pub static EDA_ITEM: Class = Class {
    name: "EDA_ITEM",
    bases: &[],
    props: &[
        Property { name: "Type", kind: K::Enum(Choices::Fixed(crate::properties::enums::KICAD_T)), hidden: HIDE_PROPERTIES_MANAGER, read_only: true, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

