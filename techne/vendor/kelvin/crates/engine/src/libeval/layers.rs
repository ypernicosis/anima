// Port of KiCad 10.0.8 include/layer_ids.h (PCB_LAYER_ID) and common/lset.cpp (LSET::Name and the layer masks used by DRC rules).

use super::units::wild_compare_string;

pub const F_CU: i32 = 0;
pub const B_CU: i32 = 2;
pub const RESCUE: i32 = 37;
pub const PCB_LAYER_ID_COUNT: i32 = 128;
pub const MAX_CU_LAYERS: i32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayerSet(pub u128);

impl LayerSet {
    pub fn all_layers_mask() -> LayerSet {
        LayerSet(u128::MAX)
    }

    pub fn all_cu_mask() -> LayerSet {
        LayerSet((0..MAX_CU_LAYERS).fold(0u128, |mask, i| mask | 1u128 << (2 * i) as u32))
    }

    pub fn external_cu_mask() -> LayerSet {
        LayerSet(1u128 << F_CU | 1u128 << B_CU)
    }

    pub fn internal_cu_mask() -> LayerSet {
        LayerSet((2..MAX_CU_LAYERS).fold(0u128, |mask, i| mask | 1u128 << (2 * i) as u32))
    }

    pub fn set(&mut self, layer: i32) {
        self.0 |= 1u128 << layer as u32;
    }

    pub fn any(&self) -> bool {
        self.0 != 0
    }

    pub fn contains(&self, layer: i32) -> bool {
        (0..PCB_LAYER_ID_COUNT).contains(&layer) && self.0 >> layer as u32 & 1 == 1
    }
}

pub fn layer_name(layer: i32) -> String {
    match layer {
        0 => "F.Cu".into(),
        2 => "B.Cu".into(),
        11 => "B.Adhes".into(),
        9 => "F.Adhes".into(),
        15 => "B.Paste".into(),
        13 => "F.Paste".into(),
        7 => "B.SilkS".into(),
        5 => "F.SilkS".into(),
        3 => "B.Mask".into(),
        1 => "F.Mask".into(),
        17 => "Dwgs.User".into(),
        19 => "Cmts.User".into(),
        21 => "Eco1.User".into(),
        23 => "Eco2.User".into(),
        25 => "Edge.Cuts".into(),
        27 => "Margin".into(),
        31 => "F.CrtYd".into(),
        29 => "B.CrtYd".into(),
        35 => "F.Fab".into(),
        33 => "B.Fab".into(),
        37 => "Rescue".into(),
        n if n < 0 => "UNDEFINED".into(),
        n if n & 1 == 1 => format!("User.{}", (n - RESCUE) / 2),
        n => format!("In{}.Cu", (n - B_CU) / 2),
    }
}

pub fn layers_matching(pattern: &str) -> LayerSet {
    let mut set = LayerSet::default();
    for layer in 0..PCB_LAYER_ID_COUNT {
        if wild_compare_string(pattern, &layer_name(layer), true) {
            set.set(layer);
        }
    }
    set
}
