// Port of KiCad 10.0.8 pcbnew/load_select_footprint.cpp (FOOTPRINT_EDIT_FRAME::LoadFootprintFromBoard) and pcbnew/tools/board_editor_control.cpp (EditFpInFpEditor).

use crate::geom::shape::FlipDirection;
use crate::pcb::item::Drawing;
use crate::pcb::layer::F_CU;
use crate::pcb::trigo::ANGLE_0;

use super::super::args::{ArgDef, ArgKind, Args};
use super::super::commands::CommandDef;
use super::super::commit::Commit;
use super::super::design::{BoardOrigin, LibraryTarget};
use super::super::pcb_edit::reset_uuids;
use super::super::pcb_item::{self, move_item, BoardItem, BoardRef};
use super::super::pcb_transform::{flip_item, keep_upright, set_footprint_orientation, FlipContext};
use super::super::CommandError;

pub(in super::super) const LOAD_FROM_BOARD: CommandDef = CommandDef {
    name: "footprint.load_from_board",
    effects: &[],
    title: "Edit footprint in the footprint editor",
    description: "Opens a copy of a footprint of the board in the footprint editor, as Edit Footprint in Footprint Editor \
                  does: the document is named Nickname:Name after the footprint's library id. The copy has new ids (the \
                  board ids are kept for putting it back), no nets, no locks, the origin as its position, the front side and \
                  the angle 0, with upright texts. Saving the document does not write a library file. Undo closes it.",
    args: &[ArgDef::new("footprint", ArgKind::Id, "The footprint of the board.").required()],
    kicad_actions: &["pcbnew.EditorControl.EditFpInFpEditor", "pcbnew.ModuleEditor.loadFootprintFromBoard"],
    run: load_from_board,
};

fn load_from_board(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let board = commit.design().pcb();
    let id = args.id("footprint");
    let source = board
        .footprints
        .iter()
        .find(|footprint| footprint.uuid == id)
        .ok_or_else(|| CommandError::argument("footprint", format!("{id} is not a footprint of the board")))?;
    let name = format!("{}:{}", source.fpid.library, source.fpid.item);
    if commit.design().document(&name).is_ok() {
        return Err(CommandError::Refused(format!("{name} is open already")));
    }
    let context = FlipContext::new(board);
    let before = pcb_item::ids(BoardRef::Footprint(source));
    let mut item = BoardItem::Footprint(crate::pcb::footprint::Footprint::clone(source));
    reset_uuids(&mut item);
    let BoardItem::Footprint(footprint) = &mut item else { unreachable!("the item is a footprint") };
    let uuids = before.into_iter().zip(pcb_item::ids(BoardRef::Footprint(footprint))).collect();
    footprint.locked = false;
    for pad in &mut footprint.pads {
        pad.net = 0;
    }
    let origin = BoardOrigin { footprint: id, uuids };
    let delta = -footprint.pos;
    move_item(&mut item, delta);
    let BoardItem::Footprint(footprint) = &item else { unreachable!("the item is a footprint") };
    if footprint.layer != F_CU {
        let centre = footprint.pos;
        flip_item(&mut item, centre, FlipDirection::LeftRight, &context);
    }
    let BoardItem::Footprint(footprint) = &mut item else { unreachable!("the item is a footprint") };
    set_footprint_orientation(footprint, ANGLE_0, context.max_error);
    for field in &mut footprint.fields {
        keep_upright(&mut field.text);
    }
    for drawing in &mut footprint.drawings {
        if let Drawing::Text(text) = drawing {
            keep_upright(text);
        }
    }
    let BoardItem::Footprint(footprint) = item else { unreachable!("the item is a footprint") };
    let target = LibraryTarget { nickname: footprint.fpid.library.clone(), name: footprint.fpid.item.clone(), dir: std::path::PathBuf::new(), in_library: false };
    commit.open_library_footprint(target, footprint, None, Some(origin))?;
    Ok(())
}
