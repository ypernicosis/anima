use std::borrow::Cow;

use kelvin_engine::geom::V2;
use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::item::Drawing;
use kelvin_engine::pcb::pad::{Pad, PadAttrib};

use crate::model3d::synth::SMALLEST_DRILL_NM;

pub(super) fn has_placeholder_drill(pad: &Pad) -> bool {
    let size = pad.padstack.drill.size;
    pad.attribute == PadAttrib::Pth && (1..SMALLEST_DRILL_NM).contains(&size.x.max(size.y))
}

pub fn without_placeholder_drills(board: &Board) -> Cow<'_, Board> {
    if !board.footprints.iter().any(|footprint| footprint.pads.iter().any(has_placeholder_drill)) {
        return Cow::Borrowed(board);
    }
    let mut board = board.clone();
    for footprint in &mut board.footprints {
        if footprint.pads.iter().any(has_placeholder_drill) {
            for pad in footprint.pads.iter_mut().filter(|pad| has_placeholder_drill(pad)) {
                pad.padstack.drill.size = V2::default();
            }
        }
    }
    Cow::Owned(board)
}

fn is_beyond_vrml_in_a_footprint(item: &Drawing) -> bool {
    match item {
        Drawing::TextBox(_) => true,
        Drawing::Shape(shape) => shape.base.is_hatched_fill(),
        _ => false,
    }
}

fn is_beyond_vrml_on_the_board(item: &Drawing) -> bool {
    matches!(item, Drawing::TextBox(_) | Drawing::Table(_) | Drawing::Dimension(_))
}

pub fn for_vrml(board: &Board) -> Cow<'_, Board> {
    let mut board = without_placeholder_drills(board);
    if board.drawings.iter().any(is_beyond_vrml_on_the_board) {
        board.to_mut().drawings.retain(|item| !is_beyond_vrml_on_the_board(item));
    }
    if board.footprints.iter().any(|footprint| footprint.drawings.iter().any(is_beyond_vrml_in_a_footprint)) {
        for footprint in &mut board.to_mut().footprints {
            footprint.drawings.retain(|item| !is_beyond_vrml_in_a_footprint(item));
        }
    }
    board
}
