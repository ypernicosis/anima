// Port of KiCad 10.0.8 pcbnew/pcb_io/common/plugin_common_layer_mapping.h.

use std::collections::BTreeMap;

use crate::pcb::layer::{Lset, PcbLayerId, B_ADHES, B_CRTYD, B_FAB, B_MASK, B_PASTE, B_SILKS, CMTS_USER, DWGS_USER, ECO1_USER, ECO2_USER, EDGE_CUTS, F_ADHES, F_CRTYD, F_FAB, F_MASK, F_PASTE, F_SILKS, MARGIN, PCB_LAYER_ID_COUNT};

#[derive(Debug, Clone, PartialEq)]
pub struct InputLayerDesc {
    pub name: String,
    pub permitted_layers: Lset,
    pub auto_map_layer: PcbLayerId,
    pub required: bool,
}

#[derive(Debug, Default)]
pub struct LayerMapping {
    pub chosen: Option<BTreeMap<String, PcbLayerId>>,
    pub described: Vec<InputLayerDesc>,
}

impl LayerMapping {
    pub fn handle(&mut self, input_layers: &[InputLayerDesc]) -> BTreeMap<String, PcbLayerId> {
        self.described = input_layers.to_vec();
        if let Some(chosen) = &self.chosen {
            return chosen.clone();
        }
        let mut retval = BTreeMap::new();
        for desc in input_layers {
            retval.entry(desc.name.clone()).or_insert(desc.auto_map_layer);
        }
        retval
    }
}

pub fn all_board_tech_mask() -> Lset {
    Lset::of(&[B_SILKS, B_MASK, B_ADHES, B_PASTE, B_CRTYD, B_FAB, F_SILKS, F_MASK, F_ADHES, F_PASTE, F_CRTYD, F_FAB])
}

pub fn user_mask() -> Lset {
    Lset::of(&[DWGS_USER, CMTS_USER, ECO1_USER, ECO2_USER, EDGE_CUTS, MARGIN])
}

pub fn all_layers_mask() -> Lset {
    Lset::of(&(0..PCB_LAYER_ID_COUNT).map(PcbLayerId).collect::<Vec<_>>())
}

pub fn valid_remapping_layers(enabled_layers: Lset) -> Lset {
    enabled_layers.or(all_board_tech_mask()).or(user_mask()).or(Lset::user_defined_layers())
}
