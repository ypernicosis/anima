// Port of KiCad 10.0.8 pcbnew/tools/drawing_tool.cpp (POINT_PLACER::CreateItem and SnapItem, PlacePoint) and
// pcbnew/pcb_point.cpp (PCB_POINT, the default size).

use crate::geom::V2;
use crate::kiid::Kiid;
use crate::pcb::point::Point;
use crate::pcb::units::mm_to_iu;

use super::args::{ArgDef, ArgKind, Args};
use super::commands::CommandDef;
use super::commit::Commit;
use super::design::{DocId, Item};
use super::footprint_edit::{footprint_document, modify_footprint};
use super::pcb_draw::{DOCUMENT, checked_point, drawing_layer};
use super::pcb_item::BoardItem;
use super::CommandError;

pub(super) const ADD_POINT: CommandDef = CommandDef {
    name: "board.add_point",
    effects: &[],
    title: "Place a point",
    description: "Places a reference point on a layer of the board, as KiCad's Place Point tool does: the default \
                  point size of 1 mm and no lock.",
    args: &[
        ArgDef::new("layer", ArgKind::Text, "The layer of the point: a layer name of the board, such as F.Cu.").required(),
        ArgDef::new("at", ArgKind::Point, "The position, [x, y] in nanometres.").required(),
        DOCUMENT,
    ],
    kicad_actions: &["pcbnew.InteractiveDrawing.placePoint"],
    run: add_point,
};

fn add_point(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let layer = drawing_layer(commit, args)?;
    let pos: V2 = checked_point("at", args.point("at"))?;
    let point = Point { pos, size: mm_to_iu(1.0), layer, locked: false, uuid: Kiid::random() };
    let Some(name) = args.opt_text("document") else { return commit.add(DocId::Board, Item::Board(BoardItem::Point(point))) };
    let doc = footprint_document(commit.design(), name)?;
    modify_footprint(commit, doc, |footprint| {
        footprint.points.push(point);
        Ok(())
    })
}
