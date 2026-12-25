pub mod eda_item;
pub mod eda_shape;
pub mod eda_text;
pub mod lib_symbol;
pub mod sch_bitmap;
pub mod sch_bus_entry;
pub mod sch_field;
pub mod sch_group;
pub mod sch_item;
pub mod sch_junction;
pub mod sch_label;
pub mod sch_line;
pub mod sch_pin;
pub mod sch_rule_area;
pub mod sch_shape;
pub mod sch_sheet;
pub mod sch_symbol;
pub mod sch_table;
pub mod sch_tablecell;
pub mod sch_text;
pub mod sch_textbox;
pub mod board_connected_item;
pub mod board_item;
pub mod footprint;
pub mod pcb_tuning_pattern;
pub mod pad;
pub mod pcb_barcode;
pub mod pcb_dimension;
pub mod pcb_field;
pub mod pcb_generator;
pub mod pcb_group;
pub mod pcb_marker;
pub mod pcb_point;
pub mod pcb_reference_image;
pub mod pcb_shape;
pub mod pcb_table;
pub mod pcb_tablecell;
pub mod pcb_target;
pub mod pcb_text;
pub mod pcb_textbox;
pub mod pcb_track;
pub mod zone;

pub static ALL: &[&crate::properties::Class] = &[
    &eda_item::EDA_ITEM,
    &eda_shape::EDA_SHAPE,
    &eda_text::EDA_TEXT,
    &lib_symbol::LIB_SYMBOL,
    &lib_symbol::SYMBOL,
    &sch_bitmap::SCH_BITMAP,
    &sch_bus_entry::SCH_BUS_BUS_ENTRY,
    &sch_bus_entry::SCH_BUS_ENTRY_BASE,
    &sch_bus_entry::SCH_BUS_WIRE_ENTRY,
    &sch_field::SCH_FIELD,
    &sch_group::EDA_GROUP,
    &sch_group::SCH_GROUP,
    &sch_item::SCH_ITEM,
    &sch_junction::SCH_JUNCTION,
    &sch_label::SCH_DIRECTIVE_LABEL,
    &sch_label::SCH_GLOBALLABEL,
    &sch_label::SCH_HIERLABEL,
    &sch_label::SCH_LABEL,
    &sch_label::SCH_LABEL_BASE,
    &sch_line::SCH_LINE,
    &sch_pin::SCH_PIN,
    &sch_rule_area::SCH_RULE_AREA,
    &sch_shape::SCH_SHAPE,
    &sch_sheet::SCH_SHEET,
    &sch_symbol::SCH_SYMBOL,
    &sch_table::SCH_TABLE,
    &sch_tablecell::SCH_TABLECELL,
    &sch_text::SCH_TEXT,
    &sch_textbox::SCH_TEXTBOX,
    &board_connected_item::BOARD_CONNECTED_ITEM,
    &board_item::BOARD_ITEM,
    &footprint::FOOTPRINT,
    &pcb_tuning_pattern::PCB_TUNING_PATTERN,
    &pad::PAD,
    &pcb_barcode::PCB_BARCODE,
    &pcb_dimension::PCB_DIMENSION_BASE,
    &pcb_dimension::PCB_DIM_ALIGNED,
    &pcb_dimension::PCB_DIM_CENTER,
    &pcb_dimension::PCB_DIM_LEADER,
    &pcb_dimension::PCB_DIM_ORTHOGONAL,
    &pcb_dimension::PCB_DIM_RADIAL,
    &pcb_field::PCB_FIELD,
    &pcb_generator::PCB_GENERATOR,
    &pcb_group::PCB_GROUP,
    &pcb_marker::PCB_MARKER,
    &pcb_point::PCB_POINT,
    &pcb_reference_image::PCB_REFERENCE_IMAGE,
    &pcb_shape::PCB_SHAPE,
    &pcb_table::PCB_TABLE,
    &pcb_tablecell::PCB_TABLECELL,
    &pcb_target::PCB_TARGET,
    &pcb_text::PCB_TEXT,
    &pcb_textbox::PCB_TEXTBOX,
    &pcb_track::PCB_ARC,
    &pcb_track::PCB_TRACK,
    &pcb_track::PCB_VIA,
    &zone::ZONE,
];
