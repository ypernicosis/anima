// Port of KiCad 10.0.8 pcbnew/drc/rule_editor/panel_drc_rule_editor.cpp: the layer selector of a rule (populateLayerSelector, getSelectedLayerSource, buildLayerClause, getSelectedLayers, setSelectedLayers), without the widget.

use super::enums::{ConstraintName, LayerCategory};
use super::utils::{get_layer_category_for_constraint, translate_top_bottom_layer};
use crate::pcb::board::Board;
use crate::pcb::layer::{
    B_ADHES, B_CRTYD, B_CU, B_FAB, B_MASK, B_PASTE, B_SILKS, F_ADHES, F_CRTYD, F_CU, F_FAB, F_MASK, F_PASTE, F_SILKS, IN1_CU, PcbLayerId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerChoice {
    Outer,
    Inner,
    Top,
    Bottom,
    Layer(PcbLayerId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerSelector {
    pub constraint_type: ConstraintName,
    pub category: LayerCategory,
    pub choices: Vec<LayerChoice>,
}

fn is_front_layer(layer: PcbLayerId) -> bool {
    matches!(layer, F_CU | F_ADHES | F_PASTE | F_SILKS | F_MASK | F_CRTYD | F_FAB)
}

fn is_back_layer(layer: PcbLayerId) -> bool {
    matches!(layer, B_CU | B_ADHES | B_PASTE | B_SILKS | B_MASK | B_CRTYD | B_FAB)
}

impl LayerSelector {
    pub fn new(board: &Board, constraint_type: ConstraintName) -> LayerSelector {
        let category = get_layer_category_for_constraint(constraint_type);
        let layers = |list: Vec<PcbLayerId>| list.into_iter().map(LayerChoice::Layer);
        let choices = match category {
            LayerCategory::CopperOnly => [LayerChoice::Outer, LayerChoice::Inner].into_iter().chain(layers(board.enabled_layers.cu_stack())).collect(),
            LayerCategory::SilkscreenOnly => layers(vec![F_SILKS, B_SILKS]).collect(),
            LayerCategory::SoldermaskOnly => layers(vec![F_MASK, B_MASK]).collect(),
            LayerCategory::SolderpasteOnly => layers(vec![F_PASTE, B_PASTE]).collect(),
            LayerCategory::TopBottomAny => vec![LayerChoice::Top, LayerChoice::Bottom],
            LayerCategory::GeneralAnyLayer => [LayerChoice::Outer, LayerChoice::Inner].into_iter().chain(layers(board.enabled_layers.ui_order())).collect(),
            LayerCategory::NoLayerSelector => Vec::new(),
        };
        LayerSelector { constraint_type, category, choices }
    }

    pub fn shown(&self) -> bool {
        self.category != LayerCategory::NoLayerSelector
    }

    pub fn labels(&self, board: &Board) -> Vec<String> {
        let label = |choice: &LayerChoice| match choice {
            LayerChoice::Outer => "outer".to_string(),
            LayerChoice::Inner => "inner".to_string(),
            LayerChoice::Top => "Top".to_string(),
            LayerChoice::Bottom => "Bottom".to_string(),
            LayerChoice::Layer(layer) => board.layer_name(*layer),
        };
        std::iter::once("Any".to_string()).chain(self.choices.iter().map(label)).collect()
    }

    fn choice(&self, selection: usize) -> Option<LayerChoice> {
        selection.checked_sub(1).and_then(|index| self.choices.get(index).copied())
    }

    fn position(&self, wanted: LayerChoice) -> Option<usize> {
        self.choices.iter().position(|&choice| choice == wanted).map(|index| index + 1)
    }

    pub fn selection_of(&self, layers: &[PcbLayerId], layer_source: &str) -> usize {
        let keyword = match layer_source {
            "outer" => self.position(LayerChoice::Outer),
            "inner" => self.position(LayerChoice::Inner),
            _ => None,
        };
        if let Some(selection) = keyword {
            return selection;
        }
        if let Some(&target) = layers.first()
            && (is_front_layer(target) || is_back_layer(target))
            && let Some(selection) = self.position(if is_front_layer(target) { LayerChoice::Top } else { LayerChoice::Bottom })
        {
            return selection;
        }
        layers.first().and_then(|&target| self.position(LayerChoice::Layer(target))).unwrap_or(0)
    }

    pub fn layer_source(&self, selection: usize, board: &Board) -> String {
        let top_bottom = |front: bool| match self.constraint_type {
            ConstraintName::CourtyardClearance => if front { "F.CrtYd" } else { "B.CrtYd" }.to_string(),
            ConstraintName::SilkToSoldermaskClearance => if front { "F.SilkS" } else { "B.SilkS" }.to_string(),
            ConstraintName::ViasUnderSmd | ConstraintName::AllowedOrientation => if front { "F.Cu" } else { "B.Cu" }.to_string(),
            _ => board.layer_name(if front { F_CU } else { B_CU }),
        };
        match self.choice(selection) {
            None => String::new(),
            Some(LayerChoice::Outer) => "outer".to_string(),
            Some(LayerChoice::Inner) => "inner".to_string(),
            Some(LayerChoice::Top) => top_bottom(true),
            Some(LayerChoice::Bottom) => top_bottom(false),
            Some(LayerChoice::Layer(layer)) => board.layer_name(layer),
        }
    }

    pub fn layer_clause(&self, selection: usize, board: &Board) -> String {
        match self.choice(selection) {
            None => String::new(),
            Some(LayerChoice::Outer) => "(layer outer)".to_string(),
            Some(LayerChoice::Inner) => "(layer inner)".to_string(),
            Some(LayerChoice::Top) => translate_top_bottom_layer(self.constraint_type, true),
            Some(LayerChoice::Bottom) => translate_top_bottom_layer(self.constraint_type, false),
            Some(LayerChoice::Layer(layer)) => format!("(layer \"{}\")", board.layer_name(layer)),
        }
    }

    pub fn layers(&self, selection: usize) -> Vec<PcbLayerId> {
        match self.choice(selection) {
            None if self.category == LayerCategory::SilkscreenOnly => vec![F_SILKS, B_SILKS],
            None => Vec::new(),
            Some(LayerChoice::Outer) => vec![F_CU, B_CU],
            Some(LayerChoice::Inner) => vec![IN1_CU],
            Some(LayerChoice::Top) => vec![F_CU],
            Some(LayerChoice::Bottom) => vec![B_CU],
            Some(LayerChoice::Layer(layer)) => vec![layer],
        }
    }
}
