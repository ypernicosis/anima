// Port of KiCad 10.0.8 eeschema/tools/sch_drawing_tools.cpp (ImportGraphics in the symbol editor) and
// eeschema/import_gfx/dialog_import_gfx_sch.cpp (TransferDataFromWindow).

use crate::sch::lib_symbol::LibItem;
use crate::sch::screen::SchItem;

use super::super::args::{ArgDef, ArgKind, Args};
use super::super::commands::CommandDef;
use super::super::commit::Commit;
use super::super::sch_import_graphics::{AT, FILE, LINE_WIDTH, ORIGIN, SCALE, UNITS, imported_items};
use super::super::CommandError;
use super::{Edit, LIBRARY, SYMBOL};

pub(in crate::core) const LIB_IMPORT_GRAPHICS: CommandDef = CommandDef {
    name: "lib_graphics.import",
    effects: &[],
    title: "Import Graphics into symbol",
    description: "Imports the graphic shapes of an SVG or DXF file into a library symbol as polylines, circles, arcs, curves \
                  and texts of one unit, as KiCad's symbol editor Import Graphics does: an SVG file is read in millimetres \
                  at 96 dpi, a DXF file in the units of its header (or the `units` argument when it has none); the result \
                  is multiplied by the scale. A line becomes a polyline of two points. With `origin` the import offset is \
                  set; with `at` every item moves by that point.",
    args: &[
        LIBRARY,
        SYMBOL,
        ArgDef::new("unit", ArgKind::Integer, "The unit of the new items, from 1; 0 is common to all units.").default("1"),
        FILE,
        SCALE,
        UNITS,
        LINE_WIDTH,
        AT,
        ORIGIN,
    ],
    kicad_actions: &["eeschema.EditorControl.importGraphics", "eeschema.EditorControl.ddImportGraphics"],
    run: lib_import_graphics,
};

fn lib_import_graphics(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let mut edit = Edit::open_drawing(commit, args)?;
    let unit = match i32::try_from(args.int("unit")) {
        Ok(unit) if (0..=edit.symbol.unit_count).contains(&unit) => unit,
        _ => return Err(CommandError::argument("unit", format!("{} is outside 0 to {}", args.int("unit"), edit.symbol.unit_count))),
    };
    for item in imported_items(commit.design(), args, Some(unit))? {
        match item {
            SchItem::Shape(shape) => edit.symbol.items.push(LibItem::Shape(shape)),
            SchItem::Text(text) => edit.symbol.items.push(LibItem::Text(text)),
            _ => unreachable!("the symbol importer makes shapes and texts"),
        }
    }
    edit.store(commit);
    Ok(())
}
