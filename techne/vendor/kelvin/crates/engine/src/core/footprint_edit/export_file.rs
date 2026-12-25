// Port of KiCad 10.0.8 pcbnew/footprint_libraries_utils.cpp (FOOTPRINT_EDIT_FRAME::ExportFootprint: the text that the
// dialog writes to the chosen file).

use crate::core::ReadScope;
use serde_json::{Value, json};

use crate::pcb::write_footprint;

use super::super::args::{ArgDef, ArgKind, Args};
use super::super::queries::QueryDef;
use super::super::{CommandError, Engine};
use super::footprint_document;

pub(in super::super) const EXPORT_FILE: QueryDef = QueryDef {
    name: "footprint.export_file",
    effects: &[],
    scope: ReadScope::Board,
    title: "Export current footprint",
    description: "Returns the file that Export Current Footprint writes for a footprint document: the proposed `file_name` \
                  (the footprint name and the extension kicad_mod) and the `text` of the footprint in the format of a \
                  library file. Nothing is written.",
    args: &[ArgDef::new("document", ArgKind::Text, "The footprint document, as Nickname:Name.").required()],
    run: export_file,
};

fn export_file(engine: &Engine, args: &Args) -> Result<Value, CommandError> {
    let design = engine.design();
    let doc = footprint_document(design, args.text("document"))?;
    let footprint = design.footprint(doc);
    Ok(json!({ "file_name": format!("{}.kicad_mod", footprint.fpid.item), "text": write_footprint(footprint) }))
}
