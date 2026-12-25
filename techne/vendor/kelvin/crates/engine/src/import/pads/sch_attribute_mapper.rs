// Port of KiCad 10.0.8 common/io/pads/pads_attribute_mapper.cpp.

const STANDARD_MAPPINGS: &[(&str, &str)] = &[
    ("ref.des.", "Reference"),
    ("ref des", "Reference"),
    ("ref-des", "Reference"),
    ("refdes", "Reference"),
    ("reference", "Reference"),
    ("part type", "Value"),
    ("part-type", "Value"),
    ("parttype", "Value"),
    ("value", "Value"),
    ("part_type", "Value"),
    ("pcb decal", "Footprint"),
    ("pcb_decal", "Footprint"),
    ("decal", "Footprint"),
    ("footprint", "Footprint"),
    ("pattern", "Footprint"),
    ("datasheet", "Datasheet"),
    ("data sheet", "Datasheet"),
    ("spec", "Datasheet"),
    ("specification", "Datasheet"),
    ("part number", "MPN"),
    ("part_number", "MPN"),
    ("partnumber", "MPN"),
    ("pn", "MPN"),
    ("mpn", "MPN"),
    ("mfr part number", "MPN"),
    ("mfr_part_number", "MPN"),
    ("manufacturer", "Manufacturer"),
    ("mfr", "Manufacturer"),
    ("mfg", "Manufacturer"),
    ("vendor", "Manufacturer"),
];

pub fn get_kicad_field_name(pads_attr: &str) -> String {
    let normalized = pads_attr.to_ascii_lowercase();
    match STANDARD_MAPPINGS.iter().find(|(name, _)| *name == normalized) {
        Some((_, field)) => (*field).to_string(),
        None => pads_attr.to_string(),
    }
}

pub fn is_reference_field(pads_attr: &str) -> bool {
    get_kicad_field_name(pads_attr) == "Reference"
}

pub fn is_value_field(pads_attr: &str) -> bool {
    get_kicad_field_name(pads_attr) == "Value"
}

pub fn is_footprint_field(pads_attr: &str) -> bool {
    get_kicad_field_name(pads_attr) == "Footprint"
}

pub fn is_standard_field(pads_attr: &str) -> bool {
    is_reference_field(pads_attr) || is_value_field(pads_attr) || is_footprint_field(pads_attr)
}
