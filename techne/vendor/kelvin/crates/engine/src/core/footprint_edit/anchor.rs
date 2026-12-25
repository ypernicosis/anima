// Port of KiCad 10.0.8 pcbnew/tools/drawing_tool.cpp (DRAWING_TOOL::SetAnchor) and pcbnew/footprint.cpp
// (FOOTPRINT::MoveAnchorPosition), on a library footprint.

use crate::geom::V2;
use crate::pcb::trigo::rotate_point;

use super::super::args::{ArgDef, ArgKind, Args};
use super::super::commands::CommandDef;
use super::super::commit::Commit;
use super::super::pcb_item::{move_drawing, move_zone, offset};
use super::super::CommandError;
use super::{footprint_document, modify_footprint};

pub(in super::super) const SET_ANCHOR: CommandDef = CommandDef {
    name: "footprint.set_anchor",
    effects: &[],
    title: "Move footprint anchor",
    description: "Makes a point the anchor of a library footprint, as KiCad's Place the Footprint Anchor does: every field, \
                  pad, graphic item and zone of the footprint moves by the vector from the point to the footprint position \
                  (turned back by the footprint orientation), and so do the offsets of the 3D models. The footprint \
                  position stays. Points are not moved.",
    args: &[
        ArgDef::new("document", ArgKind::Text, "The footprint document, as Nickname:Name.").required(),
        ArgDef::new("at", ArgKind::Point, "The new anchor, [x, y] in nanometres in the editor's frame.").required(),
    ],
    kicad_actions: &["pcbnew.InteractiveDrawing.setAnchor"],
    run: set_anchor,
};

fn set_anchor(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let doc = footprint_document(commit.design(), args.text("document"))?;
    let [x, y] = args.point("at");
    let coordinate = |value: i64| i32::try_from(value).map_err(|_| CommandError::argument("at", format!("{value} is outside the board's coordinate range")));
    let cursor = V2::new(coordinate(x)?, coordinate(y)?);
    modify_footprint(commit, doc, |footprint| {
        let vector = rotate_point(footprint.pos - cursor, -footprint.orient);
        for field in &mut footprint.fields {
            offset(&mut field.text.base, vector);
        }
        for pad in &mut footprint.pads {
            pad.pos += vector;
        }
        for drawing in &mut footprint.drawings {
            move_drawing(drawing, vector);
        }
        for zone in &mut footprint.zones {
            move_zone(zone, vector);
        }
        for model in &mut footprint.models {
            model.offset[0] += f64::from(vector.x) / 1_000_000.0;
            model.offset[1] -= f64::from(vector.y) / 1_000_000.0;
        }
        Ok(())
    })
}
