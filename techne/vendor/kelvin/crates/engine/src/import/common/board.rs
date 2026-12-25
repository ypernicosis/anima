// Port of KiCad 10.0.8 pcbnew/board.cpp (BOARD::SetLayerName) and pcbnew/board_design_settings.cpp
// (BOARD_DESIGN_SETTINGS::GetLineThickness with the default values), which the importers call on a new board.

use crate::pcb::board::Board;
use crate::pcb::layer::{PcbLayerId, B_CRTYD, B_SILKS, EDGE_CUTS, F_CRTYD, F_SILKS};
use crate::pcb::units::mm_to_iu;

pub fn set_layer_name(board: &mut Board, layer: PcbLayerId, name: &str) {
    if name.is_empty() {
        board.layers[layer.0 as usize].user_name.clear();
    } else if !name.contains('"') && board.is_layer_enabled(layer) {
        board.layers[layer.0 as usize].user_name = name.to_string();
    }
}

pub fn line_thickness(layer: PcbLayerId) -> i32 {
    if layer == F_SILKS || layer == B_SILKS {
        mm_to_iu(0.1)
    } else if layer.is_copper() {
        mm_to_iu(0.2)
    } else if layer == EDGE_CUTS || layer == F_CRTYD || layer == B_CRTYD {
        mm_to_iu(0.05)
    } else {
        mm_to_iu(0.1)
    }
}
