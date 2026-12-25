// Port of KiCad 10.0.8 pcbnew/pcb_draw_panel_gal.cpp (GAL_LAYER_ORDER, SetTopLayer, SetHighContrastLayer, setDefaultLayerDeps) and the layer helpers of include/layer_ids.h.

use std::collections::{HashMap, HashSet};

use kelvin_engine::pcb::layer::{Lset, PcbLayerId};
use kelvin_engine::settings::layer_ids::*;

pub fn zone_layer_for(l: i32) -> i32 {
    LAYER_ZONE_START + l
}

pub fn pad_copper_layer_for(l: i32) -> i32 {
    LAYER_PAD_COPPER_START + l
}

pub fn via_copper_layer_for(l: i32) -> i32 {
    LAYER_VIA_COPPER_START + l
}

pub fn clearance_layer_for(l: i32) -> i32 {
    LAYER_CLEARANCE_START + l
}

pub const TRACK_BORDER_START: i32 = LAYER_3D_END;
pub const TRACK_BORDER_END: i32 = TRACK_BORDER_START + PCB_LAYER_ID_COUNT;

pub fn track_border_layer_for(l: i32) -> i32 {
    TRACK_BORDER_START + l
}

pub fn bitmap_layer_for(l: i32) -> i32 {
    LAYER_BITMAP_START + l
}

pub fn point_layer_for(l: i32) -> i32 {
    LAYER_POINT_START + l
}

pub fn netname_layer(l: i32) -> i32 {
    if is_copper_layer(l) {
        NETNAMES_LAYER_ID_START + l
    } else {
        CMTS_USER
    }
}

pub fn is_copper_layer(l: i32) -> bool {
    (0..PCB_LAYER_ID_COUNT).contains(&l) && l & 1 == 0
}

pub fn is_pcb_layer(l: i32) -> bool {
    (0..PCB_LAYER_ID_COUNT).contains(&l)
}

pub fn is_netname_layer(l: i32) -> bool {
    (NETNAMES_LAYER_ID_START..NETNAMES_LAYER_ID_END).contains(&l)
}

pub fn is_zone_fill_layer(l: i32) -> bool {
    (LAYER_ZONE_START..LAYER_ZONE_END).contains(&l)
}

pub fn is_pad_copper_layer(l: i32) -> bool {
    (LAYER_PAD_COPPER_START..LAYER_PAD_COPPER_END).contains(&l)
}

pub fn is_via_copper_layer(l: i32) -> bool {
    (LAYER_VIA_COPPER_START..LAYER_VIA_COPPER_END).contains(&l)
}

pub fn is_clearance_layer(l: i32) -> bool {
    (LAYER_CLEARANCE_START..LAYER_CLEARANCE_END).contains(&l)
}

pub fn is_track_border_layer(l: i32) -> bool {
    (TRACK_BORDER_START..TRACK_BORDER_END).contains(&l)
}

pub fn is_points_layer(l: i32) -> bool {
    (LAYER_POINT_START..LAYER_POINT_END).contains(&l)
}

pub fn is_bitmap_layer(l: i32) -> bool {
    (LAYER_BITMAP_START..LAYER_BITMAP_END).contains(&l)
}

pub fn is_hole_layer(l: i32) -> bool {
    matches!(l, LAYER_VIA_HOLES | LAYER_VIA_HOLEWALLS | LAYER_PAD_PLATEDHOLES | LAYER_PAD_HOLEWALLS | LAYER_NON_PLATEDHOLES)
}

pub fn is_solder_mask_layer(l: i32) -> bool {
    l == F_MASK || l == B_MASK
}

pub const FRONT_TECH: [i32; 6] = [F_SILKS, F_MASK, F_PASTE, F_ADHES, F_CRTYD, F_FAB];
pub const BACK_TECH: [i32; 6] = [B_SILKS, B_MASK, B_PASTE, B_ADHES, B_CRTYD, B_FAB];

pub fn is_front_layer(l: i32) -> bool {
    l == F_CU || FRONT_TECH.contains(&l)
}

pub fn is_back_layer(l: i32) -> bool {
    l == B_CU || BACK_TECH.contains(&l)
}

pub fn is_physical_layer(l: i32) -> bool {
    is_copper_layer(l) || matches!(l, F_MASK | B_MASK | F_PASTE | B_PASTE | F_ADHES | B_ADHES | F_SILKS | B_SILKS)
}

fn user_layers() -> impl Iterator<Item = i32> {
    [DWGS_USER, CMTS_USER, ECO1_USER, ECO2_USER, EDGE_CUTS, MARGIN].into_iter().chain((0..45).map(|i| USER_1 + 2 * i))
}

fn inner_copper() -> impl Iterator<Item = i32> {
    (0..30).map(|i| IN1_CU + 2 * i)
}

