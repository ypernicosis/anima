// Port of KiCad 10.0.8 pcbnew/board_stackup_manager/board_stackup.cpp (BuildDefaultStackupList, GetLayerDistance).

use super::board::Board;
use super::layer::*;
use super::setup::{Stackup, StackupItem, StackupItemType};
use super::units::mm_to_iu;

pub fn copper_default_thickness() -> i32 {
    mm_to_iu(0.035)
}

pub fn mask_default_thickness() -> i32 {
    mm_to_iu(0.01)
}

pub fn board_stackup(board: &Board) -> Stackup {
    if board.design.has_stackup {
        return board.design.stackup.clone();
    }
    build_default_stackup_list(board)
}

pub fn build_default_stackup_list(board: &Board) -> Stackup {
    let source = &board.design.stackup;
    Stackup {
        items: default_items(board.enabled_layers, board.copper_layer_count, board.design.board_thickness),
        finish_type: source.finish_type.clone(),
        has_dielectric_constrains: source.has_dielectric_constrains,
        edge_connector_constraints: source.edge_connector_constraints,
        edge_plating: source.edge_plating,
    }
}

pub fn stackup_allowed_brd_layers() -> Lset {
    Lset::of(&[F_SILKS, F_PASTE, F_MASK, B_MASK, B_PASTE, B_SILKS]).or(Lset::all_cu())
}

pub fn panel_stackup_items(active_copper: i32) -> Vec<StackupItem> {
    default_items(stackup_allowed_brd_layers(), active_copper, mm_to_iu(1.6))
}

fn default_items(enabled: Lset, copper_count: i32, board_thickness: i32) -> Vec<StackupItem> {
    let mut diel_thickness = board_thickness - copper_default_thickness() * copper_count;
    let sm_count = enabled.and(Lset::of(&[F_MASK, B_MASK])).count() as i32;
    diel_thickness -= mask_default_thickness() * sm_count;
    diel_thickness /= (copper_count - 1).max(1);
    let mut items = Vec::new();
    let add = |item_type, layer, name: &str| {
        let mut item = StackupItem::new(item_type);
        item.layer = layer;
        item.type_name = name.to_string();
        item
    };
    if enabled.contains(F_SILKS) {
        items.push(add(StackupItemType::Silkscreen, F_SILKS, "Top Silk Screen"));
    }
    if enabled.contains(F_PASTE) {
        items.push(add(StackupItemType::SolderPaste, F_PASTE, "Top Solder Paste"));
    }
    if enabled.contains(F_MASK) {
        items.push(add(StackupItemType::SolderMask, F_MASK, "Top Solder Mask"));
    }
    let mut dielectric_idx = 0;
    for layer in enabled.cu_stack() {
        items.push(add(StackupItemType::Copper, layer, "copper"));
        if layer == B_CU {
            break;
        }
        let mut item = StackupItem::new(StackupItemType::Dielectric);
        item.sublayers[0].thickness = diel_thickness;
        item.dielectric_layer_id = dielectric_idx + 1;
        item.type_name = if dielectric_idx & 1 == 0 { "core" } else { "prepreg" }.to_string();
        item.sublayers[0].material = "FR4".to_string();
        items.push(item);
        dielectric_idx += 1;
    }
    if enabled.contains(B_MASK) {
        items.push(add(StackupItemType::SolderMask, B_MASK, "Bottom Solder Mask"));
    }
    if enabled.contains(B_PASTE) {
        items.push(add(StackupItemType::SolderPaste, B_PASTE, "Bottom Solder Paste"));
    }
    if enabled.contains(B_SILKS) {
        items.push(add(StackupItemType::Silkscreen, B_SILKS, "Bottom Silk Screen"));
    }
    items
}

pub fn synchronize_with_board(board: &Board) -> Stackup {
    let initial = board_stackup(board);
    let mut stackup = build_default_stackup_list(board);
    for item in &mut stackup.items {
        let (layer, dielectric) = (item.layer, item.dielectric_layer_id);
        let same = |other: &&StackupItem| {
            if layer != UNDEFINED_LAYER {
                other.layer == layer
            } else {
                other.layer == UNDEFINED_LAYER && other.dielectric_layer_id == dielectric
            }
        };
        if let Some(found) = initial.items.iter().find(same) {
            *item = found.clone();
        }
    }
    stackup
}

pub fn build_board_thickness_from_stackup(stackup: &Stackup) -> i32 {
    let editable = |t: StackupItemType| matches!(t, StackupItemType::Copper | StackupItemType::Dielectric | StackupItemType::SolderMask);
    stackup.items.iter().filter(|item| editable(item.item_type)).flat_map(|item| &item.sublayers).map(|s| s.thickness).sum()
}

pub fn layer_distance(stackup: &Stackup, first: PcbLayerId, second: PcbLayerId) -> i32 {
    let (mut first, mut second) = (first, second);
    if first == second {
        return 0;
    }
    if second != B_CU && (second < first || first == B_CU) {
        std::mem::swap(&mut first, &mut second);
    }
    let (mut total, mut start, mut half) = (0, false, false);
    for item in &stackup.items {
        let layer = item.layer;
        if layer != UNDEFINED_LAYER && !layer.is_copper() {
            continue;
        }
        if !start && layer != UNDEFINED_LAYER && layer == first {
            start = true;
            if first != F_CU && first != B_CU {
                half = true;
            }
        } else if !start {
            continue;
        }
        if start && layer != UNDEFINED_LAYER && layer == second && second != F_CU && second != B_CU {
            half = true;
        }
        for sublayer in &item.sublayers {
            total += if half { sublayer.thickness / 2 } else { sublayer.thickness };
        }
        half = false;
        if layer != UNDEFINED_LAYER && layer == second {
            break;
        }
    }
    total
}
