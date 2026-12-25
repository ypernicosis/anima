// Port of KiCad 10.0.8 common/io/cadstar/, pcbnew/pcb_io/cadstar/ and eeschema/sch_io/cadstar/.

pub mod archive;
pub mod archive_items;
pub mod archive_parser;
pub mod archive_parts;
pub mod archive_text_fields;
pub mod parts_lib_model;
pub mod parts_lib_parser;
mod parts_lib_rules;
#[cfg(test)]
mod parts_lib_tests;
pub mod pcb_dimension;
pub mod pcb_io;
pub mod pcb_layout;
pub mod pcb_library;
pub mod pcb_loader;
pub mod pcb_loader_draw;
pub mod pcb_loader_footprints;
pub mod pcb_loader_layout;
pub mod pcb_loader_nets;
pub mod pcb_parser;
#[cfg(test)]
mod pcb_tests;
pub mod sch_io;
pub mod sch_load;
mod sch_load_graphics;
mod sch_load_nets;
mod sch_load_sheets;
mod sch_load_symbols;
pub mod sch_loader;
pub mod sch_loader_symdef;
pub mod sch_parser;
pub mod sch_schematic;
#[cfg(test)]
mod sch_tests;
