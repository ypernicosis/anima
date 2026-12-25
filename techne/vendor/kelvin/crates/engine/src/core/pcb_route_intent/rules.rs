use super::*;
use crate::libeval::drc_rule::{ConstraintOption, DrcConstraintType, Severity};
use crate::pcb::connectivity::ConnectivityData;
use crate::pcb::design_settings::BoardDesignSettings;
use crate::pcb::drc::engine::DrcEngine;
use crate::pcb::expr::{ExprBoard, item::ItemId};

#[derive(Default)]
pub(super) struct Cue {
    pub(super) pair: Option<String>,
    pub(super) bus: Option<String>,
    pub(super) skew: Option<i64>,
}

pub(super) fn read(board: &Board, inputs: &RouterInputs, classes: &NetSettings) -> BTreeMap<i32, Cue> {
    use DrcConstraintType::{DiffPairGap, Length, MaxUncoupled, Skew};
    let mut cues = BTreeMap::<i32, Cue>::new();
    let Some(rules) = inputs.rules().filter(|r| r.text.is_some()) else {
        return cues;
    };
    let design = BoardDesignSettings::load(inputs.project_file(), board);
    let connectivity = ConnectivityData::default();
    let expr = ExprBoard::new(board, &design, classes, &connectivity);
    expr.plan_from_to_paths();
    let (engine, _) = DrcEngine::with_rules_text(&expr, rules.text.as_deref(), &rules.name);
    let kinds: Vec<_> = [DiffPairGap, MaxUncoupled, Length, Skew]
        .into_iter()
        .filter(|&kind| engine.rules.iter().any(|rule| !rule.is_implicit() && rule.find_constraint(kind).is_some()))
        .collect();
    let mut groups = BTreeMap::<usize, BTreeSet<i32>>::new();
    for (f, fp) in board.footprints.iter().enumerate() {
        for (p, pad) in fp.pads.iter().enumerate().filter(|(_, pad)| pad.net > 0) {
            let item = ItemId::Pad {
                footprint: f as u32,
                pad: p as u32,
            };
            for &kind in &kinds {
                let constraint = engine.eval_rules(&expr, kind, Some(item), None, item.layer(board));
                let Some(index) = constraint.parent_rule else { continue };
                let rule = &engine.rules[index];
                if rule.is_implicit() || rule.severity == Severity::Ignore {
                    continue;
                }
                let within = kind == Skew && constraint.options >> ConstraintOption::SkewWithinDiffPairs as u8 & 1 == 1;
                if within || matches!(kind, DiffPairGap | MaxUncoupled) {
                    let cue = cues.entry(pad.net).or_default();
                    cue.pair = Some(rule.name.clone());
                    if within && constraint.options >> ConstraintOption::TimeDomain as u8 & 1 == 0 && constraint.value.has_max() {
                        cue.skew = Some(i64::from(constraint.value.max()));
                    }
                } else {
                    groups.entry(index).or_default().insert(pad.net);
                }
            }
        }
    }
    for (index, group) in groups.into_iter().filter(|(_, nets)| nets.len() > 1) {
        for net in group {
            cues.entry(net).or_default().bus = Some(engine.rules[index].name.clone());
        }
    }
    cues
}
