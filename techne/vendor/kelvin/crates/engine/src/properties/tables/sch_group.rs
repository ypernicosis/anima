// Port of KiCad 10.0.8 eeschema/sch_group.cpp (the property registrations).

use crate::properties::prelude::*;

pub static EDA_GROUP: Class = Class {
    name: "EDA_GROUP",
    bases: &[],
    props: &[
        Property { name: "Name", group: "Group Properties", kind: K::Str, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

pub static SCH_GROUP: Class = Class {
    name: "SCH_GROUP",
    bases: &["SCH_ITEM", "EDA_GROUP"],
    props: &[
    ],
    replaced: &[],
    masked: &[("SCH_ITEM", "Position X"), ("SCH_ITEM", "Position Y")],
    avail_overrides: &[],
    write_overrides: &[],
};

