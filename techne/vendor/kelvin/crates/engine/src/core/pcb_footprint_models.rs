// Port of KiCad 10.0.8 pcbnew/dialogs/dialog_footprint_properties.cpp (TransferDataFromWindow: the models of the panel replace the models of the footprint) and pcbnew/dialogs/panel_fp_properties_3d_model.cpp (cleanupFilename).

use std::collections::BTreeSet;

use serde_json::Value as Json;

use crate::pcb::footprint::Model3d;

use super::args::{ArgDef, ArgKind, Args};
use super::commands::CommandDef;
use super::commit::Commit;
use super::design::{DocId, Item};
use super::pcb_item::BoardItem;
use super::CommandError;

pub(super) const SET_FOOTPRINT_MODELS: CommandDef = CommandDef {
    name: "board.set_footprint_models",
    effects: &[],
    title: "Set footprint 3D models",
    description: "Replaces the 3D models of a footprint of the board with the given list, as the 3D Models page of KiCad's Footprint \
                  Properties dialog does. Each model has a filename, and optionally show (default true), scale (default 1, 1, 1), \
                  rotation in degrees and offset in millimetres (default 0, 0, 0) and opacity (default 1). The filename loses its \
                  line breaks and tabs, and its backslashes become slashes.",
    args: &[
        ArgDef::new("selection", ArgKind::Ids, "The footprint id; ids that are no footprint of the board are passed over, and more than one footprint is refused.").required(),
        ArgDef::new("models", ArgKind::Json, "The new list of models, replacing all (an empty list removes them): [{\"filename\":\"${KICAD10_3DMODEL_DIR}/R_0603.step\",\"offset\":[0,0,0],\"rotation\":[0,0,0],\"scale\":[1,1,1],\"opacity\":1,\"show\":true}]. Only filename is required; offset is in millimetres, rotation in degrees, opacity 0 to 1; offset and rotation default to 0,0,0, scale to 1,1,1, opacity to 1, show to true.").required(),
    ],
    kicad_actions: &[],
    run: set_footprint_models,
};

fn bad(name: &str, message: impl Into<String>) -> CommandError {
    CommandError::argument(name, message.into())
}

fn triple(model: &Json, key: &str, default: f64) -> Result<[f64; 3], CommandError> {
    let Some(value) = model.get(key) else { return Ok([default; 3]) };
    let numbers: Option<Vec<f64>> = value.as_array().filter(|list| list.len() == 3).map(|list| list.iter().filter_map(Json::as_f64).collect());
    match numbers {
        Some(list) if list.len() == 3 => Ok([list[0], list[1], list[2]]),
        _ => Err(bad("models", format!("`{key}` is a list of three numbers"))),
    }
}

fn clean_filename(name: &str) -> String {
    name.replace(['\n', '\r', '\t'], "").replace('\\', "/")
}

fn parse_model(model: &Json) -> Result<Model3d, CommandError> {
    let filename = model.get("filename").and_then(Json::as_str).ok_or_else(|| bad("models", "each model has a `filename`"))?;
    let opacity = model.get("opacity").map_or(Ok(1.0), |value| value.as_f64().filter(|opacity| (0.0..=1.0).contains(opacity)).ok_or_else(|| bad("models", "`opacity` is a number from 0 to 1")))?;
    Ok(Model3d {
        filename: clean_filename(filename),
        offset: triple(model, "offset", 0.0)?,
        scale: triple(model, "scale", 1.0)?,
        rotation: triple(model, "rotation", 0.0)?,
        opacity,
        show: model.get("show").map_or(Some(true), Json::as_bool).ok_or_else(|| bad("models", "`show` is true or false"))?,
    })
}

pub(super) fn parse_models(json: &Json) -> Result<Vec<Model3d>, CommandError> {
    json.as_array().ok_or_else(|| bad("models", "a list of models"))?.iter().map(parse_model).collect()
}

fn set_footprint_models(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let footprints = &commit.design().pcb().footprints;
    let chosen: BTreeSet<_> = args.ids("selection").iter().copied().filter(|id| footprints.iter().any(|footprint| footprint.uuid == *id)).collect();
    let mut chosen = chosen.into_iter();
    let id = chosen.next().ok_or_else(|| bad("selection", "no footprint is selected"))?;
    if chosen.next().is_some() {
        return Err(bad("selection", "more than one footprint is selected; the models are set on one footprint"));
    }
    let models = parse_models(args.json("models"))?;
    commit.modify_changed(DocId::Board, id, |slot| {
        let Item::Board(BoardItem::Footprint(footprint)) = slot else { return };
        footprint.models = models;
    })
}