pub fn gal_layer_order() -> Vec<i32> {
    let mut o: Vec<i32> = (0..10).rev().map(|i| LAYER_UI_START + i).collect();
    o.extend([LAYER_GP_OVERLAY, LAYER_SELECT_OVERLAY, LAYER_CONFLICTS_SHADOW]);
    o.extend([LAYER_DRC_ERROR, LAYER_DRC_WARNING, LAYER_DRC_EXCLUSION, LAYER_MARKER_SHADOWS, LAYER_DRC_SHAPES]);
    o.extend([LAYER_PAD_NETNAMES, LAYER_VIA_NETNAMES]);
    for l in user_layers() {
        o.extend([l, zone_layer_for(l), point_layer_for(l)]);
    }
    o.push(point_layer_for(F_CU));
    o.extend([LAYER_FP_TEXT, LAYER_FP_REFERENCES, LAYER_FP_VALUES, LAYER_RATSNEST, LAYER_ANCHOR, LAYER_POINTS, LAYER_LOCKED_ITEM_SHADOW]);
    o.extend([LAYER_VIA_HOLES, LAYER_VIA_HOLEWALLS, LAYER_PAD_PLATEDHOLES, LAYER_PAD_HOLEWALLS, LAYER_NON_PLATEDHOLES]);
    o.extend([LAYER_VIA_THROUGH, LAYER_VIA_BLIND, LAYER_VIA_BURIED, LAYER_VIA_MICROVIA, LAYER_PAD_FR_NETNAMES]);
    o.extend([netname_layer(F_CU), pad_copper_layer_for(F_CU), via_copper_layer_for(F_CU), clearance_layer_for(F_CU), track_border_layer_for(F_CU)]);
    o.extend([F_CU, zone_layer_for(F_CU)]);
    for l in [F_MASK, F_SILKS, F_PASTE, F_ADHES, F_CRTYD, F_FAB] {
        o.extend([l, zone_layer_for(l)]);
    }
    for l in inner_copper() {
        o.extend([netname_layer(l), pad_copper_layer_for(l), via_copper_layer_for(l), clearance_layer_for(l), point_layer_for(l), track_border_layer_for(l), l, zone_layer_for(l)]);
    }
    o.push(LAYER_PAD_BK_NETNAMES);
    o.extend([netname_layer(B_CU), pad_copper_layer_for(B_CU), via_copper_layer_for(B_CU), clearance_layer_for(B_CU), point_layer_for(B_CU), track_border_layer_for(B_CU)]);
    o.extend([B_CU, zone_layer_for(B_CU)]);
    for l in [B_MASK, B_SILKS, B_PASTE, B_ADHES, B_CRTYD, B_FAB] {
        o.extend([l, zone_layer_for(l)]);
    }
    for l in user_layers().chain([F_CU, F_MASK, F_SILKS, F_PASTE, F_ADHES, F_CRTYD, F_FAB]).chain(inner_copper()) {
        o.push(bitmap_layer_for(l));
    }
    for l in [B_CU, B_MASK, B_SILKS, B_PASTE, B_ADHES, B_CRTYD, B_FAB] {
        o.push(bitmap_layer_for(l));
    }
    o.extend([LAYER_BOARD_OUTLINE_AREA, LAYER_DRAWINGSHEET]);
    o
}

const TOP_LAYER_MODIFIER: i32 = -(1 << 20);

pub fn rendering_order(active: i32) -> HashMap<i32, i32> {
    let mut order: HashMap<i32, i32> = HashMap::new();
    for (i, &l) in gal_layer_order().iter().enumerate() {
        let i = i as i32;
        order.insert(l, if is_bitmap_layer(l) { i - TOP_LAYER_MODIFIER } else { i });
    }
    let mut top: Vec<i32> = vec![active];
    top.extend([LAYER_VIA_THROUGH, LAYER_VIA_BLIND, LAYER_VIA_BURIED, LAYER_VIA_MICROVIA, LAYER_VIA_HOLES, LAYER_VIA_HOLEWALLS]);
    top.extend([LAYER_PAD_PLATEDHOLES, LAYER_PAD_HOLEWALLS, LAYER_NON_PLATEDHOLES, LAYER_PAD_NETNAMES, LAYER_VIA_NETNAMES]);
    top.extend([LAYER_SELECT_OVERLAY, LAYER_GP_OVERLAY, LAYER_RATSNEST, LAYER_ANCHOR]);
    top.extend([LAYER_DRC_ERROR, LAYER_DRC_WARNING, LAYER_DRC_EXCLUSION, LAYER_MARKER_SHADOWS, LAYER_DRC_SHAPES, LAYER_CONFLICTS_SHADOW]);
    top.extend(LAYER_UI_START..LAYER_UI_END);
    let extra: Option<Vec<i32>> = if is_front_layer(active) {
        Some(vec![F_CU, F_ADHES, F_PASTE, F_SILKS, F_MASK, F_FAB, F_CRTYD, LAYER_PAD_FR_NETNAMES, netname_layer(F_CU)])
    } else if is_back_layer(active) {
        Some(vec![B_CU, B_ADHES, B_PASTE, B_SILKS, B_MASK, B_FAB, B_CRTYD, LAYER_PAD_BK_NETNAMES, netname_layer(B_CU)])
    } else {
        None
    };
    let mut overrides: Vec<(i32, i32)> = Vec::new();
    if let Some(extra) = extra {
        for l in extra {
            top.push(l);
            if is_pcb_layer(l) {
                top.extend([zone_layer_for(l), pad_copper_layer_for(l), via_copper_layer_for(l), clearance_layer_for(l), track_border_layer_for(l), point_layer_for(l)]);
            }
        }
        if !is_copper_layer(active) {
            overrides.push((active, 1));
            overrides.push((zone_layer_for(active), 2));
            overrides.push((point_layer_for(active), 3));
            overrides.push((LAYER_PAD_NETNAMES, 4));
            overrides.push((LAYER_VIA_NETNAMES, 5));
        }
    }
    if is_copper_layer(active) {
        top.extend([zone_layer_for(active), pad_copper_layer_for(active), via_copper_layer_for(active), clearance_layer_for(active), track_border_layer_for(active)]);
        top.push(netname_layer(active));
    }
    top.extend([point_layer_for(active), bitmap_layer_for(active)]);
    let top: HashSet<i32> = top.into_iter().collect();
    let markers = order[&LAYER_MARKER_SHADOWS];
    for (layer, offset) in overrides {
        order.insert(layer, markers + offset);
    }
    for l in top {
        if let Some(o) = order.get_mut(&l) {
            *o += TOP_LAYER_MODIFIER;
        }
    }
    order
}

