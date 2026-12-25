use super::CommandError;
use super::design::Design;

const COMMANDS: &[&str] = &[
    "symbol.set_fields",
    "symbol.rename_field",
    "symbol.remove_field",
    "symbol.add_field",
    "sheet.set_page_number",
    "schematic.set_page_settings",
    "schematic.replace_all",
    "schematic.edit_text_and_graphics",
    "schematic.annotate",
    "pin.swap_pins",
    "design_block.save_sheet",
    "annotation.increment",
    "annotation.clear",
    "project.remap_symbols",
    "project.rescue_symbols",
    "symbol.update",
    "symbol.set_library_links",
];

const QUERIES: &[&str] = &["symbol.fields", "schematic.netclass_assignment", "schematic.net_navigator", "schematic.find", "schematic.connection_at", "project.rescue_candidates", "symbol.library_links", "schematic.update_symbol_fields"];

pub(super) fn command(design: &Design, name: &str) -> Result<(), CommandError> {
    if COMMANDS.contains(&name) { design.loaded_schematic().map(drop) } else { Ok(()) }
}

pub(super) fn query(design: &Design, name: &str) -> Result<(), CommandError> {
    if QUERIES.contains(&name) { design.loaded_schematic().map(drop) } else { Ok(()) }
}
