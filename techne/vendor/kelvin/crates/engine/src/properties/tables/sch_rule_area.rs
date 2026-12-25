// Port of KiCad 10.0.8 eeschema/sch_rule_area.cpp (the property registrations).

use crate::properties::prelude::*;

pub static SCH_RULE_AREA: Class = Class {
    name: "SCH_RULE_AREA",
    bases: &["SCH_SHAPE", "SCH_ITEM", "EDA_SHAPE"],
    props: &[
        Property { name: "Exclude From Board", group: "Attributes", kind: K::Bool, ..D },
        Property { name: "Exclude From Simulation", group: "Attributes", kind: K::Bool, ..D },
        Property { name: "Exclude From Bill of Materials", group: "Attributes", kind: K::Bool, ..D },
        Property { name: "Do not Populate", group: "Attributes", kind: K::Bool, ..D },
    ],
    replaced: &[],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

