// Port of KiCad 10.0.8 pcbnew/drc/rule_editor/: the rule model of the DRC rule editor, its loader, saver and validators.

pub mod condition;
pub mod constraint_data;
pub mod dialog_rules;
pub mod enums;
pub mod layer_choice;
pub mod panel_matcher;
pub mod rule_loader;
pub mod rule_saver;
pub mod rule_tree;
pub mod utils;
pub mod validators;

#[cfg(test)]
mod tests;

use crate::libeval::drc_rule::{DrcConstraint, DrcRule};
use crate::libeval::drc_rules_parser::DrcRulesParser;
use crate::libeval::dsn::DsnParseError;
use crate::pcb::board::Board;
use crate::pcb::expr::{LayerChoices, PcbExpr, PcbExprHost};

pub type Rule = DrcRule<PcbExpr>;
pub type Constraint = DrcConstraint<PcbExpr>;

pub fn parse_rules_text(text: &str, source_description: &str) -> Result<Vec<Rule>, DsnParseError> {
    DrcRulesParser::new(text, source_description, &PcbExprHost).parse(None)
}

pub fn check_board_rules_text(board: &Board, text: &str, source_description: &str) -> Result<(), DsnParseError> {
    DrcRulesParser::new(text, source_description, &PcbExprHost).with_layer_names(LayerChoices::new(board).names()).parse(None).map(drop)
}