pub fn high_contrast_layers(active: i32) -> HashSet<i32> {
    let mut set: HashSet<i32> = HashSet::from([active]);
    if is_copper_layer(active) {
        set.extend([LAYER_CONFLICTS_SHADOW, netname_layer(active), LAYER_PAD_FR_NETNAMES, LAYER_PAD_BK_NETNAMES, LAYER_PAD_NETNAMES]);
        set.extend([LAYER_VIA_NETNAMES, pad_copper_layer_for(active), via_copper_layer_for(active), zone_layer_for(active)]);
        set.extend([bitmap_layer_for(active), point_layer_for(active), LAYER_PAD_PLATEDHOLES, LAYER_PAD_HOLEWALLS, LAYER_NON_PLATEDHOLES]);
        set.extend([LAYER_VIA_THROUGH, LAYER_VIA_BLIND, LAYER_VIA_BURIED, LAYER_VIA_MICROVIA, LAYER_VIA_HOLES, LAYER_VIA_HOLEWALLS]);
        set.extend([LAYER_DRC_ERROR, LAYER_DRC_WARNING, LAYER_DRC_EXCLUSION, LAYER_MARKER_SHADOWS, LAYER_DRC_SHAPES]);
        set.extend([LAYER_SELECT_OVERLAY, LAYER_GP_OVERLAY, LAYER_RATSNEST, LAYER_CURSOR, LAYER_ANCHOR, LAYER_LOCKED_ITEM_SHADOW]);
        set.extend(LAYER_UI_START..LAYER_UI_END);
        if active == B_CU {
            set.insert(LAYER_FOOTPRINTS_BK);
        } else if active == F_CU {
            set.insert(LAYER_FOOTPRINTS_FR);
        }
    }
    set
}

pub fn required_layer(l: i32) -> Option<i32> {
    for base in [LAYER_ZONE_START, LAYER_PAD_COPPER_START, LAYER_VIA_COPPER_START, LAYER_CLEARANCE_START, LAYER_POINT_START, LAYER_BITMAP_START, TRACK_BORDER_START] {
        if (base..base + PCB_LAYER_ID_COUNT).contains(&l) {
            return Some(l - base);
        }
    }
    if (NETNAMES_LAYER_ID_START..NETNAMES_LAYER_ID_START + PCB_LAYER_ID_COUNT).contains(&l) {
        return Some(l - NETNAMES_LAYER_ID_START);
    }
    match l {
        LAYER_PAD_NETNAMES | LAYER_PAD_PLATEDHOLES | LAYER_PAD_HOLEWALLS | LAYER_NON_PLATEDHOLES => Some(LAYER_PADS),
        LAYER_VIA_HOLES | LAYER_VIA_HOLEWALLS | LAYER_VIA_MICROVIA | LAYER_VIA_BLIND | LAYER_VIA_BURIED | LAYER_VIA_THROUGH | LAYER_VIA_NETNAMES => {
            Some(LAYER_VIAS)
        }
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Visibility {
    pub layers: Lset,
    pub hidden_elements: HashSet<i32>,
}

impl Visibility {
    pub fn all() -> Visibility {
        Visibility { layers: Lset(u128::MAX), hidden_elements: HashSet::new() }
    }

    pub fn is_layer_visible(&self, l: i32) -> bool {
        if is_pcb_layer(l) {
            self.layers.contains(PcbLayerId(l))
        } else {
            !self.hidden_elements.contains(&l)
        }
    }

    pub fn is_view_layer_visible(&self, l: i32) -> bool {
        self.is_layer_visible(l) && required_layer(l).is_none_or(|r| self.is_view_layer_visible(r))
    }
}
