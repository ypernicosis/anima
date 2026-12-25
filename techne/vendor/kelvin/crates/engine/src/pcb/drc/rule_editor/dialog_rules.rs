// Port of KiCad 10.0.8 pcbnew/drc/rule_editor/dialog_drc_rule_editor.cpp: the rule data that LoadExistingRules gives the rule tree and that SaveRulesToFile gives the saver, without the tree widget.

use super::constraint_data::ConstraintData;
use super::enums::ConstraintName;
use super::rule_loader::LoadedPanelEntry;
use crate::libeval::layers::{LayerSet, PCB_LAYER_ID_COUNT};
use crate::pcb::layer::PcbLayerId;

pub const RULE_TREE_CONSTRAINTS: [ConstraintName; 27] = [
    ConstraintName::MinimumClearance,
    ConstraintName::CopperToEdgeClearance,
    ConstraintName::CourtyardClearance,
    ConstraintName::PhysicalClearance,
    ConstraintName::CreepageDistance,
    ConstraintName::MinimumConnectionWidth,
    ConstraintName::CopperToHoleClearance,
    ConstraintName::MinimumThermalReliefSpokeCount,
    ConstraintName::MinimumAnnularWidth,
    ConstraintName::MinimumDrillSize,
    ConstraintName::HoleToHoleDistance,
    ConstraintName::ViaStyle,
    ConstraintName::MinimumTextHeightAndThickness,
    ConstraintName::SilkToSilkClearance,
    ConstraintName::SilkToSoldermaskClearance,
    ConstraintName::MinimumSoldermaskSliver,
    ConstraintName::SoldermaskExpansion,
    ConstraintName::SolderpasteExpansion,
    ConstraintName::RoutingWidth,
    ConstraintName::MaximumViaCount,
    ConstraintName::RoutingDiffPair,
    ConstraintName::MatchedLengthDiffPair,
    ConstraintName::AbsoluteLength,
    ConstraintName::PermittedLayers,
    ConstraintName::AllowedOrientation,
    ConstraintName::ViasUnderSmd,
    ConstraintName::CustomRule,
];

#[derive(Debug, Clone, PartialEq)]
pub struct RuleNode {
    pub panel_type: ConstraintName,
    pub data: ConstraintData,
}

pub fn load_existing_rules(entries: Vec<LoadedPanelEntry>) -> Vec<RuleNode> {
    entries.into_iter().filter(|entry| RULE_TREE_CONSTRAINTS.contains(&entry.panel_type)).filter_map(rule_node).collect()
}

pub fn load_rules_kept(entries: Vec<LoadedPanelEntry>) -> Vec<RuleNode> {
    entries.into_iter().filter_map(rule_node).collect()
}

fn rule_node(entry: LoadedPanelEntry) -> Option<RuleNode> {
    let mut data = entry.constraint_data?;
    data.base.original_rule_text = entry.original_rule_text;
    data.base.was_edited = entry.was_edited;
    data.base.original_entry_count = entry.original_entry_count;
    data.base.source_rule = entry.source_rule;
    data.base.layer_source = entry.layer_source;
    if !data.base.layer_source.is_empty() {
        data.base.layers = (0..PCB_LAYER_ID_COUNT).filter(|&layer| entry.layer_condition.contains(layer)).map(PcbLayerId).collect();
    }
    data.base.severity = entry.severity;
    Some(RuleNode { panel_type: entry.panel_type, data })
}

pub fn rules_to_save(nodes: &[RuleNode]) -> Vec<LoadedPanelEntry> {
    nodes
        .iter()
        .filter(|node| !node.data.base.is_new)
        .map(|node| {
            let base = &node.data.base;
            let mut layer_condition = LayerSet::default();
            for layer in &base.layers {
                layer_condition.set(layer.0);
            }
            LoadedPanelEntry {
                panel_type: node.panel_type,
                constraint_data: Some(node.data.clone()),
                rule_name: base.rule_name.clone(),
                condition: base.rule_condition.clone(),
                severity: base.severity,
                layer_condition,
                layer_source: base.layer_source.clone(),
                original_rule_text: base.original_rule_text.clone(),
                was_edited: base.was_edited,
                original_entry_count: base.original_entry_count,
                source_rule: base.source_rule,
            }
        })
        .collect()
}
